use std::collections::HashSet;
use std::path::Path;
use std::time::Duration;

use reqwest::Client;
use serde::Deserialize;

use super::{InstallProgress, InstallStage, invalid};
use crate::{Result, download, http, loader};

const API: &str = "https://api.purpurmc.org/v2/purpur";

#[derive(Deserialize)]
struct Project {
    project: String,
    versions: HashSet<String>,
}

pub(super) async fn versions(client: &Client) -> Result<HashSet<String>> {
    let project: Project = http::get_json(client, API).await?;
    if project.project != "purpur" {
        return Err(invalid("invalidDownload"));
    }
    Ok(project.versions)
}

// Purpur publishes only MD5. Copies additionally need a SHA-256 pinned
// independently of the serving host, for this exact version and build.
// Pin source: Infinidoge/nix-minecraft, pkgs/purpur-servers/lock.json at 5173b86d04dc.
fn pin_for(name: &str) -> Option<&'static str> {
    include_str!("purpur.sha256").lines().find_map(|line| {
        let (hash, file) = line.split_once("  ")?;
        (file == name).then_some(hash)
    })
}

#[derive(Deserialize)]
struct BuildInfo {
    project: String,
    version: String,
    build: String,
    result: String,
    md5: String,
}

#[derive(Deserialize)]
struct Release {
    project: String,
    version: String,
    builds: Builds,
}

#[derive(Deserialize)]
struct Builds {
    latest: String,
}

async fn latest(client: &Client, base: &str, version: &str) -> Result<BuildInfo> {
    let url = format!("{base}/latest");
    let direct = tokio::time::timeout(
        Duration::from_secs(6),
        http::get_json::<BuildInfo>(client, &url),
    )
    .await;
    let build = match direct {
        Ok(Ok(build)) => build,
        Ok(Err(err)) if !http::can_try_alternate_metadata(&err) => return Err(err),
        _ => {
            // The version index supplies the build number independently of /latest.
            let release: Release = http::index_json(client, base).await?;
            let number = release.builds.latest;
            if release.project != "purpur"
                || release.version != version
                || number.parse::<u32>().is_err()
            {
                return Err(invalid("noStableBuild"));
            }
            let build: BuildInfo = http::index_json(client, &format!("{base}/{number}")).await?;
            if build.build != number {
                return Err(invalid("noStableBuild"));
            }
            build
        }
    };
    if build.project != "purpur"
        || build.version != version
        || build.result != "SUCCESS"
        || build.build.parse::<u32>().is_err()
        || build.md5.len() != 32
        || !build.md5.bytes().all(|byte| byte.is_ascii_hexdigit())
    {
        return Err(invalid("noStableBuild"));
    }
    Ok(build)
}

pub(super) async fn install(
    client: &Client,
    dir: &Path,
    version: &str,
    report: &impl Fn(InstallProgress),
) -> Result<(String, u32)> {
    let base = format!("{API}/{version}");
    let info = latest(client, &base, version).await?;
    let url = format!("{base}/{}/download", info.build);
    let path = dir.join("server.jar");
    let mut artifact = download::Artifact::new(&path, 192 * 1024 * 1024, &info.md5);
    let mut sources = vec![url];
    let name = format!("purpur-{version}-{}.jar", info.build);
    if let Some(pin) = pin_for(&name) {
        artifact = artifact.pin_sha256(pin);
        sources = http::with_copies(
            sources,
            [
                format!("https://cdn.polars.cc/{name}"),
                format!("https://new-versions.revivenode.com/purpur/{name}"),
            ],
        );
    }
    artifact
        .fetch::<md5::Md5>(client, &sources, |progress| {
            report(InstallStage::Engine.progress(progress));
        })
        .await?;
    Ok((info.build, minimum_java(version)))
}

fn minimum_java(version: &str) -> u32 {
    // Build 1255 for Minecraft 1.17 rejects Java 17 before plugins can load.
    if loader::compare_versions(version, "1.20.5").is_ge() {
        21
    } else if loader::compare_versions(version, "1.17.1").is_ge() {
        17
    } else if loader::compare_versions(version, "1.16.5").is_ge() {
        16
    } else {
        11
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Error;

    #[test]
    fn use_the_game_runtime_on_1_17_before_raising_the_minimum() {
        for (version, minimum) in [
            ("1.16.4", 11),
            ("1.16.5", 16),
            ("1.17", 16),
            ("1.17.1", 17),
            ("1.20.4", 17),
            ("1.20.5", 21),
        ] {
            assert_eq!(minimum_java(version), minimum, "{version}");
        }
    }

    #[tokio::test]
    async fn tries_the_numbered_build_after_a_blocked_latest_but_not_a_rate_limit() {
        let version = br#"{"project":"purpur","version":"1.21.4","builds":{"latest":"2416"}}"#;
        let build = br#"{"project":"purpur","version":"1.21.4","build":"2416","result":"SUCCESS","md5":"e3832b46efa4a2a56d31bc7ce26df6f0"}"#;
        let base = crate::test_http::serve_responses(&[
            ("/game", "200 OK", version),
            ("/game/latest", "403 Forbidden", b""),
            ("/game/2416", "200 OK", build),
            ("/busy", "200 OK", version),
            (
                "/busy/latest",
                "429 Too Many Requests\r\nRetry-After: 120",
                b"",
            ),
            ("/busy/2416", "200 OK", build),
        ])
        .await;
        let client = Client::builder().no_proxy().build().unwrap();
        let info = latest(&client, &format!("{base}/game"), "1.21.4")
            .await
            .unwrap();
        assert_eq!(info.build, "2416");
        let busy = latest(&client, &format!("{base}/busy"), "1.21.4").await;
        assert!(matches!(busy, Err(Error::RetryAfter(d)) if d.as_secs() == 120));
    }

    #[tokio::test]
    async fn the_version_endpoint_can_confirm_a_build_when_latest_is_down() {
        let version = br#"{"project":"purpur","version":"1.21.4","builds":{"latest":"2416"}}"#;
        let build = br#"{"project":"purpur","version":"1.21.4","build":"2416","result":"SUCCESS","md5":"e3832b46efa4a2a56d31bc7ce26df6f0"}"#;
        let base = crate::test_http::serve(&[
            ("/game", version),
            ("/game/2416", build),
            ("/wrong", version),
            ("/wrong/2416", version),
        ])
        .await;
        let client = Client::builder().no_proxy().build().unwrap();
        let info = latest(&client, &format!("{base}/game"), "1.21.4")
            .await
            .unwrap();
        assert_eq!(info.build, "2416");
        assert!(
            latest(&client, &format!("{base}/game"), "1.21.5")
                .await
                .is_err()
        );
        assert!(
            latest(&client, &format!("{base}/wrong"), "1.21.4")
                .await
                .is_err()
        );
    }

    #[test]
    fn purpur_copies_require_an_exact_pin_for_each_build() {
        let mut files = HashSet::new();
        for line in include_str!("purpur.sha256").lines() {
            let (digest, file) = line.split_once("  ").unwrap();
            assert!(files.insert(file));
            assert!(file.starts_with("purpur-") && file.strip_suffix(".jar").is_some());
            assert!(
                file.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.'))
            );
            assert!(digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit()));
        }
        assert_eq!(
            pin_for("purpur-1.21.4-2416.jar"),
            Some("5d5e7fbac52581f468768260a6ca3fa5879dcb7839ecf2bfbba342a1c639793d")
        );
        assert_eq!(pin_for("purpur-1.21.4-2417.jar"), None);
        assert_eq!(pin_for("purpur-1.21.5-2416.jar"), None);
    }

    #[tokio::test]
    #[ignore = "Downloads the Purpur build for 1.21.4 without starting a server"]
    async fn live_purpur_download() {
        let client = http::client().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let start = std::time::Instant::now();
        let first = std::sync::OnceLock::new();
        let (build, _) = install(&client, dir.path(), "1.21.4", &|_| {
            first.get_or_init(|| start.elapsed());
        })
        .await
        .unwrap();
        eprintln!(
            "Purpur {build} first progress {:?}, verified {:?}",
            first.get().unwrap(),
            start.elapsed()
        );
        let name = format!("purpur-1.21.4-{build}.jar");
        assert!(pin_for(&name).is_some());
        assert!(dir.path().join("server.jar").is_file());
        assert!(!dir.path().join("eula.txt").exists());
    }

    #[tokio::test]
    #[ignore = "Downloads a Purpur JAR from public copies without starting a server"]
    async fn live_purpur_copies() {
        let client = http::client().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let game = "26.4.1";
        let (build, _) = http::fallbacks_only(install(&client, dir.path(), game, &|_| {}))
            .await
            .unwrap();
        let jar = dir.path().join("server.jar");
        let archive = std::fs::File::open(&jar).unwrap();
        let mut zip = zip::ZipArchive::new(archive).unwrap();
        assert!(zip.by_name("META-INF/MANIFEST.MF").is_ok());
        assert!(pin_for(&format!("purpur-{game}-{build}.jar")).is_some());
        assert!(!dir.path().join("eula.txt").exists());
        eprintln!(
            "Purpur {game} build {build} verified, {} bytes",
            jar.metadata().unwrap().len()
        );
    }
}
