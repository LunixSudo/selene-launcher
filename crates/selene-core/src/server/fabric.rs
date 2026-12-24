use std::path::Path;

use reqwest::Client;
use serde::Deserialize;

use super::launch_jar::Launcher;
use super::{InstallProgress, invalid};
use crate::loader::{self, FABRIC_META_URL, Loader, MavenLibrary};
use crate::manifest::VersionEntry;
use crate::{Result, http};

const KNOT: &str = "net.fabricmc.loader.impl.launch.knot.KnotServer";
const LAUNCHER: Launcher = Launcher {
    loader: Loader::Fabric,
    main_class: "net.fabricmc.loader.impl.launch.server.FabricServerLauncher",
    properties: Some((
        "fabric-server-launch.properties",
        "launch.mainClass=net.fabricmc.loader.impl.launch.knot.KnotServer\n",
    )),
};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Profile {
    id: String,
    inherits_from: String,
    main_class: String,
    libraries: Vec<MavenLibrary>,
}

fn class_path(profile: &Profile, game: &str, build: &str, mapped: bool) -> Result<Vec<String>> {
    if profile.inherits_from != game
        || profile.id != format!("fabric-loader-{build}-{game}")
        || profile.main_class != KNOT
        || (mapped
            && !profile
                .libraries
                .iter()
                .any(|lib| lib.name.starts_with("net.fabricmc:intermediary:")))
    {
        return Err(invalid("invalidDownload"));
    }
    LAUNCHER.class_path(&profile.libraries, game, build)
}

pub(super) async fn install(
    client: &Client,
    dir: &Path,
    version: &VersionEntry,
    build: &str,
    entry: &str,
    report: &(impl Fn(InstallProgress) + Sync),
) -> Result<()> {
    let game = version.id.as_str();
    let url = format!("{FABRIC_META_URL}/versions/loader/{game}/{build}/server/json");
    let sources = http::official_only(async { http::sources_for(&url) }).await;
    let mapped = loader::needs_mappings(version.release_time);
    let (mut profile, paths) = http::metadata_from(client, sources, |bytes| {
        let profile: Profile = serde_json::from_slice(&bytes)?;
        let paths = class_path(&profile, game, build, mapped)?;
        Ok((profile, paths))
    })
    .await?;
    loader::fill_hashes(client, &mut profile.libraries).await;
    LAUNCHER
        .install(client, dir, entry, profile.libraries, &paths, report)
        .await
}

#[cfg(test)]
mod tests {
    use std::io::{Cursor, Read};

    use serde_json::json;

    use super::*;

    const BUILD: &str = "0.20.1";

    fn profile(game: &str) -> Profile {
        serde_json::from_value(json!({
            "id": format!("fabric-loader-{BUILD}-{game}"),
            "inheritsFrom": game,
            "mainClass": KNOT,
            "libraries": [
                {"name":"org.ow2.asm:asm:9.10.1","url":"https://maven.fabricmc.net/"},
                {"name": format!("net.fabricmc:fabric-loader:{BUILD}"),"url":"https://maven.fabricmc.net/"}
            ]
        })).unwrap()
    }

    #[test]
    fn only_a_matching_server_profile_can_select_libraries() {
        let game = "1.21.4";
        let mut profile = profile(game);
        let valid = |p: &Profile| class_path(p, game, BUILD, true).is_ok();
        assert!(!valid(&profile));
        let mut mapping = profile.libraries[0].clone();
        mapping.name = "net.fabricmc:intermediary:1.21.4".into();
        profile.libraries.insert(1, mapping);
        assert!(valid(&profile));
        for name in [
            "net.fabricmc:intermediary:1.20.1",
            "net.fabricmc:fabric-loader:0.19.0",
            "net.fabricmc:intermediary:1.21.4",
            "org.example:artifact:1\r\nClass-Path:evil",
            "org.example:artifact:../file",
        ] {
            let original = std::mem::replace(&mut profile.libraries[0].name, name.into());
            assert!(!valid(&profile), "{name:?}");
            profile.libraries[0].name = original;
        }
        profile.libraries[0].url = "https://maven.quiltmc.org/repository/release/".into();
        assert!(!valid(&profile));
        profile.libraries[0].url = "https://maven.fabricmc.net.example.com/".into();
        assert!(!valid(&profile));
    }

    #[test]
    fn unmapped_versions_still_require_the_exact_server_and_loader() {
        let game = "26.4.1";
        let mut profile = profile(game);
        let valid = |p: &Profile| class_path(p, game, BUILD, false).is_ok();
        assert!(valid(&profile));
        assert!(class_path(&profile, game, "0.19.0", false).is_err());
        profile.id = "fabric-loader-0.19.0-26.4.1".into();
        assert!(!valid(&profile));
        profile.id = format!("fabric-loader-{BUILD}-{game}");
        profile.inherits_from = "26.4".into();
        assert!(!valid(&profile));
        profile.inherits_from = game.into();
        profile.main_class = "net.fabricmc.loader.impl.launch.knot.KnotClient".into();
        assert!(!valid(&profile));
    }

    fn launch_manifest(bytes: &[u8]) -> String {
        let mut jar = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        assert_eq!(jar.len(), 2);
        let mut properties = String::new();
        jar.by_name("fabric-server-launch.properties")
            .unwrap()
            .read_to_string(&mut properties)
            .unwrap();
        assert_eq!(properties, format!("launch.mainClass={KNOT}\n"));
        let mut text = String::new();
        jar.by_name("META-INF/MANIFEST.MF")
            .unwrap()
            .read_to_string(&mut text)
            .unwrap();
        assert!(text.split("\r\n").all(|line| line.len() <= 72));
        assert!(text.ends_with("\r\n\r\n"));
        text.replace("\r\n ", "")
    }

    #[test]
    fn launch_jar_bootstraps_knot_with_ordered_relative_libraries() {
        let paths = class_path(&profile("26.4.1"), "26.4.1", BUILD, false).unwrap();
        let text = launch_manifest(&LAUNCHER.jar(&paths).unwrap());
        assert_eq!(
            text,
            concat!(
                "Manifest-Version: 1.0\r\n",
                "Main-Class: net.fabricmc.loader.impl.launch.server.FabricServerLauncher\r\n",
                "Class-Path: libraries/org/ow2/asm/asm/9.10.1/asm-9.10.1.jar ",
                "libraries/net/fabricmc/fabric-loader/0.20.1/fabric-loader-0.20.1.jar\r\n\r\n"
            )
        );
    }

    #[tokio::test]
    #[ignore = "Downloads Fabric libraries without starting a server"]
    async fn live_server_libraries() {
        let client = http::client().unwrap();
        let versions = crate::manifest::VersionManifest::fetch(&client)
            .await
            .unwrap();
        for game in ["1.14.4", "1.21.4", "26.4.1"] {
            let version = versions.get(game).unwrap();
            let dir = tempfile::tempdir().unwrap();
            let entry = "fabric-server-launch.jar";
            install(&client, dir.path(), version, BUILD, entry, &|_| {})
                .await
                .unwrap();
            let bytes = std::fs::read(dir.path().join(entry)).unwrap();
            let text = launch_manifest(&bytes);
            let (_, paths) = text.split_once("Class-Path: ").unwrap();
            let mut found = false;
            for path in paths.split_ascii_whitespace() {
                let file = std::fs::File::open(dir.path().join(path)).unwrap();
                let mut library = zip::ZipArchive::new(file).unwrap();
                if path.contains("/fabric-loader/") {
                    for main in [LAUNCHER.main_class, KNOT] {
                        let class = format!("{}.class", main.replace('.', "/"));
                        assert!(library.by_name(&class).is_ok(), "{game}: {main}");
                    }
                    found = true;
                }
            }
            assert!(found, "{game}");
            assert!(!dir.path().join("eula.txt").exists());
            eprintln!("{game} Fabric {BUILD} ready");
        }
    }
}
