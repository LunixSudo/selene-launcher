use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;

/// Local test files. Requests for unknown paths always get a 404.
pub(crate) async fn serve(files: &[(&str, &[u8])]) -> String {
    let replies: Vec<_> = files
        .iter()
        .map(|&(name, body)| (name, "200 OK", body))
        .collect();
    serve_responses(&replies).await
}

pub(crate) async fn serve_responses(files: &[(&str, &'static str, &[u8])]) -> String {
    let files: Vec<_> = files
        .iter()
        .map(|(name, status, body)| (name.to_string(), *status, body.to_vec()))
        .collect();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let mut reader = BufReader::new(&mut stream);
            let mut line = String::new();
            if reader.read_line(&mut line).await.is_err() {
                continue;
            }
            let path = line.split_ascii_whitespace().nth(1).unwrap_or_default();
            let (status, body) = match files.iter().find(|(name, ..)| path == name) {
                Some((_, status, body)) => (*status, body.as_slice()),
                None => ("404 Not Found", &[][..]),
            };
            let mut header = String::new();
            while let Ok(n) = reader.read_line(&mut header).await {
                if n == 0 || header == "\r\n" {
                    break;
                }
                header.clear();
            }
            let response = format!(
                "HTTP/1.1 {status}\r\nConnection: close\r\nContent-Length: {}\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(response.as_bytes()).await;
            let _ = stream.write_all(body).await;
        }
    });
    format!("http://{address}")
}
