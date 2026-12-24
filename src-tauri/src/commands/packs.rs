use super::content::{ContentTask, Stage};
use crate::error::{CommandError, CommandResult};
use crate::state::Launcher;
use jiff::Timestamp;
use selene_core::content::{ImportResult, PackFormat};
use selene_core::instance::Instance;
use std::path::PathBuf;
use tauri::{AppHandle, Emitter, State};

#[tauri::command]
pub async fn import_pack(
    app: AppHandle,
    launcher: State<'_, Launcher>,
    path: PathBuf,
) -> CommandResult<ImportResult> {
    let content = launcher.content();
    let pack = content.read_import(&path).await?;
    let version = pack.game_version()?;
    if launcher.manifest().await?.get(version).is_none() {
        return Err(CommandError::UnknownVersion(version.to_owned()));
    }
    let instance = launcher
        .instances
        .create(pack.name(), version, pack.loader()?)
        .await?;
    let id = &instance.id;
    let manual = launcher
        .while_importing(id, async || {
            launcher
                .instances
                .require_created(id, instance.created_at)
                .await?;
            let _ = app.emit("instance-importing", &instance);
            let task = ContentTask::start(&app, id, Stage::Importing);
            let game_dir = launcher.instances.game_dir(id);
            let installed = pack
                .install(&content, &path, &game_dir, |progress| {
                    task.report(progress);
                })
                .await;
            if installed.is_err() {
                discard_failed_import(&launcher, &instance, super::saves::recycle).await;
            }
            installed
        })
        .await?;
    Ok(ImportResult {
        instance,
        manual,
        mods_left_behind: false,
    })
}

async fn discard_failed_import(
    launcher: &Launcher,
    instance: &Instance,
    recycle: impl FnOnce(&std::path::Path) -> std::io::Result<()> + Send + 'static,
) {
    if let Err(err) = launcher
        .instances
        .recycle(&instance.id, instance.created_at, recycle)
        .await
    {
        log::warn!("could not recycle incomplete import: {err}");
    }
}

/// Writes the instance as a `.mrpack` or a CurseForge `.zip`.
#[tauri::command]
pub async fn export_pack(
    launcher: State<'_, Launcher>,
    instance_id: String,
    created_at: Timestamp,
    path: PathBuf,
    folders: Vec<String>,
    format: PackFormat,
) -> CommandResult<()> {
    let _edit = launcher.begin_edit(&instance_id).await?;
    Ok(launcher
        .content()
        .export_pack(&instance_id, created_at, &path, folders, format)
        .await?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_failed_import_cannot_remove_a_replacement() {
        let data = tempfile::tempdir().unwrap();
        let launcher = Launcher::new(data.path(), None).unwrap();
        let instances = &launcher.instances;
        let original = instances.create("Local", "1.21.4", None).await.unwrap();
        instances
            .recycle(&original.id, original.created_at, |path| {
                std::fs::remove_dir_all(path)
            })
            .await
            .unwrap();
        let next = instances.create("Local", "1.21.5", None).await.unwrap();
        assert_eq!(original.id, next.id);
        discard_failed_import(&launcher, &original, |_| panic!("unexpected removal")).await;
        assert_eq!(instances.list().await.unwrap(), [next]);
    }
}
