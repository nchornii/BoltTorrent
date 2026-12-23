//! Round 21: the details of a torrent. Own share limits wait for their value, the boxes of
//! Options follow the torrent, what was removed comes back with «Undo».

use futures::executor::block_on;
use gpui_kit::{AppContext as _, Modifiers, TestAppContext, point, px};

use super::{Win, open, open_on, open_with};
use crate::{
    api::{
        Kind, LimitChoice, SeedLimits, ShareAction, Torrent,
        demo::{DemoBackend, DemoOptions, Scenario},
    },
    i18n::Lang,
    model::{AppModel, DetailsTab, PaneTab, StartOptions},
    prefs::{Look, Prefs},
};

/// The torrent as the engine has it now, once the window has it too.
fn engine(w: &mut Win, hash: &str) -> Torrent {
    w.settle();
    let b = w.read(|m| m.backend());
    let snap = block_on(b.snapshot()).unwrap();
    let t = snap
        .torrents
        .iter()
        .find(|t| t.info_hash == hash)
        .expect("the torrent is in the list")
        .clone();
    let set = |t: &Torrent| {
        let limits = (t.up_limit_kib, t.down_limit_kib, t.peer_limit);
        (t.share, limits, t.display_name.clone(), t.category.clone(), t.tags.clone())
    };
    w.tick_until("the window follows the engine", |w| {
        w.read(|m| m.torrent(hash).map(set)) == Some(set(&t))
    });
    w.frames(1);
    t
}

/// Opens Classic's pane on `tab` for the first torrent that is `like` this.
pub(super) fn pane(w: &mut Win, tab: PaneTab, like: impl Fn(&Torrent) -> bool) -> Torrent {
    let t = w.read(|m| {
        let s = m.snap.as_ref().unwrap();
        s.torrents.iter().find(|t| like(t)).unwrap().clone()
    });
    let (h, kind) = (t.info_hash.clone(), t.kind);
    w.update_model(|m, cx| {
        m.set_mode(kind, cx);
        m.select(Some(h), cx);
        m.pane_tab = tab;
        cx.notify();
    });
    w.frames(2);
    t
}

/// Opens Tablo's details (the column on the right, as high as the window) on `tab`.
pub(super) fn column(w: &mut Win, tab: DetailsTab, like: impl Fn(&Torrent) -> bool) -> Torrent {
    let t = w.read(|m| {
        let s = m.snap.as_ref().unwrap();
        s.torrents.iter().find(|t| like(t)).unwrap().clone()
    });
    let (h, kind) = (t.info_hash.clone(), t.kind);
    w.update_model(|m, cx| {
        m.set_mode(kind, cx);
        m.open_details(Some(h), Some(tab), cx);
    });
    w.frames(2);
    t
}

/// A complete download whose files are gone offers to download them again, asks once more with
/// the folder and the size, and only then does it. A mismatch of Air's files offers no such thing.
#[gpui_kit::test]
fn files_that_are_gone_download_again_only_when_told(cx: &mut TestAppContext) {
    use crate::api::StateName;
    for look in [Look::Tablo, Look::Classic] {
        let mut w = open_with(cx, look, Scenario::Found, Prefs::default(), StartOptions::default());
        let gone = |t: &Torrent| t.error.as_deref().is_some_and(crate::present::files_gone);
        let t = match look {
            Look::Tablo => column(&mut w, DetailsTab::Overview, gone),
            _ => pane(&mut w, PaneTab::General, gone),
        };
        w.click_at("mend-again");
        let (about, text) = w.read(|m| {
            let c = m.win.confirm.as_ref().expect("it asks first");
            (c.about.clone(), c.text.clone())
        });
        assert!(about.as_ref() == Some(&t.name) && text.contains(&t.folder), "{about:?} {text}");
        assert_eq!(engine(&mut w, &t.info_hash).state, StateName::Error);
        w.keys("escape");
        assert_eq!(engine(&mut w, &t.info_hash).state, StateName::Error, "no is no");
        w.click_at("mend-again");
        w.keys("enter");
        assert_eq!(engine(&mut w, &t.info_hash).state, StateName::Downloading);
        let air = |t: &Torrent| t.state == StateName::Error && t.kind == Kind::Air;
        match look {
            Look::Tablo => column(&mut w, DetailsTab::Overview, air),
            _ => pane(&mut w, PaneTab::General, air),
        };
        assert!(w.drawn("mend-check") && !w.drawn("mend-again"));
    }
}

fn seeded_download(t: &Torrent) -> bool {
    t.kind == Kind::Intake && t.finished && t.uploaded_bytes > 0 && t.seeding_secs > 600
}

/// Pressing «Own» sends nothing: the torrent may be past the starting value, and the action at
/// the limits may be its removal. The button then names the removal, and only it or Enter
/// confirm one; any other value applies on leaving the box too.
#[gpui_kit::test]
fn an_own_share_limit_waits_for_its_value(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    w.cx.update(|window, _| window.activate_window());
    let t = column(&mut w, DetailsTab::Options, seeded_download);
    let h = t.info_hash.clone();
    let start = SeedLimits {
        ratio: LimitChoice::Unlimited,
        seed_time_mins: LimitChoice::Global,
        inactive_mins: LimitChoice::Unlimited,
        action: Some(ShareAction::RemoveWithFiles),
    };
    let set = |w: &mut Win, l: SeedLimits| {
        let b = w.read(|m| m.backend());
        block_on(b.set_share_limits(&h, l)).unwrap();
        engine(w, &h);
    };
    set(&mut w, start);
    w.scroll_to("to-share-time-own");
    w.click_at("to-share-time-own");
    w.frames(2);
    assert_eq!(engine(&mut w, &h).share, start, "only the box opened");
    assert!(w.drawn("to-share-time-apply"));

    // A value the torrent is past: leaving the box does not remove it.
    w.type_text("5");
    w.frames(1);
    assert!(w.drawn("to-share-time-soon"), "what follows is said");
    w.click_at("to-share-ratio-label");
    w.frames(2);
    assert_eq!(engine(&mut w, &h).share, start, "left, not confirmed");
    w.scroll_to("to-share-time-apply");
    w.click_at("to-share-time-apply");
    w.frames(2);
    let own = SeedLimits {
        seed_time_mins: LimitChoice::Own(5),
        ..start
    };
    assert_eq!(engine(&mut w, &h).share, own, "the button confirms it");
    assert!(!w.drawn("to-share-time-apply"));

    // «General» while the box is open changes nothing either.
    set(&mut w, start);
    w.click_at("to-share-time-own");
    w.type_text("7");
    w.click_at("to-share-time-general");
    w.frames(2);
    assert_eq!(engine(&mut w, &h).share, start);
    assert!(!w.drawn("to-share-time-apply"));

    // Stopping is not removing: leaving the box applies it, Esc does not.
    let stop = SeedLimits {
        action: Some(ShareAction::Stop),
        ..start
    };
    set(&mut w, stop);
    w.click_at("to-share-time-own");
    w.click_at("to-share-ratio-label");
    w.frames(2);
    assert_eq!(engine(&mut w, &h).share, stop, "nothing was typed");
    w.click_at("to-share-time-general");
    w.click_at("to-share-time-own");
    w.type_text("9");
    w.keys("escape");
    w.frames(2);
    assert_eq!(engine(&mut w, &h).share, stop, "Esc applies nothing");
    w.click_at("to-share-time-general");
    w.click_at("to-share-time-own");
    w.type_text("8");
    w.click_at("to-share-ratio-label");
    w.frames(2);
    assert_eq!(
        engine(&mut w, &h).share.seed_time_mins,
        LimitChoice::Own(8),
        "leaving the box applies what was typed"
    );
}

/// Save sends what was changed here and keeps what changed elsewhere; untouched boxes follow.
#[gpui_kit::test]
fn the_boxes_of_options_follow_the_torrent(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Classic);
    let t = pane(&mut w, PaneTab::Options, seeded_download);
    let h = t.info_hash.clone();
    let b = w.read(|m| m.backend());
    block_on(b.set_torrent_meta(&h, None, None, vec!["one".into()])).unwrap();
    engine(&mut w, &h);
    let tags = w.find(&["e.g. linux, iso", "например, linux, iso"]);
    assert_eq!(tags.value(&mut w.cx), "one");

    let name = w.find(&[t.original_name.as_str()]);
    w.click(&name);
    w.type_text("Mine");
    // The edit window, a rule or the Web UI changes the rest meanwhile.
    block_on(b.set_torrent_meta(&h, None, None, vec!["one".into(), "two".into()])).unwrap();
    block_on(b.set_torrent_limits(&h, Some(70), None, None)).unwrap();
    engine(&mut w, &h);
    assert_eq!(tags.value(&mut w.cx), "one, two");
    assert_eq!(name.value(&mut w.cx), "Mine", "what is being typed stays");
    w.keys("enter");
    w.frames(2);
    let now = engine(&mut w, &h);
    assert_eq!(now.display_name.as_deref(), Some("Mine"));
    assert_eq!(now.tags, ["one", "two"]);
    assert_eq!(now.up_limit_kib, Some(70));
    assert!(!w.drawn("to-save"), "nothing is left to save");

    // The torrent's own name is no name of its own, and blanks are no change.
    w.click(&name);
    w.keys("ctrl-a");
    let own = format!("{} ", t.original_name);
    w.type_text(&own);
    w.keys("enter");
    w.frames(2);
    assert_eq!(engine(&mut w, &h).display_name, None);
    assert!(!w.drawn("to-save"));
}

/// Air never waits in a queue, so it is not offered to jump one.
#[gpui_kit::test]
fn force_start_is_offered_to_downloads_only(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Classic);
    pane(&mut w, PaneTab::Options, |t| t.kind == Kind::Intake);
    assert!(w.drawn("to-force"));
    pane(&mut w, PaneTab::Options, |t| t.kind == Kind::Air);
    assert!(!w.drawn("to-force"));
}

/// A tracker goes by its address: a double click takes one, and «Undo» puts it in its place.
#[gpui_kit::test]
fn a_removed_tracker_comes_back(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    let h = w.read(|m| {
        let s = m.snap.as_ref().unwrap();
        s.torrents
            .iter()
            .find(|t| t.trackers.len() > 2)
            .unwrap()
            .info_hash
            .clone()
    });
    let hash = h.clone();
    w.update_model(|m, cx| m.open_details(Some(hash), Some(DetailsTab::Trackers), cx));
    w.frames(2);
    let b = w.read(|m| m.backend());
    let before = block_on(b.trackers(&h)).unwrap();
    w.scroll_to("dt-url-rm-0");
    let at = w.cx.debug_bounds("dt-url-rm-0").unwrap().center();
    for n in [1, 2] {
        w.cx.simulate_event(gpui_kit::MouseDownEvent {
            button: gpui_kit::MouseButton::Left,
            position: at,
            modifiers: Modifiers::none(),
            click_count: n,
            first_mouse: false,
        });
        w.cx.simulate_event(gpui_kit::MouseUpEvent {
            button: gpui_kit::MouseButton::Left,
            position: at,
            modifiers: Modifiers::none(),
            click_count: n,
        });
        w.frames(2);
    }
    assert_eq!(block_on(b.trackers(&h)).unwrap(), before[1..], "one went");
    let undo = w.read(|m| m.toasts.iter().find(|t| t.action.is_some()).map(|t| t.id));
    w.update_model(|m, cx| m.run_toast_action(undo.expect("a toast offers it back"), cx));
    w.frames(2);
    assert_eq!(block_on(b.trackers(&h)).unwrap(), before, "in its place");
    // From the list as it was drawn before: gone, and nothing else in its place.
    block_on(b.remove_tracker(&h, before[0].id)).unwrap();
    assert!(block_on(b.remove_tracker(&h, before[0].id)).is_err());
    assert_eq!(block_on(b.trackers(&h)).unwrap(), before[1..]);
    w.cx.simulate_mouse_move(point(px(5.), px(5.)), None, Modifiers::none());
}

/// Two HTTP sources removed one after the other both go, and one comes back.
#[gpui_kit::test]
fn removed_http_sources_do_not_return_by_themselves(cx: &mut TestAppContext) {
    use crate::api::HttpSource;
    let mut w = open(cx, Look::Classic);
    let t = pane(&mut w, PaneTab::Sources, |t| t.kind == Kind::Intake);
    let b = w.read(|m| m.backend());
    let all: Vec<HttpSource> = ["http://a.example/", "http://b.example/", "http://c.example/"]
        .map(HttpSource::web)
        .to_vec();
    block_on(b.set_web_seeds(&t.info_hash, all.clone())).unwrap();
    pane(&mut w, PaneTab::Peers, |x| x.info_hash == t.info_hash);
    pane(&mut w, PaneTab::Sources, |x| x.info_hash == t.info_hash);
    w.click_at("dt-src-rm-0");
    w.frames(2);
    w.click_at("dt-src-rm-0");
    w.frames(2);
    assert_eq!(block_on(b.web_seeds(&t.info_hash)).unwrap(), all[2..]);
    let undo = w.read(|m| m.toasts.last().unwrap().id);
    w.update_model(|m, cx| m.run_toast_action(undo, cx));
    w.frames(2);
    assert_eq!(block_on(b.web_seeds(&t.info_hash)).unwrap(), all[1..]);
}

/// The addresses typed for one torrent are not offered to the next one.
#[gpui_kit::test]
fn the_tracker_box_empties_for_another_torrent(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    let a = column(&mut w, DetailsTab::Trackers, |t| t.kind == Kind::Intake);
    w.scroll_to("dt-new-trackers");
    w.click_at("dt-new-trackers");
    w.frames(1);
    let boxed = w.find(&["udp://tracker.example.org:1337/announce"]);
    // The caret is in it already.
    w.type_text("udp://x.example:1/announce");
    assert!(boxed.value(&mut w.cx).contains("x.example"));
    column(&mut w, DetailsTab::Trackers, |t| {
        t.kind == Kind::Intake && t.info_hash != a.info_hash
    });
    assert!(w.drawn("dt-new-trackers"), "the box is closed for another torrent");
    assert_eq!(boxed.value(&mut w.cx), "");
}

/// Issue #51: among all the known peers one that dropped off says when it is called back.
#[gpui_kit::test]
fn a_peer_that_dropped_off_says_when_it_is_called_back(cx: &mut TestAppContext) {
    for look in [Look::Classic, Look::Tablo] {
        let mut w = open(cx, look);
        let b = w.read(|m| m.backend());
        // Few enough to be seen without scrolling.
        let waits = |t: &Torrent| {
            let peers = block_on(b.peers(&t.info_hash)).unwrap_or_default();
            peers.len() < 9 && peers.iter().any(|p| p.reconnect_in.is_some())
        };
        let (all, call) = match look {
            Look::Classic => {
                pane(&mut w, PaneTab::Peers, waits);
                ("pane-peers-all", "pane-call-")
            }
            _ => {
                column(&mut w, DetailsTab::Peers, waits);
                ("panel-peers-all", "panel-call-")
            }
        };
        let said = |w: &mut Win| (0..9).any(|i| w.drawn(format!("{call}{i}").leak()));
        w.tick_until("the peers are drawn", |w| w.drawn(all));
        assert!(!said(&mut w), "{look:?}: only those connected");
        w.click_at(all);
        w.frames(1);
        assert!(said(&mut w), "{look:?}");
    }
}

/// The peers are asked for again and again only while the pane is seen: not folded, not under
/// Statistics, not with the window in the tray. Unfolded, they load at once.
#[gpui_kit::test]
fn unseen_details_ask_for_nothing(cx: &mut TestAppContext) {
    use std::sync::{Arc, atomic::Ordering};
    let demo = Arc::new(DemoBackend::without_clock(DemoOptions::default()));
    let (prefs, start) = (Prefs::default(), StartOptions::default());
    let mut w = open_on(cx, Look::Classic, demo.clone(), prefs, start);
    pane(&mut w, PaneTab::Peers, |t| t.peers_connected > 0);
    let asked = |w: &mut Win| {
        let n = || demo.peers_asked.load(Ordering::Relaxed);
        let before = n();
        for _ in 0..5 {
            w.cx.executor().advance_clock(std::time::Duration::from_millis(1600));
            w.frames(1);
        }
        n() - before
    };
    assert!(asked(&mut w) >= 4, "seen: they refresh");
    type Set = fn(&mut AppModel, bool, &mut gpui_kit::Context<AppModel>);
    let hide: [(&str, Set); 3] = [
        ("folded", |m, on, cx| m.fold_pane(on, cx)),
        ("Statistics", |m, on, cx| if on { m.open_stats(cx) } else { m.close_stats(cx) }),
        ("tray", |m, on, cx| m.set_shown(!on, cx)),
    ];
    for (what, set) in hide {
        w.update_model(|m, cx| set(m, true, cx));
        w.frames(2);
        assert_eq!(asked(&mut w), 0, "{what}");
        let n = demo.peers_asked.load(std::sync::atomic::Ordering::Relaxed);
        w.update_model(|m, cx| set(m, false, cx));
        w.frames(2);
        let now = demo.peers_asked.load(std::sync::atomic::Ordering::Relaxed);
        assert!(now > n || what == "tray", "{what}: back at once");
        assert!(asked(&mut w) >= 4, "{what}: back");
    }
}

/// An award earned while the window is in the tray is greeted when it is back.
#[gpui_kit::test]
fn an_award_waits_for_the_window(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    let list = block_on(w.read(|m| m.backend()).achievements()).unwrap();
    let mut one = list.iter().find(|a| a.earned()).expect("an earned award").clone();
    (one.seen, one.past) = (false, false);
    w.update_model(|m, cx| {
        m.achievements_shown.clear();
        m.toasts.clear();
        m.set_shown(false, cx);
        m.set_achievements(vec![one.clone()], cx);
    });
    w.frames(1);
    assert_eq!(w.read(|m| m.toasts.len()), 0, "nobody would see it");
    w.update_model(|m, cx| m.set_shown(true, cx));
    w.frames(1);
    assert_eq!(w.read(|m| m.toasts.iter().filter(|t| t.awards == [one.award]).count()), 1);
    // And only once.
    w.update_model(|m, cx| {
        m.set_shown(false, cx);
        m.set_shown(true, cx);
    });
    assert_eq!(w.read(|m| m.toasts.iter().filter(|t| t.awards == [one.award]).count()), 1);
}

/// The demo's private torrents carry a comment: the page of their release on the tracker.
const LINK: &str = "https://bt.example.org/forum/viewtopic.php?t=6512340";
const COMMENT: &str = "https://bt.example.org/forum/viewtopic.php?t=6512340\n\
                       The description, screenshots and talk are there.";

fn private(t: &Torrent) -> bool {
    t.trackers.iter().any(|x| x.host.ends_with("example.org"))
}

/// Issue #7, once the comment is in sight: a click on its link opens the page, the right
/// button's menu opens it too and copies the link or the whole comment, Esc closes it.
fn the_comment_works(w: &mut Win) {
    use gpui_kit::MouseButton;
    w.tick_until("the comment is drawn", |w| w.drawn("comment-text"));
    // In the middle of the window, or as near as the page goes: it is near its end.
    let vp = w.cx.update(|window, _| window.viewport_size());
    let mut last = None;
    for _ in 0..60 {
        let b = w.cx.debug_bounds("comment-text").unwrap();
        let low = b.bottom() + px(10.) > vp.height - px(110.);
        if !low && b.top() >= px(120.) || last == Some(b.top()) {
            break;
        }
        last = Some(b.top());
        w.cx.simulate_event(gpui_kit::ScrollEvent {
            position: point(b.center().x, vp.height / 2.),
            delta: gpui_kit::ScrollDelta::Pixels(point(px(0.), px(if low { -80. } else { 60. }))),
            modifiers: Modifiers::none(),
            touch_phase: gpui_kit::TouchPhase::Moved,
            source: gpui_kit::ScrollSource::Pointer,
        });
        w.settle();
    }
    let b = w.cx.debug_bounds("comment-text").unwrap();
    // On the link: the comment's first line starts with it.
    let on = b.origin + point(px(14.), px(6.));
    // The test platform keeps the last address opened: a mark of none.
    let none = |w: &mut Win| w.cx.update(|_, cx| cx.open_url("none:"));
    none(w);
    w.cx.simulate_click(on, Modifiers::none());
    w.settle();
    assert_eq!(w.cx.opened_url().as_deref(), Some(LINK), "a click opens it");
    // A press that moves away selects; it opens nothing.
    none(w);
    w.cx.simulate_mouse_down(on, MouseButton::Left, Modifiers::none());
    w.cx.simulate_mouse_move(on + point(px(60.), px(0.)), Some(MouseButton::Left), Modifiers::none());
    w.cx.simulate_mouse_up(on + point(px(60.), px(0.)), MouseButton::Left, Modifiers::none());
    w.settle();
    assert_eq!(w.cx.opened_url().as_deref(), Some("none:"), "a drag is no click");

    let menu = |w: &mut Win| {
        w.cx.simulate_mouse_down(on, MouseButton::Right, Modifiers::none());
        w.cx.simulate_mouse_up(on, MouseButton::Right, Modifiers::none());
        w.settle();
    };
    menu(w);
    for item in ["comment-menu-open", "comment-menu-link", "comment-menu-copy"] {
        assert!(w.drawn(item), "{item} is in the menu");
    }
    w.click_at("comment-menu-link");
    assert_eq!(w.clipboard().as_deref(), Some(LINK));
    assert!(!w.drawn("comment-menu-copy"), "the menu went");
    w.clip("something else");
    menu(w);
    w.click_at("comment-menu-copy");
    assert_eq!(w.clipboard().as_deref(), Some(COMMENT), "the whole comment");
    menu(w);
    none(w);
    w.click_at("comment-menu-open");
    assert_eq!(w.cx.opened_url().as_deref(), Some(LINK));
    menu(w);
    w.keys("escape");
    assert!(!w.drawn("comment-menu-copy"), "Esc closes the menu");
    // On the words under the link the menu only copies, and a click opens nothing.
    let off = point(b.left() + px(14.), b.bottom() - px(6.));
    none(w);
    w.cx.simulate_click(off, Modifiers::none());
    w.settle();
    assert_eq!(w.cx.opened_url().as_deref(), Some("none:"));
    w.cx.simulate_mouse_down(off, MouseButton::Right, Modifiers::none());
    w.settle();
    assert!(w.drawn("comment-menu-copy") && !w.drawn("comment-menu-open"));
    w.keys("escape");
}

#[gpui_kit::test]
fn the_comment_of_a_torrent_in_classics_pane(cx: &mut TestAppContext) {
    let mut prefs = Prefs::default();
    // The right dock is as high as the window: the comment is in sight without scrolling.
    prefs.layout.classic.pane = crate::layout::PaneDock::Right;
    let demo = std::sync::Arc::new(DemoBackend::without_clock(DemoOptions::default()));
    let mut w = open_on(cx, Look::Classic, demo, prefs, StartOptions::default());
    pane(&mut w, PaneTab::General, private);
    the_comment_works(&mut w);
}

#[gpui_kit::test]
fn the_comment_of_a_torrent_in_tablos_panel(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    column(&mut w, DetailsTab::Overview, private);
    the_comment_works(&mut w);
}

fn lessons(t: &Torrent) -> bool {
    t.name.starts_with("Kdenlive")
}

/// Issue #8: a name in Classic's header orders the files by it, a second click turns the order
/// round, another name starts from its own end; the order is kept in the layout.
#[gpui_kit::test]
fn classics_header_orders_the_files(cx: &mut TestAppContext) {
    use crate::layout::{FileKey, FileOrder};
    let mut w = open(cx, Look::Classic);
    pane(&mut w, PaneTab::Files, lessons);
    w.tick_until("the header is drawn", |w| w.drawn("ft-th-Size"));
    assert!(w.drawn("ft-th-Priority") && w.drawn("ft-th-Left"), "a download's columns");
    let kept = |w: &mut Win| w.read(|m| m.prefs.layout.files);
    let order = |by, turned| FileOrder { by, turned };
    assert_eq!(kept(&mut w), FileOrder::default());
    w.click_at("ft-th-Size");
    assert_eq!(kept(&mut w), order(FileKey::Size, false), "the biggest first");
    w.click_at("ft-th-Size");
    assert_eq!(kept(&mut w), order(FileKey::Size, true));
    w.click_at("ft-th-Left");
    assert_eq!(kept(&mut w), order(FileKey::Left, false));
    w.click_at("ft-th-Name");
    assert_eq!(kept(&mut w), FileOrder::default(), "the names from A");
    // Scrolled down the list, the header stays at the top of the pane, and still orders.
    let before = w.cx.debug_bounds("ft-th-Name").unwrap();
    for _ in 0..4 {
        w.cx.simulate_event(gpui_kit::ScrollEvent {
            position: point(before.center().x, before.bottom() + px(40.)),
            delta: gpui_kit::ScrollDelta::Pixels(point(px(0.), px(-80.))),
            modifiers: Modifiers::none(),
            touch_phase: gpui_kit::TouchPhase::Moved,
            source: gpui_kit::ScrollSource::Pointer,
        });
        w.settle();
    }
    w.frames(2);
    // The header over the lines went up out of the pane: the one drawn last is the pinned one,
    // at the pane's top, under its tabs.
    // It rose by what stood above it (the hint and the filter, about 90 px), not by all the
    // pane scrolled (some 170 px): scrolled with the lines it would stand above the pane, under
    // the torrents' table.
    let pinned = w.cx.debug_bounds("ft-th-Name").unwrap();
    assert!(pinned.top() < before.top(), "the lines scrolled: {before:?} → {pinned:?}");
    assert!(before.top() - pinned.top() < px(120.), "{before:?} → {pinned:?}");
    w.click_at("ft-th-Size");
    assert_eq!(kept(&mut w), order(FileKey::Size, false), "the pinned header orders");
    // A seed's files have no priority and nothing left: no such columns.
    pane(&mut w, PaneTab::Files, |t| t.kind == Kind::Air && t.name.starts_with("Blender"));
    w.tick_until("the seed's header is drawn", |w| w.drawn("ft-th-Size"));
    assert!(!w.drawn("ft-th-Priority") && !w.drawn("ft-th-Left"));
}

fn checking(t: &Torrent) -> bool {
    t.state == crate::api::StateName::Checking
}

/// Issue #9: the check of the files starts again at the first file (in sight at the top of the
/// list); the files the engine says are being read, and the ones drawn with the «checking» mark.
fn checked_from_the_start(w: &mut Win) -> String {
    let hash = w.read(|m| {
        let s = m.snap.as_ref().unwrap();
        s.torrents.iter().find(|t| checking(t)).unwrap().info_hash.clone()
    });
    block_on(w.read(|m| m.backend()).recheck(&hash)).unwrap();
    w.settle();
    hash
}

fn check_marks(w: &mut Win, hash: &str) -> (Vec<u32>, Vec<u32>) {
    use crate::api::FileCheck;
    let rows = block_on(w.read(|m| m.backend()).files(hash)).unwrap();
    let reading: Vec<u32> = rows
        .iter()
        .filter(|r| matches!(r.check, Some(FileCheck::Reading { .. })))
        .map(|r| r.index)
        .collect();
    let drawn: Vec<u32> = rows
        .iter()
        .map(|r| r.index)
        .filter(|i| {
            let sel: &'static str = Box::leak(format!("ft-checking-{i}").into_boxed_str());
            w.cx.debug_bounds(sel).is_some()
        })
        .collect();
    (reading, drawn)
}

/// Issue #9 in Tablo: while a torrent's files are checked, the file being read carries the
/// «checking» mark, and no other file does.
#[gpui_kit::test]
fn tablo_marks_the_file_being_checked(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    let hash = checked_from_the_start(&mut w);
    column(&mut w, DetailsTab::Files, checking);
    w.tick_until("the file being checked is marked", |w| {
        let (reading, drawn) = check_marks(w, &hash);
        reading == [0] && drawn == reading
    });
}

/// Issue #9 in Classic: the same mark in the Files tab, and General names the file being read
/// under the bars.
#[gpui_kit::test]
fn classic_marks_the_file_being_checked(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Classic);
    let hash = checked_from_the_start(&mut w);
    pane(&mut w, PaneTab::Files, checking);
    w.tick_until("the file being checked is marked", |w| {
        let (reading, drawn) = check_marks(w, &hash);
        reading == [0] && drawn == reading
    });
    pane(&mut w, PaneTab::General, checking);
    w.tick_until("General names the file", |w| w.drawn("pane-check-file"));
}

fn full_check(t: &Torrent) -> bool {
    checking(t) && t.check.as_ref().is_some_and(|c| c.phase == crate::api::CheckPhase::Full)
}

fn waits_for_check(t: &Torrent) -> bool {
    t.check_waits()
}

fn check_paused(t: &Torrent) -> bool {
    crate::present::check_paused(t)
}

/// `--scenario checks` (a check waiting, one full, one quick, one paused midway) in `look` and
/// `lang` (the demo names the downloads and their files in it), the window `width` wide.
fn checks(cx: &mut TestAppContext, look: Look, lang: Lang, width: f32) -> Win {
    crate::i18n::set_lang(lang);
    let mut w = open_with(cx, look, Scenario::Checks, Prefs::default(), StartOptions::default());
    w.cx.simulate_resize(gpui_kit::size(px(width), px(1000.)));
    w.frames(2);
    w
}

pub(super) fn bounds(w: &mut Win, selector: String) -> Option<gpui_kit::Bounds<gpui_kit::Pixels>> {
    let selector: &'static str = Box::leak(selector.into_boxed_str());
    w.settle();
    w.cx.debug_bounds(selector)
}

/// Issue #9 in Tablo, in both languages, narrow and wide: the line of the file being read ends
/// with its «checking» mark and percent in the room of the size and the bar, so nothing covers
/// its name, and in a narrow column the name is cut no shorter than its neighbours'.
#[gpui_kit::test]
fn tablo_keeps_the_name_of_the_file_being_read(cx: &mut TestAppContext) {
    use crate::api::FileCheck;
    let _lang = crate::i18n::TEST_LOCK.lock();
    for (lang, width) in [(Lang::Ru, 960.), (Lang::En, 960.), (Lang::Ru, 1480.)] {
        let at = format!("{lang:?}, {width} wide");
        let mut w = checks(cx, Look::Tablo, lang, width);
        let t = column(&mut w, DetailsTab::Files, full_check);
        let rows = block_on(w.read(|m| m.backend()).files(&t.info_hash)).unwrap();
        let read = rows
            .iter()
            .find(|r| matches!(r.check, Some(FileCheck::Reading { .. })))
            .expect("the check reads a file");
        let i = read.index;
        w.tick_until("the file being read is drawn", |w| {
            bounds(w, format!("ft-reading-{i}")).is_some()
        });
        let line = bounds(&mut w, format!("ft-line-{i}")).unwrap();
        let name = bounds(&mut w, format!("ft-name-{i}")).unwrap();
        let cell = bounds(&mut w, format!("ft-reading-{i}")).unwrap();
        let mark = bounds(&mut w, format!("ft-checking-{i}")).unwrap();
        // Beside the mark, or in a narrow panel on a line of its own above it.
        assert!(
            name.right() <= cell.left() || name.bottom() <= cell.top(),
            "{at}: the name ends before the mark: {name:?} {cell:?}"
        );
        assert!(
            cell.left() <= mark.left() && mark.right() <= line.right(),
            "{at}: the mark is at the end of the line: {mark:?} in {line:?}"
        );
        assert!(name.size.width > px(0.), "{at}: the name is drawn");
        if width > 1000. {
            continue;
        }
        // A neighbour as deep in the tree, waiting for the check, with a long name too.
        let next = rows
            .iter()
            .filter(|r| r.index != i && r.path.len() == read.path.len())
            .filter(|r| r.check == Some(FileCheck::Waiting) && r.priority == read.priority)
            .filter(|r| r.path.last().is_some_and(|n| !n.ends_with(".txt")))
            .find_map(|r| bounds(&mut w, format!("ft-name-{}", r.index)))
            .expect("a neighbour is drawn");
        assert!(
            name.size.width + px(0.5) >= next.size.width,
            "{at}: the name of the file being read is cut no shorter: {name:?} {next:?}"
        );
    }
    crate::i18n::set_lang(Lang::En);
}

/// Tablo's narrow panel, in both languages: a file's name has its line's whole width and its
/// size and how far it is a line under it, so «01. Симфония № 1 ре минор…» reads where beside
/// them it was cut to «01. С…». The file the check reads keeps its mark and percent and its
/// size, nothing reaches past the end of a line.
#[gpui_kit::test]
fn a_narrow_panel_gives_a_files_name_a_line_of_its_own(cx: &mut TestAppContext) {
    use crate::api::FileCheck;
    let _lang = crate::i18n::TEST_LOCK.lock();
    for lang in [Lang::Ru, Lang::En] {
        let at = format!("{lang:?}");
        let mut w = checks(cx, Look::Tablo, lang, 960.);
        let t = column(&mut w, DetailsTab::Files, full_check);
        let rows = block_on(w.read(|m| m.backend()).files(&t.info_hash)).unwrap();
        let read = rows
            .iter()
            .find(|r| matches!(r.check, Some(FileCheck::Reading { .. })))
            .expect("the check reads a file")
            .index;
        w.tick_until("the file being read is drawn", |w| {
            bounds(w, format!("ft-reading-{read}")).is_some()
        });
        let mut seen = 0;
        for r in &rows {
            let i = r.index;
            let Some(line) = bounds(&mut w, format!("ft-line-{i}")) else {
                continue;
            };
            let name = bounds(&mut w, format!("ft-name-{i}")).unwrap();
            let words = r.path.last().unwrap();
            let whole = text_w(&mut w, words, 13., gpui_kit::FontWeight::NORMAL);
            // What the line leaves the name: from where it starts to the line's end padding.
            let room = line.right() - px(16.) - name.left();
            assert!(
                name.size.width + px(1.) >= whole.min(room),
                "{at}: «{words}» has {:?} of {whole:?}, the line leaves it {room:?}",
                name.size.width
            );
            let end = if i == read {
                bounds(&mut w, format!("ft-reading-{i}"))
            } else {
                bounds(&mut w, format!("ft-p-{i}"))
            }
            .unwrap_or_else(|| panic!("{at}: file {i} says how far it is"));
            let size = bounds(&mut w, format!("ft-size-{i}"))
                .unwrap_or_else(|| panic!("{at}: file {i} shows its size"));
            for (what, b) in [("its size", size), ("how far it is", end)] {
                assert!(name.bottom() <= b.top(), "{at}: {what} is under «{words}»: {name:?} {b:?}");
                assert!(b.right() <= line.right(), "{at}: {what} of «{words}» is in its line: {b:?} {line:?}");
            }
            assert!(size.right() <= end.left(), "{at}: «{words}»: {size:?} {end:?}");
            seen += 1;
        }
        assert!(seen >= 5, "{at}: {seen} lines drawn");
        let mark = bounds(&mut w, format!("ft-checking-{read}")).expect("the mark");
        assert!(mark.size.width > px(0.), "{at}");
        // Under the pointer the end of a line turns into the priority and Play, under the name
        // and inside the line, which keeps its height.
        let i = rows
            .iter()
            .map(|r| r.index)
            .find(|&i| i != read && bounds(&mut w, format!("ft-line-{i}")).is_some())
            .unwrap();
        let line = bounds(&mut w, format!("ft-line-{i}")).unwrap();
        w.cx.simulate_mouse_move(line.center(), None, gpui_kit::Modifiers::none());
        w.tick_until("the line's controls come", |w| bounds(w, format!("ft-act-{i}")).is_some());
        let act = bounds(&mut w, format!("ft-act-{i}")).unwrap();
        let name = bounds(&mut w, format!("ft-name-{i}")).unwrap();
        let now = bounds(&mut w, format!("ft-line-{i}")).unwrap();
        assert!(name.bottom() <= act.top() + px(4.), "{at}: {name:?} {act:?}");
        assert!(act.right() <= now.right(), "{at}: {act:?} {now:?}");
        assert_eq!(now.size.height, line.size.height, "{at}: the line keeps its height");
        assert!(bounds(&mut w, format!("ft-size-{i}")).is_some(), "{at}: the size stays");
        w.cx.simulate_mouse_move(gpui_kit::point(px(5.), px(5.)), None, gpui_kit::Modifiers::none());
    }
    crate::i18n::set_lang(Lang::En);
}

/// Issue #32: a download gets what is missing while its files on the disk wait for their check.
/// It has its share and what is left, those files say that they wait, and Classic's General says
/// it under the bars; the Status column says it too, where it has the room. "Check first" is for
/// it, and the check goes on beside the download.
#[gpui_kit::test]
fn a_download_shows_what_waits_for_its_check(cx: &mut TestAppContext) {
    use crate::{
        api::{FileCheck, StateName},
        layout::Column,
        views::{classic::table::cell_text_of, list::actions, list::menu::RowAct},
    };
    let _lang = crate::i18n::TEST_LOCK.lock();
    let rest = |t: &Torrent| t.rest.is_some();
    let mut w = checks(cx, Look::Classic, Lang::En, 1480.);
    let t = pane(&mut w, PaneTab::General, rest);
    assert_eq!(t.state, StateName::Downloading);
    assert!(t.in_check_line() && t.down_bps > 0);
    w.tick_until("General says what waits", |w| w.drawn("pane-check-file"));
    let numbers = std::collections::HashMap::new();
    for c in [Column::Progress, Column::Left, Column::Eta] {
        assert_ne!(cell_text_of(&numbers, c, &t, "").0, "—", "{c:?}");
    }
    let checks_of = |w: &mut Win| -> Vec<Option<FileCheck>> {
        let rows = block_on(w.read(|m| m.backend()).files(&t.info_hash)).unwrap();
        rows.iter().map(|r| r.check).collect()
    };
    let files = checks_of(&mut w);
    assert!(files.contains(&Some(FileCheck::Waiting)) && files.contains(&None), "{files:?}");
    let model = w.model.clone();
    w.cx.update(|_, cx| {
        let view = cx.new(|_| ());
        view.update(cx, |_, cx| actions::run(&model, RowAct::CheckFirst, Some(&t.info_hash), cx));
    });
    w.settle();
    let (h, read) = (t.info_hash.clone(), std::cell::Cell::new(false));
    w.tick_until("its files are read while it downloads", |w| {
        let now = w.read(|m| m.torrent(&h).cloned()).unwrap();
        assert_eq!(now.state, StateName::Downloading);
        read.set(read.get() || crate::present::check_now(&now).is_some());
        read.get()
    });
    crate::i18n::set_lang(Lang::En);
}

/// Issues #9 and #10: a download waiting for its check, or paused midway in it, has nothing to
/// show of what is whole: no file is marked as read, the piece map waits for the check, and
/// Classic's columns of progress, what is left and time left have a dash.
#[gpui_kit::test]
fn a_check_waiting_or_paused_promises_no_share(cx: &mut TestAppContext) {
    use crate::{api::FileCheck, layout::Column, views::classic::table::cell_text_of};
    let _lang = crate::i18n::TEST_LOCK.lock();
    let mut w = checks(cx, Look::Tablo, Lang::En, 1480.);
    for like in [waits_for_check as fn(&Torrent) -> bool, check_paused] {
        let t = column(&mut w, DetailsTab::Files, like);
        let rows = block_on(w.read(|m| m.backend()).files(&t.info_hash)).unwrap();
        assert!(rows.iter().all(|r| !matches!(r.check, Some(FileCheck::Reading { .. }))));
        if t.check_waits() {
            assert!(rows.iter().all(|r| r.check == Some(FileCheck::Waiting)), "{}", t.name);
        } else {
            // What the check found before the pause stays.
            assert!(rows.iter().any(|r| matches!(r.check, Some(FileCheck::Checked { .. }))));
        }
        w.tick_until("the files are drawn", |w| {
            rows.iter().any(|r| bounds(w, format!("ft-line-{}", r.index)).is_some())
        });
        for r in &rows {
            assert!(bounds(&mut w, format!("ft-checking-{}", r.index)).is_none(), "{}", t.name);
            assert!(bounds(&mut w, format!("ft-reading-{}", r.index)).is_none(), "{}", t.name);
        }
        column(&mut w, DetailsTab::Overview, like);
        w.tick_until("the piece map waits for the check", |w| w.drawn("pieces-after-check"));
        let numbers = std::collections::HashMap::new();
        for c in [Column::Progress, Column::Left, Column::Eta] {
            assert_eq!(cell_text_of(&numbers, c, &t, "").0, "—", "{c:?} of {}", t.name);
        }
    }
}

/// Issue #9 in Classic: General says under the bars why a check reads nothing (it waits its
/// turn, or was paused) or which file it reads; a check paused midway marks no file, and
/// resumed it starts over at the first.
#[gpui_kit::test]
fn classic_says_where_each_check_stands(cx: &mut TestAppContext) {
    let _lang = crate::i18n::TEST_LOCK.lock();
    let mut w = checks(cx, Look::Classic, Lang::En, 1480.);
    for like in [waits_for_check as fn(&Torrent) -> bool, check_paused, full_check] {
        let t = pane(&mut w, PaneTab::General, like);
        w.tick_until(&format!("General says where the check of {} is", t.name), |w| {
            w.drawn("pane-check-file")
        });
    }
    let t = pane(&mut w, PaneTab::Files, full_check);
    let hash = t.info_hash.clone();
    w.tick_until("the file being checked is marked", |w| {
        let (reading, drawn) = check_marks(w, &hash);
        reading.len() == 1 && drawn == reading
    });
    let backend = w.read(|m| m.backend());
    block_on(backend.set_paused(vec![hash.clone()], true)).unwrap();
    w.tick_until("the window has the check paused", |w| {
        w.read(|m| m.torrent(&hash).is_some_and(check_paused))
    });
    w.tick_until("no file is marked", |w| {
        let (reading, drawn) = check_marks(w, &hash);
        reading.is_empty() && drawn.is_empty()
    });
    pane(&mut w, PaneTab::General, check_paused);
    w.tick_until("General says the check is paused", |w| w.drawn("pane-check-file"));
    block_on(backend.set_paused(vec![hash.clone()], false)).unwrap();
    pane(&mut w, PaneTab::Files, |t| t.info_hash == hash);
    w.tick_until("the check starts over at the first file", |w| {
        let (reading, drawn) = check_marks(w, &hash);
        reading == [0] && drawn == reading
    });
    crate::i18n::set_lang(Lang::En);
}

/// Issue #8 in Tablo: the files' lines follow the order chosen, and ↑↓ turns it round.
#[gpui_kit::test]
fn tablos_files_follow_their_order_and_turn_round(cx: &mut TestAppContext) {
    use crate::layout::{FileKey, FileOrder};
    let mut w = open(cx, Look::Tablo);
    let t = column(&mut w, DetailsTab::Files, lessons);
    w.tick_until("the files are drawn", |w| w.drawn("ft-order-way"));
    let rows = block_on(w.read(|m| m.backend()).files(&t.info_hash)).unwrap();
    // The sizes of the files drawn, from the top down.
    let sizes = |w: &mut Win| {
        let mut seen: Vec<(f32, u64)> = rows
            .iter()
            .filter_map(|r| {
                let sel: &'static str = Box::leak(format!("ft-line-{}", r.index).into_boxed_str());
                w.cx.debug_bounds(sel).map(|b| (b.top().as_f32(), r.length))
            })
            .collect();
        seen.sort_by(|a, b| a.0.total_cmp(&b.0));
        seen.into_iter().map(|s| s.1).collect::<Vec<u64>>()
    };
    let start = sizes(&mut w);
    assert!(start.len() >= 4, "{start:?}");
    w.update_model(|m, cx| {
        m.set_file_order(FileOrder { by: FileKey::Size, turned: false }, cx)
    });
    w.frames(2);
    let big_first = sizes(&mut w);
    assert!(big_first.is_sorted_by(|a, b| a >= b), "{big_first:?}");
    assert_ne!(big_first, start, "the lines moved");
    w.click_at("ft-order-way");
    assert_eq!(
        w.read(|m| m.prefs.layout.files),
        FileOrder { by: FileKey::Size, turned: true }
    );
    w.frames(2);
    let small_first = sizes(&mut w);
    assert!(small_first.is_sorted(), "{small_first:?}");
}

/// How wide `text` is drawn at `size` in the window's text font.
fn text_w(w: &mut Win, text: &str, size: f32, weight: gpui_kit::FontWeight) -> gpui_kit::Pixels {
    w.cx.update(|window, _| {
        px(crate::views::tablo::text_width(window, text, crate::theme::fs(size), weight))
    })
}

/// Tablo's panel in both languages, in a narrow, a middle and a wide window: the words of a
/// download's share limit stand on one line, beside its buttons or above them, never a word to
/// a line nor a word broken in two.
#[gpui_kit::test]
fn the_share_limits_words_keep_whole(cx: &mut TestAppContext) {
    use crate::i18n::L;
    let _lang = crate::i18n::TEST_LOCK.lock();
    for (lang, width) in [
        (Lang::Ru, 960.),
        (Lang::En, 960.),
        (Lang::Ru, 1100.),
        (Lang::En, 1100.),
        (Lang::Ru, 1480.),
        (Lang::En, 1480.),
    ] {
        let at = format!("{lang:?}, {width} wide");
        crate::i18n::set_lang(lang);
        let mut w = open(cx, Look::Tablo);
        w.cx.simulate_resize(gpui_kit::size(px(width), px(1000.)));
        column(&mut w, DetailsTab::Overview, |t| t.kind == Kind::Intake && !t.finished);
        w.tick_until("the share limit is drawn", |w| w.drawn("panel-seed-label"));
        let words = w.cx.debug_bounds("panel-seed-label").unwrap();
        let seg = w.cx.debug_bounds("panel-seed-seg").unwrap();
        let label = L("Seed up to", "Раздавать до");
        let need = text_w(&mut w, label, 12.5, gpui_kit::FontWeight::NORMAL);
        assert!(
            words.size.width + px(0.5) >= need,
            "{at}: the words have {:?} of the {need:?} they take on one line",
            words.size.width
        );
        assert!(
            words.bottom() <= seg.top() || words.right() <= seg.left(),
            "{at}: the words and the buttons overlap: {words:?} {seg:?}"
        );
    }
    crate::i18n::set_lang(Lang::En);
}

/// Tablo's panel in a 960 px window, both languages: what follows the state's word under the name
/// is not cut for a download waiting for its check, one whose check was paused, one waiting to be
/// loaded and one downloading. Where one line is too short for the whole status it takes a line of
/// its own under the word.
#[gpui_kit::test]
fn the_panels_status_line_is_not_cut(cx: &mut TestAppContext) {
    use crate::api::StateName;
    type Like = fn(&Torrent) -> bool;
    let _lang = crate::i18n::TEST_LOCK.lock();
    let loading = |t: &Torrent| t.state == StateName::Loading;
    let downloading = |t: &Torrent| t.state == StateName::Downloading && t.down_bps > 0;
    for lang in [Lang::Ru, Lang::En] {
        let at = format!("{lang:?}");
        let mut w = checks(cx, Look::Tablo, lang, 960.);
        let mut cases: Vec<(&mut Win, Like)> = Vec::new();
        cases.push((&mut w, waits_for_check));
        let mut w2 = checks(cx, Look::Tablo, lang, 960.);
        cases.push((&mut w2, check_paused));
        crate::i18n::set_lang(lang);
        let mut w3 = open_with(cx, Look::Tablo, Scenario::Loading, Prefs::default(), StartOptions::default());
        w3.cx.simulate_resize(gpui_kit::size(px(960.), px(1000.)));
        w3.frames(2);
        cases.push((&mut w3, loading));
        let mut w4 = open_with(cx, Look::Tablo, Scenario::Loading, Prefs::default(), StartOptions::default());
        w4.cx.simulate_resize(gpui_kit::size(px(960.), px(1000.)));
        w4.frames(2);
        cases.push((&mut w4, downloading));
        for (w, like) in cases {
            // On the overview «Почему медленно?» says some of them in place of this line.
            let t = column(w, DetailsTab::Peers, like);
            w.tick_until("the status line is drawn", |w| w.drawn("panel-status-rest"));
            let p = w.cx.update(|_, cx| crate::theme::colors(cx));
            let (word, rest) = crate::views::details::status_words(&t, &p);
            let drawn = w.cx.debug_bounds("panel-status-rest").unwrap();
            let need = text_w(w, &rest, 12.5, gpui_kit::FontWeight::NORMAL);
            assert!(
                drawn.size.width + px(0.5) >= need,
                "{at}, {word}: «{rest}» has {:?} of {need:?}",
                drawn.size.width
            );
        }
    }
    crate::i18n::set_lang(Lang::En);
}
