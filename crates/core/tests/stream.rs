//! Mengunduh stream sungguhan dari server lokal dan memeriksa hasil gabungannya.
//! Membutuhkan FFmpeg bawaan: `npm run ffmpeg`.

use fusionget_core::{BrowserDownload, Download, Kind, Manager, NewDownload, Status};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

fn ffmpeg() -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src-tauri/binaries");
    std::fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .find(|path| path.file_name().unwrap().to_string_lossy().starts_with("fusionget-ffmpeg-"))
        .expect("jalankan `npm run ffmpeg` lebih dulu")
        .canonicalize()
        .unwrap()
}

/// Server file statis yang mendukung Range dan mencatat setiap permintaan.
struct Server {
    origin: String,
    log: Mutex<Vec<(String, Option<String>)>>,
    delay_ms: AtomicU64,
    /// Path dan isi tambahan di luar folder media.
    extra: Vec<(String, String)>,
}

impl Server {
    async fn start(extra: Vec<(String, String)>) -> Arc<Self> {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let server = Arc::new(Self {
            origin: format!("http://{}", listener.local_addr().unwrap()),
            log: Default::default(),
            delay_ms: 0.into(),
            extra,
        });
        let shared = server.clone();
        tokio::spawn(async move {
            loop {
                let (socket, _) = listener.accept().await.unwrap();
                let server = shared.clone();
                tokio::spawn(async move { server.handle(socket).await });
            }
        });
        server
    }

    async fn handle(&self, mut socket: TcpStream) {
        let mut request = Vec::new();
        while !request.ends_with(b"\r\n\r\n") {
            let Ok(byte) = socket.read_u8().await else { return };
            request.push(byte);
        }
        let request = String::from_utf8_lossy(&request).into_owned();
        let header = |name: &str| {
            request.lines().find_map(|l| l.to_lowercase().starts_with(name).then(|| l[name.len()..].trim().to_owned()))
        };
        let path = request.split_whitespace().nth(1).unwrap().to_owned();
        self.log.lock().unwrap().push((path.clone(), header("cookie:")));
        tokio::time::sleep(Duration::from_millis(self.delay_ms.load(SeqCst))).await;

        let media = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/media").join(&path[1..]);
        let extra = self.extra.iter().find(|(p, _)| *p == path).map(|(_, body)| body.clone().into_bytes());
        let response = match extra.or_else(|| std::fs::read(media).ok()) {
            None => b"HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\nconnection: close\r\n\r\n".to_vec(),
            Some(body) => {
                let total = body.len();
                let range = header("range:").and_then(|r| {
                    let (a, b) = r.strip_prefix("bytes=")?.split_once('-')?;
                    Some((a.parse::<usize>().ok()?, b.parse::<usize>().ok()?.min(total - 1)))
                });
                let (head, body) = match range {
                    Some((a, b)) => {
                        (format!("HTTP/1.1 206 Partial\r\ncontent-range: bytes {a}-{b}/{total}\r\n"), &body[a..=b])
                    }
                    None => ("HTTP/1.1 200 OK\r\n".to_owned(), &body[..]),
                };
                let mut out = format!("{head}content-length: {}\r\nconnection: close\r\n\r\n", body.len()).into_bytes();
                out.extend(body);
                out
            }
        };
        let _ = socket.write_all(&response).await;
    }

    fn requested(&self) -> Vec<String> {
        self.log.lock().unwrap().iter().map(|(path, _)| path.clone()).collect()
    }
}

fn open(dir: &TempDir) -> Manager {
    Manager::open(&dir.path().join("db.sqlite"), dir.path().join("hasil & 'uji'"), ffmpeg()).unwrap()
}

fn request(url: String, kind: Kind, height: Option<u32>, cookies: Option<&str>) -> BrowserDownload {
    BrowserDownload {
        url,
        file_name: Some("Judul: video 1.5".into()),
        referrer: None,
        user_agent: None,
        cookies: cookies.map(Into::into),
        size: None,
        mime: None,
        kind,
        height,
    }
}

async fn wait_status(manager: &Manager, id: i64, status: Status) -> Download {
    let started = Instant::now();
    loop {
        let d = manager.get(id).unwrap();
        if d.status == status {
            return d;
        }
        assert!(d.status != Status::Failed, "{:?}", d.error);
        assert!(started.elapsed() < Duration::from_secs(20), "terlalu lama: {d:?}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Membaca keterangan media dari pesan FFmpeg.
fn assert_playable(d: &Download, size: &str) {
    let output = Command::new(ffmpeg()).arg("-i").arg(d.path()).output().unwrap();
    let info = String::from_utf8_lossy(&output.stderr);
    assert!(info.contains("Duration: 00:00:06") || info.contains("Duration: 00:00:05.9"), "{info}");
    assert_eq!(info.matches("Stream #0:").count(), 2, "{info}");
    assert!(info.contains("Video: h264") && info.contains(size) && info.contains("Audio: aac"), "{info}");
    assert!(!d.part_path().exists());
    assert_eq!(d.total, Some(std::fs::metadata(d.path()).unwrap().len()));
}

#[tokio::test(flavor = "multi_thread")]
async fn downloads_every_stream_type() {
    let dir = tempfile::tempdir().unwrap();
    let server = Server::start(vec![]).await;
    let manager = open(&dir);
    for (path, kind, height, size) in [
        ("aes/video.m3u8", Kind::Hls, None, "320x180"),
        ("hls/master.m3u8", Kind::Hls, None, "320x180"),
        ("hls/master.m3u8", Kind::Hls, Some(100), "160x90"),
        ("dash/manifest.mpd", Kind::Dash, None, "320x180"),
        ("dash/manifest.mpd", Kind::Dash, Some(90), "160x90"),
        ("list/manifest.mpd", Kind::Dash, None, "320x180"),
    ] {
        let url = format!("{}/{path}", server.origin);
        let id = manager.add_from_browser(request(url, kind, height, None)).await.unwrap().id;
        let d = wait_status(&manager, id, Status::Completed).await;
        assert!(d.file_name.starts_with("Judul_ video 1.5") && d.file_name.ends_with(".mp4"), "{}", d.file_name);
        assert_playable(&d, size);
    }
    // URL yang ditempel langsung di aplikasi juga dikenali.
    let url = format!("{}/aes/video.m3u8", server.origin);
    let new = NewDownload { url, dir: None, file_name: None, connections: None, paused: false };
    let d = manager.add(new).unwrap();
    let d = wait_status(&manager, d.id, Status::Completed).await;
    assert_eq!(d.file_name, "video.mp4");
}

#[tokio::test(flavor = "multi_thread")]
async fn inspects_qualities() {
    let dir = tempfile::tempdir().unwrap();
    let server = Server::start(vec![]).await;
    let manager = open(&dir);
    for (path, kind, children) in [("hls/master.m3u8", Kind::Hls, 3), ("dash/manifest.mpd", Kind::Dash, 0)] {
        let found = manager.inspect(request(format!("{}/{path}", server.origin), kind, None, None)).await.unwrap();
        let heights: Vec<_> = found.qualities.iter().map(|q| q.height).collect();
        assert_eq!(heights, [Some(180), Some(90)]);
        assert!((5.9..6.2).contains(&found.duration.unwrap()));
        assert_eq!(found.children.len(), children);
    }
    assert!(manager.list().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn resumes_without_fetching_finished_parts() {
    let dir = tempfile::tempdir().unwrap();
    let server = Server::start(vec![]).await;
    let manager = open(&dir);
    manager.update_settings(fusionget_core::Settings { connections: 1, ..manager.settings() }).unwrap();
    server.delay_ms.store(150, SeqCst);
    let url = format!("{}/hls/master.m3u8", server.origin);
    let id = manager.add_from_browser(request(url, Kind::Hls, None, None)).await.unwrap().id;
    while manager.get(id).unwrap().parts_total == 0 {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    tokio::time::sleep(Duration::from_millis(500)).await;
    manager.shutdown().await;
    let paused = manager.get(id).unwrap();
    assert!(paused.parts_done > 0 && paused.parts_done < paused.parts_total, "{paused:?}");
    drop(manager);

    server.delay_ms.store(0, SeqCst);
    server.log.lock().unwrap().clear();
    let manager = open(&dir);
    manager.start().unwrap();
    assert_playable(&wait_status(&manager, id, Status::Completed).await, "320x180");
    let parts = server.requested().iter().filter(|path| !path.ends_with(".m3u8")).count();
    assert_eq!(parts as u32, paused.parts_total - paused.parts_done);

    // Menghapus unduhan yang belum selesai ikut membuang foldernya.
    server.delay_ms.store(150, SeqCst);
    let url = format!("{}/dash/manifest.mpd", server.origin);
    let id = manager.add_from_browser(request(url, Kind::Dash, None, None)).await.unwrap().id;
    while manager.get(id).unwrap().parts_total == 0 {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let part = manager.get(id).unwrap().part_path();
    assert!(part.is_dir());
    manager.remove(id, false).await.unwrap();
    assert!(!part.exists());
}

/// Daftar putar yang memecah satu file menjadi potongan 75 byte.
fn sliced(file: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/media/list").join(file);
    let size = std::fs::metadata(path).unwrap().len();
    let mut list = "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-TARGETDURATION:1\n#EXT-X-PLAYLIST-TYPE:VOD\n".to_owned();
    for start in (0..size).step_by(75) {
        list += &format!("#EXTINF:0.01,\n#EXT-X-BYTERANGE:{}@{start}\n{file}\n", 75.min(size - start));
    }
    list + "#EXT-X-ENDLIST\n"
}

/// FFmpeg yang hanya boleh membuka 64 file, seperti batas bawaan sistem yang jauh lebih kecil
/// daripada jumlah potongan video panjang.
#[cfg(unix)]
fn limited_ffmpeg(dir: &TempDir) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let path = dir.path().join("ffmpeg-terbatas");
    std::fs::write(&path, format!("#!/bin/sh\nulimit -n 64\nexec '{}' \"$@\"\n", ffmpeg().display())).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

#[cfg(windows)]
fn limited_ffmpeg(_: &TempDir) -> PathBuf {
    ffmpeg()
}

#[tokio::test(flavor = "multi_thread")]
async fn merges_hundreds_of_parts_and_retries_without_fetching_again() {
    let dir = tempfile::tempdir().unwrap();
    let master = "#EXTM3U\n#EXT-X-VERSION:7\n\
        #EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"a\",NAME=\"a\",DEFAULT=YES,URI=\"audio.m3u8\"\n\
        #EXT-X-STREAM-INF:BANDWIDTH=66560,RESOLUTION=320x180,CODECS=\"avc1.640015,mp4a.40.2\",AUDIO=\"a\"\nvideo.m3u8\n";
    let server = Server::start(vec![
        ("/list/master.m3u8".into(), master.into()),
        ("/list/video.m3u8".into(), sliced("manifest-stream0.mp4")),
        ("/list/audio.m3u8".into(), sliced("manifest-stream1.mp4")),
    ])
    .await;
    let open = |ffmpeg| Manager::open(&dir.path().join("db.sqlite"), dir.path().join("hasil"), ffmpeg).unwrap();

    // File ini ada tetapi bukan program, jadi penggabungan gagal setelah semua bagian terunduh.
    let manager = open(Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml"));
    let url = format!("{}/list/master.m3u8", server.origin);
    let id = manager.add_from_browser(request(url, Kind::Hls, None, None)).await.unwrap().id;
    let started = Instant::now();
    while manager.get(id).unwrap().status != Status::Failed {
        assert!(started.elapsed() < Duration::from_secs(60), "{:?}", manager.get(id));
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let failed = manager.get(id).unwrap();
    assert!(failed.parts_total > 800 && failed.parts_done == failed.parts_total, "{failed:?}");
    manager.shutdown().await;
    drop(manager);

    server.log.lock().unwrap().clear();
    let manager = open(limited_ffmpeg(&dir));
    manager.resume(id).await.unwrap();
    assert_playable(&wait_status(&manager, id, Status::Completed).await, "320x180");
    assert!(server.requested().iter().all(|path| path.ends_with(".m3u8")), "{:?}", server.requested());
}

#[tokio::test(flavor = "multi_thread")]
async fn sends_cookies_only_to_the_manifest_server() {
    let dir = tempfile::tempdir().unwrap();
    let cdn = Server::start(vec![]).await;
    let playlist = (0..3).map(|i| format!("#EXTINF:2,\n{}/aes/{i}.ts\n", cdn.origin)).collect::<String>();
    let playlist = format!(
        "#EXTM3U\n#EXT-X-TARGETDURATION:2\n#EXT-X-KEY:METHOD=AES-128,URI=\"/aes/key.bin\",IV=0x0\n{playlist}#EXT-X-ENDLIST\n"
    );
    let site = Server::start(vec![("/main.m3u8".into(), playlist)]).await;
    let manager = open(&dir);
    let url = format!("{}/main.m3u8", site.origin);
    let id = manager.add_from_browser(request(url, Kind::Hls, None, Some("sesi=1"))).await.unwrap().id;
    assert_playable(&wait_status(&manager, id, Status::Completed).await, "320x180");
    assert!(site.log.lock().unwrap().iter().all(|(_, cookie)| cookie.as_deref() == Some("sesi=1")));
    let cdn = cdn.log.lock().unwrap();
    assert_eq!(cdn.len(), 3);
    assert!(cdn.iter().all(|(_, cookie)| cookie.is_none()));
}
