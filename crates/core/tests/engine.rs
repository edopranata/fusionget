//! Menguji engine terhadap server HTTP lokal yang bisa dibuat "nakal".

use fusionget_core::{BrowserDownload, Download, Event, Failure, Kind, Manager, NewDownload, Settings, Status};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

const MB: usize = 1024 * 1024;

#[derive(Default)]
struct Server {
    size: usize,
    version: AtomicU64,
    no_ranges: bool,
    chunked: bool,
    /// Jeda per 64 KiB.
    delay_ms: AtomicU64,
    /// Putuskan sejumlah respons pertama di tengah jalan.
    drops: AtomicUsize,
    max_connections: Option<usize>,
    open: AtomicUsize,
    peak: AtomicUsize,
    /// Awal setiap rentang yang diminta klien.
    requested: Mutex<Vec<u64>>,
    bodies: Mutex<HashMap<u64, Arc<Vec<u8>>>>,
    gone: AtomicBool,
    /// Tanpa cookie ini server menjawab halaman login.
    cookie: Option<&'static str>,
}

fn content(size: usize, version: u64) -> Vec<u8> {
    let mut x = 0x9E37_79B9_7F4A_7C15 ^ version;
    (0..size)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x as u8
        })
        .collect()
}

impl Server {
    async fn start(self) -> (Arc<Self>, String) {
        let server = Arc::new(self);
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/data.bin", listener.local_addr().unwrap());
        let shared = server.clone();
        tokio::spawn(async move {
            loop {
                let (socket, _) = listener.accept().await.unwrap();
                let server = shared.clone();
                tokio::spawn(async move {
                    let _ = server.handle(socket).await;
                });
            }
        });
        (server, url)
    }

    async fn handle(&self, mut socket: TcpStream) -> std::io::Result<()> {
        let mut request = Vec::new();
        while !request.ends_with(b"\r\n\r\n") {
            request.push(socket.read_u8().await?);
        }
        let request = String::from_utf8_lossy(&request).to_lowercase();
        let find = |name: &str| {
            request.lines().find_map(|l| l.strip_prefix(name).map(|v| v.trim_start_matches(':').trim().to_owned()))
        };
        if self.gone.load(SeqCst) {
            return socket.write_all(b"HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\nconnection: close\r\n\r\n").await;
        }
        if self.cookie.is_some_and(|c| find("cookie").as_deref() != Some(c)) {
            let login = "HTTP/1.1 200 OK\r\ncontent-type: text/html\r\ncontent-length: 5\r\nconnection: close\r\n\r\nlogin";
            return socket.write_all(login.as_bytes()).await;
        }
        let open = self.open.fetch_add(1, SeqCst) + 1;
        let result = if self.max_connections.is_some_and(|max| open > max) {
            socket.write_all(b"HTTP/1.1 503 Busy\r\ncontent-length: 0\r\nconnection: close\r\n\r\n").await
        } else {
            self.peak.fetch_max(open, SeqCst);
            self.respond(&mut socket, find("range"), find("if-range")).await
        };
        self.open.fetch_sub(1, SeqCst);
        result
    }

    /// Dibuat sekali per versi; menghitung ulang tiap permintaan membuat tes bergantung kecepatan CPU.
    fn body(&self, version: u64) -> Arc<Vec<u8>> {
        let mut bodies = self.bodies.lock().unwrap();
        bodies.entry(version).or_insert_with(|| Arc::new(content(self.size, version))).clone()
    }

    async fn respond(&self, socket: &mut TcpStream, range: Option<String>, if_range: Option<String>) -> std::io::Result<()> {
        let version = self.version.load(SeqCst);
        let start = range.as_ref().map(|range| {
            let start = range.strip_prefix("bytes=").unwrap().split_once('-').unwrap().0;
            start.parse::<u64>().unwrap()
        });
        // Dicatat sebelum pekerjaan lain, agar permintaan lama tidak tercatat di sesi berikutnya.
        self.requested.lock().unwrap().extend(start);
        let body = self.body(version);
        let etag = format!("\"v{version}\"");
        let range = range.filter(|_| !self.no_ranges && if_range.is_none_or(|v| v == etag));
        let (mut head, body) = match range {
            Some(range) => {
                let (start, end) = range.strip_prefix("bytes=").unwrap().split_once('-').unwrap();
                let start: usize = start.parse().unwrap();
                let end: usize = end.parse::<usize>().unwrap().min(self.size - 1);
                (
                    format!("HTTP/1.1 206 Partial\r\ncontent-range: bytes {start}-{end}/{}\r\n", self.size),
                    &body[start..=end],
                )
            }
            None => ("HTTP/1.1 200 OK\r\n".to_owned(), &body[..]),
        };
        if !self.chunked {
            head += &format!("content-length: {}\r\n", body.len());
        }
        head += &format!("etag: {etag}\r\nconnection: close\r\n\r\n");
        socket.write_all(head.as_bytes()).await?;
        #[allow(deprecated)]
        let drop_here = body.len() > 200_000
            && self.drops.fetch_update(SeqCst, SeqCst, |n| n.checked_sub(1)).is_ok();
        let body = if drop_here { &body[..body.len() / 2] } else { body };
        for piece in body.chunks(64 * 1024) {
            socket.write_all(piece).await?;
            let delay = self.delay_ms.load(SeqCst);
            if delay > 0 {
                tokio::time::sleep(Duration::from_millis(delay)).await;
            }
        }
        socket.shutdown().await
    }
}

fn open(dir: &TempDir) -> Manager {
    Manager::open(&dir.path().join("db.sqlite"), dir.path().join("out"), "tanpa-ffmpeg".into()).unwrap()
}

fn request(url: &str) -> NewDownload {
    NewDownload { url: url.into(), dir: None, file_name: None, connections: None, paused: false }
}

async fn wait(manager: &Manager, id: i64, what: impl Fn(&Download) -> bool) -> Download {
    let started = Instant::now();
    loop {
        let d = manager.get(id).unwrap();
        if what(&d) {
            return d;
        }
        assert!(started.elapsed() < Duration::from_secs(40), "terlalu lama: {d:?}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Menunggu sampai sejumlah byte benar-benar tertulis, agar tes tidak bergantung waktu.
async fn wait_bytes(manager: &Manager, bytes: usize) {
    let mut events = manager.subscribe();
    let reached = async {
        loop {
            if let Event::Progress(p) = events.recv().await.unwrap() {
                if p.downloaded >= bytes as u64 {
                    return;
                }
            }
        }
    };
    tokio::time::timeout(Duration::from_secs(20), reached).await.expect("tidak ada kemajuan");
}

async fn wait_status(manager: &Manager, id: i64, status: Status) -> Download {
    let d = wait(manager, id, |d| d.status == status || d.status == Status::Failed).await;
    assert_eq!(d.status, status, "{:?}", d.error);
    d
}

fn assert_content(d: &Download, size: usize, version: u64) {
    assert!(std::fs::read(d.path()).unwrap() == content(size, version), "isi file berbeda");
    assert!(!d.part_path().exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn downloads_in_parallel() {
    let dir = tempfile::tempdir().unwrap();
    let (server, url) = Server { size: 20 * MB + 123, delay_ms: 5.into(), ..Default::default() }.start().await;
    let manager = open(&dir);
    let id = manager.add(request(&url)).unwrap().id;
    let d = wait_status(&manager, id, Status::Completed).await;
    assert_content(&d, server.size, 0);
    assert!(server.peak.load(SeqCst) >= 6, "koneksi paralel: {}", server.peak.load(SeqCst));
}

#[tokio::test(flavor = "multi_thread")]
async fn resumes_after_pause_and_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let (server, url) = Server { size: 32 * MB, delay_ms: 60.into(), ..Default::default() }.start().await;
    let manager = open(&dir);
    let id = manager.add(request(&url)).unwrap().id;
    wait_bytes(&manager, 2 * MB).await;
    manager.pause(id).await.unwrap();
    let paused = manager.get(id).unwrap();
    assert_eq!(paused.status, Status::Paused);
    assert!((2 * MB as u64..server.size as u64).contains(&paused.downloaded), "{}", paused.downloaded);

    // Aplikasi ditutup di tengah unduhan, lalu dibuka lagi.
    manager.resume(id).await.unwrap();
    wait_bytes(&manager, paused.downloaded as usize + MB).await;
    manager.shutdown().await;
    let before = manager.get(id).unwrap();
    assert_eq!(before.status, Status::Queued);
    assert!(before.downloaded > paused.downloaded);
    drop(manager);

    server.delay_ms.store(0, SeqCst);
    // Tunggu server selesai dengan koneksi sesi lama sebelum mulai mencatat sesi baru.
    let started = Instant::now();
    while server.open.load(SeqCst) > 0 {
        assert!(started.elapsed() < Duration::from_secs(20), "koneksi lama tidak tertutup");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    tokio::time::sleep(Duration::from_millis(100)).await;
    server.requested.lock().unwrap().clear();
    let manager = open(&dir);
    manager.start().unwrap();
    let d = wait_status(&manager, id, Status::Completed).await;
    assert_content(&d, server.size, 0);
    let requested = server.requested.lock().unwrap().clone();
    for segment in &before.segments {
        assert!(segment.current == segment.end || requested.contains(&segment.current));
        let repeated = requested.iter().find(|&&at| at >= segment.start && at < segment.current);
        assert!(repeated.is_none(), "mengunduh ulang dari {repeated:?} pada {segment:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn survives_dropped_connections() {
    let dir = tempfile::tempdir().unwrap();
    let (server, url) = Server { size: 12 * MB, drops: 6.into(), ..Default::default() }.start().await;
    let manager = open(&dir);
    let id = manager.add(request(&url)).unwrap().id;
    let d = wait_status(&manager, id, Status::Completed).await;
    assert_content(&d, server.size, 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn adapts_to_connection_limit() {
    let dir = tempfile::tempdir().unwrap();
    let (server, url) =
        Server { size: 10 * MB, delay_ms: 5.into(), max_connections: Some(2), ..Default::default() }.start().await;
    let manager = open(&dir);
    let id = manager.add(request(&url)).unwrap().id;
    let d = wait_status(&manager, id, Status::Completed).await;
    assert_content(&d, server.size, 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn works_without_range_or_length() {
    for chunked in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let (server, url) =
            Server { size: 3 * MB, no_ranges: true, chunked, ..Default::default() }.start().await;
        let manager = open(&dir);
        let id = manager.add(request(&url)).unwrap().id;
        let d = wait_status(&manager, id, Status::Completed).await;
        assert!(!d.resumable);
        assert_eq!(d.total, Some(server.size as u64));
        assert_content(&d, server.size, 0);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn refuses_to_mix_changed_file_then_restarts() {
    let dir = tempfile::tempdir().unwrap();
    let (server, url) = Server { size: 16 * MB, delay_ms: 30.into(), ..Default::default() }.start().await;
    let manager = open(&dir);
    let id = manager.add(request(&url)).unwrap().id;
    wait_bytes(&manager, MB).await;
    manager.pause(id).await.unwrap();
    server.version.store(1, SeqCst);
    server.delay_ms.store(0, SeqCst);
    manager.resume(id).await.unwrap();
    let d = wait(&manager, id, |d| d.status == Status::Failed).await;
    assert_eq!(d.error.unwrap().code, "remoteChanged");
    manager.restart(id).await.unwrap();
    let d = wait_status(&manager, id, Status::Completed).await;
    assert_content(&d, server.size, 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn respects_queue_and_speed_limit() {
    let dir = tempfile::tempdir().unwrap();
    let (server, url) = Server { size: 2 * MB, ..Default::default() }.start().await;
    let manager = open(&dir);
    let settings = Settings { max_active: 1, speed_limit: 2 * MB as u64, ..manager.settings() };
    manager.update_settings(settings).unwrap();
    let started = Instant::now();
    let first = manager.add(request(&url)).unwrap().id;
    let second = manager.add(request(&url)).unwrap().id;
    assert_eq!(manager.get(second).unwrap().status, Status::Queued);
    let first = wait_status(&manager, first, Status::Completed).await;
    let second = wait_status(&manager, second, Status::Completed).await;
    assert!(started.elapsed() > Duration::from_millis(1500), "{:?}", started.elapsed());
    assert_ne!(first.path(), second.path());
    assert_content(&second, server.size, 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn reports_missing_file_and_cleans_up() {
    let dir = tempfile::tempdir().unwrap();
    let (server, url) = Server { size: 8 * MB, delay_ms: 30.into(), ..Default::default() }.start().await;
    let manager = open(&dir);
    let id = manager.add(request(&url)).unwrap().id;
    wait_bytes(&manager, 1).await;
    let part = manager.get(id).unwrap().part_path();
    assert!(part.exists());
    manager.remove(id, false).await.unwrap();
    assert!(!part.exists());
    assert!(manager.list().unwrap().is_empty());

    server.gone.store(true, SeqCst);
    let id = manager.add(request(&url)).unwrap().id;
    let d = wait(&manager, id, |d| d.status == Status::Failed).await;
    assert_eq!(d.error, Some(Failure::new("http", Some("404".into()))));
    assert!(manager.add(request("file:///etc/passwd")).is_err());
}

fn from_browser(url: &str, cookies: Option<&str>, size: usize) -> BrowserDownload {
    BrowserDownload {
        url: url.into(),
        file_name: Some("laporan.bin".into()),
        referrer: Some("https://example.com/".into()),
        user_agent: Some("Browser/1.0".into()),
        cookies: cookies.map(Into::into),
        size: Some(size as u64),
        mime: Some("application/octet-stream".into()),
        kind: Kind::File,
        height: None,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn takes_over_authenticated_download_without_storing_cookies() {
    let dir = tempfile::tempdir().unwrap();
    let (server, url) =
        Server { size: 16 * MB, delay_ms: 30.into(), cookie: Some("sesi=rahasia123"), ..Default::default() }.start().await;
    let manager = open(&dir);
    let cookie = Some("sesi=rahasia123");
    let id = manager.add_from_browser(from_browser(&url, cookie, server.size)).await.unwrap().id;
    wait_bytes(&manager, 2 * MB).await;
    manager.shutdown().await;
    drop(manager);
    for entry in std::fs::read_dir(dir.path()).unwrap().flatten().filter(|e| e.path().is_file()) {
        let data = std::fs::read(entry.path()).unwrap();
        assert!(!data.windows(10).any(|w| w == b"rahasia123"), "cookie tersimpan di {:?}", entry.path());
    }

    let manager = open(&dir);
    manager.start().unwrap();
    let lost = wait(&manager, id, |d| d.status == Status::Failed).await;
    assert_eq!(lost.error.unwrap().code, "sessionLost");

    // Klik ulang di browser melanjutkan unduhan yang sama, bukan membuat yang baru.
    server.delay_ms.store(0, SeqCst);
    let again = manager.add_from_browser(from_browser(&url, cookie, server.size)).await.unwrap();
    assert_eq!(again.id, id);
    assert!(again.downloaded >= 2 * MB as u64);
    let d = wait_status(&manager, id, Status::Completed).await;
    assert_eq!(d.file_name, "laporan.bin");
    assert_content(&d, server.size, 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn leaves_download_to_browser_when_server_disagrees() {
    let dir = tempfile::tempdir().unwrap();
    let (server, url) = Server { size: MB, cookie: Some("a=b"), ..Default::default() }.start().await;
    let manager = open(&dir);
    for (cookies, size) in [(None, 5), (Some("a=b"), MB + 1), (Some("a=b\r\nx: y"), MB)] {
        assert!(manager.add_from_browser(from_browser(&url, cookies, size)).await.is_err());
    }
    server.gone.store(true, SeqCst);
    assert!(manager.add_from_browser(from_browser(&url, Some("a=b"), MB)).await.is_err());
    assert!(manager.list().unwrap().is_empty());
}
