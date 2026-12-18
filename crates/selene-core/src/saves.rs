//! Worlds, the server list and screenshots inside an instance's game folder.

mod backups;

pub(crate) use backups::unpack_world;
pub use backups::{WorldBackup, back_up_world, restore_world, world_backup_path, world_backups};

use std::cmp::Reverse;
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct World {
    /// Folder name inside `saves`, which is what Quick Play expects.
    pub folder: String,
    pub name: String,
    pub last_played: Option<Timestamp>,
    pub game_mode: Option<GameMode>,
    pub icon: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Screenshot {
    pub path: PathBuf,
    pub name: String,
    pub taken_at: Option<Timestamp>,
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
    worlds.sort_by_key(|world| Reverse(world.last_played));
    Ok(worlds)
}

fn read_level(path: &Path) -> Result<Vec<u8>> {
    const MAX_LEVEL_BYTES: u64 = 64 * 1024 * 1024;
    let file = File::open(path).map_err(|err| Error::io(path, err))?;
    crate::fs::read_limited(GzDecoder::new(file), MAX_LEVEL_BYTES)
        .map_err(|err| Error::io(path, err))
}

fn read_world(dir: &Path) -> Option<World> {
    let folder = dir.file_name()?.to_str()?.to_owned();
    let bytes = read_level(&dir.join("level.dat")).ok()?;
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

/// Changes the displayed name and tries to keep the folder name in sync.
pub fn rename_world(game_dir: &Path, folder: &str, name: &str) -> Result<()> {
    let path = world_dir(game_dir, folder)?.join("level.dat");
    let bytes = read_level(&path)?;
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
    crate::fs::write_atomic_blocking(&path, &bytes)?;

    // The folder follows the name, picked the way the game picks one for a new world. A
    // folder in use keeps its old name; the world is renamed in the game either way.
    let new_folder = folder_for(&saves_dir(game_dir), name, folder);
    if new_folder != folder {
        let _ = std::fs::rename(
            saves_dir(game_dir).join(folder),
            saves_dir(game_dir).join(&new_folder),
        );
    }
    Ok(())
}

/// A folder name for a world called `name`: characters Windows forbids become `_`, names
/// Windows reserves get a `_` after them, and a taken name gets ` (2)`, ` (3)` and so on.
/// `current` counts as free, so renaming to a similar name keeps the folder.
fn folder_for(saves: &Path, name: &str, current: &str) -> String {
    const RESERVED: [&str; 22] = [
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
        "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    let cleaned: String = name
        .chars()
        .map(|ch| {
            if ch.is_control() || r#"<>:"/\|?*"#.contains(ch) {
                '_'
            } else {
                ch
            }
        })
        .collect();
    let trimmed = cleaned.trim_end_matches(['.', ' ']).trim_start();
    let mut base = if trimmed.is_empty() { "World" } else { trimmed }.to_owned();
    let stem = base.split('.').next().unwrap_or_default();
    if RESERVED
        .iter()
        .any(|reserved| reserved.eq_ignore_ascii_case(stem))
    {
        base.push('_');
    }
    let free = |candidate: &str| {
        candidate.eq_ignore_ascii_case(current) || saves.join(candidate).symlink_metadata().is_err()
    };
    if free(&base) {
        return base;
    }
    let mut n = 2;
    loop {
        let candidate = format!("{base} ({n})");
        if free(&candidate) {
            return candidate;
        }
        n += 1;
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
    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(ServerList::default()),
        Err(err) => return Err(Error::io(&path, err)),
    };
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
    crate::fs::write_atomic_blocking(&game_dir.join(SERVERS_FILE), &bytes)
}

/// Screenshots, newest first.
pub fn screenshots(game_dir: &Path) -> Result<Vec<Screenshot>> {
    crate::fs::check_unlinked(game_dir, Path::new(SCREENSHOTS_DIR))?;
    let dir = game_dir.join(SCREENSHOTS_DIR);
    let entries = match fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(Error::io(&dir, err)),
    };
    let mut shots: Vec<Screenshot> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
        })
        .filter(|path| {
            path.symlink_metadata()
                .is_ok_and(|m| m.is_file() && !crate::fs::is_link(&m))
        })
        .map(|path| Screenshot {
            name: path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default(),
            taken_at: fs::metadata(&path)
                .and_then(|meta| meta.modified())
                .ok()
                .and_then(|modified| Timestamp::try_from(modified).ok()),
            path,
        })
        .collect();
    shots.sort_by_key(|shot| Reverse(shot.taken_at));
    Ok(shots)
}

/// Resolves a screenshot by file name, refusing names that would point elsewhere. Only PNG
/// files count, as in [`screenshots`], so opening one never runs a program left in the folder.
pub fn screenshot_path(game_dir: &Path, name: &str) -> Result<PathBuf> {
    let path = game_dir.join(SCREENSHOTS_DIR).join(name);
    crate::fs::check_unlinked(game_dir, &Path::new(SCREENSHOTS_DIR).join(name))?;
    let png = path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("png"));
    if !crate::fs::is_plain_name(name) || name.starts_with('.') || !png || !path.is_file() {
        return Err(Error::io(
            path,
            std::io::Error::from(std::io::ErrorKind::NotFound),
        ));
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_level(dir: &Path, name: &str, last_played: i64, game_type: i32) {
        let level = Value::Compound(HashMap::from([(
            "Data".into(),
            Value::Compound(HashMap::from([
                ("LevelName".into(), Value::String(name.into())),
                ("LastPlayed".into(), Value::Long(last_played)),
                ("GameType".into(), Value::Int(game_type)),
            ])),
        )]));
        fs::create_dir_all(dir).unwrap();
        let mut gz = GzEncoder::new(
            File::create(dir.join("level.dat")).unwrap(),
            Compression::default(),
        );
        gz.write_all(&fastnbt::to_bytes(&level).unwrap()).unwrap();
        gz.finish().unwrap();
    }

    #[test]
    fn reads_worlds_newest_first() {
        let dir = tempfile::tempdir().unwrap();
        write_level(&dir.path().join("saves/old"), "Old world", 1_000, 0);
        write_level(&dir.path().join("saves/new"), "Creative", 2_000, 1);
        fs::create_dir_all(dir.path().join("saves/broken")).unwrap();

        let worlds = worlds(dir.path()).unwrap();
        assert_eq!(worlds.len(), 2);
        assert_eq!(worlds[0].folder, "new");
        assert_eq!(worlds[0].game_mode, Some(GameMode::Creative));
        assert_eq!(worlds[1].name, "Old world");
    }

    #[test]
    fn a_local_server_accepts_a_world_backed_up_by_the_launcher() {
        let base = tempfile::tempdir().unwrap();
        let game = base.path().join("instance");
        write_level(&game.join("saves/Spawn"), "Spawn", 1_000, 1);
        let archive = back_up_world(&game, "Spawn").unwrap();
        let server = base.path().join("server-0000000000000001");
        write_level(&server.join("survival"), "Previous", 2_000, 0);
        fs::write(server.join("server.properties"), "level-name=survival\n").unwrap();
        crate::server::workspace::reset_world(&server, Some(&archive)).unwrap();
        assert_eq!(read_world(&server.join("survival")).unwrap().name, "Spawn");
        let history = crate::server::workspace::history(&server).unwrap();
        let snapshot = fs::read_dir(history)
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        assert_eq!(
            read_world(&snapshot.join("server/survival")).unwrap().name,
            "Previous"
        );
    }

    #[test]
    fn restores_copies_without_replacing_saved_or_unreadable_worlds() {
        let dir = tempfile::tempdir().unwrap();
        let game = dir.path();
        assert!(world_backups(game).unwrap().is_empty());
        let original = game.join("saves/Home");
        write_level(&original, "Old", 1_000, 0);
        fs::create_dir(original.join("region")).unwrap();
        fs::write(original.join("region/r.0.0.mca"), b"region").unwrap();
        fs::write(original.join("session.lock"), b"locked").unwrap();
        let archive = back_up_world(game, "Home").unwrap();
        let bytes = fs::read(&archive).unwrap();
        write_level(&original, "Current", 2_000, 1);
        fs::create_dir(game.join("saves/Home (2)")).unwrap();
        fs::write(game.join("backups/notes.txt"), b"notes").unwrap();
        fs::create_dir(game.join("backups/folder.zip")).unwrap();
        let backups = world_backups(game).unwrap();
        assert_eq!(backups.len(), 1);
        assert_eq!(backups[0].size, bytes.len() as u64);
        for expected in ["Home (3)", "Home (4)"] {
            let folder = restore_world(game, &backups[0].file).unwrap();
            assert_eq!(folder, expected);
            let copy = game.join("saves").join(folder);
            assert_eq!(read_world(&copy).unwrap().name, "Old");
            assert_eq!(fs::read(copy.join("region/r.0.0.mca")).unwrap(), b"region");
            assert!(!copy.join("session.lock").exists());
        }
        assert_eq!(read_world(&original).unwrap().name, "Current");
        assert_eq!(fs::read(archive).unwrap(), bytes);
    }

    #[test]
    fn only_a_current_backup_can_be_sent_to_trash() {
        let temp = tempfile::tempdir().unwrap();
        let game = temp.path();
        let dir = game.join("backups");
        fs::create_dir(&dir).unwrap();
        let file = dir.join("home.zip");
        fs::write(&file, b"old").unwrap();
        let item = || world_backups(game).unwrap().pop().unwrap();
        assert_eq!(world_backup_path(game, &item()).unwrap(), file);
        for name in ["../home.zip", "home.json", "sub/home.zip", "folder.zip"] {
            let backup = WorldBackup {
                file: name.into(),
                ..item()
            };
            assert!(world_backup_path(game, &backup).is_err());
        }
        let old = item();
        fs::write(&file, b"replacement").unwrap();
        assert!(world_backup_path(game, &old).is_err());
        assert_eq!(fs::read(file).unwrap(), b"replacement");
    }

    fn backup_fixture(game: &Path, entries: &[(&str, &[u8])]) {
        let dir = game.join("backups");
        fs::create_dir_all(&dir).unwrap();
        let mut zip = zip::ZipWriter::new(File::create(dir.join("test.zip")).unwrap());
        let options = zip::write::SimpleFileOptions::default();
        for &(name, data) in entries {
            if name == "symlink" {
                zip.add_symlink(name, "../outside", options).unwrap();
            } else {
                zip.start_file(name, options).unwrap();
                zip.write_all(data).unwrap();
            }
        }
        zip.finish().unwrap();
    }

    #[test]
    fn restores_a_flat_backup_even_if_saves_is_missing() {
        let dir = tempfile::tempdir().unwrap();
        let game = dir.path();
        write_level(game, "Flat", 1_000, 0);
        let level = fs::read(game.join("level.dat")).unwrap();
        backup_fixture(game, &[("level.dat", &level), ("session.lock", b"stale")]);
        let folder = restore_world(game, "test.zip").unwrap();
        assert_eq!(worlds(game).unwrap()[0].name, "Flat");
        assert!(
            !game
                .join("saves")
                .join(folder)
                .join("session.lock")
                .exists()
        );
    }

    #[test]
    fn restores_windows_zip_paths_and_skips_stale_locks() {
        let dir = tempfile::tempdir().unwrap();
        let game = dir.path();
        write_level(game, "Home", 1_000, 0);
        let level = fs::read(game.join("level.dat")).unwrap();
        backup_fixture(
            game,
            &[
                (r"Home\level.dat", &level),
                (r"Home\region\r.0.0.mca", b"region"),
                (r"Home\session.lock", b"stale"),
            ],
        );
        assert_eq!(restore_world(game, "test.zip").unwrap(), "Home");
        assert_eq!(
            fs::read(game.join("saves/Home/region/r.0.0.mca")).unwrap(),
            b"region"
        );
        assert!(!game.join("saves/Home/session.lock").exists());
    }

    #[test]
    fn rejects_damaged_and_ambiguous_backups_before_publishing_any_files() {
        let dir = tempfile::tempdir().unwrap();
        let game = dir.path();
        write_level(&game.join("saves/Keep"), "Keep", 1_000, 0);
        let level = fs::read(game.join("saves/Keep/level.dat")).unwrap();
        for name in [
            "../escape",
            "/absolute",
            "C:/drive",
            "other/level.dat",
            "symlink",
            "Home/CON.txt",
            r"Home\..\file",
            r"Home/..\file",
            r"C:\drive",
            r"\\server\share",
            r"Home\NUL.txt",
            r"Home\level.dat",
        ] {
            backup_fixture(game, &[("Home/level.dat", &level), (name, b"data")]);
            assert!(restore_world(game, "test.zip").is_err(), "{name}");
        }
        backup_fixture(game, &[("level.dat", b"broken")]);
        assert!(restore_world(game, "test.zip").is_err());
        fs::write(game.join("backups/test.zip"), b"broken").unwrap();
        for name in ["test.zip", "../other.zip", "missing.zip", "note.txt"] {
            assert!(restore_world(game, name).is_err());
        }
        assert_eq!(fs::read_dir(game).unwrap().count(), 2);
        assert_eq!(fs::read_dir(game.join("saves")).unwrap().count(), 1);
        assert_eq!(fs::read(game.join("saves/Keep/level.dat")).unwrap(), level);
    }

    #[test]
    fn backs_up_worlds_without_the_lock() {
        let dir = tempfile::tempdir().unwrap();
        let world = dir.path().join("saves/home");
        write_level(&world, "Home", 0, 0);
        fs::write(world.join("session.lock"), b"x").unwrap();

        let backup = back_up_world(dir.path(), "home").unwrap();
        let archive = zip::ZipArchive::new(File::open(backup).unwrap()).unwrap();
        let names: Vec<String> = archive
            .file_names()
            .map(|name| name.unwrap().into_owned())
            .collect();
        assert_eq!(names, ["home/level.dat"]);
    }

    #[test]
    fn renames_worlds() {
        let dir = tempfile::tempdir().unwrap();
        write_level(&dir.path().join("saves/home"), "Home", 0, 0);

        rename_world(dir.path(), "home", "Castle").unwrap();

        let worlds = worlds(dir.path()).unwrap();
        assert_eq!(worlds[0].name, "Castle");
        assert_eq!(worlds[0].folder, "Castle");
        assert_eq!(worlds[0].game_mode, Some(GameMode::Survival));
    }

    #[test]
    fn picks_folder_names_windows_accepts() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("Castle")).unwrap();
        assert_eq!(folder_for(dir.path(), "Castle", "home"), "Castle (2)");
        assert_eq!(folder_for(dir.path(), "castle", "Castle"), "castle");
        assert_eq!(folder_for(dir.path(), "a/b: c?", "home"), "a_b_ c_");
        assert_eq!(folder_for(dir.path(), "con", "home"), "con_");
        assert_eq!(folder_for(dir.path(), "Base. ", "home"), "Base");
        assert_eq!(folder_for(dir.path(), "...", "home"), "World");
    }

    #[test]
    fn refuses_paths_outside_saves() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("saves")).unwrap();
        assert!(world_dir(dir.path(), "..").is_err());
        assert!(world_dir(dir.path(), "../saves").is_err());
    }

    #[test]
    fn keeps_unknown_server_fields() {
        let dir = tempfile::tempdir().unwrap();
        let first = Server {
            name: "Hub".into(),
            address: "mc.example.com".into(),
            icon: None,
        };
        save_servers(dir.path(), std::slice::from_ref(&first), &[]).unwrap();
        assert!(matches!(
            save_servers(dir.path(), &[], &[]),
            Err(Error::ServerListChanged)
        ));

        let mut root: Value =
            fastnbt::from_bytes(&fs::read(dir.path().join(SERVERS_FILE)).unwrap()).unwrap();
        if let Value::Compound(root) = &mut root
            && let Some(Value::List(entries)) = root.get_mut("servers")
            && let Value::Compound(entry) = &mut entries[0]
        {
            entry.insert("acceptTextures".into(), Value::Byte(1));
            root.insert("custom".into(), Value::Int(17));
        }
        fs::write(
            dir.path().join(SERVERS_FILE),
            fastnbt::to_bytes(&root).unwrap(),
        )
        .unwrap();

        let renamed = Server {
            name: "Lobby".into(),
            ..first.clone()
        };
        save_servers(dir.path(), &[renamed], &[first]).unwrap();
        let saved: Value =
            fastnbt::from_bytes(&fs::read(dir.path().join(SERVERS_FILE)).unwrap()).unwrap();
        let text = format!("{saved:?}");
        assert!(text.contains("acceptTextures"));
        assert!(text.contains("custom"));
        assert_eq!(servers(dir.path()).unwrap()[0].name, "Lobby");
    }

    #[test]
    fn never_replaces_unreadable_or_partial_server_lists() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(SERVERS_FILE);
        let malformed = Value::Compound(HashMap::from([(
            "servers".into(),
            Value::List(vec![Value::Compound(HashMap::new())]),
        )]));
        for bytes in [
            vec![1, 2, 3],
            fastnbt::to_bytes(&Value::Compound(HashMap::new())).unwrap(),
            fastnbt::to_bytes(&malformed).unwrap(),
        ] {
            fs::write(&path, &bytes).unwrap();
            assert!(matches!(servers(dir.path()), Err(Error::InvalidServerList)));
            assert!(matches!(
                save_servers(dir.path(), &[], &[]),
                Err(Error::InvalidServerList)
            ));
            assert_eq!(fs::read(&path).unwrap(), bytes);
        }
    }
}
