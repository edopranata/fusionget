use crate::error::{Error, Result};
use crate::filename;
use reqwest::header::{self, HeaderMap, HeaderValue};
use reqwest::{Client, RequestBuilder, Response, StatusCode, Url};
use url::Origin;
use std::time::Duration;

/// Klien HTTP beserta header sesi browser (cookie, referer, user agent).
#[derive(Clone)]
pub(crate) struct Fetcher {
    pub client: Client,
    pub headers: HeaderMap,
    /// Cookie hanya untuk asal ini, agar tidak bocor ke server lain yang disebut manifes.
    pub cookies: Option<(Origin, HeaderValue)>,
}

impl Fetcher {
    pub fn get(&self, url: Url) -> RequestBuilder {
        let cookies = self.cookies.as_ref().filter(|(origin, _)| *origin == url.origin());
        let request =
            self.client.get(url).headers(self.headers.clone()).header(header::ACCEPT_ENCODING, "identity");
        match cookies {
            Some((_, cookies)) => request.header(header::COOKIE, cookies.clone()),
            None => request,
        }
    }
}

pub(crate) struct Probe {
    pub total: Option<u64>,
    pub resumable: bool,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    pub file_name: String,
    pub is_html: bool,
}

/// Memakai `GET Range: bytes=0-0`, bukan HEAD: banyak server menolak HEAD atau
/// mengiklankan Accept-Ranges yang tidak benar-benar berfungsi.
pub(crate) async fn probe(fetcher: &Fetcher, url: &str) -> Result<Probe> {
    let url = Url::parse(url).map_err(|_| Error::InvalidUrl)?;
    let request = |ranged: bool| {
        let request = fetcher.get(url.clone());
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
        is_html: text(headers, header::CONTENT_TYPE).is_some_and(|value| is_html(&value)),
    })
}

pub(crate) fn is_html(mime: &str) -> bool {
    let mime = mime.split(';').next().unwrap_or_default().trim();
    mime.eq_ignore_ascii_case("text/html") || mime.eq_ignore_ascii_case("application/xhtml+xml")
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
