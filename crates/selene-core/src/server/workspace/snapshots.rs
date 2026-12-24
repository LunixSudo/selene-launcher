use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use super::{Engine, Error, Result, Server, history_path, invalid, replace_project, stage_except};
use crate::fs::{check_unlinked, write_atomic_blocking};

const MANUAL: &str = "snapshot-manual-";

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub(in crate::server) id: String,
    timestamp: u64,
    manual: bool,
    engine: Option<Engine>,
    version: Option<String>,
}

fn valid_id(id: &str) -> bool {
    id.strip_prefix("snapshot-").is_some_and(|tail| {
        !tail.is_empty() && tail.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
    })
}

fn read_snapshot(dir: &Path, id: &str) -> Result<(PathBuf, Server)> {
    let root = history_path(dir)?;
    if !valid_id(id) {
        return Err(invalid("invalidPath"));
    }
    let rel = Path::new(id).join("server");
    check_unlinked(&root, &rel)?;
    let source = root.join(rel);
    let owner = dir
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| invalid("invalidPath"))?;
    let server = super::super::registry::descriptor(&source, owner)?;
    let entry = server.engine.entry_point(&server.version, &server.build)?;
    check_unlinked(&source, Path::new(&entry))?;
    if !source
        .join(entry)
        .metadata()
        .is_ok_and(|m| m.is_file() && m.len() > 0)
    {
        return Err(invalid("noServerJar"));
    }
    Ok((source, server))
}

pub fn snapshot_path(dir: &Path, id: &str) -> Result<PathBuf> {
    read_snapshot(dir, id)?;
    Ok(history_path(dir)?.join(id))
}

pub fn create_snapshot(dir: &Path) -> Result<()> {
    let stage = stage_except(dir, |_| true)?;
    let slot = super::snapshot_slot(dir, MANUAL)?;
    let id = slot
        .path()
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| invalid("invalidPath"))?;
    let dest = slot.path().join("server");
    fs::rename(stage.path(), &dest).map_err(|e| Error::io(&dest, e))?;
    read_snapshot(dir, id)?;
    let _ = slot.keep();
    Ok(())
}

pub fn snapshots(dir: &Path) -> Result<Vec<Snapshot>> {
    let root = history_path(dir)?;
    let entries = match fs::read_dir(&root) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(Error::io(&root, e)),
    };
    let mut list = Vec::new();
    for item in entries {
        let item = item.map_err(|e| Error::io(&root, e))?;
        let Ok(id) = item.file_name().into_string() else {
            continue;
        };
        if !valid_id(&id) {
            continue;
        }
        let Ok(metadata) = item.metadata() else {
            continue;
        };
        if !metadata.is_dir() || crate::fs::is_link(&metadata) {
            continue;
        }
        let time = metadata
            .created()
            .or_else(|_| metadata.modified())
            .unwrap_or(UNIX_EPOCH);
        let saved = read_snapshot(dir, &id).ok().map(|(_, server)| server);
        list.push(Snapshot {
            manual: id.starts_with(MANUAL),
            id,
            timestamp: time
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
            engine: saved.as_ref().map(|s| s.engine),
            version: saved.map(|s| s.version),
        });
    }
    list.sort_unstable_by(|a, b| b.timestamp.cmp(&a.timestamp).then_with(|| a.id.cmp(&b.id)));
    Ok(list)
}

pub fn restore_snapshot(dir: &Path, current: &Server, id: &str) -> Result<Server> {
    let (source, mut saved) = read_snapshot(dir, id)?;
    // A port freed since this backup could already belong to another local server.
    saved.port = current.port;
    saved.memory_mb = current.memory_mb;
    saved.name.clone_from(&current.name);
    let stage = stage_except(&source, |name| !name.eq_ignore_ascii_case("eula.txt"))?;
    let eula = dir.join("eula.txt");
    check_unlinked(dir, Path::new("eula.txt"))?;
    if eula.try_exists().map_err(|e| Error::io(&eula, e))? {
        fs::copy(&eula, stage.path().join("eula.txt")).map_err(|e| Error::io(&eula, e))?;
    }
    write_atomic_blocking(
        &stage.path().join("selene-server.json"),
        &serde_json::to_vec_pretty(&saved)?,
    )?;
    replace_project(dir, &stage)?;
    Ok(saved)
}

#[cfg(test)]
mod tests {
    use super::super::reset_world;
    use super::*;

    #[test]
    fn a_manual_copy_keeps_the_engine_and_world_independent_of_the_live_files() {
        let root = tempfile::tempdir().unwrap();
        let (current, dir) = super::super::tests::fixture(root.path());
        fs::write(
            dir.join("selene-server.json"),
            serde_json::to_vec(&current).unwrap(),
        )
        .unwrap();
        fs::create_dir(dir.join("world")).unwrap();
        fs::write(dir.join("world/level.dat"), b"original").unwrap();
        fs::write(dir.join("eula.txt"), b"eula=false").unwrap();
        create_snapshot(&dir).unwrap();
        let list = snapshots(&dir).unwrap();
        assert_eq!(list.len(), 1);
        assert!(list[0].manual);
        let saved = snapshot_path(&dir, &list[0].id).unwrap().join("server");
        fs::write(dir.join("server.jar"), b"other").unwrap();
        fs::write(dir.join("world/level.dat"), b"edited").unwrap();
        assert_eq!(
            fs::read(saved.join("server.jar")).unwrap(),
            b"installed engine"
        );
        assert_eq!(
            fs::read(saved.join("world/level.dat")).unwrap(),
            b"original"
        );
        restore_snapshot(&dir, &current, &list[0].id).unwrap();
        assert_eq!(fs::read(dir.join("world/level.dat")).unwrap(), b"original");
        let list = snapshots(&dir).unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list.iter().filter(|s| s.manual).count(), 1);
    }

    #[test]
    fn incomplete_servers_cannot_publish_new_snapshots() {
        let root = tempfile::tempdir().unwrap();
        let (current, dir) = super::super::tests::fixture(root.path());
        fs::write(
            dir.join("selene-server.json"),
            serde_json::to_vec(&current).unwrap(),
        )
        .unwrap();
        fs::write(dir.join("server.jar"), b"").unwrap();
        assert!(create_snapshot(&dir).is_err());
        assert!(snapshots(&dir).unwrap().is_empty());
        assert!(dir.join("server.properties").exists());
    }

    #[test]
    fn wipe_restores_all_dimensions_and_keeps_a_rollback_point() {
        let root = tempfile::tempdir().unwrap();
        let (mut current, dir) = super::super::tests::fixture(root.path());
        fs::write(
            dir.join("selene-server.json"),
            serde_json::to_vec(&current).unwrap(),
        )
        .unwrap();
        fs::write(dir.join("server.properties"), "level-name=Spawn\n").unwrap();
        for folder in ["Spawn", "Spawn_nether", "Spawn_the_end", "Extra"] {
            fs::create_dir(dir.join(folder)).unwrap();
            fs::write(dir.join(folder).join("level.dat"), folder).unwrap();
        }
        assert!(snapshots(&dir).unwrap().is_empty());
        assert!(!dir.parent().unwrap().join(".history").exists());
        reset_world(&dir, current.engine, None).unwrap();
        assert!(!dir.join("Spawn_nether").exists());
        assert!(!dir.join("Spawn_the_end").exists());
        assert!(dir.join("Extra/level.dat").exists());
        current.port = 25575;
        fs::write(dir.join("eula.txt"), "eula=false").unwrap();
        assert!(restore_snapshot(&dir, &current, "snapshot-../../").is_err());
        let list = snapshots(&dir).unwrap();
        assert_eq!(list.len(), 1);
        assert!(snapshot_path(&dir, "snapshot-../server").is_err());
        assert!(snapshot_path(&dir, "snapshot-missing").is_err());
        let target = snapshot_path(&dir, &list[0].id).unwrap();
        assert_eq!(target, history_path(&dir).unwrap().join(&list[0].id));
        assert!(target.join("server/Spawn/level.dat").is_file());
        let saved = restore_snapshot(&dir, &current, &list[0].id).unwrap();
        assert_eq!(saved.port, 25575);
        assert_eq!(
            fs::read_to_string(dir.join("eula.txt")).unwrap(),
            "eula=false"
        );
        for folder in ["Spawn", "Spawn_nether", "Spawn_the_end"] {
            assert_eq!(
                fs::read_to_string(dir.join(folder).join("level.dat")).unwrap(),
                folder
            );
        }
        assert_eq!(snapshots(&dir).unwrap().len(), 2);
    }
}
