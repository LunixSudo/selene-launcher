//! `OptiFine` versions and downloads selected by the player on the official site.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::Serialize;
use url::Url;

use super::Content;
use crate::download::{self, Download};
use crate::loader::Loader;
use crate::mods::DISABLED_SUFFIX;
use crate::{Error, Result, fs};

const SITE: &str = "optifine.net";
const DOWNLOADS: &str = "https://optifine.net/downloads";
const MIRROR: &str = "https://optifine.net/adloadx";
/// The list changes a few times a year; this spares a second download when the window opens
/// right after the button checked the list.
const PAGE_KEPT: Duration = Duration::from_mins(10);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum OptifineState {
    /// A Forge instance whose game version has a build.
    Available,
    /// Some `OptiFine` jar is in the mods folder already, switched on or off.
    Installed,
    Unavailable,
}

pub struct OptifinePage {
    pub version: String,
    pub url: Url,
}

pub struct OptifineDownload {
    url: Url,
    name: PathBuf,
}

impl OptifineDownload {
    pub fn from_site(url: Url, suggested: &Path) -> Option<Self> {
        if !allows_navigation(&url) {
            return None;
        }
        let name = jar_name(&url, suggested)?;
        Some(Self { url, name })
    }
}

impl Content<'_> {
    pub async fn optifine_state(&self, instance_id: &str) -> Result<OptifineState> {
        let instance = self.instances.require(instance_id).await?;
        if instance.loader.as_ref().map(|loader| loader.loader) != Some(Loader::Forge) {
            return Ok(OptifineState::Unavailable);
        }
        let game = self.instances.checked_game_dir(instance_id)?;
        fs::check_unlinked(&game, Path::new("mods"))?;
        if has_optifine(&game.join("mods")).await? {
            return Ok(OptifineState::Installed);
        }
        Ok(if self.optifine_build(&instance.version).await?.is_some() {
            OptifineState::Available
        } else {
            OptifineState::Unavailable
        })
    }

    async fn optifine_build(&self, version: &str) -> Result<Option<String>> {
        let mut kept = self.cache.optifine_page.lock().await;
        if let Some(page) = kept.as_ref()
            && page.fetched.elapsed() < PAGE_KEPT
            && let Ok(build) = page.lookup(version)
        {
            return Ok(build);
        }
        let page = crate::http::checked_get_with_retry(
            self.client,
            vec![DOWNLOADS.to_owned()],
            Some(Duration::from_secs(15)),
            |response| async {
                if !allows_navigation(response.url()) {
                    return Err(Error::NotTheFile {
                        url: DOWNLOADS.to_owned(),
                        reason: "unexpected OptiFine site",
                    });
                }
                Builds::read(response).await
            },
        )
        .await?;
        let build = page.lookup(version)?;
        *kept = Some(page);
        Ok(build)
    }

    async fn forge_version(&self, instance_id: &str) -> Result<String> {
        let instance = self.instances.require(instance_id).await?;
        if instance.loader.as_ref().map(|loader| loader.loader) != Some(Loader::Forge) {
            return Err(Error::NoCompatibleVersion);
        }
        Ok(instance.version)
    }

    pub async fn optifine_page(&self, instance_id: &str) -> Result<OptifinePage> {
        let version = self.forge_version(instance_id).await?;
        let url = match self.optifine_build(&version).await? {
            Some(file) => Url::parse_with_params(MIRROR, [("f", file)])?,
            None => Url::parse(DOWNLOADS)?,
        };
        Ok(OptifinePage { version, url })
    }

    pub async fn install_optifine(
        &self,
        instance_id: &str,
        version: &str,
        file: OptifineDownload,
    ) -> Result<()> {
        if self.forge_version(instance_id).await? != version {
            return Err(Error::NoCompatibleVersion);
        }
        let game = self.instances.checked_game_dir(instance_id)?;
        let relative = Path::new("mods").join(&file.name);
        fs::check_unlinked(&game, &relative)?;
        let mods = game.join("mods");
        tokio::fs::create_dir_all(&mods)
            .await
            .map_err(|err| Error::io(&mods, err))?;

        // There is no published checksum. A fresh staging directory keeps an old
        // partial download from passing the downloader's existing-file check.
        let staging = tempfile::tempdir_in(&mods).map_err(|err| Error::io(&mods, err))?;
        let path = staging.path().join(&file.name);
        download::download_all(
            self.client,
            vec![Download {
                url: file.url.into(),
                path: path.clone(),
                sha1: String::new(),
                size: 0,
            }],
            1,
            |_| {},
        )
        .await?;

        if self.forge_version(instance_id).await? != version {
            return Err(Error::NoCompatibleVersion);
        }
        fs::check_unlinked(&game, &relative)?;
        let target = game.join(relative);
        tokio::task::spawn_blocking(move || finish_jar(&path, &target))
            .await
            .map_err(|err| Error::io(&mods, std::io::Error::other(err)))?
    }
}

async fn has_optifine(mods: &Path) -> Result<bool> {
    let mut entries = match tokio::fs::read_dir(mods).await {
        Ok(entries) => entries,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(err) => return Err(Error::io(mods, err)),
    };
    while let Some(entry) = entries
        .next_entry()
        .await
        .map_err(|err| Error::io(mods, err))?
    {
        let name = entry.file_name();
        if is_optifine_jar(name.to_string_lossy().trim_end_matches(DISABLED_SUFFIX))
            && entry
                .file_type()
                .await
                .map_err(|err| Error::io(entry.path(), err))?
                .is_file()
        {
            return Ok(true);
        }
    }
    Ok(false)
}

fn finish_jar(path: &Path, target: &Path) -> Result<()> {
    let file = std::fs::File::open(path).map_err(|err| Error::io(path, err))?;
    let valid = zip::ZipArchive::new(file).is_ok_and(|archive| {
        archive
            .file_names()
            .any(|name| name.is_ok_and(|name| name == "META-INF/MANIFEST.MF"))
            && archive
                .file_names()
                .any(|name| name.is_ok_and(|name| name.ends_with(".class")))
    });
    if !valid {
        return Err(Error::NotTheFile {
            url: DOWNLOADS.to_owned(),
            reason: "an invalid jar",
        });
    }
    tempfile::TempPath::try_from_path(path)
        .map_err(|err| Error::io(path, err))?
        .persist_noclobber(target)
        .map_err(|err| Error::io(target, err.error))
}

pub fn allows_navigation(url: &Url) -> bool {
    url.scheme() == "https" && url.host_str().is_some_and(is_site)
}

fn is_site(host: &str) -> bool {
    host == SITE
        || host
            .strip_suffix(SITE)
            .is_some_and(|sub| sub.ends_with('.'))
}

// A slow listing may stop after the desired Minecraft section. Only names
// from finished sections can be used to open the official site. The actual
// download still requires a user action there and a separate archive check.
pub(super) struct Builds {
    fetched: Instant,
    files: std::collections::HashMap<String, String>,
    complete: bool,
}

impl Builds {
    async fn read(mut response: reqwest::Response) -> Result<Self> {
        const LIMIT: usize = 2 * 1024 * 1024;
        const IDLE: Duration = Duration::from_secs(2);
        let invalid = || Error::NotTheFile {
            url: DOWNLOADS.to_owned(),
            reason: "invalid OptiFine version list",
        };
        response.error_for_status_ref()?;
        if response.status() != reqwest::StatusCode::OK
            || response
                .content_length()
                .is_some_and(|size| size > LIMIT as u64)
        {
            return Err(invalid());
        }
        let mut bytes = Vec::new();
        let finished = loop {
            match tokio::time::timeout(IDLE, response.chunk()).await {
                Ok(Ok(Some(chunk))) => {
                    if chunk.len() > LIMIT - bytes.len() {
                        return Err(invalid());
                    }
                    bytes.extend_from_slice(&chunk);
                }
                Ok(Ok(None)) => break true,
                Ok(Err(err)) if !err.is_timeout() => return Err(err.into()),
                Ok(Err(_)) | Err(_) => break false,
            }
        };
        Self::parse(&String::from_utf8_lossy(&bytes), finished)
    }

    fn parse(html: &str, finished: bool) -> Result<Self> {
        let complete = finished && html.contains("</html>");
        let mut files = std::collections::HashMap::new();
        let mut sections = html.split("<h2>Minecraft ").skip(1).peekable();
        while let Some(section) = sections.next() {
            if !complete && sections.peek().is_none() {
                break;
            }
            if let Some((game, links)) = section.split_once("</h2>")
                && let Some(file) = preferred_jar(links)
            {
                files
                    .entry(game.to_owned())
                    .or_insert_with(|| file.to_owned());
            }
        }
        if files.is_empty() {
            return Err(Error::SourceStalled);
        }
        Ok(Self {
            fetched: Instant::now(),
            files,
            complete,
        })
    }

    fn lookup(&self, game: &str) -> Result<Option<String>> {
        let file = self.files.get(game);
        if file.is_none() && !self.complete {
            return Err(Error::SourceStalled);
        }
        Ok(file.cloned())
    }
}

/// Prefer a stable release to a preview from the same Minecraft section.
fn preferred_jar(section: &str) -> Option<&str> {
    let mut preview = None;
    for link in section.split("optifine.net/adloadx?f=").skip(1) {
        let Some((name, _)) = link.split_once(['&', '"', '\'']) else {
            continue;
        };
        if !is_optifine_jar(name) {
            continue;
        }
        if !name.starts_with("preview_") {
            return Some(name);
        }
        preview.get_or_insert(name);
    }
    preview
}

fn jar_name(url: &Url, suggested: &Path) -> Option<PathBuf> {
    let name = suggested
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| is_optifine_jar(name))
        .or_else(|| {
            url.query_pairs()
                .find(|(key, _)| key == "f")
                .map(|(_, value)| value.into_owned())
        })?;
    let name = Path::new(&name).file_name()?.to_string_lossy().into_owned();
    is_optifine_jar(&name).then(|| name.into())
}

fn is_optifine_jar(name: &str) -> bool {
    fs::portable_name(name)
        && name.to_ascii_lowercase().contains("optifine")
        && Path::new(name)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("jar"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::tests::Profile;
    use crate::loader::LoaderVersion;

    fn forge() -> LoaderVersion {
        LoaderVersion {
            loader: Loader::Forge,
            version: "54.0.0".into(),
        }
    }

    #[tokio::test]
    async fn only_forge_uses_the_site_and_the_window_reuses_the_version_list() {
        let profile = Profile::new();
        let content = profile.content();
        let vanilla = profile
            .instances
            .create("Vanilla", "1.21.4", None)
            .await
            .unwrap();
        assert_eq!(
            content.optifine_state(&vanilla.id).await.unwrap(),
            OptifineState::Unavailable
        );
        assert!(matches!(
            content.optifine_page(&vanilla.id).await,
            Err(Error::NoCompatibleVersion)
        ));
        let instance = profile
            .instances
            .create("Forge", "1.21.4", Some(forge()))
            .await
            .unwrap();
        let html = r#"<h2>Minecraft 1.21.4</h2><a href="https://optifine.net/adloadx?f=preview_OptiFine_1.21.4.jar"></html>"#;
        *content.cache.optifine_page.lock().await = Some(Builds::parse(html, true).unwrap());
        assert_eq!(
            content.optifine_state(&instance.id).await.unwrap(),
            OptifineState::Available
        );
        let page = content.optifine_page(&instance.id).await.unwrap();
        assert_eq!(page.version, "1.21.4");
        assert_eq!(
            page.url.as_str(),
            "https://optifine.net/adloadx?f=preview_OptiFine_1.21.4.jar"
        );
    }

    #[tokio::test]
    async fn disabled_jars_are_installed_but_directories_are_not() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("OptiFine.jar")).unwrap();
        assert!(!has_optifine(dir.path()).await.unwrap());
        std::fs::write(dir.path().join("OptiFine.jar.disabled"), b"jar").unwrap();
        assert!(has_optifine(dir.path()).await.unwrap());
    }

    #[tokio::test]
    async fn changing_the_game_version_cancels_the_download_before_contacting_the_site() {
        let profile = Profile::new();
        let instance = profile
            .instances
            .create("Forge", "1.21.4", Some(forge()))
            .await
            .unwrap();
        let download =
            OptifineDownload::from_site(Url::parse(DOWNLOADS).unwrap(), Path::new("OptiFine.jar"))
                .unwrap();
        let result = profile
            .content()
            .install_optifine(&instance.id, "1.8.9", download)
            .await;
        assert!(matches!(result, Err(Error::NoCompatibleVersion)));
        assert!(
            !profile
                .instances
                .game_dir(&instance.id)
                .join("mods/OptiFine.jar")
                .exists()
        );
    }

    #[test]
    fn only_https_downloads_from_the_site_are_accepted() {
        for address in ["http://optifine.net/file", "https://example.org/file"] {
            let url = Url::parse(address).unwrap();
            assert!(OptifineDownload::from_site(url, Path::new("OptiFine.jar")).is_none());
        }
    }

    #[test]
    fn checks_the_archive_before_publishing_and_never_replaces_a_local_file() {
        let dir = tempfile::tempdir().unwrap();
        let partial = dir.path().join("download");
        let target = dir.path().join("OptiFine.jar");
        std::fs::write(&partial, b"PK broken").unwrap();
        assert!(matches!(
            finish_jar(&partial, &target),
            Err(Error::NotTheFile { .. })
        ));
        assert!(!target.exists());
        let archive = |class: bool| {
            let mut writer = zip::ZipWriter::new(std::fs::File::create(&partial).unwrap());
            let options = zip::write::SimpleFileOptions::default();
            writer.start_file("META-INF/MANIFEST.MF", options).unwrap();
            if class {
                writer.start_file("example/Entry.class", options).unwrap();
            }
            writer.finish().unwrap();
        };
        archive(false);
        assert!(matches!(
            finish_jar(&partial, &target),
            Err(Error::NotTheFile { .. })
        ));
        archive(true);
        finish_jar(&partial, &target).unwrap();
        assert!(target.is_file());
        std::fs::write(&target, b"local file").unwrap();
        archive(true);
        assert!(finish_jar(&partial, &target).is_err());
        assert_eq!(std::fs::read(&target).unwrap(), b"local file");
    }

    #[test]
    fn keeps_to_the_site() {
        assert!(is_site("optifine.net"));
        assert!(is_site("www.optifine.net"));
        assert!(!is_site("notoptifine.net"));
        assert!(!is_site("optifine.net.example.com"));
        assert!(!is_site("adfoc.us"));
    }

    #[test]
    fn finds_the_newest_release() {
        let page = r#"<h2>Minecraft 1.8.9</h2>
<a href="http://adfoc.us/serve/sitelinks/?id=1&url=http://optifine.net/adloadx?f=preview_OptiFine_1.8.9_HD_U_M6_pre2.jar&x=e">x</a>
<a href="http://optifine.net/adloadx?f=preview_OptiFine_1.8.9_HD_U_M6_pre2.jar">(Mirror)</a>
<a href="http://optifine.net/adloadx?f=OptiFine_1.8.9_HD_U_M5.jar">(Mirror)</a>
<h2>Minecraft 1.8</h2><a href="http://optifine.net/adloadx?f=OptiFine_1.8.0_HD_U_I7.jar"></html>"#;
        let page = Builds::parse(page, true).unwrap();
        assert_eq!(
            page.lookup("1.8.9").unwrap().as_deref(),
            Some("OptiFine_1.8.9_HD_U_M5.jar")
        );
        assert_eq!(
            page.lookup("1.8").unwrap().as_deref(),
            Some("OptiFine_1.8.0_HD_U_I7.jar")
        );
        assert_eq!(page.lookup("1.12.2").unwrap(), None);
    }

    #[tokio::test(start_paused = true)]
    async fn uses_complete_sections_before_a_stall_without_caching_a_negative_result() {
        use futures_util::{StreamExt, stream};

        let head = r#"<h2>Minecraft 1.21.4</h2><a href="https://optifine.net/adloadx?f=OptiFine_1.21.4.jar">
<h2>Minecraft 1.20.1</h2><a href="https://optifine.net/adloadx?f=preview_OptiFine_1.20.1.jar">"#;
        let body = stream::iter([Ok::<_, std::io::Error>(head)]).chain(stream::pending());
        let response = http::Response::builder()
            .body(reqwest::Body::wrap_stream(body))
            .unwrap()
            .into();
        let start = tokio::time::Instant::now();
        let page = Builds::read(response).await.unwrap();
        assert_eq!(start.elapsed(), Duration::from_secs(2));
        assert_eq!(
            page.lookup("1.21.4").unwrap().as_deref(),
            Some("OptiFine_1.21.4.jar")
        );
        for game in ["1.20.1", "1.8.9"] {
            assert!(matches!(page.lookup(game), Err(Error::SourceStalled)));
        }
    }

    #[tokio::test]
    async fn rejects_invalid_or_incomplete_listings() {
        for (status, body) in [
            (206, "partial".to_owned()),
            (200, "<html>gateway error</html>".to_owned()),
            (200, r#"<h2>Minecraft 1.21</h2><a href="https://optifine.net/adloadx?f=OptiFine_1.21.jar"#.to_owned()),
            (200, " ".repeat(2 * 1024 * 1024 + 1)),
        ] {
            let response = http::Response::builder()
                .status(status)
                .body(body).unwrap().into();
            assert!(Builds::read(response).await.is_err());
        }
    }

    #[test]
    fn takes_only_optifine_jars() {
        let url: Url = "https://optifine.net/downloadx?f=OptiFine_1.8.9_HD_U_M5.jar&x=abc"
            .parse()
            .unwrap();
        assert_eq!(
            jar_name(&url, Path::new("/tmp/downloadx")),
            Some("OptiFine_1.8.9_HD_U_M5.jar".into())
        );
        assert_eq!(
            jar_name(&url, Path::new("/tmp/preview_OptiFine_1.21.jar")),
            Some("preview_OptiFine_1.21.jar".into())
        );
        let other: Url = "https://optifine.net/downloadx?f=../setup.exe"
            .parse()
            .unwrap();
        assert_eq!(jar_name(&other, Path::new("/tmp/setup.exe")), None);
        let sneaky: Url = "https://optifine.net/downloadx?f=../../OptiFine.jar"
            .parse()
            .unwrap();
        assert_eq!(
            jar_name(&sneaky, Path::new("/tmp/x")),
            Some("OptiFine.jar".into())
        );
    }
}
