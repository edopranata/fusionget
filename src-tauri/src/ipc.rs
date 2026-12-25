//! Menerima permintaan dari `fusionget-host`.

use fusionget_core::{BrowserDownload, Error, Failure, Kind, Manager};
use fusionget_ipc::{body_length, encode, endpoint, Add, Media, Reply, Request};
use std::io;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

const READ_TIMEOUT: Duration = Duration::from_secs(5);

#[cfg(unix)]
pub async fn serve(manager: Manager) -> io::Result<()> {
    let path = endpoint().ok_or(io::ErrorKind::NotFound)?;
    // Sisa sesi sebelumnya; plugin single-instance menjamin tidak ada instance lain.
    match std::fs::remove_file(&path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    let listener = tokio::net::UnixListener::bind(&path)?;
    loop {
        let (stream, _) = listener.accept().await?;
        spawn(stream, manager.clone());
    }
}

#[cfg(windows)]
pub async fn serve(manager: Manager) -> io::Result<()> {
    use tokio::net::windows::named_pipe::ServerOptions;
    let path = endpoint().ok_or(io::ErrorKind::NotFound)?;
    // `first_pipe_instance` menolak bila nama pipe sudah dipakai proses lain.
    let mut pipe = ServerOptions::new().first_pipe_instance(true).create(&path)?;
    loop {
        pipe.connect().await?;
        let next = ServerOptions::new().create(&path)?;
        spawn(std::mem::replace(&mut pipe, next), manager.clone());
    }
}

fn spawn(stream: impl AsyncRead + AsyncWrite + Unpin + Send + 'static, manager: Manager) {
    tokio::spawn(async move {
        if let Err(e) = handle(stream, manager).await {
            eprintln!("koneksi browser gagal: {e}");
        }
    });
}

fn convert(add: Add) -> BrowserDownload {
    BrowserDownload {
        url: add.url,
        file_name: add.file_name,
        referrer: add.referrer,
        user_agent: add.user_agent,
        cookies: add.cookies,
        size: add.size,
        mime: add.mime,
        kind: add.kind.as_deref().map_or(Kind::File, Kind::parse),
        height: add.height,
    }
}

fn failure(error: Error) -> Reply {
    let Failure { code, detail } = (&error).into();
    Reply::failure(&code, detail, error)
}

async fn handle(mut stream: impl AsyncRead + AsyncWrite + Unpin, manager: Manager) -> io::Result<()> {
    let request = tokio::time::timeout(READ_TIMEOUT, async {
        let mut header = [0; 4];
        stream.read_exact(&mut header).await?;
        let mut body = vec![0; body_length(header)?];
        stream.read_exact(&mut body).await?;
        io::Result::Ok(body)
    })
    .await??;
    let reply = match serde_json::from_slice(&request) {
        Ok(Request::Ping) => Reply::success(),
        Ok(Request::Add(add)) => match manager.add_from_browser(convert(add)).await {
            Ok(_) => Reply::success(),
            Err(e) => failure(e),
        },
        Ok(Request::Inspect(add)) => match manager.inspect(convert(add)).await {
            Ok(found) => {
                let heights = found.qualities.iter().filter_map(|q| q.height).collect();
                let media = Media { duration: found.duration, heights, children: found.children };
                Reply { media: Some(media), ..Reply::success() }
            }
            Err(e) => failure(e),
        },
        Err(e) => Reply::invalid_message(e),
    };
    stream.write_all(&encode(&reply)?).await?;
    stream.flush().await?;
    // Tunggu host menutup lebih dulu; di Windows, menutup pipe membuang data yang belum dibaca.
    let _ = tokio::time::timeout(READ_TIMEOUT, stream.read(&mut [0])).await;
    Ok(())
}
