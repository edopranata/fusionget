use crate::{language, tray};
use fusionget_core::{Download, Failure, Language, Manager, NewDownload, Settings, Status};
use tauri::{AppHandle, State};
use tauri_plugin_opener::OpenerExt;

type Reply<T> = Result<T, Failure>;

/// Kesalahan dari sistem operasi, ditampilkan apa adanya.
fn system(error: impl ToString) -> Failure {
    Failure::new("other", Some(error.to_string()))
}

// Semua command async: engine perlu berjalan di dalam runtime Tokio.

#[tauri::command]
pub async fn list_downloads(manager: State<'_, Manager>) -> Reply<Vec<Download>> {
    Ok(manager.list()?)
}

#[tauri::command]
pub async fn add_download(manager: State<'_, Manager>, request: NewDownload) -> Reply<Download> {
    Ok(manager.add(request)?)
}

#[tauri::command]
pub async fn pause_download(manager: State<'_, Manager>, id: i64) -> Reply<()> {
    Ok(manager.pause(id).await?)
}

#[tauri::command]
pub async fn resume_download(manager: State<'_, Manager>, id: i64) -> Reply<()> {
    Ok(manager.resume(id).await?)
}

#[tauri::command]
pub async fn restart_download(manager: State<'_, Manager>, id: i64) -> Reply<()> {
    Ok(manager.restart(id).await?)
}

#[tauri::command]
pub async fn remove_download(manager: State<'_, Manager>, id: i64, delete_file: bool) -> Reply<()> {
    Ok(manager.remove(id, delete_file).await?)
}

#[tauri::command]
pub async fn pause_all(manager: State<'_, Manager>) -> Reply<()> {
    Ok(manager.pause_all().await?)
}

#[tauri::command]
pub async fn resume_all(manager: State<'_, Manager>) -> Reply<()> {
    Ok(manager.resume_all().await?)
}

#[tauri::command]
pub async fn get_settings(manager: State<'_, Manager>) -> Reply<Settings> {
    Ok(manager.settings())
}

#[tauri::command]
pub async fn update_settings(app: AppHandle, manager: State<'_, Manager>, settings: Settings) -> Reply<()> {
    let language = settings.language;
    let changed = manager.settings().language != language;
    manager.update_settings(settings)?;
    if changed {
        tray::translate(&app, language).map_err(system)?;
    }
    Ok(())
}

/// Bahasa yang dipakai bila setelannya "otomatis".
#[tauri::command]
pub async fn system_language() -> Language {
    language::system()
}

// UI hanya mengirim id, bukan path, sehingga tidak bisa membuka file sembarangan.

#[tauri::command]
pub async fn open_file(app: AppHandle, manager: State<'_, Manager>, id: i64) -> Reply<()> {
    let path = completed_path(&manager, id)?;
    app.opener().open_path(path.to_string_lossy(), None::<&str>).map_err(system)
}

#[tauri::command]
pub async fn reveal_file(app: AppHandle, manager: State<'_, Manager>, id: i64) -> Reply<()> {
    let path = completed_path(&manager, id)?;
    app.opener().reveal_item_in_dir(path).map_err(system)
}

fn completed_path(manager: &Manager, id: i64) -> Reply<std::path::PathBuf> {
    let download = manager.get(id)?;
    let path = download.path();
    if download.status != Status::Completed || !path.exists() {
        return Err(Failure::new("fileMoved", None));
    }
    Ok(path)
}
