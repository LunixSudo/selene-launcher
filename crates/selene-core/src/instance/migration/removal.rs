use std::collections::HashMap;
use std::fs;
use std::path::Path;

use jiff::Timestamp;

use super::copy::{self, CopyProgress};
use super::scan::{local_dir, local_file, path_key};
use super::{ExternalInstance, Instances};
use crate::{Error, Result};

pub(super) fn protect_shared(items: &mut [ExternalInstance]) {
    if !items.iter().any(|i| i.removable.is_some()) {
        return;
    }
    let mut uses = HashMap::new();
    for item in &*items {
        for dir in std::iter::once(&item.source.game).chain(&item.source.mods) {
            for ancestor in path_key(dir).ancestors() {
                *uses.entry(ancestor.to_owned()).or_insert(0_u32) += 1;
            }
        }
    }
    for item in items {
        if let Some(folder) = &item.removable
            && (item.shared
                || item.unpinned_loader().is_some()
                || uses.get(&path_key(folder)) != Some(&1)
                || !independent(item, folder))
        {
            item.removable = None;
        }
    }
}

fn independent(item: &ExternalInstance, folder: &Path) -> bool {
    if !item.source.dedicated || item.source.mods.is_some() || !local_dir(folder) {
        return false;
    }
    if item.source.game == folder {
        let marker = match item.launcher {
            "ATLauncher" => "instance.json",
            "CurseForge" => "minecraftinstance.json",
            _ => return false,
        };
        return local_file(&folder.join(marker));
    }
    // A Prism instance can contain a second game folder, user backups, or custom patches.
    // Only the single game folder and the launcher's ordinary metadata can be recycled.
    if item.source.game.parent() != Some(folder) || !local_file(&folder.join("mmc-pack.json")) {
        return false;
    }
    let Ok(mut entries) = fs::read_dir(folder) else {
        return false;
    };
    entries.all(|entry| {
        let Ok(file) = entry else { return false };
        if file.path() == item.source.game {
            return local_dir(&file.path());
        }
        matches!(
            file.file_name().to_str(),
            Some(
                "instance.cfg"
                    | "mmc-pack.json"
                    | "instance.png"
                    | "icon.png"
                    | "desktop.ini"
                    | "Thumbs.db"
            )
        ) && local_file(&file.path())
    })
}

impl Instances {
    /// Only a new discovery can supply the original. Never accept a path from the window.
    pub async fn recycle_original(
        &self,
        candidate: ExternalInstance,
        local_id: &str,
        created_at: Timestamp,
        report: impl FnMut(CopyProgress) + Send + 'static,
        recycle: impl FnOnce(&Path) -> std::io::Result<()> + Send + 'static,
    ) -> Result<()> {
        let migration = crate::fs::lock_directory(&self.root.join(".migration")).await;
        let writer = self.writer(local_id).await?;
        let copy = self.require_created(local_id, created_at).await?;
        if copy.imported_from.as_ref() != Some(&candidate.origin)
            || copy.version != candidate.version
            || copy.loader != candidate.loader
        {
            return Err(Error::ContentChanged);
        }
        let game = self.game_dir(local_id);
        tokio::task::spawn_blocking(move || {
            let _guards = (migration, writer);
            let dir = candidate
                .removable
                .as_deref()
                .ok_or(Error::ContentChanged)?;
            if !independent(&candidate, dir) || path_key(&game).starts_with(path_key(dir)) {
                return Err(Error::ContentChanged);
            }
            copy::verified_recycle(&candidate.source, &game, report, || {
                if !independent(&candidate, dir) {
                    return Err(Error::ContentChanged);
                }
                recycle(dir).map_err(|e| Error::io("Minecraft", e))
            })
        })
        .await
        .map_err(|e| Error::io("Minecraft", std::io::Error::other(e)))?
    }
}
