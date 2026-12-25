use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Queued,
    Downloading,
    Paused,
    Completed,
    Failed,
}

impl Status {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Status::Queued => "queued",
            Status::Downloading => "downloading",
            Status::Paused => "paused",
            Status::Completed => "completed",
            Status::Failed => "failed",
        }
    }

    pub(crate) fn parse(value: &str) -> Self {
        match value {
            "queued" => Status::Queued,
            "downloading" => Status::Downloading,
            "completed" => Status::Completed,
            "failed" => Status::Failed,
            _ => Status::Paused,
        }
    }
}

/// Rentang byte `[start, end)`; `current` adalah byte berikutnya yang akan ditulis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Segment {
    pub start: u64,
    pub current: u64,
    pub end: u64,
}

impl Segment {
    pub(crate) fn remaining(&self) -> u64 {
        self.end.saturating_sub(self.current)
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Download {
    pub id: i64,
    pub url: String,
    pub file_name: String,
    pub dir: PathBuf,
    pub total: Option<u64>,
    pub downloaded: u64,
    pub status: Status,
    pub error: Option<String>,
    pub resumable: bool,
    pub connections: u32,
    pub created_at: i64,
    pub completed_at: Option<i64>,
    pub segments: Vec<Segment>,
    #[serde(skip)]
    pub(crate) etag: Option<String>,
    #[serde(skip)]
    pub(crate) last_modified: Option<String>,
    /// Nama file sudah final dan file `.part` sudah dibuat.
    #[serde(skip)]
    pub(crate) prepared: bool,
    /// Nama sudah ditentukan; jangan diganti dengan nama dari server.
    #[serde(skip)]
    pub(crate) named: bool,
    #[serde(skip)]
    pub(crate) referrer: Option<String>,
    #[serde(skip)]
    pub(crate) user_agent: Option<String>,
    /// Butuh cookie, yang sengaja hanya disimpan di memori.
    #[serde(skip)]
    pub(crate) needs_cookies: bool,
}

impl Download {
    pub fn path(&self) -> PathBuf {
        self.dir.join(&self.file_name)
    }

    pub fn part_path(&self) -> PathBuf {
        self.dir.join(format!("{}.part", self.file_name))
    }

    pub(crate) fn reset_progress(&mut self) {
        self.total = None;
        self.downloaded = 0;
        self.resumable = false;
        self.etag = None;
        self.last_modified = None;
        self.segments.clear();
        self.prepared = false;
        self.error = None;
        self.completed_at = None;
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewDownload {
    pub url: String,
    pub dir: Option<PathBuf>,
    pub file_name: Option<String>,
    pub connections: Option<u32>,
    #[serde(default)]
    pub paused: bool,
}

/// Unduhan yang diserahkan browser beserta sesinya.
pub struct BrowserDownload {
    pub url: String,
    pub file_name: Option<String>,
    pub referrer: Option<String>,
    pub user_agent: Option<String>,
    pub cookies: Option<String>,
    /// Ukuran dan jenis yang dilihat browser, untuk memastikan server memberi file yang sama.
    pub size: Option<u64>,
    pub mime: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub dir: PathBuf,
    pub connections: u32,
    pub max_active: u32,
    /// Byte per detik untuk semua unduhan; 0 berarti tanpa batas.
    pub speed_limit: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub id: i64,
    pub total: Option<u64>,
    pub downloaded: u64,
    pub speed: u64,
    pub eta: Option<u64>,
    pub segments: Vec<Segment>,
}

#[derive(Debug, Clone)]
#[allow(clippy::large_enum_variant)]
pub enum Event {
    Updated(Download),
    Removed(i64),
    Progress(Progress),
}
