//! Engine unduhan FusionGet. Tidak bergantung pada Tauri agar bisa diuji sendiri.

mod db;
mod error;
mod filename;
mod limiter;
mod manager;
mod manifest;
mod model;
mod probe;
mod stream;
mod transfer;

pub use error::{Error, Result};
pub use manager::Manager;
pub use model::{BrowserDownload, Download, Event, Inspection, Kind, NewDownload, Progress, Quality, Segment, Settings, Status};
