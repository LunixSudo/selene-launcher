use std::io;
use std::net::Ipv4Addr;
use std::path::Path;
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::process::Command;
use tokio::sync::{mpsc, oneshot};
use tokio::time::timeout;

use super::Engine;

mod bundle;
pub(super) use bundle::install_for_new_server;
pub use bundle::{Setup, bundled_builds, install_requested};

#[cfg(test)]
mod tests;

const ENV: &str = "SELENE_COMPLETIONS_V1";
pub(super) const PLUGIN: &str = "plugins/SeleneCompletions.jar";
const MAX_INPUT: usize = 4096;
const MAX_RESULTS: usize = 512;
const MAX_LABEL: usize = 1024;
const MAX_BYTES: usize = 64 * 1024;
const RESPONSE_TIMEOUT: Duration = Duration::from_secs(2);

pub struct Listener {
    socket: TcpListener,
    ticket: [u8; 32],
}

#[derive(Clone)]
pub struct Client(mpsc::Sender<Request>);

struct Request {
    prefix: String,
    reply: oneshot::Sender<Option<Vec<String>>>,
}

pub(super) async fn prepare(dir: &Path, engine: Engine, java: &mut Command) -> Option<Listener> {
    java.env_remove(ENV);
    if !engine.plugins() {
        return None;
    }
    crate::fs::check_unlinked(dir, Path::new(PLUGIN)).ok()?;
    if !dir.join(PLUGIN).is_file() {
        return None;
    }
    let pending = Listener::bind().await?;
    let port = pending.socket.local_addr().ok()?.port();
    java.env(
        ENV,
        format!("{port}:{}", URL_SAFE_NO_PAD.encode(pending.ticket)),
    );
    Some(pending)
}

impl Listener {
    async fn bind() -> Option<Self> {
        let socket = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.ok()?;
        let mut ticket = [0; 32];
        getrandom::fill(&mut ticket).ok()?;
        Some(Self { socket, ticket })
    }

    async fn accept(self) -> Option<TcpStream> {
        loop {
            let (mut peer, _) = self.socket.accept().await.ok()?;
            let mut hello = [0; 32];
            if matches!(
                timeout(RESPONSE_TIMEOUT, peer.read_exact(&mut hello)).await,
                Ok(Ok(_))
            ) && hello == self.ticket
            {
                peer.set_nodelay(true).ok()?;
                return Some(peer);
            }
        }
    }

    pub async fn serve(
        self,
        server_ready: impl Future<Output = ()>,
        notify: impl Fn(Option<Client>),
    ) {
        // A first start can spend several minutes fetching libraries before enabling plugins.
        // The caller drops this future on process exit, even if the server never reports ready.
        let deadline = async {
            server_ready.await;
            tokio::time::sleep(Duration::from_secs(30)).await;
        };
        let connected = tokio::select! {
            stream = self.accept() => stream,
            () = deadline => return,
        };
        let Some(mut stream) = connected else { return };
        let (sender, mut requests) = mpsc::channel(1);
        notify(Some(Client(sender)));
        let mut idle = [0];
        loop {
            let request = tokio::select! {
                request = requests.recv() => match request {
                    Some(request) => request,
                    None => break,
                },
                _ = stream.read(&mut idle) => break,
            };
            if request.reply.is_closed() {
                continue;
            }
            // Abandon an incomplete frame with its socket so it can never satisfy a later request.
            let Ok(Ok(labels)) =
                timeout(RESPONSE_TIMEOUT, exchange(&mut stream, &request.prefix)).await
            else {
                break;
            };
            let _ = request.reply.send(labels);
        }
        notify(None);
    }
}

fn invalid_character(ch: char) -> bool {
    ch.is_control() || matches!(ch, '\u{2028}' | '\u{2029}')
}

impl Client {
    pub async fn suggest(&self, prefix: String) -> Option<Vec<String>> {
        if prefix.len() > MAX_INPUT || prefix.chars().any(invalid_character) {
            return None;
        }
        let (reply, result) = oneshot::channel();
        self.0.try_send(Request { prefix, reply }).ok()?;
        timeout(RESPONSE_TIMEOUT, result).await.ok()?.ok()?
    }
}

async fn exchange(stream: &mut TcpStream, prefix: &str) -> io::Result<Option<Vec<String>>> {
    stream
        .write_u16(u16::try_from(prefix.len()).map_err(|_| io::ErrorKind::InvalidInput)?)
        .await?;
    stream.write_all(prefix.as_bytes()).await?;
    let count = stream.read_u16().await?;
    if count == u16::MAX {
        return Ok(None);
    }
    if usize::from(count) > MAX_RESULTS {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut labels = Vec::with_capacity(usize::from(count));
    let mut bytes = 0;
    for _ in 0..count {
        let len = usize::from(stream.read_u16().await?);
        bytes += len;
        if !(1..=MAX_LABEL).contains(&len) || bytes > MAX_BYTES {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let mut data = vec![0; len];
        stream.read_exact(&mut data).await?;
        let label = String::from_utf8(data).map_err(|_| io::ErrorKind::InvalidData)?;
        if label
            .chars()
            .all(|ch| ch.is_whitespace() || ch == '\u{feff}')
            || label.chars().any(invalid_character)
        {
            return Err(io::ErrorKind::InvalidData.into());
        }
        labels.push(label);
    }
    Ok(Some(labels))
}
