//! Issue #16: the page of a qBittorrent on another computer, on the demo's made-up servers
//! (`api::demo::remote`). What goes to a server is read from the demo; what is on screen by the
//! names the page gives its parts.

use std::{path::PathBuf, sync::atomic::Ordering};

use gpui_kit::{ExternalPaths, FileDropEvent, MouseButton, point};

use super::*;
use crate::api::{
    RemoteAct, RemoteFault, RemotePriority, RemoteServerAct, RemoteStatus,
    demo::remote::{DEMO_KEY, DEMO_PASSWORD, DEMO_PRINT, DemoRemote},
};

const ADDRESS: &str = "http://192.168.1.20:8080";

/// The window, and the made-up servers behind its page.
fn far(cx: &mut TestAppContext, look: Look) -> (Win, Arc<DemoRemote>) {
    let backend = DemoBackend::without_clock(DemoOptions {
        scenario: Scenario::Normal,
        reach_none: false,
        awards: None,
        theme: ThemePref::Dark,
        ..Default::default()
    });
    let demo = backend.remote.clone();
    let mut w = open_on(cx, look, Arc::new(backend), Prefs::default(), StartOptions::default());
    w.cx.update(|window, _| window.activate_window());
    (w, demo)
}

/// `far` with the page open: the demo's last server lets us in by itself.
fn inside(cx: &mut TestAppContext, look: Look) -> (Win, Arc<DemoRemote>) {
    let (mut w, demo) = far(cx, look);
    w.page(true);
    assert!(w.drawn("rq-row-0"), "{look:?}: the list of the server that was open last");
    (w, demo)
}

impl Win {
    fn page(&mut self, open: bool) {
        self.update_model(|m, cx| m.open_remote(open, cx));
        self.frames(3);
    }

    /// `secs` of the window's clock, in small steps.
    fn pass(&mut self, secs: u64) {
        for _ in 0..secs * 4 {
            self.cx.executor().advance_clock(Duration::from_millis(250));
            self.settle();
        }
        self.frames(1);
    }

    fn told(&mut self) -> Vec<String> {
        self.read(|m| m.toasts.iter().map(|t| t.text.clone()).collect())
    }

    fn fill(&mut self, names: &[&str], text: &str) {
        let b = self.find(names);
        self.click(&b);
        self.keys("ctrl-a");
        self.type_text(text);
        self.frames(1);
    }

    /// The password box of the form: the only masked one.
    fn secret(&mut self) -> TextBox {
        let all = self.boxes_on_screen();
        all.into_iter()
            .map(|(b, _)| b)
            .find(|b| self.masked(b))
            .expect("the box of the password")
    }

    fn type_secret(&mut self, text: &str) {
        let b = self.secret();
        self.click(&b);
        self.keys("ctrl-a");
        self.type_text(text);
        self.frames(1);
    }

    fn click_with(&mut self, id: &'static str, m: Modifiers) {
        let at = self.cx.debug_bounds(id).unwrap_or_else(|| panic!("nothing drawn as {id}")).center();
        self.cx.simulate_click(at, m);
        self.settle();
    }

    fn right_click_at(&mut self, id: &'static str) {
        let at = self.cx.debug_bounds(id).unwrap_or_else(|| panic!("nothing drawn as {id}")).center();
        self.cx.simulate_mouse_move(at, None, Modifiers::none());
        self.cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::none());
        self.cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::none());
        self.frames(2);
    }

    /// The names of this computer's torrents.
    fn own(&mut self) -> Vec<String> {
        self.read(|m| m.snap.as_ref().unwrap().torrents.iter().map(|t| t.name.clone()).collect())
    }
}

fn asked(d: &DemoRemote) -> usize {
    d.refreshed.load(Ordering::SeqCst)
}

fn rows(w: &mut Win) -> usize {
    (0..200).take_while(|i| w.drawn(format!("rq-row-{i}").leak())).count()
}

#[gpui_kit::test]
fn the_page_of_another_computer_takes_the_window_and_gives_it_back(cx: &mut TestAppContext) {
    for look in [Look::Tablo, Look::Classic] {
        let (mut w, demo) = far(cx, look);
        let own = w.own();
        assert_eq!(asked(&demo), 0, "nothing is asked before the page is opened");
        w.page(true);
        assert!(w.drawn("remote-page") && w.drawn("rq-back") && w.drawn("rq-server"), "{look:?}");
        assert!(w.drawn("rq-row-0"), "{look:?}: signed in to the last server by itself");
        assert_eq!(w.drawn("rq-side"), look == Look::Classic);
        // The shortcuts of this computer's list rest: Ctrl+N is the server's now.
        w.keys("ctrl-,");
        assert!(!w.settings_open());
        // One press goes back; the session waits, unasked.
        w.click_at("rq-back");
        w.frames(2);
        assert!(!w.drawn("remote-page") && !w.read(|m| m.remote_open));
        let before = asked(&demo);
        w.pass(30);
        assert_eq!(asked(&demo), before, "{look:?}: a closed page asks nothing");
        assert_eq!(w.own(), own, "{look:?}: this computer's list is as it was");
        w.page(true);
        assert!(w.drawn("rq-row-0"));
        assert!(asked(&demo) > before, "the list is asked for at once");
    }
}

#[gpui_kit::test]
fn the_list_is_asked_for_only_while_somebody_looks(cx: &mut TestAppContext) {
    let (mut w, demo) = inside(cx, Look::Tablo);
    let a = asked(&demo);
    w.pass(6);
    let b = asked(&demo);
    assert!((3..=6).contains(&(b - a)), "every second and a half: {}", b - a);
    // In the tray, minimized or behind the lock.
    w.update_model(|m, _| m.shown = false);
    w.pass(2);
    let hidden = asked(&demo);
    w.pass(20);
    assert_eq!(asked(&demo), hidden);
    w.update_model(|m, _| m.shown = true);
    w.pass(2);
    assert!(asked(&demo) > hidden, "shown again: at once");
}

#[gpui_kit::test]
fn a_server_that_falls_silent_is_asked_ever_rarer(cx: &mut TestAppContext) {
    let (mut w, demo) = inside(cx, Look::Classic);
    assert!(!w.drawn("rq-offline"));
    *demo.failing.lock() = Some(RemoteFault::Timeout);
    w.pass(3);
    assert!(w.drawn("rq-offline"), "it says so");
    assert!(w.drawn("rq-row-0"), "over the list as it was");
    let a = asked(&demo);
    w.pass(120);
    let tries = asked(&demo) - a;
    assert!((4..=9).contains(&tries), "2, 4, 8, 16, then every 30 seconds: {tries}");
    *demo.failing.lock() = None;
    w.click_at("rq-try-now");
    w.frames(2);
    assert!(!w.drawn("rq-offline"), "one press asks at once");
}

#[gpui_kit::test]
fn a_session_the_server_ended_leads_back_to_the_form(cx: &mut TestAppContext) {
    let (mut w, demo) = inside(cx, Look::Tablo);
    *demo.failing.lock() = Some(RemoteFault::WrongLogin);
    w.pass(3);
    assert!(w.drawn("rq-fault") && w.drawn("rq-connect"), "why, and the form to try again");
    assert!(!w.drawn("rq-row-0"));
    *demo.failing.lock() = None;
    let n = asked(&demo);
    // The page does not try that password again by itself: the server would block us.
    w.page(false);
    w.page(true);
    w.pass(5);
    assert!(w.drawn("rq-connect") && !w.drawn("rq-row-0"));
    assert_eq!(asked(&demo), n);
}

#[gpui_kit::test]
fn a_first_server_is_typed_in_and_kept(cx: &mut TestAppContext) {
    let (mut w, demo) = far(cx, Look::Tablo);
    demo.empty();
    w.page(true);
    assert!(w.drawn("rq-connect") && !w.drawn("rq-new"), "a form, no list of servers yet");
    let url = w.find(&[ADDRESS]);
    assert!(url.focused(&mut w.cx), "the address is asked for first");
    // http to the outside is warned about, https is not; the home network has a quiet word.
    w.fill(&[ADDRESS], "http://seed.example.org:8080");
    assert!(w.drawn("rq-plain"));
    w.fill(&[ADDRESS], "https://seed.example.org");
    assert!(!w.drawn("rq-plain"));
    w.fill(&["admin"], "admin");
    w.type_secret("wrong");
    w.keys("enter");
    w.frames(2);
    assert!(w.drawn("rq-fault"));
    assert!(demo.saved().is_empty(), "what did not work is not kept");
    let secret = w.secret();
    assert_eq!(secret.value(&mut w.cx), "", "the wrong one is taken out of the way");
    assert!(secret.focused(&mut w.cx));
    w.type_secret(DEMO_PASSWORD);
    assert!(!w.drawn("rq-fault"), "a new try");
    w.click_at("rq-connect");
    w.frames(3);
    assert!(w.drawn("rq-empty"), "in: this one has no torrents yet");
    let saved = demo.saved();
    assert_eq!((saved.len(), saved[0].name.as_str()), (1, "seed.example.org"));
    // The way back to it stands in the window's bar now.
    w.click_at("rq-back");
    w.frames(2);
    w.click_at("tb-remote");
    w.frames(3);
    assert!(w.drawn("remote-page"));
}

#[gpui_kit::test]
fn a_certificate_nobody_vouches_for_is_asked_about(cx: &mut TestAppContext) {
    let (mut w, demo) = far(cx, Look::Classic);
    demo.empty();
    w.page(true);
    w.fill(&[ADDRESS], "https://untrusted.example");
    w.fill(&["admin"], "admin");
    w.type_secret(DEMO_PASSWORD);
    w.keys("enter");
    w.frames(3);
    assert!(w.drawn("rq-cert") && !w.drawn("rq-connect"));
    // Enter is no answer to it.
    w.keys("enter");
    w.frames(2);
    assert!(w.drawn("rq-cert") && demo.saved().is_empty());
    w.click_at("rq-cert-no");
    w.frames(2);
    assert!(!w.drawn("rq-cert") && w.drawn("rq-connect") && demo.saved().is_empty());
    w.click_at("rq-connect");
    w.frames(3);
    w.click_at("rq-cert-yes");
    w.frames(3);
    assert!(w.drawn("rq-empty"), "in");
    assert_eq!(demo.saved()[0].pinned.as_deref(), Some(DEMO_PRINT), "that very certificate");
    // Next time it is known; another one in its place is asked about anew.
    demo.pin("00");
    w.page(false);
    drop(crate::api::RemoteApi::disconnect(&*demo));
    w.page(true);
    assert!(w.drawn("rq-cert"), "it changed: asked again, not let in");
}

#[gpui_kit::test]
fn an_api_key_signs_in_too(cx: &mut TestAppContext) {
    let (mut w, demo) = far(cx, Look::Tablo);
    demo.empty();
    w.page(true);
    w.fill(&[ADDRESS], "https://seed.example.org");
    w.click_at("rq-by-key");
    w.frames(2);
    assert!(!w.placeholders().contains(&"admin".to_owned()), "no user name beside a key");
    w.type_secret("qbt_other");
    w.keys("enter");
    w.frames(2);
    assert!(w.drawn("rq-fault"));
    // Pasted with a space around it.
    w.type_secret(&format!(" {DEMO_KEY} "));
    w.keys("enter");
    w.frames(3);
    assert!(w.drawn("rq-empty"));
}

#[gpui_kit::test]
fn the_picked_torrents_are_stopped_started_and_removed(cx: &mut TestAppContext) {
    for look in [Look::Tablo, Look::Classic] {
        let (mut w, demo) = inside(cx, look);
        let own = w.own();
        w.click_at("rq-row-0");
        w.frames(2);
        assert!(w.drawn("rq-details"), "{look:?}: its details open");
        let first = demo.find("debian-13.2.0-amd64-DVD-1.iso").unwrap();
        w.keys("space");
        w.frames(2);
        let last = demo.acts.lock().last().cloned().unwrap();
        assert_eq!(last, (vec![first.hash.clone()], RemoteAct::Stop), "{look:?}");
        assert!(demo.find(&first.name).unwrap().status.stopped());
        w.keys("space");
        w.frames(2);
        assert_eq!(demo.acts.lock().last().unwrap().1, RemoteAct::Start, "{look:?}");
        // Shift and the arrows pick more; the button acts on them all.
        w.keys("shift-down shift-down");
        w.click_at("rq-stop");
        w.frames(2);
        assert_eq!(demo.acts.lock().last().unwrap().0.len(), 3, "{look:?}");
        // Ctrl and a click take one out.
        let ctrl = w.cx.update(|_, cx| Modifiers::secondary_key(cx));
        w.click_with("rq-row-1", ctrl);
        // Delete asks first; Esc is no.
        let n = demo.acts.lock().len();
        w.keys("delete");
        w.frames(2);
        assert!(w.drawn("rq-remove-ok"), "{look:?}");
        w.keys("escape");
        w.frames(2);
        assert!(!w.drawn("rq-remove-ok") && w.drawn("remote-page"), "{look:?}: only the question");
        assert_eq!(demo.acts.lock().len(), n);
        // With the files: only after the box was ticked.
        w.keys("delete");
        w.frames(2);
        w.click_at("rq-remove-files");
        w.frames(1);
        w.click_at("rq-remove-ok");
        w.frames(3);
        let (which, act) = demo.acts.lock().last().cloned().unwrap();
        assert_eq!((which.len(), act), (2, RemoteAct::Remove { files: true }), "{look:?}");
        assert!(demo.find(&first.name).is_none());
        assert_eq!(rows(&mut w), 11, "{look:?}");
        assert_eq!(w.own(), own, "{look:?}: nothing of this computer's");
    }
}

#[gpui_kit::test]
fn what_the_filters_hide_is_not_acted_on(cx: &mut TestAppContext) {
    let (mut w, demo) = inside(cx, Look::Tablo);
    w.click_at("rq-row-0");
    w.keys("ctrl-a");
    // «Stopped» shows two of them.
    w.click_at("rq-state-4");
    w.frames(3);
    assert_eq!(rows(&mut w), 2);
    w.click_at("rq-start");
    w.frames(2);
    let (which, act) = demo.acts.lock().last().cloned().unwrap();
    assert_eq!((which.len(), act), (2, RemoteAct::Start), "the hidden ones are let go");
    // The search; nothing found says so and offers the whole list.
    w.click_at("rq-state-0");
    w.keys("ctrl-f");
    w.type_text("sintel");
    w.frames(3);
    assert_eq!(rows(&mut w), 1);
    w.type_text("xx");
    w.frames(3);
    assert!(w.drawn("rq-empty"));
    w.click_at("rq-show-all");
    w.frames(3);
    assert_eq!(rows(&mut w), 13);
    // A heading sorts, a second press turns it round.
    w.click_at("rq-col-Name");
    w.click_at("rq-col-Name");
    w.frames(3);
    w.click_at("rq-row-0");
    w.keys("space");
    w.frames(2);
    let hash = demo.acts.lock().last().unwrap().0[0].clone();
    assert_eq!(demo.find("Tears of Steel (2012)").unwrap().hash, hash, "from the end of the alphabet");
}

#[gpui_kit::test]
fn links_and_files_go_to_the_server(cx: &mut TestAppContext) {
    let (mut w, demo) = inside(cx, Look::Classic);
    let own = w.own();
    let magnet = "magnet:?xt=urn:btih:00000000000000000000000000000000000000aa&dn=Sent+from+here";
    w.clip(magnet);
    w.keys("ctrl-v");
    w.frames(3);
    assert!(w.drawn("rq-add-ok"), "a pasted link opens «Add»");
    // A .torrent dropped on the page joins it; it never opens this computer's own dialog.
    let at = point(px(600.), px(400.));
    let drop = |w: &mut Win, file: &str| {
        let paths = ExternalPaths([PathBuf::from(file)].into_iter().collect());
        // GPUI hears no drop while the last thing it had was a key.
        w.cx.simulate_mouse_move(at, None, Modifiers::default());
        w.cx.simulate_event(FileDropEvent::Entered { position: at, paths });
        w.frames(1);
        w.cx.simulate_event(FileDropEvent::Pending { position: at });
        w.settle();
        w.cx.simulate_event(FileDropEvent::Submit { position: at });
        w.frames(3);
    };
    drop(&mut w, "D:\\new\\dropped.torrent");
    assert!(w.read(|m| m.gate.is_none() && m.inbox.is_empty()));
    // A folder of the server, tags, paused.
    w.fill(&["The server's own folder"], "/srv/other");
    w.fill(&["e.g. linux, iso"], "new, iso");
    w.click_at("rq-add-stopped");
    w.click_at("rq-add-ok");
    w.frames(3);
    assert!(!w.drawn("rq-add-ok"), "sent: it closes");
    let sent = demo.added.lock().last().cloned().unwrap();
    assert_eq!(sent.links, [magnet]);
    assert_eq!(sent.files, [PathBuf::from("D:\\new\\dropped.torrent")]);
    assert_eq!(sent.save_path.as_deref(), Some("/srv/other"));
    assert_eq!(sent.tags, ["new", "iso"]);
    assert!(sent.stopped);
    assert_eq!(demo.find("Sent from here").unwrap().status, RemoteStatus::Stopped);
    assert_eq!(w.own(), own, "this computer adds nothing");
    // Anything but a .torrent is refused in words.
    drop(&mut w, "D:\\new\\film.mkv");
    assert!(!w.drawn("rq-add-ok"));
    assert!(w.told().iter().any(|t| t.contains(".torrent")), "{:?}", w.told());
    // Words that are no link are said, and nothing is sent.
    let n = demo.added.lock().len();
    w.click_at("rq-add");
    w.frames(3);
    w.type_text("just words");
    w.click_at("rq-add-ok");
    w.frames(2);
    assert!(w.drawn("rq-add-ok"));
    assert_eq!(demo.added.lock().len(), n);
}

#[gpui_kit::test]
fn a_refused_add_stays_open_with_what_was_typed(cx: &mut TestAppContext) {
    let (mut w, demo) = inside(cx, Look::Tablo);
    w.keys("ctrl-v");
    w.click_at("rq-add");
    w.frames(3);
    w.type_text("magnet:?xt=urn:btih:00000000000000000000000000000000000000bb");
    *demo.failing.lock() = Some(RemoteFault::NothingAdded);
    w.click_at("rq-add-ok");
    w.frames(2);
    assert!(w.drawn("rq-add-ok"), "still here, with why");
    *demo.failing.lock() = None;
    w.click_at("rq-add-ok");
    w.frames(3);
    assert!(!w.drawn("rq-add-ok"));
    assert_eq!(demo.added.lock().len(), 2);
}

#[gpui_kit::test]
fn limits_categories_and_tags_through_the_menus(cx: &mut TestAppContext) {
    let (mut w, demo) = inside(cx, Look::Tablo);
    // The server's own limits, from the foot of the page.
    w.click_at("rq-limits");
    w.keys("down enter");
    w.frames(3);
    let down = w.find(&["no limit"]);
    // The last one made is «Upload»; the first box has the focus.
    assert!(!down.focused(&mut w.cx));
    w.type_text("2048");
    w.keys("enter");
    w.frames(3);
    let up = 20 * 1024 * 1024;
    assert_eq!(demo.server_acts.lock().last(), Some(&RemoteServerAct::Limits { down: 2048 * 1024, up }));
    // A row's menu: Pause, Force start, Category ▸, Tags ▸, Speed limits….
    w.right_click_at("rq-row-1");
    w.keys("down down down down down enter");
    w.frames(3);
    w.type_text("oops");
    w.keys("enter");
    w.frames(1);
    assert!(w.drawn("rq-ask-ok"), "not a number: nothing goes");
    w.keys("ctrl-a");
    w.type_text("100");
    w.click_at("rq-ask-ok");
    w.frames(3);
    let hash = demo.find("Sintel (2010) 4K").unwrap().hash.clone();
    let last = |d: &DemoRemote| d.acts.lock().last().cloned().unwrap();
    assert_eq!(last(&demo), (vec![hash.clone()], RemoteAct::Limits { down: 100 * 1024, up: 0 }));
    // The menu key opens the same menu; the keys are back in the list after a dialog.
    w.keys("shift-f10");
    w.frames(2);
    w.keys("down down down right down enter");
    w.frames(3);
    assert!(matches!(last(&demo).1, RemoteAct::Category(_)), "{:?}", last(&demo));
}

#[gpui_kit::test]
fn a_file_of_the_server_gets_its_priority(cx: &mut TestAppContext) {
    let (mut w, demo) = inside(cx, Look::Classic);
    w.click_at("rq-row-0");
    w.pass(1);
    w.click_at("rq-tab-1");
    w.pass(1);
    assert!(w.drawn("rq-prio-0"));
    w.click_at("rq-prio-0");
    w.frames(2);
    // Highest, High, Normal, Don't download.
    w.keys("down down enter");
    w.frames(3);
    let act = demo.acts.lock().last().cloned().unwrap().1;
    assert_eq!(act, RemoteAct::Files { files: vec![0], priority: RemotePriority::High });
}

#[gpui_kit::test]
fn a_server_with_thousands_draws_only_what_is_in_sight(cx: &mut TestAppContext) {
    let (mut w, demo) = inside(cx, Look::Tablo);
    demo.fill(6000);
    w.pass(3);
    let n = rows(&mut w);
    assert!((10..60).contains(&n), "{n} rows drawn of 6013");
    w.click_at("rq-row-0");
    w.keys("end");
    w.frames(3);
    assert!(w.drawn("rq-row-6012") && !w.drawn("rq-row-0"));
}

#[gpui_kit::test]
fn leaving_a_server_is_remembered_and_forgetting_one_asks(cx: &mut TestAppContext) {
    let (mut w, demo) = inside(cx, Look::Tablo);
    // Seedbox, NAS, Servers and sign-in…, Disconnect.
    w.click_at("rq-server");
    w.keys("down down down down enter");
    w.frames(3);
    assert!(w.drawn("rq-connect") && !w.drawn("rq-server"));
    w.page(false);
    w.page(true);
    assert!(w.drawn("rq-connect") && !w.drawn("rq-row-0"), "left: not signed in again by itself");
    w.click_at("rq-forget");
    w.frames(2);
    assert_eq!(demo.saved().len(), 2, "asked first");
    w.keys("enter");
    w.frames(3);
    assert_eq!(demo.saved().len(), 1);
    // The other server, by its row.
    w.click_at("rq-saved-0");
    w.click_at("rq-connect");
    w.frames(3);
    assert!(w.drawn("rq-row-0"));
}

#[gpui_kit::test]
fn giving_up_another_server_keeps_the_open_one(cx: &mut TestAppContext) {
    let (mut w, demo) = inside(cx, Look::Classic);
    // Seedbox, NAS, Servers and sign-in….
    w.click_at("rq-server");
    w.keys("down down down enter");
    w.frames(3);
    w.click_at("rq-new");
    w.frames(2);
    w.fill(&[ADDRESS], "https://slow.example");
    w.type_secret(DEMO_PASSWORD);
    w.click_at("rq-connect");
    w.frames(2);
    assert!(w.drawn("rq-connect-cancel") && !w.drawn("rq-connect"));
    w.click_at("rq-connect-cancel");
    w.frames(2);
    assert!(w.drawn("rq-connect") && w.drawn("rq-server"), "the form as it was typed, still in the first one");
    let before = asked(&demo);
    w.keys("escape");
    w.frames(3);
    assert!(w.drawn("rq-row-0") && asked(&demo) > before);
    assert_eq!(demo.saved().len(), 2);
}
