//! Links to torrents: read out of a text, called by a name before their files are known, and added
//! once those were found (`add_found`), when the dialog that asked has gone.


use gpui_kit::{AsyncApp, Context, Entity};

use crate::{
    api::{AddRequest, Kind, Preview, Source},
    i18n::{L, Lf},
    model::{AppModel, ToastAction, ToastTone},
    present::{after_colon, engine_text},
    views::dialogs::gate::{
        here::{show_action, tell_it_is_here},
        link_source,
    },
};

/// The links in the box, each once, in order; and the words that are not links. Links are
/// split at spaces and new lines (neither has one inside).
pub fn parse_links(text: &str) -> (Vec<Source>, Vec<String>) {
    let mut links: Vec<Source> = Vec::new();
    let mut bad = Vec::new();
    for word in text.split_whitespace() {
        match link_source(word) {
            Some(s) if !links.contains(&s) => links.push(s),
            Some(_) => {}
            None => bad.push(word.to_owned()),
        }
    }
    (links, bad)
}

/// The name a magnet carries (`dn=`), with its `+` and `%20` read.
pub fn name_in(link: &str) -> Option<String> {
    let dn = link
        .split(['?', '&'])
        .find_map(|p| p.strip_prefix("dn="))
        .filter(|d| !d.is_empty())?;
    Some(unescaped(dn, true)).filter(|s| !s.is_empty())
}

/// A part of a link with its `%20` read, and its `+` too where that is a space (`plus`).
fn unescaped(s: &str, plus: bool) -> String {
    let (bytes, mut out, mut i) = (s.as_bytes(), Vec::new(), 0);
    while let Some(&b) = bytes.get(i) {
        let hex = (b == b'%')
            .then(|| s.get(i + 1..i + 3))
            .flatten()
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        i += if hex.is_some() { 3 } else { 1 };
        out.push(hex.unwrap_or(if plus && b == b'+' { b' ' } else { b }));
    }
    String::from_utf8_lossy(&out).trim().to_owned()
}

/// The hosts of the trackers a magnet names (`tr=`).
pub fn tracker_hosts(link: &str) -> Vec<String> {
    let urls = link.split(['?', '&']).filter_map(|p| p.strip_prefix("tr="));
    let hosts = urls.filter_map(|u| {
        let url = unescaped(u, false);
        let host = url.split_once("://")?.1.split(['/', ':', '?']).next()?;
        (!host.is_empty()).then(|| host.to_owned())
    });
    hosts.collect()
}

/// A link shortened for a line of text: the name of a magnet (`dn=`), else its start.
pub fn short(link: &str) -> String {
    if let Some(name) = name_in(link) {
        return name;
    }
    if link.chars().count() > 60 {
        let head: String = link.chars().take(57).collect();
        format!("{head}…")
    } else {
        link.to_owned()
    }
}

/// What to call a torrent whose files are not known yet: what the magnet says, or the file's name.
pub fn name_of(source: &Source) -> String {
    let key = source.key();
    if let Source::Magnet(_) = source {
        return name_in(key).unwrap_or_else(|| L("Magnet link", "Magnet-ссылка").to_owned());
    }
    if !surely_torrent(source) {
        if let Some(file) = file_in(key) {
            return file;
        }
        // "download.php" or a number says nothing; the site does.
        let site = key.split_once("://").map_or(key, |(_, rest)| rest);
        return site.split(['/', '?', '#']).next().unwrap_or(site).to_owned();
    }
    let path = match source {
        Source::Url(_) => key.split(['?', '#']).next().unwrap_or(key),
        _ => key,
    };
    let name = path.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().unwrap_or(path);
    let cut = name.len().saturating_sub(".torrent".len());
    let ending = name.is_char_boundary(cut) && name[cut..].eq_ignore_ascii_case(".torrent");
    let stem = if ending && cut > 0 { &name[..cut] } else { name };
    match source {
        _ if stem.is_empty() => short(key),
        Source::Url(_) => unescaped(stem, false),
        _ => stem.to_owned(),
    }
}

/// The name of the file an address ends with ("setup.exe"), unless it is a program of the site
/// that gives one ("get.php").
fn file_in(url: &str) -> Option<String> {
    let path = url.split_once("://")?.1.split(['?', '#']).next()?;
    let name = path.split_once('/')?.1.rsplit('/').next()?;
    let ending = name.rsplit_once('.')?.1.to_ascii_lowercase();
    let page = ["php", "html", "htm", "asp", "aspx", "jsp", "cgi"].contains(&ending.as_str());
    let looks = (1..=5).contains(&ending.len()) && ending.chars().all(|c| c.is_ascii_alphanumeric());
    (looks && !page).then(|| unescaped(name, false))
}

/// Whether a torrent of the list takes the trackers of this one: with `merge` (`merges`) on, a
/// download, and never a private one.
pub fn merges_into(p: &Preview, merge: bool) -> bool {
    merge && p.already == Some(Kind::Intake) && !p.private
}

/// Whether a link is one to a torrent by its looks: a magnet, or an address of a .torrent. Any
/// other web address may as well be a page: what it is shows only when it answers.
pub fn surely_torrent(source: &Source) -> bool {
    let Source::Url(url) = source else { return true };
    let path = url.split(['?', '#']).next().unwrap_or(url);
    path.to_ascii_lowercase().ends_with(".torrent")
}

/// Whether the address answered, and not with a torrent.
pub fn gave_a_page(e: &anyhow::Error) -> bool {
    format!("{e:#}").contains(bolttorrent_core::engine::NOT_A_TORRENT)
}

/// What is said of such an address, and what to do.
pub fn page_words() -> &'static str {
    L(
        "This is a web page. Copy the link to the file, the .torrent or the magnet from it.",
        "Это страница. Скопируйте на ней ссылку на сам файл, .torrent или magnet.",
    )
}

pub fn open_page_label() -> &'static str {
    L("Open the page", "Открыть страницу")
}

/// "Merge trackers" lets a link to a download already here add its trackers to it.
pub fn merges(m: &AppModel) -> bool {
    m.snap
        .as_deref()
        .is_some_and(|s| s.settings.adding.merge_trackers)
}

/// «Скачать» of the add dialog was pressed before the files of its link were found, and the
/// dialog is gone. Now the search is over (`found`): the torrent is added with all its files,
/// or a note says what went wrong and opens the link again. True when a new torrent came in (not
/// only trackers merged into one that was here).
pub async fn add_found(
    model: &Entity<AppModel>,
    req: AddRequest,
    found: anyhow::Result<Preview>,
    cx: &mut AsyncApp,
) -> bool {
    let link = req.source.clone();
    let (b, merge) = model.read_with(cx, |m, _| (m.backend(), merges(m)));
    let result: anyhow::Result<(Preview, Option<String>)> = async {
        let p = found?;
        if p.already.is_some() && !merges_into(&p, merge) {
            return Ok((p, None));
        }
        let hash = b.add(req).await?;
        Ok((p, Some(hash)))
    }
    .await;
    let added = matches!(&result, Ok((p, Some(_))) if p.already.is_none());
    model.update(cx, |m, cx| {
        let e = match result {
            Ok((p, None)) => return tell_it_is_here(m, &p.name, p.info_hash, cx),
            Ok((p, Some(hash))) => {
                crate::views::have::added(m, &link, &hash);
                if added {
                    let words = crate::model_toasts::added_words;
                    m.toast_joined("added", p.name, ToastTone::Ok, None, None, words, cx);
                } else {
                    let text = super::quick::merged_text(&p.name);
                    m.toast(text, ToastTone::Ok, None, Some(show_action(hash)), cx);
                }
                return;
            }
            Err(e) => e,
        };
        tell_not_added(m, link, &e, cx);
    });
    added
}

/// `tell_failed` in the engine's words; a page in the place of a torrent is told as one, with the
/// way to it.
pub fn tell_not_added(m: &mut AppModel, source: Source, e: &anyhow::Error, cx: &mut Context<AppModel>) {
    if !gave_a_page(e) {
        let why = after_colon(&engine_text(&format!("{e:#}")));
        return tell_failed(m, source, &why, cx);
    }
    let open = ToastAction::new(open_page_label(), move |_, cx| {
        crate::views::rss::open_web(source.key(), cx)
    });
    m.tell_unseen(page_words());
    m.toast(page_words().to_owned(), ToastTone::Error, None, Some(open), cx);
}

/// Says why a torrent was not added, with the way to try it again in the dialog.
pub fn tell_failed(m: &mut AppModel, source: Source, why: &str, cx: &mut Context<AppModel>) {
    let (name, why) = (name_of(&source), why.trim_end_matches(crate::i18n::STOPS));
    let text = Lf!("Couldn't add “{name}”: {why}", "Не удалось добавить «{name}»: {why}");
    let again = ToastAction::new(L("Retry", "Повторить"), move |m, cx| {
        m.ask_about(Kind::Intake, vec![source.clone()], cx)
    });
    m.tell_unseen(&text);
    m.toast(text, ToastTone::Error, None, Some(again), cx);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_split_at_spaces_and_lines_once_each() {
        let (links, bad) = parse_links(
            "magnet:?xt=urn:btih:aa&dn=One\n\n  https://x.org/a.torrent magnet:?xt=urn:btih:aa&dn=One\r\nhello",
        );
        assert_eq!(
            links,
            vec![
                Source::Magnet("magnet:?xt=urn:btih:aa&dn=One".into()),
                Source::Url("https://x.org/a.torrent".into()),
            ]
        );
        assert_eq!(bad, vec!["hello".to_owned()]);
        assert_eq!(parse_links("  \n").0.len(), 0);
    }

    #[test]
    fn a_page_is_told_from_a_torrent() {
        let url = |u: &str| surely_torrent(&Source::Url(u.into()));
        assert!(url("https://x.org/a.TORRENT?key=1#x") && surely_torrent(&Source::Magnet("magnet:?dn=a".into())));
        assert!(!url("https://x.org/topic/7") && !url("https://x.org/?file=a.torrent"));
        let e = anyhow::anyhow!(bolttorrent_core::engine::NOT_A_TORRENT).context("Could not add");
        assert!(gave_a_page(&e) && !gave_a_page(&anyhow::anyhow!("Corrupt .torrent file")));
    }

    #[test]
    fn a_magnet_is_shown_by_its_name() {
        assert_eq!(
            short("magnet:?xt=urn:btih:aa&dn=Big+Buck+Bunny"),
            "Big Buck Bunny"
        );
        assert_eq!(
            short("magnet:?dn=%D0%A4%D0%B8%D0%BB%D1%8C%D0%BC%20100%&xt=urn:btih:aa"),
            "Фильм 100%"
        );
        assert_eq!(name_in("magnet:?xt=urn:btih:aa"), None);
        let tr = "magnet:?tr=udp%3A%2F%2Fa.org%3A1337%2Fannounce&dn=x&tr=http://b.org/ann";
        assert_eq!(tracker_hosts(tr), ["a.org", "b.org"]);
        let name = |s: Source| name_of(&s);
        assert_eq!(name(Source::Magnet("magnet:?dn=A+B".into())), "A B");
        assert_eq!(name(Source::File("C:\\dl\\Фильм.TORRENT".into())), "Фильм");
        assert_eq!(name(Source::Url("https://x.org/t/a%20b.torrent?key=1".into())), "a b");
        assert_eq!(name(Source::Url("https://x.org/download.php?id=7".into())), "x.org");
        assert_eq!(short("https://x.org/a.torrent"), "https://x.org/a.torrent");
        assert!(short(&format!("https://x.org/{}", "a".repeat(80))).ends_with('…'));
    }
}
