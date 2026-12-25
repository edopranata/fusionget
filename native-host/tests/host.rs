//! Menjalankan binary host seperti yang dilakukan browser.
#![cfg(unix)]

use fusionget_ipc::{read, write, Reply, Request};
use std::os::unix::net::UnixListener;
use std::path::Path;
use std::process::{Command, Stdio};

fn ask(home: &Path, message: serde_json::Value) -> Reply {
    let mut host = Command::new(env!("CARGO_BIN_EXE_fusionget-host"))
        .env("HOME", home)
        .env_remove("XDG_DATA_HOME")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    write(host.stdin.take().unwrap(), &message).unwrap();
    let reply = read(host.stdout.take().unwrap()).unwrap().unwrap();
    assert!(host.wait().unwrap().success());
    reply
}

#[test]
fn relays_requests_and_reports_closed_app() {
    // Path Unix socket dibatasi sekitar 100 byte, jadi pakai folder sementara yang pendek.
    let home = tempfile::tempdir_in("/tmp").unwrap();
    let data = if cfg!(target_os = "macos") { "Library/Application Support" } else { ".local/share" };
    let data = home.path().join(data).join(fusionget_ipc::APP_ID);
    std::fs::create_dir_all(&data).unwrap();

    let add = serde_json::json!({ "type": "add", "url": "https://example.com/a", "cookies": "a=b" });
    let code = |message| ask(home.path(), message).code.unwrap();
    assert_eq!(code(serde_json::json!({ "type": "ping" })), "appClosed");
    assert_eq!(code(add.clone()), "appMoved");
    assert_eq!(code(serde_json::json!({ "type": "lain" })), "invalidMessage");

    let listener = UnixListener::bind(data.join("ipc.sock")).unwrap();
    let app = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let request = read::<Request>(&stream).unwrap().unwrap();
        write(&stream, &Reply::success()).unwrap();
        request
    });
    assert_eq!(ask(home.path(), add), Reply::success());
    let Request::Add(received) = app.join().unwrap() else { panic!("jenis pesan salah") };
    assert_eq!(received.url, "https://example.com/a");
    assert_eq!(received.cookies.as_deref(), Some("a=b"));
}
