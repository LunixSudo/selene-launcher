use std::collections::HashSet;
use std::path::Path;
use std::process::Stdio;

use reqwest::Client;
use serde::Deserialize;
use tokio::{fs, process::Command};

use super::{
    Engine, InstallProgress, InstallStage, Options, Server, bind_locally, invalid, validate_options,
};
use crate::download::{self, Download};
use crate::forge;
use crate::loader::{self, Loader, LoaderVersion};
use crate::manifest::{VersionEntry, VersionKind, VersionManifest};
use crate::version::{JavaVersion, VersionInfo};
use crate::{Error, Result, http, java};

const FABRIC: &str = "https://meta.fabricmc.net/v2/versions";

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
        Engine::Paper => Some(super::paper::versions(client).await?),
        Engine::Purpur => Some(super::purpur::versions(client).await?),
        Engine::Forge | Engine::NeoForge => {
            let loader = engine.loader().ok_or_else(|| invalid("invalidSettings"))?;
            Some(
                forge::server_versions(client, loader)
                    .await?
                    .into_iter()
                    .collect(),
            )
        }
        Engine::Quilt => Some(loader::quilt_games(client, manifest).await?),
        Engine::Fabric => {
            let games: Vec<Release> = http::get_json(client, &format!("{FABRIC}/game")).await?;
            Some(
                games
                    .into_iter()
                    .filter(|r| r.stable)
                    .map(|r| r.version)
                    .collect(),
            )
        }
    };
    let needs_server_jar = matches!(engine, Engine::Vanilla | Engine::Fabric | Engine::Quilt);
    Ok(manifest
        .of_kind(VersionKind::Release)
        // Older Mojang manifests only include the client download.
        .filter(|entry| !needs_server_jar || loader::compare_versions(&entry.id, "1.2.5").is_ge())
        .filter(|entry| supported.as_ref().is_none_or(|set| set.contains(&entry.id)))
        .map(|entry| entry.id.clone())
        .collect())
}

async fn run_installer(
    dir: &Path,
    java: &Path,
    jar: &Path,
    args: &[&str],
    entry: &str,
) -> Result<()> {
    let mut cmd = Command::new(java);
    cmd.current_dir(dir)
        .args(["-Djava.awt.headless=true", "-jar"])
        .arg(jar.file_name().ok_or_else(|| invalid("invalidDownload"))?)
        .args(args)
        .stdin(Stdio::null())
        .kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    let mut output = cmd.output().await.map_err(|e| Error::io(java, e))?;
    // Both Forge installers verify existing libraries when they retry.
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
    fs::remove_file(jar).await.map_err(|e| Error::io(jar, e))?;
    Ok(())
}

async fn install_loader(
    client: &Client,
    dir: &Path,
    cache: &Path,
    engine: Engine,
    version: &VersionEntry,
    java: &Path,
    report: &(impl Fn(InstallProgress) + Sync),
) -> Result<String> {
    let game = version.id.as_str();
    let loader = engine.loader().ok_or_else(|| invalid("invalidSettings"))?;
    if loader.uses_installer() && !loader.client_installer(game) {
        return Err(invalid("noStableBuild"));
    }
    let releases = loader::releases(client, loader, game, &cache.join("loaders")).await?;
    let release = releases
        .iter()
        .find(|r| r.recommended && r.stable)
        .or_else(|| releases.iter().find(|r| r.stable))
        .ok_or_else(|| invalid("noStableBuild"))?;
    let build = &release.version;
    let entry = engine.entry_point(game, build)?;
    let jar = dir.join("selene-installer.jar");
    let installer_progress = |progress| report(InstallStage::Installer.progress(progress));
    match loader {
        Loader::Quilt => {
            super::quilt::install(client, dir, version, build, &entry, report).await?;
        }
        Loader::Fabric if loader::compare_versions(build, "0.13.0").is_ge() => {
            super::fabric::install(client, dir, version, build, &entry, report).await?;
        }
        // Older Fabric loaders need their libraries bundled into the launch JAR.
        Loader::Fabric => {
            report(InstallStage::Installer.start());
            let releases: Vec<Release> =
                http::get_json(client, &format!("{FABRIC}/installer")).await?;
            let version = releases
                .into_iter()
                .find(|r| r.stable)
                .ok_or_else(|| invalid("noStableBuild"))?
                .version;
            if !version.split('.').all(|v| v.parse::<u32>().is_ok()) {
                return Err(invalid("invalidDownload"));
            }
            let url = format!(
                "https://maven.fabricmc.net/net/fabricmc/fabric-installer/{version}/fabric-installer-{version}.jar"
            );
            let args = [
                "server",
                "-dir",
                ".",
                "-mcversion",
                game,
                "-loader",
                build,
                "-noprofile",
            ];
            download::installer(client, loader, &url, &jar, installer_progress).await?;
            report(InstallStage::Loader.start());
            run_installer(dir, java, &jar, &args, &entry).await?;
        }
        Loader::Forge | Loader::NeoForge => {
            let url = forge::installer_url(
                &LoaderVersion {
                    loader,
                    version: build.clone(),
                },
                game,
            );
            download::installer(client, loader, &url, &jar, installer_progress).await?;
            report(InstallStage::Libraries.start());
            if let Err(err) = forge::prefetch_server_libraries(client, &jar, dir, |progress| {
                report(InstallStage::Libraries.progress(progress));
            })
            .await
            {
                log::warn!("server library prefetch failed, the installer will try: {err}");
            }
            report(InstallStage::Loader.start());
            run_installer(dir, java, &jar, &["--installServer"], &entry).await?;
        }
        _ => return Err(invalid("invalidSettings")),
    }
    Ok(build.clone())
}

async fn java_for(
    client: &Client,
    runtimes: &Path,
    game: Option<&JavaVersion>,
    minimum: u32,
    progress: impl Fn(download::Progress) + Sync,
) -> Result<java::JavaRuntime> {
    let (component, major) = game.map_or(("jre-legacy", 8), |v| {
        (v.component.as_str(), v.major_version)
    });
    if major >= minimum {
        return java::install_any(client, component, major, runtimes, progress).await;
    }
    let index = java::fetch_index(client, runtimes).await?;
    let component = java::platform()
        .and_then(|platform| java::component_for(&index, platform, minimum))
        .unwrap_or("unavailable");
    java::install_any(client, component, minimum, runtimes, progress).await
}

pub async fn create(
    client: &Client,
    root: &Path,
    cache: &Path,
    entry: &VersionEntry,
    options: Options,
    report: impl Fn(InstallProgress) + Sync,
) -> Result<Server> {
    if !options.accept_eula {
        return Err(invalid("eulaRequired"));
    }
    validate_options(&options.name, options.port, options.memory_mb)?;
    if options.version != entry.id || entry.kind != VersionKind::Release {
        return Err(invalid("unknownVersion"));
    }
    super::registry::check_port(root, options.port).await?;
    fs::create_dir_all(root)
        .await
        .map_err(|e| Error::io(root, e))?;
    let work = tempfile::Builder::new()
        .prefix(".install-")
        .tempdir_in(root)
        .map_err(|e| Error::io(root, e))?;
    let (build, runtime) =
        prepare(client, work.path(), cache, entry, options.engine, &report).await?;
    let include_completions = options.paper_completions && options.archive.is_none();
    let work = if let Some(archive) = options.archive {
        report(InstallStage::Import.start());
        let engine = options.engine;
        let version = entry.id.clone();
        tokio::task::spawn_blocking(move || {
            archive.unpack_into(work.path(), engine, &version)?;
            Ok::<_, Error>(work)
        })
        .await
        .map_err(|e| Error::io(root, std::io::Error::other(e)))??
    } else {
        work
    };
    let dir = work.path();
    bind_locally(dir, options.port).await?;
    crate::fs::write_atomic(&dir.join("eula.txt"), b"eula=true\n").await?;
    let random =
        getrandom::u64().map_err(|e| Error::io(dir, std::io::Error::other(e.to_string())))?;
    let id = format!("server-{random:016x}");
    let _registration = crate::fs::lock_directory(root).await;
    let name = super::registry::available_name(root, &id, &options.name, options.port).await?;
    let server = Server {
        id,
        name,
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
    if include_completions {
        super::completions::install_for_new_server(dir, &server).await;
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
    report: impl Fn(InstallProgress) + Sync,
) -> Result<(String, String)> {
    report(InstallStage::Engine.start());
    let info = VersionInfo::fetch(client, entry, &cache.join("versions")).await?;
    let (mut build, minimum) = match engine {
        Engine::Paper => super::paper::install(client, dir, &entry.id, &report).await?,
        Engine::Purpur => super::purpur::install(client, dir, &entry.id, &report).await?,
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
            download::download_single(client, &file, |done| {
                report(InstallStage::Engine.bytes(done, file.size));
            })
            .await?;
            (entry.id.clone(), 0)
        }
    };
    report(InstallStage::Java.start());
    let java = java_for(
        client,
        &cache.join("runtimes"),
        info.java_version.as_ref(),
        minimum,
        |progress| report(InstallStage::Java.progress(progress)),
    )
    .await?;
    if let Some(loader) = engine.loader() {
        let start = if loader.uses_installer() {
            InstallStage::Installer
        } else {
            InstallStage::Libraries
        };
        report(start.start());
        build = install_loader(
            client,
            dir,
            cache,
            engine,
            entry,
            &java.console_executable(),
            &report,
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
    async fn vanilla_only_lists_releases_with_a_dedicated_server() {
        let releases = ["26.1", "1.12.2", "1.2.5", "1.2.4", "1.1", "1.0"].map(|id| {
            serde_json::json!({
                "id":id, "type":"release", "url":"", "sha1":"",
                "time":"2026-03-24T12:00:00Z", "releaseTime":"2026-03-24T12:00:00Z"
            })
        });
        let manifest: VersionManifest = serde_json::from_value(serde_json::json!({
            "latest": {"release":"26.1","snapshot":"26.1"}, "versions": releases
        }))
        .unwrap();
        let supported = versions(&http::client().unwrap(), &manifest, Engine::Vanilla)
            .await
            .unwrap();
        assert_eq!(supported, ["26.1", "1.12.2", "1.2.5"]);
        assert_eq!(manifest.of_kind(VersionKind::Release).count(), 6);
    }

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
    async fn live_purpur_1_21_4() {
        check_installation(Engine::Purpur).await;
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
            Engine::Vanilla,
            Engine::Paper,
            Engine::Fabric,
            Engine::Purpur,
            Engine::Quilt,
            Engine::Forge,
            Engine::NeoForge,
        ] {
            let work = tempfile::tempdir().unwrap();
            let stages = std::sync::Mutex::new(Vec::new());
            let result = async {
                let games = versions(&client, &manifest, engine).await?;
                assert!(games.contains(&entry.id), "{engine:?}");
                prepare(
                    &client,
                    work.path(),
                    cache.path(),
                    entry,
                    engine,
                    |progress| {
                        let mut seen = stages.lock().unwrap();
                        if seen.last() != Some(&progress.stage) {
                            seen.push(progress.stage);
                            eprintln!("{engine:?}: {:?}", progress.stage);
                        }
                        if progress.stage == InstallStage::Loader {
                            assert_eq!(progress.percent, None);
                        }
                    },
                )
                .await
            }
            .await;
            match result {
                Ok((build, java)) => {
                    let entry = engine.entry_point("1.21.4", &build).unwrap();
                    assert!(work.path().join(&entry).is_file());
                    let seen = stages.into_inner().unwrap();
                    if engine.loader().is_some() {
                        assert_eq!(seen.last(), Some(&InstallStage::Loader));
                        assert_eq!(
                            seen.contains(&InstallStage::Installer),
                            matches!(engine, Engine::Forge | Engine::NeoForge)
                        );
                        assert!(seen.contains(&InstallStage::Libraries));
                    }
                    if matches!(engine, Engine::Fabric | Engine::Quilt) {
                        let runtime = cache.path().join("runtimes").join(&java);
                        let bin = runtime.join("bin").join(if cfg!(windows) {
                            "java.exe"
                        } else {
                            "java"
                        });
                        let mut check = Command::new(bin);
                        #[cfg(windows)]
                        check.creation_flags(0x0800_0000);
                        let output = check
                            .current_dir(work.path())
                            .args(["--dry-run", "-jar", &entry])
                            .output()
                            .await
                            .unwrap();
                        assert!(
                            output.status.success(),
                            "{}",
                            String::from_utf8_lossy(&output.stderr)
                        );
                    }
                    assert!(!work.path().join("eula.txt").exists());
                    assert!(!work.path().join("world").exists());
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
        use crate::server::workspace;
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
        let archive = (engine == Engine::Vanilla).then(|| {
            let path = root.path().join("test.zip");
            workspace::tests::project_zip(
                &path,
                &[
                    ("Example/server.properties", "motd=Imported\n"),
                    ("Example/config/example.txt", "settings"),
                    ("Example/server.jar", "old software"),
                ],
            );
            workspace::inspect_archive(&path).unwrap().unwrap()
        });
        let options = Options {
            name: "test".into(),
            version: entry.id.clone(),
            engine,
            port,
            memory_mb: 1024,
            accept_eula: true,
            paper_completions: std::env::var("SELENE_TEST_PAPER_COMPLETIONS").as_deref()
                == Ok("yes"),
            archive,
        };
        let stages = std::sync::Mutex::new(Vec::<InstallProgress>::new());
        let server = create(
            &client,
            root.path(),
            cache.path(),
            entry,
            options,
            |progress| {
                let mut values = stages.lock().unwrap();
                if let Some(last) = values.last_mut()
                    && last.stage == progress.stage
                {
                    *last = progress;
                } else {
                    values.push(progress);
                }
            },
        )
        .await
        .unwrap();
        let dir = crate::server::folder(root.path(), &server.id).unwrap();
        check_progress(engine, &dir, port, &stages.into_inner().unwrap());
        let server = crate::server::get(root.path(), &server.id).await.unwrap();
        if engine != Engine::Vanilla {
            check_addon(&client, &server, &dir).await;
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
        if engine == Engine::Paper {
            check_paper_restore(&client, &manifest, root.path(), cache.path(), &server).await;
        }
        check_world_backup(&dir);
    }

    fn check_progress(engine: Engine, dir: &Path, port: u16, stages: &[InstallProgress]) {
        eprintln!("{engine:?}: {stages:?}");
        let engine_download = stages[0];
        assert_eq!(engine_download.stage, InstallStage::Engine);
        assert_eq!(engine_download.percent, Some(100));
        assert_eq!(
            engine_download.bytes_done,
            dir.join("server.jar").metadata().unwrap().len()
        );
        assert!(
            stages
                .iter()
                .any(|progress| progress.stage == InstallStage::Java)
        );
        if engine == Engine::Fabric {
            assert!(!stages.iter().any(|p| p.stage == InstallStage::Installer));
            assert!(
                stages
                    .iter()
                    .any(|p| p.stage == InstallStage::Libraries && p.bytes_done > 0)
            );
            assert_eq!(stages.last().unwrap().stage, InstallStage::Loader);
        }
        if engine == Engine::Vanilla {
            assert_eq!(stages.last().unwrap().stage, InstallStage::Import);
            assert_eq!(
                std::fs::read(dir.join("config/example.txt")).unwrap(),
                b"settings"
            );
            let properties = std::fs::read_to_string(dir.join("server.properties")).unwrap();
            assert!(properties.contains("motd=Imported"));
            assert!(properties.contains("server-ip=127.0.0.1"));
            assert!(properties.contains(&format!("server-port={port}")));
        }
    }

    async fn check_addon(client: &Client, server: &Server, dir: &Path) {
        let engine = server.engine;
        let project = if engine.plugins() {
            "luckperms"
        } else {
            "fabric-api"
        };
        crate::server::install_addon(client, server, dir, project)
            .await
            .unwrap();
        let list = crate::server::addons(server, dir).await.unwrap();
        let added = list
            .iter()
            .find(|item| item.name != "SeleneCompletions.jar")
            .expect("installed catalog add-on");
        crate::server::set_addon_enabled(server, dir, added, false)
            .await
            .unwrap();
        let disabled = crate::server::addons(server, dir)
            .await
            .unwrap()
            .into_iter()
            .find(|a| a.name == added.name && !a.enabled)
            .unwrap();
        crate::server::set_addon_enabled(server, dir, &disabled, true)
            .await
            .unwrap();
        eprintln!("{engine:?}: installed and toggled {}", added.name);
    }

    async fn check_paper_restore(
        client: &Client,
        manifest: &VersionManifest,
        root: &Path,
        cache: &Path,
        paper: &Server,
    ) {
        use crate::server::{self, workspace};

        let dir = server::folder(root, &paper.id).unwrap();
        let data = dir.join("world/level.dat");
        let before = fs::read(&data).await.unwrap();
        let plugins = server::addons(paper, &dir).await.unwrap();
        assert!(plugins.iter().any(|addon| addon.enabled));
        let target = serde_json::from_value(serde_json::json!({
            "id": paper.id,
            "fromEngine": paper.engine,
            "fromVersion": paper.version,
            "engine": "vanilla",
            "version": paper.version,
            "clean": false,
        }))
        .unwrap();
        let vanilla = server::change(client, root, cache, manifest, target, |stage| {
            if stage.bytes_done == 0 && stage.bytes_total == 0 {
                eprintln!("Paper to Vanilla: {:?}", stage.stage);
            }
        })
        .await
        .unwrap();
        assert_eq!(vanilla.engine, Engine::Vanilla);
        assert_eq!(fs::read(&data).await.unwrap(), before);
        assert!(!dir.join("plugins").exists());
        let copies = workspace::snapshots(&dir).unwrap();
        assert_eq!(copies.len(), 1);
        let saved = workspace::restore_snapshot(&dir, &vanilla, &copies[0].id).unwrap();
        assert_eq!(saved.engine, Engine::Paper);
        assert_eq!(saved.port, paper.port);
        assert_eq!(fs::read(&data).await.unwrap(), before);
        assert_eq!(server::addons(&saved, &dir).await.unwrap(), plugins);
        assert_eq!(workspace::snapshots(&dir).unwrap().len(), 2);
    }

    fn check_world_backup(server: &Path) {
        use crate::saves;

        let game = tempfile::tempdir_in(server).unwrap();
        let game = game.path();
        let worlds = saves::saves_dir(game);
        std::fs::create_dir(&worlds).unwrap();
        std::fs::rename(server.join("world"), worlds.join("Spawn")).unwrap();
        let original = saves::worlds(game).unwrap().pop().unwrap();
        saves::back_up_world(game, &original).unwrap();
        let backup = saves::world_backups(game).unwrap().pop().unwrap();
        let folder = saves::restore_world(game, &backup).unwrap();
        assert_eq!(folder, "Spawn (2)");
        let restored = saves::worlds(game)
            .unwrap()
            .into_iter()
            .find(|world| world.folder == folder)
            .unwrap();
        assert_eq!(restored.revision, original.revision);
        assert!(!worlds.join(folder).join("session.lock").exists());
    }
}
