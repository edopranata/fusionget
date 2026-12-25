use fusionget_core::{Download, Manager, NewDownload, Settings, Status};
use tauri::{AppHandle, State};
use tauri_plugin_opener::OpenerExt;

type Reply<T> = Result<T, String>;

fn text(error: impl ToString) -> String {
    error.to_string()
}

// Semua command async: engine perlu berjalan di dalam runtime Tokio.

#[tauri::command]
pub async fn list_downloads(manager: State<'_, Manager>) -> Reply<Vec<Download>> {
    manager.list().map_err(text)
}

#[tauri::command]
pub async fn add_download(manager: State<'_, Manager>, request: NewDownload) -> Reply<Download> {
    manager.add(request).map_err(text)
}

#[tauri::command]
pub async fn pause_download(manager: State<'_, Manager>, id: i64) -> Reply<()> {
    manager.pause(id).await.map_err(text)
}

#[tauri::command]
pub async fn resume_download(manager: State<'_, Manager>, id: i64) -> Reply<()> {
    manager.resume(id).await.map_err(text)
}

#[tauri::command]
pub async fn restart_download(manager: State<'_, Manager>, id: i64) -> Reply<()> {
    manager.restart(id).await.map_err(text)
}

#[tauri::command]
pub async fn remove_download(manager: State<'_, Manager>, id: i64, delete_file: bool) -> Reply<()> {
    manager.remove(id, delete_file).await.map_err(text)
}

#[tauri::command]
pub async fn pause_all(manager: State<'_, Manager>) -> Reply<()> {
    manager.pause_all().await.map_err(text)
}

#[tauri::command]
pub async fn resume_all(manager: State<'_, Manager>) -> Reply<()> {
    manager.resume_all().await.map_err(text)
}

#[tauri::command]
pub async fn get_settings(manager: State<'_, Manager>) -> Reply<Settings> {
    Ok(manager.settings())
}

#[tauri::command]
pub async fn update_settings(manager: State<'_, Manager>, settings: Settings) -> Reply<()> {
    manager.update_settings(settings).map_err(text)
}

// UI hanya mengirim id, bukan path, sehingga tidak bisa membuka file sembarangan.

#[tauri::command]
pub async fn open_file(app: AppHandle, manager: State<'_, Manager>, id: i64) -> Reply<()> {
    let path = completed_path(&manager, id)?;
    app.opener().open_path(path.to_string_lossy(), None::<&str>).map_err(text)
}

#[tauri::command]
pub async fn reveal_file(app: AppHandle, manager: State<'_, Manager>, id: i64) -> Reply<()> {
    let path = completed_path(&manager, id)?;
    app.opener().reveal_item_in_dir(path).map_err(text)
}

fn completed_path(manager: &Manager, id: i64) -> Reply<std::path::PathBuf> {
    let download = manager.get(id).map_err(text)?;
    let path = download.path();
    if download.status != Status::Completed || !path.exists() {
        return Err("File sudah dipindahkan atau dihapus".into());
    }
    Ok(path)
}
