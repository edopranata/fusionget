use crate::db::Db;
use crate::error::{Error, Result};
use crate::filename;
use crate::limiter::Limiter;
use crate::model::{Download, Event, NewDownload, Progress, Segment, Settings, Status};
use crate::transfer::{self, Context, Outcome, Reporter};
use reqwest::{Client, Url};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::broadcast;
use tokio_util::sync::CancellationToken;

/// Mengelola antrean, siklus hidup, dan penyimpanan unduhan.
/// Metodenya harus dipanggil dari dalam runtime Tokio.
#[derive(Clone)]
pub struct Manager {
    inner: Arc<Inner>,
}

struct Inner {
    client: Client,
    limiter: Arc<Limiter>,
    events: broadcast::Sender<Event>,
    db: Mutex<Db>,
    /// Bila butuh keduanya, kunci `running` selalu diambil sebelum `db`.
    running: Mutex<Running>,
}

struct Running {
    jobs: HashMap<i64, Job>,
    settings: Settings,
    closing: bool,
}

#[derive(Clone)]
struct Job {
    cancel: CancellationToken,
    finished: CancellationToken,
}

impl Manager {
    pub fn open(db_path: &Path, default_dir: PathBuf) -> Result<Self> {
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
                limiter: Arc::new(Limiter::new(settings.speed_limit)),
                events: broadcast::channel(1024).0,
                db: Mutex::new(db),
                running: Mutex::new(Running { jobs: HashMap::new(), settings, closing: false }),
            }),
        })
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Event> {
        self.inner.events.subscribe()
    }

    /// Menjalankan antrean yang tersisa dari sesi sebelumnya.
    pub fn start(&self) -> Result<()> {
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

        let mut download = Download {
            id: 0,
            named: custom_name.is_some(),
            file_name: custom_name.map_or_else(|| filename::from_url(&url), |name| filename::sanitize(&name)),
            url: url.into(),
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
        };
        self.db().insert(&mut download)?;
        self.emit(Event::Updated(download.clone()));
        self.pump()?;
        Ok(download)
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
                transfer::remove_if_exists(&d.part_path())?;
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
            let running = self.running();
            if running.jobs.contains_key(&id) {
                return Err(Error::Busy);
            }
            let mut db = self.db();
            let d = db.get(id)?.ok_or(Error::NotFound)?;
            if d.status == Status::Completed {
                if delete_file {
                    transfer::remove_if_exists(&d.path())?;
                }
            } else if d.prepared {
                transfer::remove_if_exists(&d.part_path())?;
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
            let mut download = {
                let mut db = self.db();
                let Some(mut download) = db.next_queued()? else { break };
                download.status = Status::Downloading;
                download.error = None;
                db.save(&download)?;
                download
            };
            let job = Job { cancel: CancellationToken::new(), finished: CancellationToken::new() };
            running.jobs.insert(download.id, job.clone());
            self.emit(Event::Updated(download.clone()));

            let manager = self.clone();
            let ctx = Arc::new(Context {
                client: self.inner.client.clone(),
                limiter: self.inner.limiter.clone(),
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
