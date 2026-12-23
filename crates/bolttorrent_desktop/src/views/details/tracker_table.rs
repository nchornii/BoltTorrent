//! The trackers of a torrent as a table (issue #56): how many seeds and peers each of them knows,
//! one under the other, in the order of the column whose name was pressed. Classic's pane has it
//! where it is wide enough; elsewhere the numbers stand in the line under the tracker's name
//! (`trackers.rs`).

use std::cmp::Ordering;

use gpui_kit::{
    AnyElement, Context, Div, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, div, prelude::FluentBuilder as _, px,
};

use bolttorrent_core::status::Told;

use crate::theme::Words as _;
use crate::{
    api::{Torrent, Tracker, TrackerRow},
    format::{duration, grouped},
    i18n::{L, Lf, longer},
    layout::{TrackerKey, TrackerOrder},
    present::{TrackerState, tracker_state_word},
    theme::{self, Palette},
    views::tree::natural,
};

use super::{
    DetailsView,
    pane::text_scale,
    trackers::{short_error, sign, status_hint},
    ui,
};

/// A row, and the air between two cells of it, as the peers' table has them.
const ROW: f32 = 30.;
const GAP: f32 = 10.;
const PAD: f32 = 16.;
/// The bin at the end of a row.
const BIN: f32 = 26.;
/// The least the name and the status take each, on the average.
const WORDS: f32 = 150.;
/// The room they share: a trouble in words is longer than a host.
const NAME_SHARE: f32 = 1.;
const STATUS_SHARE: f32 = 1.4;

/// The widths of the seeds, the peers and the next announce, before the user's text size.
fn widths() -> [f32; 3] {
    [
        88. * longer(&[("Seeds", "Сиды"), ("doesn't report", "не сообщает")]),
        84. * longer(&[("Peers", "Пиры"), ("sent {n}", "прислал {n}"), ("doesn't report", "не сообщает")]),
        118. * longer(&[("Next announce", "Следующий запрос")]),
    ]
}

/// A column's width: a part of the room left, or its own.
#[derive(Clone, Copy)]
enum Width {
    Share(f32),
    Of(f32),
}

/// The narrowest pane the table is drawn in.
pub(super) fn least_width() -> f32 {
    let words = 2. * WORDS + widths().iter().sum::<f32>();
    words * text_scale() + BIN + 5. * GAP + 2. * PAD
}

/// How the trackers of `list` follow one another; a number that is not known goes after those
/// that are, whichever way round the order is.
fn sorted(list: &[Tracker], order: TrackerOrder) -> Vec<usize> {
    let way = |o: Ordering| if order.descending() { o.reverse() } else { o };
    // What the cell shows: the number, else what the tracker sent, else nothing.
    let told = |t: Told, x: &Tracker| match t {
        Told::Number(n) => (0, n),
        Told::Silent => (1, x.sent_peers.unwrap_or(0)),
        Told::Unknown => (2, 0),
    };
    let numbers = |a: (u8, u32), b: (u8, u32)| a.0.cmp(&b.0).then_with(|| way(a.1.cmp(&b.1)));
    let next = |x: &Tracker| if x.updating { Some(0) } else { x.next_announce_secs };
    let mut out: Vec<usize> = (0..list.len()).collect();
    out.sort_by(|&i, &j| {
        let (a, b) = (&list[i], &list[j]);
        let by = match order.by {
            TrackerKey::Tracker => way(natural(&a.host, &b.host)),
            TrackerKey::Status => way(a.state().cmp(&b.state())),
            TrackerKey::Seeds => numbers(told(a.seeds_told(), a), told(b.seeds_told(), b)),
            TrackerKey::Peers => numbers(told(a.peers_told(), a), told(b.peers_told(), b)),
            TrackerKey::Next => match (next(a), next(b)) {
                (Some(a), Some(b)) => way(a.cmp(&b)),
                (a, b) => b.is_some().cmp(&a.is_some()),
            },
        };
        by.then_with(|| natural(&a.host, &b.host)).then(i.cmp(&j))
    });
    out
}

/// The status cell: what is wrong in plain words, or the word of its state and, beside it, what
/// the tracker asks to be told.
fn status_words(x: &Tracker) -> String {
    match x.state() {
        TrackerState::NotWorking => crate::mark::capital(&short_error(x)),
        s => {
            let word = tracker_state_word(s);
            match x.warning.as_ref().filter(|_| s == TrackerState::Working) {
                Some(w) => format!("{word} · {w}"),
                None => word.to_owned(),
            }
        }
    }
}

/// A number's cell, and whether it is one to read or a quiet word.
fn number(t: Told, sent: Option<u32>) -> (String, bool) {
    match (t, sent) {
        (Told::Number(n), _) => (grouped(u64::from(n)), true),
        (Told::Silent, Some(n)) => (Lf!("sent {n}", "прислал {n}"), false),
        (Told::Silent, None) => (L("doesn't report", "не сообщает").to_owned(), false),
        (Told::Unknown, _) => ("—".to_owned(), false),
    }
}

/// The hint of the numbers of a tracker that tells none.
fn silent_hint(x: &Tracker) -> String {
    let sent = x.sent_peers.map(|n| {
        Lf!(
            "Addresses of peers in its last answer: {n}",
            "Адресов пиров в последнем ответе: {n}",
            n = grouped(u64::from(n)),
        )
    });
    let says = L(
        "The tracker answers, but doesn't say how many seeds and peers there are",
        "Трекер отвечает, но не говорит, сколько сидов и пиров",
    );
    std::iter::once(says.to_owned()).chain(sent).collect::<Vec<_>>().join("\n")
}

impl DetailsView {
    pub(super) fn tracker_table(
        &self,
        t: &Torrent,
        own: &[Option<(usize, TrackerRow)>],
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let order = self.model.read(cx).prefs.layout.trackers;
        let s = text_scale();
        let [seeds_w, peers_w, next_w] = widths().map(|w| w * s);
        let cell = |w: Width, right: bool| {
            div()
                .h_full()
                .flex()
                .items_center()
                .whitespace_nowrap()
                .overflow_hidden()
                .when(right, |d| d.justify_end())
                .map(|d| match w {
                    Width::Share(part) => d.flex_1().flex_grow(part).min_w_0(),
                    Width::Of(w) => d.w(px(w)).flex_shrink_0(),
                })
        };
        let line = |d: Div| {
            d.h(px(ROW))
                .flex()
                .items_center()
                .gap(px(GAP))
                .px(px(PAD))
                .border_b_1()
                .border_color(p.line)
        };
        let mut head = line(div()).text_size(theme::fs(11.5)).text_color(p.text_3).font_weight(FontWeight::NORMAL);
        for (key, w, right) in [
            (TrackerKey::Tracker, Width::Share(NAME_SHARE), false),
            (TrackerKey::Status, Width::Share(STATUS_SHARE), false),
            (TrackerKey::Seeds, Width::Of(seeds_w), true),
            (TrackerKey::Peers, Width::Of(peers_w), true),
            (TrackerKey::Next, Width::Of(next_w), true),
        ] {
            // The column it goes by says so in colour, not weight, with an arrow for which way.
            let on = order.by == key;
            let arrow = on.then(|| {
                let way = if order.descending() { "chevron-down" } else { "chevron-up" };
                theme::svg_icon(way, 12., p.text).flex_shrink_0()
            });
            let (hover, press) = (p.text_2, p.text);
            let next = order.pick(key);
            let sel = format!("dt-tr-th-{key:?}");
            head = head.child(
                cell(w, right)
                    .id(SharedString::from(sel.clone()))
                    .debug_selector(move || sel.clone())
                    .gap(px(3.))
                    .cursor_pointer()
                    .when(on, |d| d.text_color(p.text))
                    .when(!on, |d| d.hover(move |s| s.text_color(hover)))
                    .active(move |s| s.text_color(press))
                    .child(key.label())
                    .children(arrow)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.model.update(cx, |m, cx| m.set_tracker_order(next, cx));
                    })),
            );
        }
        head = head.child(cell(Width::Of(BIN), false));

        let rows: Vec<AnyElement> = sorted(&t.trackers, order)
            .into_iter()
            .map(|i| {
                let (x, own) = (&t.trackers[i], own[i].clone());
                let address = own.as_ref().map_or(&x.host, |(_, r)| &r.url).clone();
                let waits = x.state() == TrackerState::NotContacted;
                let silent = x.silent();
                let count = |id: &str, w: f32, (text, known): (String, bool)| {
                    let sel = format!("dt-tr-{id}-{i}");
                    cell(Width::Of(w), true)
                        .id(SharedString::from(sel.clone()))
                        .debug_selector(move || sel.clone())
                        .text_color(if known { p.text } else { p.text_3 })
                        .child(text)
                        .when(silent, |d| d.tooltip(ui::tip(silent_hint(x))))
                };
                let next = match x.next_announce_secs {
                    _ if x.updating => L("now", "сейчас").to_owned(),
                    Some(s) => Lf!("in {d}", "через {d}", d = duration(s)),
                    None => "—".to_owned(),
                };
                let sel = format!("dt-tr-row-{i}");
                line(div())
                    .debug_selector(move || sel.clone())
                    .font_features(theme::tnum())
                    .child(
                        cell(Width::Share(NAME_SHARE), false).child(
                            div()
                                .id(SharedString::from(format!("dt-tr-host-{i}")))
                                .min_w_0()
                                .truncate()
                                .text_color(p.text)
                                .child(x.host.clone())
                                .tooltip(ui::tip(address)),
                        ),
                    )
                    .child(
                        cell(Width::Share(STATUS_SHARE), false).gap(px(8.)).child(sign(x, p)).child(
                            div()
                                .id(SharedString::from(format!("dt-tr-sub-{i}")))
                                .min_w_0()
                                .truncate()
                                .text_color(if waits { p.text_3 } else { p.text })
                                .child(status_words(x))
                                .tooltip(ui::tip(status_hint(x))),
                        ),
                    )
                    .child(count("seeds", seeds_w, number(x.seeds_told(), None)))
                    .child(count(
                        "peers",
                        peers_w,
                        number(x.peers_told(), x.sent_peers.filter(|_| silent)),
                    ))
                    .child(cell(Width::Of(next_w), true).text_color(p.text_2).child(next))
                    .child(div().w(px(BIN)).flex_shrink_0().children(own.map(|(index, row)| {
                        self.remove_tracker_button(t.info_hash.clone(), index, row, true, p, cx)
                    })))
                    .into_any_element()
            })
            .collect();
        div().col().child(head).children(rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{Lang, TEST_LOCK, set_lang};

    fn answers(host: &str, seeds: Option<u32>, peers: Option<u32>) -> Tracker {
        Tracker {
            host: host.into(),
            seeders: seeds,
            leechers: peers,
            last_ok_secs: Some(60),
            contacted: true,
            next_announce_secs: Some(600),
            ..Tracker::default()
        }
    }

    fn five() -> Vec<Tracker> {
        let fails = Tracker {
            error: Some("tracker timed out after 20 s".into()),
            next_announce_secs: Some(30),
            // What it said before it failed.
            ..answers("a10.org", Some(900), Some(900))
        };
        let silent = Tracker { sent_peers: Some(12), ..answers("a2.org", None, None) };
        let new = Tracker { host: "b.org".into(), ..Tracker::default() };
        let one = Tracker { next_announce_secs: Some(60), ..answers("c.org", Some(3), Some(40)) };
        vec![fails, silent, new, one, answers("d.org", Some(25), Some(0))]
    }

    fn hosts(by: TrackerKey, turned: bool) -> Vec<String> {
        let list = five();
        let rows = sorted(&list, TrackerOrder { by, turned });
        rows.into_iter().map(|i| list[i].host.trim_end_matches(".org").to_owned()).collect()
    }

    #[test]
    fn a_column_orders_the_trackers_and_what_is_unknown_stays_last() {
        assert_eq!(hosts(TrackerKey::Tracker, false), ["a2", "a10", "b", "c", "d"]);
        assert_eq!(hosts(TrackerKey::Tracker, true), ["d", "c", "b", "a10", "a2"]);
        // The most first; then the one that sent addresses, then those that say nothing.
        assert_eq!(hosts(TrackerKey::Seeds, false), ["d", "c", "a2", "a10", "b"]);
        assert_eq!(hosts(TrackerKey::Seeds, true), ["c", "d", "a2", "a10", "b"]);
        assert_eq!(hosts(TrackerKey::Peers, false), ["c", "d", "a2", "a10", "b"]);
        // The broken first, as in the list of torrents; the soonest first.
        assert_eq!(hosts(TrackerKey::Status, false), ["a10", "b", "a2", "c", "d"]);
        assert_eq!(hosts(TrackerKey::Next, false), ["a10", "c", "a2", "d", "b"]);
        assert_eq!(hosts(TrackerKey::Next, true), ["a2", "d", "c", "a10", "b"]);
    }

    #[test]
    fn a_tracker_that_tells_no_numbers_is_not_one_that_was_not_asked() {
        let _g = TEST_LOCK.lock();
        set_lang(Lang::En);
        let [fails, silent, new, one, none] = <[Tracker; 5]>::try_from(five()).unwrap();
        let cells = |x: &Tracker| {
            let sent = x.sent_peers.filter(|_| x.silent());
            [number(x.seeds_told(), None).0, number(x.peers_told(), sent).0]
        };
        assert_eq!(cells(&silent), ["doesn't report", "sent 12"]);
        assert_eq!(cells(&Tracker { sent_peers: None, ..silent.clone() }), ["doesn't report"; 2]);
        assert_eq!(cells(&new), ["—", "—"]);
        assert_eq!(cells(&fails), ["—", "—"], "what it said before is not how it is now");
        assert_eq!((cells(&one), cells(&none)), (["3".into(), "40".into()], ["25".into(), "0".into()]));
        // One of the two numbers is known: the other cell says it is not.
        assert_eq!(cells(&answers("e.org", Some(7), None)), ["7", "doesn't report"]);
        // Asked again after it answered: its numbers stay in their places.
        assert_eq!(cells(&Tracker { updating: true, ..one }), ["3", "40"]);
        assert!(silent_hint(&silent).ends_with("last answer: 12"));
        set_lang(Lang::Ru);
        assert_eq!(cells(&silent), ["не сообщает", "прислал 12"]);
        set_lang(Lang::En);
    }

    #[test]
    fn the_status_says_what_is_wrong_and_what_the_tracker_asks() {
        let _g = TEST_LOCK.lock();
        set_lang(Lang::En);
        let list = five();
        assert_eq!(status_words(&list[0]), "The tracker did not answer in time");
        assert_eq!(status_words(&list[1]), "Working");
        assert_eq!(status_words(&list[2]), "Not contacted yet");
        let warned = Tracker { warning: Some("Update your client".into()), ..list[3].clone() };
        assert_eq!(status_words(&warned), "Working · Update your client");
        // The tracker's name stands beside it.
        let named = Tracker {
            error: Some("a10.org · failed to lookup address".into()),
            ..list[0].clone()
        };
        assert_eq!(status_words(&named), "The tracker's address was not found");
    }
}
