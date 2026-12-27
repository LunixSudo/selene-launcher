//! Native window and download events for the `OptiFine` site.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use selene_core::content::optifine::{OptifineDownload, OptifineState, allows_navigation};
use tauri::webview::{DownloadEvent, PageLoadEvent};
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder};

use crate::error::{CommandError, CommandResult};
use crate::state::Launcher;

/// A double click can open two windows with the same label. Only let one open at a time.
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
        // Show the existing window on the second click even if the page hasn't finished loading.
        let _ = window.show();
        let _ = window.set_focus();
        return Ok(());
    }
    let page = launcher.content().optifine_page(&instance_id).await?;
    // Starting a download also fires a page load event. Ignore it so the hidden window doesn't
    // flash back on screen.
    let downloading = Arc::new(AtomicBool::new(false));
    let loaded_downloading = Arc::clone(&downloading);
    WebviewWindowBuilder::new(&app, label, WebviewUrl::External(page.url))
        .title("OptiFine")
        .inner_size(1040.0, 760.0)
        .min_inner_size(640.0, 480.0)
        .initialization_script(page_script(&page.version))
        // Wait for the page to load so the player doesn't see a blank white window.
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
            // The webview leaves partial downloads behind on a failed request. Cancel its download
            // and let Selene fetch the file.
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

/// Expand older versions on the downloads page before scrolling to the instance's version. The main
/// buttons go through an ad service that can start unrelated downloads in this window. Use the
/// mirror links `OptiFine` lists next to those buttons.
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
