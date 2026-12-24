use std::path::Path;

use reqwest::Client;
use serde::de::DeserializeOwned;

use crate::{Error, Result, fs, http};

/// Fetches JSON from `url` and keeps a copy at `path`. When the network is down, the copy is
/// used instead, so the game still starts offline once it has been installed.
/// A captive portal or a mirror's error page answers with something that is not the JSON, which
/// counts as no network too.
pub async fn get_json<T: DeserializeOwned>(client: &Client, url: &str, path: &Path) -> Result<T> {
    let fetched = http::metadata(client, url, |bytes| {
        let value = serde_json::from_slice(&bytes)?;
        Ok((value, bytes))
    })
    .await;
    match fetched {
        Ok((value, bytes)) => {
            let _ = fs::write_atomic(path, &bytes).await;
            Ok(value)
        }
        Err(err) => fallback(path, err).await,
    }
}

pub(crate) async fn fallback<T: DeserializeOwned>(path: &Path, error: Error) -> Result<T> {
    if matches!(
        error,
        Error::Http(_) | Error::RetryAfter(_) | Error::Json(_) | Error::NotTheFile { .. }
    ) && let Ok(bytes) = tokio::fs::read(path).await
        && let Ok(value) = serde_json::from_slice(&bytes)
    {
        return Ok(value);
    }
    Err(error)
}

pub(crate) async fn checked_json<T: DeserializeOwned>(
    client: &Client,
    url: &str,
    expected: &str,
) -> Result<(T, Vec<u8>)> {
    http::metadata(client, url, |bytes| {
        let actual = crate::download::sha1_bytes(&bytes);
        if !actual.eq_ignore_ascii_case(expected) {
            return Err(Error::ChecksumMismatch {
                url: url.split(['?', '#']).next().unwrap_or_default().to_owned(),
                expected: expected.to_owned(),
                actual,
            });
        }
        Ok((serde_json::from_slice(&bytes)?, bytes))
    })
    .await
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    use super::*;

    #[tokio::test]
    async fn a_long_retry_after_uses_the_previous_index_without_waiting() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("versions.json");
        std::fs::write(&path, br#"["1.21.4"]"#).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/index", listener.local_addr().unwrap());
        let reply = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            assert!(socket.read(&mut [0; 1024]).await.unwrap() > 0);
            let headers =
                b"HTTP/1.1 429 Too Many Requests\r\nRetry-After: 120\r\nContent-Length: 0\r\n\r\n";
            socket.write_all(headers).await.unwrap();
        });
        let client = Client::builder().no_proxy().build().unwrap();
        let versions = tokio::time::timeout(
            Duration::from_secs(3),
            get_json::<Vec<String>>(&client, &url, &path),
        )
        .await
        .unwrap()
        .unwrap();
        assert_eq!(versions, ["1.21.4"]);
        reply.await.unwrap();
    }

    #[tokio::test]
    async fn an_unusable_cache_preserves_the_original_error() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("versions.json");
        let delay = Duration::from_secs(90);
        std::fs::write(&path, b"[").unwrap();
        assert!(matches!(
            fallback::<Vec<String>>(&path, Error::RetryAfter(delay)).await,
            Err(Error::RetryAfter(wait)) if wait == delay
        ));
        std::fs::write(&path, b"[]").unwrap();
        assert!(matches!(
            fallback::<Vec<String>>(&path, Error::NoLoader).await,
            Err(Error::NoLoader)
        ));
    }
}
