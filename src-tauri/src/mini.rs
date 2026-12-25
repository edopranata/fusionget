//! Mode mini: jendela kecil yang selalu di atas, menggantikan jendela utama.

use crate::show_window;
use fusionget_core::Failure;
use std::sync::Mutex;
use tauri::{AppHandle, LogicalSize, Manager, PhysicalPosition, WebviewUrl, WebviewWindowBuilder, Wry};

pub const LABEL: &str = "mini";
const SIZE: LogicalSize<f64> = LogicalSize::new(360.0, 260.0);
const MARGIN: f64 = 24.0;

/// Tempat terakhir pengguna meletakkannya, selama aplikasi berjalan.
#[derive(Default)]
pub struct Position(Mutex<Option<PhysicalPosition<i32>>>);

impl Position {
    pub fn remember(&self, position: PhysicalPosition<i32>) {
        *self.0.lock().unwrap() = Some(position);
    }
}

// Async, karena membuat jendela di command biasa membuat aplikasi macet di Windows.
#[tauri::command]
pub async fn open_mini(app: AppHandle) -> Result<(), Failure> {
    let opened = match app.get_webview_window(LABEL) {
        Some(window) => window.set_focus(),
        None => create(&app),
    };
    opened.map_err(|e| Failure::new("other", Some(e.to_string())))?;
    if let Some(main) = app.get_webview_window("main") {
        let _ = main.hide();
    }
    Ok(())
}

#[tauri::command]
pub async fn close_mini(app: AppHandle) {
    show_window(&app);
}

fn create(app: &AppHandle) -> tauri::Result<()> {
    let window = WebviewWindowBuilder::<Wry, _>::new(app, LABEL, WebviewUrl::default())
        .title("FusionGet")
        .inner_size(SIZE.width, SIZE.height)
        .min_inner_size(280.0, 120.0)
        .maximizable(false)
        .always_on_top(true)
        .visible(false)
        .build()?;
    if let Some(position) = place(app)? {
        window.set_position(position)?;
    }
    window.show()?;
    window.set_focus()
}

/// Posisi terakhir bila layarnya masih ada, atau pojok kanan bawah layar jendela utama.
fn place(app: &AppHandle) -> tauri::Result<Option<PhysicalPosition<i32>>> {
    let last = *app.state::<Position>().0.lock().unwrap();
    if let Some(last) = last {
        if app.monitor_from_point(last.x.into(), last.y.into())?.is_some() {
            return Ok(Some(last));
        }
    }
    let current = app.get_webview_window("main").and_then(|main| main.current_monitor().ok().flatten());
    let Some(monitor) = current.or(app.primary_monitor()?) else { return Ok(None) };
    let (area, scale) = (monitor.work_area(), monitor.scale_factor());
    let size = SIZE.to_physical::<i32>(scale);
    // Bilah judul tidak termasuk ukuran di atas.
    let (margin, title_bar) = ((MARGIN * scale) as i32, (32.0 * scale) as i32);
    Ok(Some(PhysicalPosition::new(
        area.position.x + area.size.width as i32 - size.width - margin,
        area.position.y + area.size.height as i32 - size.height - title_bar - margin,
    )))
}
