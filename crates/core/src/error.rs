use serde::{Deserialize, Serialize};
use std::time::Duration;

pub type Result<T> = std::result::Result<T, Error>;

/// Teks di sini untuk log dan ekstensi versi lama. Pengguna melihat terjemahan dari `Failure`.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Invalid URL; use an http:// or https:// address")]
    InvalidUrl,
    #[error("The destination folder must be a full path")]
    InvalidFolder,
    #[error("Connections must be between 1 and 32")]
    InvalidConnections,
    #[error("Simultaneous downloads must be between 1 and 10")]
    InvalidMaxActive,
    #[error("The browser sent an invalid header")]
    InvalidHeader,
    #[error("Download not found")]
    NotFound,
    #[error("Stop the download first")]
    Busy,
    #[error("The server answered HTTP {status}")]
    Http {
        status: u16,
        retry_after: Option<Duration>,
    },
    #[error("The file on the server has changed")]
    RemoteChanged,
    #[error("The login session is not kept after the app closes; click the download in the browser again")]
    SessionLost,
    #[error("The server sent something different from what the browser received")]
    BrowserMismatch,
    #[error("This video is protected by DRM and can't be downloaded")]
    Protected,
    #[error("Live streams aren't supported yet")]
    Live,
    #[error("This kind of video stream isn't supported yet: {0}")]
    StreamUnsupported(&'static str),
    #[error("The video stream can't be read: {0}")]
    StreamInvalid(&'static str),
    #[error("FusionGet's FFmpeg is missing; install the app again")]
    MissingFfmpeg,
    #[error("The video parts couldn't be merged: {0}")]
    Merge(String),
    #[error("The server took too long to answer")]
    Timeout,
    #[error("The connection was lost before the file was complete")]
    Incomplete,
    #[error("Network problem: {}", root_cause(.0))]
    Network(#[from] reqwest::Error),
    #[error("Couldn't access the file: {0}")]
    Io(#[from] std::io::Error),
    #[error("Database problem: {0}")]
    Db(#[from] rusqlite::Error),
}

/// Kesalahan yang bisa diterjemahkan UI: `code` menentukan kalimatnya, `detail`
/// berisi keterangan teknis yang tidak diterjemahkan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Failure {
    pub code: String,
    pub detail: Option<String>,
}

impl Failure {
    pub fn new(code: &str, detail: Option<String>) -> Self {
        Self { code: code.into(), detail }
    }

    /// FusionGet 0.1.0 menyimpan kalimat jadi, bukan JSON.
    pub(crate) fn from_stored(text: String) -> Self {
        serde_json::from_str(&text).unwrap_or_else(|_| Self::new("other", Some(text)))
    }

    pub(crate) fn to_stored(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }
}

impl From<&Error> for Failure {
    fn from(error: &Error) -> Self {
        let (code, detail) = match error {
            Error::InvalidUrl => ("invalidUrl", None),
            Error::InvalidFolder => ("invalidFolder", None),
            Error::InvalidConnections => ("invalidConnections", None),
            Error::InvalidMaxActive => ("invalidMaxActive", None),
            Error::InvalidHeader => ("invalidHeader", None),
            Error::NotFound => ("notFound", None),
            Error::Busy => ("busy", None),
            Error::Http { status, .. } => ("http", Some(status.to_string())),
            Error::RemoteChanged => ("remoteChanged", None),
            Error::SessionLost => ("sessionLost", None),
            Error::BrowserMismatch => ("browserMismatch", None),
            Error::Protected => ("protected", None),
            Error::Live => ("live", None),
            Error::StreamUnsupported(reason) => ("streamUnsupported", Some(reason.to_string())),
            Error::StreamInvalid(reason) => ("streamInvalid", Some(reason.to_string())),
            Error::MissingFfmpeg => ("missingFfmpeg", None),
            Error::Merge(reason) => ("merge", Some(reason.clone())),
            Error::Timeout => ("timeout", None),
            Error::Incomplete => ("incomplete", None),
            Error::Network(e) => ("network", Some(root_cause(e))),
            Error::Io(e) => ("io", Some(e.to_string())),
            Error::Db(e) => ("database", Some(e.to_string())),
        };
        Self::new(code, detail)
    }
}

impl From<Error> for Failure {
    fn from(error: Error) -> Self {
        Self::from(&error)
    }
}

impl Error {
    /// Apakah percobaan ulang masuk akal untuk kesalahan ini.
    pub(crate) fn is_transient(&self) -> bool {
        match self {
            Error::Network(_) | Error::Incomplete => true,
            Error::Http { status, .. } => matches!(status, 408 | 425 | 429 | 500 | 502 | 503 | 504),
            _ => false,
        }
    }

    /// Server mungkin menolak karena jumlah koneksi terlalu banyak.
    pub(crate) fn is_connection_limit(&self) -> bool {
        matches!(self, Error::Http { status: 403 | 429 | 503, .. })
    }

    pub(crate) fn retry_after(&self) -> Option<Duration> {
        match self {
            Error::Http { retry_after, .. } => *retry_after,
            _ => None,
        }
    }
}

fn root_cause(error: &reqwest::Error) -> String {
    let mut current: &dyn std::error::Error = error;
    while let Some(next) = current.source() {
        current = next;
    }
    current.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_failures_survive_and_old_text_is_kept() {
        let failure = Failure::from(Error::Http { status: 404, retry_after: None });
        assert_eq!(failure, Failure::new("http", Some("404".into())));
        assert_eq!(Failure::from_stored(failure.to_stored()), failure);
        let old = "Server menjawab HTTP 404";
        assert_eq!(Failure::from_stored(old.into()), Failure::new("other", Some(old.into())));
    }
}
