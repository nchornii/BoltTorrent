//! Round 13 in the real window: the signs over the Air chart lead to the journal, Classic's empty
//! pane offers the ways to add a torrent, its toasts stand over the filter sidebar, and Settings
//! have «Подтверждения» and «Окно» apart.

use gpui_kit::{Bounds, Modifiers, Pixels, TestAppContext, px};

use super::{Win, air_on, open, open_with, split};
use crate::{
    api::{EngineEvent, EventKind, Kind, demo::Scenario},
    model::{AppModel, DetailsTab, StartOptions, ToastTone},
    prefs::{JournalKey, Look},
    views::details::journal::{entries, shows},
};

impl Win {
    fn bounds(&mut self, selector: &'static str) -> Bounds<Pixels> {
        self.settle();
        self.cx
            .debug_bounds(selector)
            .unwrap_or_else(|| panic!("nothing drawn as {selector}"))
    }

    /// The newest event of a kind in the demo's journal.
    fn event(&mut self, k: EventKind) -> EngineEvent {
        self.read(|m| {
            m.events
                .iter()
                .find(|e| e.kind == k)
                .cloned()
                .expect("the demo has such an event")
        })
    }

    /// Hovers and clicks the marks over the chart one after another, with nothing selected and
    /// no dialog open, until one leads where `led` says. Returns that mark's bounds.
    fn click_mark(&mut self, led: impl Fn(&mut Win) -> bool) -> Bounds<Pixels> {
        const IDS: [&str; 8] = [
            "hero-ev-0", "hero-ev-1", "hero-ev-2", "hero-ev-3", "hero-ev-4", "hero-ev-5",
            "hero-ev-6", "hero-ev-7",
        ];
        for id in IDS {
            self.settle();
            let Some(b) = self.cx.debug_bounds(id) else {
                break;
            };
            self.cx.simulate_mouse_move(b.center(), None, Modifiers::none());
            self.settle();
            self.cx.simulate_click(b.center(), Modifiers::none());
            self.settle();
            if led(self) {
                return b;
            }
            self.update_model(|m, cx| {
                m.open_logs(false, cx);
                m.select(None, cx);
            });
        }
        panic!("no mark leads there");
    }
}

/// ✕ over the chart is a 24 px target; a click opens that torrent's details on «Журнал» with
/// the event lit and in sight.
#[gpui_kit::test]
fn a_torrents_mark_opens_its_journal_at_the_event(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    w.update_model(|m, cx| m.set_mode(Kind::Air, cx));
    let e = w.event(EventKind::TorrentError);
    let hash = e.info_hash.clone().expect("an error is about a torrent");
    let mark = w.click_mark(|w| {
        w.read(|m| m.selected_torrent().map(|t| t.info_hash.clone())) == Some(hash.clone())
    });
    assert_eq!((mark.size.width, mark.size.height), (px(24.), px(24.)));
    assert_eq!(w.read(|m| m.panel_tab), DetailsTab::Journal);
    assert!(!w.read(|m| m.logs_open), "not the window's journal");
    // The entry is lit, and the panel scrolled so it shows.
    w.frames(3);
    let lit = w.bounds("journal-lit");
    let vh = w.cx.update(|window, _| window.viewport_size().height);
    assert!(lit.top() > px(0.) && lit.bottom() < vh, "{lit:?} in {vh:?}");
    // Another torrent's journal has nothing lit, and coming back does not light it again.
    let other = w.read(|m| {
        m.torrents_of(Kind::Air)
            .iter()
            .map(|t| t.info_hash.clone())
            .find(|h| *h != hash)
            .expect("Air has several")
    });
    w.update_model(|m, cx| m.open_details(Some(other), None, cx));
    assert!(!w.drawn("journal-lit"));
    w.update_model(|m, cx| m.open_details(Some(hash), None, cx));
    assert!(!w.drawn("journal-lit"), "a pick is shown once");
}

/// The rows Events shows now, by id.
fn events_shown(m: &AppModel) -> Vec<u64> {
    m.events.iter().filter(|e| !e.hidden).map(|e| e.id).collect()
}

/// The newest toast that offers to undo something.
fn last_undo(m: &AppModel) -> u64 {
    m.toasts
        .iter()
        .rev()
        .find(|t| t.action.is_some())
        .map(|t| t.id)
        .expect("a toast offers «Отменить»")
}

/// What a torrent's «Журнал» shows now.
fn journal_shown(m: &AppModel, hash: &str) -> Vec<JournalKey> {
    let t = m.torrent(hash).expect("the torrent is there");
    let cleared = m.prefs.journal_cleared.get(hash);
    entries(t, &m.events)
        .into_iter()
        .filter(|e| shows(e, t, cleared))
        .map(|e| e.key)
        .collect()
}

/// In Events the bin clears its own row, «Очистить всё» asks first, and what is cleared only
/// leaves the list: the journal keeps every event.
#[gpui_kit::test]
fn clear_one_event_then_cancel_and_confirm_clear_all(cx: &mut TestAppContext) {
    let mut w = open_with(
        cx,
        Look::Tablo,
        Scenario::Normal,
        air_on(),
        StartOptions::default(),
    );
    w.wait(|m| m.events.len() > 1);
    w.update_model(|m, cx| m.open_events(cx));
    let before = w.read(events_shown);
    let (first, rest) = (before[0], &before[1..]);
    let shown = |m: &AppModel, ids: &[u64]| {
        let now = events_shown(m);
        ids.iter().filter(|id| now.contains(id)).count()
    };
    w.click_at("events-clear-0");
    w.wait(|m| shown(m, &[first]) == 0);
    assert_eq!(w.read(|m| shown(m, rest)), rest.len());
    // «Отменить» in the toast brings it back.
    let undo = w.read(last_undo);
    w.update_model(|m, cx| m.run_toast_action(undo, cx));
    w.wait(|m| shown(m, &[first]) == 1);
    w.click_at("events-clear-all");
    w.click_at("confirm-cancel");
    assert_eq!(w.read(|m| shown(m, rest)), rest.len());
    w.frames(3);
    w.click_at("events-clear-all");
    w.click_at("confirm-ok");
    w.wait(|m| shown(m, rest) == 0);
    // Only out of the list: every row is still in the journal.
    let ids: Vec<u64> = w.read(|m| m.events.iter().map(|e| e.id).collect());
    assert!(before.iter().all(|id| ids.contains(id)));
}

/// A torrent's «Журнал» clears in that tab only: one entry by its bin, then all of them; the
/// rows of Events and the journal of another torrent of Air (the adapter's drops) stay.
#[gpui_kit::test]
fn clearing_a_torrent_journal_keeps_events_and_other_journals(cx: &mut TestAppContext) {
    let mut w = open_with(
        cx,
        Look::Tablo,
        Scenario::Normal,
        air_on(),
        StartOptions::default(),
    );
    w.wait(|m| m.events.iter().any(|e| e.kind == EventKind::AdapterLost));
    let (a, b) = w.read(|m| {
        let air = m.torrents_of(Kind::Air);
        (air[0].info_hash.clone(), air[1].info_hash.clone())
    });
    let (events, other) = w.read(|m| (events_shown(m), journal_shown(m, &b)));
    let mine = w.read(|m| journal_shown(m, &a));
    assert!(mine.len() > 1, "the journal has more than its adding");
    w.update_model(|m, cx| {
        m.set_mode(Kind::Air, cx);
        m.open_details(Some(a.clone()), Some(DetailsTab::Journal), cx);
    });
    let still = |m: &AppModel, h: &str, keys: &[JournalKey]| {
        let now = journal_shown(m, h);
        keys.iter().filter(|k| now.contains(k)).count()
    };
    w.click_at("journal-clear-0");
    w.wait(|m| still(m, &a, &mine[..1]) == 0);
    assert_eq!(w.read(|m| still(m, &a, &mine[1..])), mine.len() - 1);
    let undo = w.read(last_undo);
    w.update_model(|m, cx| m.run_toast_action(undo, cx));
    w.wait(|m| still(m, &a, &mine[..1]) == 1);
    w.click_at("journal-clear-all");
    w.click_at("confirm-ok");
    w.wait(|m| still(m, &a, &mine) == 0);
    assert_eq!(w.read(|m| still(m, &b, &other)), other.len());
    let now = w.read(events_shown);
    assert!(events.iter().all(|id| now.contains(id)));
}

/// Clearing the journals changes nothing that is counted from them (round of #3): the adapter's
/// losses (the red bands over Air's chart, Health), «Что починить», and the events the awards
/// read.
#[gpui_kit::test]
fn clearing_the_journals_changes_no_chart_health_fix_or_award(cx: &mut TestAppContext) {
    let mut w = open_with(
        cx,
        Look::Tablo,
        Scenario::Troubles,
        air_on(),
        StartOptions::default(),
    );
    w.wait(|m| m.events.iter().any(|e| e.kind == EventKind::AdapterBack));
    let counted = |m: &AppModel| {
        let snap = m.snap.as_deref().expect("a snapshot");
        let losses: Vec<(u64, Option<u64>)> = crate::health::losses(&m.events, snap)
            .iter()
            .map(|l| (l.at, l.back))
            .collect();
        let fixes: Vec<String> = crate::views::fixes::of(m)
            .into_iter()
            .map(|f| f.key)
            .collect();
        let events: Vec<(u64, u64, EventKind)> = m
            .events
            .iter()
            .map(|e| (e.id, e.at_unix, e.kind))
            .collect();
        (losses, fixes, events)
    };
    let before = w.read(counted);
    assert!(!before.0.is_empty(), "the demo's adapter was lost and came back");
    assert!(!before.1.is_empty(), "the demo has troubles");
    let ids: Vec<u64> = before.2.iter().map(|e| e.0).collect();
    w.update_model(|m, cx| m.open_events(cx));
    w.click_at("events-clear-all");
    w.click_at("confirm-ok");
    w.wait(|m| m.events.iter().filter(|e| ids.contains(&e.id)).all(|e| e.hidden));
    w.update_model(|m, cx| m.open_logs(false, cx));
    let hash = w.read(|m| m.torrents_of(Kind::Air)[0].info_hash.clone());
    w.update_model(|m, cx| {
        m.set_mode(Kind::Air, cx);
        m.open_details(Some(hash.clone()), Some(DetailsTab::Journal), cx);
    });
    let mine = w.read(|m| journal_shown(m, &hash));
    w.click_at("journal-clear-all");
    w.click_at("confirm-ok");
    w.wait(|m| journal_shown(m, &hash).iter().all(|k| !mine.contains(k)));
    let after = w.read(counted);
    assert_eq!(after.0, before.0);
    assert_eq!(after.1, before.1);
    assert!(before.2.iter().all(|e| after.2.contains(e)), "no event left the journal");
}

/// Over a sign only its own label shows, under it and clear of the column's tip.
#[gpui_kit::test]
fn a_marks_label_stands_alone_under_its_sign(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    w.update_model(|m, cx| m.set_mode(Kind::Air, cx));
    let mark = w.bounds("hero-ev-0");
    // Just below the signs: the column's tip.
    let below = gpui_kit::point(mark.center().x, mark.bottom() + px(6.));
    w.cx.simulate_mouse_move(below, None, Modifiers::none());
    assert!(w.drawn("hero-tip") && !w.drawn("hero-ev-label"));
    w.cx.simulate_mouse_move(mark.center(), None, Modifiers::none());
    w.frames(2);
    assert!(!w.drawn("hero-tip"));
    assert!(w.bounds("hero-ev-label").top() >= mark.bottom());
    // In a window too narrow for it beside the sign the label moves, never past an edge. (In a low
    // one the tiles fold and have no signs.)
    w.cx.simulate_resize(gpui_kit::size(px(960.), px(720.)));
    w.frames(3);
    for id in ["hero-ev-0", "hero-ev-1", "hero-ev-2", "hero-ev-3", "hero-ev-4"] {
        let at = w.bounds(id).center();
        w.cx.simulate_mouse_move(at, None, Modifiers::none());
        w.frames(2);
        let label = w.bounds("hero-ev-label");
        assert!(
            label.left() >= px(0.) && label.right() <= px(960.),
            "{id}: {label:?}"
        );
    }
}

/// ▲ is about the adapter: with a torrent of Air selected its journal tells of the loss; with
/// none selected the window's event journal opens at it, whatever was typed in its search.
#[gpui_kit::test]
fn the_adapters_mark_opens_a_journal_that_has_it(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    w.update_model(|m, cx| m.set_mode(Kind::Air, cx));
    let lost = w.event(EventKind::AdapterLost);
    let old = w.read(|m| {
        m.torrents_of(Kind::Air)
            .iter()
            .find(|t| t.added_unix < lost.at_unix)
            .map(|t| t.info_hash.clone())
            .expect("Air had torrents then")
    });

    let h = old.clone();
    w.update_model(|m, cx| m.open_details(Some(h), None, cx));
    let e = lost.clone();
    w.update_model(|m, cx| m.show_event(&e, cx));
    assert_eq!(w.read(|m| m.panel_tab), DetailsTab::Journal);
    assert!(w.drawn("journal-lit"));
    assert!(!w.read(|m| m.logs_open));

    w.update_model(|m, cx| m.select(None, cx));
    w.click_mark(|w| w.drawn("events-lit"));
    assert!(w.read(|m| m.logs_open));
    assert!(w.read(|m| m.events_focus.is_none()), "taken once");
    // Opened again from the menu: nothing is lit.
    w.update_model(|m, cx| m.open_logs(false, cx));
    w.settle();
    w.update_model(|m, cx| m.open_events(cx));
    assert!(!w.drawn("events-lit"));
}

/// Classic without a torrent: the pane shows the ways to add one, and what each button opens.
#[gpui_kit::test]
fn the_empty_classic_pane_offers_the_ways_to_add_a_torrent(cx: &mut TestAppContext) {
    let mut w = open_with(
        cx,
        Look::Classic,
        Scenario::Empty,
        split(air_on()),
        StartOptions::default(),
    );
    w.update_model(|m, cx| m.set_mode(Kind::Intake, cx));
    let pane = w.bounds("cl-ways");
    for id in ["cl-way-drop", "cl-way-link", "cl-way-search", "cl-way-rss"] {
        let b = w.bounds(id);
        assert!(
            b.top() >= pane.top() && b.bottom() <= pane.bottom(),
            "{id} {b:?} fits the pane {pane:?}"
        );
    }
    w.click_at("cl-way-link-go");
    assert!(w.read(|m| m.gate.as_ref().is_some_and(|g| g.source.is_none())), "«Добавить по ссылке…»");
    w.update_model(|m, cx| m.open_links(None, cx));
    w.click_at("cl-way-search-go");
    assert!(w.read(|m| m.search_open), "«Открыть Поиск»");
    w.update_model(|m, cx| m.open_search(false, cx));
    w.click_at("cl-way-rss-go");
    assert!(w.read(|m| m.rss_open), "«Открыть RSS»");
    w.update_model(|m, cx| m.open_rss(false, cx));
    // Air takes no search results or feeds: it offers a torrent of the user's own files.
    w.update_model(|m, cx| m.set_mode(Kind::Air, cx));
    assert!(!w.drawn("cl-way-search") && !w.drawn("cl-way-rss"));
    w.click_at("cl-way-create-go");
    assert!(w.read(|m| m.create_open), "«Создать торрент…»");
}

/// With torrents in the list the pane is the details, not the hints.
#[gpui_kit::test]
fn the_hints_go_once_there_is_a_torrent(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Classic);
    w.update_model(|m, cx| m.set_mode(Kind::Intake, cx));
    assert!(!w.drawn("cl-ways"));
}

/// Toasts: Classic's at the bottom left over the filter sidebar, Tablo's at the right.
#[gpui_kit::test]
fn classic_toasts_stand_at_the_left_and_tablos_at_the_right(cx: &mut TestAppContext) {
    for look in [Look::Classic, Look::Tablo] {
        let mut w = open(cx, look);
        w.update_model(|m, cx| {
            m.toast("A note", ToastTone::Info, Some(0), None, cx);
        });
        w.frames(3);
        let b = w.bounds("toast");
        let vp = w.cx.update(|window, _| window.viewport_size());
        assert!(b.bottom() < vp.height && b.top() > vp.height / 2., "{look:?}: {b:?}");
        match look {
            // The sidebar's width out of the box.
            Look::Classic => assert!(
                b.left() > px(0.) && b.right() <= px(crate::layout::SIDE_W),
                "inside the sidebar: {b:?}"
            ),
            Look::Tablo => assert!(b.left() > vp.width / 3., "at the right: {b:?}"),
        }
    }
}

/// «Контур» and «Спокойно»: the awards and Statistics are drawn in flat colours.
#[test]
fn awards_and_statistics_have_no_gradients() {
    let views = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/views");
    for dir in ["achievements", "stats"] {
        let mut seen = 0;
        for f in std::fs::read_dir(views.join(dir)).unwrap() {
            let f = f.unwrap().path();
            if f.extension().is_some_and(|e| e == "rs") {
                let text = std::fs::read_to_string(&f).unwrap();
                assert!(!text.contains("linear_gradient("), "{}", f.display());
                seen += 1;
            }
        }
        assert!(seen > 0, "{dir} moved");
    }
}

/// Settings → General: «Подтверждения» holds the three questions, «Окно» the title's speeds and
/// the lock. The words of one group bring its rows and not the other's.
#[gpui_kit::test]
fn confirmations_and_the_window_are_two_groups(cx: &mut TestAppContext) {
    const ASK: [&str; 3] = ["set-confirm-remove", "set-confirm-exit", "set-confirm-recheck"];
    let mut w = open(cx, Look::Tablo);
    w.update_model(|m, cx| m.open_settings(true, None, cx));
    let ru = crate::i18n::lang() == crate::i18n::Lang::Ru;
    let find = w.find(&["Find a setting", "Найти настройку"]);
    w.click(&find);
    w.type_text(if ru { "переспрашивает" } else { "before it acts" });
    for id in ASK {
        assert!(w.drawn(id), "{id} is a confirmation");
    }
    assert!(!w.drawn("set-speed-title"), "the title's speeds are not");
    assert!(!w.drawn("set-lock-row"), "nor is the lock");
    let mac = cfg!(target_os = "macos");
    let title = match (ru, mac) {
        (true, false) => "скорость в заголовке",
        (false, false) => "speeds title bar",
        (true, true) => "скорость в строке меню",
        (false, true) => "speeds menu bar",
    };
    let lock = if ru { "запереть паролем" } else { "lock password" };
    for (typed, row, is) in [
        (title, "set-speed-title", "the title's speeds"),
        (lock, "set-lock-row", "the lock"),
    ] {
        w.keys("ctrl-a");
        w.type_text(typed);
        assert!(w.drawn(row), "«Окно» has {is}");
        for id in ASK {
            assert!(!w.drawn(id), "{id} is not about the window");
        }
    }
}
