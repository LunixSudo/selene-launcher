use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use selene_core::content::{self, CatalogPage, Source};
use selene_core::server::{self, Addon, Engine, Options, Server};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_opener::OpenerExt;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::ChildStdin;
use tokio::sync::Mutex as AsyncMutex;

use crate::error::{CommandError, CommandResult};
use crate::state::Launcher;

type Input = Arc<AsyncMutex<ChildStdin>>;
const LOG_LINES: usize = 500;

#[derive(Default)]
pub struct Servers {
    operations: AsyncMutex<()>,
    sessions: Mutex<HashMap<String, Session>>,
    editor_requests: Mutex<HashMap<String, Vec<String>>>,
}

#[derive(Default)]
struct Session {
    input: Option<Input>,
    phase: Phase,
    lines: VecDeque<String>,
    end: u64,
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
    lines: Vec<String>,
    end: u64,
}

fn problem(code: &str) -> CommandError {
    selene_core::Error::Server(code.into()).into()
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

    pub(crate) fn edit(&self) -> CommandResult<tokio::sync::MutexGuard<'_, ()>> {
        self.operations.try_lock().map_err(|_| problem("busy"))
    }

    pub(crate) async fn workspace_operation(&self) -> tokio::sync::MutexGuard<'_, ()> {
        self.operations.lock().await
    }
}

impl Session {
    fn append(&mut self, line: String) {
        if self.phase == Phase::Starting && line.contains("Done (") {
            self.phase = Phase::Running;
        }
        if self.lines.len() == LOG_LINES {
            self.lines.pop_front();
        }
        self.lines.push_back(line);
        self.end += 1;
    }

    fn snapshot(&self, after: u64) -> Snapshot {
        let kept = self.lines.len() as u64;
        let skipped = after.min(self.end).saturating_sub(self.end - kept);
        Snapshot {
            phase: self.phase,
            lines: self
                .lines
                .iter()
                .skip(usize::try_from(skipped).unwrap_or(0))
                .cloned()
                .collect(),
            end: self.end,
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
    let _guard = launcher.servers.edit()?;
    launcher.servers.idle(&id)?;
    let root = root(&launcher);
    server::get(&root, &id).await?;
    if app.get_webview_window(&format!("editor-{id}")).is_some() {
        return Err(problem("editorOpen"));
    }
    crate::commands::saves::move_to_trash(server::folder(&root, &id)?).await?;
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
    let _guard = launcher.servers.workspace_operation().await;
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
    let _guard = launcher.servers.edit()?;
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

#[tauri::command]
pub async fn change_local_server(
    app: AppHandle,
    launcher: State<'_, Launcher>,
    target: server::Change,
) -> CommandResult<Server> {
    let _guard = launcher.servers.edit()?;
    launcher.servers.idle(&target.id)?;
    let changed = server::change(
        &launcher.client,
        &root(&launcher),
        &cache(&launcher),
        launcher.manifest().await?,
        target,
        |stage| {
            let _ = app.emit("local-server-install-stage", stage);
        },
    )
    .await?;
    launcher.servers.sessions().remove(&changed.id);
    Ok(changed)
}

#[tauri::command]
pub async fn create_local_server(
    app: AppHandle,
    launcher: State<'_, Launcher>,
    options: Options,
) -> CommandResult<Server> {
    let _guard = launcher.servers.edit()?;
    if !options.accept_eula {
        return Err(problem("eulaRequired"));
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
        |stage| {
            let _ = app.emit("local-server-install-stage", stage);
        },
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

async fn read_console(app: &AppHandle, id: &str, pipe: impl AsyncRead + Unpin) {
    let mut reader = BufReader::new(pipe);
    loop {
        let mut bytes = Vec::new();
        match (&mut reader).take(4096).read_until(b'\n', &mut bytes).await {
            Ok(0) | Err(_) => break,
            Ok(_) => {
                if let Some(session) = app.state::<Launcher>().servers.sessions().get_mut(id) {
                    let before = session.phase;
                    session.append(
                        String::from_utf8_lossy(&bytes)
                            .trim_end_matches(['\r', '\n'])
                            .to_owned(),
                    );
                    if before != session.phase {
                        emit_phase(app, id, session.phase);
                    }
                }
            }
        }
    }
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
    let _guard = launcher.servers.edit()?;
    launcher.servers.idle(&id)?;
    let root = root(&launcher);
    let server = server::get(&root, &id).await?;
    let dir = server::folder(&root, &id)?;
    check_memory(launcher.total_memory_mb, server.memory_mb)?;
    let mut child = server::start(&dir, &cache(&launcher).join("runtimes"), &server).await?;
    let stdin = child.stdin.take().ok_or_else(|| problem("consoleClosed"))?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| problem("consoleClosed"))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| problem("consoleClosed"))?;
    launcher.servers.sessions().insert(
        id.clone(),
        Session {
            input: Some(Arc::new(AsyncMutex::new(stdin))),
            phase: Phase::Starting,
            ..Session::default()
        },
    );
    emit_phase(&app, &id, Phase::Starting);
    tauri::async_runtime::spawn(async move {
        let (status, (), ()) = tokio::join!(
            child.wait(),
            read_console(&app, &id, stdout),
            read_console(&app, &id, stderr)
        );
        let launcher = app.state::<Launcher>();
        if let Some(session) = launcher.servers.sessions().get_mut(&id) {
            session.input = None;
            session.phase = if status.is_ok_and(|s| s.success()) {
                Phase::Stopped
            } else {
                Phase::Failed
            };
            emit_phase(&app, &id, session.phase);
        }
        let _ = app.emit("local-server-ended", &id);
        if app.webview_windows().is_empty() && !launcher.any_running() {
            app.exit(0);
        }
    });
    Ok(())
}

#[tauri::command]
pub async fn local_server_command(
    app: AppHandle,
    launcher: State<'_, Launcher>,
    id: String,
    command: String,
) -> CommandResult<()> {
    let line = command.trim();
    if line.is_empty() || line.len() > 2048 || line.chars().any(char::is_control) {
        return Err(problem("invalidCommand"));
    }
    let input = launcher
        .servers
        .sessions()
        .get(&id)
        .and_then(|s| s.input.clone())
        .ok_or_else(|| problem("consoleClosed"))?;
    let mut input = input.lock().await;
    input.write_all(format!("{line}\n").as_bytes()).await?;
    input.flush().await?;
    if line.eq_ignore_ascii_case("stop")
        && let Some(session) = launcher.servers.sessions().get_mut(&id)
        && session.input.is_some()
    {
        session.phase = Phase::Stopping;
        emit_phase(&app, &id, Phase::Stopping);
    }
    Ok(())
}

#[tauri::command]
pub async fn local_server_addons(
    launcher: State<'_, Launcher>,
    id: String,
) -> CommandResult<Vec<Addon>> {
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
    let _guard = launcher.servers.edit()?;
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
    let _guard = launcher.servers.edit()?;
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
    // A Vanilla server can browse a different engine. Installs always reload the real one.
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
pub async fn install_server_addon(
    launcher: State<'_, Launcher>,
    id: String,
    project: String,
    source: Option<Source>,
) -> CommandResult<String> {
    let _guard = launcher.servers.edit()?;
    launcher.servers.idle(&id)?;
    let root = root(&launcher);
    let server = server::get(&root, &id).await?;
    let dir = server::folder(&root, &id)?;
    let content = launcher.content();
    Ok(match source.unwrap_or(Source::Modrinth) {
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
    })
}

#[tauri::command]
pub async fn enable_server_addon(
    launcher: State<'_, Launcher>,
    id: String,
    file: server::Addon,
    enabled: bool,
) -> CommandResult<()> {
    let _guard = launcher.servers.edit()?;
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
