//! The setup window: GPUI + GPUI Kit like the app, in the look the owner picked in round 12:
//! «Табло» (640 × 440, own frame, «Ночь» / «Бумага» after the system theme, one lime accent,
//! Inter Display, progress as a big percent) for install, update, maintenance and errors, and
//! «Опись» rows for uninstall and the list of what is installed.
//!
//! `SetupView` holds the state and the actions; `screens` draw it with `kit`; the engine runs on a
//! thread of its own and reports through a channel.

pub mod assets;
pub mod demo;
pub mod kit;
pub mod motion;
pub mod screens;
pub mod state;
pub mod theme;
pub mod words;
pub mod wsys;

use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicI32, Ordering},
    },
    time::{Duration, Instant},
};

use gpui_kit::{
    App, AppContext as _, AsyncApp, Bounds, Context, Entity, FocusHandle,
    InteractiveElement as _, IntoElement, KeyDownEvent, Keystroke, ParentElement as _,
    PathPromptOptions, Render, SharedString, Styled as _, TitlebarOptions, WeakEntity, Window,
    WindowAppearance, WindowBackgroundAppearance, WindowBounds, WindowOptions,
    component::{Theme, ThemeMode, TitleBar},
    div, px, size,
};
use bolttorrent_setup::{
    Action, Outcome, Request, SetupError,
    error::code,
    i18n::{L, Lf},
    payload::Payload,
    run::Event,
    selfremove,
    state::{
        current_options, data_elsewhere, data_summary, detect, installed_on, open_copies, previous_opener, status,
        torrent_opener,
    },
    sys::System,
};

use kit::{Act, Ctl, Ui};
use state::{Opt, Screen, State};
use theme::{INTER, Palette, fs};

/// The window's logical size (the concept's 640 × 440).
pub const SIZE: (f32, f32) = (640., 440.);

static EXIT: AtomicI32 = AtomicI32::new(code::CANCELLED);

/// Where a relocated copy reports to the installed copy that waits for it.
#[derive(Clone, Debug, Default)]
pub struct Finish {
    pub result: Option<PathBuf>,
    pub wait_pid: Option<u32>,
}

/// Frames of the window while a script plays (`--film`), then quit.
#[derive(Clone, Debug)]
pub struct Film {
    pub dir: PathBuf,
    /// (ms after the start, act): `press <control id>`, `key <keystroke>`.
    pub acts: Vec<(u64, String)>,
    pub from: u64,
    pub to: u64,
}

impl Film {
    /// `"600 press install; 1500 key tab"`.
    pub fn parse_acts(text: &str) -> Result<Vec<(u64, String)>, String> {
        text.split(';')
            .map(str::trim)
            .filter(|a| !a.is_empty())
            .map(|a| {
                let (at, act) = a.split_once(' ').ok_or_else(|| format!("bad act: {a}"))?;
                let at = at.parse().map_err(|_| format!("bad time in act: {a}"))?;
                Ok((at, act.trim().to_owned()))
            })
            .collect()
    }
}

enum Msg {
    Event(Event),
    Done(Result<Outcome, SetupError>),
}

pub struct SetupView {
    pub state: State,
    /// None in a picture of a screen: buttons do nothing there.
    sys: Option<System>,
    payload: Option<Payload>,
    last: Option<Request>,
    finish: Finish,
    focus: FocusHandle,
    dark: Option<bool>,
    running: Rc<Cell<bool>>,
    cancel: Option<Arc<AtomicBool>>,
    // the controls of the last frame (kit::Ctl)
    handles: Vec<FocusHandle>,
    acts: Vec<Act>,
    ids: Vec<SharedString>,
    primary: Option<usize>,
    escape: Option<Act>,
    hover: Option<SharedString>,
    /// The screen the focus was last put on its main button for.
    focused_for: Option<Option<Instant>>,
    title: String,
}

/// Reads what the window shows about the computer: what is installed and how, the user's data,
/// who opens .torrent, whether BoltTorrent is open, the free space. Read only.
pub fn read_facts(s: &mut State, sys: &System) {
    match detect(sys) {
        Some(i) => {
            s.installed = i.version.clone();
            s.dir = i.dir.clone();
            s.installed_on = installed_on(sys, &i);
            s.status = Some(status(sys, &i));
            s.current = current_options(sys, &i);
            s.installed_size = i
                .record
                .as_ref()
                .map(|r| r.files.iter().map(|f| f.size).sum())
                .filter(|n: &u64| *n > 0)
                .unwrap_or(s.size);
            s.app = Some(i.app_exe());
            s.open = !open_copies(sys, &i.dir).is_empty();
        }
        None => {
            s.installed = None;
            s.installed_on = None;
            s.status = None;
            s.app = None;
            s.open = false;
        }
    }
    s.data = data_summary(sys);
    s.data_elsewhere = data_elsewhere(sys);
    s.opener = torrent_opener(sys, &s.dir);
    s.previous = previous_opener(sys);
    s.free = sys.fs.free_space(&s.dir).ok();
}

/// Starts a BoltTorrent the run had closed again after it failed or was stopped: the version is the
/// old one, and its torrents should not stay down. In the tray: this window has something to say.
fn bring_back(s: &State, sys: &System) -> bool {
    let files = matches!(s.action, Action::Install | Action::Repair);
    files
        && s.was_open
        && open_copies(sys, &s.dir).is_empty()
        && s.app
            .as_ref()
            .is_some_and(|app| sys.fs.exists(app) && sys.shell.launch_in_tray(app).is_ok())
}

impl SetupView {
    fn new(launch: &Launch, running: Rc<Cell<bool>>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe_window_appearance(window, |_, _, cx| cx.notify())
            .detach();
        if let Some(req) = launch.start.clone() {
            // --install or --repair without --quiet: straight to the progress page
            cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
                let _ = this.update(cx, |v, cx| v.start(req, cx));
            })
            .detach();
        }
        SetupView {
            state: launch.state.clone(),
            sys: launch.sys.clone(),
            payload: launch.payload.clone(),
            last: None,
            finish: launch.finish.clone(),
            focus: cx.focus_handle(),
            dark: launch.dark,
            running,
            cancel: None,
            handles: Vec::new(),
            acts: Vec::new(),
            ids: Vec::new(),
            primary: None,
            escape: None,
            hover: None,
            focused_for: None,
            title: String::new(),
        }
    }

    // ---- runs -----------------------------------------------------------------------------------

    fn start(&mut self, req: Request, cx: &mut Context<Self>) {
        if !self.running.get() {
            self.state.was_open = false;
        }
        self.run(req, cx);
    }

    /// A run, or another try of it: what was open before the first one is open after the last.
    fn run(&mut self, mut req: Request, cx: &mut Context<Self>) {
        let Some(sys) = self.sys.clone() else {
            return;
        };
        if self.running.get() {
            return;
        }
        let flag = Arc::new(AtomicBool::new(false));
        req.cancel = Some(flag.clone());
        self.cancel = Some(flag);
        self.state.open = !open_copies(&sys, &self.state.dir).is_empty();
        self.state.was_open |= self.state.open && self.state.installed.is_some();
        if req.action == Action::Repair {
            let st = self.state.status;
            self.state.fixed = (
                st.is_some_and(|s| !s.start_menu),
                st.is_some_and(|s| !s.apps_entry),
            );
        }
        self.state.begin(req.action);
        self.last = Some(req.clone());
        self.running.set(true);
        let payload = self.payload.clone();
        let finish = self.finish.clone();
        let dir = self.state.dir.clone();
        let (tx, rx) = async_channel::unbounded::<Msg>();
        std::thread::spawn(move || {
            let r = bolttorrent_setup::perform(&sys, payload.as_ref(), &req, &mut |e| {
                let _ = tx.send_blocking(Msg::Event(e));
            });
            let code = r.as_ref().map_or_else(SetupError::exit_code, |_| code::OK);
            let leftovers = r.as_ref().map(|o| o.leftovers.clone()).unwrap_or_default();
            let dir = r
                .as_ref()
                .ok()
                .and_then(|o| o.app.parent().map(Path::to_owned))
                .unwrap_or(dir);
            // tells a waiting installed copy the result, then removes what it held
            let notes = selfremove::finalize(
                &sys,
                finish.result.as_deref(),
                finish.wait_pid,
                code,
                &leftovers,
                &dir,
                req.action,
            );
            let _ = tx.send_blocking(Msg::Done(r.map(|mut o| {
                o.notes.extend(notes);
                o
            })));
        });
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            while let Ok(msg) = rx.recv().await {
                let last = matches!(msg, Msg::Done(_));
                let gone = this
                    .update(cx, |v, cx| {
                        v.on_msg(msg);
                        cx.notify();
                    })
                    .is_err();
                if gone || last {
                    break;
                }
            }
        })
        .detach();
        cx.notify();
    }

    fn on_msg(&mut self, msg: Msg) {
        match msg {
            Msg::Event(e) => {
                self.state.event(e);
                // «Stop?» can no longer win once the files are in
                if self.state.screen == Screen::Stop && self.state.progress.copied() {
                    self.state.go(Screen::Progress);
                }
            }
            Msg::Done(Ok(o)) => {
                self.running.set(false);
                EXIT.store(code::OK, Ordering::SeqCst);
                let action = self.state.action;
                if let Some(sys) = self.sys.clone() {
                    read_facts(&mut self.state, &sys);
                    self.state.options = self.state.current;
                    match action {
                        Action::Install | Action::Repair => {
                            // it was open: it starts again, as a click on its shortcut
                            if self.state.was_open
                                && let Some(app) = self.state.app.clone()
                                && sys.shell.launch(&app).is_ok()
                            {
                                self.state.relaunched = true;
                            }
                            if action == Action::Repair {
                                self.state.replaced = o.replaced.len();
                            } else if self.state.options.torrent
                                && let Some(app) = &self.state.app
                                && !bolttorrent_winint::associations(&sys.root, app).torrent
                            {
                                self.state.assoc_kept = Some(self.state.opener.clone().unwrap_or_else(
                                    || L("another program", "другой программой").to_owned(),
                                ));
                            }
                        }
                        Action::Uninstall => {
                            self.state.data_gone = !sys.fs.exists(&self.state.data_dir);
                        }
                        Action::Modify => {}
                    }
                }
                self.state.finished(o.notes);
                self.write_log();
            }
            Msg::Done(Err(e)) => {
                self.running.set(false);
                EXIT.store(e.exit_code(), Ordering::SeqCst);
                let mut back = false;
                if let Some(sys) = self.sys.clone() {
                    read_facts(&mut self.state, &sys);
                    back = bring_back(&self.state, &sys);
                }
                self.state.failed(&e);
                if back {
                    self.state.notes.push(
                        L("BoltTorrent is running again", "BoltTorrent снова запущен").to_owned(),
                    );
                }
                self.write_log();
            }
        }
    }

    fn log_path(&self) -> Option<PathBuf> {
        self.sys
            .as_ref()
            .map(|s| s.paths.temp.join("BoltTorrent-setup.log"))
    }

    fn write_log(&self) {
        if let (Some(sys), Some(path)) = (&self.sys, self.log_path()) {
            let text = self.state.log.join("\r\n") + "\r\n";
            let _ = sys.fs.write_atomic(&path, text.as_bytes());
        }
    }

    fn open_copies_now(&mut self) -> bool {
        if let Some(sys) = &self.sys {
            self.state.open = !open_copies(sys, &self.state.dir).is_empty();
        }
        self.state.open
    }

    // ---- actions --------------------------------------------------------------------------------

    pub fn go(&mut self, screen: Screen, cx: &mut Context<Self>) {
        self.state.go(screen);
        cx.notify();
    }

    /// [I1, I2] Install with the options as chosen.
    pub fn install(&mut self, cx: &mut Context<Self>) {
        let mut req = Request::new(Action::Install, self.state.options);
        if self.state.installed.is_none() {
            req.dir = Some(self.state.dir.clone());
        }
        self.start(req, cx);
    }

    /// [M1u] Update over the installed build, its options as Windows has them.
    pub fn update(&mut self, cx: &mut Context<Self>) {
        self.state.options = self.state.current;
        if self.open_copies_now() {
            self.state.pending = Action::Install;
            self.state.action = Action::Install;
            self.state.back = self.state.screen;
            self.go(Screen::Ask, cx);
            return;
        }
        self.start(Request::new(Action::Install, self.state.current), cx);
    }

    pub fn repair(&mut self, cx: &mut Context<Self>) {
        if self.open_copies_now() {
            self.state.pending = Action::Repair;
            self.state.action = Action::Repair;
            self.state.back = self.state.screen;
            self.go(Screen::Ask, cx);
            return;
        }
        self.start(Request::new(Action::Repair, self.state.current), cx);
    }

    /// [I3] «Close and update» / «Close and repair».
    pub fn go_on(&mut self, cx: &mut Context<Self>) {
        let req = Request::new(self.state.pending, self.state.current);
        self.start(req, cx);
    }

    /// [M2] The switches as they are now.
    pub fn save(&mut self, cx: &mut Context<Self>) {
        self.start(Request::new(Action::Modify, self.state.options), cx);
    }

    pub fn revert(&mut self, cx: &mut Context<Self>) {
        self.state.options = self.state.current;
        cx.notify();
    }

    pub fn ask_uninstall(&mut self, cx: &mut Context<Self>) {
        self.state.back = self.state.screen;
        self.open_copies_now();
        self.go(Screen::Uninstall, cx);
    }

    pub fn uninstall(&mut self, cx: &mut Context<Self>) {
        let mut req = Request::new(Action::Uninstall, self.state.current);
        req.delete_data = self.state.delete_data
            && self.state.data.is_some()
            && self.state.data_elsewhere.is_none();
        self.start(req, cx);
    }

    pub fn toggle(&mut self, o: Opt, cx: &mut Context<Self>) {
        if self.running.get() {
            return;
        }
        self.state.toggle(o);
        cx.notify();
    }

    pub fn toggle_delete_data(&mut self, cx: &mut Context<Self>) {
        self.state.delete_data ^= true;
        cx.notify();
    }

    /// [I4b] «Stop»: the run stops and puts back what it did.
    pub fn cancel_run(&mut self, cx: &mut Context<Self>) {
        if let Some(f) = &self.cancel {
            f.store(true, Ordering::SeqCst);
        }
        self.go(Screen::Progress, cx);
    }

    pub fn retry(&mut self, cx: &mut Context<Self>) {
        if let Some(mut req) = self.last.clone() {
            if req.action == Action::Install && self.state.installed.is_none() {
                // a first install retried after another folder was picked goes there
                req.dir = Some(self.state.dir.clone());
            }
            req.force_close = false;
            self.run(req, cx);
        }
    }

    pub fn force_close(&mut self, cx: &mut Context<Self>) {
        if let Some(mut req) = self.last.clone() {
            req.force_close = true;
            self.run(req, cx);
        }
    }

    /// Cancel or Back: to the page that opened this one.
    pub fn back(&mut self, cx: &mut Context<Self>) {
        if self.state.installed.is_some() {
            self.state.options = self.state.current;
        }
        let to = self.state.back;
        self.go(to, cx);
    }

    /// Cancel on an error: to where the run began.
    pub fn dismiss(&mut self, cx: &mut Context<Self>) {
        // it was slow to close and has closed by now
        if let Some(sys) = &self.sys {
            bring_back(&self.state, sys);
        }
        let to = self.state.origin;
        self.go(to, cx);
    }

    /// [E3b] «Use the default folder».
    pub fn default_dir(&mut self, cx: &mut Context<Self>) {
        self.state.dir = self.state.default_dir.clone();
        self.refresh_free();
        self.go(Screen::Options, cx);
    }

    fn refresh_free(&mut self) {
        if let Some(sys) = &self.sys {
            self.state.free = sys.fs.free_space(&self.state.dir).ok();
        }
    }

    /// Another folder for a first install: BoltTorrent goes into a «BoltTorrent» folder inside the one
    /// picked (never straight into Documents or the Desktop, which uninstall would empty).
    pub fn pick_dir(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if self.sys.is_none() || self.state.installed.is_some() {
            return;
        }
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(L("Install here", "Установить сюда").into()),
        });
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(picked) = paths.into_iter().next()
            {
                let named = picked
                    .file_name()
                    .is_some_and(|n| n.eq_ignore_ascii_case("BoltTorrent"));
                let dir = if named { picked } else { picked.join("BoltTorrent") };
                let _ = this.update(cx, |v, cx| {
                    v.state.dir = dir;
                    v.refresh_free();
                    v.go(Screen::Options, cx);
                });
            }
        })
        .detach();
    }

    pub fn close(&mut self, window: &mut Window, _cx: &mut Context<Self>) {
        if !self.running.get() && self.sys.is_some() {
            window.remove_window();
        }
    }

    /// «Launch BoltTorrent» / «Open BoltTorrent»: starts it the way a click on its shortcut does.
    pub fn launch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let (Some(sys), Some(app)) = (&self.sys, &self.state.app)
            && let Err(e) = sys.shell.launch(app)
        {
            self.state.notes.push(Lf!("Could not start {app}: {e}", "Не удалось запустить {app}: {e}", app = app.display()));
            cx.notify();
            return;
        }
        self.close(window, cx);
    }

    pub fn open_log(&mut self, _cx: &mut Context<Self>) {
        self.write_log();
        if let (Some(sys), Some(path)) = (&self.sys, self.log_path()) {
            let _ = sys.shell.launch(&path);
        }
    }

    pub fn open_default_apps(&mut self, _cx: &mut Context<Self>) {
        if let Some(sys) = &self.sys {
            let _ = sys.shell.launch(Path::new("ms-settings:defaultapps"));
        }
    }

    pub fn open_download_page(&mut self, _cx: &mut Context<Self>) {
        if let Some(sys) = &self.sys {
            let _ = sys.shell.launch(Path::new(screens::problem::DOWNLOAD_PAGE));
        }
    }

    pub fn set_hover(&mut self, id: &SharedString, on: bool, cx: &mut Context<Self>) {
        let was = self.hover.clone();
        if on {
            self.hover = Some(id.clone());
        } else if self.hover.as_ref() == Some(id) {
            self.hover = None;
        }
        if was != self.hover {
            cx.notify();
        }
    }

    /// The window's close button or Alt+F4: while files are copied it asks «Stop?»; later in a
    /// run it waits for the end (seconds); during an uninstall it does nothing.
    fn should_close(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.running.get() {
            return true;
        }
        if self.state.action == Action::Install
            && !self.state.progress.copied()
            && self.state.screen == Screen::Progress
        {
            self.go(Screen::Stop, cx);
        }
        false
    }

    /// Runs the act of the control `id` (a film's `press`).
    fn press(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(i) = self.ids.iter().position(|x| x.as_ref() == id)
            && let Some(a) = self.acts.get(i).cloned()
        {
            a(self, window, cx);
        } else {
            eprintln!("film: no control {id} on this screen");
        }
    }

    fn key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = ev.keystroke.key.as_str();
        let m = &ev.keystroke.modifiers;
        if m.control || m.alt || m.platform {
            return;
        }
        match key {
            // Enter and Space press what has the focus; Enter the main button when nothing has
            "enter" | "space" => {
                let focused = self.handles.iter().position(|h| h.is_focused(window));
                let slot = focused.or(if key == "enter" { self.primary } else { None });
                if let Some(a) = slot.and_then(|i| self.acts.get(i).cloned()) {
                    cx.stop_propagation();
                    a(self, window, cx);
                }
            }
            "escape" => {
                if let Some(a) = self.escape.clone() {
                    cx.stop_propagation();
                    a(self, window, cx);
                }
            }
            _ => {}
        }
    }
}

impl Render for SetupView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dark = self.dark.unwrap_or(matches!(
            window.appearance(),
            WindowAppearance::Dark | WindowAppearance::VibrantDark
        ));
        let p = Palette::new(dark);
        let ctl = Ctl {
            focused: self.handles.iter().position(|h| h.is_focused(window)),
            keyboard: window.last_input_was_keyboard(),
            handles: std::mem::take(&mut self.handles),
            ..Ctl::default()
        };
        let mut ui = Ui {
            p,
            ctl,
            hover: self.hover.clone(),
            window,
            cx,
        };
        let page = screens::page(&self.state, &mut ui);
        let Ui { ctl, window, cx, .. } = ui;
        self.handles = ctl.handles;
        self.acts = ctl.acts;
        self.ids = ctl.ids;
        self.primary = ctl.primary;
        self.escape = ctl.escape;

        // a new screen: the focus goes to its main button
        if self.focused_for != Some(self.state.changed_at) {
            self.focused_for = Some(self.state.changed_at);
            match self.primary.and_then(|i| self.handles.get(i)) {
                Some(h) => window.focus(h, cx),
                None => window.focus(&self.focus, cx),
            }
        }
        // the window's title names the step (screen readers read it)
        let base = L("BoltTorrent Setup", "Установка BoltTorrent");
        let title = format!("{base} — {}", self.state.step_name());
        if title != self.title {
            window.set_window_title(&title);
            self.title = title;
        }
        let step_in = motion::step_in(window, cx, self.state.changed_at);
        div()
            .id("setup")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .size_full()
            .bg(p.bg)
            .text_color(p.text)
            .font_family(INTER)
            .text_size(fs(14.))
            .child(kit::frame(page, base, &p, step_in))
    }
}

/// Everything the window starts with.
pub struct Launch {
    pub sys: Option<System>,
    pub payload: Option<Payload>,
    pub state: State,
    pub finish: Finish,
    pub dark: Option<bool>,
    pub offscreen: bool,
    pub shot: Option<PathBuf>,
    pub film: Option<Film>,
    /// A run to start at once (`--install` / `--repair` without `--quiet`).
    pub start: Option<Request>,
}

/// Opens the window and runs until it closes. Returns the exit code.
pub fn run(launch: Launch) -> i32 {
    gpui_kit::application()
        .with_assets(assets::Assets)
        .run(move |cx: &mut App| {
            theme::init_kit(cx);
            theme::load_fonts(cx);
            // Windows' «Animation effects» off: every step and value jumps
            cx.set_reduce_motion(!wsys::animations_enabled());
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
            let display_id = cx.primary_display().map(|d| d.id());
            let (w, h) = SIZE;
            let bounds = Bounds::centered(display_id, size(px(w), px(h)), cx);
            let show = !launch.offscreen;
            let options = WindowOptions {
                display_id,
                // `--offscreen`: created hidden and never activated; parked below, so a check
                // flashes nothing on the user's screen
                show,
                focus: show,
                is_resizable: false,
                is_minimizable: true,
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_background: WindowBackgroundAppearance::Opaque,
                titlebar: Some(TitlebarOptions {
                    title: Some(L("BoltTorrent Setup", "Установка BoltTorrent").into()),
                    ..TitleBar::title_bar_options()
                }),
                window_min_size: None,
                ..TitleBar::window_options()
            };
            let running = Rc::new(Cell::new(false));
            let offscreen = launch.offscreen;
            let view_cell: Rc<RefCell<Option<Entity<SetupView>>>> = Rc::new(RefCell::new(None));
            let made = view_cell.clone();
            let shot = launch.shot.clone();
            let film = launch.film.clone();
            let opening = cx.open_window(options, move |window, cx| {
                let dark = launch.dark.unwrap_or(matches!(
                    window.appearance(),
                    WindowAppearance::Dark | WindowAppearance::VibrantDark
                ));
                Theme::change(
                    if dark { ThemeMode::Dark } else { ThemeMode::Light },
                    None,
                    cx,
                );
                let view = cx.new(|cx| SetupView::new(&launch, running.clone(), window, cx));
                let weak = view.downgrade();
                // a run cannot be left half way: the close button asks or waits
                window.on_window_should_close(cx, move |_, cx| {
                    weak.update(cx, |v, cx| v.should_close(cx)).unwrap_or(true)
                });
                *made.borrow_mut() = Some(view.clone());
                cx.new(|cx| gpui_kit::base::Root::new(view, window, cx))
            });
            // GPUI makes the window after this closure has returned: the rest waits for it.
            cx.spawn(async move |cx: &mut AsyncApp| {
                let window = match opening.await {
                    Ok(w) => w,
                    Err(e) => {
                        eprintln!("Could not open the window: {e:#}");
                        EXIT.store(code::FAILED, Ordering::SeqCst);
                        cx.update(|cx| cx.quit());
                        return;
                    }
                };
                let target = window
                    .update(cx, |_, window, _| wsys::window_target(window))
                    .ok()
                    .flatten();
                let view = view_cell.borrow().clone();
                if let Some(t) = target {
                    if offscreen {
                        wsys::park_window(t, SIZE);
                    } else {
                        wsys::round_window_corners(t);
                    }
                }
                if let Some(film) = film {
                    play_film(film, view, window.into(), target, cx).await;
                    cx.update(|cx| cx.quit());
                    return;
                }
                if let Some(out) = shot {
                    cx.background_executor()
                        .timer(Duration::from_millis(900))
                        .await;
                    let taken = cx
                        .background_executor()
                        .spawn(async move { wsys::capture_window(target, &out).map(|s| (out, s)) })
                        .await;
                    match taken {
                        Ok((out, (w, h))) => {
                            println!("saved {} ({w}x{h})", out.display());
                            EXIT.store(code::OK, Ordering::SeqCst);
                        }
                        Err(e) => {
                            eprintln!("Could not take the picture: {e}");
                            EXIT.store(code::FAILED, Ordering::SeqCst);
                        }
                    }
                    cx.update(|cx| cx.quit());
                }
            })
            .detach();
        });
    EXIT.load(Ordering::SeqCst)
}

/// Plays the film's acts on the window while another thread photographs it.
async fn play_film(
    film: Film,
    view: Option<Entity<SetupView>>,
    window: gpui_kit::AnyWindowHandle,
    target: Option<wsys::WindowTarget>,
    cx: &mut AsyncApp,
) {
    let t0 = Instant::now();
    let acts = film.acts.clone();
    cx.spawn(async move |cx: &mut AsyncApp| {
        for (at, act) in acts {
            let due = t0 + Duration::from_millis(at);
            let now = Instant::now();
            if due > now {
                cx.background_executor().timer(due - now).await;
            }
            let view = view.clone();
            let _ = cx.update_window(window, |_, window, cx| {
                let (verb, arg) = act.split_once(' ').unwrap_or((act.as_str(), ""));
                match verb {
                    "press" => {
                        if let Some(v) = &view {
                            v.update(cx, |v, cx| v.press(arg.trim(), window, cx));
                        }
                    }
                    "key" => match Keystroke::parse_with_os(arg.trim(), cx.platform_info().os) {
                        Ok(k) => {
                            window.dispatch_keystroke(k, cx);
                        }
                        Err(e) => eprintln!("film: bad key {arg}: {e}"),
                    },
                    _ => eprintln!("film: unknown act {act}"),
                }
            });
        }
    })
    .detach();
    let (from, to, dir) = (film.from, film.to, film.dir.clone());
    let frames = cx
        .background_executor()
        .spawn(async move {
            let mut frames = Vec::new();
            let start = t0 + Duration::from_millis(from);
            let end = t0 + Duration::from_millis(to);
            let now = Instant::now();
            if start > now {
                std::thread::sleep(start - now);
            }
            while Instant::now() < end {
                let at = t0.elapsed().as_millis() as u64;
                frames.push((at, wsys::grab_window(target)?));
                std::thread::sleep(Duration::from_millis(8));
            }
            for (at, (w, h, rgb)) in &frames {
                wsys::write_png(&dir.join(format!("f{at:06}.png")), *w, *h, rgb)?;
            }
            Ok::<usize, String>(frames.len())
        })
        .await;
    match frames {
        Ok(n) => {
            println!("saved {n} frames");
            EXIT.store(code::OK, Ordering::SeqCst);
        }
        Err(e) => {
            eprintln!("Could not film the window: {e}");
            EXIT.store(code::FAILED, Ordering::SeqCst);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pretend BoltTorrent that was open when an update began, in a sandbox.
    #[test]
    fn a_bolttorrent_closed_by_a_failed_update_is_started_again() {
        let t = tempfile::tempdir().unwrap();
        let sys = System::sandbox(t.path()).unwrap();
        let launches = || std::fs::read_to_string(t.path().join("launches.txt")).unwrap_or_default();
        let dir = sys.paths.install.clone();
        let app = dir.join("bolttorrent.exe");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&app, b"old").unwrap();
        let mut s = State::blank(dir, sys.paths.data.clone());
        read_facts(&mut s, &sys);
        s.begin(Action::Install);
        assert!(!bring_back(&s, &sys), "it was not open before");
        s.was_open = true;
        assert!(bring_back(&s, &sys));
        assert_eq!(launches(), format!("{}\t--minimized\n", app.display()));
        s.begin(Action::Uninstall);
        assert!(!bring_back(&s, &sys), "the user wanted it gone");
    }
}
