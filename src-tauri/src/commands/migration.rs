use std::sync::atomic::{AtomicU64, Ordering};

use jiff::Timestamp;
use selene_core::Error;
use selene_core::instance::Instance;
use selene_core::instance::migration::{
    CopyProgress, Discovery, ExternalInstance, Inventory, Locations,
};
use serde::Serialize;
use tauri::{State, WebviewWindow, ipc::Channel};

use crate::error::{CommandError, CommandResult};
use crate::state::Launcher;

static SCAN: AtomicU64 = AtomicU64::new(0);

#[derive(Serialize)]
pub struct Measurement {
    id: String,
    inventory: Option<Inventory>,
}

fn locations(window: &WebviewWindow, launcher: &Launcher) -> CommandResult<Locations> {
    if window.label() != crate::MAIN_WINDOW {
        return Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied).into());
    }
    let missing = || std::io::Error::from(std::io::ErrorKind::NotFound);
    let home = dirs::home_dir().ok_or_else(missing)?;
    let data = dirs::data_dir().ok_or_else(missing)?;
    Ok(Locations {
        selene: launcher.data_dir.clone(),
        local: dirs::data_local_dir().unwrap_or_else(|| data.clone()),
        documents: dirs::document_dir().unwrap_or_else(|| home.join("Documents")),
        home,
        data,
    })
}

#[tauri::command]
pub fn stop_instance_scan(window: WebviewWindow) -> CommandResult<()> {
    if window.label() != crate::MAIN_WINDOW {
        return Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied).into());
    }
    SCAN.fetch_add(1, Ordering::Relaxed);
    Ok(())
}

#[tauri::command]
pub async fn discover_instances(
    window: WebviewWindow,
    launcher: State<'_, Launcher>,
    on_measure: Channel<Measurement>,
) -> CommandResult<Discovery> {
    let roots = locations(&window, &launcher)?;
    let generation = SCAN.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
    let installed = launcher.instances.list().await?;
    let discovered = tokio::task::spawn_blocking(move || roots.discover(&installed).pending())
        .await
        .map_err(std::io::Error::other)?;
    let batch = discovered.clone();
    tokio::task::spawn_blocking(move || {
        batch.measure(
            |id, inventory| {
                on_measure
                    .send(Measurement {
                        id: id.into(),
                        inventory,
                    })
                    .is_ok()
            },
            || SCAN.load(Ordering::Relaxed) != generation,
        );
    });
    Ok(discovered)
}

#[tauri::command]
pub async fn import_external_instance(
    window: WebviewWindow,
    launcher: State<'_, Launcher>,
    id: String,
    on_progress: Channel<CopyProgress>,
) -> CommandResult<Instance> {
    let roots = locations(&window, &launcher)?;
    import(&launcher, roots, id, move |progress| {
        let _ = on_progress.send(progress);
    })
    .await
}

fn selected(roots: &Locations, id: &str) -> selene_core::Result<ExternalInstance> {
    if id.len() != 43
        || !id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
    {
        return Err(Error::ContentChanged);
    }
    roots
        .discover(&[])
        .instances
        .into_iter()
        .find(|item| item.id == id)
        .ok_or(Error::ContentChanged)
}

async fn import(
    launcher: &Launcher,
    roots: Locations,
    id: String,
    report: impl FnMut(CopyProgress) + Send + 'static,
) -> CommandResult<Instance> {
    let _operation = launcher.begin_edit(&format!("migration:{id}")).await?;
    let data_dir = launcher.data_dir.clone();
    let (candidate, free) = tokio::task::spawn_blocking(move || {
        let candidate = selected(&roots, &id)?;
        Ok::<_, Error>((candidate, crate::hardware::available_bytes(&data_dir)))
    })
    .await
    .map_err(std::io::Error::other)??;
    let build = if let Some((loader, game)) = candidate.unpinned_loader() {
        let versions = selene_core::loader::releases(
            &launcher.client,
            loader,
            game,
            &launcher.dirs.versions().join("loaders"),
        )
        .await?;
        let release = versions
            .iter()
            .find(|r| r.recommended)
            .or_else(|| versions.iter().find(|r| r.stable))
            .or_else(|| versions.first())
            .ok_or(Error::NoCompatibleVersion)?;
        Some(release.version.clone())
    } else {
        None
    };
    launcher
        .instances
        .import_external(candidate, build, free, report)
        .await
        .map_err(CommandError::from)
}

#[tauri::command]
pub async fn recycle_external_instance(
    window: WebviewWindow,
    launcher: State<'_, Launcher>,
    source_id: String,
    id: String,
    created_at: Timestamp,
    on_progress: Channel<CopyProgress>,
) -> CommandResult<()> {
    let roots = locations(&window, &launcher)?;
    let candidate = tokio::task::spawn_blocking(move || selected(&roots, &source_id))
        .await
        .map_err(std::io::Error::other)??;
    let edit = launcher.begin_edit(&id).await?;
    launcher
        .instances
        .recycle_original(
            candidate,
            &id,
            created_at,
            move |progress| {
                let _ = on_progress.send(progress);
            },
            move |path| {
                let _guard = edit;
                super::saves::recycle(path)
            },
        )
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::{fs, path::Path, sync::Arc};

    use super::*;
    use crate::state::OnClose;

    fn fixture(root: &Path) -> Locations {
        let home = root.join("user");
        let instance = home.join("curseforge/minecraft/Instances/Sky");
        fs::create_dir_all(instance.join("saves/Island/datapacks")).unwrap();
        fs::write(instance.join("saves/Island/level.dat"), b"level").unwrap();
        fs::write(instance.join("saves/Island/datapacks/sky.zip"), b"pack").unwrap();
        fs::write(instance.join("minecraftinstance.json"), br#"{"name":"Sky","gameVersion":"1.20.1","baseModLoader":{"name":"forge-47.4.0-1.20.1"}}"#).unwrap();
        Locations {
            home,
            selene: root.join("selene"),
            data: root.join("data"),
            local: root.join("local"),
            documents: root.join("docs"),
        }
    }

    #[tokio::test]
    async fn only_a_current_discovery_id_can_trigger_an_import() {
        let temp = tempfile::tempdir().unwrap();
        let launcher = Launcher::new(&temp.path().join("selene"), None).unwrap();
        let roots = fixture(temp.path());
        let id = roots.discover(&[]).instances.pop().unwrap().id;
        assert!(matches!(
            selected(&roots, "../worlds"),
            Err(Error::ContentChanged)
        ));
        let path = roots
            .home
            .join("curseforge/minecraft/Instances/Sky/minecraftinstance.json");
        fs::write(path, br#"{"name":"Changed","gameVersion":"1.21.1"}"#).unwrap();
        let failure = import(&launcher, roots, id, |_| panic!("unexpected write")).await;
        assert!(matches!(
            failure,
            Err(CommandError::Core(Error::ContentChanged))
        ));
        launcher.check_idle().unwrap();
        assert_eq!(launcher.instances.list().await.unwrap().len(), 0);
    }

    #[tokio::test]
    async fn pinned_profile_copies_and_verifies_before_the_app_can_exit() {
        let temp = tempfile::tempdir().unwrap();
        let launcher = Arc::new(Launcher::new(&temp.path().join("selene"), None).unwrap());
        let roots = fixture(temp.path());
        let id = roots.discover(&[]).instances.pop().unwrap().id;
        let observer = Arc::clone(&launcher);
        let (sender, events) = std::sync::mpsc::channel();
        let imported = import(&launcher, roots, id, move |p| {
            sender.send((observer.on_close(), p)).unwrap();
        })
        .await
        .unwrap();
        launcher.check_idle().unwrap();
        assert_eq!(launcher.on_close(), OnClose::Exit);
        let progress: Vec<_> = events
            .into_iter()
            .map(|(state, event)| {
                assert_eq!(state, OnClose::FinishWrites);
                event
            })
            .collect();
        assert!(!progress.first().unwrap().verifying);
        let last = progress.last().unwrap();
        assert!(last.verifying);
        assert_eq!((last.bytes_copied, last.total_bytes), (9, 9));
        let copy = launcher.game_dir(&imported.id).unwrap();
        assert_eq!(
            fs::read(copy.join("saves/Island/datapacks/sky.zip")).unwrap(),
            b"pack"
        );
        assert!(!copy.join("minecraftinstance.json").exists());
    }
}
