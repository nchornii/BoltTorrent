//! What an article leads to: the torrent of its link, whichever feed names it and under whatever id.

use super::*;

pub(super) fn item_id(feed_id: &str, key: &str) -> String {
    format!("{:016x}", files::fnv(&[feed_id, key]))
}

/// 32 characters of base32, as older magnets write a hash, in hex.
fn base32_to_hex(s: &str) -> Option<String> {
    let mut bits = 0u32;
    let mut held = 0u32;
    let mut out = Vec::with_capacity(20);
    for c in s.bytes() {
        let v = match c {
            b'a'..=b'z' => c - b'a',
            b'2'..=b'7' => c - b'2' + 26,
            _ => return None,
        };
        held = (held << 5) | u32::from(v);
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push((held >> bits) as u8);
            held &= (1 << bits) - 1;
        }
    }
    Some(hex::encode(out))
}

pub(super) fn hash_key(hash: &str) -> String {
    format!("btih:{}", hash.to_ascii_lowercase())
}

/// The `xt` topics of a magnet, in small letters.
fn magnet_topics(url: &url::Url) -> Vec<String> {
    url.query_pairs()
        .filter(|(k, _)| k == "xt" || k.starts_with("xt."))
        .map(|(_, v)| v.to_ascii_lowercase())
        .collect()
}

/// The info hash a magnet names, in small hex letters: v1 when it has one (base32 is read too),
/// else v2. None for anything else.
pub fn link_hash(link: &str) -> Option<String> {
    let url = url::Url::parse(link.trim()).ok().filter(|u| u.scheme() == "magnet")?;
    let topics = magnet_topics(&url);
    let of = |prefix: &str| topics.iter().find_map(|t| t.strip_prefix(prefix));
    let hex = |h: &str| h.bytes().all(|b| b.is_ascii_hexdigit());
    match of("urn:btih:") {
        Some(h) if h.len() == 32 => base32_to_hex(h),
        Some(h) => (h.len() == 40 && hex(h)).then(|| h.to_owned()),
        // 12 20: a SHA-256 of 32 bytes.
        None => of("urn:btmh:1220").filter(|h| h.len() == 64 && hex(h)).map(str::to_owned),
    }
}

/// What an article leads to, whichever feed names it and under whatever id: the info hash of a
/// magnet, else the title with the address without the user's own keys. The title belongs to it,
/// as some sites keep every new release behind one address ("latest.torrent").
pub(super) fn torrent_key(title: &str, link: &str) -> Option<String> {
    let url = url::Url::parse(link.trim()).ok()?;
    match url.scheme() {
        "magnet" => {
            let topics = magnet_topics(&url);
            let of = |prefix: &str| topics.iter().find_map(|t| t.strip_prefix(prefix));
            match of("urn:btih:") {
                Some(h) if h.len() == 32 => base32_to_hex(h).map(|h| hash_key(&h)),
                Some(h) => Some(hash_key(h)),
                None => of("urn:btmh:").map(|h| format!("btmh:{h}")),
            }
        }
        "http" | "https" => {
            const KEYS: [&str; 7] = [
                "passkey",
                "torrent_pass",
                "authkey",
                "apikey",
                "api_key",
                "rsskey",
                "token",
            ];
            let query: Vec<String> = url
                .query_pairs()
                .filter(|(k, _)| {
                    let k = k.to_ascii_lowercase();
                    !KEYS.iter().any(|x| k.contains(x))
                })
                .map(|(k, v)| format!("{k}={v}"))
                .collect();
            let host = url.host_str().unwrap_or_default();
            let parts = [title.trim(), host, url.path(), &query.join("&")];
            Some(format!("{:016x}", files::fnv(&parts)))
        }
        _ => None,
    }
}

/// The link of an item as the engine takes it.
pub fn source_of(link: &str) -> Option<Source> {
    let l = link.trim();
    let lower = l.to_ascii_lowercase();
    if lower.starts_with("magnet:") {
        Some(Source::Magnet(l.to_owned()))
    } else if lower.starts_with("http://") || lower.starts_with("https://") {
        Some(Source::Url(l.to_owned()))
    } else {
        None
    }
}
