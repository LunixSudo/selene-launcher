use crate::error::{CommandError, CommandResult};
use crate::local_servers;
use crate::state::Launcher;
use selene_core::server::{self, Server, workspace};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_opener::OpenerExt;

async fn access<T: Send + 'static>(
    launcher: &Launcher,
    id: &str,
    idle: bool,
    task: impl FnOnce(&Path, &Server) -> selene_core::Result<T> + Send + 'static,
) -> CommandResult<T> {
    let _guard = launcher.servers.workspace_operation().await;
    if idle {
        launcher.servers.idle(id)?;
    }
    let root = local_servers::root(launcher);
    let server = server::get(&root, id).await?;
    let dir = server::folder(&root, id)?;
    Ok(tokio::task::spawn_blocking(move || task(&dir, &server))
        .await
        .map_err(std::io::Error::other)??)
}

// The native open/save dialog grants the selected path to this app's file scope.
fn checked_zip(app: &AppHandle, path: &Path) -> CommandResult<()> {
    if path.is_absolute() && app.asset_protocol_scope().is_allowed(path) {
        Ok(())
    } else {
        Err(selene_core::Error::Server("invalidPath".into()).into())
    }
}

#[tauri::command]
pub async fn server_files(
    launcher: State<'_, Launcher>,
    id: String,
    path: String,
) -> CommandResult<Vec<workspace::Entry>> {
    access(&launcher, &id, false, move |dir, _| {
        workspace::files(dir, &path)
    })
    .await
}

#[tauri::command]
pub async fn server_file_index(
    launcher: State<'_, Launcher>,
    id: String,
) -> CommandResult<workspace::FileIndex> {
    access(&launcher, &id, false, |dir, _| workspace::file_index(dir)).await
}

#[tauri::command]
pub async fn server_read_text(
    launcher: State<'_, Launcher>,
    id: String,
    path: String,
) -> CommandResult<String> {
    access(&launcher, &id, false, move |dir, _| {
        workspace::read_text(dir, &path)
    })
    .await
}

#[tauri::command]
pub async fn server_validate_new_file(
    launcher: State<'_, Launcher>,
    id: String,
    path: String,
) -> CommandResult<()> {
    access(&launcher, &id, true, move |dir, _| {
        workspace::validate_new_file(dir, &path)
    })
    .await
}

#[tauri::command]
pub async fn server_write_text(
    launcher: State<'_, Launcher>,
    id: String,
    path: String,
    text: String,
    original: Option<String>,
) -> CommandResult<()> {
    access(&launcher, &id, true, move |dir, _| {
        workspace::write_text(dir, &path, &text, original.as_deref())
    })
    .await
}

#[tauri::command]
pub async fn server_export_zip(
    app: AppHandle,
    launcher: State<'_, Launcher>,
    id: String,
    path: PathBuf,
) -> CommandResult<()> {
    checked_zip(&app, &path)?;
    access(&launcher, &id, true, move |dir, server| {
        workspace::export_zip(dir, server, &path)
    })
    .await
}

#[tauri::command]
pub async fn server_import_zip(
    app: AppHandle,
    launcher: State<'_, Launcher>,
    id: String,
    path: PathBuf,
) -> CommandResult<()> {
    checked_zip(&app, &path)?;
    access(&launcher, &id, true, move |dir, server| {
        workspace::import_zip(dir, server, &path)
    })
    .await
}

#[tauri::command]
pub async fn server_reset_world(
    app: AppHandle,
    launcher: State<'_, Launcher>,
    id: String,
    template: Option<PathBuf>,
) -> CommandResult<()> {
    if let Some(path) = template.as_deref() {
        checked_zip(&app, path)?;
    }
    access(&launcher, &id, true, move |dir, _| {
        workspace::reset_world(dir, template.as_deref())
    })
    .await
}

#[tauri::command]
pub async fn server_snapshots(
    launcher: State<'_, Launcher>,
    id: String,
) -> CommandResult<Vec<workspace::Snapshot>> {
    access(&launcher, &id, false, |dir, _| workspace::snapshots(dir)).await
}

#[tauri::command]
pub async fn delete_server_snapshot(
    launcher: State<'_, Launcher>,
    id: String,
    snapshot: String,
) -> CommandResult<()> {
    let _guard = launcher.servers.workspace_operation().await;
    launcher.servers.idle(&id)?;
    let root = local_servers::root(&launcher);
    server::get(&root, &id).await?;
    let dir = server::folder(&root, &id)?;
    let path = tokio::task::spawn_blocking(move || workspace::snapshot_path(&dir, &snapshot))
        .await
        .map_err(std::io::Error::other)??;
    crate::commands::saves::move_to_trash(path).await
}

#[tauri::command]
pub async fn restore_server_snapshot(
    launcher: State<'_, Launcher>,
    id: String,
    snapshot: String,
) -> CommandResult<Server> {
    let restored = access(&launcher, &id, true, move |dir, server| {
        workspace::restore_snapshot(dir, server, &snapshot)
    })
    .await?;
    Ok(restored)
}

#[tauri::command]
pub async fn server_open_backups(
    app: AppHandle,
    launcher: State<'_, Launcher>,
    id: String,
) -> CommandResult<()> {
    let dir = access(&launcher, &id, false, |dir, _| workspace::history(dir)).await?;
    app.opener()
        .open_path(dir.to_string_lossy(), None::<&str>)
        .map_err(|err| CommandError::Io(std::io::Error::other(err)))
}
