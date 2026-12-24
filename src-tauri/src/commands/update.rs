use selene_core::update::{self, Update};
use serde::Serialize;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_opener::OpenerExt;

use crate::error::{CommandError, CommandResult};
use crate::installation::INSTALLATION;
use crate::state::Launcher;

static INSTALLER: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn check_can_exit(app: &AppHandle, launcher: &Launcher) -> CommandResult<()> {
    launcher.check_idle()?;
    if app
        .webview_windows()
        .keys()
        .any(|label| label.starts_with("editor-"))
    {
        return Err(CommandError::ServerEditorOpen);
    }
    Ok(())
}

#[derive(Serialize)]
pub struct UpdateOffer {
    version: String,
    notes: String,
    portable: bool,
}

impl From<Update> for UpdateOffer {
    fn from(update: Update) -> Self {
        Self {
            version: update.version,
            notes: update.notes,
            portable: INSTALLATION.data_dir.is_some(),
        }
    }
}

async fn latest(app: &AppHandle, launcher: &Launcher) -> CommandResult<Option<Update>> {
    let current = app.package_info().version.to_string();
    Ok(update::check(&launcher.client, &current).await?)
}

#[tauri::command]
pub async fn check_update(
    app: AppHandle,
    launcher: State<'_, Launcher>,
) -> CommandResult<Option<UpdateOffer>> {
    Ok(latest(&app, &launcher).await?.map(UpdateOffer::from))
}

#[tauri::command]
pub async fn install_update(
    app: AppHandle,
    launcher: State<'_, Launcher>,
    version: String,
) -> CommandResult<Option<UpdateOffer>> {
    let _installer = INSTALLER
        .try_lock()
        .map_err(|_| CommandError::GameRunning)?;
    let Some(update) = latest(&app, &launcher).await? else {
        return Ok(None);
    };
    if update.version != version {
        return Ok(Some(update.into()));
    }
    if INSTALLATION.data_dir.is_some() {
        let url = format!(
            "https://github.com/LunixSudo/selene-launcher/releases/tag/v{}",
            update.version
        );
        app.opener()
            .open_url(url, None::<&str>)
            .map_err(std::io::Error::other)?;
        return Ok(Some(update.into()));
    }

    check_can_exit(&app, &launcher)?;
    let dir = app
        .path()
        .temp_dir()
        .map_err(std::io::Error::other)?
        .join("selene-launcher-update");
    let installer = update::download(&launcher.client, &update, &dir).await?;
    check_can_exit(&app, &launcher)?;
    std::process::Command::new(&installer)
        .args(["/UPDATE", "/P", "/R"])
        .spawn()?;
    app.exit(0);
    Ok(None)
}

/// Whether this copy was installed and can be removed with its uninstaller. The portable
/// version has none: deleting its folder is enough.
#[tauri::command]
pub fn can_uninstall() -> bool {
    uninstaller().is_some()
}

/// Starts the Windows uninstaller and closes the launcher so its files can be removed.
#[tauri::command]
pub fn uninstall_launcher(app: AppHandle) -> CommandResult<()> {
    let _installer = INSTALLER
        .try_lock()
        .map_err(|_| CommandError::GameRunning)?;
    check_can_exit(&app, &app.state::<Launcher>())?;
    let uninstaller = uninstaller()
        .ok_or_else(|| CommandError::Io(std::io::Error::from(std::io::ErrorKind::NotFound)))?;
    std::process::Command::new(uninstaller)
        .spawn()
        .map_err(CommandError::Spawn)?;
    app.exit(0);
    Ok(())
}

fn uninstaller() -> Option<std::path::PathBuf> {
    if !cfg!(windows) || INSTALLATION.data_dir.is_some() {
        return None;
    }
    let path = std::env::current_exe()
        .ok()?
        .parent()?
        .join("uninstall.exe");
    path.is_file().then_some(path)
}
