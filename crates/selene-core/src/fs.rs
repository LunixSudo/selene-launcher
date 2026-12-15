use std::io;
use std::path::{Component, Path};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use crate::{Error, Result};

/// How long to keep retrying a rename that an antivirus or the search indexer blocks while it
/// looks at a freshly written file.
const RENAME_ATTEMPTS: u32 = 10;
const RENAME_RETRY_DELAY: Duration = Duration::from_millis(100);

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

pub(crate) fn portable_name(name: &str) -> bool {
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

/// Bounds the decompressed size as well as the size advertised by the container.
pub(crate) fn read_limited(reader: impl io::Read, limit: u64) -> io::Result<Vec<u8>> {
    use io::Read;
    let mut bytes = Vec::new();
    reader.take(limit + 1).read_to_end(&mut bytes)?;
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

/// Writes `bytes` next to `path` and renames the result over it, so a crash or a full disk
/// never leaves a half-written settings file behind.
pub async fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|err| Error::io(parent, err))?;
    }
    let temporary = temporary_path(path);
    let result = match tokio::fs::write(&temporary, bytes).await {
        Ok(()) => rename(&temporary, path).await,
        Err(err) => Err(Error::io(&temporary, err)),
    };
    if result.is_err() {
        let _ = tokio::fs::remove_file(&temporary).await;
    }
    result
}

/// The blocking version, for code outside an async runtime.
pub fn write_atomic_blocking(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|err| Error::io(parent, err))?;
    }
    let temporary = temporary_path(path);
    if let Err(err) = std::fs::write(&temporary, bytes) {
        let _ = std::fs::remove_file(&temporary);
        return Err(Error::io(&temporary, err));
    }
    let mut attempt = 1;
    loop {
        match std::fs::rename(&temporary, path) {
            Err(err) if is_transient(&err) && attempt < RENAME_ATTEMPTS => {
                attempt += 1;
                std::thread::sleep(RENAME_RETRY_DELAY);
            }
            Err(err) => {
                let _ = std::fs::remove_file(&temporary);
                return Err(Error::io(path, err));
            }
            Ok(()) => return Ok(()),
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

fn temporary_path(path: &Path) -> std::path::PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".{}.tmp", NEXT.fetch_add(1, Ordering::Relaxed)));
    path.with_file_name(name)
}

#[cfg(test)]
mod tests {
    use super::*;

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
