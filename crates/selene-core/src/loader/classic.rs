//! Client profiles for older versions. The catalog pins library files. It can't add JVM
//! arguments or choose a main class.

pub(super) mod audio;
pub(super) mod fml;

use std::collections::HashMap;
use std::path::Path;
use std::sync::LazyLock;

use futures_util::{StreamExt, TryStreamExt, stream};
use reqwest::Client;
use serde::Deserialize;
use sha2::{Digest, Sha256};

use super::{Loader, LoaderRelease, LoaderVersion, ResolvedPatch, maven_path};
use crate::version::{Argument, Arguments, Artifact, Library, LibraryDownloads, VersionInfo};
use crate::{Error, Result, download, fs, http};

const LOADERS: [Loader; 6] = [
    Loader::LegacyFabric,
    Loader::Ornithe,
    Loader::OrnitheQuilt,
    Loader::LiteLoader,
    Loader::Rift,
    Loader::ModLoader,
];

static CATALOG: LazyLock<Catalog> = LazyLock::new(|| {
    serde_json::from_str(include_str!("classic.json")).expect("invalid bundled loader catalog")
});

#[derive(Deserialize)]
struct Catalog {
    standard: HashMap<Loader, Vec<String>>,
    shared: Shared,
    profiles: HashMap<Loader, HashMap<String, Profile>>,
    artifacts: HashMap<String, Pin>,
    fml: HashMap<String, Pin>,
}

#[derive(Deserialize)]
struct Shared {
    fabric: Vec<String>,
    quilt: Vec<String>,
}

#[derive(Deserialize)]
struct Profile {
    version: String,
    libraries: Vec<String>,
    #[serde(default)]
    files: Vec<String>,
}

#[derive(Deserialize)]
struct Pin {
    url: String,
    size: u64,
    sha256: String,
}

fn profile(loader: Loader, game: &str) -> Option<&'static Profile> {
    CATALOG.profiles.get(&loader)?.get(game)
}

pub(super) fn bundled(loader: Loader, game: &str) -> bool {
    loader.is_historical() || (loader == Loader::Forge && profile(loader, game).is_some())
}

/// Complete picker options for releases with a historical profile. Leave other releases
/// to the regular loader indexes.
pub fn historical_loaders(game: &str) -> Vec<Loader> {
    let mut extra = LOADERS
        .into_iter()
        .filter(|&loader| profile(loader, game).is_some())
        .peekable();
    if extra.peek().is_none() {
        return Vec::new();
    }
    let standard = [Loader::Fabric, Loader::Forge, Loader::Quilt]
        .into_iter()
        .filter(|loader| {
            CATALOG
                .standard
                .get(loader)
                .is_some_and(|ids| ids.iter().any(|v| v == game))
                || profile(*loader, game).is_some()
        });
    standard.chain(extra).collect()
}

pub(super) fn releases(loader: Loader, game: &str) -> Vec<LoaderRelease> {
    profile(loader, game)
        .into_iter()
        .map(|p| LoaderRelease {
            version: p.version.clone(),
            stable: !(p.version.ends_with("-SNAPSHOT")
                || (loader == Loader::Rift && game == "1.13.2")),
            recommended: false,
        })
        .collect()
}

fn chosen(build: &LoaderVersion, game: &str) -> Result<&'static Profile> {
    profile(build.loader, game)
        .filter(|p| p.version == build.version)
        .ok_or(Error::NoLoader)
}

pub(super) fn validate(build: &LoaderVersion, game: &str) -> Result<()> {
    chosen(build, game).map(drop)
}

fn coordinates(loader: Loader, profile: &Profile) -> impl Iterator<Item = &String> {
    let common: &[String] = match loader {
        Loader::LegacyFabric | Loader::Ornithe => &CATALOG.shared.fabric,
        Loader::OrnitheQuilt => &CATALOG.shared.quilt,
        _ => &[],
    };
    common.iter().chain(&profile.libraries)
}

fn installed(name: &str, relative: String, size: u64) -> Library {
    Library {
        name: name.to_owned(),
        downloads: LibraryDownloads {
            artifact: Some(Artifact {
                path: Some(relative),
                size,
                sha1: String::new(),
                url: String::new(),
            }),
            ..Default::default()
        },
        rules: Vec::new(),
        natives: HashMap::new(),
    }
}

async fn cache_helper(root: &Path, relative: &str, bytes: &[u8]) -> Result<()> {
    let dest = root.join(relative);
    let _guard = fs::lock_directory(&dest).await;
    fs::check_unlinked(root, Path::new(relative))?;
    if !tokio::fs::metadata(&dest)
        .await
        .is_ok_and(|m| m.is_file() && m.len() == bytes.len() as u64)
        || !tokio::fs::read(&dest).await.is_ok_and(|data| data == bytes)
    {
        fs::write_atomic(&dest, bytes).await?;
    }
    Ok(())
}

async fn classic_client(root: &Path, loader: Option<Loader>) -> Result<Library> {
    const JAR: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/selene-classic.jar"));
    const CLASSPATH: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/classpath.jar"));
    let digest = download::hex(&Sha256::digest(JAR));
    let folder = format!("selene-classic/{}", &digest[..16]);
    let helper = format!("{folder}/selene-classic.jar");
    cache_helper(root, &helper, JAR).await?;
    let (relative, size) = if loader == Some(Loader::Forge) {
        let entry = format!("{folder}/classpath.jar");
        cache_helper(root, &entry, CLASSPATH).await?;
        (entry, CLASSPATH.len())
    } else {
        (helper, JAR.len())
    };
    Ok(installed(
        "io.github.lunixsudo:selene-classic:1",
        relative,
        size as u64,
    ))
}

// Alpha 1.1.2_01 switched to an XML index and can already load sounds from disk.
pub(crate) async fn prepare_alpha_resources(root: &Path, game: &mut VersionInfo) -> Result<()> {
    if game.kind == crate::manifest::VersionKind::OldAlpha
        && game.asset_index.id == "pre-1.6"
        && game.main_class == "net.minecraft.launchwrapper.Launch"
        && matches!(
            game.id.as_str(),
            "c0.30_01c"
                | "inf-20100618"
                | "a1.0.4"
                | "a1.0.5_01"
                | "a1.0.11"
                | "a1.0.14"
                | "a1.0.15"
                | "a1.0.16"
                | "a1.0.17_02"
                | "a1.0.17_04"
                | "a1.1.0"
                | "a1.1.2"
        )
    {
        game.libraries.insert(0, classic_client(root, None).await?);
        game.main_class = "io.github.lunixsudo.selene.AlphaResources".into();
    }
    Ok(())
}

impl Pin {
    async fn install(&self, client: &Client, root: &Path, name: &str) -> Result<Library> {
        let path = maven_path(name).ok_or(Error::NoLoader)?;
        let file = path.rsplit('/').next().ok_or(Error::NoLoader)?;
        let relative = self.cache(client, root, file).await?;
        // Already verified here. Keep this on the classpath and out of the SHA-1 queue.
        Ok(installed(name, relative, self.size))
    }

    fn relative(&self, file: &str) -> Result<String> {
        if !fs::portable_name(file)
            || self.sha256.len() != 64
            || !self.sha256.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err(Error::NoLoader);
        }
        // A LiteLoader snapshot or Rift mixin can have the same Maven name as a different build.
        Ok(format!("selene-classic/{}/{file}", &self.sha256[..16]))
    }

    async fn cache(&self, client: &Client, root: &Path, file: &str) -> Result<String> {
        let relative = self.relative(file)?;
        let dest = root.join(&relative);
        let _guard = fs::lock_directory(&dest).await;
        fs::check_unlinked(root, Path::new(&relative))?;
        if !self.matches(&dest).await {
            let parent = dest.parent().ok_or(Error::NoLoader)?;
            tokio::fs::create_dir_all(parent)
                .await
                .map_err(|e| Error::io(parent, e))?;
            let sources = self.sources();
            if sources.is_empty() {
                return Err(Error::NoDownloadSources);
            }
            download::Artifact::exact(&dest, self.size, &self.sha256)
                .fetch::<Sha256>(client, &sources, |_| {})
                .await?;
        }
        Ok(relative)
    }

    fn sources(&self) -> Vec<String> {
        if let Some(name) = self
            .url
            .strip_prefix("https://files.prismlauncher.org/fmllibs/")
        {
            return http::with_copies(
                Vec::new(),
                [
                    self.url.clone(),
                    format!("https://files.multimc.org/fmllibs/{name}"),
                ],
            );
        }
        if self
            .url
            .starts_with("https://master.dl.sourceforge.net/project/minecraftforge/")
            && let Some(file) = self.url.rsplit('/').next()
        {
            // SourceForge sometimes serves a download page even on the direct URL.
            let archive = format!(
                "https://b2.mcarchive.net/file/mcarchive/{}/{file}",
                self.sha256
            );
            return http::with_copies(vec![self.url.clone()], [archive]);
        }
        if let Some(path) = self
            .url
            .strip_prefix("https://bmclapi2.bangbang93.com/maven/")
        {
            // Retrying the same URL can send us back to the same offline campus mirror.
            return http::with_copies(
                Vec::new(),
                [
                    self.url.clone(),
                    format!("https://mirrors.nju.edu.cn/bmclapi/{path}"),
                    format!("https://mirrors.ustc.edu.cn/bmclapi/{path}"),
                ],
            );
        }
        if self.url.starts_with("https://b2.mcarchive.net/") {
            return http::with_copies(Vec::new(), [self.url.clone()]);
        }
        http::file_sources(&self.url, true)
    }

    async fn matches(&self, path: &Path) -> bool {
        if !tokio::fs::metadata(path)
            .await
            .is_ok_and(|m| m.is_file() && m.len() == self.size)
        {
            return false;
        }
        download::matches_sha256(path, self.size, &self.sha256)
            .await
            .unwrap_or(false)
    }
}

fn needs_directory_helper(loader: Loader, game: &VersionInfo) -> bool {
    if game.asset_index.id != "pre-1.6" {
        return false;
    }
    // Forge 1.3.1 still reads the Minecraft directory before LaunchWrapper sets it.
    loader == Loader::ModLoader
        || (loader == Loader::Forge
            && matches!(
                game.id.as_str(),
                "1.0" | "1.1" | "1.2.3" | "1.2.4" | "1.2.5" | "1.3.1"
            ))
}

fn launch(loader: Loader, game: &VersionInfo, libraries: Vec<Library>) -> Result<ResolvedPatch> {
    let mut args = Arguments {
        game: Vec::new(),
        jvm: Vec::new(),
    };
    let mut minecraft_arguments = None;
    let applet = game.asset_index.id == "pre-1.6";
    if applet {
        args.jvm.push(Argument::Plain(
            "-Dminecraft.applet.TargetDirectory=${game_directory}".into(),
        ));
    }
    let main = match loader {
        Loader::LegacyFabric | Loader::Ornithe | Loader::OrnitheQuilt => {
            let quilt = loader == Loader::OrnitheQuilt;
            if loader != Loader::LegacyFabric {
                let key = if quilt { "loader" } else { "fabric" };
                let version = if game.id == "1.0" { "1.0.0" } else { &game.id };
                args.jvm
                    .push(Argument::Plain(format!("-D{key}.fixPackageAccess=true")));
                args.jvm
                    .push(Argument::Plain(format!("-D{key}.gameVersion={version}")));
            }
            if applet {
                // Knot takes named arguments even on versions where LaunchWrapper takes two positional ones.
                minecraft_arguments = Some(concat!(
                    "--username ${auth_player_name} --accessToken ${auth_access_token} --uuid ${auth_uuid} ",
                    "--version ${version_name} --gameDir ${game_directory} --assetsDir ${game_assets} ",
                    "--assetIndex ${assets_index_name}"
                ).to_owned());
            }
            if quilt {
                "org.quiltmc.loader.impl.launch.knot.KnotClient"
            } else {
                "net.fabricmc.loader.impl.launch.knot.KnotClient"
            }
        }
        Loader::LiteLoader | Loader::Rift => {
            let tweaker = if loader == Loader::LiteLoader {
                "com.mumfrey.liteloader.launch.LiteLoaderTweaker"
            } else {
                "org.dimdev.riftloader.launch.RiftLoaderClientTweaker"
            };
            args.game = ["--tweakClass", tweaker]
                .map(|s| Argument::Plain(s.to_owned()))
                .into();
            if loader == Loader::LiteLoader && applet {
                // LaunchWrapper 1.8 sets the folder after the game thread starts. 1.12 sets it first.
                args.game.extend(
                    ["--tweakClass", "net.minecraft.launchwrapper.VanillaTweaker"]
                        .map(|s| Argument::Plain(s.to_owned())),
                );
            }
            "net.minecraft.launchwrapper.Launch"
        }
        Loader::Forge | Loader::ModLoader if needs_directory_helper(loader, game) => {
            "io.github.lunixsudo.selene.ClassicClient"
        }
        Loader::Forge if !applet => {
            args.game = ["--tweakClass", "cpw.mods.fml.common.launcher.FMLTweaker"]
                .map(|s| Argument::Plain(s.to_owned()))
                .into();
            "net.minecraft.launchwrapper.Launch"
        }
        Loader::Forge | Loader::ModLoader => &game.main_class,
        _ => return Err(Error::NoLoader),
    };
    Ok(ResolvedPatch {
        main_class: main.to_owned(),
        arguments: Some(args),
        minecraft_arguments,
        libraries,
    })
}

pub(super) async fn patch(
    client: &Client,
    build: &LoaderVersion,
    game: &VersionInfo,
    root: &Path,
) -> Result<ResolvedPatch> {
    let p = chosen(build, &game.id)?;
    let tasks: Vec<_> = coordinates(build.loader, p)
        .map(|name| async move {
            let pin = CATALOG.artifacts.get(name).ok_or(Error::NoLoader)?;
            pin.install(client, root, name).await
        })
        .collect();
    let mut libraries: Vec<_> = stream::iter(tasks).buffered(6).try_collect().await?;
    fml::cache(client, root, p).await?;
    if needs_directory_helper(build.loader, game) {
        libraries.insert(0, classic_client(root, Some(build.loader)).await?);
    }
    launch(build.loader, game, libraries)
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn only_a_hex_digest_can_name_the_cache_directory() {
        let mut pin = Pin {
            size: 3,
            url: "https://example.org/a.jar".into(),
            sha256: "../".repeat(21) + "0",
        };
        assert!(pin.relative("a.jar").is_err());
        pin.sha256 = "0".repeat(63) + "z";
        assert!(pin.relative("a.jar").is_err());
        pin.sha256 = "f".repeat(64);
        assert!(pin.relative("a.jar").is_ok());
        assert!(pin.relative("../a.jar").is_err());
    }

    #[test]
    fn the_catalog_has_a_pin_for_every_library_and_no_orphans() {
        let mut used = HashSet::new();
        let mut counts = 0;
        assert_eq!(CATALOG.profiles.len(), LOADERS.len() + 1);
        for loader in LOADERS.into_iter().chain([Loader::Forge]) {
            assert!(loader == Loader::Forge || loader.is_historical());
            for (game, profile) in &CATALOG.profiles[&loader] {
                assert!(historical_loaders(game).contains(&loader));
                assert!(crate::maven::valid_version(&profile.version));
                let mut seen = HashSet::new();
                for name in coordinates(loader, profile) {
                    assert!(seen.insert(name));
                    assert!(maven_path(name).is_some());
                    let pin = &CATALOG.artifacts[name];
                    assert!(pin.url.starts_with("https://"));
                    let extension = Path::new(&pin.url).extension().and_then(|v| v.to_str());
                    assert!(matches!(extension, Some("jar" | "zip")));
                    assert!(pin.size > 0 && pin.size < 16 * 1024 * 1024);
                    assert_eq!(pin.sha256.len(), 64);
                    assert!(pin.sha256.bytes().all(|b| b.is_ascii_hexdigit()));
                    used.insert(name);
                }
                assert!(!seen.is_empty());
                counts += 1;
            }
        }
        assert_eq!(used.len(), CATALOG.artifacts.len());
        assert_eq!(counts, 204);
        for (loader, games) in &CATALOG.standard {
            assert!(!loader.is_historical());
            for id in games {
                assert!(historical_loaders(id).contains(loader));
            }
        }
        assert_eq!(historical_loaders("1.14.4-pre1"), []);
        assert_eq!(historical_loaders("1.15"), []);
    }

    #[test]
    fn only_list_loaders_that_ship_for_the_selected_release() {
        use Loader::*;
        assert_eq!(historical_loaders("1.0"), [Forge, Ornithe, ModLoader]);
        assert_eq!(historical_loaders("1.7.9"), [Ornithe, OrnitheQuilt]);
        assert_eq!(
            historical_loaders("1.8.9"),
            [Forge, LegacyFabric, Ornithe, OrnitheQuilt, LiteLoader]
        );
        assert_eq!(
            historical_loaders("1.14.4"),
            [Fabric, Forge, Quilt, Ornithe, OrnitheQuilt]
        );
        assert_eq!(historical_loaders("26.4.1"), []);
    }

    fn applet_game() -> VersionInfo {
        serde_json::from_value(serde_json::json!({
            "id": "1.5.2", "type": "release", "mainClass": "net.minecraft.launchwrapper.Launch",
            "assetIndex": { "id": "pre-1.6", "sha1": "a", "size": 1, "totalSize": 1, "url": "" },
            "downloads": { "client": { "sha1": "a", "size": 1, "url": "" } },
            "minecraftArguments": "${auth_player_name} ${auth_session} --gameDir ${game_directory} --assetsDir ${game_assets}"
        })).unwrap()
    }

    #[tokio::test]
    async fn only_clients_that_read_the_text_resource_list_use_the_local_index() {
        use crate::manifest::VersionKind;

        let dir = tempfile::tempdir().unwrap();
        let mut game = applet_game();
        game.kind = VersionKind::OldAlpha;
        for id in ["c0.30_01c", "inf-20100618", "a1.0.4", "a1.1.2"] {
            let mut client = game.clone();
            client.id = id.into();
            prepare_alpha_resources(dir.path(), &mut client)
                .await
                .unwrap();
            assert_eq!(
                client.main_class,
                "io.github.lunixsudo.selene.AlphaResources"
            );
            assert_eq!(client.minecraft_arguments, game.minecraft_arguments);
            assert_eq!(client.libraries.len(), 1);
            let helper = client.libraries[0].downloads.artifact.as_ref().unwrap();
            let path = dir.path().join(helper.path.as_ref().unwrap());
            let mut jar = crate::archive::open(&path).unwrap();
            assert!(
                jar.by_name("io/github/lunixsudo/selene/AlphaResources.class")
                    .is_ok()
            );
        }

        for id in [
            "rd-132211",
            "c0.0.13a",
            "a1.1.2_01",
            "a1.2.6",
            "b1.0",
            "1.0",
        ] {
            let mut client = game.clone();
            client.id = id.into();
            prepare_alpha_resources(dir.path(), &mut client)
                .await
                .unwrap();
            assert_eq!(client.main_class, game.main_class);
            assert!(client.libraries.is_empty());
        }

        game.id = "a1.0.4".into();
        for (kind, assets, main) in [
            (
                VersionKind::Release,
                "pre-1.6",
                "net.minecraft.launchwrapper.Launch",
            ),
            (
                VersionKind::OldAlpha,
                "legacy",
                "net.minecraft.launchwrapper.Launch",
            ),
            (VersionKind::OldAlpha, "pre-1.6", "example.CustomClient"),
        ] {
            game.kind = kind;
            game.asset_index.id = assets.into();
            game.main_class = main.into();
            prepare_alpha_resources(dir.path(), &mut game)
                .await
                .unwrap();
            assert_eq!(game.main_class, main);
            assert!(game.libraries.is_empty());
        }
    }

    #[test]
    fn forge_pins_the_early_client_builds() {
        for (game, version) in [
            ("1.0", "1.2.5"),
            ("1.5.2", "7.8.1.738"),
            ("1.6.4", "9.11.1.1345"),
        ] {
            assert!(historical_loaders(game).contains(&Loader::Forge));
            let list = releases(Loader::Forge, game);
            assert_eq!(list.len(), 1);
            assert_eq!(list[0].version, version);
            let mismatch = LoaderVersion {
                loader: Loader::Forge,
                version: "1.2.3.4".into(),
            };
            assert!(mismatch.check_game(game).is_err());
        }
        assert!(!historical_loaders("1.2.2").contains(&Loader::Forge));
        assert!(profile(Loader::Forge, "1.7.2").is_none());
    }

    #[test]
    fn only_early_forge_uses_the_directory_helper() {
        let mut game = applet_game();
        game.id = "1.2.4".into();
        let patch = launch(Loader::Forge, &game, Vec::new()).unwrap();
        assert_eq!(patch.main_class, "io.github.lunixsudo.selene.ClassicClient");
        game.id = "1.6.4".into();
        game.asset_index.id = "legacy".into();
        let patch = launch(Loader::Forge, &game, Vec::new()).unwrap();
        assert_eq!(patch.main_class, "net.minecraft.launchwrapper.Launch");
        assert!(matches!(
            patch.arguments.unwrap().game.as_slice(),
            [Argument::Plain(flag), Argument::Plain(tweaker)] if flag == "--tweakClass" && tweaker == "cpw.mods.fml.common.launcher.FMLTweaker"
        ));
    }

    #[test]
    fn liteloader_uses_the_instance_folder_before_1_6() {
        let game = applet_game();
        let profile = profile(Loader::LiteLoader, &game.id).unwrap();
        for library in [
            "net.minecraft:launchwrapper:1.12",
            "org.apache.logging.log4j:log4j-api:2.25.6",
            "org.apache.logging.log4j:log4j-core:2.25.6",
        ] {
            assert!(
                profile.libraries.iter().any(|lib| lib == library),
                "{library}"
            );
        }
        let patch = launch(Loader::LiteLoader, &game, Vec::new()).unwrap();
        let args = patch.arguments.unwrap();
        let extra: Vec<_> = args
            .game
            .iter()
            .filter_map(|s| match s {
                Argument::Plain(value) => Some(value.as_str()),
                Argument::Conditional { .. } => None,
            })
            .collect();
        assert_eq!(
            extra,
            [
                "--tweakClass",
                "com.mumfrey.liteloader.launch.LiteLoaderTweaker",
                "--tweakClass",
                "net.minecraft.launchwrapper.VanillaTweaker",
            ]
        );
    }

    #[test]
    fn modloader_reads_its_own_jar_as_a_file() {
        let game = applet_game();
        let patch = launch(Loader::ModLoader, &game, Vec::new()).unwrap();
        assert_eq!(patch.main_class, "io.github.lunixsudo.selene.ClassicClient");
    }

    #[tokio::test]
    async fn sound_reload_keeps_the_loader_entry_point_and_arguments() {
        use Loader::*;

        let dir = tempfile::tempdir().unwrap();
        let client = Client::new();
        for (loader, id, affected) in [
            (ModLoader, "1.6.1", true),
            (ModLoader, "1.6.2", true),
            (Forge, "1.6.2", true),
            (LiteLoader, "1.6.2", true),
            (LiteLoader, "1.6.4", true),
            (Forge, "1.6.4", false),
            (Forge, "1.7.2", false),
            (Ornithe, "1.6.2", false),
            (LegacyFabric, "1.6.1", false),
            (LiteLoader, "1.5.2", false),
        ] {
            let mut game = applet_game();
            game.id = id.into();
            if id != "1.5.2" {
                game.asset_index.id = "legacy".into();
                game.main_class = "net.minecraft.client.main.Main".into();
                game.minecraft_arguments = Some("--gameDir demo".into());
            }
            let patch = launch(loader, &game, Vec::new()).unwrap();
            let mut game = game.with_patch(patch);
            let original = game.main_class.clone();
            let args = serde_json::to_value(&game.arguments.as_ref().unwrap().game).unwrap();
            audio::prepare_legacy_audio(&client, dir.path(), loader, &mut game)
                .await
                .unwrap();
            if !affected {
                assert_eq!(game.main_class, original);
                assert!(game.libraries.is_empty());
                continue;
            }
            assert_eq!(game.main_class, "io.github.lunixsudo.selene.SoundReload");
            let after = game.arguments.unwrap().game;
            assert!(matches!(&after[0], Argument::Plain(name) if name == &original));
            assert_eq!(serde_json::to_value(&after[1..]).unwrap(), args);
            assert_eq!(game.libraries.len(), 1);
        }
    }

    #[tokio::test]
    async fn forge_repairs_both_helper_jars_and_uses_the_games_launchwrapper() {
        let dir = tempfile::tempdir().unwrap();
        let entry = classic_client(dir.path(), Some(Loader::Forge))
            .await
            .unwrap();
        let path = dir
            .path()
            .join(entry.downloads.artifact.unwrap().path.unwrap());
        assert!(path.ends_with("classpath.jar"));
        let helper = path.with_file_name("selene-classic.jar");
        {
            let jar = crate::archive::open(&helper).unwrap();
            let names = jar
                .file_names()
                .collect::<std::result::Result<Vec<_>, _>>()
                .unwrap();
            assert!(
                names
                    .iter()
                    .all(|name| name.starts_with("io/github/lunixsudo/selene/"))
            );
            assert!(names.iter().any(|name| name.ends_with("/ForgeSound.class")));
        }
        let manifest = std::fs::read(&path).unwrap();
        let classes = std::fs::read(&helper).unwrap();
        std::fs::write(&path, vec![0; manifest.len()]).unwrap();
        std::fs::write(&helper, vec![0; classes.len()]).unwrap();
        classic_client(dir.path(), Some(Loader::Forge))
            .await
            .unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), manifest);
        assert_eq!(std::fs::read(&helper).unwrap(), classes);
    }

    #[tokio::test]
    async fn forge_initializes_its_own_tweaker_before_the_sound_helper() {
        let dir = tempfile::tempdir().unwrap();
        let client = Client::new();
        let mut game = applet_game();
        game.minecraft_arguments =
            Some("--tweakClass cpw.mods.fml.common.launcher.FMLTweaker".into());
        game.libraries.push(installed(
            "org.apache.logging.log4j:log4j-core:2.0-beta9-fixed",
            "log4j-core.jar".into(),
            1,
        ));
        for id in ["1.7.2", "1.7.10"] {
            let mut profile = game.clone();
            profile.id = id.into();
            profile.asset_index.id = if id == "1.7.2" { "legacy" } else { id }.into();
            audio::prepare_legacy_audio(&client, dir.path(), Loader::Forge, &mut profile)
                .await
                .unwrap();
            assert_eq!(profile.main_class, game.main_class);
            assert_eq!(profile.libraries.len(), 2);
            let args = profile.arguments.unwrap();
            let names: Vec<_> = args
                .game
                .iter()
                .filter_map(|arg| match arg {
                    Argument::Plain(name) => Some(name.as_str()),
                    Argument::Conditional { .. } => None,
                })
                .collect();
            assert_eq!(
                names,
                [
                    "--tweakClass",
                    "cpw.mods.fml.common.launcher.FMLTweaker",
                    "--tweakClass",
                    "io.github.lunixsudo.selene.ForgeSound",
                ]
            );
        }
        game.id = "1.7.10".into();
        game.asset_index.id = game.id.clone();
        game.libraries.clear();
        audio::prepare_legacy_audio(&client, dir.path(), Loader::Forge, &mut game)
            .await
            .unwrap();
        assert!(game.arguments.is_none() && game.libraries.is_empty());
    }

    #[tokio::test]
    async fn a_wrong_version_cannot_create_an_instance() {
        let root = tempfile::tempdir().unwrap();
        let instances = crate::instance::Instances::new(root.path());
        let build = LoaderVersion {
            loader: Loader::Ornithe,
            version: "../custom".into(),
        };
        let result = instances.create("World", "1.8.9", Some(build)).await;
        assert!(matches!(result, Err(Error::NoLoader)));
        assert_eq!(root.path().read_dir().unwrap().count(), 0);
    }

    #[tokio::test]
    async fn checks_pinned_jars_again_after_a_restart() {
        let root = tempfile::tempdir().unwrap();
        let server = crate::test_http::serve(&[("/good.jar", b"abc"), ("/bad.jar", b"def")]).await;
        let client = Client::builder().no_proxy().build().unwrap();
        let name = "example:loader:1.0";
        let mut pin = Pin {
            size: 3,
            url: format!("{server}/good.jar"),
            sha256: download::hex(&Sha256::digest(b"abc")),
        };
        let lib = pin.install(&client, root.path(), name).await.unwrap();
        let file = root
            .path()
            .join(lib.downloads.artifact.unwrap().path.unwrap());
        assert_eq!(std::fs::read(&file).unwrap(), b"abc");
        pin.url = format!("{server}/bad.jar");
        pin.install(&client, root.path(), name).await.unwrap();
        std::fs::write(&file, b"xyz").unwrap();
        assert!(pin.install(&client, root.path(), name).await.is_err());
        assert_eq!(std::fs::read(&file).unwrap(), b"xyz");
        pin.url = format!("{server}/good.jar");
        let (a, b) = tokio::join!(
            pin.install(&client, root.path(), name),
            pin.install(&client, root.path(), name)
        );
        assert!(a.is_ok() && b.is_ok());
        assert_eq!(std::fs::read(&file).unwrap(), b"abc");
    }

    #[tokio::test]
    async fn forge_uses_the_same_digest_on_sourceforge_and_mcarchive() {
        let pin = &CATALOG.artifacts["net.minecraftforge:forge:1.0-1.2.5:client"];
        let copy = format!(
            "https://b2.mcarchive.net/file/mcarchive/{}/minecraftforge-client-1.2.5.zip",
            pin.sha256
        );
        assert!(pin.sources().contains(&copy));
        assert_eq!(
            http::official_only(async { pin.sources() }).await,
            std::slice::from_ref(&pin.url)
        );
        assert_eq!(http::fallbacks_only(async { pin.sources() }).await, [copy]);
    }

    #[tokio::test]
    async fn liteloader_respects_the_mirror_setting() {
        for profile in CATALOG.profiles[&Loader::LiteLoader].values() {
            let pin = &CATALOG.artifacts[&profile.libraries[0]];
            let (_, path) = pin.url.split_once("/maven/").unwrap();
            assert!(path.starts_with("com/mumfrey/liteloader/"));
            let mirrors = [
                pin.url.clone(),
                format!("https://mirrors.nju.edu.cn/bmclapi/{path}"),
                format!("https://mirrors.ustc.edu.cn/bmclapi/{path}"),
            ];
            assert_eq!(
                http::official_only(async { pin.sources() }).await,
                Vec::<String>::new()
            );
            assert_eq!(http::fallbacks_only(async { pin.sources() }).await, mirrors);
            assert_eq!(pin.sources(), mirrors);
        }
    }
}
