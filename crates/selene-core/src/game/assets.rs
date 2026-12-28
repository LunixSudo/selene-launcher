use std::collections::HashSet;
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use futures_util::future::join_all;

use super::{GameDirs, Installed};
use crate::version::AssetObject;
use crate::{Error, Result, download, fs};

impl Installed {
    /// Minecraft 1.6 and earlier look up resources by name. Later versions use the hash.
    pub async fn game_assets(&self, dirs: &GameDirs, game_dir: &Path) -> Result<PathBuf> {
        let index = &self.asset_index;
        let personal = index.map_to_resources;
        let target = if personal
            && self.version.kind == crate::manifest::VersionKind::OldAlpha
            && self.version.asset_index.id == "pre-1.6"
            && self.version.id == "c0.30_01c"
        {
            // Classic builds its own home under APPDATA or user.home even with --gameDir.
            let folder = if cfg!(target_os = "macos") {
                "Library/Application Support/minecraft/resources"
            } else {
                ".minecraft/resources"
            };
            fs::check_unlinked(game_dir, Path::new(folder))?;
            game_dir.join(folder)
        } else if personal {
            game_dir.join("resources")
        } else if index.is_virtual {
            dirs.assets()
                .join("virtual")
                .join(&self.version.asset_index.id)
        } else {
            return Ok(dirs.assets());
        };

        let workers = std::thread::available_parallelism().map_or(1, usize::from);
        let jobs = index.objects.len().div_ceil(128).clamp(1, workers.min(8));
        let mut batches = vec![Vec::new(); jobs];
        for (i, (name, object)) in index.objects.iter().enumerate() {
            if fs::is_plain_relative(name) && object.is_valid() {
                batches[i % jobs].push((PathBuf::from(name), object.clone()));
            }
        }

        let guard = Arc::new(fs::lock_directory(&target).await);
        let workers = batches.into_iter().map(|batch| {
            let guard = guard.clone();
            let folder = target.clone();
            let store = dirs.assets().join("objects");
            tokio::task::spawn_blocking(move || {
                let _guard = guard;
                restore_batch(&store, &folder, batch, personal)
            })
        });
        for result in join_all(workers).await {
            result.map_err(|e| Error::io(&target, io::Error::other(e)))??;
        }
        Ok(target)
    }
}

fn restore_batch(
    store: &Path,
    folder: &Path,
    batch: Vec<(PathBuf, AssetObject)>,
    personal: bool,
) -> Result<()> {
    if let (Some(parent), Some(name)) = (folder.parent(), folder.file_name()) {
        fs::check_unlinked(parent, Path::new(name))?;
    }
    let mut checked = HashSet::new();
    let mut buffer = Vec::new();
    for (name, object) in batch {
        if let Some(parent) = name.parent()
            && !checked.contains(parent)
        {
            fs::check_unlinked(folder, parent)?;
            checked.insert(parent.to_owned());
        }
        let source = store.join(&object.hash[..2]).join(&object.hash);
        restore(&source, &folder.join(name), &object, personal, &mut buffer)?;
    }
    Ok(())
}

fn restore(
    source: &Path,
    path: &Path,
    asset: &AssetObject,
    personal: bool,
    buffer: &mut Vec<u8>,
) -> Result<()> {
    let linked = || same_file::is_same_file(source, path).map_err(|e| Error::io(path, e));
    let existing = match path.symlink_metadata() {
        Ok(meta) if meta.is_file() && !fs::is_link(&meta) => {
            // Break the old hard links and keep the player's resource overrides.
            if !linked()?
                && (personal
                    || (meta.len() == asset.size
                        && download::hash_file(path, buffer)?.eq_ignore_ascii_case(&asset.hash)))
            {
                return Ok(());
            }
            true
        }
        Ok(_) => return Err(Error::io(path, io::ErrorKind::InvalidInput.into())),
        Err(e) if e.kind() == io::ErrorKind::NotFound => false,
        Err(e) => return Err(Error::io(path, e)),
    };

    let file = File::open(source).map_err(|e| Error::io(source, e))?;
    let stage = fs::stage_copy(path, file, asset.size).map_err(|e| Error::io(path, e))?;
    if !existing {
        return stage
            .persist_noclobber(path)
            .map(|_| ())
            .map_err(|e| Error::io(path, e.error));
    }
    if personal && !linked()? {
        return Ok(());
    }
    fs::replace_staged_blocking(stage.into_temp_path(), path)
}
