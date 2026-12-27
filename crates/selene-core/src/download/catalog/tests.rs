use super::*;
use crate::download::sha1_bytes;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::time::timeout;

fn client() -> Client {
    Client::builder().no_proxy().build().unwrap()
}

fn file(data: &[u8]) -> RemoteFile {
    RemoteFile {
        url: "https://cdn.modrinth.com/test.jar".into(),
        file_name: "test.jar".into(),
        sha1: sha1_bytes(data),
        size: data.len() as u64,
    }
}

fn local_offer(pool: &CatalogTransfers, base: &str, data: &[u8]) -> u32 {
    let handle = pool.offer([&file(data)].into_iter()).unwrap();
    // Switch to the local test transport only after checking the catalog allowlist.
    pool.0.lock().unwrap().back_mut().unwrap().files[0].url = format!("{base}/test.jar");
    handle
}

#[test]
fn an_offer_is_bounded_single_use_and_does_not_authorize_an_arbitrary_url() {
    let pool = CatalogTransfers::default();
    let mut invalid = file(b"bad");
    invalid.url = "https://cdn.modrinth.com.example.org/test.jar".into();
    let mut unknown = file(b"unknown");
    unknown.sha1.clear();
    let mut oversized = file(b"big");
    oversized.size = MAX_BYTES + 1;
    assert_eq!(
        pool.offer([&invalid, &unknown, &oversized].into_iter()),
        None
    );
    let common = file(b"library");
    let own = file(b"primary");
    let files = [&common, &own, &own];
    let handle = pool.offer(files.into_iter()).unwrap();
    let another = pool.offer(files.into_iter()).unwrap();
    let (selected, _) = pool.claim(handle, &[common.sha1.to_uppercase()]).unwrap();
    assert_eq!(selected, [own]);
    assert!(pool.claim(handle, &[]).is_none());
    let (other, _) = pool.claim(another, &[]).unwrap();
    assert_eq!(other, [common]);
    pool.0.lock().unwrap().back_mut().unwrap().at -= TTL;
    assert!(pool.claim(another, &[]).is_none());
    assert_eq!(pool.0.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn shutdown_removes_ready_offers_and_sends_cancellation_to_pending_ones() {
    let pool = CatalogTransfers::default();
    let base = crate::test_http::serve(&[("/test.jar", b"good")]).await;
    let ready = local_offer(&pool, &base, b"good");
    pool.prepare(&client(), ready, &[]).await.unwrap();
    let pending = local_offer(&pool, &base, b"pending");
    let (_, mut closed) = pool.claim(pending, &[]).unwrap();
    let path = pool.0.lock().unwrap()[0]
        .ready
        .as_ref()
        .unwrap()
        .path()
        .to_owned();
    assert!(path.exists());
    pool.clear();
    assert!(!path.exists());
    assert!(closed.changed().await.is_err());
    assert!(pool.0.lock().unwrap().is_empty());
}

#[tokio::test]
async fn cache_never_publishes_files_and_the_writer_rechecks_the_bytes() {
    let pool = CatalogTransfers::default();
    let root = tempfile::tempdir().unwrap();
    let base = crate::test_http::serve(&[("/test.jar", b"good")]).await;
    let handle = local_offer(&pool, &base, b"good");
    let client = client();
    pool.prepare(&client, handle, &[]).await.unwrap();
    let mut candidate = file(b"good").download(root.path()).unwrap();
    assert!(!candidate.path.exists());
    let staged = pool.sources(&[candidate.clone()])[0].0.path().to_owned();
    candidate.url = format!("{base}/does-not-exist");
    download(&client, Some(&pool), vec![candidate.clone()], |_| {})
        .await
        .unwrap();
    assert_eq!(fs::read(&candidate.path).unwrap(), b"good");
    // Same size, different bytes. The download must repair the private copy.
    fs::write(staged.join(&candidate.sha1), b"oops").unwrap();
    candidate.path = root.path().join("another.jar");
    candidate.url = format!("{base}/test.jar");
    download(&client, Some(&pool), vec![candidate.clone()], |_| {})
        .await
        .unwrap();
    assert_eq!(fs::read(&candidate.path).unwrap(), b"good");
    candidate.size += 1;
    assert!(pool.sources(&[candidate]).is_empty());
    pool.release(handle);
    assert!(!staged.exists());
}

async fn take_request(listener: &TcpListener) -> TcpStream {
    let (mut socket, _) = listener.accept().await.unwrap();
    let mut buffer = [0; 1024];
    assert!(socket.read(&mut buffer).await.unwrap() > 0);
    socket
}

async fn finish(mut socket: TcpStream) {
    socket
        .write_all(b"HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: 4\r\n\r\ngood")
        .await
        .unwrap();
}

#[tokio::test]
async fn releasing_an_in_flight_selection_cancels_the_temporary_download() {
    let pool = Arc::new(CatalogTransfers::default());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let id = local_offer(
        &pool,
        &format!("http://{}", listener.local_addr().unwrap()),
        b"good",
    );
    let worker = pool.clone();
    let task = tokio::spawn(async move { worker.prepare(&client(), id, &[]).await });
    let _hold = timeout(Duration::from_secs(8), take_request(&listener))
        .await
        .unwrap();
    pool.release(id);
    timeout(Duration::from_secs(2), task)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert!(pool.0.lock().unwrap().is_empty());
}

#[tokio::test]
async fn independent_catalog_batches_share_three_slots_and_refill_out_of_order() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let root = tempfile::tempdir().unwrap();
    let mut tasks = Vec::new();
    for index in 0..4 {
        let mut d = file(b"good").download(root.path()).unwrap();
        d.url = format!("http://{}/{index}", listener.local_addr().unwrap());
        d.path = root.path().join(index.to_string());
        tasks.push(tokio::spawn(async move {
            download(&client(), None, vec![d], |_| {}).await
        }));
    }
    let take = || timeout(Duration::from_secs(8), take_request(&listener));
    let one = take().await.unwrap();
    let two = take().await.unwrap();
    let three = take().await.unwrap();
    assert!(
        timeout(Duration::from_millis(100), listener.accept())
            .await
            .is_err()
    );
    finish(three).await;
    let four = take().await.unwrap();
    for socket in [four, two, one] {
        finish(socket).await;
    }
    for task in tasks {
        task.await.unwrap().unwrap();
    }
    for index in 0..4 {
        assert_eq!(
            fs::read(root.path().join(index.to_string())).unwrap(),
            b"good"
        );
    }
}
