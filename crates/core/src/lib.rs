//! Engine unduhan FusionGet. Tidak bergantung pada Tauri agar bisa diuji sendiri.

mod db;
mod error;
mod filename;
mod limiter;
mod manager;
mod model;
mod probe;
mod transfer;

pub use error::{Error, Result};
pub use manager::Manager;
pub use model::{BrowserDownload, Download, Event, NewDownload, Progress, Segment, Settings, Status};
