use super::{ContentTask, Stage};
use crate::error::CommandResult;
use crate::state::Launcher;
use crate::watch::FolderWatch;
use selene_core::content::{ContentUpdate, InstalledFile, Source};
use selene_core::mods::ContentKind;
use std::collections::HashMap;
use tauri::{AppHandle, State};

#[tauri::command]
pub async fn installed_projects(
    launcher: State<'_, Launcher>,
    instance_id: String,
    kind: ContentKind,
    world: Option<String>,
    source: Option<Source>,
) -> CommandResult<HashMap<String, String>> {
    Ok(launcher
        .content()
        .installed_projects(&instance_id, kind, world.as_deref(), source)
        .await?)
}

#[tauri::command]
pub async fn installed_content(
    launcher: State<'_, Launcher>,
    instance_id: String,
    kind: ContentKind,
    world: Option<String>,
) -> CommandResult<Vec<InstalledFile>> {
    Ok(launcher
        .content()
        .installed_content(&instance_id, kind, world.as_deref())
        .await?)
}

#[tauri::command]
pub async fn watch_content(
    app: AppHandle,
    launcher: State<'_, Launcher>,
    watch: State<'_, FolderWatch>,
    instance_id: String,
    kind: ContentKind,
    world: Option<String>,
) -> CommandResult<()> {
    let dir = kind.dir(
        &launcher
            .content()
            .content_dir(&instance_id, kind, world.as_deref())?,
    );
    tokio::fs::create_dir_all(&dir).await?;
    watch.start(&app, &dir).map_err(std::io::Error::other)?;
    Ok(())
}

#[tauri::command]
pub fn unwatch_content(watch: State<'_, FolderWatch>) {
    watch.stop();
}

#[tauri::command]
pub async fn set_content_enabled(
    launcher: State<'_, Launcher>,
    instance_id: String,
    kind: ContentKind,
    world: Option<String>,
    file_name: String,
    enabled: bool,
) -> CommandResult<()> {
    Ok(launcher
        .content()
        .set_content_enabled(&instance_id, kind, world.as_deref(), &file_name, enabled)
        .await?)
}

#[tauri::command]
pub async fn remove_content(
    launcher: State<'_, Launcher>,
    instance_id: String,
    kind: ContentKind,
    world: Option<String>,
    file_name: String,
) -> CommandResult<()> {
    Ok(launcher
        .content()
        .remove_content(&instance_id, kind, world.as_deref(), &file_name)
        .await?)
}

#[tauri::command]
pub async fn check_updates(
    launcher: State<'_, Launcher>,
    instance_id: String,
    kind: ContentKind,
    world: Option<String>,
) -> CommandResult<Vec<ContentUpdate>> {
    Ok(launcher
        .content()
        .check_updates(&instance_id, kind, world.as_deref())
        .await?)
}

#[tauri::command]
pub async fn update_content(
    app: AppHandle,
    launcher: State<'_, Launcher>,
    instance_id: String,
    kind: ContentKind,
    world: Option<String>,
) -> CommandResult<u32> {
    update_all(&app, &launcher, &instance_id, kind, world.as_deref()).await
}

pub(crate) async fn update_all(
    app: &AppHandle,
    launcher: &Launcher,
    instance_id: &str,
    kind: ContentKind,
    world: Option<&str>,
) -> CommandResult<u32> {
    // Checking for updates should not flash a progress bar when everything is current.
    let task = std::sync::OnceLock::new();
    Ok(launcher
        .content()
        .update_all(instance_id, kind, world, |progress| {
            task.get_or_init(|| ContentTask::start(app, instance_id, Stage::Updating))
                .report(progress);
        })
        .await?)
}
