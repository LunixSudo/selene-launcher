use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use reqwest::Client;
use selene_core::content::{Content, ContentCache};
use selene_core::crash::CrashReport;
use selene_core::curseforge::CurseForge;
use selene_core::download;
use selene_core::game::GameDirs;
use selene_core::instance::Instances;
use selene_core::manifest::VersionManifest;
use selene_core::skins::SkinLibrary;
use serde::Serialize;
use tokio::sync::{Notify, OnceCell, oneshot};

use crate::account::Accounts;
use crate::config::ConfigFile;
use crate::discord::Discord;
use crate::error::{CommandError, CommandResult};
use crate::process_output::{LogBuffer, LogSnapshot};

pub struct Launcher {
    pub servers: crate::local_servers::Servers,
    pub data_dir: PathBuf,
    pub client: Client,
    curseforge: Option<CurseForge>,
    content_cache: ContentCache,
    pub accounts: Accounts,
    pub config: ConfigFile,
    pub discord: Discord,
    pub skins: Arc<SkinLibrary>,
    pub dirs: GameDirs,
    pub instances: Instances,
    pub total_memory_mb: u64,
    manifest: OnceCell<VersionManifest>,
    /// Instances being prepared or played.
    running: Arc<Mutex<HashMap<String, Run>>>,
    logs: Mutex<HashMap<String, Log>>,
    startup_launch: Mutex<Option<String>>,
    /// Crashes of games that ended while the window was closed, shown once it opens again.
    missed_crashes: Mutex<HashMap<String, CrashReport>>,
}

#[derive(Default)]
struct Log {
    output: LogBuffer<5000>,
    /// The running game has opened a world or joined a server, so it has something to save.
    in_world: bool,
    /// The game has finished its loading screen.
    loaded: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OnClose {
    Exit,
    FinishWrites,
    WaitForProcess,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    Prepare,
    Import,
    Edit,
    Launch,
}

#[must_use]
pub struct InstanceOperation {
    running: Arc<Mutex<HashMap<String, Run>>>,
    id: String,
}

impl Drop for InstanceOperation {
    fn drop(&mut self) {
        finish_run(&self.running, &self.id);
    }
}

fn finish_run(runs: &Mutex<HashMap<String, Run>>, id: &str) {
    let mut running = lock(runs);
    if let Some(run) = running.remove(id) {
        run.finished.notify_waiters();
    }
    download::set_in_game(running.values().any(|run| run.playing));
}

/// A blocking write can outlive the command that started it.
pub(crate) async fn write_files<T: Send + 'static>(
    guard: impl Send + 'static,
    write: impl FnOnce() -> CommandResult<T> + Send + 'static,
) -> CommandResult<T> {
    tokio::task::spawn_blocking(move || {
        let _guard = guard;
        write()
    })
    .await
    .map_err(std::io::Error::other)?
}

struct Run {
    /// Cancels the download, or stops the game once it has started.
    stop: Option<oneshot::Sender<()>>,
    operation: Operation,
    finished: Arc<Notify>,
    playing: bool,
}

#[derive(Serialize)]
pub struct RunningGame {
    id: String,
    stopping: bool,
}

/// How long a deletion waits for a cancelled download to let go of the files.
const CANCEL_TIMEOUT: Duration = Duration::from_secs(10);

/// What the game prints when it opens a world or connects to a server, in every version.
const WORLD_MARKERS: [&str; 2] = ["Starting integrated minecraft server", "Connecting to "];

impl Launcher {
    pub fn new(data_dir: &Path, startup_launch: Option<String>) -> selene_core::Result<Self> {
        let client = selene_core::http::client()?;
        Ok(Self {
            servers: crate::local_servers::Servers::default(),
            data_dir: data_dir.to_path_buf(),
            curseforge: curseforge(&client),
            content_cache: ContentCache::default(),
            client,
            accounts: Accounts::new(data_dir.join("accounts.json")),
            config: ConfigFile::load(data_dir.join("settings.json")),
            discord: Discord::start(),
            skins: Arc::new(SkinLibrary::new(data_dir.join("skins"))),
            dirs: GameDirs::new(data_dir.join("game")),
            instances: Instances::new(data_dir.join("instances")),
            total_memory_mb: total_memory_mb(),
            manifest: OnceCell::new(),
            running: Arc::default(),
            logs: Mutex::new(HashMap::new()),
            startup_launch: Mutex::new(startup_launch),
            missed_crashes: Mutex::new(HashMap::new()),
        })
    }

    pub fn cached_manifest(&self) -> Option<&VersionManifest> {
        self.manifest.get()
    }

    /// The version list is fetched once per session; Mojang updates it a few times a week.
    pub async fn manifest(&self) -> CommandResult<&VersionManifest> {
        let cache = self.dirs.versions().join("manifest.json");
        let manifest = self
            .manifest
            .get_or_try_init(|| VersionManifest::fetch_cached(&self.client, &cache))
            .await?;
        Ok(manifest)
    }

    /// The game folder of an existing instance. Ids come from the UI, so they are checked here.
    pub fn game_dir(&self, id: &str) -> CommandResult<PathBuf> {
        Ok(self.instances.checked_game_dir(id)?)
    }

    pub fn content(&self) -> Content<'_> {
        Content {
            client: &self.client,
            curseforge: self.curseforge.as_ref(),
            instances: &self.instances,
            dirs: &self.dirs,
            cache: &self.content_cache,
        }
    }

    /// Marks an instance as being prepared. Returns `None` if it already was busy, otherwise
    /// a receiver that fires when the download is cancelled.
    pub fn start_running(&self, id: &str, operation: Operation) -> Option<oneshot::Receiver<()>> {
        let mut running = self.running_map();
        if running.contains_key(id) {
            return None;
        }
        let (stop, stopped) = oneshot::channel();
        running.insert(
            id.to_owned(),
            Run {
                stop: Some(stop),
                operation,
                finished: Arc::default(),
                playing: false,
            },
        );
        Some(stopped)
    }

    async fn begin_operation(
        &self,
        id: &str,
        operation: Operation,
    ) -> CommandResult<(InstanceOperation, oneshot::Receiver<()>)> {
        self.cancel_background(id).await?;
        let cancelled = self
            .start_running(id, operation)
            .ok_or_else(|| CommandError::AlreadyRunning(id.to_owned()))?;
        let guard = InstanceOperation {
            running: Arc::clone(&self.running),
            id: id.to_owned(),
        };
        Ok((guard, cancelled))
    }

    pub async fn begin_edit(&self, id: &str) -> CommandResult<InstanceOperation> {
        let (guard, _) = self.begin_operation(id, Operation::Edit).await?;
        Ok(guard)
    }

    pub async fn while_importing<T>(
        &self,
        id: &str,
        install: impl AsyncFnOnce() -> selene_core::Result<T>,
    ) -> CommandResult<T> {
        let (_guard, cancelled) = self.begin_operation(id, Operation::Import).await?;
        tokio::select! {
            biased;
            _ = cancelled => Err(CommandError::Cancelled),
            result = install() => result.map_err(CommandError::from),
        }
    }

    pub async fn cancel_background(&self, id: &str) -> CommandResult<()> {
        self.cancel_download(id, |operation| operation == Operation::Prepare)
            .await
    }

    /// Hand off cancellation to the process stopper just before spawning Java.
    pub fn begin_playing(&self, id: &str) -> CommandResult<oneshot::Receiver<()>> {
        let mut running = self.running_map();
        let run = running
            .get_mut(id)
            .filter(|run| run.operation == Operation::Launch && !run.playing)
            .ok_or_else(|| CommandError::AlreadyRunning(id.to_owned()))?;
        if run.stop.is_none() {
            return Err(CommandError::Cancelled);
        }
        let (stop, stopped) = oneshot::channel();
        run.stop = Some(stop);
        run.playing = true;
        download::set_in_game(true);
        Ok(stopped)
    }

    /// Returns whether a new stop request was sent to the game.
    pub fn stop_game(&self, id: &str) -> bool {
        self.running_map()
            .get_mut(id)
            .filter(|run| run.playing)
            .and_then(|run| run.stop.take())
            .is_some_and(|stop| stop.send(()).is_ok())
    }

    pub async fn cancel_preparing(&self, id: &str) -> CommandResult<()> {
        self.cancel_download(id, |operation| operation != Operation::Edit)
            .await
    }

    async fn cancel_download(
        &self,
        id: &str,
        can_cancel: impl FnOnce(Operation) -> bool,
    ) -> CommandResult<()> {
        let finished = {
            let mut running = self.running_map();
            let Some(run) = running.get_mut(id) else {
                return Ok(());
            };
            if run.playing || !can_cancel(run.operation) {
                return Err(CommandError::AlreadyRunning(id.to_owned()));
            }
            if let Some(stop) = run.stop.take() {
                let _ = stop.send(());
            }
            Arc::clone(&run.finished).notified_owned()
        };
        tokio::time::timeout(CANCEL_TIMEOUT, finished)
            .await
            .map_err(|_| CommandError::AlreadyRunning(id.to_owned()))
    }

    pub fn stop_running(&self, id: &str) {
        finish_run(&self.running, id);
    }

    pub fn is_running(&self, id: &str) -> bool {
        self.running_map().contains_key(id)
    }

    /// Instances whose game process is up, not just being prepared.
    pub fn running_games(&self) -> Vec<RunningGame> {
        self.running_map()
            .iter()
            .filter(|(_, run)| run.playing)
            .map(|(id, run)| RunningGame {
                id: id.clone(),
                stopping: run.stop.is_none(),
            })
            .collect()
    }

    pub(crate) fn on_close(&self) -> OnClose {
        let running = self.running_map();
        if self.servers.any_running()
            || running
                .values()
                .any(|r| r.operation == Operation::Launch || r.playing)
        {
            OnClose::WaitForProcess
        } else if self.skins.busy()
            || self.servers.busy()
            || running
                .values()
                .any(|r| matches!(r.operation, Operation::Import | Operation::Edit))
        {
            OnClose::FinishWrites
        } else {
            OnClose::Exit
        }
    }

    /// A launcher update closes the app, including work that normally yields to a launch.
    pub fn check_idle(&self) -> CommandResult<()> {
        if !self.running_map().is_empty()
            || self.servers.any_running()
            || self.servers.busy()
            || self.skins.busy()
        {
            return Err(CommandError::GameRunning);
        }
        Ok(())
    }

    pub fn miss_crash(&self, id: &str, crash: CrashReport) {
        lock(&self.missed_crashes).insert(id.to_owned(), crash);
    }

    pub fn take_missed_crashes(&self) -> HashMap<String, CrashReport> {
        std::mem::take(&mut *lock(&self.missed_crashes))
    }

    pub fn take_startup_launch(&self) -> Option<String> {
        lock(&self.startup_launch).take()
    }

    pub fn forget_instance(&self, id: &str) {
        self.log_map().remove(id);
        lock(&self.missed_crashes).remove(id);
    }

    /// Advance the cursor even when the next run produces no output.
    pub fn clear_log(&self, id: &str) {
        let mut logs = self.log_map();
        let log = logs.entry(id.to_owned()).or_default();
        log.output.clear();
        log.loaded = false;
        log.in_world = false;
    }

    pub fn push_log(&self, id: &str, line: String, loaded: bool) {
        let mut logs = self.log_map();
        let log = if let Some(log) = logs.get_mut(id) {
            log
        } else {
            logs.entry(id.to_owned()).or_default()
        };
        log.in_world |= WORLD_MARKERS.iter().any(|marker| line.contains(marker));
        log.loaded |= loaded;
        log.output.push(line);
    }

    /// Whether one of the last `count` lines the game printed contains `text`.
    pub fn log_tail_contains(&self, id: &str, text: &str, count: usize) -> bool {
        self.log_map()
            .get(id)
            .is_some_and(|log| log.output.tail_contains(text, count))
    }

    pub fn has_loaded(&self, id: &str) -> bool {
        self.log_map().get(id).is_some_and(|log| log.loaded)
    }

    pub fn in_world(&self, id: &str) -> bool {
        self.log_map().get(id).is_some_and(|log| log.in_world)
    }

    /// How many lines the game has printed so far.
    pub fn log_end(&self, id: &str) -> u64 {
        self.log_map().get(id).map_or(0, |log| log.output.end())
    }

    pub fn log(&self, id: &str, since: u64) -> LogSnapshot {
        self.log_map()
            .get(id)
            .map(|log| log.output.snapshot(since))
            .unwrap_or_default()
    }

    fn log_map(&self) -> MutexGuard<'_, HashMap<String, Log>> {
        lock(&self.logs)
    }

    fn running_map(&self) -> MutexGuard<'_, HashMap<String, Run>> {
        lock(&self.running)
    }
}

pub(crate) fn total_memory_mb() -> u64 {
    let mut system = match sysinfo::System::new() {
        Ok(system) => system,
        Err(error) => {
            log::warn!("Could not read system memory: {error}");
            return 0;
        }
    };
    system.refresh_memory();
    system.total_memory() / 1024 / 1024
}

/// Local Windows previews can use a developer credential without embedding it in the binary.
#[cfg(all(windows, any(debug_assertions, feature = "local-preview"), not(test)))]
fn development_key() -> Option<String> {
    let result = keyring::Entry::new("io.github.lunixsudo.selene.dev", "curseforge")
        .and_then(|entry| entry.get_password());
    match result {
        Ok(key) => Some(key),
        Err(keyring::Error::NoEntry) => None,
        Err(_) => {
            log::warn!("could not read the development CurseForge credential");
            None
        }
    }
}

fn curseforge(client: &Client) -> Option<CurseForge> {
    #[cfg(all(windows, feature = "local-preview"))]
    let key: Option<String> = None;
    #[cfg(not(all(windows, feature = "local-preview")))]
    let key = option_env!("CURSEFORGE_API_KEY")
        .filter(|value| !value.is_empty())
        .map(str::to_owned);
    #[cfg(all(windows, any(debug_assertions, feature = "local-preview"), not(test)))]
    let key = key.or_else(development_key);

    // Debug builds also work behind a proxy that adds the key itself.
    if key.is_none() && !cfg!(debug_assertions) {
        return None;
    }
    CurseForge::new(client.clone(), key.as_deref())
        .inspect_err(|_| log::warn!("invalid CurseForge API key format"))
        .ok()
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn closing_the_last_window_waits_for_writes_and_ignores_speculative_downloads() {
        let root = tempfile::tempdir().unwrap();
        let launcher = Launcher::new(root.path(), None).unwrap();
        assert_eq!(launcher.on_close(), OnClose::Exit);
        let _background = launcher
            .start_running("preload", Operation::Prepare)
            .unwrap();
        assert_eq!(launcher.on_close(), OnClose::Exit);
        let editor = launcher.servers.edit("server").unwrap();
        assert_eq!(launcher.on_close(), OnClose::FinishWrites);
        let _game = launcher.start_running("game", Operation::Launch).unwrap();
        assert_eq!(launcher.on_close(), OnClose::WaitForProcess);
        launcher.stop_running("game");
        assert_eq!(launcher.on_close(), OnClose::FinishWrites);
        let change = launcher.begin_edit("world").await.unwrap();
        drop(editor);
        assert_eq!(launcher.on_close(), OnClose::FinishWrites);
        let _import = launcher.start_running("import", Operation::Import).unwrap();
        drop(change);
        assert_eq!(launcher.on_close(), OnClose::FinishWrites);
        launcher.stop_running("import");
        assert_eq!(launcher.on_close(), OnClose::Exit);
    }

    #[test]
    fn installing_an_update_waits_for_imports_and_server_writes() {
        let data = tempfile::tempdir().unwrap();
        let launcher = Launcher::new(data.path(), None).unwrap();
        launcher.check_idle().unwrap();
        let _import = launcher.start_running("mods", Operation::Import).unwrap();
        assert!(matches!(
            launcher.check_idle(),
            Err(CommandError::GameRunning)
        ));
        launcher.stop_running("mods");
        let editing = launcher.servers.edit("test").unwrap();
        assert!(matches!(
            launcher.check_idle(),
            Err(CommandError::GameRunning)
        ));
        drop(editing);
        launcher.check_idle().unwrap();
    }

    #[tokio::test]
    async fn cancelling_the_caller_keeps_both_writes_exclusive_until_the_worker_finishes() {
        let data = tempfile::tempdir().unwrap();
        let launcher = Launcher::new(data.path(), None).unwrap();
        let server = launcher.servers.workspace_operation("server-A").await;
        let instance = launcher.begin_edit("home").await.unwrap();
        let (started, ready) = oneshot::channel();
        let (finish, closing) = oneshot::channel();
        let worker = tokio::spawn(write_files((server, instance), move || {
            started.send(()).unwrap();
            closing.blocking_recv().unwrap();
            Ok(())
        }));
        ready.await.unwrap();
        worker.abort();
        assert!(worker.await.unwrap_err().is_cancelled());
        assert!(launcher.servers.edit("server-a").is_err());
        assert!(launcher.begin_edit("home").await.is_err());
        assert!(launcher.servers.edit("server-b").is_ok());
        assert!(launcher.begin_edit("other").await.is_ok());
        assert!(launcher.check_idle().is_err());
        finish.send(()).unwrap();
        tokio::time::timeout(Duration::from_secs(3), async {
            while launcher.check_idle().is_err() {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        assert!(launcher.servers.edit("server-A").is_ok());
        assert!(launcher.begin_edit("home").await.is_ok());
    }

    #[tokio::test]
    async fn editing_an_instance_keeps_its_files_exclusive_until_the_guard_drops() {
        let data = tempfile::tempdir().unwrap();
        let launcher = Launcher::new(data.path(), None).unwrap();
        let copying = launcher.begin_edit("home").await.unwrap();
        assert!(launcher.cancel_background("home").await.is_err());
        assert!(launcher.start_running("home", Operation::Launch).is_none());
        assert!(launcher.begin_edit("home").await.is_err());
        assert!(launcher.cancel_preparing("home").await.is_err());
        assert!(launcher.check_idle().is_err());
        let other = launcher.begin_edit("other").await.unwrap();
        drop(other);
        drop(copying);
        launcher.check_idle().unwrap();
        assert!(launcher.start_running("home", Operation::Launch).is_some());
    }

    #[tokio::test]
    async fn stopping_a_background_download_never_cancels_the_next_operation() {
        let data = tempfile::tempdir().unwrap();
        let launcher = Launcher::new(data.path(), None).unwrap();
        let preparing = launcher.start_running("home", Operation::Prepare).unwrap();
        let handoff = async {
            preparing.await.unwrap();
            launcher.stop_running("home");
            let mut launching = launcher.start_running("home", Operation::Launch).unwrap();
            assert!(launcher.cancel_background("home").await.is_err());
            assert!(launcher.begin_edit("home").await.is_err());
            assert_eq!(
                launching.try_recv(),
                Err(oneshot::error::TryRecvError::Empty)
            );
        };
        let (first, second, ()) = tokio::join!(
            launcher.cancel_background("home"),
            launcher.cancel_background("home"),
            handoff
        );
        first.unwrap();
        second.unwrap();
    }

    #[tokio::test]
    async fn dropping_an_import_releases_the_instance() {
        let data = tempfile::tempdir().unwrap();
        let launcher = Launcher::new(data.path(), None).unwrap();
        {
            let pending = std::future::pending::<selene_core::Result<()>>;
            let mut import = std::pin::pin!(launcher.while_importing("home", pending));
            tokio::select! {
                biased;
                _ = &mut import => panic!("unexpected completion"),
                () = std::future::ready(()) => {}
            }
            assert!(launcher.begin_edit("home").await.is_err());
        }
        launcher.check_idle().unwrap();
    }

    #[tokio::test]
    async fn rejected_imports_do_not_publish_progress_or_stop_the_first_import() {
        let data = tempfile::tempdir().unwrap();
        let launcher = Launcher::new(data.path(), None).unwrap();
        let install = launcher.while_importing("home", async || {
            let second = launcher
                .while_importing::<()>("home", async || panic!("started a second import"))
                .await;
            assert!(matches!(second, Err(CommandError::AlreadyRunning(_))));
            std::future::pending::<selene_core::Result<()>>().await
        });
        let (result, cancelled) = tokio::join!(biased; install, launcher.cancel_preparing("home"));
        assert!(matches!(result, Err(CommandError::Cancelled)));
        cancelled.unwrap();
        launcher.check_idle().unwrap();
    }

    #[test]
    fn log_updates_start_at_the_requested_cursor_and_reset_between_runs() {
        let data = tempfile::tempdir().unwrap();
        let launcher = Launcher::new(data.path(), None).unwrap();
        launcher.push_log("demo", "info".into(), false);
        launcher.push_log("demo", "error".into(), true);
        assert_eq!(launcher.log("demo", 1).lines, ["error"]);
        let previous = launcher.log_end("demo");
        launcher.clear_log("demo");
        assert!(!launcher.has_loaded("demo"));
        let cleared = launcher.log("demo", previous);
        assert_eq!(cleared.first, previous + 1);
        assert_eq!(cleared.first, cleared.end);
        launcher.push_log("demo", "new game".into(), false);
        assert_eq!(launcher.log("demo", previous).lines, ["new game"]);
        launcher.forget_instance("demo");
        assert_eq!(launcher.log_end("demo"), 0);
    }

    #[test]
    fn a_log_has_a_memory_limit_even_when_it_has_few_lines() {
        let data = tempfile::tempdir().unwrap();
        let launcher = Launcher::new(data.path(), None).unwrap();
        for _ in 0..250 {
            launcher.push_log("test", "a".repeat(16_384), false);
        }
        let snapshot = launcher.log("test", 0);
        assert_eq!(snapshot.end, 250);
        assert!(snapshot.lines.iter().map(String::len).sum::<usize>() <= 2 * 1024 * 1024);
    }

    #[tokio::test]
    async fn cancellation_wins_before_the_process_is_registered() {
        let data = tempfile::tempdir().unwrap();
        let launcher = Launcher::new(data.path(), None).unwrap();
        let starting = launcher.start_running("game", Operation::Launch).unwrap();
        let cancellation = launcher.cancel_preparing("game");
        tokio::pin!(cancellation);
        tokio::select! {
            biased;
            result = &mut cancellation => panic!("premature cancellation: {result:?}"),
            () = std::future::ready(()) => {}
        }
        starting.await.unwrap();
        assert!(matches!(
            launcher.begin_playing("game"),
            Err(CommandError::Cancelled)
        ));
        assert!(launcher.running_games().is_empty());
        launcher.stop_running("game");
        cancellation.await.unwrap();
    }

    #[test]
    fn a_game_remains_visible_while_it_stops() {
        let data = tempfile::tempdir().unwrap();
        let launcher = Launcher::new(data.path(), None).unwrap();
        let _importing = launcher.start_running("pack", Operation::Import).unwrap();
        assert!(launcher.start_running("pack", Operation::Launch).is_none());
        let _starting = launcher.start_running("game", Operation::Launch).unwrap();
        assert!(launcher.running_games().is_empty());

        let mut stopped = launcher.begin_playing("game").unwrap();
        let running = launcher.running_games();
        assert_eq!(running.len(), 1);
        assert_eq!(running[0].id, "game");
        assert!(!running[0].stopping);

        assert!(launcher.stop_game("game"));
        assert_eq!(stopped.try_recv(), Ok(()));
        let running = launcher.running_games();
        assert_eq!(running.len(), 1);
        assert_eq!(running[0].id, "game");
        assert!(running[0].stopping);
        assert!(launcher.start_running("game", Operation::Launch).is_none());
        assert!(!launcher.stop_game("game"));

        launcher.stop_running("game");
        assert!(launcher.running_games().is_empty());
    }
}
