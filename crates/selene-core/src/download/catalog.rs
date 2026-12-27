//! Stages approved downloads ahead of time. The webview gets only a handle and can't choose a URL
//! or destination. Only the installer can publish a file.
use std::collections::{HashSet, VecDeque};
use std::fs;
use std::io::{self, Read};
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use reqwest::Client;
use tempfile::TempDir;
use tokio::sync::watch;

use super::{Check, Download, Progress, Scope};
use crate::mods::RemoteFile;
use crate::{Error, Result};

const MAX_OFFERS: usize = 64;
const MAX_BYTES: u64 = 256 * 1024 * 1024;
const TTL: Duration = Duration::from_secs(120);
static NEXT: AtomicU32 = AtomicU32::new(1);

struct Offer {
    id: u32,
    at: Instant,
    files: Vec<RemoteFile>,
    cancel: Option<watch::Sender<()>>,
    ready: Option<Arc<TempDir>>,
}

#[derive(Default)]
pub struct CatalogTransfers(Mutex<VecDeque<Offer>>);

fn eligible(file: &RemoteFile) -> bool {
    file.size > 0
        && file.size <= MAX_BYTES
        && file.sha1.len() == 40
        && file.sha1.bytes().all(|c| c.is_ascii_hexdigit())
        && reqwest::Url::parse(&file.url).is_ok_and(|url| {
            url.scheme() == "https"
                && url.host_str().is_some_and(|host| {
                    host == "cdn.modrinth.com" || host.ends_with(".forgecdn.net")
                })
        })
}

impl CatalogTransfers {
    /// If the offer expired or exceeds the size limit, let the regular writer fetch the file.
    pub(crate) fn offer<'a>(&self, files: impl Iterator<Item = &'a RemoteFile>) -> Option<u32> {
        let mut seen = HashSet::new();
        let files = files
            .filter(|f| eligible(f) && seen.insert(f.sha1.to_ascii_lowercase()))
            .take(32)
            .cloned()
            .collect::<Vec<_>>();
        if files.is_empty() {
            return None;
        }
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let mut offers = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        offers.retain(|entry| entry.at.elapsed() < TTL);
        if offers.len() == MAX_OFFERS {
            offers.pop_front();
        }
        offers.push_back(Offer {
            id,
            files,
            at: Instant::now(),
            cancel: None,
            ready: None,
        });
        Some(id)
    }

    pub fn release(&self, id: u32) {
        let mut offers = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(index) = offers.iter().position(|o| o.id == id) {
            let released = offers.remove(index);
            // Keep other catalog requests moving while we remove staged files.
            drop(offers);
            drop(released);
        }
    }

    /// The desktop runtime can exit without dropping managed state. Remove only this process's
    /// temporary offers and keep the saved queue.
    pub fn clear(&self) {
        let pending = std::mem::take(&mut *self.0.lock().unwrap_or_else(PoisonError::into_inner));
        drop(pending);
    }

    fn claim(&self, id: u32, skip: &[String]) -> Option<(Vec<RemoteFile>, watch::Receiver<()>)> {
        let mut offers = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        offers.retain(|entry| entry.at.elapsed() < TTL);
        let mut remaining = MAX_BYTES;
        let mut reserved = HashSet::new();
        for other in offers.iter().filter(|o| o.cancel.is_some()) {
            for file in &other.files {
                remaining = remaining.saturating_sub(file.size);
                reserved.insert(file.sha1.to_ascii_lowercase());
            }
        }
        let offer = offers
            .iter_mut()
            .find(|o| o.id == id && o.cancel.is_none())?;
        offer.files.retain(|file| {
            if file.size > remaining
                || reserved.contains(&file.sha1.to_ascii_lowercase())
                || skip.iter().any(|sha| file.sha1.eq_ignore_ascii_case(sha))
            {
                return false;
            }
            remaining -= file.size;
            true
        });
        if offer.files.is_empty() {
            return None;
        }
        let (sender, cancelled) = watch::channel(());
        offer.cancel = Some(sender);
        Some((offer.files.clone(), cancelled))
    }

    pub async fn prepare(&self, client: &Client, id: u32, skip: &[String]) -> Result<()> {
        let Some((files, mut cancelled)) = self.claim(id, skip) else {
            return Ok(());
        };
        let dir = tempfile::Builder::new()
            .prefix("selene-catalog-")
            .tempdir()
            .map_err(|e| Error::io("catalog", e))?;
        let downloads = files
            .into_iter()
            .map(|file| Download {
                path: dir.path().join(file.sha1.to_ascii_lowercase()),
                url: file.url,
                sha1: file.sha1,
                size: file.size,
            })
            .collect();
        tokio::select! {
            biased;
            _ = cancelled.changed() => return Ok(()),
            result = download(client, None, downloads, |_| {}) => result?,
        }
        let mut offers = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(offer) = offers.iter_mut().find(|o| o.id == id) {
            offer.ready = Some(Arc::new(dir));
        }
        Ok(())
    }

    fn sources(&self, files: &[Download]) -> Vec<(Arc<TempDir>, Download)> {
        let offers = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        files
            .iter()
            .filter_map(|file| {
                let offer = offers.iter().find(|o| {
                    o.ready.is_some()
                        && o.files
                            .iter()
                            .any(|f| file.size == f.size && file.sha1.eq_ignore_ascii_case(&f.sha1))
                })?;
                Some((offer.ready.clone()?, file.clone()))
            })
            .collect()
    }
}

// Never link a temporary file into an instance. Copy it to a new private staging path so the
// regular writer checks the copy's SHA-1.
fn copy_candidate(dir: &Path, file: &Download) -> io::Result<()> {
    let source = dir.join(file.sha1.to_ascii_lowercase());
    let meta = fs::symlink_metadata(&source)?;
    if !meta.is_file() || crate::fs::is_link(&meta) || meta.len() != file.size {
        return Ok(());
    }
    let input = fs::File::open(source)?;
    let mut out = fs::File::create_new(&file.path)?;
    io::copy(&mut input.take(file.size), &mut out)?;
    Ok(())
}

pub(crate) async fn download(
    client: &Client,
    transfers: Option<&CatalogTransfers>,
    downloads: Vec<Download>,
    progress: impl Fn(Progress) + Sync,
) -> Result<()> {
    if let Some(pool) = transfers {
        let candidates = pool.sources(&downloads);
        if !candidates.is_empty() {
            tokio::task::spawn_blocking(move || {
                for (dir, file) in candidates {
                    // Treat a missing or damaged file as a cache miss.
                    let _ = copy_candidate(dir.path(), &file);
                }
            })
            .await
            .map_err(|e| Error::io("catalog", io::Error::other(e)))?;
        }
    }
    super::run(client, downloads, 3, Check::Hash, progress, Scope::Catalog)
        .await
        .map(drop)
}

#[cfg(test)]
mod tests;
