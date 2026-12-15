use super::{ContentTask, Stage};
use crate::commands::packs::while_importing;
use crate::error::{CommandError, CommandResult};
use crate::state::Launcher;
use selene_core::content::{CatalogPage, ImportResult, PackVersion, ProjectRef, Source};
use selene_core::mods::CatalogSort;
use tauri::{AppHandle, Emitter, State};

#[tauri::command]
pub async fn search_modpacks(
    launcher: State<'_, Launcher>,
    source: Source,
    query: String,
    game_version: Option<String>,
    sort: CatalogSort,
    page: u32,
) -> CommandResult<CatalogPage> {
    Ok(launcher
        .content()
        .search_modpacks(source, &query, game_version.as_deref(), sort, page)
        .await?)
}

#[tauri::command]
pub async fn modpack_versions(
    launcher: State<'_, Launcher>,
    source: Source,
    project_id: String,
) -> CommandResult<Vec<PackVersion>> {
    Ok(launcher
        .content()
        .modpack_versions(source, &project_id)
        .await?)
}

#[tauri::command]
pub async fn install_modpack(
    app: AppHandle,
    launcher: State<'_, Launcher>,
    source: Source,
    project_id: String,
    version_id: Option<String>,
    title: String,
) -> CommandResult<ImportResult> {
    let content = launcher.content();
    let pack = content
        .pack_download(source, &project_id, version_id.as_deref())
        .await?;
    let game_version = pack.game_version(launcher.manifest().await?)?;
    let project = ProjectRef {
        source,
        id: project_id,
    };
    let instance = content
        .create_pack_instance(&title, game_version, project, &pack)
        .await?;
    let id = instance.id.clone();
    let _ = app.emit("instance-importing", &instance);
    let task = ContentTask::start(&app, &id, Stage::Importing);
    while_importing(
        &launcher,
        &id,
        content.install_pack(instance, pack, |progress| task.report(progress)),
    )
    .await
    .map_err(|error| match error {
        CommandError::Cancelled | CommandError::AlreadyRunning(_) => error,
        source => CommandError::PackInstall {
            instance_id: id.clone(),
            source: Box::new(source),
        },
    })
}

#[tauri::command]
pub async fn update_modpack(
    app: AppHandle,
    launcher: State<'_, Launcher>,
    instance_id: String,
    version_id: Option<String>,
) -> CommandResult<ImportResult> {
    let content = launcher.content();
    if launcher.is_preparing_in_background(&instance_id) {
        launcher.cancel_preparing(&instance_id).await?;
    }
    let task = ContentTask::start(&app, &instance_id, Stage::Updating);
    while_importing(
        &launcher,
        &instance_id,
        content.update_pack(&instance_id, version_id.as_deref(), |progress| {
            task.report(progress);
        }),
    )
    .await
}
