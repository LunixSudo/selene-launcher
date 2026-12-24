use std::path::{Path, PathBuf};

use selene_core::saves::{self, Screenshot, Server, World, WorldBackup};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_opener::OpenerExt;

use crate::error::{CommandError, CommandResult};
use crate::state::{Launcher, write_files};

/// Keep launches and other writes out until the filesystem operation finishes.
async fn change_save<T: Send + 'static>(
    launcher: &Launcher,
    id: &str,
    work: impl FnOnce(&Path) -> CommandResult<T> + Send + 'static,
) -> CommandResult<T> {
    let edit = launcher.begin_edit(id).await?;
    let game_dir = launcher.game_dir(id)?;
    write_files(edit, move || work(&game_dir)).await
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
    world: World,
    name: String,
) -> CommandResult<String> {
    let name = name.trim().to_owned();
    if name.is_empty() {
        return Ok(world.folder);
    }
    change_save(&launcher, &instance_id, move |game| {
        Ok(saves::rename_world(game, &world, &name)?)
    })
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
    world: World,
) -> CommandResult<PathBuf> {
    let backup = change_save(&launcher, &instance_id, move |game| {
        Ok(saves::back_up_world(game, &world)?)
    })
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
    change_save(&launcher, &instance_id, move |game| {
        let path = saves::world_backup_path(game, &backup)?;
        recycle(&path)?;
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn restore_world(
    launcher: State<'_, Launcher>,
    instance_id: String,
    backup: WorldBackup,
) -> CommandResult<String> {
    change_save(&launcher, &instance_id, move |game| {
        Ok(saves::restore_world(game, &backup)?)
    })
    .await
}

/// Moves the world to the recycle bin, so a misclick can still be undone.
#[tauri::command]
pub async fn delete_world(
    launcher: State<'_, Launcher>,
    instance_id: String,
    world: World,
) -> CommandResult<()> {
    change_save(&launcher, &instance_id, move |game| {
        let path = world.current_dir(game)?;
        recycle(&path)?;
        Ok(())
    })
    .await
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
    change_save(&launcher, &instance_id, move |game| {
        Ok(saves::save_servers(game, &servers, &expected)?)
    })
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
    shot: Screenshot,
) -> CommandResult<()> {
    let path = shot.current_path(&launcher.game_dir(&instance_id)?)?;
    open_path(&app, &path)
}

#[tauri::command]
pub async fn delete_screenshot(
    launcher: State<'_, Launcher>,
    instance_id: String,
    shot: Screenshot,
) -> CommandResult<()> {
    let game = launcher.game_dir(&instance_id)?;
    tokio::task::spawn_blocking(move || {
        let path = shot.current_path(&game)?;
        recycle(&path)?;
        Ok(())
    })
    .await
    .map_err(std::io::Error::other)?
}

pub(crate) fn open_path(app: &AppHandle, path: &Path) -> CommandResult<()> {
    app.opener()
        .open_path(path.to_string_lossy(), None::<&str>)
        .map_err(|err| CommandError::Io(std::io::Error::other(err)))
}

pub(crate) fn recycle(path: &Path) -> std::io::Result<()> {
    trash::delete(path).map_err(std::io::Error::other)
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> selene_core::Result<T> + Send + 'static,
) -> CommandResult<T> {
    Ok(tokio::task::spawn_blocking(work)
        .await
        .map_err(std::io::Error::other)??)
}
