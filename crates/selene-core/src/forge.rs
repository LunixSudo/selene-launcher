//! Forge and NeoForge patch the game JAR during installation. Run the same installer players use in
//! the background, then read the profile it writes to `versions/`.

use std::collections::{HashMap, VecDeque};
use std::io::Read;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use reqwest::Client;
use serde::Deserialize;
use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};
use tokio::process::Command;

use crate::download::{self, Progress};
use crate::game::{GameDirs, compat};
use crate::loader::{self, Loader, LoaderRelease, LoaderVersion, ResolvedPatch};
use crate::rules::{Environment, Features};
use crate::version::{self, Arguments, Library};
use crate::{Error, Result, http, maven};

const FORGE_MAVEN_URL: &str = "https://maven.minecraftforge.net/net/minecraftforge/forge";
const FORGE_METADATA_URL: &str =
    "https://files.minecraftforge.net/net/minecraftforge/forge/maven-metadata.json";
const FORGE_PROMOTIONS_URL: &str =
    "https://files.minecraftforge.net/net/minecraftforge/forge/promotions_slim.json";
const NEOFORGE_MAVEN_URL: &str = "https://maven.neoforged.net/releases/net/neoforged/neoforge";
const NEOFORGE_VERSIONS_URL: &str =
    "https://maven.neoforged.net/api/maven/versions/releases/net/neoforged/neoforge";
/// NeoForge still used Forge's name and version numbers on 1.20.1.
const NEOFORGE_1_20_1_MAVEN_URL: &str = "https://maven.neoforged.net/releases/net/neoforged/forge";
const NEOFORGE_1_20_1_VERSIONS_URL: &str =
    "https://maven.neoforged.net/api/maven/versions/releases/net/neoforged/forge";
/// Both installers expect the official launcher's profile list before they'll install a client.
const LAUNCHER_PROFILES: &str = "launcher_profiles.json";
const OUTPUT_TAIL_LINES: usize = 20;

/// Run one installer at a time. They write to the same libraries and patched JARs.
static INSTALLING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Deserialize)]
struct ForgePromotions {
    promos: HashMap<String, String>,
}

#[derive(Deserialize)]
struct NeoForgeVersions {
    versions: Vec<String>,
}

#[derive(Deserialize)]
struct BmclapiNeoForge {
    version: String,
}

/// Fields from `install_profile.json` used to track progress.
#[derive(Deserialize)]
struct InstallProfile {
    version: String,
    json: String,
    #[serde(default)]
    libraries: Vec<serde_json::Value>,
    #[serde(default)]
    processors: Vec<Processor>,
}

#[derive(Deserialize)]
struct Processor {
    #[serde(default)]
    sides: Vec<String>,
}

#[derive(Deserialize)]
struct LibraryList {
    #[serde(default)]
    libraries: Vec<serde_json::Value>,
}

/// Installer details the launcher needs before starting it.
struct Profile {
    /// Version ID the installer will write.
    id: String,
    /// One step per library check and one per processor that runs on the client.
    steps: u64,
    libraries: Vec<Library>,
}

/// Installed version profile, including the game version it inherits from.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct InstalledVersion {
    main_class: String,
    arguments: Option<Arguments>,
    minecraft_arguments: Option<String>,
    #[serde(default)]
    libraries: Vec<Library>,
}

type ForgeIndex = HashMap<String, Vec<String>>;

async fn forge_index(client: &Client) -> Result<ForgeIndex> {
    let maven = format!("{FORGE_MAVEN_URL}/maven-metadata.xml");
    let mut sources = vec![FORGE_METADATA_URL.to_owned(), maven.clone()];
    sources.extend(http::mirrors_of(&maven));
    http::metadata_from(client, sources, |bytes| {
        parse_index(&bytes).ok_or_else(|| Error::NotTheFile {
            url: FORGE_METADATA_URL.to_owned(),
            reason: "invalid Forge version index",
        })
    })
    .await
}

fn parse_index(bytes: &[u8]) -> Option<ForgeIndex> {
    let index = if let Ok(index) = serde_json::from_slice::<ForgeIndex>(bytes) {
        index
    } else {
        let mut index = ForgeIndex::new();
        for build in maven::parse(bytes, FORGE_MAVEN_URL)? {
            let (game, _) = build.split_once('-')?;
            index.entry(game.to_owned()).or_default().push(build);
        }
        // The XML starts with some releases in descending order, then appends newer builds.
        for builds in index.values_mut() {
            builds.sort_unstable_by(|a, b| loader::compare_versions(a, b));
        }
        index
    };
    let valid = !index.is_empty()
        && index.iter().all(|(game, builds)| {
            !game.is_empty()
                && builds.iter().all(|build| {
                    build
                        .split_once('-')
                        .is_some_and(|(prefix, version)| prefix == game && !version.is_empty())
                        && build
                            .bytes()
                            .all(|c| c.is_ascii_alphanumeric() || b".-+_".contains(&c))
                })
        });
    valid.then_some(index)
}

pub(crate) async fn server_versions(client: &Client, loader: Loader) -> Result<Vec<String>> {
    if loader == Loader::NeoForge {
        return Ok(maven::versions(client, NEOFORGE_MAVEN_URL)
            .await?
            .iter()
            .filter(|s| !s.contains('-'))
            .filter_map(|s| neoforge_game_version(s))
            .collect());
    }
    let metadata = forge_index(client).await?;
    // Modern dedicated server installers write a Java argument file in place of a runnable JAR.
    Ok(metadata
        .into_iter()
        .filter(|(version, builds)| {
            !builds.is_empty() && !loader::compare_versions(version, "1.17.1").is_lt()
        })
        .map(|(version, _)| version)
        .collect())
}

/// Lists builds for `game_version`, newest first.
pub async fn releases(
    client: &Client,
    loader: Loader,
    game_version: &str,
) -> Result<Vec<LoaderRelease>> {
    match loader {
        Loader::NeoForge if game_version == "1.20.1" => neoforge_1_20_1_releases(client).await,
        // Skip the lookup for versions that predate NeoForge.
        Loader::NeoForge if before_neoforge(game_version) => Ok(Vec::new()),
        Loader::NeoForge => {
            let versions = neoforge_versions(
                client,
                NEOFORGE_VERSIONS_URL,
                NEOFORGE_MAVEN_URL,
                game_version,
            )
            .await?;
            Ok(versions
                .into_iter()
                .rev()
                .filter(|version| neoforge_game_version(version).as_deref() == Some(game_version))
                .map(|version| LoaderRelease {
                    stable: !version.contains('-'),
                    recommended: false,
                    version,
                })
                .collect())
        }
        _ => forge_releases(client, game_version).await,
    }
}

/// Skip build numbers Forge also uses. Both installers would write to
/// `versions/1.20.1-forge-<build>`.
async fn neoforge_1_20_1_releases(client: &Client) -> Result<Vec<LoaderRelease>> {
    let (versions, mut forge) = tokio::try_join!(
        neoforge_versions(
            client,
            NEOFORGE_1_20_1_VERSIONS_URL,
            NEOFORGE_1_20_1_MAVEN_URL,
            "1.20.1",
        ),
        forge_index(client),
    )?;
    let forge = forge.remove("1.20.1").unwrap_or_default();
    Ok(versions
        .into_iter()
        .rev()
        .filter(|version| version.starts_with("1.20.1-") && !forge.contains(version))
        .filter_map(|version| version.strip_prefix("1.20.1-").map(str::to_owned))
        .map(|version| LoaderRelease {
            stable: !version.contains('-'),
            recommended: false,
            version,
        })
        .collect())
}

async fn forge_releases(client: &Client, game_version: &str) -> Result<Vec<LoaderRelease>> {
    if !has_installer(game_version) {
        return Ok(Vec::new());
    }
    // Show the list even if the optional recommendation is slow.
    let promotions = tokio::time::timeout(
        Duration::from_secs(3),
        http::official_only(http::get_json::<ForgePromotions>(
            client,
            FORGE_PROMOTIONS_URL,
        )),
    );
    let (metadata, promotions) = tokio::join!(forge_index(client), promotions);
    let Some(builds) = metadata?.remove(game_version) else {
        return Ok(Vec::new());
    };
    let promotions = promotions.ok().and_then(Result::ok);
    let recommended = promotions.as_ref().and_then(|promotions| {
        promotions
            .promos
            .get(&format!("{game_version}-recommended"))
    });

    let prefix = format!("{game_version}-");
    Ok(builds
        .iter()
        .rev()
        .filter_map(|build| build.strip_prefix(&prefix))
        .map(|version| LoaderRelease {
            stable: true,
            recommended: Some(version) == recommended.map(String::as_str),
            version: version.to_owned(),
        })
        .collect())
}

/// Both official indexes point to the same artifact. A slow API shouldn't delay the XML index or
/// the per-game copy.
async fn neoforge_versions(
    client: &Client,
    api_url: &str,
    maven_url: &str,
    game_version: &str,
) -> Result<Vec<String>> {
    let xml = format!("{maven_url}/maven-metadata.xml");
    let copies = http::bmclapi(&format!("neoforge/list/{game_version}"))
        .into_iter()
        .chain(http::fallback_of(&xml));
    let sources = http::with_copies(vec![api_url.to_owned(), xml], copies);
    http::metadata_from(client, sources, |bytes| {
        parse_neoforge(&bytes, maven_url, game_version).ok_or_else(|| Error::NotTheFile {
            url: api_url.to_owned(),
            reason: "invalid NeoForge version index",
        })
    })
    .await
}

fn parse_neoforge(bytes: &[u8], maven_url: &str, game: &str) -> Option<Vec<String>> {
    let versions = if let Ok(index) = serde_json::from_slice::<NeoForgeVersions>(bytes) {
        index.versions
    } else if let Ok(builds) = serde_json::from_slice::<Vec<BmclapiNeoForge>>(bytes) {
        let mut versions: Vec<_> = builds
            .into_iter()
            .map(|build| match game {
                "1.20.1" => format!("1.20.1-{}", build.version.trim_start_matches("1.20.1-")),
                _ => build.version,
            })
            .collect();
        versions.sort_by(|a, b| loader::compare_versions(a, b));
        versions
    } else {
        return maven::parse(bytes, maven_url);
    };
    (!versions.is_empty() && versions.iter().all(|version| maven::valid_version(version)))
        .then_some(versions)
}

/// Versions before NeoForge's first release for 1.20.1.
fn before_neoforge(game_version: &str) -> bool {
    let Some(rest) = game_version.strip_prefix("1.") else {
        return false;
    };
    let mut numbers = rest.split('.').map(str::parse::<u32>);
    match (numbers.next(), numbers.next()) {
        (Some(Ok(minor)), patch) => {
            minor < 20 || (minor == 20 && matches!(patch, None | Some(Ok(0))))
        }
        _ => false,
    }
}

/// NeoForge includes the game version in its build number. `21.1.77` targets 1.21.1 and `21.0.5`
/// targets 1.21. With yearly releases, `26.1.2.10` targets 26.1.2 and `26.1.0.4` targets 26.1.
fn neoforge_game_version(version: &str) -> Option<String> {
    let numbers: Vec<&str> = version.split(['.', '-']).collect();
    let major: u32 = numbers.first()?.parse().ok()?;
    let (minor, patch) = (numbers.get(1)?, numbers.get(2)?);
    if major >= 25 {
        numbers.get(3)?;
        Some(if *patch == "0" {
            format!("{major}.{minor}")
        } else {
            format!("{major}.{minor}.{patch}")
        })
    } else if major >= 20 {
        Some(if *minor == "0" {
            format!("1.{major}")
        } else {
            format!("1.{major}.{minor}")
        })
    } else {
        None
    }
}

fn has_installer(game_version: &str) -> bool {
    let Some(rest) = game_version.strip_prefix("1.") else {
        return true;
    };
    let minor = rest
        .split('.')
        .next()
        .and_then(|minor| minor.parse::<u32>().ok());
    match minor {
        // Older installers bundle the files they install. See `install_legacy`.
        Some(minor) => minor >= 7,
        None => false,
    }
}

/// Older Forge builds sometimes end in the game version, as in `11.15.1.2318-1.8.9`. Packs often
/// omit that suffix. Look up the full name to find the installer.
async fn with_branch(client: &Client, loader: &LoaderVersion, game_version: &str) -> LoaderVersion {
    let suffix = format!("-{game_version}");
    if loader.loader != Loader::Forge || loader.version.ends_with(&suffix) {
        return loader.clone();
    }
    let full = format!("{game_version}-{}{suffix}", loader.version);
    let listed = forge_index(client)
        .await
        .ok()
        .and_then(|mut metadata| metadata.remove(game_version))
        .is_some_and(|builds| builds.contains(&full));
    if listed {
        LoaderVersion {
            loader: Loader::Forge,
            version: format!("{}{suffix}", loader.version),
        }
    } else {
        loader.clone()
    }
}

/// Both installers check existing files before trying their own network stack.
async fn prefetch_libraries(
    client: &Client,
    profile: &Profile,
    dir: &Path,
    report: impl Fn(Progress) + Sync,
) -> Result<()> {
    let env = Environment::current(Features::default());
    let mut libraries = version::library_downloads(&profile.libraries, &env, dir);
    libraries.retain(|file| {
        file.sha1.len() == 40
            && file.sha1.bytes().all(|b| b.is_ascii_hexdigit())
            && file.url.starts_with("https://")
    });
    download::install_files(client, libraries, 8, download::Check::Hash, report).await
}

pub(crate) async fn prefetch_server_libraries(
    client: &Client,
    installer: &Path,
    dir: &Path,
    report: impl Fn(Progress) + Sync,
) -> Result<()> {
    let path = installer.to_owned();
    let profile = tokio::task::spawn_blocking(move || read_profile(&path))
        .await
        .map_err(|err| Error::io(installer, std::io::Error::other(err)))??;
    prefetch_libraries(client, &profile, &dir.join("libraries"), report).await
}

pub(crate) fn installer_url(loader: &LoaderVersion, game_version: &str) -> String {
    let version = &loader.version;
    match loader.loader {
        Loader::NeoForge if game_version == "1.20.1" => {
            format!(
                "{NEOFORGE_1_20_1_MAVEN_URL}/1.20.1-{version}/forge-1.20.1-{version}-installer.jar"
            )
        }
        Loader::NeoForge => {
            format!("{NEOFORGE_MAVEN_URL}/{version}/neoforge-{version}-installer.jar")
        }
        _ => format!(
            "{FORGE_MAVEN_URL}/{game_version}-{version}/forge-{game_version}-{version}-installer.jar"
        ),
    }
}

/// Directory name the installer uses for this version.
fn version_id(loader: &LoaderVersion, game_version: &str) -> String {
    match loader.loader {
        Loader::NeoForge if game_version != "1.20.1" => format!("neoforge-{}", loader.version),
        _ => format!("{game_version}-forge-{}", loader.version),
    }
}

/// Resolve the console runtime only if the installer actually needs to run.
pub async fn install<F>(
    client: &Client,
    dirs: &GameDirs,
    loader: &LoaderVersion,
    game_version: &str,
    java: impl Future<Output = Result<std::path::PathBuf>>,
    on_progress: F,
) -> Result<ResolvedPatch>
where
    F: Fn(Progress) + Sync,
{
    let cached = async |id: &str| read_installed(dirs, id, game_version, loader.loader).await;
    let id = version_id(loader, game_version);
    if let Some(installed) = cached(&id).await {
        return Ok(installed.into());
    }
    let branched = LoaderVersion {
        loader: loader.loader,
        version: format!("{}-{game_version}", loader.version),
    };
    if loader.loader == Loader::Forge
        && let Some(installed) = cached(&version_id(&branched, game_version)).await
    {
        return Ok(installed.into());
    }
    let loader = &with_branch(client, loader, game_version).await;
    let id = version_id(loader, game_version);
    let _guard = INSTALLING.lock().await;
    if let Some(installed) = cached(&id).await {
        return Ok(installed.into());
    }

    let work_dir = dirs.root.join(".installers");
    let installer = work_dir.join(format!("{id}-installer.jar"));
    let url = installer_url(loader, game_version);
    on_progress(Progress::default());
    download::installer(client, loader.loader, &url, &installer, |progress| {
        on_progress(Progress {
            files_total: 1,
            files_done: usize::from(progress.bytes_done == progress.bytes_total),
            ..progress
        });
    })
    .await?;

    // Forge installers before 1.12.2-14.23.5.2851 need a window. They already contain the finished
    // profile and Forge JAR, so we can extract both without starting the installer.
    if let Some(legacy) = read_legacy_profile(&installer) {
        let result = install_legacy(dirs, &id, &installer, legacy).await;
        let _ = tokio::fs::remove_file(&installer).await;
        let _ = tokio::fs::remove_dir(&work_dir).await;
        result?;
        // These libraries arrive with the game's own downloads. They aren't on disk yet.
        return read_version(dirs, &id)
            .await
            .map(Into::into)
            .ok_or_else(|| Error::LoaderInstaller(format!("no version {id} after installing")));
    }

    let profile = match read_profile(&installer) {
        Ok(profile) => profile,
        Err(err) => {
            let _ = tokio::fs::remove_file(&installer).await;
            return Err(err);
        }
    };
    if let Err(err) = prefetch_libraries(client, &profile, &dirs.libraries(), &on_progress).await {
        log::warn!("prefetching {id} libraries failed, the installer will try: {err}");
    }

    on_progress(Progress::default());
    let result = match java.await {
        Ok(path) => run_installer(dirs, &installer, &profile, &path, &on_progress).await,
        Err(err) => Err(err),
    };
    let _ = tokio::fs::remove_file(&installer).await;
    let _ = tokio::fs::remove_file(installer.with_extension("jar.log")).await;
    let _ = tokio::fs::remove_dir(&work_dir).await;
    let id = result?;

    cached(&id)
        .await
        .map(Into::into)
        .ok_or_else(|| Error::LoaderInstaller(format!("no version {id} after installing")))
}

/// Reads the version profile the installer wrote.
async fn read_version(dirs: &GameDirs, id: &str) -> Option<InstalledVersion> {
    let path = dirs.versions().join(id).join(format!("{id}.json"));
    let bytes = tokio::fs::read(path).await.ok()?;
    serde_json::from_slice(&bytes).ok()
}

async fn read_installed(
    dirs: &GameDirs,
    id: &str,
    game: &str,
    loader: Loader,
) -> Option<InstalledVersion> {
    let libraries = dirs.libraries();
    let ready = |version: &InstalledVersion| {
        libraries_present(version, &libraries, game, loader)
            && installer_outputs_present(version, &libraries, id, game, loader)
    };
    if let Some(version) = read_version(dirs, id).await.filter(ready) {
        return Some(version);
    }
    // Early Forge 49 installers write IDs like 1.20.3-forge49.0.2.
    if matches!(game, "1.20.3" | "1.20.4") && loader == Loader::Forge {
        let build = id.strip_prefix(&format!("{game}-forge-"))?;
        return read_version(dirs, &format!("{game}-forge{build}"))
            .await
            .filter(ready);
    }
    None
}

fn nonempty_file(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|file| file.is_file() && file.len() > 0)
}

fn libraries_present(
    version: &InstalledVersion,
    libraries: &Path,
    game: &str,
    loader: Loader,
) -> bool {
    version.libraries.iter().all(|library| {
        let Some(path) = library
            .downloads
            .artifact
            .as_ref()
            .and_then(|a| a.path.as_ref())
        else {
            return true;
        };
        // Selene downloads replacements separately. Running Forge again won't supply them.
        nonempty_file(&libraries.join(path))
            || compat::replacement(&library.name, game, Some(loader)).is_some()
    })
}

// The installer writes version.json before it patches Minecraft. The game loads the
// patched JARs at startup even when they aren't in the profile's list of libraries.
fn installer_outputs_present(
    version: &InstalledVersion,
    libraries: &Path,
    id: &str,
    game: &str,
    loader: Loader,
) -> bool {
    let main = version.main_class.as_str();
    if !matches!(
        main,
        "cpw.mods.modlauncher.Launcher"
            | "cpw.mods.bootstraplauncher.BootstrapLauncher"
            | "net.minecraftforge.bootstrap.BootstrapLauncher"
            | "net.minecraftforge.bootstrap.ForgeBootstrap"
            | "net.neoforged.fml.startup.Client"
    ) {
        return true;
    }
    let present = |name: &str| {
        loader::maven_path(name).is_some_and(|path| nonempty_file(&libraries.join(path)))
    };
    let module = if let Some(build) = id.strip_prefix("neoforge-") {
        if main == "net.neoforged.fml.startup.Client"
            && present(&format!("net.neoforged:minecraft-client-patched:{build}"))
        {
            return present(&format!("net.neoforged:neoforge:{build}:universal"));
        }
        format!("net.neoforged:neoforge:{build}")
    } else {
        let Some(build) = id.strip_prefix(&format!("{game}-forge")) else {
            return false;
        };
        let build = build.strip_prefix('-').unwrap_or(build);
        let group = if loader == Loader::NeoForge {
            "net.neoforged"
        } else {
            "net.minecraftforge"
        };
        format!("{group}:forge:{game}-{build}")
    };
    if !present(&format!("{module}:universal")) || !present(&format!("{module}:client")) {
        return false;
    }
    if main == "net.minecraftforge.bootstrap.ForgeBootstrap" {
        return true;
    }
    let minor = game.strip_prefix("1.").and_then(|v| v.split('.').next());
    if matches!(minor, Some("13" | "14" | "15")) {
        return present(&format!("net.minecraft:client:{game}:extra"))
            || (game == "1.14.4" && present("net.minecraft:client:1.14.4:extra-stable"));
    }
    // From 1.16 on, two builds for the same game can use different mappings.
    let Some(args) = &version.arguments else {
        return false;
    };
    args.game.windows(2).any(|pair| {
        let [
            version::Argument::Plain(key),
            version::Argument::Plain(mapping),
        ] = pair
        else {
            return false;
        };
        matches!(key.as_str(), "--fml.mcpVersion" | "--fml.neoFormVersion")
            && present(&format!("net.minecraft:client:{game}-{mapping}:extra"))
    })
}

/// Runs the installer without a window and returns the installed version ID.
async fn run_installer<F>(
    dirs: &GameDirs,
    installer: &Path,
    profile: &Profile,
    java: &Path,
    on_progress: &F,
) -> Result<String>
where
    F: Fn(Progress),
{
    let profiles = dirs.root.join(LAUNCHER_PROFILES);
    if !profiles.exists() {
        tokio::fs::write(&profiles, r#"{"profiles":{}}"#)
            .await
            .map_err(|err| Error::io(&profiles, err))?;
    }

    let mut command = Command::new(java);
    command
        .arg("-Djava.awt.headless=true")
        .arg("-jar")
        .arg(installer)
        .arg("--installClient")
        .arg(&dirs.root)
        .current_dir(installer.parent().unwrap_or(&dirs.root))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(CREATE_NO_WINDOW);
    let mut child = command.spawn().map_err(|err| Error::io(java, err))?;

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| Error::LoaderInstaller("installer output stream unavailable".into()))?;
    // Drain both pipes concurrently. A full stderr pipe can otherwise stall the installer.
    let (tail, output) = tokio::try_join!(
        installer_progress(stdout, profile.steps, on_progress),
        child.wait_with_output()
    )
    .map_err(|err| Error::io(java, err))?;
    if output.status.success() {
        return Ok(profile.id.clone());
    }
    let errors = String::from_utf8_lossy(&output.stderr);
    let message = format!("{}\n{}", tail.join("\n"), errors.trim());
    Err(Error::LoaderInstaller(message.trim().to_owned()))
}

async fn installer_progress(
    stdout: impl AsyncRead + Unpin,
    total: u64,
    on_progress: &impl Fn(Progress),
) -> std::io::Result<Vec<String>> {
    // Java writes paths using the system code page. Some lines won't decode as UTF-8.
    let mut stdout = BufReader::new(stdout);
    let mut buffer = Vec::new();
    let mut tail = VecDeque::with_capacity(OUTPUT_TAIL_LINES);
    let mut steps = 0;
    while stdout.read_until(b'\n', &mut buffer).await? > 0 {
        let line = String::from_utf8_lossy(&buffer);
        if line.starts_with("Considering library") || line.trim_start().starts_with("MainClass:") {
            steps += 1;
            on_progress(Progress {
                bytes_done: steps.min(total),
                bytes_total: total,
                ..Progress::default()
            });
        }
        if tail.len() == OUTPUT_TAIL_LINES {
            tail.pop_front();
        }
        tail.push_back(line.trim_end().to_owned());
        buffer.clear();
    }
    Ok(tail.into())
}

/// The version profile and destination of the bundled Forge JAR in an older `install_profile.json`.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LegacyProfile {
    install: LegacyInstall,
    version_info: LegacyVersion,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LegacyInstall {
    path: String,
    file_path: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LegacyVersion {
    main_class: String,
    minecraft_arguments: Option<String>,
    #[serde(default)]
    libraries: Vec<LegacyLibrary>,
}

#[derive(Deserialize)]
struct LegacyLibrary {
    name: String,
    url: Option<String>,
    /// `false` marks server-only libraries.
    clientreq: Option<bool>,
    natives: Option<serde_json::Value>,
}

const MOJANG_LIBRARIES_URL: &str = "https://libraries.minecraft.net/";

fn read_legacy_profile(installer: &Path) -> Option<LegacyProfile> {
    let file = std::fs::File::open(installer).ok()?;
    let mut archive = zip::ZipArchive::new(file).ok()?;
    let text = read_entry(&mut archive, installer, "install_profile.json").ok()?;
    serde_json::from_str(&text).ok()
}

/// Writes the old installer's version profile and extracts its Forge JAR. The usual library
/// downloader handles the rest, including mirrors.
async fn install_legacy(
    dirs: &GameDirs,
    id: &str,
    installer: &Path,
    profile: LegacyProfile,
) -> Result<()> {
    let forge_path = loader::maven_path(&profile.install.path)
        .map(|path| dirs.libraries().join(path))
        .ok_or_else(|| {
            Error::LoaderInstaller(format!("bad Forge name {}", profile.install.path))
        })?;
    let installer = installer.to_owned();
    let entry = profile.install.file_path.clone();
    let target = forge_path.clone();
    tokio::task::spawn_blocking(move || -> Result<()> {
        let file = std::fs::File::open(&installer).map_err(|err| Error::io(&installer, err))?;
        let mut archive =
            zip::ZipArchive::new(file).map_err(|err| Error::io(&installer, err.into()))?;
        let mut jar = archive
            .by_name(&entry)
            .map_err(|err| Error::io(installer.join(&entry), err.into()))?;
        let mut bytes = Vec::new();
        jar.read_to_end(&mut bytes)
            .map_err(|err| Error::io(installer.join(&entry), err))?;
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|err| Error::io(parent, err))?;
        }
        crate::fs::write_atomic_blocking(&target, &bytes)
    })
    .await
    .map_err(|err| Error::LoaderInstaller(err.to_string()))??;

    let version = legacy_version_json(&profile.version_info);
    let path = dirs.versions().join(id).join(format!("{id}.json"));
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|err| Error::io(parent, err))?;
    }
    crate::fs::write_atomic(&path, &serde_json::to_vec_pretty(&version)?).await
}

/// Converts an old profile to the format newer installers write. Keep native libraries in the game
/// profile, which covers every platform.
fn legacy_version_json(version: &LegacyVersion) -> serde_json::Value {
    let libraries: Vec<serde_json::Value> = version
        .libraries
        .iter()
        .filter(|library| library.clientreq != Some(false) && library.natives.is_none())
        .filter_map(|library| {
            let path = loader::maven_path(&library.name)?;
            let base = library.url.as_deref().unwrap_or(MOJANG_LIBRARIES_URL);
            let base = base.trim_end_matches('/');
            Some(serde_json::json!({
                "name": library.name,
                "downloads": { "artifact": {
                    "path": path,
                    "url": format!("{base}/{path}"),
                    "sha1": "",
                    "size": 0,
                }},
            }))
        })
        .collect();
    serde_json::json!({
        "mainClass": version.main_class,
        "minecraftArguments": version.minecraft_arguments,
        "libraries": libraries,
    })
}

fn read_profile(installer: &Path) -> Result<Profile> {
    let file = std::fs::File::open(installer).map_err(|err| Error::io(installer, err))?;
    let mut archive = zip::ZipArchive::new(file).map_err(|err| Error::io(installer, err.into()))?;
    let profile: InstallProfile = serde_json::from_str(&read_entry(
        &mut archive,
        installer,
        "install_profile.json",
    )?)?;
    let version: LibraryList = serde_json::from_str(&read_entry(
        &mut archive,
        installer,
        profile.json.trim_start_matches('/'),
    )?)?;

    let processors = profile
        .processors
        .iter()
        .filter(|processor| {
            processor.sides.is_empty() || processor.sides.iter().any(|side| side == "client")
        })
        .count();
    let steps = profile.libraries.len() + version.libraries.len() + processors;
    let libraries = profile
        .libraries
        .into_iter()
        .chain(version.libraries)
        .filter_map(|library| serde_json::from_value(library).ok())
        .collect();
    Ok(Profile {
        id: profile.version,
        steps: steps as u64,
        libraries,
    })
}

fn read_entry(
    archive: &mut zip::ZipArchive<std::fs::File>,
    installer: &Path,
    name: &str,
) -> Result<String> {
    let mut entry = archive
        .by_name(name)
        .map_err(|err| Error::io(installer.join(name), err.into()))?;
    let mut text = String::new();
    entry
        .read_to_string(&mut text)
        .map_err(|err| Error::io(installer.join(name), err))?;
    Ok(text)
}

impl From<InstalledVersion> for ResolvedPatch {
    fn from(version: InstalledVersion) -> Self {
        Self {
            main_class: version.main_class,
            arguments: version.arguments,
            minecraft_arguments: version.minecraft_arguments,
            libraries: version.libraries,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_profile(dirs: &GameDirs, id: &str, main: &str) {
        let folder = dirs.versions().join(id);
        std::fs::create_dir_all(&folder).unwrap();
        let profile = serde_json::json!({ "mainClass": main });
        std::fs::write(folder.join(format!("{id}.json")), profile.to_string()).unwrap();
    }

    fn write_library(dirs: &GameDirs, name: &str, data: &[u8]) {
        let jar = dirs.libraries().join(loader::maven_path(name).unwrap());
        std::fs::create_dir_all(jar.parent().unwrap()).unwrap();
        std::fs::write(jar, data).unwrap();
    }

    #[tokio::test]
    async fn forge_can_write_the_profile_before_it_finishes_patching_the_client() {
        let root = tempfile::tempdir().unwrap();
        let dirs = GameDirs::new(root.path());
        let id = "1.13.2-forge-25.0.223";
        write_profile(&dirs, id, "cpw.mods.modlauncher.Launcher");
        let cached = async || read_installed(&dirs, id, "1.13.2", Loader::Forge).await;
        write_library(
            &dirs,
            "net.minecraftforge:forge:1.13.2-25.0.223:universal",
            b"forge",
        );
        assert!(cached().await.is_none());
        let client = "net.minecraftforge:forge:1.13.2-25.0.223:client";
        write_library(&dirs, client, b"");
        write_library(&dirs, "net.minecraft:client:1.13.2:extra", b"extra");
        assert!(cached().await.is_none());
        write_library(&dirs, client, b"client");
        assert!(cached().await.is_some());
        write_library(&dirs, "net.minecraft:client:1.13.2:extra", b"");
        assert!(cached().await.is_none());
    }

    #[tokio::test]
    async fn forge_needs_the_extra_jar_for_its_mappings() {
        let root = tempfile::tempdir().unwrap();
        let dirs = GameDirs::new(root.path());
        let id = "1.16.4-forge-35.1.37";
        let profile = serde_json::json!({
            "mainClass": "cpw.mods.modlauncher.Launcher",
            "arguments": { "game": ["--fml.mcpVersion", "20201102.104115"] }
        });
        let folder = dirs.versions().join(id);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join(format!("{id}.json")), profile.to_string()).unwrap();
        for classifier in ["client", "universal"] {
            let name = format!("net.minecraftforge:forge:1.16.4-35.1.37:{classifier}");
            write_library(&dirs, &name, b"forge");
        }
        let cached = async || read_installed(&dirs, id, "1.16.4", Loader::Forge).await;
        write_library(&dirs, "net.minecraft:client:1.16.4:extra", b"old");
        assert!(cached().await.is_none());
        write_library(
            &dirs,
            "net.minecraft:client:1.16.4-20201102.104115:extra",
            b"extra",
        );
        assert!(cached().await.is_some());
    }

    #[tokio::test]
    async fn forge_49_can_leave_out_the_dash_before_the_build_number() {
        let root = tempfile::tempdir().unwrap();
        let dirs = GameDirs::new(root.path());
        for (game, build) in [("1.20.3", "49.0.2"), ("1.20.4", "49.0.3")] {
            write_profile(
                &dirs,
                &format!("{game}-forge{build}"),
                "net.minecraftforge.bootstrap.ForgeBootstrap",
            );
            let id = format!("{game}-forge-{build}");
            let cached = async || read_installed(&dirs, &id, game, Loader::Forge).await;
            let name = format!("net.minecraftforge:forge:{game}-{build}");
            write_library(&dirs, &format!("{name}:client"), b"client");
            assert!(cached().await.is_none());
            write_library(&dirs, &format!("{name}:universal"), b"forge");
            assert!(cached().await.is_some(), "{game}");
        }
    }

    #[tokio::test]
    async fn forge_48_needs_the_client_and_its_matching_extra_jar() {
        let root = tempfile::tempdir().unwrap();
        let dirs = GameDirs::new(root.path());
        let id = "1.20.2-forge-48.1.0";
        let profile = serde_json::json!({
            "mainClass": "net.minecraftforge.bootstrap.BootstrapLauncher",
            "arguments": { "game": ["--fml.mcpVersion", "20230921.100330"] }
        });
        let folder = dirs.versions().join(id);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join(format!("{id}.json")), profile.to_string()).unwrap();
        let cached = async || read_installed(&dirs, id, "1.20.2", Loader::Forge).await;
        let name = "net.minecraftforge:forge:1.20.2-48.1.0";
        write_library(&dirs, &format!("{name}:universal"), b"forge");
        assert!(cached().await.is_none());
        write_library(&dirs, &format!("{name}:client"), b"client");
        assert!(cached().await.is_none());
        write_library(
            &dirs,
            "net.minecraft:client:1.20.2-20230921.100330:extra",
            b"extra",
        );
        assert!(cached().await.is_some());
    }

    #[tokio::test]
    async fn neoforge_can_put_the_patched_client_in_its_own_artifact() {
        let root = tempfile::tempdir().unwrap();
        let dirs = GameDirs::new(root.path());
        let id = "neoforge-21.10.64";
        write_profile(&dirs, id, "net.neoforged.fml.startup.Client");
        let cached = async || read_installed(&dirs, id, "1.21.10", Loader::NeoForge).await;
        write_library(
            &dirs,
            "net.neoforged:neoforge:21.10.64:universal",
            b"neoforge",
        );
        assert!(cached().await.is_none());
        write_library(
            &dirs,
            "net.neoforged:minecraft-client-patched:21.10.64",
            b"client",
        );
        assert!(cached().await.is_some());
    }

    #[tokio::test]
    async fn reopening_forge_does_not_require_the_libraries_selene_replaced() {
        let root = tempfile::tempdir().unwrap();
        let dirs = GameDirs::new(root.path());
        let id = "1.7.2-forge-10.12.2.1161-mc172";
        let folder = dirs.versions().join(id);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::create_dir_all(dirs.libraries()).unwrap();
        let library = |name: &str, path: &str| {
            serde_json::json!({
                "name": name,
                "downloads": { "artifact": { "path": path, "url": "", "sha1": "", "size": 0 } }
            })
        };
        let profile = serde_json::json!({
            "mainClass": "net.minecraft.launchwrapper.Launch",
            "libraries": [
                library("net.minecraftforge:forge:1.7.2-10.12.2.1161-mc172", "forge.jar"),
                library("org.apache.logging.log4j:log4j-core:2.0-beta9", "log4j-core-2.0-beta9.jar")
            ]
        });
        std::fs::write(folder.join(format!("{id}.json")), profile.to_string()).unwrap();
        let jar = dirs.libraries().join("forge.jar");
        let cached = async || read_installed(&dirs, id, "1.7.2", Loader::Forge).await;
        assert!(cached().await.is_none());
        std::fs::write(&jar, []).unwrap();
        assert!(cached().await.is_none());
        std::fs::write(&jar, b"forge").unwrap();
        assert!(cached().await.is_some());
    }

    #[test]
    fn both_official_indexes_produce_the_same_forge_builds() {
        let json = br#"{"1.21.4":["1.21.4-54.1.1","1.21.4-54.1.2","1.21.4-54.1.22"],"1.7.10":["1.7.10-10.13.4.1614-1.7.10"]}"#;
        let xml = b"<metadata><groupId>net.minecraftforge</groupId><artifactId>forge</artifactId>
          <versioning><versions>
          <version>1.21.4-54.1.2</version><version>1.21.4-54.1.1</version>
          <version>1.7.10-10.13.4.1614-1.7.10</version>
          <version>1.21.4-54.1.22</version>
          </versions></versioning></metadata>";
        assert_eq!(parse_index(json).unwrap(), parse_index(xml).unwrap());
        assert!(parse_index(b"{}").is_none());
        assert!(parse_index(br#"{"1.21.4":["1.20.1-47.4.32"]}"#).is_none());
        assert!(parse_index(br#"{"1.21.4":["1.21.4-../../other"]}"#).is_none());
    }

    #[tokio::test]
    async fn versions_without_an_installer_need_no_network() {
        let client = Client::builder()
            .no_proxy()
            .timeout(std::time::Duration::from_millis(1))
            .build()
            .unwrap();
        assert_eq!(forge_releases(&client, "1.6.4").await.unwrap(), []);
    }

    #[tokio::test]
    async fn installer_progress_keeps_the_last_lines_and_caps_the_step_count() {
        let mut output = b"Considering library a\n".repeat(OUTPUT_TAIL_LINES);
        output.extend_from_slice(b"  MainClass: example\r\nproblem \xff");
        let steps = std::cell::Cell::new(0);
        let lines = installer_progress(output.as_slice(), 5, &|p| steps.set(p.bytes_done))
            .await
            .unwrap();
        assert_eq!(steps.get(), 5);
        assert_eq!(lines.len(), OUTPUT_TAIL_LINES);
        assert_eq!(lines[OUTPUT_TAIL_LINES - 2], "  MainClass: example");
        assert_eq!(lines[OUTPUT_TAIL_LINES - 1], "problem \u{fffd}");
    }

    #[test]
    fn neoforge_accepts_its_api_maven_and_game_specific_copy() {
        let api = br#"{"versions":["21.4.1-beta","21.4.2"]}"#;
        let xml = b"<metadata><groupId>net.neoforged</groupId><artifactId>neoforge</artifactId>
          <versioning><versions>
          <version>21.4.1-beta</version><version>21.4.2</version>
          </versions></versioning></metadata>";
        let copy = br#"[{"version":"21.4.2"},{"version":"21.4.1-beta"}]"#;
        for data in [api.as_slice(), xml, copy] {
            assert_eq!(
                parse_neoforge(data, NEOFORGE_MAVEN_URL, "1.21.4").unwrap(),
                ["21.4.1-beta", "21.4.2"]
            );
        }
        let legacy = br#"[{"version":"47.1.1"},{"version":"1.20.1-47.1.2"}]"#;
        assert_eq!(
            parse_neoforge(legacy, NEOFORGE_1_20_1_MAVEN_URL, "1.20.1").unwrap(),
            ["1.20.1-47.1.1", "1.20.1-47.1.2"]
        );
        for bad in [
            r#"{"versions":[]}"#,
            r#"{"versions":["21.4/2"]}"#,
            "[]",
            "not JSON",
        ] {
            assert!(parse_neoforge(bad.as_bytes(), NEOFORGE_MAVEN_URL, "1.21.4").is_none());
        }
    }

    #[tokio::test]
    async fn a_silent_neoforge_api_does_not_block_the_official_maven_index() {
        let silent = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let api = format!("http://{}/versions", silent.local_addr().unwrap());
        let index = crate::test_http::serve(&[(
            "/net/neoforged/neoforge/maven-metadata.xml",
            b"<metadata>
             <groupId>net.neoforged</groupId><artifactId>neoforge</artifactId>
             <versioning><versions><version>21.4.161</version></versions></versioning>
             </metadata>",
        )])
        .await;
        let maven = format!("{index}/net/neoforged/neoforge");
        let client = Client::builder().no_proxy().build().unwrap();
        let result = tokio::time::timeout(
            Duration::from_secs(3),
            http::official_only(neoforge_versions(&client, &api, &maven, "1.21.4")),
        )
        .await
        .expect("the XML was available")
        .unwrap();
        assert_eq!(result, ["21.4.161"]);
    }

    #[test]
    fn knows_versions_before_neoforge() {
        assert!(before_neoforge("1.19.4"));
        assert!(before_neoforge("1.20"));
        assert!(before_neoforge("1.8.9"));
        assert!(!before_neoforge("1.20.1"));
        assert!(!before_neoforge("1.21"));
        assert!(!before_neoforge("26.1"));
    }

    #[test]
    fn maps_neoforge_builds_to_game_versions() {
        assert_eq!(neoforge_game_version("21.1.265").as_deref(), Some("1.21.1"));
        assert_eq!(neoforge_game_version("21.0.167").as_deref(), Some("1.21"));
        assert_eq!(
            neoforge_game_version("20.2.3-beta").as_deref(),
            Some("1.20.2")
        );
        assert_eq!(
            neoforge_game_version("26.1.2.124").as_deref(),
            Some("26.1.2")
        );
        assert_eq!(
            neoforge_game_version("26.1.0.19-beta").as_deref(),
            Some("26.1")
        );
        assert_eq!(neoforge_game_version("0.25w14craftmine.3-beta"), None);
    }

    #[test]
    fn offers_forge_from_1_7() {
        assert!(has_installer("1.20.1"));
        assert!(has_installer("26.1.2"));
        assert!(has_installer("1.12.2"));
        assert!(has_installer("1.7.10"));
        assert!(!has_installer("1.6.4"));
    }

    #[test]
    fn turns_old_profiles_into_versions() {
        let version: LegacyVersion = serde_json::from_str(
            r#"{
                "mainClass": "net.minecraft.launchwrapper.Launch",
                "minecraftArguments": "--tweakClass x",
                "libraries": [
                    {"name": "net.minecraftforge:forge:1.8.9-11.15.1.2318-1.8.9",
                     "url": "https://maven.minecraftforge.net/"},
                    {"name": "net.minecraft:launchwrapper:1.12", "serverreq": true},
                    {"name": "org.jline:jline:3.5.1", "clientreq": false},
                    {"name": "org.lwjgl:lwjgl-platform:2.9.4", "natives": {"windows": "natives-windows"}}
                ]
            }"#,
        )
        .unwrap();
        let json = legacy_version_json(&version);
        let libraries = json["libraries"].as_array().unwrap();
        assert_eq!(libraries.len(), 2);
        assert_eq!(
            libraries[0]["downloads"]["artifact"]["url"],
            "https://maven.minecraftforge.net/net/minecraftforge/forge/1.8.9-11.15.1.2318-1.8.9/forge-1.8.9-11.15.1.2318-1.8.9.jar"
        );
        assert_eq!(
            libraries[1]["downloads"]["artifact"]["url"],
            "https://libraries.minecraft.net/net/minecraft/launchwrapper/1.12/launchwrapper-1.12.jar"
        );
        let installed: InstalledVersion = serde_json::from_value(json).unwrap();
        assert_eq!(installed.main_class, "net.minecraft.launchwrapper.Launch");
    }

    #[test]
    fn names_installers_and_versions() {
        let forge = LoaderVersion {
            loader: Loader::Forge,
            version: "47.4.10".into(),
        };
        let neoforge = LoaderVersion {
            loader: Loader::NeoForge,
            version: "21.1.265".into(),
        };

        assert_eq!(
            installer_url(&forge, "1.20.1"),
            "https://maven.minecraftforge.net/net/minecraftforge/forge/1.20.1-47.4.10/forge-1.20.1-47.4.10-installer.jar"
        );
        assert_eq!(
            installer_url(&neoforge, "1.21.1"),
            "https://maven.neoforged.net/releases/net/neoforged/neoforge/21.1.265/neoforge-21.1.265-installer.jar"
        );
        assert_eq!(version_id(&forge, "1.20.1"), "1.20.1-forge-47.4.10");
        assert_eq!(version_id(&neoforge, "1.21.1"), "neoforge-21.1.265");

        let old_neoforge = LoaderVersion {
            loader: Loader::NeoForge,
            version: "47.1.106".into(),
        };
        assert_eq!(
            installer_url(&old_neoforge, "1.20.1"),
            "https://maven.neoforged.net/releases/net/neoforged/forge/1.20.1-47.1.106/forge-1.20.1-47.1.106-installer.jar"
        );
        assert_eq!(version_id(&old_neoforge, "1.20.1"), "1.20.1-forge-47.1.106");
    }
}
