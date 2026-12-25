//! Perantara native messaging: browser <-> stdin/stdout <-> IPC <-> FusionGet.
//! stdout hanya boleh berisi pesan protokol.

// Proses ini hanya membuat segelintir jawaban; ukurannya tidak penting.
#![allow(clippy::result_large_err)]

use fusionget_ipc::{app_path_file, endpoint, read, write, Reply, Request};
use std::io::{self, stdin, stdout, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

const START_TIMEOUT: Duration = Duration::from_secs(8);
const REPLY_TIMEOUT: Duration = Duration::from_secs(12);

fn main() -> io::Result<()> {
    loop {
        let request = match read::<Request>(stdin().lock()) {
            Ok(Some(request)) => request,
            Ok(None) => return Ok(()),
            Err(e) => return write(stdout().lock(), &Reply::invalid_message(e)),
        };
        let reply = forward(request).unwrap_or_else(|failure| failure);
        write(stdout().lock(), &reply)?;
    }
}

fn forward(request: Request) -> Result<Reply, Reply> {
    let path = endpoint().ok_or_else(|| connection("user data folder not found"))?;
    let mut stream = match (connect(&path), &request) {
        (Ok(stream), _) => stream,
        // Hanya unduhan yang boleh membuka aplikasi.
        (Err(_), Request::Ping | Request::Inspect(_)) => return Err(Reply::failure("appClosed", None, "FusionGet is not running")),
        (Err(_), _) => {
            launch()?;
            wait_for_app(&path)?
        }
    };

    // Named pipe Windows tidak punya batas waktu baca, jadi tunggu lewat thread.
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let reply = write(&mut stream, &request).and_then(|()| read::<Reply>(&mut stream));
        let _ = sender.send(reply);
    });
    match receiver.recv_timeout(REPLY_TIMEOUT) {
        Ok(Ok(Some(reply))) => Ok(reply),
        Ok(Ok(None)) => Err(connection("closed by the app")),
        Ok(Err(e)) => Err(connection(e)),
        Err(_) => Err(Reply::failure("appTimeout", None, "FusionGet took too long to answer")),
    }
}

fn connection(error: impl ToString) -> Reply {
    let detail = error.to_string();
    Reply::failure("connection", Some(detail.clone()), format!("Connection to FusionGet failed: {detail}"))
}

trait Stream: Read + Write + Send {}
impl<T: Read + Write + Send> Stream for T {}

#[cfg(unix)]
fn connect(path: &Path) -> io::Result<Box<dyn Stream>> {
    Ok(Box::new(std::os::unix::net::UnixStream::connect(path)?))
}

#[cfg(windows)]
fn connect(path: &Path) -> io::Result<Box<dyn Stream>> {
    const ERROR_PIPE_BUSY: i32 = 231;
    let deadline = Instant::now() + Duration::from_secs(1);
    loop {
        match std::fs::OpenOptions::new().read(true).write(true).open(path) {
            Ok(pipe) => return Ok(Box::new(pipe)),
            Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY) && Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(30));
            }
            Err(e) => return Err(e),
        }
    }
}

fn wait_for_app(path: &Path) -> Result<Box<dyn Stream>, Reply> {
    let deadline = Instant::now() + START_TIMEOUT;
    while Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(100));
        if let Ok(stream) = connect(path) {
            return Ok(stream);
        }
    }
    Err(Reply::failure("appTimeout", None, "FusionGet took too long to open"))
}

fn launch() -> Result<(), Reply> {
    let app = app_path_file()
        .and_then(|file| std::fs::read_to_string(file).ok())
        .map(|path| PathBuf::from(path.trim()))
        .filter(|app| app.is_file())
        .ok_or_else(|| Reply::failure("appMoved", None, "FusionGet was not found; open it once yourself"))?;
    spawn_detached(&app).map_err(|e| {
        let detail = e.to_string();
        Reply::failure("appLaunch", Some(detail.clone()), format!("FusionGet couldn't be opened: {detail}"))
    })
}

#[cfg(unix)]
fn spawn_detached(app: &Path) -> io::Result<()> {
    use std::os::unix::process::CommandExt;
    // Di macOS, `open` membuat aplikasi berdiri sendiri, bukan sebagai anak proses browser.
    let bundle = app.ancestors().find(|p| p.extension().is_some_and(|e| e == "app"));
    let mut command = match bundle {
        Some(bundle) if cfg!(target_os = "macos") => {
            let mut open = Command::new("/usr/bin/open");
            open.arg(bundle);
            open
        }
        _ => Command::new(app),
    };
    quiet(&mut command).process_group(0).spawn().map(drop)
}

#[cfg(windows)]
fn spawn_detached(app: &Path) -> io::Result<()> {
    use std::os::windows::process::CommandExt;
    const DETACHED_PROCESS: u32 = 0x8;
    const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;
    // Tanpa breakaway, browser ikut menutup FusionGet saat host selesai.
    quiet(&mut Command::new(app))
        .creation_flags(DETACHED_PROCESS | CREATE_BREAKAWAY_FROM_JOB)
        .spawn()
        .or_else(|_| quiet(&mut Command::new(app)).creation_flags(DETACHED_PROCESS).spawn())
        .map(drop)
}

/// stdout milik protokol, jadi tidak boleh diwariskan ke aplikasi.
fn quiet(command: &mut Command) -> &mut Command {
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
}
