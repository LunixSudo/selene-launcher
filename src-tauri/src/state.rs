use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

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
use tokio::sync::{OnceCell, oneshot};

use crate::account::Accounts;
use crate::config::ConfigFile;
use crate::discord::Discord;
use crate::error::{CommandError, CommandResult};

pub struct Launcher {
    pub servers: crate::local_servers::Servers,
    pub data_dir: PathBuf,
    pub client: Client,
    curseforge: Option<CurseForge>,
    content_cache: ContentCache,
    pub accounts: Accounts,
    pub config: ConfigFile,
    pub discord: Discord,
    pub skins: SkinLibrary,
    pub dirs: GameDirs,
    pub instances: Instances,
    pub total_memory_mb: u64,
    manifest: OnceCell<VersionManifest>,
    /// Instances being prepared or played.
    running: Mutex<HashMap<String, Run>>,
    logs: Mutex<HashMap<String, Log>>,
    startup_launch: Mutex<Option<String>>,
    /// Crashes of games that ended while the window was closed, shown once it opens again.
    missed_crashes: Mutex<HashMap<String, CrashReport>>,
}

#[derive(Default)]
struct Log {
    lines: VecDeque<String>,
    /// Lines pushed this session, dropped and cleared ones included.
    end: u64,
    /// The running game has opened a world or joined a server, so it has something to save.
    in_world: bool,
    /// The game has finished its loading screen.
    loaded: bool,
}

/// The kept lines of a game's log and the number of the line after the last one.
#[derive(Serialize)]
pub struct LogSnapshot {
    pub lines: Vec<String>,
    pub end: u64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    Prepare,
    Import,
    World,
    Launch,
}

struct Run {
    /// Cancels the download, or stops the game once it has started.
    stop: Option<oneshot::Sender<()>>,
    operation: Operation,
    playing: bool,
}

#[derive(Serialize)]
pub struct RunningGame {
    id: String,
    stopping: bool,
}

/// How long a deletion waits for a cancelled download to let go of the files.
const CANCEL_TIMEOUT: Duration = Duration::from_secs(10);

/// Lines kept per instance; older ones are dropped.
const LOG_LINES: usize = 5000;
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
            accounts: Accounts::load(data_dir.join("accounts.json")),
            config: ConfigFile::load(data_dir.join("settings.json")),
            discord: Discord::start(),
            skins: SkinLibrary::new(data_dir.join("skins")),
            dirs: GameDirs::new(data_dir.join("game")),
            instances: Instances::new(data_dir.join("instances")),
            total_memory_mb: total_memory_mb(),
            manifest: OnceCell::new(),
            running: Mutex::new(HashMap::new()),
            logs: Mutex::new(HashMap::new()),
            startup_launch: Mutex::new(startup_launch),
            missed_crashes: Mutex::new(HashMap::new()),
        })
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
                playing: false,
            },
        );
        Some(stopped)
    }

    /// Only game preparation can give way to a start. An import still owns its files.
    pub fn is_preparing_in_background(&self, id: &str) -> bool {
        self.running_map()
            .get(id)
            .is_some_and(|run| run.operation == Operation::Prepare && !run.playing)
    }

    /// Remembers how to stop the game once its process exists.
    pub fn set_stopper(&self, id: &str, stop: oneshot::Sender<()>) {
        let mut running = self.running_map();
        if let Some(run) = running.get_mut(id) {
            run.stop = Some(stop);
            run.playing = true;
        }
        download::set_in_game(running.values().any(|run| run.playing));
    }

    /// Returns whether a new stop request was sent to the game.
    pub fn stop_game(&self, id: &str) -> bool {
        self.running_map()
            .get_mut(id)
            .filter(|run| run.playing)
            .and_then(|run| run.stop.take())
            .is_some_and(|stop| stop.send(()).is_ok())
    }

    /// Cancels a download in progress and waits until it has stopped writing. Fails if the
    /// game itself is running.
    pub async fn cancel_preparing(&self, id: &str) -> CommandResult<()> {
        {
            let mut running = self.running_map();
            match running.get_mut(id) {
                None => return Ok(()),
                Some(run) if run.playing || run.operation == Operation::World => {
                    return Err(CommandError::AlreadyRunning(id.to_owned()));
                }
                Some(run) => {
                    if let Some(stop) = run.stop.take() {
                        let _ = stop.send(());
                    }
                }
            }
        }
        let started = Instant::now();
        while self.is_running(id) && started.elapsed() < CANCEL_TIMEOUT {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        if self.is_running(id) {
            return Err(CommandError::AlreadyRunning(id.to_owned()));
        }
        Ok(())
    }

    pub fn stop_running(&self, id: &str) {
        let mut running = self.running_map();
        running.remove(id);
        download::set_in_game(running.values().any(|run| run.playing));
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

    /// Whether a game is running or about to start.
    pub fn any_running(&self) -> bool {
        self.servers.any_running()
            || self
                .running_map()
                .values()
                .any(|run| run.operation == Operation::Launch || run.playing)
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

    /// Forgets the previous run's output but keeps counting, so line numbers never repeat in
    /// a session.
    pub fn clear_log(&self, id: &str) {
        if let Some(log) = self.log_map().get_mut(id) {
            log.lines.clear();
            log.in_world = false;
            log.loaded = false;
        }
    }

    /// Adds a line and returns its number.
    pub fn push_log(&self, id: &str, line: String, loaded: bool) -> u64 {
        let mut logs = self.log_map();
        let log = logs.entry(id.to_owned()).or_default();
        if log.lines.len() == LOG_LINES {
            log.lines.pop_front();
        }
        log.in_world |= WORLD_MARKERS.iter().any(|marker| line.contains(marker));
        log.loaded |= loaded;
        log.lines.push_back(line);
        log.end += 1;
        log.end - 1
    }

    /// Whether one of the last `count` lines the game printed contains `text`.
    pub fn log_tail_contains(&self, id: &str, text: &str, count: usize) -> bool {
        self.log_map().get(id).is_some_and(|log| {
            log.lines
                .iter()
                .rev()
                .take(count)
                .any(|line| line.contains(text))
        })
    }

    pub fn has_loaded(&self, id: &str) -> bool {
        self.log_map().get(id).is_some_and(|log| log.loaded)
    }

    pub fn in_world(&self, id: &str) -> bool {
        self.log_map().get(id).is_some_and(|log| log.in_world)
    }

    /// How many lines the game has printed so far.
    pub fn log_end(&self, id: &str) -> u64 {
        self.log_map().get(id).map_or(0, |log| log.end)
    }

    pub fn log(&self, id: &str) -> LogSnapshot {
        self.log_map().get(id).map_or(
            LogSnapshot {
                lines: Vec::new(),
                end: 0,
            },
            |log| LogSnapshot {
                lines: log.lines.iter().cloned().collect(),
                end: log.end,
            },
        )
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

    #[test]
    fn a_world_operation_blocks_launch_until_files_are_ready() {
        let data = std::env::temp_dir().join(format!("selene-copy-world-{}", std::process::id()));
        let launcher = Launcher::new(&data, None).unwrap();
        let _copying = launcher.start_running("home", Operation::World).unwrap();
        assert!(!launcher.is_preparing_in_background("home"));
        assert!(launcher.start_running("home", Operation::Launch).is_none());
        assert!(launcher.start_running("home", Operation::World).is_none());
        launcher.stop_running("home");
        assert!(launcher.start_running("home", Operation::Launch).is_some());
    }

    #[test]
    fn a_game_remains_visible_while_it_stops() {
        let data =
            std::env::temp_dir().join(format!("selene-running-games-{}", std::process::id()));
        let launcher = Launcher::new(&data, None).unwrap();
        let _preparing = launcher
            .start_running("preparing", Operation::Prepare)
            .unwrap();
        let _importing = launcher.start_running("pack", Operation::Import).unwrap();
        assert!(launcher.is_preparing_in_background("preparing"));
        assert!(!launcher.is_preparing_in_background("pack"));
        assert!(launcher.start_running("pack", Operation::Launch).is_none());
        let _starting = launcher.start_running("game", Operation::Launch).unwrap();
        assert!(launcher.running_games().is_empty());

        let (stop, mut stopped) = oneshot::channel();
        launcher.set_stopper("game", stop);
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
