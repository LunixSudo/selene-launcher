//! Worlds, the server list and screenshots inside an instance's game folder.

mod backups;

pub(crate) use backups::unpack_world;
pub use backups::{WorldBackup, back_up_world, restore_world, world_backup_path, world_backups};

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

use fastnbt::Value;
use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::{Error, Result};

const SAVES_DIR: &str = "saves";
const SCREENSHOTS_DIR: &str = "screenshots";
const SERVERS_FILE: &str = "servers.dat";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct World {
    /// Folder name inside `saves`, which is what Quick Play expects.
    pub folder: String,
    pub revision: String,
    pub name: String,
    pub last_played: Option<Timestamp>,
    pub game_mode: Option<GameMode>,
    pub icon: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GameMode {
    Survival,
    Creative,
    Adventure,
    Spectator,
    Hardcore,
}

#[derive(Debug, Deserialize)]
struct LevelDat {
    #[serde(rename = "Data")]
    data: LevelData,
}

#[derive(Debug, Deserialize)]
struct LevelData {
    #[serde(rename = "LevelName")]
    name: Option<String>,
    #[serde(rename = "LastPlayed")]
    last_played: Option<i64>,
    #[serde(rename = "GameType")]
    game_type: Option<i32>,
    #[serde(rename = "hardcore")]
    hardcore: Option<i8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Server {
    pub name: String,
    pub address: String,
    /// Base64 PNG the game saves after pinging the server.
    pub icon: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Screenshot {
    pub path: PathBuf,
    pub name: String,
    pub taken_at: Option<Timestamp>,
    pub size: u64,
}

pub fn saves_dir(game_dir: &Path) -> PathBuf {
    game_dir.join(SAVES_DIR)
}

/// Worlds with a readable `level.dat`, most recently played first.
pub fn worlds(game_dir: &Path) -> Result<Vec<World>> {
    let saves = saves_dir(game_dir);
    crate::fs::check_unlinked(game_dir, Path::new(SAVES_DIR))?;
    let entries = match fs::read_dir(&saves) {
        Ok(entries) => entries,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(Error::io(&saves, err)),
    };

    let mut worlds: Vec<World> = entries
        .flatten()
        .filter_map(|entry| {
            let relative = Path::new(SAVES_DIR).join(entry.file_name());
            crate::fs::check_unlinked(game_dir, &relative.join("level.dat")).ok()?;
            read_world(&entry.path())
        })
        .collect();
    worlds.sort_by(|a, b| {
        b.last_played
            .cmp(&a.last_played)
            .then_with(|| a.folder.cmp(&b.folder))
    });
    Ok(worlds)
}

pub(crate) fn read_nbt(path: &Path) -> Result<Vec<u8>> {
    read_nbt_limited(path, MAX_NBT_BYTES)
}

pub(crate) const MAX_NBT_BYTES: u64 = 64 * 1024 * 1024;

pub(crate) fn read_nbt_limited(path: &Path, limit: u64) -> Result<Vec<u8>> {
    let file = File::open(path).map_err(|err| Error::io(path, err))?;
    crate::fs::read_limited(GzDecoder::new(file), limit).map_err(|err| Error::io(path, err))
}

fn read_world(dir: &Path) -> Option<World> {
    let folder = dir.file_name()?.to_str()?.to_owned();
    let bytes = read_nbt(&dir.join("level.dat")).ok()?;
    let level: LevelDat = fastnbt::from_bytes(&bytes).ok()?;
    let data = level.data;

    let game_mode = match (data.hardcore, data.game_type) {
        (Some(1), _) => Some(GameMode::Hardcore),
        (_, Some(0)) => Some(GameMode::Survival),
        (_, Some(1)) => Some(GameMode::Creative),
        (_, Some(2)) => Some(GameMode::Adventure),
        (_, Some(3)) => Some(GameMode::Spectator),
        _ => None,
    };
    let icon = dir.join("icon.png");
    Some(World {
        name: data
            .name
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| folder.clone()),
        folder,
        revision: crate::download::sha1_bytes(&bytes),
        last_played: data
            .last_played
            .and_then(|millis| Timestamp::from_millisecond(millis).ok()),
        game_mode,
        icon: icon
            .symlink_metadata()
            .ok()
            .filter(|m| m.is_file() && !crate::fs::is_link(m))
            .map(|_| icon),
    })
}

impl World {
    fn level(&self, game_dir: &Path) -> Result<(PathBuf, Vec<u8>)> {
        let dir = world_dir(game_dir, &self.folder)?;
        let bytes = read_nbt(&dir.join("level.dat"))?;
        if crate::download::sha1_bytes(&bytes) != self.revision {
            return Err(Error::SaveChanged);
        }
        Ok((dir, bytes))
    }

    pub fn current_dir(&self, game_dir: &Path) -> Result<PathBuf> {
        self.level(game_dir).map(|(dir, _)| dir)
    }
}

/// Returns the folder Quick Play should use, even if the directory was locked.
pub fn rename_world(game_dir: &Path, world: &World, name: &str) -> Result<String> {
    let (dir, bytes) = world.level(game_dir)?;
    let folder = world.folder.as_str();
    let path = dir.join("level.dat");
    let mut level: Value = fastnbt::from_bytes(&bytes)?;
    let Value::Compound(root) = &mut level else {
        return Err(Error::io(&path, std::io::ErrorKind::InvalidData.into()));
    };
    let Some(Value::Compound(data)) = root.get_mut("Data") else {
        return Err(Error::io(&path, std::io::ErrorKind::InvalidData.into()));
    };
    data.insert("LevelName".into(), Value::String(name.to_owned()));

    let mut gz = GzEncoder::new(Vec::new(), Compression::default());
    gz.write_all(&fastnbt::to_bytes(&level)?)
        .map_err(|err| Error::io(&path, err))?;
    let bytes = gz.finish().map_err(|err| Error::io(&path, err))?;
    world.current_dir(game_dir)?;
    crate::fs::write_atomic_blocking(&path, &bytes)?;

    let new_folder = folder_for(&saves_dir(game_dir), name, folder);
    if new_folder != folder && fs::rename(dir, saves_dir(game_dir).join(&new_folder)).is_ok() {
        return Ok(new_folder);
    }
    Ok(folder.to_owned())
}

fn world_stem(name: &str) -> String {
    // Leave room for a backup timestamp on filesystems with a 255-byte name limit.
    let clean: String = name[..name.floor_char_boundary(218)]
        .chars()
        .map(|ch| {
            if ch.is_control() || r#"<>:"/\|?*"#.contains(ch) {
                '_'
            } else {
                ch
            }
        })
        .collect();
    let mut stem = clean.trim_end_matches(['.', ' ']).trim_start().to_owned();
    if stem.is_empty() {
        return "World".into();
    }
    if !crate::fs::portable_name(&stem) {
        let end = stem.find('.').unwrap_or(stem.len());
        stem.insert(end, '_');
    }
    stem
}

fn folder_for(saves: &Path, name: &str, current: &str) -> String {
    let base = world_stem(name);
    let free = |candidate: &str| {
        candidate == current
            || (cfg!(windows) && candidate.eq_ignore_ascii_case(current))
            || saves.join(candidate).symlink_metadata().is_err()
    };
    if free(&base) {
        return base;
    }
    let mut i = 2;
    loop {
        let candidate = format!("{base} ({i})");
        if free(&candidate) {
            return candidate;
        }
        i += 1;
    }
}

/// Resolves a world folder, refusing names that would point outside `saves`.
pub fn world_dir(game_dir: &Path, folder: &str) -> Result<PathBuf> {
    let dir = saves_dir(game_dir).join(folder);
    if !crate::fs::is_plain_name(folder) {
        return Err(Error::io(&dir, std::io::ErrorKind::InvalidInput.into()));
    }
    crate::fs::check_unlinked(
        game_dir,
        &Path::new(SAVES_DIR).join(folder).join("level.dat"),
    )?;
    if dir.is_dir() {
        Ok(dir)
    } else {
        Err(Error::io(
            dir,
            std::io::Error::from(std::io::ErrorKind::NotFound),
        ))
    }
}

type Tags = HashMap<String, Value>;

#[derive(Default)]
struct ServerList {
    root: Tags,
    entries: Vec<(Server, Tags)>,
}

/// The multiplayer list as the game shows it.
pub fn servers(game_dir: &Path) -> Result<Vec<Server>> {
    Ok(read_servers(game_dir)?
        .entries
        .into_iter()
        .map(|(server, _)| server)
        .collect())
}

/// Only missing files count as empty. Skipping even one malformed entry would lose it
/// when the player next saves the list.
fn read_servers(game_dir: &Path) -> Result<ServerList> {
    crate::fs::check_unlinked(game_dir, Path::new(SERVERS_FILE))?;
    let path = game_dir.join(SERVERS_FILE);
    let file = match File::open(&path) {
        Ok(file) => file,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(ServerList::default()),
        Err(err) => return Err(Error::io(&path, err)),
    };
    if file.metadata().is_ok_and(|info| info.len() > MAX_NBT_BYTES) {
        return Err(Error::InvalidServerList);
    }
    let bytes =
        crate::fs::read_limited(file, MAX_NBT_BYTES).map_err(|err| Error::io(&path, err))?;
    let data = fastnbt::from_bytes(&bytes).map_err(|_| Error::InvalidServerList)?;
    let Value::Compound(mut root) = data else {
        return Err(Error::InvalidServerList);
    };
    let Some(Value::List(list)) = root.remove("servers") else {
        return Err(Error::InvalidServerList);
    };

    let mut entries = Vec::with_capacity(list.len());
    for entry in list {
        let Value::Compound(mut tags) = entry else {
            return Err(Error::InvalidServerList);
        };
        let Some(Value::String(name)) = tags.remove("name") else {
            return Err(Error::InvalidServerList);
        };
        let Some(Value::String(address)) = tags.remove("ip") else {
            return Err(Error::InvalidServerList);
        };
        let icon = match tags.get("icon") {
            Some(Value::String(icon)) => Some(icon.clone()),
            None => None,
            Some(_) => return Err(Error::InvalidServerList),
        };
        entries.push((
            Server {
                name,
                address,
                icon,
            },
            tags,
        ));
    }
    Ok(ServerList { root, entries })
}

pub fn save_servers(game_dir: &Path, servers: &[Server], expected: &[Server]) -> Result<()> {
    let ServerList { mut root, entries } = read_servers(game_dir)?;
    if !entries.iter().map(|(server, _)| server).eq(expected) {
        return Err(Error::ServerListChanged);
    }
    // A server's icon and resource-pack permissions belong to its address.
    // Different profiles can point to the same address.
    let mut by_address: HashMap<String, Vec<(String, Tags)>> = HashMap::new();
    for (server, tags) in entries {
        by_address
            .entry(server.address)
            .or_default()
            .push((server.name, tags));
    }
    let entries = servers
        .iter()
        .map(|server| {
            let mut tags = by_address
                .get_mut(&server.address)
                .filter(|matches| !matches.is_empty())
                .map(|matches| {
                    let index = matches
                        .iter()
                        .position(|(name, _)| *name == server.name)
                        .unwrap_or(0);
                    matches.remove(index).1
                })
                .unwrap_or_default();
            tags.insert("name".into(), Value::String(server.name.clone()));
            tags.insert("ip".into(), Value::String(server.address.clone()));
            Value::Compound(tags)
        })
        .collect();
    root.insert("servers".into(), Value::List(entries));
    let bytes = fastnbt::to_bytes(&Value::Compound(root))?;
    if bytes.len() as u64 > MAX_NBT_BYTES {
        return Err(Error::InvalidServerList);
    }
    crate::fs::write_atomic_blocking(&game_dir.join(SERVERS_FILE), &bytes)
}

fn screenshot_name(name: &str) -> bool {
    !name.starts_with('.')
        && crate::fs::is_plain_name(name)
        && Path::new(name)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
}

pub fn screenshots(game_dir: &Path) -> Result<Vec<Screenshot>> {
    crate::fs::check_unlinked(game_dir, Path::new(SCREENSHOTS_DIR))?;
    let dir = game_dir.join(SCREENSHOTS_DIR);
    let entries = match fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(Error::io(&dir, err)),
    };
    let mut shots = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|err| Error::io(&dir, err))?;
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        if !screenshot_name(&name) {
            continue;
        }
        let Ok(meta) = entry.metadata() else { continue };
        if meta.is_file() && !crate::fs::is_link(&meta) {
            shots.push(Screenshot {
                name,
                size: meta.len(),
                taken_at: modified_at(&meta),
                path: entry.path(),
            });
        }
    }
    shots.sort_by(|a, b| {
        b.taken_at
            .cmp(&a.taken_at)
            .then_with(|| a.name.cmp(&b.name))
    });
    Ok(shots)
}

fn modified_at(meta: &fs::Metadata) -> Option<Timestamp> {
    meta.modified()
        .ok()
        .and_then(|time| Timestamp::try_from(time).ok())
}

fn checked_file(
    game_dir: &Path,
    relative: &Path,
    size: u64,
    modified: Option<Timestamp>,
) -> Result<PathBuf> {
    crate::fs::check_unlinked(game_dir, relative)?;
    let path = game_dir.join(relative);
    let meta = path.symlink_metadata().map_err(|err| {
        if err.kind() == std::io::ErrorKind::NotFound {
            Error::SaveChanged
        } else {
            Error::io(&path, err)
        }
    })?;
    if !meta.is_file()
        || crate::fs::is_link(&meta)
        || meta.len() != size
        || modified_at(&meta) != modified
    {
        return Err(Error::SaveChanged);
    }
    Ok(path)
}

impl Screenshot {
    pub fn current_path(&self, game_dir: &Path) -> Result<PathBuf> {
        if !screenshot_name(&self.name) {
            return Err(Error::SaveChanged);
        }
        let relative = Path::new(SCREENSHOTS_DIR).join(&self.name);
        if game_dir.join(&relative) != self.path {
            return Err(Error::SaveChanged);
        }
        checked_file(game_dir, &relative, self.size, self.taken_at)
    }
}

#[cfg(test)]
mod tests;
