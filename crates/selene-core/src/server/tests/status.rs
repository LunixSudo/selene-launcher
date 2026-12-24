use std::io;
use std::net::Ipv4Addr;
use std::time::Duration;

use serde::Deserialize;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

#[derive(Debug, Deserialize)]
struct Status {
    version: Version,
    players: Players,
}

#[derive(Debug, Deserialize)]
struct Version {
    protocol: i32,
}

#[derive(Debug, Deserialize)]
struct Players {
    online: u32,
}

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

async fn varint(stream: &mut (impl AsyncRead + Unpin)) -> io::Result<u32> {
    let mut n = 0;
    for shift in (0..35).step_by(7) {
        let byte = stream.read_u8().await?;
        if shift == 28 && byte > 7 {
            break;
        }
        n |= u32::from(byte & 0x7f) << shift;
        if byte < 128 {
            return Ok(n);
        }
    }
    Err(invalid("expected a nonnegative Minecraft VarInt"))
}

async fn read_status(stream: &mut (impl AsyncRead + Unpin)) -> io::Result<Status> {
    let length = varint(stream).await?;
    if !(3..262_144).contains(&length) {
        return Err(invalid("invalid status frame length"));
    }
    let mut frame = stream.take(u64::from(length));
    if varint(&mut frame).await? != 0 {
        return Err(invalid("expected a status response"));
    }
    let size = varint(&mut frame).await?;
    if u64::from(size) != frame.limit() {
        return Err(invalid("status JSON length does not match the frame"));
    }
    let mut json = String::new();
    frame.read_to_string(&mut json).await?;
    if frame.limit() != 0 {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    serde_json::from_str(&json).map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}

async fn request(port: u16) -> (TcpStream, Status) {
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

    let status = read_status(&mut stream)
        .await
        .expect("invalid Minecraft status");
    (stream, status)
}

pub(super) async fn check(port: u16) {
    let (mut stream, status) = tokio::time::timeout(Duration::from_secs(10), request(port))
        .await
        .expect("server did not return its status after startup");
    assert_eq!(status.version.protocol, 769);
    assert_eq!(status.players.online, 0);
    eprintln!(
        "127.0.0.1:{port} answered with protocol {}",
        status.version.protocol
    );
    let ping = [9, 1, 0, 0, 0, 0, 0, 0, 0, 42];
    stream.write_all(&ping).await.unwrap();
    let mut reply = [0; 10];
    tokio::time::timeout(Duration::from_secs(10), stream.read_exact(&mut reply))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(reply, ping);
}

fn packet(json: &[u8]) -> Vec<u8> {
    let size = u8::try_from(json.len()).unwrap();
    assert!(size < 126);
    let mut bytes = vec![size + 2, 0, size];
    bytes.extend_from_slice(json);
    bytes
}

#[tokio::test]
async fn status_reads_multibyte_lengths_and_leaves_the_next_packet_alone() {
    let json = br#"{
        "version":{"name":"1.21.4","protocol":769},
        "players":{"online":0,"max":20}
    }"#;
    let mut bytes = vec![0x83, 1, 0, 0x80, 1];
    bytes.extend_from_slice(json);
    bytes.resize(5 + 128, b' ');
    bytes.extend_from_slice(&[9, 1]);
    let mut input = bytes.as_slice();
    let status = read_status(&mut input).await.unwrap();
    assert_eq!(status.version.protocol, 769);
    assert_eq!(status.players.online, 0);
    assert_eq!(input, [9, 1]);
}

#[tokio::test]
async fn status_rejects_mismatched_and_truncated_frames() {
    let mut input = [3, 0, 0x80, 0x80, 9, 1].as_slice();
    assert_eq!(
        read_status(&mut input).await.unwrap_err().kind(),
        io::ErrorKind::UnexpectedEof
    );
    assert_eq!(input, [9, 1]);

    let mut bytes = packet(br#"{"version":{"protocol":769},"players":{"online":0}}"#);
    bytes[0] += 1;
    assert_eq!(
        read_status(&mut bytes.as_slice()).await.unwrap_err().kind(),
        io::ErrorKind::InvalidData
    );
    bytes[0] -= 1;
    bytes.pop();
    assert_eq!(
        read_status(&mut bytes.as_slice()).await.unwrap_err().kind(),
        io::ErrorKind::UnexpectedEof
    );
}

#[tokio::test]
async fn status_checks_packet_id_lengths_and_json_schema() {
    let mut wrong_id = packet(br#"{"version":{"protocol":769},"players":{"online":0}}"#);
    wrong_id[1] = 1;
    for bytes in [
        wrong_id,
        vec![0x80, 0x80, 0x10],
        vec![0xff, 0xff, 0xff, 0xff, 0x0f],
        packet(&[0xff]),
        packet(br#"{"version":{"protocol":769}}"#),
        packet(br#"{"version":{"protocol":"769"},"players":{"online":0}}"#),
    ] {
        assert_eq!(
            read_status(&mut bytes.as_slice()).await.unwrap_err().kind(),
            io::ErrorKind::InvalidData,
            "{bytes:?}"
        );
    }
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
        let status = packet(br#"{"version":{"protocol":769},"players":{"online":0}}"#);
        next.write_all(&status).await.unwrap();
        let mut ping = [0; 10];
        next.read_exact(&mut ping).await.unwrap();
        next.write_all(&ping).await.unwrap();
    };
    tokio::join!(check(port), server);
}
