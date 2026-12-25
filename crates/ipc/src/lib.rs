//! Protokol antara `fusionget-host` dan aplikasi FusionGet.
//!
//! Setiap pesan berupa panjang 4 byte little-endian diikuti JSON, sama dengan
//! format native messaging browser pada semua platform yang didukung.

use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::io::{self, Read, Write};
use std::path::PathBuf;

pub const APP_ID: &str = "com.fusionget.desktop";
pub const MAX_MESSAGE: usize = 1024 * 1024;

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Request {
    Ping,
    /// Menanyakan durasi dan kualitas stream tanpa mengunduhnya.
    Inspect(Add),
    Add(Add),
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Add {
    pub url: String,
    pub file_name: Option<String>,
    pub referrer: Option<String>,
    pub user_agent: Option<String>,
    pub cookies: Option<String>,
    pub size: Option<u64>,
    pub mime: Option<String>,
    /// `hls`, `dash`, atau kosong untuk file biasa.
    pub kind: Option<String>,
    pub height: Option<u32>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Reply {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// Menentukan terjemahan di ekstensi; `error` hanya cadangan berbahasa Inggris.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub media: Option<Media>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq)]
pub struct Media {
    pub duration: Option<f64>,
    pub heights: Vec<u32>,
    /// Playlist turunan, agar ekstensi tidak menampilkannya dua kali.
    pub children: Vec<String>,
}

impl Reply {
    pub fn success() -> Self {
        Self {
            ok: true,
            error: None,
            code: None,
            detail: None,
            version: Some(env!("CARGO_PKG_VERSION").into()),
            media: None,
        }
    }

    pub fn failure(code: &str, detail: Option<String>, error: impl ToString) -> Self {
        Self {
            ok: false,
            error: Some(error.to_string()),
            code: Some(code.into()),
            detail,
            version: None,
            media: None,
        }
    }

    pub fn invalid_message(error: impl ToString) -> Self {
        let detail = error.to_string();
        Self::failure("invalidMessage", Some(detail.clone()), format!("Invalid message: {detail}"))
    }
}

/// Sama dengan `app_local_data_dir()` milik Tauri.
pub fn data_dir() -> Option<PathBuf> {
    Some(dirs::data_local_dir()?.join(APP_ID))
}

/// Berisi lokasi aplikasi, agar host bisa menjalankannya saat tertutup.
pub fn app_path_file() -> Option<PathBuf> {
    Some(data_dir()?.join("app-path"))
}

/// Unix socket di dalam folder data yang hanya bisa dibuka pemiliknya.
#[cfg(unix)]
pub fn endpoint() -> Option<PathBuf> {
    Some(data_dir()?.join("ipc.sock"))
}

/// Named pipe per pengguna.
#[cfg(windows)]
pub fn endpoint() -> Option<PathBuf> {
    let user = std::env::var("USERNAME").ok()?;
    Some(format!(r"\\.\pipe\{APP_ID}.{user}").into())
}

pub fn encode(message: &impl Serialize) -> io::Result<Vec<u8>> {
    let body = serde_json::to_vec(message)?;
    let mut frame = (body.len() as u32).to_le_bytes().to_vec();
    frame.extend(body);
    Ok(frame)
}

pub fn body_length(header: [u8; 4]) -> io::Result<usize> {
    match u32::from_le_bytes(header) as usize {
        length if length <= MAX_MESSAGE => Ok(length),
        _ => Err(io::Error::new(io::ErrorKind::InvalidData, "message is too large")),
    }
}

/// `None` bila pengirim sudah menutup koneksi.
pub fn read<T: DeserializeOwned>(mut from: impl Read) -> io::Result<Option<T>> {
    let mut header = [0; 4];
    match from.read_exact(&mut header) {
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        result => result?,
    }
    let mut body = vec![0; body_length(header)?];
    from.read_exact(&mut body)?;
    Ok(Some(serde_json::from_slice(&body)?))
}

pub fn write(mut to: impl Write, message: &impl Serialize) -> io::Result<()> {
    to.write_all(&encode(message)?)?;
    to.flush()
}
