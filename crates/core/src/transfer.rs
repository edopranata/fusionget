use crate::error::{Error, Result};
use crate::limiter::Limiter;
use crate::model::{Download, Kind, Progress, Segment};
use crate::probe::Fetcher;
use crate::{filename, probe, stream};
use reqwest::header::{self, HeaderMap};
use reqwest::{StatusCode, Url};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::fs::File;
use tokio::io::{AsyncSeekExt, AsyncWriteExt};
use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;

const MIN_SEGMENT: u64 = 1024 * 1024;
const BUFFER_SIZE: usize = 256 * 1024;
const BUFFER_AGE: Duration = Duration::from_millis(200);
pub(crate) const TICK: Duration = Duration::from_millis(250);
const CHECKPOINT: Duration = Duration::from_secs(3);
pub(crate) const MAX_RETRIES: u32 = 5;

pub(crate) struct Context {
    pub fetcher: Fetcher,
    pub limiter: Arc<Limiter>,
    pub ffmpeg: PathBuf,
    pub cancel: CancellationToken,
}

/// Tempat engine melaporkan perubahan ke manager.
pub(crate) trait Reporter: Sync {
    fn updated(&self, download: &Download) -> Result<()>;
    fn progress(&self, progress: Progress);
    fn checkpoint(&self, id: i64, downloaded: u64, segments: &[Segment]) -> Result<()>;
}

#[derive(Debug, PartialEq)]
pub(crate) enum Outcome {
    Completed,
    Cancelled,
}

pub(crate) async fn run(ctx: Arc<Context>, d: &mut Download, reporter: &impl Reporter) -> Result<Outcome> {
    if d.kind != Kind::File {
        return stream::run(ctx, d, reporter).await;
    }
    if d.prepared && (!d.resumable || !part_is_intact(d)) {
        // Tidak ada data yang bisa dilanjutkan; mulai lagi dari nol.
        discard_part(d)?;
        d.reset_progress();
    }
    if !d.prepared {
        let found = tokio::select! {
            _ = ctx.cancel.cancelled() => return Ok(Outcome::Cancelled),
            found = probe_with_retry(&ctx.fetcher, &d.url) => found?,
        };
        prepare(d, found)?;
        reporter.updated(d)?;
    }

    let segments = if d.resumable {
        d.segments.clone()
    } else {
        vec![Segment { start: 0, current: 0, end: d.total.unwrap_or(u64::MAX) }]
    };
    let workers = if d.resumable { d.connections.max(1) as usize } else { 1 };
    let shared = Arc::new(Shared {
        source: Source {
            url: Url::parse(&d.url).map_err(|_| Error::InvalidUrl)?,
            part: d.part_path(),
            total: d.total,
            etag: d.etag.clone(),
            last_modified: d.last_modified.clone(),
        },
        board: Mutex::new(Board { claimed: vec![false; segments.len()], segments, alive: workers }),
        ctx,
    });

    // Abort otomatis saat `tasks` di-drop, jadi tidak ada worker yang tertinggal.
    let mut tasks = JoinSet::new();
    for _ in 0..workers {
        let shared = shared.clone();
        if d.resumable {
            tasks.spawn(async move { shared.ranged_worker().await });
        } else {
            tasks.spawn(async move { shared.single_worker().await });
        }
    }

    let result = supervise(&shared, &mut tasks, d, reporter).await;
    if result.is_err() {
        // Tunggu worker lain benar-benar berhenti sebelum posisi akhir dicatat.
        tasks.shutdown().await;
    }
    sync(&shared.source.part).await?;
    shared.copy_into(d);
    let outcome = result?;

    if outcome == Outcome::Completed {
        if d.resumable && d.segments.iter().any(|s| s.remaining() > 0) {
            return Err(Error::Incomplete);
        }
        d.file_name = filename::publish(&d.part_path(), &d.dir, &d.file_name)?;
        d.total = Some(d.downloaded);
    }
    Ok(outcome)
}

async fn supervise(
    shared: &Shared,
    tasks: &mut JoinSet<Result<()>>,
    d: &Download,
    reporter: &impl Reporter,
) -> Result<Outcome> {
    let mut tick = tokio::time::interval(TICK);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut last = (Instant::now(), shared.snapshot().0);
    let mut last_checkpoint = Instant::now();
    let mut speed = 0.0;
    loop {
        tokio::select! {
            joined = tasks.join_next() => match joined {
                Some(joined) => joined.map_err(std::io::Error::other)??,
                None if shared.ctx.cancel.is_cancelled() && !shared.is_done() => return Ok(Outcome::Cancelled),
                None => return Ok(Outcome::Completed),
            },
            _ = tick.tick() => {
                let (downloaded, segments) = shared.snapshot();
                let elapsed = last.0.elapsed().as_secs_f64();
                if elapsed > 0.05 {
                    let current = downloaded.saturating_sub(last.1) as f64 / elapsed;
                    speed = if speed == 0.0 { current } else { speed * 0.8 + current * 0.2 };
                    last = (Instant::now(), downloaded);
                }
                let segments = if d.resumable { segments } else { Vec::new() };
                if d.resumable && last_checkpoint.elapsed() >= CHECKPOINT {
                    // Urutan penting: data harus sampai di disk sebelum posisinya dicatat.
                    sync(&shared.source.part).await?;
                    reporter.checkpoint(d.id, downloaded, &segments)?;
                    last_checkpoint = Instant::now();
                }
                reporter.progress(Progress {
                    id: d.id,
                    total: d.total,
                    downloaded,
                    speed: speed as u64,
                    eta: d.total.filter(|_| speed >= 1.0)
                        .map(|total| (total.saturating_sub(downloaded) as f64 / speed).ceil() as u64),
                    segments,
                    parts_done: 0,
                    parts_total: 0,
                });
            }
        }
    }
}

async fn probe_with_retry(fetcher: &Fetcher, url: &str) -> Result<probe::Probe> {
    let mut attempt = 0;
    loop {
        match probe::probe(fetcher, url).await {
            Err(e) if e.is_transient() && attempt < 3 => {
                tokio::time::sleep(backoff(attempt, &e)).await;
                attempt += 1;
            }
            result => return result,
        }
    }
}

fn prepare(d: &mut Download, found: probe::Probe) -> Result<()> {
    std::fs::create_dir_all(&d.dir)?;
    let name = if d.named { d.file_name.clone() } else { found.file_name };
    d.file_name = filename::reserve(&d.dir, &name, filename::create_new)?;
    d.named = true;
    d.prepared = true;
    d.total = found.total;
    d.resumable = found.resumable;
    d.etag = found.etag;
    d.last_modified = found.last_modified;
    if let (true, Some(total)) = (d.resumable, d.total) {
        std::fs::OpenOptions::new().write(true).open(d.part_path())?.set_len(total)?;
        d.segments = split(total, d.connections);
    }
    Ok(())
}

fn split(total: u64, connections: u32) -> Vec<Segment> {
    let count = u64::from(connections).min(total.div_ceil(MIN_SEGMENT)).max(1);
    (0..count)
        .map(|i| {
            let start = total / count * i;
            let end = if i + 1 == count { total } else { total / count * (i + 1) };
            Segment { start, current: start, end }
        })
        .collect()
}

fn part_is_intact(d: &Download) -> bool {
    std::fs::metadata(d.part_path()).is_ok_and(|meta| Some(meta.len()) == d.total)
}

/// Membuang data sementara milik unduhan ini.
pub(crate) fn discard_part(d: &Download) -> std::io::Result<()> {
    match d.kind {
        Kind::File => remove_if_exists(&d.part_path()),
        _ if d.part_path().is_dir() => std::fs::remove_dir_all(d.part_path()),
        _ => Ok(()),
    }
}

pub(crate) fn remove_if_exists(path: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

async fn sync(path: &Path) -> Result<()> {
    let file = File::options().write(true).open(path).await?;
    Ok(file.sync_data().await?)
}

pub(crate) fn backoff(attempt: u32, error: &Error) -> Duration {
    error
        .retry_after()
        .unwrap_or(Duration::from_millis(500 << attempt.min(6)))
        .min(Duration::from_secs(60))
}

struct Source {
    url: Url,
    part: PathBuf,
    total: Option<u64>,
    etag: Option<String>,
    last_modified: Option<String>,
}

impl Source {
    /// If-Range hanya boleh memakai ETag kuat; selain itu pakai Last-Modified.
    fn validator(&self) -> Option<&str> {
        self.etag
            .as_deref()
            .filter(|etag| !etag.starts_with("W/"))
            .or(self.last_modified.as_deref())
    }

    fn matches(&self, headers: &HeaderMap, position: u64) -> bool {
        let same_range = probe::content_range(headers)
            .is_some_and(|(start, total)| start == position && Some(total) == self.total);
        let same_etag = match (&self.etag, probe::text(headers, header::ETAG)) {
            (Some(old), Some(new)) => *old == new,
            _ => true,
        };
        same_range && same_etag
    }
}

/// Pembagian kerja antar-koneksi.
struct Board {
    segments: Vec<Segment>,
    claimed: Vec<bool>,
    alive: usize,
}

impl Board {
    /// Mengambil segmen yang belum dikerjakan, atau membelah sisa segmen terbesar
    /// supaya koneksi yang selesai lebih dulu tetap membantu. `None` = worker berhenti.
    fn claim(&mut self) -> Option<usize> {
        let free = (0..self.segments.len()).find(|&i| !self.claimed[i] && self.segments[i].remaining() > 0);
        if let Some(i) = free {
            self.claimed[i] = true;
            return Some(i);
        }
        let largest = self.segments.iter_mut().max_by_key(|s| s.remaining());
        if let Some(victim) = largest.filter(|s| s.remaining() >= 2 * MIN_SEGMENT) {
            let middle = victim.current + victim.remaining() / 2;
            let stolen = Segment { start: middle, current: middle, end: victim.end };
            victim.end = middle;
            self.segments.push(stolen);
            self.claimed.push(true);
            return Some(self.segments.len() - 1);
        }
        self.alive -= 1;
        None
    }

    /// Melepas segmen agar diteruskan koneksi lain; gagal jika ini koneksi terakhir.
    fn retire(&mut self, index: usize) -> bool {
        if self.alive <= 1 {
            return false;
        }
        self.alive -= 1;
        self.claimed[index] = false;
        true
    }
}

struct Shared {
    source: Source,
    board: Mutex<Board>,
    ctx: Arc<Context>,
}

impl Shared {
    fn snapshot(&self) -> (u64, Vec<Segment>) {
        let mut segments = self.board.lock().unwrap().segments.clone();
        segments.sort_unstable_by_key(|s| s.start);
        (segments.iter().map(|s| s.current - s.start).sum(), segments)
    }

    fn is_done(&self) -> bool {
        self.board.lock().unwrap().segments.iter().all(|s| s.remaining() == 0)
    }

    fn copy_into(&self, d: &mut Download) {
        let (downloaded, segments) = self.snapshot();
        d.downloaded = downloaded;
        if d.resumable {
            d.segments = segments;
        }
    }

    fn segment(&self, index: usize) -> Segment {
        self.board.lock().unwrap().segments[index]
    }

    async fn ranged_worker(&self) -> Result<()> {
        loop {
            let Some(index) = self.board.lock().unwrap().claim() else {
                return Ok(());
            };
            let mut attempt = 0;
            loop {
                let before = self.segment(index).current;
                let Err(error) = self.fetch_range(index).await else { break };
                if self.ctx.cancel.is_cancelled() {
                    return Ok(());
                }
                if self.segment(index).current > before {
                    attempt = 0;
                }
                let exhausted = !error.is_transient() || attempt >= MAX_RETRIES;
                let can_hand_over = matches!(error, Error::Http { .. } | Error::Network(_) | Error::Incomplete);
                if can_hand_over
                    && (exhausted || error.is_connection_limit())
                    && self.board.lock().unwrap().retire(index)
                {
                    return Ok(());
                }
                if exhausted {
                    return Err(error);
                }
                self.pause_for(backoff(attempt, &error)).await;
                attempt += 1;
            }
            if self.ctx.cancel.is_cancelled() {
                return Ok(());
            }
        }
    }

    async fn single_worker(&self) -> Result<()> {
        let mut attempt = 0;
        loop {
            match self.fetch_all().await {
                Err(e) if e.is_transient() && attempt < MAX_RETRIES && !self.ctx.cancel.is_cancelled() => {
                    self.pause_for(backoff(attempt, &e)).await;
                    attempt += 1;
                }
                Err(_) if self.ctx.cancel.is_cancelled() => return Ok(()),
                result => return result,
            }
        }
    }

    async fn pause_for(&self, duration: Duration) {
        tokio::select! {
            _ = self.ctx.cancel.cancelled() => {}
            _ = tokio::time::sleep(duration) => {}
        }
    }

    async fn fetch_range(&self, index: usize) -> Result<()> {
        let segment = self.segment(index);
        if segment.remaining() == 0 {
            return Ok(());
        }
        let mut request = self
            .ctx
            .fetcher
            .get(self.source.url.clone())
            .header(header::RANGE, format!("bytes={}-{}", segment.current, segment.end - 1));
        if let Some(validator) = self.source.validator() {
            request = request.header(header::IF_RANGE, validator);
        }
        let Some(response) = self.send(request).await? else { return Ok(()) };
        if response.status() == StatusCode::RANGE_NOT_SATISFIABLE {
            return Err(Error::RemoteChanged);
        }
        let response = probe::check_status(response)?;
        if response.status() != StatusCode::PARTIAL_CONTENT
            || !self.source.matches(response.headers(), segment.current)
        {
            return Err(Error::RemoteChanged);
        }
        self.receive(response, index, segment.current).await?;
        if self.segment(index).remaining() > 0 && !self.ctx.cancel.is_cancelled() {
            return Err(Error::Incomplete);
        }
        Ok(())
    }

    async fn fetch_all(&self) -> Result<()> {
        let request = self.ctx.fetcher.get(self.source.url.clone());
        let Some(response) = self.send(request).await? else { return Ok(()) };
        let response = probe::check_status(response)?;
        let end = probe::content_length(response.headers()).unwrap_or(u64::MAX);
        self.board.lock().unwrap().segments[0] = Segment { start: 0, current: 0, end };
        File::options().write(true).open(&self.source.part).await?.set_len(0).await?;
        self.receive(response, 0, 0).await?;
        if !self.ctx.cancel.is_cancelled() {
            // Akhir respons yang wajar menentukan ukuran bila server tidak menyebutkannya.
            let segment = &mut self.board.lock().unwrap().segments[0];
            segment.end = segment.current;
        }
        Ok(())
    }

    /// `None` berarti dibatalkan.
    async fn send(&self, request: reqwest::RequestBuilder) -> Result<Option<reqwest::Response>> {
        tokio::select! {
            _ = self.ctx.cancel.cancelled() => Ok(None),
            response = request.send() => Ok(Some(response?)),
        }
    }

    async fn receive(&self, mut response: reqwest::Response, index: usize, position: u64) -> Result<()> {
        let mut writer = SegmentWriter::open(self, index, position).await?;
        let result = loop {
            let chunk = tokio::select! {
                _ = self.ctx.cancel.cancelled() => break Ok(()),
                chunk = response.chunk() => chunk,
            };
            let chunk = match chunk {
                Ok(Some(chunk)) => chunk,
                Ok(None) => break Ok(()),
                Err(e) => break Err(e.into()),
            };
            writer.buffer.extend_from_slice(&chunk);
            if writer.is_due() {
                writer.flush().await?;
                if writer.reached_end() {
                    break Ok(());
                }
            }
            tokio::select! {
                _ = self.ctx.cancel.cancelled() => break Ok(()),
                _ = self.ctx.limiter.acquire(chunk.len()) => {}
            }
        };
        // Data yang sudah diterima tetap disimpan walau koneksi putus.
        writer.flush().await?;
        result
    }
}

struct SegmentWriter<'a> {
    shared: &'a Shared,
    index: usize,
    file: File,
    position: u64,
    buffer: Vec<u8>,
    flushed_at: Instant,
}

impl<'a> SegmentWriter<'a> {
    async fn open(shared: &'a Shared, index: usize, position: u64) -> Result<Self> {
        let mut file = File::options().write(true).open(&shared.source.part).await?;
        file.seek(std::io::SeekFrom::Start(position)).await?;
        Ok(Self {
            shared,
            index,
            file,
            position,
            buffer: Vec::with_capacity(BUFFER_SIZE),
            flushed_at: Instant::now(),
        })
    }

    fn is_due(&self) -> bool {
        self.buffer.len() >= BUFFER_SIZE
            || self.flushed_at.elapsed() >= BUFFER_AGE
            || self.position + self.buffer.len() as u64 >= self.shared.segment(self.index).end
    }

    fn reached_end(&self) -> bool {
        self.position >= self.shared.segment(self.index).end
    }

    async fn flush(&mut self) -> Result<()> {
        // `end` bisa mengecil kapan saja karena segmen dibelah koneksi lain.
        let room = self.shared.segment(self.index).end.saturating_sub(self.position);
        let length = room.min(self.buffer.len() as u64) as usize;
        self.file.write_all(&self.buffer[..length]).await?;
        self.file.flush().await?;
        self.position += length as u64;
        self.buffer.clear();
        self.flushed_at = Instant::now();
        let segment = &mut self.shared.board.lock().unwrap().segments[self.index];
        segment.current = self.position.min(segment.end);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_covers_whole_file() {
        for (total, connections) in [(1, 8), (MIN_SEGMENT, 8), (10 * MIN_SEGMENT + 7, 8), (999_999_999, 32)] {
            let segments = split(total, connections);
            assert_eq!(segments[0].start, 0);
            assert_eq!(segments.last().unwrap().end, total);
            assert!(segments.windows(2).all(|w| w[0].end == w[1].start));
        }
    }

    #[test]
    fn idle_worker_splits_largest_segment() {
        let segment = Segment { start: 0, current: 2 * MIN_SEGMENT, end: 10 * MIN_SEGMENT };
        let mut board = Board { segments: vec![segment], claimed: vec![true], alive: 2 };
        assert_eq!(board.claim(), Some(1));
        assert_eq!(board.segments[0].end, 6 * MIN_SEGMENT);
        assert_eq!(board.segments[1].start, 6 * MIN_SEGMENT);
        assert_eq!(board.segments[1].end, 10 * MIN_SEGMENT);
    }
}
