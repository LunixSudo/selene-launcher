use std::fs;
use std::io;
use std::path::Path;
use std::sync::{PoisonError, RwLock};

use super::{Server, folder, invalid, valid_id, validate_server};
use crate::{Error, Result};

// Keep a scan from missing a server between the two directory renames.
pub(super) static PROJECTS: RwLock<()> = RwLock::new(());

async fn read<T: Send + 'static>(
    root: &Path,
    task: impl FnOnce(&Path) -> Result<T> + Send + 'static,
) -> Result<T> {
    let path = root.to_owned();
    tokio::task::spawn_blocking(move || {
        let _view = PROJECTS.read().unwrap_or_else(PoisonError::into_inner);
        match path.symlink_metadata() {
            Ok(meta) if !meta.is_dir() || crate::fs::is_link(&meta) => {
                return Err(invalid("unknownServer"));
            }
            Err(error) if error.kind() != io::ErrorKind::NotFound => {
                return Err(Error::io(&path, error));
            }
            _ => {}
        }
        task(&path)
    })
    .await
    .map_err(|error| Error::io(root, io::Error::other(error)))?
}

pub(super) fn descriptor(dir: &Path, id: &str) -> Result<Server> {
    let path = dir.join("selene-server.json");
    if !dir
        .symlink_metadata()
        .is_ok_and(|m| m.is_dir() && !crate::fs::is_link(&m))
        || !path
            .symlink_metadata()
            .is_ok_and(|m| m.is_file() && !crate::fs::is_link(&m))
    {
        return Err(invalid("unknownServer"));
    }
    let bytes = fs::File::open(&path)
        .and_then(|f| crate::fs::read_limited(f, 16 * 1024))
        .map_err(|e| Error::io(&path, e))?;
    let server = serde_json::from_slice(&bytes)?;
    validate_server(&server, id)?;
    Ok(server)
}

pub async fn get(root: &Path, id: &str) -> Result<Server> {
    let id = id.to_owned();
    read(root, move |root| descriptor(&folder(root, &id)?, &id)).await
}

pub async fn list(root: &Path) -> Result<Vec<Server>> {
    read(root, |root| {
        let entries = match fs::read_dir(root) {
            Ok(entries) => entries,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(Error::io(root, e)),
        };
        let mut servers = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|e| Error::io(root, e))?;
            let name = entry.file_name();
            if let Some(id) = name.to_str().filter(|s| valid_id(s)) {
                match descriptor(&entry.path(), id) {
                    Ok(server) => servers.push(server),
                    Err(err) => log::warn!("Could not read server {id}: {err}"),
                }
            }
        }
        servers.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
        Ok(servers)
    })
    .await
}

pub(super) async fn check_port(root: &Path, port: u16) -> Result<()> {
    if list(root).await?.iter().any(|s| s.port == port) {
        return Err(invalid("portUnavailable"));
    }
    Ok(())
}

pub(super) async fn available_name(root: &Path, id: &str, name: &str, port: u16) -> Result<String> {
    let servers = list(root).await?;
    let others = servers.iter().filter(|s| s.id != id);
    if others.clone().any(|s| s.port == port) {
        return Err(invalid("portUnavailable"));
    }
    Ok(crate::labels::unique(name, others.map(|s| s.name.as_str())))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::{configure, workspace};
    use workspace::tests::fixture;

    #[tokio::test]
    async fn concurrent_port_changes_cannot_claim_the_same_port() {
        let root = tempfile::tempdir().unwrap();
        let (mut server, dir) = fixture(root.path());
        let first = server.id.clone();
        fs::write(
            dir.join("selene-server.json"),
            serde_json::to_vec(&server).unwrap(),
        )
        .unwrap();
        server.port += 1;
        server.id = "server-1123456789abcdef".to_owned();
        let other = root.path().join(&server.id);
        fs::create_dir(&other).unwrap();
        fs::write(
            other.join("selene-server.json"),
            serde_json::to_vec(&server).unwrap(),
        )
        .unwrap();
        let (a, b) = tokio::join!(
            configure(root.path(), &first, "A", 25579, 2048),
            configure(root.path(), &server.id, "B", 25579, 2048),
        );
        assert_ne!(a.is_ok(), b.is_ok());
        let list = list(root.path()).await.unwrap();
        assert_eq!(list.len(), 2);
        assert_ne!(list[0].port, list[1].port);
        assert!(list.iter().any(|s| s.port == 25579));
        let (a, b) = tokio::join!(
            configure(root.path(), &first, "Сервер", 25580, 2048),
            configure(root.path(), &server.id, "Сервер", 25581, 2048),
        );
        let mut names = [a.unwrap().name, b.unwrap().name];
        names.sort_unstable();
        assert_eq!(names, ["Сервер", "Сервер (2)"]);
        let list = super::list(root.path()).await.unwrap();
        assert_eq!(list[0].name, "Сервер");
        assert_eq!(list[1].name, "Сервер (2)");
        let saved = configure(root.path(), &list[0].id, "Сервер", list[0].port, 1024)
            .await
            .unwrap();
        assert_eq!(saved.name, "Сервер");
    }

    #[tokio::test]
    async fn every_scan_sees_a_complete_project_while_replacing_directories() {
        let root = tempfile::tempdir().unwrap();
        let (server, dir) = fixture(root.path());
        fs::write(
            dir.join("selene-server.json"),
            serde_json::to_vec(&server).unwrap(),
        )
        .unwrap();
        let change = tokio::task::spawn_blocking(move || {
            for _ in 0..12 {
                let staged = workspace::stage_except(&dir, |_| true).unwrap();
                workspace::replace_project(&dir, &staged).unwrap();
            }
        });
        for _ in 0..30 {
            let entries = list(root.path()).await.unwrap();
            assert_eq!(entries.len(), 1);
            assert_eq!(entries[0].id, server.id);
            assert!(check_port(root.path(), server.port).await.is_err());
        }
        change.await.unwrap();
    }
}
