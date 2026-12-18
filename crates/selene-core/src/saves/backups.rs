use std::cmp::Reverse;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};

use jiff::Timestamp;
use serde::Serialize;
use zip::write::SimpleFileOptions;

use super::{SAVES_DIR, folder_for, read_world, saves_dir, world_dir};
use crate::fs::{check_unlinked, is_link, portable_name};
use crate::{Error, Result, archive};

const BACKUPS_DIR: &str = "backups";

#[derive(Debug, Serialize, serde::Deserialize)]
pub struct WorldBackup {
    pub file: String,
    pub size: u64,
    pub modified: Option<Timestamp>,
}

impl WorldBackup {
    fn from_metadata(file: String, meta: &fs::Metadata) -> Self {
        Self {
            file,
            size: meta.len(),
            modified: modified_at(meta),
        }
    }
}

fn modified_at(meta: &fs::Metadata) -> Option<Timestamp> {
    meta.modified()
        .ok()
        .and_then(|time| Timestamp::try_from(time).ok())
}

fn is_backup(name: &str) -> bool {
    portable_name(name)
        && Path::new(name)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("zip"))
}

pub fn world_backups(game_dir: &Path) -> Result<Vec<WorldBackup>> {
    check_unlinked(game_dir, Path::new(BACKUPS_DIR))?;
    let dir = game_dir.join(BACKUPS_DIR);
    let entries = match fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(Error::io(&dir, err)),
    };
    let mut backups = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|err| Error::io(&dir, err))?;
        let Ok(file) = entry.file_name().into_string() else {
            continue;
        };
        if !is_backup(&file) {
            continue;
        }
        let meta = entry
            .metadata()
            .map_err(|err| Error::io(entry.path(), err))?;
        if meta.is_file() && !is_link(&meta) {
            backups.push(WorldBackup::from_metadata(file, &meta));
        }
    }
    backups.sort_by_key(|backup| Reverse(backup.modified));
    Ok(backups)
}

/// Packs a world into `backups/<folder>-<time>.zip` and returns the archive's path.
pub fn back_up_world(game_dir: &Path, folder: &str) -> Result<PathBuf> {
    let world = world_dir(game_dir, folder)?;
    check_unlinked(game_dir, Path::new(BACKUPS_DIR))?;
    let backups = game_dir.join(BACKUPS_DIR);
    fs::create_dir_all(&backups).map_err(|err| Error::io(&backups, err))?;
    let out = backups.join(format!(
        "{folder}-{}.zip",
        Timestamp::now().strftime("%Y-%m-%d_%H-%M-%S-%9f")
    ));
    let mut temp =
        tempfile::NamedTempFile::new_in(&backups).map_err(|err| Error::io(&backups, err))?;
    let mut zip = zip::ZipWriter::new(temp.as_file_mut());
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let mut files = 0;
    let mut left = archive::ARCHIVE_LIMIT;
    let mut stack = vec![world];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir).map_err(|err| Error::io(&dir, err))? {
            let path = entry.map_err(|err| Error::io(&dir, err))?.path();
            let meta = path
                .symlink_metadata()
                .map_err(|err| Error::io(&path, err))?;
            if is_link(&meta) || !(meta.is_file() || meta.is_dir()) {
                continue;
            }
            if meta.is_dir() {
                stack.push(path);
                continue;
            }
            // The game holds this lock while the world is open; it is never needed in a backup.
            if path.file_name().is_some_and(|name| name == "session.lock") {
                continue;
            }
            let Ok(relative) = path.strip_prefix(game_dir.join(SAVES_DIR)) else {
                continue;
            };
            let name = relative
                .to_str()
                .ok_or(Error::InvalidArchive)?
                .replace(std::path::MAIN_SEPARATOR, "/");
            files += 1;
            if files > archive::ENTRY_LIMIT || archive::relative(&name).is_none() {
                return Err(Error::InvalidArchive);
            }
            left = left.checked_sub(meta.len()).ok_or(Error::InvalidArchive)?;
            zip.start_file(name, options)
                .map_err(|err| Error::io(&out, err.into()))?;
            let mut input = File::open(&path).map_err(|err| Error::io(&path, err))?;
            std::io::copy(&mut input, &mut zip).map_err(|err| Error::io(&out, err))?;
        }
    }
    zip.finish().map_err(|err| Error::io(&out, err.into()))?;
    temp.persist_noclobber(&out)
        .map_err(|err| Error::io(&out, err.error))?;
    Ok(out)
}

/// Both the game and the launcher wrap the world in a folder. A ZIP made by hand
/// may instead contain level.dat directly at the root.
pub(crate) fn unpack_world(path: &Path, stage: &Path) -> Result<PathBuf> {
    let mut zip = archive::open(path)?;
    let root = stage.join("World");
    fs::create_dir(&root).map_err(|err| Error::io(&root, err))?;
    archive::unpack(&mut zip, &root, |name| {
        Ok(!name
            .rsplit('/')
            .next()
            .is_some_and(|part| part.eq_ignore_ascii_case("session.lock")))
    })?;
    let world = if root.join("level.dat").is_file() {
        root
    } else {
        let mut entries = fs::read_dir(&root).map_err(|err| Error::io(&root, err))?;
        let entry = entries
            .next()
            .transpose()
            .map_err(|err| Error::io(&root, err))?
            .ok_or(Error::InvalidArchive)?;
        if entries.next().is_some() {
            return Err(Error::InvalidArchive);
        }
        entry.path()
    };
    read_world(&world).ok_or(Error::InvalidArchive)?;
    Ok(world)
}

fn archive_path(game_dir: &Path, file: &str) -> Result<PathBuf> {
    if !is_backup(file) {
        return Err(Error::InvalidArchive);
    }
    let relative = Path::new(BACKUPS_DIR).join(file);
    check_unlinked(game_dir, &relative)?;
    let path = game_dir.join(relative);
    if !path.is_file() {
        return Err(Error::InvalidArchive);
    }
    Ok(path)
}

pub fn world_backup_path(game_dir: &Path, backup: &WorldBackup) -> Result<PathBuf> {
    let path = archive_path(game_dir, &backup.file)?;
    let meta = path.symlink_metadata().map_err(|e| Error::io(&path, e))?;
    if !meta.is_file()
        || is_link(&meta)
        || meta.len() != backup.size
        || modified_at(&meta) != backup.modified
    {
        return Err(Error::InvalidArchive);
    }
    Ok(path)
}

pub fn restore_world(game_dir: &Path, file: &str) -> Result<String> {
    let archive = archive_path(game_dir, file)?;
    check_unlinked(game_dir, Path::new(SAVES_DIR))?;

    // Keep partial worlds outside saves, even if the launcher exits mid-copy.
    let stage = tempfile::tempdir_in(game_dir).map_err(|err| Error::io(game_dir, err))?;
    let world = unpack_world(&archive, stage.path())?;
    let name = world
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or(Error::InvalidArchive)?;
    let saves = saves_dir(game_dir);
    fs::create_dir_all(&saves).map_err(|err| Error::io(&saves, err))?;
    let folder = folder_for(&saves, name, "");
    let dest = saves.join(&folder);
    fs::rename(&world, &dest).map_err(|err| Error::io(&dest, err))?;
    Ok(folder)
}
