use std::time::Duration;

use reqwest::{Client, Response, StatusCode};
use serde::Deserialize;

use super::limits::CONNECTIONS;
use super::transfer::is_page;
use crate::{Error, Result, http};

const NEOFORGE: &str = "https://maven.neoforged.net/releases/net/neoforged/";

pub(crate) async fn publisher_checksum(
    client: &Client,
    url: &str,
    hex_len: usize,
) -> Result<String> {
    let _connection = CONNECTIONS.acquire().await;
    let mut sources = http::official_only(async { http::sources_for(url) }).await;
    let module = neoforge_module(url);
    sources.extend(module.iter().cloned());
    let check = |response: Response| async {
        if module.as_deref() == Some(response.url().as_str()) {
            let bytes =
                http::read_body(client, response, 512 * 1024, "oversized Gradle metadata").await?;
            module_checksum(&bytes, url).ok_or_else(|| Error::NotTheFile {
                url: NEOFORGE.to_owned(),
                reason: "a different NeoForge installer",
            })
        } else {
            read_checksum(response, hex_len).await
        }
    };
    match http::checked_get(client, sources, Some(Duration::from_secs(3)), check).await {
        Err(Error::Http(err)) if err.status().is_none_or(|status| status.is_server_error()) => {
            let fresh = http::recovery_client()?;
            http::checked_get(
                &fresh,
                vec![url.to_owned()],
                Some(Duration::from_secs(8)),
                check,
            )
            .await
        }
        result => result,
    }
}

fn neoforge_module(url: &str) -> Option<String> {
    url.strip_prefix(NEOFORGE)?;
    let base = url.strip_suffix("-installer.jar.sha256")?;
    Some(format!("{base}.module"))
}

#[derive(Deserialize)]
struct Module {
    component: Component,
    variants: Vec<Variant>,
}

#[derive(Deserialize)]
struct Component {
    group: String,
    module: String,
    version: String,
}

#[derive(Deserialize)]
struct Variant {
    #[serde(default)]
    files: Vec<Artifact>,
}

#[derive(Deserialize)]
struct Artifact {
    name: String,
    url: String,
    sha256: Option<String>,
}

fn module_checksum(bytes: &[u8], checksum_url: &str) -> Option<String> {
    let Module {
        component,
        variants,
    } = serde_json::from_slice(bytes).ok()?;
    let Component {
        group,
        module,
        version,
    } = component;
    let expected = format!("{module}-{version}-installer.jar");
    if group != "net.neoforged"
        || !matches!(module.as_str(), "forge" | "neoforge")
        || checksum_url != format!("{NEOFORGE}{module}/{version}/{expected}.sha256")
    {
        return None;
    }
    let file = variants
        .into_iter()
        .flat_map(|v| v.files)
        .find(|f| f.name == expected && f.url == expected)?;
    file.sha256
        .filter(|sha| sha.len() == 64 && sha.bytes().all(|b| b.is_ascii_hexdigit()))
}

async fn read_checksum(response: Response, hex_len: usize) -> Result<String> {
    const MAX_CHECKSUM: usize = 4096;
    let mut response = response.error_for_status()?;
    let origin = response.url().origin();
    let invalid = || Error::NotTheFile {
        url: origin.ascii_serialization(),
        reason: "an invalid checksum file",
    };
    if response.status() != StatusCode::OK
        || is_page(&response)
        || response
            .content_length()
            .is_some_and(|size| size > MAX_CHECKSUM as u64)
    {
        return Err(invalid());
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        if chunk.len() > MAX_CHECKSUM - bytes.len() {
            return Err(invalid());
        }
        bytes.extend_from_slice(&chunk);
    }
    std::str::from_utf8(&bytes)
        .ok()
        .and_then(|line| line.split_ascii_whitespace().next())
        .filter(|s| s.len() == hex_len && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .map(str::to_ascii_lowercase)
        .ok_or_else(invalid)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[tokio::test]
    async fn a_partial_checksum_is_retried_on_an_independent_connection() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/file.jar.sha1", listener.local_addr().unwrap());
        let hash = "b".repeat(40);
        let replies = tokio::spawn(async move {
            let (mut first, _) = listener.accept().await.unwrap();
            assert!(first.read(&mut [0; 1024]).await.unwrap() > 0);
            let headers = b"HTTP/1.1 200 OK\r\nContent-Length: 40\r\n\r\n";
            first.write_all(headers).await.unwrap();
            first.write_all(b"aaaa").await.unwrap();
            let (mut fresh, _) = listener.accept().await.unwrap();
            assert!(fresh.read(&mut [0; 1024]).await.unwrap() > 0);
            fresh.write_all(headers).await.unwrap();
            fresh.write_all(&[b'b'; 40]).await.unwrap();
        });
        let client = Client::builder().no_proxy().build().unwrap();
        let result = tokio::time::timeout(
            Duration::from_secs(6),
            publisher_checksum(&client, &url, 40),
        )
        .await
        .unwrap()
        .unwrap();
        assert_eq!(result, hash);
        replies.await.unwrap();
    }

    #[test]
    fn only_a_matching_gradle_module_can_supply_an_installer_digest() {
        let path = "neoforge/21.4.161/neoforge-21.4.161";
        let url = format!("{NEOFORGE}{path}-installer.jar.sha256");
        let jar = "neoforge-21.4.161-installer.jar";
        assert_eq!(
            neoforge_module(&url),
            Some(format!("{NEOFORGE}{path}.module"))
        );
        assert!(neoforge_module(&url.replace(NEOFORGE, "https://example.org/")).is_none());
        assert!(neoforge_module(&format!("{url}?token=private")).is_none());
        let hash = "b".repeat(64);
        let mut data = json!({
            "component":{"group":"net.neoforged","module":"neoforge","version":"21.4.161"},
            "variants":[{},{"files":[
                {"name":"client.jar", "url":"client.jar", "sha256":"a".repeat(64)},
                {"name":jar,"url":jar,"sha256":hash}
            ]}]
        });
        let digest = |v: &serde_json::Value| module_checksum(&serde_json::to_vec(v).unwrap(), &url);
        assert_eq!(digest(&data), Some(hash));
        data["component"]["version"] = json!("21.4.162");
        assert!(digest(&data).is_none());
        data["component"]["version"] = json!("21.4.161");
        data["variants"][1]["files"][1]["url"] = json!("other.jar");
        assert!(digest(&data).is_none());
        data["variants"][1]["files"][1]["url"] = json!(jar);
        data["variants"][1]["files"][1]["sha256"] = json!("92");
        assert!(digest(&data).is_none());
    }
}
