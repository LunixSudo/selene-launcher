mod assets;
pub(crate) mod compat;

use std::path::{Path, PathBuf};

use reqwest::Client;

use crate::download::{self, Progress};
use crate::java;
use crate::loader::{self, LoaderVersion};
use crate::manifest::VersionEntry;
use crate::rules::{self, Environment, Features};
use crate::version::{self, AssetIndex, VersionInfo};
use crate::{Error, Result, forge};

const DOWNLOAD_CONCURRENCY: usize = 32;
/// Use Java 8 for versions that predate the `javaVersion` field.
const LEGACY_JAVA: &str = "jre-legacy";

/// Instances share these folders so each version only downloads once.
#[derive(Debug, Clone)]
pub struct GameDirs {
    pub root: PathBuf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Files,
    Java,
    /// The Forge or NeoForge installer is running.
    Loader,
}

#[derive(Debug, Clone)]
pub struct Installed {
    pub version: VersionInfo,
    pub java: PathBuf,
    pub asset_index: AssetIndex,
}

impl GameDirs {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn assets(&self) -> PathBuf {
        self.root.join("assets")
    }

    pub fn libraries(&self) -> PathBuf {
        self.root.join("libraries")
    }

    pub fn versions(&self) -> PathBuf {
        self.root.join("versions")
    }

    pub fn runtimes(&self) -> PathBuf {
        self.root.join("runtimes")
    }

    pub fn natives(&self, version_id: &str) -> PathBuf {
        self.versions().join(version_id).join("natives")
    }
}

/// Downloads the Java runtime in advance so the player doesn't wait for it on first launch.
pub async fn install_java(client: &Client, dirs: &GameDirs, entry: &VersionEntry) -> Result<()> {
    let version = VersionInfo::fetch(client, entry, &dirs.versions()).await?;
    let (component, major) = java_of(&version);
    Box::pin(java::install_any(
        client,
        component,
        major,
        &dirs.runtimes(),
        |_| {},
    ))
    .await?;
    Ok(())
}

fn java_of(version: &VersionInfo) -> (&str, u32) {
    version
        .java_version
        .as_ref()
        .map_or((LEGACY_JAVA, 8), |java| {
            (java.component.as_str(), java.major_version)
        })
}

/// Downloads the client, libraries, assets, Java runtime and any loader this version needs.
pub async fn install<F>(
    client: &Client,
    dirs: &GameDirs,
    entry: &VersionEntry,
    loader: Option<&LoaderVersion>,
    java_path: Option<&Path>,
    on_progress: F,
) -> Result<Installed>
where
    F: Fn(Stage, Progress) + Sync,
{
    if let Some(path) = java_path {
        java::check_executable(path).await?;
    }
    let versions = dirs.versions();
    let assets = dirs.assets();
    let mut version = VersionInfo::fetch(client, entry, &versions).await?;
    let index = fetch_asset_index(client, &version, &assets);
    let index =
        if let Some(loader) = loader.filter(|loader| !loader.loader.client_installer(&entry.id)) {
            let patch = loader::resolved_patch(client, loader, &version, dirs);
            let (index, patch) = tokio::try_join!(index, patch)?;
            compat::deduplicate_asm(&mut version.libraries, loader.loader, &patch.libraries);
            version = version.with_patch(patch);
            index
        } else {
            index.await?
        };
    let kind = loader.map(|build| build.loader);
    compat::apply(&mut version.libraries, &entry.id, kind);
    let env = Environment::current(Features::default());
    let mut downloads = version.downloads(&env, &versions, &dirs.libraries());
    downloads.extend(index.downloads(&assets));
    let files = |progress| on_progress(Stage::Files, progress);
    if index.map_to_resources || index.is_virtual {
        // Older installations shared writable files with the asset cache.
        download::install_files(
            client,
            downloads,
            DOWNLOAD_CONCURRENCY,
            download::Check::Hash,
            files,
        )
        .await?;
    } else {
        download::download_missing(client, downloads, DOWNLOAD_CONCURRENCY, files).await?;
    }

    let (component, major) = java_of(&version);
    let runtimes = dirs.runtimes();
    let source = compat::runtime(&entry.id, &version.asset_index.id, kind);
    let managed_java = || {
        java::install_from(source, client, component, major, &runtimes, |progress| {
            on_progress(Stage::Java, progress);
        })
    };
    let (java, console) = if let Some(path) = java_path {
        (path.to_owned(), None)
    } else {
        let runtime = managed_java().await?;
        (runtime.executable(), Some(runtime.console_executable()))
    };

    if let Some(loader) = loader.filter(|loader| loader.loader.client_installer(&entry.id)) {
        let mut patch = forge::install(
            client,
            dirs,
            loader,
            &entry.id,
            async {
                match console {
                    Some(path) => Ok(path),
                    None => Ok(Box::pin(managed_java()).await?.console_executable()),
                }
            },
            |progress| {
                let stage = if progress.files_total == 0 {
                    Stage::Loader
                } else {
                    Stage::Files
                };
                on_progress(stage, progress);
            },
        )
        .await?;
        compat::apply(&mut patch.libraries, &entry.id, Some(loader.loader));
        let libraries = patch
            .libraries
            .iter()
            .filter(|library| rules::allowed(&library.rules, &env));
        let downloads = version::library_downloads(libraries, &env, &dirs.libraries());
        download::download_missing(client, downloads, DOWNLOAD_CONCURRENCY, |progress| {
            on_progress(Stage::Files, progress);
        })
        .await?;
        version = version.with_patch(patch);
    }

    // Forge 1.7 supplies its launch arguments through the installer.
    if let Some(kind) = kind {
        loader::prepare_legacy_audio(client, &dirs.libraries(), kind, &mut version).await?;
    } else if index.map_to_resources {
        loader::prepare_alpha_resources(&dirs.libraries(), &mut version).await?;
    }

    Ok(Installed {
        version,
        java,
        asset_index: index,
    })
}

async fn fetch_asset_index(
    client: &Client,
    version: &VersionInfo,
    assets_dir: &Path,
) -> Result<AssetIndex> {
    if !crate::fs::portable_name(&version.asset_index.id) {
        return Err(Error::io(
            assets_dir,
            std::io::ErrorKind::InvalidData.into(),
        ));
    }
    let index = version.asset_index.download(assets_dir);
    let path = index.path.clone();
    download::download_all(client, vec![index], 1, |_| {}).await?;
    let bytes = tokio::fs::read(&path)
        .await
        .map_err(|err| Error::io(&path, err))?;
    Ok(serde_json::from_slice(&bytes)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn installed(index: &str) -> Installed {
        let version = serde_json::from_str(
            r#"{
                "id": "1.5.2", "type": "release", "mainClass": "net.minecraft.client.Minecraft",
                "assetIndex": { "id": "pre-1.6", "sha1": "a", "size": 1, "totalSize": 1, "url": "https://example.com" },
                "downloads": { "client": { "sha1": "c", "size": 1, "url": "https://example.com" } }
            }"#,
        )
        .unwrap();
        Installed {
            version,
            java: PathBuf::from("java"),
            asset_index: serde_json::from_str(index).unwrap(),
        }
    }

    fn cached_game(dirs: &GameDirs) -> VersionEntry {
        let index = br#"{"objects":{}}"#;
        let version = serde_json::json!({
            "id": "test", "type": "release", "mainClass": "Minecraft",
            "assetIndex": { "id": "test", "sha1": download::sha1_bytes(index),
                "size": index.len(), "totalSize": 0, "url": "offline" },
            "downloads": { "client": { "sha1": download::sha1_bytes(b"jar"), "size": 3, "url": "offline" } }
        }).to_string();
        let dir = dirs.versions().join("test");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("test.json"), &version).unwrap();
        std::fs::write(dir.join("test.jar"), b"jar").unwrap();
        let indexes = dirs.assets().join("indexes");
        std::fs::create_dir_all(&indexes).unwrap();
        std::fs::write(indexes.join("test.json"), index).unwrap();
        VersionEntry {
            id: "test".into(),
            kind: crate::manifest::VersionKind::Release,
            url: "offline".into(),
            sha1: download::sha1_bytes(version.as_bytes()),
            time: jiff::Timestamp::UNIX_EPOCH,
            release_time: jiff::Timestamp::UNIX_EPOCH,
            compliance_level: 0,
        }
    }

    #[tokio::test]
    async fn rejects_invalid_java_executables_before_fetching_files() {
        let root = tempfile::tempdir().unwrap();
        let dirs = GameDirs::new(root.path());
        let mut entry = cached_game(&dirs);
        entry.sha1.clear();
        let empty = root.path().join("empty");
        std::fs::write(&empty, []).unwrap();
        for path in [root.path().join("missing"), dirs.assets(), empty] {
            let result = install(&Client::new(), &dirs, &entry, None, Some(&path), |_, _| {}).await;
            assert!(matches!(result, Err(Error::JavaNotFound(file)) if file == path));
        }
    }

    #[tokio::test]
    async fn manual_java_works_offline_with_vanilla_and_installed_loaders() {
        use crate::loader::Loader;

        let root = tempfile::tempdir().unwrap();
        let dirs = GameDirs::new(root.path());
        let entry = cached_game(&dirs);
        let java = root.path().join("custom java");
        std::fs::write(&java, b"java").unwrap();
        let client = Client::new();
        for (loader, id) in [
            (None, ""),
            (Some(Loader::Forge), "test-forge-1"),
            (Some(Loader::NeoForge), "neoforge-1"),
        ] {
            let loader = loader.map(|loader| {
                let path = dirs.versions().join(id);
                std::fs::create_dir_all(&path).unwrap();
                std::fs::write(
                    path.join(format!("{id}.json")),
                    br#"{"mainClass":"Loader"}"#,
                )
                .unwrap();
                LoaderVersion {
                    loader,
                    version: "1".into(),
                }
            });
            let installed = install(
                &client,
                &dirs,
                &entry,
                loader.as_ref(),
                Some(&java),
                |stage, _| {
                    assert_ne!(stage, Stage::Java);
                },
            )
            .await
            .unwrap();
            assert_eq!(installed.java, java);
            assert_eq!(
                installed.version.main_class,
                if loader.is_some() {
                    "Loader"
                } else {
                    "Minecraft"
                }
            );
            assert!(!dirs.runtimes().exists());
        }
    }

    #[tokio::test]
    async fn classic_looks_for_sounds_inside_its_own_minecraft_folder() {
        let root = tempfile::tempdir().unwrap();
        let dirs = GameDirs::new(root.path().join("shared"));
        let game = root.path().join("instance");
        let mut client = installed(r#"{"map_to_resources":true,"objects":{}}"#);
        client.version.kind = crate::manifest::VersionKind::OldAlpha;
        client.version.id = "c0.30_01c".into();
        let hash = download::sha1_bytes(b"step");
        let file = dirs.assets().join("objects").join(&hash[..2]).join(&hash);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, b"step").unwrap();
        let name = "sound/step/grass1.ogg";
        client
            .asset_index
            .objects
            .insert(name.into(), version::AssetObject { hash, size: 4 });
        let target = client.game_assets(&dirs, &game).await.unwrap();
        let home = if cfg!(target_os = "macos") {
            "Library/Application Support/minecraft"
        } else {
            ".minecraft"
        };
        assert_eq!(target, game.join(home).join("resources"));
        assert_eq!(std::fs::read(target.join(name)).unwrap(), b"step");
        assert!(!game.join("resources").exists());
        #[cfg(unix)]
        {
            let other = root.path().join("other instance");
            let outside = root.path().join("outside");
            let link = other.join(home);
            std::fs::create_dir_all(link.parent().unwrap()).unwrap();
            std::fs::create_dir(&outside).unwrap();
            std::os::unix::fs::symlink(&outside, &link).unwrap();
            assert!(client.game_assets(&dirs, &other).await.is_err());
            assert!(!outside.join("resources").exists());
        }
        client.version.id = "inf-20100618".into();
        assert_eq!(
            client.game_assets(&dirs, &game).await.unwrap(),
            game.join("resources")
        );
    }

    #[tokio::test]
    async fn writing_to_a_resource_cannot_change_another_instance() {
        let root = tempfile::tempdir().unwrap();
        let dirs = GameDirs::new(root.path().join("shared"));
        let source = dirs
            .assets()
            .join("objects/ab/abcdef0123456789abcdef0123456789abcdef01");
        std::fs::create_dir_all(source.parent().unwrap()).unwrap();
        std::fs::write(&source, b"ogg").unwrap();
        let old = installed(
            r#"{ "map_to_resources": true, "objects": {
                "music.ogg": { "hash": "abcdef0123456789abcdef0123456789abcdef01", "size": 3 }
            } }"#,
        );
        let first = old
            .game_assets(&dirs, &root.path().join("first"))
            .await
            .unwrap();
        let other = root.path().join("second");
        let linked = other.join("resources/music.ogg");
        std::fs::create_dir_all(linked.parent().unwrap()).unwrap();
        std::fs::hard_link(&source, &linked).unwrap();
        old.game_assets(&dirs, &other).await.unwrap();

        std::fs::write(first.join("music.ogg"), b"custom").unwrap();
        assert_eq!(std::fs::read(&source).unwrap(), b"ogg");
        std::fs::write(&linked, b"new").unwrap();
        assert_eq!(std::fs::read(&source).unwrap(), b"ogg");
        old.game_assets(&dirs, &root.path().join("first"))
            .await
            .unwrap();
        assert_eq!(std::fs::read(first.join("music.ogg")).unwrap(), b"custom");
    }

    #[tokio::test]
    async fn repairs_a_virtual_asset_even_if_the_size_matches() {
        let root = tempfile::tempdir().unwrap();
        let dirs = GameDirs::new(root.path().join("shared"));
        let cached = dirs.assets().join("virtual/pre-1.6/music.ogg");
        std::fs::create_dir_all(cached.parent().unwrap()).unwrap();
        std::fs::write(&cached, b"bad").unwrap();
        let hash = download::sha1_bytes(b"ogg");
        let source = dirs.assets().join("objects").join(&hash[..2]).join(&hash);
        std::fs::create_dir_all(source.parent().unwrap()).unwrap();
        std::fs::write(source, b"ogg").unwrap();
        let old = installed(
            &serde_json::json!({
                "virtual": true,
                "objects": { "music.ogg": { "hash": hash, "size": 3 } }
            })
            .to_string(),
        );
        old.game_assets(&dirs, root.path()).await.unwrap();
        assert_eq!(std::fs::read(cached).unwrap(), b"ogg");
    }

    #[tokio::test]
    async fn failed_legacy_asset_repairs_keep_existing_files() {
        let root = tempfile::tempdir().unwrap();
        let dirs = GameDirs::new(root.path().join("shared"));
        let cached = dirs.assets().join("virtual/pre-1.6/music.ogg");
        std::fs::create_dir_all(cached.parent().unwrap()).unwrap();
        std::fs::write(&cached, b"previous").unwrap();
        let old = installed(
            r#"{ "virtual": true, "objects": {
                "music.ogg": { "hash": "abcdef0123456789abcdef0123456789abcdef01", "size": 3 }
            } }"#,
        );
        assert!(old.game_assets(&dirs, root.path()).await.is_err());
        assert_eq!(std::fs::read(cached).unwrap(), b"previous");
    }

    #[tokio::test]
    async fn lays_out_old_assets_by_name() {
        let root = tempfile::tempdir().unwrap();
        let dirs = GameDirs::new(root.path().join("shared"));
        let game_dir = root.path().join("game");
        let object = dirs
            .assets()
            .join("objects/ab/abcdef0123456789abcdef0123456789abcdef01");
        std::fs::create_dir_all(object.parent().unwrap()).unwrap();
        std::fs::write(&object, b"ogg").unwrap();

        let old = installed(
            r#"{ "map_to_resources": true, "objects": {
                "sound/step/grass1.ogg": { "hash": "abcdef0123456789abcdef0123456789abcdef01", "size": 3 },
                "../escape.ogg": { "hash": "abcdef0123456789abcdef0123456789abcdef01", "size": 3 }
            } }"#,
        );
        let target = old.game_assets(&dirs, &game_dir).await.unwrap();

        assert_eq!(target, game_dir.join("resources"));
        assert_eq!(
            std::fs::read(target.join("sound/step/grass1.ogg")).unwrap(),
            b"ogg"
        );
        assert!(!game_dir.join("escape.ogg").exists());

        let modern = installed(r#"{ "objects": {} }"#);
        assert_eq!(
            modern.game_assets(&dirs, &game_dir).await.unwrap(),
            dirs.assets()
        );
    }
}
