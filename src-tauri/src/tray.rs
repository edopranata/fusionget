use crate::show_window;
use fusionget_core::Manager;
use tauri::menu::{MenuBuilder, MenuItemBuilder};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Manager as _};

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let item = |id: &str, label: &str| MenuItemBuilder::with_id(id, label).build(app);
    let menu = MenuBuilder::new(app)
        .item(&item("show", "Tampilkan FusionGet")?)
        .separator()
        .item(&item("pause", "Jeda semua")?)
        .item(&item("resume", "Lanjutkan semua")?)
        .separator()
        .item(&item("quit", "Keluar")?)
        .build()?;

    let mut tray = TrayIconBuilder::with_id("main").tooltip("FusionGet").menu(&menu);
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.on_menu_event(|app, event| {
        let manager = app.state::<Manager>().inner().clone();
        match event.id().as_ref() {
            "show" => show_window(app),
            "quit" => app.exit(0),
            action @ ("pause" | "resume") => {
                let pause = action == "pause";
                tauri::async_runtime::spawn(async move {
                    let result = if pause { manager.pause_all().await } else { manager.resume_all().await };
                    if let Err(e) = result {
                        eprintln!("aksi tray gagal: {e}");
                    }
                });
            }
            _ => {}
        }
    })
    .build(app)?;
    Ok(())
}
