//! The keyboard and the text boxes of the real window, in GPUI's headless test windows: the
//! whole `AppView` on the demo engine (no clock), keys and clicks sent the way Windows sends
//! them, and the test platform's own clipboard (the owner's is never touched).
//!
//! Every text box of the window is found as it is made (`observe_new`), so a test can click
//! into the one it means, by its placeholder, wherever the view that owns it keeps it.

use std::{cell::RefCell, rc::Rc, sync::Arc, time::Duration};

use gpui_kit::{TestAppContext, VisualTestContext};
use gpui_kit::component::input::{InputState, TextareaState};
use gpui_kit::{
    AppContext as _, ClipboardItem, Context, Entity, Focusable as _, Modifiers, Pixels, Point, px,
};

use crate::{
    api::{
        Backend, Kind, ThemePref,
        demo::{DemoBackend, DemoOptions, Scenario},
    },
    app::AppView,
    model::{AppModel, Gate, StartOptions},
    prefs::{Look, Prefs},
};

/// Issue #40: names given to files in the add dialog.
mod add_names;
/// Issue #58: the add dialog alone, while BoltTorrent is in the tray.
mod add_window;
/// The polish of 22 December: every way a torrent gets into the app.
mod polish_add;
/// Round 21: big lists draw only what is in sight.
mod awards;
mod big;
/// Round 25: how much time the speed charts show.
mod chart;
/// Issues #33 and #19: a category's options in Settings.
mod category_rules;
/// Round 21: the details, their share limits, boxes, trackers and HTTP sources.
mod classic;
/// The polish of Classic: rows of each density, the filter line, qBittorrent's keys, the menus.
mod polish_classic;
mod details;
/// Round 13: the chart's marks, Classic's empty pane and toasts, Settings' two groups.
mod marks_and_hints;
/// Seeding through a VPN, off (nothing of it shows) and on.
mod vpn;
/// Round 13, idea 10: the whole window by keyboard.
mod keyboard;
/// Selection, filtering and row commands on the demo engine.
mod languages;
mod list;
/// Issue #37: a torrent's log and a peer's, "Search DHT now".
mod log;
/// Round 25: the road of copies.
mod miles;
/// Issue #16: the page of a qBittorrent on another computer.
mod remote;
/// Issue #60: the ready-made speeds of the menus.
mod speeds;
/// Issue #31: the thumb of every list taken with the mouse.
mod scrollbar;
/// Round 25: Tablo's table.
mod table;
/// Round 14: «Что починить» and the two halves for dropped files.
mod troubles;
/// Round 14, ideas 2 and 4: «Здоровье Эфира» and the health mark in a row.
mod health;
/// New versions of BoltTorrent: Settings, the toasts, restarting alone.
mod updates;
/// The pill of a newer version, the window of its news (22 December 2026).
mod polish_update;
/// Round 21: the add dialogs' queue, "Add links" closed while it adds.
mod dialogs;
/// Round 25: tabs dragged into another order, hidden troubles, no box round what is picked.
mod review25;
/// Round 25: the row menu, the palette, the speed menu, adding and making a torrent.
mod flow25;
/// Rounds 25 and 26: the size of Settings, its table of contents and Appearance's preview.
mod settings;
/// Issue #37: «Экспорт настроек», «Импорт настроек» and what an import changes in the window.
mod settings_file;
/// Round 25: Statistics of one direction alone.
mod stats;
/// Issues #36 and #28: the tracker column in both looks, «Заменить адрес трекера».
mod trackers;
/// Issue #34: files deleted from the disk, the torrent seeding the rest.
mod check_files;
mod delete_files;
/// The window's frame, 2026-12-22: «Освободить место», the tiles, the mini window, the bars.
mod polish_frame;
/// What a review of that polish found where downloads could be lost or come unasked.
mod polish_data;
/// Search and RSS (polish of December 2026).
mod polish_find;
/// Polishing Tablo's list: its bar and buttons, the queue by hand, the calm order, its header.
mod polish_list;
/// The details polished: several picked, why a download is slow, Options that save by themselves.
mod polish_details;
/// The polish of 22 December 2026: what all windows share.
mod polish_feel;
/// Statistics, the journal, what to fix, the remote page (polish of December 2026).
mod polish_rest;
/// What a walk through the window as somebody who only wants a film stumbled over.
mod polish_person;
/// What a design review of the whole window found (December 2026).
mod polish_look;
/// The awards in Statistics (polish of December 2026).
mod polish_awards;
/// Issue #23: every text of the window seen whole, in every language.
mod fit;
/// Polish of 2026-12-22: Settings' search, moves, states with a way out.
mod polish_settings;
/// What the review of the window found: what lies over what, Classic's list under the hand.
mod polish_fix_window;
/// Issue #46: files from links.
mod links;
/// The window's frame on Linux, and its way into the tray.
#[cfg(target_os = "linux")]
mod linux;

/// The text boxes made so far, in the order they were made.
#[derive(Clone, Default)]
struct Boxes {
    lines: Rc<RefCell<Vec<Entity<InputState>>>>,
    areas: Rc<RefCell<Vec<Entity<TextareaState>>>>,
}

struct Win {
    cx: VisualTestContext,
    model: Entity<AppModel>,
    boxes: Boxes,
}

/// A text box: one line or several.
#[derive(Clone)]
enum TextBox {
    Line(Entity<InputState>),
    Area(Entity<TextareaState>),
}

impl TextBox {
    fn value(&self, cx: &mut VisualTestContext) -> String {
        cx.update(|_, cx| match self {
            TextBox::Line(s) => s.read(cx).value().to_string(),
            TextBox::Area(s) => s.read(cx).value().to_string(),
        })
    }

    fn center(&self, cx: &mut VisualTestContext) -> Point<Pixels> {
        cx.update(|_, cx| match self {
            TextBox::Line(s) => s.read(cx).input_bounds().center(),
            TextBox::Area(s) => s.read(cx).input_bounds().center(),
        })
    }

    fn focused(&self, cx: &mut VisualTestContext) -> bool {
        cx.update(|window, cx| match self {
            TextBox::Line(s) => s.focus_handle(cx).is_focused(window),
            TextBox::Area(s) => s.focus_handle(cx).is_focused(window),
        })
    }
}

fn open(cx: &mut TestAppContext, look: Look) -> Win {
    open_with(cx, look, Scenario::Normal, Prefs::default(), StartOptions::default())
}

/// `open` in a scenario of the demo engine, with prefs and start options of the test's own
/// (the look is set over `prefs`).
fn open_with(
    cx: &mut TestAppContext,
    look: Look,
    scenario: Scenario,
    prefs: Prefs,
    start: StartOptions,
) -> Win {
    let backend = DemoBackend::without_clock(DemoOptions {
        scenario,
        reach_none: false,
        awards: None,
        theme: ThemePref::Dark,
        ..Default::default()
    });
    open_on(cx, look, Arc::new(backend), prefs, start)
}

/// Runs `body` in a window with the sizes of Windows and in one with a Mac's (`theme::Fit`),
/// whichever of the two runs the test: what it says must hold on both.
fn on_both(mut body: impl FnMut()) {
    struct Back(bool);
    impl Drop for Back {
        fn drop(&mut self) {
            crate::theme::AS_MAC.set(self.0);
        }
    }
    let _back = Back(crate::theme::AS_MAC.get());
    for mac in [false, true] {
        crate::theme::AS_MAC.set(mac);
        println!("-- {}", if mac { "a Mac's sizes" } else { "the sizes of Windows" });
        body();
    }
}

/// Seeding through a VPN turned on before anything was seeded there (`AppModel::air_on`).
fn air_on() -> Prefs {
    Prefs {
        air: Some(true),
        ..Prefs::default()
    }
}

/// `prefs` with a tab for each of the two networks.
fn split(mut prefs: Prefs) -> Prefs {
    prefs.layout.tabs.merged = false;
    prefs
}

/// `open_with` on a demo engine of the test's own.
fn open_on(
    cx: &mut TestAppContext,
    look: Look,
    backend: Arc<dyn Backend>,
    prefs: Prefs,
    start: StartOptions,
) -> Win {
    // The demo engine answers some calls after a delay on a timer thread of its own.
    cx.executor().allow_parking();
    let boxes = Boxes::default();
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::load_fonts(cx);
        crate::app::bind_keys(cx);
        let lines = boxes.lines.clone();
        cx.observe_new(move |_: &mut InputState, _, cx: &mut Context<InputState>| {
            lines.borrow_mut().push(cx.entity());
        })
        .detach();
        let areas = boxes.areas.clone();
        cx.observe_new(
            move |_: &mut TextareaState, _, cx: &mut Context<TextareaState>| {
                areas.borrow_mut().push(cx.entity());
            },
        )
        .detach();
    });
    let mut prefs = Prefs {
        look: Some(look),
        ..prefs
    };
    // Dialogs come and go at once: the test clock does not run their fades.
    prefs.appearance.motion = crate::appearance::MotionPref::Reduced;
    let model = cx.new(|cx| AppModel::new_with_prefs(backend, prefs, None, start, cx));
    let m = model.clone();
    // The same window on every system: the checks below point at places in it.
    let (w, h) = crate::theme::Fit::DESIGN.window;
    let window = cx.open_window(
        gpui_kit::size(gpui_kit::px(w), gpui_kit::px(h)),
        |window, cx| {
            let view = cx.new(|cx| AppView::new(m, false, true, window, cx));
            let focus = view.read(cx).focus_handle();
            window.focus(&focus, cx);
            gpui_kit::base::Root::new(view, window, cx)
        },
    );
    let mut w = Win {
        cx: VisualTestContext::from_window(window.into(), cx),
        model,
        boxes,
    };
    // The demo engine answers its first calls on a timer of its own thread.
    w.wait(|m| m.snap.is_some());
    w
}

impl Win {
    /// Runs the window until `done` holds for the model (or a busy computer has had twenty seconds).
    fn wait(&mut self, done: impl Fn(&AppModel) -> bool) {
        for _ in 0..2000 {
            self.cx.run_until_parked();
            if self.cx.update(|_, cx| done(self.model.read(cx))) {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("the window never got there");
    }

    fn settle(&mut self) {
        self.cx.run_until_parked();
    }

    fn update_model(&mut self, f: impl FnOnce(&mut AppModel, &mut Context<AppModel>)) {
        let model = self.model.clone();
        self.cx.update(|_, cx| model.update(cx, f));
        self.settle();
    }

    /// `update_model` with what the change returns.
    fn update_model_ret<R>(&mut self, f: impl FnOnce(&mut AppModel, &mut Context<AppModel>) -> R) -> R {
        let model = self.model.clone();
        let r = self.cx.update(|_, cx| model.update(cx, f));
        self.settle();
        r
    }

    fn read<R>(&mut self, f: impl FnOnce(&AppModel) -> R) -> R {
        let model = self.model.clone();
        self.cx.update(|_, cx| f(model.read(cx)))
    }

    /// The text box on screen whose placeholder is one of `names` (the English or the Russian
    /// one); the last one made if several are.
    fn find(&mut self, names: &[&str]) -> TextBox {
        self.settle();
        let lines = self.boxes.lines.borrow().clone();
        let areas = self.boxes.areas.borrow().clone();
        let shown = |b: gpui_kit::Bounds<Pixels>| b.size.width > Pixels::ZERO;
        // The list's search says one word where it has no room for three.
        let called = |p: &str| {
            let whole = match p {
                "Find" => "Find in the list",
                "Найти" => "Найти в списке",
                p => p,
            };
            names.contains(&p) || names.contains(&whole)
        };
        let hit = self.cx.update(|_, cx| {
            let line = lines.iter().rev().find(|s| {
                let s = s.read(cx);
                shown(s.input_bounds()) && called(s.presentation().placeholder().as_ref())
            });
            if let Some(s) = line {
                return Some(TextBox::Line(s.clone()));
            }
            areas
                .iter()
                .rev()
                .find(|s| {
                    let s = s.read(cx);
                    shown(s.input_bounds()) && called(s.presentation().placeholder().as_ref())
                })
                .map(|s| TextBox::Area(s.clone()))
        });
        hit.unwrap_or_else(|| {
            let seen: Vec<String> = self.cx.update(|_, cx| {
                lines
                    .iter()
                    .map(|s| {
                        let s = s.read(cx);
                        format!(
                            "{:?} at {:?}",
                            s.presentation().placeholder(),
                            s.input_bounds()
                        )
                    })
                    .collect()
            });
            panic!("no text box {names:?} on screen; boxes: {seen:#?}")
        })
    }

    /// A click in the middle of a text box, as the mouse does it.
    fn click(&mut self, b: &TextBox) {
        let at = b.center(&mut self.cx);
        self.cx.simulate_click(at, Modifiers::none());
        self.settle();
    }

    fn keys(&mut self, keys: &str) {
        self.cx.simulate_keystrokes(&crate::keys::pressed(keys));
        self.settle();
    }

    fn type_text(&mut self, text: &str) {
        self.cx.simulate_input(text);
        self.settle();
    }

    fn clip(&mut self, text: &str) {
        self.cx
            .write_to_clipboard(ClipboardItem::new_string(text.to_owned()));
    }

    fn clipboard(&mut self) -> Option<String> {
        self.cx.read_from_clipboard().and_then(|c| c.text())
    }

    /// The text boxes drawn in the last frame that take text, with their placeholders.
    fn boxes_on_screen(&mut self) -> Vec<(TextBox, String)> {
        self.settle();
        let lines = self.boxes.lines.borrow().clone();
        let areas = self.boxes.areas.borrow().clone();
        self.cx.update(|window, cx| {
            let mut out = Vec::new();
            for s in &lines {
                let st = s.read(cx);
                if st.focus_handle(cx).is_rendered(window) && st.presentation().is_editable() {
                    out.push((
                        TextBox::Line(s.clone()),
                        st.presentation().placeholder().to_string(),
                    ));
                }
            }
            for s in &areas {
                let st = s.read(cx);
                if st.focus_handle(cx).is_rendered(window) && st.presentation().is_editable() {
                    out.push((
                        TextBox::Area(s.clone()),
                        st.presentation().placeholder().to_string(),
                    ));
                }
            }
            out
        })
    }

    /// Turns the wheel over the box's column until the box sits well inside the window (away
    /// from a dialog's header and footer). False when it never gets there.
    fn bring_into_sight(&mut self, b: &TextBox, vp: gpui_kit::Size<Pixels>) -> bool {
        let (top, bottom) = (px(160.), vp.height - px(110.));
        let mut last = None;
        for _ in 0..60 {
            let c = b.center(&mut self.cx);
            let box_top = self.cx.update(|_, cx| match b {
                TextBox::Line(s) => s.read(cx).input_bounds().top(),
                TextBox::Area(s) => s.read(cx).input_bounds().top(),
            });
            // Its top too: a tall box half under a dialog's header takes no click there.
            if box_top >= top && c.y <= bottom && c.x > Pixels::ZERO && c.x < vp.width {
                return true;
            }
            // Its box will not scroll further: the last box of a page sits at its bottom.
            if last == Some(c) {
                return c.y > Pixels::ZERO && c.y < vp.height - px(20.);
            }
            last = Some(c);
            let dy = if c.y > bottom { -60. } else { 40. };
            // Just beside the box, as near as the window allows: over the box's own scrolled
            // column, not over the box (a text area with more text than room keeps the wheel).
            let bounds = self.cx.update(|_, cx| match b {
                TextBox::Line(s) => s.read(cx).input_bounds(),
                TextBox::Area(s) => s.read(cx).input_bounds(),
            });
            // Above: from the middle of the window, below a dialog's header.
            let y = if c.y > bottom {
                bounds.top() - px(10.)
            } else {
                (bounds.bottom() + px(10.)).max(vp.height / 2.)
            };
            let at = gpui_kit::point(c.x.clamp(px(10.), vp.width - px(10.)), y.clamp(top, bottom));
            self.cx.simulate_event(gpui_kit::ScrollEvent {
                position: at,
                delta: gpui_kit::ScrollDelta::Pixels(gpui_kit::point(px(0.), px(dy))),
                modifiers: Modifiers::none(),
                touch_phase: gpui_kit::TouchPhase::Moved,
                source: gpui_kit::ScrollSource::Pointer,
            });
            self.settle();
        }
        false
    }

    fn rendered(&mut self, b: &TextBox) -> bool {
        self.cx.update(|window, cx| match b {
            TextBox::Line(s) => s.focus_handle(cx).is_rendered(window),
            TextBox::Area(s) => s.focus_handle(cx).is_rendered(window),
        })
    }

    fn masked(&mut self, b: &TextBox) -> bool {
        self.cx.update(|_, cx| match b {
            TextBox::Line(s) => s.read(cx).presentation().is_masked(),
            TextBox::Area(s) => s.read(cx).presentation().is_masked(),
        })
    }

    /// Every text box on screen, one after another: a click puts the caret in it, Ctrl+A and
    /// Ctrl+V replace its text with the clipboard's, Ctrl+A and Ctrl+C copy it back, Ctrl+Z
    /// undoes the paste; then its text is put back. What goes wrong is added to `out`, with
    /// `place` and the box's placeholder. Returns how many boxes were checked.
    fn sweep(&mut self, place: &str, out: &mut Vec<String>) -> usize {
        self.sweep_except(place, &[], out)
    }

    /// `sweep`, leaving out `under`: the boxes of what lies under a dialog.
    fn sweep_except(&mut self, place: &str, under: &[TextBox], out: &mut Vec<String>) -> usize {
        let id = |b: &TextBox| match b {
            TextBox::Line(s) => s.entity_id(),
            TextBox::Area(s) => s.entity_id(),
        };
        let under: Vec<_> = under.iter().map(id).collect();
        let boxes: Vec<_> = self
            .boxes_on_screen()
            .into_iter()
            .filter(|(b, _)| !under.contains(&id(b)))
            .collect();
        let vp = self.cx.update(|window, _| window.viewport_size());
        let mut n = 0;
        for (b, name) in boxes {
            // A box before it may have changed what is on screen (a search narrowing a list).
            if !self.rendered(&b) {
                continue;
            }
            n += 1;
            let label = format!("{place}: «{}»", name.replace('\n', "⏎"));
            let before = b.value(&mut self.cx);
            // The wheel brings it well inside the window first: a click beside a dialog's card
            // (on a box cut off by its scrolled column) would close the dialog.
            if self.bring_into_sight(&b, vp) {
                let at = b.center(&mut self.cx);
                self.cx.simulate_click(at, Modifiers::none());
                self.settle();
                if !b.focused(&mut self.cx) {
                    out.push(format!(
                        "{label}: a click in it does not put the caret there"
                    ));
                }
            } else {
                out.push(format!(
                    "{label}: out of sight, and the wheel does not bring it in"
                ));
            }
            if !b.focused(&mut self.cx) {
                let b2 = b.clone();
                self.cx.update(|window, cx| match &b2 {
                    TextBox::Line(s) => s.update(cx, |s, cx| s.focus(window, cx)),
                    TextBox::Area(s) => s.update(cx, |s, cx| s.focus(window, cx)),
                });
                self.settle();
                if !b.focused(&mut self.cx) {
                    out.push(format!("{label}: cannot take the focus at all"));
                    continue;
                }
            }
            self.clip("42");
            self.keys("ctrl-a ctrl-v");
            let pasted = b.value(&mut self.cx);
            if pasted != "42" {
                out.push(format!(
                    "{label}: Ctrl+A, Ctrl+V gave {pasted:?} (was {before:?})"
                ));
                continue;
            }
            if !b.focused(&mut self.cx) {
                out.push(format!("{label}: the paste took the focus away"));
                continue;
            }
            if !self.masked(&b) {
                self.clip("");
                self.keys("ctrl-a ctrl-c");
                let copied = self.clipboard();
                if copied.as_deref() != Some("42") {
                    out.push(format!("{label}: Ctrl+A, Ctrl+C copied {copied:?}"));
                }
            }
            self.keys("ctrl-z");
            let undone = b.value(&mut self.cx);
            if undone == "42" && !before.is_empty() {
                out.push(format!("{label}: Ctrl+Z did not undo the paste"));
            }
            // Its own text back.
            if b.value(&mut self.cx) != before {
                if before.is_empty() {
                    self.keys("ctrl-a backspace");
                } else {
                    self.clip(&before);
                    self.keys("ctrl-a ctrl-v");
                }
            }
        }
        n
    }
}

/// Fails with every problem `sweep` found.
fn assert_clean(out: Vec<String>) {
    assert!(
        out.is_empty(),
        "{} problem(s):\n{}",
        out.len(),
        out.join("\n")
    );
}

const MAGNET: &str = "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567&dn=test";
/// The placeholder of «Add links» (`views::dialogs::links`).
const PEERS_PLACEHOLDER: &str = "203.0.113.7:51413\n[2001:db8::1]:6881";
const LINK_PLACEHOLDERS: [&str; 2] = ["magnet:?… or any https:// link", "magnet:?… или ссылка https://"];

#[gpui_kit::test]
fn ctrl_v_pastes_into_the_list_search_tablo(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    let search = w.find(&["Find in the list", "Найти в списке"]);
    w.click(&search);
    assert!(
        search.focused(&mut w.cx),
        "the click focuses the search box"
    );
    w.clip("ubuntu");
    w.keys("ctrl-v");
    assert_eq!(search.value(&mut w.cx), "ubuntu");
    assert_eq!(w.read(|m| m.search.clone()), "ubuntu");
    // A magnet link on the clipboard is still text in a text box: no add dialog.
    w.keys("ctrl-a");
    w.clip(MAGNET);
    w.keys("ctrl-v");
    assert_eq!(search.value(&mut w.cx), MAGNET);
    assert!(
        w.read(|m| m.gate.is_none()),
        "Ctrl+V in a text box opens nothing"
    );
}

#[gpui_kit::test]
fn ctrl_v_outside_a_text_box_still_adds_the_link(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    w.clip(MAGNET);
    w.keys("ctrl-v");
    assert!(
        w.read(|m| m.gate.is_some()),
        "a magnet pasted on the window opens the add dialog"
    );
}

/// A click on the first row of the list: it takes the focus (and the keys of a listbox).
fn click_first_row(w: &mut Win, look: Look) {
    let below = match look {
        Look::Tablo => w.find(&["Find in the list", "Найти в списке"]),
        Look::Classic => w.find(&["Filter torrents", "Фильтр раздач"]),
    };
    let at = below.center(&mut w.cx);
    let row = gpui_kit::point(
        px(300.),
        at.y + px(if look == Look::Tablo { 28. } else { 90. }),
    );
    w.cx.simulate_click(row, Modifiers::none());
    w.settle();
}

#[gpui_kit::test]
fn ctrl_v_on_the_focused_list_adds_the_link_in_both_looks(cx: &mut TestAppContext) {
    for look in [Look::Tablo, Look::Classic] {
        let mut w = open(cx, look);
        click_first_row(&mut w, look);
        let (focused, root) = w.cx.update(|window, cx| {
            let root = window
                .root::<gpui_kit::base::Root>()
                .flatten()
                .and_then(|r| r.read(cx).view().clone().downcast::<AppView>().ok())
                .map(|v| v.read(cx).focus_handle());
            (window.focused(cx), root)
        });
        assert!(
            focused.is_some() && focused != root,
            "{look:?}: a row click focuses the list, not the window"
        );
        w.clip(MAGNET);
        w.keys("ctrl-v");
        assert!(
            w.read(|m| m.gate.is_some()),
            "{look:?}: a magnet pasted on the list opens the add dialog"
        );
    }
}

#[gpui_kit::test]
fn ctrl_v_pastes_into_a_dialog_text_area(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    let hash = first_hash(&mut w);
    w.update_model(|m, cx| m.ask_add_peers(Some(hash), cx));
    let area = w.find(&[PEERS_PLACEHOLDER]);
    w.click(&area);
    assert!(area.focused(&mut w.cx), "the click focuses the text area");
    w.clip(MAGNET);
    w.keys("ctrl-v");
    assert_eq!(area.value(&mut w.cx), MAGNET);
    // Copy, cut, undo.
    w.clip("");
    w.keys("ctrl-a ctrl-c");
    assert_eq!(w.clipboard().as_deref(), Some(MAGNET));
    w.keys("ctrl-x");
    assert_eq!(area.value(&mut w.cx), "");
    w.keys("ctrl-z");
    assert_eq!(area.value(&mut w.cx), MAGNET);
    assert!(w.read(|m| m.add_peers_for.is_some()), "the dialog stays open");
}

#[gpui_kit::test]
fn typing_in_settings_keeps_the_focus(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    w.update_model(|m, cx| m.open_settings(true, None, cx));
    let find = w.find(&["Find a setting", "Найти настройку"]);
    w.click(&find);
    assert!(
        find.focused(&mut w.cx),
        "a click in the box leaves the caret there"
    );
    w.type_text("port");
    assert_eq!(find.value(&mut w.cx), "port");
    w.clip("speed");
    w.keys("ctrl-a ctrl-v");
    assert_eq!(find.value(&mut w.cx), "speed");
}

#[gpui_kit::test]
fn ctrl_v_pastes_into_the_classic_filter(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Classic);
    let find = w.find(&["Filter torrents", "Фильтр раздач"]);
    w.click(&find);
    assert!(find.focused(&mut w.cx));
    w.clip("fedora");
    w.keys("ctrl-v");
    assert_eq!(w.read(|m| m.search.clone()), "fedora");
    // Esc empties it and goes back to the table.
    w.keys("escape");
    assert_eq!(w.read(|m| m.search.clone()), "");
    assert!(!find.focused(&mut w.cx));
}

#[gpui_kit::test]
fn escape_in_the_list_search_empties_it(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    let search = w.find(&["Find in the list", "Найти в списке"]);
    w.click(&search);
    w.type_text("arch");
    assert_eq!(w.read(|m| m.search.clone()), "arch");
    w.keys("escape");
    assert_eq!(w.read(|m| m.search.clone()), "");
}

#[gpui_kit::test]
fn escape_closes_only_the_dialog_on_top(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    w.update_model(|m, cx| m.open_search(true, cx));
    // Its "Plugins…" button opens the plugins dialog over it.
    w.update_model(|m, cx| m.open_plugins(true, cx));
    w.keys("escape");
    let (plugins, search) = w.read(|m| (m.plugins_open, m.search_open));
    assert!(
        !plugins && search,
        "plugins open: {plugins}, search open: {search}"
    );
    w.keys("escape");
    assert!(w.read(|m| !m.search_open));
}

#[gpui_kit::test]
fn shortcuts_work_again_after_a_dialog_with_a_focused_box_closes(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    w.update_model(|m, cx| m.open_links(Some(String::new()), cx));
    let link = w.find(&LINK_PLACEHOLDERS);
    w.click(&link);
    w.keys("escape");
    assert!(
        w.read(|m| m.gate.is_none()),
        "Esc in the box closes the dialog"
    );
    // The dialog has gone with the focused box: the window keeps the keys.
    w.keys("ctrl-k");
    assert!(
        w.read(|m| m.search_open),
        "Ctrl+K opens the search afterwards"
    );
}

#[gpui_kit::test]
fn tab_stays_inside_the_dialog(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    let under: Vec<TextBox> = w.boxes_on_screen().into_iter().map(|(b, _)| b).collect();
    assert!(!under.is_empty(), "the list's search box is under the dialog");
    for (place, show) in [
        (
            "Settings",
            Box::new(|m: &mut AppModel, cx: &mut Context<AppModel>| {
                m.open_settings(true, Some(crate::model::SettingsSection::Notifications), cx)
            }) as Box<dyn Fn(&mut AppModel, &mut Context<AppModel>)>,
        ),
        ("Create", Box::new(|m, cx| m.open_create(true, cx))),
        ("Log", Box::new(|m, cx| m.open_logs(true, cx))),
        ("Search", Box::new(|m, cx| m.open_search(true, cx))),
    ] {
        w.update_model(|m, cx| show(m, cx));
        for i in 0..12 {
            w.keys("tab");
            for b in &under {
                assert!(
                    !b.focused(&mut w.cx),
                    "{place}: Tab number {} went to a box under the dialog",
                    i + 1
                );
            }
        }
        w.keys("escape");
        w.update_model(|m, cx| {
            m.close_all_dialogs(cx);
        });
    }
}

#[gpui_kit::test]
fn escape_closes_a_question_before_the_dialog_under_it(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    w.update_model(|m, cx| m.open_settings(true, None, cx));
    w.update_model(|m, cx| {
        m.win.confirm = Some(crate::views::session_ctl::Confirm {
            title: "Quit?".into(),
            about: None,
            text: "".into(),
            ok: "Quit".into(),
            danger: false,
            run: std::rc::Rc::new(|_, _| {}),
            other: None,
        });
        cx.notify();
    });
    w.keys("escape");
    assert!(
        w.read(|m| m.win.confirm.is_none() && m.settings_open),
        "Esc answers the question on top and leaves Settings open"
    );
    // With the focus nowhere in the question (the window's own), the same.
    w.update_model(|m, cx| {
        m.win.confirm = Some(crate::views::session_ctl::Confirm {
            title: "Quit?".into(),
            about: None,
            text: "".into(),
            ok: "Quit".into(),
            danger: false,
            run: std::rc::Rc::new(|_, _| {}),
            other: None,
        });
        cx.notify();
    });
    w.cx.update(|window, cx| window.blur(cx));
    w.settle();
    w.keys("escape");
    assert!(
        w.read(|m| m.win.confirm.is_none() && m.settings_open),
        "Esc reaching the window answers the question first"
    );
}

#[gpui_kit::test]
fn the_palette_runs_what_is_typed_and_pasted(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    w.keys("ctrl-p");
    assert!(w.read(|m| m.palette_open));
    w.clip("RSS");
    w.keys("ctrl-v");
    let pal = w.find(&[
        "A command, a setting or a torrent",
        "Команда, настройка или раздача",
    ]);
    assert_eq!(pal.value(&mut w.cx), "RSS");
    w.keys("enter");
    assert!(
        w.read(|m| !m.palette_open && m.rss_open),
        "Enter runs the first command found"
    );
}

#[gpui_kit::test]
fn enter_starts_a_line_and_ctrl_enter_adds_the_peers(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    let hash = first_hash(&mut w);
    w.update_model(|m, cx| m.ask_add_peers(Some(hash), cx));
    let area = w.find(&[PEERS_PLACEHOLDER]);
    w.click(&area);
    let (first, second) = ("203.0.113.7:1", "203.0.113.8:2");
    w.clip(first);
    w.keys("ctrl-v enter");
    w.clip(second);
    w.keys("ctrl-v");
    assert_eq!(area.value(&mut w.cx), format!("{first}\n{second}"));
    assert!(w.read(|m| m.add_peers_for.is_some()), "Enter only starts a new line");
    w.keys("ctrl-enter");
    w.wait(|m| m.add_peers_for.is_none());
}

#[gpui_kit::test]
fn tab_stays_in_the_lock_screen(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    let under: Vec<TextBox> = w.boxes_on_screen().into_iter().map(|(b, _)| b).collect();
    w.update_model(|m, cx| crate::views::session_ctl::set_locked(m, true, cx));
    let pass = w.find(&["Password", "Пароль"]);
    assert!(pass.focused(&mut w.cx), "the lock puts the caret in its box");
    for i in 0..6 {
        w.keys("tab");
        for b in &under {
            assert!(
                !b.focused(&mut w.cx),
                "Tab number {} went to a box under the lock",
                i + 1
            );
        }
    }
    // Keys of the list under it change nothing either.
    let before = w.read(|m| m.search.clone());
    w.type_text("abc");
    assert_eq!(w.read(|m| m.search.clone()), before);
}

fn first_hash(w: &mut Win) -> String {
    w.read(|m| {
        m.snap
            .as_ref()
            .and_then(|s| s.torrents.first())
            .map(|t| t.info_hash.clone())
            .expect("the demo has torrents")
    })
}

#[gpui_kit::test]
fn every_box_of_both_main_layouts_takes_text(cx: &mut TestAppContext) {
    let mut out = Vec::new();
    let mut w = open(cx, Look::Tablo);
    let n = w.sweep("Tablo", &mut out);
    assert!(n >= 1, "Tablo shows its search box");
    w.update_model(|m, cx| m.set_look(Look::Classic, cx));
    let n = w.sweep("Classic", &mut out);
    assert!(n >= 1, "Classic shows its filter box");
    assert_clean(out);
}

#[gpui_kit::test]
fn every_box_of_every_settings_section_takes_text(cx: &mut TestAppContext) {
    let mut out = Vec::new();
    let mut w = open(cx, Look::Tablo);
    let under: Vec<TextBox> = w.boxes_on_screen().into_iter().map(|(b, _)| b).collect();
    let mut total = 0;
    for sec in crate::model::SettingsSection::ALL {
        w.update_model(|m, cx| m.open_settings(true, Some(sec), cx));
        total += w.sweep_except(&format!("Settings → {sec:?}"), &under, &mut out);
    }
    assert!(total > 10, "only {total} boxes in Settings");
    assert_clean(out);
}

#[gpui_kit::test]
fn every_box_of_the_dialogs_takes_text(cx: &mut TestAppContext) {
    let mut out = Vec::new();
    let mut w = open(cx, Look::Tablo);
    let hash = first_hash(&mut w);
    type Step = Box<dyn Fn(&mut AppModel, &mut Context<AppModel>)>;
    let gate = |source: Option<crate::api::Source>| -> Step {
        Box::new(move |m, cx| {
            m.open_gate(
                Some(Gate {
                    kind: Kind::Intake,
                    source: source.clone(),
                }),
                cx,
            )
        })
    };
    let h1 = hash.clone();
    let h2 = hash.clone();
    let places: Vec<(&str, Step, Step)> = vec![
        (
            "Add (first step)",
            gate(None),
            Box::new(|m, cx| m.open_gate(None, cx)),
        ),
        (
            "Add (a magnet)",
            gate(crate::model::source_of(MAGNET)),
            Box::new(|m, cx| m.open_gate(None, cx)),
        ),
        (
            "Create",
            Box::new(|m, cx| m.open_create(true, cx)),
            Box::new(|m, cx| m.open_create(false, cx)),
        ),
        (
            "Edit torrents",
            Box::new(move |m, cx| m.ask_edit(Some(vec![h1.clone()]), cx)),
            Box::new(|m, cx| m.ask_edit(None, cx)),
        ),
        (
            "Add peers",
            Box::new(move |m, cx| m.ask_add_peers(Some(h2.clone()), cx)),
            Box::new(|m, cx| m.ask_add_peers(None, cx)),
        ),
        (
            "Log",
            Box::new(|m, cx| m.open_logs(true, cx)),
            Box::new(|m, cx| m.open_logs(false, cx)),
        ),
        (
            "RSS",
            Box::new(|m, cx| m.open_rss(true, cx)),
            Box::new(|m, cx| m.open_rss(false, cx)),
        ),
        (
            "Search",
            Box::new(|m, cx| m.open_search(true, cx)),
            Box::new(|m, cx| m.open_search(false, cx)),
        ),
        (
            "Search plugins",
            Box::new(|m, cx| m.open_plugins(true, cx)),
            Box::new(|m, cx| m.open_plugins(false, cx)),
        ),
        (
            "Palette",
            Box::new(|m, cx| m.toggle_palette(cx)),
            Box::new(|m, cx| m.toggle_palette(cx)),
        ),
        (
            "Lock",
            Box::new(|m, cx| crate::views::session_ctl::set_locked(m, true, cx)),
            Box::new(|m, cx| crate::views::session_ctl::set_locked(m, false, cx)),
        ),
    ];
    for (place, show, hide) in places {
        let under: Vec<TextBox> = w.boxes_on_screen().into_iter().map(|(b, _)| b).collect();
        w.update_model(|m, cx| show(m, cx));
        let n = w.sweep_except(place, &under, &mut out);
        // A magnet waits for its metadata, and the plugins list has no box of its own.
        if n == 0 && !matches!(place, "Add (a magnet)" | "Search plugins") {
            out.push(format!("{place}: no text box on screen"));
        }
        w.update_model(|m, cx| hide(m, cx));
    }
    assert_clean(out);
}

#[gpui_kit::test]
fn every_box_of_the_details_takes_text_in_both_looks(cx: &mut TestAppContext) {
    let mut out = Vec::new();
    let mut w = open(cx, Look::Tablo);
    let hash = first_hash(&mut w);
    for tab in crate::model::DetailsTab::ALL {
        let h = hash.clone();
        w.update_model(|m, cx| m.open_details(Some(h), Some(tab), cx));
        w.sweep(&format!("Tablo details → {tab:?}"), &mut out);
    }
    w.update_model(|m, cx| m.set_look(Look::Classic, cx));
    for tab in crate::model::PaneTab::ALL {
        let h = hash.clone();
        w.update_model(|m, cx| {
            m.select(Some(h), cx);
            m.pane_tab = tab;
            cx.notify();
        });
        w.sweep(&format!("Classic pane → {tab:?}"), &mut out);
    }
    assert_clean(out);
}

// ---- Settings, «Группы» (round 11) ---------------------------------------------------------

impl Win {
    /// A click in the middle of the element drawn with `debug_selector(selector)`.
    fn click_at(&mut self, selector: &'static str) {
        self.settle();
        let b = self
            .cx
            .debug_bounds(selector)
            .unwrap_or_else(|| panic!("nothing drawn as {selector}"));
        self.cx.simulate_click(b.center(), Modifiers::none());
        self.settle();
    }

    /// Presses «Отменить» in the toast until `done`. The look is one for the whole process: a test
    /// beside this one may have the motion on, and then the toast can move between the look at it
    /// and the press.
    fn undo_until(&mut self, what: &str, done: impl Fn(&mut Win) -> bool) {
        self.tick_until(what, |w| {
            if !done(w) && w.drawn("set-saved-undo") {
                w.click_at("set-saved-undo");
            }
            done(w)
        });
    }

    /// The placeholders of the boxes that take text on screen.
    fn placeholders(&mut self) -> Vec<String> {
        self.boxes_on_screen().into_iter().map(|(_, p)| p).collect()
    }
}

#[gpui_kit::test]
fn settings_search_finds_rows_and_enter_opens_their_page(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    w.update_model(|m, cx| {
        m.open_settings(true, Some(crate::model::SettingsSection::Connections), cx)
    });
    // Connections shows the queue's box (empty means 3).
    assert!(w.placeholders().contains(&"3".to_owned()));
    let find = w.find(&["Find a setting", "Найти настройку"]);
    w.click(&find);
    let word = match crate::i18n::lang() {
        crate::i18n::Lang::En => "minimum",
        _ => "минимум",
    };
    w.type_text(word);
    // The rows that answer, from Downloads, live: the minimum's box (empty means 2); the queue
    // of Connections does not answer.
    let shown = w.placeholders();
    assert!(
        shown.contains(&"2".to_owned()) && !shown.contains(&"3".to_owned()),
        "boxes while searching: {shown:?}"
    );
    assert!(
        w.cx.debug_bounds("set-disk-guard").is_some(),
        "the minimum brings its switch along"
    );
    assert!(
        w.cx.debug_bounds("set-dl-dir").is_none(),
        "a row that does not answer is left out"
    );
    // Enter opens the page of the first result, the search emptied.
    w.keys("enter");
    assert_eq!(
        w.read(|m| m.settings_section),
        crate::model::SettingsSection::Downloads
    );
    assert_eq!(find.value(&mut w.cx), "");
    assert!(w.cx.debug_bounds("set-dl-dir").is_some(), "the whole page is back");
}

/// Settings F5/F6: the search the window runs (every page's rows, its groups' headings), with
/// the words people type: «лимит», «скорость», «рейтинг», «страна». The old test asked only
/// the sections' keywords, which the row search no longer read, and stayed green.
#[gpui_kit::test]
fn settings_search_finds_limits_ratio_and_peer_countries(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    w.update_model(|m, cx| m.open_settings(true, None, cx));
    let find = w.find(&["Find a setting", "Найти настройку"]);
    let ru = crate::i18n::lang() == crate::i18n::Lang::Ru;
    let cases: [(&str, &str, &[&'static str]); 6] = [
        ("limit", "лимит", &["set-num-Up", "set-num-Down", "set-num-AltUp"]),
        ("speed", "скорость", &["set-num-Up", "set-num-Down"]),
        ("ratio", "рейтинг", &["set-ratio-row"]),
        ("geoip", "geoip", &["set-peer-countries"]),
        ("country", "страна", &["set-peer-countries"]),
        ("dns", "хост", &["set-peer-hosts"]),
    ];
    for (en, ru_word, ids) in cases {
        let word = if ru { ru_word } else { en };
        w.click(&find);
        w.keys("ctrl-a backspace");
        w.type_text(word);
        for id in ids {
            assert!(w.cx.debug_bounds(id).is_some(), "«{word}» finds {id}");
        }
    }
}

/// Settings F8: a ratio set elsewhere (the Web UI: 1.2×) is shown as chosen, not as nothing.
#[gpui_kit::test]
fn a_ratio_set_elsewhere_shows_as_its_own_segment(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    w.update_model(|m, cx| {
        m.open_settings(true, Some(crate::model::SettingsSection::Connections), cx)
    });
    assert!(w.cx.debug_bounds("set-ratio-own").is_none(), "2.0× is one of the choices");
    let call = w.read(|m| m.backend().set_default_ratio(Some(1.2)));
    w.update_model(|m, cx| m.act("ratio", call, cx).detach());
    w.settle();
    assert!(w.cx.debug_bounds("set-ratio-own").is_some(), "1.2× shows as chosen");
}

/// Settings F11: Intake's port is set from the window, as Air's is (it was config.toml only).
#[gpui_kit::test]
fn intakes_port_is_set_with_its_own_box(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    w.update_model(|m, cx| {
        m.open_settings(true, Some(crate::model::SettingsSection::Network), cx)
    });
    let before = w.read(|m| m.snap.as_ref().and_then(|s| s.settings.intake_port));
    let shown = before.map_or_else(|| "6881".to_owned(), |n| n.to_string());
    let b = w.find(&["6881"]);
    // Low on a long page (below the fold of the test window): focused as a Tab would.
    if let TextBox::Line(s) = &b {
        w.cx.update(|window, cx| s.update(cx, |s, cx| s.focus(window, cx)));
    }
    w.settle();
    assert_eq!(b.value(&mut w.cx), shown, "the port in use stands in the box");
    w.keys("ctrl-a");
    w.type_text("51001");
    assert_eq!(b.value(&mut w.cx), "51001", "typed into the box");
    w.keys("enter");
    w.settle();
    let after = w.read(|m| m.snap.as_ref().and_then(|s| s.settings.intake_port));
    assert_eq!(after, Some(51001), "Enter in the box is its «Set»");
    assert_ne!(
        w.read(|m| m.snap.as_ref().and_then(|s| s.settings.air_port)),
        Some(51001),
        "Air's port stays"
    );
}

// ---- Settings, round 12: «Подписи» and «Справка рядом» -------------------------------------

impl Win {
    /// Whether anything is drawn as `selector` now.
    fn drawn(&mut self, selector: &'static str) -> bool {
        self.settle();
        self.cx.debug_bounds(selector).is_some()
    }

    /// Runs the test clock (timers: the bulk reset steps every 80 ms) and the demo engine's
    /// thread until `done` holds.
    fn tick_until(&mut self, what: &str, mut done: impl FnMut(&mut Win) -> bool) {
        for i in 0..2000 {
            // Half a minute of the test clock is enough for any timer; after it only the engine's thread is waited for.
            self.cx.executor().advance_clock(Duration::from_millis(if i < 300 { 100 } else { 1 }));
            self.cx.run_until_parked();
            if done(self) {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("never: {what}");
    }

    fn settings_open(&mut self) -> bool {
        self.read(|m| m.settings_open)
    }

    /// `n` frames drawn anew (what the window's animation frames do on screen).
    fn frames(&mut self, n: usize) {
        for _ in 0..n {
            self.cx.update(|window, _| window.refresh());
            self.settle();
        }
    }

    /// Scrolls the page with the wheel until what is drawn as `selector` is in sight, below the
    /// dialog's header.
    fn scroll_to(&mut self, selector: &'static str) {
        let vp = self.cx.update(|window, _| window.viewport_size());
        let (top, bottom) = (px(160.), vp.height - px(110.));
        for _ in 0..80 {
            self.settle();
            let b = self
                .cx
                .debug_bounds(selector)
                .unwrap_or_else(|| panic!("nothing drawn as {selector}"));
            if b.top() >= top && b.bottom() <= bottom {
                return;
            }
            let dy = if b.bottom() > bottom { -80. } else { 60. };
            let at = gpui_kit::point(b.center().x, vp.height / 2.);
            self.cx.simulate_event(gpui_kit::ScrollEvent {
                position: at,
                delta: gpui_kit::ScrollDelta::Pixels(gpui_kit::point(px(0.), px(dy))),
                modifiers: Modifiers::none(),
                touch_phase: gpui_kit::TouchPhase::Moved,
                source: gpui_kit::ScrollSource::Pointer,
            });
        }
        panic!("{selector} never came into sight");
    }
}

/// The «?» after «Пиров всего»: a click opens its card, Esc closes it (not Settings), Enter and
/// Space on the focused «?» open and close it, Tab reaches it, a press beside the card closes
/// it, a second press on the «?» too.
#[gpui_kit::test]
fn the_help_card_opens_and_closes_by_mouse_and_keys(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    w.update_model(|m, cx| {
        m.open_settings(true, Some(crate::model::SettingsSection::Network), cx)
    });
    let q = "set-num-PeersGlobal-help";
    assert!(!w.drawn("set-help-card"), "no card before a press");
    w.scroll_to(q);
    w.click_at(q);
    assert!(w.drawn("set-help-card"), "a click on «?» opens the card");
    w.keys("escape");
    assert!(!w.drawn("set-help-card"), "Esc closes the card");
    assert!(w.settings_open(), "… and only the card");
    // The click left the focus on the «?»: the keys work it.
    w.press("enter");
    assert!(w.drawn("set-help-card"), "Enter on the focused «?» opens it");
    w.press("space");
    assert!(!w.drawn("set-help-card"), "Space closes it again");
    w.keys("shift-tab");
    w.keys("tab");
    w.press("enter");
    assert!(w.drawn("set-help-card"), "Tab comes back to the «?»");
    // A press beside the card (the page's header) closes it.
    w.click_at("set-frame-head");
    assert!(!w.drawn("set-help-card"), "a press beside the card closes it");
    assert!(w.settings_open());
    w.click_at(q);
    assert!(w.drawn("set-help-card"));
    w.click_at(q);
    assert!(!w.drawn("set-help-card"), "a second press on «?» closes it");
}

/// «Изменено вами»: the rows changed on any page are listed with «Вернуть»; «Вернуть» puts one
/// back; «Вернуть всё» puts back the rest, one after another, and its «Отменить» brings them
/// back.
#[gpui_kit::test]
fn changed_by_you_lists_resets_one_and_resets_all_with_undo(cx: &mut TestAppContext) {
    fn ask_remove(m: &AppModel) -> bool {
        m.app.as_ref().is_some_and(|a| a.behaviour.confirm_remove)
    }
    fn guard(m: &AppModel) -> bool {
        m.app.as_ref().is_some_and(|a| a.disk_guard)
    }
    let mut w = open(cx, Look::Classic);
    let ask0 = w.read(ask_remove);
    assert!(w.read(guard), "the demo starts with the guard on");
    // Two changes, on two pages, through two kinds of saver.
    w.update_model(|m, cx| {
        m.open_settings(true, Some(crate::model::SettingsSection::General), cx)
    });
    w.scroll_to("set-confirm-remove");
    w.click_at("set-confirm-remove");
    assert_ne!(w.read(ask_remove), ask0);
    w.update_model(|m, cx| {
        m.open_settings(true, Some(crate::model::SettingsSection::Downloads), cx)
    });
    w.scroll_to("set-disk-guard");
    w.click_at("set-disk-guard");
    w.wait(|m| !guard(m));

    w.click_at("set-nav-changed");
    assert!(w.drawn("set-confirm-remove-reset"), "the General row is listed");
    assert!(w.drawn("set-disk-guard-reset"), "the Downloads row is listed");
    // «Вернуть» on one row: only that one goes back, and leaves the list.
    w.scroll_to("set-confirm-remove-reset");
    w.click_at("set-confirm-remove-reset");
    assert_eq!(w.read(ask_remove), ask0, "«Вернуть» puts the row back");
    assert!(!w.drawn("set-confirm-remove-reset"), "a row put back leaves the list");
    assert!(w.drawn("set-disk-guard-reset"), "the other stays");
    // «Вернуть всё»: the rest, one after another, then the toast with «Отменить».
    w.click_at("set-reset-all");
    w.tick_until("everything is back", |w| w.read(guard) && w.drawn("set-saved-undo"));
    assert!(!w.drawn("set-disk-guard-reset"), "nothing left to list");
    // The toast rises by the real clock when a test beside this one has the motion on.
    let mut at = None;
    w.tick_until("the toast stands still", |w| {
        w.frames(1);
        std::thread::sleep(Duration::from_millis(20));
        let was = at.replace(w.cx.debug_bounds("set-saved-undo"));
        was.is_some() && was == at
    });
    w.undo_until("«Отменить» took the press and the guard is off again", |w| !w.read(guard));
    assert_eq!(w.read(ask_remove), ask0, "a row put back before «Вернуть всё» stays back");
}

/// «Часто нужно»: a link scrolls its row into sight (the watched folders, low on Downloads).
#[gpui_kit::test]
fn often_needed_brings_its_row_into_sight(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    // The line stands where there is no room for the table of contents.
    w.cx.simulate_resize(gpui_kit::size(px(960.), px(640.)));
    w.update_model(|m, cx| {
        m.open_settings(true, Some(crate::model::SettingsSection::Downloads), cx)
    });
    let vp = w.cx.update(|window, _| window.viewport_size());
    let below = |w: &mut Win| {
        w.settle();
        w.cx.debug_bounds("set-watch-on")
            .is_none_or(|b| b.bottom() > vp.height)
    };
    assert!(below(&mut w), "the watched folders start below the fold");
    w.click_at("set-often-set-watch-on");
    // The row says where it is in one frame, the page scrolls to it in the next.
    w.frames(4);
    let b = w.cx.debug_bounds("set-watch-on").expect("the row is drawn");
    assert!(
        b.top() >= px(0.) && b.bottom() <= vp.height,
        "the row is in sight: {b:?} in {vp:?}"
    );
}

/// Every «Часто нужно» link points at a row its page draws.
#[gpui_kit::test]
fn every_often_needed_link_has_its_row(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    w.cx.simulate_resize(gpui_kit::size(px(960.), px(640.)));
    let air = w.read(|m| m.air_on());
    for s in crate::model::SettingsSection::ALL {
        let ids = crate::views::settings::often_ids(s, air, Look::Tablo);
        if ids.is_empty() {
            continue;
        }
        w.update_model(|m, cx| m.open_settings(true, Some(s), cx));
        for id in ids {
            let link: &'static str = Box::leak(format!("set-often-{id}").into_boxed_str());
            assert!(w.drawn(link), "{s:?}: the link to {id}");
            let mut seen = false;
            // Some pages ask the engine first (adapters, the web UI, plugins).
            for _ in 0..200 {
                if w.drawn(id) {
                    seen = true;
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            assert!(seen, "{s:?}: «Часто нужно» points at {id}, which the page does not draw");
        }
    }
}

/// Search finds a group by its «что здесь» line: «обновляется» (only in the line of «Окно и
/// выход») brings both of its rows.
#[gpui_kit::test]
fn settings_search_finds_a_group_by_its_about_line(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    w.update_model(|m, cx| m.open_settings(true, None, cx));
    let find = w.find(&["Find a setting", "Найти настройку"]);
    let ru = crate::i18n::lang() == crate::i18n::Lang::Ru;
    w.click(&find);
    w.type_text(if ru { "обновляется" } else { "redrawn" });
    assert!(w.drawn("set-num-RefreshMs"));
    assert!(
        w.drawn("set-num-ShutdownSecs"),
        "the row that does not say the word comes with its group"
    );
}

#[gpui_kit::test]
fn a_switch_row_saves_dims_its_dependents_and_undo_takes_it_back(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Classic);
    w.update_model(|m, cx| {
        m.open_settings(true, Some(crate::model::SettingsSection::Downloads), cx)
    });
    fn guard(m: &AppModel) -> bool {
        m.app.as_ref().is_some_and(|a| a.disk_guard)
    }
    assert!(w.read(guard), "the demo starts with the guard on");
    assert!(w.placeholders().contains(&"2".to_owned()));
    // The whole row is the switch.
    w.click_at("set-disk-guard");
    assert!(!w.read(guard), "a click on the row turns the guard off");
    // Its minimum stays in sight but takes no text while the guard is off.
    assert!(
        !w.placeholders().contains(&"2".to_owned()),
        "the dependent box is inert"
    );
    // «Отменить» in the toast turns it back on.
    w.undo_until("undo puts the guard back", |w| w.read(guard));
    assert!(
        w.cx.debug_bounds("set-saved-undo").is_none(),
        "the toast goes with its undo"
    );
}

#[gpui_kit::test]
fn the_torrents_of_qbittorrent_come_over_from_settings(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Classic);
    w.update_model(|m, cx| {
        m.open_settings(true, Some(crate::model::SettingsSection::General), cx)
    });
    w.settle();
    assert!(w.drawn("set-qb-go-stopped"), "both ways are offered");
    w.scroll_to("set-qb-go");
    w.click_at("set-qb-go");
    w.settle();
    assert!(!w.drawn("set-qb-go"), "one import at a time");
    let said = |m: &AppModel| m.toasts.iter().any(|t| t.text.contains("Brought over: 86"));
    w.tick_until("the toast says how it went", |w| w.read(said));
    assert!(!w.drawn("set-qb-go"), "nothing is left to bring over");
    assert!(w.drawn("set-qb-import"), "the row still says how it went");
    // Opened again, the page has nothing to say about it: no list is left.
    w.update_model(|m, cx| m.open_settings(false, None, cx));
}

/// The empty Intake offers what a qBittorrent on this computer has, and leads to the row in
/// Settings that brings it over.
#[gpui_kit::test]
fn the_empty_intake_offers_the_torrents_of_qbittorrent(cx: &mut TestAppContext) {
    for (look, go) in [(Look::Tablo, "intake-qb-go"), (Look::Classic, "cl-intake-qb-go")] {
        let mut w = open_with(
            cx,
            look,
            Scenario::NoAdapter,
            Prefs::default(),
            StartOptions::default(),
        );
        w.update_model(|m, cx| m.set_mode(Kind::Intake, cx));
        w.tick_until("the answer came", |w| w.drawn(go));
        w.click_at(go);
        assert!(w.read(|m| m.settings_open), "{look:?}");
        w.tick_until("the row is there", |w| w.drawn("set-qb-go"));
    }
}

#[gpui_kit::test]
fn the_folder_button_asks_for_a_folder_and_reset_clears_it(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    w.update_model(|m, cx| {
        m.open_settings(true, Some(crate::model::SettingsSection::Downloads), cx)
    });
    let dir = |w: &mut Win| w.read(|m| m.app.as_ref().map(|a| a.download_dir.clone()));
    let before = dir(&mut w);
    // «Обзор…» asks the system for a folder (the test platform answers).
    w.click_at("set-dl-dir-pick");
    assert!(w.cx.did_prompt_for_paths(), "Browse… opens the folder picker");
    w.cx.simulate_path_prompt_response(|_| Some(vec![std::path::PathBuf::from("D:\\Picked")]));
    w.settle();
    assert_eq!(dir(&mut w).as_deref(), Some("D:\\Picked"));
    // «Отменить» puts the old folder back.
    w.undo_until("the old folder is back", |w| dir(w) == before);
}

// ---- round 12: the audit's quick fixes -------------------------------------------------------

#[gpui_kit::test]
fn countdown_keeps_a_live_cancel_button_even_among_action_toasts(cx: &mut TestAppContext) {
    use crate::{
        api::{AfterDone, BackendEvent},
        model::ToastTone,
    };
    let mut w = open(cx, Look::Tablo);
    w.update_model(|m, cx| {
        m.on_event(
            BackendEvent::AfterDone {
                action: AfterDone::Shutdown,
                seconds: 60,
            },
            cx,
        );
        let timer = m.toasts.iter_mut().find(|t| t.power.is_some()).unwrap();
        let id = timer.id;
        let action = timer.action.clone();
        timer.born -= std::time::Duration::from_secs(17);
        assert!(timer.message().contains("43"));
        for _ in 0..6 {
            m.toast("Another action", ToastTone::Info, None, action.clone(), cx);
        }
        assert_eq!(m.toasts.len(), crate::model_toasts::MOST);
        assert!(m.toasts.iter().any(|t| t.id == id && t.action.is_some()));
        m.on_event(BackendEvent::AfterDoneCancelled, cx);
        assert!(!m.toasts.iter().any(|t| t.id == id));
    });
}

/// The choice is for one time: once used, or cancelled by hand, every place that shows it says
/// "nothing" again. A countdown that only a new download stopped keeps it.
#[gpui_kit::test]
fn a_used_or_cancelled_power_action_goes_back_to_nothing(cx: &mut TestAppContext) {
    use crate::api::{AfterDone, BackendEvent};
    let mut w = open(cx, Look::Tablo);
    w.update_model(|m, cx| m.set_after_done(AfterDone::Sleep, cx));
    let count = BackendEvent::AfterDone {
        action: AfterDone::Sleep,
        seconds: 60,
    };
    w.update_model(|m, cx| m.on_event(count.clone(), cx));
    w.update_model(|m, cx| m.on_event(BackendEvent::AfterDoneCancelled, cx));
    assert_eq!(w.read(after_done), AfterDone::Sleep, "the queue is not done yet");
    w.update_model(|m, cx| m.on_event(count.clone(), cx));
    w.update_model(|m, cx| m.on_event(BackendEvent::AfterDoneOver, cx));
    assert_eq!(w.read(after_done), AfterDone::Nothing);
    assert!(w.read(|m| !m.toasts.iter().any(|t| t.power.is_some())));
}

/// Issue #20: «Выйти из BoltTorrent» is the fourth choice of «когда всё ▾». It comes with
/// «Отменить» like the others; its countdown and its cancel speak of BoltTorrent, not of the
/// computer; once used it is "nothing" again.
#[gpui_kit::test]
fn when_done_quit_closes_the_app_and_leaves_the_computer(cx: &mut TestAppContext) {
    use crate::api::{AfterDone, BackendEvent};
    let mut w = open(cx, Look::Tablo);
    w.update_model(|m, cx| m.set_mode(Kind::Intake, cx));
    w.click_at("hero-after");
    w.keys("down down down down enter");
    assert_eq!(w.read(after_done), AfterDone::Quit, "the fourth item");
    let said = w.read(|m| m.after_toast().map(|t| (t.message(), t.action.is_some())));
    let (text, undo) = said.expect("quitting is said in a toast");
    assert!(undo && text.contains("BoltTorrent"), "{text}");
    let computer = |t: &str| t.contains("computer") || t.contains("компьютер");
    assert!(!computer(&text), "{text}");
    // the countdown, then «Отменить» in the notification or the window
    let count = BackendEvent::AfterDone {
        action: AfterDone::Quit,
        seconds: 60,
    };
    w.update_model(|m, cx| m.on_event(count.clone(), cx));
    let timer = w.read(|m| m.toasts.iter().find(|t| t.power.is_some()).map(|t| t.message()));
    let timer = timer.expect("the countdown is on screen");
    assert!(timer.contains("BoltTorrent") && !computer(&timer), "{timer}");
    w.update_model(|m, cx| m.on_event(BackendEvent::AfterDoneCancelled, cx));
    let open_still = |t: &str| t.contains("stays open") || t.contains("останется открытым");
    assert!(w.read(|m| m.toasts.iter().any(|t| open_still(&t.text))));
    assert!(w.read(|m| !m.toasts.iter().any(|t| t.power.is_some())));
    // the countdown ran out: the service asks the window to leave and the choice is spent
    w.update_model(|m, cx| m.on_event(count, cx));
    w.update_model(|m, cx| m.on_event(BackendEvent::AfterDoneOver, cx));
    assert_eq!(w.read(after_done), AfterDone::Nothing);
}

fn after_done(m: &AppModel) -> crate::api::AfterDone {
    m.app
        .as_ref()
        .map_or(crate::api::AfterDone::Nothing, |a| a.after_done)
}

/// Audit 1: «когда всё ▾» opens a menu; a click on it changes nothing by itself. Sleep is said
/// in a toast whose «Отменить» puts back what was there.
#[gpui_kit::test]
fn when_done_is_a_menu_and_sleep_comes_with_undo(cx: &mut TestAppContext) {
    use crate::api::AfterDone;
    let mut w = open(cx, Look::Tablo);
    w.update_model(|m, cx| m.set_mode(Kind::Intake, cx));
    assert_eq!(w.read(after_done), AfterDone::Nothing);
    w.click_at("hero-after");
    assert_eq!(
        w.read(after_done),
        AfterDone::Nothing,
        "a click opens the menu, it does not pick"
    );
    assert!(
        w.cx.debug_bounds("hero-menu").is_some(),
        "the menu of the three choices is open"
    );
    // The first item, then the second: «Сон».
    w.keys("down down enter");
    assert_eq!(w.read(after_done), AfterDone::Sleep);
    let toast = w.read(|m| m.after_toast().map(|t| (t.id, t.action.is_some())));
    let (id, undo) = toast.expect("sleep is said in a toast");
    assert!(undo, "the toast has «Отменить»");
    // Choosing again replaces the toast; «Ничего» takes it away.
    w.update_model(|m, cx| m.set_after_done(AfterDone::Shutdown, cx));
    let id2 = w.read(|m| m.after_toast().map(|t| t.id)).unwrap();
    assert_ne!(id, id2);
    assert_eq!(
        w.read(|m| m.toasts.iter().filter(|t| t.action.is_some()).count()),
        1,
        "one toast at a time"
    );
    // «Отменить» goes back to the choice before shut down: sleep.
    w.update_model(|m, cx| m.run_toast_action(id2, cx));
    assert_eq!(w.read(after_done), AfterDone::Sleep);
    assert!(w.read(|m| m.after_toast().is_none()));
    w.update_model(|m, cx| m.set_after_done(AfterDone::Nothing, cx));
    assert!(
        w.read(|m| m.after_toast().is_none()),
        "nothing to warn about"
    );
}

impl Win {
    /// A key down and up: a focused control is pressed when the key comes up.
    fn press(&mut self, key: &'static str) {
        let key: &'static str = crate::keys::pressed(key).leak();
        self.cx.simulate_keystrokes(key);
        let keystroke = gpui_kit::Keystroke::parse(key).expect("a key");
        self.cx.simulate_event(gpui_kit::KeyUpEvent { keystroke });
        self.settle();
    }
}

fn has(m: &AppModel, hash: &str) -> bool {
    m.snap
        .as_ref()
        .is_some_and(|s| s.torrents.iter().any(|t| t.info_hash == hash))
}

/// Audit 3: Enter answers a question with its main button while the dialog itself has the
/// focus; Tab moves through its box and buttons in order, and a button Tab reached presses
/// itself with Enter.
#[gpui_kit::test]
fn enter_answers_a_question_and_tab_goes_through_its_buttons(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    w.update_model(|m, cx| m.set_mode(Kind::Intake, cx));
    let hash = w.read(|m| {
        m.snap
            .as_ref()
            .and_then(|s| s.torrents.iter().find(|t| t.kind == Kind::Intake))
            .map(|t| t.info_hash.clone())
            .expect("the demo has downloads")
    });
    let h = hash.clone();
    w.update_model(|m, cx| m.ask_remove(Some(vec![h]), cx));
    assert!(w.read(|m| m.removing.is_some()), "the question is open");
    // Tab: the box «also delete the files»; Tab: «Cancel». Enter there cancels (a focused
    // control is pressed when the key comes up, as on Windows).
    w.keys("tab tab");
    w.press("enter");
    assert!(w.read(|m| m.removing.is_none()), "Cancel took Enter");
    assert!(w.read(|m| has(m, &hash)), "nothing was removed");
    // Opened again, the dialog has the focus: Enter is «Remove».
    let h = hash.clone();
    w.update_model(|m, cx| m.ask_remove(Some(vec![h]), cx));
    w.keys("enter");
    assert!(w.read(|m| m.removing.is_none()), "Enter answered");
    w.wait(|m| !has(m, &hash));
}
fn state_of(m: &AppModel, hash: &str) -> Option<crate::api::StateName> {
    m.snap
        .as_ref()
        .and_then(|s| s.torrents.iter().find(|t| t.info_hash == hash))
        .map(|t| t.state)
}

/// Audit 4: a torrent in error has its way out in the panel: the wide button asks for the folder
/// (once is enough: the plate has no second one), «Проверить снова» checks the files again.
#[gpui_kit::test]
fn a_torrent_in_error_offers_its_folder_and_a_new_check(cx: &mut TestAppContext) {
    use crate::api::StateName;
    let mut w = open(cx, Look::Tablo);
    let hash = w.read(|m| {
        m.snap
            .as_ref()
            .and_then(|s| s.torrents.iter().find(|t| t.state == StateName::Error))
            .map(|t| t.info_hash.clone())
            .expect("the demo has a torrent in error")
    });
    let h = hash.clone();
    w.update_model(|m, cx| m.open_details(Some(h), None, cx));
    w.click_at("panel-mend");
    assert!(
        w.cx.did_prompt_for_paths(),
        "the wide button asks for the folder"
    );
    w.cx.simulate_path_prompt_response(|_| None);
    w.settle();
    assert!(!w.drawn("mend-folder"));
    w.click_at("mend-check");
    w.wait(|m| state_of(m, &hash) == Some(StateName::Checking));
}

/// Round 13, «Ярко только по делу»: a finished download's wide button opens its folder and
/// leaves its seeding stopped (that is in «⋯» now); a running download's quiet button still
/// pauses it, and then resumes it.
#[gpui_kit::test]
fn the_panels_wide_button_opens_a_finished_downloads_folder(cx: &mut TestAppContext) {
    use crate::api::StateName;
    let mut w = open(cx, Look::Tablo);
    w.update_model(|m, cx| m.set_mode(Kind::Intake, cx));
    let find = |w: &mut Win, want: fn(&crate::api::Torrent) -> bool| {
        w.read(|m| {
            m.snap
                .as_ref()
                .and_then(|s| s.torrents.iter().find(|t| want(t)))
                .map(|t| t.info_hash.clone())
                .expect("the demo has one")
        })
    };
    let done = find(&mut w, |t| {
        t.kind == Kind::Intake && t.finished && t.state == StateName::Done
    });
    let h = done.clone();
    w.update_model(|m, cx| m.open_details(Some(h), None, cx));
    assert!(!w.drawn("panel-pause"), "no Resume for a finished download");
    w.click_at("panel-open");
    assert_eq!(
        w.read(|m| state_of(m, &done)),
        Some(StateName::Done),
        "opening the folder starts nothing"
    );

    let running = find(&mut w, |t| {
        t.kind == Kind::Intake && t.state == StateName::Downloading
    });
    let h = running.clone();
    w.update_model(|m, cx| m.open_details(Some(h), None, cx));
    assert!(!w.drawn("panel-open"));
    w.click_at("panel-pause");
    w.wait(|m| state_of(m, &running) == Some(StateName::Paused));
    // The window skips a snapshot that comes sooner than its refresh interval, and the demo
    // engine sends no other in a test.
    std::thread::sleep(Duration::from_millis(
        u64::from(bolttorrent_services::behaviour::DEFAULT_REFRESH_MS) + 50,
    ));
    w.click_at("panel-pause");
    w.wait(|m| state_of(m, &running) != Some(StateName::Paused));
}

/// Round 13, idea 3: the «?» beside «Куски», «Доступность», «В рое» … in the panel and in the
/// Classic pane opens its card; Esc closes the card and leaves the torrent selected.
#[gpui_kit::test]
fn the_words_of_the_details_explain_themselves(cx: &mut TestAppContext) {
    use crate::api::StateName;
    let mut w = open(cx, Look::Tablo);
    w.update_model(|m, cx| m.set_mode(Kind::Intake, cx));
    let hash = w.read(|m| {
        m.snap
            .as_ref()
            .and_then(|s| {
                s.torrents
                    .iter()
                    .find(|t| t.kind == Kind::Intake && t.state == StateName::Downloading)
            })
            .map(|t| t.info_hash.clone())
            .expect("the demo downloads something")
    });
    let h = hash.clone();
    w.update_model(|m, cx| {
        m.open_details(Some(h), Some(crate::model::DetailsTab::Overview), cx)
    });
    assert!(!w.drawn("set-help-card"), "no card before a press");
    w.click_at("pn-swarm-help");
    assert!(w.drawn("set-help-card"), "a click on «?» opens the card");
    w.click_at("pn-swarm-help");
    assert!(!w.drawn("set-help-card"), "a second one closes it");
    w.click_at("pn-swarm-help");
    w.keys("escape");
    assert!(!w.drawn("set-help-card"), "Esc closes the card");
    assert_eq!(
        w.read(|m| m.selected_torrent().map(|t| t.info_hash.clone())),
        Some(hash.clone()),
        "… and only the card"
    );
    w.press("enter");
    assert!(w.drawn("set-help-card"), "Enter on the focused «?» opens it");
    w.click_at("panel-tab-Journal");
    assert!(!w.drawn("set-help-card"), "another tab takes the card away");

    w.update_model(|m, cx| m.set_look(Look::Classic, cx));
    w.update_model(|m, cx| {
        m.select(Some(hash.clone()), cx);
        m.pane_tab = crate::model::PaneTab::General;
        cx.notify();
    });
    for q in [
        "pane-avail-help",
        "pane-ratio-help",
        "pane-seeds-help",
        "pane-peers-help",
        "pane-pieces-help",
    ] {
        w.click_at(q);
        assert!(w.drawn("set-help-card"), "{q} opens its card");
        w.keys("escape");
        assert!(!w.drawn("set-help-card"), "{q} closes it");
    }
}

/// Round 13, «Файлы» in one line: a file's priority and Play come under the pointer, and go
/// with it.
#[gpui_kit::test]
fn a_files_controls_come_under_the_pointer(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    w.update_model(|m, cx| m.set_mode(Kind::Intake, cx));
    let hash = w.read(|m| {
        m.snap
            .as_ref()
            .and_then(|s| s.torrents.iter().find(|t| t.name.contains("Kdenlive")))
            .map(|t| t.info_hash.clone())
            .expect("the demo has the Kdenlive lessons")
    });
    w.update_model(|m, cx| m.open_details(Some(hash), Some(crate::model::DetailsTab::Files), cx));
    w.settle();
    let line = w.cx.debug_bounds("ft-line-0").expect("the first file's line");
    assert!(!w.drawn("ft-act-0"), "quiet until pointed at");
    w.cx.simulate_mouse_move(line.center(), None, Modifiers::none());
    w.settle();
    assert!(w.drawn("ft-act-0"), "the priority and Play under the pointer");
    let after = w.cx.debug_bounds("ft-line-0").expect("still there");
    assert_eq!(line, after, "the line does not move or grow");
    w.cx.simulate_mouse_move(gpui_kit::point(gpui_kit::px(5.), gpui_kit::px(5.)), None, Modifiers::none());
    w.settle();
    assert!(!w.drawn("ft-act-0"), "gone with the pointer");
}

// ---- round 13: «Вид и подсказки» -------------------------------------------------------------

/// A snapshot of the engine's with Air's link replaced (the demo engine has no clock here).
fn with_link(w: &mut Win, link: crate::api::Link) {
    w.update_model(|m, cx| {
        let mut s = m.snap.as_deref().expect("a snapshot").clone();
        s.link = link;
        m.win.snap_at = None;
        m.on_event(crate::api::BackendEvent::Snapshot(Arc::new(s)), cx);
    });
}

/// The adapter goes and comes back: the toast of its loss does not outlive the loss.
#[gpui_kit::test]
fn the_toast_of_a_lost_adapter_goes_when_it_is_back(cx: &mut TestAppContext) {
    let mut w = open_with(
        cx,
        Look::Tablo,
        Scenario::Normal,
        Prefs::default(),
        StartOptions::default(),
    );
    let up = w.read(|m| m.snap.as_deref().expect("a snapshot").link.clone());
    let before = w.read(|m| m.toasts.len());
    with_link(
        &mut w,
        crate::api::Link::Waiting {
            reason: "gone".into(),
            adapter: "TorrentVPN".into(),
        },
    );
    assert_eq!(w.read(|m| m.toasts.len()), before + 1);
    with_link(&mut w, up);
    assert_eq!(w.read(|m| m.toasts.len()), before);
}

/// A first start without an adapter: the bar over Air's list in both looks, its button opens
/// Settings → Network on the adapter's row, and the bar goes once an adapter is up.
#[gpui_kit::test]
fn a_first_start_without_an_adapter_shows_the_bar_until_one_is_chosen(cx: &mut TestAppContext) {
    for (look, pick) in [(Look::Tablo, "air-need-pick"), (Look::Classic, "cl-air-need-pick")] {
        let mut w = open_with(
            cx,
            look,
            Scenario::NoAdapter,
            split(air_on()),
            StartOptions {
                mode: Some(Kind::Air),
                ..StartOptions::default()
            },
        );
        w.settle();
        assert!(w.read(|m| m.needs_adapter()));
        assert!(w.cx.debug_bounds(pick).is_some(), "{look:?}: the bar is there");
        w.click_at(pick);
        assert!(w.read(|m| m.settings_open), "{look:?}: Settings opened");
        assert_eq!(
            w.read(|m| m.settings_section),
            crate::model::SettingsSection::Network
        );
        assert!(
            w.read(|m| m.settings_start.is_none()),
            "{look:?}: Settings took the jump to the adapter's row"
        );
        w.update_model(|m, cx| m.open_settings(false, None, cx));
        // Intake has no bar: it downloads without the adapter.
        w.update_model(|m, cx| m.set_mode(Kind::Intake, cx));
        assert!(w.cx.debug_bounds(pick).is_none(), "{look:?}: not on Intake");
        w.update_model(|m, cx| m.set_mode(Kind::Air, cx));
        assert!(w.cx.debug_bounds(pick).is_some());
        // The adapter comes up: the bar goes, and a later loss is «Нет адаптера».
        with_link(
            &mut w,
            crate::api::Link::Up {
                adapter: "TorrentVPN".into(),
                address: "10.8.0.6".into(),
                listen_port: None,
            },
        );
        assert!(w.cx.debug_bounds(pick).is_none(), "{look:?}: the bar went");
    }
}

/// Air's adapter is picked from the list in Settings → Network: a VPN at once and with
/// «Отменить», an ordinary one only after the toast's button, for Air would announce from the
/// user's own address through it.
#[gpui_kit::test]
fn airs_adapter_is_picked_from_a_list(cx: &mut TestAppContext) {
    let picked = |m: &AppModel| m.snap.as_ref().unwrap().settings.air_adapter.clone();
    let bound = |m: &AppModel| m.snap.as_ref().unwrap().link.adapter().to_owned();
    let mut w = open(cx, Look::Tablo);
    // Its row is at the end of the page: the jump brings it into sight.
    w.update_model(|m, cx| m.pick_adapter(cx));
    w.frames(6);
    assert_eq!(w.read(bound), "TorrentVPN");
    // The VPNs come first: the demo's are TorrentVPN and Tailscale, then Wi-Fi, then Ethernet.
    w.click_at("set-air-adapter-list-sel");
    w.click_at("set-air-adapter-list-opt-1");
    assert_eq!(w.read(picked).as_deref(), Some("Tailscale"));
    assert_eq!(w.read(bound), "Tailscale");
    assert!(w.drawn("set-saved-undo"), "the toast offers the way back");
    w.undo_until("«Отменить» puts config.toml's adapter back", |w| {
        w.read(|m| m.snap.as_ref().unwrap().settings.air_adapter.is_none())
    });
    assert_eq!(w.read(bound), "TorrentVPN");

    w.click_at("set-air-adapter-list-sel");
    w.click_at("set-air-adapter-list-opt-2");
    assert_eq!(w.read(bound), "TorrentVPN", "asked first");
    let use_it = w
        .read(|m| m.toasts.last().and_then(|t| t.action.clone()))
        .expect("the toast has a button");
    w.update_model(|m, cx| (use_it.run)(m, cx));
    w.wait(|m| m.snap.as_ref().unwrap().link.adapter() == "Wi-Fi");
    assert_eq!(w.read(picked).as_deref(), Some("Wi-Fi"));
}

/// «Адаптер не выбран» only before an adapter was set up: config.toml naming another one, the
/// adapter up once (window.json, or the engine's journal from before window.json kept it), or
/// Air torrents that gave something away make a missing adapter «Нет адаптера».
#[gpui_kit::test]
fn an_adapter_counts_as_chosen_once_it_was_set_up(cx: &mut TestAppContext) {
    let first = |cx: &mut TestAppContext, prefs: Prefs| {
        open_with(cx, Look::Tablo, Scenario::NoAdapter, prefs, StartOptions::default())
    };
    let mut w = first(cx, air_on());
    w.settle();
    assert!(w.read(|m| m.needs_adapter()));
    let name = |w: &mut Win, name: &str| {
        let name = name.to_owned();
        w.update_model(|m, _| m.app.as_mut().expect("settings").interface = name);
    };
    name(&mut w, "WireGuard");
    assert!(w.read(|m| !m.needs_adapter()), "a name of the user's");
    name(&mut w, "torrentvpn");
    assert!(w.read(|m| m.needs_adapter()), "the default name, in any case");
    // Chosen in Settings, the same name is a choice too.
    let choose = |w: &mut Win, name: Option<&str>| {
        let name = name.map(str::to_owned);
        w.update_model(|m, _| {
            let mut s = (**m.snap.as_ref().expect("snapshot")).clone();
            s.settings.air_adapter = name;
            m.snap = Some(std::sync::Arc::new(s));
        });
    };
    choose(&mut w, Some("ProtonVPN"));
    assert!(w.read(|m| !m.needs_adapter()), "chosen in the window");
    choose(&mut w, None);
    // Up once, gone now: from here on it is missing, not unchosen.
    let waiting = w.read(|m| m.snap.as_deref().map(|s| s.link.clone())).unwrap();
    with_link(
        &mut w,
        crate::api::Link::Up {
            adapter: "TorrentVPN".into(),
            address: "10.8.0.6".into(),
            listen_port: None,
        },
    );
    with_link(&mut w, waiting);
    assert!(w.read(|m| m.prefs.air_worked && !m.needs_adapter()));
    // An upgrade while the VPN is down: window.json has no note yet, the journal tells.
    let mut w = first(cx, air_on());
    w.settle();
    w.update_model(|m, _| {
        let mut e = m.events.first().cloned().unwrap_or(crate::api::EngineEvent {
            id: 1,
            at_unix: 1,
            kind: crate::api::EventKind::AdapterLost,
            info_hash: None,
            name: None,
            text: String::new(),
            scope: None,
            hidden: false,
        });
        e.kind = crate::api::EventKind::AdapterLost;
        m.take_journal(vec![e]);
    });
    assert!(w.read(|m| !m.needs_adapter()), "the journal saw it go");
    // And the next start reads the note.
    let mut w = first(
        cx,
        Prefs {
            air_worked: true,
            ..Prefs::default()
        },
    );
    w.settle();
    assert!(w.read(|m| !m.needs_adapter()));
    assert!(w.cx.debug_bounds("air-need-pick").is_none());
    // The demo's own torrents have seeded: Lost is a loss, not a first start.
    let mut w = open_with(
        cx,
        Look::Tablo,
        Scenario::Lost,
        Prefs::default(),
        StartOptions::default(),
    );
    assert!(w.read(|m| !m.needs_adapter()));
    assert!(w.cx.debug_bounds("air-need-pick").is_none());
}

/// While the download session takes a long list, the title bar says its step and how far it got
/// instead of a bare «Starting», and its tooltip where the downloads are (issue #12).
#[gpui_kit::test]
fn a_long_start_says_how_many_torrents_are_loaded(cx: &mut TestAppContext) {
    let mut w = open_with(
        cx,
        Look::Tablo,
        Scenario::Loading,
        Prefs::default(),
        StartOptions::default(),
    );
    w.update_model(|m, cx| m.set_mode(Kind::Intake, cx));
    w.settle();
    let startup = w.read(|m| m.snap.as_ref().and_then(|s| s.startup.clone())).unwrap();
    assert_eq!(
        (startup.step, startup.done, startup.total),
        (crate::api::StartupStep::Loading, 1250, 3163)
    );
    let [label, tip] = w.read(crate::views::title_bar::pill_words);
    assert!(label.contains("1250 / 3163 · 39%"), "{label}");
    assert!(tip.contains("About 19\u{a0}min left") && tip.contains("Waiting to load 1913"), "{tip}");
    assert!(tip.contains("seeding 136"), "{tip}");
}

/// The empty Intake says where downloads go and how much room is left; «Изменить» asks for a
/// folder and saves it with «Отменить» in the toast. Both looks.
#[gpui_kit::test]
fn the_empty_intake_shows_the_download_folder_and_changes_it(cx: &mut TestAppContext) {
    for (look, change) in [
        (Look::Tablo, "intake-folder-change"),
        (Look::Classic, "cl-intake-folder-change"),
    ] {
        let mut w = open_with(
            cx,
            look,
            Scenario::NoAdapter,
            Prefs::default(),
            StartOptions::default(),
        );
        w.update_model(|m, cx| m.set_mode(Kind::Intake, cx));
        let dir = |w: &mut Win| w.read(|m| m.app.as_ref().map(|a| a.download_dir.clone()));
        let before = dir(&mut w);
        assert_eq!(before.as_deref(), Some("D:\\Downloads"));
        // The free space comes from the engine (the demo: 412 GB on D:).
        w.wait(|m| {
            m.snap.is_some()
                && crate::views::hints::download_folder(m).as_deref() == Some("D:\\Downloads")
        });
        let free = w.update_model_ret(|m, cx| m.free_space_of("D:\\Downloads", cx));
        assert_eq!(free, Some((412.0 * 1024.0 * 1024.0 * 1024.0) as u64));
        w.click_at(change);
        assert!(w.cx.did_prompt_for_paths(), "{look:?}: the folder picker");
        w.cx.simulate_path_prompt_response(|_| Some(vec![std::path::PathBuf::from("E:\\New")]));
        w.settle();
        assert_eq!(dir(&mut w).as_deref(), Some("E:\\New"));
        let undo = w.read(|m| {
            m.toasts
                .iter()
                .rev()
                .find(|t| t.action.is_some())
                .map(|t| t.id)
        });
        let undo = undo.expect("the change is said with «Отменить»");
        w.update_model(|m, cx| m.run_toast_action(undo, cx));
        assert_eq!(dir(&mut w), before, "{look:?}: «Отменить» puts it back");
        // A long path gives way; the button stays where it was.
        let at = w.cx.debug_bounds(change).unwrap();
        w.update_model(|m, _| {
            m.app.as_mut().unwrap().download_dir = format!("D:\\{}", "Long folder\\".repeat(30));
        });
        w.update_model(|_, cx| cx.notify());
        assert_eq!(w.cx.debug_bounds(change).unwrap(), at, "{look:?}");
    }
}

// ---- round 13: the open tab and the selected torrent come back ---------------------------------

/// The hashes of a tab's torrents in the demo.
fn hashes(w: &mut Win, kind: Kind) -> Vec<String> {
    w.read(|m| {
        m.torrents_of(kind)
            .iter()
            .map(|t| t.info_hash.clone())
            .collect()
    })
}

fn last(tab: Kind, torrent: &str) -> Prefs {
    Prefs {
        last: crate::prefs::LastOpen {
            tab: Some(tab),
            torrent: Some(torrent.to_owned()),
        },
        ..split(Prefs::default())
    }
}

fn selected(w: &mut Win) -> Option<String> {
    w.read(|m| m.selected_torrent().map(|t| t.info_hash.clone()))
}

fn start(cx: &mut TestAppContext, look: Look, prefs: Prefs, start: StartOptions) -> Win {
    let mut w = open_with(cx, look, Scenario::Normal, prefs, start);
    w.settle();
    w
}

#[gpui_kit::test]
fn the_window_opens_on_the_tab_and_torrent_it_was_left_on(cx: &mut TestAppContext) {
    let none = StartOptions::default;
    let in_air = || StartOptions {
        mode: Some(Kind::Air),
        ..none()
    };
    let mut w = start(cx, Look::Tablo, split(Prefs::default()), in_air());
    let (air, intake) = (hashes(&mut w, Kind::Air), hashes(&mut w, Kind::Intake));
    let first = selected(&mut w);
    for look in [Look::Tablo, Look::Classic] {
        let want = intake.last().unwrap();
        let mut w = start(cx, look, last(Kind::Intake, want), none());
        assert_eq!(w.read(|m| m.mode), Kind::Intake, "{look:?}");
        assert_eq!(selected(&mut w).as_ref(), Some(want), "{look:?}");
    }
    // Removed meanwhile: the tab stays, its usual first torrent is selected.
    let mut w = start(cx, Look::Tablo, last(Kind::Intake, "gone"), none());
    assert_eq!(w.read(|m| m.mode), Kind::Intake);
    let fallback = selected(&mut w).expect("a torrent of the tab");
    assert!(intake.contains(&fallback));
    // In the other tab now: it is not selected here, and the tab stays the one left open.
    let mut w = start(cx, Look::Tablo, last(Kind::Air, intake.last().unwrap()), none());
    assert_eq!(w.read(|m| m.mode), Kind::Air);
    assert_eq!(selected(&mut w), first);
    // Both lists in one tab: either network's torrent comes back.
    let mut merged = last(Kind::Air, intake.last().unwrap());
    merged.layout.tabs.merged = true;
    let mut w = start(cx, Look::Tablo, merged, none());
    assert_eq!(selected(&mut w).as_ref(), intake.last());
    // What the command line names wins.
    let mut w = start(
        cx,
        Look::Tablo,
        last(Kind::Intake, intake.last().unwrap()),
        in_air(),
    );
    assert_eq!(w.read(|m| m.mode), Kind::Air);
    assert!(air.contains(&selected(&mut w).unwrap()));
}

/// A .torrent or a magnet link handed over at the start: its dialog is open over the window,
/// and once added (also without the dialog) it is the selected one, not the remembered one.
#[gpui_kit::test]
fn what_windows_hands_over_comes_before_the_remembered_torrent(cx: &mut TestAppContext) {
    let magnet = "magnet:?xt=urn:btih:2c6b6858d61da9543d4231a71db4b1c9264b0685&dn=Handed";
    let mut w = open(cx, Look::Tablo);
    let intake = hashes(&mut w, Kind::Intake);
    let old = intake.last().unwrap();
    let opened = || crate::api::BackendEvent::Opened(vec![magnet.to_owned()]);
    let mut w = start(cx, Look::Tablo, last(Kind::Intake, old), StartOptions::default());
    w.update_model(|m, cx| m.on_event(opened(), cx));
    assert!(w.read(|m| m.gate.as_ref().is_some_and(|g| g.source.is_some())));
    // "Show the add dialog" off: straight in.
    for picked in [false, true] {
        let mut w = start(cx, Look::Tablo, last(Kind::Intake, old), StartOptions::default());
        w.update_model(|m, cx| {
            let mut s = m.snap.as_deref().unwrap().clone();
            s.settings.adding.show_dialog = false;
            m.snap = Some(Arc::new(s));
            if picked {
                m.select(Some(intake[0].clone()), cx);
            }
        });
        w.update_model(|m, cx| m.on_event(opened(), cx));
        w.wait(|m| !m.toasts.is_empty());
        let now = w.read(|m| m.selected.get(Kind::Intake).clone()).unwrap();
        if picked {
            assert_eq!(now, intake[0], "the user's own choice stays");
        } else {
            assert!(!intake.contains(&now), "the new torrent is selected");
        }
    }
}

/// The tab and the torrent are written once the clicks rest, not at each of them; a change still
/// waiting is written when the app quits.
#[gpui_kit::test]
fn the_open_torrent_is_saved_when_the_clicks_rest(cx: &mut TestAppContext) {
    let dir = std::env::temp_dir().join(format!("sb-open-tab-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("window.json");
    let mut w = open(cx, Look::Tablo);
    w.settle();
    let intake = hashes(&mut w, Kind::Intake);
    w.update_model(|m, _| m.keep_prefs_in(file.clone()));
    // The file as it is: `Prefs` takes the tab only from one that knows the one list.
    let saved = |key: &str| {
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        let m: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
        m[key].as_str().map(str::to_owned)
    };
    w.update_model(|m, cx| m.set_mode(Kind::Intake, cx));
    for h in &intake {
        w.update_model(|m, cx| m.select(Some(h.clone()), cx));
        w.cx.executor().advance_clock(Duration::from_millis(100));
        assert!(!file.exists(), "nothing is written while the selection moves");
    }
    w.cx.executor().advance_clock(Duration::from_millis(500));
    w.settle();
    assert_eq!(saved("last_tab").as_deref(), Some("intake"));
    assert_eq!(saved("last_torrent").as_ref(), intake.last());
    // Other changes of the model write nothing (a search that hides the torrent lets go of it,
    // which is a change of what is open).
    std::fs::remove_file(&file).unwrap();
    let name = w.read(|m| m.selected_torrent().unwrap().name.clone());
    w.update_model(|m, cx| m.set_search(name, cx));
    w.cx.executor().advance_clock(Duration::from_secs(2));
    w.settle();
    assert!(!file.exists());
    // Quitting right after a click keeps it.
    w.update_model(|m, cx| m.set_search(String::new(), cx));
    w.update_model(|m, cx| m.select(Some(intake[0].clone()), cx));
    assert!(!file.exists());
    w.cx.quit();
    assert_eq!(saved("last_torrent").as_ref(), Some(&intake[0]));
    let _ = std::fs::remove_dir_all(&dir);
}

/// The tray's «Добавить торрент…» opens the add dialog on its first step.
#[gpui_kit::test]
fn the_trays_add_opens_the_add_dialog(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Classic);
    w.update_model(|m, cx| crate::app::apply_shell_task(crate::shell::Task::Add, m, cx));
    assert!(w.read(|m| m.gate.as_ref().is_some_and(|g| g.source.is_none())));
}

/// "Ask before quitting" counts what works in both networks, not only in the open tab.
#[gpui_kit::test]
fn quitting_asks_about_the_other_tab_too(cx: &mut TestAppContext) {
    let mut w = start(cx, Look::Tablo, split(Prefs::default()), StartOptions::default());
    w.update_model(|m, cx| {
        m.save_app_settings("", |a| a.behaviour.confirm_exit = true, cx);
        m.set_mode(Kind::Intake, cx);
        let mut s = m.snap.as_deref().unwrap().clone();
        s.torrents.retain(|t| t.kind == Kind::Air);
        m.snap = Some(Arc::new(s));
    });
    let seeds = w.read(crate::views::session_ctl::active_now);
    assert!(seeds > 0 && w.read(|m| m.list_torrents().is_empty()));
    assert!(w.read(crate::views::session_ctl::exit_needs_asking));
    w.update_model(crate::views::session_ctl::ask_exit);
    let text = w.read(|m| m.win.confirm.as_ref().unwrap().text.clone());
    assert!(text.contains(&seeds.to_string()), "{text}");
}

/// While files are being moved BoltTorrent asks, then stays until that is over: nobody sees a
/// program without a window, and the next start would find it still there.
#[gpui_kit::test]
fn quitting_waits_in_sight_while_files_are_moved(cx: &mut TestAppContext) {
    use crate::{api::demo::MOVES_RUNNING, views::session_ctl as ctl};
    let mut w = open(cx, Look::Classic);
    assert!(!w.read(ctl::exit_needs_asking));
    MOVES_RUNNING.set(true);
    assert!(w.read(ctl::exit_needs_asking));
    w.update_model(ctl::ask_exit);
    let question = w.read(|m| m.win.confirm.clone().unwrap());
    assert!(question.text.contains("moved") || question.text.contains("переносятся"));
    w.update_model(|m, cx| (question.run)(m, cx));
    assert_eq!(w.read(|m| m.win.leaving), ctl::Leaving::AfterMoves);
    assert!(w.read(|m| ctl::title_text(m) != "BoltTorrent" && !m.toasts.is_empty()));
    w.cx.executor().advance_clock(Duration::from_secs(60));
    w.settle();
    assert_eq!(w.read(|m| m.win.leaving), ctl::Leaving::AfterMoves);
    MOVES_RUNNING.set(false);
    w.cx.executor().advance_clock(Duration::from_secs(1));
    w.settle();
    assert_eq!(w.read(|m| m.win.leaving), ctl::Leaving::Now);
}

/// The torrent is gone from the list and some of its files are not: the toast says that, not
/// that it could not be removed.
#[gpui_kit::test]
fn files_left_by_a_removal_are_told_as_they_are(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    let error = "Removed from the list, but 1 of 3 files could not be deleted and stay in D:\\dl: \
                 D:\\dl\\a.mkv: in use";
    let gone = |h: &str| (h.to_owned(), error.to_owned());
    let batch = crate::api::Batch {
        done: vec!["a".into(), "b".into(), "c".into()],
        left: vec![gone("a"), gone("b")],
        ..Default::default()
    };
    w.update_model(|m, cx| {
        let ok = Some("Removed".to_owned());
        crate::views::list::actions::report_batch(m, "Couldn't remove", Ok(batch), ok, cx);
    });
    let said = w.read(|m| m.toasts.iter().map(|t| t.text.clone()).collect::<Vec<_>>());
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(!said[0].contains("Couldn't remove") && said[0].contains("a.mkv"), "{said:?}");
    assert!(said[0].ends_with(": 1."), "one more torrent: {said:?}");
}

const PASS: &str = "correct horse";

/// Sets a password for the lock and locks the window.
fn lock(w: &mut Win) {
    w.update_model(|m, cx| {
        let hash = bolttorrent_services::behaviour::hash_password(PASS);
        m.save_app_settings("", |a| a.behaviour.lock_hash = Some(hash), cx);
        crate::views::session_ctl::set_locked(m, true, cx);
    });
}

/// Under the lock nothing opens and takes the keys: the password typed next goes into its own
/// box, and Enter after it unlocks. What was asked for meanwhile goes on then.
#[gpui_kit::test]
fn what_comes_under_the_lock_waits_for_the_password(cx: &mut TestAppContext) {
    for look in [Look::Tablo, Look::Classic] {
        let mut w = open(cx, look);
        w.update_model(|m, cx| {
            m.save_app_settings("", |a| a.behaviour.confirm_exit = true, cx);
        });
        lock(&mut w);
        let magnet = "magnet:?xt=urn:btih:5a8062c076fa85e8056451c0d9aa04349ae27909&dn=A";
        w.update_model(|m, cx| m.take_incoming(&[magnet.to_owned()], cx));
        w.update_model(|m, cx| crate::app::apply_shell_task(crate::shell::Task::Rss, m, cx));
        w.update_model(crate::views::session_ctl::ask_exit);
        assert!(
            w.read(|m| m.gate.is_none() && !m.rss_open && m.win.confirm.is_none()),
            "{look:?}: nothing opens under the lock"
        );
        let pass = w.find(&["Password", "Пароль"]);
        assert!(pass.focused(&mut w.cx), "{look:?}");
        w.type_text("wrong");
        w.keys("enter");
        assert!(w.read(|m| m.win.locked), "{look:?}: a wrong password, and the window is still here");
        w.keys("ctrl-a");
        w.type_text(PASS);
        w.keys("enter");
        assert!(w.read(|m| !m.win.locked), "{look:?}");
        assert!(w.read(|m| m.win.held.is_empty() && m.gate.is_some() && m.rss_open));
        assert!(w.read(|m| m.win.confirm.is_some()), "{look:?}: now it asks about quitting");
    }
}

/// The lock comes over a torrent being added: it and those behind it come again afterwards.
#[gpui_kit::test]
fn the_lock_keeps_the_torrents_waiting_to_be_added(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    let links: Vec<crate::api::Source> = ["a", "b"]
        .map(|c| crate::api::Source::Magnet(format!("magnet:?xt=urn:btih:{}", c.repeat(40))))
        .to_vec();
    let all = links.clone();
    w.update_model(|m, cx| m.receive_as(Kind::Intake, all, cx));
    lock(&mut w);
    assert!(w.read(|m| m.gate.is_none()));
    w.update_model(|m, cx| crate::views::session_ctl::set_locked(m, false, cx));
    assert_eq!(w.read(|m| m.gate.as_ref().and_then(|g| g.source.clone())), Some(links[0].clone()));
    assert_eq!(w.read(|m| m.inbox.len()), 1, "once each");
}

/// Locked at the last exit: the window opens locked, before anything of the list is drawn, and
/// a lock without a password lets go by itself.
#[gpui_kit::test]
fn the_lock_outlives_a_restart(cx: &mut TestAppContext) {
    let prefs = Prefs {
        locked: true,
        ..Prefs::default()
    };
    let backend: Arc<dyn Backend> = Arc::new(DemoBackend::without_clock(DemoOptions::default()));
    let p = prefs.clone();
    let model =
        cx.new(|cx| AppModel::new_with_prefs(backend, p, None, StartOptions::default(), cx));
    assert!(model.read_with(cx, |m, _| m.win.locked && m.snap.is_none()));
    let mut w = open_with(cx, Look::Tablo, Scenario::Normal, prefs, StartOptions::default());
    assert!(w.read(|m| m.app.as_ref().unwrap().behaviour.lock_hash.is_none() && !m.win.locked));
    lock(&mut w);
    assert!(w.read(|m| m.prefs.locked));
}

/// Wires the panels' windows to the window of a test, as `app::run` does.
fn with_panels(w: &mut Win) {
    let model = w.model.clone();
    w.cx.update(|window, cx| {
        let main = window.window_handle();
        crate::views::mini::init(cx, Some(main), model.clone(), false);
        crate::views::popout::init(cx, model, false);
    });
}

/// Statistics in a window of their own when BoltTorrent starts in the tray: the window comes
/// with the main one, not over what the user is doing; and not under the lock.
#[gpui_kit::test]
fn the_panels_windows_come_with_the_main_one(cx: &mut TestAppContext) {
    use crate::{layout::Panel, views::popout};
    let mut w = open(cx, Look::Tablo);
    w.update_model(|m, cx| {
        m.edit_layout(|l| l.windows.stats.open = true, cx);
        m.set_shown(false, cx);
    });
    with_panels(&mut w);
    w.cx.update(|_, cx| popout::restore_with_main(cx));
    w.settle();
    let up = |w: &mut Win| w.cx.update(|_, cx| popout::is_open(cx, Panel::Stats));
    assert!(!up(&mut w), "started in the tray");
    lock(&mut w);
    w.update_model(|m, cx| m.set_shown(true, cx));
    assert!(!up(&mut w), "the main window is up, but locked");
    w.update_model(|m, cx| crate::views::session_ctl::set_locked(m, false, cx));
    assert!(up(&mut w));
    assert!(w.read(|m| m.win.panels_up));
    // Locked with it open: it is out of sight, and nobody looks at it. On Linux, where a window
    // cannot be hidden, it is gone, and comes back after the lock.
    lock(&mut w);
    assert_eq!(up(&mut w), !cfg!(target_os = "linux"));
    assert!(w.read(|m| !m.win.panels_up));
    w.update_model(|m, cx| crate::views::session_ctl::set_locked(m, false, cx));
    assert!(up(&mut w) && w.read(|m| m.win.panels_up));
}

/// Ctrl+H folds Tablo's tiles, also for the next start; in Classic, which has none, it changes
/// nothing unseen, and the palette does not offer what only Tablo has.
#[gpui_kit::test]
fn folding_the_tiles_is_tablos_and_is_kept(cx: &mut TestAppContext) {
    on_both(|| {
        let mut w = open(cx, Look::Tablo);
        w.keys("ctrl-h");
        assert!(w.read(|m| m.prefs.layout.tablo.compact && m.hero_compact()));
        let mut w = open(cx, Look::Classic);
        w.keys("ctrl-h");
        assert!(w.read(|m| !m.prefs.layout.tablo.compact));
        // A low window folds them by itself; what is asked for by hand holds there, and a higher one
        // shows them again.
        let mut w = open(cx, Look::Tablo);
        let high = |w: &mut Win, h: f32| {
            w.cx.simulate_resize(gpui_kit::size(px(1200.), px(h)));
            w.frames(2);
            (w.read(|m| m.hero_compact()), w.drawn("hero-folded"))
        };
        // A Mac's window may be lower than Windows' before its rows run out.
        let low = crate::theme::size::low_window() - 20.;
        assert_eq!(high(&mut w, 820.), (false, false));
        assert_eq!(high(&mut w, low), (true, true));
        w.click_at("hero-expand");
        assert_eq!(high(&mut w, low), (false, false), "unfolded by hand");
        w.keys("ctrl-h");
        assert_eq!(high(&mut w, low), (true, true));
        assert_eq!(high(&mut w, 820.), (false, false));
        assert!(w.read(|m| !m.prefs.layout.tablo.compact));
        // Its queue has the same choice as the tile.
        high(&mut w, low);
        w.update_model(|m, cx| m.set_mode(Kind::Intake, cx));
        w.click_at("hero-after");
        assert!(w.drawn("hero-menu"));
        w.keys("escape");
        w.frames(2);
        assert!(!w.drawn("hero-menu"));
        for (look, there) in [(Look::Tablo, true), (Look::Classic, false)] {
            let mut w = open(cx, look);
            w.keys("ctrl-p");
            w.type_text("collapse");
            w.keys("enter");
            assert_eq!(w.read(|m| !m.palette_open && m.hero_compact()), there, "{look:?}");
        }
    });
}

/// The palette's box was made when the window opened: it follows the language.
#[gpui_kit::test]
fn the_palettes_box_follows_the_language(cx: &mut TestAppContext) {
    let _lang = crate::i18n::TEST_LOCK.lock();
    let mut w = open(cx, Look::Tablo);
    w.keys("ctrl-p escape");
    w.update_model(|m, cx| m.set_lang(crate::i18n::Lang::Ru, cx));
    w.keys("ctrl-p");
    w.find(&["Команда, настройка или раздача"]);
    w.update_model(|m, cx| m.set_lang(crate::i18n::Lang::En, cx));
    w.find(&["A command, a setting or a torrent"]);
}

/// The dialog closed takes its list of downloads with it; what waits for Air behind it comes up
/// then, one after another.
#[gpui_kit::test]
fn a_torrent_for_air_waits_behind_the_downloads(cx: &mut TestAppContext) {
    use crate::api::Source;
    for esc in [false, true] {
        let mut w = open_with(cx, Look::Tablo, Scenario::Normal, air_on(), StartOptions::default());
        let file = |n: u8| Source::File(format!("D:\\{n}.torrent"));
        w.update_model(|m, cx| {
            m.receive_as(Kind::Intake, vec![file(1), file(2)], cx);
            m.receive_as(Kind::Air, vec![file(3), file(4)], cx);
        });
        if esc {
            w.keys("escape");
        } else {
            w.click_at("g-cancel");
        }
        let gate = |w: &mut Win| w.read(|m| m.gate.clone().map(|g| (g.kind, g.source.unwrap())));
        assert_eq!(gate(&mut w), Some((Kind::Air, file(3))), "{esc}");
        assert_eq!(w.read(|m| m.inbox.len()), 1);
    }
}
