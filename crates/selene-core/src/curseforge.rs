use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use futures_util::{StreamExt, TryStreamExt, stream};
use reqwest::header::{HeaderValue, InvalidHeaderValue};
use reqwest::{Client, Method, RequestBuilder};
use serde::{Deserialize, Serialize};

use crate::loader::Loader;
use crate::mods::{CatalogSort, ContentKind, ModFile, RemoteFile};
use crate::{Error, Result, http};

const API_URL: &str = "https://api.curseforge.com/v1";
const MINECRAFT_GAME_ID: u32 = 432;
pub(crate) const BUKKIT_PLUGINS: u32 = 5;
const SHA1_ALGORITHM: u32 = 1;
const REQUIRED_DEPENDENCY: u32 = 3;
const RESOLVE_CONCURRENCY: usize = 6;

/// CurseForge needs an API key for every request.
#[derive(Debug, Clone)]
pub struct CurseForge {
    client: Client,
    api_key: Option<HeaderValue>,
    endpoint: String,
    files: Arc<Mutex<FileCache>>,
    installs: Arc<http::CatalogMemo<InstallKey, Vec<File>>>,
    install_info: Arc<http::CatalogMemo<Vec<u32>, Vec<Mod>>>,
}

type InstallKey = (u32, String, Option<Loader>);

#[derive(Debug, Default)]
struct FileCache {
    fingerprints: HashMap<String, u32>,
    installed: HashMap<String, u32>,
    matches: HashMap<u32, Option<KnownFile>>,
}

#[derive(Debug, Clone, Deserialize)]
struct Response<T> {
    data: T,
    pagination: Option<Pagination>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Pagination {
    total_count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Mod {
    pub id: u32,
    pub name: String,
    pub slug: String,
    pub summary: String,
    pub download_count: u64,
    pub logo: Option<Logo>,
    #[serde(default)]
    pub authors: Vec<Author>,
    pub links: Links,
    #[serde(default)]
    pub screenshots: Vec<Screenshot>,
    #[serde(default)]
    pub class_id: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Screenshot {
    pub url: String,
    pub title: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Logo {
    pub thumbnail_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Author {
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Links {
    pub website_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Category {
    pub id: u32,
    pub name: String,
    pub slug: String,
    #[serde(default)]
    pub parent_category_id: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct File {
    pub id: u32,
    pub mod_id: u32,
    #[serde(default)]
    pub display_name: String,
    pub file_name: String,
    #[serde(default)]
    pub file_date: Option<String>,
    /// 1 means release, 2 means beta and 3 means alpha.
    #[serde(default)]
    pub release_type: u8,
    /// Missing if the author disabled downloads through other apps.
    pub download_url: Option<String>,
    pub file_length: u64,
    #[serde(default)]
    pub is_server_pack: bool,
    #[serde(default)]
    pub hashes: Vec<FileHash>,
    #[serde(default)]
    pub dependencies: Vec<FileDependency>,
    /// Game versions and loader names share a list, e.g. `["1.20.1", "Forge"]`.
    #[serde(default)]
    pub game_versions: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileHash {
    pub value: String,
    pub algo: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileDependency {
    pub mod_id: u32,
    pub relation_type: u32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FingerprintMatches {
    exact_matches: Vec<FingerprintMatch>,
}

#[derive(Debug, Clone, Deserialize)]
struct FingerprintMatch {
    file: FingerprintFile,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FingerprintFile {
    id: u32,
    mod_id: u32,
    file_fingerprint: u32,
}

/// A CurseForge file matched by its fingerprint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KnownFile {
    pub mod_id: u32,
    pub file_id: u32,
}

#[derive(Debug, Clone)]
pub struct SearchQuery<'a> {
    pub text: &'a str,
    pub kind: ContentKind,
    pub game_version: &'a str,
    pub loader: Option<Loader>,
    pub categories: &'a [u32],
    pub sort: CatalogSort,
    pub offset: u32,
    pub limit: u32,
}

#[derive(Debug, Clone)]
pub struct SearchResults {
    pub mods: Vec<Mod>,
    pub total: u32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ServerMatch {
    #[serde(flatten)]
    project: Mod,
    #[serde(default)]
    latest_files_indexes: Vec<FileIndex>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FileIndex {
    file_id: u32,
    game_version: String,
    mod_loader: Option<u32>,
    release_type: u8,
}

/// Resolved downloads and the mods their authors require players to get from the CurseForge
/// website.
#[derive(Debug, Clone, Default)]
pub struct InstallPlan {
    pub files: Vec<(u32, ContentKind, RemoteFile)>,
    pub manual: Vec<u32>,
    pub projects: HashMap<u32, Mod>,
}

const MODPACK_CLASS_ID: u32 = 4471;

fn sort_field(sort: CatalogSort) -> u32 {
    match sort {
        CatalogSort::Relevance => 2,
        CatalogSort::Downloads => 6,
        CatalogSort::Newest => 11,
        CatalogSort::Updated => 3,
    }
}

pub(crate) fn class_id(kind: ContentKind) -> u32 {
    match kind {
        ContentKind::Mod => 6,
        ContentKind::ResourcePack => 12,
        ContentKind::ShaderPack => 6552,
        ContentKind::DataPack => 6945,
    }
}

/// Maps `class_id` to a content type. Data packs need a world, so inside modpacks we group them
/// with mods.
pub fn kind_of_class(class_id: u32) -> ContentKind {
    match class_id {
        12 => ContentKind::ResourcePack,
        6552 => ContentKind::ShaderPack,
        _ => ContentKind::Mod,
    }
}

fn loader_type(loader: Loader) -> Option<u32> {
    match loader {
        Loader::Fabric => Some(4),
        Loader::Quilt => Some(5),
        Loader::Forge => Some(1),
        Loader::NeoForge => Some(6),
        Loader::LiteLoader => Some(3),
        _ => None,
    }
}

impl File {
    pub(crate) fn client_only(&self) -> bool {
        let tagged = |name| {
            self.game_versions
                .iter()
                .any(|tag| tag.eq_ignore_ascii_case(name))
        };
        tagged("Client") && !tagged("Server")
    }

    pub(crate) fn sha1(&self) -> Option<&str> {
        self.hashes
            .iter()
            .find(|hash| hash.algo == SHA1_ALGORITHM)
            .map(|hash| hash.value.as_str())
    }

    pub fn remote_file(&self) -> Option<RemoteFile> {
        Some(RemoteFile {
            url: self.download_url.clone()?,
            file_name: self.file_name.clone(),
            sha1: self.sha1()?.to_owned(),
            size: self.file_length,
        })
    }
}

impl CurseForge {
    pub fn new(client: Client, key: Option<&str>) -> Result<Self, InvalidHeaderValue> {
        let mut api_key = key.map(HeaderValue::from_str).transpose()?;
        if let Some(value) = &mut api_key {
            value.set_sensitive(true);
        }
        Ok(Self {
            client,
            api_key,
            endpoint: API_URL.into(),
            files: Arc::default(),
            installs: Arc::default(),
            install_info: Arc::default(),
        })
    }

    #[cfg(test)]
    pub(crate) async fn fixture(files: &[(&str, &[u8])]) -> Self {
        Self {
            endpoint: crate::test_http::serve(files).await,
            ..Self::new(Client::new(), None).unwrap()
        }
    }

    fn get(&self, path: &str) -> RequestBuilder {
        self.request(Method::GET, path)
    }

    fn request(&self, method: Method, path: &str) -> RequestBuilder {
        let request = self
            .client
            .request(method, format!("{}{path}", self.endpoint));
        match &self.api_key {
            Some(key) => request.header("x-api-key", key.clone()),
            None => request,
        }
    }

    pub async fn search(&self, query: &SearchQuery<'_>) -> Result<SearchResults> {
        let response = self.search_class(query, class_id(query.kind)).await?;
        Ok(SearchResults {
            total: response.pagination.map_or(0, |p| p.total_count),
            mods: response.data,
        })
    }

    pub(crate) async fn search_server(
        &self,
        query: &SearchQuery<'_>,
        class: u32,
    ) -> Result<SearchResults> {
        let response: Response<Vec<ServerMatch>> = self.search_class(query, class).await?;
        let loader = query.loader.and_then(loader_type);
        let mut mods = Vec::new();
        let mut ids = Vec::new();
        for item in response.data {
            if item.project.class_id != Some(class) {
                continue;
            }
            if let Some(index) = item.latest_files_indexes.iter().find(|f| {
                f.game_version == query.game_version
                    && f.release_type == 1
                    && f.mod_loader == loader
            }) {
                ids.push(index.file_id);
            }
            mods.push(item.project);
        }
        // Only the file metadata tells us which Fabric mods are client-only. Fetch it once per
        // page.
        if loader.is_some() {
            let excluded: HashSet<_> = self
                .files(&ids)
                .await?
                .iter()
                .filter(|file| file.client_only())
                .map(|file| file.mod_id)
                .collect();
            mods.retain(|project| !excluded.contains(&project.id));
        }
        Ok(SearchResults {
            total: response.pagination.map_or(0, |p| p.total_count),
            mods,
        })
    }

    async fn search_class<T: serde::de::DeserializeOwned>(
        &self,
        query: &SearchQuery<'_>,
        class: u32,
    ) -> Result<Response<Vec<T>>> {
        let mut params = vec![
            ("gameId", MINECRAFT_GAME_ID.to_string()),
            ("classId", class.to_string()),
            ("gameVersion", query.game_version.to_owned()),
            ("searchFilter", query.text.to_owned()),
            ("sortField", sort_field(query.sort).to_string()),
            ("sortOrder", "desc".to_owned()),
            ("index", query.offset.to_string()),
            ("pageSize", query.limit.to_string()),
        ];
        if let Some(loader) = query.loader.filter(|_| query.kind == ContentKind::Mod) {
            let Some(id) = loader_type(loader) else {
                return Ok(Response {
                    data: Vec::new(),
                    pagination: None,
                });
            };
            params.push(("modLoaderType", id.to_string()));
        }
        if !query.categories.is_empty() {
            params.push(("categoryIds", serde_json::to_string(query.categories)?));
        }
        http::catalog_json(&self.client, self.get("/mods/search").query(&params)).await
    }

    /// Searches modpacks across loaders. Packs specify their own loader. An optional game version
    /// narrows the search.
    pub async fn search_modpacks(
        &self,
        text: &str,
        game_version: Option<&str>,
        sort: CatalogSort,
        offset: u32,
        limit: u32,
    ) -> Result<SearchResults> {
        let mut params = vec![
            ("gameId", MINECRAFT_GAME_ID.to_string()),
            ("classId", MODPACK_CLASS_ID.to_string()),
            ("searchFilter", text.to_owned()),
            ("sortField", sort_field(sort).to_string()),
            ("sortOrder", "desc".to_owned()),
            ("index", offset.to_string()),
            ("pageSize", limit.to_string()),
        ];
        if let Some(version) = game_version {
            params.push(("gameVersion", version.to_owned()));
        }
        let response: Response<Vec<Mod>> =
            http::catalog_json(&self.client, self.get("/mods/search").query(&params)).await?;
        Ok(SearchResults {
            total: response
                .pagination
                .map_or(0, |pagination| pagination.total_count),
            mods: response.data,
        })
    }

    /// Finds the newest player-facing file across all game versions.
    pub async fn latest_file(&self, mod_id: u32) -> Result<Option<File>> {
        let response: Response<Vec<File>> = http::catalog_json(
            &self.client,
            self.get(&format!("/mods/{mod_id}/files"))
                .query(&[("pageSize", "20")]),
        )
        .await?;
        Ok(response
            .data
            .into_iter()
            .filter(|file| !file.is_server_pack)
            .max_by(|a, b| a.file_date.cmp(&b.file_date)))
    }

    /// Lists installable modpack files, newest first.
    pub async fn pack_files(&self, mod_id: u32) -> Result<Vec<File>> {
        let response: Response<Vec<File>> = http::catalog_json(
            &self.client,
            self.get(&format!("/mods/{mod_id}/files"))
                .query(&[("pageSize", "50")]),
        )
        .await?;
        let mut files: Vec<File> = response
            .data
            .into_iter()
            .filter(|file| !file.is_server_pack)
            .collect();
        files.sort_by(|a, b| b.file_date.cmp(&a.file_date));
        Ok(files)
    }

    /// Lists files for this game version, newest first. Mods also have to match the loader.
    pub async fn compatible_files(
        &self,
        mod_id: u32,
        game_version: &str,
        loader: Option<Loader>,
    ) -> Result<Vec<File>> {
        let mut params = vec![("gameVersion", game_version.to_owned())];
        if let Some(loader) = loader {
            let Some(id) = loader_type(loader) else {
                return Ok(Vec::new());
            };
            params.push(("modLoaderType", id.to_string()));
        }
        let response: Response<Vec<File>> = http::catalog_json(
            &self.client,
            self.get(&format!("/mods/{mod_id}/files")).query(&params),
        )
        .await?;
        let mut files = response.data;
        // The API returns the newest files first. A mirror may use a different order.
        files.sort_by(|a, b| b.file_date.cmp(&a.file_date));
        Ok(files)
    }

    pub(crate) async fn install_files(
        &self,
        id: u32,
        version: &str,
        loader: Option<Loader>,
    ) -> Result<Vec<File>> {
        self.installs
            .get((id, version.to_owned(), loader), || {
                self.compatible_files(id, version, loader)
            })
            .await
    }

    pub async fn mod_info(&self, mod_id: u32) -> Result<Mod> {
        let response: Response<Mod> =
            http::catalog_json(&self.client, self.get(&format!("/mods/{mod_id}"))).await?;
        Ok(response.data)
    }

    /// Top-level category tags for one kind of project.
    pub async fn categories(&self, kind: ContentKind) -> Result<Vec<Category>> {
        let response: Response<Vec<Category>> = http::catalog_json(
            &self.client,
            self.get("/categories")
                .query(&[("gameId", MINECRAFT_GAME_ID), ("classId", class_id(kind))]),
        )
        .await?;
        Ok(response
            .data
            .into_iter()
            // Skip subcategories like add-ons for a single mod to keep the list manageable.
            .filter(|category| category.parent_category_id == Some(class_id(kind)))
            .collect())
    }

    /// The project's description as HTML.
    pub async fn description(&self, mod_id: u32) -> Result<String> {
        let response: Response<String> = http::catalog_json(
            &self.client,
            self.get(&format!("/mods/{mod_id}/description")),
        )
        .await?;
        Ok(response.data)
    }

    /// A file's changelog as HTML.
    pub async fn changelog(&self, mod_id: u32, file_id: u32) -> Result<String> {
        let response: Response<String> = http::catalog_json(
            &self.client,
            self.get(&format!("/mods/{mod_id}/files/{file_id}/changelog")),
        )
        .await?;
        Ok(response.data)
    }

    /// Looks up mods by ID. Order can change and unknown IDs are omitted.
    pub async fn mods(&self, mod_ids: &[u32]) -> Result<Vec<Mod>> {
        if mod_ids.is_empty() {
            return Ok(Vec::new());
        }
        let response: Response<Vec<Mod>> = http::catalog_json(
            &self.client,
            self.request(Method::POST, "/mods")
                .json(&serde_json::json!({ "modIds": mod_ids })),
        )
        .await?;
        Ok(response.data)
    }

    /// Looks up files by ID. Order can change and unknown IDs are omitted.
    pub async fn files(&self, file_ids: &[u32]) -> Result<Vec<File>> {
        if file_ids.is_empty() {
            return Ok(Vec::new());
        }
        let response: Response<Vec<File>> = http::catalog_json(
            &self.client,
            self.request(Method::POST, "/mods/files")
                .json(&serde_json::json!({ "fileIds": file_ids })),
        )
        .await?;
        Ok(response.data)
    }

    fn file_cache(&self) -> MutexGuard<'_, FileCache> {
        self.files.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn remember_installed(&self, sha1: &str, id: u32) {
        if sha1.len() == 40 && sha1.bytes().all(|b| b.is_ascii_hexdigit()) {
            self.file_cache()
                .installed
                .insert(sha1.to_ascii_lowercase(), id);
        }
    }

    pub(crate) fn installed_id(&self, sha1: &str) -> Option<u32> {
        self.file_cache().installed.get(sha1).copied()
    }

    pub(crate) async fn mod_fingerprint(
        &self,
        game_dir: &Path,
        kind: ContentKind,
        file: &ModFile,
    ) -> Result<u32> {
        if let Some(&known) = self.file_cache().fingerprints.get(&file.sha1) {
            return Ok(known);
        }
        let path = kind.dir(game_dir).join(&file.file_name);
        let print = tokio::task::spawn_blocking(move || {
            std::fs::read(&path)
                .map(fingerprint_owned)
                .map_err(|err| Error::io(path, err))
        })
        .await
        .map_err(|err| Error::io(game_dir, std::io::Error::other(err)))??;
        self.file_cache()
            .fingerprints
            .insert(file.sha1.clone(), print);
        Ok(print)
    }

    /// Cache hits and misses. Leave failed requests uncached so the next lookup can retry.
    pub async fn files_by_fingerprint(
        &self,
        fingerprints: &[u32],
    ) -> Result<HashMap<u32, KnownFile>> {
        let mut unknown: Vec<u32> = {
            let cache = self.file_cache();
            fingerprints
                .iter()
                .copied()
                .filter(|print| !cache.matches.contains_key(print))
                .collect()
        };
        if !unknown.is_empty() {
            unknown.sort_unstable();
            unknown.dedup();
            let response: Response<FingerprintMatches> = http::catalog_json(
                &self.client,
                self.request(Method::POST, &format!("/fingerprints/{MINECRAFT_GAME_ID}"))
                    .json(&serde_json::json!({ "fingerprints": unknown })),
            )
            .await?;
            let mut cache = self.file_cache();
            for print in &unknown {
                cache.matches.entry(*print).or_insert(None);
            }
            for item in response.data.exact_matches {
                let file = item.file;
                if unknown.binary_search(&file.file_fingerprint).is_ok() {
                    cache.matches.insert(
                        file.file_fingerprint,
                        Some(KnownFile {
                            mod_id: file.mod_id,
                            file_id: file.id,
                        }),
                    );
                }
            }
        }

        let cache = self.file_cache();
        Ok(fingerprints
            .iter()
            .filter_map(|print| {
                cache
                    .matches
                    .get(print)
                    .copied()
                    .flatten()
                    .map(|file| (*print, file))
            })
            .collect())
    }

    async fn install_projects(&self, mut ids: Vec<u32>) -> Result<Vec<Mod>> {
        ids.sort_unstable();
        ids.dedup();
        if ids.len() > 16 {
            return self.mods(&ids).await;
        }
        self.install_info
            .get(ids.clone(), || async {
                let mut projects = self.mods(&ids).await?;
                for item in &mut projects {
                    item.screenshots = Vec::new();
                    item.authors = Vec::new();
                    item.summary = String::new();
                }
                Ok(projects)
            })
            .await
    }

    /// Only check another folder if a required dependency uses it.
    pub async fn resolve_install(
        &self,
        mod_ids: &[u32],
        kind: ContentKind,
        game_version: &str,
        loader: Option<Loader>,
        installed: impl IntoIterator<Item = u32>,
        installed_mods: impl Future<Output = Result<HashSet<u32>>>,
    ) -> Result<InstallPlan> {
        let mut seen: HashSet<u32> = installed.into_iter().collect();
        let mut installed_mods = Some(installed_mods);
        let mut existing_mods = HashSet::new();
        let mut level: Vec<u32> = mod_ids.to_vec();
        let mut plan = InstallPlan::default();

        // Look up one level of the dependency tree per batch.
        while !level.is_empty() {
            level.retain(|id| seen.insert(*id));
            if level.is_empty() {
                break;
            }
            let dependencies = !plan.files.is_empty() || !plan.manual.is_empty();
            if dependencies {
                let mut ids = level.clone();
                if plan.projects.is_empty() {
                    ids.extend_from_slice(mod_ids);
                }
                let info = self.install_projects(ids).await?;
                plan.projects.extend(info.into_iter().map(|p| (p.id, p)));
            }
            let mut targets = Vec::new();
            for id in level.drain(..) {
                let target = if dependencies {
                    let class = plan.projects.get(&id).and_then(|p| p.class_id);
                    let Some(target) = ContentKind::ALL
                        .into_iter()
                        .find(|k| Some(class_id(*k)) == class)
                    else {
                        continue;
                    };
                    target
                } else {
                    kind
                };
                if target == ContentKind::DataPack && kind != ContentKind::DataPack {
                    continue; // No world was selected.
                }
                if target == ContentKind::Mod && kind != ContentKind::Mod {
                    if loader.is_none() {
                        continue;
                    }
                    if let Some(inventory) = installed_mods.take() {
                        existing_mods = inventory.await?;
                    }
                    if existing_mods.contains(&id) {
                        continue;
                    }
                }
                targets.push((id, target));
            }
            let found: Vec<_> = stream::iter(targets)
                .map(|(id, target)| async move {
                    let filter = loader.filter(|_| target == ContentKind::Mod);
                    let files = self.install_files(id, game_version, filter).await?;
                    Ok::<_, crate::Error>(
                        files
                            .into_iter()
                            .find(|f| {
                                f.mod_id == id
                                    && target.state(Path::new(&f.file_name)) == Some(true)
                            })
                            .map(|file| (id, target, file)),
                    )
                })
                .buffered(RESOLVE_CONCURRENCY)
                .try_collect()
                .await?;
            for (id, target, file) in found.into_iter().flatten() {
                level.extend(
                    file.dependencies
                        .iter()
                        .filter(|dependency| dependency.relation_type == REQUIRED_DEPENDENCY)
                        .map(|dependency| dependency.mod_id),
                );
                match file.remote_file() {
                    Some(remote) => plan.files.push((id, target, remote)),
                    None => plan.manual.push(id),
                }
            }
        }
        if !plan.manual.is_empty() && plan.projects.is_empty() {
            let info = self
                .install_projects(mod_ids.to_vec())
                .await
                .unwrap_or_default();
            plan.projects.extend(info.into_iter().map(|p| (p.id, p)));
        }
        Ok(plan)
    }
}

/// CurseForge fingerprints use 32-bit `MurmurHash2` with seed 1 after stripping whitespace bytes.
pub fn fingerprint(bytes: &[u8]) -> u32 {
    fingerprint_owned(bytes.to_vec())
}

pub(crate) fn fingerprint_owned(mut data: Vec<u8>) -> u32 {
    const M: u32 = 0x5bd1_e995;

    data.retain(|byte| !matches!(byte, b'\t' | b'\n' | b'\r' | b' '));
    let mut hash = 1 ^ u32::try_from(data.len()).unwrap_or(u32::MAX);

    let (chunks, rest) = data.as_chunks::<4>();
    for chunk in chunks {
        let mut k = u32::from_le_bytes(*chunk);
        k = k.wrapping_mul(M);
        k ^= k >> 24;
        k = k.wrapping_mul(M);
        hash = hash.wrapping_mul(M) ^ k;
    }

    if rest.len() >= 3 {
        hash ^= u32::from(rest[2]) << 16;
    }
    if rest.len() >= 2 {
        hash ^= u32::from(rest[1]) << 8;
    }
    if let Some(&first) = rest.first() {
        hash ^= u32::from(first);
        hash = hash.wrapping_mul(M);
    }

    hash ^= hash >> 13;
    hash = hash.wrapping_mul(M);
    hash ^ (hash >> 15)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_missing_loader_filter_does_not_return_unrelated_mods() {
        let client = Client::builder()
            .proxy(reqwest::Proxy::all("http://127.0.0.1:1").unwrap())
            .build()
            .unwrap();
        let api = CurseForge::new(client, None).unwrap();
        assert_eq!(loader_type(Loader::LiteLoader), Some(3));
        for loader in [
            Loader::LegacyFabric,
            Loader::Ornithe,
            Loader::OrnitheQuilt,
            Loader::ModLoader,
            Loader::Rift,
        ] {
            let query = SearchQuery {
                text: "map",
                kind: ContentKind::Mod,
                game_version: "1.8.9",
                loader: Some(loader),
                categories: &[],
                sort: CatalogSort::Relevance,
                offset: 0,
                limit: 10,
            };
            let results = api.search(&query).await.unwrap();
            assert!(results.mods.is_empty());
            assert_eq!(results.total, 0);
            let files = api
                .compatible_files(1, "1.8.9", Some(loader))
                .await
                .unwrap();
            assert!(files.is_empty());
        }
    }

    #[tokio::test]
    async fn a_curseforge_pack_requests_its_mod_with_the_instances_loader_only_once() {
        let project = |id: u32, name: &str, class: u32| {
            serde_json::json!({
                "id": id, "classId": class, "name": name, "slug": name,
                "downloadCount": 1, "summary": "", "links": {"websiteUrl": ""}
            })
        };
        let metadata = serde_json::json!({"data": [
            project(12, "Pack", 12), project(42, "Mod", 6), project(90, "World", 6945)
        ]})
        .to_string();
        let file = |id: u32, name: &str, required: &[u32]| {
            serde_json::json!({"data": [{
                "id": id, "modId": id, "fileName": name, "fileLength": 42,
                "downloadUrl": format!("https://example.org/{name}"),
                "hashes": [{"algo": 1, "value": format!("{id:040x}")}],
                "dependencies": required.iter().map(|id| serde_json::json!({
                    "modId": id, "relationType": REQUIRED_DEPENDENCY
                })).collect::<Vec<_>>()
            }]})
            .to_string()
        };
        let api = CurseForge::fixture(&[
            (
                "/mods/12/files?gameVersion=1.21.4",
                file(12, "pack.zip", &[42, 42, 90]).as_bytes(),
            ),
            ("/mods", metadata.as_bytes()),
            (
                "/mods/42/files?gameVersion=1.21.4&modLoaderType=4",
                file(42, "mod.jar", &[12]).as_bytes(),
            ),
            (
                "/mods/9/files?gameVersion=1.21.4",
                file(9, "plain.zip", &[]).as_bytes(),
            ),
        ])
        .await;
        let pack = ContentKind::ResourcePack;
        let resolve = |mods: Vec<u32>, loader| {
            api.resolve_install(&[12], pack, "1.21.4", loader, [], async move {
                Ok(mods.into_iter().collect())
            })
        };
        let plan = resolve(vec![], Some(Loader::Fabric)).await.unwrap();
        assert_eq!(plan.files.len(), 2);
        assert_eq!(plan.files[0].1, pack);
        assert_eq!(plan.files[1].1, ContentKind::Mod);
        assert_eq!(plan.files[1].2.file_name, "mod.jar");
        assert_eq!(plan.projects[&42].name, "Mod");
        for plan in [
            resolve(vec![42], Some(Loader::Fabric)).await.unwrap(),
            resolve(vec![], None).await.unwrap(),
        ] {
            assert_eq!(plan.files.len(), 1);
            assert_eq!(plan.files[0].0, 12);
        }
        let standalone = api
            .resolve_install(&[9], pack, "1.21.4", Some(Loader::Fabric), [], async {
                panic!("a plain pack must not inspect the mods directory")
            })
            .await
            .unwrap();
        assert_eq!(standalone.files.len(), 1);
        assert!(standalone.projects.is_empty());
    }

    #[tokio::test]
    async fn repeated_files_keep_their_match_in_the_cache() {
        let api = CurseForge::fixture(&[(
            "/fingerprints/432",
            br#"{
            "data":{"exactMatches":[{"file":{"id":12,"modId":43,"fileFingerprint":325}}]}
        }"#,
        )])
        .await;
        let expected = HashMap::from([(
            325,
            KnownFile {
                mod_id: 43,
                file_id: 12,
            },
        )]);
        assert_eq!(
            api.files_by_fingerprint(&[325, 777, 325]).await.unwrap(),
            expected
        );
        let mut cached = api.clone();
        cached.endpoint.clear();
        assert_eq!(
            cached.files_by_fingerprint(&[325, 777]).await.unwrap(),
            expected
        );
        let empty = CurseForge::fixture(&[]).await;
        assert!(empty.files_by_fingerprint(&[325]).await.is_err());
        assert!(empty.file_cache().matches.is_empty());
    }

    #[test]
    fn api_key_is_redacted_in_debug_output() {
        let fixture = "fixture-only";
        let api = CurseForge::new(Client::new(), Some(fixture)).unwrap();
        let request = api.get("/categories").build().unwrap();
        let key = &request.headers()["x-api-key"];
        assert_eq!(key, fixture);
        assert!(key.is_sensitive());
        assert!(!format!("{api:?} {request:?}").contains(fixture));
    }

    #[test]
    fn invalid_api_key_cannot_create_a_request() {
        assert!(CurseForge::new(Client::new(), Some("malformed\nkey")).is_err());
        let api = CurseForge::new(Client::new(), None).unwrap();
        let request = api.get("/categories").build().unwrap();
        assert!(!request.headers().contains_key("x-api-key"));
    }

    #[test]
    fn files_without_a_download_url_need_the_website() {
        let file: File = serde_json::from_str(
            r#"{
                "id": 1, "modId": 2, "fileName": "a.jar", "downloadUrl": null, "fileLength": 3,
                "hashes": [{ "value": "md5", "algo": 2 }, { "value": "abc", "algo": 1 }],
                "dependencies": [{ "modId": 4, "relationType": 3 }]
            }"#,
        )
        .unwrap();

        assert_eq!(file.sha1(), Some("abc"));
        assert!(file.remote_file().is_none());
    }

    #[test]
    fn fingerprint_ignores_whitespace() {
        assert_eq!(fingerprint(b"hello world\r\n"), fingerprint(b"helloworld"));
        assert_ne!(fingerprint(b"helloworld"), fingerprint(b"helloworle"));
    }
}
