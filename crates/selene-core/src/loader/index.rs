use std::path::{Path, PathBuf};
use std::time::Duration;

use reqwest::Client;
use tokio::sync::Mutex;
use tokio::time::Instant;

use super::{Loader, LoaderRelease, fetch_releases};
use crate::manifest::VersionManifest;
use crate::{Error, Result, fs, maven};

const FRESH: Duration = Duration::from_mins(10);
const REFRESH_IN_BACKGROUND: Duration = Duration::from_hours(24);
const MAX_INDEX_BYTES: u64 = 512 * 1024;

type Releases = Vec<LoaderRelease>;

/// Lists loader builds for one game version, newest first. A recent list stays available when the
/// provider is offline.
pub async fn releases(
    client: &Client,
    loader: Loader,
    game_version: &str,
    cache_dir: &Path,
) -> Result<Releases> {
    releases_with_options(
        client,
        loader,
        game_version,
        cache_dir,
        ReleaseOptions::default(),
    )
    .await
}

#[derive(Default)]
pub struct ReleaseOptions<'a> {
    /// Reuse the current session's game list when checking Quilt support.
    pub manifest: Option<&'a VersionManifest>,
    /// An explicit update check must contact the publisher even if we just browsed the list.
    pub refresh: bool,
}

pub async fn releases_with_options(
    client: &Client,
    loader: Loader,
    game: &str,
    cache_dir: &Path,
    options: ReleaseOptions<'_>,
) -> Result<Releases> {
    // Older Mojang releases include names such as "1.14 Pre-Release 3".
    if game.len() > 128 || !game.split(' ').all(maven::valid_version) {
        return Err(Error::NoLoader);
    }
    if super::classic::bundled(loader, game) {
        return Ok(super::classic::releases(loader, game));
    }
    let path = cache_dir.join(format!(
        "{}-{}.json",
        loader.id(),
        game.to_ascii_lowercase()
    ));
    let ReleaseOptions { manifest, refresh } = options;
    let entry = manifest
        .filter(|_| loader == Loader::Quilt)
        .and_then(|m| m.get(game))
        .cloned();
    let client = client.clone();
    let game = game.to_owned();
    cached(path, refresh, async move {
        Box::pin(fetch_releases(
            &client,
            loader,
            &game,
            entry.as_ref(),
            refresh,
        ))
        .await
    })
    .await
}

pub(super) struct Index<T>(Mutex<Option<(Instant, T)>>);

impl<T: Clone> Index<T> {
    pub(super) const fn new() -> Self {
        Self(Mutex::const_new(None))
    }

    pub(super) async fn get(
        &self,
        refresh: bool,
        load: impl Future<Output = Result<T>>,
    ) -> Result<T> {
        let start = Instant::now();
        let mut current = self.0.lock().await;
        if let Some((at, data)) = current.as_ref()
            && at.elapsed() < FRESH
            && (!refresh || *at > start)
        {
            return Ok(data.clone());
        }
        let data = load.await?;
        *current = Some((Instant::now(), data.clone()));
        Ok(data)
    }
}

struct Saved {
    list: Releases,
    age: Duration,
}

async fn read(path: &Path) -> Option<Saved> {
    let path = path.to_owned();
    tokio::task::spawn_blocking(move || {
        let metadata = std::fs::symlink_metadata(&path).ok()?;
        if !metadata.is_file() || fs::is_link(&metadata) || metadata.len() > MAX_INDEX_BYTES {
            return None;
        }
        let age = metadata.modified().ok()?.elapsed().ok()?;
        let file = std::fs::File::open(path).ok()?;
        let bytes = fs::read_limited(file, MAX_INDEX_BYTES).ok()?;
        let list: Releases = serde_json::from_slice(&bytes).ok()?;
        (!list.is_empty() && valid(&list)).then_some(Saved { list, age })
    })
    .await
    .ok()?
}

fn valid(list: &[LoaderRelease]) -> bool {
    list.iter()
        .all(|item| item.version.len() <= 128 && maven::valid_version(&item.version))
}

async fn cached(
    path: PathBuf,
    refresh: bool,
    fetch: impl Future<Output = Result<Releases>> + Send + 'static,
) -> Result<Releases> {
    let lock = fs::path_mutex(&path);
    if refresh {
        let _guard = lock.lock_owned().await;
        return store(&path, fetch.await).await;
    }

    let guard = lock.clone().try_lock_owned();
    let mut saved = match read(&path).await {
        Some(saved) if saved.age <= REFRESH_IN_BACKGROUND => {
            if saved.age > FRESH
                && let Ok(guard) = guard
            {
                tokio::spawn(async move {
                    let _guard = guard;
                    let _ = store(&path, fetch.await).await;
                });
            }
            return Ok(saved.list);
        }
        other => other,
    };

    let _guard = if let Ok(guard) = guard {
        guard
    } else {
        let guard = lock.lock_owned().await;
        saved = match read(&path).await {
            Some(saved) if saved.age <= FRESH => return Ok(saved.list),
            other => other,
        };
        guard
    };
    match (store(&path, fetch.await).await, saved) {
        (
            Err(
                Error::Http(_)
                | Error::Json(_)
                | Error::RetryAfter(_)
                | Error::DownloadInterrupted { .. }
                | Error::NotTheFile { .. }
                | Error::SourceStalled,
            ),
            Some(saved),
        ) => Ok(saved.list),
        (result, _) => result,
    }
}

async fn store(path: &Path, result: Result<Releases>) -> Result<Releases> {
    let list = result?;
    if !valid(&list) {
        return Err(Error::NoLoader);
    }
    if let Ok(bytes) = serde_json::to_vec(&list)
        && bytes.len() as u64 <= MAX_INDEX_BYTES
    {
        let _ = fs::write_atomic(path, &bytes).await;
    }
    Ok(list)
}

#[cfg(test)]
mod tests {
    use std::time::SystemTime;

    use super::*;
    use crate::loader::profile_release;

    #[tokio::test(start_paused = true)]
    async fn only_successful_common_indexes_live_until_refresh_or_expiry() {
        let index = Index::new();
        let failed = index.get(false, async { Err(Error::NoLoader) }).await;
        assert!(failed.is_err());
        assert_eq!(index.get(false, async { Ok(1) }).await.unwrap(), 1);
        tokio::time::advance(Duration::from_secs(1)).await;
        assert_eq!(
            index
                .get(false, async { panic!("fetched again") })
                .await
                .unwrap(),
            1
        );
        assert_eq!(index.get(true, async { Ok(2) }).await.unwrap(), 2);
        tokio::time::advance(FRESH).await;
        assert_eq!(index.get(false, async { Ok(3) }).await.unwrap(), 3);
    }

    fn builds(version: &str) -> Releases {
        vec![profile_release(version.to_owned())]
    }

    fn set_age(path: &Path, age: Duration) {
        std::fs::File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(SystemTime::now() - age)
            .unwrap();
    }

    #[tokio::test]
    async fn concurrent_lookups_share_the_request_but_not_across_games() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("quilt-1.20.json");
        let other = dir.path().join("quilt-26.4.1.json");
        let (started, ready) = tokio::sync::oneshot::channel();
        let (finish, pending) = tokio::sync::oneshot::channel();
        let first = tokio::spawn(cached(path.clone(), false, async move {
            started.send(()).unwrap();
            pending.await.unwrap();
            Ok(builds("0.30.1"))
        }));
        ready.await.unwrap();
        let result = cached(other, false, async { Ok(builds("0.30.2")) })
            .await
            .unwrap();
        assert_eq!(result, builds("0.30.2"));
        let second = cached(path, false, async { panic!("duplicate request") });
        let (second, first) = tokio::join!(second, async {
            finish.send(()).unwrap();
            first.await.unwrap()
        });
        assert_eq!(first.unwrap(), builds("0.30.1"));
        assert_eq!(second.unwrap(), builds("0.30.1"));
    }

    #[tokio::test]
    async fn browsing_can_continue_while_one_refresh_replaces_the_old_index() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("quilt-1.20.json");
        store(&path, Ok(builds("0.29.2"))).await.unwrap();
        set_age(&path, FRESH + Duration::from_secs(2));
        let (resume, wait) = tokio::sync::oneshot::channel();
        let saved = cached(path.clone(), false, async move {
            wait.await.unwrap();
            Ok(builds("0.30.2"))
        })
        .await
        .unwrap();
        assert_eq!(saved, builds("0.29.2"));
        let again = cached(path.clone(), false, async { panic!("duplicate refresh") })
            .await
            .unwrap();
        assert_eq!(again, saved);
        resume.send(()).unwrap();
        let _guard = fs::lock_directory(&path).await;
        assert_eq!(read(&path).await.unwrap().list, builds("0.30.2"));
    }

    #[tokio::test]
    async fn cancelling_a_lookup_releases_the_key_for_a_retry() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("quilt-1.20.json");
        let (started, ready) = tokio::sync::oneshot::channel();
        let pending = tokio::spawn(cached(path.clone(), false, async move {
            started.send(()).unwrap();
            std::future::pending().await
        }));
        ready.await.unwrap();
        pending.abort();
        assert!(pending.await.unwrap_err().is_cancelled());
        let retry = cached(path, false, async { Ok(builds("0.30.2")) });
        assert_eq!(
            tokio::time::timeout(Duration::from_secs(1), retry)
                .await
                .unwrap()
                .unwrap(),
            builds("0.30.2")
        );
    }

    #[tokio::test]
    async fn a_forced_check_bypasses_the_picker_and_offline_reads_do_not_renew_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("fabric-1.20.json");
        store(&path, Ok(builds("0.18.1"))).await.unwrap();
        let latest = cached(path.clone(), true, async { Ok(builds("0.20.1")) })
            .await
            .unwrap();
        assert_eq!(latest, builds("0.20.1"));
        let failed = cached(path.clone(), true, async { Err(Error::SourceStalled) }).await;
        assert!(matches!(failed, Err(Error::SourceStalled)));
        assert_eq!(read(&path).await.unwrap().list, latest);
        set_age(&path, REFRESH_IN_BACKGROUND + Duration::from_secs(2));
        let fallback = cached(path.clone(), false, async { Err(Error::SourceStalled) })
            .await
            .unwrap();
        assert_eq!(fallback, latest);
        assert!(read(&path).await.unwrap().age > REFRESH_IN_BACKGROUND);
        let fresh = cached(path.clone(), false, async { Ok(builds("0.21.1")) })
            .await
            .unwrap();
        assert_eq!(fresh, builds("0.21.1"));
        let removed = cached(path.clone(), true, async { Ok(vec![]) })
            .await
            .unwrap();
        assert_eq!(removed, []);
        assert!(read(&path).await.is_none());
    }

    #[tokio::test]
    async fn a_clock_change_cannot_freeze_the_list() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("quilt-1.21.4.json");
        store(&path, Ok(builds("0.29.2"))).await.unwrap();
        std::fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(SystemTime::now() + Duration::from_hours(48))
            .unwrap();
        let fresh = cached(path, false, async { Ok(builds("0.30.2")) })
            .await
            .unwrap();
        assert_eq!(fresh, builds("0.30.2"));
    }

    #[tokio::test]
    async fn invalid_or_empty_indexes_never_mask_a_failed_lookup() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("neoforge-1.21.4.json");
        for bad in [
            b"[]".to_vec(),
            b"[{".to_vec(),
            serde_json::to_vec(&builds("../file")).unwrap(),
            serde_json::to_vec(&builds("21.4.20?url")).unwrap(),
            vec![0; usize::try_from(MAX_INDEX_BYTES).unwrap() + 1],
        ] {
            std::fs::write(&path, bad).unwrap();
            let failed = cached(path.clone(), false, async { Err(Error::SourceStalled) }).await;
            assert!(matches!(failed, Err(Error::SourceStalled)));
        }
        let fixed = cached(path.clone(), false, async { Ok(builds("21.4.123")) })
            .await
            .unwrap();
        assert_eq!(read(&path).await.unwrap().list, fixed);
    }
}
