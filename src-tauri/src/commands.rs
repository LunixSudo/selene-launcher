#![allow(
    clippy::needless_pass_by_value,
    reason = "Tauri hands command arguments over by value"
)]

pub mod content;
pub mod migration;
pub mod optifine;
pub mod packs;
pub mod privacy;
pub mod saves;
pub mod shortcut;
pub mod skins;
pub mod support;
pub mod transfer;
pub mod update;

use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use jiff::Timestamp;
use selene_core::crash::{self, CrashReport};
use selene_core::download;
use selene_core::game::{self, Installed, Stage};
use selene_core::instance::Instance;
use selene_core::java;
use selene_core::launch::{self, LaunchAccount, LaunchOptions, LaunchRequest};
use selene_core::loader::{self, Loader, LoaderRelease, LoaderVersion};
use selene_core::manifest::VersionKind;
use selene_core::memory;
use selene_core::mods::ContentKind;
use selene_core::names::{NameChange, NameStatus};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_opener::OpenerExt;
use tokio::sync::oneshot;

use crate::account::{Account, AccountList};
use crate::config::{Config, GameWindow};
use crate::discord::Presence;
use crate::error::{CommandError, CommandResult};
use crate::process_output::{self, LogSnapshot};
use crate::state::{Launcher, Operation, RunningGame};
use crate::{game_window, gpu};

/// Between them they run on Java 8, 16, 17 and 21.
const POPULAR_VERSIONS: [&str; 5] = ["1.8.9", "1.12.2", "1.16.5", "1.20.1", "1.21.1"];
/// How long a game gets to save and quit after Stop before it is killed.
const CLOSE_TIMEOUT: Duration = Duration::from_secs(20);
const CLOSE_POLL_INTERVAL: Duration = Duration::from_millis(300);
const HUNG_AFTER_QUIET: Duration = Duration::from_secs(5);
const CLOSE_LOG_LINES: usize = 30;
/// A game still in its menus has nothing to save, but gets a moment to quit on its own.
const MENU_CLOSE_TIMEOUT: Duration = Duration::from_secs(3);
const UNFIT_LOOKUP_TIMEOUT: Duration = Duration::from_secs(5);
/// How much of the game's output goes into the launcher log when it crashes.
const CRASH_LOG_LINES: usize = 40;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionSummary {
    id: String,
    kind: VersionKind,
    release_time: Timestamp,
}

/// Amounts in megabytes.
#[derive(Debug, Clone, Serialize)]
pub struct MemoryInfo {
    total: u64,
    max: u32,
    recommended: u32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct LaunchProgress<'a> {
    instance_id: &'a str,
    stage: &'static str,
    percent: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    transfer: Option<LaunchTransfer>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct LaunchTransfer {
    files_done: usize,
    files_total: usize,
    bytes_done: u64,
    bytes_total: u64,
}

#[derive(Default)]
struct LaunchUpdates {
    last: Option<(Stage, download::Progress, Instant)>,
}

impl LaunchUpdates {
    fn update<'a>(
        &mut self,
        id: &'a str,
        stage: Stage,
        progress: download::Progress,
    ) -> Option<LaunchProgress<'a>> {
        let percent = progress.percent();
        if let Some((_, previous, time)) = self.last.filter(|(last, ..)| *last == stage) {
            let finishing = progress.files_total.saturating_sub(progress.files_done) <= 10
                && progress.files_done != previous.files_done;
            if previous == progress
                || (previous.bytes_done > 0
                    && !finishing
                    && percent == previous.percent()
                    && time.elapsed() < Duration::from_millis(180))
            {
                return None;
            }
        } else if percent == 100 {
            return None;
        }
        self.last = Some((stage, progress, Instant::now()));
        Some(LaunchProgress {
            instance_id: id,
            stage: match stage {
                Stage::Files => "files",
                Stage::Java => "java",
                Stage::Loader => "loader",
            },
            percent,
            transfer: (progress.files_total > 0).then_some(LaunchTransfer {
                files_done: progress.files_done,
                files_total: progress.files_total,
                bytes_done: progress.bytes_done,
                bytes_total: progress.bytes_total,
            }),
        })
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct GameExited {
    instance_id: String,
    code: Option<i32>,
    /// Set when the game closed with an error.
    crash: Option<CrashReport>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct GameLog<'a> {
    instance_id: &'a str,
    end: u64,
}

#[tauri::command]
pub fn accounts(launcher: State<'_, Launcher>) -> CommandResult<AccountList> {
    launcher.accounts.list()
}

#[tauri::command]
pub async fn sign_in(app: AppHandle, launcher: State<'_, Launcher>) -> CommandResult<Account> {
    launcher
        .accounts
        .sign_in(&launcher.client, |url| {
            app.opener()
                .open_url(url, None::<&str>)
                .map_err(|err| CommandError::Io(std::io::Error::other(err)))
        })
        .await
}

#[tauri::command]
pub async fn player_name_status(
    launcher: State<'_, Launcher>,
    name: String,
) -> CommandResult<NameStatus> {
    launcher
        .accounts
        .player_name_status(&launcher.client, &name)
        .await
}

/// Finishes a sign-in that stopped with `needsPlayerName`.
#[tauri::command]
pub async fn create_player(launcher: State<'_, Launcher>, name: String) -> CommandResult<Account> {
    launcher
        .accounts
        .create_player(&launcher.client, &name)
        .await
}

#[tauri::command]
pub async fn name_change(launcher: State<'_, Launcher>) -> CommandResult<NameChange> {
    launcher.accounts.name_change(&launcher.client).await
}

#[tauri::command]
pub async fn change_name(
    launcher: State<'_, Launcher>,
    account_id: String,
    name: String,
) -> CommandResult<Account> {
    launcher
        .accounts
        .change_name(&launcher.client, &account_id, &name)
        .await
}

#[tauri::command]
pub async fn cancel_sign_in(launcher: State<'_, Launcher>) -> CommandResult<()> {
    launcher.accounts.cancel_sign_in().await;
    Ok(())
}

#[tauri::command]
pub async fn sign_out(launcher: State<'_, Launcher>, id: String) -> CommandResult<()> {
    launcher.accounts.sign_out(&id).await
}

#[tauri::command(async)]
pub fn set_active_account(launcher: State<'_, Launcher>, id: String) -> CommandResult<()> {
    launcher.accounts.set_active(&id)
}

#[tauri::command]
pub async fn versions(launcher: State<'_, Launcher>) -> CommandResult<Vec<VersionSummary>> {
    let manifest = launcher.manifest().await?;
    Ok(manifest
        .versions
        .iter()
        .map(|entry| VersionSummary {
            id: entry.id.clone(),
            kind: entry.kind,
            release_time: entry.release_time,
        })
        .collect())
}

#[tauri::command]
pub async fn loader_versions(
    launcher: State<'_, Launcher>,
    loader: Loader,
    game_version: String,
    refresh: Option<bool>,
) -> CommandResult<Vec<LoaderRelease>> {
    let cache = launcher.dirs.versions().join("loaders");
    let options = loader::ReleaseOptions {
        manifest: launcher.cached_manifest(),
        refresh: refresh.unwrap_or(false),
    };
    Ok(
        loader::releases_with_options(&launcher.client, loader, &game_version, &cache, options)
            .await?,
    )
}

#[tauri::command]
pub async fn instances(launcher: State<'_, Launcher>) -> CommandResult<Vec<Instance>> {
    Ok(launcher.instances.list().await?)
}

#[tauri::command]
pub async fn create_instance(
    launcher: State<'_, Launcher>,
    name: String,
    version: String,
    loader: Option<LoaderVersion>,
) -> CommandResult<Instance> {
    if launcher.manifest().await?.get(&version).is_none() {
        return Err(CommandError::UnknownVersion(version));
    }
    Ok(launcher.instances.create(&name, &version, loader).await?)
}

#[tauri::command]
pub async fn memory_info(
    launcher: State<'_, Launcher>,
    instance_id: String,
) -> CommandResult<MemoryInfo> {
    Ok(MemoryInfo {
        total: launcher.total_memory_mb,
        max: memory::max_mb(launcher.total_memory_mb),
        recommended: memory::for_game(&launcher.game_dir(&instance_id)?, launcher.total_memory_mb)
            .await?,
    })
}

/// `None` goes back to the automatic amount.
#[tauri::command]
pub async fn set_instance_memory(
    launcher: State<'_, Launcher>,
    instance_id: String,
    created_at: Timestamp,
    max_memory_mb: Option<u32>,
) -> CommandResult<Instance> {
    Ok(launcher
        .instances
        .set_memory(
            &instance_id,
            created_at,
            max_memory_mb,
            launcher.total_memory_mb,
        )
        .await?)
}

/// Renames the instance and changes how its card looks.
#[tauri::command]
pub async fn update_instance(
    launcher: State<'_, Launcher>,
    id: String,
    created_at: Timestamp,
    name: String,
    icon: Option<String>,
    cover: Option<String>,
    group: Option<String>,
) -> CommandResult<Instance> {
    Ok(launcher
        .instances
        .update_card(&id, created_at, &name, icon, cover, group)
        .await?)
}

#[tauri::command]
pub async fn duplicate_instance(
    launcher: State<'_, Launcher>,
    id: String,
    created_at: Timestamp,
    name: String,
) -> CommandResult<Instance> {
    let _edit = launcher.begin_edit(&id).await?;
    Ok(launcher.instances.duplicate(&id, created_at, &name).await?)
}

/// Game window and JVM options for one instance.
#[tauri::command]
pub async fn set_launch_options(
    launcher: State<'_, Launcher>,
    instance_id: String,
    created_at: Timestamp,
    auto_java_args: bool,
    java_args: String,
    java_path: Option<PathBuf>,
) -> CommandResult<Instance> {
    Ok(launcher
        .instances
        .set_launch_options(
            &instance_id,
            created_at,
            auto_java_args,
            &java_args,
            java_path,
        )
        .await?)
}

#[tauri::command]
pub async fn open_instance_folder(
    app: AppHandle,
    launcher: State<'_, Launcher>,
    id: String,
) -> CommandResult<()> {
    let dir = launcher.game_dir(&id)?;
    tokio::fs::create_dir_all(&dir).await?;
    saves::open_path(&app, &dir)
}

#[tauri::command]
pub fn set_discord_presence(launcher: State<'_, Launcher>, presence: Option<Presence>) {
    launcher.discord.set(presence);
}

/// Crashes of games that ended while the launcher window was closed, handed out once.
#[tauri::command]
pub fn take_missed_crashes(launcher: State<'_, Launcher>) -> HashMap<String, CrashReport> {
    launcher.take_missed_crashes()
}

/// Games started before the launcher window was opened again.
#[tauri::command]
pub fn running_games(launcher: State<'_, Launcher>) -> Vec<RunningGame> {
    launcher.running_games()
}

/// The instance a desktop shortcut asked to start, handed out once.
#[tauri::command]
pub fn take_startup_launch(launcher: State<'_, Launcher>) -> Option<String> {
    launcher.take_startup_launch()
}

#[tauri::command]
pub fn config(launcher: State<'_, Launcher>) -> Config {
    launcher.config.get()
}

#[tauri::command(async)]
pub fn set_config(launcher: State<'_, Launcher>, config: Config) -> CommandResult<()> {
    Ok(launcher.config.set(config)?)
}

#[tauri::command(async)]
pub fn open_data_folder(app: AppHandle, launcher: State<'_, Launcher>) -> CommandResult<()> {
    std::fs::create_dir_all(&launcher.data_dir)?;
    saves::open_path(&app, &launcher.data_dir)
}

#[tauri::command]
pub async fn delete_instance(
    app: AppHandle,
    launcher: State<'_, Launcher>,
    id: String,
    created_at: Timestamp,
) -> CommandResult<()> {
    launcher.instances.require_created(&id, created_at).await?;
    launcher.cancel_preparing(&id).await?;
    let edit = launcher.begin_edit(&id).await?;
    let desktop = app.path().desktop_dir().ok();
    launcher
        .instances
        .recycle(&id, created_at, move |folder| {
            let _guard = edit;
            shortcut::recycle_instance(folder, desktop.as_deref(), saves::recycle)
        })
        .await?;
    launcher.forget_instance(&id);
    Ok(())
}

/// Downloads whatever the instance is missing and starts the game.
///
/// Resolves once the game process has started; `game-exited` is emitted when it closes.
#[tauri::command]
pub async fn launch_instance(
    app: AppHandle,
    launcher: State<'_, Launcher>,
    id: String,
    server: Option<String>,
    world: Option<String>,
) -> CommandResult<()> {
    // A background download of this instance gives way; the start fetches what is left at
    // full speed.
    launcher.cancel_background(&id).await?;
    let Some(cancelled) = launcher.start_running(&id, Operation::Launch) else {
        return Err(CommandError::AlreadyRunning(id));
    };

    let result = start_game(&app, &launcher, &id, server, world, cancelled).await;
    if result.is_err() {
        launcher.stop_running(&id);
        // The window may have been closed while the game was being prepared.
        crate::exit_if_unattended(&app);
    }
    result
}

/// Downloads a new instance's game right away, so the first start is quick. Skipped without
/// an account, since the game cannot be played then anyway.
#[tauri::command]
pub async fn prepare_instance(
    app: AppHandle,
    launcher: State<'_, Launcher>,
    id: String,
) -> CommandResult<()> {
    let Some(cancelled) = launcher.start_running(&id, Operation::Prepare) else {
        return Ok(());
    };
    let result = tokio::select! {
        biased;
        _ = cancelled => Err(CommandError::Cancelled),
        // Other instances keep downloading meanwhile; only idle work makes way.
        result = download::alongside(async {
            let instance = launcher.instances.require(&id).await?;
            instance.ensure_pack_ready()?;
            if launcher.accounts.list()?.active.is_some() {
                install_game(&app, &launcher, &instance).await?;
            }
            Ok(())
        }) => result,
    };
    launcher.stop_running(&id);
    result
}

/// Brings the Java the launcher installed up to date, then fetches the Java that the newest
/// release and the most played older versions run on, so their first start does not wait.
#[tauri::command]
pub async fn prefetch_java(launcher: State<'_, Launcher>) -> CommandResult<()> {
    static RUNNING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let Ok(_running) = RUNNING.try_lock() else {
        return Ok(());
    };
    let runtimes = launcher.dirs.runtimes();
    match download::in_background(java::update_installed(&launcher.client, &runtimes)).await {
        Ok(updated) if !updated.is_empty() => log::info!("updated Java {}", updated.join(", ")),
        Ok(_) => {}
        // A runtime a running game holds open cannot be replaced; the next start tries again.
        Err(err) => log::warn!("could not update Java: {err}"),
    }
    let manifest = launcher.manifest().await?;
    let latest = manifest.latest.release.as_str();
    for id in std::iter::once(latest).chain(POPULAR_VERSIONS) {
        let Some(entry) = manifest.get(id) else {
            continue;
        };
        // Versions that share a Java find it installed and move on at once.
        download::in_background(game::install_java(&launcher.client, &launcher.dirs, entry))
            .await?;
    }
    Ok(())
}

/// Closes the game as its window would, so it saves the world, and kills it if it hangs.
#[tauri::command]
pub fn stop_instance(launcher: State<'_, Launcher>, id: String) -> bool {
    launcher.stop_game(&id)
}

/// Stops a start that is still downloading. The start then fails as cancelled.
#[tauri::command]
pub async fn cancel_launch(launcher: State<'_, Launcher>, id: String) -> CommandResult<()> {
    launcher.cancel_preparing(&id).await
}

async fn start_game(
    app: &AppHandle,
    launcher: &Launcher,
    id: &str,
    server: Option<String>,
    world: Option<String>,
    mut cancelled: oneshot::Receiver<()>,
) -> CommandResult<()> {
    // Read after reserving the instance: a pack update may have started while waiting.
    let instance = launcher.instances.require(id).await?;
    instance.ensure_pack_ready()?;
    let prepare = async {
        let account = launcher.accounts.launch_account(&launcher.client).await?;
        let installed = prepare_game(app, launcher, &instance).await?;
        Ok::<_, CommandError>((account, installed))
    };
    let (account, installed) = tokio::select! {
        biased;
        _ = &mut cancelled => return Err(CommandError::Cancelled),
        result = prepare => result?,
    };
    run_game(app, launcher, instance, account, server, world, installed).await
}

/// Brings the mods up to date if the player wants that, then installs whatever is missing.
async fn prepare_game(
    app: &AppHandle,
    launcher: &Launcher,
    instance: &Instance,
) -> CommandResult<Installed> {
    if launcher.config.get().auto_update_mods && instance.loader.is_some() {
        let _ = app.emit(
            "launch-progress",
            LaunchProgress {
                instance_id: &instance.id,
                stage: "mods",
                percent: 0,
                transfer: None,
            },
        );
        // Being offline should not stop the game from starting with the mods it has.
        let _ = content::update_all(app, launcher, &instance.id, ContentKind::Mod, None).await;
    }
    install_game(app, launcher, instance).await
}

fn log_start(instance: &Instance, options: &LaunchOptions) {
    let loader = instance
        .loader
        .as_ref()
        .map(|loader| format!(" {:?} {}", loader.loader, loader.version))
        .unwrap_or_default();
    log::info!(
        "starting {} ({}{loader}), {} MB, Java {}, {} extra JVM arguments",
        instance.id,
        instance.version,
        options.max_memory_mb,
        options.java.display(),
        options.extra_jvm_args.len()
    );
}

async fn run_game(
    app: &AppHandle,
    launcher: &Launcher,
    instance: Instance,
    account: LaunchAccount,
    server: Option<String>,
    world: Option<String>,
    installed: Installed,
) -> CommandResult<()> {
    let legacy_forge = instance
        .loader
        .as_ref()
        .is_some_and(|loader| loader.loader == Loader::Forge)
        && installed.version.minecraft_arguments.is_some();
    let config = launcher.config.get();
    let game_window = config.game_window;
    let request = LaunchRequest {
        account,
        server,
        world,
        resolution: match game_window {
            GameWindow::Custom { width, height } => Some((width, height)),
            GameWindow::Fullscreen | GameWindow::Standard => None,
        },
        total_memory_mb: launcher.total_memory_mb,
        cores: crate::hardware::cores(),
    };
    let options = LaunchOptions::for_instance(
        &launcher.dirs,
        &launcher.instances,
        &instance,
        &installed,
        request,
    )
    .await?;
    if instance.java_path.is_none() {
        gpu::set_high_performance(&options.java, config.high_performance_gpu);
    }
    log_start(&instance, &options);
    let language = config
        .game_language
        .or_else(|| sys_locale::get_locale().and_then(|locale| launch::game_language(&locale)));
    // On Windows switch to fullscreen only after the loading screen stops blocking input.
    let fullscreen_on_start = (game_window == GameWindow::Fullscreen).then_some(!cfg!(windows));
    let command =
        options.prepare_command(&installed.version, language.as_deref(), fullscreen_on_start)?;
    launcher.accounts.check_player(&options.account.uuid)?;
    let stopped = launcher.begin_playing(&instance.id)?;
    let child = tokio::process::Command::from(command.to_command())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(CommandError::Spawn)?;

    let instance = match launcher
        .instances
        .record_start(&instance.id, instance.version.clone(), Timestamp::now())
        .await
    {
        Ok(latest) => latest,
        Err(err) => {
            // The process is already alive and still needs its log reader and stop handler.
            log::warn!("could not save the game start: {err}");
            instance
        }
    };
    launcher.clear_log(&instance.id);

    log_changed(app, &instance.id, launcher.log_end(&instance.id));
    let _ = app.emit("game-started", &instance.id);
    if cfg!(windows)
        && game_window == GameWindow::Fullscreen
        && let Some(pid) = child.id()
    {
        tauri::async_runtime::spawn(fullscreen_when_loaded(
            app.clone(),
            instance.id.clone(),
            pid,
        ));
    }
    tauri::async_runtime::spawn(watch_game(
        app.clone(),
        instance.id,
        options.account.access_token,
        child,
        stopped,
        legacy_forge,
    ));
    Ok(())
}

/// Downloads the game, Java and mod loader for an instance, reporting progress on its card.
async fn install_game(
    app: &AppHandle,
    launcher: &Launcher,
    instance: &Instance,
) -> CommandResult<Installed> {
    let entry = launcher
        .manifest()
        .await?
        .get(&instance.version)
        .ok_or_else(|| CommandError::UnknownVersion(instance.version.clone()))?;

    let updates = Mutex::new(LaunchUpdates::default());
    game::install(
        &launcher.client,
        &launcher.dirs,
        entry,
        instance.loader.as_ref(),
        instance.java_path.as_deref(),
        |stage, progress| {
            let next = updates
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .update(&instance.id, stage, progress);
            if let Some(event) = next {
                let _ = app.emit("launch-progress", event);
            }
        },
    )
    .await
    .inspect_err(|err| {
        // The console tab is the only place the installer's own explanation can be read.
        if let selene_core::Error::LoaderInstaller(output) = err {
            launcher.clear_log(&instance.id);
            for line in output.lines() {
                launcher.push_log(&instance.id, line.to_owned(), false);
            }
            log_changed(app, &instance.id, launcher.log_end(&instance.id));
        }
    })
    .map_err(Into::into)
}

/// Waits for the game to finish loading, then presses F11 for it. Gives up if it never says
/// so, leaving it in a window rather than switching in the middle of something.
async fn fullscreen_when_loaded(app: AppHandle, instance_id: String, pid: u32) {
    const POLL: Duration = Duration::from_millis(500);
    const QUIET: Duration = Duration::from_secs(2);
    const SETTLE_LIMIT: Duration = Duration::from_secs(15);
    const LOAD_LIMIT: Duration = Duration::from_mins(10);

    let launcher = app.state::<Launcher>();
    let started = Instant::now();
    let mut loaded_at = None;
    let mut last_end = 0;
    let mut quiet_since = Instant::now();
    loop {
        tokio::time::sleep(POLL).await;
        if !launcher.is_running(&instance_id) || started.elapsed() > LOAD_LIMIT {
            return;
        }
        let end = launcher.log_end(&instance_id);
        if end != last_end {
            last_end = end;
            quiet_since = Instant::now();
        }
        if loaded_at.is_none() && launcher.has_loaded(&instance_id) {
            loaded_at = Some(Instant::now());
        }
        // The menu still builds its textures after the marker; the log goes quiet once done.
        // A window that is not shown yet is tried again on the next round.
        if let Some(at) = loaded_at
            && (quiet_since.elapsed() >= QUIET || at.elapsed() >= SETTLE_LIMIT)
            && game_window::press_fullscreen_key(pid)
        {
            return;
        }
    }
}

/// Streams the game's output until it exits or the player stops it, then reports how it went.
async fn watch_game(
    app: AppHandle,
    instance_id: String,
    token: String,
    mut child: tokio::process::Child,
    mut stopped: oneshot::Receiver<()>,
    legacy_forge: bool,
) {
    let started = Instant::now();
    let launcher = app.state::<Launcher>();
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let wait = async {
        tokio::select! {
            status = child.wait() => (status, false),
            Ok(()) = &mut stopped => {
                if let Some(pid) = child.id() {
                    ask_to_close(pid).await;
                }
                (close_or_kill(&app, &instance_id, &mut child).await, true)
            }
        }
    };
    let loaded = AtomicBool::new(false);
    let mut sent = launcher.log_end(&instance_id);
    let (status, killed) = process_output::capture(
        wait,
        stdout,
        stderr,
        &token,
        |line| {
            let at_menu = !loaded.load(Ordering::Relaxed)
                && game_window::is_loaded_marker(&line, legacy_forge);
            if at_menu {
                loaded.store(true, Ordering::Relaxed);
                log::info!(
                    "{instance_id} loaded in {:.1} s",
                    started.elapsed().as_secs_f32()
                );
            }
            launcher.push_log(&instance_id, line, at_menu);
        },
        || {
            let end = launcher.log_end(&instance_id);
            if sent != end {
                log_changed(&app, &instance_id, end);
                sent = end;
            }
        },
    )
    .await;
    let code = status.ok().and_then(|status| status.code());
    if let Err(err) = launcher
        .instances
        .add_play_time(&instance_id, started.elapsed().as_secs())
        .await
    {
        log::warn!("could not save play time: {err}");
    }

    log::info!(
        "{instance_id} closed with code {code:?} after {} s{}",
        started.elapsed().as_secs(),
        if killed {
            ", stopped from the launcher"
        } else {
            ""
        }
    );
    let mut crash = (!killed && code != Some(0)).then(|| {
        let lines = launcher.log(&instance_id, 0).lines;
        let tail = &lines[lines.len().saturating_sub(CRASH_LOG_LINES)..];
        log::warn!(
            "{instance_id} crashed, the game's last lines:\n{}",
            tail.join("\n")
        );
        crash::analyze(&lines)
    });
    if let Some(crash) = &mut crash
        && instance_has_mods(&launcher, &instance_id).await
    {
        // Looking them up may need the network, which must not hold back the report for long.
        crash.unfit = tokio::time::timeout(
            UNFIT_LOOKUP_TIMEOUT,
            launcher.content().unfit_mods(&instance_id),
        )
        .await
        .unwrap_or_default();
    }
    launcher.stop_running(&instance_id);
    if app.get_webview_window(crate::MAIN_WINDOW).is_none() {
        // The player closed the launcher for the game; it opens again now.
        if let Some(crash) = crash {
            launcher.miss_crash(&instance_id, crash);
        }
        crate::show_main_window(&app);
        return;
    }
    let _ = app.emit(
        "game-exited",
        GameExited {
            instance_id,
            code,
            crash,
        },
    );
}

async fn instance_has_mods(launcher: &Launcher, id: &str) -> bool {
    launcher
        .instances
        .get(id)
        .await
        .is_some_and(|instance| instance.loader.is_some())
}

/// Waits for the game to quit after it was asked to. A game that has begun stopping and then
/// prints nothing for a while is hung, which some mods' threads cause; saving a world logs as
/// it goes. One that ignores the request is killed after a longer wait, or a short one if it
/// never left the menus.
async fn close_or_kill(
    app: &AppHandle,
    instance_id: &str,
    child: &mut tokio::process::Child,
) -> std::io::Result<std::process::ExitStatus> {
    let launcher = app.state::<Launcher>();
    let started = Instant::now();
    let mut last_end = launcher.log_end(instance_id);
    let mut quiet_since = Instant::now();
    loop {
        if let Ok(status) = tokio::time::timeout(CLOSE_POLL_INTERVAL, child.wait()).await {
            return status;
        }
        let end = launcher.log_end(instance_id);
        if end != last_end {
            last_end = end;
            quiet_since = Instant::now();
        }
        let stopping = launcher.log_tail_contains(instance_id, "Stopping!", CLOSE_LOG_LINES);
        let hung = stopping && quiet_since.elapsed() >= HUNG_AFTER_QUIET;
        let timeout = if launcher.in_world(instance_id) {
            CLOSE_TIMEOUT
        } else {
            MENU_CLOSE_TIMEOUT
        };
        if hung || started.elapsed() >= timeout {
            let _ = child.kill().await;
            return child.wait().await;
        }
    }
}

/// Asks the game to quit as if its window were closed, so it saves the world first.
async fn ask_to_close(pid: u32) {
    #[cfg(windows)]
    let mut command = {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let mut command = tokio::process::Command::new("taskkill");
        command.args(["/PID", &pid.to_string()]);
        command.creation_flags(CREATE_NO_WINDOW);
        command
    };
    #[cfg(not(windows))]
    let mut command = {
        let mut command = tokio::process::Command::new("kill");
        command.args(["-TERM", &pid.to_string()]);
        command
    };
    let _ = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .await;
}

fn log_changed(app: &AppHandle, instance_id: &str, end: u64) {
    let _ = app.emit_to(crate::MAIN_WINDOW, "game-log", GameLog { instance_id, end });
}

#[tauri::command]
pub fn game_log(launcher: State<'_, Launcher>, instance_id: String, since: u64) -> LogSnapshot {
    launcher.log(&instance_id, since)
}

#[cfg(test)]
mod tests {
    use super::*;
    use download::Progress;

    #[test]
    fn reports_pending_files_and_the_first_bytes_without_repeating_events() {
        let mut updates = LaunchUpdates::default();
        let mut p = Progress {
            files_total: 3,
            ..Progress::default()
        };
        let event = updates.update("test", Stage::Files, p).unwrap();
        assert_eq!(event.percent, 0);
        let payload = serde_json::to_value(event).unwrap();
        assert_eq!(payload["transfer"]["filesTotal"], 3);
        assert_eq!(payload["transfer"]["bytesTotal"], 0);
        assert!(updates.update("test", Stage::Files, p).is_none());
        p.bytes_done = 23_706;
        assert_eq!(
            updates
                .update("test", Stage::Files, p)
                .unwrap()
                .transfer
                .unwrap()
                .bytes_done,
            23_706
        );
        p.files_done = 1;
        assert_eq!(updates.update("test", Stage::Files, p).unwrap().percent, 33);
        let java = updates
            .update("test", Stage::Java, Progress::default())
            .unwrap();
        assert!(java.transfer.is_none());
    }

    #[test]
    fn reports_a_change_in_the_last_few_files_at_the_same_percentage() {
        let mut updates = LaunchUpdates::default();
        let mut p = Progress {
            files_total: 3000,
            files_done: 2998,
            ..Progress::default()
        };
        let first = updates.update("test", Stage::Files, p).unwrap();
        p.files_done += 1;
        let second = updates.update("test", Stage::Files, p).unwrap();
        assert_eq!(first.percent, second.percent);
        assert_eq!(second.transfer.unwrap().files_done, 2999);
        p.files_done += 1;
        assert!(updates.update("test", Stage::Files, p).is_some());
        assert!(updates.update("test", Stage::Java, p).is_none());
    }
}
