//! Display names are safe to reuse for identical files. Compatibility, project identity
//! and dependency warnings always come from the current inspection.

use super::{Content, InstalledFile, ProjectRef, Source, display_name};
use crate::mods::ModFile;
use crate::{fs, modrinth};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::time::{Duration, Instant};
use tokio::sync::Mutex;

const CHECK_INTERVAL: Duration = Duration::from_mins(5);
const MAX_ENTRIES: usize = 4096;
const FILE: &str = "cache/installed-labels.json";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ContentLabel {
    title: String,
    icon_url: Option<String>,
}

#[derive(Default, Serialize, Deserialize)]
struct Entry {
    label: Option<ContentLabel>,
    version: Option<String>,
    #[serde(skip)]
    project: Option<ProjectRef>,
    #[serde(skip)]
    checked: Option<Instant>,
}

type Index = BTreeMap<String, Entry>;

#[derive(Default)]
pub(super) struct Labels {
    cache: Mutex<Cache>,
    refresh: Mutex<()>,
}

#[derive(Default)]
struct Cache {
    entries: Option<Index>,
    dirty: bool,
}

impl Labels {
    pub(super) async fn preview(&self, root: &Path, files: &[ModFile]) -> Vec<InstalledFile> {
        let mut cache = self.cache.lock().await;
        if cache.entries.is_none() {
            cache.entries = Some(load(root).await);
        }
        let index = cache.entries.get_or_insert_default();
        let mut rows: Vec<_> = files
            .iter()
            .map(|file| {
                let known = index.get(&file.sha1);
                let label = known.and_then(|entry| entry.label.as_ref());
                InstalledFile {
                    title: label
                        .map(|label| label.title.clone())
                        .or_else(|| file.local_title.clone()),
                    icon_url: label.and_then(|label| label.icon_url.clone()),
                    version_number: known.and_then(|entry| entry.version.clone()),
                    project: None,
                    issues: Vec::new(),
                    fits_version: None,
                    file: file.clone(),
                }
            })
            .collect();
        drop(cache);
        rows.sort_by_cached_key(|row| display_name(row).to_lowercase());
        rows
    }

    pub(super) async fn apply(&self, rows: &mut [InstalledFile]) {
        let mut cache = self.cache.lock().await;
        let Cache { entries, dirty } = &mut *cache;
        let index = entries.get_or_insert_default();
        for row in rows {
            let hash = &row.file.sha1;
            if let Some(project) = &row.project {
                let entry = index.entry(hash.clone()).or_default();
                if entry.project.as_ref() != Some(project) {
                    if entry.project.is_some() {
                        entry.label = None;
                        entry.version = None;
                        *dirty = true;
                    }
                    entry.project = Some(project.clone());
                    entry.checked = None;
                }
                if row.version_number.is_some() && entry.version != row.version_number {
                    entry.version.clone_from(&row.version_number);
                    *dirty = true;
                }
            }
            if let Some(entry) = index.get(hash) {
                if let Some(label) = &entry.label {
                    row.title = Some(label.title.clone());
                    row.icon_url.clone_from(&label.icon_url);
                }
                if row.version_number.is_none() {
                    row.version_number.clone_from(&entry.version);
                }
            }
        }
    }

    async fn due(&self, hashes: &[String]) -> HashSet<ProjectRef> {
        let cache = self.cache.lock().await;
        let Some(index) = cache.entries.as_ref() else {
            return HashSet::new();
        };
        hashes
            .iter()
            .filter_map(|hash| {
                let entry = index.get(hash)?;
                if entry
                    .checked
                    .is_some_and(|at| at.elapsed() < CHECK_INTERVAL)
                {
                    return None;
                }
                entry.project.clone()
            })
            .collect()
    }

    async fn update(
        &self,
        root: &Path,
        hashes: &[String],
        found: &HashMap<ProjectRef, ContentLabel>,
    ) -> HashMap<String, ContentLabel> {
        let mut cache = self.cache.lock().await;
        let Cache { entries, dirty } = &mut *cache;
        let Some(index) = entries.as_mut() else {
            return HashMap::new();
        };
        let mut result = HashMap::new();
        for hash in hashes {
            let Some(entry) = index.get_mut(hash) else {
                continue;
            };
            if let Some(label) = entry.project.as_ref().and_then(|id| found.get(id)) {
                entry.checked = Some(Instant::now());
                if entry.label.as_ref() != Some(label) {
                    entry.label = Some(label.clone());
                    *dirty = true;
                }
            }
            // Another tab can have completed a refresh since this list was painted.
            if let Some(label) = &entry.label {
                result.insert(hash.clone(), label.clone());
            }
        }
        if *dirty {
            if index.len() > MAX_ENTRIES {
                index.retain(|_, entry| entry.project.is_some());
                while index.len() > MAX_ENTRIES {
                    index.pop_first();
                }
            }
            if let Ok(bytes) = serde_json::to_vec(index) {
                *dirty = false;
                drop(cache);
                if let Err(error) = fs::write_atomic(&root.join(FILE), &bytes).await {
                    self.cache.lock().await.dirty = true;
                    log::warn!("Could not save add-on names: {error}");
                }
            }
        }
        result
    }
}

async fn load(root: &Path) -> Index {
    let path = root.join(FILE);
    if !tokio::fs::metadata(&path)
        .await
        .is_ok_and(|info| info.len() <= 8 * 1024 * 1024)
    {
        return Index::new();
    }
    let Ok(data) = tokio::fs::read(path).await else {
        return Index::new();
    };
    serde_json::from_slice(&data).unwrap_or_default()
}

impl Content<'_> {
    /// The UI starts this optional lookup after rendering the compatibility results.
    pub async fn refresh_installed_labels(
        &self,
        hashes: &[String],
    ) -> HashMap<String, ContentLabel> {
        let labels = &self.cache.labels;
        // Only refreshes queue behind network I/O. Local reads never wait on a catalog.
        let _refresh = labels.refresh.lock().await;
        let mut modrinth_ids = Vec::new();
        let mut curseforge_ids = Vec::new();
        for project in labels.due(hashes).await {
            match project.source {
                Source::Modrinth => {
                    modrinth_ids.push(project.id);
                }
                Source::Curseforge => {
                    if let Ok(id) = project.id.parse::<u32>() {
                        curseforge_ids.push(id);
                    }
                }
            }
        }
        let forge = async {
            let Some(client) = self.curseforge else {
                return Vec::new();
            };
            if curseforge_ids.is_empty() {
                return Vec::new();
            }
            client.mods(&curseforge_ids).await.unwrap_or_default()
        };
        let (projects, mods) = tokio::join!(modrinth::projects(self.client, &modrinth_ids), forge);
        let mut found = HashMap::new();
        for project in projects.unwrap_or_default() {
            found.insert(
                ProjectRef {
                    source: Source::Modrinth,
                    id: project.id,
                },
                ContentLabel {
                    title: project.title,
                    icon_url: project.icon_url,
                },
            );
        }
        for item in mods {
            found.insert(
                ProjectRef {
                    source: Source::Curseforge,
                    id: item.id.to_string(),
                },
                ContentLabel {
                    title: item.name,
                    icon_url: item.logo.map(|logo| logo.thumbnail_url),
                },
            );
        }
        labels.update(&self.dirs.root, hashes, &found).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn addon() -> ModFile {
        ModFile {
            file_name: "test.jar".into(),
            sha1: "abc".into(),
            size: 12,
            enabled: true,
            mod_ids: Vec::new(),
            local_title: Some("Local".into()),
            modified: None,
        }
    }

    fn project(id: &str) -> ProjectRef {
        ProjectRef {
            source: Source::Modrinth,
            id: id.into(),
        }
    }

    fn label(name: &str) -> ContentLabel {
        ContentLabel {
            title: name.into(),
            icon_url: Some(format!("https://example.org/{name}.png")),
        }
    }

    #[tokio::test]
    async fn renamed_files_keep_names_but_never_restore_compatibility_or_project_ids() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let labels = Labels::default();
        let mut file = addon();
        let hashes = [file.sha1.clone()];
        let mut rows = labels.preview(root, &[file.clone()]).await;
        assert_eq!(rows[0].title.as_deref(), Some("Local"));
        rows[0].project = Some(project("first"));
        rows[0].version_number = Some("1.0".into());
        rows[0].fits_version = Some(false);
        labels.apply(&mut rows).await;
        assert_eq!(labels.due(&hashes).await, HashSet::from([project("first")]));
        let found = HashMap::from([(project("first"), label("Catalog"))]);
        labels.update(root, &hashes, &found).await;
        assert!(labels.due(&hashes).await.is_empty());
        let again = labels.update(root, &hashes, &HashMap::new()).await;
        assert_eq!(again["abc"], label("Catalog"));

        file.file_name = "renamed.jar.disabled".into();
        file.enabled = false;
        let reopened = Labels::default();
        let mut rows = reopened.preview(root, &[file.clone()]).await;
        let row = &rows[0];
        assert!(!row.file.enabled);
        assert!(row.fits_version.is_none() && row.project.is_none() && row.issues.is_empty());
        assert_eq!(row.version_number.as_deref(), Some("1.0"));
        assert_eq!(row.title.as_deref(), Some("Catalog"));
        assert_eq!(row.icon_url, label("Catalog").icon_url);
        assert!(reopened.due(&hashes).await.is_empty());
        rows[0].project = Some(project("first"));
        reopened.apply(&mut rows).await;
        assert!(reopened.due(&hashes).await.contains(&project("first")));
        let found = HashMap::from([(project("first"), label("Updated"))]);
        reopened.update(root, &hashes, &found).await;
        let saved = load(root).await;
        assert_eq!(saved["abc"].label, Some(label("Updated")));

        file.sha1 = "def".into();
        let fresh = reopened.preview(root, &[file]).await;
        assert_eq!(fresh[0].title.as_deref(), Some("Local"));
        assert!(fresh[0].icon_url.is_none() && fresh[0].version_number.is_none());
    }

    #[tokio::test]
    async fn a_late_result_for_an_old_project_cannot_replace_the_new_label() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let labels = Labels::default();
        let mut rows = labels.preview(root, &[addon()]).await;
        let hashes = ["abc".to_owned()];
        rows[0].project = Some(project("one"));
        labels.apply(&mut rows).await;
        rows[0].project = Some(project("two"));
        labels.apply(&mut rows).await;
        let late = HashMap::from([(project("one"), label("Wrong"))]);
        assert!(labels.update(root, &hashes, &late).await.is_empty());
        assert_eq!(labels.due(&hashes).await, HashSet::from([project("two")]));
    }

    #[tokio::test]
    async fn corrupt_or_unwritable_cache_does_not_hide_installed_files() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        fs::write_atomic(&root.join(FILE), b"{").await.unwrap();
        let labels = Labels::default();
        let mut rows = labels.preview(root, &[addon()]).await;
        assert_eq!(rows[0].title.as_deref(), Some("Local"));
        rows[0].project = Some(project("one"));
        labels.apply(&mut rows).await;
        let found = HashMap::from([(project("one"), label("Test"))]);
        let hashes = ["abc".to_owned()];
        let result = labels.update(&root.join(FILE), &hashes, &found).await;
        assert_eq!(result["abc"], label("Test"));
        labels.update(root, &hashes, &HashMap::new()).await;
        assert_eq!(load(root).await["abc"].label, Some(label("Test")));
    }
}
