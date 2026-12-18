use std::path::PathBuf;

use selene_core::editor::{self, EditError};
use serde::Serialize;
use tauri::{Context, State, WebviewUrl, Wry};

/// Only the shell supplies a path. The webview never accepts a path in an IPC command.
struct OpenFile(PathBuf);

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Document {
    name: String,
    text: String,
    read_only: bool,
}

#[tauri::command]
async fn read_editor_file(file: State<'_, OpenFile>) -> Result<Document, EditError> {
    let path = file.0.clone();
    tokio::task::spawn_blocking(move || {
        editor::check_local_path(&path)?;
        let name = path
            .file_name()
            .ok_or(EditError::InvalidPath)?
            .to_string_lossy()
            .into_owned();
        Ok(Document {
            name,
            text: editor::read(&path)?,
            read_only: path.metadata()?.permissions().readonly(),
        })
    })
    .await
    .map_err(|_| EditError::Io)?
}

#[tauri::command]
async fn save_editor_file(
    file: State<'_, OpenFile>,
    original: String,
    text: String,
) -> Result<(), EditError> {
    let path = file.0.clone();
    tokio::task::spawn_blocking(move || {
        editor::check_local_path(&path)?;
        editor::save(&path, &text, &original)
    })
    .await
    .map_err(|_| EditError::Io)?
}

/// Opening source code must not start a game, initialize accounts or join the main instance.
pub fn run(mut context: Context<Wry>, path: PathBuf) -> tauri::Result<()> {
    let window = &mut context.config_mut().app.windows[0];
    window.label = "file-editor".into();
    window.url = WebviewUrl::App("file-editor".into());
    window.title = "Selene".into();
    window.decorations = true;
    window.transparent = false;
    window.visible = true;
    window.min_width = Some(620.0);
    window.min_height = Some(410.0);
    window.drag_drop_enabled = false;
    tauri::Builder::default()
        .manage(OpenFile(path))
        .invoke_handler(tauri::generate_handler![read_editor_file, save_editor_file])
        .run(context)
}
