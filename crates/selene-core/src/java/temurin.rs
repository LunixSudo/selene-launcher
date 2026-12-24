use reqwest::Client;
use serde::Deserialize;

use super::{Archive, compatible, valid_package};
use crate::{Result, http};

const API: &str = "https://api.adoptium.net/v3/assets/latest/";
const MIRROR: &str = "https://mirrors.tuna.tsinghua.edu.cn/Adoptium/";

#[derive(Deserialize)]
struct Asset {
    binary: Binary,
    release_name: String,
}

#[derive(Deserialize)]
struct Binary {
    package: Package,
}

#[derive(Deserialize)]
struct Package {
    checksum: String,
    link: String,
    name: String,
    size: u64,
}

impl Package {
    fn archive(self, version: String, major: u32, arch: &str) -> Option<Archive> {
        let prefix =
            format!("https://github.com/adoptium/temurin{major}-binaries/releases/download/");
        if !compatible(&version, major)
            || !valid_package(&self.name, self.size, &self.checksum)
            || !self.link.starts_with(&prefix)
            || self.link.rsplit('/').next() != Some(&self.name)
        {
            return None;
        }
        let mirror = format!("{MIRROR}{major}/jre/{arch}/windows/{}", self.name);
        Some(Archive {
            version,
            sha256: self.checksum,
            size: self.size..=self.size,
            urls: http::with_copies(vec![self.link], [mirror]),
        })
    }
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<ReleaseFile>,
}

#[derive(Deserialize)]
struct ReleaseFile {
    name: String,
    browser_download_url: String,
    state: String,
    size: u64,
    digest: Option<String>,
}

impl Release {
    fn archive(self, major: u32, arch: &str) -> Option<Archive> {
        if self.draft || self.prerelease || !compatible(&self.tag_name, major) {
            return None;
        }
        // The publisher uses jdk8u512-b09 and jdk-21.0.7+6 for 8u512b09 and 21.0.7_6.
        let tag = &self.tag_name;
        let version = if major == 8 {
            tag.strip_prefix("jdk")?.replace("-b", "b")
        } else {
            tag.strip_prefix("jdk-")?.replace('+', "_")
        };
        let name = format!("OpenJDK{major}U-jre_{arch}_windows_hotspot_{version}.zip");
        let file = self.assets.into_iter().find(|f| f.name == name)?;
        let encoded = tag.replace('+', "%2B");
        let link = format!(
            "https://github.com/adoptium/temurin{major}-binaries/releases/download/{encoded}/{name}"
        );
        if file.state != "uploaded" || file.browser_download_url != link {
            return None;
        }
        Package {
            checksum: file.digest?.strip_prefix("sha256:")?.to_owned(),
            link,
            name,
            size: file.size,
        }
        .archive(self.tag_name, major, arch)
    }
}

pub(super) async fn latest(client: &Client, major: u32, arch: &str) -> Result<Option<Archive>> {
    let api = format!(
        "{API}{major}/hotspot?architecture={arch}&image_type=jre&os=windows&vendor=eclipse"
    );
    let release =
        format!("https://api.github.com/repos/adoptium/temurin{major}-binaries/releases/latest");
    lookup(client, major, arch, &api, &release).await
}

async fn lookup(
    client: &Client,
    major: u32,
    arch: &str,
    api: &str,
    release: &str,
) -> Result<Option<Archive>> {
    // Keep an explicit empty list authoritative. A mirror never supplies the expected hash.
    match http::index_json::<Vec<Asset>>(client, api).await {
        Ok(assets) => Ok(assets.into_iter().find_map(|asset| {
            asset
                .binary
                .package
                .archive(asset.release_name, major, arch)
        })),
        Err(err) if !http::can_try_alternate_metadata(&err) => Err(err),
        Err(_) => {
            let metadata: Release = http::index_json(client, release).await?;
            Ok(metadata.archive(major, arch))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Error;
    use serde_json::{Value, json};

    fn release(tag: &str, name: &str, major: u32) -> Value {
        let path = format!("adoptium/temurin{major}-binaries/releases/download");
        let encoded = tag.replace('+', "%2B");
        json!({
            "tag_name": tag, "prerelease": false, "draft": false,
            "assets": [{
                "name": name, "size": 1_234, "state": "uploaded",
                "digest": format!("sha256:{}", "a".repeat(64)),
                "browser_download_url": format!("https://github.com/{path}/{encoded}/{name}")
            }]
        })
    }

    const ZIP: &str = "OpenJDK21U-jre_x64_windows_hotspot_21.0.13.1_2.zip";

    #[tokio::test]
    async fn publisher_release_recovers_an_unavailable_index() {
        let body = release("jdk-21.0.13.1+2", ZIP, 21).to_string();
        let base = crate::test_http::serve(&[
            ("/release", body.as_bytes()),
            ("/empty", b"[]"),
            ("/page", b"<html>not an index</html>"),
        ])
        .await;
        let client = Client::builder().no_proxy().build().unwrap();
        let url = format!("{base}/release");
        for api in ["missing", "page"] {
            let archive =
                http::fallbacks_only(lookup(&client, 21, "x64", &format!("{base}/{api}"), &url))
                    .await
                    .unwrap()
                    .unwrap();
            assert_eq!(archive.version, "jdk-21.0.13.1+2");
            assert_eq!(archive.size, 1_234..=1_234);
            assert_eq!(archive.sha256, "a".repeat(64));
            assert_eq!(archive.urls, [format!("{MIRROR}21/jre/x64/windows/{ZIP}")]);
        }
        assert!(
            lookup(&client, 21, "x64", &format!("{base}/empty"), &url)
                .await
                .unwrap()
                .is_none()
        );
    }

    #[tokio::test]
    async fn uses_the_original_index_when_available() {
        let item = release("jdk-21.0.13.1+2", ZIP, 21);
        let assets = json!([{
            "binary": {"package": {
                "name": ZIP, "link": item["assets"][0]["browser_download_url"],
                "size": 1_234, "checksum": "b".repeat(64)
            }},
            "release_name": item["tag_name"]
        }])
        .to_string();
        let base = crate::test_http::serve(&[("/index", assets.as_bytes())]).await;
        let client = Client::builder().no_proxy().build().unwrap();
        let archive = lookup(&client, 21, "x64", &format!("{base}/index"), "unused")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(archive.sha256, "b".repeat(64));
        assert_eq!(archive.urls.len(), 2);
    }

    #[tokio::test]
    async fn recovers_from_forbidden_but_respects_requested_waits() {
        let body = release("jdk-21.0.13.1+2", ZIP, 21).to_string();
        let base = crate::test_http::serve_responses(&[
            ("/release", "200 OK", body.as_bytes()),
            ("/blocked", "403 Forbidden", b""),
            ("/limited", "429 Too Many Requests", b""),
            ("/private", "401 Unauthorized", b""),
            ("/busy", "429 Too Many Requests\r\nRetry-After: 120", b""),
        ])
        .await;
        let client = Client::builder().no_proxy().build().unwrap();
        let url = format!("{base}/release");
        let archive = lookup(&client, 21, "x64", &format!("{base}/blocked"), &url)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(archive.sha256, "a".repeat(64));
        for path in ["limited", "private"] {
            let result = lookup(&client, 21, "x64", &format!("{base}/{path}"), &url).await;
            assert!(matches!(result, Err(Error::Http(_))));
        }
        let result = lookup(&client, 21, "x64", &format!("{base}/busy"), &url).await;
        assert!(matches!(result, Err(Error::RetryAfter(d)) if d.as_secs() == 120));
    }

    #[test]
    fn matches_the_requested_windows_jre_including_java_8() {
        let name = "OpenJDK8U-jre_x64_windows_hotspot_8u512b09.zip";
        let eight: Release = serde_json::from_value(release("jdk8u512-b09", name, 8)).unwrap();
        assert_eq!(eight.archive(8, "x64").unwrap().version, "jdk8u512-b09");
        let index =
            || serde_json::from_value::<Release>(release("jdk-21.0.13.1+2", ZIP, 21)).unwrap();
        assert!(index().archive(17, "x64").is_none());
        assert!(index().archive(21, "aarch64").is_none());
        assert!(index().archive(21, "x64").is_some());
    }

    #[test]
    fn rejects_unverified_or_mismatched_release_files() {
        for (path, replacement) in [
            ("/draft", json!(true)),
            ("/prerelease", json!(true)),
            ("/tag_name", json!("jdk-21.0.13.1+1")),
            ("/assets/0/state", json!("starter")),
            ("/assets/0/size", json!(0)),
            ("/assets/0/digest", Value::Null),
            ("/assets/0/digest", json!("sha256:0123")),
            (
                "/assets/0/digest",
                json!(format!("sha512:{}", "a".repeat(64))),
            ),
            ("/assets/0/name", json!(ZIP.replace("jre", "jdk"))),
            (
                "/assets/0/browser_download_url",
                json!(format!("https://example.org/{ZIP}")),
            ),
        ] {
            let mut item = release("jdk-21.0.13.1+2", ZIP, 21);
            *item.pointer_mut(path).unwrap() = replacement;
            let metadata: Release = serde_json::from_value(item).unwrap();
            assert!(metadata.archive(21, "x64").is_none(), "{path}");
        }
    }
}
