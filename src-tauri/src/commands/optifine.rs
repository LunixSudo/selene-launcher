//! Native window and download events for the `OptiFine` site.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use selene_core::content::optifine::{OptifineDownload, OptifineState, allows_navigation};
use tauri::webview::{DownloadEvent, PageLoadEvent};
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder};

use crate::error::{CommandError, CommandResult};
use crate::state::Launcher;

/// One window at a time: a double click must not try to open a second one with the same name.
static OPENING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[tauri::command]
pub async fn optifine_state(
    launcher: State<'_, Launcher>,
    instance_id: String,
) -> CommandResult<OptifineState> {
    Ok(launcher.content().optifine_state(&instance_id).await?)
}

#[tauri::command]
pub async fn open_optifine(
    app: AppHandle,
    launcher: State<'_, Launcher>,
    instance_id: String,
) -> CommandResult<()> {
    let label = format!("optifine-{instance_id}");
    let _opening = OPENING.lock().await;
    if let Some(window) = app.get_webview_window(&label) {
        // A site that never finished loading still gets its window on the second press.
        let _ = window.show();
        let _ = window.set_focus();
        return Ok(());
    }
    let page = launcher.content().optifine_page(&instance_id).await?;
    // The navigation that turns into the download also reports a finished load, which would
    // bring the window back for a moment after it was hidden.
    let downloading = Arc::new(AtomicBool::new(false));
    let loaded_downloading = Arc::clone(&downloading);
    WebviewWindowBuilder::new(&app, label, WebviewUrl::External(page.url))
        .title("OptiFine")
        .inner_size(1040.0, 760.0)
        .min_inner_size(640.0, 480.0)
        .initialization_script(page_script(&page.version))
        // Shown once the page is there, instead of opening as a blank white window first.
        .visible(false)
        .on_page_load(move |window, payload| {
            if payload.event() == PageLoadEvent::Finished
                && !loaded_downloading.load(Ordering::Acquire)
            {
                let _ = window.show();
                let _ = window.set_focus();
            }
        })
        .on_navigation(allows_navigation)
        .on_download(move |webview, event| {
            // The webview's own download leaves half-written files behind when the site
            // stumbles, so the launcher fetches the file itself and cancels the webview's.
            if let DownloadEvent::Requested { url, destination } = event
                && let Some(file) = OptifineDownload::from_site(url, destination)
                && !downloading.swap(true, Ordering::AcqRel)
            {
                let app = webview.app_handle().clone();
                let window = webview.window();
                let instance_id = instance_id.clone();
                let version = page.version.clone();
                tauri::async_runtime::spawn(async move {
                    let _ = window.hide();
                    let launcher = app.state::<Launcher>();
                    let result: CommandResult<()> = async {
                        let _edit = launcher.begin_edit(&instance_id).await?;
                        Ok(launcher
                            .content()
                            .install_optifine(&instance_id, &version, file)
                            .await?)
                    }
                    .await;
                    let _ = window.destroy();
                    let event = match result {
                        Ok(()) => "optifine-installed",
                        Err(err) => {
                            log::warn!("OptiFine download failed: {err}");
                            "optifine-failed"
                        }
                    };
                    let _ = app.emit(event, &instance_id);
                });
            }
            false
        })
        .build()
        .map_err(|err| CommandError::Io(std::io::Error::other(err)))?;
    Ok(())
}

/// Runs on the downloads page. Older versions sit in a hidden block there, so it is unfolded
/// before scrolling to the instance's version. The main download buttons go through an ad
/// service that opens other downloads in this window; they are pointed at the site's own
/// mirror link instead, which the page offers next to each of them.
fn page_script(version: &str) -> String {
    let heading = serde_json::to_string(&format!("Minecraft {version}")).unwrap_or_default();
    format!(
        r#"addEventListener("DOMContentLoaded", () => {{
  if (location.pathname !== "/downloads") return;
  for (const link of document.querySelectorAll('a[href*="adfoc.us"]')) {{
    const target = new URL(link.href).searchParams.get("url");
    if (target) {{
      link.href = target;
      link.removeAttribute("target");
    }}
  }}
  const heading = [...document.querySelectorAll("h2")].find((h) => h.textContent.trim() === {heading});
  if (!heading) return;
  const folded = heading.closest('[id^="all"]');
  if (folded && getComputedStyle(folded).visibility === "hidden") document.querySelector("a.showAll")?.click();
  setTimeout(() => heading.scrollIntoView({{ block: "start" }}), 600);
}});"#
    )
}
