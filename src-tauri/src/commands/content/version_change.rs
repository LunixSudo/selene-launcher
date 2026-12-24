use super::{ContentTask, Stage};
use crate::error::{CommandError, CommandResult};
use crate::state::Launcher;
use jiff::Timestamp;
use selene_core::content::VersionChange;
use selene_core::instance::Instance;
use selene_core::loader::LoaderVersion;
use tauri::{AppHandle, State};

#[tauri::command]
pub async fn preview_version_change(
    launcher: State<'_, Launcher>,
    instance_id: String,
    version: String,
    loader: Option<LoaderVersion>,
) -> CommandResult<VersionChange> {
    Ok(launcher
        .content()
        .preview_version_change(&instance_id, &version, loader.as_ref())
        .await?)
}

#[tauri::command]
pub async fn change_version(
    app: AppHandle,
    launcher: State<'_, Launcher>,
    instance_id: String,
    created_at: Timestamp,
    version: String,
    loader: Option<LoaderVersion>,
) -> CommandResult<Instance> {
    let _edit = launcher.begin_edit(&instance_id).await?;
    if launcher.manifest().await?.get(&version).is_none() {
        return Err(CommandError::UnknownVersion(version));
    }
    let task = ContentTask::start(&app, &instance_id, Stage::Updating);
    Ok(launcher
        .content()
        .change_version(&instance_id, created_at, version, loader, |progress| {
            task.report(progress);
        })
        .await?)
}

#[tauri::command]
pub async fn change_loader_build(
    launcher: State<'_, Launcher>,
    instance_id: String,
    created_at: Timestamp,
    version: String,
) -> CommandResult<Instance> {
    let _edit = launcher.begin_edit(&instance_id).await?;
    Ok(launcher
        .content()
        .change_loader_build(&instance_id, created_at, version)
        .await?)
}
