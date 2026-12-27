use std::path::Path;
use std::time::{Duration, Instant};

use rusqlite::{Connection, OpenFlags, config::DbConfig, limits::Limit};
use url::Url;

use super::Discovery;
use super::formats::profile;
use super::scan::{folder_name, json, local_dir, local_file, subdirs};
use crate::fs::portable_name;

const APP: &str = "Modrinth App";

pub(super) fn scan(root: &Path, found: &mut Discovery) {
    if !local_dir(root) {
        return;
    }
    if local_file(&root.join("app.db")) {
        if database(root, found).is_err() {
            found.skipped += 1;
        }
        return;
    }
    for dir in subdirs(&root.join("profiles"), &mut found.skipped) {
        let Some(data) = json(&dir.join("profile.json")) else {
            found.skipped += 1;
            continue;
        };
        let meta = data.get("metadata").unwrap_or(&data);
        let name = meta["name"]
            .as_str()
            .or_else(|| folder_name(&dir))
            .unwrap_or_default();
        let game = meta["game_version"].as_str().unwrap_or_default();
        let tag = meta["loader"]
            .as_str()
            .or_else(|| meta["mod_loader"].as_str())
            .unwrap_or("vanilla");
        let build = &meta["loader_version"];
        let build = build["id"]
            .as_str()
            .or_else(|| build.as_str())
            .or_else(|| meta["mod_loader_version"].as_str())
            .unwrap_or_default();
        if let Some(item) = profile(name, game, tag, build) {
            found.add(APP, item, &dir);
        } else {
            found.skipped += 1;
        }
    }
}

fn table(db: &Connection, name: &str) -> rusqlite::Result<bool> {
    db.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type='table' AND name=?1)",
        [name],
        |row| row.get(0),
    )
}

fn read_only(root: &Path) -> rusqlite::Result<Connection> {
    let path = root.join("app.db");
    let mut url = Url::from_file_path(&path).map_err(|()| rusqlite::Error::InvalidPath(path))?;
    let wal = root.join("app.db-wal");
    let shm = root.join("app.db-shm");
    // Even a read-only WAL connection can create sidecar files. Require both files to exist first.
    if local_file(&wal) && local_file(&shm) {
        url.set_query(Some("mode=ro"));
    } else if wal.symlink_metadata().is_ok() || shm.symlink_metadata().is_ok() {
        return Err(rusqlite::Error::InvalidPath(wal));
    } else {
        url.set_query(Some("mode=ro&immutable=1"));
    }
    let mut db = Connection::open_with_flags(
        url.as_str(),
        OpenFlags::SQLITE_OPEN_READ_ONLY
            | OpenFlags::SQLITE_OPEN_URI
            | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    db.busy_timeout(Duration::from_millis(150))?;
    db.set_db_config(DbConfig::SQLITE_DBCONFIG_DEFENSIVE, true)?;
    db.set_db_config(DbConfig::SQLITE_DBCONFIG_TRUSTED_SCHEMA, false)?;
    db.set_limit(Limit::SQLITE_LIMIT_LENGTH, 2 * 1024 * 1024)?;
    let start = Instant::now();
    db.progress_handler(2000, Some(move || start.elapsed() > Duration::from_secs(2)))?;
    Ok(db)
}

fn database(root: &Path, found: &mut Discovery) -> rusqlite::Result<()> {
    let db = read_only(root)?;
    let custom = if table(&db, "settings")? {
        db.query_row("SELECT custom_dir FROM settings WHERE id=0", [], |row| {
            row.get::<_, Option<String>>(0)
        })
        .ok()
        .flatten()
    } else {
        None
    };
    let folder = custom
        .as_deref()
        .filter(|s| !s.is_empty())
        .map_or_else(|| root.to_owned(), |d| root.join(d))
        .join("profiles");
    let mut query = if table(&db, "instances")? {
        let mut sql = String::from(
            "SELECT i.path, i.name, c.game_version, c.loader, c.loader_version
             FROM instances i JOIN instance_content_sets c
             ON c.id = i.applied_content_set_id AND c.instance_id = i.id WHERE 1",
        );
        if table(&db, "instance_quarantines")? {
            sql.push_str(
                " AND NOT EXISTS (SELECT 1 FROM instance_quarantines q WHERE q.instance_id = i.id)",
            );
        }
        if table(&db, "hidden_instances")? {
            sql.push_str(
                " AND NOT EXISTS (SELECT 1 FROM hidden_instances h WHERE h.instance_id = i.id)",
            );
        }
        sql
    } else {
        "SELECT path, name, game_version, mod_loader, mod_loader_version FROM profiles".to_owned()
    };
    query.push_str(" LIMIT 4096");
    let mut statement = db.prepare(&query)?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        let Some((path, item)) = from_row(row) else {
            found.skipped += 1;
            continue;
        };
        let game = folder.join(path);
        if local_dir(&game) {
            found.add(APP, item, &game);
        }
    }
    Ok(())
}

fn from_row(row: &rusqlite::Row<'_>) -> Option<(String, super::Profile)> {
    let path = row.get::<_, String>(0).ok()?;
    if !portable_name(&path) {
        return None;
    }
    let name = row.get::<_, String>(1).ok()?;
    let game = row.get::<_, String>(2).ok()?;
    let tag = row.get::<_, String>(3).ok()?;
    let build = row.get::<_, Option<String>>(4).ok()?.unwrap_or_default();
    Some((path, profile(&name, &game, &tag, &build)?))
}
