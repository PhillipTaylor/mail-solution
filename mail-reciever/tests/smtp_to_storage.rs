//! End-to-end SMTP → filesystem storage test using a hand-rolled SMTP client.

use std::sync::Arc;

use tempfile::TempDir;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};
use tokio::net::{TcpListener, TcpStream};

use mail_reciever::smtp::{ServerConfig, run as smtp_run};
use mail_reciever::storage::Storage;
use mail_reciever::storage::filesystem::FsStorage;

#[tokio::test]
async fn delivers_message_to_inbox_new() {
    let td = TempDir::new().unwrap();
    let storage = Arc::new(FsStorage::new(td.path()));

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let cfg = Arc::new(ServerConfig {
        hostname: "test.local".into(),
        allowed_domains: vec!["example.com".into()],
        max_message_bytes: 1024 * 1024,
    });
    let s_for_server = storage.clone() as Arc<dyn Storage>;
    tokio::spawn(async move { smtp_run(listener, s_for_server, cfg, "test").await });

    let stream = TcpStream::connect(addr).await.unwrap();
    let (rd, mut wr) = stream.into_split();
    let mut rd = BufReader::new(rd);

    expect_code(&mut rd, "220").await;
    send(&mut wr, "EHLO client.local").await;
    expect_code(&mut rd, "250").await;
    expect_code(&mut rd, "250").await;
    expect_code(&mut rd, "250").await;
    send(&mut wr, "MAIL FROM:<bob@example.org>").await;
    expect_code(&mut rd, "250").await;
    send(&mut wr, "RCPT TO:<alice@example.com>").await;
    expect_code(&mut rd, "250").await;
    send(&mut wr, "DATA").await;
    expect_code(&mut rd, "354").await;
    let body = "From: bob@example.org\r\nTo: alice@example.com\r\nSubject: hi\r\n\r\nbody\r\n.line\r\n";
    wr.write_all(body.as_bytes()).await.unwrap();
    wr.write_all(b".\r\n").await.unwrap();
    wr.flush().await.unwrap();
    expect_code(&mut rd, "250").await;
    send(&mut wr, "QUIT").await;
    expect_code(&mut rd, "221").await;

    let listed = storage.list("alice@example.com/INBOX/new").await.unwrap();
    assert_eq!(listed.len(), 1, "want 1 message, got {listed:?}");
    let stored = storage.get(&listed[0]).await.unwrap();
    let stored_str = std::str::from_utf8(&stored).unwrap();
    assert!(stored_str.contains("Subject: hi"));
    // dot-stuffing was undone (".line" -> "line")
    assert!(stored_str.contains("\r\nline\r\n"));
}

async fn send(w: &mut OwnedWriteHalf, line: &str) {
    w.write_all(line.as_bytes()).await.unwrap();
    w.write_all(b"\r\n").await.unwrap();
    w.flush().await.unwrap();
}

async fn expect_code(r: &mut BufReader<OwnedReadHalf>, code: &str) {
    let mut s = String::new();
    let n = r.read_line(&mut s).await.unwrap();
    assert!(n > 0, "eof while waiting for {code}");
    assert!(s.starts_with(code), "expected {code}, got: {s}");
}
