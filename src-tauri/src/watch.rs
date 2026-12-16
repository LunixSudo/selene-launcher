//! Tells the open content tab when files appear in or leave its folder, so a mod copied in
//! through the file manager shows up without reopening the tab.

use std::path::Path;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use notify_debouncer_mini::notify::{RecommendedWatcher, RecursiveMode};
use notify_debouncer_mini::{DebounceEventResult, DebouncedEventBatch, Debouncer, new_debouncer};
use tauri::{AppHandle, Emitter};

const QUIET: Duration = Duration::from_millis(400);

/// Only one tab is open at a time, so one watcher is enough.
#[derive(Default)]
pub struct FolderWatch(Mutex<Option<Debouncer<RecommendedWatcher>>>);

impl FolderWatch {
    pub fn start(&self, app: &AppHandle, dir: &Path) -> notify_debouncer_mini::notify::Result<()> {
        let app = app.clone();
        let mut debouncer =
            new_debouncer(QUIET, move |result: DebounceEventResult| match result {
                Ok(DebouncedEventBatch::Events(events)) if events.is_empty() => {}
                // A rescan means the OS dropped events. Reload the folder in that case too.
                Ok(_) => {
                    let _ = app.emit("content-changed", ());
                }
                Err(error) => {
                    log::warn!("content watcher stopped reporting changes: {error}");
                    let _ = app.emit("content-watch-error", ());
                }
            })?;
        debouncer
            .watcher()
            .watch(dir, RecursiveMode::NonRecursive)?;
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(debouncer);
        Ok(())
    }

    pub fn stop(&self) {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).take();
    }
}
