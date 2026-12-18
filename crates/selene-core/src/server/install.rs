use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::process::Stdio;

use reqwest::Client;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use tokio::{fs, io::AsyncWriteExt, process::Command};

use super::{Engine, Options, Server, bind_locally, invalid, validate_options};
use crate::download::{self, Download};
use crate::forge;
use crate::loader::{self, Loader, LoaderVersion};
use crate::manifest::{VersionEntry, VersionKind, VersionManifest};
use crate::version::{JavaVersion, VersionInfo};
use crate::{Error, Result, http, java};

const PURPUR: &str = "https://api.purpurmc.org/v2/purpur";
const QUILT: &str = "https://meta.quiltmc.org/v3/versions";
const PAPER: &str = "https://fill.papermc.io/v3/projects/paper";
const FABRIC: &str = "https://meta.fabricmc.net/v2/versions";

#[derive(Deserialize)]
struct PaperProject {
    versions: HashMap<String, Vec<String>>,
}

#[derive(Deserialize)]
struct Release {
    version: String,
    stable: bool,
}

pub async fn versions(
    client: &Client,
    manifest: &VersionManifest,
    engine: Engine,
) -> Result<Vec<String>> {
    let supported: Option<HashSet<String>> = match engine {
        Engine::Vanilla => None,
        Engine::Paper => {
            let project: PaperProject = http::get_json(client, PAPER).await?;
            Some(project.versions.into_values().flatten().collect())
        }
        Engine::Purpur => {
            #[derive(Deserialize)]
            struct Project {
                versions: HashSet<String>,
            }
            Some(http::get_json::<Project>(client, PURPUR).await?.versions)
        }
        Engine::Forge | Engine::NeoForge => {
            let loader = engine.loader().ok_or_else(|| invalid("invalidSettings"))?;
            Some(
                forge::server_versions(client, loader)
                    .await?
                    .into_iter()
                    .collect(),
            )
        }
        Engine::Fabric | Engine::Quilt => {
            let base = if engine == Engine::Quilt {
                QUILT
            } else {
                FABRIC
            };
            let games: Vec<Release> = http::get_json(client, &format!("{base}/game")).await?;
            Some(
                games
                    .into_iter()
                    .filter(|r| r.stable)
                    .map(|r| r.version)
                    .collect(),
            )
        }
    };
    Ok(manifest
        .of_kind(VersionKind::Release)
        .filter(|entry| supported.as_ref().is_none_or(|set| set.contains(&entry.id)))
        .map(|entry| entry.id.clone())
        .collect())
}

#[derive(Deserialize)]
struct Build {
    id: u32,
    channel: String,
    downloads: HashMap<String, PaperDownload>,
}

#[derive(Deserialize)]
struct PaperDownload {
    checksums: HashMap<String, String>,
    url: String,
    size: u64,
}

#[derive(Deserialize)]
struct PaperVersion {
    version: PaperDetails,
}
#[derive(Deserialize)]
struct PaperDetails {
    java: PaperJava,
}
#[derive(Deserialize)]
struct PaperJava {
    version: JavaMinimum,
}
#[derive(Deserialize)]
struct JavaMinimum {
    minimum: u32,
}

async fn paper(client: &Client, dir: &Path, version: &str) -> Result<(String, u32)> {
    let base = format!("{PAPER}/versions/{version}");
    let builds_url = format!("{base}/builds");
    let (builds, info): (Vec<Build>, PaperVersion) = tokio::try_join!(
        http::get_json(client, &builds_url),
        http::get_json(client, &base)
    )?;
    let (number, artifact) = builds
        .into_iter()
        .filter(|b| b.channel == "STABLE")
        .filter_map(|mut b| Some((b.id, b.downloads.remove("server:default")?)))
        .max_by_key(|(id, _)| *id)
        .ok_or_else(|| invalid("noStableBuild"))?;
    let digest = artifact
        .checksums
        .get("sha256")
        .ok_or_else(|| invalid("noChecksum"))?;
    download_verified::<Sha256>(
        client,
        &artifact.url,
        digest,
        artifact.size,
        &dir.join("server.jar"),
    )
    .await?;
    Ok((number.to_string(), info.version.java.version.minimum))
}

// Runs only in an unpublished staging folder. No partial jar becomes a runnable server.
async fn download_verified<D: Digest>(
    client: &Client,
    url: &str,
    expected: &str,
    limit: u64,
    path: &Path,
) -> Result<()> {
    let mut response = client.get(url).send().await?.error_for_status()?;
    let mut file = fs::File::create_new(path)
        .await
        .map_err(|e| Error::io(path, e))?;
    let mut hash = D::new();
    let mut size = 0u64;
    while let Some(bytes) = response.chunk().await? {
        size += bytes.len() as u64;
        if size > limit {
            return Err(invalid("invalidDownload"));
        }
        hash.update(&bytes);
        file.write_all(&bytes)
            .await
            .map_err(|e| Error::io(path, e))?;
    }
    let actual = download::hex(&hash.finalize());
    if !expected.trim().eq_ignore_ascii_case(&actual) {
        return Err(Error::ChecksumMismatch {
            url: url.to_owned(),
            expected: expected.trim().to_owned(),
            actual,
        });
    }
    file.flush().await.map_err(|e| Error::io(path, e))
}

async fn run_installer(
    client: &Client,
    dir: &Path,
    java: &Path,
    url: &str,
    args: &[&str],
    entry: &str,
) -> Result<()> {
    let sha256 = client
        .get(format!("{url}.sha256"))
        .send()
        .await?
        .error_for_status()?
        .text()
        .await?;
    let jar = dir.join("selene-installer.jar");
    download_verified::<Sha256>(client, url, &sha256, 32 * 1024 * 1024, &jar).await?;
    let mut cmd = Command::new(java);
    cmd.current_dir(dir)
        .args(["-Djava.awt.headless=true", "-jar", "selene-installer.jar"])
        .args(args)
        .stdin(Stdio::null())
        .kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    let mut output = cmd.output().await.map_err(|e| Error::io(java, e))?;
    // Both Forge installers verify the libraries already on disk before retrying.
    if args == ["--installServer"]
        && !output.status.success()
        && [&output.stdout, &output.stderr].iter().any(|log| {
            let text = String::from_utf8_lossy(log);
            text.contains("SocketTimeoutException")
                || text.contains("These libraries failed to download")
        })
    {
        output = cmd.output().await.map_err(|e| Error::io(java, e))?;
    }
    if !output.status.success() || !dir.join(entry).is_file() {
        return Err(Error::LoaderInstaller(format!(
            "{}\n{}",
            String::from_utf8_lossy(&output.stderr),
            String::from_utf8_lossy(&output.stdout)
        )));
    }
    fs::remove_file(&jar).await.map_err(|e| Error::io(jar, e))?;
    Ok(())
}

#[derive(Deserialize)]
struct QuiltInstaller {
    version: String,
}

async fn install_loader(
    client: &Client,
    dir: &Path,
    cache: &Path,
    engine: Engine,
    game: &str,
    java: &Path,
) -> Result<String> {
    let loader = engine.loader().ok_or_else(|| invalid("invalidSettings"))?;
    let releases = loader::releases(client, loader, game, &cache.join("loaders")).await?;
    let release = releases
        .iter()
        .find(|r| r.recommended && r.stable)
        .or_else(|| releases.iter().find(|r| r.stable))
        .ok_or_else(|| invalid("noStableBuild"))?;
    let build = &release.version;
    let entry = engine.entry_point(game, build)?;
    match loader {
        Loader::Fabric | Loader::Quilt => {
            let (repo, group, version, args) = if loader == Loader::Fabric {
                let releases: Vec<Release> =
                    http::get_json(client, &format!("{FABRIC}/installer")).await?;
                let version = releases.into_iter().find(|r| r.stable).map(|r| r.version);
                (
                    "https://maven.fabricmc.net/net",
                    "fabricmc/fabric-installer",
                    version,
                    vec![
                        "server",
                        "-dir",
                        ".",
                        "-mcversion",
                        game,
                        "-loader",
                        build,
                        "-noprofile",
                    ],
                )
            } else {
                let releases: Vec<QuiltInstaller> =
                    http::get_json(client, &format!("{QUILT}/installer")).await?;
                let version = releases
                    .into_iter()
                    .map(|r| r.version)
                    .filter(|s| !s.contains('-'))
                    .max_by(|a, b| loader::compare_versions(a, b));
                (
                    "https://maven.quiltmc.org/repository/release/org",
                    "quiltmc/quilt-installer",
                    version,
                    vec!["install", "server", game, build, "--install-dir=."],
                )
            };
            let version = version.ok_or_else(|| invalid("noStableBuild"))?;
            if !version.split('.').all(|v| v.parse::<u32>().is_ok()) {
                return Err(invalid("invalidDownload"));
            }
            let name = group
                .rsplit('/')
                .next()
                .ok_or_else(|| invalid("invalidDownload"))?;
            let url = format!("{repo}/{group}/{version}/{name}-{version}.jar");
            run_installer(client, dir, java, &url, &args, &entry).await?;
        }
        Loader::Forge | Loader::NeoForge => {
            let url = forge::installer_url(
                &LoaderVersion {
                    loader,
                    version: build.clone(),
                },
                game,
            );
            run_installer(client, dir, java, &url, &["--installServer"], &entry).await?;
        }
    }
    Ok(build.clone())
}

#[derive(Deserialize)]
struct PurpurBuild {
    project: String,
    version: String,
    build: String,
    result: String,
    md5: String,
}

async fn purpur(client: &Client, dir: &Path, version: &str) -> Result<(String, u32)> {
    let base = format!("{PURPUR}/{version}");
    let info: PurpurBuild = http::get_json(client, &format!("{base}/latest")).await?;
    if info.project != "purpur"
        || info.version != version
        || info.result != "SUCCESS"
        || info.build.parse::<u32>().is_err()
    {
        return Err(invalid("noStableBuild"));
    }
    // Purpur publishes only an MD5 transfer checksum. Pin the build on the official HTTPS origin.
    let url = format!("{base}/{}/download", info.build);
    download_verified::<md5::Md5>(
        client,
        &url,
        &info.md5,
        192 * 1024 * 1024,
        &dir.join("server.jar"),
    )
    .await?;
    let minimum = if loader::compare_versions(version, "1.20.5").is_ge() {
        21
    } else if loader::compare_versions(version, "1.17").is_ge() {
        17
    } else if loader::compare_versions(version, "1.16.5").is_ge() {
        16
    } else {
        11
    };
    Ok((info.build, minimum))
}

async fn java_for(
    client: &Client,
    runtimes: &Path,
    game: Option<&JavaVersion>,
    minimum: u32,
) -> Result<java::JavaRuntime> {
    let (component, major) = game.map_or(("jre-legacy", 8), |v| {
        (v.component.as_str(), v.major_version)
    });
    if major >= minimum {
        return java::install_any(client, component, major, runtimes, |_| {}).await;
    }
    let index = java::fetch_index(client, runtimes).await?;
    let component = java::platform()
        .and_then(|platform| java::component_for(&index, platform, minimum))
        .unwrap_or("unavailable");
    java::install_any(client, component, minimum, runtimes, |_| {}).await
}

pub async fn create(
    client: &Client,
    root: &Path,
    cache: &Path,
    entry: &VersionEntry,
    options: Options,
    stage: impl Fn(&str),
) -> Result<Server> {
    if !options.accept_eula {
        return Err(invalid("eulaRequired"));
    }
    validate_options(&options.name, options.port, options.memory_mb)?;
    if options.version != entry.id || entry.kind != VersionKind::Release {
        return Err(invalid("unknownVersion"));
    }
    if super::list(root)
        .await?
        .iter()
        .any(|s| s.port == options.port)
    {
        return Err(invalid("portUnavailable"));
    }
    fs::create_dir_all(root)
        .await
        .map_err(|e| Error::io(root, e))?;
    let work = tempfile::Builder::new()
        .prefix(".install-")
        .tempdir_in(root)
        .map_err(|e| Error::io(root, e))?;
    let dir = work.path();
    let (build, runtime) = prepare(client, dir, cache, entry, options.engine, stage).await?;
    bind_locally(dir, options.port).await?;
    crate::fs::write_atomic(&dir.join("eula.txt"), b"eula=true\n").await?;
    let random =
        getrandom::u64().map_err(|e| Error::io(dir, std::io::Error::other(e.to_string())))?;
    let id = format!("server-{random:016x}");
    let server = Server {
        id,
        name: options.name.trim().into(),
        version: entry.id.clone(),
        engine: options.engine,
        build,
        port: options.port,
        memory_mb: options.memory_mb,
        runtime,
    };
    crate::fs::write_atomic(
        &dir.join("selene-server.json"),
        &serde_json::to_vec_pretty(&server)?,
    )
    .await?;
    let dest = root.join(&server.id);
    if dest.try_exists().map_err(|e| Error::io(&dest, e))? {
        return Err(invalid("alreadyExists"));
    }
    fs::rename(dir, &dest)
        .await
        .map_err(|e| Error::io(dest, e))?;
    Ok(server)
}

pub(super) async fn prepare(
    client: &Client,
    dir: &Path,
    cache: &Path,
    entry: &VersionEntry,
    engine: Engine,
    stage: impl Fn(&str),
) -> Result<(String, String)> {
    stage("engine");
    let info = VersionInfo::fetch(client, entry, &cache.join("versions")).await?;
    let (mut build, minimum) = match engine {
        Engine::Paper => paper(client, dir, &entry.id).await?,
        Engine::Purpur => purpur(client, dir, &entry.id).await?,
        Engine::Forge | Engine::NeoForge => (String::new(), 17),
        Engine::Vanilla | Engine::Fabric | Engine::Quilt => {
            let jar = info
                .downloads
                .server
                .as_ref()
                .ok_or_else(|| invalid("noServerJar"))?;
            let file = Download {
                url: jar.url.clone(),
                sha1: jar.sha1.clone(),
                size: jar.size,
                path: dir.join("server.jar"),
            };
            download::download_all(client, vec![file], 1, |_| {}).await?;
            (entry.id.clone(), 0)
        }
    };
    stage("java");
    let java = java_for(
        client,
        &cache.join("runtimes"),
        info.java_version.as_ref(),
        minimum,
    )
    .await?;
    if engine.loader().is_some() {
        stage("loader");
        build = install_loader(
            client,
            dir,
            cache,
            engine,
            &entry.id,
            &java.console_executable(),
        )
        .await?;
    }
    Ok((build, java.component))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{Ipv4Addr, TcpListener};

    #[tokio::test]
    #[ignore = "downloads a server and Java; requires SELENE_TEST_ACCEPT_EULA_1_21_4=yes"]
    async fn live_vanilla_1_21_4() {
        check_installation(Engine::Vanilla).await;
    }

    #[tokio::test]
    #[ignore = "downloads a server and Java; requires SELENE_TEST_ACCEPT_EULA_1_21_4=yes"]
    async fn live_paper_1_21_4() {
        check_installation(Engine::Paper).await;
    }

    #[tokio::test]
    #[ignore = "downloads a server and Java; requires SELENE_TEST_ACCEPT_EULA_1_21_4=yes"]
    async fn live_fabric_1_21_4() {
        check_installation(Engine::Fabric).await;
    }

    #[tokio::test]
    #[ignore = "Downloads server distributions and runs their installers without starting a world"]
    async fn live_dedicated_installers() {
        let client = http::client().unwrap();
        let manifest = VersionManifest::fetch(&client).await.unwrap();
        let cache = tempfile::tempdir().unwrap();
        let entry = manifest.get("1.21.4").unwrap();
        let mut failures = Vec::new();
        for engine in [
            Engine::Purpur,
            Engine::Quilt,
            Engine::Forge,
            Engine::NeoForge,
        ] {
            let work = tempfile::tempdir().unwrap();
            let result = async {
                let games = versions(&client, &manifest, engine).await?;
                assert!(games.contains(&entry.id), "{engine:?}");
                prepare(&client, work.path(), cache.path(), entry, engine, |stage| {
                    eprintln!("{engine:?}: {stage}");
                })
                .await
            }
            .await;
            match result {
                Ok((build, java)) => {
                    let entry = engine.entry_point("1.21.4", &build).unwrap();
                    assert!(work.path().join(entry).is_file());
                    eprintln!("{engine:?} {build} {java} ready");
                }
                Err(error) => {
                    eprintln!("{engine:?} {error}");
                    failures.push(engine);
                }
            }
        }
        assert!(failures.is_empty(), "{failures:?}");
    }

    async fn check_installation(engine: Engine) {
        assert_eq!(
            std::env::var("SELENE_TEST_ACCEPT_EULA_1_21_4").as_deref(),
            Ok("yes"),
            "Minecraft EULA consent is required for this temporary test"
        );
        let client = http::client().unwrap();
        let manifest = VersionManifest::fetch(&client).await.unwrap();
        let entry = manifest.get("1.21.4").unwrap();
        let cache = tempfile::tempdir().unwrap();
        let root = tempfile::tempdir().unwrap();
        let port = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let options = Options {
            name: "test".into(),
            version: entry.id.clone(),
            engine,
            port,
            memory_mb: 1024,
            accept_eula: true,
        };
        let server = create(&client, root.path(), cache.path(), entry, options, |s| {
            eprintln!("{engine:?}: {s}");
        })
        .await
        .unwrap();
        let dir = crate::server::folder(root.path(), &server.id).unwrap();
        let server = crate::server::get(root.path(), &server.id).await.unwrap();
        if engine != Engine::Vanilla {
            let project = if engine == Engine::Paper {
                "luckperms"
            } else {
                "fabric-api"
            };
            crate::server::install_addon(&client, &server, &dir, project)
                .await
                .unwrap();
            let list = crate::server::addons(&server, &dir).await.unwrap();
            assert_ne!(list, Vec::<crate::server::Addon>::new());
            crate::server::set_addon_enabled(&server, &dir, &list[0], false)
                .await
                .unwrap();
            let disabled = crate::server::addons(&server, &dir)
                .await
                .unwrap()
                .into_iter()
                .find(|a| a.name == list[0].name && !a.enabled)
                .unwrap();
            crate::server::set_addon_enabled(&server, &dir, &disabled, true)
                .await
                .unwrap();
            eprintln!("{engine:?}: installed and toggled {}", list[0].name);
        }
        let properties = concat!(
            "level-type=minecraft:flat\n",
            r#"generator-settings={"biome":"minecraft:plains","layers":[{"block":"minecraft:bedrock","height":1},{"block":"minecraft:grass_block","height":1}],"features":false,"lakes":false,"structure_overrides":[]}"#,
            "\nlevel-seed=42\ngenerate-structures=false\nview-distance=2\nsimulation-distance=2\nspawn-protection=0\n",
        );
        fs::write(dir.join("server.properties"), properties)
            .await
            .unwrap();
        crate::server::tests::assert_running(&dir, &cache.path().join("runtimes"), &server).await;
    }
}
