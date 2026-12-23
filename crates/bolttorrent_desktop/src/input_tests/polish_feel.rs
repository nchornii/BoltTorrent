//! What all windows share (polish of 22 December 2026): tooltips, toasts, bringing removed
//! torrents back, the questions, the palette, the keys at hand.

use super::*;
use gpui_kit::MouseButton;
use crate::{
    i18n::L,
    model::{Filter, ToastAction, ToastTone},
    model_toasts::added_words,
};

/// What the tests here do often. A trait: the other files give `Win` methods of their own.
trait Feel {
    fn run_ms(&mut self, ms: u64);
    fn toast_texts(&mut self) -> Vec<String>;
    fn toast_at(&mut self) -> gpui_kit::Bounds<Pixels>;
    fn hover_at(&mut self, at: Point<Pixels>);
}

impl Feel for Win {
    /// The test clock goes on.
    fn run_ms(&mut self, ms: u64) {
        self.cx.executor().advance_clock(Duration::from_millis(ms));
        self.settle();
    }

    fn toast_texts(&mut self) -> Vec<String> {
        self.read(|m| m.toasts.iter().map(|t| t.text.clone()).collect())
    }

    /// Where the only toast is, once it has been measured and has come in.
    fn toast_at(&mut self) -> gpui_kit::Bounds<Pixels> {
        self.frames(3);
        self.cx.debug_bounds("toast").expect("a toast")
    }

    fn hover_at(&mut self, at: Point<Pixels>) {
        self.cx.simulate_mouse_move(at, None, Modifiers::none());
        self.settle();
    }
}

/// The same words again are the same toast, its time begun anew; an error counts them; several
/// of one topic are one toast that tells of all of them.
#[gpui_kit::test]
fn what_is_said_again_joins_the_toast_that_is_out(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    for _ in 0..3 {
        w.update_model(|m, cx| {
            m.toast("Path copied", ToastTone::Ok, None, None, cx);
        });
        w.run_ms(3000);
    }
    assert_eq!(w.toast_texts(), ["Path copied"]);
    w.run_ms(1500);
    assert!(w.toast_texts().is_empty(), "four seconds after the last time");
    for _ in 0..3 {
        w.update_model(|m, cx| m.failed("Couldn't pause", &anyhow::anyhow!("no"), cx));
    }
    assert_eq!(w.read(|m| m.toasts.iter().map(|t| t.times).collect::<Vec<_>>()), [3]);
    w.update_model(|m, _| m.toasts.clear());
    let mut ids = Vec::new();
    for name in ["Ubuntu", "Debian", "Arch"] {
        ids.push(w.update_model_ret(|m, cx| {
            m.toast_joined("added", name, ToastTone::Ok, None, None, added_words, cx)
        }));
        if ids.len() == 1 {
            assert!(w.toast_texts()[0].ends_with(": Ubuntu"));
        }
    }
    assert!(ids.windows(2).all(|p| p[0] == p[1]), "one card, its words change");
    assert_eq!(w.toast_texts(), [added_words(&["a".into(), "b".into(), "c".into()])]);
    w.run_ms(4100);
    assert!(w.toast_texts().is_empty());
    // A state says only how it is now.
    for state in ["on", "off"] {
        w.update_model(|m, cx| {
            m.toast_instead("quiet", state, ToastTone::Info, None, None, cx);
        });
    }
    assert_eq!(w.toast_texts(), ["off"]);
}

/// Notes make room for an error that nobody has closed; the fourth note takes the first one's.
#[gpui_kit::test]
fn notes_never_push_an_error_out(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    w.update_model(|m, cx| {
        m.toast("An error", ToastTone::Error, None, None, cx);
        for i in 0..6 {
            m.toast(format!("Note {i}"), ToastTone::Ok, None, None, cx);
        }
    });
    assert_eq!(w.toast_texts(), ["An error", "Note 4", "Note 5"]);
    w.run_ms(60_000);
    assert_eq!(w.toast_texts(), ["An error"], "it waits to be read");
    w.keys("escape");
    assert_eq!(w.toast_texts(), ["An error"], "Esc lets go of the selected torrent first");
    w.keys("escape");
    assert!(w.toast_texts().is_empty());
}

/// The time of a toast stands still under the pointer and while the window is out of sight, and
/// goes on from what was left.
#[gpui_kit::test]
fn a_toast_waits_for_who_reads_it(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    let say = |w: &mut Win| {
        w.update_model(|m, cx| {
            m.toast("Read me", ToastTone::Ok, None, None, cx);
        })
    };
    say(&mut w);
    let on = w.toast_at().center();
    w.run_ms(2000);
    w.hover_at(on);
    w.run_ms(20_000);
    assert_eq!(w.toast_texts().len(), 1);
    w.hover_at(gpui_kit::point(px(300.), px(300.)));
    w.run_ms(1700);
    assert_eq!(w.toast_texts().len(), 1, "two seconds were left");
    w.run_ms(900);
    assert!(w.toast_texts().is_empty());
    // In the tray.
    say(&mut w);
    w.update_model(|m, cx| m.set_shown(false, cx));
    w.run_ms(60_000);
    w.update_model(|m, cx| m.set_shown(true, cx));
    w.run_ms(3000);
    assert_eq!(w.toast_texts().len(), 1);
    w.run_ms(1500);
    assert!(w.toast_texts().is_empty());
}

/// Drawn toward its edge a toast goes and presses nothing on the way; the other way it stays.
#[gpui_kit::test]
fn a_toast_is_drawn_aside(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    let pressed = Rc::new(std::cell::Cell::new(0));
    let undo = pressed.clone();
    w.update_model(move |m, cx| {
        let action = ToastAction {
            label: "Undo".into(),
            run: Rc::new(move |_, _| undo.set(undo.get() + 1)),
        };
        m.toast("Drawn", ToastTone::Info, None, Some(action), cx);
    });
    let at = w.toast_at();
    // On its button, near the right end.
    let from = gpui_kit::point(at.right() - px(60.), at.center().y);
    let none = Modifiers::none();
    let draw = |w: &mut Win, dx: f32| {
        w.cx.simulate_mouse_down(from, MouseButton::Left, none);
        for k in [0.3, 0.6, 1.] {
            let at = from + gpui_kit::point(px(dx * k), px(0.));
            w.cx.simulate_mouse_move(at, MouseButton::Left, none);
        }
        std::thread::sleep(Duration::from_millis(40));
        w.cx.simulate_mouse_up(from + gpui_kit::point(px(dx), px(0.)), MouseButton::Left, none);
        w.settle();
    };
    draw(&mut w, -200.);
    assert_eq!((w.toast_texts().len(), pressed.get()), (1, 0), "it gives a little and comes back");
    draw(&mut w, 60.);
    assert_eq!((w.toast_texts().len(), pressed.get()), (0, 0));
}

/// Over a dialog the toasts stand at the left: its buttons are at the right.
#[gpui_kit::test]
fn toasts_keep_off_a_dialogs_buttons(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    w.update_model(|m, cx| {
        m.toast("There", ToastTone::Error, None, None, cx);
    });
    let right = w.toast_at();
    w.update_model(|m, cx| m.open_gate(Some(crate::model::Gate { kind: Kind::Intake, source: None }), cx));
    let left = w.toast_at();
    assert!(left.left() < px(20.) && right.left() > px(300.), "{left:?} {right:?}");
}

/// A filter that hides the selected torrent leaves the side column in its place at once: the
/// list lets go of the torrent while it is drawn, and what is told then is lost.
#[gpui_kit::test]
fn a_filter_that_hides_the_torrent_leaves_no_empty_column(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    let hash = w.read(|m| {
        let list = &m.snap.as_ref().unwrap().torrents;
        list.iter()
            .find(|t| t.state == crate::api::StateName::Downloading)
            .map(|t| t.info_hash.clone())
            .unwrap()
    });
    w.update_model(|m, cx| m.open_details(Some(hash), None, cx));
    assert!(w.drawn("panel-tab-Overview") && !w.drawn("side-column"));
    w.update_model(|m, cx| m.set_filter(Filter::Done, cx));
    assert!(w.read(|m| m.selected_torrent().is_none()));
    assert!(w.drawn("side-column"), "without a word from the engine");
}

/// The first tooltip waits, the next one answers at once, and a pressed button says nothing
/// until the pointer has left it.
#[gpui_kit::test]
fn tooltips_wait_once_and_not_after_a_press(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    let at = |w: &mut Win, s: &'static str| w.cx.debug_bounds(s).unwrap().center();
    let none = Modifiers::none();
    let (one, other) = (at(&mut w, "tab-All"), at(&mut w, "tab-Stats"));
    let ms = |w: &mut Win, n: u64| {
        w.cx.executor().advance_clock(Duration::from_millis(n));
        w.settle();
    };
    let seen = |w: &mut Win| w.cx.debug_bounds("tip").is_some();
    w.cx.simulate_mouse_move(one, None, none);
    ms(&mut w, 300);
    assert!(!seen(&mut w), "not on the way past");
    ms(&mut w, 300);
    assert!(seen(&mut w));
    w.cx.simulate_mouse_move(other, None, none);
    ms(&mut w, 1);
    assert!(seen(&mut w), "the next one is there at once");
    w.cx.simulate_click(other, none);
    w.cx.simulate_mouse_move(other + gpui_kit::point(px(3.), px(0.)), None, none);
    ms(&mut w, 900);
    assert!(!seen(&mut w), "a press said it already");
}

/// Removed from the list by mistake: «Вернуть» in the toast, or Ctrl+Z, brings the torrents back
/// to their places, picked. Those removed one after another are one removal.
#[gpui_kit::test]
fn a_removal_is_taken_back(cx: &mut TestAppContext) {
    let mut w = open_with(cx, Look::Tablo, Scenario::Plain, Prefs::default(), StartOptions::default());
    let list = |m: &AppModel| -> Vec<String> {
        m.snap.as_ref().unwrap().torrents.iter().map(|t| t.info_hash.clone()).collect()
    };
    let before = w.read(list);
    let name = w.read(|m| m.torrent(&list(m)[2]).unwrap().name.clone());
    // Asked and answered with Enter.
    let one = before[2].clone();
    w.update_model(|m, cx| m.ask_remove(Some(vec![one]), cx));
    w.keys("enter");
    w.tick_until("it is gone", |w| w.read(list).len() == before.len() - 1);
    w.tick_until("the toast", |w| w.read(|m| m.toasts.iter().any(|t| t.action.is_some())));
    assert!(w.toast_texts()[0].contains(&name), "{:?}", w.toast_texts());
    let id = w.read(|m| m.toasts[0].id);
    w.update_model(|m, cx| m.run_toast_action(id, cx));
    w.tick_until("it is back", |w| w.read(list) == before);
    w.tick_until("picked", |w| {
        w.read(|m| m.selected_torrent().is_some_and(|t| t.info_hash == before[2]))
    });
    assert!(w.toast_texts().is_empty(), "the list tells the rest");
    // Without the question, one after another, and Ctrl+Z.
    for i in [0, 4] {
        let hash = before[i].clone();
        w.update_model(|m, cx| crate::views::list::actions::remove_now(m, vec![hash], cx));
        w.tick_until("it is gone", |w| !w.read(list).contains(&before[i]));
    }
    w.tick_until("one toast", |w| {
        w.read(|m| m.toasts.iter().map(|t| t.items.len()).collect::<Vec<_>>() == [2])
    });
    // Not from a text box: there it is the box's own.
    w.keys("ctrl-f");
    w.keys("ctrl-z");
    w.run_ms(300);
    assert_eq!(w.read(list).len(), before.len() - 2);
    w.keys("escape");
    w.keys("ctrl-z");
    w.tick_until("both are back", |w| w.read(list) == before);
    w.tick_until("picked", |w| w.read(|m| m.picked.len() == 2));
    w.keys("ctrl-z");
    w.run_ms(300);
    assert_eq!(w.read(list), before, "nothing is left to bring back");
}

/// The offer ends before the engine lets go of the torrent.
#[gpui_kit::test]
fn an_offer_to_bring_back_ends_with_its_time(cx: &mut TestAppContext) {
    let mut w = open_with(cx, Look::Tablo, Scenario::Plain, Prefs::default(), StartOptions::default());
    let hash = first_hash(&mut w);
    w.update_model(|m, cx| crate::views::list::actions::remove_now(m, vec![hash], cx));
    w.tick_until("the toast", |w| !w.toast_texts().is_empty());
    w.run_ms(60_000);
    assert!(w.toast_texts().is_empty());
    let offered = |w: &mut Win| {
        let model = w.model.clone();
        w.cx.update(|_, cx| model.read(cx).last_gone(cx).is_some())
    };
    assert!(offered(&mut w), "Ctrl+Z still works");
    w.run_ms(600_000);
    assert!(!offered(&mut w));
}

/// The question before a removal: Enter removes from the list, never deletes for good; a tick
/// moves nothing under the pointer; Shift+Del's way opens it ticked, any other never does.
#[gpui_kit::test]
fn enter_never_deletes_for_good(cx: &mut TestAppContext) {
    let mut w = open_with(cx, Look::Tablo, Scenario::Plain, Prefs::default(), StartOptions::default());
    let n = |w: &mut Win| w.read(|m| m.snap.as_ref().unwrap().torrents.len());
    let all = n(&mut w);
    let hashes: Vec<String> = w.read(|m| {
        m.snap.as_ref().unwrap().torrents.iter().take(5).map(|t| t.info_hash.clone()).collect()
    });
    for ask in [hashes[..1].to_vec(), hashes.clone()] {
        w.update_model(|m, cx| m.ask_remove(Some(ask.clone()), cx));
        let at = |w: &mut Win, s: &'static str| w.cx.debug_bounds(s).unwrap();
        let (tick, go) = (at(&mut w, "rm-files"), at(&mut w, "rm-go"));
        w.click_at("rm-files");
        assert_eq!(at(&mut w, "rm-files"), tick, "it stands where it stood");
        assert_eq!(at(&mut w, "rm-go").bottom(), go.bottom());
        // Whatever has the focus, the box or the card.
        w.keys("enter");
        w.update_model(|m, cx| {
            let again = m.removing.clone();
            m.ask_remove(None, cx);
            m.ask_delete(again.unwrap_or_default(), cx);
        });
        w.keys("enter");
        w.run_ms(300);
        assert_eq!(n(&mut w), all, "Enter deletes nothing");
        assert!(w.read(|m| m.removing.is_some()));
        w.keys("escape");
        assert!(w.read(|m| m.removing.is_none()));
    }
    // Ticked last time: unticked now.
    w.update_model(|m, cx| m.ask_remove(Some(hashes[..1].to_vec()), cx));
    w.keys("enter");
    w.tick_until("off the list", |w| n(w) == all - 1);
    w.keys("ctrl-z");
    w.tick_until("back: its files were not asked for", |w| n(w) == all);
    // The button itself deletes, and that does not come back.
    w.update_model(|m, cx| m.ask_delete(hashes[..1].to_vec(), cx));
    w.click_at("rm-go");
    w.tick_until("deleted", |w| n(w) == all - 1);
    w.keys("ctrl-z");
    w.run_ms(500);
    assert_eq!(n(&mut w), all - 1);
}

/// The bulk edit: it shows what is set, gives and takes tags by their chips, says what will
/// change, and sends nothing else.
#[gpui_kit::test]
fn the_bulk_edit_changes_what_was_touched(cx: &mut TestAppContext) {
    let mut w = open_with(cx, Look::Tablo, Scenario::Plain, Prefs::default(), StartOptions::default());
    let hashes: Vec<String> = w.read(|m| {
        m.snap.as_ref().unwrap().torrents.iter().take(3).map(|t| t.info_hash.clone()).collect()
    });
    let of = |w: &mut Win, i: usize| w.read(|m| m.torrent(&hashes[i]).unwrap().clone());
    let call = w.read(|m| {
        let edit = |i: usize, tags: &[&str]| crate::api::TorrentMeta {
            hash: hashes[i].clone(),
            name: None,
            category: Some("Linux".into()),
            tags: tags.iter().map(|t| (*t).to_owned()).collect(),
        };
        m.backend().set_torrents_meta(vec![edit(0, &["old", "iso"]), edit(1, &["old"]), edit(2, &["old"])])
    });
    w.update_model(|m, cx| m.act("tags", call, cx).detach());
    w.tick_until("tags", |w| of(w, 2).tags == ["old"]);
    w.update_model(|m, cx| m.ask_edit(Some(hashes.clone()), cx));
    w.frames(2);
    // Nothing touched: Enter closes nothing and saves nothing.
    assert!(w.read(|m| m.editing.is_some()));
    // «old» goes from all, «iso» to all, and a new one is typed and left in the box.
    w.click_at("ed-tag-take-0");
    w.click_at("ed-tag-give-1");
    let tag = w.find(&["add a tag", "добавить метку"]);
    w.click(&tag);
    w.type_text("new,");
    assert_eq!(tag.value(&mut w.cx), "", "a comma makes a chip");
    w.type_text("last");
    let before: Vec<_> = (0..3).map(|i| of(&mut w, i)).collect();
    w.click_at("ed-go");
    w.tick_until("saved", |w| w.read(|m| m.editing.is_none()));
    for (i, was) in before.iter().enumerate() {
        let now = of(&mut w, i);
        assert_eq!(now.tags, ["iso", "new", "last"]);
        assert_eq!((&now.category, now.share, now.up_limit_kib), (&was.category, was.share, was.up_limit_kib));
    }
    // Opened for the limits they are in sight; an emptied box lifts what was set.
    let set = w.read(|m| m.backend().set_torrent_limits(&hashes[0], Some(700), None, None));
    w.update_model(|m, cx| m.act("limit", set, cx).detach());
    w.tick_until("limited", |w| of(w, 0).up_limit_kib == Some(700));
    let one = vec![hashes[0].clone()];
    w.update_model(|m, cx| m.ask_limits(one, cx));
    w.frames(2);
    let up = w.find(&["no limit", "без предела"]);
    let shown: Vec<String> = w.boxes_on_screen().into_iter().map(|(b, _)| b.value(&mut w.cx)).collect();
    assert!(shown.contains(&"700".to_owned()), "{shown:?}");
    assert!(up.value(&mut w.cx).is_empty());
    w.keys("ctrl-a backspace enter");
    w.tick_until("lifted", |w| of(w, 0).up_limit_kib.is_none());
}

/// The palette by itself, for what it lists.
fn palette_of(w: &mut Win) -> Entity<crate::views::palette::PaletteView> {
    let model = w.model.clone();
    w.cx.update(|_, cx| cx.new(|cx| crate::views::palette::PaletteView::new(model, cx)))
}

/// Every command is found by the words of its name in the other language too.
#[gpui_kit::test]
fn a_command_is_found_in_either_language(cx: &mut TestAppContext) {
    use crate::{i18n::{Lang, set_lang}, text_match::{Fit, fit}};
    let _lang = crate::i18n::TEST_LOCK.lock();
    let mut missing = Vec::new();
    for look in [Look::Tablo, Look::Classic] {
        let mut w = open(cx, look);
        let mut known = |lang: Lang| {
            set_lang(lang);
            let of = palette_of(&mut w);
            w.cx.update(|_, cx| of.read(cx).known(cx))
        };
        let (ru, en) = (known(Lang::Ru), known(Lang::En));
        assert_eq!(ru.len(), en.len());
        for (a, b) in [(&ru, &en), (&en, &ru)] {
            for ((key, title, _), (_, there, words)) in a.iter().zip(b) {
                for w in title.split(|c: char| !c.is_alphanumeric()).filter(|w| w.chars().count() > 3) {
                    let quiet = ["когда", "вместе", "после", "только", "with", "when", "from", "into", "только"];
                    let w = w.to_lowercase();
                    let hit = [there, words].iter().any(|t| fit(t, &w, false).is_some_and(|(f, _)| f > Fit::Typo));
                    if !hit && !quiet.contains(&w.as_str()) {
                        missing.push(format!("{key}: {w}"));
                    }
                }
            }
        }
    }
    missing.sort();
    missing.dedup();
    assert!(missing.is_empty(), "{missing:#?}");
}

/// It opens with what is likely, and the last command run is there the next time.
#[gpui_kit::test]
fn the_palette_opens_with_what_is_likely(cx: &mut TestAppContext) {
    let mut w = open_with(cx, Look::Tablo, Scenario::Plain, Prefs::default(), StartOptions::default());
    let of = palette_of(&mut w);
    let lines = |w: &mut Win| w.cx.update(|_, cx| of.read(cx).lines(cx));
    w.settle();
    let first = lines(&mut w);
    assert!(first.len() <= 14, "{first:#?}");
    let name = w.read(|m| m.selected_torrent().unwrap().name.clone());
    let here: Vec<_> = first.iter().filter(|(g, _)| *g == name).collect();
    assert!((3..=4).contains(&here.len()), "for the selected torrent: {first:#?}");
    // Run from the real one: by its name in the other layout.
    w.keys("ctrl-p");
    w.type_text("cnfnbcnbrf");
    w.frames(2);
    w.keys("enter");
    assert!(w.read(|m| m.stats_open), "«статистика» in the other layout");
    assert_eq!(w.read(|m| m.prefs.palette_recent.clone()), ["Stats"]);
    w.update_model(|m, cx| m.close_stats(cx));
    let now = lines(&mut w);
    assert_eq!(now.len(), first.len() + 1);
    assert_eq!(now[0].0, L("Recent", "Недавнее"), "{now:#?}");
    assert!(now[0].1.contains(L("Stats", "Статистик")), "{now:#?}");
}

/// The arrows and the pointer move the one highlight and build nothing; the pointer that stands
/// still leaves it to the keys.
#[gpui_kit::test]
fn the_palette_has_one_highlight(cx: &mut TestAppContext) {
    let mut w = open_with(cx, Look::Tablo, Scenario::Plain, Prefs::default(), StartOptions::default());
    w.keys("ctrl-p");
    w.frames(2);
    let at = |w: &mut Win, s: &'static str| w.cx.debug_bounds(s).unwrap().center();
    let fourth = at(&mut w, "pal-item-3");
    w.hover_at(fourth);
    w.keys("down");
    // Down to the end, round to the first line, and to the fifth again.
    w.keys("pagedown pagedown down down down down down");
    w.keys("enter");
    assert!(w.read(|m| !m.palette_open));
    let ran = w.read(|m| m.prefs.palette_recent.clone());
    // The same line with the pointer alone.
    w.update_model(|m, _| m.prefs.palette_recent.clear());
    w.update_model(|m, cx| m.close_all_dialogs(cx));
    w.keys("ctrl-p");
    w.frames(2);
    let fifth = at(&mut w, "pal-item-4");
    w.cx.simulate_click(fifth, Modifiers::none());
    w.settle();
    assert_eq!(w.read(|m| m.prefs.palette_recent.clone()), ran);
}

/// F1 and «?» show the keys that work now; a plain key only closes the card, one with Ctrl also
/// works; in a text box «?» is a sign.
#[gpui_kit::test]
fn the_keys_at_hand_open_and_close_with_a_key(cx: &mut TestAppContext) {
    use crate::views::keys_card::{Line, groups};
    for look in [Look::Tablo, Look::Classic] {
        let mut w = open_with(cx, look, Scenario::Plain, Prefs::default(), StartOptions::default());
        let list = |w: &mut Win| {
            let model = w.model.clone();
            w.cx.update(|_, cx| groups(model.read(cx), cx))
        };
        let open = |w: &mut Win| w.read(|m| m.keys_open);
        w.keys("f1");
        assert!(open(&mut w) && w.drawn("keys-card"));
        // Down would take the selection along: it only closes.
        let was = w.read(|m| m.selected_torrent().map(|t| t.info_hash.clone()));
        w.keys("down");
        assert!(!open(&mut w));
        assert_eq!(w.read(|m| m.selected_torrent().map(|t| t.info_hash.clone())), was);
        w.keys("shift-?");
        assert!(open(&mut w), "«?» in any layout");
        w.keys("ctrl-k");
        assert!(!open(&mut w) && w.read(|m| m.search_open), "the one just read works");
        w.keys("f1");
        assert_eq!(list(&mut w).len(), 1, "a dialog has keys of its own");
        w.keys("escape");
        assert!(w.read(|m| m.search_open), "Esc closed the card alone");
        w.keys("escape");
        // Every line has its words, all of them in Settings' list.
        let all: Vec<&str> =
            crate::views::settings::key_groups(2).iter().flat_map(|(_, l)| l.iter().map(|(k, _)| *k)).collect();
        let now = list(&mut w);
        assert_eq!(now.len(), 4, "{look:?}");
        for l in now.iter().flat_map(|(_, l)| l) {
            assert!(!l.what.is_empty() && all.contains(&l.keys), "{look:?}: {}", l.keys);
        }
        let has = |of: &[(String, Vec<Line>)], k: &str| of.iter().any(|(_, l)| l.iter().any(|x| x.keys == k));
        assert_eq!(has(&now, "Ctrl+H"), look == Look::Tablo);
        assert_eq!(has(&now, "Ctrl+J"), look == Look::Classic);
        assert_eq!(has(&now, "Shift+Del"), look == Look::Classic);
        assert!(!has(&now, "Ctrl+Z"), "nothing to bring back");
        let hash = first_hash(&mut w);
        w.update_model(|m, cx| crate::views::list::actions::remove_now(m, vec![hash], cx));
        w.tick_until("the toast", |w| !w.toast_texts().is_empty());
        assert!(has(&list(&mut w), "Ctrl+Z"));
        // In the list's search box the sign is typed.
        w.keys("ctrl-f");
        w.type_text("what?");
        assert!(!open(&mut w));
        w.keys("f1");
        assert!(open(&mut w));
    }
}
