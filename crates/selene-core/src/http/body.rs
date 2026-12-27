//! Resume an interrupted GET only if we can verify the whole file or the server identifies the same
//! representation in both responses.

use std::time::Duration;

use bytes::Bytes;
use reqwest::header::{
    ACCEPT_ENCODING, ACCEPT_RANGES, CONTENT_ENCODING, CONTENT_RANGE, ETAG, HeaderValue, IF_RANGE,
    LAST_MODIFIED, RANGE,
};
use reqwest::{Client, Response, StatusCode};

use crate::{Error, Result};

const MAX_RESUMES: u8 = 2;
const MAX_METADATA: usize = 64 * 1024 * 1024;
const BLOCK: u64 = 16 * 1024;
const MAX_BLOCKS: u64 = 256;
const ARCHIVE_BLOCK: u64 = 4 * 1024 * 1024;
const MAX_ARCHIVE: u64 = 512 * 1024 * 1024;
const BLOCK_RETRIES: u8 = 3;
const BLOCKS_PER_RETRY: u8 = 8;

/// Metadata can lack a checksum. Require a validator before resuming it.
pub(crate) async fn read_metadata(client: &Client, response: Response) -> Result<Vec<u8>> {
    read_body(
        client,
        response,
        MAX_METADATA,
        "a metadata response larger than 64 MiB",
    )
    .await
}

pub(crate) async fn read_body(
    client: &Client,
    response: Response,
    limit: usize,
    reason: &'static str,
) -> Result<Vec<u8>> {
    collect(Body::new(client, response, false), limit, reason, None).await
}

pub(super) async fn read_catalog(
    client: &Client,
    response: Response,
    idle: Option<Duration>,
) -> Result<Vec<u8>> {
    // A range request would drop the catalog query's method and headers.
    let mut body = Body::new(client, response, false);
    body.remaining = 0;
    collect(
        body,
        MAX_METADATA,
        "a catalog response larger than 64 MiB",
        idle,
    )
    .await
}

async fn collect(
    mut body: Body<'_>,
    limit: usize,
    reason: &'static str,
    idle: Option<Duration>,
) -> Result<Vec<u8>> {
    let response = body.response.error_for_status_ref()?;
    if response.status() == StatusCode::PARTIAL_CONTENT {
        return Err(Error::NotTheFile {
            url: response.url().origin().ascii_serialization(),
            reason: "an incomplete response",
        });
    }
    let origin = response.url().origin();
    let too_large = || Error::NotTheFile {
        url: origin.ascii_serialization(),
        reason,
    };
    if response
        .content_length()
        .is_some_and(|size| size > limit as u64)
    {
        return Err(too_large());
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = super::with_idle_timeout(idle, body.chunk()).await? {
        if chunk.len() > limit - bytes.len() {
            return Err(too_large());
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

enum Validator {
    IfRange(HeaderValue),
    // Some object stores send an unquoted revision and omit Last-Modified for ranges. We can't use
    // that revision as an HTTP If-Range tag.
    Revision(HeaderValue),
}

fn opaque_revision(tag: &[u8]) -> bool {
    if let Some(hex) = tag.strip_prefix(b"0x") {
        return (15..=16).contains(&hex.len()) && hex.iter().all(u8::is_ascii_hexdigit);
    }
    tag.len() >= 32 && tag.iter().all(u8::is_ascii_hexdigit)
}

impl Validator {
    fn from_response(response: &Response) -> Option<Self> {
        let headers = response.headers();
        match headers.get(ETAG) {
            Some(tag) if tag.as_bytes().starts_with(b"\"") && tag.as_bytes().ends_with(b"\"") => {
                Some(Self::IfRange(tag.clone()))
            }
            Some(tag) if opaque_revision(tag.as_bytes()) => Some(Self::Revision(tag.clone())),
            None => headers.get(LAST_MODIFIED).cloned().map(Self::IfRange),
            _ => None,
        }
    }
}

pub(crate) struct Body<'a> {
    client: &'a Client,
    response: Response,
    total: Option<u64>,
    validator: Option<Validator>,
    received: u64,
    remaining: u8,
    checked: bool,
    recovery: Option<Recovery>,
    offset: u64,
    block_end: Option<u64>,
}

struct Recovery {
    client: Client,
    block: u64,
    completed: u8,
}

impl Recovery {
    fn new(client: Client, block: u64) -> Self {
        Self {
            client,
            block,
            completed: 0,
        }
    }

    // Only finished ranges restore the retry budget. Repeated stalls at the same offset must use it
    // up.
    fn completed_block(&mut self, remaining: &mut u8) {
        self.completed += 1;
        if self.completed == BLOCKS_PER_RETRY {
            self.completed = 0;
            *remaining = (*remaining + 1).min(BLOCK_RETRIES);
        }
    }
}

impl<'a> Body<'a> {
    pub(crate) fn new(client: &'a Client, response: Response, has_checksum: bool) -> Self {
        let headers = response.headers();
        let validator = Validator::from_response(&response);
        let can_resume = (has_checksum || validator.is_some())
            && response.status() == StatusCode::OK
            && !headers.contains_key(CONTENT_ENCODING)
            && headers
                .get(ACCEPT_RANGES)
                .is_some_and(|value| value.as_bytes().eq_ignore_ascii_case(b"bytes"));
        let total = response.content_length().filter(|_| can_resume);
        Self {
            client,
            response,
            total,
            validator,
            received: 0,
            remaining: MAX_RESUMES,
            checked: has_checksum && can_resume,
            recovery: None,
            offset: 0,
            block_end: None,
        }
    }

    pub(crate) async fn file_chunk(&mut self) -> Result<Option<Bytes>> {
        match self.chunk().await {
            Err(Error::Http(err)) if self.received != 0 && err.status().is_none() => {
                Err(Error::DownloadInterrupted {
                    origin: self.response.url().origin().ascii_serialization(),
                    received: self.received,
                    total: self.total.or_else(|| self.response.content_length()),
                    exhausted: self.recovery.is_some() || self.remaining == 0,
                    source: err.without_url(),
                })
            }
            result => result,
        }
    }

    async fn chunk(&mut self) -> Result<Option<Bytes>> {
        loop {
            match self.response.chunk().await {
                Ok(Some(chunk)) => {
                    self.received += chunk.len() as u64;
                    return Ok(Some(chunk));
                }
                Ok(None)
                    if self
                        .block_end
                        .or(self.total)
                        .is_some_and(|end| self.received != end) =>
                {
                    return Err(Error::NotTheFile {
                        url: self.response.url().origin().ascii_serialization(),
                        reason: "an incomplete response",
                    });
                }
                Ok(None) => {
                    let Some(total) = self.total.filter(|&total| self.received < total) else {
                        return Ok(None);
                    };
                    if let Some(recovery) = &mut self.recovery {
                        recovery.completed_block(&mut self.remaining);
                    }
                    self.next_block(total).await?;
                }
                Err(err) => {
                    let Some(total) = self
                        .total
                        .filter(|&len| self.received > 0 && self.received < len)
                    else {
                        return Err(err.into());
                    };
                    if let Some(block) = self.recovery_block(total) {
                        self.remaining = BLOCK_RETRIES;
                        self.recovery = Some(Recovery::new(super::recovery_client()?, block));
                        self.next_block(total).await?;
                    } else if self.remaining > 0 {
                        if self.block_end.is_some() {
                            self.wait_for_block_retry().await;
                            self.next_block(total).await?;
                        } else {
                            self.resume(total, None).await?;
                        }
                    } else {
                        return Err(err.into());
                    }
                }
            }
        }
    }

    fn public_archive(&self, total: u64) -> bool {
        let url = self.response.url();
        self.checked
            && (ARCHIVE_BLOCK..=MAX_ARCHIVE).contains(&total)
            && url.scheme() == "https"
            && url.query().is_none()
            && url.fragment().is_none()
            && url.username().is_empty()
            && url.password().is_none()
    }

    // Only split a file we can verify once a regular range resume has also failed.
    fn recovery_block(&self, total: u64) -> Option<u64> {
        if !self.checked || self.recovery.is_some() || self.offset == 0 || self.received < BLOCK {
            return None;
        }
        let url = self.response.url();
        let left = total.checked_sub(self.received)?;
        if super::quilt_library(url.as_str()) && (BLOCK + 1..=MAX_BLOCKS * BLOCK).contains(&left) {
            return Some(BLOCK);
        }
        self.public_archive(total).then_some(ARCHIVE_BLOCK)
    }

    async fn next_block(&mut self, total: u64) -> Result<()> {
        let block = self.recovery.as_ref().map_or(BLOCK, |r| r.block);
        tokio::time::sleep(Duration::from_millis(180)).await;
        self.resume(total, Some(self.received.saturating_add(block).min(total)))
            .await
    }

    async fn wait_for_block_retry(&mut self) {
        self.remaining -= 1;
        tokio::time::sleep(Duration::from_secs(
            1 << (BLOCK_RETRIES - 1 - self.remaining),
        ))
        .await;
    }

    async fn resume(&mut self, total: u64, block_end: Option<u64>) -> Result<()> {
        let end = block_end.unwrap_or(total);
        let range = match block_end {
            Some(end) => format!("bytes={}-{}", self.received, end - 1),
            None => format!("bytes={}-", self.received),
        };
        // A failed HTTP/2 stream can leave the connection open but unresponsive.
        let reconnect = block_end.is_none()
            && self.response.version() == reqwest::Version::HTTP_2
            && self.public_archive(total);
        let fresh = reconnect.then(super::recovery_client).transpose()?;
        let next = loop {
            if block_end.is_none() {
                self.remaining -= 1;
            }
            let mut request = self
                .recovery
                .as_ref()
                .map(|r| &r.client)
                .or(fresh.as_ref())
                .unwrap_or(self.client)
                .get(self.response.url().clone())
                .header(ACCEPT_ENCODING, "identity")
                .header(RANGE, &range);
            if let Some(Validator::IfRange(validator)) = &self.validator {
                request = request.header(IF_RANGE, validator.clone());
            }
            match request.send().await {
                Err(err)
                    if self.remaining > 0
                        && (err.is_timeout() || err.is_connect() || err.is_request()) =>
                {
                    if block_end.is_some() {
                        self.wait_for_block_retry().await;
                    } else {
                        tokio::time::sleep(Duration::from_millis(400)).await;
                    }
                }
                result => break result?,
            }
        };
        if let Some(wait) = super::requested_wait(&next) {
            return Err(Error::RetryAfter(wait));
        }
        let next = next.error_for_status()?;
        let expected = format!("bytes {}-{}/{total}", self.received, end - 1);
        let headers = next.headers();
        if next.status() != StatusCode::PARTIAL_CONTENT
            || (block_end.is_some() && next.url() != self.response.url())
            || matches!(&self.validator, Some(Validator::Revision(tag)) if headers.get(ETAG) != Some(tag))
            || headers
                .get(CONTENT_RANGE)
                .is_none_or(|value| value != expected.as_str())
            || headers.contains_key(CONTENT_ENCODING)
            || next
                .content_length()
                .is_some_and(|size| size != end - self.received)
            || [ETAG, LAST_MODIFIED].iter().any(|name| {
                let previous = self.response.headers().get(name);
                let current = headers.get(name);
                previous.is_some() && current.is_some() && previous != current
            })
        {
            return Err(Error::NotTheFile {
                url: next.url().origin().ascii_serialization(),
                reason: "a different file or range",
            });
        }
        self.offset = self.received;
        self.block_end = block_end;
        self.response = next;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    use super::*;

    #[tokio::test]
    async fn a_bounded_body_stops_at_the_callers_limit() {
        let client = Client::new();
        let response = || http::Response::new(vec![1u8; 10]).into();
        assert_eq!(
            read_body(&client, response(), 10, "too large")
                .await
                .unwrap(),
            [1; 10]
        );
        assert!(matches!(
            read_body(&client, response(), 9, "too large").await,
            Err(Error::NotTheFile {
                reason: "too large",
                ..
            })
        ));
    }

    async fn interrupted_with_tag(tag: &str, response: &[u8]) -> Result<Vec<u8>> {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let tag = tag.to_owned();
        let response = response.to_vec();
        let server = tokio::spawn(async move {
            let first = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: 6\r\nAccept-Ranges: bytes\r\nETag: {tag}\r\nLast-Modified: Sun, 01 Nov 2026 10:00:00 GMT\r\nConnection: close\r\n\r\nabc"
            );
            for (index, reply) in [first.as_bytes(), response.as_slice()]
                .into_iter()
                .enumerate()
            {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut request = [0; 1024];
                let count = socket.read(&mut request).await.unwrap();
                if index == 1 {
                    let request = String::from_utf8_lossy(&request[..count]).to_ascii_lowercase();
                    assert!(request.contains("\r\nrange: bytes=3-\r\n"));
                    if tag.starts_with('"') {
                        assert!(request.contains("\r\nif-range: \"rev1\"\r\n"));
                    } else {
                        assert!(!request.contains("\r\nif-range:"));
                    }
                    assert!(request.contains("\r\naccept-encoding: identity\r\n"));
                }
                socket.write_all(reply).await.unwrap();
                socket.shutdown().await.unwrap();
            }
        });
        tokio::time::timeout(Duration::from_secs(5), async {
            let client = Client::builder().no_proxy().build().unwrap();
            let response = client
                .get(format!("http://{address}/versions"))
                .send()
                .await
                .unwrap();
            let result = read_metadata(&client, response).await;
            server.await.unwrap();
            result
        })
        .await
        .unwrap()
    }

    async fn interrupted(response: &[u8]) -> Result<Vec<u8>> {
        interrupted_with_tag("\"rev1\"", response).await
    }

    #[tokio::test]
    async fn an_unquoted_revision_must_match_on_every_response() {
        let tag = "0123456789abcdef0123456789abcdef01234567";
        for (next, valid) in [
            (format!("ETag: {tag}\r\n"), true),
            (String::new(), false),
            ("ETag: 1234\r\n".to_owned(), false),
        ] {
            let reply = format!(
                "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 3-5/6\r\nContent-Length: 3\r\n{next}\r\ndef"
            );
            let result = interrupted_with_tag(tag, reply.as_bytes()).await;
            if valid {
                assert_eq!(result.unwrap(), b"abcdef");
            } else {
                assert!(matches!(result, Err(Error::NotTheFile { .. })));
            }
        }
    }

    #[tokio::test]
    async fn mojang_revisions_must_also_match_on_resume() {
        let tag = "0x8DF5C56BFDC0953";
        for (next, valid) in [(tag, true), ("0x8DF5C56BFDC0954", false)] {
            let reply = format!(
                "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 3-5/6\r\nContent-Length: 3\r\nETag: {next}\r\n\r\ndef"
            );
            let result = interrupted_with_tag(tag, reply.as_bytes()).await;
            if valid {
                assert_eq!(result.unwrap(), b"abcdef");
            } else {
                assert!(matches!(result, Err(Error::NotTheFile { .. })));
            }
        }
    }

    #[tokio::test]
    async fn continues_a_dropped_response_at_the_first_missing_byte() {
        let body = interrupted(b"HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 3-5/6\r\nContent-Length: 3\r\nETag: \"rev1\"\r\n\r\ndef").await.unwrap();
        assert_eq!(body, b"abcdef");
    }

    #[tokio::test]
    async fn a_range_request_respects_the_publishers_retry_delay() {
        let response = interrupted(
            b"HTTP/1.1 429 Too Many Requests\r\nContent-Length: 0\r\nRetry-After: 60\r\n\r\n",
        )
        .await;
        assert!(
            matches!(response, Err(Error::RetryAfter(delay)) if delay == Duration::from_secs(60))
        );
    }

    #[test]
    fn only_public_quilt_release_libraries_support_segmented_recovery() {
        let jar = "https://maven.quiltmc.org/repository/release/org/quiltmc/lib/1/lib-1.jar";
        assert!(super::super::quilt_library(jar));
        for other in [
            jar.replace("https:", "http:"),
            jar.replace("org/", "org.example/"),
            jar.replace("release", "snapshot"),
            jar.replace("/lib/", "/../"),
            jar.replace(".jar", ".pom"),
            format!("{jar}?key=file.jar"),
        ] {
            assert!(!super::super::quilt_library(&other));
        }
    }

    #[test]
    fn quilt_recovery_covers_the_current_loader_without_unbounded_requests() {
        use reqwest::ResponseBuilderExt;

        let client = Client::builder().no_proxy().build().unwrap();
        let jar = "https://maven.quiltmc.org/repository/release/org/quiltmc/quilt-loader/0.31.0-beta.9/quilt-loader-0.31.0-beta.9.jar";
        let total = 3_229_458;
        let reply = http::Response::builder()
            .url(jar.parse().unwrap())
            .header(ACCEPT_RANGES, "bytes")
            .header("Content-Length", total)
            .body(Vec::<u8>::new())
            .unwrap();
        let mut body = Body::new(&client, reply.into(), true);
        body.offset = 24_343;
        body.received = 73_029;
        assert_eq!(body.recovery_block(total), Some(BLOCK));
        assert_eq!(
            body.recovery_block(body.received + MAX_BLOCKS * BLOCK),
            Some(BLOCK)
        );
        assert_eq!(
            body.recovery_block(body.received + MAX_BLOCKS * BLOCK + 1),
            Some(ARCHIVE_BLOCK)
        );
        body.checked = false;
        assert_eq!(body.recovery_block(total), None);
    }

    #[test]
    fn large_file_recovery_requires_an_ordinary_resume_and_a_verifiable_file() {
        use reqwest::ResponseBuilderExt;

        let client = Client::builder().no_proxy().build().unwrap();
        let total = 58_582_959;
        let reply = |url: &str| {
            http::Response::builder()
                .url(url.parse().unwrap())
                .header(ACCEPT_RANGES, "bytes")
                .header("Content-Length", total)
                .body(Vec::<u8>::new())
                .unwrap()
                .into()
        };
        let url = "https://new-versions.revivenode.com/purpur/purpur-26.4.1-2668.jar";
        let mut body = Body::new(&client, reply(url), true);
        assert!(body.public_archive(total));
        assert!(!body.public_archive(MAX_ARCHIVE + 1));
        body.received = 213_907;
        assert_eq!(body.recovery_block(total), None);
        body.offset = 65_536;
        assert_eq!(body.recovery_block(total), Some(ARCHIVE_BLOCK));
        assert_eq!(body.recovery_block(MAX_ARCHIVE + 1), None);
        body.response = reply(&format!("{url}?token=private"));
        assert!(!body.public_archive(total));
        assert_eq!(body.recovery_block(total), None);
        body.response = reply(url);
        body.checked = false;
        assert!(!body.public_archive(total));
        assert_eq!(body.recovery_block(total), None);
    }

    #[test]
    fn only_a_run_of_complete_ranges_restores_a_retry() {
        let client = Client::builder().no_proxy().build().unwrap();
        let mut recovery = Recovery::new(client, BLOCK);
        let mut remaining = 0;
        for _ in 1..BLOCKS_PER_RETRY {
            recovery.completed_block(&mut remaining);
        }
        assert_eq!(remaining, 0);
        recovery.completed_block(&mut remaining);
        assert_eq!(remaining, 1);
        for _ in 0..MAX_BLOCKS {
            recovery.completed_block(&mut remaining);
        }
        assert_eq!(remaining, BLOCK_RETRIES);
    }

    #[tokio::test]
    async fn bounded_ranges_join_at_the_exact_offset_and_end_at_the_last_byte() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let total = BLOCK + 4;
        let server = tokio::spawn(async move {
            let mut dropped = false;
            for (start, end) in [(0, 1), (1, BLOCK + 1), (1, BLOCK + 1), (BLOCK + 1, total)] {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut request = [0; 1024];
                let n = socket.read(&mut request).await.unwrap();
                let headers = String::from_utf8_lossy(&request[..n]).to_ascii_lowercase();
                if start == 1 && !dropped {
                    dropped = true;
                    continue;
                }
                let response = if start == 0 {
                    format!("200 OK\r\nContent-Length: {total}\r\nAccept-Ranges: bytes")
                } else {
                    assert!(headers.contains(&format!("range: bytes={start}-{}\r\n", end - 1)));
                    assert!(headers.contains("if-range: \"rev1\""));
                    format!(
                        "206 Partial Content\r\nContent-Range: bytes {start}-{}/{total}\r\nContent-Length: {}",
                        end - 1,
                        end - start
                    )
                };
                let head =
                    format!("HTTP/1.1 {response}\r\nETag: \"rev1\"\r\nConnection: close\r\n\r\n");
                socket.write_all(head.as_bytes()).await.unwrap();
                let bytes = vec![b'x'; usize::try_from(end - start).unwrap()];
                socket.write_all(&bytes).await.unwrap();
                socket.shutdown().await.unwrap();
            }
        });
        let client = Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(3))
            .build()
            .unwrap();
        let first = client
            .get(format!("http://{address}/lib"))
            .send()
            .await
            .unwrap();
        let mut body = Body::new(&client, first, true);
        let prefix = body.file_chunk().await.unwrap().unwrap();
        assert_eq!(prefix.len(), 1);
        body.remaining = BLOCK_RETRIES;
        body.recovery = Some(Recovery::new(client.clone(), BLOCK));
        body.next_block(total).await.unwrap();
        let mut tail = Vec::new();
        while let Some(bytes) = body.file_chunk().await.unwrap() {
            tail.extend_from_slice(&bytes);
        }
        assert_eq!(tail.len() as u64, total - 1);
        assert_eq!(body.remaining, BLOCK_RETRIES - 1);
        assert!(tail.iter().all(|byte| *byte == b'x'));
        server.await.unwrap();
    }

    #[tokio::test]
    async fn never_appends_a_different_revision_or_wrong_range() {
        for response in [
            b"HTTP/1.1 200 OK\r\nContent-Length: 6\r\n\r\nabcdef".as_slice(),
            b"HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 3-5/6\r\nContent-Length: 3\r\nETag: \"rev2\"\r\n\r\ndef",
            b"HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 2-5/6\r\nContent-Length: 4\r\n\r\ncdef",
        ] {
            assert!(matches!(interrupted(response).await, Err(Error::NotTheFile { .. })));
        }
    }
}
