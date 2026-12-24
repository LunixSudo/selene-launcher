use std::time::Duration;

use reqwest::Method;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;

use super::*;
use crate::http::MAX_RETRY_WAIT;

const OK: &str = "200 OK\r\nContent-Length: 2\r\n\r\n42";
const INTERRUPTED: &str =
    "200 OK\r\nAccept-Ranges: bytes\r\nETag: \"first\"\r\nContent-Length: 2\r\n\r\n4";
const BUSY: &str = "522 Timeout\r\nContent-Length: 0\r\n\r\n";

async fn query(method: Method, responses: &[&str]) -> (Result<u32>, Vec<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let client = Client::builder().no_proxy().build().unwrap();
    let post = method == Method::POST;
    let request = client
        .request(method, format!("http://{address}/lookup?game=42"))
        .header("X-Test", "original");
    let request = if post { request.body("[]") } else { request };
    let mut requests = Vec::new();
    let mut replies = responses.iter();
    let server = async {
        loop {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut reader = BufReader::new(&mut socket);
            let mut request = String::new();
            while !request.ends_with("\r\n\r\n") {
                assert_ne!(reader.read_line(&mut request).await.unwrap(), 0);
            }
            if post {
                assert!(request.starts_with("POST "));
                let mut payload = [0; 2];
                reader.read_exact(&mut payload).await.unwrap();
                assert_eq!(&payload, b"[]");
            }
            requests.push(request.to_ascii_lowercase());
            let response = replies.next().expect("unexpected request");
            let reply = format!("HTTP/1.1 {response}");
            socket.write_all(reply.as_bytes()).await.unwrap();
            socket.shutdown().await.unwrap();
        }
    };
    let result = tokio::select! {
        result = catalog_json(&client, request) => result,
        () = server => unreachable!(),
        () = tokio::time::sleep(std::time::Duration::from_secs(5)) => panic!("request timed out"),
    };
    (result, requests)
}

#[tokio::test]
async fn a_broken_encoding_gets_one_uncompressed_catalog_retry() {
    for (coding, length) in [("gzip", 3), ("br", 3), ("br", 5)] {
        let reply =
            format!("200 OK\r\nContent-Encoding: {coding}\r\nContent-Length: {length}\r\n\r\nbad");
        let (result, requests) = query(Method::GET, &[&reply, OK]).await;
        assert_eq!(result.unwrap(), 42);
        assert_eq!(requests.len(), 2);
        assert!(requests[0].contains(coding));
        assert!(requests[1].contains("\r\naccept-encoding: identity\r\n"));
        assert!(requests[1].contains("\r\nx-test: original\r\n"));
    }
}

#[tokio::test]
async fn retries_interrupted_and_temporary_failures_as_the_original_get() {
    for reply in [
        INTERRUPTED,
        BUSY,
        "429 Busy\r\nRetry-After: 0\r\nContent-Length: 0\r\n\r\n",
    ] {
        let (result, requests) = query(Method::GET, &[reply, OK]).await;
        assert_eq!(result.unwrap(), 42);
        assert_eq!(requests.len(), 2);
        for request in requests {
            assert!(request.starts_with("get /lookup?game=42 "));
            assert!(request.contains("\r\nx-test: original\r\n"));
            assert!(!request.contains("\r\nrange:"));
        }
    }
}

#[tokio::test]
async fn stops_after_the_second_failure() {
    let (result, requests) = query(Method::GET, &[BUSY, BUSY]).await;
    assert!(matches!(result, Err(Error::Http(e)) if e.status().unwrap().as_u16() == 522));
    assert_eq!(requests.len(), 2);
}

#[tokio::test]
async fn never_replays_posts_or_permanent_errors() {
    for (method, reply) in [
        (Method::POST, INTERRUPTED),
        (Method::POST, BUSY),
        (
            Method::POST,
            "200 OK\r\nContent-Encoding: gzip\r\nContent-Length: 3\r\n\r\nbad",
        ),
        (Method::GET, "404 Missing\r\nContent-Length: 0\r\n\r\n"),
        (Method::GET, "403 Forbidden\r\nContent-Length: 0\r\n\r\n"),
        (Method::GET, "429 Busy\r\nContent-Length: 0\r\n\r\n"),
        (Method::GET, "200 OK\r\nContent-Length: 1\r\n\r\n{"),
    ] {
        let (result, requests) = query(method, &[reply]).await;
        assert!(result.is_err());
        assert_eq!(requests.len(), 1);
    }
}

#[test]
fn obeys_requested_waits_up_to_the_limit() {
    for delay in [Duration::ZERO, Duration::from_secs(2), MAX_RETRY_WAIT] {
        assert_eq!(retry_delay(&Error::RetryAfter(delay)), Some(delay));
    }
}

#[tokio::test]
async fn returns_long_waits_without_retrying_early() {
    let (result, requests) = query(
        Method::GET,
        &["503 Busy\r\nRetry-After: 120\r\nContent-Length: 0\r\n\r\n"],
    )
    .await;
    assert!(matches!(result, Err(Error::RetryAfter(wait)) if wait.as_secs() == 120));
    assert_eq!(requests.len(), 1);
}

#[tokio::test]
async fn rejects_incomplete_and_oversized_results() {
    for reply in [
        "206 Partial\r\nContent-Length: 2\r\n\r\n42",
        "200 OK\r\nContent-Length: 67108865\r\n\r\n",
    ] {
        let (result, requests) = query(Method::GET, &[reply]).await;
        assert!(matches!(result, Err(Error::NotTheFile { .. })));
        assert_eq!(requests.len(), 1);
    }
}

fn delayed_answer(bytes: &'static [u8], delay: Duration) -> Response {
    use futures_util::StreamExt;
    let body = futures_util::stream::iter(bytes).then(move |&byte| async move {
        tokio::time::sleep(delay).await;
        Ok::<_, std::io::Error>(vec![byte])
    });
    http::Response::builder()
        .status(200)
        .body(reqwest::Body::wrap_stream(body))
        .unwrap()
        .into()
}

#[tokio::test(start_paused = true)]
async fn stops_waiting_for_a_stalled_catalog_body() {
    let client = Client::builder().no_proxy().build().unwrap();
    let response = delayed_answer(b"42", Duration::from_secs(30));
    let before = tokio::time::Instant::now();
    let result = decode::<u32>(&client, response, Some(FIRST_IDLE)).await;
    assert!(matches!(result, Err(Error::SourceStalled)), "{result:?}");
    assert!(before.elapsed() < Duration::from_secs(10));
}

#[tokio::test(start_paused = true)]
async fn slow_catalog_data_resets_the_idle_timer() {
    let client = Client::builder().no_proxy().build().unwrap();
    let response = delayed_answer(b"12345", Duration::from_secs(4));
    let before = tokio::time::Instant::now();
    let result = decode::<u32>(&client, response, Some(FIRST_IDLE))
        .await
        .unwrap();
    assert_eq!(result, 12345);
    assert!(before.elapsed() >= Duration::from_secs(20));
}
