//! Pembaruan aplikasi. Paketnya hanya dipasang bila tanda tangannya cocok
//! dengan kunci publik di tauri.conf.json.

use fusionget_core::{Failure, Manager};
use serde::Serialize;
use tauri::{AppHandle, State};
use tauri_plugin_updater::UpdaterExt;

#[derive(Serialize)]
pub struct Available {
    version: String,
}

#[tauri::command]
pub async fn check_update(app: AppHandle) -> Result<Option<Available>, Failure> {
    let update = app.updater().map_err(failed)?.check().await.map_err(failed)?;
    Ok(update.map(|update| Available { version: update.version }))
}

/// Mengunduh, memasang, lalu membuka ulang aplikasi. Unduhan aktif disimpan dulu
/// dan dilanjutkan setelah aplikasi terbuka kembali.
#[tauri::command]
pub async fn install_update(app: AppHandle, manager: State<'_, Manager>) -> Result<(), Failure> {
    let update = app.updater().map_err(failed)?.check().await.map_err(failed)?;
    let update = update.ok_or_else(|| Failure::new("upToDate", None))?;
    let package = update.download(|_, _| {}, || {}).await.map_err(failed)?;
    manager.shutdown().await;
    // Di Windows, `install` langsung menutup aplikasi.
    if let Err(e) = update.install(package) {
        manager.start()?;
        return Err(failed(e));
    }
    app.restart()
}

fn failed(error: impl ToString) -> Failure {
    Failure::new("update", Some(error.to_string()))
}
