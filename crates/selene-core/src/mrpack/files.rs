use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};

use reqwest::Client;
use tokio::sync::oneshot;
use zip::ZipArchive;

use super::archive::copy_entry;
use super::{
    DOWNLOAD_CONCURRENCY, addon_path, managed_addon, open, pack_key, safe_relative_path, zip_path,
};
use crate::download::{self, Download, Progress};
use crate::mods::changes::{Changes, Stage, edit, regular_file, staging};
use crate::mods::{DISABLED_SUFFIX, base_name};
use crate::{Error, Result};

pub(crate) struct Prepared {
    stage: Stage,
    replacements: Vec<(PathBuf, PathBuf)>,
    pub(crate) addons: Vec<String>,
}

pub(crate) async fn prepare(
    client: &Client,
    pack: &Path,
    game_dir: &Path,
    folders: &[&str],
    downloads: Vec<Download>,
    on_progress: impl Fn(Progress) + Sync,
) -> Result<Prepared> {
    let source = pack.to_owned();
    let root = game_dir.to_owned();
    let prefixes: Vec<_> = folders.iter().map(|name| format!("{name}/")).collect();
    let (cancel, _listening) = oneshot::channel::<()>();
    let (mut files, downloads) = tokio::task::spawn_blocking(move || {
        Prepared::unpack(&source, &root, &prefixes, downloads, &cancel)
    })
    .await
    .map_err(|err| Error::io(pack, io::Error::other(err)))??;

    let loaded = download::stage_downloads(
        client,
        downloads,
        DOWNLOAD_CONCURRENCY,
        files.stage.path(),
        on_progress,
    )
    .await?;
    files.replacements.extend(loaded);
    Ok(files)
}

impl Prepared {
    #[cfg(test)]
    pub(super) fn empty(game_dir: &Path) -> Result<Self> {
        Ok(Self {
            stage: staging(game_dir)?,
            replacements: Vec::new(),
            addons: Vec::new(),
        })
    }

    fn unpack(
        pack: &Path,
        game_dir: &Path,
        prefixes: &[String],
        downloads: Vec<Download>,
        cancel: &oneshot::Sender<()>,
    ) -> Result<(Self, Vec<Download>)> {
        let mut archive = open(pack)?;
        let entries = select_entries(&archive, pack, prefixes)?;
        let mut required = BTreeMap::new();
        let mut addons = Vec::new();
        for file in downloads {
            let path = file
                .path
                .strip_prefix(game_dir)
                .map_err(|_| Error::ContentChanged)?;
            if entries.contains_key(pack_key(&zip_path(path)).as_ref()) || preserve(game_dir, path)?
            {
                continue;
            }
            check_target(game_dir, &file.path)?;
            addons.extend(addon_path(path));
            file.insert_unique(&mut required)?;
        }
        fs::create_dir_all(game_dir).map_err(|err| Error::io(game_dir, err))?;
        let stage = staging(game_dir)?;
        let mut replacements = Vec::with_capacity(entries.len());
        let mut ordered: Vec<_> = entries.into_values().collect();
        ordered.sort_unstable_by_key(|(index, _)| *index);
        let mut buffer = vec![0; 64 * 1024];
        for (index, relative) in ordered {
            if preserve(game_dir, &relative)? {
                continue;
            }
            let destination = game_dir.join(&relative);
            check_target(game_dir, &destination)?;
            let entry = archive
                .by_index(index)
                .map_err(|err| Error::io(pack, err.into()))?;
            let temporary = stage.path().join(index.to_string());
            let mut out = File::create_new(&temporary).map_err(|err| Error::io(&temporary, err))?;
            let size = entry.size();
            copy_entry(entry, &mut out, size, &mut buffer, cancel)
                .map_err(|err| Error::io(&destination, err))?;
            replacements.push((temporary, destination));
            addons.extend(addon_path(&relative));
        }
        addons.sort_unstable();
        addons.dedup();
        let files = Self {
            stage,
            replacements,
            addons,
        };
        Ok((files, required.into_values().collect()))
    }

    pub(crate) async fn install(self, game_dir: &Path) -> Result<()> {
        let root = game_dir.to_owned();
        edit(game_dir, move || self.commit(&root, None, || Ok(()))).await
    }

    pub(crate) fn commit(
        self,
        game_dir: &Path,
        previous: Option<&[String]>,
        save: impl FnOnce() -> Result<()>,
    ) -> Result<()> {
        let mut moves = Vec::with_capacity(self.replacements.len());
        for (_, target) in &self.replacements {
            if check_target(game_dir, target)? {
                backup(&mut moves, &self.stage, target);
            }
            let relative = target
                .strip_prefix(game_dir)
                .map_err(|_| Error::ContentChanged)?;
            if preserve(game_dir, relative)? {
                return Err(Error::ContentChanged);
            }
        }
        for (_, target) in &self.replacements {
            let parent = target.parent().ok_or(Error::ContentChanged)?;
            fs::create_dir_all(parent).map_err(|err| Error::io(parent, err))?;
        }
        moves.extend(self.replacements);
        if let Some(old) = previous {
            plan_addons(game_dir, old, &self.addons, &self.stage, &mut moves)?;
        }
        Changes {
            moves,
            stage: Some(self.stage),
        }
        .apply_with(save)
    }
}

fn backup(moves: &mut Vec<(PathBuf, PathBuf)>, stage: &Stage, path: &Path) {
    let saved = stage.path().join(format!("old-{}", moves.len()));
    moves.push((path.to_owned(), saved));
}

fn plan_addons(
    root: &Path,
    old: &[String],
    new: &[String],
    stage: &Stage,
    moves: &mut Vec<(PathBuf, PathBuf)>,
) -> Result<()> {
    let previous: HashSet<_> = old.iter().map(|name| pack_key(name)).collect();
    let retained: HashSet<_> = new.iter().map(|name| pack_key(name)).collect();
    let mut removed = HashSet::new();
    for path in old {
        if retained.contains(&pack_key(base_name(path))) {
            continue;
        }
        let inactive = format!("{path}{DISABLED_SUFFIX}");
        for candidate in [path, &inactive] {
            if retained.contains(&pack_key(candidate))
                || !removed.insert(pack_key(candidate).into_owned())
            {
                continue;
            }
            if let Some(file) = managed_addon(root, candidate)?
                && regular_file(&file)?.is_some()
            {
                backup(moves, stage, &file);
            }
        }
    }

    for path in new {
        let inactive = format!("{path}{DISABLED_SUFFIX}");
        if base_name(path) != path || retained.contains(&pack_key(&inactive)) {
            continue;
        }
        let Some(off) = managed_addon(root, &inactive)? else {
            continue;
        };
        if regular_file(&off)?.is_none() {
            continue;
        }
        backup(moves, stage, &off);
        if previous.contains(&pack_key(path)) {
            moves.push((root.join(path), off));
        }
    }
    Ok(())
}

fn preserve(root: &Path, relative: &Path) -> Result<bool> {
    let mut parts = relative.iter();
    let Some(first) = parts.next() else {
        return Err(Error::ContentChanged);
    };
    let path = if first.eq_ignore_ascii_case("saves") {
        let Some(world) = parts.next() else {
            return Err(Error::ContentChanged);
        };
        root.join(first).join(world)
    } else if first.eq_ignore_ascii_case("screenshots") || first.eq_ignore_ascii_case("servers.dat")
    {
        root.join(relative)
    } else {
        return Ok(false);
    };
    path.try_exists().map_err(|err| Error::io(path, err))
}

fn check_target(base: &Path, path: &Path) -> Result<bool> {
    let relative = path.strip_prefix(base).map_err(|_| Error::ContentChanged)?;
    crate::fs::check_unlinked(base, relative)?;
    Ok(regular_file(path)?.is_some())
}

fn select_entries(
    archive: &ZipArchive<File>,
    pack: &Path,
    prefixes: &[String],
) -> Result<HashMap<String, (usize, PathBuf)>> {
    let mut entries = HashMap::new();
    let mut remaining = crate::archive::ARCHIVE_LIMIT;
    for prefix in prefixes {
        for index in 0..archive.len() {
            let entry = archive
                .by_index_data(index)
                .map_err(|err| Error::io(pack, err.into()))?;
            let name = entry.name().map_err(|err| Error::io(pack, err.into()))?;
            let Some(relative) = name.strip_prefix(prefix) else {
                continue;
            };
            if entry.is_dir() || relative.is_empty() {
                continue;
            }
            if entry.size() > remaining || !entry.is_file() {
                return Err(Error::InvalidPack("unsupported archive entry".into()));
            }
            remaining -= entry.size();
            let path = safe_relative_path(relative)?;
            entries.insert(pack_key(relative).into_owned(), (index, path));
        }
    }
    Ok(entries)
}
