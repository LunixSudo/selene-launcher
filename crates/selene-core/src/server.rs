mod addons;
pub use addons::{Report, Update, inspect_addons, remove_addon, update_addon};
mod change;
pub use change::{Change, Choices, change, choices};
mod install;
pub mod workspace;
pub use addons::{Addon, addons, install_addon, install_curseforge_addon, set_addon_enabled};
pub use install::{create, versions};

use std::path::{Path, PathBuf};
use std::process::Stdio;

use serde::{Deserialize, Serialize};
use tokio::{fs, process::Command};

use crate::{Error, Result, java::JavaRuntime, loader::Loader};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Engine {
    Vanilla,
    Paper,
    Purpur,
    Fabric,
    Quilt,
    Forge,
    NeoForge,
}

impl Engine {
    pub(crate) fn plugins(self) -> bool {
        matches!(self, Self::Paper | Self::Purpur)
    }

    fn loader(self) -> Option<Loader> {
        match self {
            Self::Fabric => Some(Loader::Fabric),
            Self::Quilt => Some(Loader::Quilt),
            Self::Forge => Some(Loader::Forge),
            Self::NeoForge => Some(Loader::NeoForge),
            Self::Vanilla | Self::Paper | Self::Purpur => None,
        }
    }

    fn entry_point(self, version: &str, build: &str) -> Result<String> {
        if self.loader().is_some_and(Loader::uses_installer) {
            for value in [version, build] {
                if value.is_empty() || !value.split('.').all(|v| v.parse::<u32>().is_ok()) {
                    return Err(invalid("invalidSettings"));
                }
            }
        }
        let platform = if cfg!(windows) { "win" } else { "unix" };
        Ok(match self {
            Self::Vanilla | Self::Paper | Self::Purpur => "server.jar".into(),
            Self::Fabric => "fabric-server-launch.jar".into(),
            Self::Quilt => "quilt-server-launch.jar".into(),
            Self::Forge => {
                format!("libraries/net/minecraftforge/forge/{version}-{build}/{platform}_args.txt")
            }
            Self::NeoForge => {
                format!("libraries/net/neoforged/neoforge/{build}/{platform}_args.txt")
            }
        })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Server {
    pub id: String,
    pub name: String,
    pub version: String,
    pub engine: Engine,
    pub build: String,
    pub port: u16,
    pub memory_mb: u32,
    pub runtime: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Options {
    pub name: String,
    pub version: String,
    pub engine: Engine,
    pub port: u16,
    pub memory_mb: u32,
    pub accept_eula: bool,
}

fn invalid(reason: &str) -> Error {
    Error::Server(reason.to_owned())
}

fn validate_options(name: &str, port: u16, memory_mb: u32) -> Result<()> {
    if name.trim().is_empty()
        || name.chars().count() > 64
        || name.chars().any(char::is_control)
        || port == 0
        || !(512..=65536).contains(&memory_mb)
    {
        return Err(invalid("invalidSettings"));
    }
    Ok(())
}

fn valid_id(s: &str) -> bool {
    s.strip_prefix("server-")
        .is_some_and(|tail| tail.len() == 16 && tail.bytes().all(|b| b.is_ascii_hexdigit()))
}

pub fn folder(root: &Path, id: &str) -> Result<PathBuf> {
    if !valid_id(id) {
        return Err(invalid("unknownServer"));
    }
    Ok(root.join(id))
}

pub async fn get(root: &Path, id: &str) -> Result<Server> {
    let dir = folder(root, id)?;
    if !fs::symlink_metadata(root)
        .await
        .is_ok_and(|m| m.is_dir() && !crate::fs::is_link(&m))
    {
        return Err(invalid("unknownServer"));
    }
    if !fs::symlink_metadata(&dir)
        .await
        .is_ok_and(|m| m.is_dir() && !crate::fs::is_link(&m))
    {
        return Err(invalid("unknownServer"));
    }
    let path = dir.join("selene-server.json");
    if !fs::symlink_metadata(&path)
        .await
        .is_ok_and(|m| m.is_file() && !crate::fs::is_link(&m))
    {
        return Err(invalid("unknownServer"));
    }
    let bytes = fs::read(&path).await.map_err(|e| Error::io(&path, e))?;
    let server: Server = serde_json::from_slice(&bytes)?;
    validate_server(&server, id)?;
    Ok(server)
}

fn validate_server(server: &Server, id: &str) -> Result<()> {
    if server.id != id
        || !crate::fs::is_plain_name(&server.runtime)
        || !server
            .runtime
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-')
    {
        return Err(invalid("invalidSettings"));
    }
    validate_options(&server.name, server.port, server.memory_mb)
}

pub async fn configure(
    root: &Path,
    id: &str,
    name: &str,
    port: u16,
    memory_mb: u32,
) -> Result<Server> {
    validate_options(name, port, memory_mb)?;
    let mut server = get(root, id).await?;
    if server.port != port
        && list(root)
            .await?
            .iter()
            .any(|other| other.id != id && other.port == port)
    {
        return Err(invalid("portUnavailable"));
    }
    server.name = name.trim().to_owned();
    server.port = port;
    server.memory_mb = memory_mb;
    crate::fs::write_atomic(
        &folder(root, id)?.join("selene-server.json"),
        &serde_json::to_vec_pretty(&server)?,
    )
    .await?;
    Ok(server)
}

pub async fn list(root: &Path) -> Result<Vec<Server>> {
    let mut dirs = match fs::read_dir(root).await {
        Ok(dirs) => dirs,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(Error::io(root, e)),
    };
    let mut servers = Vec::new();
    while let Some(entry) = dirs.next_entry().await.map_err(|e| Error::io(root, e))? {
        let name = entry.file_name();
        if let Some(id) = name.to_str().filter(|s| valid_id(s)) {
            match get(root, id).await {
                Ok(server) => servers.push(server),
                Err(err) => log::warn!("Could not read server {id}: {err}"),
            }
        }
    }
    servers.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
    Ok(servers)
}

// Java properties use the last value for a key. Keep unusual encodings and the owner's
// other properties byte-for-byte. A blank line terminates a possible continued property.
fn local_properties(original: &[u8], port: u16) -> Vec<u8> {
    let local = format!(
        "\n\nserver-ip=127.0.0.1\nserver-port={port}\nonline-mode=true\nenable-rcon=false\nenable-query=false\nmanagement-server-enabled=false\n"
    );
    let mut bytes = original.to_vec();
    if !bytes.ends_with(local.as_bytes()) {
        bytes.extend_from_slice(local.as_bytes());
    }
    bytes
}

async fn bind_locally(dir: &Path, port: u16) -> Result<()> {
    let path = dir.join("server.properties");
    let current = match fs::read(&path).await {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(Error::io(&path, e)),
    };
    let local = local_properties(&current, port);
    if current != local {
        crate::fs::write_atomic(&path, &local).await?;
    }
    Ok(())
}

pub async fn start(dir: &Path, runtimes: &Path, server: &Server) -> Result<tokio::process::Child> {
    // Leave eula.txt in the owner's hands after creation; Minecraft checks it on every start.
    bind_locally(dir, server.port).await?;
    let listener = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, server.port))
        .map_err(|_| invalid("portUnavailable"))?;
    let java = JavaRuntime {
        component: server.runtime.clone(),
        version: String::new(),
        home: runtimes.join(&server.runtime),
    }
    .console_executable();
    let entry = server.engine.entry_point(&server.version, &server.build)?;
    crate::fs::check_unlinked(dir, Path::new(&entry))?;
    if !dir.join(&entry).is_file() {
        return Err(invalid("noServerJar"));
    }
    let mut cmd = Command::new(&java);
    cmd.current_dir(dir)
        .arg("-Djava.awt.headless=true")
        .arg(format!("-Xmx{}M", server.memory_mb));
    if server.engine.loader().is_some_and(Loader::uses_installer) {
        cmd.arg(format!("@{entry}"));
    } else {
        cmd.args(["-jar", &entry]);
    }
    cmd.arg("nogui")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    drop(listener);
    cmd.spawn().map_err(|e| Error::io(java, e))
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn varint(stream: &mut tokio::net::TcpStream) -> usize {
        use tokio::io::AsyncReadExt;
        let mut n = 0;
        for shift in (0..35).step_by(7) {
            let byte = stream.read_u8().await.unwrap();
            n |= usize::from(byte & 0x7f) << shift;
            if byte < 128 {
                return n;
            }
        }
        panic!("invalid status varint")
    }

    pub(super) async fn assert_running(dir: &Path, runtimes: &Path, server: &Server) {
        use std::net::Ipv4Addr;
        use std::time::Duration;
        use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt};

        let port = server.port;
        let mut child = start(dir, runtimes, server).await.unwrap();
        let mut input = child.stdin.take().unwrap();
        let mut out = tokio::io::BufReader::new(child.stdout.take().unwrap()).lines();
        let mut err = child.stderr.take().unwrap();
        let (ready_tx, ready_rx) = tokio::sync::oneshot::channel();
        let stdout = tokio::spawn(async move {
            let mut ready = Some(ready_tx);
            let mut logs = String::new();
            while let Some(line) = out.next_line().await.unwrap() {
                if line.contains("Done (")
                    && let Some(tx) = ready.take()
                {
                    let _ = tx.send(());
                }
                logs.push_str(&line);
                logs.push('\n');
            }
            logs
        });
        let stderr = tokio::spawn(async move {
            let mut buf = Vec::new();
            err.read_to_end(&mut buf).await.unwrap();
            String::from_utf8_lossy(&buf).into_owned()
        });
        // A fresh Paper installation remaps the server before the first world can load.
        match tokio::time::timeout(Duration::from_secs(600), ready_rx).await {
            Ok(Ok(())) => {}
            result => {
                let _ = child.kill().await;
                panic!(
                    "server did not become ready: {result:?}\n{}\n{}",
                    stdout.await.unwrap(),
                    stderr.await.unwrap()
                );
            }
        }
        let mut socket = tokio::net::TcpStream::connect((Ipv4Addr::LOCALHOST, port))
            .await
            .unwrap();
        let stream = &mut socket;
        // Status handshake for protocol 769. No game account or login exchange is needed.
        let mut packet = vec![16, 0, 0x81, 6, 9];
        packet.extend_from_slice(b"127.0.0.1");
        packet.extend_from_slice(&port.to_be_bytes());
        packet.extend_from_slice(&[1, 1, 0]);
        stream.write_all(&packet).await.unwrap();
        let status = tokio::time::timeout(Duration::from_secs(10), async {
            let frame = varint(stream).await;
            assert_eq!(varint(stream).await, 0);
            let size = varint(stream).await;
            assert!(size < frame && frame < 262_144);
            let mut data = vec![0; size];
            stream.read_exact(&mut data).await.unwrap();
            serde_json::from_slice::<serde_json::Value>(&data).unwrap()
        })
        .await
        .unwrap();
        assert!(status["version"]["protocol"].is_number());
        assert_eq!(status["players"]["online"], 0);
        eprintln!("127.0.0.1:{port} answered with {}", status["version"]);
        stream
            .write_all(&[9, 1, 0, 0, 0, 0, 0, 0, 0, 42])
            .await
            .unwrap();
        let mut pong = [0; 10];
        tokio::time::timeout(Duration::from_secs(10), stream.read_exact(&mut pong))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(pong, [9, 1, 0, 0, 0, 0, 0, 0, 0, 42]);
        input.write_all(b"list\nstop\n").await.unwrap();
        input.flush().await.unwrap();
        let status = tokio::time::timeout(Duration::from_secs(30), child.wait())
            .await
            .unwrap()
            .unwrap();
        let log = format!("{}\n{}", stdout.await.unwrap(), stderr.await.unwrap());
        assert!(status.success(), "{log}");
        assert!(
            log.contains("Done (") && log.contains("players online"),
            "{log}"
        );
        assert!(dir.join("world/level.dat").is_file(), "{log}");
        eprintln!("{:?}: processed list and stop, world saved", server.engine);
    }

    #[test]
    fn local_properties_preserve_custom_settings_and_override_network_settings() {
        let original = b"# my settings\r\nmotd=Hello\r\nserver-ip=0.0.0.0\r\nonline-mode=false\r\n";
        let actual = local_properties(original, 25578);
        assert!(actual.starts_with(original));
        assert!(actual.ends_with(b"server-ip=127.0.0.1\nserver-port=25578\nonline-mode=true\nenable-rcon=false\nenable-query=false\nmanagement-server-enabled=false\n"));
        assert_eq!(local_properties(&actual, 25578), actual);
    }

    #[test]
    fn invalid_options_cannot_be_saved() {
        assert!(validate_options(" my world ", 25565, 2048).is_ok());
        for (name, port, ram) in [
            ("", 25565, 2048),
            ("a\nb", 25565, 2048),
            ("a", 0, 2048),
            ("a", 25565, 0),
        ] {
            assert!(validate_options(name, port, ram).is_err());
        }
    }
}
