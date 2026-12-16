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
/// Versions older than the `javaVersion` field all ran on Java 8.
const LEGACY_JAVA: &str = "jre-legacy";

/// Shared folders every instance reuses, so a version is only downloaded once.
#[derive(Debug, Clone)]
pub struct GameDirs {
    pub root: PathBuf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Files,
    Java,
    /// Forge or NeoForge running their installer.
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

/// Downloads the Java a version runs on ahead of time, so its first start does not wait.
pub async fn install_java(client: &Client, dirs: &GameDirs, entry: &VersionEntry) -> Result<()> {
    let version = VersionInfo::fetch(client, entry, &dirs.versions()).await?;
    let (component, major) = java_of(&version);
    java::install_any(client, component, major, &dirs.runtimes(), |_| {}).await?;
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

/// Downloads everything a version needs to start: client, libraries, assets, Java and the
/// mod loader if there is one.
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
    let mut version = VersionInfo::fetch(client, entry, &dirs.versions()).await?;
    if let Some(loader) = loader.filter(|loader| !loader.loader.uses_installer()) {
        let patch = loader::resolved_patch(client, loader, &entry.id, &dirs.versions()).await?;
        version = version.with_patch(patch);
    }
    let env = Environment::current(Features::default());

    let index = fetch_asset_index(client, &version, &dirs.assets()).await?;
    let mut downloads = version.downloads(&env, &dirs.versions(), &dirs.libraries());
    downloads.extend(index.downloads(&dirs.assets()));
    // Starting the game should not hash a gigabyte of assets each time.
    download::download_missing(client, downloads, DOWNLOAD_CONCURRENCY, |progress| {
        on_progress(Stage::Files, progress);
    })
    .await?;

    let (component, major) = java_of(&version);
    let runtimes = dirs.runtimes();
    let managed_java = || {
        java::install_any(client, component, major, &runtimes, |progress| {
            on_progress(Stage::Java, progress);
        })
    };
    let (java, console) = if let Some(path) = java_path {
        (path.to_owned(), None)
    } else {
        let runtime = managed_java().await?;
        (runtime.executable(), Some(runtime.console_executable()))
    };

    if let Some(loader) = loader.filter(|loader| loader.loader.uses_installer()) {
        let patch = forge::install(
            client,
            dirs,
            loader,
            &entry.id,
            async {
                match console {
                    Some(path) => Ok(path),
                    None => Ok(managed_java().await?.console_executable()),
                }
            },
            |progress| on_progress(Stage::Loader, progress),
        )
        .await?;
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

    Ok(Installed {
        version,
        java,
        asset_index: index,
    })
}

impl Installed {
    /// The folder the game reads its assets from. Versions before 1.7.3 want them as plain
    /// files by name, so those get links into the shared store, or copies where links fail.
    pub fn game_assets(&self, dirs: &GameDirs, game_dir: &Path) -> Result<PathBuf> {
        let index = &self.asset_index;
        let target = if index.map_to_resources {
            game_dir.join("resources")
        } else if index.is_virtual {
            dirs.assets()
                .join("virtual")
                .join(&self.version.asset_index.id)
        } else {
            return Ok(dirs.assets());
        };

        let objects = dirs.assets().join("objects");
        for (name, object) in &index.objects {
            if !crate::fs::is_plain_relative(name) || !object.is_valid() {
                continue;
            }
            let path = target.join(name);
            if std::fs::metadata(&path).is_ok_and(|meta| meta.len() == object.size) {
                continue;
            }
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).map_err(|err| Error::io(parent, err))?;
            }
            let source = objects.join(&object.hash[..2]).join(&object.hash);
            let _ = std::fs::remove_file(&path);
            if std::fs::hard_link(&source, &path).is_err() {
                std::fs::copy(&source, &path).map_err(|err| Error::io(&path, err))?;
            }
        }
        Ok(target)
    }
}

async fn fetch_asset_index(
    client: &Client,
    version: &VersionInfo,
    assets_dir: &Path,
) -> Result<AssetIndex> {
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
    async fn rejects_a_missing_or_directory_java_path_before_fetching_files() {
        let root = tempfile::tempdir().unwrap();
        let dirs = GameDirs::new(root.path());
        let mut entry = cached_game(&dirs);
        entry.sha1.clear();
        for path in [root.path().join("missing"), dirs.assets()] {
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
        std::fs::write(&java, []).unwrap();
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

    #[test]
    fn lays_out_old_assets_by_name() {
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
        let target = old.game_assets(&dirs, &game_dir).unwrap();

        assert_eq!(target, game_dir.join("resources"));
        assert_eq!(
            std::fs::read(target.join("sound/step/grass1.ogg")).unwrap(),
            b"ogg"
        );
        assert!(!game_dir.join("escape.ogg").exists());

        let modern = installed(r#"{ "objects": {} }"#);
        assert_eq!(modern.game_assets(&dirs, &game_dir).unwrap(), dirs.assets());
    }
}
