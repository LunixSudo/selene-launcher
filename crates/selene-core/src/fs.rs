use std::collections::HashMap;
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, PoisonError, Weak};
use std::time::Duration;

use tempfile::{NamedTempFile, TempPath};
use tokio::sync::{Mutex as AsyncMutex, OwnedMutexGuard};

use crate::{Error, Result};

/// How long to keep retrying a rename that an antivirus or the search indexer blocks while it
/// looks at a freshly written file.
const RENAME_ATTEMPTS: u32 = 10;
const RENAME_RETRY_DELAY: Duration = Duration::from_millis(100);

/// Move the guard into the blocking job so cancellation can't release a directory
/// while the job is still changing its files.
pub(crate) async fn lock_directory(dir: &Path) -> OwnedMutexGuard<()> {
    path_mutex(dir).lock_owned().await
}

pub(crate) fn lock_directory_blocking(dir: &Path) -> OwnedMutexGuard<()> {
    path_mutex(dir).blocking_lock_owned()
}

pub(crate) fn path_mutex(path: &Path) -> Arc<AsyncMutex<()>> {
    type Locks = HashMap<PathBuf, Weak<AsyncMutex<()>>>;
    static LOCKS: LazyLock<Mutex<Locks>> = LazyLock::new(Mutex::default);
    #[cfg(any(windows, target_os = "macos"))]
    let key = path.to_str().map(str::to_lowercase);
    #[cfg(any(windows, target_os = "macos"))]
    let path = key.as_deref().map_or(path, Path::new);
    let mut locks = LOCKS.lock().unwrap_or_else(PoisonError::into_inner);
    locks.retain(|_, slot| slot.strong_count() > 0);
    locks.get(path).and_then(Weak::upgrade).unwrap_or_else(|| {
        let slot = Arc::new(AsyncMutex::new(()));
        locks.insert(path.to_owned(), Arc::downgrade(&slot));
        slot
    })
}

/// Whether `path` stays inside the folder it is joined to: no root, drive, `.` or `..`. Paths
/// in version files, runtimes and packs can come from a mirror or a stranger.
pub fn is_plain_relative(path: impl AsRef<Path>) -> bool {
    let path = path.as_ref();
    !path.as_os_str().is_empty()
        && path
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
}

/// Whether `name` is one file or folder name that stays inside the folder it is joined to.
/// Names come from the window, so besides separators, drives and `..` this also refuses
/// trailing dots and spaces: Windows drops them, which turns `...` into the folder itself.
pub fn is_plain_name(name: &str) -> bool {
    !name.is_empty() && !name.contains(['/', '\\', ':', '\0']) && !name.ends_with(['.', ' '])
}

pub fn portable_name(name: &str) -> bool {
    if !is_plain_name(name)
        || name.contains(['<', '>', '"', '|', '?', '*'])
        || name.chars().any(char::is_control)
    {
        return false;
    }
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_uppercase();
    !matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) && !(stem.len() > 3
        && (stem.starts_with("COM") || stem.starts_with("LPT"))
        && matches!(
            &stem[3..],
            "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
        ))
}

/// Checks the bytes actually read, even when a file grows or an archive reports the wrong size.
pub fn read_limited(reader: impl io::Read, limit: u64) -> io::Result<Vec<u8>> {
    use io::Read;
    let mut bytes = Vec::new();
    reader
        .take(limit.saturating_add(1))
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "file exceeds the supported size",
        ));
    }
    Ok(bytes)
}

/// Directory junctions on Windows can point outside an instance just like symbolic links.
pub(crate) fn is_link(metadata: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const REPARSE_POINT: u32 = 0x400;
        metadata.file_attributes() & REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    {
        metadata.is_symlink()
    }
}

/// Checks existing components below the trusted game directory before a pack uses them.
pub(crate) fn check_unlinked(root: &Path, relative: &Path) -> Result<()> {
    let mut current = root.to_owned();
    for component in relative.components() {
        if !matches!(component, Component::Normal(_)) {
            return Err(Error::io(
                relative,
                io::Error::from(io::ErrorKind::InvalidInput),
            ));
        }
        current.push(component);
        match std::fs::symlink_metadata(&current) {
            Ok(meta) if is_link(&meta) => {
                return Err(Error::io(
                    &current,
                    io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "linked paths are not supported here",
                    ),
                ));
            }
            Ok(_) => {}
            Err(err) if err.kind() == io::ErrorKind::NotFound => break,
            Err(err) => return Err(Error::io(&current, err)),
        }
    }
    Ok(())
}

/// Reserve a unique file on the same volume as the destination. A short name also works
/// when the destination already uses the maximum length of a file name.
pub(crate) fn stage_file(path: &Path, suffix: &str) -> io::Result<NamedTempFile> {
    let parent = path
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    tempfile::Builder::new()
        .prefix(".selene-")
        .suffix(suffix)
        .make_in(parent, |name| std::fs::File::create_new(name))
}

pub(crate) fn stage_copy(
    path: &Path,
    source: impl io::Read,
    size: u64,
) -> io::Result<NamedTempFile> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut stage = stage_file(path, ".part")?;
    let copied = io::copy(&mut source.take(size.saturating_add(1)), &mut stage)?;
    if copied != size {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(stage)
}

fn stage_bytes(path: &Path, bytes: &[u8]) -> io::Result<TempPath> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut temporary = stage_file(path, ".tmp")?;
    temporary.write_all(bytes)?;
    Ok(temporary.into_temp_path())
}

pub(crate) async fn replace_staged(mut temporary: TempPath, path: &Path) -> Result<()> {
    rename(&temporary, path).await?;
    temporary.disable_cleanup(true);
    Ok(())
}

/// Stage the entire file before replacing the original. If the task is cancelled while
/// writing, the blocking worker only drops its own temporary file.
pub async fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let destination = path.to_owned();
    let bytes = bytes.to_vec();
    let temporary = tokio::task::spawn_blocking(move || stage_bytes(&destination, &bytes))
        .await
        .map_err(|err| Error::io(path, io::Error::other(err)))?
        .map_err(|err| Error::io(path, err))?;
    replace_staged(temporary, path).await
}

/// The blocking version, for code outside an async runtime.
pub fn write_atomic_blocking(path: &Path, bytes: &[u8]) -> Result<()> {
    let temporary = stage_bytes(path, bytes).map_err(|err| Error::io(path, err))?;
    replace_staged_blocking(temporary, path)
}

pub(crate) fn replace_staged_blocking(mut temporary: TempPath, path: &Path) -> Result<()> {
    rename_blocking(&temporary, path)?;
    temporary.disable_cleanup(true);
    Ok(())
}

pub(crate) fn rename_blocking(from: &Path, to: &Path) -> Result<()> {
    retry_locked_blocking(|| std::fs::rename(from, to)).map_err(|err| Error::io(to, err))
}

/// Retry an idempotent file operation after a short Windows lock. Only call
/// from blocking workers. Other errors and persistent locks reach the caller.
pub fn retry_locked_blocking<T>(mut operation: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    let mut attempt = 1;
    loop {
        match operation() {
            Err(err) if is_transient(&err) && attempt < RENAME_ATTEMPTS => {
                attempt += 1;
                std::thread::sleep(RENAME_RETRY_DELAY);
            }
            result => return result,
        }
    }
}

/// Moves `from` over `to`, waiting out short locks that Windows programs put on new files.
pub async fn rename(from: &Path, to: &Path) -> Result<()> {
    let mut attempt = 1;
    loop {
        match tokio::fs::rename(from, to).await {
            Err(err) if is_transient(&err) && attempt < RENAME_ATTEMPTS => {
                attempt += 1;
                tokio::time::sleep(RENAME_RETRY_DELAY).await;
            }
            result => return result.map_err(|err| Error::io(to, err)),
        }
    }
}

/// Access denied and sharing violations, which on Windows usually mean someone else has the
/// file open for a moment.
fn is_transient(err: &io::Error) -> bool {
    const ERROR_SHARING_VIOLATION: i32 = 32;
    cfg!(windows)
        && (err.kind() == io::ErrorKind::PermissionDenied
            || err.raw_os_error() == Some(ERROR_SHARING_VIOLATION))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_late_download_cannot_recreate_a_discarded_stage() {
        let root = tempfile::tempdir().unwrap();
        let stage = tempfile::tempdir_in(root.path()).unwrap();
        let destination = stage.path().join("download");
        stage.close().unwrap();
        assert_eq!(
            stage_file(&destination, ".part").unwrap_err().kind(),
            io::ErrorKind::NotFound
        );
        assert_eq!(root.path().read_dir().unwrap().count(), 0);
    }

    #[test]
    fn bounded_reads_accept_the_exact_limit() {
        assert_eq!(read_limited(&b"1234"[..], 4).unwrap(), b"1234");
        assert_eq!(
            read_limited(&b"12345"[..], 4).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
    }

    #[test]
    fn keeps_paths_inside_their_folder() {
        assert!(is_plain_relative("org/ow2/asm/asm.jar"));
        assert!(!is_plain_relative(""));
        assert!(!is_plain_relative("../escape.jar"));
        assert!(!is_plain_relative("lib/../../escape.jar"));
        assert!(!is_plain_relative("/etc/passwd"));
        #[cfg(windows)]
        assert!(!is_plain_relative("C:evil.jar"));
    }

    #[test]
    fn plain_names_stay_in_their_folder() {
        assert!(is_plain_name("New World"));
        assert!(is_plain_name("sodium-0.6.jar.disabled"));
        for name in [
            "", ".", "..", "...", "world.", "world ", "a/b", "a\\b", "C:x", "a\0b",
        ] {
            assert!(!is_plain_name(name), "{name:?}");
        }
    }

    #[tokio::test]
    async fn atomic_writes_support_long_names_and_leave_other_files_alone() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a".repeat(252));
        let other = dir.path().join("settings.json.0.tmp");
        std::fs::write(&other, b"unrelated").unwrap();

        write_atomic(&dir.path().join("settings.json"), b"new")
            .await
            .unwrap();
        assert_eq!(std::fs::read(other).unwrap(), b"unrelated");
        write_atomic(&path, b"one").await.unwrap();
        write_atomic_blocking(&path, b"two").unwrap();
        assert_eq!(std::fs::read(path).unwrap(), b"two");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 3);
    }

    #[tokio::test]
    async fn failed_replacement_does_not_leave_staging_files() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("folder");
        std::fs::create_dir(&target).unwrap();
        assert!(write_atomic(&target, b"updated").await.is_err());
        assert!(write_atomic_blocking(&target, b"updated").is_err());
        assert!(target.is_dir());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[tokio::test]
    async fn replaces_the_file_whole() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sub/settings.json");

        write_atomic(&path, b"{}").await.unwrap();
        write_atomic(&path, b"{\"a\":1}").await.unwrap();
        write_atomic_blocking(&path, b"{\"a\":2}").unwrap();

        assert_eq!(std::fs::read(&path).unwrap(), b"{\"a\":2}");
        assert_eq!(
            std::fs::read_dir(dir.path().join("sub")).unwrap().count(),
            1
        );
    }
}
