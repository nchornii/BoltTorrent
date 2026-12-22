//! RSS (components/Rss.tsx): feeds, their items and the rules that add matching items to
//! Intake. Feeds and items are read again when `AppModel::rss_rev` changes; unsaved rule edits
//! survive closing the window.
//!
//! The parts it shares with Search (`.fx-*`, `.empty`, `.btn-tint`) are here too.

use crate::theme::KeyStop as _;
use std::{
    collections::HashMap,
    rc::Rc,
};
use web_time::UNIX_EPOCH;

use chrono::{Datelike as _, Timelike as _};
use gpui_kit::component::input::{Escape, Input, InputEvent, InputState};
use gpui_kit::{
    AnyElement, AppContext as _, AsyncApp, ClipboardItem, Context, Div, Entity, Focusable as _,
    FontWeight, InteractiveElement as _, IntoElement, ParentElement as _, PathPromptOptions,
    Render, ScrollHandle, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _,
    Subscription, WeakEntity, Window, div, prelude::FluentBuilder as _, px,
};

use crate::{
    api::{Call, Category, ContentLayout, FeedOp, Kind, RssFeed, RssItem, RssRule, Source},
    app::CloseTop,
    format::{ago, bytes, duration, local},
    i18n::{L, Lang, count, lang},
    model::{AppModel, Gate, ToastAction, ToastTone},
    theme::{self, Palette, glyph},
    views::dialogs::{
        Btn, DIALOG_EDGE, dialog_top, DialogFocus, Frame, Menus, Shown, Size, btn, check, dialog,
        field_err, glyph_el, input_frame, press_shade, scroll_thumb, select, spinner, tinted, tip,
        wait,
    },
};
use crate::views::list::viewport::{Lines, line_key};

// ---- shared with Search ---------------------------------------------------------------------

pub(crate) fn unix_now() -> u64 {
    crate::clock::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// The text in the current language, when both are made at run time.
pub(crate) fn l2(en: String, ru: String) -> String {
    match lang() {
        Lang::En => en,
        Lang::Ru => ru,
    }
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
const WEB_MAX: usize = 2048;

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
    const EN: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sept", "Oct", "Nov", "Dec",
    ];
    const RU: [&str; 12] = [
        "янв.",
        "февр.",
        "мар.",
        "апр.",
        "мая",
        "июн.",
        "июл.",
        "авг.",
        "сент.",
        "окт.",
        "нояб.",
        "дек.",
    ];
    let d = local(unix);
    let (day, m, y) = (d.day(), d.month0() as usize, d.year());
    let (h, min) = (d.hour(), d.minute());
    match lang() {
        Lang::En => format!("{day} {} {y}, {h:02}:{min:02}", EN[m]),
        Lang::Ru => format!("{day} {} {y} г., {h:02}:{min:02}", RU[m]),
    }
}

/// `.btn-tint`: the tab colour at 15 % behind its own colour.
pub(crate) fn tint_btn(
    id: impl Into<SharedString>,
    size: Size,
    g: Option<char>,
    label: impl Into<SharedString>,
    disabled: bool,
    p: &Palette,
) -> Stateful<Div> {
    let (bg, fg, hover) = if p.dark {
        (p.k.opacity(0.15), p.k, p.k.opacity(0.24))
    } else {
        let white = gpui_kit::white();
        (
            theme::mix(p.k, white, 0.13),
            theme::mix(p.k, gpui_kit::black(), 0.75),
            theme::mix(p.k, white, 0.22),
        )
    };
    // The look of `btn`; GPUI takes one hover style per element, so this one is built whole.
    let (h, pad, font) = match size {
        Size::Sm => (28., 10., 12.),
        Size::Md => (32., 14., 13.),
        Size::Lg => (36., 22., 14.),
    };
    div()
        .id(id.into())
        .flex_shrink_0()
        .h(px(h))
        .px(px(pad))
        .rounded(theme::r(6.))
        .flex()
        .items_center()
        .gap(px(8.))
        .whitespace_nowrap()
        .text_size(theme::fs(font))
        .line_height(theme::fs(font))
        .font_weight(FontWeight::SEMIBOLD)
        .bg(bg)
        .text_color(fg)
        .map(|b| {
            if disabled {
                b.opacity(0.45)
            } else {
                let press = press_shade(bg, hover, p);
                b.cursor_pointer().key_stop()
                    .hover(move |s| s.bg(hover))
                    .active(move |s| s.bg(press))
            }
        })
        .when_some(g, |b, g| b.child(glyph_el(g, 16.)))
        .child(label.into())
}

/// `.ibtn`: a square button with a glyph and a tooltip (`size` 30, or 28 in a feed's row).
pub(crate) fn ibtn(
    id: impl Into<gpui_kit::ElementId>,
    g: char,
    size: f32,
    label: impl Into<SharedString>,
    disabled: bool,
    p: &Palette,
) -> Stateful<Div> {
    let (hover_bg, hover_fg, press_bg) = (p.raise_2, p.text, p.raise_3);
    let label: SharedString = label.into();
    div()
        .id(id)
        .flex_shrink_0()
        .size(px(size))
        .rounded(theme::r(6.))
        .flex()
        .items_center()
        .justify_center()
        .text_color(p.text_2)
        .child(glyph_el(g, if size < 30. { 12. } else { 16. }))
        .tooltip(tip(label))
        .map(|this| {
            if disabled {
                this.opacity(0.35)
            } else {
                this.cursor_pointer().key_stop()
                    .hover(move |s| s.bg(hover_bg).text_color(hover_fg))
                    .active(move |s| s.bg(press_bg).text_color(hover_fg))
            }
        })
}

/// `.empty`: a dashed box with an icon, a heading, a line and maybe a button.
pub(crate) fn empty_state(
    g: char,
    title: impl Into<SharedString>,
    text: impl Into<SharedString>,
    button: Option<AnyElement>,
    p: &Palette,
) -> Div {
    div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(10.))
        .p(px(24.))
        .border_1()
        .border_dashed()
        .border_color(p.line_2)
        .rounded(theme::r(12.))
        // Still: it shows up with its dialog or a tab, which are motion enough.
        .child(
            div()
                .size(px(60.))
                .rounded(theme::r(16.))
                .bg(p.k.opacity(0.08))
                .border_1()
                .border_color(p.k.opacity(0.18))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .size(px(44.))
                        .rounded(theme::r(11.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(p.k.opacity(0.15))
                        .text_color(p.k)
                        .child(glyph_el(g, 20.)),
                ),
        )
        .child(
            div()
                .font_family(theme::font_text())
                .text_size(theme::fs(18.))
                .line_height(theme::fs(24.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.text)
                .text_center()
                .child(title.into()),
        )
        .child(
            div()
                .max_w(px(440.))
                .mb(px(6.))
                .text_size(theme::fs(13.))
                .line_height(theme::fs(19.))
                .text_color(p.text_2)
                .text_center()
                .child(text.into()),
        )
        .children(button)
}

/// A cell of `.tbl.fx-tbl` (`w`: a fixed column, else the one that takes the rest).
pub(crate) fn cell(w: Option<f32>, right: bool) -> Div {
    div()
        .px(px(8.))
        .py(px(7.))
        .flex()
        .flex_col()
        .justify_center()
        .map(|d| match w {
            Some(w) => d.w(px(w)).flex_shrink_0(),
            None => d.flex_1().min_w_0(),
        })
        .when(right, |d| d.items_end())
}

/// The header row of `.tbl.fx-tbl`: 12 px, quiet, a line under it; it stays while the rows
/// scroll.
pub(crate) fn thead(p: &Palette) -> Div {
    div()
        .flex_shrink_0()
        .flex()
        .items_center()
        .border_b_1()
        .border_color(p.line)
        .text_size(theme::fs(12.))
        .line_height(theme::fs(16.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(p.text_3)
        .whitespace_nowrap()
}

/// A plain header cell (`th > .th`).
pub(crate) fn th(label: impl Into<SharedString>, w: Option<f32>, right: bool) -> Div {
    div()
        .px(px(8.))
        .py(px(7.))
        .flex()
        .map(|d| match w {
            Some(w) => d.w(px(w)).flex_shrink_0(),
            None => d.flex_1().min_w_0(),
        })
        .when(right, |d| d.justify_end())
        .child(label.into())
}

/// A row of `.tbl.fx-tbl`: a line under it, `--raise` under the pointer.
pub(crate) fn trow(id: impl Into<gpui_kit::ElementId>, p: &Palette) -> Stateful<Div> {
    let hover = p.raise;
    div()
        .id(id)
        .flex()
        .items_center()
        .border_b_1()
        .border_color(p.line)
        .text_size(theme::fs(13.))
        .line_height(theme::fs(18.))
        .font_features(theme::tnum())
        .hover(move |s| s.bg(hover))
}

/// `.fx-title`: the bold title of a row.
pub(crate) fn fx_title(text: impl Into<SharedString>, dim: bool, p: &Palette) -> Div {
    div()
        .font_weight(FontWeight::SEMIBOLD)
        .line_height(theme::fs(18.))
        .text_color(if dim { p.text_2 } else { p.text })
        .child(text.into())
}

/// `.fx-tabs`: a tab with its count; the open one is underlined in the tab colour.
fn fx_tab(id: &'static str, label: &str, n: usize, on: bool, p: &Palette) -> Stateful<Div> {
    let hover = p.text_2;
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(6.))
        .pt(px(8.))
        .px(px(10.))
        .pb(px(10.))
        .mb(px(-1.))
        .border_b_2()
        .border_color(if on {
            p.k
        } else {
            gpui_kit::transparent_black()
        })
        .text_size(theme::fs(13.))
        .line_height(theme::fs(18.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(if on { p.text } else { p.text_3 })
        .cursor_pointer()
        .key_stop()
        .when(!on, |d| d.hover(move |s| s.text_color(hover)))
        .child(label.to_owned())
        .child(
            div()
                .text_size(theme::fs(12.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.text_3)
                .child(n.to_string()),
        )
}

/// How much the user's text size (90–125 %) grows the body text: columns sized for 13 px
/// text grow by as much.
pub(crate) fn text_scale() -> f32 {
    theme::fs(13.).as_f32() / 13.
}

/// A text box in the frame of `.input` (`mono`: `.input-m`).
pub(crate) fn text_box(
    state: &Entity<InputState>,
    focused: bool,
    bad: bool,
    mono: bool,
    p: &Palette,
) -> Div {
    input_frame(focused, bad, p)
        .w_full()
        .h(px(32.))
        .px(px(10.))
        .flex()
        .items_center()
        .when(mono, |d| d.font_family(theme::font_mono()))
        .child(
            Input::new(state)
                .appearance(false)
                .bordered(false)
                .h(px(30.))
                .px_0()
                .text_size(theme::fs(if mono { 12. } else { 13. })),
        )
}

// ---- the rules ----------------------------------------------------------------------------

/// What is wrong with a "/regex/" pattern, or None for plain words and a valid pattern.
#[cfg(test)]
pub fn pattern_error(p: &str) -> Option<String> {
    expr_error(p, false)
}

/// What is wrong with a box of a rule as the rule reads it (`use_regex`: one expression).
pub fn expr_error(p: &str, use_regex: bool) -> Option<String> {
    let err = bolttorrent_services::validate_expr(p, use_regex, "pattern").err()?;
    let why = match err.chain().find_map(|c| c.downcast_ref::<regex::Error>()) {
        Some(regex::Error::Syntax(s)) => s
            .lines()
            .rev()
            .find_map(|l| l.trim().strip_prefix("error: "))
            .unwrap_or("invalid pattern")
            .to_owned(),
        Some(other) => other.to_string(),
        None => err.root_cause().to_string(),
    };
    Some(if use_regex {
        l2(
            format!("This regular expression has an error: {why}."),
            format!("В регулярном выражении ошибка: {why}."),
        )
    } else {
        l2(
            format!("This /regex/ has an error: {why}. Fix it or use plain words."),
            format!("В этом /выражении/ ошибка: {why}. Исправьте его или напишите просто слова."),
        )
    })
}

/// What is wrong with an episode filter, or None.
pub fn episode_error(f: &str) -> Option<String> {
    (!bolttorrent_services::valid_episode_filter(f)).then(|| {
        L(
            "Write the season, x, then episodes each ending with ; like 1x2;8-15;5;30-;",
            "Напишите сезон, x и эпизоды, каждый с ; на конце, например 1x2;8-15;5;30-;",
        )
        .to_owned()
    })
}

/// The second line of a rule in the list: what it looks for, and why it takes nothing.
fn rule_line(r: &RssRule) -> String {
    let mut parts = Vec::new();
    if !r.enabled {
        parts.push(L("off", "выключено"));
    }
    if r.has_no_feeds() {
        parts.push(L("no feeds chosen", "ленты не выбраны"));
    }
    parts.push(match r.must_contain.trim() {
        "" => L("every item", "все записи"),
        w => w,
    });
    parts.join(" \u{b7} ")
}

/// Why a rule with chosen feeds takes nothing: none is chosen, or none of them is in the list.
fn feeds_note(r: &RssRule, feeds: &[RssFeed]) -> Option<&'static str> {
    if r.has_no_feeds() {
        return Some(L(
            "No feeds are chosen, so this rule takes nothing. Choose a feed or pick All feeds.",
            "Ленты не выбраны, поэтому правило ничего не берёт. Отметьте ленту или выберите «Все ленты».",
        ));
    }
    (!r.feeds.iter().any(|id| feeds.iter().any(|f| &f.id == id))).then(|| {
        L(
            "None of the selected feeds are available. Add one back or choose another feed.",
            "Выбранных лент нет в списке. Верните ленту или выберите другую.",
        )
    })
}

/// A copy of a rule under a new name and id, for "Clone rule".
pub fn clone_rule(r: &RssRule, taken: &[RssRule]) -> RssRule {
    let base = match lang() {
        Lang::En => format!("{} (copy)", r.name.trim()),
        Lang::Ru => format!("{} (копия)", r.name.trim()),
    };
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

/// Imported rules laid over the list: one of the same name is replaced (keeping its id), the
/// others are added at the end.
pub fn merge_imported(list: &mut Vec<RssRule>, imported: Vec<RssRule>) -> usize {
    let n = imported.len();
    for mut r in imported {
        match list.iter_mut().find(|x| x.name == r.name) {
            Some(old) => {
                r.id = old.id.clone();
                *old = r;
            }
            None => list.push(r),
        }
    }
    n
}

/// A feed address as `AddFeed` accepts it: http(s)://, no spaces.
pub fn is_feed_url(u: &str) -> bool {
    let l = u.to_ascii_lowercase();
    let rest = l
        .strip_prefix("http://")
        .or_else(|| l.strip_prefix("https://"));
    rest.is_some_and(|r| !r.is_empty() && !r.chars().any(char::is_whitespace))
}

fn base36(mut n: u128) -> String {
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

fn new_rule(feed: Option<&str>) -> RssRule {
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

/// What a rule's fields say is wrong (the red lines under them).
#[derive(Clone, Default, Debug, PartialEq)]
pub struct RuleErr {
    pub name: Option<String>,
    pub must: Option<String>,
    pub not: Option<String>,
    pub episodes: Option<String>,
}

impl RuleErr {
    fn any(&self) -> bool {
        self.name.is_some() || self.must.is_some() || self.not.is_some() || self.episodes.is_some()
    }
}

/// The errors of every rule, by id (`saveRules`).
///
/// A rule that is off may keep an expression that cannot be read here (it came from
/// qBittorrent): its box says so, and it does not hold up the other rules.
pub fn validate(rules: &[RssRule]) -> HashMap<String, RuleErr> {
    let mut out = HashMap::new();
    for r in rules {
        let e = RuleErr {
            name: r.name.trim().is_empty().then(|| {
                L(
                    "Name the rule, for example \u{201c}Fedora releases\u{201d}.",
                    "Назовите правило, например «Выпуски Fedora».",
                )
                .to_owned()
            }),
            must: expr_error(&r.must_contain, r.use_regex).filter(|_| r.enabled),
            not: expr_error(&r.must_not_contain, r.use_regex).filter(|_| r.enabled),
            episodes: episode_error(&r.episode_filter).filter(|_| r.enabled),
        };
        if e.any() {
            out.insert(r.id.clone(), e);
        }
    }
    out
}

/// An expression or an episode filter of the rule cannot be read here.
fn unreadable(r: &RssRule) -> bool {
    expr_error(&r.must_contain, r.use_regex).is_some()
        || expr_error(&r.must_not_contain, r.use_regex).is_some()
        || episode_error(&r.episode_filter).is_some()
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

// ---- the view -----------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tab {
    Items,
    Rules,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Field {
    AddUrl,
    Name,
    Must,
    Not,
    Episodes,
    Rename,
    NewFolder,
}

/// What is being renamed in place in the feed list.
#[derive(Clone, Debug, PartialEq)]
enum Renaming {
    Feed(String),
    Folder(String),
}

/// A line of the feed list: a folder or a feed, how deep.
#[derive(Clone, Debug, PartialEq)]
enum Entry {
    Folder { path: String, depth: usize },
    Feed { index: usize, depth: usize },
}

/// The feed list as a tree: at each level its folders (in the user's order), then its feeds.
fn tree(folders: &[String], feeds: &[RssFeed]) -> Vec<Entry> {
    fn level(at: &str, depth: usize, folders: &[String], feeds: &[RssFeed], out: &mut Vec<Entry>) {
        for f in folders {
            let parent = f
                .rsplit_once(bolttorrent_services::FOLDER_SEP)
                .map_or("", |(p, _)| p);
            if parent == at {
                out.push(Entry::Folder {
                    path: f.clone(),
                    depth,
                });
                level(f, depth + 1, folders, feeds, out);
            }
        }
        for (index, feed) in feeds.iter().enumerate() {
            // a feed in a folder that is gone shows at the top
            let here = if folders.contains(&feed.folder) {
                feed.folder.as_str()
            } else {
                ""
            };
            if here == at {
                out.push(Entry::Feed { index, depth });
            }
        }
    }
    let mut out = Vec::new();
    level("", 0, folders, feeds, &mut out);
    out
}

/// The last level of a folder path.
fn folder_name(path: &str) -> &str {
    path.rsplit(bolttorrent_services::FOLDER_SEP)
        .next()
        .unwrap_or(path)
}

/// `path` is `folder` or inside it.
fn in_folder(path: &str, folder: &str) -> bool {
    path == folder
        || path
            .strip_prefix(folder)
            .is_some_and(|r| r.starts_with(bolttorrent_services::FOLDER_SEP))
}

struct Inputs {
    add_url: Entity<InputState>,
    add_name: Entity<InputState>,
    name: Entity<InputState>,
    must: Entity<InputState>,
    not: Entity<InputState>,
    episodes: Entity<InputState>,
    days: Entity<InputState>,
    tags: Entity<InputState>,
    rename: Entity<InputState>,
    new_folder: Entity<InputState>,
    _subs: Vec<Subscription>,
}

pub struct RssView {
    model: Entity<AppModel>,
    focus: DialogFocus,
    presence: Shown<()>,
    inputs: Option<Inputs>,
    shown: bool,
    /// Bumped when the window closes: late answers to an earlier opening are dropped.
    era: u64,
    /// The `rss_rev` the feeds were last read at.
    rev: u64,
    feeds: Option<Vec<RssFeed>>,
    items: Vec<RssItem>,
    rules: Option<Vec<RssRule>>,
    /// The rules as the engine has them: different from `rules` means unsaved edits.
    saved: Vec<RssRule>,
    /// The feed whose items are shown; None: all.
    feed: Option<String>,
    tab: Tab,
    rule_id: Option<String>,
    /// The rule whose words are in the editor's boxes.
    editing: Option<String>,
    /// A refresh under way: Some(None) for all feeds.
    refreshing: Option<Option<String>>,
    /// The feed whose removal is being confirmed.
    confirm: Option<String>,
    /// The last test: the rule as tested and the ids it took.
    test: Option<(RssRule, Vec<String>)>,
    testing: bool,
    /// The test answer just came: the editor scrolls to it.
    show_test: bool,
    rule_err: HashMap<String, RuleErr>,
    failed: bool,
    add_err: Option<String>,
    adding: bool,
    /// A feed was added: its boxes are emptied on the next frame.
    clear_add: bool,
    focus_next: Option<Field>,
    menus: Menus,
    ed_scroll: ScrollHandle,
    rules_scroll: ScrollHandle,
    feeds_scroll: ScrollHandle,
    items_scroll: ScrollHandle,
    item_lines: Lines,
    /// Every folder of the feed list, in the user's order.
    folders: Vec<String>,
    /// The folder whose items are shown (then `feed` is None).
    folder: Option<String>,
    renaming: Option<Renaming>,
    /// The box for a new folder is open.
    adding_folder: bool,
    /// The name the rename box starts with, put in on the next frame.
    pending_rename: Option<String>,
    /// A folder was made: its box is emptied on the next frame.
    clear_folder_box: bool,
    /// A box in the feed list went away (renamed, made, cancelled): the dialog takes the focus
    /// back on the next frame, so Esc and the keys keep reaching it.
    focus_dialog: bool,
    /// A folder «Убрать папку» was pressed on: drawn as gone (its feeds a level up), removed
    /// when its toast's «Вернуть» has had its time, and the number of that press.
    folder_going: Option<(String, u64)>,
    goings: u64,
    /// The feed row under the pointer: only it (and the chosen one) shows its trash.
    hovered_feed: Option<String>,
}

/// How long «Вернуть» is offered after a folder is removed.
const UNDO_FOR: u32 = 6;

/// The feed list as it is once `path` is removed: its folders and feeds a level up (as
/// `bolttorrent_services::rss` does it), for the moments «Вернуть» is offered.
fn without_folder(folders: &[String], feeds: &[RssFeed], path: &str) -> (Vec<String>, Vec<RssFeed>) {
    let sep = bolttorrent_services::FOLDER_SEP;
    let parent = path.rsplit_once(sep).map_or("", |(a, _)| a).to_owned();
    let up = |p: &str| -> String {
        let rest = p[path.len()..].trim_start_matches(sep);
        match (parent.is_empty(), rest.is_empty()) {
            (true, _) => rest.to_owned(),
            (false, true) => parent.clone(),
            (false, false) => format!("{parent}{sep}{rest}"),
        }
    };
    let mut out: Vec<String> = Vec::new();
    for p in folders {
        if p == path {
            continue;
        }
        let n = if in_folder(p, path) { up(p) } else { p.clone() };
        if !n.is_empty() && !out.contains(&n) {
            out.push(n);
        }
    }
    let feeds = feeds
        .iter()
        .cloned()
        .map(|mut f| {
            if in_folder(&f.folder, path) {
                f.folder = up(&f.folder);
            }
            f
        })
        .collect();
    (out, feeds)
}

/// The feeds a rule names follow the list: one that was removed is named by its address (as
/// the engine keeps it, so the rule never widens to every feed), and one that is in the list
/// (again) by its id. Rules being edited keep their edits.
fn follow_feeds(rules: &mut [RssRule], old: &[RssFeed], new: &[RssFeed]) {
    for f in rules.iter_mut().flat_map(|r| &mut r.feeds) {
        if let Some(n) = new.iter().find(|n| n.url == *f) {
            f.clone_from(&n.id);
        } else if !new.iter().any(|n| n.id == *f)
            && let Some(gone) = old.iter().find(|o| o.id == *f)
        {
            f.clone_from(&gone.url);
        }
    }
}

/// The articles of one feed, of the feeds of a folder, or all, in the engine's order: newest
/// first, one without a date where it was first seen.
fn chosen<'a>(
    items: &'a [RssItem],
    feed: Option<&'a str>,
    folder: Option<Vec<&'a str>>,
) -> impl Iterator<Item = &'a RssItem> {
    items.iter().filter(move |x| {
        feed.is_none_or(|f| x.feed_id == f)
            && folder
                .as_ref()
                .is_none_or(|ids| ids.contains(&x.feed_id.as_str()))
    })
}

mod rule_editor;

impl RssView {
    pub fn new(model: Entity<AppModel>, cx: &mut Context<Self>) -> Self {
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        // A folder that only waits for its «Undo» to pass goes before the app does.
        cx.on_app_quit(|this, cx| {
            let call = this.folder_going.take().map(|(path, _)| {
                let b = this.model.read(cx).backend();
                b.rss_feed_op(FeedOp::RemoveFolder(path))
            });
            async move {
                if let Some(call) = call {
                    let _ = call.await;
                }
            }
        })
        .detach();
        Self {
            model,
            focus: DialogFocus::new(cx),
            presence: Shown::default(),
            inputs: None,
            shown: false,
            era: 0,
            rev: 0,
            feeds: None,
            items: Vec::new(),
            rules: None,
            saved: Vec::new(),
            feed: None,
            tab: Tab::Items,
            rule_id: None,
            editing: None,
            refreshing: None,
            confirm: None,
            test: None,
            testing: false,
            show_test: false,
            rule_err: HashMap::new(),
            failed: false,
            add_err: None,
            adding: false,
            clear_add: false,
            focus_next: None,
            menus: Menus::default(),
            ed_scroll: ScrollHandle::new(),
            rules_scroll: ScrollHandle::new(),
            feeds_scroll: ScrollHandle::new(),
            items_scroll: ScrollHandle::new(),
            item_lines: Lines::default(),
            folders: Vec::new(),
            folder: None,
            renaming: None,
            adding_folder: false,
            pending_rename: None,
            clear_folder_box: false,
            focus_dialog: false,
            folder_going: None,
            goings: 0,
            hovered_feed: None,
        }
    }

    /// «Убрать папку»: the folder goes from the list at once and «Вернуть» is offered in a
    /// toast; it is removed for good when the toast has had its time. One at a time: a second
    /// folder removes the first now.
    fn remove_folder(&mut self, path: String, cx: &mut Context<Self>) {
        if let Some((before, _)) = self.folder_going.take() {
            self.feed_op(FeedOp::RemoveFolder(before), cx);
        }
        self.goings += 1;
        let n = self.goings;
        let name = folder_name(&path).to_owned();
        self.folder_going = Some((path, n));
        let weak = cx.entity().downgrade();
        let back = ToastAction {
            label: L("Undo", "Вернуть").to_owned(),
            run: Rc::new(move |_: &mut AppModel, cx: &mut Context<AppModel>| {
                let _ = weak.update(cx, |this, cx| {
                    if this.folder_going.as_ref().is_some_and(|(_, k)| *k == n) {
                        this.folder_going = None;
                        cx.notify();
                    }
                });
            }),
        };
        self.model.update(cx, |m, cx| {
            m.toast(
                l2(
                    format!("Folder \u{201c}{name}\u{201d} removed; its feeds moved up"),
                    format!("Папка «{name}» убрана, её ленты поднялись выше"),
                ),
                ToastTone::Info,
                Some(UNDO_FOR),
                Some(back),
                cx,
            );
        });
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            cx.background_executor()
                .timer(std::time::Duration::from_secs(u64::from(UNDO_FOR)))
                .await;
            let _ = this.update(cx, |this, cx| {
                if let Some((path, _)) = this.folder_going.take_if(|(_, k)| *k == n) {
                    this.feed_op(FeedOp::RemoveFolder(path), cx);
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn ensure_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.inputs.is_some() {
            return;
        }
        let add_url = cx.new(|cx| InputState::new(window, cx).placeholder("https://\u{2026}/rss"));
        let add_name = cx.new(|cx| InputState::new(window, cx));
        let name = cx.new(|cx| {
            InputState::new(window, cx).placeholder(L(
                "For example, Fedora releases",
                "Например, выпуски Fedora",
            ))
        });
        let must = cx.new(|cx| InputState::new(window, cx).placeholder("fedora workstation"));
        let not = cx.new(|cx| InputState::new(window, cx).placeholder("beta|rc"));
        let episodes = cx.new(|cx| InputState::new(window, cx).placeholder("1x2;8-15;5;30-;"));
        // Whole days only: a letter typed or pasted here is refused instead of reading as 0.
        let days = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("0")
                .validate(|s, _| s.len() <= 5 && s.chars().all(|c| c.is_ascii_digit()))
        });
        let tags =
            cx.new(|cx| InputState::new(window, cx).placeholder(L("series, hd", "сериал, hd")));
        let rename = cx.new(|cx| InputState::new(window, cx));
        let new_folder = cx
            .new(|cx| InputState::new(window, cx).placeholder(L("Folder name", "Название папки")));
        let subs = vec![
            cx.subscribe(&episodes, |this, s, ev: &InputEvent, cx| {
                if let InputEvent::Change = ev {
                    let v = s.read(cx).value().to_string();
                    this.edit_rule(cx, move |r| {
                        let changed = r.episode_filter != v;
                        r.episode_filter = v;
                        changed
                    });
                }
            }),
            cx.subscribe(&days, |this, s, ev: &InputEvent, cx| {
                if let InputEvent::Change = ev {
                    let v = s.read(cx).value().trim().parse::<u32>().unwrap_or(0);
                    this.edit_rule(cx, move |r| {
                        let changed = r.ignore_days != v;
                        r.ignore_days = v;
                        changed
                    });
                }
            }),
            cx.subscribe(&tags, |this, s, ev: &InputEvent, cx| {
                if let InputEvent::Change = ev {
                    let v: Vec<String> = s
                        .read(cx)
                        .value()
                        .split(',')
                        .map(|t| t.trim().to_owned())
                        .filter(|t| !t.is_empty())
                        .collect();
                    this.edit_rule(cx, move |r| {
                        let changed = r.tags != v;
                        r.tags = v;
                        changed
                    });
                }
            }),
            cx.subscribe(&rename, |this, _, ev: &InputEvent, cx| match ev {
                InputEvent::PressEnter { .. } => {
                    this.commit_rename(cx);
                    this.focus_dialog = true;
                }
                InputEvent::Blur => {
                    this.renaming = None;
                    cx.notify();
                }
                _ => {}
            }),
            cx.subscribe(&new_folder, |this, _, ev: &InputEvent, cx| match ev {
                InputEvent::PressEnter { .. } => {
                    this.commit_new_folder(cx);
                    this.focus_dialog = true;
                }
                InputEvent::Blur => {
                    this.adding_folder = false;
                    cx.notify();
                }
                _ => {}
            }),
            cx.subscribe(&add_url, |this, _, ev: &InputEvent, cx| {
                if let InputEvent::PressEnter { .. } = ev {
                    this.submit_feed(cx);
                }
            }),
            cx.subscribe(&add_name, |this, _, ev: &InputEvent, cx| {
                if let InputEvent::PressEnter { .. } = ev {
                    this.submit_feed(cx);
                }
            }),
            cx.subscribe(&name, |this, s, ev: &InputEvent, cx| {
                if let InputEvent::Change = ev {
                    let v = s.read(cx).value().to_string();
                    this.edit_rule(cx, move |r| {
                        let changed = r.name != v;
                        r.name = v;
                        changed
                    });
                }
            }),
            cx.subscribe(&must, |this, s, ev: &InputEvent, cx| {
                if let InputEvent::Change = ev {
                    let v = s.read(cx).value().to_string();
                    this.edit_rule(cx, move |r| {
                        let changed = r.must_contain != v;
                        r.must_contain = v;
                        changed
                    });
                }
            }),
            cx.subscribe(&not, |this, s, ev: &InputEvent, cx| {
                if let InputEvent::Change = ev {
                    let v = s.read(cx).value().to_string();
                    this.edit_rule(cx, move |r| {
                        let changed = r.must_not_contain != v;
                        r.must_not_contain = v;
                        changed
                    });
                }
            }),
        ];
        self.inputs = Some(Inputs {
            add_url,
            add_name,
            name,
            must,
            not,
            episodes,
            days,
            tags,
            rename,
            new_folder,
            _subs: subs,
        });
    }

    /// Runs an engine call; a failure is the model's toast. `then` gets the answer (None when
    /// it failed).
    fn run<T: Send + 'static>(
        &mut self,
        what: impl Into<String>,
        call: Call<T>,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, Option<T>, &mut Context<Self>) + 'static,
    ) {
        let what = what.into();
        let task = self.model.update(cx, |m, cx| m.act(what, call, cx));
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let r = task.await;
            let _ = this.update(cx, |this, cx| {
                then(this, r, cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn toast(&self, text: String, cx: &mut Context<Self>) {
        self.model.update(cx, |m, cx| {
            m.toast(text, ToastTone::Ok, None, None, cx);
        });
    }

    fn dirty(&self) -> bool {
        self.rules.as_ref().is_some_and(|r| *r != self.saved)
    }

    fn rule(&self) -> Option<&RssRule> {
        let id = self.rule_id.as_deref()?;
        self.rules.as_ref()?.iter().find(|r| r.id == id)
    }

    // ---- reading ------------------------------------------------------------------------

    fn load(&mut self, cx: &mut Context<Self>) {
        let b = self.model.read(cx).backend();
        let era = self.era;
        let call: Call<(Vec<RssFeed>, Vec<RssItem>, Vec<String>)> = Box::pin(
            futures::future::try_join3(b.rss_feeds(), b.rss_items(None), b.rss_folders()),
        );
        self.run(
            L("Couldn't read the feeds", "Не удалось прочитать ленты"),
            call,
            cx,
            move |this, r, _| {
                if this.era != era {
                    return;
                }
                match r {
                    Some((feeds, items, folders)) => {
                        this.failed = false;
                        if this.folder.as_ref().is_some_and(|f| !folders.contains(f)) {
                            this.folder = None;
                        }
                        let old = this.feeds.replace(feeds).unwrap_or_default();
                        let new = this.feeds.as_deref().unwrap_or_default();
                        follow_feeds(&mut this.saved, &old, new);
                        if let Some(rules) = &mut this.rules {
                            follow_feeds(rules, &old, new);
                        }
                        this.items = items;
                        this.folders = folders;
                    }
                    None => this.failed = true,
                }
            },
        );
    }

    fn load_rules(&mut self, cx: &mut Context<Self>) {
        let start = self.model.update(cx, |m, _| m.rss_start.take());
        let call = self.model.read(cx).backend().rss_rules();
        let era = self.era;
        self.run(
            L("Couldn't read the rules", "Не удалось прочитать правила"),
            call,
            cx,
            move |this, r, cx| {
                let Some(r) = r else { return };
                if this.era != era {
                    return;
                }
                this.saved = r.clone();
                this.rule_err.clear();
                this.rule_id = match this.rule_id.take() {
                    Some(cur) if r.iter().any(|x| x.id == cur) => Some(cur),
                    _ => r.first().map(|x| x.id.clone()),
                };
                this.editing = None;
                let first = r.first().cloned();
                this.rules = Some(r);
                // The demo opens on the rules (`--rss rules`), or tests the first (`--rss test`).
                if matches!(start.as_deref(), Some("rules" | "test")) {
                    this.tab = Tab::Rules;
                }
                if start.as_deref() == Some("test")
                    && let Some(first) = first
                {
                    this.run_test(first, cx);
                }
            },
        );
    }

    // ---- feeds --------------------------------------------------------------------------

    fn close(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        if self.menus.close() {
            cx.notify();
            return;
        }
        self.confirm = None;
        self.model.update(cx, |m, cx| m.open_rss(false, cx));
    }

    /// To Intake: through the add dialog, or at once when Settings → Downloads switched the
    /// dialog off (as Search and an opened file do); then the window stays.
    fn download(&mut self, link: String, cx: &mut Context<Self>) {
        self.confirm = None;
        let Some(source) = source_of(&link) else {
            self.model.update(cx, |m, cx| {
                m.toast(no_source(), ToastTone::Error, None, None, cx);
            });
            return;
        };
        self.model.update(cx, |m, cx| {
            let direct = m
                .snap
                .as_deref()
                .is_some_and(|s| !s.settings.adding.show_dialog);
            if direct {
                crate::views::dialogs::quick::add_now(m, vec![source], cx);
            } else {
                m.open_rss(false, cx);
                m.open_gate(
                    Some(Gate {
                        kind: Kind::Intake,
                        source: Some(source),
                    }),
                    cx,
                );
            }
        });
    }

    fn refresh(&mut self, id: Option<String>, cx: &mut Context<Self>) {
        self.refreshing = Some(id.clone());
        let what = if id.is_some() {
            L("Couldn't refresh the feed", "Не удалось обновить ленту")
        } else {
            L("Couldn't refresh the feeds", "Не удалось обновить ленты")
        };
        let call = self.model.read(cx).backend().rss_refresh(id);
        self.run(what, call, cx, |this, _, _| this.refreshing = None);
        cx.notify();
    }

    fn set_enabled(&mut self, id: String, enabled: bool, cx: &mut Context<Self>) {
        let Some(f) = self
            .feeds
            .as_mut()
            .and_then(|fs| fs.iter_mut().find(|f| f.id == id))
        else {
            return;
        };
        f.enabled = enabled;
        let name = f.name.clone();
        let what = l2(
            format!("Couldn't change \u{201c}{name}\u{201d}"),
            format!("Не удалось изменить «{name}»"),
        );
        let call = self
            .model
            .read(cx)
            .backend()
            .rss_set_feed(&id, name, enabled);
        self.run(what, call, cx, move |this, ok, _| {
            // Not saved: the tick goes back to what the engine has.
            if ok.is_none()
                && let Some(f) = this.feeds.iter_mut().flatten().find(|f| f.id == id)
            {
                f.enabled = !enabled;
            }
        });
        cx.notify();
    }

    fn remove(&mut self, id: String, name: String, cx: &mut Context<Self>) {
        self.confirm = None;
        let what = l2(
            format!("Couldn't remove \u{201c}{name}\u{201d}"),
            format!("Не удалось удалить «{name}»"),
        );
        let call = self.model.read(cx).backend().rss_remove_feed(&id);
        self.run(what, call, cx, move |this, ok, cx| {
            if ok.is_none() {
                return;
            }
            if this.feed.as_deref() == Some(id.as_str()) {
                this.feed = None;
            }
            this.toast(
                l2(
                    format!("Feed \u{201c}{name}\u{201d} removed"),
                    format!("Лента «{name}» удалена"),
                ),
                cx,
            );
        });
        cx.notify();
    }

    fn submit_feed(&mut self, cx: &mut Context<Self>) {
        let Some(i) = &self.inputs else { return };
        let url = i.add_url.read(cx).value().trim().to_owned();
        let name = i.add_name.read(cx).value().trim().to_owned();
        if !is_feed_url(&url) {
            self.add_err = Some(
                L(
                    "Paste the feed address: it starts with http:// or https://.",
                    "Вставьте адрес ленты: он начинается с http:// или https://.",
                )
                .to_owned(),
            );
            self.focus_next = Some(Field::AddUrl);
            cx.notify();
            return;
        }
        self.add_err = None;
        self.adding = true;
        let call = self
            .model
            .read(cx)
            .backend()
            .rss_add_feed(url, (!name.is_empty()).then_some(name));
        self.run(
            L("Couldn't add the feed", "Не удалось добавить ленту"),
            call,
            cx,
            |this, id, cx| {
                this.adding = false;
                let Some(id) = id else { return };
                this.clear_add = true;
                // a feed added while a folder is chosen goes into it
                if let Some(folder) = this.folder.take() {
                    this.feed_op(
                        FeedOp::MoveFeed {
                            id: id.clone(),
                            folder,
                            before: None,
                        },
                        cx,
                    );
                }
                this.feed = Some(id.clone());
                this.tab = Tab::Items;
                this.refresh(Some(id), cx);
            },
        );
        cx.notify();
    }

    /// A change of the list (folders, order, read marks); the list is read again after it.
    fn feed_op(&mut self, op: FeedOp, cx: &mut Context<Self>) {
        let call = self.model.read(cx).backend().rss_feed_op(op);
        self.run(
            L(
                "Couldn't change the feed list",
                "Не удалось изменить список лент",
            ),
            call,
            cx,
            |this, _, cx| this.load(cx),
        );
    }

    fn start_rename(&mut self, what: Renaming, cx: &mut Context<Self>) {
        let now = match &what {
            Renaming::Feed(id) => self
                .feeds
                .iter()
                .flatten()
                .find(|f| &f.id == id)
                .map(|f| f.name.clone())
                .unwrap_or_default(),
            Renaming::Folder(p) => folder_name(p).to_owned(),
        };
        self.renaming = Some(what);
        self.adding_folder = false;
        self.focus_next = Some(Field::Rename);
        self.pending_rename = Some(now);
        cx.notify();
    }

    fn commit_rename(&mut self, cx: &mut Context<Self>) {
        let (Some(what), Some(i)) = (self.renaming.take(), &self.inputs) else {
            return;
        };
        let name = i.rename.read(cx).value().trim().to_owned();
        match what {
            Renaming::Feed(id) => {
                let Some(f) = self.feeds.iter().flatten().find(|f| f.id == id).cloned() else {
                    return;
                };
                // an empty name gives the feed its own title back
                let call = self
                    .model
                    .read(cx)
                    .backend()
                    .rss_set_feed(&id, name, f.enabled);
                self.run(
                    L("Couldn't rename the feed", "Не удалось переименовать ленту"),
                    call,
                    cx,
                    |this, _, cx| this.load(cx),
                );
            }
            Renaming::Folder(path) => {
                if name.is_empty() || name == folder_name(&path) {
                    cx.notify();
                    return;
                }
                if self.folder.as_deref() == Some(path.as_str()) {
                    self.folder = None;
                }
                self.feed_op(FeedOp::RenameFolder { path, name }, cx);
            }
        }
        cx.notify();
    }

    /// Esc in the rename box: the old name stays, the dialog takes the focus back.
    fn cancel_rename(&mut self, cx: &mut Context<Self>) {
        self.renaming = None;
        self.focus_dialog = true;
        cx.notify();
    }

    /// Esc in the new folder's box.
    fn cancel_new_folder(&mut self, cx: &mut Context<Self>) {
        self.adding_folder = false;
        self.focus_dialog = true;
        cx.notify();
    }

    fn commit_new_folder(&mut self, cx: &mut Context<Self>) {
        let Some(i) = &self.inputs else { return };
        let name = i
            .new_folder
            .read(cx)
            .value()
            .trim()
            .replace(['\\', '/'], " ");
        self.adding_folder = false;
        if name.trim().is_empty() {
            cx.notify();
            return;
        }
        // inside the chosen folder, if one is chosen
        let path = match &self.folder {
            Some(f) => format!("{f}{}{}", bolttorrent_services::FOLDER_SEP, name.trim()),
            None => name.trim().to_owned(),
        };
        self.clear_folder_box = true;
        self.feed_op(FeedOp::AddFolder(path), cx);
        cx.notify();
    }

    /// The feeds next to `id` in its folder, in order.
    fn siblings_of_feed(&self, id: &str) -> Vec<String> {
        let feeds = self.feeds.clone().unwrap_or_default();
        let Some(me) = feeds.iter().find(|f| f.id == id) else {
            return Vec::new();
        };
        feeds
            .iter()
            .filter(|f| f.folder == me.folder)
            .map(|f| f.id.clone())
            .collect()
    }

    /// Whether a feed can go up and down among the feeds of its folder.
    fn feed_moves(&self, id: &str) -> (bool, bool) {
        let sib = self.siblings_of_feed(id);
        match sib.iter().position(|x| x == id) {
            Some(at) => (at > 0, at + 1 < sib.len()),
            None => (false, false),
        }
    }

    /// The folders next to `path` (the same parent), in order.
    fn siblings_of_folder(&self, path: &str) -> Vec<String> {
        let parent = |p: &str| {
            p.rsplit_once(bolttorrent_services::FOLDER_SEP)
                .map_or(String::new(), |(a, _)| a.to_owned())
        };
        let mine = parent(path);
        self.folders
            .iter()
            .filter(|f| parent(f) == mine)
            .cloned()
            .collect()
    }

    /// Whether a folder can go up and down among the folders next to it.
    fn folder_moves(&self, path: &str) -> (bool, bool) {
        let sib = self.siblings_of_folder(path);
        match sib.iter().position(|x| x == path) {
            Some(at) => (at > 0, at + 1 < sib.len()),
            None => (false, false),
        }
    }

    /// Moves a feed one place up (`up`) or down among the feeds of its folder.
    fn move_feed(&mut self, id: String, up: bool, cx: &mut Context<Self>) {
        let sib = self.siblings_of_feed(&id);
        let Some(at) = sib.iter().position(|x| *x == id) else {
            return;
        };
        let folder = self
            .feeds
            .iter()
            .flatten()
            .find(|f| f.id == id)
            .map(|f| f.folder.clone())
            .unwrap_or_default();
        let before = if up {
            if at == 0 {
                return;
            }
            Some(sib[at - 1].clone())
        } else {
            if at + 1 >= sib.len() {
                return;
            }
            sib.get(at + 2).cloned()
        };
        self.feed_op(FeedOp::MoveFeed { id, folder, before }, cx);
    }

    /// Moves a folder one place up or down among the folders next to it.
    fn move_folder(&mut self, path: String, up: bool, cx: &mut Context<Self>) {
        let sib = self.siblings_of_folder(&path);
        let Some(at) = sib.iter().position(|x| *x == path) else {
            return;
        };
        let before = if up {
            if at == 0 {
                return;
            }
            Some(sib[at - 1].clone())
        } else {
            if at + 1 >= sib.len() {
                return;
            }
            sib.get(at + 2).cloned()
        };
        self.feed_op(FeedOp::MoveFolder { path, before }, cx);
    }

    /// Marks what is shown as read: the chosen feed, the chosen folder, or everything.
    fn mark_shown_read(&mut self, cx: &mut Context<Self>) {
        let op = FeedOp::MarkRead {
            item: None,
            feed: self.feed.clone(),
            folder: if self.feed.is_none() {
                self.folder.clone()
            } else {
                None
            },
        };
        self.feed_op(op, cx);
    }

    fn mark_item_read(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(it) = self.items.iter_mut().find(|x| x.id == id) {
            if it.read {
                return;
            }
            it.read = true;
        }
        self.feed_op(
            FeedOp::MarkRead {
                item: Some(id.to_owned()),
                feed: None,
                folder: None,
            },
            cx,
        );
    }

    fn copy_text(&mut self, text: String, toast: String, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.toast(toast, cx);
    }

    /// Opens an article's page in the browser and marks it read.
    fn open_page(&mut self, item_id: String, url: String, cx: &mut Context<Self>) {
        open_web(&url, cx);
        self.mark_item_read(&item_id, cx);
    }

    // ---- rules: clone, episodes, qBittorrent's file ----------------------------------------

    fn clone_current(&mut self, cx: &mut Context<Self>) {
        let Some(r) = self.rule().cloned() else {
            return;
        };
        let Some(rules) = self.rules.as_mut() else {
            return;
        };
        let copy = clone_rule(&r, rules);
        self.rule_id = Some(copy.id.clone());
        rules.push(copy);
        self.focus_next = Some(Field::Name);
        cx.notify();
    }

    fn clear_episodes(&mut self, cx: &mut Context<Self>) {
        self.edit_rule(cx, |r| {
            let changed = !r.previously_matched.is_empty() || r.last_match.is_some();
            r.previously_matched.clear();
            r.last_match = None;
            r.take_state = true;
            changed
        });
    }

    /// Saves the rules shown (with unsaved edits) as qBittorrent's `download_rules.json`.
    fn export_rules(&mut self, cx: &mut Context<Self>) {
        let Some(rules) = self.rules.clone() else {
            return;
        };
        let dir = crate::views::dialogs::downloads_dir();
        let rx = crate::pick::own_place(&dir, "download_rules.json", cx);
        let model = self.model.clone();
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let what = L("Couldn't export the rules", "Не удалось сохранить правила");
            let to = match rx.await {
                Ok(Ok(Some(path))) => path,
                Ok(Err(e)) => {
                    model.update(cx, |m, cx| m.failed(what, &e, cx));
                    return;
                }
                _ => return,
            };
            let task = model.update(cx, |m, cx| {
                let call = m.backend().rss_rules_to_qb(rules);
                m.act(what, call, cx)
            });
            let Some(text) = task.await else { return };
            match crate::pick::write(&to, text) {
                Ok(()) => {
                    let _ = this.update(cx, |this, cx| {
                        let shown = to.display().to_string();
                        this.toast(
                            l2(
                                format!("Rules saved for qBittorrent: {shown}"),
                                format!("Правила сохранены для qBittorrent: {shown}"),
                            ),
                            cx,
                        );
                    });
                }
                Err(e) => {
                    let e = anyhow::Error::from(e);
                    model.update(cx, |m, cx| m.failed(what, &e, cx));
                }
            }
        })
        .detach();
    }

    /// Reads a qBittorrent rules file into the list as unsaved changes.
    fn import_rules(&mut self, cx: &mut Context<Self>) {
        let rx = crate::pick::own_files(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        }, cx);
        let model = self.model.clone();
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let what = L("Couldn't import the rules", "Не удалось загрузить правила");
            let path = match rx.await {
                Ok(Ok(Some(paths))) => match paths.into_iter().next() {
                    Some(p) => p,
                    None => return,
                },
                Ok(Err(e)) => {
                    model.update(cx, |m, cx| m.failed(what, &e, cx));
                    return;
                }
                _ => return,
            };
            let text = match crate::pick::read(&path) {
                Ok(t) => t,
                Err(e) => {
                    let e = anyhow::Error::from(e);
                    model.update(cx, |m, cx| m.failed(what, &e, cx));
                    return;
                }
            };
            let task = model.update(cx, |m, cx| {
                let call = m.backend().rss_rules_from_qb(text);
                m.act(what, call, cx)
            });
            let Some(rules) = task.await else { return };
            let _ = this.update(cx, |this, cx| {
                let list = this.rules.get_or_insert_with(Vec::new);
                let off = rules.iter().filter(|r| unreadable(r)).count();
                let n = merge_imported(list, rules);
                this.tab = Tab::Rules;
                if this.rule_id.is_none() {
                    this.rule_id = list.first().map(|r| r.id.clone());
                }
                this.editing = None;
                this.toast(
                    l2(
                        format!("{n} rules read; save them to keep them"),
                        format!("Прочитано правил: {n}; сохраните, чтобы они остались"),
                    ),
                    cx,
                );
                if off > 0 {
                    this.toast(
                        l2(
                            format!("Switched off, as their expressions don't work here: {off}"),
                            format!("Выключено, потому что выражения здесь не работают: {off}"),
                        ),
                        cx,
                    );
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn set_interval(&mut self, mins: u32, cx: &mut Context<Self>) {
        self.model.update(cx, |m, cx| {
            m.save_app_settings(
                L(
                    "Couldn't save the settings",
                    "Не удалось сохранить настройки",
                ),
                |a| a.rss_refresh_mins = mins,
                cx,
            );
        });
    }

    // ---- rules --------------------------------------------------------------------------

    /// Changes the open rule; `f` says whether anything changed (the boxes echo their own
    /// value when a rule is chosen). A change clears that rule's errors.
    fn edit_rule(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut RssRule) -> bool) {
        let Some(id) = self.rule_id.clone() else {
            return;
        };
        if self.editing.as_deref() != Some(id.as_str()) {
            return;
        }
        let Some(r) = self
            .rules
            .as_mut()
            .and_then(|rs| rs.iter_mut().find(|r| r.id == id))
        else {
            return;
        };
        if f(r) {
            if let Some(e) = self.rule_err.get_mut(&id) {
                *e = RuleErr::default();
            }
            cx.notify();
        }
    }

    fn add_rule(&mut self, cx: &mut Context<Self>) {
        let r = new_rule(self.feed.as_deref());
        self.rule_id = Some(r.id.clone());
        self.rules.get_or_insert_with(Vec::new).push(r);
        self.tab = Tab::Rules;
        self.focus_next = Some(Field::Name);
        cx.notify();
    }

    fn delete_rule(&mut self, cx: &mut Context<Self>) {
        let (Some(rules), Some(id)) = (self.rules.as_mut(), self.rule_id.clone()) else {
            return;
        };
        let Some(i) = rules.iter().position(|r| r.id == id) else {
            return;
        };
        rules.remove(i);
        self.rule_id = rules
            .get(i.min(rules.len().saturating_sub(1)))
            .map(|r| r.id.clone());
        cx.notify();
    }

    fn run_test(&mut self, rule: RssRule, cx: &mut Context<Self>) {
        self.testing = true;
        let call = self.model.read(cx).backend().rss_test_rule(rule.clone());
        self.run(
            L("Couldn't test the rule", "Не удалось проверить правило"),
            call,
            cx,
            move |this, ids, _| {
                this.testing = false;
                if let Some(ids) = ids {
                    this.test = Some((rule, ids));
                    this.show_test = true;
                }
            },
        );
        cx.notify();
    }

    fn save_rules(&mut self, cx: &mut Context<Self>) {
        let Some(rules) = self.rules.clone() else {
            return;
        };
        let errs = validate(&rules);
        let bad = rules.iter().find(|r| errs.contains_key(&r.id)).cloned();
        self.rule_err = errs;
        if let Some(bad) = bad {
            let e = &self.rule_err[&bad.id];
            self.focus_next = Some(if e.name.is_some() {
                Field::Name
            } else if e.must.is_some() {
                Field::Must
            } else if e.not.is_some() {
                Field::Not
            } else {
                Field::Episodes
            });
            self.tab = Tab::Rules;
            self.rule_id = Some(bad.id);
            cx.notify();
            return;
        }
        let next: Vec<RssRule> = rules
            .into_iter()
            .map(|r| RssRule {
                name: r.name.trim().to_owned(),
                ..r
            })
            .collect();
        let call = self.model.read(cx).backend().rss_set_rules(next.clone());
        self.run(
            L("Couldn't save the rules", "Не удалось сохранить правила"),
            call,
            cx,
            move |this, ok, cx| {
                if ok.is_none() {
                    return;
                }
                // the engine took the episodes it was given; later saves keep its own
                let next: Vec<RssRule> = next
                    .into_iter()
                    .map(|r| RssRule {
                        take_state: false,
                        ..r
                    })
                    .collect();
                this.rules = Some(next.clone());
                this.saved = next;
                this.toast(L("Rules saved", "Правила сохранены").to_owned(), cx);
            },
        );
        cx.notify();
    }

    fn pick_folder(&mut self, cx: &mut Context<Self>) {
        let rx = crate::pick::paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: None,
        }, cx);
        let model = self.model.clone();
        cx.spawn(
            async move |this: WeakEntity<Self>, cx: &mut AsyncApp| match rx.await {
                Ok(Ok(Some(paths))) => {
                    if let Some(path) = paths.into_iter().next() {
                        let path = path.to_string_lossy().into_owned();
                        let _ = this.update(cx, |this, cx| {
                            this.edit_rule(cx, move |r| {
                                r.folder = Some(path);
                                true
                            })
                        });
                    }
                }
                Ok(Err(e)) => {
                    model.update(cx, |m, cx| {
                        m.failed(
                            L(
                                "Couldn't open the folder picker",
                                "Не удалось открыть выбор папки",
                            ),
                            &e,
                            cx,
                        )
                    });
                }
                _ => {}
            },
        )
        .detach();
    }
}

impl Render for RssView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let open = self.model.read(cx).rss_open;
        let opened = self.focus.sync(open, window, cx);
        self.ensure_inputs(window, cx);
        if !open && self.shown {
            self.shown = false;
            self.era += 1;
            self.confirm = None;
            self.menus.close();
        }
        // The feeds and rules stay as they were while the dialog leaves.
        let Some(at) = self.presence.tick_open(open, window, cx) else {
            return div().into_any_element();
        };
        let rev = self.model.read(cx).rss_rev;
        if open && (opened || !self.shown) {
            self.shown = true;
            self.failed = false;
            self.rev = rev;
            self.load(cx);
            // Unsaved rule edits survive closing the window; only a clean list is read again.
            if !self.dirty() {
                self.load_rules(cx);
            }
        } else if open && rev != self.rev {
            self.rev = rev;
            self.load(cx);
        }

        // The window's height less the dialog's header, footer and its room around it.
        let body_h = (window.viewport_size().height.as_f32() - 202. - dialog_top() - DIALOG_EDGE)
            .clamp(360., 560.);
        // The feed list keeps room for about three feeds between «All feeds» and the form that
        // adds one; in a window too low for that (960×640, larger text) the list and the form
        // scroll together instead of the list shrinking to a sliver.
        let compact = body_h < 348. + 84. * text_scale();

        // The boxes of the editor follow the chosen rule; then whatever asked for the focus.
        if let Some(i) = &self.inputs {
            if self.clear_add {
                self.clear_add = false;
                i.add_url.update(cx, |s, cx| s.set_value("", window, cx));
                i.add_name.update(cx, |s, cx| s.set_value("", window, cx));
            }
            if let Some(v) = self.pending_rename.take() {
                i.rename.update(cx, |s, cx| s.set_value(v, window, cx));
            }
            if self.clear_folder_box {
                self.clear_folder_box = false;
                i.new_folder.update(cx, |s, cx| s.set_value("", window, cx));
            }
            if self.editing != self.rule_id {
                let r = self.rule().cloned();
                if let Some(r) = &r {
                    i.name
                        .update(cx, |s, cx| s.set_value(r.name.clone(), window, cx));
                    i.must
                        .update(cx, |s, cx| s.set_value(r.must_contain.clone(), window, cx));
                    i.not.update(cx, |s, cx| {
                        s.set_value(r.must_not_contain.clone(), window, cx)
                    });
                    i.episodes.update(cx, |s, cx| {
                        s.set_value(r.episode_filter.clone(), window, cx)
                    });
                    let days = if r.ignore_days == 0 {
                        String::new()
                    } else {
                        r.ignore_days.to_string()
                    };
                    i.days.update(cx, |s, cx| s.set_value(days, window, cx));
                    i.tags
                        .update(cx, |s, cx| s.set_value(r.tags.join(", "), window, cx));
                }
                self.editing = r.map(|r| r.id);
            }
            if let Some(f) = self.focus_next.take().filter(|_| open) {
                let h = match f {
                    Field::AddUrl => i.add_url.clone(),
                    Field::Name => i.name.clone(),
                    Field::Must => i.must.clone(),
                    Field::Not => i.not.clone(),
                    Field::Episodes => i.episodes.clone(),
                    Field::Rename => i.rename.clone(),
                    Field::NewFolder => i.new_folder.clone(),
                };
                // In the compact column the form is at the end of the list: brought into sight.
                if compact && f == Field::AddUrl {
                    self.feeds_scroll.scroll_to_bottom();
                }
                window.defer(cx, move |window, cx| {
                    h.update(cx, |s, cx| s.focus(window, cx));
                });
                self.focus_dialog = false;
            }
        }
        if std::mem::take(&mut self.focus_dialog) && open {
            let h = self.focus.handle.clone();
            window.defer(cx, move |window, cx| window.focus(&h, cx));
        }
        if self.show_test {
            self.show_test = false;
            self.ed_scroll.scroll_to_bottom();
        }

        let p = tinted(&theme::colors(cx), Kind::Intake);
        let side = self.render_side(compact, window, &p, cx);
        let main = self.render_main(window, &p, cx);
        let body = div()
            .h(px(body_h))
            .flex()
            .gap(px(20.))
            .child(side)
            .child(main);
        let footer = self.render_footer(&p, window, cx);

        dialog(
            Frame {
                id: "rss",
                width: 1060.,
                title: L("RSS feeds", "RSS-ленты").into(),
                sub: Some(
                    L(
                        "New releases from feeds, and rules that download them by themselves.",
                        "Новинки из лент и правила, которые скачивают их сами.",
                    )
                    .into(),
                ),
                body: body.into_any_element(),
                footer: Some(footer),
                at,
                body_scrolls: false,
            },
            &self.focus.handle,
            &p,
            window,
            cx,
            Rc::new(|this: &mut Self, window, cx| this.close(window, cx)),
        )
    }
}

impl RssView {
    /// `.rss-side`: "All feeds" (it stays on top), the folders and feeds as a tree, then the
    /// form that adds a feed (`compact`: at the end of the list, scrolling with it).
    fn render_side(
        &self,
        compact: bool,
        window: &mut Window,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let feeds = self.feeds.clone().unwrap_or_default();
        // A folder being removed is drawn as gone while «Вернуть» is offered.
        let (folders, feeds) = match &self.folder_going {
            Some((path, _)) => without_folder(&self.folders, &feeds, path),
            None => (self.folders.clone(), feeds),
        };
        let now = unix_now();
        let busy = self.refreshing.is_some();

        let head = div()
            .flex_shrink_0()
            .h(px(38.))
            .flex()
            .items_center()
            .gap(px(2.))
            .child(
                div()
                    .text_size(theme::fs(14.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.text)
                    .child(L("Feeds", "Ленты")),
            )
            .child(div().flex_1())
            .child(
                ibtn(
                    "rss-new-folder",
                    glyph::NEW_FOLDER,
                    30.,
                    match &self.folder {
                        Some(f) => l2(
                            format!("New folder in \u{201c}{}\u{201d}", folder_name(f)),
                            format!("Новая папка в «{}»", folder_name(f)),
                        ),
                        None => L("New folder", "Новая папка").to_owned(),
                    },
                    false,
                    p,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.adding_folder = true;
                    this.renaming = None;
                    this.focus_next = Some(Field::NewFolder);
                    // The box opens at the top of the list: in sight even when it was scrolled.
                    this.feeds_scroll
                        .set_offset(gpui_kit::point(px(0.), px(0.)));
                    cx.notify();
                })),
            )
            .child(if self.refreshing == Some(None) {
                div()
                    .mx(px(8.))
                    .child(spinner("rss-spin-all", 16., p))
                    .into_any_element()
            } else {
                let off = feeds.is_empty() || busy;
                ibtn(
                    "rss-refresh-all",
                    glyph::REFRESH,
                    30.,
                    L("Refresh all feeds", "Обновить все ленты"),
                    off,
                    p,
                )
                .when(!off, |b| {
                    b.on_click(cx.listener(|this, _, _, cx| this.refresh(None, cx)))
                })
                .into_any_element()
            });

        let unread_text = |n: u32| count(u64::from(n), ["new", "new"], ["новая", "новые", "новых"]);

        // "All feeds" stays above the list, however far it scrolls (qBittorrent 5.3).
        let total_unread: u32 = feeds.iter().map(|f| f.unread).sum();
        let all = (!feeds.is_empty()).then(|| {
            let on = self.feed.is_none() && self.folder.is_none();
            let mut line = count(
                self.items.len() as u64,
                ["item", "items"],
                ["запись", "записи", "записей"],
            );
            if total_unread > 0 {
                line = format!("{line} \u{b7} {}", unread_text(total_unread));
            }
            feed_shell("rss-f-all", on, p)
                .flex_shrink_0()
                .mb(px(2.))
                .child(
                    feed_button("rss-fb-all", p)
                        .child(feed_name(L("All feeds", "Все ленты"), false, p))
                        .child(feed_small(line, p).line_clamp(2))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.feed = None;
                            this.folder = None;
                            cx.notify();
                        })),
                )
        });

        let mut list = div()
            .id("rss-feeds")
            .track_scroll(&self.feeds_scroll)
            .key_scroll(&self.feeds_scroll)
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(2.))
            .mx(px(-6.))
            .px(px(6.));

        if self.adding_folder
            && let Some(i) = &self.inputs
        {
            let focused = i.new_folder.focus_handle(cx).contains_focused(window, cx);
            list = list.child(
                div()
                    .flex_shrink_0()
                    .px(px(2.))
                    .py(px(4.))
                    // Esc gives up the new folder, not the whole window (whichever of the box's
                    // Esc and the window's comes first).
                    .on_action(cx.listener(|this, _: &Escape, _, cx| this.cancel_new_folder(cx)))
                    .on_action(cx.listener(|this, _: &CloseTop, _, cx| this.cancel_new_folder(cx)))
                    .child(text_box(&i.new_folder, focused, false, false, p)),
            );
        }

        for entry in tree(&folders, &feeds) {
            match entry {
                Entry::Folder { path, depth } => {
                    let on = self.folder.as_deref() == Some(path.as_str()) && self.feed.is_none();
                    if self.renaming == Some(Renaming::Folder(path.clone()))
                        && let Some(b) = self.rename_box(depth, window, p, cx)
                    {
                        list = list.child(b);
                        continue;
                    }
                    let unread: u32 = feeds
                        .iter()
                        .filter(|f| in_folder(&f.folder, &path))
                        .map(|f| f.unread)
                        .sum();
                    let n_feeds = feeds.iter().filter(|f| in_folder(&f.folder, &path)).count();
                    let mut line = count(
                        n_feeds as u64,
                        ["feed", "feeds"],
                        ["лента", "ленты", "лент"],
                    );
                    if unread > 0 {
                        line = format!("{line} \u{b7} {}", unread_text(unread));
                    }
                    let key = SharedString::from(format!("rss-fo-{path}"));
                    let p_click = path.clone();
                    let mut shell = feed_shell(key.clone(), on, p).child(
                        feed_button(SharedString::from(format!("{key}-b")), p)
                            .pl(px(8. + depth as f32 * 14.))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.))
                                    .min_w_0()
                                    .child(
                                        div()
                                            .flex_shrink_0()
                                            .text_color(p.text_3)
                                            .child(glyph_el(glyph::FOLDER, 12.)),
                                    )
                                    .child(feed_name(folder_name(&path), false, p)),
                            )
                            .child(feed_small(line, p).pl(px(18.)))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.feed = None;
                                this.folder = if this.folder.as_deref() == Some(p_click.as_str()) {
                                    None
                                } else {
                                    Some(p_click.clone())
                                };
                                cx.notify();
                            })),
                    );
                    if on {
                        let (a, b, c, d, e) = (
                            path.clone(),
                            path.clone(),
                            path.clone(),
                            path.clone(),
                            path.clone(),
                        );
                        // The first can't go up nor the last down: those look off.
                        let (can_up, can_down) = self.folder_moves(&path);
                        let tools = div()
                            .flex()
                            .items_center()
                            .gap(px(2.))
                            .pl(px(4. + depth as f32 * 14.))
                            .pb(px(4.))
                            .child(
                                ibtn(
                                    "rss-fo-ren",
                                    glyph::RENAME,
                                    28.,
                                    L("Rename", "Переименовать"),
                                    false,
                                    p,
                                )
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.start_rename(Renaming::Folder(a.clone()), cx)
                                    },
                                )),
                            )
                            .child(
                                ibtn(
                                    "rss-fo-up",
                                    glyph::QUEUE_UP,
                                    28.,
                                    L("Move up", "Выше"),
                                    !can_up,
                                    p,
                                )
                                .when(can_up, |x| {
                                    x.on_click(cx.listener(move |this, _, _, cx| {
                                        this.move_folder(b.clone(), true, cx)
                                    }))
                                }),
                            )
                            .child(
                                ibtn(
                                    "rss-fo-down",
                                    glyph::QUEUE_DOWN,
                                    28.,
                                    L("Move down", "Ниже"),
                                    !can_down,
                                    p,
                                )
                                .when(can_down, |x| {
                                    x.on_click(cx.listener(move |this, _, _, cx| {
                                        this.move_folder(c.clone(), false, cx)
                                    }))
                                }),
                            )
                            .child(
                                ibtn(
                                    "rss-fo-read",
                                    glyph::READ_ALL,
                                    28.,
                                    L("Mark all as read", "Отметить всё прочитанным"),
                                    unread == 0,
                                    p,
                                )
                                .when(unread > 0, |x| {
                                    x.on_click(cx.listener(move |this, _, _, cx| {
                                        this.feed_op(
                                            FeedOp::MarkRead {
                                                item: None,
                                                feed: None,
                                                folder: Some(d.clone()),
                                            },
                                            cx,
                                        )
                                    }))
                                }),
                            )
                            .child(
                                ibtn(
                                    "rss-fo-del",
                                    glyph::DELETE,
                                    28.,
                                    L(
                                        "Remove the folder; its feeds move one level up",
                                        "Убрать папку; её ленты поднимутся на уровень выше",
                                    ),
                                    false,
                                    p,
                                )
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.folder = None;
                                        this.remove_folder(e.clone(), cx)
                                    },
                                )),
                            );
                        shell = shell.child(tools);
                    }
                    list = list.child(shell);
                }
                Entry::Feed { index: i, depth } => {
                    let f = &feeds[i];
                    if self.renaming == Some(Renaming::Feed(f.id.clone()))
                        && let Some(b) = self.rename_box(depth, window, p, cx)
                    {
                        list = list.child(b);
                        continue;
                    }
                    list = list.child(self.feed_row(f, i, depth, now, window, p, cx));
                }
            }
        }

        // `.rss-add`
        let add = match &self.inputs {
            Some(i) => {
                let url_focus = i.add_url.focus_handle(cx).contains_focused(window, cx);
                let name_focus = i.add_name.focus_handle(cx).contains_focused(window, cx);
                div()
                    .flex_shrink_0()
                    .mt(px(8.))
                    .pt(px(10.))
                    .border_t_1()
                    .border_color(p.line)
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .text_size(theme::fs(13.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text)
                            .child(match &self.folder {
                                Some(f) => l2(
                                    format!("Add a feed to \u{201c}{}\u{201d}", folder_name(f)),
                                    format!("Добавить ленту в «{}»", folder_name(f)),
                                ),
                                None => L("Add a feed", "Добавить ленту").to_owned(),
                            }),
                    )
                    .child(small_field(
                        L("Address", "Адрес"),
                        text_box(&i.add_url, url_focus, self.add_err.is_some(), true, p),
                        p,
                    ))
                    .when_some(self.add_err.clone(), |d, e| {
                        d.child(field_err(e, p).mt(px(4.)))
                    })
                    .child(small_field(
                        L("Name, if you want your own", "Название, если нужно своё"),
                        text_box(&i.add_name, name_focus, false, false, p),
                        p,
                    ))
                    .child(
                        div().flex().mt(px(10.)).child(
                            tint_btn(
                                "rss-add",
                                Size::Sm,
                                Some(glyph::ADD),
                                if self.adding {
                                    L("Adding\u{2026}", "Добавляем\u{2026}")
                                } else {
                                    L("Add feed", "Добавить ленту")
                                },
                                self.adding,
                                p,
                            )
                            .when(!self.adding, |b| {
                                b.on_click(cx.listener(|this, _, _, cx| this.submit_feed(cx)))
                            }),
                        ),
                    )
            }
            None => div(),
        };
        let (list, add) = if compact {
            (list.child(add.pb(px(4.))), None)
        } else {
            (list, Some(add))
        };

        div()
            .w(px(290.))
            .flex_shrink_0()
            .min_h_0()
            .flex()
            .flex_col()
            .pr(px(16.))
            .border_r_1()
            .border_color(p.line)
            .child(head)
            .children(all)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .child(list)
                    .children(scroll_thumb(&self.feeds_scroll, p.line_2)),
            )
            .children(add)
    }

    /// The box a feed or folder is renamed in, in its place.
    fn rename_box(
        &self,
        depth: usize,
        window: &Window,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let i = self.inputs.as_ref()?;
        let focused = i.rename.focus_handle(cx).contains_focused(window, cx);
        Some(
            div()
                .flex_shrink_0()
                .pl(px(8. + depth as f32 * 14.))
                .pr(px(8.))
                .py(px(4.))
                // Esc keeps the old name and leaves the window open (whichever of the box's Esc
                // and the window's comes first).
                .on_action(cx.listener(|this, _: &Escape, _, cx| this.cancel_rename(cx)))
                .on_action(cx.listener(|this, _: &CloseTop, _, cx| this.cancel_rename(cx)))
                .child(text_box(&i.rename, focused, false, false, p)),
        )
    }

    /// One feed of the list; the chosen one shows its tools under it.
    #[allow(clippy::too_many_arguments)]
    fn feed_row(
        &self,
        f: &RssFeed,
        i: usize,
        depth: usize,
        now: u64,
        window: &mut Window,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let busy = self.refreshing.is_some();
        let on = self.feed.as_deref() == Some(f.id.as_str());
        let mut state = if f.enabled {
            count(
                u64::from(f.items),
                ["item", "items"],
                ["запись", "записи", "записей"],
            )
        } else {
            L("not checked", "не проверяется").to_owned()
        };
        // Its new items count while it is off too, as in its folder's and All feeds' numbers.
        if f.unread > 0 {
            state = format!(
                "{state} \u{b7} {}",
                count(
                    u64::from(f.unread),
                    ["new", "new"],
                    ["новая", "новые", "новых"]
                )
            );
        }
        let when = match f.last_unix {
            Some(t) => l2(
                format!("refreshed {}", ago(t, now)),
                format!("обновлена {}", ago(t, now)),
            ),
            None => L("not refreshed yet", "ещё не обновлялась").to_owned(),
        };
        let id = f.id.clone();
        let mut button = feed_button(("rss-fb", i), p)
            .pl(px(8. + depth as f32 * 14.))
            // The name may be cut beside the buttons: whole on hover, over the address.
            .tooltip(tip(format!("{}\n{}", f.name, f.url)))
            .child(feed_name(&f.name, !f.enabled, p))
            // A line each: side by side they rarely fit the column, and the wrap left the
            // dot between them hanging at the end of the first line.
            .child(feed_small(state, p).line_clamp(2))
            .child(feed_small(when, p).line_clamp(2))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.folder = None;
                this.feed = if this.feed.as_deref() == Some(id.as_str()) {
                    None
                } else {
                    Some(id.clone())
                };
                cx.notify();
            }));
        if let Some(e) = &f.error {
            let wait = if f.fails > 1 {
                L(
                    " It is tried less often while it fails.",
                    " Пока она не открывается, её проверяют реже.",
                )
            } else {
                ""
            };
            button = button.child(
                feed_small(
                    format!(
                        "{}. {}{wait}",
                        e.trim_end_matches('.'),
                        L(
                            "Check the address, or refresh later.",
                            "Проверьте адрес или обновите позже."
                        )
                    ),
                    p,
                )
                .text_color(p.red),
            );
        }

        let (id_t, id_r, id_d) = (f.id.clone(), f.id.clone(), f.id.clone());
        let enabled = f.enabled;
        let name = f.name.clone();
        let actions = div()
            .flex_shrink_0()
            .flex()
            .items_center()
            .pt(px(4.))
            .pr(px(2.))
            .child(
                check(
                    SharedString::from(format!("rss-on-{i}")),
                    enabled,
                    false,
                    "",
                    p,
                )
                .gap_0()
                .px(px(6.))
                .tooltip(tip(if enabled {
                    L("Checked for new items", "Проверяется")
                } else {
                    L("Not checked", "Не проверяется")
                }))
                .on_click(
                    cx.listener(move |this, _, _, cx| this.set_enabled(id_t.clone(), !enabled, cx)),
                ),
            )
            .child(if self.refreshing == Some(Some(f.id.clone())) {
                div()
                    .mx(px(7.))
                    .child(spinner("rss-spin-f", 16., p))
                    .into_any_element()
            } else {
                ibtn(
                    ("rss-refresh", i),
                    glyph::REFRESH,
                    28.,
                    l2(
                        format!("Refresh \u{201c}{name}\u{201d}"),
                        format!("Обновить «{name}»"),
                    ),
                    busy,
                    p,
                )
                .when(!busy, |b| {
                    b.on_click(
                        cx.listener(move |this, _, _, cx| this.refresh(Some(id_r.clone()), cx)),
                    )
                })
                .into_any_element()
            })
            // The trash shows on the row under the pointer and on the chosen one, not beside
            // «обновить» on every row; its place is kept, so nothing moves.
            .child(
                if on || self.hovered_feed.as_deref() == Some(f.id.as_str()) {
                    ibtn(
                        ("rss-del", i),
                        glyph::DELETE,
                        28.,
                        l2(
                            format!("Remove \u{201c}{name}\u{201d}"),
                            format!("Удалить «{name}»"),
                        ),
                        false,
                        p,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.confirm = Some(id_d.clone());
                        cx.notify();
                    }))
                    .into_any_element()
                } else {
                    div().flex_shrink_0().size(px(28.)).into_any_element()
                },
            );

        let hover_id = f.id.clone();
        let mut shell = feed_shell(("rss-f", i), on, p)
            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                let now = hovered.then(|| hover_id.clone());
                if *hovered || this.hovered_feed.as_ref() == Some(&hover_id) {
                    this.hovered_feed = now;
                    cx.notify();
                }
            }))
            .child(div().flex().items_start().child(button).child(actions));

        // the chosen feed's tools: rename, order, folder, address, read marks
        if on {
            let (a, b, c, d, e) = (
                f.id.clone(),
                f.id.clone(),
                f.id.clone(),
                f.url.clone(),
                f.id.clone(),
            );
            let mut choices = vec![L("Top level", "Верхний уровень").to_owned()];
            choices.extend(self.folders.iter().map(|x| x.replace('\\', " \u{203a} ")));
            let chosen = self
                .folders
                .iter()
                .position(|x| *x == f.folder)
                .map_or(0, |n| n + 1);
            let picks: Vec<String> = std::iter::once(String::new())
                .chain(self.folders.iter().cloned())
                .collect();
            let fid = f.id.clone();
            let (can_up, can_down) = self.feed_moves(&f.id);
            let move_to = select(
                "rss-move-to",
                &choices,
                chosen,
                28.,
                p,
                window,
                cx,
                |this: &mut Self| &mut this.menus,
                Rc::new(move |this: &mut Self, n, _, cx| {
                    let folder = picks[n].clone();
                    this.feed_op(
                        FeedOp::MoveFeed {
                            id: fid.clone(),
                            folder,
                            before: None,
                        },
                        cx,
                    );
                }),
                self.menus.open == Some("rss-move-to"),
            );
            let unread = f.unread;
            let tools = div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(2.))
                .pl(px(4. + depth as f32 * 14.))
                .pr(px(6.))
                .pb(px(6.))
                .child(
                    ibtn(
                        "rss-f-ren",
                        glyph::RENAME,
                        28.,
                        L("Rename", "Переименовать"),
                        false,
                        p,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.start_rename(Renaming::Feed(a.clone()), cx)
                    })),
                )
                .child(
                    ibtn("rss-f-up", glyph::QUEUE_UP, 28., L("Move up", "Выше"), !can_up, p).when(
                        can_up,
                        |x| {
                            x.on_click(cx.listener(move |this, _, _, cx| {
                                this.move_feed(b.clone(), true, cx)
                            }))
                        },
                    ),
                )
                .child(
                    ibtn(
                        "rss-f-down",
                        glyph::QUEUE_DOWN,
                        28.,
                        L("Move down", "Ниже"),
                        !can_down,
                        p,
                    )
                    .when(can_down, |x| {
                        x.on_click(
                            cx.listener(move |this, _, _, cx| this.move_feed(c.clone(), false, cx)),
                        )
                    }),
                )
                .child(
                    ibtn(
                        "rss-f-copy",
                        glyph::COPY,
                        28.,
                        L("Copy feed URL", "Скопировать адрес ленты"),
                        false,
                        p,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.copy_text(
                            d.clone(),
                            L("Feed address copied", "Адрес ленты скопирован").to_owned(),
                            cx,
                        )
                    })),
                )
                .child(
                    ibtn(
                        "rss-f-read",
                        glyph::READ_ALL,
                        28.,
                        L("Mark all as read", "Отметить всё прочитанным"),
                        unread == 0,
                        p,
                    )
                    .when(unread > 0, |x| {
                        x.on_click(cx.listener(move |this, _, _, cx| {
                            this.feed_op(
                                FeedOp::MarkRead {
                                    item: None,
                                    feed: Some(e.clone()),
                                    folder: None,
                                },
                                cx,
                            )
                        }))
                    }),
                )
                .when(!self.folders.is_empty(), |d| {
                    d.child(
                        div()
                            .ml(px(4.))
                            .id("rss-f-move")
                            .tooltip(tip(L("Folder", "Папка")))
                            .child(move_to),
                    )
                });
            shell = shell.child(tools);
        }

        if self.confirm.as_deref() == Some(f.id.as_str()) {
            let (id_x, name_x) = (f.id.clone(), f.name.clone());
            shell = shell.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .mt(px(0.))
                    .mr(px(8.))
                    .mb(px(8.))
                    .ml(px(10.))
                    .p(px(10.))
                    .rounded(theme::r(8.))
                    .bg(p.red.opacity(0.10))
                    .text_size(theme::fs(12.))
                    .line_height(theme::fs(17.))
                    .text_color(p.text)
                    .child(L(
                        "Remove this feed and its items? Downloads stay.",
                        "Удалить ленту и её записи? Загрузки останутся.",
                    ))
                    .child(
                        div()
                            .flex()
                            .gap(px(8.))
                            .child(
                                btn(
                                    SharedString::from(format!("rss-rm-yes-{i}")),
                                    Btn::Danger,
                                    Size::Sm,
                                    None,
                                    L("Remove", "Удалить"),
                                    false,
                                    p,
                                )
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.remove(id_x.clone(), name_x.clone(), cx)
                                    },
                                )),
                            )
                            .child(
                                btn(
                                    SharedString::from(format!("rss-rm-no-{i}")),
                                    Btn::Ghost,
                                    Size::Sm,
                                    None,
                                    L("Cancel", "Отмена"),
                                    false,
                                    p,
                                )
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.confirm = None;
                                        cx.notify();
                                    },
                                )),
                            ),
                    ),
            );
        }
        shell
    }

    /// `.rss-main`: the tabs, then the items or the rules.
    fn render_main(&self, window: &mut Window, p: &Palette, cx: &mut Context<Self>) -> Div {
        let shown = self.shown_items();
        let names: HashMap<String, String> = self
            .feeds
            .iter()
            .flatten()
            .map(|f| (f.id.clone(), f.name.clone()))
            .collect();
        let tabs = div()
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap(px(4.))
            .border_b_1()
            .border_color(p.line)
            .child(
                fx_tab(
                    "rss-tab-items",
                    L("Items", "Записи"),
                    shown.len(),
                    self.tab == Tab::Items,
                    p,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.tab = Tab::Items;
                    cx.notify();
                })),
            )
            .child(
                fx_tab(
                    "rss-tab-rules",
                    L("Rules", "Правила"),
                    self.rules.as_ref().map_or(0, Vec::len),
                    self.tab == Tab::Rules,
                    p,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.tab = Tab::Rules;
                    cx.notify();
                })),
            )
            .child(div().flex_1())
            .when_some(
                self.feed
                    .as_ref()
                    .and_then(|f| names.get(f).cloned())
                    .or_else(|| self.folder.as_deref().map(|f| folder_name(f).to_owned()))
                    .filter(|_| self.tab == Tab::Items),
                |d, name| {
                    d.child(
                        div()
                            .max_w(px(320.))
                            .truncate()
                            .pr(px(4.))
                            .text_size(theme::fs(12.))
                            .text_color(p.text_3)
                            .child(name),
                    )
                },
            )
            .when(
                self.tab == Tab::Items && shown.iter().any(|x| !x.read),
                |d| {
                    d.child(
                        div().pb(px(4.)).child(
                            btn(
                                "rss-read-all",
                                Btn::Ghost,
                                Size::Sm,
                                Some(glyph::READ_ALL),
                                L("Mark all as read", "Отметить всё прочитанным"),
                                false,
                                p,
                            )
                            .on_click(cx.listener(|this, _, _, cx| this.mark_shown_read(cx))),
                        ),
                    )
                },
            );
        // The card's width less its padding, the feed column and the gap between them.
        let main_w = (window.viewport_size().width.as_f32() - 2. * DIALOG_EDGE).min(1060.)
            - 2. * 24.
            - 290.
            - 20.;
        let panel = match self.tab {
            Tab::Items => self.render_items(&shown, &names, main_w, window, p, cx),
            Tab::Rules => self.render_rules(window, p, cx),
        };
        div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .child(tabs)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .pt(px(10.))
                    .child(panel),
            )
    }

    /// The items of the chosen feed, of the feeds of the chosen folder, or all.
    fn shown_items(&self) -> Vec<&RssItem> {
        let in_chosen_folder: Option<Vec<&str>> = self.folder.as_ref().map(|folder| {
            self.feeds
                .iter()
                .flatten()
                .filter(|f| in_folder(&f.folder, folder))
                .map(|f| f.id.as_str())
                .collect()
        });
        chosen(&self.items, self.feed.as_deref(), in_chosen_folder).collect()
    }

    fn render_items(
        &self,
        shown: &[&RssItem],
        names: &HashMap<String, String>,
        main_w: f32,
        window: &Window,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.feeds.is_none() && self.failed {
            return empty_state(
                glyph::WARNING,
                L("Couldn't read the feeds", "Не удалось прочитать ленты"),
                L(
                    "BoltTorrent's engine didn't answer. Try again in a moment.",
                    "Движок BoltTorrent не ответил. Повторите через минуту.",
                ),
                Some(
                    btn(
                        "rss-retry",
                        Btn::Primary,
                        Size::Md,
                        Some(glyph::REFRESH),
                        L("Try again", "Повторить"),
                        false,
                        p,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.failed = false;
                        this.load(cx);
                        if !this.dirty() {
                            this.load_rules(cx);
                        }
                        cx.notify();
                    }))
                    .into_any_element(),
                ),
                p,
            )
            .into_any_element();
        }
        let Some(feeds) = &self.feeds else {
            return wait(
                "rss-wait",
                L("Reading the feeds\u{2026}", "Читаем ленты\u{2026}"),
                p,
            )
            .into_any_element();
        };
        if feeds.is_empty() {
            return empty_state(
                glyph::RSS,
                L("No feeds yet", "Лент пока нет"),
                L(
                    "Paste a feed address on the left, for example a tracker's RSS of new releases. Its items show up here, and rules can download them by themselves.",
                    "Вставьте адрес ленты слева — например, RSS новых раздач трекера. Её записи появятся здесь, а правила смогут сами их скачивать.",
                ),
                Some(
                    btn(
                        "rss-empty-add",
                        Btn::Primary,
                        Size::Md,
                        Some(glyph::ADD),
                        L("Add a feed", "Добавить ленту"),
                        false,
                        p,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.focus_next = Some(Field::AddUrl);
                        cx.notify();
                    }))
                    .into_any_element(),
                ),
                p,
            )
            .into_any_element();
        }
        if shown.is_empty() {
            let mins = self.mins(cx);
            let busy = self.refreshing.is_some();
            return empty_state(
                glyph::RSS,
                L("Nothing here yet", "Здесь пока пусто"),
                l2(
                    format!(
                        "Refresh now, or wait: feeds are checked every {}.",
                        duration(u64::from(mins) * 60)
                    ),
                    format!(
                        "Обновите сейчас или подождите: ленты проверяются раз в {}.",
                        duration(u64::from(mins) * 60)
                    ),
                ),
                Some(
                    btn(
                        "rss-empty-refresh",
                        Btn::Primary,
                        Size::Md,
                        Some(glyph::REFRESH),
                        if self.feed.is_some() {
                            L("Refresh feed", "Обновить ленту")
                        } else {
                            L("Refresh all feeds", "Обновить все ленты")
                        },
                        busy,
                        p,
                    )
                    .when(!busy, |b| {
                        b.on_click(cx.listener(|this, _, _, cx| {
                            let f = this.feed.clone();
                            this.refresh(f, cx)
                        }))
                    })
                    .into_any_element(),
                ),
                p,
            )
            .into_any_element();
        }

        let now = unix_now();
        // The last column holds «Download», or for an item already taken «✓ Downloaded» and a
        // square button to take it again: about as wide either way, so the titles keep the rest.
        // and a square button for the article's page in front of it
        let any_done = shown.iter().any(|x| x.downloaded);
        let any_page = shown.iter().any(|x| x.page_link);
        // The article's page, the page its link gives, and the quiet Download.
        let any_both = shown
            .iter()
            .any(|x| x.page_link && x.info_url.as_ref().is_some_and(|u| *u != x.link));
        // The fixed columns grow with the text size, so «✓ Downloaded» and a date never run
        // into each other.
        let s = text_scale();
        let act_w = match (any_both, any_done || any_page) {
            (true, _) => 208.,
            (false, true) => 170.,
            (false, false) => 150.,
        } * s;
        // «вчера в 23:13» needs less than "yesterday at 23:13".
        let date_w = match lang() {
            Lang::En => 150.,
            Lang::Ru => 128.,
        } * s;
        let size_w = 84. * s;
        // Too little left for the titles (960 px, larger text): the date goes under the title
        // instead of having a column of its own.
        let narrow = main_w - size_w - date_w - act_w < 200.;
        let head = thead(p)
            .child(th(L("Title", "Название"), None, false))
            .child(th(L("Size", "Размер"), Some(size_w), true))
            .when(!narrow, |h| {
                h.child(th(L("Published", "Опубликовано"), Some(date_w), false))
            })
            .child(div().w(px(act_w)).flex_shrink_0());
        // Only the articles in sight are drawn.
        let key = |i: usize| line_key(&shown[i].id);
        let part = self
            .item_lines
            .part(&self.items_scroll, shown.len(), 48., key, None, window);
        let mut drawn: Vec<(u64, AnyElement)> = Vec::with_capacity(part.range.len());
        for i in part.range.clone() {
            let it = shown[i];
            let (link, item_id) = (it.link.clone(), it.id.clone());
            // links written in the article besides the one it is downloaded by (5.3)
            let extra: Vec<String> = it
                .content_links
                .iter()
                .filter(|l| **l != it.link)
                .take(3)
                .cloned()
                .collect();
            let mut links_line = div()
                .mt(px(2.))
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(6.))
                .text_size(theme::fs(12.))
                .line_height(theme::fs(16.))
                .text_color(p.text_3);
            if !extra.is_empty() {
                links_line = links_line.child(L("In the article:", "В статье:"));
                for (n, l) in extra.into_iter().enumerate() {
                    let label = if l.to_ascii_lowercase().starts_with("magnet:") {
                        "magnet".to_owned()
                    } else {
                        crate::views::dialogs::leaf(l.split(['?', '#']).next().unwrap_or(&l))
                            .to_owned()
                    };
                    let (l2_, id2) = (l.clone(), item_id.clone());
                    let hover = p.k;
                    links_line = links_line.child(
                        div()
                            .id(SharedString::from(format!("rss-cl-{i}-{n}")))
                            .max_w(px(220.))
                            .truncate()
                            .text_color(p.k)
                            .cursor_pointer()
                            .hover(move |s| s.text_color(hover.opacity(0.8)))
                            .tooltip(tip(l.clone()))
                            .child(label)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.mark_item_read(&id2, cx);
                                this.download(l2_.clone(), cx)
                            })),
                    );
                }
            }
            let has_links = !it.content_links.iter().all(|l| *l == it.link);
            let title = cell(None, false)
                .child(
                    div()
                        .min_w_0()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .when(!it.read, |d| {
                            d.child(
                                div()
                                    .flex_shrink_0()
                                    .size(px(6.))
                                    .rounded_full()
                                    .bg(p.k)
                                    .id(SharedString::from(format!("rss-new-{i}")))
                                    .tooltip(tip(L("New", "Новая"))),
                            )
                        })
                        .child(
                            // Cut to the column; the whole title on hover.
                            fx_title(it.title.clone(), it.downloaded || it.read, p)
                                .min_w_0()
                                .truncate()
                                .id(SharedString::from(format!("rss-tt-{i}")))
                                .tooltip(tip(it.title.clone())),
                        ),
                )
                .when_some(
                    {
                        // The feed's name when all feeds are shown; and the date, in a narrow
                        // table.
                        let mut parts = Vec::new();
                        if self.feed.is_none() {
                            parts.push(names.get(&it.feed_id).cloned().unwrap_or_default());
                        }
                        if narrow && let Some(t) = it.pub_unix {
                            parts.push(ago(t, now));
                        }
                        (!parts.is_empty()).then(|| parts.join(" \u{b7} "))
                    },
                    |c, line| {
                        c.child(
                            div()
                                .mt(px(1.))
                                .truncate()
                                .text_size(theme::fs(12.))
                                .line_height(theme::fs(16.))
                                .text_color(p.text_3)
                                .child(line),
                        )
                    },
                )
                .when(has_links && !it.content_links.is_empty(), |c| {
                    c.child(links_line)
                });
            let date = match it.pub_unix {
                Some(t) => div()
                    .id(("rss-date", i))
                    .whitespace_nowrap()
                    .child(ago(t, now))
                    .tooltip(tip(full_date(t)))
                    .into_any_element(),
                None => div().child("\u{2014}").into_any_element(),
            };
            let dl_label = l2(
                format!("Download {}", it.title),
                format!("Скачать {}", it.title),
            );
            // Taken already: the status says so, and taking it again is a quiet square button
            // (a button all the same, not words that look like text). An item whose link may
            // be only a web page opens it in the browser first (qBittorrent 5.3); the quiet
            // button tries to download it all the same, as a rule does: some feeds' links
            // give the .torrent without saying so in their address.
            let id_dl = item_id.clone();
            let maybe_page = it.page_link && !it.downloaded;
            let open = maybe_page.then(|| {
                let (url, id_p) = (it.link.clone(), item_id.clone());
                tint_btn(
                    SharedString::from(format!("rss-pg-{i}")),
                    Size::Sm,
                    Some(glyph::OPEN),
                    L("Open page", "Открыть"),
                    false,
                    p,
                )
                .tooltip(tip(L(
                    "The feed seems to give a web page here, not a torrent: it opens in your browser",
                    "Похоже, лента даёт здесь веб-страницу, а не торрент: она откроется в браузере",
                )))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.open_page(id_p.clone(), url.clone(), cx)
                }))
            });
            let dl =
                if maybe_page || it.downloaded {
                    ibtn(
                        SharedString::from(format!("rss-dl-{i}")),
                        glyph::DOWNLOAD,
                        28.,
                        if it.downloaded {
                            l2(
                                format!("Download {} again", it.title),
                                format!("Скачать {} ещё раз", it.title),
                            )
                        } else {
                            dl_label
                        },
                        false,
                        p,
                    )
                } else {
                    tint_btn(
                        SharedString::from(format!("rss-dl-{i}")),
                        Size::Sm,
                        Some(glyph::DOWNLOAD),
                        L("Download", "Скачать"),
                        false,
                        p,
                    )
                    .tooltip(tip(dl_label))
                };
            let dl = dl
                .debug_selector(move || format!("rss-dl-{i}"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.mark_item_read(&id_dl, cx);
                    this.download(link.clone(), cx)
                }));
            // the article's own page, when there is one
            let page = it
                .info_url
                .clone()
                .filter(|u| is_web(u) && (!it.page_link || *u != it.link))
                .map(|url| {
                    let id_o = item_id.clone();
                    ibtn(
                        SharedString::from(format!("rss-open-{i}")),
                        glyph::OPEN,
                        28.,
                        L("Open the article", "Открыть статью"),
                        false,
                        p,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_page(id_o.clone(), url.clone(), cx)
                    }))
                });
            let row = trow(("rss-it", i), p)
                    .debug_selector(move || format!("rss-it-{i}"))
                    .child(title)
                    .child(
                        cell(Some(size_w), true)
                            .whitespace_nowrap()
                            .child(it.size.map(bytes).unwrap_or_else(|| "\u{2014}".to_owned())),
                    )
                    .when(!narrow, |r| r.child(cell(Some(date_w), false).child(date)))
                    .child(
                        cell(Some(act_w), true).child(
                            div()
                                .flex()
                                .items_center()
                                .justify_end()
                                .gap(px(10.))
                                .when(it.downloaded, |d| {
                                    d.child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(5.))
                                            .whitespace_nowrap()
                                            .text_size(theme::fs(12.))
                                            .text_color(p.green)
                                            .child(glyph_el(glyph::CHECK, 12.))
                                            .child(L("Downloaded", "Скачано")),
                                    )
                                })
                                .children(page)
                                .children(open)
                                .child(dl),
                        ),
                    );
            drawn.push((key(i), row.into_any_element()));
        }
        let rows = div()
            .id("rss-rows")
            .track_scroll(&self.items_scroll)
            .key_scroll(&self.items_scroll)
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .child(
                self.item_lines
                    .list(part, drawn, &self.items_scroll, cx.entity_id()),
            );
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(head)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .child(rows)
                    .children(scroll_thumb(&self.items_scroll, p.line_2)),
            )
            .into_any_element()
    }

    fn mins(&self, cx: &Context<Self>) -> u32 {
        self.model
            .read(cx)
            .app
            .as_ref()
            .map_or(30, |a| a.rss_refresh_mins)
    }

    /// `.dlg-f`: how often feeds are checked, the unsaved note, Save rules, Close.
    fn render_footer(
        &self,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let mins = self.mins(cx);
        let every = intervals(mins);
        let labels: Vec<String> = every.iter().map(|m| duration(u64::from(*m) * 60)).collect();
        let chosen = every.iter().position(|m| *m == mins).unwrap_or(0);
        let picks = every.clone();
        let sel = select(
            "rss-every",
            &labels,
            chosen,
            30.,
            p,
            window,
            cx,
            |this: &mut Self| &mut this.menus,
            Rc::new(move |this: &mut Self, n, _, cx| this.set_interval(picks[n], cx)),
            self.menus.open == Some("rss-every"),
        );
        let dirty = self.dirty();
        // In a narrow window with larger text the words give way (they wrap), never the
        // buttons, and nothing runs off the card.
        let mut out = vec![
            div()
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(8.))
                .text_size(theme::fs(13.))
                .text_color(p.text_2)
                .child(
                    div()
                        .min_w_0()
                        .child(L("Check feeds every", "Проверять ленты раз в")),
                )
                .child(sel)
                .into_any_element(),
            div().flex_1().into_any_element(),
        ];
        if dirty {
            out.push(
                div()
                    .min_w_0()
                    .text_size(theme::fs(12.))
                    .text_color(p.amber)
                    .child(L(
                        "Rule changes aren't saved yet",
                        "Изменения правил ещё не сохранены",
                    ))
                    .into_any_element(),
            );
        }
        if self.tab == Tab::Rules || dirty {
            out.push(
                btn(
                    "rss-save",
                    Btn::Primary,
                    Size::Md,
                    Some(glyph::SAVE),
                    L("Save rules", "Сохранить правила"),
                    !dirty,
                    p,
                )
                .when(dirty, |b| {
                    b.on_click(cx.listener(|this, _, _, cx| this.save_rules(cx)))
                })
                .into_any_element(),
            );
        }
        out.push(
            btn(
                "rss-close",
                Btn::Ghost,
                Size::Md,
                None,
                L("Close", "Закрыть"),
                false,
                p,
            )
            .on_click(cx.listener(|this, _, window, cx| this.close(window, cx)))
            .into_any_element(),
        );
        out
    }
}

// ---- small parts ----------------------------------------------------------------------------

/// `.rss-f` (and `.rr-item`): a rounded row, `--raise-3` with the tab colour on its left edge
/// when chosen.
fn feed_shell(id: impl Into<gpui_kit::ElementId>, on: bool, p: &Palette) -> Stateful<Div> {
    let hover = p.raise;
    div()
        .id(id)
        .flex_shrink_0()
        .flex()
        .flex_col()
        .rounded(theme::r(8.))
        .border_l_2()
        .border_color(if on {
            p.k
        } else {
            gpui_kit::transparent_black()
        })
        .map(|d| {
            if on {
                d.bg(p.raise_3)
            } else {
                let press = p.raise_3;
                d.hover(move |s| s.bg(hover)).active(move |s| s.bg(press))
            }
        })
}

/// `.rss-f-b`: the clickable name and lines of a feed.
fn feed_button(id: impl Into<gpui_kit::ElementId>, _p: &Palette) -> Stateful<Div> {
    div()
        .id(id)
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .pt(px(7.))
        .pb(px(7.))
        .pr(px(4.))
        .pl(px(8.))
        .rounded(theme::r(8.))
        .cursor_pointer()
        .key_stop()
}

fn feed_name(text: &str, off: bool, p: &Palette) -> Div {
    div()
        .truncate()
        .text_size(theme::fs(13.))
        .line_height(theme::fs(18.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(if off { p.text_3 } else { p.text })
        .child(text.to_owned())
}

fn feed_small(text: impl Into<SharedString>, p: &Palette) -> Div {
    div()
        .text_size(theme::fs(12.))
        .line_height(theme::fs(16.))
        .text_color(p.text_3)
        .child(text.into())
}

/// `.rss-add .field`: a 12 px label over a box, 4 px apart.
fn small_field(label: &str, control: impl IntoElement, p: &Palette) -> Div {
    div()
        .mt(px(8.))
        .flex()
        .flex_col()
        .gap(px(4.))
        .text_size(theme::fs(12.))
        .line_height(theme::fs(16.))
        .text_color(p.text_2)
        .child(label.to_owned())
        .child(control)
}

/// `.rr-ed .field`: a 12 px label over a control, 10 px below the one before.
fn ed_field(label: &str, control: impl IntoElement, p: &Palette) -> Div {
    div()
        .mt(px(10.))
        .flex()
        .flex_col()
        .gap(px(6.))
        .text_size(theme::fs(13.))
        .line_height(theme::fs(18.))
        .text_color(p.text_2)
        .child(div().text_size(theme::fs(12.)).child(label.to_owned()))
        .child(control)
}

/// `.cs.rr-h`: the quiet line under a box.
fn small_hint(text: &str, p: &Palette) -> Div {
    div()
        .mt(px(4.))
        .text_size(theme::fs(12.))
        .line_height(theme::fs(17.))
        .text_color(p.text_3)
        .child(text.to_owned())
}

/// A button of `.seg.seg-sm`.
fn seg_btn(id: &'static str, label: &str, on: bool, p: &Palette) -> Stateful<Div> {
    let hover = p.text;
    div()
        .id(id)
        .px(px(10.))
        .py(px(3.))
        .rounded(theme::r(6.))
        .text_size(theme::fs(12.))
        .line_height(theme::fs(18.))
        .font_weight(FontWeight::MEDIUM)
        .whitespace_nowrap()
        .cursor_pointer()
        .key_stop()
        .map(|d| {
            if on {
                let d = d.text_color(p.text);
                if p.dark {
                    d.bg(p.raise_3)
                } else {
                    d.bg(gpui_kit::white())
                }
            } else {
                d.text_color(p.text_2).hover(move |s| s.text_color(hover))
            }
        })
        .child(label.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(name: &str, must: &str, not: &str) -> RssRule {
        RssRule {
            // Rules made in one millisecond share a time-based id: name them instead.
            id: format!("r-{name}"),
            name: name.into(),
            must_contain: must.into(),
            must_not_contain: not.into(),
            ..new_rule(None)
        }
    }

    #[test]
    fn regex_patterns_are_checked_only_between_slashes() {
        let _g = crate::i18n::TEST_LOCK.lock();
        crate::i18n::set_lang(Lang::En);
        assert_eq!(pattern_error("fedora workstation"), None);
        assert_eq!(pattern_error("/fedora \\d+/"), None);
        assert_eq!(pattern_error("/"), None);
        let e = pattern_error("/fedora (/").unwrap();
        assert!(e.starts_with("This /regex/ has an error: "), "{e}");
        assert!(e.ends_with("Fix it or use plain words."), "{e}");
    }

    #[test]
    fn saving_needs_names_and_valid_patterns() {
        let _g = crate::i18n::TEST_LOCK.lock();
        crate::i18n::set_lang(Lang::En);
        let ok = rule("Fedora", "fedora", "beta");
        let nameless = rule("  ", "x", "");
        let broken = rule("Bad", "/(/", "/[/");
        let errs = validate(&[ok.clone(), nameless.clone(), broken.clone()]);
        assert!(!errs.contains_key(&ok.id));
        assert!(errs[&nameless.id].name.is_some());
        assert!(errs[&broken.id].must.is_some() && errs[&broken.id].not.is_some());
        // switched off, it keeps its expression and lets the others be saved
        let off = RssRule {
            enabled: false,
            ..broken
        };
        assert!(validate(&[ok, off.clone()]).is_empty());
        assert!(unreadable(&off));
    }

    #[test]
    fn a_rule_without_feeds_says_so() {
        let _g = crate::i18n::TEST_LOCK.lock();
        crate::i18n::set_lang(Lang::En);
        let feeds = [feed("a", "")];
        let mut r = rule("R", "", "");
        assert_eq!(rule_line(&r), "every item");
        r.feeds = vec![bolttorrent_services::NO_FEEDS.into()];
        r.enabled = false;
        assert_eq!(rule_line(&r), "off \u{b7} no feeds chosen \u{b7} every item");
        assert!(feeds_note(&r, &feeds).unwrap().contains("takes nothing"));
        r.feeds = vec!["gone".into()];
        assert!(feeds_note(&r, &feeds).unwrap().contains("available"));
        r.feeds.push("a".into());
        assert_eq!(feeds_note(&r, &feeds), None);
    }

    #[test]
    fn feed_addresses_and_sources() {
        assert!(is_feed_url("https://distrowatch.com/news/torrents.xml"));
        assert!(is_feed_url("HTTP://x/rss"));
        assert!(!is_feed_url("ftp://x"));
        assert!(!is_feed_url("https://"));
        assert!(!is_feed_url("https://a b"));
        assert_eq!(
            source_of(" magnet:?xt=urn:btih:abc "),
            Some(Source::Magnet("magnet:?xt=urn:btih:abc".into()))
        );
        assert_eq!(
            source_of("https://x/a.torrent"),
            Some(Source::Url("https://x/a.torrent".into()))
        );
        // Outside data: a letter of several bytes at the seventh place, other programs'
        // schemes, files.
        for bad in ["раздача", "magnetё", "", "file:///c:/x.exe", "ms-settings:x", "c:\\x"] {
            assert_eq!(source_of(bad), None, "{bad}");
        }
        assert!(is_web("HTTPS://x.org/a?b=c#d") && is_web("http://127.0.0.1:9117/dl/1"));
        for bad in [
            "file://server/share/x.lnk",
            "\\\\server\\share",
            "calculator:",
            "javascript:alert(1)",
            "https://",
            "https://x /y",
            "https://x\" --run",
            "httpsё",
        ] {
            assert!(!is_web(bad), "{bad}");
        }
    }

    /// Letters that show nothing or turn the text round would let an address read as another
    /// one: "https://good.org\u{202e}gro.live" shows as good.org…; such an address is no page.
    #[test]
    fn hidden_letters_and_endless_addresses_are_not_pages() {
        for c in [
            '\u{200b}', '\u{200d}', '\u{200e}', '\u{200f}', '\u{202a}', '\u{202e}', '\u{2066}',
            '\u{2069}', '\u{feff}', '\u{ad}', '\u{61c}', '\u{2060}',
        ] {
            let url = format!("https://good.org/{c}x");
            assert!(!is_web(&url), "{:x}", c as u32);
            assert_eq!(source_of(&url), None);
        }
        let long = format!("https://x.org/{}", "a".repeat(WEB_MAX));
        assert!(!is_web(&long));
        let fits = format!("https://x.org/{}", "a".repeat(WEB_MAX - "https://x.org/".len()));
        assert!(is_web(&fits));
        // Letters of other languages stay: they are part of many addresses.
        assert!(is_web("https://ru.wikipedia.org/wiki/Торрент"));
    }

    /// A feed removed, or added back, while its rule has unsaved edits: the rule follows the
    /// feed (by its address while it is away) and the edits stay the only difference.
    #[test]
    fn rules_follow_their_feeds() {
        let old = [feed("a", ""), feed("b", "")];
        let mut rules = vec![RssRule {
            id: "r".into(),
            feeds: vec!["a".into(), "b".into(), "https://x/new".into()],
            ..Default::default()
        }];
        let mut new = vec![feed("b", ""), feed("c", "")];
        new[1].url = "https://x/new".into();
        follow_feeds(&mut rules, &old, &new);
        assert_eq!(rules[0].feeds, ["https://x/a", "b", "c"]);
        // Added back it has another id.
        let mut again = feed("a2", "");
        again.url = "https://x/a".into();
        let list = [new[0].clone(), new[1].clone(), again];
        follow_feeds(&mut rules, &new, &list);
        assert_eq!(rules[0].feeds, ["a2", "b", "c"]);
    }

    /// The engine's order stays: an article without a date stands where it was first seen.
    #[test]
    fn articles_keep_the_engines_order() {
        let item = |id: &str, at: Option<u64>| RssItem {
            id: id.into(),
            pub_unix: at,
            ..blank_item()
        };
        let list = [item("new", Some(30)), item("undated", None), item("old", Some(10))];
        let ids: Vec<&str> = chosen(&list, None, None).map(|x| x.id.as_str()).collect();
        assert_eq!(ids, ["new", "undated", "old"]);
    }

    fn blank_item() -> RssItem {
        RssItem {
            id: String::new(),
            feed_id: "a".into(),
            title: String::new(),
            link: String::new(),
            size: None,
            pub_unix: None,
            downloaded: false,
            info_url: None,
            content_links: Vec::new(),
            page_link: false,
            read: false,
        }
    }

    fn feed(id: &str, folder: &str) -> RssFeed {
        RssFeed {
            id: id.into(),
            url: format!("https://x/{id}"),
            name: id.into(),
            enabled: true,
            last_unix: None,
            error: None,
            items: 0,
            folder: folder.into(),
            unread: 0,
            fails: 0,
        }
    }

    /// Audit 15: while «Вернуть» is offered the list is drawn as the engine will make it.
    #[test]
    fn a_folder_being_removed_gives_its_feeds_to_its_parent() {
        let folders = vec!["TV".to_owned(), "TV\\Shows".to_owned(), "TV\\Shows\\Old".to_owned()];
        let feeds = vec![feed("a", "TV\\Shows"), feed("b", "TV\\Shows\\Old"), feed("c", "TV")];
        let (f, d) = without_folder(&folders, &feeds, "TV\\Shows");
        assert_eq!(f, ["TV", "TV\\Old"]);
        let at: Vec<&str> = d.iter().map(|x| x.folder.as_str()).collect();
        assert_eq!(at, ["TV", "TV\\Old", "TV"]);
        let (f, d) = without_folder(&folders, &feeds, "TV");
        assert_eq!(f, ["Shows", "Shows\\Old"]);
        let at: Vec<&str> = d.iter().map(|x| x.folder.as_str()).collect();
        assert_eq!(at, ["Shows", "Shows\\Old", ""]);
    }

    #[test]
    fn the_feed_list_is_a_tree() {
        let folders = vec!["TV".to_owned(), "TV\\Shows".to_owned(), "Films".to_owned()];
        let feeds = vec![
            feed("a", ""),
            feed("b", "TV\\Shows"),
            feed("c", "Films"),
            feed("d", "TV"),
            feed("e", "Gone"),
        ];
        let t = tree(&folders, &feeds);
        let shown: Vec<String> = t
            .iter()
            .map(|e| match e {
                Entry::Folder { path, depth } => format!("{depth}:[{path}]"),
                Entry::Feed { index, depth } => format!("{depth}:{}", feeds[*index].id),
            })
            .collect();
        assert_eq!(
            shown,
            [
                "0:[TV]",
                "1:[TV\\Shows]",
                "2:b",
                "1:d",
                "0:[Films]",
                "1:c",
                "0:a",
                "0:e"
            ]
        );
        assert_eq!(folder_name("TV\\Shows"), "Shows");
        assert!(in_folder("TV\\Shows", "TV") && !in_folder("TVx", "TV"));
    }

    #[test]
    fn clone_import_and_episode_checks() {
        let _g = crate::i18n::TEST_LOCK.lock();
        crate::i18n::set_lang(Lang::En);
        let mut a = rule("Show", "show", "");
        a.previously_matched = vec!["1x1".into()];
        let copy = clone_rule(&a, std::slice::from_ref(&a));
        assert_eq!(copy.name, "Show (copy)");
        assert_ne!(copy.id, a.id);
        assert_eq!(copy.previously_matched, a.previously_matched);
        assert!(copy.take_state);
        let again = clone_rule(&a, &[a.clone(), copy.clone()]);
        assert_eq!(again.name, "Show (copy) 2");

        let mut list = vec![a.clone()];
        let mut imported = rule("Show", "other", "");
        imported.id = "new".into();
        let n = merge_imported(&mut list, vec![imported, rule("New", "x", "")]);
        assert_eq!(n, 2);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].id, a.id, "a rule of the same name keeps its id");
        assert_eq!(list[0].must_contain, "other");

        assert!(episode_error("1x2;8-15;").is_none());
        assert!(episode_error("").is_none());
        assert!(episode_error("1x2").is_some());
        assert!(expr_error("(", true).is_some());
        assert!(expr_error("(", false).is_none(), "a plain word");
        let mut bad = rule("Bad", "x", "");
        bad.episode_filter = "s1e2".into();
        assert!(validate(&[bad.clone()])[&bad.id].episodes.is_some());
    }

    #[test]
    fn the_current_interval_is_always_offered() {
        assert_eq!(intervals(30), vec![5, 15, 30, 60, 120, 360, 1440]);
        assert_eq!(intervals(45), vec![5, 15, 30, 45, 60, 120, 360, 1440]);
    }

    #[test]
    fn rule_ids_are_base36_of_the_time() {
        assert_eq!(base36(0), "0");
        assert_eq!(base36(35), "z");
        assert_eq!(base36(36), "10");
        assert!(new_rule(Some("f1")).id.starts_with("r-"));
        assert_eq!(new_rule(Some("f1")).feeds, vec!["f1".to_owned()]);
    }
}

/// The tool windows (RSS, Search, Search plugins) in a headless GPUI window on the demo engine,
/// with the app's own key bindings: what a click, a key or Ctrl+V really does. The clipboard is
/// the test platform's, never the system's.
#[cfg(test)]
pub(crate) mod ui {
    use std::sync::Arc;

    use gpui_kit::{
        AnyWindowHandle, Bounds, ClipboardItem, FocusHandle, TestAppContext, WindowBounds,
        WindowOptions, component::input::InputState, point, size, test::TestWindowExt as _,
    };

    use super::*;
    use crate::{
        api::{
            Backend,
            demo::{DemoBackend, DemoOptions},
        },
        app::{CloseTop, PasteLink},
        appearance::Appearance,
        model::StartOptions,
        prefs::{Look, Prefs},
        views::{search::SearchView, search_plugins::PluginsDialog},
    };

    /// A bare root under the three windows that answers Ctrl+V and Esc as the app's root does.
    pub struct Harness {
        pub model: Entity<AppModel>,
        pub rss: Entity<RssView>,
        pub search: Entity<SearchView>,
        pub plugins: Entity<PluginsDialog>,
        focus: FocusHandle,
        /// How often Ctrl+V got past a text box to the window (the app would add a link).
        pub pasted_links: usize,
    }

    impl Render for Harness {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .relative()
                .size_full()
                // The app root's context: the window's own Ctrl+V and Esc are bound in it.
                .key_context(crate::app::WINDOW)
                .track_focus(&self.focus)
                .on_action(cx.listener(|this, _: &PasteLink, _, _| this.pasted_links += 1))
                .on_action(cx.listener(|this, _: &CloseTop, _, cx| {
                    this.model.update(cx, |m, cx| m.escape(cx))
                }))
                .child(self.rss.clone())
                .child(self.search.clone())
                .child(self.plugins.clone())
        }
    }

    pub struct Ui {
        pub window: AnyWindowHandle,
        pub h: Entity<Harness>,
        _lang: parking_lot::MutexGuard<'static, ()>,
    }

    impl Ui {
        pub fn model(&self, cx: &mut TestAppContext) -> Entity<AppModel> {
            self.h.read_with(cx, |h, _| h.model.clone())
        }

        /// Runs `f` in the window, then lets the answers of the demo engine come in and the
        /// window draw them.
        pub fn act<R>(
            &self,
            cx: &mut TestAppContext,
            f: impl FnOnce(&mut Window, &mut gpui_kit::App) -> R,
        ) -> R {
            let r = cx.update_window(self.window, |_, w, cx| f(w, cx)).unwrap();
            self.settle(cx);
            r
        }

        pub fn settle(&self, cx: &mut TestAppContext) {
            // On a busy computer an answer's timer can fire before `wait_engine`.
            cx.executor().allow_parking();
            for _ in 0..3 {
                cx.run_until_parked();
                cx.update_window(self.window, |_, w, cx| w.render_frame(cx))
                    .unwrap();
            }
        }

        /// Waits out the demo engine's answers that take real time (a refresh, a Torznab
        /// search: `futures_timer` on its own thread), so that none of them wakes a task after
        /// the test has ended.
        pub fn wait_engine(&self, cx: &mut TestAppContext, ms: u64) {
            // In steps: an answer may start the next wait (the add dialog off: read the link,
            // then add it).
            for _ in 0..ms.div_ceil(100) {
                std::thread::sleep(std::time::Duration::from_millis(100));
                self.settle(cx);
            }
        }

        /// Puts the caret in a box, as a click would.
        pub fn focus(&self, cx: &mut TestAppContext, s: &Entity<InputState>) {
            let s = s.clone();
            self.act(cx, move |w, cx| s.update(cx, |s, cx| s.focus(w, cx)));
        }

        pub fn press(&self, cx: &mut TestAppContext, keys: &str) {
            self.act(cx, |w, cx| w.press(&crate::keys::pressed(keys), cx));
        }

        pub fn typing(&self, cx: &mut TestAppContext, text: &str) {
            self.act(cx, |w, cx| w.input(text, cx));
        }

        pub fn pasted_links(&self, cx: &mut TestAppContext) -> usize {
            self.h.read_with(cx, |h, _| h.pasted_links)
        }
    }

    /// The demo engine standing still, the window 1200×820, English.
    pub fn open(cx: &mut TestAppContext) -> Ui {
        let lang = crate::i18n::TEST_LOCK.lock();
        crate::i18n::set_lang(crate::i18n::Lang::En);
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::app::bind_keys(cx);
            crate::theme::apply(
                cx,
                true,
                Kind::Intake,
                false,
                Look::Tablo,
                &Appearance::default(),
            );
        });
        let backend: Arc<dyn Backend> =
            Arc::new(DemoBackend::without_clock(DemoOptions::default()));
        let model = cx.new(|cx| {
            AppModel::new_with_prefs(backend, Prefs::default(), None, StartOptions::default(), cx)
        });
        let opening = cx
            .update(|cx| {
                gpui_kit::open_window(
                    WindowOptions {
                        window_bounds: Some(WindowBounds::Windowed(Bounds {
                            origin: point(px(0.), px(0.)),
                            size: size(px(1200.), px(820.)),
                        })),
                        ..Default::default()
                    },
                    cx,
                    move |window, cx| {
                        let rss = cx.new(|cx| RssView::new(model.clone(), cx));
                        let search = cx.new(|cx| SearchView::new(model.clone(), cx));
                        let plugins = cx.new(|cx| PluginsDialog::new(model.clone(), cx));
                        cx.new(|cx| {
                            let focus = cx.focus_handle();
                            window.focus(&focus, cx);
                            Harness {
                                model: model.clone(),
                                rss,
                                search,
                                plugins,
                                focus,
                                pasted_links: 0,
                            }
                        })
                    },
                )
            });
        let (window, h) = cx
            .foreground_executor()
            .block_test(opening)
            .expect("a test window");
        let ui = Ui {
            window,
            h,
            _lang: lang,
        };
        ui.settle(cx);
        ui
    }

    /// The RSS window open on its feeds, read from the demo engine.
    fn open_rss(cx: &mut TestAppContext) -> (Ui, Entity<RssView>) {
        let ui = open(cx);
        let rss = ui.h.read_with(cx, |h, _| h.rss.clone());
        let model = ui.model(cx);
        ui.act(cx, |_, cx| model.update(cx, |m, cx| m.open_rss(true, cx)));
        assert!(
            rss.read_with(cx, |r, _| r.feeds.is_some()),
            "the feeds were read"
        );
        (ui, rss)
    }

    fn inputs<T>(rss: &Entity<RssView>, cx: &mut TestAppContext, f: impl Fn(&Inputs) -> T) -> T {
        rss.read_with(cx, |r, _| f(r.inputs.as_ref().expect("the boxes are made")))
    }

    fn value(s: &Entity<InputState>, cx: &mut TestAppContext) -> String {
        s.read_with(cx, |s, _| s.value().to_string())
    }

    #[gpui_kit::test]
    fn a_pasted_feed_address_is_added_with_enter(cx: &mut TestAppContext) {
        let (ui, rss) = open_rss(cx);
        let before = rss.read_with(cx, |r, _| r.feeds.as_ref().map_or(0, Vec::len));
        let url = inputs(&rss, cx, |i| i.add_url.clone());
        ui.focus(cx, &url);
        cx.write_to_clipboard(ClipboardItem::new_string(
            "https://example.org/releases.rss".into(),
        ));
        ui.press(cx, "ctrl-v");
        assert_eq!(value(&url, cx), "https://example.org/releases.rss");
        assert_eq!(
            ui.pasted_links(cx),
            0,
            "the box took Ctrl+V, not the window"
        );

        ui.press(cx, "enter");
        let (feeds, chosen, err) = rss.read_with(cx, |r, _| {
            (
                r.feeds.clone().unwrap_or_default(),
                r.feed.clone(),
                r.add_err.clone(),
            )
        });
        assert_eq!(err, None);
        assert_eq!(feeds.len(), before + 1, "the feed was added");
        let added = feeds
            .iter()
            .find(|f| f.url == "https://example.org/releases.rss")
            .expect("the new feed is listed");
        assert_eq!(chosen.as_deref(), Some(added.id.as_str()), "and chosen");
        assert_eq!(value(&url, cx), "", "the box is emptied for the next one");
        // A new feed is refreshed at once: the demo answers after 700 ms.
        assert!(rss.read_with(cx, |r, _| r.refreshing.is_some()));
        ui.wait_engine(cx, 900);
        assert!(rss.read_with(cx, |r, _| r.refreshing.is_none()));
    }

    #[gpui_kit::test]
    fn the_name_box_copies_cuts_and_undoes(cx: &mut TestAppContext) {
        let (ui, rss) = open_rss(cx);
        let name = inputs(&rss, cx, |i| i.add_name.clone());
        ui.focus(cx, &name);
        ui.typing(cx, "Releases");
        ui.press(cx, "ctrl-a");
        ui.press(cx, "ctrl-c");
        assert_eq!(
            cx.read_from_clipboard().and_then(|c| c.text()).as_deref(),
            Some("Releases")
        );
        ui.press(cx, "ctrl-x");
        assert_eq!(value(&name, cx), "");
        ui.press(cx, "ctrl-z");
        assert_eq!(value(&name, cx), "Releases");
        ui.press(cx, "end");
        ui.press(cx, "ctrl-v");
        assert_eq!(value(&name, cx), "ReleasesReleases");
        assert_eq!(ui.pasted_links(cx), 0);
    }

    #[gpui_kit::test]
    fn a_bad_address_says_why_and_keeps_the_caret(cx: &mut TestAppContext) {
        let (ui, rss) = open_rss(cx);
        let url = inputs(&rss, cx, |i| i.add_url.clone());
        ui.focus(cx, &url);
        ui.typing(cx, "example.org/rss");
        ui.press(cx, "enter");
        assert!(rss.read_with(cx, |r, _| r.add_err.is_some()));
        let focused = ui.act(cx, |w, cx| url.read(cx).focus_handle(cx).is_focused(w));
        assert!(focused, "the address box keeps the caret");
    }

    #[gpui_kit::test]
    fn esc_in_the_rename_box_keeps_the_window(cx: &mut TestAppContext) {
        let (ui, rss) = open_rss(cx);
        let folder = rss
            .read_with(cx, |r, _| r.folders.first().cloned())
            .expect("the demo has folders");
        ui.act(cx, |_, cx| {
            rss.update(cx, |r, cx| {
                r.start_rename(Renaming::Folder(folder.clone()), cx)
            })
        });
        let ren = inputs(&rss, cx, |i| i.rename.clone());
        assert_eq!(value(&ren, cx), folder_name(&folder));
        ui.typing(cx, " x");
        ui.press(cx, "escape");
        let model = ui.model(cx);
        assert!(
            model.read_with(cx, |m, _| m.rss_open),
            "Esc gave up the rename only"
        );
        assert!(rss.read_with(cx, |r, _| r.renaming.is_none()));
        assert!(
            rss.read_with(cx, |r, _| r.folders.contains(&folder)),
            "the folder kept its name"
        );
        // The dialog has the focus back: the next Esc closes it.
        ui.press(cx, "escape");
        assert!(!model.read_with(cx, |m, _| m.rss_open));
    }

    #[gpui_kit::test]
    fn a_folder_is_renamed_with_enter(cx: &mut TestAppContext) {
        let (ui, rss) = open_rss(cx);
        let folder = rss
            .read_with(cx, |r, _| r.folders.first().cloned())
            .expect("the demo has folders");
        ui.act(cx, |_, cx| {
            rss.update(cx, |r, cx| {
                r.start_rename(Renaming::Folder(folder.clone()), cx)
            })
        });
        ui.press(cx, "ctrl-a");
        ui.typing(cx, "Distros");
        ui.press(cx, "enter");
        let folders = rss.read_with(cx, |r, _| r.folders.clone());
        assert!(
            folders.iter().any(|f| folder_name(f) == "Distros"),
            "{folders:?}"
        );
        let model = ui.model(cx);
        assert!(model.read_with(cx, |m, _| m.rss_open));
    }

    #[gpui_kit::test]
    fn download_follows_the_add_dialog_setting(cx: &mut TestAppContext) {
        let (ui, rss) = open_rss(cx);
        let model = ui.model(cx);
        let link = rss
            .read_with(cx, |r, _| r.items.first().map(|i| i.link.clone()))
            .expect("the demo has items");
        // The add dialog on (the default): it opens with the link, the RSS window goes.
        ui.act(cx, |_, cx| {
            rss.update(cx, |r, cx| r.download(link.clone(), cx))
        });
        assert!(model.read_with(cx, |m, _| m.gate.is_some() && !m.rss_open));

        // Off (Settings → Downloads): straight to Intake, the RSS window stays.
        ui.act(cx, |_, cx| {
            model.update(cx, |m, cx| {
                m.open_gate(None, cx);
                let mut s = (**m.snap.as_ref().expect("a snapshot")).clone();
                s.settings.adding.show_dialog = false;
                m.snap = Some(Arc::new(s));
                m.open_rss(true, cx);
            })
        });
        ui.act(cx, |_, cx| {
            rss.update(cx, |r, cx| r.download(link.clone(), cx))
        });
        assert!(model.read_with(cx, |m, _| m.gate.is_none() && m.rss_open));
        // The demo reads the link (1.4 s) and adds it (0.2 s), then says so.
        ui.wait_engine(cx, 2000);
        assert!(
            model.read_with(cx, |m, _| !m.toasts.is_empty()),
            "a note says the download was added"
        );
    }

    /// An article whose link may be only a page offers both: the page, and the Download a rule
    /// would try. Once its torrent is added, by hand too, the article counts as downloaded.
    #[gpui_kit::test]
    fn an_article_taken_by_hand_is_marked(cx: &mut TestAppContext) {
        let (ui, rss) = open_rss(cx);
        let model = ui.model(cx);
        ui.act(cx, |_, cx| {
            model.update(cx, |m, _| {
                let mut s = (**m.snap.as_ref().expect("a snapshot")).clone();
                s.settings.adding.show_dialog = false;
                m.snap = Some(Arc::new(s));
            })
        });
        // Its feed alone, so that its row is in sight.
        ui.act(cx, |_, cx| {
            rss.update(cx, |r, cx| {
                let page = r.items.iter().find(|x| x.page_link && !x.downloaded);
                r.feed = page.map(|x| x.feed_id.clone());
                cx.notify();
            })
        });
        let (i, id) = rss
            .read_with(cx, |r, _| {
                let shown = r.shown_items();
                let i = shown.iter().position(|x| x.page_link && !x.downloaded)?;
                Some((i, shown[i].id.clone()))
            })
            .expect("the demo has an article with a page link");
        let dl = format!("rss-dl-{i}").leak();
        let mut vcx = gpui_kit::VisualTestContext::from_window(ui.window, cx);
        let at = vcx.debug_bounds(dl).expect("Download stands beside «Open page»");
        vcx.simulate_click(at.center(), gpui_kit::Modifiers::none());
        ui.wait_engine(cx, 2000);
        assert!(rss.read_with(cx, |r, _| {
            r.items.iter().any(|x| x.id == id && x.downloaded && x.read)
        }));
    }

    /// «Remove folder» waits for its «Undo»; quitting meanwhile still removes it.
    #[gpui_kit::test]
    fn a_folder_being_removed_goes_with_the_app(cx: &mut TestAppContext) {
        let (ui, rss) = open_rss(cx);
        let folder = rss.read_with(cx, |r, _| r.folders[0].clone());
        ui.act(cx, |_, cx| rss.update(cx, |r, cx| r.remove_folder(folder.clone(), cx)));
        let backend = ui.model(cx).read_with(cx, |m, _| m.backend());
        let left = || futures::executor::block_on(backend.rss_folders()).unwrap();
        assert!(left().contains(&folder), "«Undo» is still offered");
        cx.quit();
        assert!(!left().contains(&folder));
    }

    #[gpui_kit::test]
    fn the_rule_boxes_edit_the_rule(cx: &mut TestAppContext) {
        let (ui, rss) = open_rss(cx);
        ui.act(cx, |_, cx| rss.update(cx, |r, cx| r.add_rule(cx)));
        let (name, must, days) = inputs(&rss, cx, |i| {
            (i.name.clone(), i.must.clone(), i.days.clone())
        });
        let focused = ui.act(cx, |w, cx| name.read(cx).focus_handle(cx).is_focused(w));
        assert!(focused, "a new rule puts the caret in its name");
        ui.typing(cx, "Weekly");
        ui.focus(cx, &must);
        cx.write_to_clipboard(ClipboardItem::new_string("show 1080p".into()));
        ui.press(cx, "ctrl-v");
        ui.focus(cx, &days);
        ui.typing(cx, "3");
        ui.typing(cx, "x");
        let r = rss
            .read_with(cx, |r, _| r.rule().cloned())
            .expect("the new rule");
        assert_eq!(r.name, "Weekly");
        assert_eq!(r.must_contain, "show 1080p");
        assert_eq!(r.ignore_days, 3);
        assert_eq!(value(&days, cx), "3", "a letter is refused, not read as 0");
        assert!(rss.read_with(cx, |r, _| r.dirty()));
    }
}
