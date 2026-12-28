use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::{Arc, LazyLock, Mutex};

use futures_util::{StreamExt, stream};
use reqwest::{Client, StatusCode};
use serde::{Deserialize, Serialize};
use tokio::sync::OnceCell;

use crate::version::{Arguments, Artifact, Library, LibraryDownloads, VersionInfo};
use crate::{Error, Result, forge, fs, http};

mod classic;
mod index;
mod quilt;

pub(crate) use classic::audio::prepare_legacy_audio;
pub(crate) use classic::fml::prepare_fml_files;
pub use classic::historical_loaders;
pub(crate) use classic::prepare_alpha_resources;
pub use index::{ReleaseOptions, releases, releases_with_options};

pub(crate) use quilt::{
    Metadata as QuiltMetadata, fill_quilt_hashes, supported_games as quilt_games,
};

pub(crate) const FABRIC_META_URL: &str = "https://meta.fabricmc.net/v2";
pub(crate) const QUILT_META_URL: &str = "https://meta.quiltmc.org/v3";
pub(crate) const QUILT_LOADER: &str =
    "https://maven.quiltmc.org/repository/release/org/quiltmc/quilt-loader";
const HASH_CONCURRENCY: usize = 12;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Loader {
    Fabric,
    Quilt,
    Forge,
    NeoForge,
    LegacyFabric,
    Ornithe,
    OrnitheQuilt,
    LiteLoader,
    Rift,
    ModLoader,
}

/// Loader and pinned version saved in the instance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoaderVersion {
    pub loader: Loader,
    pub version: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoaderRelease {
    pub version: String,
    pub stable: bool,
    /// Forge's recommended build for this Minecraft version.
    pub recommended: bool,
}

/// Fields the loader adds to the version JSON it inherits from Minecraft.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionPatch {
    inherits_from: String,
    pub main_class: String,
    pub arguments: Option<Arguments>,
    #[serde(default)]
    pub libraries: Vec<MavenLibrary>,
}

/// Library specified by Maven coordinates and a repository instead of a download URL.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct MavenLibrary {
    pub name: String,
    pub url: String,
    pub sha1: Option<String>,
    pub size: Option<u64>,
}

#[derive(Deserialize)]
struct LoaderEntry {
    loader: LoaderInfo,
}

#[derive(Deserialize)]
struct LoaderInfo {
    version: String,
}

impl Loader {
    /// Forge and NeoForge have installers. Early Forge clients use a profile instead.
    pub fn uses_installer(self) -> bool {
        matches!(self, Self::Forge | Self::NeoForge)
    }

    pub(crate) fn client_installer(self, game: &str) -> bool {
        self.uses_installer() && !classic::bundled(self, game)
    }

    pub(crate) fn is_historical(self) -> bool {
        matches!(
            self,
            Self::LegacyFabric
                | Self::Ornithe
                | Self::OrnitheQuilt
                | Self::LiteLoader
                | Self::Rift
                | Self::ModLoader
        )
    }

    pub(crate) fn id(self) -> &'static str {
        match self {
            Self::Fabric => "fabric",
            Self::Quilt => "quilt",
            Self::Forge => "forge",
            Self::NeoForge => "neoforge",
            Self::LegacyFabric => "legacyfabric",
            Self::Ornithe => "ornithe",
            Self::OrnitheQuilt => "ornithequilt",
            Self::LiteLoader => "liteloader",
            Self::Rift => "rift",
            Self::ModLoader => "modloader",
        }
    }

    fn meta_url(self) -> &'static str {
        match self {
            Self::Quilt => QUILT_META_URL,
            _ => FABRIC_META_URL,
        }
    }
}

impl LoaderVersion {
    pub(crate) fn check_game(&self, game: &str) -> Result<()> {
        if classic::bundled(self.loader, game) {
            classic::validate(self, game)?;
        }
        Ok(())
    }
}

async fn fetch_releases(
    client: &Client,
    loader: Loader,
    game_version: &str,
    entry: Option<&crate::manifest::VersionEntry>,
    refresh: bool,
) -> Result<Vec<LoaderRelease>> {
    let mut releases = if loader.uses_installer() {
        forge::releases(client, loader, game_version).await?
    } else {
        let url = format!("{}/versions/loader/{game_version}", loader.meta_url());
        if loader == Loader::Quilt {
            quilt::releases(client, &url, entry, refresh).await?
        } else {
            listed_profiles(client, &url).await?
        }
    };
    // Quilt doesn't guarantee a build order.
    releases.sort_by(|a, b| compare_versions(&b.version, &a.version));
    Ok(releases)
}

async fn listed_profiles(client: &Client, url: &str) -> Result<Vec<LoaderRelease>> {
    let entries: Vec<LoaderEntry> = match http::index_json(client, url).await {
        Err(Error::Http(err))
            if matches!(
                err.status(),
                Some(StatusCode::BAD_REQUEST | StatusCode::NOT_FOUND)
            ) =>
        {
            return Ok(Vec::new());
        }
        result => result?,
    };
    Ok(entries
        .into_iter()
        .map(|entry| profile_release(entry.loader.version))
        .collect())
}

fn profile_release(version: String) -> LoaderRelease {
    // Fabric marks only the latest build as stable.
    LoaderRelease {
        stable: !version.contains('-'),
        recommended: false,
        version,
    }
}

/// Orders versions like `0.30.0-beta.10` numerically. A prerelease sorts before its final release.
pub(crate) fn compare_versions(a: &str, b: &str) -> Ordering {
    let (a_release, a_pre) = a.split_once('-').unwrap_or((a, ""));
    let (b_release, b_pre) = b.split_once('-').unwrap_or((b, ""));
    compare_parts(a_release, b_release).then_with(|| match (a_pre.is_empty(), b_pre.is_empty()) {
        (true, true) => Ordering::Equal,
        (true, false) => Ordering::Greater,
        (false, true) => Ordering::Less,
        (false, false) => compare_parts(a_pre, b_pre),
    })
}

/// Compares dot-separated parts. Numbers sort by value and words alphabetically.
fn compare_parts(a: &str, b: &str) -> Ordering {
    let mut a_parts = a.split(['.', '+']);
    let mut b_parts = b.split(['.', '+']);
    loop {
        return match (a_parts.next(), b_parts.next()) {
            (None, None) => Ordering::Equal,
            (None, Some(_)) => Ordering::Less,
            (Some(_), None) => Ordering::Greater,
            (Some(a), Some(b)) => {
                let order = match (a.parse::<u64>(), b.parse::<u64>()) {
                    (Ok(a), Ok(b)) => a.cmp(&b),
                    _ => a.cmp(b),
                };
                if order == Ordering::Equal {
                    continue;
                }
                order
            }
        };
    }
}

pub(crate) async fn resolved_patch(
    client: &Client,
    loader: &LoaderVersion,
    game: &VersionInfo,
    dirs: &crate::game::GameDirs,
) -> Result<ResolvedPatch> {
    if classic::bundled(loader.loader, &game.id) {
        return classic::patch(client, loader, game, &dirs.libraries()).await;
    }
    let path = dirs.versions().join(&game.id).join(format!(
        "{}-{}.json",
        loader.loader.id(),
        loader.version
    ));
    let url = format!(
        "{}/versions/loader/{}/{}",
        loader.loader.meta_url(),
        game.id,
        loader.version
    );
    let java = game.java_version.as_ref().map_or(8, |j| j.major_version);
    let profile = load_profile(
        client,
        loader,
        &game.id,
        java,
        game.release_time,
        &url,
        &path,
    )
    .await?;
    Ok(profile.resolve())
}

async fn load_profile(
    client: &Client,
    loader: &LoaderVersion,
    game: &str,
    java: u32,
    released: Option<jiff::Timestamp>,
    url: &str,
    path: &Path,
) -> Result<VersionPatch> {
    let saved = tokio::fs::read(path)
        .await
        .ok()
        .and_then(|bytes| serde_json::from_slice::<VersionPatch>(&bytes).ok())
        .filter(|profile| profile.matches(loader, game));
    let fresh = saved.is_none();
    let mut profile = if let Some(profile) = saved {
        profile
    } else {
        let mut sources = http::sources_for(&format!("{url}/profile/json"));
        let validate = |profile: VersionPatch| {
            if !profile.matches(loader, game) {
                return Err(Error::NotTheFile {
                    url: loader.loader.meta_url().to_owned(),
                    reason: "a different loader profile",
                });
            }
            Ok(profile)
        };
        if loader.loader == Loader::Quilt {
            // The version record also includes sizes and digests for the loader and mappings.
            sources.insert(0, url.to_owned());
            quilt::Metadata::profile(
                client,
                game,
                &loader.version,
                released,
                sources,
                |record| record.client_profile(game, java),
                validate,
            )
            .await?
        } else {
            http::metadata_from(client, sources, |bytes| {
                validate(serde_json::from_slice(&bytes)?)
            })
            .await?
        }
    };
    let filled = if loader.loader == Loader::Quilt {
        fill_quilt_hashes(client, url, &mut profile.libraries).await
    } else {
        fill_hashes(client, &mut profile.libraries).await
    };
    if fresh || filled {
        let _ = fs::write_atomic(path, &serde_json::to_vec(&profile)?).await;
    }
    Ok(profile)
}

pub(crate) async fn fill_hashes(client: &Client, libraries: &mut [MavenLibrary]) -> bool {
    let missing = libraries
        .iter()
        .enumerate()
        .filter(|(_, library)| library.sha1.is_none())
        .filter_map(|(index, library)| Some((index, library.jar_url()?)))
        .collect::<Vec<_>>();
    let hashes = stream::iter(missing)
        .map(|(index, url)| async move { (index, library_checksum(client, &url).await.ok()) })
        .buffer_unordered(HASH_CONCURRENCY)
        .collect::<Vec<_>>()
        .await;
    let mut filled = false;
    for (index, hash) in hashes {
        if let Some(hash) = hash {
            libraries[index].sha1 = Some(hash);
            filled = true;
        }
    }
    filled
}

pub(crate) fn needs_mappings(released: jiff::Timestamp) -> bool {
    // The first unobfuscated snapshot was published on 16 December 2025.
    jiff::tz::Offset::UTC.to_datetime(released).date() < jiff::civil::date(2025, 12, 16)
}

pub(crate) fn matches_versions(
    libraries: &[MavenLibrary],
    game: &str,
    loader: Loader,
    build: &str,
) -> bool {
    let prefix = match loader {
        Loader::Quilt => "org.quiltmc:quilt-loader:",
        Loader::Fabric => "net.fabricmc:fabric-loader:",
        _ => return false,
    };
    let mut found = false;
    for lib in libraries {
        if let Some(version) = lib.name.strip_prefix(prefix) {
            if found || version != build {
                return false;
            }
            found = true;
        }
        let mapping = lib
            .name
            .strip_prefix("org.quiltmc:hashed:")
            .or_else(|| lib.name.strip_prefix("net.fabricmc:intermediary:"));
        if mapping.is_some_and(|version| version != game) {
            return false;
        }
    }
    found
}

impl VersionPatch {
    fn matches(&self, loader: &LoaderVersion, game: &str) -> bool {
        self.inherits_from == game
            && !self.main_class.trim().is_empty()
            && matches_versions(&self.libraries, game, loader.loader, &loader.version)
            && self.libraries.iter().all(|lib| {
                maven_path(&lib.name).is_some()
                    && lib.sha1.as_deref().is_none_or(|sha1| {
                        sha1.len() == 40 && sha1.bytes().all(|b| b.is_ascii_hexdigit())
                    })
            })
    }

    /// Converts Maven coordinates to game libraries so the usual download and launch code can use
    /// them.
    pub fn resolve(self) -> ResolvedPatch {
        ResolvedPatch {
            main_class: self.main_class,
            arguments: self.arguments,
            minecraft_arguments: None,
            libraries: self
                .libraries
                .into_iter()
                .map(MavenLibrary::resolve)
                .collect(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ResolvedPatch {
    pub main_class: String,
    pub arguments: Option<Arguments>,
    /// Replaces the game's launch arguments on versions before 1.13.
    pub minecraft_arguments: Option<String>,
    pub libraries: Vec<Library>,
}

impl MavenLibrary {
    fn jar_url(&self) -> Option<String> {
        let path = maven_path(&self.name)?;
        Some(format!("{}/{path}", self.url.trim_end_matches('/')))
    }

    fn resolve(self) -> Library {
        let path = maven_path(&self.name).unwrap_or_default();
        let url = format!("{}/{path}", self.url.trim_end_matches('/'));
        Library {
            name: self.name,
            downloads: LibraryDownloads {
                artifact: Some(Artifact {
                    path: Some(path),
                    sha1: self.sha1.unwrap_or_default(),
                    size: self.size.unwrap_or(0),
                    url,
                }),
                ..LibraryDownloads::default()
            },
            rules: Vec::new(),
            natives: std::collections::HashMap::new(),
        }
    }
}

// Profiles sharing an artifact reuse the publisher's checksum. A failed or canceled lookup leaves
// the cell empty so the next install can retry.
fn checksum_slot(jar: &str) -> Option<Arc<OnceCell<String>>> {
    type Digests = HashMap<String, Arc<OnceCell<String>>>;
    static DIGESTS: LazyLock<Mutex<Digests>> = LazyLock::new(Mutex::default);
    if !http::cacheable_library(jar) {
        return None;
    }
    let mut digests = DIGESTS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(slot) = digests.get(jar) {
        return Some(slot.clone());
    }
    if digests.len() >= 256 {
        return None;
    }
    let slot = Arc::new(OnceCell::new());
    digests.insert(jar.to_owned(), slot.clone());
    Some(slot)
}

// Only look up exact release URLs. Use the profile's own checksum if it has one.
fn pinned_checksum(jar: &str) -> Option<&'static str> {
    include_str!("loader/libraries.sha1")
        .lines()
        .find_map(|line| {
            let (sha1, url) = line.split_once("  ")?;
            (jar == url).then_some(sha1)
        })
}

async fn library_checksum(client: &Client, jar_url: &str) -> Result<String> {
    if let Some(digest) = pinned_checksum(jar_url) {
        return Ok(digest.to_owned());
    }
    let url = format!("{jar_url}.sha1");
    let fetch = || crate::download::publisher_checksum(client, &url, 40);
    match checksum_slot(jar_url) {
        Some(slot) => slot.get_or_try_init(fetch).await.cloned(),
        None => fetch().await,
    }
}

/// `group:artifact:version[:classifier]` to `group/path/artifact/version/artifact-version[-classifier].jar`.
pub fn maven_path(name: &str) -> Option<String> {
    let mut parts = name.split(':');
    let group = parts.next()?;
    let artifact = parts.next()?;
    let version = parts.next()?;
    let classifier = parts.next();
    if parts.next().is_some()
        || !group.split('.').all(fs::is_plain_name)
        || !fs::is_plain_name(artifact)
        || !fs::is_plain_name(version)
        || classifier.is_some_and(|s| !fs::is_plain_name(s))
    {
        return None;
    }
    let classifier = classifier.map(|name| format!("-{name}"));
    Some(format!(
        "{}/{artifact}/{version}/{artifact}-{version}{}.jar",
        group.replace('.', "/"),
        classifier.unwrap_or_default()
    ))
}

impl VersionInfo {
    /// Applies the loader's main class, extra arguments and libraries to the game profile. Loader
    /// libraries replace other versions of the same libraries bundled with the game.
    #[must_use]
    pub fn with_patch(mut self, patch: ResolvedPatch) -> Self {
        let replaced: HashSet<String> = patch
            .libraries
            .iter()
            .map(|library| library_key(&library.name))
            .collect();
        self.libraries
            .retain(|library| !replaced.contains(&library_key(&library.name)));
        let mut libraries = patch.libraries;
        libraries.append(&mut self.libraries);
        self.libraries = libraries;

        self.main_class = patch.main_class;
        if patch.minecraft_arguments.is_some() {
            self.minecraft_arguments = patch.minecraft_arguments;
        }
        if let Some(extra) = patch.arguments {
            let arguments = self.arguments.get_or_insert_with(|| {
                Arguments::legacy(self.minecraft_arguments.as_deref().unwrap_or_default())
            });
            arguments.jvm.extend(extra.jvm);
            arguments.game.extend(extra.game);
        }
        self
    }
}

/// `group:artifact[:classifier]` ignores the version so builds of one library match. Classifiers
/// keep platform-specific natives separate.
fn library_key(name: &str) -> String {
    let name = name.split('@').next().unwrap_or(name);
    let parts: Vec<&str> = name.split(':').collect();
    match parts.as_slice() {
        [group, artifact, _version] => format!("{group}:{artifact}"),
        [group, artifact, _version, classifier, ..] => format!("{group}:{artifact}:{classifier}"),
        _ => name.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn historical_loaders_keep_the_same_ids_in_instances_and_search() {
        use crate::modrinth::Target;
        use crate::mods::ContentKind;
        for (id, tag) in [
            ("legacyfabric", "legacy-fabric"),
            ("ornithe", "ornithe"),
            ("ornithequilt", "ornithe"),
            ("liteloader", "liteloader"),
            ("rift", "rift"),
            ("modloader", "modloader"),
        ] {
            let loader: Loader = serde_json::from_value(id.into()).unwrap();
            assert!(!loader.uses_installer());
            assert_eq!(loader.id(), id);
            assert_eq!(serde_json::to_value(loader).unwrap(), id);
            let target = Target::new(ContentKind::Mod, "1.12.2", Some(loader));
            assert_eq!(target.loaders, [tag]);
        }
    }

    #[test]
    fn incomplete_maven_coordinates_are_not_paths() {
        for invalid in [
            "lib::1.0",
            "org.example:project:",
            "org.example:.::",
            "org:lib:1:bin:extra",
        ] {
            assert!(maven_path(invalid).is_none());
        }
    }

    #[tokio::test]
    async fn historical_releases_only_offer_available_combinations_offline() {
        let client = Client::builder()
            .proxy(reqwest::Proxy::all("http://127.0.0.1:1").unwrap())
            .timeout(Duration::from_millis(100))
            .build()
            .unwrap();
        let dir = tempfile::tempdir().unwrap();
        for (loader, game, wanted) in [
            (Loader::LegacyFabric, "1.8.9", Some("0.20.1")),
            (Loader::LegacyFabric, "1.7.9", None),
            (Loader::Ornithe, "1.0", Some("0.20.1")),
            (Loader::OrnitheQuilt, "1.2.5", None),
            (Loader::OrnitheQuilt, "1.3.1", Some("0.30.2")),
            (Loader::LiteLoader, "1.12.2", Some("1.12.2-SNAPSHOT")),
            (Loader::ModLoader, "1.2.5", Some("1.2.5")),
            (Loader::ModLoader, "1.2.1", None),
            (Loader::Rift, "1.13.1", None),
            (Loader::Rift, "1.13.2", Some("d4cd7b0")),
            (Loader::Ornithe, "26.4.1", None),
        ] {
            let list = releases(&client, loader, game, dir.path()).await.unwrap();
            assert_eq!(
                list.len(),
                usize::from(wanted.is_some()),
                "{loader:?} {game}"
            );
            assert_eq!(list.first().map(|b| b.version.as_str()), wanted);
        }
        assert_eq!(dir.path().read_dir().unwrap().count(), 0);
    }

    #[tokio::test]
    async fn a_recent_list_is_ready_without_contacting_the_provider() {
        let dir = tempfile::tempdir().unwrap();
        let client = Client::builder()
            .proxy(reqwest::Proxy::all("http://127.0.0.1:1").unwrap())
            .build()
            .unwrap();
        for loader in [
            Loader::Quilt,
            Loader::Fabric,
            Loader::Forge,
            Loader::NeoForge,
        ] {
            let path = dir.path().join(format!("{}-1.21.4.json", loader.id()));
            let list = [profile_release("0.30.2".into())];
            std::fs::write(&path, serde_json::to_vec(&list).unwrap()).unwrap();
            let saved = tokio::time::timeout(
                Duration::from_millis(250),
                releases(&client, loader, "1.21.4", dir.path()),
            )
            .await
            .expect("a fresh local list should not wait for HTTP")
            .unwrap();
            assert_eq!(saved, list);
        }
    }

    #[test]
    fn library_pins_cover_only_exact_release_urls() {
        let mut unique = HashSet::new();
        for line in include_str!("loader/libraries.sha1").lines() {
            let (digest, url) = line.split_once("  ").unwrap();
            assert!(http::cacheable_library(url));
            assert!(unique.insert(url));
            assert!(digest.len() == 40 && digest.bytes().all(|b| b.is_ascii_hexdigit()));
            assert_eq!(pinned_checksum(url), Some(digest));
            assert_eq!(pinned_checksum(&format!("{url}?key=x")), None);
            assert_eq!(pinned_checksum(&url.replace(".jar", "-new.jar")), None);
            assert_eq!(pinned_checksum(&url.replace("maven.", "copy.")), None);
        }
        assert!(!unique.is_empty());
    }

    #[tokio::test]
    async fn only_identical_published_libraries_share_a_successful_lookup() {
        let jar = "https://maven.fabricmc.net/net/fabricmc/example/1/example-1.jar";
        let a = checksum_slot(jar).unwrap();
        let b = checksum_slot(jar).unwrap();
        let other = checksum_slot(&jar.replace("example-1.jar", "example-2.jar")).unwrap();
        assert!(Arc::ptr_eq(&a, &b));
        assert!(!Arc::ptr_eq(&a, &other));
        assert!(a.get_or_try_init(|| async { Err(()) }).await.is_err());
        assert!(b.get().is_none());
        let hash = "b".repeat(40);
        let (one, two) = tokio::join!(
            a.get_or_init(|| async { hash.clone() }),
            b.get_or_init(|| async { hash.clone() })
        );
        assert!(std::ptr::eq(one, two));
        for skipped in [
            format!("{jar}?signed=1"),
            jar.replace("example-1", "example-1-SNAPSHOT"),
            jar.replace("maven.fabricmc.net", "other.test"),
            jar.replace("/example/", "/../"),
        ] {
            assert!(checksum_slot(&skipped).is_none());
        }
    }

    #[tokio::test]
    async fn reads_only_real_hashes_from_sha1_files() {
        let hash = "a9993e364706816aba3e25717850c26c9cd0d89d";
        let named = format!("{}  forge.jar\n", hash.to_uppercase());
        let padded = format!("{hash:<4096}");
        let too_long = format!("{padded}\n");
        let base = crate::test_http::serve(&[
            ("/plain.sha1", hash.as_bytes()),
            ("/named.sha1", named.as_bytes()),
            ("/padded.sha1", padded.as_bytes()),
            ("/long.sha1", too_long.as_bytes()),
            ("/page.sha1", b"<!DOCTYPE html><html>unavailable</html>"),
            ("/empty.sha1", b""),
        ])
        .await;
        let client = Client::builder().no_proxy().build().unwrap();
        for path in ["plain", "named", "padded"] {
            let actual = library_checksum(&client, &format!("{base}/{path}"))
                .await
                .ok();
            assert_eq!(actual.as_deref(), Some(hash), "{path}");
        }
        for path in ["long", "page", "empty", "missing"] {
            assert_eq!(
                library_checksum(&client, &format!("{base}/{path}"))
                    .await
                    .ok(),
                None,
                "{path}"
            );
        }
    }

    #[test]
    fn builds_maven_paths() {
        assert_eq!(
            maven_path("net.fabricmc:fabric-loader:0.20.1").unwrap(),
            "net/fabricmc/fabric-loader/0.20.1/fabric-loader-0.20.1.jar"
        );
        assert_eq!(
            maven_path("org.lwjgl:lwjgl:3.3.3:natives-windows").unwrap(),
            "org/lwjgl/lwjgl/3.3.3/lwjgl-3.3.3-natives-windows.jar"
        );
        assert!(maven_path("broken").is_none());
    }

    #[test]
    fn library_keys_drop_the_version() {
        assert_eq!(library_key("org.ow2.asm:asm:9.9"), "org.ow2.asm:asm");
        assert_eq!(
            library_key("org.lwjgl:lwjgl:3.3.3:natives-windows"),
            "org.lwjgl:lwjgl:natives-windows"
        );
        assert_eq!(library_key("broken"), "broken");
    }

    #[test]
    fn patch_replaces_libraries_and_extends_arguments() {
        let version: VersionInfo = serde_json::from_str(
            r#"{
                "id": "1.21.10", "type": "release", "mainClass": "net.minecraft.client.main.Main",
                "assetIndex": { "id": "27", "sha1": "a", "size": 1, "totalSize": 1, "url": "https://example.com" },
                "downloads": { "client": { "sha1": "c", "size": 1, "url": "https://example.com" } },
                "arguments": { "game": ["--demo"], "jvm": ["-cp", "${classpath}"] },
                "libraries": [
                    { "name": "org.ow2.asm:asm:9.6" },
                    { "name": "com.mojang:brigadier:1.3.10" }
                ]
            }"#,
        )
        .unwrap();
        let patch = ResolvedPatch {
            main_class: "net.fabricmc.loader.impl.launch.knot.KnotClient".into(),
            arguments: serde_json::from_str(
                r#"{ "jvm": ["-DFabricMcEmu= net.minecraft.client.main.Main "] }"#,
            )
            .unwrap(),
            minecraft_arguments: None,
            libraries: vec![serde_json::from_str(r#"{ "name": "org.ow2.asm:asm:9.9" }"#).unwrap()],
        };

        let patched = version.with_patch(patch);
        let names: Vec<_> = patched
            .libraries
            .iter()
            .map(|library| library.name.as_str())
            .collect();

        assert_eq!(
            names,
            ["org.ow2.asm:asm:9.9", "com.mojang:brigadier:1.3.10"]
        );
        assert_eq!(
            patched.main_class,
            "net.fabricmc.loader.impl.launch.knot.KnotClient"
        );
        assert_eq!(patched.arguments.unwrap().jvm.len(), 3);
    }

    #[test]
    fn sorts_versions_newest_first() {
        let mut versions = vec![
            "0.30.0-beta.4",
            "0.19.5",
            "0.30.0-beta.10",
            "0.30.0",
            "0.19.10",
            "0.30.0-beta.2",
        ];
        versions.sort_by(|a, b| compare_versions(b, a));

        assert_eq!(
            versions,
            [
                "0.30.0",
                "0.30.0-beta.10",
                "0.30.0-beta.4",
                "0.30.0-beta.2",
                "0.19.10",
                "0.19.5"
            ]
        );
        assert_eq!(compare_versions("21.1.265", "21.1.77"), Ordering::Greater);
        assert_eq!(
            compare_versions("14.23.5.2860", "14.23.5.2860"),
            Ordering::Equal
        );
    }
}
