use super::*;

use std::net::Ipv4Addr;
use std::sync::Arc;
use tokio::io::AsyncWriteExt;

#[tokio::test]
async fn only_enabled_plugins_on_compatible_engines_receive_a_fresh_endpoint() {
    let dir = tempfile::tempdir().unwrap();
    let mut java = Command::new("java");
    let file = dir.path().join(PLUGIN);
    std::fs::create_dir(file.parent().unwrap()).unwrap();
    std::fs::write(file.with_extension("jar.disabled"), b"disabled").unwrap();
    assert!(
        prepare(dir.path(), Engine::Paper, &mut java)
            .await
            .is_none()
    );
    std::fs::write(&file, b"installed").unwrap();
    assert!(
        prepare(dir.path(), Engine::Fabric, &mut java)
            .await
            .is_none()
    );

    let first = prepare(dir.path(), Engine::Paper, &mut java).await.unwrap();
    let second = prepare(dir.path(), Engine::Purpur, &mut java)
        .await
        .unwrap();
    assert_ne!(first.ticket, second.ticket);
    assert_eq!(first.socket.local_addr().unwrap().ip(), Ipv4Addr::LOCALHOST);
    assert!(java.as_std().get_args().next().is_none());
    assert!(
        java.as_std()
            .get_envs()
            .any(|(name, value)| name == ENV && value.is_some())
    );
}

#[tokio::test(start_paused = true)]
async fn slow_start_still_accepts_the_plugin() {
    let pending = Listener::bind().await.unwrap();
    let addr = pending.socket.local_addr().unwrap();
    let ticket = pending.ticket;
    let (sender, mut events) = mpsc::channel(2);
    let task = tokio::spawn(pending.serve(std::future::pending(), move |client| {
        let _ = sender.try_send(client);
    }));
    tokio::task::yield_now().await;
    tokio::time::advance(Duration::from_secs(240)).await;
    tokio::task::yield_now().await;
    tokio::time::resume();
    assert!(!task.is_finished(), "the server is still starting");
    let mut plugin = TcpStream::connect(addr).await.unwrap();
    plugin.write_all(&ticket).await.unwrap();
    let connected = timeout(Duration::from_secs(2), events.recv())
        .await
        .unwrap();
    assert!(matches!(connected, Some(Some(_))));
    drop(plugin);
    timeout(Duration::from_secs(2), task)
        .await
        .unwrap()
        .unwrap();
}

#[tokio::test(start_paused = true)]
async fn missing_plugin_stops_listening_after_startup() {
    let pending = Listener::bind().await.unwrap();
    let addr = pending.socket.local_addr().unwrap();
    let service = pending.serve(std::future::ready(()), |_| panic!("unexpected connection"));
    timeout(Duration::from_secs(31), service).await.unwrap();
    let _rebound = TcpListener::bind(addr).await.unwrap();
}

async fn connected() -> (Client, TcpStream, tokio::task::JoinHandle<()>) {
    let pending = Listener::bind().await.unwrap();
    let addr = pending.socket.local_addr().unwrap();
    let mut unrelated = TcpStream::connect(addr).await.unwrap();
    unrelated.write_all(&[0; 32]).await.unwrap();
    let mut plugin = TcpStream::connect(addr).await.unwrap();
    plugin.write_all(&pending.ticket).await.unwrap();
    let (sender, mut events) = mpsc::channel(2);
    let task = tokio::spawn(pending.serve(std::future::ready(()), move |client| {
        let _ = sender.try_send(client);
    }));
    let client = events.recv().await.unwrap().unwrap();
    assert_eq!(unrelated.read(&mut [0]).await.unwrap(), 0);
    (client, plugin, task)
}

async fn receive(stream: &mut TcpStream) -> String {
    let mut data = vec![0; usize::from(stream.read_u16().await.unwrap())];
    stream.read_exact(&mut data).await.unwrap();
    String::from_utf8(data).unwrap()
}

#[tokio::test]
async fn only_explicit_valid_prefixes_are_sent_and_utf8_spaces_survive_the_round_trip() {
    let (client, mut plugin, task) = connected().await;
    assert!(client.suggest("say a\nlist".into()).await.is_none());
    for separator in ['\u{2028}', '\u{2029}'] {
        assert!(
            client
                .suggest(format!("say a{separator}list"))
                .await
                .is_none()
        );
    }
    assert!(client.suggest("я".repeat(MAX_INPUT)).await.is_none());
    assert_eq!(
        plugin.try_read(&mut [0]).unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );
    let answer = async {
        assert_eq!(receive(&mut plugin).await, "warp Луна ");
        plugin.write_u16(3).await.unwrap();
        for word in ["первый", "second", "третий"] {
            plugin
                .write_u16(u16::try_from(word.len()).unwrap())
                .await
                .unwrap();
            plugin.write_all(word.as_bytes()).await.unwrap();
        }
    };
    let (labels, ()) = tokio::join!(client.suggest("warp Луна ".into()), answer);
    assert_eq!(labels.unwrap(), ["первый", "second", "третий"]);
    drop(plugin);
    timeout(Duration::from_secs(2), task)
        .await
        .unwrap()
        .unwrap();
    assert!(client.suggest("list".into()).await.is_none());
}

#[tokio::test]
async fn expired_plugin_tasks_can_report_failure_without_desynchronizing_the_next_request() {
    let (client, mut plugin, task) = connected().await;
    let answer = async {
        assert_eq!(receive(&mut plugin).await, "one");
        plugin.write_u16(u16::MAX).await.unwrap();
        assert_eq!(receive(&mut plugin).await, "two");
        plugin.write_u16(0).await.unwrap();
    };
    let requests = async {
        assert_eq!(client.suggest("one".into()).await, None);
        assert_eq!(client.suggest("two".into()).await, Some(vec![]));
    };
    tokio::join!(answer, requests);
    drop(client);
    task.await.unwrap();
}

#[tokio::test]
async fn invalid_frames_and_overlong_lists_close_the_channel_without_returning_partial_data() {
    for input in [
        vec![0, 2, 0, 1, b'a', 0, 1, b'\n'],
        vec![0, 1, 0, 1, 0xff],
        vec![0, 1, 0, 4, b'a', 0xe2, 0x80, 0xa8],
        vec![0, 1, 0, 3, 0xef, 0xbb, 0xbf],
        vec![0, 1, 4, 1],
        vec![2, 1],
    ] {
        let (client, mut plugin, task) = connected().await;
        let answer = async {
            assert_eq!(receive(&mut plugin).await, "cmd");
            plugin.write_all(&input).await.unwrap();
        };
        let (labels, ()) = tokio::join!(client.suggest("cmd".into()), answer);
        assert!(labels.is_none());
        task.await.unwrap();
    }
}

#[tokio::test]
async fn delayed_responses_never_reach_a_new_request() {
    let (client, mut plugin, task) = connected().await;
    let client = Arc::new(client);
    let pending = tokio::spawn({
        let client = Arc::clone(&client);
        async move { client.suggest("first".into()).await }
    });
    assert_eq!(receive(&mut plugin).await, "first");
    pending.abort();
    let _ = pending.await;
    let answer = async {
        plugin.write_all(&[0, 1, 0, 1, b'a']).await.unwrap();
        assert_eq!(receive(&mut plugin).await, "second");
        plugin.write_all(&[0, 1, 0, 1, b'b']).await.unwrap();
    };
    let (labels, ()) = tokio::join!(client.suggest("second".into()), answer);
    assert_eq!(labels.unwrap(), ["b"]);
    drop(plugin);
    task.await.unwrap();
}
