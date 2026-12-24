use std::collections::{HashMap, HashSet};
use std::path::Path;

use reqwest::Client;
use serde::Deserialize;
use sha2::Sha256;

use super::{InstallProgress, InstallStage, invalid};
use crate::{Result, download, http};

const PROJECT: &str = "https://fill.papermc.io/v3/projects/paper";

#[derive(Deserialize)]
struct Project {
    versions: HashMap<String, Vec<String>>,
}

pub(super) async fn versions(client: &Client) -> Result<HashSet<String>> {
    let project: Project = http::get_json(client, PROJECT).await?;
    Ok(project.versions.into_values().flatten().collect())
}

#[derive(Deserialize)]
struct Build {
    id: u32,
    channel: String,
    downloads: HashMap<String, Download>,
}

#[derive(Deserialize)]
struct Download {
    checksums: Checksums,
    url: String,
    size: u64,
}

#[derive(Deserialize)]
struct Checksums {
    #[serde(default)]
    sha256: String,
}

#[derive(Deserialize)]
struct VersionInfo {
    version: Version,
}
#[derive(Deserialize)]
struct Version {
    id: String,
    java: Java,
}
#[derive(Deserialize)]
struct Java {
    version: JavaMinimum,
}
#[derive(Deserialize)]
struct JavaMinimum {
    minimum: u32,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Builds {
    Latest(Build),
    All(Vec<Build>),
}

fn stable_build(bytes: &[u8]) -> Result<(u32, Download)> {
    let builds = match serde_json::from_slice(bytes)? {
        Builds::Latest(build) => vec![build],
        Builds::All(builds) => builds,
    };
    let (number, artifact) = builds
        .into_iter()
        .filter(|b| b.channel == "STABLE")
        .filter_map(|mut b| Some((b.id, b.downloads.remove("server:default")?)))
        .max_by_key(|(id, _)| *id)
        .ok_or_else(|| invalid("noStableBuild"))?;
    let digest = &artifact.checksums.sha256;
    if digest.len() != 64 || !digest.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(invalid("noChecksum"));
    }
    if artifact.size == 0 || !artifact.url.starts_with("https://fill-data.papermc.io/") {
        return Err(invalid("invalidDownload"));
    }
    Ok((number, artifact))
}

async fn release(client: &Client, base: &str, version: &str) -> Result<(u32, Download, u32)> {
    // The smaller response omits old builds, including stable ones during a preview cycle.
    let sources = vec![format!("{base}/builds/latest"), format!("{base}/builds")];
    let ((number, artifact), minimum) = tokio::try_join!(
        http::metadata_from(client, sources, |bytes| stable_build(&bytes)),
        http::metadata_from(client, vec![base.to_owned()], |bytes| {
            let info: VersionInfo = serde_json::from_slice(&bytes)?;
            if info.version.id != version {
                return Err(invalid("invalidDownload"));
            }
            Ok(info.version.java.version.minimum)
        })
    )?;
    Ok((number, artifact, minimum))
}

pub(super) async fn install(
    client: &Client,
    dir: &Path,
    version: &str,
    report: &impl Fn(InstallProgress),
) -> Result<(String, u32)> {
    let base = format!("{PROJECT}/versions/{version}");
    let (number, artifact, minimum) = release(client, &base, version).await?;
    let digest = &artifact.checksums.sha256;
    download::Artifact::exact(&dir.join("server.jar"), artifact.size, digest)
        .fetch::<Sha256>(client, &[artifact.url], |progress| {
            report(InstallStage::Engine.progress(progress));
        })
        .await?;
    Ok((number.to_string(), minimum))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn build(id: u32, channel: &str) -> serde_json::Value {
        json!({
            "id": id, "channel": channel,
            "downloads": {"server:default": {
                "url": format!("https://fill-data.papermc.io/server-{id}.jar"),
                "checksums": {"sha256": "a".repeat(64)}, "size": 513
            }}
        })
    }

    #[tokio::test]
    async fn uses_the_small_response_when_stable_and_the_newest_stable_build_otherwise() {
        let version = br#"{"version":{"id":"1.21.4","java":{"version":{"minimum":21}}}}"#;
        let stable = build(231, "STABLE");
        let preview = build(232, "EXPERIMENTAL");
        let list = json!([preview, build(225, "STABLE"), stable]);
        let base = crate::test_http::serve(&[
            ("/one", version),
            ("/one/builds/latest", stable.to_string().as_bytes()),
            ("/two", version),
            ("/two/builds/latest", preview.to_string().as_bytes()),
            ("/two/builds", list.to_string().as_bytes()),
            ("/three", version),
            ("/three/builds", list.to_string().as_bytes()),
        ])
        .await;
        let client = Client::builder().no_proxy().build().unwrap();
        for path in ["one", "two", "three"] {
            let (id, _, java) = release(&client, &format!("{base}/{path}"), "1.21.4")
                .await
                .unwrap();
            assert_eq!((id, java), (231, 21));
        }
        assert!(
            release(&client, &format!("{base}/one"), "1.21.5")
                .await
                .is_err()
        );
    }

    #[test]
    fn a_preview_only_release_has_no_stable_build() {
        let builds = json!([build(86, "ALPHA"), build(88, "BETA")]);
        assert!(stable_build(builds.to_string().as_bytes()).is_err());
    }

    #[test]
    fn rejects_an_unknown_source_or_an_incomplete_record() {
        for (field, bad) in [
            ("checksums", json!({"sha256": "b".repeat(63)})),
            ("size", json!(0)),
            (
                "url",
                json!("https://fill-data.papermc.io.example.com/file.jar"),
            ),
        ] {
            let mut item = build(231, "STABLE");
            item["downloads"]["server:default"][field] = bad;
            assert!(stable_build(item.to_string().as_bytes()).is_err());
        }
    }

    #[tokio::test]
    #[ignore = "Downloads a stable Paper JAR without launching it"]
    async fn live_paper_download() {
        let client = http::client().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let start = std::time::Instant::now();
        let first = std::sync::OnceLock::new();
        let (build, java) = install(&client, dir.path(), "1.21.4", &|_| {
            first.get_or_init(|| start.elapsed());
        })
        .await
        .unwrap();
        assert_eq!(java, 21);
        assert!(dir.path().join("server.jar").is_file());
        assert!(!dir.path().join("eula.txt").exists());
        eprintln!(
            "Paper {build} first progress {:?}, verified {:?}",
            first.get().unwrap(),
            start.elapsed()
        );
    }
}
