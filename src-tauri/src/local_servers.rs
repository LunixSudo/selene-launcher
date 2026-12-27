use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, LazyLock, Mutex, PoisonError, Weak};
use std::time::{Duration, Instant};

use regex::Regex;
use selene_core::content::{self, CatalogPage, Source};
use selene_core::server::{self, Addon, Engine, Options, Server};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_opener::OpenerExt;
use tokio::io::AsyncWriteExt;
use tokio::process::ChildStdin;
use tokio::sync::{Mutex as AsyncMutex, OwnedMutexGuard};

use crate::error::{CommandError, CommandResult};
use crate::process_output::{self, LogBuffer, LogSnapshot};
use crate::state::Launcher;

mod command_help;
#[cfg(test)]
mod help_tests;

use command_help::{ConsoleHelp, Forms};

type Input = Arc<AsyncMutex<ChildStdin>>;
const LOG_LINES: usize = 500;

#[derive(Default)]
pub struct Servers {
    pub(crate) addon_previews: server::AddonPreviews,
    operations: Mutex<HashMap<String, Weak<AsyncMutex<()>>>>,
    installation: AsyncMutex<()>,
    sessions: Mutex<HashMap<String, Session>>,
    editor_requests: Mutex<HashMap<String, Vec<String>>>,
}

#[derive(Default)]
struct Session {
    input: Option<Input>,
    phase: Phase,
    output: LogBuffer<LOG_LINES>,
    players: BTreeSet<String>,
    players_changed: u64,
    help: ConsoleHelp,
    help_changed: u64,
    completions: Option<(u32, server::completions::Client)>,
}

#[derive(Clone, Copy, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Phase {
    #[default]
    Stopped,
    Starting,
    Running,
    Stopping,
    Failed,
}

#[derive(Serialize)]
pub struct Snapshot {
    phase: Phase,
    #[serde(skip_serializing_if = "Option::is_none")]
    players: Option<Vec<String>>,
    #[serde(rename = "commandHelp", skip_serializing_if = "Option::is_none")]
    command_help: Option<Forms>,
    #[serde(rename = "completionSession", skip_serializing_if = "Option::is_none")]
    completion_session: Option<u32>,
    #[serde(flatten)]
    output: LogSnapshot,
}

fn problem(code: &'static str) -> CommandError {
    selene_core::Error::Server(code).into()
}

impl Servers {
    fn sessions(&self) -> std::sync::MutexGuard<'_, HashMap<String, Session>> {
        self.sessions.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn any_running(&self) -> bool {
        self.sessions().values().any(|s| s.input.is_some())
    }

    pub(crate) fn idle(&self, id: &str) -> CommandResult<()> {
        if self.sessions().get(id).is_some_and(|s| s.input.is_some()) {
            return Err(problem("stopFirst"));
        }
        Ok(())
    }

    fn operation(&self, id: &str) -> Arc<AsyncMutex<()>> {
        let mut active = self
            .operations
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        active.retain(|_, slot| slot.strong_count() > 0);
        let id = id.to_ascii_lowercase();
        if let Some(lock) = active.get(&id).and_then(Weak::upgrade) {
            return lock;
        }
        let lock = Arc::default();
        active.insert(id, Arc::downgrade(&lock));
        lock
    }

    pub(crate) fn busy(&self) -> bool {
        self.installation.try_lock().is_err()
            || self
                .operations
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .values()
                .any(|slot| slot.strong_count() > 0)
    }

    pub(crate) fn edit(&self, id: &str) -> CommandResult<OwnedMutexGuard<()>> {
        self.operation(id)
            .try_lock_owned()
            .map_err(|_| problem("busy"))
    }

    pub(crate) async fn workspace_operation(&self, id: &str) -> OwnedMutexGuard<()> {
        self.operation(id).lock_owned().await
    }

    fn install(&self) -> CommandResult<tokio::sync::MutexGuard<'_, ()>> {
        self.installation.try_lock().map_err(|_| problem("busy"))
    }
}

impl Session {
    fn reset_console(&mut self) {
        self.output.clear();
        self.players.clear();
        self.players_changed = self.output.end();
        self.help = ConsoleHelp::default();
        self.help_changed = self.output.end();
        self.completions = None;
    }

    fn track_player(&mut self, line: &str) -> bool {
        static EVENT: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(concat!(
                r"^(?:\[[0-9:.]+\] )?",
                r"(?:\[Server thread/INFO\](?: \[minecraft/MinecraftServer\])?|\[[0-9:.]+ INFO\]): ",
                r"([a-zA-Z0-9_]{1,16})(?: \(formerly known as [a-zA-Z0-9_]{1,16}\))? ",
                r"(joined|left) the game$",
            ))
            .expect("valid server player event")
        });
        if !line.ends_with(" the game") {
            return false;
        }
        let Some(event) = EVENT.captures(line) else {
            return false;
        };
        let (_, [name, action]) = event.extract();
        if action == "left" {
            self.players.remove(name)
        } else {
            self.players.len() < 4096 && self.players.insert(name.to_owned())
        }
    }

    fn append(&mut self, line: String) -> bool {
        let before = self.phase;
        if self.phase == Phase::Starting && line.contains("Done (") {
            self.phase = Phase::Running;
        }
        let changed = self.track_player(&line);
        let learned = self.help.observe(&line);
        self.output.push(line);
        if learned {
            self.help_changed = self.output.end();
        }
        if changed {
            self.players_changed = self.output.end();
        }
        self.phase != before
    }

    fn accepts(&self, input: &Input) -> bool {
        matches!(self.phase, Phase::Starting | Phase::Running)
            && self
                .input
                .as_ref()
                .is_some_and(|pipe| Arc::ptr_eq(input, pipe))
    }

    fn completion_session(&self) -> Option<u32> {
        self.completions
            .as_ref()
            .filter(|_| self.phase == Phase::Running)
            .map(|(id, _)| *id)
    }

    fn snapshot(&self, after: u64) -> Snapshot {
        Snapshot {
            phase: self.phase,
            players: (after < self.players_changed).then(|| self.players.iter().cloned().collect()),
            completion_session: self.completion_session(),
            command_help: (after < self.help_changed).then(|| self.help.snapshot()),
            output: self.output.snapshot(after),
        }
    }
}

pub(crate) fn root(launcher: &Launcher) -> PathBuf {
    launcher.data_dir.join("servers")
}
fn cache(launcher: &Launcher) -> PathBuf {
    launcher.data_dir.join("server-cache")
}

#[tauri::command]
pub async fn local_servers(launcher: State<'_, Launcher>) -> CommandResult<Vec<Server>> {
    Ok(server::list(&root(&launcher)).await?)
}

#[tauri::command]
pub async fn delete_local_server(
    app: AppHandle,
    launcher: State<'_, Launcher>,
    id: String,
) -> CommandResult<()> {
    let guard = launcher.servers.edit(&id)?;
    launcher.servers.idle(&id)?;
    let root = root(&launcher);
    server::get(&root, &id).await?;
    if app.get_webview_window(&format!("editor-{id}")).is_some() {
        return Err(problem("editorOpen"));
    }
    let dir = server::folder(&root, &id)?;
    crate::state::write_files(guard, move || {
        crate::commands::saves::recycle(&dir)?;
        Ok(())
    })
    .await?;
    launcher.servers.sessions().remove(&id);
    Ok(())
}

#[tauri::command]
pub async fn open_server_editor(
    app: AppHandle,
    launcher: State<'_, Launcher>,
    id: String,
    path: String,
) -> CommandResult<()> {
    let _guard = launcher.servers.workspace_operation(&id).await;
    let server = server::get(&root(&launcher), &id).await?;
    if !path.is_empty() {
        server::workspace::text_path(&path)?;
    }
    let label = format!("editor-{id}");
    let window = if let Some(window) = app.get_webview_window(&label) {
        if !path.is_empty() {
            let mut requests = launcher
                .servers
                .editor_requests
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            let files = requests.entry(label.clone()).or_default();
            files.retain(|file| file != &path);
            files.push(path.clone());
        }
        app.emit_to(label.as_str(), "server-editor-open", &path)
            .map_err(std::io::Error::other)?;
        window
    } else {
        launcher
            .servers
            .editor_requests
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&label);
        let query = tauri::Url::parse_with_params(
            "https://localhost/server-editor",
            [("server", &id), ("file", &path)],
        )
        .map_err(std::io::Error::other)?;
        let route = format!("server-editor?{}", query.query().unwrap_or_default());
        tauri::WebviewWindowBuilder::new(&app, label, tauri::WebviewUrl::App(route.into()))
            .title(format!("{} — Selene", server.name))
            .inner_size(1040.0, 700.0)
            .min_inner_size(640.0, 420.0)
            .build()
            .map_err(std::io::Error::other)?
    };
    window.unminimize().map_err(std::io::Error::other)?;
    window.set_focus().map_err(std::io::Error::other)?;
    Ok(())
}

#[tauri::command]
#[allow(clippy::needless_pass_by_value, reason = "Injected by Tauri")]
pub fn server_editor_is_focused(window: tauri::Window) -> CommandResult<bool> {
    crate::backdrop::has_foreground_focus(&window)
        .map_err(|error| std::io::Error::other(error).into())
}

#[tauri::command]
#[allow(clippy::needless_pass_by_value, reason = "Injected by Tauri")]
pub fn take_server_editor_files(
    window: tauri::WebviewWindow,
    launcher: State<'_, Launcher>,
) -> Vec<String> {
    launcher
        .servers
        .editor_requests
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .remove(window.label())
        .unwrap_or_default()
}

#[tauri::command]
pub async fn local_server_versions(
    launcher: State<'_, Launcher>,
    engine: Engine,
) -> CommandResult<Vec<String>> {
    Ok(server::versions(&launcher.client, launcher.manifest().await?, engine).await?)
}

#[tauri::command]
#[allow(
    clippy::needless_pass_by_value,
    reason = "Tauri injects the launcher state by value"
)]
pub fn server_memory_limit(launcher: State<'_, Launcher>) -> u64 {
    launcher.total_memory_mb
}

fn check_memory(total: u64, requested: u32) -> CommandResult<()> {
    if total > 0 && u64::from(requested) > total {
        return Err(problem("notEnoughMemory"));
    }
    Ok(())
}

#[tauri::command]
pub async fn configure_local_server(
    launcher: State<'_, Launcher>,
    id: String,
    name: String,
    port: u16,
    memory_mb: u32,
) -> CommandResult<Server> {
    let _guard = launcher.servers.edit(&id)?;
    launcher.servers.idle(&id)?;
    check_memory(launcher.total_memory_mb, memory_mb)?;
    Ok(server::configure(&root(&launcher), &id, &name, port, memory_mb).await?)
}

#[tauri::command]
pub async fn server_change_choices(
    launcher: State<'_, Launcher>,
    id: String,
    engine: Engine,
) -> CommandResult<server::Choices> {
    let server = server::get(&root(&launcher), &id).await?;
    Ok(server::choices(
        &launcher.client,
        launcher.manifest().await?,
        &server,
        engine,
    )
    .await?)
}

fn install_reporter(app: &AppHandle) -> impl Fn(server::InstallProgress) + Sync {
    let last = Mutex::new(None::<(server::InstallProgress, Instant)>);
    move |progress| {
        let mut last = last.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((previous, time)) = *last
            && progress.stage == previous.stage
            && (previous == progress
                || (time.elapsed() < Duration::from_millis(100)
                    && progress.percent != Some(100)
                    && (previous.bytes_done > 0 || progress.bytes_done == 0)))
        {
            return;
        }
        *last = Some((progress, Instant::now()));
        drop(last);
        let _ = app.emit("local-server-install-stage", progress);
    }
}

#[tauri::command]
pub async fn change_local_server(
    app: AppHandle,
    launcher: State<'_, Launcher>,
    target: server::Change,
) -> CommandResult<Server> {
    let _install = launcher.servers.install()?;
    let _guard = launcher.servers.edit(&target.id)?;
    launcher.servers.idle(&target.id)?;
    let changed = server::change(
        &launcher.client,
        &root(&launcher),
        &cache(&launcher),
        launcher.manifest().await?,
        target,
        install_reporter(&app),
    )
    .await?;
    launcher.servers.sessions().remove(&changed.id);
    Ok(changed)
}

#[tauri::command]
pub fn paper_completion_builds(manual: bool) -> Vec<(Engine, &'static str, &'static str)> {
    server::completions::bundled_builds(manual)
}

#[tauri::command]
pub async fn install_paper_completions(
    launcher: State<'_, Launcher>,
    id: String,
    expected: (Engine, String, String),
    action: server::completions::Setup,
) -> CommandResult<()> {
    let _guard = launcher.servers.edit(&id)?;
    launcher.servers.idle(&id)?;
    let root = root(&launcher);
    Ok(server::completions::install_requested(
        &server::folder(&root, &id)?,
        &server::get(&root, &id).await?,
        expected,
        action,
    )
    .await?)
}

#[tauri::command]
pub async fn create_local_server(
    app: AppHandle,
    launcher: State<'_, Launcher>,
    options: Options,
) -> CommandResult<Server> {
    let _install = launcher.servers.install()?;
    if !options.accept_eula {
        return Err(problem("eulaRequired"));
    }
    if let Some(archive) = &options.archive {
        crate::server_workspace::checked_zip(&app, &archive.path)?;
    }
    check_memory(launcher.total_memory_mb, options.memory_mb)?;
    let entry = launcher
        .manifest()
        .await?
        .get(&options.version)
        .ok_or_else(|| problem("unknownVersion"))?;
    let installed = server::create(
        &launcher.client,
        &root(&launcher),
        &cache(&launcher),
        entry,
        options,
        install_reporter(&app),
    )
    .await?;
    let _ = app.emit("local-server-created", &installed);
    Ok(installed)
}

#[tauri::command]
pub async fn open_local_server(
    app: AppHandle,
    launcher: State<'_, Launcher>,
    id: String,
) -> CommandResult<()> {
    let root = root(&launcher);
    server::get(&root, &id).await?;
    app.opener()
        .open_path(server::folder(&root, &id)?.to_string_lossy(), None::<&str>)
        .map_err(|e| CommandError::Io(std::io::Error::other(e)))
}

#[tauri::command]
#[allow(
    clippy::needless_pass_by_value,
    reason = "Tauri injects the launcher state by value"
)]
pub fn local_server_console(launcher: State<'_, Launcher>, id: &str, after: u64) -> Snapshot {
    launcher
        .servers
        .sessions()
        .get(id)
        .map_or_else(|| Session::default().snapshot(0), |s| s.snapshot(after))
}

#[tauri::command]
pub async fn local_server_suggestions(
    launcher: State<'_, Launcher>,
    id: String,
    session: u32,
    prefix: String,
) -> CommandResult<Vec<String>> {
    let servers = &launcher.servers;
    let client = servers
        .sessions()
        .get(&id)
        .filter(|s| s.completion_session() == Some(session))
        .and_then(|s| s.completions.as_ref())
        .map(|(_, client)| client.clone())
        .ok_or_else(|| problem("consoleClosed"))?;
    let labels = client
        .suggest(prefix)
        .await
        .ok_or_else(|| problem("consoleClosed"))?;
    if servers
        .sessions()
        .get(&id)
        .and_then(Session::completion_session)
        != Some(session)
    {
        return Err(problem("consoleClosed"));
    }
    Ok(labels)
}

fn emit_output(app: &AppHandle, id: &str, phase: Phase, end: u64, completion: Option<u32>) {
    let _ = app.emit_to(
        crate::MAIN_WINDOW,
        "server-output",
        serde_json::json!({ "id": id, "phase": phase, "end": end, "completionSession": completion }),
    );
}

fn emit_phase(app: &AppHandle, id: &str, phase: Phase) {
    let _ = app.emit(
        "server-phase-changed",
        serde_json::json!({ "id": id, "phase": phase }),
    );
}

#[tauri::command]
pub async fn start_local_server(
    app: AppHandle,
    launcher: State<'_, Launcher>,
    id: String,
) -> CommandResult<()> {
    let _guard = launcher.servers.edit(&id)?;
    launcher.servers.idle(&id)?;
    let root = root(&launcher);
    let server = server::get(&root, &id).await?;
    let dir = server::folder(&root, &id)?;
    check_memory(launcher.total_memory_mb, server.memory_mb)?;
    let server::ServerProcess {
        mut child,
        completions,
    } = server::start(&dir, &cache(&launcher).join("runtimes"), &server).await?;
    let stdin = child.stdin.take().ok_or_else(|| problem("consoleClosed"))?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| problem("consoleClosed"))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| problem("consoleClosed"))?;
    let end = {
        let mut sessions = launcher.servers.sessions();
        let session = sessions.entry(id.clone()).or_default();
        session.reset_console();
        session.input = Some(Arc::new(AsyncMutex::new(stdin)));
        session.phase = Phase::Starting;
        session.output.end()
    };
    emit_phase(&app, &id, Phase::Starting);
    emit_output(&app, &id, Phase::Starting, end, None);
    tauri::async_runtime::spawn(async move {
        let launcher = app.state::<Launcher>();
        let servers = &launcher.servers;
        let publish = || {
            let state = servers
                .sessions()
                .get(&id)
                .map(|s| (s.phase, s.output.end(), s.completion_session()));
            if let Some((phase, end, completion)) = state {
                emit_output(&app, &id, phase, end, completion);
            }
        };
        let ready = tokio::sync::Notify::new();
        let capture = process_output::capture(
            child.wait(),
            Some(stdout),
            Some(stderr),
            "",
            |line| {
                let started = servers
                    .sessions()
                    .get_mut(&id)
                    .is_some_and(|session| session.append(line));
                if started {
                    ready.notify_one();
                    emit_phase(&app, &id, Phase::Running);
                }
            },
            publish,
        );
        tokio::pin!(capture);
        let status = if let Some(listener) = completions {
            let service = listener.serve(ready.notified(), |client| {
                static NEXT: AtomicU32 = AtomicU32::new(1);
                if let Some(session) = servers.sessions().get_mut(&id) {
                    session.completions =
                        client.map(|link| (NEXT.fetch_add(1, Ordering::Relaxed), link));
                }
                publish();
            });
            tokio::select! {
                result = &mut capture => result,
                () = service => capture.await,
            }
        } else {
            capture.await
        };
        let phase = if status.is_ok_and(|s| s.success()) {
            Phase::Stopped
        } else {
            Phase::Failed
        };
        let end = servers.sessions().get_mut(&id).map(|s| {
            s.input = None;
            s.players.clear();
            s.help = ConsoleHelp::default();
            s.completions = None;
            s.phase = phase;
            s.output.end()
        });
        if let Some(end) = end {
            emit_phase(&app, &id, phase);
            emit_output(&app, &id, phase, end, None);
        }
        let _ = app.emit("local-server-ended", &id);
        crate::exit_if_unattended(&app);
    });
    Ok(())
}

fn command_line(command: &str) -> CommandResult<&str> {
    let line = command.trim();
    if line.is_empty() || line.len() > 32 * 1024 || line.chars().any(char::is_control) {
        return Err(problem("invalidCommand"));
    }
    Ok(line)
}

#[tauri::command]
pub async fn local_server_command(
    app: AppHandle,
    launcher: State<'_, Launcher>,
    id: String,
    command: String,
) -> CommandResult<()> {
    let line = command_line(&command)?;
    let input = launcher
        .servers
        .sessions()
        .get(&id)
        .and_then(|s| s.input.clone())
        .ok_or_else(|| problem("consoleClosed"))?;
    let mut pipe = input.lock().await;
    {
        let mut sessions = launcher.servers.sessions();
        let session = sessions
            .get_mut(&id)
            .filter(|s| s.accepts(&input))
            .ok_or_else(|| problem("consoleClosed"))?;
        session.help.request(line);
    }
    let result = async {
        pipe.write_all(format!("{line}\n").as_bytes()).await?;
        pipe.flush().await
    }
    .await;
    if let Err(error) = result {
        if let Some(session) = launcher
            .servers
            .sessions()
            .get_mut(&id)
            .filter(|s| s.accepts(&input))
        {
            session.help.cancel();
        }
        return Err(error.into());
    }
    if line.eq_ignore_ascii_case("stop") {
        let end = launcher
            .servers
            .sessions()
            .get_mut(&id)
            .filter(|s| s.accepts(&input))
            .map(|s| {
                s.phase = Phase::Stopping;
                s.output.end()
            });
        if let Some(end) = end {
            emit_phase(&app, &id, Phase::Stopping);
            emit_output(&app, &id, Phase::Stopping, end, None);
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn local_server_addons(
    launcher: State<'_, Launcher>,
    id: String,
) -> CommandResult<Vec<Addon>> {
    let _guard = launcher.servers.workspace_operation(&id).await;
    let root = root(&launcher);
    Ok(server::addons(
        &server::get(&root, &id).await?,
        &server::folder(&root, &id)?,
    )
    .await?)
}

#[tauri::command]
pub async fn inspect_server_addons(
    launcher: State<'_, Launcher>,
    id: String,
    files: Vec<Addon>,
) -> CommandResult<server::Report> {
    let server = server::get(&root(&launcher), &id).await?;
    let content = launcher.content();
    Ok(server::inspect_addons(content.client, content.curseforge, &server, &files).await?)
}

#[tauri::command]
pub async fn update_server_addon(
    launcher: State<'_, Launcher>,
    id: String,
    update: server::Update,
) -> CommandResult<String> {
    let _guard = launcher.servers.edit(&id)?;
    launcher.servers.idle(&id)?;
    let root = root(&launcher);
    let server = server::get(&root, &id).await?;
    let content = launcher.content();
    Ok(server::update_addon(
        content.client,
        content.curseforge,
        &server,
        &server::folder(&root, &id)?,
        &update,
    )
    .await?)
}

#[tauri::command]
pub async fn remove_server_addon(
    launcher: State<'_, Launcher>,
    id: String,
    file: Addon,
) -> CommandResult<()> {
    let _guard = launcher.servers.edit(&id)?;
    launcher.servers.idle(&id)?;
    let root = root(&launcher);
    Ok(server::remove_addon(
        &server::get(&root, &id).await?,
        &server::folder(&root, &id)?,
        &file,
    )
    .await?)
}

#[tauri::command]
pub async fn search_server_addons(
    launcher: State<'_, Launcher>,
    id: String,
    source: Source,
    query: String,
    page: u32,
    preview: Option<Engine>,
) -> CommandResult<CatalogPage> {
    let mut server = server::get(&root(&launcher), &id).await?;
    // Vanilla servers can preview another engine's catalog. Read the actual engine again before
    // installing.
    if server.engine == Engine::Vanilla {
        server.engine = preview.unwrap_or(Engine::Vanilla);
    }
    let content = launcher.content();
    Ok(content::search_server_addons(
        content.client,
        content.curseforge,
        &server,
        source,
        &query,
        page,
    )
    .await?)
}

#[tauri::command]
pub async fn preview_server_addon(
    launcher: State<'_, Launcher>,
    id: String,
    project: content::ProjectRef,
    queued_files: Option<Vec<Addon>>,
) -> CommandResult<content::InstallPreview> {
    launcher.servers.idle(&id)?;
    let root = root(&launcher);
    let server = server::get(&root, &id).await?;
    let dir = server::folder(&root, &id)?;
    let content = launcher.content();
    Ok(launcher
        .servers
        .addon_previews
        .preview(
            content.client,
            content.curseforge,
            &server,
            &dir,
            project,
            queued_files,
        )
        .await?)
}

#[tauri::command]
pub async fn install_server_addon(
    launcher: State<'_, Launcher>,
    id: String,
    project: String,
    source: Option<Source>,
    ticket: Option<u32>,
) -> CommandResult<Option<String>> {
    let _guard = launcher.servers.edit(&id)?;
    launcher.servers.idle(&id)?;
    let root = root(&launcher);
    let server = server::get(&root, &id).await?;
    let dir = server::folder(&root, &id)?;
    let content = launcher.content();
    let source = source.unwrap_or(Source::Modrinth);
    if let Some(ticket) = ticket {
        let project = content::ProjectRef {
            source,
            id: project,
        };
        return Ok(launcher
            .servers
            .addon_previews
            .install(content.client, &server, &dir, &project, ticket)
            .await?);
    }
    Ok(Some(match source {
        Source::Modrinth => server::install_addon(content.client, &server, &dir, &project).await?,
        Source::Curseforge => {
            server::install_curseforge_addon(
                content.client,
                content.curseforge,
                &server,
                &dir,
                &project,
            )
            .await?
        }
    }))
}

#[tauri::command]
pub async fn enable_server_addon(
    launcher: State<'_, Launcher>,
    id: String,
    file: server::Addon,
    enabled: bool,
) -> CommandResult<()> {
    let _guard = launcher.servers.edit(&id)?;
    launcher.servers.idle(&id)?;
    let root = root(&launcher);
    Ok(server::set_addon_enabled(
        &server::get(&root, &id).await?,
        &server::folder(&root, &id)?,
        &file,
        enabled,
    )
    .await?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_are_single_lines_limited_by_utf8_bytes() {
        let line = format!("say {}", "я".repeat(16_382));
        assert_eq!(command_line(&line).unwrap(), line);
        assert!(command_line(&format!("{line}!")).is_err());
        assert_eq!(command_line(" list ").unwrap(), "list");
        for invalid in [" ", "say hello\rstop", "say hi\nop Alex", "say one\0two"] {
            assert!(command_line(invalid).is_err());
        }
    }

    #[test]
    fn command_players_outlive_the_log_and_only_change_on_server_events() {
        let mut session = Session::default();
        for line in [
            "[Server thread/INFO]: Alex joined the game",
            "[11:20:30 INFO]: Sky joined the game",
            "[12:34:56] [Server thread/INFO] [minecraft/MinecraftServer]: Steve joined the game",
            "[Server thread/INFO]: <Alex> chat: Other joined the game",
            "[Server thread/INFO]: <Alex> Sky left the game",
            "[Server thread/INFO]: Alex left the game",
        ] {
            session.append(line.into());
        }
        for _ in 0..LOG_LINES {
            session.append(String::from("tick"));
        }
        let before = session.output.end();
        let read = |s: &Session, cursor| serde_json::to_value(s.snapshot(cursor)).unwrap();
        assert_eq!(
            read(&session, 0)["players"],
            serde_json::json!(["Sky", "Steve"])
        );
        assert!(read(&session, before).get("players").is_none());
        assert!(read(&session, u64::MAX).get("players").is_none());
        session.append("[Server thread/INFO]: Sky left the game".into());
        session.append("[Server thread/INFO]: Steve left the game".into());
        assert_eq!(read(&session, before)["players"], serde_json::json!([]));
        session.append("[Server thread/INFO]: Sky joined the game".into());
        let before = session.output.end();
        session.reset_console();
        assert_eq!(read(&session, before)["players"], serde_json::json!([]));
    }

    #[test]
    fn large_server_lines_are_bounded_by_bytes_and_rows() {
        let mut session = Session {
            phase: Phase::Starting,
            ..Session::default()
        };
        session.append("[Server thread/INFO]: Done (12s)!".to_owned());
        assert!(session.phase == Phase::Running);
        for _ in 0..250 {
            session.append("x".repeat(16000));
        }
        let all = session.snapshot(0);
        let all = serde_json::to_value(all).unwrap();
        let lines = all["lines"].as_array().unwrap();
        assert!(
            lines
                .iter()
                .map(|line| line.as_str().unwrap().len())
                .sum::<usize>()
                <= 2 * 1024 * 1024
        );
        assert_eq!(all["first"].as_u64().unwrap() + lines.len() as u64, 251);
        assert_eq!(all["end"], 251);
        for _ in 0..510 {
            session.append("y".to_string());
        }
        let snapshot = serde_json::to_value(session.snapshot(0)).unwrap();
        assert_eq!(snapshot["lines"].as_array().unwrap().len(), LOG_LINES);
        assert_eq!(snapshot["first"], 761 - LOG_LINES);
        assert_eq!(
            serde_json::to_value(session.snapshot(760)).unwrap()["lines"],
            serde_json::json!(["y"])
        );
    }
}
