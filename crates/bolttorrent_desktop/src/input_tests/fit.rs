//! Issue #23: every text of the window fits its place, in every language.
//!
//! The window is laid out as it is for the user, but with letters that are the same on every
//! computer (`fit/letters.rs`: the bundled Inter, never a font of the system), and each frame is
//! read back from what was painted (`fit/scene.rs`). `fit/rules.rs` then looks at every text in
//! it: cut off at a side, out of its box, over its neighbour, shortened with «…». The words of
//! the window and figures must be seen whole: what `L` and `plural` gave, the units of `format.rs`,
//! and the pairs of `format!` in the sources (`fit/sources.rs`). Everything else is a name, a path
//! or an address, and may be shortened. A view does nothing for this: no mark, no list of its
//! labels.
//!
//! **A new view** is looked at once `fit/scenes.rs` knows a command line that opens it. Those are
//! collected by themselves: each name `--open` takes, each section of the Settings, each tab of
//! the details, each `--toast` and `--scenario`, and each line of the table in
//! `tools/gpui-shots.ps1`. So give a new dialog its `--open` name (`cli.rs`,
//! `AppModel::apply_start`), as the pictures need anyway; a state of a view that has no name of
//! its own (a filled list, an error) is one line in that table. Close a dialog in
//! `AppModel::close_all_dialogs`: its scenes share a window. What only a press opens (a dialog of
//! the remote page, the question about a file) is one line of `PRESSED` in `fit/scenes.rs`. `every_dialog_has_a_name` fails
//! while a view drawn over the window cannot be opened so. Menus need nothing: `the_menus_fit`
//! presses whatever opens one.
//!
//! **The languages** are English and Russian; `BT_FIT_LANG=hu` in the environment (or `all`) looks at
//! those of `languages/` too (`i18n::checked`). CI does that in a job of its own. A translation that
//! does not fit is told like any other text, with its English words.
//!
//! **A failure** tells the scene (`tools\gpui-shots.ps1 -Extra @{ x = '<scene>' }` takes its
//! picture), the language, the size of the window and of its text, the text with its place, and
//! where in the sources its words are. Give the text room or let it wrap, or let the whole of it go
//! where there is no room; a label cut to «…» is never the way out. A width made for a text grows
//! with the user's text size, and one measured in code counts figures of one width
//! (`tablo::figures_width`). `BT_FIT=<part of a scene>` in the environment looks only at the
//! scenes with that in them and prints what each frame shows.
//!
//! **A Mac** has a smaller window, other sizes and some other words. `BT_FIT_MAC=1` lays all of
//! that out on Windows; a change of the layout needs both. The letters are Inter's there too:
//! the Mac's own San Francisco is a little narrower.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

use gpui_kit::{AnyWindowHandle, HeadlessAppContext, MouseButton, TestDispatcher};

use super::*;
use crate::{
    i18n::{Lang, said},
    layout::Panel,
    model::{DetailsTab, PaneTab},
    theme,
    views::{add_window, mini, popout},
};

mod figures;
mod letters;
mod menus;
mod proofs;
mod rules;
mod scene;
mod scenes;
mod sources;
mod spoken;

use letters::Letters;
use rules::{Fault, Words};
use scene::{Cut, Frame, Reader, Rect};
use scenes::Scene;

/// As high as any page of the window with all of its rows.
const TALL: f32 = 3000.;

/// A size of the window and of its text, in %.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Size {
    w: f32,
    h: f32,
    text: u32,
}

impl std::fmt::Display for Size {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}×{}, text {} %", self.w, self.h, self.text)
    }
}

/// The same day every day, and one with long names around it.
fn same_day() {
    let day = chrono::NaiveDate::from_ymd_opt(2026, 9, 23).unwrap();
    crate::clock::stop(day.and_hms_opt(20, 48, 36).unwrap());
}

/// The window a scene is in.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Pane {
    Main,
    /// `--open mini`.
    Mini,
    /// `--open stats-window`, `--open details-window`.
    Out(Panel),
    /// `--open gate-window` and the like: the add dialog in a window of its own.
    Add,
}

impl Pane {
    fn of(scene: &Scene) -> Pane {
        match scene.open() {
            "mini" => Pane::Mini,
            "stats-window" => Pane::Out(Panel::Stats),
            "details-window" => Pane::Out(Panel::Details),
            "gate-window" | "several-window" | "links-window" => Pane::Add,
            _ => Pane::Main,
        }
    }

    /// The smallest window and the one it opens with, with the text as it comes and the biggest
    /// one. The high window is first: it shows what the others have to scroll to.
    fn sizes(self) -> Vec<Size> {
        let min = |text: f32| match self {
            Pane::Main => theme::size::window_min(text),
            Pane::Mini => mini::SIZE,
            Pane::Out(p) => popout::min_size(p),
            Pane::Add => add_window::min_size(),
        };
        let big = match self {
            Pane::Main => theme::size::window_default(),
            Pane::Mini => mini::SIZE,
            Pane::Out(p) => popout::default_size(p),
            Pane::Add => (add_window::min_size().0, add_window::MOST),
        };
        let size = |(w, h), text| Size { w, h, text };
        let mut out = vec![size(min(1.25), 125), size(big, 125), size(big, 100), size(min(1.), 100)];
        out.dedup();
        if self == Pane::Mini {
            // It has one size and nothing to scroll.
            out.truncate(2);
            out[1].text = 100;
        } else {
            out.insert(0, size((min(1.25).0, TALL), 125));
        }
        out
    }
}

/// A label in a box: is a translation too long for a place made for its English words?
#[derive(Clone, Debug)]
struct Label {
    /// Where the words are in the sources, the English ones, the window's size and the scene: the
    /// same in two languages for the same place.
    key: [String; 4],
    text: String,
    width: f32,
    /// How wide the box is it stands in.
    room: f32,
}

/// The window of a test whose text is laid out with the letters of Inter and can be read back.
struct Glass {
    w: Win,
    /// The window of its own the scene is in, if it is.
    own: Option<VisualTestContext>,
    scene: Scene,
    size: Size,
    /// The texts a window as high as its content shows whole: in a lower one they are out of
    /// sight only until the list or the page is scrolled.
    whole: HashSet<String>,
    /// What a dialog showed there, and how far from the left: a low window has to scroll to it.
    dialog: BTreeMap<String, (f32, f32)>,
    labels: Vec<Label>,
    /// The words of the languages as far as they were said.
    words: Rc<Words>,
    letters: Arc<Letters>,
    reader: Reader,
    // The app closes with it, after the window's handles are gone.
    _app: HeadlessAppContext,
}

impl Glass {
    /// The window of `scene` without what the scene opens in it (`show`).
    fn new(scene: &Scene, lang: Lang, letters: Arc<Letters>) -> Glass {
        same_day();
        crate::api::demo::AT_ONCE.set(true);
        crate::i18n::set_lang(lang);
        said::listen();
        let args = scene.args();
        let reader = Reader::new(letters.clone());
        let r = reader.clone();
        let assets = Arc::new(crate::icons::Assets);
        let app = HeadlessAppContext::with_platform(letters.clone(), assets, move || {
            Ok(Some(Box::new(r.clone())))
        });
        // The usual test context, turned to the app of the headless one: that one alone takes a
        // renderer, and `Win` with its clicks and keys is made for this one.
        let mut cx = TestAppContext::build(TestDispatcher::new(0), None);
        cx.app = app.app.clone();
        cx.dispatcher = app.background_executor.dispatcher().as_test().unwrap().clone();
        cx.background_executor = app.background_executor.clone();
        cx.foreground_executor = app.foreground_executor.clone();
        let backend = DemoBackend::without_clock(DemoOptions {
            scenario: args.scenario,
            reach_none: args.reach_none,
            awards: args.awards,
            theme: ThemePref::Dark,
            update: args.update,
        });
        let prefs = Prefs {
            lang,
            layout: args.layout.as_deref().map(crate::layout::from_arg).unwrap_or_default(),
            ..Prefs::default()
        };
        let mut w = open_on(&mut cx, args.look.unwrap(), Arc::new(backend), prefs, StartOptions::default());
        let model = w.model.clone();
        w.cx.update(|window, cx| {
            let main = window.window_handle();
            mini::init(cx, Some(main), model.clone(), true);
            popout::init(cx, model.clone(), true);
            add_window::init(cx, model, true);
        });
        Glass {
            w,
            own: None,
            scene: scene.clone(),
            size: Pane::Main.sizes()[0],
            whole: HashSet::new(),
            dialog: BTreeMap::new(),
            labels: Vec::new(),
            words: Rc::new(Words::new(HashMap::new())),
            letters,
            reader,
            _app: app,
        }
    }

    /// Closes what the scene before opened, and opens what this one does.
    fn show(&mut self, scene: &Scene) {
        let was = std::mem::replace(&mut self.scene, scene.clone());
        self.whole.clear();
        self.dialog.clear();
        if self.own.take().is_some() {
            self.w.cx.update(|_, cx| match Pane::of(&was) {
                Pane::Out(p) => popout::close(cx, p),
                Pane::Add => add_window::cancel(cx),
                _ => mini::toggle(cx),
            });
            self.w.settle();
        }
        let start = scene.args().start;
        let mode = start.mode;
        self.w.update_model(|m, cx| {
            m.close_all_dialogs(cx);
            m.close_stats(cx);
            m.details = None;
            m.picking_look = false;
            m.win.locked = false;
            m.win.logs_peers = false;
            m.logs_events = false;
            m.toasts.clear();
            m.panel_tab = DetailsTab::ALL[0];
            m.pane_tab = PaneTab::ALL[0];
            m.mode = mode.unwrap_or(Kind::Intake);
        });
        self.w.frames(1);
        assert!(
            !self.w.read(|m| m.modal_open()),
            "a dialog of «{}» stays open after `AppModel::close_all_dialogs`: the lock would leave it on screen",
            was.0,
        );
        let main: Vec<AnyWindowHandle> = self.w.cx.windows();
        self.w.update_model(|m, cx| m.apply_start(start, cx));
        self.w.frames(1);
        let pane = Pane::of(scene);
        if pane != Pane::Main {
            self.w.cx.update(|_, cx| match pane {
                Pane::Out(p) => popout::open(cx, p).detach(),
                // It opens by itself: the model says that the dialog has a window of its own.
                Pane::Add => {}
                _ => mini::open(cx, mode).detach(),
            });
            self.w.settle();
            let own = self.w.cx.windows().into_iter().find(|w| !main.contains(w));
            let own = own.unwrap_or_else(|| panic!("«{}» opened no window", scene.0));
            self.own = Some(VisualTestContext::from_window(own, &self.w.cx));
        }
        self.press_all();
    }

    /// The presses of the scene (`scenes::PRESSED`), in a window high enough for all of it.
    fn press_all(&mut self) {
        let scene = self.scene.clone();
        if scene.presses().next().is_none() {
            return;
        }
        // Classic's pane too: its lines are pressed where they are drawn.
        let pane = self.w.update_model_ret(|m, _| std::mem::replace(&mut m.prefs.layout.classic.pane_h, 1200.));
        self.resize(Pane::of(&scene).sizes()[0]);
        self.frames(3);
        for step in scene.presses() {
            let (button, what) = match step.strip_prefix('^') {
                Some(rest) => (MouseButton::Right, rest),
                None => (MouseButton::Left, step),
            };
            let at = match what.strip_prefix('=') {
                Some(words) => loop {
                    let f = self.frame();
                    let said = self.words();
                    let is = |t: &&scene::Shown| {
                        t.cut.is_none()
                            && (t.text.as_ref() == words
                                || said.said.get(t.text.as_ref()).is_some_and(|s| s.en == words || s.also.iter().any(|a| a == words)))
                    };
                    // A menu lies over what has the same words.
                    let found = f.texts.iter().filter(is).max_by_key(|t| t.order).map(|t| t.rows[0].at.middle());
                    if found.is_some() || !self.w.read(|m| m.modal_open()) || !self.page_down() {
                        break found;
                    }
                },
                None => self.cx().debug_bounds(what.to_owned().leak()).map(|b| b.center()),
            };
            let at = at.unwrap_or_else(|| panic!("«{}»: nothing on screen to press as {step}", scene.0));
            self.cx().simulate_mouse_move(at, None, Modifiers::none());
            self.cx().simulate_mouse_down(at, button, Modifiers::none());
            self.cx().simulate_mouse_up(at, button, Modifiers::none());
            self.frames(3);
        }
        self.w.update_model(|m, _| m.prefs.layout.classic.pane_h = pane);
    }

    /// The window the scene is in.
    fn cx(&mut self) -> &mut VisualTestContext {
        self.own.as_mut().unwrap_or(&mut self.w.cx)
    }

    fn frames(&mut self, n: usize) {
        for _ in 0..n {
            self.cx().update(|window, _| window.refresh());
            self.cx().run_until_parked();
        }
    }

    fn resize(&mut self, size: Size) {
        self.size = size;
        self.w.update_model(|m, cx| {
            let mut a = m.prefs.appearance.clone();
            a.text_size = size.text;
            m.set_appearance(a, cx);
        });
        self.cx().simulate_resize(gpui_kit::size(px(size.w), px(size.h)));
        // Some parts measure the room they were given and lay themselves out in the next frame.
        self.frames(2);
    }

    fn frame(&mut self) -> Frame {
        self.cx().update(|window, _| window.render_to_image()).unwrap();
        self.reader.frame.borrow().clone()
    }

    /// A page down in the dialog; false at its end. A card is no higher than it needs to be, not
    /// even in a window without an end: Settings are read page after page.
    fn page_down(&mut self) -> bool {
        let before = self.frame().print();
        let page = self.size.h.min(900.) * 0.45;
        self.wheel(gpui_kit::point(px(self.size.w * 0.6), px(self.size.h * 0.5)), 0., -page);
        self.frame().print() != before
    }

    /// What is wrong further down in the dialog, if one is open.
    fn faults_below(&mut self) -> Vec<Fault> {
        let mut out = Vec::new();
        if self.own.is_some() || !self.w.read(|m| m.modal_open()) {
            return out;
        }
        let mut pages = 0;
        while pages < 40 && self.page_down() {
            out.extend(self.faults());
            pages += 1;
        }
        if pages > 0 {
            self.wheel(gpui_kit::point(px(self.size.w * 0.6), px(self.size.h * 0.5)), 0., 60_000.);
        }
        out
    }

    /// The words said so far: they are put in order only when there are new ones.
    fn words(&mut self) -> Rc<Words> {
        if said::count_of(&self.words.said) != said::count() {
            self.words = Rc::new(Words::new(said::so_far()));
        }
        self.words.clone()
    }

    /// Everything wrong with the window as it is now.
    fn faults(&mut self) -> Vec<Fault> {
        let f = self.frame();
        let words = self.words();
        if self.size.h >= TALL {
            let whole = || f.texts.iter().filter(|t| t.cut.is_none());
            self.whole.extend(whole().map(|t| t.text.to_string()));
            if self.w.read(|m| m.modal_open()) {
                let own = whole().filter(|t| words.said.contains_key(t.text.as_ref()));
                self.dialog.extend(own.map(|t| (t.text.to_string(), (t.rows[0].at.l, t.rows[0].at.r))));
            }
        }
        self.labels.extend(rules::labels(&f, &words).into_iter().map(|(at, text, width, room)| Label {
            key: [at, words.said[&text].en.clone(), self.size.to_string(), self.scene.0.clone()],
            text,
            width,
            room,
        }));
        let mut out = rules::faults(&f, &words, &self.letters);
        // What the user typed may be longer than its box; a number there, or the window's own
        // words (a placeholder), may not.
        let boxes = self.boxes();
        out.retain(|x| x.cut != Some(Cut::Height) || !self.whole.contains(&x.text));
        out.retain(|x| x.cut.is_none() || x.own || !boxes.iter().any(|b| b.over(&x.at)));
        let (cut, mut out): (Vec<Fault>, Vec<Fault>) = out.into_iter().partition(|x| x.cut.is_some());
        let cut = self.not_scrolled_away(&f, cut);
        out.extend(self.cut_without_the_rest_too(cut));
        out.extend(self.narrow_boxes(&words));
        if self.size == Pane::of(&self.scene).sizes()[1] {
            out.extend(self.out_of_reach(&f, &words));
        }
        out
    }

    /// The text boxes on screen.
    fn boxes(&mut self) -> Vec<Rect> {
        let lines = self.w.boxes.lines.borrow().clone();
        let areas = self.w.boxes.areas.borrow().clone();
        self.cx().update(|window, cx| {
            let line = lines.iter().map(|s| (s.read(cx).input_bounds(), s.focus_handle(cx)));
            let area = areas.iter().map(|s| (s.read(cx).input_bounds(), s.focus_handle(cx)));
            line.chain(area).filter(|b| b.1.is_rendered(window)).map(|b| b.0.into()).collect()
        })
    }

    /// The boxes too narrow for the number in them or for what an empty one says. One with no room
    /// at all paints nothing, so the frame does not tell of it (the first bug of the issue: a long
    /// unit left the number no place).
    fn narrow_boxes(&mut self, words: &Words) -> Vec<Fault> {
        let lines = self.w.boxes.lines.borrow().clone();
        let letters = self.letters.clone();
        self.cx().update(|window, cx| {
            let shown = lines.iter().filter(|s| s.focus_handle(cx).is_rendered(window));
            shown
                .filter_map(|s| {
                    let s = s.read(cx);
                    let value = s.value().to_string();
                    let text = if value.is_empty() { s.presentation().placeholder().to_string() } else { value };
                    let at: Rect = s.input_bounds().into();
                    let need = letters.narrowest(&text)?;
                    (words.own(&text) && need > at.w() + scene::SLACK).then(|| Fault {
                        place: words.place(&text),
                        what: format!("needs {need:.0} px at the least and its box leaves it {:.0}, {at:?}", at.w()),
                        text,
                        at,
                        clip: at,
                        cut: None,
                        own: true,
                        order: 0,
                    })
                })
                .collect()
        })
    }

    /// The texts of `cut` that stay where they are when the wheel turns over them: what they stand
    /// in does not scroll, so nothing will ever show the rest of them.
    fn not_scrolled_away(&mut self, f: &Frame, mut cut: Vec<Fault>) -> Vec<Fault> {
        let mut out: Vec<Fault> = Vec::new();
        while !cut.is_empty() {
            let x = cut.remove(0);
            let (at, clip) = (x.at, x.clip);
            let step = |low: bool, size: f32| if low { size / 2. } else { -size / 2. };
            let (dx, dy) = match x.cut {
                Some(Cut::Side(_)) => (step(at.l - clip.l < clip.r - at.r, clip.w().min(200.)), 0.),
                _ => (0., step(at.t - clip.t < clip.b - at.b, 120.)),
            };
            let places = |f: &Frame, x: &Fault| -> Vec<Rect> {
                let texts = f.texts.iter().filter(|t| t.text.as_ref() == x.text).map(|t| t.rows[0].at);
                texts.chain(f.icons.iter().filter(|i| i.name.as_ref() == x.text).map(|i| i.at)).collect()
            };
            // On the text itself, then further in: the edge of a pane may be a handle to drag it by.
            let mut then = f.clone();
            for further in [0., 40.] {
                let at = at.middle() + gpui_kit::point(px(0.), px(further * dy.signum()));
                self.wheel(at, dx, dy);
                then = self.frame();
                self.wheel(at, -dx, -dy);
                if places(f, &x) != places(&then, &x) {
                    break;
                }
            }
            let moved = |x: &Fault| places(f, x) != places(&then, x);
            if !moved(&x) {
                out.push(x);
            }
            cut.retain(|x| !moved(x));
        }
        out
    }

    /// The texts of `cut` without those that only what the scene opened keeps from scrolling: a
    /// panel over the window takes the wheel for itself.
    fn cut_without_the_rest_too(&mut self, mut cut: Vec<Fault>) -> Vec<Fault> {
        let bare = self.scene.bare();
        if cut.is_empty() || bare == self.scene || self.own.is_some() {
            return cut;
        }
        let (scene, size) = (self.scene.clone(), self.size);
        let (whole, dialog) = (std::mem::take(&mut self.whole), std::mem::take(&mut self.dialog));
        self.show(&bare);
        self.resize(size);
        let f = self.frame();
        let there = |x: &Fault| f.texts.iter().any(|t| t.text.as_ref() == x.text && t.rows[0].at == x.at);
        let below: Vec<Fault> = cut.iter().filter(|x| there(x)).cloned().collect();
        cut.retain(|x| !there(x));
        cut.extend(self.not_scrolled_away(&f, below));
        self.show(&scene);
        self.resize(size);
        (self.whole, self.dialog) = (whole, dialog);
        cut
    }

    /// The words of a dialog that are not in a low window, and nothing scrolls where they would be.
    /// (Where something does, the dialog may have left them out for want of room.)
    fn out_of_reach(&mut self, f: &Frame, words: &Words) -> Vec<Fault> {
        let mut left = std::mem::take(&mut self.dialog);
        f.texts.iter().filter(|t| t.cut.is_none()).for_each(|t| {
            left.remove(t.text.as_ref());
        });
        // The wheel all over the dialog: it has columns, and lists of its own in them.
        let all = [0.5, 0.12, 0.3, 0.7, 0.88].into_iter().flat_map(|x| [0.55, 0.3, 0.8].map(|y| (x, y)));
        for (x, y) in all {
            if left.is_empty() {
                break;
            }
            let at = gpui_kit::point(px(self.size.w * x), px(self.size.h * y));
            self.wheel(at, 0., -200.);
            let then = self.frame();
            self.wheel(at, 0., 200.);
            let gone = |t: &&scene::Shown| !then.texts.iter().any(|n| n.text == t.text && n.rows[0].at == t.rows[0].at);
            let row = |p: &&scene::Panel| !then.panels.iter().any(|n| n.at == p.at);
            let texts = f.texts.iter().filter(gone).map(|t| t.rows[0].at);
            let moved = texts.chain(f.panels.iter().filter(row).map(|p| p.seen)).reduce(|a, b| a.or(&b));
            if let Some(m) = moved {
                left.retain(|_, (l, r)| *l > m.r || *r < m.l);
            }
        }
        let at = Rect::default();
        left.into_keys()
            .map(|text| Fault {
                place: words.place(&text),
                text,
                what: "is not in a window as low as this, and the dialog does not scroll to it".to_owned(),
                at,
                clip: at,
                cut: None,
                own: true,
                order: 0,
            })
            .collect()
    }

    fn wheel(&mut self, at: Point<Pixels>, dx: f32, dy: f32) {
        self.cx().simulate_event(gpui_kit::ScrollEvent {
            position: at,
            // As a mouse's wheel does it: a touchpad's pixels go by the way of the whole gesture.
            delta: gpui_kit::ScrollDelta::Lines(gpui_kit::point(dx / 20., dy / 20.)),
            modifiers: Modifiers::none(),
            touch_phase: gpui_kit::TouchPhase::Moved,
            source: gpui_kit::ScrollSource::Pointer,
        });
        self.frames(1);
    }
}

/// What is wrong in each scene, language and size.
type Found = BTreeMap<(usize, &'static str), Vec<(Size, String)>>;

/// Does `job` for each of `jobs`, on as many threads as the computer has.
fn on_all_cores<J: Sync>(jobs: &[J], job: impl Fn(&J, &Arc<Letters>) + Sync) {
    let next = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    // The window and its fonts are heavy on the stack in a debug build.
    std::thread::scope(|s| {
        for _ in 0..threads.min(jobs.len()) {
            let work = || {
                crate::theme::AS_MAC.set(std::env::var("BT_FIT_MAC").is_ok());
                let letters = Arc::new(Letters::new());
                while let Some(j) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) {
                    job(j, &letters);
                }
            };
            std::thread::Builder::new().stack_size(8 << 20).spawn_scoped(s, work).unwrap();
        }
    });
}

/// The scenes by the windows they share, in each of `langs`: those that differ only in what is
/// opened go into one, `at_once` of them.
fn shared(scenes: &[Scene], at_once: usize, langs: &[Lang]) -> Vec<(Lang, Vec<usize>)> {
    let mut bases: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (n, s) in scenes.iter().enumerate() {
        bases.entry(s.base()).or_default().push(n);
    }
    let some = bases.values().flat_map(|all| all.chunks(at_once));
    some.flat_map(|some| langs.iter().map(|l| (*l, some.to_vec())).collect::<Vec<_>>()).collect()
}

/// Every scene in every language and size.
fn walk(scenes: &[Scene]) -> Vec<String> {
    let jobs = shared(scenes, 12, &crate::i18n::checked());
    let found = Mutex::new(Found::new());
    let labels = Mutex::new(Vec::new());
    on_all_cores(&jobs, |(lang, some), letters| {
        let mut g = Glass::new(&scenes[some[0]], *lang, letters.clone());
        let mut looked = HashSet::new();
        for &n in some {
            g.show(&scenes[n]);
            let mut out = Vec::new();
            for (i, size) in Pane::of(&scenes[n]).sizes().into_iter().enumerate() {
                g.resize(size);
                // The same picture as in another scene of this window: that one tells of it.
                if i == 0 && !looked.insert(g.frame().print()) {
                    break;
                }
                out.extend(g.faults().into_iter().map(|x| (size, x.to_string())));
                // The low window lays the lines out as the high one does.
                if i != 1 {
                    out.extend(g.faults_below().into_iter().map(|x| (size, x.to_string())));
                }
            }
            found.lock().unwrap().insert((n, lang.as_str()), out);
        }
        let own = g.labels.drain(..).map(|l| (*lang, l));
        labels.lock().unwrap().extend(own);
    });
    let mut out = told(scenes, found.into_inner().unwrap());
    out.extend(too_long(&labels.into_inner().unwrap()));
    out
}

/// The faults as the failure tells them, each once: the list behind forty dialogs is one list.
fn told(scenes: &[Scene], found: Found) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for ((n, lang), faults) in found {
        for (size, x) in faults {
            let what = format!("{lang}, {size}: {x}");
            if seen.insert(what.clone()) {
                out.push(format!("{} | {what}", scenes[n].0));
            }
        }
    }
    out
}

/// Item 3 of the issue: the translations much longer than their English words that take all of a
/// box made for those, one as wide in both languages. They fit by a pixel: the next change of the
/// words or of the font cuts them.
fn too_long(labels: &[(Lang, Label)]) -> Vec<String> {
    let mut english: HashMap<&[String; 4], Vec<&Label>> = HashMap::new();
    for (_, l) in labels.iter().filter(|(lang, _)| *lang == Lang::En) {
        english.entry(&l.key).or_default().push(l);
    }
    let mut out = BTreeMap::new();
    for (lang, l) in labels.iter().filter(|(lang, _)| *lang != Lang::En) {
        let same_box = |en: &&&Label| (en.room - l.room).abs() <= 1.;
        let Some(en) = english.get(&l.key).and_then(|all| all.iter().find(same_box)) else { continue };
        if l.width > en.width * 1.3 && l.room - l.width < 4. {
            let [at, words, size, scene] = &l.key;
            out.entry((at, lang.as_str())).or_insert_with(|| format!(
                "{scene} | {}, {size}: «{}» takes {:.0} px of the {:.0} its box has; «{words}» takes {:.0}. Say it shorter or make the box wider ({at})",
                lang.as_str(), l.text, l.width, l.room, en.width,
            ));
        }
    }
    out.into_values().collect()
}

fn fail(found: Vec<String>) {
    assert!(
        found.is_empty(),
        "{} texts do not fit (what to do about one: the top of input_tests/fit.rs)\n{}",
        found.len(),
        found.join("\n"),
    );
}

/// Everything the window opens, in every language, size and text size.
#[test]
fn every_text_fits() {
    let scenes = scenes::asked();
    if scenes::ask().is_some() {
        scenes.iter().for_each(tell);
    }
    fail(walk(&scenes));
}

/// What each frame of a scene shows, for one who looks into a failure.
fn tell(scene: &Scene) {
    for lang in crate::i18n::checked() {
        let mut g = Glass::new(scene, lang, Arc::new(Letters::new()));
        g.show(scene);
        for size in Pane::of(scene).sizes() {
            g.resize(size);
            println!("{} | {}, {size}", scene.0, lang.as_str());
            g.frame().tell();
        }
    }
}
