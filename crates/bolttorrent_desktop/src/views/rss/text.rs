//! Words and addresses of RSS: where an item comes from, what may be opened, what is wrong.

use super::*;

pub(crate) fn unix_now() -> u64 {
    crate::clock::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Whether `link` starts with `scheme`, in any case.
fn has_scheme(link: &str, scheme: &str) -> bool {
    link.get(..scheme.len())
        .is_some_and(|s| s.eq_ignore_ascii_case(scheme))
}

/// A magnet link or a web link to a .torrent (`sourceOf`). Links come from feeds and search
/// engines: anything else (a file, another program's scheme) is none.
pub(crate) fn source_of(link: &str) -> Option<Source> {
    let l = link.trim();
    if has_scheme(l, "magnet:") {
        Some(Source::Magnet(l.to_owned()))
    } else {
        is_web(l).then(|| Source::Url(l.to_owned()))
    }
}

/// The longest web address that is opened, in bytes: no page anybody links to needs more, and
/// a longer one is a way to hide what follows its start.
pub(super) const WEB_MAX: usize = 2048;

/// Letters that show nothing or turn the text round (bidi marks and isolates, zero width ones,
/// the BOM). `char::is_control` lets them through, and with them the address that is read is
/// not the one that is opened.
pub(crate) fn is_hidden(c: char) -> bool {
    matches!(
        c,
        '\u{ad}'
            | '\u{61c}'
            | '\u{200b}'..='\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{2069}'
            | '\u{feff}'
    )
}

/// Whether an address from a feed, a search engine or a torrent's comment is a web page.
/// Windows opens an address with whatever program its scheme names, so nothing else is ever
/// handed to it.
pub(crate) fn is_web(url: &str) -> bool {
    let rest = ["https://", "http://"]
        .into_iter()
        .find(|s| has_scheme(url, s))
        .map(|s| &url[s.len()..]);
    url.len() <= WEB_MAX
        && rest.is_some_and(|r| {
            !r.is_empty()
                && !r.contains(|c: char| {
                    c.is_whitespace() || c.is_control() || is_hidden(c) || c == '"'
                })
        })
}

/// Opens a page in the browser, if it is one.
pub(crate) fn open_web(url: &str, cx: &mut gpui_kit::App) {
    if is_web(url) {
        cx.open_url(url);
    }
}

/// Why a feed or a source of Search did not answer, in short: what the network's library adds in
/// brackets stays in the log.
pub(crate) fn source_error(e: &str) -> String {
    const SHORT: [&str; 5] = [
        "could not connect to the server",
        "the server did not answer in time",
        "too many redirects",
        "the answer broke off",
        "the request failed",
    ];
    let short = SHORT.into_iter().find(|s| e.starts_with(s));
    crate::present::engine_text(short.unwrap_or(e))
}

/// What is said of a result or an article with no usable link.
pub(crate) fn no_source() -> &'static str {
    L(
        "The link is neither a magnet link nor a web address, so there is nothing to download.",
        "Это не magnet-ссылка и не веб-адрес, скачивать по ней нечего.",
    )
}

/// "7 Dec 2026, 12:50" / "7 дек. 2026 г., 12:50": the `title` of a date cell
/// (`toLocaleString` with `dateStyle: medium, timeStyle: short`).
pub(crate) fn full_date(unix: u64) -> String {
    let d = local(unix);
    let month = [
        Lc(crate::format::SHORT_MONTH, "Jan", "янв."), Lc(crate::format::SHORT_MONTH, "Feb", "февр."), Lc(crate::format::SHORT_MONTH, "Mar", "мар."), Lc(crate::format::SHORT_MONTH, "Apr", "апр."), Lc(crate::format::SHORT_MONTH, "May", "мая"), Lc(crate::format::SHORT_MONTH, "Jun", "июн."),
        Lc(crate::format::SHORT_MONTH, "Jul", "июл."), Lc(crate::format::SHORT_MONTH, "Aug", "авг."), Lc(crate::format::SHORT_MONTH, "Sept", "сент."), Lc(crate::format::SHORT_MONTH, "Oct", "окт."), Lc(crate::format::SHORT_MONTH, "Nov", "нояб."), Lc(crate::format::SHORT_MONTH, "Dec", "дек."),
    ][d.month0() as usize];
    let (day, year) = (d.day(), d.year());
    let (h, min) = (d.hour(), d.minute());
    // translators: A date with its time. A language may put its parts in another order.
    Lf!("{day} {month} {year}, {h:02}:{min:02}", "{day} {month} {year} г., {h:02}:{min:02}")
}

/// A copy of a rule under a new name and id, for "Clone rule".
pub fn clone_rule(r: &RssRule, taken: &[RssRule]) -> RssRule {
    let base = Lf!("{r} (copy)", "{r} (копия)", r = r.name.trim());
    let mut name = base.clone();
    let mut n = 2;
    while taken.iter().any(|x| x.name == name) {
        name = format!("{base} {n}");
        n += 1;
    }
    let fresh = new_rule(None);
    RssRule {
        id: format!("{}-{}", fresh.id, taken.len()),
        name,
        take_state: true,
        ..r.clone()
    }
}

pub(super) fn bad_address() -> &'static str {
    L(
        "Paste the feed address: it starts with http:// or https://.",
        "Вставьте адрес ленты: он начинается с http:// или https://.",
    )
}

/// A feed address as `AddFeed` accepts it: http(s)://, no spaces.
pub fn is_feed_url(u: &str) -> bool {
    let l = u.to_ascii_lowercase();
    let rest = l
        .strip_prefix("http://")
        .or_else(|| l.strip_prefix("https://"));
    rest.is_some_and(|r| !r.is_empty() && !r.chars().any(char::is_whitespace))
}

pub(super) fn base36(mut n: u128) -> String {
    const D: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let mut out = Vec::new();
    loop {
        out.push(D[(n % 36) as usize]);
        n /= 36;
        if n == 0 {
            break;
        }
    }
    out.reverse();
    String::from_utf8(out).unwrap_or_default()
}

pub(super) fn new_rule(feed: Option<&str>) -> RssRule {
    let ms = crate::clock::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    RssRule {
        id: format!("r-{}", base36(ms)),
        name: String::new(),
        enabled: true,
        feeds: feed.map(|f| vec![f.to_owned()]).unwrap_or_default(),
        syntax: 1,
        ..Default::default()
    }
}

/// The refresh intervals of the footer, in minutes; the current one is always among them.
pub fn intervals(mins: u32) -> Vec<u32> {
    let mut every = vec![5, 15, 30, 60, 120, 360, 1440];
    if !every.contains(&mins) {
        every.push(mins);
    }
    every.sort_unstable();
    every
}
