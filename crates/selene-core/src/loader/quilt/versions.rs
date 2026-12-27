use std::time::Duration;

use reqwest::{Client, StatusCode};

use super::{PROBE_DELAY, games, index_error};
use crate::loader::index::Index;
use crate::loader::{
    self, Loader, LoaderEntry, LoaderRelease, QUILT_LOADER, QUILT_META_URL, VersionPatch,
    compare_versions, listed_profiles, profile_release,
};
use crate::manifest::VersionEntry;
use crate::{Error, Result, http, maven};

pub(in crate::loader) async fn releases(
    client: &Client,
    url: &str,
    entry: Option<&VersionEntry>,
    refresh: bool,
) -> Result<Vec<LoaderRelease>> {
    static BUILDS: Index<Vec<String>> = Index::new();
    let builds = BUILDS.get(refresh, async {
        let retry = async {
            let fresh = http::fresh_client()?;
            maven::versions(&fresh, QUILT_LOADER).await
        };
        super::prefer_meta(
            maven::versions(client, QUILT_LOADER),
            Box::pin(retry),
            http::HEDGE_AFTER,
        )
        .await
    });
    list(client, url, entry, builds).await
}

async fn list(
    client: &Client,
    url: &str,
    entry: Option<&VersionEntry>,
    builds: impl Future<Output = Result<Vec<String>>>,
) -> Result<Vec<LoaderRelease>> {
    let compact = async {
        let versions = builds.await.map_err(index_error)?;
        let latest = versions
            .iter()
            .max_by(|a, b| compare_versions(a, b))
            .ok_or(Error::NoLoader)?;
        if !available(client, url, latest, entry).await? {
            // The game list may simply be one release behind.
            if let Some(entry) = entry
                && games::missing_mappings(entry).await
            {
                return Ok(Vec::new());
            }
            return Err(Error::NoLoader);
        }
        Ok(versions.into_iter().map(profile_release).collect())
    };
    // Give the large response its own connection so a stalled probe can't block it.
    let full = async {
        let fresh = http::fresh_client()?;
        listed_profiles(&fresh, url).await
    };
    super::prefer_meta(Box::pin(compact), full, http::HEDGE_AFTER).await
}

async fn probe(client: &Client, url: &str) -> Result<Vec<u8>> {
    let response = client
        .get(url)
        .timeout(Duration::from_secs(3))
        .send()
        .await?;
    if let Some(wait) = http::requested_wait(&response) {
        return Err(Error::RetryAfter(wait));
    }
    if matches!(
        response.status(),
        StatusCode::NOT_FOUND | StatusCode::BAD_REQUEST
    ) {
        return Err(Error::NoLoader);
    }
    http::read_body(client, response, 128 * 1024, "oversized Quilt record").await
}

// The generated profile can lag behind the version record. Keep the two requests off the same
// HTTP/2 connection in case it stalls.
async fn available(
    client: &Client,
    url: &str,
    build: &str,
    entry: Option<&VersionEntry>,
) -> Result<bool> {
    let game = url.rsplit_once('/').ok_or(Error::NoLoader)?.1;
    let record = format!("{url}/{build}");
    let from_record = async {
        let entry: LoaderEntry = serde_json::from_slice(&probe(client, &record).await?)?;
        (entry.loader.version == build)
            .then_some(true)
            .ok_or(Error::NoLoader)
    };
    let from_profile = async {
        let fresh = http::retry_client()?;
        let bytes = probe(&fresh, &format!("{record}/profile/json")).await?;
        let patch: VersionPatch = serde_json::from_slice(&bytes)?;
        (patch.inherits_from == game
            && loader::matches_versions(&patch.libraries, game, Loader::Quilt, build))
        .then_some(true)
        .ok_or(Error::NoLoader)
    };
    let published = async {
        match super::prefer_meta(from_record, from_profile, PROBE_DELAY).await {
            Err(Error::NoLoader) => Ok(false),
            other => other,
        }
    };
    let supported = async {
        let game = url
            .strip_prefix(QUILT_META_URL)
            .and_then(|path| path.strip_prefix("/versions/loader/"))
            .ok_or(Error::NoLoader)?;
        if games::supports_game(client, game, entry).await? {
            Ok(true)
        } else {
            Err(Error::NoLoader)
        }
    };
    super::prefer_meta(Box::pin(published), Box::pin(supported), PROBE_DELAY * 2).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_missing_maven_index_does_not_hide_the_full_list() {
        let base =
            crate::test_http::serve(&[("/game", br#"[{"loader":{"version":"0.30.2"}}]"#)]).await;
        let client = Client::builder().no_proxy().build().unwrap();
        let builds = list(
            &client,
            &format!("{base}/game"),
            None,
            maven::versions(&client, &format!("{base}/org/quiltmc/quilt-loader")),
        )
        .await
        .unwrap();
        assert_eq!(builds, [profile_release("0.30.2".into())]);
    }

    #[tokio::test]
    async fn a_blocked_record_does_not_hide_the_generated_profile() {
        check_profile(Some(
            b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        ))
        .await;
    }

    #[tokio::test]
    async fn a_silent_record_does_not_hide_the_generated_profile() {
        check_profile(None).await;
    }

    #[tokio::test]
    async fn an_interrupted_record_does_not_hide_the_generated_profile() {
        check_profile(Some(
            b"HTTP/1.1 200 OK\r\nContent-Length: 150\r\nConnection: close\r\n\r\n{\"loader\":",
        ))
        .await;
    }

    async fn check_profile(first_response: Option<&[u8]>) {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
        use tokio::net::TcpStream;

        async fn read_request(stream: &mut TcpStream, path: &str) {
            let mut reader = BufReader::new(stream);
            let mut line = String::new();
            reader.read_line(&mut line).await.unwrap();
            assert!(line.starts_with(&format!("GET {path} ")));
            while line != "\r\n" {
                line.clear();
                assert_ne!(reader.read_line(&mut line).await.unwrap(), 0);
            }
        }

        let version = "0.30.2";
        let server = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/1.20", server.local_addr().unwrap());
        let reply = async {
            let (mut first, _) = server.accept().await.unwrap();
            read_request(&mut first, "/1.20/0.30.2").await;
            if let Some(response) = first_response {
                first.write_all(response).await.unwrap();
                first.shutdown().await.unwrap();
            }
            let (mut stream, _) = server.accept().await.unwrap();
            read_request(&mut stream, "/1.20/0.30.2/profile/json").await;
            let body = r#"{"inheritsFrom":"1.20","mainClass":"client.Main","libraries":[
                {"name":"org.quiltmc:quilt-loader:0.30.2","url":"https://maven.quiltmc.org/"}
            ]}"#;
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(response.as_bytes()).await.unwrap();
        };
        let client = Client::builder().no_proxy().build().unwrap();
        let found = tokio::time::timeout(Duration::from_secs(2), async {
            let ((), available) = tokio::join!(reply, available(&client, &url, version, None));
            available
        })
        .await
        .expect("the first connection was silent")
        .unwrap();
        assert!(found);
    }

    #[tokio::test]
    async fn a_stalled_maven_index_does_not_block_quilt_meta() {
        let silent = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let index = format!(
            "http://{}/org/quiltmc/quilt-loader",
            silent.local_addr().unwrap()
        );
        let meta =
            crate::test_http::serve(&[("/game", br#"[{"loader":{"version":"0.30.2"}}]"#)]).await;
        let client = Client::builder().no_proxy().build().unwrap();
        let releases = tokio::time::timeout(
            Duration::from_secs(3),
            list(
                &client,
                &format!("{meta}/game"),
                None,
                maven::versions(&client, &index),
            ),
        )
        .await
        .expect("Quilt Meta was available while Maven was silent")
        .unwrap();
        assert_eq!(releases, [profile_release("0.30.2".into())]);
    }

    #[tokio::test]
    async fn uses_quilts_maven_index_only_when_the_profile_exists() {
        let metadata = b"<metadata>
          <groupId>org.quiltmc</groupId>
          <artifactId>quilt-loader</artifactId>
          <versioning><versions>
            <version>0.31.0-beta.10</version>
            <version>0.29.2</version>
          </versions></versioning>
        </metadata>";
        let base = crate::test_http::serve(&[
            ("/org/quiltmc/quilt-loader/maven-metadata.xml", metadata),
            ("/supported/0.31.0-beta.10/profile/json", br#"{
                "inheritsFrom":"supported", "mainClass":"client.Main",
                "libraries":[{"name":"org.quiltmc:quilt-loader:0.31.0-beta.10","url":"https://maven.quiltmc.org/"}]
            }"#),
            ("/record/0.31.0-beta.10", br#"{"loader":{"version":"0.31.0-beta.10"}}"#),
            ("/lagging/0.31.0-beta.10", br#"{"loader":{"version":"0.29.2"}}"#),
            ("/lagging", br#"[{"loader":{"version":"0.29.2"}}]"#),
        ])
        .await;
        let client = http::client().unwrap();
        let maven = format!("{base}/org/quiltmc/quilt-loader");
        let releases = async |game: &str| {
            list(
                &client,
                &format!("{base}/{game}"),
                None,
                maven::versions(&client, &maven),
            )
            .await
            .unwrap()
        };

        let builds = releases("supported").await;
        assert_eq!(builds.len(), 2);
        assert!(!builds[0].stable);
        assert!(builds[1].stable);
        assert_eq!(releases("record").await, builds);
        let lagging = releases("lagging").await;
        assert_eq!(lagging.len(), 1);
        assert_eq!(lagging[0].version, "0.29.2");
        assert_eq!(releases("unsupported").await, []);
    }
}
