//! Mengubah manifes HLS dan DASH menjadi daftar potongan yang harus diunduh.

use crate::error::{Error, Result};
use crate::model::{Inspection, Kind, Quality};
use crate::probe::{self, Fetcher};
use dash_mpd_core::{AdaptationSet, BaseURL, Period, Representation, SegmentTemplate, MPD};
use m3u8_rs::{AlternativeMediaType, KeyMethod, MediaPlaylist, Playlist};
use reqwest::Url;

const MAX_MANIFEST: usize = 10 * 1024 * 1024;
const MAX_FRAGMENTS: usize = 100_000;
/// Media satu file dipecah agar tetap bisa diunduh paralel dan dilanjutkan.
const RANGE_SIZE: u64 = 4 * 1024 * 1024;

pub(crate) struct Plan {
    /// Video dulu, lalu audio bila terpisah.
    pub tracks: Vec<Vec<Fragment>>,
    pub extension: &'static str,
}

#[derive(Clone)]
pub(crate) struct Fragment {
    pub url: Url,
    /// Awal dan panjang.
    pub range: Option<(u64, u64)>,
    pub key: Option<(Url, [u8; 16])>,
}

impl Plan {
    /// Tanda bentuk stream; URL tidak ikut karena sering memuat token yang berganti.
    pub fn fingerprint(&self) -> String {
        let tracks = self.tracks.iter().map(|track| {
            let ranges: u64 = track.iter().filter_map(|f| f.range).map(|(_, length)| length).sum();
            format!("{}:{ranges}", track.len())
        });
        format!("{} {}", self.extension, tracks.collect::<Vec<_>>().join(" "))
    }
}

pub(crate) async fn load(
    fetcher: &Fetcher,
    url: &str,
    kind: Kind,
    height: Option<u32>,
) -> Result<(Inspection, Plan)> {
    let (url, text) = fetch_text(fetcher, Url::parse(url).map_err(|_| Error::InvalidUrl)?).await?;
    let (inspection, plan) = match kind {
        Kind::Hls => load_hls(fetcher, url, &text, height).await?,
        Kind::Dash => load_dash(fetcher, url, &text, height).await?,
        Kind::File => return Err(unsupported("Bukan stream")),
    };
    let count: usize = plan.tracks.iter().map(Vec::len).sum();
    if plan.tracks.iter().any(Vec::is_empty) || count > MAX_FRAGMENTS {
        return Err(unsupported("Stream kosong atau terlalu panjang"));
    }
    Ok((inspection, plan))
}

async fn fetch_text(fetcher: &Fetcher, url: Url) -> Result<(Url, String)> {
    let mut response = probe::check_status(fetcher.get(url).send().await?)?;
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        body.extend_from_slice(&chunk);
        if body.len() > MAX_MANIFEST {
            return Err(unsupported("Manifes terlalu besar"));
        }
    }
    Ok((response.url().clone(), String::from_utf8_lossy(&body).into_owned()))
}

fn unsupported(message: &str) -> Error {
    Error::Unsupported(message.into())
}

/// Hanya http/https, agar manifes tidak bisa menunjuk ke file lokal.
fn join(base: &Url, reference: &str) -> Result<Url> {
    match base.join(reference) {
        Ok(url) if matches!(url.scheme(), "http" | "https") => Ok(url),
        _ => Err(unsupported("Manifes memuat alamat yang tidak valid")),
    }
}

/// Kualitas tertinggi yang tidak melebihi permintaan; bila tidak ada, yang terendah.
fn choose<T>(items: Vec<T>, wanted: Option<u32>, quality: impl Fn(&T) -> Quality) -> Option<T> {
    let limit = wanted.unwrap_or(u32::MAX);
    let fits = |item: &T| quality(item).height.unwrap_or(0) <= limit;
    let (fitting, larger): (Vec<T>, Vec<T>) = items.into_iter().partition(fits);
    let rank = |item: &T| (quality(item).height, quality(item).bandwidth);
    match fitting.into_iter().max_by_key(rank) {
        Some(item) => Some(item),
        None => larger.into_iter().min_by_key(|item| quality(item).height),
    }
}

/// Satu pilihan per resolusi, dari yang tertinggi.
fn summarize(mut qualities: Vec<Quality>) -> Vec<Quality> {
    qualities.sort_by_key(|q| std::cmp::Reverse((q.height, q.bandwidth)));
    qualities.dedup_by_key(|q| q.height);
    qualities
}

// ---------------------------------------------------------------- HLS

async fn load_hls(fetcher: &Fetcher, url: Url, text: &str, height: Option<u32>) -> Result<(Inspection, Plan)> {
    let parse = |text: &str| {
        m3u8_rs::parse_playlist_res(text.as_bytes()).map_err(|_| unsupported("Playlist HLS tidak bisa dibaca"))
    };
    let master = match parse(text)? {
        Playlist::MediaPlaylist(playlist) => {
            let (track, duration) = hls_track(&url, text, playlist)?;
            let inspection = Inspection { duration: Some(duration), qualities: vec![], children: vec![] };
            return Ok((inspection, Plan { tracks: vec![track], extension: "mp4" }));
        }
        Playlist::MasterPlaylist(master) => master,
    };

    let quality = |v: &m3u8_rs::VariantStream| Quality {
        height: v.resolution.map(|r| r.height as u32),
        bandwidth: Some(v.bandwidth),
    };
    let mut variants: Vec<_> = master.variants.into_iter().filter(|v| !v.is_i_frame).collect();
    if variants.iter().any(|v| v.resolution.is_some()) {
        // Sisanya varian khusus audio.
        variants.retain(|v| v.resolution.is_some());
    }
    let renditions = master.alternatives.iter().filter_map(|a| a.uri.as_deref());
    let children = variants
        .iter()
        .map(|v| v.uri.as_str())
        .chain(renditions)
        .filter_map(|uri| join(&url, uri).ok())
        .map(String::from)
        .collect();
    let qualities = summarize(variants.iter().map(quality).collect());
    let variant = choose(variants, height, quality).ok_or_else(|| unsupported("Playlist HLS tidak memuat video"))?;

    // Tanpa URI, audionya sudah menyatu di dalam varian video.
    let audio = master
        .alternatives
        .iter()
        .filter(|a| a.media_type == AlternativeMediaType::Audio && Some(&a.group_id) == variant.audio.as_ref())
        .max_by_key(|a| a.default)
        .and_then(|a| a.uri.as_deref());

    let mut tracks = Vec::new();
    let mut duration = None;
    for uri in std::iter::once(variant.uri.as_str()).chain(audio) {
        let (url, text) = fetch_text(fetcher, join(&url, uri)?).await?;
        let Playlist::MediaPlaylist(playlist) = parse(&text)? else {
            return Err(unsupported("Playlist HLS tidak bisa dibaca"));
        };
        let (track, length) = hls_track(&url, &text, playlist)?;
        tracks.push(track);
        duration.get_or_insert(length);
    }
    Ok((Inspection { duration, qualities, children }, Plan { tracks, extension: "mp4" }))
}

fn hls_track(base: &Url, text: &str, playlist: MediaPlaylist) -> Result<(Vec<Fragment>, f64)> {
    // Parser hanya menyimpan satu kunci per segmen, jadi DRM diperiksa dari teks aslinya.
    let protected = text.lines().filter(|line| line.starts_with("#EXT-X-KEY:")).any(|line| {
        line.contains("METHOD=SAMPLE-AES") || (line.contains("KEYFORMAT=") && !line.contains("KEYFORMAT=\"identity\""))
    });
    if protected {
        return Err(Error::Protected);
    }
    if !playlist.end_list {
        return Err(Error::Live);
    }

    let duration = playlist.segments.iter().map(|s| f64::from(s.duration)).sum();
    let mut fragments = Vec::new();
    let mut key: Option<(Url, Option<[u8; 16]>)> = None;
    let mut map = None;
    let mut next_offset = 0;
    for (index, segment) in playlist.segments.iter().enumerate() {
        // Kunci berlaku sampai ada tag kunci berikutnya.
        if let Some(tag) = &segment.key {
            key = match (&tag.method, &tag.uri) {
                (KeyMethod::None, _) => None,
                (KeyMethod::AES128, Some(uri)) => {
                    Some((join(base, uri)?, tag.iv.as_deref().map(parse_iv).transpose()?))
                }
                _ => return Err(Error::Protected),
            };
        }
        let sequence = u128::from(playlist.media_sequence + index as u64).to_be_bytes();
        let key = key.clone().map(|(url, iv)| (url, iv.unwrap_or(sequence)));

        if let Some(tag) = segment.map.as_ref().filter(|tag| map.as_ref() != Some(*tag)) {
            if map.is_some() {
                return Err(unsupported("Stream dengan format yang berganti di tengah belum didukung"));
            }
            let range = tag.byte_range.as_ref().map(|r| (r.offset.unwrap_or(0), r.length));
            fragments.push(Fragment { url: join(base, &tag.uri)?, range, key: key.clone() });
            map = Some(tag.clone());
        }
        let range = segment.byte_range.as_ref().map(|r| (r.offset.unwrap_or(next_offset), r.length));
        next_offset = range.map_or(0, |(offset, length)| offset.saturating_add(length));
        fragments.push(Fragment { url: join(base, &segment.uri)?, range, key });
    }
    Ok((fragments, duration))
}

fn parse_iv(text: &str) -> Result<[u8; 16]> {
    let hex = text.trim_start_matches("0x").trim_start_matches("0X");
    u128::from_str_radix(hex, 16)
        .map(u128::to_be_bytes)
        .map_err(|_| unsupported("Kunci enkripsi HLS tidak valid"))
}

// ---------------------------------------------------------------- DASH

struct Track<'a> {
    set: &'a AdaptationSet,
    representation: &'a Representation,
}

impl Track<'_> {
    fn quality(&self) -> Quality {
        Quality {
            height: self.representation.height.or(self.set.height).map(|h| h as u32),
            bandwidth: self.representation.bandwidth,
        }
    }

    fn mime(&self) -> &str {
        let set = self.set.mimeType.as_deref().or(self.set.contentType.as_deref());
        self.representation.mimeType.as_deref().or(set).unwrap_or_default()
    }
}

async fn load_dash(fetcher: &Fetcher, url: Url, text: &str, height: Option<u32>) -> Result<(Inspection, Plan)> {
    let mpd = dash_mpd_core::parse(text).map_err(|_| unsupported("Manifes DASH tidak bisa dibaca"))?;
    if mpd.mpdtype.as_deref() == Some("dynamic") {
        return Err(Error::Live);
    }
    let [period] = mpd.periods.as_slice() else {
        return Err(unsupported("DASH dengan beberapa periode belum didukung"));
    };
    let tracks_of = |prefix: &str| -> Vec<Track> {
        let all = period.adaptations.iter().flat_map(|set| {
            set.representations.iter().map(move |representation| Track { set, representation })
        });
        all.filter(|track| track.mime().starts_with(prefix)).collect()
    };
    let videos = tracks_of("video");
    let qualities = summarize(videos.iter().map(Track::quality).collect());
    let video = choose(videos, height, Track::quality);
    let audio = {
        let audios = tracks_of("audio");
        // Bahasa pertama di manifes adalah bahasa utama.
        let language = audios.first().and_then(|track| track.set.lang.clone());
        let main = audios.into_iter().filter(|track| track.set.lang == language).collect();
        choose(main, None, Track::quality)
    };
    let duration = period.duration.or(mpd.mediaPresentationDuration).map(|d| d.as_secs_f64());
    let webm = |track: &Track| track.mime().ends_with("/webm");
    let extension = match (&video, &audio) {
        (None, Some(track)) if !webm(track) => "m4a",
        (video, audio) => {
            let formats: Vec<bool> = video.iter().chain(audio).map(webm).collect();
            match (formats.contains(&true), formats.contains(&false)) {
                (true, false) => "webm",
                (true, true) => "mkv",
                _ => "mp4",
            }
        }
    };

    let mut tracks = Vec::new();
    for track in video.iter().chain(&audio) {
        let protected = [&period.ContentProtection, &track.set.ContentProtection, &track.representation.ContentProtection];
        if protected.iter().any(|list| !list.is_empty()) || !mpd.ContentProtection.is_empty() {
            return Err(Error::Protected);
        }
        tracks.push(dash_track(fetcher, &url, &mpd, period, track, duration).await?);
    }
    if tracks.is_empty() {
        return Err(unsupported("Manifes DASH tidak memuat video"));
    }
    Ok((Inspection { duration, qualities, children: vec![] }, Plan { tracks, extension }))
}

async fn dash_track(
    fetcher: &Fetcher,
    url: &Url,
    mpd: &MPD,
    period: &Period,
    track: &Track<'_>,
    duration: Option<f64>,
) -> Result<Vec<Fragment>> {
    let (set, representation) = (track.set, track.representation);
    let mut base = url.clone();
    let levels: [&[BaseURL]; 4] = [&mpd.base_url, &period.BaseURL, &set.BaseURL, &representation.BaseURL];
    for level in levels.iter().filter_map(|level| level.first()) {
        base = join(&base, level.base.trim())?;
    }

    let templates: Vec<&SegmentTemplate> =
        [&representation.SegmentTemplate, &set.SegmentTemplate, &period.SegmentTemplate].into_iter().flatten().collect();
    if !templates.is_empty() {
        return template_fragments(&base, representation, &templates, duration);
    }
    let list = representation.SegmentList.as_ref().or(set.SegmentList.as_ref()).or(period.SegmentList.as_ref());
    if let Some(list) = list {
        let initialization = list.Initialization.iter().map(|i| (i.sourceURL.as_deref(), i.range.as_deref()));
        let media = list.segment_urls.iter().map(|s| (s.media.as_deref(), s.mediaRange.as_deref()));
        return initialization
            .chain(media)
            .map(|(source, range)| {
                Ok(Fragment {
                    url: source.map_or_else(|| Ok(base.clone()), |source| join(&base, source))?,
                    range: range.map(parse_range).transpose()?,
                    key: None,
                })
            })
            .collect();
    }

    // SegmentBase atau BaseURL saja: seluruh trek ada di satu file.
    let found = probe::probe(fetcher, base.as_str()).await?;
    let ranges = match found.total.filter(|_| found.resumable) {
        Some(total) => (0..total)
            .step_by(RANGE_SIZE as usize)
            .map(|start| Some((start, RANGE_SIZE.min(total - start))))
            .collect(),
        None => vec![None],
    };
    Ok(ranges.into_iter().map(|range| Fragment { url: base.clone(), range, key: None }).collect())
}

fn parse_range(text: &str) -> Result<(u64, u64)> {
    let parsed = text.split_once('-').and_then(|(a, b)| Some((a.parse().ok()?, b.parse::<u64>().ok()?)));
    match parsed {
        Some((start, end)) if end >= start => Ok((start, end - start + 1)),
        _ => Err(unsupported("Manifes DASH memuat rentang yang tidak valid")),
    }
}

fn template_fragments(
    base: &Url,
    representation: &Representation,
    templates: &[&SegmentTemplate],
    duration: Option<f64>,
) -> Result<Vec<Fragment>> {
    // Atribut di tingkat lebih dalam menimpa yang di atasnya.
    fn inherit<'a, T>(templates: &[&'a SegmentTemplate], get: impl Fn(&'a SegmentTemplate) -> Option<T>) -> Option<T> {
        templates.iter().find_map(|t| get(t))
    }
    let media = inherit(templates, |t| t.media.as_deref()).ok_or_else(|| unsupported("Manifes DASH tidak lengkap"))?;
    let timescale = inherit(templates, |t| t.timescale).unwrap_or(1).max(1) as f64;
    let first = inherit(templates, |t| t.startNumber).unwrap_or(1);
    let fragment = |template: &str, number: u64, time: u64| {
        let url = join(base, &expand(template, representation, number, time))?;
        Ok::<_, Error>(Fragment { url, range: None, key: None })
    };

    let mut fragments = Vec::new();
    if let Some(initialization) = inherit(templates, |t| t.initialization.as_deref()) {
        fragments.push(fragment(initialization, first, 0)?);
    }
    if let Some(timeline) = inherit(templates, |t| t.SegmentTimeline.as_ref()) {
        let (mut number, mut time) = (first, 0);
        for (index, entry) in timeline.segments.iter().enumerate() {
            time = entry.t.unwrap_or(time);
            let repeat = match entry.r.unwrap_or(0) {
                // Negatif: ulangi sampai entri berikutnya atau akhir media.
                r if r < 0 => {
                    let next = timeline.segments.get(index + 1).and_then(|next| next.t);
                    let end = next.or(duration.map(|d| (d * timescale) as u64)).unwrap_or(time);
                    end.saturating_sub(time).div_ceil(entry.d.max(1)).max(1)
                }
                r => r as u64 + 1,
            };
            if fragments.len() as u64 + repeat > MAX_FRAGMENTS as u64 {
                return Err(unsupported("Stream terlalu panjang"));
            }
            for _ in 0..repeat {
                fragments.push(fragment(media, number, time)?);
                number += 1;
                time += entry.d;
            }
        }
        return Ok(fragments);
    }

    let length = inherit(templates, |t| t.duration).filter(|d| *d > 0.0).zip(duration);
    let by_duration = length.map(|(each, total)| (total * timescale / each).ceil() as u64);
    let by_number = inherit(templates, |t| t.endNumber).map(|end| (end + 1).saturating_sub(first));
    let count = by_number.or(by_duration).unwrap_or(1);
    if count > MAX_FRAGMENTS as u64 {
        return Err(unsupported("Stream terlalu panjang"));
    }
    for number in first..first + count {
        fragments.push(fragment(media, number, 0)?);
    }
    Ok(fragments)
}

/// Mengisi `$Number%05d$`, `$Time$`, `$RepresentationID$`, dan `$Bandwidth$`.
fn expand(template: &str, representation: &Representation, number: u64, time: u64) -> String {
    let mut out = String::new();
    for (index, part) in template.split('$').enumerate() {
        if index % 2 == 0 {
            out.push_str(part);
            continue;
        }
        let (name, format) = part.split_once('%').unwrap_or((part, ""));
        let width = format.trim_end_matches('d').parse::<usize>().unwrap_or(0).min(32);
        match name {
            "" => out.push('$'),
            "RepresentationID" => out.push_str(representation.id.as_deref().unwrap_or_default()),
            "Number" => out.push_str(&format!("{number:0width$}")),
            "Time" => out.push_str(&format!("{time:0width$}")),
            "Bandwidth" => out.push_str(&format!("{:0width$}", representation.bandwidth.unwrap_or(0))),
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hls(text: &str) -> Result<(Vec<Fragment>, f64)> {
        let base = Url::parse("https://a.example/v/list.m3u8?t=1").unwrap();
        let Ok(Playlist::MediaPlaylist(playlist)) = m3u8_rs::parse_playlist_res(text.as_bytes()) else { panic!() };
        hls_track(&base, text, playlist)
    }

    #[test]
    fn hls_keys_ranges_and_maps() {
        let (fragments, duration) = hls("#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-TARGETDURATION:4\n#EXT-X-MEDIA-SEQUENCE:7\n\
            #EXT-X-MAP:URI=\"a.mp4\",BYTERANGE=\"100@0\"\n#EXTINF:4,\n#EXT-X-BYTERANGE:50@100\na.mp4\n\
            #EXTINF:4,\n#EXT-X-BYTERANGE:60\na.mp4\n#EXT-X-KEY:METHOD=AES-128,URI=\"/k\"\n#EXTINF:2,\n//b.example/c.m4s\n\
            #EXTINF:2,\nd.m4s\n#EXT-X-ENDLIST\n").unwrap();
        let ranges: Vec<_> = fragments.iter().map(|f| f.range).collect();
        assert_eq!(ranges, [Some((0, 100)), Some((100, 50)), Some((150, 60)), None, None]);
        assert_eq!(fragments[3].url.as_str(), "https://b.example/c.m4s");
        let (key, iv) = fragments[4].key.clone().unwrap();
        assert_eq!(key.as_str(), "https://a.example/k");
        assert_eq!(iv[15], 10);
        assert!(fragments[1].key.is_none());
        assert_eq!(duration, 12.0);
    }

    #[test]
    fn refuses_drm_live_and_local_files() {
        let playlist = |key: &str, uri: &str, end: &str| {
            format!("#EXTM3U\n#EXT-X-TARGETDURATION:4\n{key}#EXTINF:4,\n{uri}\n{end}")
        };
        let end = "#EXT-X-ENDLIST\n";
        let fairplay = "#EXT-X-KEY:METHOD=SAMPLE-AES,URI=\"skd://x\",KEYFORMAT=\"com.apple.streamingkeydelivery\"\n";
        assert!(matches!(hls(&playlist(fairplay, "a.ts", end)), Err(Error::Protected)));
        assert!(matches!(hls(&playlist("", "a.ts", "")), Err(Error::Live)));
        assert!(matches!(hls(&playlist("", "file:///etc/passwd", end)), Err(Error::Unsupported(_))));
        assert!(hls(&playlist("", "a.ts", end)).is_ok());
    }

    #[test]
    fn dash_templates() {
        let mpd = dash_mpd_core::parse(r#"<MPD xmlns="urn:mpeg:dash:schema:mpd:2011" type="static"><Period>
            <AdaptationSet mimeType="video/mp4"><SegmentTemplate timescale="10" startNumber="5" media="$RepresentationID$/$Number%03d$-$Time$.m4s" initialization="$RepresentationID$/i.mp4">
            <SegmentTimeline><S t="0" d="40" r="1"/><S d="20" r="-1"/></SegmentTimeline></SegmentTemplate>
            <Representation id="v1" bandwidth="1"/></AdaptationSet></Period></MPD>"#).unwrap();
        let set = &mpd.periods[0].adaptations[0];
        let base = Url::parse("https://a.example/m/x.mpd").unwrap();
        let fragments =
            template_fragments(&base, &set.representations[0], &[set.SegmentTemplate.as_ref().unwrap()], Some(12.0)).unwrap();
        let names: Vec<_> = fragments.iter().map(|f| f.url.path().trim_start_matches("/m/v1/")).collect();
        assert_eq!(names, ["i.mp4", "005-0.m4s", "006-40.m4s", "007-80.m4s", "008-100.m4s"]);
    }

    #[test]
    fn picks_closest_quality() {
        let all = [360, 1080, 720].map(|h| Quality { height: Some(h), bandwidth: None });
        let pick = |wanted| choose(all.to_vec(), wanted, Quality::clone).unwrap().height;
        assert_eq!((pick(None), pick(Some(800)), pick(Some(100))), (Some(1080), Some(720), Some(360)));
    }
}
