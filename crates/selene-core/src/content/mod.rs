//! Catalogs and installed add-ons for a launcher profile.

mod catalog;
mod install;
mod installed;
mod labels;
mod modpacks;
pub mod optifine;
mod packs;
mod preview;
pub(crate) use preview::PreviewSlot;
#[cfg(test)]
mod tests;
mod version_change;

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::curseforge::{self, CurseForge};
use crate::game::GameDirs;
use crate::instance::{Instance, Instances};
use crate::loader::Loader;
use crate::mods::{ContentKind, ModFile};
use crate::{Error, Result, saves};
use reqwest::Client;
use serde::{Deserialize, Serialize};

pub use crate::instance::PackSource as Source;
pub use catalog::{Search, search_server_addons};
pub use install::InstallRequest;
pub use labels::ContentLabel;
pub use modpacks::{PackDownload, PackVersion};
pub use packs::{ImportResult, Pack, PackFormat};

/// Borrow the same clients, files and caches for each operation on a profile.
pub struct Content<'a> {
    pub client: &'a Client,
    pub curseforge: Option<&'a CurseForge>,
    pub instances: &'a Instances,
    pub dirs: &'a GameDirs,
    pub cache: &'a ContentCache,
}

#[derive(Default)]
pub struct ContentCache {
    pub transfers: crate::download::CatalogTransfers,
    labels: labels::Labels,
    preview: PreviewSlot<install::Previewed>,
    optifine_page: tokio::sync::Mutex<Option<optifine::Builds>>,
}

const FABRIC_API: &str = "P7dR8mSH";
const QUILTED_FABRIC_API: &str = "qvIfYCYJ";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogHit {
    source: Source,
    id: String,
    title: String,
    description: String,
    author: String,
    icon_url: Option<String>,
    downloads: u64,
    page_url: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogPage {
    hits: Vec<CatalogHit>,
    has_more: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct CategoryTag {
    id: String,
    name: String,
}

/// Where an installed file came from, when either site recognises it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ProjectRef {
    pub source: Source,
    pub id: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Issue {
    /// A required mod is not installed; `project` is where to get it.
    Requires { title: String, project: ProjectRef },
    /// A matching file already exists. Offer to enable it instead of downloading again.
    DisabledDependency { title: String },
    /// An installed mod is marked as incompatible with this one.
    ConflictsWith { title: String },
    /// Another enabled file, named by `title`, is the same mod: often an older copy added
    /// by hand.
    Duplicate { title: String },
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledFile {
    #[serde(flatten)]
    file: ModFile,
    title: Option<String>,
    icon_url: Option<String>,
    version_number: Option<String>,
    project: Option<ProjectRef>,
    issues: Vec<Issue>,
    /// `None` when neither site knows the file.
    fits_version: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallResult {
    installed: usize,
    /// Files whose authors only allow downloads from the CurseForge website.
    manual: Vec<ManualDownload>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ManualDownload {
    pub(crate) title: String,
    pub(crate) url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    project: Option<ProjectRef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    folder: Option<String>,
}

impl ManualDownload {
    pub(crate) fn curseforge(
        project_id: u32,
        file_id: Option<u32>,
        info: Option<&curseforge::Mod>,
    ) -> Self {
        let folder = info
            .and_then(|project| project.class_id)
            .map(|class| curseforge::kind_of_class(class).folder().to_owned());
        let mut title = info.map_or_else(
            || format!("CurseForge #{project_id}"),
            |project| project.name.clone(),
        );
        let page = info
            .map(|project| project.links.website_url.trim_end_matches('/'))
            .filter(|url| {
                url.starts_with("https://www.curseforge.com/")
                    || url.starts_with("https://curseforge.com/")
            });
        let url = match (page, file_id) {
            (Some(site), Some(file)) => format!("{site}/files/{file}"),
            (Some(site), None) => format!("{site}/files"),
            (None, id) => {
                if let Some(file) = id {
                    title = format!("{title} · #{file}");
                }
                format!("https://www.curseforge.com/projects/{project_id}")
            }
        };
        Self {
            title,
            url,
            folder,
            project: Some(ProjectRef {
                source: Source::Curseforge,
                id: project_id.to_string(),
            }),
        }
    }

    pub(crate) fn unlinked(path: &str) -> Self {
        let (folder, name) = path
            .rsplit_once('/')
            .map_or((None, path), |(dir, name)| (Some(dir), name));
        let page = match folder {
            Some("shaderpacks") => "https://modrinth.com/shaders",
            Some("resourcepacks") => "https://modrinth.com/resourcepacks",
            Some("datapacks") => "https://modrinth.com/datapacks",
            _ => "https://modrinth.com/mods",
        };
        let query = Path::new(name)
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or(name);
        let url = url::Url::parse_with_params(page, [("q", query)])
            .map_or_else(|_| page.to_owned(), String::from);
        Self {
            title: name.to_owned(),
            url,
            folder: folder.map(str::to_owned),
            project: None,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContentUpdate {
    file_name: String,
    title: String,
    from: Option<String>,
    to: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannedFile {
    pub(crate) project: ProjectRef,
    pub(crate) kind: ContentKind,
    pub(crate) sha1: String,
    pub(crate) title: String,
    /// `false` for dependencies that come along with the picked projects.
    pub(crate) requested: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallPreview {
    /// Only a plan prepared for the next write has a single-use ticket.
    pub(crate) ticket: Option<u32>,
    /// May populate temporary storage only, never authorizes an installation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) prefetch: Option<u32>,
    pub(crate) mods: Vec<PlannedFile>,
    pub(crate) manual: Vec<ManualDownload>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectVersion {
    id: String,
    name: String,
    version_number: String,
    published: Option<String>,
    /// `release`, `beta` or `alpha`.
    channel: &'static str,
    /// Markdown for Modrinth, HTML for CurseForge; CurseForge sends it separately.
    changelog: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectPage {
    title: String,
    description: String,
    /// `markdown` or `html`.
    format: &'static str,
    body: String,
    icon_url: Option<String>,
    gallery: Vec<String>,
    page_url: String,
    downloads: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionChange {
    /// Mods that have a build for the new version and will be swapped for it.
    updated: Vec<ContentUpdate>,
    /// Mods with no build for the new version; they get disabled, not deleted.
    incompatible: Vec<String>,
    /// Mods neither site could check; they stay as they are.
    unknown: Vec<String>,
}

impl Content<'_> {
    fn curseforge_api(&self) -> Result<&CurseForge> {
        self.curseforge.ok_or(Error::CurseForgeUnavailable)
    }

    /// Data packs live under a selected world. Other add-ons belong to the instance.
    pub fn content_dir(
        &self,
        instance_id: &str,
        kind: ContentKind,
        world: Option<&str>,
    ) -> Result<PathBuf> {
        let game_dir = self.instances.checked_game_dir(instance_id)?;
        if kind == ContentKind::DataPack {
            return saves::world_dir(&game_dir, world.ok_or(Error::NoWorld)?);
        }
        Ok(game_dir)
    }

    /// CurseForge mod ids of the files it recognises, keyed by the file's SHA-1.
    async fn curseforge_matches(
        &self,
        curseforge: &CurseForge,
        game_dir: &Path,
        kind: ContentKind,
        files: &[ModFile],
    ) -> Result<HashMap<String, u32>> {
        let mut matches = HashMap::new();
        let mut by_fingerprint = HashMap::with_capacity(files.len());
        for file in files {
            if let Some(id) = curseforge.installed_id(&file.sha1) {
                matches.insert(file.sha1.clone(), id);
                continue;
            }
            let fingerprint = curseforge.mod_fingerprint(game_dir, kind, file).await?;
            by_fingerprint.insert(fingerprint, file.sha1.clone());
        }
        let fingerprints: Vec<u32> = by_fingerprint.keys().copied().collect();
        matches.extend(
            curseforge
                .files_by_fingerprint(&fingerprints)
                .await?
                .into_iter()
                .filter_map(|(fingerprint, known)| {
                    Some((by_fingerprint.remove(&fingerprint)?, known.mod_id))
                }),
        );
        Ok(matches)
    }
}

fn curseforge_id(id: &str) -> Result<u32> {
    id.parse().map_err(|_| Error::NoCompatibleVersion)
}

/// The instance's loader, which mods and shaders need. Resource packs run anywhere.
fn loader_for(instance: &Instance, kind: ContentKind) -> Result<Option<Loader>> {
    let loader = instance.loader.as_ref().map(|loader| loader.loader);
    match (kind, loader) {
        (ContentKind::Mod | ContentKind::ShaderPack, None) => Err(Error::NoLoader),
        (_, loader) => Ok(loader),
    }
}

/// CurseForge only tags mod files with a loader.
fn curseforge_loader(kind: ContentKind, loader: Option<Loader>) -> Option<Loader> {
    loader.filter(|_| kind == ContentKind::Mod)
}

fn modrinth_section(kind: ContentKind) -> &'static str {
    match kind {
        ContentKind::Mod => "mod",
        ContentKind::ResourcePack => "resourcepack",
        ContentKind::ShaderPack => "shader",
        ContentKind::DataPack => "datapack",
    }
}

fn channel(version_type: &str) -> &'static str {
    match version_type {
        "beta" => "beta",
        "alpha" => "alpha",
        _ => "release",
    }
}

fn display_name(installed: &InstalledFile) -> &str {
    installed
        .title
        .as_deref()
        .unwrap_or(installed.file.file_name.as_str())
}
