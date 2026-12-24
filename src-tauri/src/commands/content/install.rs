use super::{ContentTask, Stage};
use crate::error::CommandResult;
use crate::state::Launcher;
use selene_core::content::{InstallPreview, InstallRequest, InstallResult, ProjectRef};
use selene_core::mods::ContentKind;
use tauri::{AppHandle, State};

#[tauri::command]
pub async fn preview_install(
    launcher: State<'_, Launcher>,
    instance_id: String,
    kind: ContentKind,
    world: Option<String>,
    items: Vec<ProjectRef>,
) -> CommandResult<InstallPreview> {
    let request = InstallRequest {
        instance_id,
        kind,
        world,
        items,
    };
    Ok(launcher.content().preview_install(request).await?)
}

#[tauri::command]
pub async fn install_content(
    app: AppHandle,
    launcher: State<'_, Launcher>,
    instance_id: String,
    kind: ContentKind,
    world: Option<String>,
    items: Vec<ProjectRef>,
) -> CommandResult<InstallResult> {
    let request = InstallRequest {
        instance_id,
        kind,
        world,
        items,
    };
    let _edit = launcher.begin_edit(&request.instance_id).await?;
    let task = ContentTask::start(&app, &request.instance_id, Stage::Installing);
    Ok(launcher
        .content()
        .install_content(&request, |progress| task.report(progress))
        .await?)
}
