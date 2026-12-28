use std::time::Duration;

use bytes::Bytes;
use reqwest::{Client, StatusCode};
use sha1::Digest;

use super::{Artifact, is_page};
use crate::download::limits::{CONNECTIONS, Connection};
use crate::{Error, Result, http};

// Some CDNs send headers and about 24 KiB before stalling.
const PREFIX: usize = 32 * 1024;

pub(super) struct Stream<'a> {
    pub(super) origin: url::Origin,
    pub(super) total: u64,
    body: http::Body<'a>,
    buffered: Option<Bytes>,
    _connection: Connection<'static>,
}

impl Stream<'_> {
    pub(super) async fn next(&mut self, timeout: Option<Duration>) -> Result<Option<Bytes>> {
        match self.buffered.take() {
            Some(bytes) => Ok(Some(bytes)),
            None => http::with_idle_timeout(timeout, self.body.file_chunk()).await,
        }
    }
}

impl Artifact<'_> {
    pub(super) async fn open<'c, D: Digest>(
        &self,
        client: &'c Client,
        url: &str,
        another: bool,
        probe: bool,
    ) -> Result<Stream<'c>> {
        let connection = CONNECTIONS.acquire().await;
        let timeout = another
            .then_some(super::IDLE_BEFORE_SWITCH)
            .or(self.start_idle);
        let response =
            http::with_idle_timeout(timeout, async { Ok(client.get(url).send().await?) }).await?;
        if let Some(wait) = http::requested_wait(&response) {
            return Err(Error::RetryAfter(wait));
        }
        let response = response.error_for_status()?;
        let size = &self.size;
        let origin = response.url().origin();
        let invalid = |reason| Error::NotTheFile {
            url: origin.ascii_serialization(),
            reason,
        };
        if response.status() != StatusCode::OK {
            return Err(invalid("an incomplete response"));
        }
        let checked = self.has_checksum::<D>();
        // Mojang ships Welcome.html with Java 8. Only accept it at the exact size and
        // checksum from the runtime manifest.
        let welcome_page = checked
            && size.start() == size.end()
            && *size.start() > 0
            && self.path.ends_with("Welcome.html");
        if is_page(&response) && !welcome_page {
            return Err(invalid("a web page"));
        }
        let limit = *size.end();
        if response
            .content_length()
            .is_some_and(|len| !size.contains(&len))
        {
            return Err(invalid("a file of the wrong size"));
        }
        let total = if size.start() == size.end() {
            limit
        } else {
            response.content_length().unwrap_or_default()
        };
        let mut body = http::Body::new(client, response, checked);
        let mut buffered = None;
        if probe {
            let goal = if total == 0 {
                PREFIX
            } else {
                usize::try_from(total).unwrap_or(PREFIX).min(PREFIX)
            };
            let mut prefix = Vec::new();
            while prefix.len() < goal {
                let Some(chunk) = http::with_idle_timeout(timeout, body.file_chunk()).await? else {
                    if !size.contains(&(prefix.len() as u64)) {
                        return Err(invalid("a file of the wrong size"));
                    }
                    break;
                };
                if prefix.len() as u64 + chunk.len() as u64 > limit {
                    return Err(invalid("a file larger than expected"));
                }
                if prefix.is_empty() {
                    if chunk.len() >= goal {
                        buffered = Some(chunk);
                        break;
                    }
                    prefix.reserve_exact(goal);
                }
                prefix.extend_from_slice(&chunk);
            }
            if !prefix.is_empty() {
                buffered = Some(Bytes::from(prefix));
            }
        }
        Ok(Stream {
            origin,
            total,
            body,
            buffered,
            _connection: connection,
        })
    }
}
