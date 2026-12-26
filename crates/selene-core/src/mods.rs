use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::SystemTime;

use futures_util::{StreamExt, TryStreamExt, stream};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use tokio::fs;

use crate::download::{self, Download, Progress};
use crate::{Error, Result};

pub(crate) mod changes;
mod update;
#[cfg(test)]
mod update_tests;

pub use update::{remove, replace_all, set_enabled};
pub(crate) use update::{replace_and_disable, set_enabled_many};

pub const DISABLED_SUFFIX: &str = ".disabled";
const DOWNLOAD_CONCURRENCY: usize = 8;
const HASH_CONCURRENCY: usize = 8;

/// What a catalog file is, which decides the folder it goes to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ContentKind {
    Mod,
    ResourcePack,
    ShaderPack,
    /// Lives inside one world's folder, so its `game_dir` is that world.
    DataPack,
}

impl ContentKind {
    pub const ALL: [Self; 4] = [
        Self::Mod,
        Self::ResourcePack,
        Self::ShaderPack,
        Self::DataPack,
    ];

    pub fn folder(self) -> &'static str {
        match self {
            Self::Mod => "mods",
            Self::ResourcePack => "resourcepacks",
            Self::ShaderPack => "shaderpacks",
            Self::DataPack => "datapacks",
        }
    }

    pub fn dir(self, game_dir: &Path) -> PathBuf {
        game_dir.join(self.folder())
    }

    /// `Some(enabled)` for files of this kind, `None` for anything else in the folder.
    pub(crate) fn state(self, path: &Path) -> Option<bool> {
        let has_extension = |path: &Path, wanted: &str| {
            path.extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case(wanted))
        };
        let extension = match self {
            Self::Mod => "jar",
            Self::ResourcePack | Self::ShaderPack | Self::DataPack => "zip",
        };
        if has_extension(path, extension) {
            Some(true)
        } else if has_extension(path, "disabled")
            && has_extension(&path.with_extension(""), extension)
        {
            Some(false)
        } else {
            None
        }
    }
}

/// Order of catalog results. Each site calls these a little differently.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CatalogSort {
    #[default]
    Relevance,
    Downloads,
    Newest,
    Updated,
}

/// A file in one of the instance's content folders. Disabled files keep a `.disabled`
/// suffix, which is what every other launcher does too.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModFile {
    pub file_name: String,
    pub enabled: bool,
    pub sha1: String,
    pub size: u64,
    /// The ids the mod declares for its loader, which two copies of one mod share even
    /// when they are different files.
    #[serde(skip)]
    pub mod_ids: Vec<String>,
    #[serde(skip)]
    pub(crate) local_title: Option<String>,
    #[serde(skip)]
    pub modified: Option<SystemTime>,
}

/// The exact file selected in a list or catalog before a confirmation dialog opened.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileRef {
    pub file_name: String,
    pub sha1: String,
}

impl From<&ModFile> for FileRef {
    fn from(file: &ModFile) -> Self {
        Self {
            file_name: file.file_name.clone(),
            sha1: file.sha1.clone(),
        }
    }
}

/// A mod file to download from Modrinth or CurseForge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteFile {
    pub url: String,
    pub file_name: String,
    pub sha1: String,
    pub size: u64,
}

pub fn mods_dir(game_dir: &Path) -> PathBuf {
    ContentKind::Mod.dir(game_dir)
}

async fn open_folder(dir: &Path) -> Result<Option<fs::ReadDir>> {
    match fs::read_dir(dir).await {
        Ok(entries) => Ok(Some(entries)),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(Error::io(dir, err)),
    }
}

/// Memory sizing only needs the number of enabled jars. Avoid hashing and opening them.
pub(crate) async fn enabled_count(game_dir: &Path) -> Result<usize> {
    let dir = mods_dir(game_dir);
    let Some(mut entries) = open_folder(&dir).await? else {
        return Ok(0);
    };
    let mut count = 0;
    while let Some(entry) = entries
        .next_entry()
        .await
        .map_err(|err| Error::io(&dir, err))?
    {
        if ContentKind::Mod.state(Path::new(&entry.file_name())) != Some(true) {
            continue;
        }
        let is_file = match mod_is_file(&entry).await {
            Ok(is_file) => is_file,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => continue,
            Err(err) => return Err(Error::io(entry.path(), err)),
        };
        count += usize::from(is_file);
    }
    Ok(count)
}

async fn mod_is_file(entry: &fs::DirEntry) -> std::io::Result<bool> {
    let kind = entry.file_type().await?;
    if kind.is_symlink() {
        return Ok(fs::metadata(entry.path()).await?.is_file());
    }
    Ok(kind.is_file())
}

/// Every file of this kind, enabled or not, sorted by file name.
pub async fn list(game_dir: &Path, kind: ContentKind) -> Result<Vec<ModFile>> {
    let dir = kind.dir(game_dir);
    let Some(mut entries) = open_folder(&dir).await? else {
        return Ok(Vec::new());
    };

    let mut found = Vec::new();
    while let Some(entry) = entries
        .next_entry()
        .await
        .map_err(|err| Error::io(&dir, err))?
    {
        let file_name = entry.file_name().to_string_lossy().into_owned();
        if let Some(enabled) = kind.state(Path::new(&file_name)) {
            found.push((entry.path(), file_name, enabled));
        }
    }

    let listed: Vec<Option<ModFile>> = stream::iter(found)
        .map(|(path, file_name, enabled)| async move {
            let read = async {
                let metadata = fs::metadata(&path)
                    .await
                    .map_err(|err| Error::io(&path, err))?;
                if !metadata.is_file() {
                    return Ok(None);
                }
                let sha1 = cached_sha1(&path, &metadata).await?;
                Ok::<_, Error>(Some((metadata, sha1)))
            };
            let (metadata, sha1) = match read.await {
                Ok(Some(read)) => read,
                Ok(None) => return Ok(None),
                // Renamed or removed while the folder was read, as during an update.
                Err(Error::Io { source, .. }) if source.kind() == std::io::ErrorKind::NotFound => {
                    return Ok(None);
                }
                Err(err) => return Err(err),
            };
            let info = if kind == ContentKind::Mod {
                cached_mod_info(&path, &sha1).await
            } else {
                ModInfo::default()
            };
            Ok(Some(ModFile {
                sha1,
                file_name,
                enabled,
                size: metadata.len(),
                mod_ids: info.ids,
                local_title: info.title,
                modified: metadata.modified().ok(),
            }))
        })
        .buffer_unordered(HASH_CONCURRENCY)
        .try_collect()
        .await?;
    let mut mods: Vec<ModFile> = listed.into_iter().flatten().collect();
    mods.sort_by(|a, b| a.file_name.cmp(&b.file_name));
    Ok(mods)
}

/// The list is read every time a tab opens, and shader packs run to hundreds of megabytes,
/// so hashes are kept for as long as a file keeps its size and modification time.
async fn cached_sha1(path: &Path, metadata: &std::fs::Metadata) -> Result<String> {
    let stamp = (metadata.len(), metadata.modified().ok());
    let cached = lock_hashes()
        .get(path)
        .filter(|(known, _)| *known == stamp)
        .map(|(_, sha1)| sha1.clone());
    if let Some(sha1) = cached {
        return Ok(sha1);
    }
    let sha1 = download::sha1_file(path).await?;
    lock_hashes().insert(path.to_owned(), (stamp, sha1.clone()));
    Ok(sha1)
}

#[derive(Clone, Default)]
struct ModInfo {
    ids: Vec<String>,
    title: Option<String>,
}

impl ModInfo {
    fn set_title(&mut self, title: Option<&str>) {
        if let Some(name) = title.map(str::trim)
            && self.title.is_none()
            && !name.is_empty()
            && name.len() <= 256
            && !name.contains('$')
            && !name.chars().any(char::is_control)
        {
            self.title = Some(name.to_owned());
        }
    }

    fn add_json(&mut self, entry: &serde_json::Value, id: &str, name: &str) {
        if let Some(value) = entry.get(id).and_then(serde_json::Value::as_str) {
            self.ids.push(value.to_owned());
            self.set_title(entry.pointer(name).and_then(serde_json::Value::as_str));
        }
    }

    fn read_json(&mut self, path: &str, json: &str) {
        let Ok(value) = serde_json::from_str::<serde_json::Value>(json) else {
            return;
        };
        match path {
            "fabric.mod.json" => self.add_json(&value, "id", "/name"),
            "quilt.mod.json" => self.add_json(&value["quilt_loader"], "id", "/metadata/name"),
            "mcmod.info" => {
                if let Some(list) = value.get("modList").unwrap_or(&value).as_array() {
                    for entry in list {
                        self.add_json(entry, "modid", "/name");
                    }
                }
            }
            _ => {}
        }
    }

    // Only the [[mods]] tables describe this jar. Dependencies also contain modId.
    fn read_forge(&mut self, toml: &str) {
        let mut in_mods = false;
        for line in toml.lines().map(str::trim) {
            if line.starts_with('[') {
                in_mods = line == "[[mods]]";
            } else if in_mods && let Some((key, raw)) = line.split_once('=') {
                let value = raw.trim().trim_matches(['"', '\'']);
                match key.trim() {
                    "modId" if !value.is_empty() && !value.contains('$') => {
                        self.ids.push(value.to_owned());
                    }
                    "displayName" => self.set_title(Some(value)),
                    _ => {}
                }
            }
        }
    }
}

async fn cached_mod_info(path: &Path, sha1: &str) -> ModInfo {
    static INFO: OnceLock<Mutex<HashMap<String, ModInfo>>> = OnceLock::new();
    let cache = INFO.get_or_init(Mutex::default);
    let lock = || cache.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(known) = lock().get(sha1) {
        return known.clone();
    }
    let path = path.to_owned();
    let Ok(Some(found)) = tokio::task::spawn_blocking(move || read_mod_info(&path)).await else {
        return ModInfo::default();
    };
    lock().insert(sha1.to_owned(), found.clone());
    found
}

fn read_mod_info(path: &Path) -> Option<ModInfo> {
    use std::io::Read;

    const LIMIT: u64 = 1024 * 1024;
    let mut archive = zip::ZipArchive::new(std::fs::File::open(path).ok()?).ok()?;
    let mut info = ModInfo::default();
    for name in [
        "fabric.mod.json",
        "quilt.mod.json",
        "META-INF/mods.toml",
        "META-INF/neoforge.mods.toml",
        "mcmod.info",
    ] {
        let Ok(entry) = archive.by_name(name) else {
            continue;
        };
        let mut text = String::new();
        // Metadata is optional and comes from a third-party archive.
        if entry.size() > LIMIT
            || entry.take(LIMIT + 1).read_to_string(&mut text).is_err()
            || text.len() as u64 > LIMIT
        {
            continue;
        }
        if Path::new(name)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("toml"))
        {
            info.read_forge(&text);
        } else {
            info.read_json(name, &text);
        }
    }
    info.ids.sort();
    info.ids.dedup();
    Some(info)
}

type HashCache = HashMap<PathBuf, ((u64, Option<SystemTime>), String)>;

fn lock_hashes() -> MutexGuard<'static, HashCache> {
    static HASHES: OnceLock<Mutex<HashCache>> = OnceLock::new();
    HASHES
        .get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

pub async fn install(
    client: &Client,
    game_dir: &Path,
    kind: ContentKind,
    files: &[RemoteFile],
    on_progress: impl Fn(Progress) + Sync,
) -> Result<()> {
    let dir = kind.dir(game_dir);
    let downloads = files
        .iter()
        .map(|file| file.download(&dir))
        .collect::<Result<_>>()?;
    update::install_new(client, game_dir, downloads, None, on_progress).await
}

impl RemoteFile {
    pub(crate) fn download(&self, dir: &Path) -> Result<Download> {
        Ok(Download {
            url: self.url.clone(),
            path: dir.join(safe_file_name(&self.file_name)?),
            sha1: self.sha1.clone(),
            size: self.size,
        })
    }
}

/// Validate every destination before making the first request. Dependencies can
/// target the instance even when the requested data pack belongs to a world.
pub(crate) async fn install_batch(
    client: &Client,
    game_dir: &Path,
    world: Option<&Path>,
    files: &[(ContentKind, RemoteFile)],
    transfers: Option<&crate::download::CatalogTransfers>,
    on_progress: impl Fn(Progress) + Sync,
) -> Result<()> {
    let downloads = files
        .iter()
        .map(|(kind, file)| {
            let root = if *kind == ContentKind::DataPack {
                world.ok_or(Error::NoWorld)?
            } else {
                game_dir
            };
            file.download(&kind.dir(root))
        })
        .collect::<Result<_>>()?;
    update::install_new(client, game_dir, downloads, transfers, on_progress).await
}

/// Swaps an installed file for a newer one, keeping it disabled if it was.
pub async fn replace(
    client: &Client,
    game_dir: &Path,
    kind: ContentKind,
    old: &ModFile,
    update: &RemoteFile,
) -> Result<()> {
    replace_all(
        client,
        game_dir,
        kind,
        &[(old.clone(), update.clone())],
        |_| {},
    )
    .await
}

pub(crate) fn base_name(name: &str) -> &str {
    if let Some((base, suffix)) = name.rsplit_once('.')
        && suffix.eq_ignore_ascii_case("disabled")
    {
        base
    } else {
        name
    }
}

/// File names come from the UI; anything that could leave the content folder is refused.
fn safe_file_name(file_name: &str) -> Result<&str> {
    if crate::fs::portable_name(file_name) {
        Ok(file_name)
    } else {
        Err(Error::io(
            file_name,
            std::io::Error::new(std::io::ErrorKind::InvalidInput, "not a plain file name"),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_mod_ids_from_forge_metadata() {
        let toml = r#"
modLoader="javafml"
[[mods]]
modId="jei"
displayName = "Just Enough Items"
version="${file.jarVersion}"
[[dependencies.jei]]
    modId="minecraft"
    mandatory=true
[[mods]]
    modId = 'jei_addon'
"#;
        let mut info = ModInfo::default();
        info.read_forge(toml);
        assert_eq!(info.ids, ["jei", "jei_addon"]);
        assert_eq!(info.title.as_deref(), Some("Just Enough Items"));
    }

    #[test]
    fn reads_titles_and_loader_ids_from_the_same_manifest() {
        let mut info = ModInfo::default();
        info.read_json(
            "mcmod.info",
            r#"[{"modid":"jei","name":"Just Enough Items"},{"modid":"extra"}]"#,
        );
        assert_eq!(info.ids, ["jei", "extra"]);
        assert_eq!(info.title.as_deref(), Some("Just Enough Items"));
        let mut info = ModInfo::default();
        info.read_json(
            "mcmod.info",
            r#"{"modListVersion":2,"modList":[{"modid":"ic2"}]}"#,
        );
        info.read_json(
            "quilt.mod.json",
            r#"{"quilt_loader":{"id":"qsl","metadata":{"name":"Quilt"}}}"#,
        );
        assert_eq!(info.ids, ["ic2", "qsl"]);
        assert_eq!(info.title.as_deref(), Some("Quilt"));
        let mut info = ModInfo::default();
        info.read_json("fabric.mod.json", r#"{"id":"sodium","name":"Sodium"}"#);
        assert_eq!(info.ids, ["sodium"]);
        assert_eq!(info.title.as_deref(), Some("Sodium"));
    }

    #[tokio::test]
    async fn counts_only_enabled_mod_files_for_memory_sizing() {
        let game = tempfile::tempdir().unwrap();
        let mods = mods_dir(game.path());
        assert_eq!(enabled_count(game.path()).await.unwrap(), 0);
        std::fs::create_dir_all(mods.join("folder.jar")).unwrap();
        for name in [
            "a.jar",
            "b.JAR",
            "c.jar.disabled",
            "config.json",
            "pack.zip",
        ] {
            std::fs::write(mods.join(name), []).unwrap();
        }
        assert_eq!(enabled_count(game.path()).await.unwrap(), 2);
        set_enabled(game.path(), ContentKind::Mod, "a.jar", false)
            .await
            .unwrap();
        assert_eq!(enabled_count(game.path()).await.unwrap(), 1);
    }

    #[tokio::test]
    async fn lists_and_toggles_mods() {
        let dir = tempfile::tempdir().unwrap();
        let mods = mods_dir(dir.path());
        std::fs::create_dir_all(&mods).unwrap();
        std::fs::write(mods.join("sodium.jar"), b"a").unwrap();
        std::fs::write(mods.join("lithium.jar.disabled"), b"b").unwrap();
        std::fs::write(mods.join("notes.txt"), b"c").unwrap();

        let listed = list(dir.path(), ContentKind::Mod).await.unwrap();
        let names: Vec<_> = listed
            .iter()
            .map(|m| (m.file_name.as_str(), m.enabled))
            .collect();
        assert_eq!(
            names,
            [("lithium.jar.disabled", false), ("sodium.jar", true)]
        );

        set_enabled(dir.path(), ContentKind::Mod, "sodium.jar", false)
            .await
            .unwrap();
        set_enabled(dir.path(), ContentKind::Mod, "lithium.jar.disabled", true)
            .await
            .unwrap();
        assert!(mods.join("sodium.jar.disabled").exists());
        assert!(mods.join("lithium.jar").exists());

        let selected = FileRef {
            file_name: "lithium.jar".into(),
            sha1: download::sha1_bytes(b"b"),
        };
        remove(dir.path(), ContentKind::Mod, selected, |path| {
            std::fs::remove_file(path)
        })
        .await
        .unwrap();
        assert!(!mods.join("lithium.jar").exists());
    }

    #[test]
    fn packs_are_zips() {
        assert_eq!(
            ContentKind::ResourcePack.state(Path::new("Faithful.zip")),
            Some(true)
        );
        assert_eq!(ContentKind::ShaderPack.state(Path::new("sodium.jar")), None);
        assert_eq!(
            ContentKind::ShaderPack.state(Path::new("BSL.zip.disabled")),
            Some(false)
        );
    }

    #[tokio::test]
    async fn refuses_to_rename_outside_the_folder() {
        let dir = tempfile::tempdir().unwrap();
        assert!(
            set_enabled(dir.path(), ContentKind::Mod, "../x.jar", false)
                .await
                .is_err()
        );
    }

    #[test]
    fn refuses_paths_outside_the_mods_folder() {
        assert!(safe_file_name("sodium.jar").is_ok());
        assert!(safe_file_name("../instance.json").is_err());
        assert!(safe_file_name("sub/sodium.jar").is_err());
    }
}
