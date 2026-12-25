//! Pembaruan aplikasi. Paketnya hanya dipasang bila tanda tangannya cocok
//! dengan kunci publik di tauri.conf.json.

use fusionget_core::Manager;
use serde::Serialize;
use tauri::{AppHandle, State};
use tauri_plugin_updater::UpdaterExt;

#[derive(Serialize)]
pub struct Available {
    version: String,
}

#[tauri::command]
pub async fn check_update(app: AppHandle) -> Result<Option<Available>, String> {
    let update = app.updater().map_err(text)?.check().await.map_err(text)?;
    Ok(update.map(|update| Available { version: update.version }))
}

/// Mengunduh, memasang, lalu membuka ulang aplikasi. Unduhan aktif disimpan dulu
/// dan dilanjutkan setelah aplikasi terbuka kembali.
#[tauri::command]
pub async fn install_update(app: AppHandle, manager: State<'_, Manager>) -> Result<(), String> {
    let update = app.updater().map_err(text)?.check().await.map_err(text)?;
    let update = update.ok_or("FusionGet sudah versi terbaru")?;
    let package = update.download(|_, _| {}, || {}).await.map_err(text)?;
    manager.shutdown().await;
    // Di Windows, `install` langsung menutup aplikasi.
    if let Err(e) = update.install(package) {
        manager.start().map_err(text)?;
        return Err(text(e));
    }
    app.restart()
}

fn text(error: impl ToString) -> String {
    error.to_string()
}
