//! Mengunduh stream HLS/DASH: tiap potongan menjadi satu file di folder `.part`,
//! lalu digabung FFmpeg tanpa encode ulang.

use crate::error::{Error, Result};
use crate::manifest::{self, Fragment, Plan};
use crate::model::{Download, Progress};
use crate::transfer::{backoff, Context, Outcome, Reporter, MAX_RETRIES, TICK};
use crate::{filename, probe};
use aes::Aes128;
use cbc::cipher::{block_padding::Pkcs7, BlockModeDecrypt, KeyIvInit};
use reqwest::{header, StatusCode, Url};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::Arc;
use std::time::Instant;
use tokio::io::AsyncWriteExt;
use tokio::task::JoinSet;

const PLAN_FILE: &str = "plan";
/// Potongan terenkripsi harus muat di memori.
const MAX_ENCRYPTED: usize = 256 * 1024 * 1024;
const COPY_BUFFER: usize = 1024 * 1024;

pub(crate) async fn run(ctx: Arc<Context>, d: &mut Download, reporter: &impl Reporter) -> Result<Outcome> {
    if !ctx.ffmpeg.is_file() {
        return Err(Error::MissingFfmpeg);
    }
    // Manifes selalu dimuat ulang karena alamat potongannya sering kedaluwarsa.
    let plan = tokio::select! {
        _ = ctx.cancel.cancelled() => return Ok(Outcome::Cancelled),
        plan = load(&ctx, d) => plan?,
    };
    let dir = d.part_path();
    if d.prepared && !dir.is_dir() {
        d.reset_progress();
    }
    if d.prepared {
        if std::fs::read_to_string(dir.join(PLAN_FILE)).ok().as_deref() != Some(&plan.fingerprint()) {
            return Err(Error::RemoteChanged);
        }
    } else {
        prepare(d, &plan)?;
    }
    let dir = d.part_path();

    let mut jobs = Vec::new();
    let mut bytes = 0;
    for (track, fragments) in plan.tracks.iter().enumerate() {
        // Trek yang sudah disatukan (penggabungan sebelumnya terputus) tidak diunduh lagi.
        if let Ok(joined) = std::fs::metadata(dir.join(track_name(track))) {
            bytes += joined.len();
            continue;
        }
        for (index, fragment) in fragments.iter().enumerate() {
            let path = dir.join(fragment_name(track, index));
            match std::fs::metadata(&path) {
                Ok(existing) => bytes += existing.len(),
                Err(_) => jobs.push((fragment.clone(), path)),
            }
        }
    }
    d.parts_total = plan.tracks.iter().map(Vec::len).sum::<usize>() as u32;
    d.parts_done = d.parts_total - jobs.len() as u32;
    d.downloaded = bytes;
    reporter.updated(d)?;

    let workers = (d.connections.max(1) as usize).min(jobs.len());
    let shared = Arc::new(Shared {
        ctx: ctx.clone(),
        jobs,
        next: AtomicUsize::new(0),
        bytes: AtomicU64::new(bytes),
        done: AtomicU32::new(d.parts_done),
        keys: Default::default(),
    });
    let mut tasks = JoinSet::new();
    for _ in 0..workers {
        let shared = shared.clone();
        tasks.spawn(async move { shared.worker().await });
    }
    let result = supervise(&shared, &mut tasks, d, reporter).await;
    tasks.shutdown().await;
    d.downloaded = shared.bytes.load(Relaxed);
    d.parts_done = shared.done.load(Relaxed);
    result?;
    if ctx.cancel.is_cancelled() {
        return Ok(Outcome::Cancelled);
    }

    // UI menampilkan tahap penggabungan saat semua bagian sudah lengkap.
    reporter.updated(d)?;
    let output = dir.join(format!("output.{}", plan.extension));
    tokio::select! {
        _ = ctx.cancel.cancelled() => return Ok(Outcome::Cancelled),
        result = mux(&ctx.ffmpeg, &dir, &plan, &output) => result?,
    }
    let size = std::fs::metadata(&output)?.len();
    d.file_name = filename::publish(&output, &d.dir, &d.file_name)?;
    std::fs::remove_dir_all(&dir)?;
    d.total = Some(size);
    d.downloaded = size;
    Ok(Outcome::Completed)
}

async fn load(ctx: &Context, d: &Download) -> Result<Plan> {
    let mut attempt = 0;
    loop {
        match manifest::load(&ctx.fetcher, &d.url, d.kind, d.height).await {
            Err(e) if e.is_transient() && attempt < 3 => {
                tokio::time::sleep(backoff(attempt, &e)).await;
                attempt += 1;
            }
            result => return result.map(|(_, plan)| plan),
        }
    }
}

fn prepare(d: &mut Download, plan: &Plan) -> Result<()> {
    std::fs::create_dir_all(&d.dir)?;
    let suffix = format!(".{}", plan.extension);
    let stem = d.file_name.strip_suffix(&suffix).unwrap_or(&d.file_name);
    d.file_name = filename::reserve(&d.dir, &format!("{stem}{suffix}"), |path| std::fs::create_dir(path))?;
    d.prepared = true;
    d.named = true;
    std::fs::write(d.part_path().join(PLAN_FILE), plan.fingerprint())?;
    Ok(())
}

fn track_name(track: usize) -> String {
    format!("{track}.track")
}

fn fragment_name(track: usize, index: usize) -> String {
    format!("{track}-{index:06}")
}

struct Shared {
    ctx: Arc<Context>,
    jobs: Vec<(Fragment, PathBuf)>,
    next: AtomicUsize,
    bytes: AtomicU64,
    done: AtomicU32,
    keys: tokio::sync::Mutex<HashMap<Url, [u8; 16]>>,
}

async fn supervise(
    shared: &Shared,
    tasks: &mut JoinSet<Result<()>>,
    d: &Download,
    reporter: &impl Reporter,
) -> Result<()> {
    let mut tick = tokio::time::interval(TICK);
    let mut last = (Instant::now(), shared.bytes.load(Relaxed));
    let mut speed = 0.0;
    loop {
        tokio::select! {
            joined = tasks.join_next() => match joined {
                Some(joined) => joined.map_err(std::io::Error::other)??,
                None => return Ok(()),
            },
            _ = shared.ctx.cancel.cancelled() => return Ok(()),
            _ = tick.tick() => {
                let (downloaded, done) = (shared.bytes.load(Relaxed), shared.done.load(Relaxed));
                let elapsed = last.0.elapsed().as_secs_f64();
                if elapsed > 0.05 {
                    let current = downloaded.saturating_sub(last.1) as f64 / elapsed;
                    speed = if speed == 0.0 { current } else { speed * 0.8 + current * 0.2 };
                    last = (Instant::now(), downloaded);
                }
                // Ukuran total tidak diketahui, jadi diperkirakan dari rata-rata potongan.
                let left = f64::from(d.parts_total - done) * downloaded as f64 / f64::from(done.max(1));
                reporter.progress(Progress {
                    id: d.id,
                    total: None,
                    downloaded,
                    speed: speed as u64,
                    eta: (done > 0 && speed >= 1.0).then(|| (left / speed).ceil() as u64),
                    segments: Vec::new(),
                    parts_done: done,
                    parts_total: d.parts_total,
                });
            }
        }
    }
}

impl Shared {
    async fn worker(&self) -> Result<()> {
        while let Some((fragment, path)) = self.jobs.get(self.next.fetch_add(1, Relaxed)) {
            let mut attempt = 0;
            loop {
                let mut received = 0;
                match self.fetch(fragment, path, &mut received).await {
                    Ok(()) => break,
                    Err(e) => {
                        self.bytes.fetch_sub(received, Relaxed);
                        if !e.is_transient() || attempt >= MAX_RETRIES {
                            return Err(e);
                        }
                        tokio::time::sleep(backoff(attempt, &e)).await;
                        attempt += 1;
                    }
                }
            }
            self.done.fetch_add(1, Relaxed);
        }
        Ok(())
    }

    async fn fetch(&self, fragment: &Fragment, path: &Path, received: &mut u64) -> Result<()> {
        let key = match &fragment.key {
            Some((url, iv)) => Some((self.key(url).await?, iv)),
            None => None,
        };
        let mut request = self.ctx.fetcher.get(fragment.url.clone());
        if let Some((start, length)) = fragment.range {
            request = request.header(header::RANGE, format!("bytes={start}-{}", start + length.max(1) - 1));
        }
        let mut response = probe::check_status(request.send().await?)?;
        if let Some((start, _)) = fragment.range {
            let matches = probe::content_range(response.headers()).is_some_and(|(at, _)| at == start);
            if response.status() != StatusCode::PARTIAL_CONTENT || !matches {
                return Err(Error::StreamUnsupported("the server ignores byte ranges"));
            }
        }

        // Ditulis ke file sementara dulu: potongan yang ada di disk selalu utuh.
        let temporary = path.with_extension("tmp");
        let mut file = tokio::fs::File::create(&temporary).await?;
        let mut encrypted = Vec::new();
        while let Some(chunk) = response.chunk().await? {
            self.ctx.limiter.acquire(chunk.len()).await;
            *received += chunk.len() as u64;
            self.bytes.fetch_add(chunk.len() as u64, Relaxed);
            if key.is_none() {
                file.write_all(&chunk).await?;
                continue;
            }
            encrypted.extend_from_slice(&chunk);
            if encrypted.len() > MAX_ENCRYPTED {
                return Err(Error::StreamInvalid("an encrypted part is too large"));
            }
        }
        if fragment.range.is_some_and(|(_, length)| *received != length) {
            return Err(Error::Incomplete);
        }
        if let Some((key, iv)) = key {
            let plain = cbc::Decryptor::<Aes128>::new(&key.into(), &(*iv).into())
                .decrypt_padded::<Pkcs7>(&mut encrypted)
                .map_err(|_| Error::StreamInvalid("decryption failed"))?;
            file.write_all(plain).await?;
        }
        file.flush().await?;
        file.sync_data().await?;
        drop(file);
        tokio::fs::rename(&temporary, path).await?;
        Ok(())
    }

    async fn key(&self, url: &Url) -> Result<[u8; 16]> {
        let mut keys = self.keys.lock().await;
        if let Some(key) = keys.get(url) {
            return Ok(*key);
        }
        let body = probe::check_status(self.ctx.fetcher.get(url.clone()).send().await?)?.bytes().await?;
        let key = body[..].try_into().map_err(|_| Error::StreamInvalid("invalid HLS encryption key"))?;
        keys.insert(url.clone(), key);
        Ok(key)
    }
}

/// Menyatukan potongan satu trek menjadi satu file. Potongan dibuka satu per satu, karena stream
/// panjang punya ribuan potongan sedangkan sistem membatasi jumlah file terbuka (macOS: 256).
async fn join(dir: &Path, track: usize, count: usize) -> Result<()> {
    let joined = dir.join(track_name(track));
    if !joined.is_file() {
        let temporary = joined.with_extension("tmp");
        let mut output = tokio::fs::File::create(&temporary).await?;
        for index in 0..count {
            let input = tokio::fs::File::open(dir.join(fragment_name(track, index))).await?;
            let mut input = tokio::io::BufReader::with_capacity(COPY_BUFFER, input);
            tokio::io::copy_buf(&mut input, &mut output).await?;
        }
        output.flush().await?;
        output.sync_data().await?;
        drop(output);
        tokio::fs::rename(&temporary, &joined).await?;
    }
    // Baru dihapus setelah trek utuh di disk, supaya ruang yang terpakai tidak berlipat tiga.
    for index in 0..count {
        match tokio::fs::remove_file(dir.join(fragment_name(track, index))).await {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
            _ => {}
        }
    }
    Ok(())
}

/// Menggabungkan semua trek dengan `-c copy`.
async fn mux(ffmpeg: &Path, dir: &Path, plan: &Plan, output: &Path) -> Result<()> {
    let mut command = tokio::process::Command::new(ffmpeg);
    // Nama relatif, sehingga karakter khusus di path pengguna tidak perlu di-escape.
    command.current_dir(dir).args(["-nostdin", "-hide_banner", "-v", "error", "-y"]);
    if plan.tracks.len() > 1 {
        // Pertahankan selisih waktu asli antara video dan audio.
        command.arg("-copyts");
    }
    for (track, fragments) in plan.tracks.iter().enumerate() {
        join(dir, track, fragments.len()).await?;
        command.args(["-i", &track_name(track)]);
    }
    if plan.tracks.len() > 1 {
        command.args(["-map", "0:v", "-map", "1:a", "-avoid_negative_ts", "make_zero"]);
    } else {
        command.args(["-map", "0:v?", "-map", "0:a?"]);
    }
    command.args(["-c", "copy"]).arg(output.file_name().unwrap_or_default());
    #[cfg(windows)]
    command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    let result = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .output()
        .await?;
    if result.status.success() {
        return Ok(());
    }
    let log = String::from_utf8_lossy(&result.stderr);
    let reason = log.lines().last().unwrap_or("no message");
    Err(Error::Merge(reason.into()))
}
