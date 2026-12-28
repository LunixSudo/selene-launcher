use std::collections::{HashMap, HashSet};
use std::hash::BuildHasher;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use futures_util::{StreamExt, TryStreamExt, stream};
use jiff::Timestamp;
use reqwest::Client;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::loader::Loader;
use crate::mods::{CatalogSort, ContentKind, RemoteFile};
use crate::{Result, http};

const API_URL: &str = "https://api.modrinth.com/v2";
const RESOLVE_CONCURRENCY: usize = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProjectType {
    Mod,
    Resourcepack,
    Shader,
    Datapack,
    Modpack,
}

/// Minecraft version and Modrinth loader tags a compatible file must match.
#[derive(Debug, Clone, Copy)]
pub struct Target<'a> {
    pub game_version: &'a str,
    pub loaders: &'static [&'static str],
}

impl<'a> Target<'a> {
    pub fn new(kind: ContentKind, game_version: &'a str, loader: Option<Loader>) -> Self {
        let loaders: &'static [&'static str] = match (kind, loader) {
            (ContentKind::Mod, Some(Loader::Fabric)) => &["fabric"],
            // Quilt can also load Fabric mods.
            (ContentKind::Mod, Some(Loader::Quilt)) => &["quilt", "fabric"],
            (ContentKind::Mod, Some(Loader::Forge)) => &["forge"],
            // NeoForge for 1.20.1 still loads Forge mods.
            (ContentKind::Mod, Some(Loader::NeoForge)) if game_version == "1.20.1" => {
                &["neoforge", "forge"]
            }
            (ContentKind::Mod, Some(Loader::NeoForge)) => &["neoforge"],
            (ContentKind::Mod, Some(Loader::LegacyFabric)) => &["legacy-fabric"],
            (ContentKind::Mod, Some(Loader::Ornithe | Loader::OrnitheQuilt)) => &["ornithe"],
            (ContentKind::Mod, Some(Loader::LiteLoader)) => &["liteloader"],
            (ContentKind::Mod, Some(Loader::Rift)) => &["rift"],
            (ContentKind::Mod, Some(Loader::ModLoader)) => &["modloader"],
            (ContentKind::Mod, None) => &[],
            (ContentKind::ResourcePack, _) => &["minecraft"],
            // Iris runs nearly every pack made for OptiFine.
            (ContentKind::ShaderPack, _) => &["iris", "optifine"],
            (ContentKind::DataPack, _) => &["datapack"],
        };
        Self {
            game_version,
            loaders,
        }
    }

    /// Whether `version` was published for this game version and loader.
    pub fn accepts(&self, version: &Version) -> bool {
        version
            .game_versions
            .iter()
            .any(|game_version| game_version == self.game_version)
            && (self.loaders.is_empty()
                || version
                    .loaders
                    .iter()
                    .any(|loader| self.loaders.contains(&loader.as_str())))
    }
}

#[derive(Debug, Clone)]
pub struct SearchQuery<'a> {
    pub text: &'a str,
    pub kind: ContentKind,
    pub target: Target<'a>,
    /// Every one of these must match.
    pub categories: &'a [String],
    pub sort: CatalogSort,
    pub offset: u32,
    pub limit: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Category {
    pub name: String,
    pub project_type: String,
    pub header: String,
}

/// Markdown description and screenshots for the project page.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectDetails {
    pub id: String,
    pub slug: String,
    pub title: String,
    pub description: String,
    pub body: String,
    pub icon_url: Option<String>,
    pub downloads: u64,
    #[serde(default)]
    pub gallery: Vec<GalleryImage>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GalleryImage {
    pub url: String,
    pub title: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchResults {
    pub hits: Vec<SearchHit>,
    pub total_hits: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchHit {
    pub project_id: String,
    pub slug: String,
    pub title: String,
    pub description: String,
    pub author: String,
    pub icon_url: Option<String>,
    pub downloads: u64,
    #[serde(default)]
    pub display_categories: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Project {
    pub id: String,
    pub slug: String,
    pub title: String,
    pub description: String,
    pub icon_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Version {
    pub id: String,
    pub project_id: String,
    pub name: String,
    pub version_number: String,
    pub version_type: String,
    #[serde(default)]
    pub changelog: Option<String>,
    #[serde(default)]
    pub date_published: Option<Timestamp>,
    pub files: Vec<VersionFile>,
    #[serde(default)]
    pub dependencies: Vec<Dependency>,
    #[serde(default)]
    pub game_versions: Vec<String>,
    #[serde(default)]
    pub loaders: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VersionFile {
    pub url: String,
    pub filename: String,
    pub primary: bool,
    pub size: u64,
    pub hashes: FileHashes,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileHashes {
    pub sha1: String,
    pub sha512: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Dependency {
    pub project_id: Option<String>,
    pub version_id: Option<String>,
    pub dependency_type: DependencyType,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DependencyType {
    Required,
    Optional,
    Incompatible,
    Embedded,
}

impl ProjectType {
    fn as_str(self) -> &'static str {
        match self {
            Self::Mod => "mod",
            Self::Resourcepack => "resourcepack",
            Self::Shader => "shader",
            Self::Datapack => "datapack",
            Self::Modpack => "modpack",
        }
    }
}

impl From<ContentKind> for ProjectType {
    fn from(kind: ContentKind) -> Self {
        match kind {
            ContentKind::Mod => Self::Mod,
            ContentKind::ResourcePack => Self::Resourcepack,
            ContentKind::ShaderPack => Self::Shader,
            ContentKind::DataPack => Self::Datapack,
        }
    }
}

impl Version {
    /// Uses the author's primary download or the first file if none is marked.
    pub fn primary_file(&self) -> Option<&VersionFile> {
        self.files
            .iter()
            .find(|file| file.primary)
            .or_else(|| self.files.first())
    }

    pub fn remote_file(&self) -> Option<RemoteFile> {
        self.primary_file().map(|file| RemoteFile {
            url: file.url.clone(),
            file_name: file.filename.clone(),
            sha1: file.hashes.sha1.clone(),
            size: file.size,
        })
    }
}

pub async fn search(client: &Client, query: &SearchQuery<'_>) -> Result<SearchResults> {
    let project_type = ProjectType::from(query.kind);
    let types = vec![format!("project_type:{}", project_type.as_str())];
    search_filtered(client, query, vec![types]).await
}

pub(crate) async fn search_server(
    client: &Client,
    query: &SearchQuery<'_>,
) -> Result<SearchResults> {
    let mut types = vec!["project_type:mod".to_owned()];
    if query.target.loaders.contains(&"paper") {
        types.push("project_type:plugin".to_owned());
    }
    let sides = vec![
        "server_side:required".to_owned(),
        "server_side:optional".to_owned(),
    ];
    search_filtered(client, query, vec![types, sides]).await
}

async fn search_filtered(
    client: &Client,
    query: &SearchQuery<'_>,
    mut facets: Vec<Vec<String>>,
) -> Result<SearchResults> {
    facets.push(vec![format!("versions:{}", query.target.game_version)]);
    // All resource packs carry the `minecraft` tag, so this filter would match every pack.
    if query.kind != ContentKind::ResourcePack && !query.target.loaders.is_empty() {
        facets.push(
            query
                .target
                .loaders
                .iter()
                .map(|name| format!("categories:{name}"))
                .collect(),
        );
    }
    for category in query.categories {
        facets.push(vec![format!("categories:{category}")]);
    }
    let index = sort_index(query.sort);

    http::catalog_json(
        client,
        client.get(format!("{API_URL}/search")).query(&[
            ("query", query.text),
            ("facets", &serde_json::to_string(&facets)?),
            ("index", index),
            ("offset", &query.offset.to_string()),
            ("limit", &query.limit.to_string()),
        ]),
    )
    .await
}

/// Lists modpacks across all game versions and loaders. Each pack specifies its own.
pub async fn search_modpacks(
    client: &Client,
    text: &str,
    game_version: Option<&str>,
    sort: CatalogSort,
    offset: u32,
    limit: u32,
) -> Result<SearchResults> {
    let mut facets = vec![vec![format!(
        "project_type:{}",
        ProjectType::Modpack.as_str()
    )]];
    if let Some(version) = game_version {
        facets.push(vec![format!("versions:{version}")]);
    }
    http::catalog_json(
        client,
        client.get(format!("{API_URL}/search")).query(&[
            ("query", text),
            ("facets", &serde_json::to_string(&facets)?),
            ("index", sort_index(sort)),
            ("offset", &offset.to_string()),
            ("limit", &limit.to_string()),
        ]),
    )
    .await
}

fn sort_index(sort: CatalogSort) -> &'static str {
    match sort {
        CatalogSort::Relevance => "relevance",
        CatalogSort::Downloads => "downloads",
        CatalogSort::Newest => "newest",
        CatalogSort::Updated => "updated",
    }
}

/// Lists project versions compatible with this target, newest first.
pub async fn compatible_versions(
    client: &Client,
    project_id: &str,
    target: Target<'_>,
) -> Result<Vec<Version>> {
    let mut query = vec![(
        "game_versions",
        serde_json::to_string(&[target.game_version])?,
    )];
    if !target.loaders.is_empty() {
        query.push(("loaders", serde_json::to_string(target.loaders)?));
    }
    let mut versions: Vec<Version> = http::catalog_json(
        client,
        client
            .get(format!("{API_URL}/project/{project_id}/version"))
            .query(&query),
    )
    .await?;
    newest_first(&mut versions);
    Ok(versions)
}

/// Read-ahead and installation briefly share catalog metadata. Both check the latest local files
/// and the instance's game version and loader.
pub(crate) async fn install_versions(
    client: &Client,
    project: &str,
    target: Target<'_>,
) -> Result<Vec<Version>> {
    type Key = (String, String, &'static [&'static str]);
    static VERSIONS: LazyLock<http::CatalogMemo<Key, Vec<Version>>> =
        LazyLock::new(Default::default);
    let key = (
        project.to_owned(),
        target.game_version.to_owned(),
        target.loaders,
    );
    VERSIONS
        .get(key, || async {
            let mut versions = compatible_versions(client, project, target).await?;
            versions.retain(|v| target.accepts(v));
            // Leave release notes out of the installation plan.
            for version in &mut versions {
                version.changelog = None;
            }
            Ok(versions)
        })
        .await
}

/// Lists all versions, newest first, so players can pick an older build.
pub async fn all_versions(client: &Client, project_id: &str) -> Result<Vec<Version>> {
    let mut versions: Vec<Version> = http::catalog_json(
        client,
        client.get(format!("{API_URL}/project/{project_id}/version")),
    )
    .await?;
    newest_first(&mut versions);
    Ok(versions)
}

pub async fn project(client: &Client, id: &str) -> Result<ProjectDetails> {
    project_info(client, id).await
}

pub(crate) async fn project_info<T: DeserializeOwned>(client: &Client, id: &str) -> Result<T> {
    http::catalog_json(client, client.get(format!("{API_URL}/project/{id}"))).await
}

/// Category tags for this content type, excluding resolution and performance tags.
pub async fn categories(client: &Client, kind: ContentKind) -> Result<Vec<Category>> {
    // Data packs share their tags with mods.
    let project_type = match kind {
        ContentKind::DataPack => ProjectType::Mod,
        kind => ProjectType::from(kind),
    }
    .as_str();
    let categories: Vec<Category> =
        http::catalog_json(client, client.get(format!("{API_URL}/tag/category"))).await?;
    Ok(categories
        .into_iter()
        .filter(|category| category.project_type == project_type && category.header == "categories")
        .collect())
}

pub async fn version(client: &Client, version_id: &str) -> Result<Version> {
    http::catalog_json(
        client,
        client.get(format!("{API_URL}/version/{version_id}")),
    )
    .await
}

pub async fn projects(client: &Client, ids: &[String]) -> Result<Vec<Project>> {
    static LABELS: LazyLock<http::CatalogMemo<String, Vec<Project>>> =
        LazyLock::new(Default::default);
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let query = serde_json::to_string(ids)?;
    let request = || {
        http::catalog_json(
            client,
            client
                .get(format!("{API_URL}/projects"))
                .query(&[("ids", &query)]),
        )
    };
    // The dependency prompt and installed list often need the same few names. Reuse those names
    // without duplicating every project description in the instance.
    if ids.len() > 16 {
        return request().await;
    }
    LABELS.get(query.clone(), request).await
}

// A successful lookup can return no match. Leave the hash out if the request itself failed.
static KNOWN_VERSIONS: LazyLock<Mutex<HashMap<String, Option<Version>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// Reuse the catalog record only for the verified primary file. Never apply it to other files in
/// the release or cache an uncommitted preview.
pub(crate) fn remember_installed(versions: Vec<Version>) {
    if versions.is_empty() {
        return;
    }
    let mut known = KNOWN_VERSIONS
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    for version in versions {
        if let Some(file) = version.primary_file() {
            let hash = &file.hashes.sha1;
            if hash.len() == 40 && hash.bytes().all(|b| b.is_ascii_hexdigit()) {
                known.insert(hash.to_ascii_lowercase(), Some(version));
            }
        }
    }
}

fn lookup_versions(sha1s: &[String]) -> (HashMap<String, Version>, Vec<&String>) {
    let known = KNOWN_VERSIONS
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let mut versions = HashMap::new();
    let mut missing = Vec::new();
    for sha1 in sha1s {
        match known.get(sha1) {
            Some(Some(version)) => {
                versions.insert(sha1.clone(), version.clone());
            }
            Some(None) => {}
            None => missing.push(sha1),
        }
    }
    (versions, missing)
}

pub(crate) fn cached_versions(sha1s: &[String]) -> Option<HashMap<String, Version>> {
    let (versions, missing) = lookup_versions(sha1s);
    missing.is_empty().then_some(versions)
}

/// Looks up files by SHA-1 so the catalog also recognizes mods installed by hand.
pub async fn versions_by_hash(
    client: &Client,
    sha1s: &[String],
) -> Result<HashMap<String, Version>> {
    identify_versions(sha1s, |unknown| async move {
        http::catalog_json(
            client,
            client
                .post(format!("{API_URL}/version_files"))
                .json(&json!({ "hashes": &*unknown, "algorithm": "sha1" })),
        )
        .await
    })
    .await
}

// Several restored jobs can inspect the same instance before the cache fills. Share only identical
// sorted lookups. Always read the current files.
async fn identify_versions<F: Future<Output = Result<HashMap<String, Version>>>>(
    sha1s: &[String],
    fetch: impl FnOnce(Arc<[String]>) -> F,
) -> Result<HashMap<String, Version>> {
    static LOOKUPS: LazyLock<http::CatalogMemo<Arc<[String]>, ()>> =
        LazyLock::new(Default::default);
    let (mut versions, mut unknown) = lookup_versions(sha1s);
    if unknown.is_empty() {
        return Ok(versions);
    }
    unknown.sort_unstable();
    unknown.dedup();
    let hashes: Arc<[String]> = unknown.into_iter().cloned().collect();
    LOOKUPS
        .get(hashes.clone(), || async {
            let mut found = fetch(hashes.clone()).await?;
            let mut known = KNOWN_VERSIONS
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            for hash in &*hashes {
                // Another install may have verified this file already.
                known
                    .entry(hash.clone())
                    .or_insert_with(|| found.remove(hash));
            }
            Ok(())
        })
        .await?;
    versions.extend(lookup_versions(&hashes).0);
    Ok(versions)
}

/// Finds the newest compatible version by file SHA-1. `current` holds the installed versions. Stay
/// on the same release channel or move to a more stable one. A release must never switch to an
/// alpha.
pub async fn updates_by_hash<S: BuildHasher>(
    client: &Client,
    current: &HashMap<String, Version, S>,
    target: Target<'_>,
) -> Result<HashMap<String, Version>> {
    let mut by_channel: HashMap<&[&str], Vec<&String>> = HashMap::new();
    for (sha1, version) in current {
        by_channel
            .entry(stable_as(&version.version_type))
            .or_default()
            .push(sha1);
    }
    let mut updates = HashMap::new();
    for (channels, sha1s) in by_channel {
        let found: HashMap<String, Version> = http::catalog_json(
            client,
            client
                .post(format!("{API_URL}/version_files/update"))
                .json(&json!({
                    "hashes": sha1s,
                    "algorithm": "sha1",
                    "loaders": target.loaders,
                    "game_versions": [target.game_version],
                    "version_types": channels,
                })),
        )
        .await?;
        updates.extend(found);
    }
    Ok(updates)
}

/// The API lists newest first. The mirror doesn't guarantee an order.
fn newest_first(versions: &mut [Version]) {
    versions.sort_by_key(|version| std::cmp::Reverse(version.date_published));
}

/// Channels at least as stable as `version_type`.
fn stable_as(version_type: &str) -> &'static [&'static str] {
    match version_type {
        "alpha" => &["release", "beta", "alpha"],
        "beta" => &["release", "beta"],
        _ => &["release"],
    }
}

#[derive(Default)]
pub struct InstallPlan {
    pub versions: Vec<(ContentKind, Version)>,
    pub titles: HashMap<String, String>,
    pub already_present: bool,
}

/// Lists requested projects first, then their required dependencies. Each entry has a content type
/// and a version for the instance. A resource pack can depend on a mod, so `target_for` picks a
/// target for each type and returns `None` for unsupported types. Use the pinned dependency version
/// if it fits. Skip a dependency if no version fits and keep installing the rest.
pub async fn resolve_install<'a>(
    client: &Client,
    project_ids: &[String],
    kind: ContentKind,
    target_for: impl Fn(ContentKind) -> Option<Target<'a>>,
    present: HashMap<String, Version, impl BuildHasher>,
    installed_mods: impl Future<Output = Result<HashSet<String>>>,
) -> Result<InstallPlan> {
    let mut seen = HashSet::new();
    let mut related = (kind != ContentKind::Mod).then_some(installed_mods);
    // “Install missing” on the pack tab can request a mod directly. Check the instance's mods
    // before looking it up.
    let mut installed = HashSet::new();
    if related.is_some()
        && present.values().flat_map(|v| &v.dependencies).any(|d| {
            d.dependency_type == DependencyType::Required
                && d.project_id
                    .as_ref()
                    .is_some_and(|id| project_ids.contains(id))
        })
        && let Some(inventory) = related.take()
    {
        installed.extend(inventory.await?);
    }
    installed.extend(present.into_values().map(|v| v.project_id));
    let mut level: Vec<(String, Option<String>)> =
        project_ids.iter().map(|id| (id.clone(), None)).collect();
    let mut plan = InstallPlan::default();

    // Look up one level of the dependency tree per batch.
    while !level.is_empty() {
        level.retain(|(project, _)| !installed.contains(project) && seen.insert(project.clone()));
        if level.is_empty() {
            break;
        }
        // Only the confirmation dialog needs catalog names. Fetch them alongside the next level and
        // use the exact release name if a label takes too long.
        let mut ids = Vec::new();
        if !plan.versions.is_empty() {
            if plan.titles.is_empty() {
                ids.extend_from_slice(project_ids);
            }
            ids.extend(level.iter().map(|(id, _)| id.clone()));
            ids.sort();
            ids.dedup();
        }
        let versions = stream::iter(level.drain(..))
            .map(|(project, pinned)| resolve_one(client, project, pinned, kind, &target_for))
            .buffered(RESOLVE_CONCURRENCY)
            .try_collect::<Vec<_>>();
        let names = tokio::time::timeout(std::time::Duration::from_secs(1), projects(client, &ids));
        let (found, labels) = tokio::join!(versions, names);
        if let Ok(Ok(projects)) = labels {
            plan.titles
                .extend(projects.into_iter().map(|p| (p.id, p.title)));
        }
        let found = found?;
        // Skip hashing unrelated JARs when installing a standalone pack. A missing dependency
        // requested from the pack tab can still be a mod.
        if related.is_some()
            && found.iter().flatten().any(|(target, version)| {
                *target == ContentKind::Mod
                    || version
                        .dependencies
                        .iter()
                        .any(|d| d.dependency_type == DependencyType::Required)
            })
            && let Some(inventory) = related.take()
        {
            installed.extend(inventory.await?);
        }
        for (found_kind, version) in found.into_iter().flatten() {
            if installed.contains(&version.project_id) {
                continue;
            }
            level.extend(
                version
                    .dependencies
                    .iter()
                    .filter(|dependency| dependency.dependency_type == DependencyType::Required)
                    .filter_map(|dependency| {
                        Some((
                            dependency.project_id.clone()?,
                            dependency.version_id.clone(),
                        ))
                    }),
            );
            plan.versions.push((found_kind, version));
        }
    }
    plan.already_present = project_ids.iter().all(|id| installed.contains(id));
    Ok(plan)
}

async fn resolve_one<'a>(
    client: &Client,
    project: String,
    pinned: Option<String>,
    kind: ContentKind,
    target_for: &impl Fn(ContentKind) -> Option<Target<'a>>,
) -> Result<Option<(ContentKind, Version)>> {
    if let Some(version_id) = pinned {
        static PINS: LazyLock<http::CatalogMemo<String, Version>> = LazyLock::new(Default::default);
        let version = PINS
            .get(version_id.clone(), || version(client, &version_id))
            .await?;
        let pinned_kind = kind_of(&version, kind);
        // A pin for another game version or loader won't run here.
        if version.project_id == project
            && version.id == version_id
            && target_for(pinned_kind).is_some_and(|target| target.accepts(&version))
        {
            return Ok(Some((pinned_kind, version)));
        }
    }
    newest_for_kind(client, &project, kind, target_for).await
}

/// Try the requested content type first, then accept a compatible dependency of another type.
async fn newest_for_kind<'a>(
    client: &Client,
    project_id: &str,
    kind: ContentKind,
    target_for: &impl Fn(ContentKind) -> Option<Target<'a>>,
) -> Result<Option<(ContentKind, Version)>> {
    let Some(target) = target_for(kind) else {
        return Ok(None);
    };
    // A player can select a mod that a resource pack also needs. Share the response for that game
    // version and check the loader locally.
    let any = Target {
        game_version: target.game_version,
        loaders: &[],
    };
    let candidates = install_versions(client, project_id, any).await?;
    Ok(select_version(candidates, kind, target, target_for))
}

fn select_version<'a>(
    mut candidates: Vec<Version>,
    kind: ContentKind,
    target: Target<'_>,
    target_for: &impl Fn(ContentKind) -> Option<Target<'a>>,
) -> Option<(ContentKind, Version)> {
    if let Some(index) = candidates.iter().position(|v| target.accepts(v)) {
        return Some((kind, candidates.swap_remove(index)));
    }
    candidates.into_iter().find_map(|v| {
        let found = kind_of(&v, kind);
        target_for(found)
            .filter(|t| t.accepts(&v))
            .map(|_| (found, v))
    })
}

/// Read the dependency's content type from its loader tags.
fn kind_of(version: &Version, fallback: ContentKind) -> ContentKind {
    let has = |tag: &str| version.loaders.iter().any(|loader| loader == tag);
    if has("minecraft") {
        ContentKind::ResourcePack
    } else if has("iris") || has("optifine") || has("canvas") {
        ContentKind::ShaderPack
    } else if has("datapack") {
        ContentKind::DataPack
    } else if version.loaders.is_empty() {
        fallback
    } else {
        ContentKind::Mod
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn concurrent_inventory_reads_share_the_same_cold_batch_and_retry_errors() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let hashes = ["cold-a".to_owned(), "cold-b".to_owned()];
        let again = [hashes[1].clone(), hashes[0].clone(), hashes[0].clone()];
        let calls = AtomicUsize::new(0);
        let fetch = |keys: Arc<[String]>| {
            let calls = &calls;
            let hashes = &hashes;
            async move {
                assert_eq!(&*keys, hashes);
                calls.fetch_add(1, Ordering::Relaxed);
                tokio::task::yield_now().await;
                let file = serde_json::from_value(json!({
                    "id": "cold-version", "project_id": "cold-project", "name": "Mod",
                    "version_number": "1", "version_type": "release", "files": []
                }))
                .unwrap();
                Ok(HashMap::from([(hashes[0].clone(), file)]))
            }
        };
        assert!(
            identify_versions(&hashes, |_| async {
                Err(crate::Error::NoCompatibleVersion)
            })
            .await
            .is_err()
        );
        let (first, second) = tokio::join!(
            identify_versions(&hashes, fetch),
            identify_versions(&again, fetch),
        );
        for result in [first, second] {
            let found = result.unwrap();
            assert_eq!(found.len(), 1);
            assert_eq!(found[&hashes[0]].id, "cold-version");
        }
        assert_eq!(calls.load(Ordering::Relaxed), 1);
        assert!(cached_versions(&hashes).is_some());
        let mut known = KNOWN_VERSIONS.lock().unwrap();
        for hash in hashes {
            known.remove(&hash);
        }
    }

    #[test]
    fn cached_lookups_distinguish_unlisted_files_from_incomplete_results() {
        let version: Version = serde_json::from_value(json!({
            "id": "test-version", "project_id": "project", "name": "Mod",
            "version_number": "1", "version_type": "release", "files": []
        }))
        .unwrap();
        let listed = String::from("test-listed");
        let unlisted = String::from("test-unlisted");
        let missing = String::from("test-missing");
        {
            let mut known = KNOWN_VERSIONS.lock().unwrap();
            known.insert(listed.clone(), Some(version));
            known.insert(unlisted.clone(), None);
        }
        let files = [listed.clone(), unlisted.clone(), listed.clone()];
        let matches = cached_versions(&files).unwrap();
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[&listed].id, "test-version");
        assert!(cached_versions(&[unlisted.clone(), missing]).is_none());
        let mut known = KNOWN_VERSIONS.lock().unwrap();
        known.remove(&listed);
        known.remove(&unlisted);
    }

    #[test]
    fn updates_never_get_less_stable() {
        assert_eq!(stable_as("release"), ["release"]);
        assert_eq!(stable_as("beta"), ["release", "beta"]);
        assert!(stable_as("alpha").contains(&"alpha"));
    }

    #[test]
    fn parses_versions() {
        let version: Version = serde_json::from_str(
            r#"{
                "id": "AQpu5aS1", "project_id": "AANobbMI", "name": "Sodium 0.7.0",
                "version_number": "mc1.21.9-0.7.0-fabric", "version_type": "release",
                "files": [
                    { "url": "https://cdn.modrinth.com/a.jar", "filename": "a.jar", "primary": false,
                      "size": 1, "hashes": { "sha1": "aa", "sha512": "bb" } },
                    { "url": "https://cdn.modrinth.com/b.jar", "filename": "b.jar", "primary": true,
                      "size": 2, "hashes": { "sha1": "cc", "sha512": "dd" } }
                ],
                "dependencies": [
                    { "project_id": "P7dR8mSH", "version_id": null, "dependency_type": "required" }
                ],
                "game_versions": ["1.21.9", "1.21.10"], "loaders": ["fabric"]
            }"#,
        )
        .unwrap();

        assert_eq!(version.primary_file().unwrap().filename, "b.jar");
        assert_eq!(
            version.dependencies[0].dependency_type,
            DependencyType::Required
        );
        let target = |game_version, loader| Target::new(ContentKind::Mod, game_version, loader);
        assert!(target("1.21.10", Some(Loader::Quilt)).accepts(&version));
        assert!(!target("1.21.11", Some(Loader::Fabric)).accepts(&version));
    }

    #[test]
    fn quilt_accepts_fabric_mods() {
        let target = Target::new(ContentKind::Mod, "1.21.10", Some(Loader::Quilt));
        assert_eq!(target.loaders, ["quilt", "fabric"]);
    }

    #[test]
    fn shared_release_list_preserves_loader_game_and_destination_checks() {
        use ContentKind::{DataPack, Mod, ResourcePack};

        let version = |game: &str, tag: &str| -> Version {
            serde_json::from_value(json!({
                "id": tag, "project_id": "project", "name": "Release",
                "version_number": "1", "version_type": "release", "files": [],
                "game_versions": [game], "loaders": [tag]
            }))
            .unwrap()
        };
        let target =
            |kind| (kind != DataPack).then(|| Target::new(kind, "1.21.4", Some(Loader::Fabric)));
        let pack = target(ResourcePack).unwrap();
        let candidates = vec![
            version("1.21.3", "fabric"),
            version("1.21.4", "neoforge"),
            version("1.21.4", "datapack"),
            version("1.21.4", "fabric"),
        ];
        let (kind, selected) =
            select_version(candidates.clone(), ResourcePack, pack, &target).unwrap();
        assert_eq!(kind, Mod);
        assert_eq!(selected.id, "fabric");
        assert_eq!(selected.game_versions, ["1.21.4"]);
        assert!(
            select_version(candidates.clone(), ResourcePack, pack, &|kind| {
                (kind == ResourcePack).then_some(pack)
            })
            .is_none()
        );
        let mut mixed = candidates;
        mixed.push(version("1.21.4", "minecraft"));
        let (kind, selected) = select_version(mixed, ResourcePack, pack, &target).unwrap();
        assert_eq!(kind, ResourcePack);
        assert_eq!(selected.id, "minecraft");
    }

    #[test]
    fn tells_pinned_dependency_kind_by_loaders() {
        let with = |loaders: &[&str]| Version {
            id: String::new(),
            project_id: String::new(),
            name: String::new(),
            version_number: String::new(),
            version_type: "release".into(),
            changelog: None,
            date_published: None,
            files: Vec::new(),
            dependencies: Vec::new(),
            game_versions: Vec::new(),
            loaders: loaders.iter().map(ToString::to_string).collect(),
        };
        let fallback = ContentKind::ResourcePack;
        assert_eq!(kind_of(&with(&["fabric"]), fallback), ContentKind::Mod);
        assert_eq!(
            kind_of(&with(&["minecraft"]), fallback),
            ContentKind::ResourcePack
        );
        assert_eq!(kind_of(&with(&["iris"]), fallback), ContentKind::ShaderPack);
        assert_eq!(kind_of(&with(&[]), fallback), fallback);
    }
}
