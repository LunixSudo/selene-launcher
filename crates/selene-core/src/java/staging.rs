//! Keep an installed runtime usable until its replacement has been fully assembled.

use std::path::Path;

use tempfile::TempDir;
use tokio::sync::OwnedMutexGuard;

use super::{InstallMarker, JavaRuntime, write_marker};
use crate::{Error, Result};

pub(super) fn stage(runtimes: &Path) -> Result<TempDir> {
    tempfile::Builder::new()
        .prefix(".java-")
        .tempdir_in(runtimes)
        .map_err(|err| Error::io(runtimes, err))
}

pub(super) async fn publish(
    stage: TempDir,
    target: &JavaRuntime,
    marker: &InstallMarker,
    guard: OwnedMutexGuard<()>,
) -> Result<()> {
    let ready = JavaRuntime {
        home: stage.path().join("runtime"),
        ..target.clone()
    };
    ready.check_binaries().await?;
    write_marker(&ready.home, marker).await?;
    let destination = target.home.clone();
    tokio::task::spawn_blocking(move || {
        // Cancellation cannot split the two renames or release the installation lock mid-swap.
        let _guard = guard;
        swap(stage, &ready.home, &destination)
    })
    .await
    .map_err(|err| Error::io(&target.home, std::io::Error::other(err)))?
}

fn swap(stage: TempDir, ready: &Path, destination: &Path) -> Result<()> {
    use std::fs;

    let previous = stage.path().join("previous");
    let had_previous = destination
        .try_exists()
        .map_err(|err| Error::io(destination, err))?;
    if had_previous {
        let metadata =
            fs::symlink_metadata(destination).map_err(|err| Error::io(destination, err))?;
        if !metadata.is_dir() || crate::fs::is_link(&metadata) {
            return Err(Error::io(
                destination,
                std::io::ErrorKind::InvalidInput.into(),
            ));
        }
        fs::rename(destination, &previous).map_err(|err| Error::io(destination, err))?;
    }
    if let Err(err) = fs::rename(ready, destination) {
        if had_previous && let Err(rollback) = fs::rename(&previous, destination) {
            // Retain the last complete runtime and report its recovery location.
            let _retained = stage.keep();
            return Err(Error::io(previous, rollback));
        }
        return Err(Error::io(destination, err));
    }
    if had_previous && !previous.join(super::INSTALL_MARKER).is_file() {
        let saved = stage.keep();
        log::warn!(
            "preserved an unrecognized runtime directory at {}",
            saved.display()
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn concurrent_launches_only_wait_for_their_own_component() {
        let root = tempfile::tempdir().unwrap();
        let same = root.path().join("java-runtime-delta");
        let first = crate::fs::lock_directory(&same).await;
        let next = crate::fs::lock_directory(&same);
        tokio::pin!(next);
        assert!(futures_util::poll!(&mut next).is_pending());
        let _other = crate::fs::lock_directory(&root.path().join("jre-legacy")).await;
        drop(first);
        assert!(futures_util::poll!(&mut next).is_ready());
    }

    #[test]
    fn restores_the_previous_runtime_when_the_second_rename_fails() {
        let dir = tempfile::tempdir().unwrap();
        let old = dir.path().join("runtime");
        std::fs::create_dir(&old).unwrap();
        std::fs::write(old.join("bin"), b"previous").unwrap();
        let stage = stage(dir.path()).unwrap();
        let missing = stage.path().join("missing");
        assert!(swap(stage, &missing, &old).is_err());
        assert_eq!(std::fs::read(old.join("bin")).unwrap(), b"previous");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[tokio::test]
    async fn publication_requires_a_complete_runtime() {
        let dir = tempfile::tempdir().unwrap();
        let runtime = JavaRuntime {
            home: dir.path().join("java-runtime-delta"),
            component: "java-runtime-delta".into(),
            version: "21".into(),
        };
        let bin = runtime.executable();
        std::fs::create_dir_all(bin.parent().unwrap()).unwrap();
        std::fs::write(&bin, b"old").unwrap();
        let marker = InstallMarker {
            version: "21".into(),
            manifest_sha1: "abc".into(),
        };
        let pending = stage(dir.path()).unwrap();
        let guard = crate::fs::lock_directory(&runtime.home).await;
        assert!(publish(pending, &runtime, &marker, guard).await.is_err());
        assert_eq!(std::fs::read(&bin).unwrap(), b"old");

        let pending = stage(dir.path()).unwrap();
        let ready = JavaRuntime {
            home: pending.path().join("runtime"),
            ..runtime.clone()
        };
        for file in [ready.executable(), ready.console_executable()] {
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, b"new").unwrap();
        }
        let guard = crate::fs::lock_directory(&runtime.home).await;
        publish(pending, &runtime, &marker, guard).await.unwrap();
        assert_eq!(std::fs::read(&bin).unwrap(), b"new");
        assert_eq!(super::super::read_marker(&runtime.home).await, Some(marker));
    }
}
