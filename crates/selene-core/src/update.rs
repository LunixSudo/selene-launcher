//! Launcher updates from GitHub Releases.

use std::path::{Path, PathBuf};

use reqwest::Client;
use semver::Version;
use serde::Deserialize;
use sha2::Sha256;

use crate::{Result, download};

const LATEST_RELEASE_URL: &str =
    "https://api.github.com/repos/LunixSudo/selene-launcher/releases/latest";
const INSTALLER_PREFIX: &str = "SeleneLauncher-Windows-Setup-";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Update {
    pub version: String,
    pub notes: String,
    url: String,
    sha256: String,
    size: u64,
}

#[derive(Debug, Deserialize)]
struct Release {
    tag_name: String,
    body: Option<String>,
    assets: Vec<Asset>,
}

#[derive(Debug, Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    size: u64,
    /// `sha256:<hex>`, which GitHub computes on upload.
    digest: Option<String>,
}

/// The newest release if it is newer than `current` and ships a verifiable installer.
/// Only Windows updates itself; on Linux the package manager or a new download does.
pub async fn check(client: &Client, current: &str) -> Result<Option<Update>> {
    if !cfg!(windows) {
        return Ok(None);
    }
    Ok(latest_release(client, LATEST_RELEASE_URL)
        .await?
        .and_then(|release| select_update(release, current)))
}

async fn latest_release(client: &Client, url: &str) -> Result<Option<Release>> {
    let request = client
        .get(url)
        .header("Accept", "application/vnd.github+json");
    match crate::http::catalog_json(client, request).await {
        // GitHub answers this way while the repository has no release yet.
        Err(crate::Error::Http(error))
            if error.status() == Some(reqwest::StatusCode::NOT_FOUND) =>
        {
            Ok(None)
        }
        result => result.map(Some),
    }
}

fn select_update(release: Release, current: &str) -> Option<Update> {
    let version = release.tag_name.strip_prefix('v')?;
    if !is_newer(version, current) {
        return None;
    }
    let filename = format!("{INSTALLER_PREFIX}{version}.exe");
    let url = format!(
        "https://github.com/LunixSudo/selene-launcher/releases/download/{}/{filename}",
        release.tag_name
    );
    let (size, sha256) = release.assets.into_iter().find_map(|asset| {
        if asset.name != filename || asset.browser_download_url != url || asset.size == 0 {
            return None;
        }
        let digest = asset.digest?;
        let hash = digest.strip_prefix("sha256:")?;
        (hash.len() == 64 && hash.bytes().all(|byte| byte.is_ascii_hexdigit()))
            .then(|| (asset.size, hash.to_owned()))
    })?;
    Some(Update {
        version: version.to_owned(),
        notes: release.body.unwrap_or_default(),
        url,
        sha256,
        size,
    })
}

/// Downloads the installer into `dir` and checks it against the digest GitHub published.
pub async fn download(client: &Client, update: &Update, dir: &Path) -> Result<PathBuf> {
    let path = dir.join(format!("{INSTALLER_PREFIX}{}.exe", update.version));
    download::verified::<Sha256>(
        client,
        &update.url,
        &update.sha256,
        update.size,
        &path,
        |_| {},
    )
    .await?;
    Ok(path)
}

fn is_newer(candidate: &str, current: &str) -> bool {
    let (Ok(new), Ok(old)) = (Version::parse(candidate), Version::parse(current)) else {
        return false;
    };
    new.pre.is_empty() && new.cmp_precedence(&old).is_gt()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_broken_encoding_on_the_release_index_is_retried_but_a_404_is_normal() {
        let client = Client::builder().no_proxy().build().unwrap();
        let url = crate::test_http::retry_identity(
            "HTTP/1.1 200 OK\r\nContent-Encoding: gzip\r\nContent-Length: 3\r\n\r\nbad",
            br#"{"tag_name":"v1.0.0","assets":[]}"#,
        )
        .await;
        assert_eq!(
            latest_release(&client, &url)
                .await
                .unwrap()
                .unwrap()
                .tag_name,
            "v1.0.0"
        );
        let missing = crate::test_http::serve(&[]).await;
        assert!(latest_release(&client, &missing).await.unwrap().is_none());
    }

    #[tokio::test]
    async fn a_broken_download_keeps_the_previous_installer() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(format!("{INSTALLER_PREFIX}1.0.0.exe"));
        std::fs::write(&path, b"previous").unwrap();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let update = Update {
            version: "1.0.0".into(),
            notes: String::new(),
            url: format!("http://{}/installer", listener.local_addr().unwrap()),
            sha256: "0".repeat(64),
            size: 9,
        };
        tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let _ = socket.read(&mut [0; 1024]).await;
            socket
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\nabc")
                .await
                .unwrap();
        });
        let client = Client::builder().no_proxy().build().unwrap();
        assert!(download(&client, &update, dir.path()).await.is_err());
        assert_eq!(std::fs::read(path).unwrap(), b"previous");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[tokio::test]
    async fn an_uncompressed_retry_cannot_replace_the_installer_with_a_wrong_digest() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(format!("{INSTALLER_PREFIX}1.0.0.exe"));
        std::fs::write(&path, b"previous").unwrap();
        let mut update = select_update(release_with_installer(), "0.9.0").unwrap();
        update.url = crate::test_http::retry_identity(
            "HTTP/1.1 200 OK\r\nContent-Encoding: br\r\nContent-Length: 3\r\n\r\nbad",
            b"abc",
        )
        .await;
        update.size = 3;
        let client = Client::builder().no_proxy().build().unwrap();
        assert!(matches!(
            download(&client, &update, dir.path()).await,
            Err(crate::Error::ChecksumMismatch { .. })
        ));
        assert_eq!(std::fs::read(path).unwrap(), b"previous");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    fn release_with_installer() -> Release {
        let name = format!("{INSTALLER_PREFIX}1.0.0.exe");
        Release {
            tag_name: "v1.0.0".into(),
            body: None,
            assets: vec![Asset {
                browser_download_url: format!(
                    "https://github.com/LunixSudo/selene-launcher/releases/download/v1.0.0/{name}"
                ),
                name,
                size: 42,
                digest: Some(format!("sha256:{}", "ab".repeat(32))),
            }],
        }
    }

    #[test]
    fn only_offers_the_matching_installer_with_a_complete_digest() {
        let valid = select_update(release_with_installer(), "0.9.9").unwrap();
        assert_eq!(valid.version, "1.0.0");
        assert_eq!(valid.size, 42);
        assert!(select_update(release_with_installer(), "1.0.0").is_none());
        let mut wrong = release_with_installer();
        wrong.assets[0].digest = Some("sha256:abcd".into());
        assert!(select_update(wrong, "0.9.9").is_none());
        let mut other = release_with_installer();
        other.assets[0].browser_download_url = "https://example.com/other.exe".into();
        assert!(select_update(other, "0.9.9").is_none());
        let mut older = release_with_installer();
        older.tag_name = "v1.0.1".into();
        assert!(select_update(older, "0.9.9").is_none());
    }

    #[test]
    fn compares_versions() {
        assert!(is_newer("0.2.0", "0.1.9"));
        assert!(is_newer("1.0.0", "0.10.0"));
        assert!(!is_newer("0.1.0", "0.1.0"));
        assert!(!is_newer("0.1", "0.0.1"));
        assert!(!is_newer("1.2.3.4", "1.2.2"));
        assert!(!is_newer("2.0.0-beta.1", "1.0.0"));
        assert!(is_newer("1.0.0", "1.0.0-beta.1"));
        assert!(!is_newer("1.0.0+build2", "1.0.0+build1"));
    }
}
