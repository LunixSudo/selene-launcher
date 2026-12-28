use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use futures_util::{StreamExt, TryStreamExt, stream};
use reqwest::{Client, StatusCode};
use sha1::{Digest, Sha1};
use tokio::fs;
use tokio::sync::Notify;

use crate::{Error, Result};

pub(crate) mod catalog;
mod checksum;
pub use catalog::CatalogTransfers;

// Shared by the foreground writer, read-ahead tasks, and the instance and server queues.
static CATALOG_SLOTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(3);
mod limits;
mod transfer;

pub(crate) use checksum::publisher_checksum;
use limits::{BANDWIDTH, CONNECTIONS};
use transfer::fetch;
pub(crate) use transfer::{Artifact, installer, verified};

const MAX_ATTEMPTS: u32 = 3;
const RETRY_DELAY: Duration = Duration::from_secs(1);
const HASH_BUFFER_SIZE: usize = 256 * 1024;
/// File checks only read from disk, so we can run more checks than downloads at once.
const HASH_CONCURRENCY: usize = 16;

#[derive(Debug, Clone)]
pub struct Download {
    pub url: String,
    pub path: PathBuf,
    pub sha1: String,
    pub size: u64,
}

impl Download {
    pub(crate) fn insert_unique(self, files: &mut BTreeMap<PathBuf, Self>) -> Result<()> {
        use std::collections::btree_map::Entry;
        match files.entry(self.path.clone()) {
            Entry::Vacant(slot) => {
                slot.insert(self);
            }
            Entry::Occupied(slot) => {
                let other = slot.get();
                if self.size != other.size
                    || !self.sha1.eq_ignore_ascii_case(&other.sha1)
                    || (self.sha1.is_empty() && self.url != other.url)
                {
                    return Err(Error::ContentChanged);
                }
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Progress {
    pub bytes_done: u64,
    pub bytes_total: u64,
    pub files_done: usize,
    pub files_total: usize,
}

impl Progress {
    pub fn percent(self) -> u8 {
        let (done, total) = if self.bytes_total > 0 {
            (u128::from(self.bytes_done), u128::from(self.bytes_total))
        } else {
            (self.files_done as u128, self.files_total as u128)
        };
        if total == 0 {
            return 0;
        }
        // Reserve the last percent for libraries without a published size.
        let limit = if self.files_done < self.files_total {
            99
        } else {
            100
        };
        u8::try_from((done.min(total) * 100) / total)
            .unwrap_or(100)
            .min(limit)
    }
}

/// Limit background connections to leave bandwidth for other downloads on slow networks.
const BACKGROUND_CONCURRENCY: usize = 4;
/// Use even fewer connections during gameplay to reduce the impact on ping and frame rate.
const IN_GAME_CONCURRENCY: usize = 2;
static IN_GAME: AtomicBool = AtomicBool::new(false);

/// Tells background downloads when a game is running.
pub fn set_in_game(in_game: bool) {
    IN_GAME.store(in_game, Ordering::Relaxed);
}

/// Game and add-on downloads in any instance take priority over idle work.
static BUSY: Activity = Activity::new();
/// The player is waiting for a launch, a pack or an add-on. Pause background instance downloads
/// between files.
static ASKED: Activity = Activity::new();

#[derive(Clone, Copy, PartialEq, Eq)]
enum Priority {
    /// Preloads files like Java runtimes while idle. Pauses between files while other downloads
    /// run.
    Idle,
    /// Prepares an instance alongside other background jobs. Pauses between files for player
    /// requests and uses fewer connections while a game runs.
    Alongside,
}

tokio::task_local! {
    static PRIORITY: Priority;
}

/// Runs `future` and pauses between files while any instance is downloading.
pub async fn in_background<F: Future>(future: F) -> F::Output {
    PRIORITY.scope(Priority::Idle, future).await
}

/// Runs `future` alongside other instance downloads without waiting for them.
pub async fn alongside<F: Future>(future: F) -> F::Output {
    PRIORITY.scope(Priority::Alongside, future).await
}

fn priority() -> Option<Priority> {
    PRIORITY.try_with(|priority| *priority).ok()
}

struct Activity {
    running: AtomicUsize,
    done: Notify,
}

impl Activity {
    const fn new() -> Self {
        Self {
            running: AtomicUsize::new(0),
            done: Notify::const_new(),
        }
    }

    fn start(&'static self) -> ActivityGuard {
        self.running.fetch_add(1, Ordering::AcqRel);
        ActivityGuard(self)
    }

    async fn wait_until_done(&self) {
        loop {
            let done = self.done.notified();
            if self.running.load(Ordering::Acquire) == 0 {
                return;
            }
            done.await;
        }
    }
}

struct ActivityGuard(&'static Activity);

impl Drop for ActivityGuard {
    fn drop(&mut self) {
        if self.0.running.fetch_sub(1, Ordering::AcqRel) == 1 {
            self.0.done.notify_waiters();
        }
    }
}

/// Limits concurrent downloads and transfer speed on slow or metered connections.
pub fn set_limits(max_parallel: Option<usize>, bytes_per_second: Option<u64>) {
    CONNECTIONS.set_limit(max_parallel);
    BANDWIDTH.set_limit(bytes_per_second);
}

/// Downloads every file that is missing or fails its checksum.
///
/// Skips files with a matching SHA-1. After an interruption, running this again only downloads
/// what's left.
pub async fn download_all<F>(
    client: &Client,
    downloads: Vec<Download>,
    concurrency: usize,
    on_progress: F,
) -> Result<()>
where
    F: Fn(Progress) + Sync,
{
    run(
        client,
        downloads,
        concurrency,
        Check::Hash,
        on_progress,
        Scope::All,
    )
    .await
    .map(drop)
}

/// Check the installed files as usual. Stage replacements outside the running game.
pub(crate) async fn stage_downloads(
    client: &Client,
    downloads: Vec<Download>,
    concurrency: usize,
    stage: &Path,
    on_progress: impl Fn(Progress) + Sync,
) -> Result<Vec<(PathBuf, PathBuf)>> {
    run(
        client,
        downloads,
        concurrency,
        Check::Hash,
        on_progress,
        Scope::Stage(stage),
    )
    .await
}

/// Lists files that need downloading. Accepts matching sizes without hashing.
///
/// Only use this for files whose paths change with their contents, like hashed assets and versioned
/// libraries. Downloads keep a temporary name until the checksum passes, so a partial file can't
/// look complete here.
pub async fn download_missing<F>(
    client: &Client,
    downloads: Vec<Download>,
    concurrency: usize,
    on_progress: F,
) -> Result<()>
where
    F: Fn(Progress) + Sync,
{
    install_files(client, downloads, concurrency, Check::Size, on_progress).await
}

pub(crate) async fn install_files(
    client: &Client,
    downloads: Vec<Download>,
    concurrency: usize,
    check: Check,
    on_progress: impl Fn(Progress) + Sync,
) -> Result<()> {
    run(
        client,
        downloads,
        concurrency,
        check,
        on_progress,
        Scope::Transfers,
    )
    .await
    .map(drop)
}

#[derive(Clone, Copy)]
pub(crate) enum Check {
    Hash,
    Size,
}

fn check_batch(batch: Vec<Download>, check: Check) -> Vec<(Download, bool)> {
    let mut buffer = Vec::new();
    batch
        .into_iter()
        .map(|download| {
            let present = if download.sha1.is_empty()
                || (matches!(check, Check::Size) && download.size > 0)
            {
                std::fs::metadata(&download.path)
                    .is_ok_and(|metadata| matches_size(&metadata, download.size))
            } else {
                hash_file(&download.path, &mut buffer)
                    .is_ok_and(|hash| hash.eq_ignore_ascii_case(&download.sha1))
            };
            (download, present)
        })
        .collect()
}

struct Transfers<'a, F> {
    state: std::sync::Mutex<(Progress, Option<std::time::Instant>)>,
    report: &'a F,
}

impl<'a, F: Fn(Progress)> Transfers<'a, F> {
    fn new(files: &[Download], report: &'a F) -> Self {
        let bytes_total = files
            .iter()
            .try_fold(0u64, |sum, file| {
                (file.size > 0).then(|| sum.saturating_add(file.size))
            })
            .unwrap_or_default();
        let initial = Progress {
            files_total: files.len(),
            bytes_total,
            ..Progress::default()
        };
        report(initial);
        Self {
            state: std::sync::Mutex::new((initial, None)),
            report,
        }
    }

    fn advance(&self, bytes: u64, completed: bool) {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let (progress, last) = &mut *state;
        progress.bytes_done = progress.bytes_done.saturating_add(bytes);
        if completed {
            progress.files_done += 1;
        } else if last.is_some_and(|time| time.elapsed() < Duration::from_millis(150)) {
            return;
        }
        *last = Some(std::time::Instant::now());
        let snapshot = *progress;
        drop(state);
        (self.report)(snapshot);
    }

    fn file(&self) -> impl FnMut(u64) + '_ {
        let mut previous = 0;
        unique_bytes(move |done| {
            self.advance(done - previous, false);
            previous = done;
        })
    }
}

/// Each source and retry starts at zero. Only count bytes we haven't reported for this file.
fn unique_bytes(mut report: impl FnMut(u64)) -> impl FnMut(u64) {
    let mut high_water = 0;
    move |done| {
        if done > high_water {
            high_water = done;
            report(done);
        }
    }
}

#[derive(Clone, Copy)]
enum Scope<'a> {
    All,
    Catalog,
    Stage(&'a Path),
    Transfers,
}

async fn run<F>(
    client: &Client,
    downloads: Vec<Download>,
    concurrency: usize,
    check: Check,
    on_progress: F,
    scope: Scope<'_>,
) -> Result<Vec<(PathBuf, PathBuf)>>
where
    F: Fn(Progress) + Sync,
{
    let mut downloads = downloads;
    {
        let mut seen = HashSet::with_capacity(downloads.len());
        downloads.retain(|download| seen.insert(download.path.clone()));
    }
    let priority = priority();
    let _busy = (priority != Some(Priority::Idle)).then(|| BUSY.start());
    let _asked = priority.is_none().then(|| ASKED.start());

    // Count cached files before the first progress event. Keep only missing files in memory.
    let mut progress = Progress {
        files_total: downloads.len(),
        ..Progress::default()
    };
    let mut missing = Vec::new();
    let mut moves = Vec::new();
    // Keep small checks parallel. Batch large asset indexes to cut down on trips to the blocking
    // pool.
    let batch_size = (downloads.len() / (2 * HASH_CONCURRENCY)).clamp(1, 32);
    let mut checked = stream::iter(downloads)
        .chunks(batch_size)
        .map(|batch| tokio::task::spawn_blocking(move || check_batch(batch, check)))
        .buffer_unordered(HASH_CONCURRENCY);
    while let Some(batch) = checked.next().await {
        let batch = batch.map_err(|err| Error::io("cache", std::io::Error::other(err)))?;
        for (mut download, present) in batch {
            progress.bytes_total = progress.bytes_total.saturating_add(download.size);
            if present {
                progress.bytes_done = progress.bytes_done.saturating_add(download.size);
                progress.files_done += 1;
            } else {
                if let Scope::Stage(stage) = scope {
                    let temporary = stage.join(format!("download-{}", moves.len()));
                    let destination = std::mem::replace(&mut download.path, temporary.clone());
                    moves.push((temporary, destination));
                }
                missing.push(download);
            }
        }
    }
    if !matches!(scope, Scope::Transfers) && progress.files_done > 0 {
        on_progress(progress);
    }
    if missing.is_empty() {
        return Ok(moves);
    }
    let transfers =
        matches!(scope, Scope::Transfers).then(|| Transfers::new(&missing, &on_progress));
    if !matches!(scope, Scope::Stage(_)) {
        create_directories(&missing).await?;
    }
    let transfers = transfers.as_ref();
    let mut pending = stream::iter(missing)
        .map(|download| async move {
            match priority {
                Some(Priority::Idle) => BUSY.wait_until_done().await,
                Some(Priority::Alongside) => ASKED.wait_until_done().await,
                None => {}
            }
            let _slot = if matches!(scope, Scope::Catalog) {
                Some(
                    CATALOG_SLOTS
                        .acquire()
                        .await
                        .expect("catalog semaphore stays open"),
                )
            } else {
                None
            };
            if let Some(transfers) = transfers {
                fetch_with_retry(client, &download, transfers.file()).await?;
            } else {
                fetch_with_retry(client, &download, |_| {}).await?;
            }
            Ok::<_, Error>(download.size)
        })
        .buffer_unordered(parallel(concurrency, priority));
    while let Some(size) = pending.try_next().await? {
        if let Some(transfers) = transfers {
            transfers.advance(0, true);
            continue;
        }
        progress.bytes_done = progress.bytes_done.saturating_add(size);
        progress.files_done += 1;
        on_progress(progress);
    }
    Ok(moves)
}

// Create staging directories up front so late workers can't recreate them after cancellation.
async fn create_directories(files: &[Download]) -> Result<()> {
    let parents: HashSet<_> = files
        .iter()
        .filter_map(|file| file.path.parent().map(Path::to_owned))
        .collect();
    tokio::task::spawn_blocking(move || {
        for dir in parents {
            std::fs::create_dir_all(&dir).map_err(|err| Error::io(dir, err))?;
        }
        Ok(())
    })
    .await
    .map_err(|err| Error::io("downloads", std::io::Error::other(err)))?
}

fn parallel(concurrency: usize, priority: Option<Priority>) -> usize {
    let in_game = IN_GAME.load(Ordering::Relaxed);
    let concurrency = match priority {
        Some(_) if in_game => concurrency.min(IN_GAME_CONCURRENCY),
        Some(Priority::Idle) => concurrency.min(BACKGROUND_CONCURRENCY),
        _ => concurrency,
    };
    concurrency.max(1)
}

fn matches_size(metadata: &std::fs::Metadata, size: u64) -> bool {
    metadata.is_file() && metadata.len() > 0 && (size == 0 || metadata.len() == size)
}

/// Without a checksum, reject empty files.
pub async fn is_valid(path: &Path, expected_sha1: &str) -> bool {
    if expected_sha1.is_empty() {
        return fs::metadata(path)
            .await
            .is_ok_and(|metadata| matches_size(&metadata, 0));
    }
    match sha1_file(path).await {
        Ok(actual) => actual.eq_ignore_ascii_case(expected_sha1),
        Err(_) => false,
    }
}

/// Hash the file with synchronous reads on one blocking thread. Async reads would send each chunk
/// through the blocking pool separately, slowing down large folder checks.
pub async fn sha1_file(path: &Path) -> Result<String> {
    let owned = path.to_owned();
    tokio::task::spawn_blocking(move || hash_file(&owned, &mut Vec::new()))
        .await
        .map_err(|err| Error::io(path, std::io::Error::other(err)))?
}

pub(crate) fn hash_file(path: &Path, buffer: &mut Vec<u8>) -> Result<String> {
    let file = std::fs::File::open(path).map_err(|err| Error::io(path, err))?;
    buffer.resize(HASH_BUFFER_SIZE, 0);
    hash_reader::<Sha1>(file, buffer).map_err(|e| Error::io(path, e))
}

fn hash_reader<D: Digest>(
    mut reader: impl std::io::Read,
    buffer: &mut [u8],
) -> std::io::Result<String> {
    let mut hasher = D::new();
    loop {
        let read = reader.read(buffer)?;
        if read == 0 {
            return Ok(hex(&hasher.finalize()));
        }
        hasher.update(&buffer[..read]);
    }
}

/// Read at most one byte past the expected end, even if the file grows during the check.
pub(crate) async fn matches_sha256(path: &Path, size: u64, expected: &str) -> Result<bool> {
    use std::io::Read;

    let owned = path.to_owned();
    let (remaining, digest) = tokio::task::spawn_blocking(move || {
        let file = std::fs::File::open(&owned)?;
        let mut reader = file.take(size.saturating_add(1));
        let capacity = usize::try_from(size).unwrap_or(HASH_BUFFER_SIZE);
        let mut buffer = vec![0; capacity.clamp(1, HASH_BUFFER_SIZE)];
        let digest = hash_reader::<sha2::Sha256>(&mut reader, &mut buffer)?;
        Ok::<_, std::io::Error>((reader.limit(), digest))
    })
    .await
    .map_err(|err| Error::io(path, std::io::Error::other(err)))?
    .map_err(|err| Error::io(path, err))?;
    Ok(remaining == 1 && digest.eq_ignore_ascii_case(expected))
}

pub fn sha1_bytes(bytes: &[u8]) -> String {
    hex(&Sha1::digest(bytes))
}

/// Download one foreground artifact into an empty staging directory.
pub(crate) async fn download_single(
    client: &Client,
    download: &Download,
    on_bytes: impl Fn(u64),
) -> Result<()> {
    let _busy = BUSY.start();
    let _asked = ASKED.start();
    fetch_with_retry(client, download, unique_bytes(on_bytes)).await
}

async fn fetch_with_retry(
    client: &Client,
    download: &Download,
    mut report: impl FnMut(u64),
) -> Result<()> {
    let mut attempt = 1;
    let mut recovery = None;
    loop {
        let result = if let Some(recovery) = &recovery {
            fetch(recovery, download, &mut report).await
        } else {
            fetch(client, download, &mut report).await
        };
        match result {
            Err(err) if attempt < MAX_ATTEMPTS && is_retryable(&err) => {
                if recovery.is_none() {
                    let pinned_quilt =
                        !download.sha1.is_empty() && crate::http::quilt_library(&download.url);
                    match &err {
                        Error::Http(_)
                        | Error::SourceStalled
                        | Error::DownloadInterrupted { .. }
                            if pinned_quilt =>
                        {
                            recovery = Some(crate::http::recovery_client()?);
                        }
                        Error::Http(source) | Error::DownloadInterrupted { source, .. }
                            if source.is_decode() || source.is_body() || source.is_timeout() =>
                        {
                            recovery = Some(crate::http::retry_client()?);
                        }
                        _ => {}
                    }
                }
                let delay = match err {
                    Error::RetryAfter(delay) => delay,
                    _ => RETRY_DELAY * 2u32.pow(attempt - 1),
                };
                tokio::time::sleep(delay).await;
                attempt += 1;
            }
            result => return result,
        }
    }
}

fn is_retryable(err: &Error) -> bool {
    match err {
        Error::RetryAfter(delay) => *delay <= crate::http::MAX_RETRY_WAIT,
        Error::DownloadInterrupted { exhausted, .. } => !exhausted,
        Error::Http(err) => err.status().is_none_or(|status| {
            status.is_server_error()
                || status == StatusCode::REQUEST_TIMEOUT
                || status == StatusCode::TOO_MANY_REQUESTS
        }),
        Error::SourceStalled | Error::ChecksumMismatch { .. } | Error::NotTheFile { .. } => true,
        _ => false,
    }
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;

    bytes
        .iter()
        .fold(String::with_capacity(bytes.len() * 2), |mut out, byte| {
            let _ = write!(out, "{byte:02x}");
            out
        })
}

#[cfg(test)]
mod tests {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    use super::*;

    #[test]
    fn download_progress_counts_unknown_sizes_and_waits_for_the_last_file() {
        let some = Progress {
            files_done: 3,
            files_total: 4,
            ..Progress::default()
        };
        assert_eq!(some.percent(), 75);
        let known = Progress {
            bytes_done: 120,
            bytes_total: 120,
            ..some
        };
        assert_eq!(known.percent(), 99);
        assert_eq!(
            Progress {
                files_done: 4,
                ..known
            }
            .percent(),
            100
        );
        assert_eq!(Progress::default().percent(), 0);
    }

    #[test]
    fn progress_accepts_large_totals_and_an_overestimate() {
        let large = Progress {
            bytes_done: u64::MAX - 1,
            bytes_total: u64::MAX,
            ..Progress::default()
        };
        assert_eq!(large.percent(), 99);
        let excess = Progress {
            bytes_done: 120,
            bytes_total: 110,
            ..Progress::default()
        };
        assert_eq!(excess.percent(), 100);
    }

    /// Returns `response` on every connection to simulate a blocked or broken host.
    async fn serve(response: &'static [u8]) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let mut request = [0; 1024];
                let _ = stream.read(&mut request).await;
                let _ = stream.write_all(response).await;
            }
        });
        format!("http://{address}/file.jar")
    }

    #[tokio::test]
    async fn a_broken_encoding_gets_one_uncompressed_file_retry() {
        let client = Client::builder().no_proxy().build().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("file.jar");
        for (encoding, queued) in [
            (
                "HTTP/1.1 200 OK\r\nContent-Encoding: gzip\r\nContent-Length: 3\r\n\r\nbad",
                false,
            ),
            (
                "HTTP/1.1 200 OK\r\nContent-Encoding: br\r\nContent-Length: 5\r\n\r\nbad",
                true,
            ),
        ] {
            let url = crate::test_http::retry_identity(encoding, b"abc").await;
            if queued {
                let download = Download {
                    url,
                    path: path.clone(),
                    sha1: ABC_SHA1.to_owned(),
                    size: 3,
                };
                fetch_with_retry(&client, &download, |_| {}).await.unwrap();
            } else {
                Artifact::exact(&path, 3, ABC_SHA1)
                    .fetch::<Sha1>(&client, &[url], |_| {})
                    .await
                    .unwrap();
            }
            assert_eq!(fs::read(&path).await.unwrap(), b"abc");
            fs::remove_file(&path).await.unwrap();
        }
    }

    #[tokio::test]
    async fn a_broken_encoding_on_a_pinned_single_origin_download() {
        let client = Client::builder().no_proxy().build().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("verified");
        let url = crate::test_http::retry_identity(
            "HTTP/1.1 200 OK\r\nContent-Encoding: br\r\nContent-Length: 3\r\n\r\nbad",
            b"abc",
        )
        .await;
        verified::<Sha1>(&client, &url, ABC_SHA1, 3, &path, |_| {})
            .await
            .unwrap();
        assert_eq!(fs::read(path).await.unwrap(), b"abc");
    }

    #[tokio::test]
    async fn installer_checks_the_published_digest_before_replacing_a_jar() {
        use crate::loader::Loader;
        let checksum = format!(
            "{}  file.jar\r\n",
            hex(&sha2::Sha256::digest(b"abc")).to_uppercase()
        );
        let large = format!("{checksum}{}", " ".repeat(4096));
        let base = crate::test_http::serve(&[
            ("/valid.jar.sha256", checksum.as_bytes()),
            ("/valid.jar", b"abc"),
            ("/bad.jar.sha256", checksum.as_bytes()),
            ("/bad.jar", b"other"),
            ("/missing.jar", b"abc"),
            ("/legacy.jar", b"abc"),
            ("/legacy.jar.sha1", ABC_SHA1.as_bytes()),
            ("/bad.jar.sha1", sha1_bytes(b"other").as_bytes()),
            ("/malformed.jar", b"abc"),
            ("/malformed.jar.sha1", ABC_SHA1.as_bytes()),
            ("/html.jar.sha256", b"<html>not available</html>"),
            ("/malformed.jar.sha256", &[b'g'; 64]),
            ("/long.jar.sha256", large.as_bytes()),
        ])
        .await;
        let client = Client::builder().no_proxy().build().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("installer.jar");
        fs::write(&path, b"old").await.unwrap();
        for name in ["html", "malformed", "long", "bad", "missing"] {
            let result = installer(
                &client,
                Loader::Forge,
                &format!("{base}/{name}.jar"),
                &path,
                |_| {},
            )
            .await;
            match name {
                "missing" => assert!(matches!(result, Err(Error::Http(_)))),
                "bad" => assert!(matches!(result, Err(Error::ChecksumMismatch { .. }))),
                _ => assert!(matches!(result, Err(Error::NotTheFile { .. }))),
            }
            assert_eq!(fs::read(&path).await.unwrap(), b"old");
        }
        let legacy = format!("{base}/legacy.jar");
        assert!(
            installer(&client, Loader::NeoForge, &legacy, &path, |_| {})
                .await
                .is_err()
        );
        assert_eq!(fs::read(&path).await.unwrap(), b"old");
        installer(&client, Loader::Forge, &legacy, &path, |_| {})
            .await
            .unwrap();
        assert_eq!(fs::read(&path).await.unwrap(), b"abc");
        fs::remove_file(&path).await.unwrap();
        installer(
            &client,
            Loader::NeoForge,
            &format!("{base}/valid.jar"),
            &path,
            |_| {},
        )
        .await
        .unwrap();
        assert_eq!(fs::read(&path).await.unwrap(), b"abc");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
        let fresh = dir.path().join(".installers/forge.jar");
        installer(
            &client,
            Loader::Forge,
            &format!("{base}/valid.jar"),
            &fresh,
            |_| {},
        )
        .await
        .unwrap();
        assert_eq!(fs::read(fresh).await.unwrap(), b"abc");
    }

    #[tokio::test]
    #[ignore = "Downloads a Forge installer without running it"]
    async fn live_forge_download() {
        let client = crate::http::client().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let start = std::time::Instant::now();
        let mut first = None;
        let url = concat!(
            "https://maven.minecraftforge.net/net/minecraftforge/forge/1.21.4-54.1.22/",
            "forge-1.21.4-54.1.22-installer.jar"
        );
        installer(
            &client,
            crate::loader::Loader::Forge,
            url,
            &dir.path().join("forge.jar"),
            |_| {
                first.get_or_insert_with(|| start.elapsed());
            },
        )
        .await
        .unwrap();
        eprintln!(
            "Forge first progress {:?}, verified {:?}",
            first.unwrap(),
            start.elapsed()
        );
    }

    async fn stalled_source(prefix: Option<usize>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            assert!(socket.read(&mut [0; 1024]).await.unwrap() > 0);
            if let Some(size) = prefix {
                socket
                    .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 65536\r\n\r\n")
                    .await
                    .unwrap();
                socket.write_all(&vec![7; size]).await.unwrap();
            }
            let _ = socket.read(&mut [0; 1]).await;
        });
        format!("http://{addr}/file.jar")
    }

    #[tokio::test]
    async fn a_stalled_start_does_not_cost_an_entire_timeout_per_host() {
        let dir = tempfile::tempdir().unwrap();
        let client = Client::builder().no_proxy().build().unwrap();
        let data = vec![7; 65_536];
        let hash = sha1_bytes(&data);
        let copy = crate::test_http::serve(&[("/copy", &data)]).await;
        let mut times = Vec::new();
        for (case, prefix) in [
            ("silence", None),
            ("headers", Some(0)),
            ("partial", Some(23_552)),
        ] {
            let path = dir.path().join(case);
            let mut sources = vec![stalled_source(prefix).await];
            if prefix.is_none() {
                sources.push(stalled_source(None).await);
            }
            sources.push(format!("{copy}/copy"));
            let mut progress = Vec::new();
            let start = std::time::Instant::now();
            Artifact::exact(&path, data.len() as u64, &hash)
                .fetch::<Sha1>(&client, &sources, |p| progress.push(p.bytes_done))
                .await
                .unwrap();
            let elapsed = start.elapsed();
            eprintln!("{case}: {elapsed:?}");
            times.push(elapsed);
            assert!(progress.windows(2).all(|p| p[0] < p[1]));
            assert_eq!(progress.last(), Some(&(data.len() as u64)));
            assert_eq!(fs::read(path).await.unwrap(), data);
        }
        assert!(
            times.iter().all(|&d| d < Duration::from_secs(4)),
            "{times:?}"
        );
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 3);
    }

    #[tokio::test]
    async fn a_vendor_stalling_after_a_short_prefix_gets_one_bounded_retry() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("runtime.zip");
        fs::write(&path, b"saved").await.unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/runtime.zip", listener.local_addr().unwrap());
        let task = tokio::spawn(async move {
            for _ in 0..2 {
                let (mut socket, _) = listener.accept().await.unwrap();
                assert!(socket.read(&mut [0; 1024]).await.unwrap() > 0);
                socket
                    .write_all(
                        b"HTTP/1.1 200 OK\r\nContent-Length: 65536\r\nAccept-Ranges: bytes\r\n\r\n",
                    )
                    .await
                    .unwrap();
                socket.write_all(&vec![7; 23_552]).await.unwrap();
                assert!(matches!(socket.read(&mut [0; 1]).await, Ok(0) | Err(_)));
            }
        });
        let client = Client::builder().no_proxy().build().unwrap();
        let mut bytes = 0;
        tokio::time::timeout(Duration::from_secs(4), async {
            let hash = sha1_bytes(&vec![7; 65_536]);
            let result = Artifact::exact(&path, 65_536, &hash)
                .with_start_idle_limit(Duration::from_millis(300))
                .fetch::<Sha1>(&client, &[url], |p| bytes = p.bytes_done)
                .await;
            assert!(matches!(result, Err(Error::SourceStalled)));
            task.await.unwrap();
        })
        .await
        .unwrap();
        assert_eq!(bytes, 23_552);
        assert_eq!(fs::read(path).await.unwrap(), b"saved");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[tokio::test]
    async fn a_fast_origin_does_not_contact_a_copy() {
        let dir = tempfile::tempdir().unwrap();
        let client = Client::builder().no_proxy().build().unwrap();
        let primary = crate::test_http::serve(&[("/file", b"abc")]).await;
        let copy = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let sources = [
            format!("{primary}/file"),
            format!("http://{}/copy", copy.local_addr().unwrap()),
        ];
        Artifact::exact(&dir.path().join("file"), 3, ABC_SHA1)
            .fetch::<Sha1>(&client, &sources, |_| {})
            .await
            .unwrap();
        assert!(futures_util::poll!(Box::pin(copy.accept())).is_pending());
    }

    #[tokio::test]
    async fn a_missing_copy_does_not_cancel_the_original_request() {
        let origin = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let copy = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let sources = [
            format!("http://{}/file", origin.local_addr().unwrap()),
            format!("http://{}/file", copy.local_addr().unwrap()),
        ];
        let task = tokio::spawn(async move {
            let (mut original, _) = origin.accept().await.unwrap();
            assert!(original.read(&mut [0; 1024]).await.unwrap() > 0);
            let (mut backup, _) = copy.accept().await.unwrap();
            assert!(backup.read(&mut [0; 1024]).await.unwrap() > 0);
            backup
                .write_all(b"HTTP/1.1 404 Missing\r\nContent-Length: 0\r\n\r\n")
                .await
                .unwrap();
            drop(backup);
            // Give the original host time to open a cold connection. It may be the only one that
            // works.
            tokio::time::sleep(Duration::from_millis(1_550)).await;
            original
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\n\r\nabc")
                .await
                .unwrap();
        });
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("file");
        let client = Client::builder().no_proxy().build().unwrap();
        tokio::time::timeout(Duration::from_secs(5), async {
            Artifact::exact(&path, 3, ABC_SHA1)
                .fetch::<Sha1>(&client, &sources, |_| {})
                .await
                .unwrap();
            task.await.unwrap();
        })
        .await
        .unwrap();
        assert_eq!(fs::read(path).await.unwrap(), b"abc");
    }

    #[tokio::test]
    async fn cancelling_the_start_closes_both_requests_without_staging_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("file.jar");
        fs::write(&path, b"saved").await.unwrap();
        let primary = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let copy = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let sources = [
            format!("http://{}/file", primary.local_addr().unwrap()),
            format!("http://{}/copy", copy.local_addr().unwrap()),
        ];
        let client = Client::builder().no_proxy().build().unwrap();
        let file = Artifact::exact(&path, 3, ABC_SHA1);
        let mut download = Box::pin(file.fetch::<Sha1>(&client, &sources, |_| panic!()));
        let requests = async {
            let (mut first, _) = primary.accept().await.unwrap();
            assert!(first.read(&mut [0; 1024]).await.unwrap() > 0);
            let (mut second, _) = copy.accept().await.unwrap();
            assert!(second.read(&mut [0; 1024]).await.unwrap() > 0);
            [first, second]
        };
        let sockets = tokio::select! {
            result = &mut download => panic!("unexpected completion: {result:?}"),
            result = tokio::time::timeout(Duration::from_secs(5), requests) => result.unwrap(),
        };
        drop(download);
        for mut socket in sockets {
            let mut buf = [0; 1];
            let eof = tokio::time::timeout(Duration::from_secs(2), socket.read(&mut buf))
                .await
                .unwrap();
            assert!(matches!(eof, Ok(0) | Err(_)));
        }
        assert_eq!(fs::read(path).await.unwrap(), b"saved");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[tokio::test]
    async fn a_bad_winner_does_not_discard_the_cancelled_source() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("file.jar");
        fs::write(&path, b"old").await.unwrap();
        let origin = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let bad = crate::test_http::serve(&[("/copy", b"xyz")]).await;
        let sources = [
            format!("http://{}/file", origin.local_addr().unwrap()),
            format!("{bad}/copy"),
        ];
        let task = tokio::spawn(async move {
            let (mut original, _) = origin.accept().await.unwrap();
            assert!(original.read(&mut [0; 1024]).await.unwrap() > 0);
            let (mut restarted, _) = origin.accept().await.unwrap();
            assert!(restarted.read(&mut [0; 1024]).await.unwrap() > 0);
            restarted
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\n\r\nabc")
                .await
                .unwrap();
        });
        let client = Client::builder().no_proxy().build().unwrap();
        let mut completed = Vec::new();
        tokio::time::timeout(Duration::from_secs(5), async {
            Artifact::exact(&path, 3, ABC_SHA1)
                .fetch::<Sha1>(&client, &sources, |p| completed.push(p.bytes_done))
                .await
                .unwrap();
            task.await.unwrap();
        })
        .await
        .unwrap();
        assert_eq!(completed, [3]);
        assert_eq!(fs::read(path).await.unwrap(), b"abc");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[tokio::test]
    async fn switches_after_a_successful_header_and_stalled_body() {
        let first = stalled_source(Some(32_768)).await;
        let data = vec![7; 65_536];
        let copy = crate::test_http::serve(&[("/copy", &data)]).await;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("file.jar");
        fs::write(&path, b"saved").await.unwrap();
        let client = Client::builder().no_proxy().build().unwrap();
        let digest = sha1_bytes(&data);
        let mut progress = Vec::new();
        let sources = [first, format!("{copy}/copy")];
        tokio::time::timeout(
            Duration::from_secs(10),
            Artifact::new(&path, 65_536, &digest).fetch::<Sha1>(&client, &sources, |p| {
                assert_eq!(p.bytes_total, 65_536);
                if p.percent() == 100 {
                    assert_eq!(std::fs::read(&path).unwrap(), data);
                } else {
                    assert_eq!(std::fs::read(&path).unwrap(), b"saved");
                }
                progress.push(p.bytes_done);
            }),
        )
        .await
        .unwrap()
        .unwrap();
        assert!(progress.contains(&32_768));
        assert_eq!(progress.last(), Some(&65_536));
        assert!(progress.windows(2).all(|p| p[0] < p[1]));
        assert_eq!(fs::read(&path).await.unwrap(), data);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[tokio::test]
    async fn a_pause_in_an_established_download_does_not_restart_the_file() {
        let data = vec![7; 1024 * 1024 + 1];
        let digest = sha1_bytes(&data);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("archive.jar");
        let primary = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let copy = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let sources = [
            format!("http://{}/file", primary.local_addr().unwrap()),
            format!("http://{}/copy", copy.local_addr().unwrap()),
        ];
        let task = tokio::spawn(async move {
            let (mut original, _) = primary.accept().await.unwrap();
            assert!(original.read(&mut [0; 1024]).await.unwrap() > 0);
            original
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 1048577\r\n\r\n")
                .await
                .unwrap();
            original.write_all(&vec![7; 1024 * 1024]).await.unwrap();
            tokio::time::sleep(Duration::from_millis(5_500)).await;
            original.write_all(&[7]).await.unwrap();
        });
        let client = Client::builder().no_proxy().build().unwrap();
        tokio::time::timeout(Duration::from_secs(10), async {
            Artifact::exact(&path, data.len() as u64, &digest)
                .fetch::<Sha1>(&client, &sources, |_| {})
                .await
                .unwrap();
            task.await.unwrap();
        })
        .await
        .unwrap();
        assert!(futures_util::poll!(Box::pin(copy.accept())).is_pending());
        assert_eq!(fs::read(path).await.unwrap(), data);
    }

    #[tokio::test]
    async fn a_bad_copy_cannot_replace_the_file_or_inflate_progress() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("file.jar");
        fs::write(&path, b"saved").await.unwrap();
        let client = Client::builder().no_proxy().build().unwrap();
        let files = crate::test_http::serve(&[("/bad", b"xyz"), ("/good", b"abc")]).await;
        let mut sources = vec![
            format!("{files}/missing"),
            serve(b"HTTP/1.1 478 Unavailable\r\nContent-Length: 0\r\n\r\n").await,
            serve(b"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: 3\r\n\r\nabc")
                .await,
            serve(b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\n\r\nab").await,
            format!("{files}/bad"),
        ];
        let artifact = Artifact::new(&path, 3, ABC_SHA1);
        let result = artifact.fetch::<Sha1>(&client, &sources, |_| {}).await;
        assert!(matches!(result, Err(Error::ChecksumMismatch { .. })));
        assert_eq!(fs::read(&path).await.unwrap(), b"saved");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);

        sources.push(format!("{files}/good"));
        let mut progress = Vec::new();
        artifact
            .fetch::<Sha1>(&client, &sources, |p| progress.push(p.bytes_done))
            .await
            .unwrap();
        assert!(progress.windows(2).all(|p| p[0] < p[1]));
        assert_eq!(progress.last(), Some(&3));
        assert_eq!(fs::read(&path).await.unwrap(), b"abc");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[tokio::test]
    async fn retries_a_transient_failure_once_if_the_mirror_does_not_carry_the_file() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let task = tokio::spawn(async move {
            for body in ["42", "abc"] {
                for reply in [
                    "503 Unavailable\r\nContent-Length: 0\r\n\r\n".to_owned(),
                    format!("200 OK\r\nContent-Length: {}\r\n\r\n{body}", body.len()),
                ] {
                    let (mut stream, _) = listener.accept().await.unwrap();
                    assert!(stream.read(&mut [0; 1024]).await.unwrap() > 0);
                    stream
                        .write_all(format!("HTTP/1.1 {reply}").as_bytes())
                        .await
                        .unwrap();
                }
            }
        });
        let client = Client::builder().no_proxy().build().unwrap();
        let value: u32 = crate::http::get_json(&client, &format!("{base}/latest"))
            .await
            .unwrap();
        assert_eq!(value, 42);
        let missing = crate::test_http::serve(&[]).await;
        let sources = [format!("{base}/file"), format!("{missing}/copy")];
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("file.jar");
        Artifact::new(&path, 3, ABC_SHA1)
            .fetch::<Sha1>(&client, &sources, |_| {})
            .await
            .unwrap();
        task.await.unwrap();
        assert_eq!(fs::read(path).await.unwrap(), b"abc");
    }

    #[tokio::test]
    async fn honours_backoff_if_no_alternative_can_deliver_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("file.jar");
        let client = Client::builder().no_proxy().build().unwrap();
        let busy = serve(
            b"HTTP/1.1 429 Too Many Requests\r\nRetry-After: 80\r\nContent-Length: 0\r\n\r\n",
        )
        .await;
        let files = crate::test_http::serve(&[("/good", b"abc")]).await;
        let artifact = Artifact::new(&path, 3, ABC_SHA1);
        let mut sources = vec![busy, format!("{files}/missing")];
        let result = artifact.fetch::<Sha1>(&client, &sources, |_| {}).await;
        assert!(
            matches!(result, Err(Error::RetryAfter(delay)) if delay == Duration::from_secs(80))
        );
        assert!(!path.exists());
        sources.push(format!("{files}/good"));
        artifact
            .fetch::<Sha1>(&client, &sources, |_| {})
            .await
            .unwrap();
        assert_eq!(fs::read(path).await.unwrap(), b"abc");
    }

    #[tokio::test]
    async fn a_pinned_copy_must_match_both_digests() {
        use sha2::Sha256;

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("file.jar");
        let client = Client::builder().no_proxy().build().unwrap();
        let files = crate::test_http::serve(&[("/jar", b"abc")]).await;
        let sources = [format!("{files}/jar")];
        let md5 = hex(&md5::Md5::digest(b"abc"));
        let sha256 = hex(&Sha256::digest(b"abc"));
        let bad_md5 = hex(&md5::Md5::digest(b"xyz"));
        let bad_sha256 = hex(&Sha256::digest(b"xyz"));
        for (sum, pin) in [(&md5, &bad_sha256), (&bad_md5, &sha256)] {
            let result = Artifact::new(&path, 3, sum)
                .pin_sha256(pin)
                .fetch::<md5::Md5>(&client, &sources, |_| {})
                .await;
            assert!(matches!(result, Err(Error::ChecksumMismatch { .. })));
            assert!(!path.exists());
            assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
        }
        Artifact::new(&path, 3, &md5)
            .pin_sha256(&sha256)
            .fetch::<md5::Md5>(&client, &sources, |_| {})
            .await
            .unwrap();
        assert_eq!(fs::read(path).await.unwrap(), b"abc");
    }

    async fn fetch_unchecked(url: String, size: u64) -> (Result<()>, PathBuf, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("file.jar");
        let client = Client::builder().no_proxy().build().unwrap();
        let download = Download {
            url,
            path: path.clone(),
            sha1: String::new(),
            size,
        };
        (fetch(&client, &download, |_| {}).await, path, dir)
    }

    #[tokio::test]
    async fn single_download_reports_verified_payload_bytes() {
        let url = serve(b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\n\r\nabc").await;
        let dir = tempfile::tempdir().unwrap();
        let file = Download {
            url,
            path: dir.path().join("server.jar"),
            sha1: sha1_bytes(b"abc"),
            size: 3,
        };
        let client = Client::builder().no_proxy().build().unwrap();
        let done = std::cell::Cell::new(0);
        download_single(&client, &file, |bytes| done.set(bytes))
            .await
            .unwrap();
        assert_eq!(done.get(), file.size);
        assert_eq!(std::fs::read(file.path).unwrap(), b"abc");
    }

    #[tokio::test]
    async fn bounds_downloads_without_a_published_size_before_writing() {
        let url = serve(b"HTTP/1.1 200 OK\r\nContent-Length: 1073741825\r\n\r\n").await;
        let (result, path, dir) = fetch_unchecked(url, 0).await;
        assert!(matches!(result, Err(Error::NotTheFile { .. })));
        assert!(!path.exists());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[tokio::test]
    async fn validates_downloads_after_http_decompression() {
        // Both HTTP bodies decode to "abc". File size is measured after decoding.
        let brotli = b"HTTP/1.1 200 OK\r\nContent-Encoding: br\r\nContent-Length: 7\r\n\r\n\
                       \x0b\x01\x80abc\x03";
        let gzip = b"HTTP/1.1 200 OK\r\nContent-Encoding: gzip\r\nContent-Length: 23\r\n\r\n\
                     \x1f\x8b\x08\x00\x00\x00\x00\x00\x00\x0a\x4b\x4c\x4a\x06\x00\
                     \xc2\x41\x24\x35\x03\x00\x00\x00";
        let client = Client::builder().no_proxy().build().unwrap();
        for response in [gzip.as_slice(), brotli.as_slice()] {
            let url = serve(response).await;
            let (result, path, dir) = fetch_unchecked(url.clone(), 3).await;
            result.unwrap();
            assert!(is_valid(&path, ABC_SHA1).await);

            let mut download = Download {
                url,
                path: path.clone(),
                sha1: ABC_SHA1.to_owned(),
                size: 3,
            };
            for size in [3, 0] {
                download.size = size;
                fs::write(&path, b"old").await.unwrap();
                fetch(&client, &download, |_| {}).await.unwrap();
                assert_eq!(fs::read(&path).await.unwrap(), b"abc");
            }
            fs::write(&path, b"old").await.unwrap();
            let capped = verified::<Sha1>(&client, &download.url, ABC_SHA1, 2, &path, |_| {}).await;
            assert!(matches!(capped, Err(Error::NotTheFile { .. })));
            assert_eq!(fs::read(&path).await.unwrap(), b"old");
            for size in [2, 4] {
                download.size = size;
                assert!(matches!(
                    fetch(&client, &download, |_| {}).await,
                    Err(Error::NotTheFile { .. })
                ));
                assert_eq!(fs::read(&path).await.unwrap(), b"old");
                assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
            }
        }
    }

    #[tokio::test]
    async fn verified_download_retries_a_lost_range_request_at_the_same_offset() {
        let client = Client::builder().no_proxy().build().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("server.jar");
        let first = "HTTP/1.1 200 OK\r\nContent-Length: 6\r\nAccept-Ranges: bytes\r\nETag: \"v1\"\r\nConnection: close\r\n\r\nabc";
        let rest = "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 3-5/6\r\nContent-Length: 3\r\nETag: \"v1\"\r\n\r\ndef";
        for last in [rest, ""] {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let url = format!("http://{}/server.jar", listener.local_addr().unwrap());
            let server = tokio::spawn(async move {
                for (index, reply) in [first, "", last].into_iter().enumerate() {
                    let (mut socket, _) = listener.accept().await.unwrap();
                    let mut request = [0; 1024];
                    let n = socket.read(&mut request).await.unwrap();
                    if index > 0 {
                        let headers = String::from_utf8_lossy(&request[..n]).to_ascii_lowercase();
                        assert!(headers.contains("\r\nrange: bytes=3-\r\n"));
                        assert!(headers.contains("\r\nif-range: \"v1\"\r\n"));
                        assert!(headers.contains("\r\naccept-encoding: identity\r\n"));
                    }
                    socket.write_all(reply.as_bytes()).await.unwrap();
                    socket.shutdown().await.unwrap();
                }
            });
            fs::write(&path, b"old").await.unwrap();
            let expected = sha1_bytes(b"abcdef");
            let result = tokio::time::timeout(
                Duration::from_secs(5),
                verified::<Sha1>(&client, &url, &expected, 6, &path, |_| {}),
            )
            .await
            .unwrap();
            if last.is_empty() {
                assert!(matches!(
                    result,
                    Err(Error::DownloadInterrupted {
                        received: 3,
                        total: Some(6),
                        exhausted: true,
                        ..
                    })
                ));
                assert_eq!(fs::read(&path).await.unwrap(), b"old");
            } else {
                result.unwrap();
                assert_eq!(fs::read(&path).await.unwrap(), b"abcdef");
            }
            assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
            server.await.unwrap();
        }
    }

    #[tokio::test]
    async fn an_exhausted_resume_does_not_restart_the_same_download_from_zero() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        let requests = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let count = requests.clone();
        let server = tokio::spawn(async move {
            loop {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut request = [0; 1024];
                let n = socket.read(&mut request).await.unwrap();
                let headers = String::from_utf8_lossy(&request[..n]).to_ascii_lowercase();
                count.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let response = if headers.contains("range: bytes=3-") {
                    "206 Partial Content\r\nContent-Range: bytes 3-11/12\r\nContent-Length: 9"
                } else if headers.contains("range: bytes=6-") {
                    "206 Partial Content\r\nContent-Range: bytes 6-11/12\r\nContent-Length: 6"
                } else {
                    "200 OK\r\nContent-Length: 12"
                };
                let reply = format!(
                    "HTTP/1.1 {response}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\nabc"
                );
                socket.write_all(reply.as_bytes()).await.unwrap();
                socket.shutdown().await.unwrap();
            }
        });
        let dir = tempfile::tempdir().unwrap();
        let download = Download {
            url: format!("{origin}/resource?access_token=sample"),
            path: dir.path().join("previous.jar"),
            sha1: sha1_bytes(b"abcabcabcabc"),
            size: 12,
        };
        std::fs::write(&download.path, b"old").unwrap();
        let client = Client::builder().no_proxy().build().unwrap();
        let error = tokio::time::timeout(
            Duration::from_secs(8),
            fetch_with_retry(&client, &download, |_| {}),
        )
        .await
        .unwrap()
        .unwrap_err();
        server.abort();
        assert_eq!(std::fs::read(&download.path).unwrap(), b"old");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
        assert_eq!(requests.load(std::sync::atomic::Ordering::Relaxed), 3);
        assert!(!is_retryable(&error));
        let detail = error.to_string();
        assert!(detail.contains(&origin));
        assert!(detail.contains("9 bytes"));
        assert!(!detail.contains("access_token"));
    }

    #[tokio::test]
    async fn long_server_cooldowns_do_not_cause_early_retries() {
        let url = serve(
            b"HTTP/1.1 429 Too Many Requests\r\nRetry-After: 120\r\nContent-Length: 0\r\n\r\n",
        )
        .await;
        let dir = tempfile::tempdir().unwrap();
        let download = Download {
            url,
            path: dir.path().join("test.jar"),
            sha1: String::new(),
            size: 3,
        };
        let client = Client::builder().no_proxy().build().unwrap();
        let result = tokio::time::timeout(
            Duration::from_millis(900),
            fetch_with_retry(&client, &download, |_| {}),
        )
        .await;
        assert!(
            matches!(result, Ok(Err(Error::RetryAfter(wait))) if wait == Duration::from_secs(120))
        );
        assert!(!download.path.exists());
    }

    #[tokio::test]
    async fn the_legacy_runtime_includes_a_checksummed_welcome_page() {
        let client = Client::builder().no_proxy().build().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let sources = [serve(
            b"HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: 13\r\n\r\n<html></html>",
        )
        .await];
        let digest = sha1_bytes(b"<html></html>");
        for (name, checksum) in [
            ("game.jar", digest.as_str()),
            ("setup.exe", &digest),
            ("Welcome.html", ""),
            ("Welcome.html", ABC_SHA1),
        ] {
            let path = dir.path().join(name);
            let result = Artifact::exact(&path, 13, checksum)
                .fetch::<Sha1>(&client, &sources, |_| {})
                .await;
            assert!(result.is_err());
            assert!(!path.exists());
        }
        let path = dir.path().join("Welcome.html");
        assert!(
            Artifact::new(&path, 13, &digest)
                .fetch::<Sha1>(&client, &sources, |_| {})
                .await
                .is_err()
        );
        Artifact::exact(&path, 13, &digest)
            .fetch::<Sha1>(&client, &sources, |_| {})
            .await
            .unwrap();
        assert_eq!(fs::read(path).await.unwrap(), b"<html></html>");
    }

    #[tokio::test]
    async fn refuses_a_web_page_without_a_checksum() {
        let url = serve(
            b"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: 13\r\n\r\n<html></html>",
        )
        .await;
        let (result, path, _dir) = fetch_unchecked(url, 0).await;
        assert!(matches!(result, Err(Error::NotTheFile { .. })));
        assert!(!path.exists());
    }

    #[tokio::test]
    async fn replaces_incomplete_files_even_when_there_is_no_checksum() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mod.jar");
        let url = serve(b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\n\r\nabc").await;
        let client = Client::builder().no_proxy().build().unwrap();
        for (check, size, data) in [
            (Check::Hash, 3, "a"),
            (Check::Hash, 0, ""),
            (Check::Size, 0, ""),
        ] {
            std::fs::write(&path, data).unwrap();
            let download = Download {
                url: url.clone(),
                path: path.clone(),
                sha1: String::new(),
                size,
            };
            run(&client, vec![download], 1, check, |_| {}, Scope::All)
                .await
                .unwrap();
            assert_eq!(std::fs::read(&path).unwrap(), b"abc");
        }
    }

    #[tokio::test]
    async fn refuses_partial_content_and_html_variants_without_a_checksum() {
        for response in [
            b"HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 0-2/5\r\nContent-Length: 3\r\n\r\nabc".as_slice(),
            b"HTTP/1.1 200 OK\r\nContent-Type: Text/HTML; charset=utf-8\r\nContent-Length: 3\r\n\r\nabc",
            b"HTTP/1.1 200 OK\r\nContent-Type: application/xhtml+xml\r\nContent-Length: 3\r\n\r\nabc",
        ] {
            let (result, path, _dir) = fetch_unchecked(serve(response).await, 0).await;
            assert!(matches!(result, Err(Error::NotTheFile { .. })));
            assert!(!path.exists());
        }
    }

    #[tokio::test]
    async fn refuses_an_empty_or_short_file_without_a_checksum() {
        let empty = serve(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n").await;
        let (result, path, _dir) = fetch_unchecked(empty, 0).await;
        assert!(matches!(result, Err(Error::NotTheFile { .. })));
        assert!(!path.exists());

        let short = serve(b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\n\r\nabc").await;
        let (result, _, _dir) = fetch_unchecked(short.clone(), 10).await;
        assert!(matches!(result, Err(Error::NotTheFile { .. })));
        let (result, path, _dir) = fetch_unchecked(short, 3).await;
        assert!(result.is_ok());
        assert_eq!(std::fs::read(path).unwrap(), b"abc");
    }

    const ABC_SHA1: &str = "a9993e364706816aba3e25717850c26c9cd0d89d";

    #[tokio::test]
    async fn pinned_files_must_match_size_and_sha256() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.jar");
        let digest = hex(&sha2::Sha256::digest(b"abc"));
        fs::write(&path, b"abc").await.unwrap();
        assert!(matches_sha256(&path, 3, &digest).await.unwrap());
        assert!(!matches_sha256(&path, 4, &digest).await.unwrap());
        assert!(!matches_sha256(&path, 2, &digest).await.unwrap());
        fs::write(&path, b"xyz").await.unwrap();
        assert!(!matches_sha256(&path, 3, &digest).await.unwrap());

        for size in [0, HASH_BUFFER_SIZE + 1] {
            let bytes = vec![42; size];
            let digest = hex(&sha2::Sha256::digest(&bytes));
            fs::write(&path, bytes).await.unwrap();
            assert!(matches_sha256(&path, size as u64, &digest).await.unwrap());
        }
    }

    #[test]
    fn hashes_bytes() {
        assert_eq!(sha1_bytes(b"abc"), ABC_SHA1);
    }

    #[tokio::test]
    async fn validates_file_on_disk() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("abc.txt");
        fs::write(&path, b"abc").await.unwrap();

        assert!(is_valid(&path, ABC_SHA1).await);
        assert!(is_valid(&path, &ABC_SHA1.to_uppercase()).await);
        assert!(!is_valid(&path, "0000000000000000000000000000000000000000").await);
        assert!(!is_valid(&dir.path().join("missing"), ABC_SHA1).await);
    }

    #[tokio::test]
    async fn installation_counts_only_missing_files_even_when_their_sizes_are_unknown() {
        let dir = tempfile::tempdir().unwrap();
        let cached = dir.path().join("cached.jar");
        std::fs::write(&cached, vec![1u8; 4096]).unwrap();
        let url = serve(b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\n\r\nabc").await;
        let file = |name: &str, size| Download {
            url: url.clone(),
            path: dir.path().join(name),
            sha1: ABC_SHA1.into(),
            size,
        };
        let files = vec![
            file("cached.jar", 4096),
            file("loader.jar", 3),
            file("config.jar", 0),
            file("json.jar", 0),
            file("loader.jar", 3),
        ];
        let client = Client::builder().no_proxy().build().unwrap();
        let events = std::sync::Mutex::new(Vec::new());
        download_missing(&client, files.clone(), 3, |progress| {
            events.lock().unwrap().push(progress);
        })
        .await
        .unwrap();
        let events = events.into_inner().unwrap();
        assert_eq!(
            events[0],
            Progress {
                files_total: 3,
                ..Progress::default()
            }
        );
        let last = events.last().unwrap();
        assert_eq!(
            (last.files_done, last.bytes_done, last.percent()),
            (3, 9, 100)
        );
        assert!(
            events
                .iter()
                .all(|p| p.bytes_total == 0 && p.files_total == 3)
        );
        assert!(
            events
                .windows(2)
                .all(|p| p[0].bytes_done <= p[1].bytes_done && p[0].percent() <= p[1].percent())
        );
        download_missing(&client, files, 3, |_| panic!("nothing left to fetch"))
            .await
            .unwrap();
    }

    #[test]
    fn retries_do_not_count_the_same_prefix_twice() {
        let first = Download {
            url: "https://example.invalid/a".into(),
            path: "a".into(),
            sha1: ABC_SHA1.into(),
            size: 9,
        };
        let report = std::sync::Mutex::new(Progress::default());
        let observer = |progress| *report.lock().unwrap() = progress;
        let transfers = Transfers::new(&[first], &observer);
        let mut file = transfers.file();
        file(5);
        file(2);
        file(5);
        file(9);
        transfers.advance(0, true);
        let last = *report.lock().unwrap();
        assert_eq!(
            (last.bytes_done, last.bytes_total, last.files_done),
            (9, 9, 1)
        );
    }

    #[tokio::test]
    async fn skips_duplicate_entries() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("abc.txt");
        fs::write(&path, b"abc").await.unwrap();
        let download = Download {
            url: "https://example.invalid/abc.txt".into(),
            path,
            sha1: ABC_SHA1.into(),
            size: 3,
        };
        let client = Client::new();
        let last = std::sync::Mutex::new(Progress::default());

        download_all(&client, vec![download.clone(), download], 4, |progress| {
            *last.lock().unwrap() = progress;
        })
        .await
        .unwrap();
        assert_eq!(last.into_inner().unwrap().bytes_total, 3);
    }

    #[tokio::test]
    async fn trusts_files_of_the_right_size() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("abc.txt");
        fs::write(&path, b"xyz").await.unwrap();
        let download = Download {
            url: serve(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n").await,
            path: path.clone(),
            sha1: ABC_SHA1.into(),
            size: 3,
        };
        let client = Client::builder().no_proxy().build().unwrap();

        download_missing(&client, vec![download.clone()], 1, |_| {})
            .await
            .unwrap();
        assert!(
            download_all(&client, vec![download], 1, |_| {})
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn cancelling_a_partial_download_only_removes_its_own_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("file.jar");
        let other = dir.path().join("other.part");
        fs::write(&path, b"old").await.unwrap();
        fs::write(&other, b"other").await.unwrap();

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let download = Download {
            url: format!("http://{}/file.jar", listener.local_addr().unwrap()),
            path: path.clone(),
            sha1: String::new(),
            size: 6,
        };
        let client = Client::builder().no_proxy().build().unwrap();
        let task = tokio::spawn(async move { fetch(&client, &download, |_| {}).await });
        tokio::time::timeout(Duration::from_secs(5), async {
            let (mut socket, _) = listener.accept().await.unwrap();
            assert!(socket.read(&mut [0; 1024]).await.unwrap() > 0);
            socket
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 6\r\n\r\nabc")
                .await
                .unwrap();
            loop {
                let mut entries = fs::read_dir(dir.path()).await.unwrap();
                while let Some(entry) = entries.next_entry().await.unwrap() {
                    if entry.path() != path
                        && entry.path() != other
                        && fs::read(entry.path()).await.unwrap() == b"abc"
                    {
                        task.abort();
                        assert!(task.await.unwrap_err().is_cancelled());
                        return;
                    }
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        assert_eq!(fs::read(path).await.unwrap(), b"old");
        assert_eq!(fs::read(other).await.unwrap(), b"other");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
    }
}
