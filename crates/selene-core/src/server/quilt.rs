use std::path::Path;

use reqwest::Client;
use serde::Deserialize;

use super::launch_jar::Launcher;
use super::{InstallProgress, invalid};
use crate::Result;
use crate::loader::{self, Loader, MavenLibrary, QUILT_META_URL};
use crate::manifest::VersionEntry;

const LAUNCHER: Launcher = Launcher {
    loader: Loader::Quilt,
    main_class: "org.quiltmc.loader.impl.launch.server.QuiltServerLauncher",
    properties: None,
};

fn profile_url(game: &str, build: &str) -> String {
    format!("{QUILT_META_URL}/versions/loader/{game}/{build}/server/json")
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Profile {
    inherits_from: String,
    launcher_main_class: String,
    libraries: Vec<MavenLibrary>,
}

fn class_path(profile: &Profile, game: &str, build: &str) -> Result<Vec<String>> {
    if profile.inherits_from != game || profile.launcher_main_class != LAUNCHER.main_class {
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
    let metadata = format!("{QUILT_META_URL}/versions/loader/{game}/{build}");
    let sources = vec![metadata.clone(), profile_url(game, build)];
    let (mut profile, paths) = loader::QuiltMetadata::profile(
        client,
        game,
        build,
        Some(version.release_time),
        sources,
        |record| {
            let (launcher_main_class, libraries) = record.server_components();
            Profile {
                inherits_from: game.to_owned(),
                launcher_main_class,
                libraries,
            }
        },
        |profile| {
            let paths = class_path(&profile, game, build)?;
            Ok((profile, paths))
        },
    )
    .await?;
    loader::fill_quilt_hashes(client, &metadata, &mut profile.libraries).await;
    LAUNCHER
        .install(client, dir, entry, profile.libraries, &paths, report)
        .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::{Cursor, Read};

    const MAIN_CLASS: &str = LAUNCHER.main_class;

    fn profile() -> Profile {
        serde_json::from_value(json!({
            "inheritsFrom": "1.21.4",
            "launcherMainClass": MAIN_CLASS,
            "libraries": [
                {"name": "org.quiltmc:quilt-json5:1.0.4+final", "url": "https://maven.quiltmc.org/repository/release/"},
                {"name": "org.quiltmc:quilt-loader:0.30.2", "url": "https://maven.quiltmc.org/repository/release/"},
                {"name": "net.fabricmc:intermediary:1.21.4", "url": "https://maven.fabricmc.net/"}
            ]
        })).unwrap()
    }

    fn manifest(bytes: &[u8]) -> String {
        let mut jar = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        assert_eq!(jar.len(), 1);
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
    fn launcher_manifest_keeps_the_profile_order_and_relative_paths() {
        let paths = class_path(&profile(), "1.21.4", "0.30.2").unwrap();
        let text = manifest(&LAUNCHER.jar(&paths).unwrap());
        assert_eq!(
            text,
            format!(
                "Manifest-Version: 1.0\r\nMain-Class: {MAIN_CLASS}\r\nClass-Path: libraries/org/quiltmc/quilt-json5/1.0.4+final/quilt-json5-1.0.4+final.jar libraries/org/quiltmc/quilt-loader/0.30.2/quilt-loader-0.30.2.jar libraries/net/fabricmc/intermediary/1.21.4/intermediary-1.21.4.jar\r\n\r\n"
            )
        );
    }

    #[test]
    fn only_a_matching_server_profile_can_select_libraries() {
        let valid = |p: &Profile| class_path(p, "1.21.4", "0.30.2").is_ok();
        assert!(class_path(&profile(), "1.20.1", "0.30.2").is_err());
        assert!(class_path(&profile(), "1.21.4", "0.30.1").is_err());
        let mut wrong = profile();
        wrong.launcher_main_class = "different.Main".into();
        assert!(!valid(&wrong));
        let mut duplicate = profile();
        duplicate.libraries.push(duplicate.libraries[1].clone());
        assert!(!valid(&duplicate));
        let mut other = profile();
        other.libraries[0].url = "https://maven.fabricmc.net.example.com/".into();
        assert!(!valid(&other));
        for name in [
            "org.quiltmc:x:..",
            "group:artifact:1\r\nClass-Path:evil",
            "group:artifact:1%20evil",
            "org.example:abc:1/../../file",
        ] {
            let mut bad = profile();
            bad.libraries[0].name = name.into();
            assert!(!valid(&bad));
        }
    }

    #[tokio::test]
    #[ignore = "Downloads Quilt libraries into an empty directory without launching Minecraft"]
    async fn live_server_libraries() {
        let client = crate::http::client().unwrap();
        let versions = crate::manifest::VersionManifest::fetch(&client)
            .await
            .unwrap();
        for game in ["26.4", "1.21.4", "26.4.1", "1.20.1"] {
            let version = versions.get(game).unwrap();
            let dir = tempfile::tempdir().unwrap();
            let entry = "quilt-server-launch.jar";
            let build = "0.30.2";
            install(&client, dir.path(), version, build, entry, &|_| {})
                .await
                .unwrap();
            let jar = std::fs::read(dir.path().join(entry)).unwrap();
            let text = manifest(&jar);
            let (_, paths) = text.split_once("Class-Path: ").unwrap();
            let mut found = false;
            for path in paths.split_ascii_whitespace() {
                let file = std::fs::File::open(dir.path().join(path)).unwrap();
                let mut library = zip::ZipArchive::new(file).unwrap();
                if path.contains("/quilt-loader/") {
                    let class = format!("{}.class", MAIN_CLASS.replace('.', "/"));
                    found = library.by_name(&class).is_ok();
                }
            }
            assert!(found, "{game}");
            assert!(!dir.path().join("eula.txt").exists());
            eprintln!("{game} Quilt {build} ready");
        }
    }
}
