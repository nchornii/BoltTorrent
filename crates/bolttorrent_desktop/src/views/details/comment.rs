//! The comment of a .torrent file (issue #7): selectable like the text of a page, its web links
//! open in the browser on a click, and its menu (the right button) copies the comment, or opens
//! and copies the link under the pointer. Tablo's Overview and panel and Classic's General tab
//! (and the details' own window) draw it.
//!
//! A comment comes from whoever made the .torrent. It is drawn as plain text, never as Markdown
//! or HTML (a picture in it would be fetched past the VPN and show the user's address to its
//! author); letters that turn the text round are left out, and only what `rss::is_web` calls a
//! web page becomes a link, opened only by a click on it.

use std::{cell::Cell, ops::Range, rc::Rc};

use gpui_kit::base::{
    TextSelection, TextSelectionHandle, TextSelectionRegistration, TextSelectionRun,
};
use gpui_kit::{
    AnyElement, App, Bounds, ClipboardItem, Context, CursorStyle, DispatchPhase, Element, ElementId,
    FocusHandle, GlobalElementId, HighlightStyle, Hitbox, HitboxBehavior, Hsla, InspectorElementId,
    InteractiveElement as _, IntoElement, LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ParentElement as _, Pixels, Point, SharedString, StatefulInteractiveElement as _,
    Styled as _, StyledText, Subscription, UnderlineStyle, Window, div, point, px,
};

use crate::theme::Words as _;
use crate::{
    i18n::{L, Lf},
    model::ToastTone,
    theme::Palette,
    views::rss::{is_hidden, is_web, open_web},
};

use super::{DetailsView, ui};

/// How much of a comment shows before «Show all», in letters.
const SHORT: usize = 4000;
/// The most that shows unfolded, in bytes: a .torrent can carry a comment of megabytes, and
/// laying it all out would stall the window. «Copy comment» still copies every byte.
const FULL: usize = 64 * 1024;
/// How far back from the fold a line's or a word's end is looked for, in bytes.
const FOLD_SLACK: usize = 400;

/// The comment without what should not be drawn: the control letters but the line breaks and
/// tabs (a lone `\r` is a line break), and the letters that show nothing or turn the text
/// round, but the joiners some scripts and emoji are made with. Read up to about `limit` bytes.
pub fn clean(raw: &str, limit: usize) -> String {
    let mut out = String::with_capacity(raw.len().min(limit));
    let mut chars = raw.trim().chars().peekable();
    while let Some(c) = chars.next() {
        if out.len() >= limit {
            break;
        }
        match c {
            '\r' if chars.peek() == Some(&'\n') => {}
            '\r' => out.push('\n'),
            '\n' | '\t' | '\u{200c}' | '\u{200d}' => out.push(c),
            c if c.is_control() || is_hidden(c) => {}
            c => out.push(c),
        }
    }
    out
}

/// Where an address that starts at `start` (its host at `host`) ends: at a space, a quote, an
/// angle bracket or a square one (`[url=…]…[/url]`; a host in brackets is IPv6), less the
/// punctuation that ends the sentence after it, and a `)` it did not open.
fn url_end(text: &str, start: usize, host: usize) -> usize {
    let mut end = host;
    let mut square = 0usize;
    for (k, c) in text[host..].char_indices() {
        if c.is_whitespace()
            || c.is_control()
            || matches!(c, '"' | '<' | '>' | '«' | '»' | '`')
        {
            break;
        }
        match c {
            '[' if k == 0 => square += 1,
            '[' => break,
            ']' if square > 0 => square -= 1,
            ']' => break,
            _ => {}
        }
        end = host + k + c.len_utf8();
    }
    while let Some(last) = text[start..end].chars().next_back() {
        let url = &text[start..end];
        let drop = match last {
            '.' | ',' | ';' | ':' | '!' | '?' | '\'' => true,
            ')' => url.matches('(').count() < url.matches(')').count(),
            _ => false,
        };
        if !drop {
            break;
        }
        end -= last.len_utf8();
    }
    end
}

/// The web links of a comment, as ranges of its text: `http://` and `https://` in any case, not
/// glued to a word before them, and only what `is_web` takes for a page. Nothing inside an
/// address it refuses becomes a link either.
pub fn links(text: &str) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(at) = text[i..].find(['h', 'H']).map(|k| i + k) {
        let scheme = ["https://", "http://"].into_iter().find(|s| {
            text[at..]
                .get(..s.len())
                .is_some_and(|x| x.eq_ignore_ascii_case(s))
        });
        let glued = text[..at].chars().next_back().is_some_and(char::is_alphanumeric);
        let Some(scheme) = scheme.filter(|_| !glued) else {
            i = at + 1;
            continue;
        };
        let end = url_end(text, at, at + scheme.len());
        if is_web(&text[at..end]) {
            out.push(at..end);
        }
        i = end.max(at + scheme.len());
    }
    out
}

/// Where to fold `text` so that about `max` of it shows (`chars`: `max` counts letters, else
/// bytes): at a line's or a word's end near there, and never inside a link. None: it all fits.
fn fold_at(text: &str, max: usize, chars: bool, links: &[Range<usize>]) -> Option<usize> {
    let at = if chars {
        text.char_indices().nth(max)?.0
    } else if text.len() <= max {
        return None;
    } else {
        (0..=max).rev().find(|i| text.is_char_boundary(*i))?
    };
    let from = (0..=at.saturating_sub(FOLD_SLACK))
        .rev()
        .find(|i| text.is_char_boundary(*i))
        .unwrap_or(0);
    let mut at = text[from..at]
        .rfind(['\n', ' '])
        .map(|k| from + k)
        .filter(|k| *k > 0)
        .unwrap_or(at);
    if let Some(l) = links.iter().find(|l| l.start < at && at < l.end) {
        at = l.end;
    }
    (at < text.len()).then_some(at)
}

/// A part of the comment as it is drawn: its text and its links.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    pub text: SharedString,
    pub links: Rc<[Range<usize>]>,
}

impl Shown {
    /// `text` up to `end`, with «…» after it when that is not all.
    fn up_to(text: &str, links: &[Range<usize>], end: Option<usize>) -> Self {
        let Some(end) = end else {
            return Self {
                text: text.to_owned().into(),
                links: links.into(),
            };
        };
        let mut s = text[..end].trim_end().to_owned();
        let kept = s.len();
        s.push('…');
        Self {
            links: links.iter().filter(|l| l.end <= kept).cloned().collect(),
            text: s.into(),
        }
    }
}

/// A torrent's comment, ready to draw.
#[derive(Debug, PartialEq)]
pub struct Prepared {
    /// As it came, only trimmed: what «Copy comment» copies.
    pub raw: String,
    /// What shows folded; None when it all shows at once.
    pub short: Option<Shown>,
    /// What shows unfolded.
    pub full: Shown,
    /// It goes on past `full` (more than [`FULL`]).
    pub rest: bool,
}

impl Prepared {
    /// None for a comment without anything to show.
    pub fn new(raw: &str) -> Option<Self> {
        // A link at the very end of what unfolds is drawn whole.
        let text = clean(raw, FULL + 4096);
        if text.trim().is_empty() {
            return None;
        }
        let links = links(&text);
        // `clean` read a little past FULL: what stops there is folded here.
        let full_at = fold_at(&text, FULL, false, &links);
        let rest = full_at.is_some();
        let full = Shown::up_to(&text, &links, full_at);
        let short = fold_at(&text, SHORT, true, &links)
            .filter(|at| full_at.is_none_or(|f| *at < f))
            .map(|at| Shown::up_to(&text, &links, Some(at)));
        Some(Self {
            raw: raw.trim().to_owned(),
            short,
            full,
            rest,
        })
    }
}

/// What the details keep of the comment, reset with each torrent.
#[derive(Default)]
pub struct Comment {
    /// The comment of the torrent shown; None without one.
    text: Option<Rc<Prepared>>,
    /// «Show all» was pressed.
    open: bool,
    menu: Option<Menu>,
}

impl Comment {
    pub fn of(raw: Option<&str>) -> Self {
        Self {
            text: raw.and_then(Prepared::new).map(Rc::new),
            ..Self::default()
        }
    }
}

/// The comment's menu: where it opened, the link under the pointer, the window's selection.
struct Menu {
    at: Point<Pixels>,
    link: Option<String>,
    picked: Option<String>,
    /// The menu takes the focus when it is drawn, so Esc reaches it (as the peer menu does).
    focus: FocusHandle,
    focused: Cell<bool>,
}

/// A press of the right button on the comment: where, and the link under it.
pub struct Pressed {
    pub at: Point<Pixels>,
    pub link: Option<String>,
}

type OnOpen = Rc<dyn Fn(&String, &mut Window, &mut App)>;
type OnMenu = Rc<dyn Fn(&Pressed, &mut Window, &mut App)>;
/// The link a press of the left button went down on, and where.
type Down = Rc<Cell<Option<(usize, Point<Pixels>)>>>;

/// The comment's text: plain, in the window's selection as gpui-base's `SelectableText` is
/// (drag, double click, Ctrl+C), with its links underlined and opened by a click on them.
pub struct CommentText {
    id: ElementId,
    text: SharedString,
    styled: StyledText,
    links: Rc<[Range<usize>]>,
    selection: Hsla,
    on_open: Option<OnOpen>,
    on_menu: Option<OnMenu>,
}

/// What the text keeps from frame to frame.
struct Kept {
    handle: TextSelectionHandle,
    _refresh: Subscription,
    /// The text the handle copies when all of it is selected.
    text: SharedString,
    down: Down,
    /// The link under the pointer.
    over: Rc<Cell<Option<usize>>>,
}

/// What the element hands from its layout to its painting.
pub struct Laid {
    handle: TextSelectionHandle,
    down: Down,
    over: Rc<Cell<Option<usize>>>,
}

impl CommentText {
    pub fn new(id: impl Into<ElementId>, shown: &Shown, link: Hsla, selection: Hsla) -> Self {
        let mark = HighlightStyle {
            color: Some(link),
            underline: Some(UnderlineStyle {
                thickness: px(1.),
                color: Some(link),
                wavy: false,
            }),
            ..HighlightStyle::default()
        };
        Self {
            id: id.into(),
            styled: StyledText::new(shown.text.clone())
                .with_highlights(shown.links.iter().map(|l| (l.clone(), mark))),
            text: shown.text.clone(),
            links: shown.links.clone(),
            selection,
            on_open: None,
            on_menu: None,
        }
    }

    /// A click on a link: its address.
    pub fn on_open(mut self, f: impl Fn(&String, &mut Window, &mut App) + 'static) -> Self {
        self.on_open = Some(Rc::new(f));
        self
    }

    /// The right button went down on the text.
    pub fn on_menu(mut self, f: impl Fn(&Pressed, &mut Window, &mut App) + 'static) -> Self {
        self.on_menu = Some(Rc::new(f));
        self
    }
}

/// The link at `ix` of the text, by its place in `links`.
fn link_at(links: &[Range<usize>], ix: usize) -> Option<usize> {
    links.iter().position(|l| l.contains(&ix))
}

impl Element for CommentText {
    type RequestLayoutState = Laid;
    type PrepaintState = Hitbox;

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        global_id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let text = self.text.clone();
        let laid = window.with_element_state(
            global_id.expect("the comment has an id"),
            |kept: Option<Kept>, window| {
                let mut kept = kept.unwrap_or_else(|| {
                    let handle = TextSelectionHandle::new(text.clone(), cx);
                    let refresh = handle.refresh_window_on_change(window, cx);
                    Kept {
                        handle,
                        _refresh: refresh,
                        text: text.clone(),
                        down: Rc::default(),
                        over: Rc::default(),
                    }
                });
                if kept.text != text {
                    kept.handle.set_fallback_copy_text(text.clone(), cx);
                    kept.text = text.clone();
                }
                let laid = Laid {
                    handle: kept.handle.clone(),
                    down: kept.down.clone(),
                    over: kept.over.clone(),
                };
                (laid, kept)
            },
        );
        let (layout_id, ()) = self
            .styled
            .request_layout(global_id, inspector_id, window, cx);
        (layout_id, laid)
    }

    fn prepaint(
        &mut self,
        global_id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        laid: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        self.styled
            .prepaint(global_id, inspector_id, bounds, &mut (), window, cx);
        let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
        let registration = TextSelectionRegistration::new(hitbox.clone(), bounds)
            .with_text_bounds(vec![bounds])
            .with_rendered_element(&laid.handle, window, cx);
        laid.handle.register(registration, window, cx);
        hitbox
    }

    fn paint(
        &mut self,
        global_id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        laid: &mut Self::RequestLayoutState,
        hitbox: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let layout = self.styled.layout().clone();
        let projection = laid.handle.update_runs(
            &[TextSelectionRun::new(self.text.clone(), layout.clone(), bounds)],
            cx,
        );
        for range in projection.ranges().iter().flatten() {
            paint_selection(&layout, range.clone(), self.selection, window);
        }
        let links = self.links.clone();
        let over_now = layout
            .index_for_position(window.mouse_position())
            .ok()
            .and_then(|ix| link_at(&links, ix))
            .filter(|_| hitbox.is_hovered(window));
        if over_now.is_some() {
            window.set_cursor_style(CursorStyle::PointingHand, hitbox);
        }

        // The pointer onto or off a link: drawn again for the hand.
        let (over, l, h) = (laid.over.clone(), layout.clone(), hitbox.clone());
        let ls = links.clone();
        window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, _| {
            if phase != DispatchPhase::Bubble {
                return;
            }
            let now = l
                .index_for_position(e.position)
                .ok()
                .and_then(|ix| link_at(&ls, ix))
                .filter(|_| h.is_hovered(window));
            if over.replace(now) != now {
                window.refresh();
            }
        });
        let (down, l, h, ls) = (laid.down.clone(), layout.clone(), hitbox.clone(), links.clone());
        let (on_menu, text) = (self.on_menu.clone(), self.text.clone());
        window.on_mouse_event(move |e: &MouseDownEvent, phase, window, cx| {
            if phase != DispatchPhase::Bubble || !h.is_hovered(window) {
                return;
            }
            let link = l.index_for_position(e.position).ok().and_then(|ix| link_at(&ls, ix));
            match e.button {
                MouseButton::Left => down.set(link.map(|k| (k, e.position))),
                MouseButton::Right => {
                    if let Some(f) = &on_menu {
                        cx.stop_propagation();
                        let link = link.and_then(|k| text.get(ls[k].clone()).map(str::to_owned));
                        f(&Pressed { at: e.position, link }, window, cx);
                    }
                }
                _ => {}
            }
        });
        let (down, l, h) = (laid.down.clone(), layout.clone(), hitbox.clone());
        let on_open = self.on_open.clone();
        let text = self.text.clone();
        window.on_mouse_event(move |e: &MouseUpEvent, phase, window, cx| {
            if phase != DispatchPhase::Bubble || e.button != MouseButton::Left {
                return;
            }
            let Some((k, at)) = down.take() else { return };
            // Only a click: not the end of a drag that selected some of the text.
            let still = (e.position.x - at.x).abs() < px(4.) && (e.position.y - at.y).abs() < px(4.);
            let same = l.index_for_position(e.position).ok().and_then(|ix| link_at(&links, ix));
            if h.is_hovered(window)
                && still
                && same == Some(k)
                && let (Some(f), Some(url)) = (&on_open, text.get(links[k].clone()))
            {
                f(&url.to_owned(), window, cx);
            }
        });
        self.styled
            .paint(global_id, inspector_id, bounds, &mut (), &mut (), window, cx);
    }
}

/// The selected part of the text, a quad per line it spans (`SelectableText` paints its own so).
fn paint_selection(layout: &gpui_kit::TextLayout, range: Range<usize>, color: Hsla, window: &mut Window) {
    let (Some(start), Some(end)) = (
        layout.position_for_index(range.start),
        layout.position_for_index(range.end),
    ) else {
        return;
    };
    let (b, h) = (layout.bounds(), layout.line_height());
    let mut quads = Vec::new();
    if start.y == end.y {
        quads.push(Bounds::from_corners(start, point(end.x, end.y + h)));
    } else {
        quads.push(Bounds::from_corners(start, point(b.right(), start.y + h)));
        if end.y > start.y + h {
            quads.push(Bounds::from_corners(
                point(b.left(), start.y + h),
                point(b.right(), end.y),
            ));
        }
        quads.push(Bounds::from_corners(point(b.left(), end.y), point(end.x, end.y + h)));
    }
    for q in quads {
        window.paint_quad(gpui_kit::fill(q, color));
    }
}

/// An address cut for a toast: the start and the end of a long one.
fn short_url(url: &str) -> String {
    let n = url.chars().count();
    if n <= 72 {
        return url.to_owned();
    }
    let head: String = url.chars().take(48).collect();
    let tail: String = url.chars().skip(n - 20).collect();
    format!("{head}…{tail}")
}

impl DetailsView {
    /// The comment of the torrent shown, folded to its start until «Show all» is pressed; None
    /// without one. `id` tells the places apart (the drawer, the panel, the pane).
    pub(super) fn comment_text(
        &self,
        id: &str,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let prepared = self.comment.text.clone()?;
        let open = self.comment.open;
        let shown = match (&prepared.short, open) {
            (Some(short), false) => short,
            _ => &prepared.full,
        };
        let text = CommentText::new(
            SharedString::from(format!("{id}-text")),
            shown,
            p.blue_text,
            p.k.opacity(0.35),
        )
        .on_open(cx.listener(|_, url: &String, _, cx| open_web(url, cx)))
        .on_menu(cx.listener(|this, at: &Pressed, window, cx| {
            this.open_comment_menu(at, window, cx)
        }));
        let fold = prepared.short.as_ref().map(|_| {
            let hover = p.text;
            div()
                .id(SharedString::from(format!("{id}-fold")))
                .debug_selector(|| "comment-fold".into())
                .mt(px(4.))
                .text_color(p.text_2)
                .cursor_pointer()
                .hover(move |s| s.text_color(hover).underline())
                .child(if open {
                    L("Show less", "Свернуть")
                } else {
                    L("Show all", "Показать целиком")
                })
                .on_click(cx.listener(|this, _, _, cx| {
                    this.comment.open = !this.comment.open;
                    cx.notify();
                }))
        });
        let rest = (prepared.rest && (open || prepared.short.is_none())).then(|| {
            ui::note(
                L(
                    "The rest of the comment is too long to show here; «Copy comment» in its menu copies all of it.",
                    "Остаток комментария слишком длинный, чтобы показать его здесь; «Скопировать комментарий» в его меню копирует его целиком.",
                ),
                p,
            )
        });
        Some(
            div()
                .col()
                .items_start()
                .min_w_0()
                .child(
                    div()
                        .w_full()
                        .debug_selector(|| "comment-text".into())
                        .child(text),
                )
                .children(fold)
                .children(rest)
                .into_any_element(),
        )
    }

    fn open_comment_menu(&mut self, at: &Pressed, window: &mut Window, cx: &mut Context<Self>) {
        let picked = Some(TextSelection::selected_text(window, cx)).filter(|s| !s.trim().is_empty());
        self.comment.menu = Some(Menu {
            at: at.at,
            link: at.link.clone(),
            picked,
            focus: cx.focus_handle(),
            focused: Cell::new(false),
        });
        cx.notify();
    }

    /// Closes the comment's menu (Esc); false when none was open.
    pub(super) fn close_comment_menu(&mut self, cx: &mut Context<Self>) -> bool {
        if self.comment.menu.take().is_some() {
            cx.notify();
            true
        } else {
            false
        }
    }

    fn copy_said(&mut self, text: String, said: String, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.comment.menu = None;
        self.model
            .update(cx, |m, cx| m.say(said, ToastTone::Ok, cx));
        cx.notify();
    }

    /// The open comment menu over everything, with a clear layer that closes it on a click.
    pub(super) fn comment_menu_layer(
        &self,
        window: &Window,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let menu = self.comment.menu.as_ref()?;
        let raw = self.comment.text.as_ref()?.raw.clone();
        let mut card = ui::popup_card("comment-menu", 200., true, p);
        if let Some(link) = menu.link.clone() {
            let open = link.clone();
            card = card
                .child(
                    ui::popup_item("comment-menu-open", L("Open link", "Открыть ссылку"), false, true, p)
                        .debug_selector(|| "comment-menu-open".into())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.comment.menu = None;
                            open_web(&open, cx);
                            cx.notify();
                        })),
                )
                .child(
                    ui::popup_item("comment-menu-link", L("Copy link", "Скопировать ссылку"), false, true, p)
                        .debug_selector(|| "comment-menu-link".into())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let u = short_url(&link);
                            let said = Lf!("Copied {u}", "Скопировано: {u}");
                            this.copy_said(link.clone(), said, cx);
                        })),
                );
        }
        if let Some(picked) = menu.picked.clone() {
            card = card.child(
                ui::popup_item("comment-menu-picked", L("Copy selected text", "Скопировать выделенное"), false, true, p)
                    .debug_selector(|| "comment-menu-picked".into())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let said = L("Selected text copied", "Выделенное скопировано").to_owned();
                        this.copy_said(picked.clone(), said, cx);
                    })),
            );
        }
        card = card.child(
            ui::popup_item("comment-menu-copy", L("Copy comment", "Скопировать комментарий"), false, true, p)
                .debug_selector(|| "comment-menu-copy".into())
                .on_click(cx.listener(move |this, _, _, cx| {
                    let said = L("Comment copied", "Комментарий скопирован").to_owned();
                    this.copy_said(raw.clone(), said, cx);
                })),
        );
        let close = |this: &mut Self, cx: &mut Context<Self>| {
            this.comment.menu = None;
            cx.notify();
        };
        Some(ui::menu_at("comment-menu", (menu.at, &menu.focus, &menu.focused), card, Self::esc_comment_menu, close, window, cx))
    }

    /// Esc in the comment's menu: closes it and gives the focus back to the details.
    fn esc_comment_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.comment.menu = None;
        window.focus(&self.focus, cx);
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(text: &str) -> Vec<&str> {
        links(text).into_iter().map(|r| &text[r]).collect()
    }

    #[test]
    fn web_links_are_found_in_any_case_without_the_sentences_end() {
        assert_eq!(
            found("Release: HTTPS://Tracker.example.org/t?id=5. Mirror http://m.org/a, end"),
            ["HTTPS://Tracker.example.org/t?id=5", "http://m.org/a"]
        );
        for end in ".,;:!?)]»'" .chars() {
            let t = format!("(see https://x.org/a{end}");
            assert_eq!(found(&t), ["https://x.org/a"], "{t}");
        }
        // A bracket the address opened stays; one it did not open goes.
        assert_eq!(
            found("https://en.wikipedia.org/wiki/Rust_(language) and (https://x.org/b)"),
            ["https://en.wikipedia.org/wiki/Rust_(language)", "https://x.org/b"]
        );
        // Forum markup around it, quotes, angle brackets, a line break.
        assert_eq!(
            found("[url=https://x.org/t?1]Name[/url] «https://y.org/z» <http://q.org>\nhttps://n.org"),
            ["https://x.org/t?1", "https://y.org/z", "http://q.org", "https://n.org"]
        );
        assert_eq!(found("http://[::1]:8080/x"), ["http://[::1]:8080/x"]);
        assert_eq!(found("Ссылка:https://ru.org/торрент."), ["https://ru.org/торрент"]);
    }

    #[test]
    fn nothing_but_web_pages_becomes_a_link() {
        for t in [
            "file:///c:/x.exe",
            "javascript:alert(1)",
            "ms-settings:privacy",
            "\\\\server\\share\\x.lnk",
            "calculator:",
            "magnet:?xt=urn:btih:abc",
            "https://",
            "xhttps://glued.org",
            "ftp://x.org",
            "https://exa\u{200d}mple.org/page",
        ] {
            assert!(found(t).is_empty(), "{t}");
        }
        // Nothing inside an address that is refused, even one too long to be a page.
        let long = format!("https://x.org/?a={}https://y.org", "b".repeat(3000));
        assert!(found(&long).is_empty());
    }

    #[test]
    fn the_comment_loses_what_should_not_be_drawn() {
        assert_eq!(clean("  a\u{7}b\r\nc\rd\te\u{1b}[0m  ", 100), "ab\nc\nd\te[0m");
        assert_eq!(clean("a\u{202e}b\u{2066}c\u{feff}d\u{200b}e", 100), "abcde");
        // The joiners of emoji and scripts stay.
        assert_eq!(clean("👨\u{200d}👩", 100), "👨\u{200d}👩");
        assert_eq!(clean(&"x".repeat(50), 10).len(), 10);
        // An address with a mark that turns the text round shows and opens without it.
        let c = clean("https://good.org/\u{202e}gro.live", 100);
        assert_eq!(found(&c), ["https://good.org/gro.live"]);
    }

    #[test]
    fn a_long_comment_folds_and_a_huge_one_stops() {
        assert_eq!(Prepared::new("  \n\t "), None);
        let small = Prepared::new(" one https://x.org ").unwrap();
        assert_eq!((small.short.is_none(), small.rest), (true, false));
        assert_eq!(small.full.text.as_ref(), "one https://x.org");
        assert_eq!(small.raw, "one https://x.org");

        // Folded at a word's end near 4000 letters (of two bytes each).
        let words = "слово ".repeat(1000);
        let p = Prepared::new(&words).unwrap();
        let short = p.short.as_ref().unwrap();
        assert!(short.text.ends_with("слово…"), "{}", &short.text[short.text.len() - 20..]);
        let n = short.text.chars().count();
        assert!((SHORT - 10..=SHORT + 1).contains(&n), "{n}");
        assert_eq!(p.full.text.as_ref(), words.trim());
        assert!(!p.rest);

        // A link the fold would cut shows whole.
        let mut long = "a".repeat(SHORT - 10);
        long.push_str("(https://x.org/");
        long.push_str(&"b".repeat(100));
        long.push_str(") tail");
        let p = Prepared::new(&long).unwrap();
        let short = p.short.as_ref().unwrap();
        let link = short.links.last().expect("the link is kept").clone();
        assert!(short.text[link].ends_with("bbb"), "the link is whole");
        assert!(short.text.ends_with("bbb…"));
        assert_eq!(p.full.links.len(), 1);

        // Past 64 KB it stops; the copy keeps every byte.
        let huge = "line\n".repeat(FULL / 4);
        let p = Prepared::new(&huge).unwrap();
        assert!(p.rest && p.full.text.len() <= FULL + 3);
        assert_eq!(p.raw, huge.trim());
        assert!(p.short.is_some());
    }

    #[test]
    fn a_long_address_is_cut_short_for_the_toast() {
        let url = format!("https://x.org/{}", "a".repeat(200));
        let s = short_url(&url);
        assert!(s.starts_with("https://x.org/aaa") && s.contains('…'));
        assert!(s.chars().count() < 80);
        assert_eq!(short_url("https://x.org"), "https://x.org");
    }
}
