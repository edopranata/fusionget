use crate::{language, show_window};
use fusionget_core::{Language, Manager};
use tauri::menu::{Menu, MenuBuilder, MenuItemBuilder};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Manager as _, Wry};

fn menu(app: &AppHandle, language: Language) -> tauri::Result<Menu<Wry>> {
    let [show, pause, resume, quit] = match language::resolve(language) {
        Language::Id => ["Tampilkan FusionGet", "Jeda semua", "Lanjutkan semua", "Keluar"],
        _ => ["Show FusionGet", "Pause all", "Resume all", "Quit"],
    };
    let item = |id: &str, label: &str| MenuItemBuilder::with_id(id, label).build(app);
    MenuBuilder::new(app)
        .item(&item("show", show)?)
        .separator()
        .item(&item("pause", pause)?)
        .item(&item("resume", resume)?)
        .separator()
        .item(&item("quit", quit)?)
        .build()
}

pub fn translate(app: &AppHandle, language: Language) -> tauri::Result<()> {
    match app.tray_by_id("main") {
        Some(tray) => tray.set_menu(Some(menu(app, language)?)),
        None => Ok(()),
    }
}

pub fn create(app: &AppHandle, language: Language) -> tauri::Result<()> {
    let menu = menu(app, language)?;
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
