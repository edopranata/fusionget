use percent_encoding::percent_decode_str;
use reqwest::Url;
use std::path::{Path, PathBuf};

const MAX_BYTES: usize = 200;

pub(crate) fn from_url(url: &Url) -> String {
    let last = url
        .path_segments()
        .and_then(|mut parts| parts.next_back())
        .unwrap_or_default();
    sanitize(&percent_decode_str(last).decode_utf8_lossy())
}

/// Nama dari Content-Disposition; `filename*` (RFC 5987) diutamakan.
pub(crate) fn from_disposition(header: &str) -> Option<String> {
    let mut plain = None;
    for part in split_params(header).into_iter().skip(1) {
        let Some((key, value)) = part.split_once('=') else {
            continue;
        };
        let value = value.trim();
        match key.trim().to_ascii_lowercase().as_str() {
            "filename*" => {
                let mut pieces = value.trim_matches('"').splitn(3, '\'');
                let charset = pieces.next().unwrap_or_default();
                if let (Some(_), Some(encoded)) = (pieces.next(), pieces.next()) {
                    if charset.eq_ignore_ascii_case("utf-8") {
                        let name = percent_decode_str(encoded).decode_utf8_lossy();
                        return Some(sanitize(&name));
                    }
                }
            }
            "filename" => {
                let unquoted = match value.strip_prefix('"') {
                    Some(rest) => unescape(rest.strip_suffix('"').unwrap_or(rest)),
                    None => value.to_owned(),
                };
                plain = Some(sanitize(&percent_decode_str(&unquoted).decode_utf8_lossy()));
            }
            _ => {}
        }
    }
    plain
}

fn split_params(header: &str) -> Vec<String> {
    let mut parts = vec![String::new()];
    let (mut quoted, mut escaped) = (false, false);
    for c in header.chars() {
        if c == ';' && !quoted {
            parts.push(String::new());
            continue;
        }
        if c == '"' && !escaped {
            quoted = !quoted;
        }
        escaped = quoted && c == '\\' && !escaped;
        parts.last_mut().unwrap().push(c);
    }
    parts
}

fn unescape(value: &str) -> String {
    let mut out = String::new();
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        out.push(if c == '\\' { chars.next().unwrap_or(c) } else { c });
    }
    out
}

/// Menghasilkan nama file tunggal yang aman di Windows, macOS, dan Linux.
pub(crate) fn sanitize(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .filter(|c| !c.is_control())
        .map(|c| if "/\\:*?\"<>|".contains(c) { '_' } else { c })
        .collect();
    let cleaned = cleaned.trim().trim_matches('.').trim();
    if cleaned.is_empty() {
        return "download".into();
    }
    let (stem, ext) = split_ext(cleaned);
    let stem_upper = stem.split('.').next().unwrap_or_default().trim().to_ascii_uppercase();
    let numbered_device = |prefix: &str| {
        stem_upper
            .strip_prefix(prefix)
            .is_some_and(|n| n.len() == 1 && n.as_bytes()[0].is_ascii_digit())
    };
    let reserved = matches!(stem_upper.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || numbered_device("COM")
        || numbered_device("LPT");
    let prefix = if reserved { "_" } else { "" };
    let ext = if ext.len() > 20 { "" } else { ext };
    let stem = truncate(if ext.is_empty() { cleaned } else { stem }, MAX_BYTES - ext.len());
    format!("{prefix}{stem}{ext}").trim_end_matches(['.', ' ']).to_owned()
}

fn truncate(value: &str, max: usize) -> &str {
    let mut end = value.len().min(max);
    while !value.is_char_boundary(end) {
        end -= 1;
    }
    &value[..end]
}

fn split_ext(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(i) if i > 0 => name.split_at(i),
        _ => (name, ""),
    }
}

/// Kandidat `nama.ext`, `nama (1).ext`, `nama (2).ext`, ...
pub(crate) fn candidates(name: &str) -> impl Iterator<Item = String> + '_ {
    let (stem, ext) = split_ext(name);
    std::iter::once(name.to_owned()).chain((1..10_000).map(move |n| format!("{stem} ({n}){ext}")))
}

/// Memesan nama yang belum dipakai dengan membuat `.part` (file atau folder) secara atomik.
pub(crate) fn reserve(dir: &Path, name: &str, create: impl Fn(&Path) -> std::io::Result<()>) -> std::io::Result<String> {
    for candidate in candidates(name) {
        if dir.join(&candidate).exists() {
            continue;
        }
        match create(&dir.join(format!("{candidate}.part"))) {
            Ok(()) => return Ok(candidate),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(std::io::ErrorKind::AlreadyExists.into())
}

/// Memindahkan `.part` ke nama akhir tanpa pernah menimpa file milik pengguna.
pub(crate) fn publish(part: &Path, dir: &Path, name: &str) -> std::io::Result<String> {
    for candidate in candidates(name) {
        let target: PathBuf = dir.join(&candidate);
        match create_new(&target) {
            Ok(()) => {
                if let Err(e) = std::fs::rename(part, &target) {
                    let _ = std::fs::remove_file(&target);
                    return Err(e);
                }
                return Ok(candidate);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(std::io::ErrorKind::AlreadyExists.into())
}

pub(crate) fn create_new(path: &Path) -> std::io::Result<()> {
    std::fs::OpenOptions::new().write(true).create_new(true).open(path).map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_paths_and_reserved_names() {
        assert_eq!(sanitize("../../etc/passwd"), "_.._etc_passwd");
        assert_eq!(sanitize("con.txt"), "_con.txt");
        assert_eq!(sanitize("COM1"), "_COM1");
        assert_eq!(sanitize("a:b?.zip. "), "a_b_.zip");
        assert_eq!(sanitize(".."), "download");
        assert!(sanitize(&"é".repeat(400)).len() <= MAX_BYTES);
        assert!(sanitize(&format!("{}.zip", "a".repeat(400))).ends_with(".zip"));
    }

    #[test]
    fn parses_disposition() {
        let parse = |h| from_disposition(h).unwrap();
        assert_eq!(parse("attachment; filename=\"a; b.zip\""), "a; b.zip");
        assert_eq!(parse("attachment; filename=x.bin; filename*=UTF-8''na%C3%AFve.bin"), "naïve.bin");
        assert_eq!(parse("attachment; filename=\"..\\\\..\\\\evil.exe\""), "_.._evil.exe");
        assert!(from_disposition("inline").is_none());
    }

    #[test]
    fn never_overwrites_existing_files() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.zip"), "lama").unwrap();
        std::fs::write(dir.path().join("x.part"), "baru").unwrap();
        let name = publish(&dir.path().join("x.part"), dir.path(), "a.zip").unwrap();
        assert_eq!(name, "a (1).zip");
        assert_eq!(std::fs::read(dir.path().join("a.zip")).unwrap(), b"lama");
    }
}
