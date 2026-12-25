use crate::db::Db;
use crate::error::{Error, Result};
use crate::filename;
use crate::limiter::Limiter;
use crate::manifest;
use crate::model::{BrowserDownload, Download, Event, Inspection, Kind, NewDownload, Progress, Segment, Settings, Status};
use crate::probe::{self, Fetcher};
use crate::transfer::{self, Context, Outcome, Reporter};
use reqwest::header::{self, HeaderMap, HeaderValue};
use reqwest::{Client, Url};
use std::collections::HashMap;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::broadcast;
use tokio_util::sync::CancellationToken;

/// Browser menahan unduhannya selama pemeriksaan ini.
const BROWSER_PROBE_TIMEOUT: Duration = Duration::from_secs(8);

/// Mengelola antrean, siklus hidup, dan penyimpanan unduhan.
/// Metodenya harus dipanggil dari dalam runtime Tokio.
#[derive(Clone)]
pub struct Manager {
    inner: Arc<Inner>,
}

struct Inner {
    client: Client,
    ffmpeg: PathBuf,
    limiter: Arc<Limiter>,
    events: broadcast::Sender<Event>,
    db: Mutex<Db>,
    /// Bila butuh keduanya, kunci `running` selalu diambil sebelum `db`.
    running: Mutex<Running>,
}

struct Running {
    jobs: HashMap<i64, Job>,
    settings: Settings,
    /// Cookie per unduhan. Tidak pernah ditulis ke disk.
    cookies: HashMap<i64, String>,
    closing: bool,
}

#[derive(Clone)]
struct Job {
    cancel: CancellationToken,
    finished: CancellationToken,
}

impl Manager {
    pub fn open(db_path: &Path, default_dir: PathBuf, ffmpeg: PathBuf) -> Result<Self> {
        let db = Db::open(db_path)?;
        let settings = db.settings()?.unwrap_or(Settings {
            dir: default_dir,
            connections: 8,
            max_active: 3,
            speed_limit: 0,
        });
        let client = Client::builder()
            .user_agent(concat!("FusionGet/", env!("CARGO_PKG_VERSION")))
            // HTTP/2 menggabungkan semua segmen ke satu koneksi TCP, sehingga
            // unduhan multi-koneksi hanya efektif dengan HTTP/1.1.
            .http1_only()
            .connect_timeout(Duration::from_secs(15))
            .read_timeout(Duration::from_secs(30))
            .build()?;
        Ok(Self {
            inner: Arc::new(Inner {
                client,
                ffmpeg,
                limiter: Arc::new(Limiter::new(settings.speed_limit)),
                events: broadcast::channel(1024).0,
                db: Mutex::new(db),
                running: Mutex::new(Running {
                    jobs: HashMap::new(),
                    settings,
                    cookies: HashMap::new(),
                    closing: false,
                }),
            }),
        })
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Event> {
        self.inner.events.subscribe()
    }

    /// Menjalankan antrean yang tersisa dari sesi sebelumnya atau setelah `shutdown`.
    pub fn start(&self) -> Result<()> {
        self.running().closing = false;
        self.pump()
    }

    pub fn list(&self) -> Result<Vec<Download>> {
        self.db().list()
    }

    pub fn get(&self, id: i64) -> Result<Download> {
        self.db().get(id)?.ok_or(Error::NotFound)
    }

    pub fn settings(&self) -> Settings {
        self.running().settings.clone()
    }

    pub fn update_settings(&self, settings: Settings) -> Result<()> {
        check_dir(&settings.dir)?;
        check_connections(settings.connections)?;
        if !(1..=10).contains(&settings.max_active) {
            return Err(Error::InvalidInput("Unduhan bersamaan harus antara 1 dan 10".into()));
        }
        {
            let mut running = self.running();
            self.db().save_settings(&settings)?;
            self.inner.limiter.set_rate(settings.speed_limit);
            running.settings = settings;
        }
        self.pump()
    }

    pub fn add(&self, new: NewDownload) -> Result<Download> {
        let download = self.build(new, None)?;
        self.insert(download, None)
    }

    /// Mengambil alih unduhan dari browser. Server diperiksa lebih dulu, sehingga
    /// bila gagal browser masih bisa mengunduhnya sendiri.
    pub async fn add_from_browser(&self, request: BrowserDownload) -> Result<Download> {
        let (size, mime) = (request.size, request.mime.clone());
        let (download, cookies) = self.build_from_browser(request)?;
        let fetcher = self.fetcher(&download, cookies.as_deref())?;
        if download.kind == Kind::File {
            let found = in_time(probe::probe(&fetcher, &download.url)).await?;
            let other_size = matches!((size, found.total), (Some(a), Some(b)) if a != b);
            // Biasanya halaman login atau galat, bukan file yang diminta.
            let unexpected_page = found.is_html && !mime.as_deref().is_some_and(probe::is_html);
            if other_size || unexpected_page {
                return Err(Error::BrowserMismatch);
            }
        } else {
            in_time(manifest::load(&fetcher, &download.url, download.kind, download.height)).await?;
        }

        let existing = self.db().unfinished(&download.url, download.height)?;
        let Some(existing) = existing else {
            return self.insert(download, cookies);
        };
        // Klik ulang di browser memperbarui sesi login unduhan yang sama.
        if matches!(existing.status, Status::Paused | Status::Failed) {
            self.edit(existing.id, |d| {
                d.referrer = download.referrer;
                d.user_agent = download.user_agent;
                d.needs_cookies = download.needs_cookies;
                Ok(())
            })?;
            if let Some(cookies) = cookies {
                self.running().cookies.insert(existing.id, cookies);
            }
            self.resume(existing.id).await?;
        }
        self.get(existing.id)
    }

    /// Membaca durasi dan pilihan kualitas sebuah stream tanpa mengunduhnya.
    pub async fn inspect(&self, request: BrowserDownload) -> Result<Inspection> {
        let (download, cookies) = self.build_from_browser(request)?;
        let fetcher = self.fetcher(&download, cookies.as_deref())?;
        let (inspection, _) = in_time(manifest::load(&fetcher, &download.url, download.kind, None)).await?;
        Ok(inspection)
    }

    fn build_from_browser(&self, request: BrowserDownload) -> Result<(Download, Option<String>)> {
        let new = NewDownload {
            url: request.url,
            dir: None,
            file_name: request.file_name,
            connections: None,
            paused: false,
        };
        let mut download = self.build(new, Some(request.kind))?;
        let cookies = request.cookies.filter(|cookies| !cookies.is_empty());
        download.referrer = request.referrer.filter(|referrer| !referrer.is_empty());
        download.user_agent = request.user_agent;
        download.needs_cookies = cookies.is_some();
        download.height = request.height;
        Ok((download, cookies))
    }

    fn build(&self, new: NewDownload, kind: Option<Kind>) -> Result<Download> {
        let url = Url::parse(new.url.trim()).map_err(|_| Error::InvalidUrl)?;
        if !matches!(url.scheme(), "http" | "https") || !url.has_host() {
            return Err(Error::InvalidUrl);
        }
        let settings = self.settings();
        let dir = new.dir.unwrap_or(settings.dir);
        check_dir(&dir)?;
        let connections = new.connections.unwrap_or(settings.connections);
        check_connections(connections)?;
        let custom_name = new.file_name.filter(|name| !name.trim().is_empty());

        let kind = kind.unwrap_or_else(|| Kind::from_path(url.path()));
        let url_name = || {
            let name = filename::from_url(&url);
            // `film.m3u8` akan menjadi `film.mp4`; ekstensinya menyusul dari isi stream.
            match name.rsplit_once('.') {
                Some((stem, _)) if kind != Kind::File => stem.to_owned(),
                _ => name,
            }
        };
        Ok(Download {
            id: 0,
            kind,
            height: None,
            parts_done: 0,
            parts_total: 0,
            named: custom_name.is_some(),
            file_name: custom_name.map_or_else(url_name, |name| filename::sanitize(&name)),
            url: url.to_string(),
            dir,
            total: None,
            downloaded: 0,
            status: if new.paused { Status::Paused } else { Status::Queued },
            error: None,
            resumable: false,
            connections,
            created_at: now(),
            completed_at: None,
            segments: Vec::new(),
            etag: None,
            last_modified: None,
            prepared: false,
            referrer: None,
            user_agent: None,
            needs_cookies: false,
        })
    }

    fn insert(&self, mut download: Download, cookies: Option<String>) -> Result<Download> {
        {
            // Kunci `running` menahan antrean sampai cookie-nya tersedia.
            let mut running = self.running();
            self.db().insert(&mut download)?;
            if let Some(cookies) = cookies {
                running.cookies.insert(download.id, cookies);
            }
        }
        self.emit(Event::Updated(download.clone()));
        self.pump()?;
        Ok(download)
    }

    fn fetcher(&self, d: &Download, cookies: Option<&str>) -> Result<Fetcher> {
        let mut headers = HeaderMap::new();
        for (name, value) in [
            (header::REFERER, d.referrer.as_deref()),
            (header::USER_AGENT, d.user_agent.as_deref()),
        ] {
            let Some(value) = value else { continue };
            headers.insert(name, header_value(value)?);
        }
        let cookies = match cookies {
            Some(cookies) => {
                let mut value = header_value(cookies)?;
                value.set_sensitive(true);
                Some((Url::parse(&d.url).map_err(|_| Error::InvalidUrl)?.origin(), value))
            }
            None => None,
        };
        Ok(Fetcher { client: self.inner.client.clone(), headers, cookies })
    }

    pub async fn pause(&self, id: i64) -> Result<()> {
        self.halt(id).await;
        self.edit(id, |d| {
            if d.status == Status::Queued {
                d.status = Status::Paused;
            }
            Ok(())
        })
    }

    pub async fn resume(&self, id: i64) -> Result<()> {
        if self.wait_if_stopping(id).await {
            return Ok(());
        }
        self.edit(id, |d| {
            if matches!(d.status, Status::Paused | Status::Failed) {
                d.status = Status::Queued;
                d.error = None;
            }
            Ok(())
        })?;
        self.pump()
    }

    /// Membuang data sementara lalu mengunduh ulang dari awal.
    /// File yang sudah selesai tidak disentuh.
    pub async fn restart(&self, id: i64) -> Result<()> {
        self.halt(id).await;
        self.edit(id, |d| {
            if d.prepared && d.status != Status::Completed {
                transfer::discard_part(d)?;
            }
            d.reset_progress();
            d.status = Status::Queued;
            Ok(())
        })?;
        self.pump()
    }

    /// Menghapus dari daftar. File yang sudah selesai hanya dihapus bila `delete_file`.
    pub async fn remove(&self, id: i64, delete_file: bool) -> Result<()> {
        self.halt(id).await;
        {
            let mut running = self.running();
            if running.jobs.contains_key(&id) {
                return Err(Error::Busy);
            }
            running.cookies.remove(&id);
            let mut db = self.db();
            let d = db.get(id)?.ok_or(Error::NotFound)?;
            if d.status == Status::Completed {
                if delete_file {
                    transfer::remove_if_exists(&d.path())?;
                }
            } else if d.prepared {
                transfer::discard_part(&d)?;
            }
            db.delete(id)?;
        }
        self.emit(Event::Removed(id));
        self.pump()
    }

    pub async fn pause_all(&self) -> Result<()> {
        // Antrean dijeda lebih dulu supaya tidak mengisi slot yang baru kosong.
        for wanted in [Status::Queued, Status::Downloading] {
            let ids: Vec<i64> = self.list()?.iter().filter(|d| d.status == wanted).map(|d| d.id).collect();
            for id in &ids {
                if let Some(job) = self.running().jobs.get(id) {
                    job.cancel.cancel();
                }
            }
            for id in ids {
                self.pause(id).await?;
            }
        }
        Ok(())
    }

    pub async fn resume_all(&self) -> Result<()> {
        for d in self.list()?.iter().rev().filter(|d| d.status == Status::Paused) {
            self.resume(d.id).await?;
        }
        Ok(())
    }

    /// Menyimpan posisi semua unduhan aktif; dilanjutkan otomatis saat dibuka lagi.
    pub async fn shutdown(&self) {
        let jobs: Vec<Job> = {
            let mut running = self.running();
            running.closing = true;
            running.jobs.values().cloned().collect()
        };
        jobs.iter().for_each(|job| job.cancel.cancel());
        for job in jobs {
            job.finished.cancelled().await;
        }
    }

    async fn halt(&self, id: i64) {
        let job = self.running().jobs.get(&id).cloned();
        if let Some(job) = job {
            job.cancel.cancel();
            job.finished.cancelled().await;
        }
    }

    /// `true` bila unduhan masih berjalan normal sehingga tidak perlu dilanjutkan.
    async fn wait_if_stopping(&self, id: i64) -> bool {
        let job = self.running().jobs.get(&id).cloned();
        match job {
            Some(job) if job.cancel.is_cancelled() => {
                job.finished.cancelled().await;
                false
            }
            Some(_) => true,
            None => false,
        }
    }

    /// Mengubah unduhan yang tidak sedang berjalan.
    fn edit(&self, id: i64, change: impl FnOnce(&mut Download) -> Result<()>) -> Result<()> {
        let download = {
            let running = self.running();
            if running.jobs.contains_key(&id) {
                return Err(Error::Busy);
            }
            let mut db = self.db();
            let mut download = db.get(id)?.ok_or(Error::NotFound)?;
            change(&mut download)?;
            db.save(&download)?;
            download
        };
        self.emit(Event::Updated(download));
        Ok(())
    }

    /// Mengisi slot kosong dengan unduhan dari antrean.
    fn pump(&self) -> Result<()> {
        let mut running = self.running();
        while !running.closing && running.jobs.len() < running.settings.max_active as usize {
            let cookies = &running.cookies;
            let (mut download, fetcher) = {
                let mut db = self.db();
                let Some(mut download) = db.next_queued()? else { break };
                download.status = Status::Downloading;
                download.error = None;
                let fetcher = match cookies.get(&download.id) {
                    None if download.needs_cookies => Err(Error::SessionLost),
                    cookies => self.fetcher(&download, cookies.map(String::as_str)),
                };
                if let Err(error) = &fetcher {
                    download.status = Status::Failed;
                    download.error = Some(error.to_string());
                }
                db.save(&download)?;
                (download, fetcher)
            };
            let Ok(fetcher) = fetcher else {
                self.emit(Event::Updated(download));
                continue;
            };
            let job = Job { cancel: CancellationToken::new(), finished: CancellationToken::new() };
            running.jobs.insert(download.id, job.clone());
            self.emit(Event::Updated(download.clone()));

            let manager = self.clone();
            let ctx = Arc::new(Context {
                fetcher,
                limiter: self.inner.limiter.clone(),
                ffmpeg: self.inner.ffmpeg.clone(),
                cancel: job.cancel.clone(),
            });
            tokio::spawn(async move {
                let result = transfer::run(ctx, &mut download, &manager).await;
                manager.finish(download, result, &job);
            });
        }
        Ok(())
    }

    fn finish(&self, mut d: Download, result: Result<Outcome>, job: &Job) {
        {
            let mut running = self.running();
            match result {
                Ok(Outcome::Completed) => {
                    d.status = Status::Completed;
                    d.completed_at = Some(now());
                }
                Ok(Outcome::Cancelled) if running.closing => d.status = Status::Queued,
                Ok(Outcome::Cancelled) => d.status = Status::Paused,
                Err(e) => {
                    d.status = Status::Failed;
                    d.error = Some(e.to_string());
                }
            }
            if let Err(e) = self.db().save(&d) {
                eprintln!("gagal menyimpan status unduhan {}: {e}", d.id);
            }
            running.jobs.remove(&d.id);
        }
        self.emit(Event::Updated(d));
        job.finished.cancel();
        if let Err(e) = self.pump() {
            eprintln!("gagal menjalankan antrean: {e}");
        }
    }

    fn emit(&self, event: Event) {
        // Gagal hanya berarti belum ada yang mendengarkan.
        let _ = self.inner.events.send(event);
    }

    fn db(&self) -> MutexGuard<'_, Db> {
        self.inner.db.lock().unwrap()
    }

    fn running(&self) -> MutexGuard<'_, Running> {
        self.inner.running.lock().unwrap()
    }
}

impl Reporter for Manager {
    fn updated(&self, download: &Download) -> Result<()> {
        self.db().save(download)?;
        self.emit(Event::Updated(download.clone()));
        Ok(())
    }

    fn progress(&self, progress: Progress) {
        self.emit(Event::Progress(progress));
    }

    fn checkpoint(&self, id: i64, downloaded: u64, segments: &[Segment]) -> Result<()> {
        self.db().save_progress(id, downloaded, segments)
    }
}

/// Browser menunggu jawaban, jadi pemeriksaan dibatasi waktunya.
async fn in_time<T>(work: impl Future<Output = Result<T>>) -> Result<T> {
    tokio::time::timeout(BROWSER_PROBE_TIMEOUT, work).await.map_err(|_| Error::Timeout)?
}

fn header_value(value: &str) -> Result<HeaderValue> {
    HeaderValue::from_bytes(value.as_bytes()).map_err(|_| Error::InvalidInput("Header dari browser tidak valid".into()))
}

fn check_dir(dir: &Path) -> Result<()> {
    if dir.is_absolute() {
        return Ok(());
    }
    Err(Error::InvalidInput("Folder tujuan harus berupa path lengkap".into()))
}

fn check_connections(connections: u32) -> Result<()> {
    if (1..=32).contains(&connections) {
        return Ok(());
    }
    Err(Error::InvalidInput("Jumlah koneksi harus antara 1 dan 32".into()))
}

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}
