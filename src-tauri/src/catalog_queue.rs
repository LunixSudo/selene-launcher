//! The queue belongs to the launcher, outside imported instances and servers.
//! It records intent, never an executable install plan or a download URL.
use crate::error::CommandResult;
use crate::state::Launcher;
use selene_core::content::Source;
use selene_core::fs::{is_plain_name, read_limited, retry_locked_blocking};
use selene_core::loader::LoaderVersion;
use selene_core::mods::ContentKind;
use selene_core::server::Engine;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::State;

const JOURNAL: &str = "catalog-queue-v1.json";
const MAX_BYTES: u64 = 4 * 1024 * 1024;
static ACCESS: Mutex<()> = Mutex::new(());
static BACKGROUND: AtomicBool = AtomicBool::new(false);

pub fn in_background() -> bool {
    BACKGROUND.load(Ordering::Acquire)
}

pub fn foreground() {
    BACKGROUND.store(false, Ordering::Release);
}

/// Keep the queue's `WebView` alive on close. A second launcher invocation
/// brings it back, revoking the original request to close when idle.
#[tauri::command]
#[expect(
    clippy::needless_pass_by_value,
    reason = "Tauri injects the invoking window by value"
)]
pub fn background_catalog(window: tauri::WebviewWindow, finished: bool) -> CommandResult<()> {
    if window.label() != crate::MAIN_WINDOW {
        return Err(io::Error::from(io::ErrorKind::PermissionDenied).into());
    }
    if finished {
        if BACKGROUND.swap(false, Ordering::AcqRel) && !window.is_visible().unwrap_or(true) {
            window.destroy().map_err(io::Error::other)?;
        }
    } else {
        BACKGROUND.store(true, Ordering::Release);
        window
            .hide()
            .inspect_err(|_| foreground())
            .map_err(io::Error::other)?;
    }
    Ok(())
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
enum Target {
    Instance {
        id: String,
        created_at: String,
        version: String,
        loader: Option<LoaderVersion>,
        world: Option<String>,
    },
    Server {
        id: String,
        engine: Engine,
        version: String,
        build: String,
    },
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Approval {
    source: Source,
    id: String,
    kind: ContentKind,
    sha1: String,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Selection {
    source: Source,
    id: String,
    title: String,
    kind: ContentKind,
    approved: Vec<Approval>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Queue {
    target: Target,
    items: Vec<Selection>,
}

fn invalid() -> io::Error {
    io::ErrorKind::InvalidData.into()
}

fn project(source: Source, id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && match source {
            Source::Modrinth => id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-')),
            Source::Curseforge => id
                .parse::<u32>()
                .is_ok_and(|value| value.to_string() == id && value > 0),
        }
}

fn validate(queues: &[Queue]) -> io::Result<()> {
    let mut targets = HashSet::new();
    for queue in queues {
        let (server, id, world) = match &queue.target {
            Target::Instance {
                id,
                created_at,
                version,
                loader,
                world,
            } => {
                if created_at.is_empty()
                    || version.is_empty()
                    || loader.as_ref().is_some_and(|v| v.version.is_empty())
                    || world.as_deref().is_some_and(|name| !is_plain_name(name))
                {
                    return Err(invalid());
                }
                (false, id, world.is_some())
            }
            Target::Server {
                id,
                engine,
                version,
                ..
            } => {
                if *engine == Engine::Vanilla || version.is_empty() {
                    return Err(invalid());
                }
                (true, id, false)
            }
        };
        if !is_plain_name(id) || !targets.insert((server, id)) || queue.items.is_empty() {
            return Err(invalid());
        }
        let mut projects = HashSet::new();
        for item in &queue.items {
            if !project(item.source, &item.id)
                || !projects.insert((item.source, &item.id))
                || (server && item.kind != ContentKind::Mod)
                || (item.kind == ContentKind::DataPack && !world)
                || item.approved.iter().any(|file| {
                    !project(file.source, &file.id)
                        || file.sha1.len() != 40
                        || !file.sha1.bytes().all(|c| c.is_ascii_hexdigit())
                })
            {
                return Err(invalid());
            }
        }
    }
    Ok(())
}

fn read(path: &Path) -> io::Result<Vec<Queue>> {
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(err),
    };
    if !meta.is_file() || meta.len() > MAX_BYTES {
        return Err(invalid());
    }
    let bytes = read_limited(File::open(path)?, MAX_BYTES)?;
    let queues = serde_json::from_slice::<Vec<Queue>>(&bytes)?;
    validate(&queues)?;
    Ok(queues)
}

fn save(dir: &Path, queues: &[Queue]) -> io::Result<()> {
    validate(queues)?;
    let bytes = serde_json::to_vec(queues)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(invalid());
    }
    fs::create_dir_all(dir)?;
    // Flush the new contents before the atomic rename. A crash while writing
    // must leave the previous queue readable. An empty array records completion.
    let mut next = tempfile::Builder::new()
        .prefix(".catalog-")
        .tempfile_in(dir)?;
    next.write_all(&bytes)?;
    next.as_file().sync_all()?;
    next.persist(dir.join(JOURNAL)).map_err(|err| err.error)?;
    #[cfg(unix)]
    File::open(dir)?.sync_all()?;
    Ok(())
}

async fn access<T: Send + 'static>(
    operation: impl Fn() -> io::Result<T> + Send + 'static,
) -> CommandResult<T> {
    Ok(tokio::task::spawn_blocking(move || {
        let _access = ACCESS
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        // Keep the journal serialized while a reader briefly prevents the
        // atomic rename. Never acknowledge a snapshot before it is durable.
        retry_locked_blocking(operation)
    })
    .await
    .map_err(io::Error::other)??)
}

#[tauri::command]
pub async fn load_catalog_queue(launcher: State<'_, Launcher>) -> CommandResult<Vec<Queue>> {
    let path = launcher.data_dir.join(JOURNAL);
    access(move || read(&path)).await
}

#[tauri::command]
pub async fn save_catalog_queue(
    launcher: State<'_, Launcher>,
    queues: Vec<Queue>,
) -> CommandResult<()> {
    let dir = launcher.data_dir.clone();
    access(move || save(&dir, &queues)).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample() -> serde_json::Value {
        json!([{
            "target":{"type":"instance","id":"a","createdAt":"2026-01-01","version":"1.21.4",
                      "loader":{"loader":"fabric","version":"0.16.0"},"world":"Survival"},
            "items":[{"kind":"dataPack","source":"modrinth","id":"A1","title":"One",
                      "approved":[{"source":"modrinth","id":"D1","kind":"dataPack","sha1":"a".repeat(40)}]}]
        }, {
            "target":{"type":"server","id":"a","engine":"paper","version":"1.21.4","build":"232"},
            "items":[{"kind":"mod","source":"curseforge","id":"12","title":"Two","approved":[]}]
        }])
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn a_brief_windows_reader_cannot_pause_a_saved_download() {
        use std::os::windows::fs::OpenOptionsExt;
        use std::sync::atomic::AtomicUsize;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(JOURNAL);
        let queues: Vec<Queue> = serde_json::from_value(sample()).unwrap();
        save(dir.path(), &queues).unwrap();
        let parent = dir.path().to_owned();
        let attempts = std::sync::Arc::new(AtomicUsize::new(0));
        let count = attempts.clone();
        access(move || {
            if count.fetch_add(1, Ordering::Relaxed) == 0 {
                // Allow reads and writes but not replacement during the first attempt.
                let reader = File::options()
                    .read(true)
                    .share_mode(3)
                    .open(parent.join(JOURNAL))?;
                let result = save(&parent, &[]);
                assert!(result.is_err());
                assert_eq!(read(&parent.join(JOURNAL))?.len(), 2);
                drop(reader);
                return result;
            }
            save(&parent, &[])
        })
        .await
        .unwrap();
        assert_eq!(attempts.load(Ordering::Relaxed), 2);
        assert!(read(&path).unwrap().is_empty());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn only_a_complete_valid_replacement_supersedes_the_last_queue() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(JOURNAL);
        assert!(read(&path).unwrap().is_empty());
        let mut queues: Vec<Queue> = serde_json::from_value(sample()).unwrap();
        save(dir.path(), &queues).unwrap();
        fs::write(dir.path().join(".catalog-partial"), b"[{").unwrap();
        queues[0].items[0].approved[0].sha1.clear();
        assert!(save(dir.path(), &queues).is_err());
        assert_eq!(
            serde_json::to_value(read(&path).unwrap()).unwrap(),
            sample()
        );
        save(dir.path(), &[]).unwrap();
        assert!(read(&path).unwrap().is_empty());
    }

    #[test]
    fn malformed_or_unsafe_jobs_are_never_restored() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(JOURNAL);
        for (field, value) in [
            ("/0/target/world", "../other"),
            ("/0/items/0/id", "file:///not-an-id"),
            ("/1/items/0/source", "other"),
            ("/1/items/0/kind", "resourcePack"),
        ] {
            let mut queue = sample();
            *queue.pointer_mut(field).unwrap() = json!(value);
            fs::write(&path, queue.to_string()).unwrap();
            assert!(read(&path).is_err());
        }
        let mut queue = sample();
        queue[0]["items"][0]["ticket"] = json!(1);
        fs::write(&path, queue.to_string()).unwrap();
        assert!(read(&path).is_err());
        fs::write(&path, b"[{").unwrap();
        assert!(read(&path).is_err());
        File::create(&path).unwrap().set_len(MAX_BYTES + 1).unwrap();
        assert!(read(&path).is_err());
    }
}
