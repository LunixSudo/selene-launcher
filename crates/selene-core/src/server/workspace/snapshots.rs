use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use super::{Engine, Error, Result, Server, history_path, invalid, replace_project, stage_except};
use crate::fs::{check_unlinked, read_limited, write_atomic_blocking};

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    id: String,
    timestamp: u64,
    engine: Engine,
    version: String,
}

fn read_snapshot(dir: &Path, id: &str) -> Result<(PathBuf, Server)> {
    let root = history_path(dir)?;
    if !id.starts_with("snapshot-") || !id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-') {
        return Err(invalid("invalidPath"));
    }
    let file = Path::new(id).join("server/selene-server.json");
    check_unlinked(&root, &file)?;
    let path = root.join(file);
    let read = fs::File::open(&path)
        .and_then(|f| read_limited(f, 16 * 1024))
        .map_err(|e| Error::io(&path, e))?;
    let server = serde_json::from_slice::<Server>(&read)?;
    let owner = dir
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| invalid("invalidPath"))?;
    super::super::validate_server(&server, owner)?;
    let source = root.join(id).join("server");
    let entry = server.engine.entry_point(&server.version, &server.build)?;
    check_unlinked(&source, Path::new(&entry))?;
    if !source.join(entry).is_file() {
        return Err(invalid("noServerJar"));
    }
    Ok((source, server))
}

pub fn snapshot_path(dir: &Path, id: &str) -> Result<PathBuf> {
    read_snapshot(dir, id)?;
    Ok(history_path(dir)?.join(id))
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
        let id = item.file_name().to_string_lossy().into_owned();
        if !id.starts_with("snapshot-") {
            continue;
        }
        let (_, server) = read_snapshot(dir, &id)?;
        let metadata = item.metadata().map_err(|e| Error::io(item.path(), e))?;
        let time = metadata
            .created()
            .or_else(|_| metadata.modified())
            .map_err(|e| Error::io(item.path(), e))?;
        list.push(Snapshot {
            id,
            timestamp: time
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
            engine: server.engine,
            version: server.version,
        });
    }
    list.sort_by_key(|s| std::cmp::Reverse(s.timestamp));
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
        reset_world(&dir, None).unwrap();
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
