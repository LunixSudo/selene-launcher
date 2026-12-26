mod account;
mod backdrop;
mod catalog_queue;
mod commands;
mod config;
mod diagnostics;
mod discord;
mod error;
mod file_editor;
mod game_window;
mod gpu;
mod hardware;
mod installation;
mod local_servers;
mod process_output;
mod server_workspace;
mod state;
mod watch;

use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use tauri::{AppHandle, Emitter, Manager, RunEvent, WebviewWindowBuilder};

use crate::commands::shortcut::launch_arg;
use crate::installation::INSTALLATION;
use crate::state::{Launcher, OnClose};

pub(crate) const MAIN_WINDOW: &str = "main";

const WEBVIEW2_URL: &str = "https://go.microsoft.com/fwlink/p/?LinkId=2124703";
/// What the uninstaller starts the launcher with when the player deletes everything.
const FORGET_ACCOUNTS_ARG: &str = "--forget-accounts";
#[cfg(windows)]
const REMOVE_SHORTCUTS_ARG: &str = "--remove-instance-shortcuts";

/// Starts the launcher.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
#[expect(clippy::too_many_lines, reason = "most of it is the list of commands")]
pub fn run() {
    let mut args = std::env::args_os().skip(1);
    let action = args.next();
    #[cfg(windows)]
    if action.as_deref() == Some(REMOVE_SHORTCUTS_ARG.as_ref()) {
        if INSTALLATION.data_dir.is_none()
            && let (Some(dir), Some(desktop), Ok(exe)) = (
                installed_data_dir(),
                dirs::desktop_dir(),
                std::env::current_exe(),
            )
        {
            commands::shortcut::remove_instance_shortcuts(&dir.join("instances"), &desktop, &exe);
        }
        return;
    }
    if action.as_deref() == Some(FORGET_ACCOUNTS_ARG.as_ref()) {
        if let Some(dir) = INSTALLATION.data_dir.clone().or_else(installed_data_dir) {
            account::forget_all(&dir.join("accounts.json"));
        }
        return;
    }
    let mut context = tauri::generate_context!();
    INSTALLATION.configure(context.config_mut());
    if action.as_deref() == Some("--edit".as_ref()) {
        if let Some(path) = args.next()
            && args.next().is_none()
            && let Err(err) = file_editor::run(context, PathBuf::from(path))
        {
            report_startup_error(&err);
        }
        return;
    }
    let app = tauri::Builder::default()
        // A second start, say from a desktop shortcut, hands its request to the open window.
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            if let Some(id) = launch_arg(&args) {
                let _ = app.emit("launch-request", id);
            }
            show_main_window(app);
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .on_page_load(|webview, _| backdrop::keep_backdrop(&webview.window()))
        .setup(setup)
        .invoke_handler(tauri::generate_handler![
            server_workspace::server_files,
            server_workspace::server_file_index,
            server_workspace::server_read_text,
            server_workspace::server_validate_new_file,
            server_workspace::server_write_text,
            server_workspace::server_export_zip,
            server_workspace::server_import_zip,
            server_workspace::inspect_server_archive,
            server_workspace::server_reset_world,
            server_workspace::server_open_backups,
            server_workspace::server_snapshots,
            server_workspace::create_server_snapshot,
            server_workspace::delete_server_snapshot,
            server_workspace::restore_server_snapshot,
            local_servers::local_servers,
            local_servers::delete_local_server,
            local_servers::open_server_editor,
            local_servers::server_editor_is_focused,
            local_servers::take_server_editor_files,
            local_servers::local_server_versions,
            local_servers::create_local_server,
            local_servers::paper_completion_builds,
            local_servers::install_paper_completions,
            local_servers::server_change_choices,
            local_servers::change_local_server,
            local_servers::configure_local_server,
            local_servers::server_memory_limit,
            local_servers::open_local_server,
            local_servers::start_local_server,
            local_servers::local_server_command,
            local_servers::local_server_suggestions,
            local_servers::local_server_console,
            server_workspace::local_server_commands,
            server_workspace::local_server_resources,
            local_servers::local_server_addons,
            local_servers::inspect_server_addons,
            local_servers::update_server_addon,
            local_servers::remove_server_addon,
            local_servers::search_server_addons,
            local_servers::preview_server_addon,
            local_servers::install_server_addon,
            local_servers::enable_server_addon,
            commands::accounts,
            commands::sign_in,
            commands::cancel_sign_in,
            commands::content::modpacks::search_modpacks,
            commands::content::modpacks::modpack_versions,
            commands::content::modpacks::update_modpack,
            commands::content::modpacks::install_modpack,
            commands::player_name_status,
            commands::create_player,
            commands::name_change,
            commands::change_name,
            commands::sign_out,
            commands::set_active_account,
            commands::versions,
            commands::loader_versions,
            commands::instances,
            commands::migration::discover_instances,
            commands::migration::stop_instance_scan,
            commands::migration::import_external_instance,
            commands::migration::recycle_external_instance,
            commands::create_instance,
            commands::prepare_instance,
            commands::prefetch_java,
            commands::update_instance,
            commands::duplicate_instance,
            commands::delete_instance,
            commands::open_instance_folder,
            commands::open_data_folder,
            commands::config,
            commands::take_startup_launch,
            commands::take_missed_crashes,
            commands::running_games,
            commands::set_discord_presence,
            commands::privacy::privacy_status,
            commands::privacy::accept_privacy,
            commands::shortcut::create_shortcut,
            commands::shortcut::update_shortcut,
            commands::skins::skin_profile,
            commands::skins::apply_skin,
            commands::skins::reset_skin,
            commands::skins::set_cape,
            commands::skins::saved_skins,
            commands::skins::skin_image,
            commands::skins::add_skin,
            commands::skins::save_current_skin,
            commands::skins::set_skin_variant,
            commands::skins::remove_skin,
            commands::set_config,
            commands::game_log,
            commands::memory_info,
            commands::set_instance_memory,
            commands::set_launch_options,
            commands::launch_instance,
            commands::stop_instance,
            commands::cancel_launch,
            commands::content::catalog::has_curseforge,
            commands::content::catalog::search_catalog,
            commands::content::catalog::catalog_categories,
            commands::content::installed::installed_projects,
            commands::content::installed::installed_content,
            commands::content::installed::refresh_installed_labels,
            catalog_queue::load_catalog_queue,
            catalog_queue::save_catalog_queue,
            catalog_queue::background_catalog,
            commands::content::install::preview_install,
            commands::content::install::prefetch_catalog,
            commands::content::install::release_catalog_prefetch,
            commands::content::install::install_content,
            commands::content::installed::set_content_enabled,
            commands::content::installed::watch_content,
            commands::content::installed::unwatch_content,
            commands::content::installed::remove_content,
            commands::content::installed::count_content_updates,
            commands::content::installed::check_updates,
            commands::content::installed::update_content,
            commands::content::catalog::project_versions,
            commands::content::catalog::curseforge_changelog,
            commands::content::catalog::install_version,
            commands::content::catalog::project_page,
            commands::content::version_change::preview_version_change,
            commands::content::version_change::change_version,
            commands::content::version_change::change_loader_build,
            commands::support::log_ui_error,
            commands::support::open_logs_folder,
            commands::support::preview_report,
            commands::support::report_problem,
            commands::optifine::optifine_state,
            commands::optifine::open_optifine,
            commands::packs::import_pack,
            commands::packs::export_pack,
            commands::transfer::export_settings,
            commands::transfer::import_settings,
            commands::update::check_update,
            commands::update::install_update,
            commands::update::can_uninstall,
            commands::update::uninstall_launcher,
            commands::saves::worlds,
            commands::saves::rename_world,
            commands::saves::open_world_folder,
            commands::saves::back_up_world,
            commands::saves::world_backups,
            commands::saves::delete_world_backup,
            commands::saves::restore_world,
            commands::saves::delete_world,
            commands::saves::servers,
            commands::saves::save_servers,
            commands::saves::screenshots,
            commands::saves::open_screenshot,
            commands::saves::delete_screenshot,
        ])
        .build(context);
    match app {
        Ok(app) => app.run(on_event),
        Err(err) => report_startup_error(&err),
    }
}

/// Where `setup` puts the data without a window to ask: the same folder Tauri names.
fn installed_data_dir() -> Option<PathBuf> {
    dirs::data_dir().map(|dir| dir.join("SeleneLauncher"))
}

fn setup(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let data_dir = match INSTALLATION.data_dir.clone() {
        Some(dir) => dir,
        None => app.path().data_dir()?.join("SeleneLauncher"),
    };
    app.handle().plugin(diagnostics::plugin(&data_dir))?;
    // Reading the hardware can take a moment on some PCs, and the window need not wait for it.
    let version = app.package_info().version.to_string();
    let portable = INSTALLATION.data_dir.is_some();
    let log_dir = data_dir.clone();
    std::thread::spawn(move || {
        log::info!(
            "Selene Launcher {version} on {}, {} {}, {}, {} MB of memory, {}{}",
            commands::support::system(),
            if cfg!(windows) {
                "WebView2"
            } else {
                "WebKitGTK"
            },
            tauri::webview_version().unwrap_or_default(),
            hardware::summary(),
            state::total_memory_mb(),
            hardware::disk(&log_dir),
            if portable { ", portable" } else { "" }
        );
    });
    let report_panic = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        log::error!("{info}");
        report_panic(info);
    }));
    let args: Vec<String> = std::env::args().collect();
    if let Err(err) = selene_core::server::workspace::recover(&data_dir.join("servers")) {
        log::error!("Could not recover a local server: {err}");
    }
    app.manage(Launcher::new(&data_dir, launch_arg(&args))?);
    app.manage(watch::FolderWatch::default());
    show_if_still_hidden(app.handle());
    Ok(())
}

/// The page shows the window once it has drawn; this covers a page that never loads, so the
/// launcher does not run without a window.
fn show_if_still_hidden(app: &AppHandle) {
    const WAIT: std::time::Duration = std::time::Duration::from_secs(5);
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(WAIT);
        if let Some(window) = app.get_webview_window(MAIN_WINDOW)
            && !window.is_visible().unwrap_or(true)
            && !catalog_queue::in_background()
        {
            let _ = window.show();
        }
    });
}

/// Without a window there is nowhere else to say why the launcher did not open. The usual
/// cause is a PC without the `WebView2` runtime, which the installer adds but the portable zip
/// cannot.
fn report_startup_error(err: &tauri::Error) -> ! {
    let message = format!(
        "Selene Launcher could not start. It needs the Microsoft Edge WebView2 Runtime: \
         {WEBVIEW2_URL}\n\nSelene Launcher не удалось запустить. Нужен Microsoft Edge \
         WebView2 Runtime: {WEBVIEW2_URL}\n\n{err}"
    );
    #[cfg(windows)]
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title("Selene Launcher")
        .set_description(message.as_str())
        .show();
    eprintln!("{message}");
    std::process::exit(1);
}

fn on_event(app: &AppHandle, event: RunEvent) {
    if matches!(event, RunEvent::Exit) {
        let launcher = app.state::<Launcher>();
        launcher.content().cache.transfers.clear();
        launcher.servers.addon_previews.transfers.clear();
        return;
    }
    if let RunEvent::ExitRequested {
        code: None, api, ..
    } = event
    {
        match app.state::<Launcher>().on_close() {
            OnClose::Exit => {}
            OnClose::WaitForProcess => api.prevent_exit(),
            OnClose::FinishWrites => {
                api.prevent_exit();
                wait_for_writes(app);
            }
        }
    }
}

fn wait_for_writes(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
            if !app.webview_windows().is_empty() {
                return;
            }
            if app.state::<Launcher>().on_close() != OnClose::FinishWrites {
                let handle = app.clone();
                let _ = app.run_on_main_thread(move || exit_if_unattended(&handle));
                return;
            }
        }
    });
}

pub(crate) fn exit_if_unattended(app: &AppHandle) {
    if app.webview_windows().is_empty() {
        match app.state::<Launcher>().on_close() {
            OnClose::Exit => app.exit(0),
            OnClose::FinishWrites => wait_for_writes(app),
            OnClose::WaitForProcess => {}
        }
    }
}

/// Brings the main window to the front, opening it again if it was closed.
pub(crate) fn show_main_window(app: &AppHandle) {
    // A game ending and a second start can both ask for the window at the same moment; without
    // the lock both would see it missing and each would open one.
    static OPENING: Mutex<()> = Mutex::new(());
    let _opening = OPENING.lock().unwrap_or_else(PoisonError::into_inner);
    catalog_queue::foreground();
    if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
        return;
    }
    let config = app
        .config()
        .app
        .windows
        .iter()
        .find(|window| window.label == MAIN_WINDOW);
    if let Some(config) = config {
        let _ =
            WebviewWindowBuilder::from_config(app, config).and_then(WebviewWindowBuilder::build);
        show_if_still_hidden(app);
    }
}
