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
    queued: bool,
) -> CommandResult<InstallPreview> {
    let request = InstallRequest {
        instance_id,
        kind,
        world,
        items,
    };
    let content = launcher.content();
    if queued {
        Ok(content.inspect_install(&request).await?)
    } else {
        Ok(content.preview_install(request).await?)
    }
}

fn transfers(launcher: &Launcher, server: bool) -> &selene_core::download::CatalogTransfers {
    if server {
        &launcher.servers.addon_previews.transfers
    } else {
        &launcher.content().cache.transfers
    }
}

#[tauri::command]
pub async fn prefetch_catalog(
    launcher: State<'_, Launcher>,
    server: bool,
    handle: u32,
    skip: Vec<String>,
) -> CommandResult<()> {
    transfers(&launcher, server)
        .prepare(&launcher.client, handle, &skip)
        .await?;
    Ok(())
}

#[tauri::command(async)]
pub fn release_catalog_prefetch(launcher: State<'_, Launcher>, server: bool, handle: u32) {
    transfers(&launcher, server).release(handle);
}

#[tauri::command]
pub async fn install_content(
    app: AppHandle,
    launcher: State<'_, Launcher>,
    instance_id: String,
    kind: ContentKind,
    world: Option<String>,
    items: Vec<ProjectRef>,
    ticket: Option<u32>,
) -> CommandResult<Option<InstallResult>> {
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
        .install_content(&request, ticket, |progress| task.report(progress))
        .await?)
}
