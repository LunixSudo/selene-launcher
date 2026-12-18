use std::path::{Path, PathBuf};

use selene_core::saves::{self, Screenshot, Server, World, WorldBackup};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_opener::OpenerExt;

use crate::error::{CommandError, CommandResult};
use crate::state::{Launcher, Operation};

/// Keep launches and other writes out until the filesystem operation finishes.
async fn change_save<T>(
    launcher: &Launcher,
    id: &str,
    work: impl Future<Output = CommandResult<T>>,
) -> CommandResult<T> {
    let Some(_cancelled) = launcher.start_running(id, Operation::World) else {
        return Err(CommandError::AlreadyRunning(id.to_owned()));
    };
    let result = work.await;
    launcher.stop_running(id);
    result
}

#[tauri::command]
pub async fn worlds(
    app: AppHandle,
    launcher: State<'_, Launcher>,
    instance_id: String,
) -> CommandResult<Vec<World>> {
    let game_dir = launcher.game_dir(&instance_id)?;
    let worlds = blocking(move || saves::worlds(&game_dir)).await?;
    for path in worlds.iter().filter_map(|world| world.icon.as_ref()) {
        app.asset_protocol_scope()
            .allow_file(path)
            .map_err(std::io::Error::other)?;
    }
    Ok(worlds)
}

#[tauri::command]
pub async fn rename_world(
    launcher: State<'_, Launcher>,
    instance_id: String,
    folder: String,
    name: String,
) -> CommandResult<()> {
    let name = name.trim().to_owned();
    if name.is_empty() {
        return Ok(());
    }
    let game_dir = launcher.game_dir(&instance_id)?;
    change_save(
        &launcher,
        &instance_id,
        blocking(move || saves::rename_world(&game_dir, &folder, &name)),
    )
    .await
}

#[tauri::command]
pub async fn open_world_folder(
    app: AppHandle,
    launcher: State<'_, Launcher>,
    instance_id: String,
    folder: String,
) -> CommandResult<()> {
    let dir = saves::world_dir(&launcher.game_dir(&instance_id)?, &folder)?;
    open_path(&app, &dir)
}

/// Zips the world next to the instance's other backups and shows the archive in Explorer.
#[tauri::command]
pub async fn back_up_world(
    app: AppHandle,
    launcher: State<'_, Launcher>,
    instance_id: String,
    folder: String,
) -> CommandResult<PathBuf> {
    let game_dir = launcher.game_dir(&instance_id)?;
    let backup = change_save(
        &launcher,
        &instance_id,
        blocking(move || saves::back_up_world(&game_dir, &folder)),
    )
    .await?;
    if let Err(err) = app.opener().reveal_item_in_dir(&backup) {
        log::warn!("could not reveal the saved backup: {err}");
    }
    Ok(backup)
}

#[tauri::command]
pub async fn world_backups(
    launcher: State<'_, Launcher>,
    instance_id: String,
) -> CommandResult<Vec<WorldBackup>> {
    let game_dir = launcher.game_dir(&instance_id)?;
    blocking(move || saves::world_backups(&game_dir)).await
}

#[tauri::command]
pub async fn delete_world_backup(
    launcher: State<'_, Launcher>,
    instance_id: String,
    backup: WorldBackup,
) -> CommandResult<()> {
    let game_dir = launcher.game_dir(&instance_id)?;
    change_save(&launcher, &instance_id, async move {
        let path = blocking(move || saves::world_backup_path(&game_dir, &backup)).await?;
        move_to_trash(path).await
    })
    .await
}

#[tauri::command]
pub async fn restore_world(
    launcher: State<'_, Launcher>,
    instance_id: String,
    file: String,
) -> CommandResult<String> {
    let game_dir = launcher.game_dir(&instance_id)?;
    change_save(
        &launcher,
        &instance_id,
        blocking(move || saves::restore_world(&game_dir, &file)),
    )
    .await
}

/// Moves the world to the recycle bin, so a misclick can still be undone.
#[tauri::command]
pub async fn delete_world(
    launcher: State<'_, Launcher>,
    instance_id: String,
    folder: String,
) -> CommandResult<()> {
    let dir = saves::world_dir(&launcher.game_dir(&instance_id)?, &folder)?;
    change_save(&launcher, &instance_id, move_to_trash(dir)).await
}

#[tauri::command]
pub async fn servers(
    launcher: State<'_, Launcher>,
    instance_id: String,
) -> CommandResult<Vec<Server>> {
    let game_dir = launcher.game_dir(&instance_id)?;
    blocking(move || saves::servers(&game_dir)).await
}

#[tauri::command]
pub async fn save_servers(
    launcher: State<'_, Launcher>,
    instance_id: String,
    servers: Vec<Server>,
    expected: Vec<Server>,
) -> CommandResult<()> {
    let game_dir = launcher.game_dir(&instance_id)?;
    change_save(
        &launcher,
        &instance_id,
        blocking(move || saves::save_servers(&game_dir, &servers, &expected)),
    )
    .await
}

#[tauri::command]
pub async fn screenshots(
    app: AppHandle,
    launcher: State<'_, Launcher>,
    instance_id: String,
) -> CommandResult<Vec<Screenshot>> {
    let game_dir = launcher.game_dir(&instance_id)?;
    let shots = blocking(move || saves::screenshots(&game_dir)).await?;
    for path in shots.iter().map(|shot| &shot.path) {
        app.asset_protocol_scope()
            .allow_file(path)
            .map_err(std::io::Error::other)?;
    }
    Ok(shots)
}

#[tauri::command]
pub async fn open_screenshot(
    app: AppHandle,
    launcher: State<'_, Launcher>,
    instance_id: String,
    name: String,
) -> CommandResult<()> {
    let path = saves::screenshot_path(&launcher.game_dir(&instance_id)?, &name)?;
    open_path(&app, &path)
}

#[tauri::command]
pub async fn delete_screenshot(
    launcher: State<'_, Launcher>,
    instance_id: String,
    name: String,
) -> CommandResult<()> {
    let path = saves::screenshot_path(&launcher.game_dir(&instance_id)?, &name)?;
    move_to_trash(path).await
}

pub(crate) fn open_path(app: &AppHandle, path: &Path) -> CommandResult<()> {
    app.opener()
        .open_path(path.to_string_lossy(), None::<&str>)
        .map_err(|err| CommandError::Io(std::io::Error::other(err)))
}

pub(crate) async fn move_to_trash(path: PathBuf) -> CommandResult<()> {
    tokio::task::spawn_blocking(move || trash::delete(&path))
        .await
        .map_err(std::io::Error::other)?
        .map_err(|err| CommandError::Io(std::io::Error::other(err)))
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> selene_core::Result<T> + Send + 'static,
) -> CommandResult<T> {
    Ok(tokio::task::spawn_blocking(work)
        .await
        .map_err(std::io::Error::other)??)
}
