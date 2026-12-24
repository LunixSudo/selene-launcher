use super::{ContentTask, Stage};
use crate::error::CommandResult;
use crate::state::Launcher;
use crate::watch::FolderWatch;
use selene_core::content::{ContentLabel, ContentUpdate, InstalledFile, Source};
use selene_core::mods::{ContentKind, FileRef};
use std::collections::HashMap;
use tauri::{AppHandle, State};

#[tauri::command]
pub async fn installed_projects(
    launcher: State<'_, Launcher>,
    instance_id: String,
    kind: ContentKind,
    world: Option<String>,
    source: Option<Source>,
) -> CommandResult<HashMap<String, FileRef>> {
    Ok(launcher
        .content()
        .installed_projects(&instance_id, kind, world.as_deref(), source)
        .await?)
}

#[tauri::command]
pub async fn installed_content(
    launcher: State<'_, Launcher>,
    webview: tauri::Webview,
    instance_id: String,
    kind: ContentKind,
    world: Option<String>,
    preview: Option<tauri::ipc::JavaScriptChannelId>,
) -> CommandResult<Vec<InstalledFile>> {
    let content = launcher.content();
    if let Some(preview) = preview {
        let channel = preview.channel_on(webview);
        return Ok(content
            .preview_installed_content(&instance_id, kind, world.as_deref(), |files| {
                // Closing the tab may detach the preview before the final response.
                let _ = channel.send(files);
            })
            .await?);
    }
    Ok(content
        .installed_content(&instance_id, kind, world.as_deref())
        .await?)
}

#[tauri::command]
pub async fn refresh_installed_labels(
    launcher: State<'_, Launcher>,
    hashes: Vec<String>,
) -> CommandResult<HashMap<String, ContentLabel>> {
    Ok(launcher.content().refresh_installed_labels(&hashes).await)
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
    let _edit = launcher.begin_edit(&instance_id).await?;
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
    file: FileRef,
) -> CommandResult<()> {
    let _edit = launcher.begin_edit(&instance_id).await?;
    Ok(launcher
        .content()
        .remove_content(
            &instance_id,
            kind,
            world.as_deref(),
            file,
            crate::commands::saves::recycle,
        )
        .await?)
}

#[tauri::command]
pub async fn count_content_updates(
    launcher: State<'_, Launcher>,
    webview: tauri::Webview,
    instance_id: String,
    kind: ContentKind,
    hashes: Option<Vec<String>>,
    preview: Option<tauri::ipc::JavaScriptChannelId>,
) -> CommandResult<Option<usize>> {
    let send = preview.map(|id| {
        let channel = id.channel_on(webview);
        move |rows: Vec<InstalledFile>| {
            let _ = channel.send(rows);
        }
    });
    Ok(launcher
        .content()
        .count_content_updates(&instance_id, kind, hashes.as_deref(), send)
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
    let _edit = launcher.begin_edit(&instance_id).await?;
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
