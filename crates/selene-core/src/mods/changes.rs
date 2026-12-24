use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use tempfile::TempDir;

use super::lock_hashes;
use crate::{Error, Result};

pub(crate) fn regular_file(path: &Path) -> Result<Option<fs::Metadata>> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_file() && !crate::fs::is_link(&meta) => Ok(Some(meta)),
        Ok(_) => Err(Error::ContentChanged),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(Error::io(path, err)),
    }
}

pub(crate) async fn edit(
    game_dir: &Path,
    change: impl FnOnce() -> Result<()> + Send + 'static,
) -> Result<()> {
    let writer = crate::fs::lock_directory(game_dir).await;
    tokio::task::spawn_blocking(move || {
        let _writer = writer;
        change()
    })
    .await
    .map_err(|err| Error::io(game_dir, io::Error::other(err)))?
}

fn move_file(from: &Path, to: &Path) -> Result<()> {
    if regular_file(to)?.is_some() {
        return Err(Error::ContentChanged);
    }
    crate::fs::rename_blocking(from, to)?;
    let mut hashes = lock_hashes();
    hashes.remove(from);
    hashes.remove(to);
    Ok(())
}

#[derive(Default)]
pub(crate) struct Changes {
    pub(crate) moves: Vec<(PathBuf, PathBuf)>,
    pub(crate) stage: Option<Stage>,
}

impl Changes {
    pub(crate) fn apply(self) -> Result<()> {
        self.apply_with(|| Ok(()))
    }

    pub(crate) fn apply_with(mut self, save: impl FnOnce() -> Result<()>) -> Result<()> {
        let mut applied = 0;
        let result = self
            .moves
            .iter()
            .try_for_each(|(from, to)| {
                move_file(from, to)?;
                applied += 1;
                Ok(())
            })
            .and_then(|()| save());
        if result.is_err() {
            for (original, current) in self.moves[..applied].iter().rev() {
                if let Err(err) = move_file(current, original) {
                    log::error!("could not restore {}: {err}", original.display());
                    if let Some(mut stage) = self.stage.take() {
                        stage.keep = true;
                        log::error!("saved original files in {}", stage.path().display());
                    }
                }
            }
        }
        result
    }
}

pub(crate) struct Stage {
    dir: TempDir,
    keep: bool,
}

impl Stage {
    pub(crate) fn path(&self) -> &Path {
        self.dir.path()
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        self.dir.disable_cleanup(self.keep);
        // A cancelled file write can briefly hold a Windows handle past the last await.
        #[cfg(windows)]
        if !self.keep {
            for delay in [1, 4, 16] {
                match fs::remove_dir_all(self.path()) {
                    Ok(()) => {
                        self.dir.disable_cleanup(true);
                        return;
                    }
                    Err(err)
                        if matches!(
                            err.kind(),
                            io::ErrorKind::PermissionDenied | io::ErrorKind::DirectoryNotEmpty
                        ) =>
                    {
                        std::thread::sleep(std::time::Duration::from_millis(delay));
                    }
                    Err(_) => return,
                }
            }
        }
    }
}

pub(crate) fn staging(dir: &Path) -> Result<Stage> {
    let dir = tempfile::Builder::new()
        .prefix(".selene-update-")
        .tempdir_in(dir)
        .map_err(|err| Error::io(dir, err))?;
    Ok(Stage { dir, keep: false })
}
