use std::collections::{BTreeMap, HashMap};
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use reqwest::Client;
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use tokio::fs;

use crate::download::{self, Download, Progress};
use crate::{Error, Result, cache, http};

/// Index of every Java runtime Mojang ships, the same one the official launcher reads.
pub const RUNTIME_INDEX_URL: &str = "https://launchermeta.mojang.com/v1/products/java-runtime/2ec0cc96c44e5a76b9c8b7c39df7210883d12871/all.json";

/// Eclipse Temurin and Azul Zulu builds, used when Mojang's runtimes cannot be downloaded.
const ADOPTIUM_API: &str = "https://api.adoptium.net/v3/assets/latest/";
const ADOPTIUM_MIRROR: &str = "https://mirrors.tuna.tsinghua.edu.cn/Adoptium/";
const ZULU_API: &str = "https://api.azul.com/metadata/v1/zulu/packages/";

const INSTALL_MARKER: &str = ".selene-runtime.json";
const DOWNLOAD_CONCURRENCY: usize = 16;

mod staging;

const VENDORS: [Vendor; 2] = [Vendor::Temurin, Vendor::Zulu];

/// Runtime releases keyed by platform, then by component (`java-runtime-delta`, `jre-legacy`, ...).
pub type RuntimeIndex = HashMap<String, HashMap<String, Vec<RuntimeRelease>>>;

#[derive(Debug, Clone, Deserialize)]
pub struct RuntimeRelease {
    pub manifest: FileRef,
    pub version: RuntimeVersion,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RuntimeVersion {
    pub name: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct FileRef {
    pub sha1: String,
    pub size: u64,
    pub url: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RuntimeManifest {
    pub files: BTreeMap<String, RuntimeEntry>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum RuntimeEntry {
    File {
        #[serde(default)]
        executable: bool,
        downloads: FileDownloads,
    },
    Directory,
    Link {
        target: String,
    },
}

#[derive(Debug, Clone, Deserialize)]
pub struct FileDownloads {
    pub raw: FileRef,
}

#[derive(Debug, Clone, Deserialize)]
struct AdoptiumAsset {
    binary: AdoptiumBinary,
    release_name: String,
}

#[derive(Debug, Clone, Deserialize)]
struct AdoptiumBinary {
    package: AdoptiumPackage,
}

#[derive(Debug, Clone, Deserialize)]
struct AdoptiumPackage {
    checksum: String,
    link: String,
    name: String,
    size: u64,
}

#[derive(Debug, Clone, Deserialize)]
struct ZuluPackage {
    package_uuid: String,
}

#[derive(Debug, Clone, Deserialize)]
struct ZuluDetails {
    download_url: String,
    java_version: Vec<u32>,
    sha256_hash: String,
    size: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
struct InstallMarker {
    version: String,
    manifest_sha1: String,
}

#[derive(Debug, Clone)]
pub struct JavaRuntime {
    pub component: String,
    pub version: String,
    pub home: PathBuf,
}

impl JavaRuntime {
    /// `javaw` on Windows so the game starts without a console window.
    pub fn executable(&self) -> PathBuf {
        if cfg!(windows) {
            self.home.join("bin").join("javaw.exe")
        } else if cfg!(target_os = "macos") {
            self.home.join("jre.bundle/Contents/Home/bin/java")
        } else {
            self.home.join("bin").join("java")
        }
    }

    /// `java` with console output, for tools whose output the launcher reads.
    pub fn console_executable(&self) -> PathBuf {
        if cfg!(windows) {
            self.home.join("bin").join("java.exe")
        } else {
            self.executable()
        }
    }

    async fn check_binaries(&self) -> Result<()> {
        check_executable(&self.executable()).await?;
        if cfg!(windows) {
            check_executable(&self.console_executable()).await?;
        }
        Ok(())
    }
}

pub(crate) async fn check_executable(path: &Path) -> Result<()> {
    match fs::metadata(path).await {
        Ok(meta) if meta.is_file() && meta.len() > 0 => Ok(()),
        Err(err) if err.kind() != std::io::ErrorKind::NotFound => Err(Error::io(path, err)),
        _ => Err(Error::JavaNotFound(path.to_owned())),
    }
}

/// Mojang's name for the platform this launcher was built for.
pub fn platform() -> Option<&'static str> {
    platform_key(std::env::consts::OS, std::env::consts::ARCH)
}

fn platform_key(os: &str, arch: &str) -> Option<&'static str> {
    let key = match (os, arch) {
        ("windows", "x86_64") => "windows-x64",
        ("windows", "x86") => "windows-x86",
        ("windows", "aarch64") => "windows-arm64",
        ("macos", "x86_64") => "mac-os",
        ("macos", "aarch64") => "mac-os-arm64",
        ("linux", "x86_64") => "linux",
        ("linux", "x86") => "linux-i386",
        _ => return None,
    };
    Some(key)
}

/// The list of Java runtimes, from the copy in `runtimes_dir` when offline. It is fetched once
/// per session, so launching an installed game does not wait on the network for it.
pub async fn fetch_index(client: &Client, runtimes_dir: &Path) -> Result<RuntimeIndex> {
    static INDEX: tokio::sync::OnceCell<RuntimeIndex> = tokio::sync::OnceCell::const_new();
    let path = runtimes_dir.join("index.json");
    INDEX
        .get_or_try_init(|| http::official_only(cache::get_json(client, RUNTIME_INDEX_URL, &path)))
        .await
        .cloned()
}

static AUTO_UPDATE: AtomicBool = AtomicBool::new(true);

/// Whether a runtime the launcher installed moves to Mojang's newer build of it. Off, the
/// installed build stays until the player turns this back on.
pub fn set_auto_update(enabled: bool) {
    AUTO_UPDATE.store(enabled, Ordering::Relaxed);
}

/// Moves every Mojang runtime in `runtimes_dir` to its current build. Returns the components
/// that were updated. Other vendors' builds and Java the player picked are left alone.
pub async fn update_installed(client: &Client, runtimes_dir: &Path) -> Result<Vec<String>> {
    if !AUTO_UPDATE.load(Ordering::Relaxed) {
        return Ok(Vec::new());
    }
    let platform = platform().ok_or(Error::UnsupportedPlatform)?;
    let index = fetch_index(client, runtimes_dir).await?;
    let mut entries = match fs::read_dir(runtimes_dir).await {
        Ok(entries) => entries,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(Error::io(runtimes_dir, err)),
    };
    let mut updated = Vec::new();
    while let Some(entry) = entries
        .next_entry()
        .await
        .map_err(|err| Error::io(runtimes_dir, err))?
    {
        let component = entry.file_name().to_string_lossy().into_owned();
        let Some(marker) = read_marker(&entry.path()).await else {
            continue;
        };
        let Some([major, ..]) = version_key(&marker.version) else {
            continue;
        };
        let Some(release) = find_release(&index, platform, &component, major) else {
            continue;
        };
        if !keep_installed(&marker, release, major, true) {
            install(client, &index, &component, major, runtimes_dir, |_| {}).await?;
            updated.push(component);
        }
    }
    Ok(updated)
}

// Mojang uses 8u51, Temurin jdk8u512-b09 or jdk-21.0.7+6, and Zulu dotted versions.
// Compare numeric fields so 21.0.10 follows 21.0.9. Ignore certificate suffixes.
fn version_key(name: &str) -> Option<[u32; 6]> {
    let name = name
        .strip_prefix("jdk-")
        .or_else(|| name.strip_prefix("jdk"))
        .unwrap_or(name);
    let name = name.strip_prefix("1.").unwrap_or(name);
    let mut fields = [0; 6];
    let (version, build) = name.split_once('-').unwrap_or((name, ""));
    if let Some((major, update)) = version.split_once('u') {
        fields[0] = major.parse().ok()?;
        fields[2] = update.parse().ok()?;
    } else {
        for (index, part) in version.split(['.', '_', '+']).enumerate() {
            *fields.get_mut(index)? = part.parse().ok()?;
        }
    }
    if let Some(number) = build.strip_prefix('b') {
        fields[5] = number.parse().ok()?;
    }
    (fields[0] > 0).then_some(fields)
}

fn compatible(name: &str, major: u32) -> bool {
    version_key(name).is_some_and(|key| key[0] == major)
}

fn find_release<'a>(
    index: &'a RuntimeIndex,
    platform: &str,
    component: &str,
    major: u32,
) -> Option<&'a RuntimeRelease> {
    index
        .get(platform)?
        .get(component)?
        .iter()
        .filter(|release| compatible(&release.version.name, major))
        .max_by_key(|release| version_key(&release.version.name))
}

pub(crate) fn component_for<'a>(
    index: &'a RuntimeIndex,
    platform: &str,
    major: u32,
) -> Option<&'a str> {
    index
        .get(platform)?
        .keys()
        .map(String::as_str)
        .filter(|name| name.starts_with("java-runtime-") || *name == "jre-legacy")
        .filter_map(|name| {
            let release = find_release(index, platform, name, major)?;
            Some((
                !name.ends_with("-snapshot"),
                version_key(&release.version.name)?,
                name,
            ))
        })
        .max()
        .map(|(_, _, name)| name)
}

fn keep_installed(
    marker: &InstallMarker,
    release: &RuntimeRelease,
    major: u32,
    auto_update: bool,
) -> bool {
    compatible(&marker.version, major)
        && (!auto_update
            || marker.manifest_sha1 == release.manifest.sha1
            || version_key(&marker.version) > version_key(&release.version.name))
}

/// Installs a runtime component into `runtimes_dir/<component>` and returns it.
///
/// A runtime that is already installed from the same manifest is returned without touching the
/// network beyond the index, so this is cheap to call before every launch.
async fn install<F>(
    client: &Client,
    index: &RuntimeIndex,
    component: &str,
    major: u32,
    runtimes_dir: &Path,
    on_progress: F,
) -> Result<JavaRuntime>
where
    F: Fn(Progress) + Sync,
{
    let platform = platform().ok_or(Error::UnsupportedPlatform)?;
    let release =
        find_release(index, platform, component, major).ok_or_else(|| Error::JavaUnavailable {
            component: component.to_owned(),
            platform: platform.to_owned(),
        })?;

    let runtime = JavaRuntime {
        component: component.to_owned(),
        version: release.version.name.clone(),
        home: runtimes_dir.join(component),
    };
    let marker = InstallMarker {
        version: release.version.name.clone(),
        manifest_sha1: release.manifest.sha1.clone(),
    };

    let guard = crate::fs::lock_directory(&runtime.home).await;
    let current = read_marker(&runtime.home).await;
    if let Some(installed) = &current
        && keep_installed(
            installed,
            release,
            major,
            AUTO_UPDATE.load(Ordering::Relaxed),
        )
        && runtime.check_binaries().await.is_ok()
    {
        return Ok(JavaRuntime {
            version: installed.version.clone(),
            ..runtime
        });
    }

    let manifest = fetch_manifest(client, &release.manifest).await?;
    if current.is_some() {
        let stage = staging::stage(runtimes_dir)?;
        let ready = stage.path().join("runtime");
        install_files(client, &manifest, &ready, Some(&runtime.home), on_progress).await?;
        staging::publish(stage, &runtime, &marker, guard).await?;
    } else {
        // A first install has no working runtime to replace. Keep verified files for retries.
        install_files(client, &manifest, &runtime.home, None, on_progress).await?;
        runtime.check_binaries().await?;
        write_marker(&runtime.home, &marker).await?;
    }

    Ok(runtime)
}

/// Mojang's runtime from the official hosts, then Temurin and Zulu, then Mojang's runtime from
/// BMCLAPI.
pub async fn install_any<F>(
    client: &Client,
    component: &str,
    major: u32,
    runtimes_dir: &Path,
    on_progress: F,
) -> Result<JavaRuntime>
where
    F: Fn(Progress) + Sync,
{
    if !crate::fs::is_plain_name(component) {
        return Err(Error::JavaUnavailable {
            component: component.to_owned(),
            platform: platform().unwrap_or("unknown").to_owned(),
        });
    }
    if !AUTO_UPDATE.load(Ordering::Relaxed) {
        if let Some(runtime) = installed_runtime(component, major, runtimes_dir).await {
            return Ok(runtime);
        }
        for vendor in VENDORS {
            if let Some(runtime) =
                installed_runtime(&vendor.component(major), major, runtimes_dir).await
            {
                return Ok(runtime);
            }
        }
    }
    let official = http::official_only(async {
        let index = fetch_index(client, runtimes_dir).await?;
        install(client, &index, component, major, runtimes_dir, &on_progress).await
    })
    .await;
    if official.is_ok() {
        return official;
    }
    // A failed update must not prevent a launch with a compatible installation.
    if let Some(runtime) = installed_runtime(component, major, runtimes_dir).await {
        return Ok(runtime);
    }
    for vendor in VENDORS {
        if let Some(runtime) =
            installed_runtime(&vendor.component(major), major, runtimes_dir).await
        {
            return Ok(runtime);
        }
    }
    for vendor in VENDORS {
        if let Ok(runtime) = install_vendor(client, vendor, major, runtimes_dir, &on_progress).await
        {
            return Ok(runtime);
        }
    }
    http::fallbacks_only(async {
        let index = fetch_index(client, runtimes_dir).await?;
        install(client, &index, component, major, runtimes_dir, on_progress).await
    })
    .await
}

/// Other vendors' Java, used when Mojang's runtimes cannot be downloaded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Vendor {
    Temurin,
    Zulu,
}

impl Vendor {
    fn component(self, major: u32) -> String {
        match self {
            Self::Temurin => format!("temurin-{major}"),
            Self::Zulu => format!("zulu-{major}"),
        }
    }

    async fn latest(self, client: &Client, major: u32, arch: &str) -> Result<Option<Archive>> {
        match self {
            Self::Temurin => latest_temurin(client, major, arch).await,
            Self::Zulu => latest_zulu(client, major, arch).await,
        }
    }
}

/// A JRE zip and where to get it.
struct Archive {
    version: String,
    sha256: String,
    size: RangeInclusive<u64>,
    urls: Vec<String>,
}

const MAX_ARCHIVE_SIZE: u64 = 512 * 1024 * 1024;

fn valid_package(name: &str, size: u64, sha256: &str) -> bool {
    (1..=MAX_ARCHIVE_SIZE).contains(&size)
        && sha256.len() == 64
        && sha256.bytes().all(|b| b.is_ascii_hexdigit())
        && crate::fs::is_plain_name(name)
        && name
            .strip_suffix(".zip")
            .is_some_and(|stem| !stem.is_empty())
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.+".contains(&b))
}

async fn latest_temurin(client: &Client, major: u32, arch: &str) -> Result<Option<Archive>> {
    let url = format!(
        "{ADOPTIUM_API}{major}/hotspot?architecture={arch}&image_type=jre&os=windows&vendor=eclipse"
    );
    let assets: Vec<AdoptiumAsset> = http::index_json(client, &url).await?;
    Ok(assets
        .into_iter()
        .find(|asset| {
            let package = &asset.binary.package;
            compatible(&asset.release_name, major)
                && valid_package(&package.name, package.size, &package.checksum)
                && package.link.starts_with(&format!(
                    "https://github.com/adoptium/temurin{major}-binaries/releases/download/"
                ))
                && package.link.rsplit('/').next() == Some(&package.name)
        })
        .map(|asset| {
            let package = asset.binary.package;
            let mirror = format!(
                "{ADOPTIUM_MIRROR}{major}/jre/{arch}/windows/{}",
                package.name
            );
            Archive {
                version: asset.release_name,
                sha256: package.checksum,
                size: package.size..=package.size,
                urls: http::with_copies(vec![package.link], [mirror]),
            }
        }))
}

// Azul's API rounds some Windows JRE sizes to the nearest hundred bytes.
// The package digest always covers the exact archive from the CDN.
fn zulu_size(bytes: u64) -> RangeInclusive<u64> {
    if bytes >= 100 && bytes.is_multiple_of(100) {
        bytes - 50..=bytes.saturating_add(50).min(MAX_ARCHIVE_SIZE)
    } else {
        bytes..=bytes
    }
}

async fn latest_zulu(client: &Client, major: u32, arch: &str) -> Result<Option<Archive>> {
    let url = format!(
        "{ZULU_API}?java_version={major}&os=windows&arch={arch}&archive_type=zip\
         &java_package_type=jre&javafx_bundled=false&crac_supported=false&latest=true\
         &release_status=ga&availability_types=CA&certifications=tck&page_size=1"
    );
    let packages: Vec<ZuluPackage> = http::index_json(client, &url).await?;
    let Some(package) = packages.into_iter().next() else {
        return Ok(None);
    };
    if package.package_uuid.len() != 36
        || !package
            .package_uuid
            .bytes()
            .all(|b| b == b'-' || b.is_ascii_hexdigit())
    {
        return Ok(None);
    }
    let details: ZuluDetails =
        http::index_json(client, &format!("{ZULU_API}{}", package.package_uuid)).await?;
    if !details
        .download_url
        .strip_prefix("https://cdn.azul.com/zulu/bin/")
        .is_some_and(|name| valid_package(name, details.size, &details.sha256_hash))
    {
        return Ok(None);
    }
    let version = details
        .java_version
        .iter()
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join(".");
    Ok(Some(Archive {
        version,
        sha256: details.sha256_hash,
        size: zulu_size(details.size),
        urls: vec![details.download_url],
    }))
}

/// Installs the latest JRE of `major` from `vendor` into `runtimes_dir/<vendor>-<major>`.
pub async fn install_vendor<F>(
    client: &Client,
    vendor: Vendor,
    major: u32,
    runtimes_dir: &Path,
    on_progress: F,
) -> Result<JavaRuntime>
where
    F: Fn(Progress) + Sync,
{
    let arch = vendor_arch(std::env::consts::OS, std::env::consts::ARCH)
        .ok_or(Error::UnsupportedPlatform)?;
    let component = vendor.component(major);
    let guard = crate::fs::lock_directory(&runtimes_dir.join(&component)).await;
    if let Some(runtime) = installed_runtime(&component, major, runtimes_dir).await {
        return Ok(runtime);
    }

    let archive = vendor
        .latest(client, major, arch)
        .await?
        .filter(|archive| compatible(&archive.version, major))
        .ok_or_else(|| Error::JavaUnavailable {
            component: component.clone(),
            platform: format!("windows-{arch}"),
        })?;
    let runtime = JavaRuntime {
        home: runtimes_dir.join(&component),
        component,
        version: archive.version.clone(),
    };

    fs::create_dir_all(runtimes_dir)
        .await
        .map_err(|err| Error::io(runtimes_dir, err))?;
    let stage = staging::stage(runtimes_dir)?;
    let path = stage.path().join("runtime.zip");
    fetch_archive(client, &archive, &path, &on_progress).await?;

    let stage = tokio::task::spawn_blocking(move || {
        extract_archive(&path, &stage.path().join("runtime"))?;
        std::fs::remove_file(&path).map_err(|err| Error::io(&path, err))?;
        Ok::<_, Error>(stage)
    })
    .await
    .map_err(|err| Error::io(&runtime.home, std::io::Error::other(err)))??;
    let marker = InstallMarker {
        version: archive.version,
        manifest_sha1: archive.sha256,
    };
    staging::publish(stage, &runtime, &marker, guard).await?;

    Ok(runtime)
}

async fn installed_runtime(
    component: &str,
    major: u32,
    runtimes_dir: &Path,
) -> Option<JavaRuntime> {
    let home = runtimes_dir.join(component);
    let marker = read_marker(&home).await?;
    if !compatible(&marker.version, major) {
        return None;
    }
    let runtime = JavaRuntime {
        component: component.to_owned(),
        version: marker.version,
        home,
    };
    runtime.check_binaries().await.ok()?;
    Some(runtime)
}

/// The vendors' name for the architecture. Only Windows builds are used, since the other
/// platforms ship as tarballs or app bundles.
fn vendor_arch(os: &str, arch: &str) -> Option<&'static str> {
    match (os, arch) {
        ("windows", "x86_64") => Some("x64"),
        ("windows", "aarch64") => Some("aarch64"),
        _ => None,
    }
}

async fn fetch_archive<F>(
    client: &Client,
    archive: &Archive,
    path: &Path,
    on_progress: F,
) -> Result<()>
where
    F: Fn(Progress),
{
    // A vendor can send a short prefix and then stall on every range request.
    download::Artifact::within(path, archive.size.clone(), &archive.sha256)
        .with_start_idle_limit(Duration::from_secs(8))
        .fetch::<Sha256>(client, &archive.urls, on_progress)
        .await
}

/// Unpacks the JRE zip into `home`, dropping the archive's top folder.
fn extract_archive(archive: &Path, home: &Path) -> Result<()> {
    let file = std::fs::File::open(archive).map_err(|err| Error::io(archive, err))?;
    let mut zip = zip::ZipArchive::new(file).map_err(|err| Error::io(archive, err.into()))?;

    for index in 0..zip.len() {
        let mut entry = zip
            .by_index(index)
            .map_err(|err| Error::io(archive, err.into()))?;
        let name = entry.enclosed_name().ok_or(Error::InvalidArchive)?;
        if !crate::fs::is_plain_relative(&name) {
            return Err(Error::InvalidArchive);
        }
        let relative: PathBuf = name.components().skip(1).collect();
        if relative.as_os_str().is_empty() {
            continue;
        }
        let target = home.join(relative);
        if entry.is_dir() {
            std::fs::create_dir_all(&target).map_err(|err| Error::io(&target, err))?;
            continue;
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|err| Error::io(parent, err))?;
        }
        let mut out = std::fs::File::create_new(&target).map_err(|err| Error::io(&target, err))?;
        std::io::copy(&mut entry, &mut out).map_err(|err| Error::io(&target, err))?;
    }
    Ok(())
}

async fn fetch_manifest(client: &Client, manifest: &FileRef) -> Result<RuntimeManifest> {
    let (manifest, _) = cache::checked_json(client, &manifest.url, &manifest.sha1).await?;
    Ok(manifest)
}

async fn install_files<F>(
    client: &Client,
    manifest: &RuntimeManifest,
    home: &Path,
    previous: Option<&Path>,
    on_progress: F,
) -> Result<()>
where
    F: Fn(Progress) + Sync,
{
    let mut downloads = Vec::new();
    let mut executables = Vec::new();
    let mut links = Vec::new();

    for (relative, entry) in &manifest.files {
        if !crate::fs::is_plain_relative(relative) {
            continue;
        }
        let path = home.join(relative);
        match entry {
            RuntimeEntry::Directory => {
                fs::create_dir_all(&path)
                    .await
                    .map_err(|err| Error::io(&path, err))?;
            }
            RuntimeEntry::File {
                executable,
                downloads: files,
            } => {
                if *executable {
                    executables.push(path.clone());
                }
                downloads.push(Download {
                    url: files.raw.url.clone(),
                    path,
                    sha1: files.raw.sha1.clone(),
                    size: files.raw.size,
                });
            }
            RuntimeEntry::Link { target } => links.push((path, target.clone())),
        }
    }

    if let Some(previous) = previous {
        let source = previous.to_owned();
        let ready = home.to_owned();
        downloads = tokio::task::spawn_blocking(move || {
            reuse_cached_files(&source, &ready, &downloads);
            downloads
        })
        .await
        .map_err(|err| Error::io(home, std::io::Error::other(err)))?;
    }
    download::install_files(
        client,
        downloads,
        DOWNLOAD_CONCURRENCY,
        download::Check::Hash,
        on_progress,
    )
    .await?;
    #[cfg(unix)]
    {
        set_executable(&executables)?;
        create_links(&links)?;
    }
    Ok(())
}

/// The usual checksum pass verifies every reused file. A cache miss or a failed copy
/// simply leaves the file for the downloader.
fn reuse_cached_files(previous: &Path, ready: &Path, downloads: &[Download]) {
    for entry in downloads {
        let Ok(relative) = entry.path.strip_prefix(ready) else {
            continue;
        };
        let old = previous.join(relative);
        if entry.sha1.is_empty()
            || crate::fs::check_unlinked(previous, relative).is_err()
            || !old
                .metadata()
                .is_ok_and(|file| file.is_file() && file.len() == entry.size)
        {
            continue;
        }
        if let Some(parent) = entry.path.parent()
            && std::fs::create_dir_all(parent).is_ok()
        {
            let _ = std::fs::copy(old, &entry.path);
        }
    }
}

/// Windows runtimes need neither: files are executable by extension and the manifest has no links.
#[cfg(unix)]
fn set_executable(paths: &[PathBuf]) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;

    for path in paths {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
            .map_err(|err| Error::io(path, err))?;
    }
    Ok(())
}

#[cfg(unix)]
fn create_links(links: &[(PathBuf, String)]) -> Result<()> {
    for (path, target) in links {
        if std::fs::symlink_metadata(path).is_ok() {
            std::fs::remove_file(path).map_err(|err| Error::io(path, err))?;
        }
        std::os::unix::fs::symlink(target, path).map_err(|err| Error::io(path, err))?;
    }
    Ok(())
}

async fn read_marker(home: &Path) -> Option<InstallMarker> {
    let bytes = fs::read(home.join(INSTALL_MARKER)).await.ok()?;
    serde_json::from_slice(&bytes).ok()
}

async fn write_marker(home: &Path, marker: &InstallMarker) -> Result<()> {
    let path = home.join(INSTALL_MARKER);
    crate::fs::write_atomic(&path, &serde_json::to_vec(marker)?).await
}

#[cfg(test)]
mod tests {
    use super::*;

    const INDEX: &str = r#"{
        "windows-x64": {
            "java-runtime-delta": [{
                "availability": { "group": 1, "progress": 100 },
                "manifest": { "sha1": "d1", "size": 100, "url": "https://example.com/delta.json" },
                "version": { "name": "21.0.7", "released": "2025-04-15T00:00:00+00:00" }
            }],
            "jre-legacy": []
        }
    }"#;

    const MANIFEST: &str = r#"{
        "files": {
            "bin": { "type": "directory" },
            "bin/javaw.exe": {
                "type": "file",
                "executable": true,
                "downloads": {
                    "lzma": { "sha1": "aa", "size": 10, "url": "https://example.com/javaw.lzma" },
                    "raw": { "sha1": "bb", "size": 20, "url": "https://example.com/javaw.exe" }
                }
            },
            "legal/java.base/LICENSE": { "type": "link", "target": "../java.base/LICENSE" }
        }
    }"#;

    #[test]
    fn maps_platforms() {
        assert_eq!(platform_key("windows", "x86_64"), Some("windows-x64"));
        assert_eq!(platform_key("macos", "aarch64"), Some("mac-os-arm64"));
        assert_eq!(platform_key("freebsd", "x86_64"), None);
    }

    #[test]
    fn finds_latest_release() {
        let index: RuntimeIndex = serde_json::from_str(INDEX).unwrap();

        let release = find_release(&index, "windows-x64", "java-runtime-delta", 21).unwrap();
        assert_eq!(release.version.name, "21.0.7");
        assert!(find_release(&index, "windows-x64", "jre-legacy", 21).is_none());
        assert!(find_release(&index, "linux", "java-runtime-delta", 21).is_none());
    }

    #[test]
    fn selects_the_newest_build_in_the_requested_branch() {
        let mut index: RuntimeIndex = serde_json::from_str(INDEX).unwrap();
        let platform = "windows-x64";
        let component = "java-runtime-delta";
        let components = index.get_mut(platform).unwrap();
        let template = components[component][0].clone();
        let release = |name: &str| {
            let mut item = template.clone();
            item.version.name = name.into();
            item
        };
        components.insert(
            component.into(),
            vec![
                release("25.0.1"),
                release("21.0.9"),
                release("21.0.10"),
                release("unknown"),
            ],
        );
        components.insert("java-runtime-beta".into(), vec![release("21.0.8")]);
        components.insert(
            "java-runtime-delta-snapshot".into(),
            vec![release("21.0.11")],
        );
        components.insert("minecraft-java-exe".into(), vec![release("21.0.12")]);
        assert_eq!(component_for(&index, platform, 21), Some(component));
        assert_eq!(
            find_release(&index, platform, component, 21)
                .unwrap()
                .version
                .name,
            "21.0.10"
        );
        assert!(find_release(&index, platform, component, 17).is_none());
    }

    #[test]
    fn pinned_java_must_still_match_the_game_and_updates_never_downgrade() {
        let index: RuntimeIndex = serde_json::from_str(INDEX).unwrap();
        let release = find_release(&index, "windows-x64", "java-runtime-delta", 21).unwrap();
        let marker = |version: &str| InstallMarker {
            version: version.into(),
            manifest_sha1: "old".into(),
        };
        assert!(keep_installed(&marker("21.0.6"), release, 21, false));
        assert!(!keep_installed(&marker("17.0.11"), release, 21, false));
        assert!(!keep_installed(&marker("21.0.6"), release, 21, true));
        assert!(keep_installed(&marker("21.0.10"), release, 21, true));
        assert!(version_key("jdk8u512-b09") > version_key("8u51-cacert462b08"));
        assert_eq!(version_key("1.8.0_512"), version_key("8u512"));
        assert!(compatible("jdk-21.0.7+6", 21));
        assert!(!compatible("180.0.1", 18));
        assert!(!compatible("invalid", 8));
    }

    #[tokio::test]
    async fn ignores_an_incompatible_or_missing_vendor_runtime() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("temurin-8");
        let runtime = JavaRuntime {
            component: "temurin-8".into(),
            version: "jdk8u512-b09".into(),
            home,
        };
        let bin = runtime.executable();
        let console = runtime.console_executable();
        fs::create_dir_all(bin.parent().unwrap()).await.unwrap();
        write_marker(
            &runtime.home,
            &InstallMarker {
                version: runtime.version,
                manifest_sha1: "hash".into(),
            },
        )
        .await
        .unwrap();
        assert!(
            installed_runtime("temurin-8", 8, dir.path())
                .await
                .is_none()
        );
        fs::write(&bin, []).await.unwrap();
        assert!(
            installed_runtime("temurin-8", 8, dir.path())
                .await
                .is_none()
        );
        fs::write(&bin, b"test").await.unwrap();
        if cfg!(windows) {
            assert!(
                installed_runtime("temurin-8", 8, dir.path())
                    .await
                    .is_none()
            );
            fs::write(console, b"test").await.unwrap();
        }
        assert!(
            installed_runtime("temurin-8", 8, dir.path())
                .await
                .is_some()
        );
        assert!(
            installed_runtime("temurin-8", 17, dir.path())
                .await
                .is_none()
        );
    }

    #[test]
    fn parses_runtime_manifest() {
        let manifest: RuntimeManifest = serde_json::from_str(MANIFEST).unwrap();

        assert!(matches!(manifest.files["bin"], RuntimeEntry::Directory));
        let RuntimeEntry::File {
            executable,
            downloads,
        } = &manifest.files["bin/javaw.exe"]
        else {
            panic!("expected a file entry");
        };
        assert!(executable);
        assert_eq!(downloads.raw.size, 20);
        assert!(matches!(
            &manifest.files["legal/java.base/LICENSE"],
            RuntimeEntry::Link { target } if target == "../java.base/LICENSE"
        ));
    }

    #[test]
    fn only_a_single_zip_name_and_a_published_digest_can_be_mirrored() {
        let hash = "ab".repeat(32);
        let zip = "OpenJDK21U-jre_x64_windows_hotspot_21.0.13.1_2.zip";
        assert!(valid_package(zip, 49_108_427, &hash));
        assert!(!valid_package(zip, 0, &hash));
        assert!(!valid_package(zip, u64::MAX, &hash));
        assert!(!valid_package(zip, 1, "abc"));
        assert!(!valid_package(zip, 1, &"zz".repeat(32)));
        for name in [
            "../jre.zip",
            "jre.zip?token=hidden",
            "jre#x.zip",
            "other%2Fjre.zip",
            "jre.exe",
        ] {
            assert!(!valid_package(name, 100, &hash));
        }
    }

    #[test]
    fn only_rounded_zulu_sizes_allow_a_small_difference() {
        for (reported, actual) in [
            (40_170_300, 40_170_253),
            (43_879_600, 43_879_601),
            (49_379_100, 49_379_113),
        ] {
            let size = zulu_size(reported);
            assert!(size.contains(&actual));
            assert!(!size.contains(&(reported - 51)));
            assert!(!size.contains(&(reported + 51)));
            assert_eq!(zulu_size(actual), actual..=actual);
        }
        assert_eq!(*zulu_size(536_870_900).end(), MAX_ARCHIVE_SIZE);
    }

    #[tokio::test]
    async fn a_vendor_copy_must_match_size_and_sha256() {
        let client = Client::builder().no_proxy().build().unwrap();
        let base = crate::test_http::serve(&[("/bad", b"xyz"), ("/good", b"abc")]).await;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("runtime.zip");
        let mut archive = Archive {
            version: "21".into(),
            sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".into(),
            size: 4..=4,
            urls: vec![format!("{base}/bad"), format!("{base}/good")],
        };
        assert!(
            fetch_archive(&client, &archive, &path, |_| {})
                .await
                .is_err()
        );
        assert!(!path.exists());
        archive.size = 2..=4;
        archive.urls.truncate(1);
        assert!(matches!(
            fetch_archive(&client, &archive, &path, |_| {}).await,
            Err(Error::ChecksumMismatch { .. })
        ));
        assert!(!path.exists());
        archive.urls.push(format!("{base}/good"));
        let progress = std::cell::RefCell::new(Vec::new());
        fetch_archive(&client, &archive, &path, |p| {
            progress.borrow_mut().push(p.bytes_done);
        })
        .await
        .unwrap();
        assert_eq!(fs::read(path).await.unwrap(), b"abc");
        let progress = progress.into_inner();
        assert_eq!(progress.last(), Some(&3));
        assert!(progress.windows(2).all(|p| p[0] < p[1]));
    }

    #[cfg(windows)]
    #[tokio::test]
    #[ignore = "Downloads and extracts Temurin from TUNA without executing Java"]
    async fn live_temurin_copy() {
        http::fallbacks_only(check_vendor(Vendor::Temurin)).await;
    }

    #[cfg(windows)]
    #[tokio::test]
    #[ignore = "Downloads and extracts Zulu from Azul without executing Java"]
    async fn live_zulu_download() {
        check_vendor(Vendor::Zulu).await;
    }

    #[cfg(windows)]
    async fn check_vendor(vendor: Vendor) {
        let client = http::client().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let runtime = install_vendor(&client, vendor, 21, dir.path(), |_| {})
            .await
            .unwrap();
        runtime.check_binaries().await.unwrap();
        assert!(runtime.home.join("bin/server/jvm.dll").is_file());
        assert!(compatible(&runtime.version, 21));
        eprintln!("{vendor:?} {} verified", runtime.version);
    }

    #[test]
    fn maps_vendor_architectures() {
        assert_eq!(vendor_arch("windows", "x86_64"), Some("x64"));
        assert_eq!(vendor_arch("windows", "aarch64"), Some("aarch64"));
        assert_eq!(vendor_arch("linux", "x86_64"), None);
    }

    #[test]
    fn a_bad_archive_never_removes_an_existing_runtime() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("temurin-21");
        let archive = dir.path().join("jre.zip");
        std::fs::create_dir(&home).unwrap();
        std::fs::write(home.join("keep"), b"previous").unwrap();
        std::fs::write(&archive, b"incomplete").unwrap();
        assert!(extract_archive(&archive, &home).is_err());
        assert_eq!(std::fs::read(home.join("keep")).unwrap(), b"previous");
    }

    #[test]
    fn extracts_without_top_folder() {
        use std::io::Write;

        let dir = tempfile::tempdir().unwrap();
        let archive = dir.path().join("jre.zip");
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&archive).unwrap());
        let options = zip::write::SimpleFileOptions::default();
        zip.add_directory("jdk8u504-b01-jre/bin/", options).unwrap();
        zip.start_file("jdk8u504-b01-jre/bin/javaw.exe", options)
            .unwrap();
        zip.write_all(b"java").unwrap();
        zip.finish().unwrap();

        let home = dir.path().join("temurin-8");
        extract_archive(&archive, &home).unwrap();
        assert_eq!(std::fs::read(home.join("bin/javaw.exe")).unwrap(), b"java");
    }

    #[tokio::test]
    async fn marker_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let marker = InstallMarker {
            version: "21.0.7".into(),
            manifest_sha1: "d1".into(),
        };

        assert!(read_marker(dir.path()).await.is_none());
        write_marker(dir.path(), &marker).await.unwrap();
        assert_eq!(read_marker(dir.path()).await, Some(marker));
    }
}
