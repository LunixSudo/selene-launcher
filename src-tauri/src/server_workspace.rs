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
    let guard = launcher.servers.workspace_operation(id).await;
    if idle {
        launcher.servers.idle(id)?;
    }
    let root = local_servers::root(launcher);
    let server = server::get(&root, id).await?;
    let dir = server::folder(&root, id)?;
    crate::state::write_files(guard, move || Ok(task(&dir, &server)?)).await
}

// The native open/save dialog grants the selected path to this app's file scope.
pub(crate) fn checked_zip(app: &AppHandle, path: &Path) -> CommandResult<()> {
    if path.is_absolute() && app.asset_protocol_scope().is_allowed(path) {
        Ok(())
    } else {
        Err(selene_core::Error::Server("invalidPath").into())
    }
}

#[tauri::command]
pub async fn inspect_server_archive(
    app: AppHandle,
    path: PathBuf,
) -> CommandResult<Option<workspace::ServerArchive>> {
    checked_zip(&app, &path)?;
    Ok(
        tokio::task::spawn_blocking(move || workspace::inspect_archive(&path))
            .await
            .map_err(std::io::Error::other)??,
    )
}

#[tauri::command]
pub async fn local_server_commands(
    launcher: State<'_, Launcher>,
    id: String,
) -> CommandResult<Vec<server::DeclaredCommand>> {
    access(&launcher, &id, false, |dir, project| {
        Ok(server::declared_commands(dir, project.engine))
    })
    .await
}

#[tauri::command]
pub async fn local_server_resources(
    launcher: State<'_, Launcher>,
    id: String,
) -> CommandResult<server::CommandResources> {
    access(&launcher, &id, false, |dir, project| {
        Ok(server::command_resources(dir, &project.version))
    })
    .await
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
    access(&launcher, &id, true, move |dir, server| {
        workspace::reset_world(dir, server.engine, template.as_deref())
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
pub async fn create_server_snapshot(
    launcher: State<'_, Launcher>,
    id: String,
) -> CommandResult<()> {
    access(&launcher, &id, true, |dir, _| {
        workspace::create_snapshot(dir)
    })
    .await
}

#[tauri::command]
pub async fn delete_server_snapshot(
    launcher: State<'_, Launcher>,
    id: String,
    snapshot: String,
) -> CommandResult<()> {
    let guard = launcher.servers.workspace_operation(&id).await;
    launcher.servers.idle(&id)?;
    let root = local_servers::root(&launcher);
    server::get(&root, &id).await?;
    let dir = server::folder(&root, &id)?;
    crate::state::write_files(guard, move || {
        let path = workspace::snapshot_path(&dir, &snapshot)?;
        crate::commands::saves::recycle(&path)?;
        Ok(())
    })
    .await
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
