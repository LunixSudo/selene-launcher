//! The Modrinth modpack format: a zip with `modrinth.index.json` listing files to download,
//! plus `overrides/` with files copied as they are.

use std::borrow::Cow;
use std::collections::HashMap;
use std::fs::File;
use std::path::{Path, PathBuf};

use reqwest::Client;
use serde::{Deserialize, Serialize};
use zip::ZipArchive;

use crate::download::{Download, Progress};
use crate::loader::{Loader, LoaderVersion};
use crate::mods::ContentKind;
use crate::{Error, Result, modrinth, mods};

mod archive;
pub(crate) mod files;

pub(crate) use archive::{open, read_pack_json, write_pack};

pub(crate) const INDEX_FILE: &str = "modrinth.index.json";
pub(crate) const OVERRIDES: &str = "overrides";
const CLIENT_OVERRIDES: &str = "client-overrides";
const DOWNLOAD_CONCURRENCY: usize = 8;
/// Hosts the format allows in `downloads`; anything else has to travel in `overrides`.
const ALLOWED_HOSTS: &[&str] = &[
    "cdn.modrinth.com",
    "github.com",
    "raw.githubusercontent.com",
    "gitlab.com",
    // CurseForge's own file hosts, which packs converted from CurseForge often link.
    "edge.forgecdn.net",
    "mediafilez.forgecdn.net",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackIndex {
    pub format_version: u32,
    pub game: String,
    pub version_id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    pub files: Vec<PackFile>,
    pub dependencies: HashMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackFile {
    pub path: String,
    pub hashes: PackHashes,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub env: Option<PackEnv>,
    pub downloads: Vec<String>,
    pub file_size: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackHashes {
    pub sha1: String,
    pub sha512: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackEnv {
    pub client: String,
    pub server: String,
}

#[derive(Debug, Clone)]
pub struct ExportOptions {
    pub name: String,
    pub game_version: String,
    pub loader: Option<LoaderVersion>,
    /// Folders inside the game directory to copy into the pack, such as `config`.
    pub folders: Vec<String>,
}

impl PackIndex {
    pub fn game_version(&self) -> Result<&str> {
        self.dependencies
            .get("minecraft")
            .map(String::as_str)
            .ok_or_else(|| Error::InvalidPack("no minecraft version".into()))
    }

    /// The pack's mod loader. A known loader wins over keys this launcher does not know.
    pub fn loader(&self) -> Result<Option<LoaderVersion>> {
        const LOADERS: [(&str, Loader); 4] = [
            ("fabric-loader", Loader::Fabric),
            ("quilt-loader", Loader::Quilt),
            ("forge", Loader::Forge),
            ("neoforge", Loader::NeoForge),
        ];
        if let Some((loader, version)) = LOADERS
            .iter()
            .find_map(|(name, loader)| Some((*loader, self.dependencies.get(*name)?)))
        {
            return Ok(Some(LoaderVersion {
                loader,
                version: version.clone(),
            }));
        }
        match self.dependencies.keys().find(|name| *name != "minecraft") {
            Some(other) => Err(Error::UnsupportedLoader(other.clone())),
            None => Ok(None),
        }
    }
}

pub(crate) fn read_index(archive: &mut ZipArchive<File>) -> Result<PackIndex> {
    let index: PackIndex = read_pack_json(archive, INDEX_FILE)?;
    if index.format_version != 1 {
        return Err(Error::InvalidPack(format!(
            "unsupported format version {}",
            index.format_version
        )));
    }
    if index.game != "minecraft" {
        return Err(Error::InvalidPack(format!("made for {}", index.game)));
    }
    Ok(index)
}

pub(crate) async fn prepare(
    client: &Client,
    pack: &Path,
    index: &PackIndex,
    game_dir: &Path,
    on_progress: impl Fn(Progress) + Sync,
) -> Result<(files::Prepared, Vec<String>)> {
    let mut downloads = Vec::new();
    let mut skipped = Vec::new();
    for file in index.files.iter().filter(|file| {
        file.env
            .as_ref()
            .is_none_or(|env| env.client != "unsupported")
    }) {
        let relative = safe_relative_path(&file.path)?;
        let Some(url) = file.downloads.iter().find(|url| is_allowed_host(url)) else {
            skipped.push(file.path.clone());
            continue;
        };
        downloads.push(Download {
            url: url.clone(),
            path: game_dir.join(relative),
            sha1: file.hashes.sha1.clone(),
            size: file.file_size,
        });
    }
    let pending = files::prepare(
        client,
        pack,
        game_dir,
        &[OVERRIDES, CLIENT_OVERRIDES],
        downloads,
        on_progress,
    )
    .await?;
    Ok((pending, skipped))
}

/// A file in one of the add-on folders, as `mods/name.jar`. Configs and the like are not
/// add-ons: a pack update overwrites them but never deletes them.
pub fn addon_path(relative: &Path) -> Option<String> {
    let mut parts = relative.components();
    let folder = parts.next()?.as_os_str().to_str()?;
    let name = parts.next()?.as_os_str().to_str()?;
    let addon_folder = [
        ContentKind::Mod,
        ContentKind::ResourcePack,
        ContentKind::ShaderPack,
    ]
    .iter()
    .any(|kind| kind.folder() == folder);
    (addon_folder && parts.next().is_none()).then(|| format!("{folder}/{name}"))
}

// A case-only rename must not delete the file just installed on a case-insensitive volume.
fn pack_key(path: &str) -> Cow<'_, str> {
    if cfg!(any(windows, target_os = "macos")) {
        Cow::Owned(path.to_lowercase())
    } else {
        Cow::Borrowed(path)
    }
}

fn managed_addon(game_dir: &Path, path: &str) -> Result<Option<PathBuf>> {
    let Ok(relative) = safe_relative_path(path) else {
        return Ok(None);
    };
    if addon_path(&relative).is_none() {
        return Ok(None);
    }
    crate::fs::check_unlinked(game_dir, &relative)?;
    Ok(Some(game_dir.join(relative)))
}

/// Writes a pack of the instance. Mods Modrinth knows are linked; everything else, including
/// mods from other sites, is copied into the pack so it always opens complete.
pub async fn export(
    client: &Client,
    game_dir: &Path,
    options: &ExportOptions,
    out: &Path,
) -> Result<()> {
    let enabled: Vec<mods::ModFile> = mods::list(game_dir, ContentKind::Mod)
        .await?
        .into_iter()
        .filter(|file| file.enabled)
        .collect();
    let hashes: Vec<String> = enabled.iter().map(|file| file.sha1.clone()).collect();
    let known = modrinth::versions_by_hash(client, &hashes).await?;

    let mut files = Vec::new();
    let mut copied = Vec::new();
    for file in enabled {
        let linked = known.get(&file.sha1).and_then(|version| {
            let remote = version
                .files
                .iter()
                .find(|remote| remote.hashes.sha1 == file.sha1)?;
            let sha512 = remote.hashes.sha512.clone()?;
            is_allowed_host(&remote.url).then(|| PackFile {
                path: format!("mods/{}", file.file_name),
                hashes: PackHashes {
                    sha1: file.sha1.clone(),
                    sha512,
                },
                env: None,
                downloads: vec![remote.url.clone()],
                file_size: file.size,
            })
        });
        match linked {
            Some(entry) => files.push(entry),
            None => copied.push(PathBuf::from("mods").join(&file.file_name)),
        }
    }

    let mut dependencies = HashMap::from([("minecraft".to_owned(), options.game_version.clone())]);
    if let Some(loader) = &options.loader {
        let key = match loader.loader {
            Loader::Fabric => "fabric-loader",
            Loader::Quilt => "quilt-loader",
            Loader::Forge => "forge",
            Loader::NeoForge => "neoforge",
        };
        dependencies.insert(key.to_owned(), loader.version.clone());
    }
    let index = PackIndex {
        format_version: 1,
        game: "minecraft".into(),
        version_id: "1.0.0".into(),
        name: options.name.clone(),
        summary: None,
        files,
        dependencies,
    };

    let index = serde_json::to_vec_pretty(&index)?;
    write_pack(out, INDEX_FILE, index, game_dir, copied, &options.folders).await
}

/// Paths in a pack come from strangers: only plain relative paths inside the game folder.
fn safe_relative_path(path: &str) -> Result<PathBuf> {
    let portable = path.split('/').all(crate::fs::portable_name);
    let path = Path::new(path);
    if portable && crate::fs::is_plain_relative(path) {
        Ok(path.to_owned())
    } else {
        Err(Error::InvalidPack(format!(
            "unsafe path {}",
            path.display()
        )))
    }
}

fn zip_path(path: &Path) -> String {
    path.components()
        .map(|component| component.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

fn is_allowed_host(url: &str) -> bool {
    url::Url::parse(url).is_ok_and(|url| {
        url.scheme() == "https"
            && url
                .host_str()
                .is_some_and(|host| ALLOWED_HOSTS.contains(&host))
    })
}

#[cfg(test)]
mod tests;
