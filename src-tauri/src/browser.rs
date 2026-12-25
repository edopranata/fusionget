//! Mendaftarkan `fusionget-host` ke browser berbasis Chromium.

use std::io;
use std::path::{Path, PathBuf};

const HOST_NAME: &str = "com.fusionget.host";
/// Berasal dari `key` di extension/manifest.json. Tambahkan ID Chrome Web Store setelah terbit.
const EXTENSION_IDS: [&str; 1] = ["ogbncnjollaefdfanpggbgekclehoafg"];

pub fn register(data_dir: &Path) -> io::Result<()> {
    let exe = std::env::current_exe()?;
    let mut host = exe.with_file_name(format!("fusionget-host{}", std::env::consts::EXE_SUFFIX));
    let mut app = exe;
    if let Some(image) = std::env::var_os("APPIMAGE") {
        // Isi AppImage hanya ada selama aplikasi berjalan, jadi host disalin keluar.
        let copy = data_dir.join("fusionget-host");
        let fresh = data_dir.join("fusionget-host.new");
        std::fs::copy(&host, &fresh)?;
        std::fs::rename(&fresh, &copy)?;
        host = copy;
        app = image.into();
    }
    if !host.is_file() {
        return Err(io::Error::new(io::ErrorKind::NotFound, format!("{} tidak ada", host.display())));
    }
    std::fs::write(data_dir.join("app-path"), app.to_string_lossy().as_bytes())?;

    let manifest = serde_json::to_vec_pretty(&serde_json::json!({
        "name": HOST_NAME,
        "description": "FusionGet",
        "path": host,
        "type": "stdio",
        "allowed_origins": EXTENSION_IDS.map(|id| format!("chrome-extension://{id}/")),
    }))?;
    install(data_dir, &manifest)
}

#[cfg(windows)]
fn install(data_dir: &Path, manifest: &[u8]) -> io::Result<()> {
    let path: PathBuf = data_dir.join(format!("{HOST_NAME}.json"));
    std::fs::write(&path, manifest)?;
    let user = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
    for browser in [r"Google\Chrome", r"Microsoft\Edge", "Chromium", r"BraveSoftware\Brave-Browser"] {
        let (key, _) = user.create_subkey(format!(r"Software\{browser}\NativeMessagingHosts\{HOST_NAME}"))?;
        key.set_value("", &path.to_string_lossy().as_ref())?;
    }
    Ok(())
}

#[cfg(unix)]
fn install(_: &Path, manifest: &[u8]) -> io::Result<()> {
    #[cfg(target_os = "macos")]
    let browsers = ["Google/Chrome", "Microsoft Edge", "Chromium", "BraveSoftware/Brave-Browser"];
    #[cfg(not(target_os = "macos"))]
    let browsers = ["google-chrome", "microsoft-edge", "chromium", "BraveSoftware/Brave-Browser"];
    let config: PathBuf = dirs::config_dir().ok_or(io::ErrorKind::NotFound)?;
    // Hanya browser yang memang terpasang.
    for profile in browsers.map(|b| config.join(b)).into_iter().filter(|p| p.is_dir()) {
        let dir = profile.join("NativeMessagingHosts");
        std::fs::create_dir_all(&dir)?;
        std::fs::write(dir.join(format!("{HOST_NAME}.json")), manifest)?;
    }
    Ok(())
}
