use crate::error::{Error, Result};
use crate::filename;
use reqwest::header::{self, HeaderMap};
use reqwest::{Client, Response, StatusCode};
use std::time::Duration;

pub(crate) struct Probe {
    pub total: Option<u64>,
    pub resumable: bool,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    pub file_name: String,
}

/// Memakai `GET Range: bytes=0-0`, bukan HEAD: banyak server menolak HEAD atau
/// mengiklankan Accept-Ranges yang tidak benar-benar berfungsi.
pub(crate) async fn probe(client: &Client, url: &str) -> Result<Probe> {
    let request = |ranged: bool| {
        let request = client.get(url).header(header::ACCEPT_ENCODING, "identity");
        if ranged { request.header(header::RANGE, "bytes=0-0") } else { request }
    };
    let mut response = request(true).send().await?;
    if !response.status().is_success() {
        // Termasuk 416 untuk file kosong dan server yang menolak Range.
        response = request(false).send().await?;
    }
    let response = check_status(response)?;
    let headers = response.headers();
    let range_total = (response.status() == StatusCode::PARTIAL_CONTENT)
        .then(|| content_range(headers))
        .flatten()
        .map(|(_, total)| total);
    let total = match range_total {
        Some(total) => Some(total),
        None if response.status() == StatusCode::OK => content_length(headers),
        None => None,
    };
    let file_name = text(headers, header::CONTENT_DISPOSITION)
        .and_then(|value| filename::from_disposition(&value))
        .unwrap_or_else(|| filename::from_url(response.url()));

    Ok(Probe {
        total,
        resumable: range_total.is_some_and(|total| total > 0),
        etag: text(headers, header::ETAG),
        last_modified: text(headers, header::LAST_MODIFIED),
        file_name,
    })
}

pub(crate) fn check_status(response: Response) -> Result<Response> {
    if response.status().is_success() {
        return Ok(response);
    }
    let retry_after = text(response.headers(), header::RETRY_AFTER)
        .and_then(|value| value.parse().ok())
        .map(Duration::from_secs);
    Err(Error::Http { status: response.status().as_u16(), retry_after })
}

pub(crate) fn content_length(headers: &HeaderMap) -> Option<u64> {
    text(headers, header::CONTENT_LENGTH)?.parse().ok()
}

/// `bytes 0-0/123` menjadi `(0, 123)`.
pub(crate) fn content_range(headers: &HeaderMap) -> Option<(u64, u64)> {
    let value = text(headers, header::CONTENT_RANGE)?;
    let (range, total) = value.strip_prefix("bytes ")?.split_once('/')?;
    let (start, _) = range.split_once('-')?;
    Some((start.trim().parse().ok()?, total.trim().parse().ok()?))
}

pub(crate) fn text(headers: &HeaderMap, name: header::HeaderName) -> Option<String> {
    let bytes = headers.get(name)?.as_bytes();
    Some(String::from_utf8_lossy(bytes).trim().to_owned())
}
