use std::time::Duration;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("URL tidak valid; gunakan alamat http:// atau https://")]
    InvalidUrl,
    #[error("Unduhan tidak ditemukan")]
    NotFound,
    #[error("Hentikan unduhan terlebih dahulu")]
    Busy,
    #[error("{0}")]
    InvalidInput(String),
    #[error("Server menjawab HTTP {status}")]
    Http {
        status: u16,
        retry_after: Option<Duration>,
    },
    #[error("File di server sudah berubah. Mulai ulang dari awal untuk mengunduh versi baru.")]
    RemoteChanged,
    #[error("Sesi login tidak disimpan setelah aplikasi ditutup. Klik unduhan ini lagi di browser untuk melanjutkan.")]
    SessionLost,
    #[error("Server memberi isi yang berbeda dari yang diterima browser")]
    BrowserMismatch,
    #[error("Video ini dilindungi DRM dan tidak bisa diunduh")]
    Protected,
    #[error("Siaran langsung belum didukung")]
    Live,
    #[error("{0}")]
    Unsupported(String),
    #[error("Server terlalu lama menjawab")]
    Timeout,
    #[error("Koneksi terputus sebelum file lengkap")]
    Incomplete,
    #[error("Gangguan jaringan: {}", root_cause(.0))]
    Network(#[from] reqwest::Error),
    #[error("Gagal mengakses file: {0}")]
    Io(#[from] std::io::Error),
    #[error("Gangguan database: {0}")]
    Db(#[from] rusqlite::Error),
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
