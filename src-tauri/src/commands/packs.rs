use super::content::{ContentTask, Stage};
use crate::error::{CommandError, CommandResult};
use crate::state::{Launcher, Operation};
use selene_core::content::{ImportResult, Pack, PackFormat};
use selene_core::instance::Instance;
use selene_core::loader::LoaderVersion;
use std::path::PathBuf;
use tauri::{AppHandle, Emitter, State};

/// Creates an instance from a `.mrpack` or a CurseForge `.zip`. A failed import leaves nothing
/// behind.
#[tauri::command]
pub async fn import_pack(
    app: AppHandle,
    launcher: State<'_, Launcher>,
    path: PathBuf,
) -> CommandResult<ImportResult> {
    let pack = Pack::read(&path).await?;
    let instance = create(
        &app,
        &launcher,
        pack.name(),
        pack.game_version()?,
        pack.loader()?,
    )
    .await?;
    let game_dir = launcher.instances.game_dir(&instance.id);
    let task = ContentTask::start(&app, &instance.id, Stage::Importing);
    let installed = while_importing(
        &launcher,
        &instance.id,
        pack.install(&launcher.content(), &path, &game_dir, |progress| {
            task.report(progress);
        }),
    )
    .await;
    drop(task);
    let (_, manual) = discard_on_error(&launcher, &instance.id, installed).await?;
    Ok(ImportResult {
        instance,
        manual,
        mods_left_behind: false,
    })
}

/// A failed import removes the instance it made. A cancelled one was cancelled by deleting
/// the instance, which removes it already.
async fn discard_on_error<T>(
    launcher: &Launcher,
    id: &str,
    result: CommandResult<T>,
) -> CommandResult<T> {
    if let Err(err) = &result
        && !matches!(
            err,
            CommandError::Cancelled | CommandError::AlreadyRunning(_)
        )
    {
        let _ = launcher.instances.delete(id).await;
    }
    result
}

/// Runs a pack's download as the instance's download in progress, so deleting the instance
/// meanwhile cancels it instead of racing it.
pub(crate) async fn while_importing<T>(
    launcher: &Launcher,
    id: &str,
    install: impl Future<Output = selene_core::Result<T>>,
) -> CommandResult<T> {
    let Some(cancelled) = launcher.start_running(id, Operation::Import) else {
        return Err(CommandError::AlreadyRunning(id.to_owned()));
    };
    let result = tokio::select! {
        result = install => result.map_err(CommandError::from),
        _ = cancelled => Err(CommandError::Cancelled),
    };
    launcher.stop_running(id);
    result
}

/// The instance shows up in the list right away, while its files are still downloading.
async fn create(
    app: &AppHandle,
    launcher: &Launcher,
    name: &str,
    game_version: &str,
    loader: Option<LoaderVersion>,
) -> CommandResult<Instance> {
    if launcher.manifest().await?.get(game_version).is_none() {
        return Err(CommandError::UnknownVersion(game_version.to_owned()));
    }
    let instance = launcher
        .instances
        .create(name, game_version, loader)
        .await?;
    let _ = app.emit("instance-importing", &instance);
    Ok(instance)
}

/// Writes the instance as a `.mrpack` or a CurseForge `.zip`.
#[tauri::command]
pub async fn export_pack(
    launcher: State<'_, Launcher>,
    instance_id: String,
    path: PathBuf,
    folders: Vec<String>,
    format: PackFormat,
) -> CommandResult<()> {
    Ok(launcher
        .content()
        .export_pack(&instance_id, &path, folders, format)
        .await?)
}
