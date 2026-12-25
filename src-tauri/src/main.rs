#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod browser;
mod commands;
mod ipc;
mod language;
mod mini;
mod tray;
mod update;

use fusionget_core::{Event, Manager};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager as _, RunEvent, WindowEvent};
use tokio::sync::broadcast::error::RecvError;

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| show_window(app)))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .invoke_handler(tauri::generate_handler![
            commands::list_downloads,
            commands::add_download,
            commands::pause_download,
            commands::resume_download,
            commands::restart_download,
            commands::remove_download,
            commands::pause_all,
            commands::resume_all,
            commands::get_settings,
            commands::update_settings,
            commands::system_language,
            commands::open_file,
            commands::reveal_file,
            mini::open_mini,
            mini::close_mini,
            update::check_update,
            update::install_update,
        ])
        .setup(|app| {
            let data_dir = app.path().app_local_data_dir()?;
            std::fs::create_dir_all(&data_dir)?;
            #[cfg(unix)]
            {
                // Berisi riwayat unduhan dan socket untuk browser: hanya untuk pemiliknya.
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&data_dir, std::fs::Permissions::from_mode(0o700))?;
            }
            let default_dir = app.path().download_dir().or_else(|_| app.path().home_dir())?;
            let ffmpeg = std::env::current_exe()?
                .with_file_name(format!("fusionget-ffmpeg{}", std::env::consts::EXE_SUFFIX));
            let manager = Manager::open(&data_dir.join("fusionget.db"), default_dir, ffmpeg)?;
            app.manage(manager.clone());
            app.manage(mini::Position::default());
            tray::create(app.handle(), manager.settings().language)?;
            // Aplikasi tetap berguna walau integrasi browser gagal.
            if let Err(e) = browser::register(&data_dir) {
                eprintln!("gagal mendaftarkan integrasi browser: {e}");
            }
            let server = manager.clone();
            tauri::async_runtime::spawn(async move {
                if let Err(e) = ipc::serve(server).await {
                    eprintln!("integrasi browser berhenti: {e}");
                }
            });

            let handle = app.handle().clone();
            let mut events = manager.subscribe();
            tauri::async_runtime::spawn(async move {
                if let Err(e) = manager.start() {
                    eprintln!("gagal menjalankan antrean: {e}");
                }
                loop {
                    let sent = match events.recv().await {
                        Ok(Event::Updated(download)) => handle.emit("download-updated", download),
                        Ok(Event::Removed(id)) => handle.emit("download-removed", id),
                        Ok(Event::Progress(progress)) => handle.emit("download-progress", progress),
                        // Ada event yang terlewat; minta UI memuat ulang daftar.
                        Err(RecvError::Lagged(_)) => handle.emit("downloads-stale", ()),
                        Err(RecvError::Closed) => break,
                    };
                    if let Err(e) = sent {
                        eprintln!("gagal mengirim event ke UI: {e}");
                    }
                }
            });
            Ok(())
        })
        .on_window_event(|window, event| match event {
            WindowEvent::Moved(position) if window.label() == mini::LABEL => {
                window.state::<mini::Position>().remember(*position);
            }
            // Menutup jendela utama hanya menyembunyikannya; keluar lewat menu tray.
            WindowEvent::CloseRequested { api, .. } if window.label() == "main" => {
                api.prevent_close();
                let _ = window.hide();
            }
            _ => {}
        })
        .build(tauri::generate_context!())
        .expect("gagal menjalankan FusionGet")
        .run(|app, event| match event {
            RunEvent::Exit => {
                let manager = app.state::<Manager>().inner().clone();
                tauri::async_runtime::block_on(async move {
                    let _ = tokio::time::timeout(Duration::from_secs(5), manager.shutdown()).await;
                });
            }
            #[cfg(target_os = "macos")]
            RunEvent::Reopen { has_visible_windows: false, .. } => show_window(app),
            _ => {}
        });
}

/// Menampilkan jendela utama dan mengakhiri mode mini.
fn show_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
    if let Some(mini) = app.get_webview_window(mini::LABEL) {
        let _ = mini.close();
    }
}
