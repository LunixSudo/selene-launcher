use std::net::Ipv4Addr;
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

async fn varint(stream: &mut TcpStream) -> usize {
    let mut n = 0;
    for shift in (0..35).step_by(7) {
        let byte = stream.read_u8().await.unwrap();
        n |= usize::from(byte & 0x7f) << shift;
        if byte < 128 {
            return n;
        }
    }
    panic!("invalid status varint")
}

async fn request(port: u16) -> (TcpStream, serde_json::Value) {
    // Minecraft 1.21.4 status handshake (protocol 769) and status request.
    let mut packet = vec![16, 0, 0x81, 6, 9];
    packet.extend_from_slice(b"127.0.0.1");
    packet.extend_from_slice(&port.to_be_bytes());
    packet.extend_from_slice(&[1, 1, 0]);

    // Vanilla and Fabric can close the socket after "Done" until the first status
    // is ready. Once the server sends any data, a truncated reply must fail.
    let mut delay = Duration::from_millis(100);
    let mut stream = loop {
        let mut socket = TcpStream::connect((Ipv4Addr::LOCALHOST, port))
            .await
            .unwrap();
        socket.write_all(&packet).await.unwrap();
        if socket.peek(&mut [0]).await.unwrap() != 0 {
            break socket;
        }
        drop(socket);
        tokio::time::sleep(delay).await;
        delay = (delay * 2).min(Duration::from_secs(1));
    };

    let frame = varint(&mut stream).await;
    assert_eq!(varint(&mut stream).await, 0);
    let size = varint(&mut stream).await;
    assert!(size < frame && frame < 262_144);
    let mut data = vec![0; size];
    stream.read_exact(&mut data).await.unwrap();
    (stream, serde_json::from_slice(&data).unwrap())
}

pub(super) async fn check(port: u16) {
    let (mut stream, status) = tokio::time::timeout(Duration::from_secs(10), request(port))
        .await
        .expect("server did not return its status after startup");
    assert_eq!(status["version"]["protocol"], 769);
    assert_eq!(status["players"]["online"], 0);
    eprintln!("127.0.0.1:{port} answered with {}", status["version"]);
    let ping = [9, 1, 0, 0, 0, 0, 0, 0, 0, 42];
    stream.write_all(&ping).await.unwrap();
    let mut reply = [0; 10];
    tokio::time::timeout(Duration::from_secs(10), stream.read_exact(&mut reply))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(reply, ping);
}

#[tokio::test]
async fn a_server_can_close_the_first_status_request_while_starting() {
    let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = async {
        let mut request = [0; 19];
        let (mut first, _) = listener.accept().await.unwrap();
        first.read_exact(&mut request).await.unwrap();
        drop(first);

        let (mut next, _) = listener.accept().await.unwrap();
        next.read_exact(&mut request).await.unwrap();
        let status = br#"{"version":{"protocol":769},"players":{"online":0}}"#;
        let size = u8::try_from(status.len()).unwrap();
        next.write_all(&[size + 2, 0, size]).await.unwrap();
        next.write_all(status).await.unwrap();
        let mut ping = [0; 10];
        next.read_exact(&mut ping).await.unwrap();
        next.write_all(&ping).await.unwrap();
    };
    tokio::join!(check(port), server);
}
