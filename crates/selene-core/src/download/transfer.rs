use std::ops::RangeInclusive;
use std::path::Path;
use std::time::Duration;

use futures_util::{StreamExt, stream::FuturesUnordered};
use reqwest::header::CONTENT_TYPE;
use reqwest::{Client, Response, StatusCode};
use sha1::{Digest, Sha1};
use sha2::Sha256;
use tokio::fs::File;
use tokio::io::AsyncWriteExt;

use super::checksum::publisher_checksum;
use super::limits::BANDWIDTH;
use super::{Download, Progress, hex};
use crate::loader::Loader;
use crate::{Error, Result, fs, http};

mod start;

// Some Maven profiles and OptiFine omit the size. Limit the decoded stream too.
const MAX_UNSIZED_FILE: u64 = 1024 * 1024 * 1024;

/// Get the installer's checksum from the publisher. Only a pinned SHA-256 lets us use a third-party
/// copy of the JAR.
pub(crate) async fn installer(
    client: &Client,
    loader: Loader,
    url: &str,
    path: &Path,
    report: impl FnMut(Progress),
) -> Result<()> {
    const MAX_INSTALLER: u64 = 32 * 1024 * 1024;
    let checksum_url = format!("{url}.sha256");
    match publisher_checksum(client, &checksum_url, 64).await {
        Ok(hash) => {
            ensure_parent(path).await?;
            Artifact::new(path, MAX_INSTALLER, &hash)
                .fetch::<Sha256>(client, &http::file_sources(url, true), report)
                .await
        }
        // Forge only lists SHA-1 for some builds, including 1.12.2-14.23.5.2864. Never fall back to
        // SHA-1 after malformed data, a transport error or a checksum mismatch.
        Err(Error::Http(err))
            if loader == Loader::Forge
                && err.status() == Some(StatusCode::NOT_FOUND)
                && err
                    .url()
                    .is_some_and(|failed| failed.as_str() == checksum_url) =>
        {
            let hash = publisher_checksum(client, &format!("{url}.sha1"), 40).await?;
            ensure_parent(path).await?;
            Artifact::new(path, MAX_INSTALLER, &hash)
                .fetch::<Sha1>(client, &[url.to_owned()], report)
                .await
        }
        Err(err) => Err(err),
    }
}

const EXTRA_SLOTS: usize = 2;
static EXTRA_REQUESTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(EXTRA_SLOTS);
const HEAD_START: Duration = Duration::from_millis(650);

/// A mirror can send headers and stall on the body. Time each network read separately so disk
/// writes and the user's speed limit don't trip the timeout.
const IDLE_BEFORE_SWITCH: Duration = Duration::from_secs(5);
// Once a restart would waste too much data, let the HTTP client resume this file.
const ESTABLISHED_TRANSFER: u64 = 1024 * 1024;

#[derive(Clone, Copy)]
enum Retry {
    Once,
    ManagedByQueue,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum RetryPriority {
    Backup,
    Preferred,
    Started,
}

#[derive(Default)]
struct Failures<'a> {
    retry: Option<(RetryPriority, &'a str, Duration)>,
    wait: Option<Duration>,
    failure: Option<Error>,
    mismatch: Option<Error>,
}

impl<'a> Failures<'a> {
    fn record(&mut self, url: &'a str, error: Error, priority: RetryPriority) -> Result<()> {
        if let Some(delay) = http::retry_delay(&error)
            && self.retry.is_none_or(|(current, _, _)| priority > current)
        {
            self.retry = Some((priority, url, delay));
        }
        match &error {
            Error::RetryAfter(delay) => self.wait = self.wait.max(Some(*delay)),
            Error::Http(err)
                if err.status().is_some_and(|s| {
                    s.is_client_error()
                        && !matches!(
                            s,
                            StatusCode::FORBIDDEN
                                | StatusCode::REQUEST_TIMEOUT
                                | StatusCode::TOO_MANY_REQUESTS
                        )
                }) =>
            {
                // A mirror may lack this file. Keep the error from the original source.
                self.failure.get_or_insert(error);
                return Ok(());
            }
            Error::Http(_) | Error::SourceStalled | Error::DownloadInterrupted { .. } => {
                http::mark_down(url);
            }
            Error::ChecksumMismatch { .. } => {
                self.mismatch = Some(error);
                return Ok(());
            }
            Error::NotTheFile { .. } => {}
            _ => return Err(error),
        }
        self.failure = Some(error);
        Ok(())
    }

    fn retry_after(&self, policy: Retry) -> Option<(&'a str, Duration)> {
        if matches!(policy, Retry::ManagedByQueue)
            || self.wait.is_some_and(|w| w > http::MAX_RETRY_WAIT)
        {
            return None;
        }
        let (_, url, delay) = self.retry?;
        Some((url, self.wait.unwrap_or_default().max(delay)))
    }

    fn error(self) -> Error {
        self.wait
            .map(Error::RetryAfter)
            .or(self.mismatch)
            .or(self.failure)
            .unwrap_or(Error::NoDownloadSources)
    }
}

pub(crate) struct Artifact<'a> {
    path: &'a Path,
    size: RangeInclusive<u64>,
    checksum: Option<&'a str>,
    sha256_pin: Option<&'a str>,
    start_idle: Option<Duration>,
}

impl<'a> Artifact<'a> {
    pub(crate) fn new(path: &'a Path, limit: u64, checksum: &'a str) -> Self {
        Self::within(path, 0..=limit, checksum)
    }

    pub(crate) fn exact(path: &'a Path, size: u64, checksum: &'a str) -> Self {
        Self::within(path, size..=size, checksum)
    }

    pub(crate) fn within(path: &'a Path, size: RangeInclusive<u64>, checksum: &'a str) -> Self {
        Self {
            path,
            size,
            checksum: Some(checksum.trim()),
            sha256_pin: None,
            start_idle: None,
        }
    }

    pub(crate) fn with_start_idle_limit(mut self, idle: Duration) -> Self {
        self.start_idle = Some(idle);
        self
    }

    pub(crate) fn pin_sha256(mut self, sha256: &'a str) -> Self {
        self.sha256_pin = Some(sha256);
        self
    }

    pub(crate) async fn fetch<D: Digest>(
        &self,
        client: &Client,
        sources: &[String],
        mut report: impl FnMut(Progress),
    ) -> Result<()> {
        let mut credited = 0;
        self.try_sources::<D>(
            client,
            sources,
            |progress| {
                if progress.bytes_done > credited || progress.bytes_done == progress.bytes_total {
                    credited = progress.bytes_done;
                    report(progress);
                }
            },
            Retry::Once,
        )
        .await
    }

    fn has_checksum<D: Digest>(&self) -> bool {
        self.checksum.is_some_and(|s| {
            s.len() == 2 * <D as Digest>::output_size() && s.bytes().all(|b| b.is_ascii_hexdigit())
        })
    }

    async fn try_sources<D: Digest>(
        &self,
        client: &Client,
        sources: &[String],
        mut report: impl FnMut(Progress),
        policy: Retry,
    ) -> Result<()> {
        let mut failures = Failures::default();
        if let [url] = sources {
            match self.transfer::<D>(client, url, &mut report).await {
                Ok(()) => return Ok(()),
                Err(err) => failures.record(url, err, RetryPriority::Preferred)?,
            }
        } else {
            let mut remaining = sources.iter().map(String::as_str).collect::<Vec<_>>();
            let mut pending = FuturesUnordered::new();
            let probe = self.has_checksum::<D>() && !BANDWIDTH.limited();
            let start = |url, another, extra| async move {
                let _slot = extra;
                (url, self.open::<D>(client, url, another, probe).await)
            };
            while !remaining.is_empty() {
                if pending.is_empty() {
                    pending.push(start(remaining[0], remaining.len() > 1, None));
                }
                // Keep the canceled source available in case the first file fails verification.
                let next = pending.len();
                let can_race = probe
                    && next <= EXTRA_SLOTS
                    && remaining
                        .get(next)
                        .is_some_and(|url| http::can_race_file(url));
                let (url, result) = tokio::select! {
                    biased;
                    Some(ready) = pending.next() => ready,
                    Ok(slot) = async {
                        tokio::time::sleep(HEAD_START).await;
                        EXTRA_REQUESTS.acquire().await
                    }, if can_race => {
                        pending.push(start(remaining[next], next + 1 < remaining.len(), Some(slot)));
                        continue;
                    }
                };
                remaining.retain(|&candidate| candidate != url);
                match result {
                    Ok(stream) => {
                        pending.clear();
                        let idle = (!remaining.is_empty()).then_some(IDLE_BEFORE_SWITCH);
                        match self.save::<D>(stream, idle, &mut report).await {
                            Ok(()) => return Ok(()),
                            Err(err) => failures.record(url, err, RetryPriority::Started)?,
                        }
                    }
                    Err(err) => {
                        let priority = if url == sources[0] {
                            RetryPriority::Preferred
                        } else {
                            RetryPriority::Backup
                        };
                        failures.record(url, err, priority)?;
                    }
                }
            }
        }
        if let Some((url, delay)) = failures.retry_after(policy) {
            tokio::time::sleep(delay).await;
            // Use a fresh connection. A retry on the same stalled connection could fail along with
            // the first request.
            let fresh = http::retry_client()?;
            match self.transfer::<D>(&fresh, url, &mut report).await {
                Err(Error::Http(_) | Error::DownloadInterrupted { .. })
                    if failures.mismatch.is_some() => {}
                result => return result,
            }
        }
        Err(failures.error())
    }

    async fn transfer<D: Digest>(
        &self,
        client: &Client,
        url: &str,
        report: &mut impl FnMut(Progress),
    ) -> Result<()> {
        let stream = self.open::<D>(client, url, false, false).await?;
        self.save::<D>(stream, None, report).await
    }
}

async fn ensure_parent(path: &Path) -> Result<()> {
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|err| Error::io(parent, err))?;
    }
    Ok(())
}

/// Keep single-source downloads like launcher updates on their original host.
pub(crate) async fn verified<D: Digest>(
    client: &Client,
    url: &str,
    expected: &str,
    limit: u64,
    path: &Path,
    mut on_bytes: impl FnMut(u64),
) -> Result<()> {
    ensure_parent(path).await?;
    Artifact::new(path, limit, expected)
        .fetch::<D>(client, &[url.to_owned()], |p| on_bytes(p.bytes_done))
        .await
}

pub(super) async fn fetch(
    client: &Client,
    download: &Download,
    mut on_bytes: impl FnMut(u64),
) -> Result<()> {
    let checksum = (!download.sha1.is_empty()).then_some(download.sha1.as_str());
    let checked = checksum
        .is_some_and(|sha1| sha1.len() == 40 && sha1.bytes().all(|b| b.is_ascii_hexdigit()));
    let sources = http::file_sources(&download.url, checked);
    let artifact = Artifact {
        path: &download.path,
        size: match download.size {
            0 => 0..=MAX_UNSIZED_FILE,
            size => size..=size,
        },
        checksum,
        sha256_pin: None,
        start_idle: None,
    };
    artifact
        .try_sources::<Sha1>(
            client,
            &sources,
            |p| on_bytes(p.bytes_done),
            Retry::ManagedByQueue,
        )
        .await
}

pub(super) fn is_page(response: &Response) -> bool {
    let Some(value) = response
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
    else {
        return false;
    };
    let kind = value.split_once(';').map_or(value, |(kind, _)| kind).trim();
    kind.eq_ignore_ascii_case("text/html") || kind.eq_ignore_ascii_case("application/xhtml+xml")
}

impl Artifact<'_> {
    async fn save<D: Digest>(
        &self,
        mut stream: start::Stream<'_>,
        idle: Option<Duration>,
        report: &mut impl FnMut(Progress),
    ) -> Result<()> {
        let Self {
            path,
            ref size,
            checksum,
            sha256_pin,
            start_idle,
        } = *self;
        let origin = stream.origin.clone();
        let invalid = |reason| Error::NotTheFile {
            url: origin.ascii_serialization(),
            reason,
        };
        let limit = *size.end();
        let total = stream.total;
        let idle = idle.or(start_idle);
        let report_bytes = |done| Progress {
            bytes_done: done,
            bytes_total: total,
            ..Progress::default()
        };
        let mut digest = checksum.map(|expected| (expected, D::new()));
        let mut pin = sha256_pin.map(|expected| (expected, Sha256::new()));
        let destination = path.to_owned();
        let staged = tokio::task::spawn_blocking(move || fs::stage_file(&destination, ".part"))
            .await
            .map_err(|err| Error::io(path, std::io::Error::other(err)))?
            .map_err(|err| Error::io(path, err))?;
        let (file, partial) = staged.into_parts();
        let mut file = File::from_std(file);
        let mut written = 0u64;
        while let Some(chunk) = stream
            .next(idle.filter(|_| written < ESTABLISHED_TRANSFER))
            .await?
        {
            written = written.saturating_add(chunk.len() as u64);
            if written > limit {
                return Err(invalid("a file larger than expected"));
            }
            BANDWIDTH.throttle(chunk.len()).await;
            if let Some((_, hasher)) = &mut digest {
                hasher.update(&chunk);
            }
            if let Some((_, hasher)) = &mut pin {
                hasher.update(&chunk);
            }
            file.write_all(&chunk)
                .await
                .map_err(|err| Error::io(path, err))?;
            if total == 0 || written < total {
                report(report_bytes(written));
            }
        }
        if !size.contains(&written) {
            return Err(invalid("a file of the wrong size"));
        }
        if written == 0 && checksum.is_none() {
            return Err(invalid("nothing"));
        }
        verify(digest, &origin)?;
        verify(pin, &origin)?;
        file.flush().await.map_err(|err| Error::io(path, err))?;
        drop(file);
        fs::replace_staged(partial, path).await?;
        if total != 0 {
            report(report_bytes(written));
        }
        Ok(())
    }
}

fn verify<D: Digest>(digest: Option<(&str, D)>, origin: &url::Origin) -> Result<()> {
    if let Some((expected, hasher)) = digest {
        let actual = hex(&hasher.finalize());
        if !actual.eq_ignore_ascii_case(expected) {
            return Err(Error::ChecksumMismatch {
                url: origin.ascii_serialization(),
                expected: expected.to_owned(),
                actual,
            });
        }
    }
    Ok(())
}
