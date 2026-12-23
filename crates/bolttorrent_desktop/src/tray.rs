//! The live window's icon in the tray (on a Mac: in the menu bar) and visibility controls.

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WindowAction {
    Show,
    ToggleMini,
    Do(crate::shell::Task),
    /// A finished download of the tray's menu: its folder opens in Explorer or Finder.
    OpenFolder(String),
    /// «Обновить до 2.2.0»: the downloaded version is installed.
    Update,
    #[cfg(windows)]
    TaskbarCreated,
    /// The token of whoever the user pressed: the window may come to the front with it.
    #[cfg(target_os = "linux")]
    Leave(String),
    /// Something on the desktop shows tray icons now, or nothing does any more.
    #[cfg(target_os = "linux")]
    Panel(bool),
    SettingsChanged,
    /// The settings of a file were brought in: the window reads its own again.
    SettingsImported,
    /// Asks first when "Ask before quitting" says so.
    Quit,
    /// The web interface, or the shutdown after the downloads, ended the program: nobody is
    /// here to answer a question.
    Exit,
}

#[cfg(any(windows, target_os = "macos"))]
mod imp {
    use std::{
        cell::{Cell, RefCell},
        io::Cursor,
        sync::Arc,
    };

    use async_channel::Sender;
    use bolttorrent_services::Services;
    use tray_icon::{
        Icon, TrayIcon, TrayIconBuilder,
        menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem},
    };
    #[cfg(windows)]
    use windows_sys::Win32::{
        System::Threading::GetCurrentThreadId,
        UI::WindowsAndMessaging::{
            GUI_INMENUMODE, GUITHREADINFO, GetGUIThreadInfo, GetSystemMetrics, IsIconic,
            IsWindowVisible, SM_CXSMICON, SW_HIDE,
            SW_RESTORE, SW_SHOW, SW_SHOWMINNOACTIVE, SetForegroundWindow, ShowWindow,
        },
    };

    use super::{Command, Entry, MenuState, WindowAction, entries};
    use crate::{api::Snapshot, sys};

    const ID: &str = "bolttorrent";

    #[derive(Default)]
    pub struct Tray {
        icon: Option<TrayIcon>,
        handlers_installed: bool,
        locked: Cell<bool>,
        /// Down and up, bytes a second, from the last snapshot.
        speeds: Cell<(u64, u64)>,
        /// The download session's start with its list, from the last snapshot.
        startup: RefCell<Option<crate::api::Startup>>,
        /// The tooltip last set, so an unchanged one is not set again every second.
        tip: RefCell<String>,
        /// «Speeds in the menu bar» of a Mac: they stand beside the icon, and are as last set.
        beside: Cell<bool>,
        title: RefCell<String>,
        /// What the menu shows of the last snapshot.
        state: RefCell<MenuState>,
        /// The lines of the menu the icon has now, and its «Тихо».
        shown: RefCell<Vec<Entry>>,
        quiet: RefCell<Option<CheckMenuItem>>,
    }

    impl Tray {
        pub fn active(&self) -> bool {
            self.icon.is_some()
        }

        pub fn sync_language(&self) {
            self.sync_menu();
            self.sync_tip();
        }

        /// The icon's tooltip says when the window is locked, and the menu names no downloads.
        pub fn set_locked(&self, locked: bool) {
            self.locked.set(locked);
            self.sync_menu();
            self.sync_tip();
        }

        /// The quiet mode and the last finished downloads, for the menu.
        pub fn set_snapshot(&self, s: &Snapshot) {
            let update = self.state.borrow_mut().update.take();
            *self.state.borrow_mut() = MenuState {
                update,
                ..MenuState::of(s)
            };
            self.sync_menu();
            if *self.startup.borrow() != s.startup {
                *self.startup.borrow_mut() = s.startup.clone();
                self.sync_tip();
            }
        }

        /// A downloaded version waits to be installed.
        pub fn set_update(&self, version: Option<String>) {
            self.state.borrow_mut().update = version;
            self.sync_menu();
        }

        /// Gives the icon a new menu when its lines changed. Not while it is open: Windows would
        /// lose it under the pointer; the next snapshot brings it up to date.
        fn sync_menu(&self) {
            let Some(icon) = &self.icon else { return };
            if menu_open() {
                return;
            }
            let want = entries(&self.state.borrow(), self.locked.get());
            if *self.shown.borrow() == want {
                // A click ticks the item by itself, whether or not the engine then agreed.
                let on = self.state.borrow().quiet == Some(true);
                if let Some(quiet) = &*self.quiet.borrow()
                    && quiet.is_checked() != on
                {
                    quiet.set_checked(on);
                }
                return;
            }
            match menu(&want) {
                Ok((menu, quiet)) => {
                    icon.set_menu(Some(Box::new(menu)));
                    *self.quiet.borrow_mut() = quiet;
                    *self.shown.borrow_mut() = want;
                }
                Err(e) => tracing::warn!("Could not update the tray menu: {e:#}"),
            }
        }

        /// The icon's tooltip shows the speeds, as qBittorrent's does.
        pub fn set_speeds(&self, down: u64, up: u64) {
            self.speeds.set((down, up));
            self.sync_tip();
        }

        /// Whether the speeds stand beside the icon (a Mac's menu bar).
        #[cfg(target_os = "macos")]
        pub fn set_beside(&self, on: bool) {
            if self.beside.replace(on) != on {
                self.sync_tip();
            }
        }

        fn sync_tip(&self) {
            let Some(icon) = &self.icon else { return };
            let (down, up) = self.speeds.get();
            if cfg!(target_os = "macos") {
                let on = self.beside.get() && !self.locked.get();
                let title = if on { super::beside(down, up) } else { String::new() };
                if *self.title.borrow() != title {
                    icon.set_title(Some(&title));
                    *self.title.borrow_mut() = title;
                }
            }
            let tip = super::tip(self.locked.get(), down, up, self.startup.borrow().as_ref());
            if *self.tip.borrow() != tip {
                let _ = icon.set_tooltip(Some(&tip));
                *self.tip.borrow_mut() = tip;
            }
        }

        /// Called on the GPUI thread: the tray lives in its event loop.
        pub fn sync(
            &mut self,
            services: &Services,
            offscreen: bool,
            win_tx: &Sender<WindowAction>,
        ) {
            if offscreen {
                return;
            }
            if services.app_settings().tray {
                if self.icon.is_none() {
                    if !self.handlers_installed {
                        install_handlers(win_tx.clone());
                        self.handlers_installed = true;
                    }
                    match build() {
                        Ok(icon) => {
                            self.icon = Some(icon);
                            self.shown.borrow_mut().clear();
                            self.sync_menu();
                            self.tip.borrow_mut().clear();
                            self.title.borrow_mut().clear();
                            self.sync_tip();
                        }
                        Err(e) => tracing::warn!("Could not show the tray icon: {e:#}"),
                    }
                }
            } else if self.icon.take().is_some() {
                self.quiet.borrow_mut().take();
                // A window closed to the tray would have no way back; a Mac's is in the Dock.
                if cfg!(windows) {
                    let _ = win_tx.try_send(WindowAction::Show);
                }
            }
        }
    }

    impl Drop for Tray {
        fn drop(&mut self) {
            if self.handlers_installed {
                MenuEvent::set_event_handler(None);
            }
        }
    }

    /// The icon at the sizes Windows gives the tray (100, 125, 150 and 200 %), each its own drawing.
    #[cfg(windows)]
    const ICONS: [(i32, &[u8]); 4] = [
        (16, include_bytes!("../icons/tray-16.png")),
        (20, include_bytes!("../icons/tray-20.png")),
        (24, include_bytes!("../icons/tray-24.png")),
        (32, include_bytes!("../icons/tray-32.png")),
    ];

    #[cfg(windows)]
    fn icon() -> anyhow::Result<Icon> {
        let want = unsafe { GetSystemMetrics(SM_CXSMICON) };
        let (_, png) = ICONS
            .into_iter()
            .find(|(size, _)| *size >= want)
            .unwrap_or(ICONS[ICONS.len() - 1]);
        let (rgba, w, h) = pixels(png)?;
        Ok(Icon::from_rgba(rgba, w, h)?)
    }

    /// The bolt alone, 18 points at two pixels each: macOS gives it the colour of the menu bar.
    #[cfg(target_os = "macos")]
    fn icon() -> anyhow::Result<Icon> {
        let (rgba, w, h) = pixels(include_bytes!("../icons/menubar.png"))?;
        Ok(Icon::from_rgba_with_scale(rgba, w, h, 2.)?)
    }

    fn pixels(png: &[u8]) -> anyhow::Result<(Vec<u8>, u32, u32)> {
        let mut reader = png::Decoder::new(Cursor::new(png)).read_info()?;
        let size = reader
            .output_buffer_size()
            .ok_or_else(|| anyhow::anyhow!("The BoltTorrent icon is too large"))?;
        let mut rgba = vec![0; size];
        let frame = reader.next_frame(&mut rgba)?;
        anyhow::ensure!(
            frame.color_type == png::ColorType::Rgba && frame.bit_depth == png::BitDepth::Eight,
            "The BoltTorrent icon is not 8-bit RGBA"
        );
        rgba.truncate(frame.buffer_size());
        Ok((rgba, frame.width, frame.height))
    }

    fn build() -> anyhow::Result<TrayIcon> {
        let tray = TrayIconBuilder::new()
            .with_id(ID)
            .with_tooltip("BoltTorrent")
            // A click opens the window on Windows, the menu on a Mac, as everything there does.
            .with_menu_on_left_click(cfg!(target_os = "macos"));
        #[cfg(target_os = "macos")]
        let tray = tray.with_icon_templated(icon()?);
        #[cfg(not(target_os = "macos"))]
        let tray = tray.with_icon(icon()?);
        Ok(tray.build()?)
    }

    /// The system's menu of these lines, and its «Тихо».
    fn menu(lines: &[Entry]) -> anyhow::Result<(Menu, Option<CheckMenuItem>)> {
        let (menu, mut quiet) = (Menu::new(), None);
        for line in lines {
            match line {
                Entry::Item(command, label) => {
                    menu.append(&MenuItem::with_id(command.id(), label, true, None))?
                }
                Entry::Check(command, label, on) => {
                    let item = CheckMenuItem::with_id(
                        command.id(),
                        label,
                        on.is_some(),
                        *on == Some(true),
                        None,
                    );
                    menu.append(&item)?;
                    quiet = Some(item);
                }
                Entry::Note(label) | Entry::Off(label) => {
                    menu.append(&MenuItem::new(label, false, None))?
                }
                Entry::Line => menu.append(&PredefinedMenuItem::separator())?,
            }
        }
        Ok((menu, quiet))
    }

    /// The tray's menu is open now (it runs a message loop of its own on this thread).
    #[cfg(target_os = "macos")]
    fn menu_open() -> bool {
        sys::tracking()
    }

    #[cfg(windows)]
    fn menu_open() -> bool {
        let mut info = GUITHREADINFO {
            cbSize: size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        let known = unsafe { GetGUIThreadInfo(GetCurrentThreadId(), &mut info) } != 0;
        known && info.flags & GUI_INMENUMODE != 0
    }

    /// Windows builds the menu of these lines (nothing is shown), with the tick where it goes.
    #[cfg(windows)]
    #[test]
    fn windows_takes_the_menu() {
        let state = MenuState {
            quiet: Some(true),
            finished: vec![("abc".into(), "Tom & Jerry".into())],
            running: true,
            ..Default::default()
        };
        let lines = entries(&state, false);
        let (menu, quiet) = menu(&lines).unwrap();
        let items = menu.items();
        assert_eq!(items.len(), lines.len());
        assert!(quiet.unwrap().is_checked());
        let folder = items.iter().find(|i| i.id().as_ref() == "bolttorrent-folder:abc");
        let text = folder.unwrap().as_menuitem_unchecked().text();
        assert_eq!(text, "Tom && Jerry");
        assert!(!menu_open());
    }

    fn install_handlers(win_tx: Sender<WindowAction>) {
        #[cfg(windows)]
        {
            use tray_icon::{MouseButton, MouseButtonState, TrayIconEvent};
            let tray_tx = win_tx.clone();
            TrayIconEvent::set_event_handler(Some(move |event| {
                if let TrayIconEvent::Click {
                    id,
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = event
                    && id.as_ref() == ID
                {
                    let _ = tray_tx.try_send(WindowAction::Show);
                }
            }));
        }
        MenuEvent::set_event_handler(Some(Arc::new(move |event| {
            if let Some(command) = Command::parse(event.id().as_ref()) {
                let _ = win_tx.try_send(command.action());
            }
        })));
    }

    #[cfg(target_os = "macos")]
    pub use sys::{hide_main_window as hide_window, show_main_window as show_window};

    /// A window that starts out of sight stays in the Dock.
    #[cfg(target_os = "macos")]
    pub fn minimize_window() {}

    #[cfg(windows)]
    pub fn show_window() {
        if let Some(window) = sys::main_window() {
            unsafe {
                if IsIconic(window) != 0 {
                    ShowWindow(window, SW_RESTORE);
                } else if IsWindowVisible(window) == 0 {
                    ShowWindow(window, SW_SHOW);
                }
                SetForegroundWindow(window);
            }
        }
    }

    #[cfg(windows)]
    pub fn hide_window() {
        if let Some(window) = sys::main_window() {
            unsafe { ShowWindow(window, SW_HIDE) };
        }
    }

    #[cfg(windows)]
    pub fn minimize_window() {
        if let Some(window) = sys::main_window() {
            unsafe { ShowWindow(window, SW_SHOWMINNOACTIVE) };
        }
    }
}

#[cfg(target_os = "linux")]
#[path = "tray/linux.rs"]
mod imp;

/// BoltTorrent is to stay in the tray, and nothing on this desktop shows its icon.
pub fn nobody_shows_it(cx: &gpui_kit::App) -> bool {
    #[cfg(target_os = "linux")]
    return cx.try_global::<Tray>().is_some_and(|t| t.wanted() && !t.active());
    #[cfg(not(target_os = "linux"))]
    {
        let _ = cx;
        false
    }
}

/// What a click in the tray's menu asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Command {
    Show,
    Mini,
    Add,
    PauseAll,
    ResumeAll,
    Quiet,
    /// The folder of this finished download (its info hash).
    Folder(String),
    Update,
    Quit,
}

impl Command {
    const FOLDER: &str = "bolttorrent-folder:";

    /// The item's id in the system's menu.
    #[cfg_attr(target_os = "linux", allow(dead_code))]
    fn id(&self) -> String {
        match self {
            Self::Show => "bolttorrent-show".into(),
            Self::Mini => "bolttorrent-mini".into(),
            Self::Add => "bolttorrent-add".into(),
            Self::PauseAll => "bolttorrent-pause".into(),
            Self::ResumeAll => "bolttorrent-resume".into(),
            Self::Quiet => "bolttorrent-quiet".into(),
            Self::Folder(hash) => format!("{}{hash}", Self::FOLDER),
            Self::Update => "bolttorrent-update".into(),
            Self::Quit => "bolttorrent-quit".into(),
        }
    }

    #[cfg_attr(target_os = "linux", allow(dead_code))]
    fn parse(id: &str) -> Option<Self> {
        if let Some(hash) = id.strip_prefix(Self::FOLDER) {
            return Some(Self::Folder(hash.to_owned()));
        }
        [
            Self::Show,
            Self::Mini,
            Self::Add,
            Self::PauseAll,
            Self::ResumeAll,
            Self::Quiet,
            Self::Update,
            Self::Quit,
        ]
        .into_iter()
        .find(|c| c.id() == id)
    }

    fn action(self) -> WindowAction {
        use crate::shell::Task;
        match self {
            Self::Show => WindowAction::Show,
            Self::Mini => WindowAction::ToggleMini,
            Self::Add => WindowAction::Do(Task::Add),
            Self::PauseAll => WindowAction::Do(Task::PauseAll),
            Self::ResumeAll => WindowAction::Do(Task::ResumeAll),
            Self::Quiet => WindowAction::Do(Task::Quiet),
            Self::Folder(hash) => WindowAction::OpenFolder(hash),
            Self::Update => WindowAction::Update,
            // Asks first when "Confirm on exit" says so, unlike `Task::Quit`.
            Self::Quit => WindowAction::Quit,
        }
    }
}

/// A line of the tray's menu.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Entry {
    Item(Command, String),
    /// With a tick when `Some(true)`; greyed until it is known.
    Check(Command, String, Option<bool>),
    /// A command with nothing to do now: greyed.
    Off(String),
    /// Words over a block, not for clicking.
    Note(String),
    Line,
}

/// How many finished downloads the menu names.
const FINISHED: usize = 5;

/// What the tray's menu shows of a snapshot.
#[derive(Clone, Debug, Default, PartialEq)]
struct MenuState {
    /// The quiet speed mode («Тихо» in the title bar); none before the first snapshot.
    quiet: Option<bool>,
    /// Something runs or waits its turn, and something was paused by hand: what «Приостановить
    /// все» and «Возобновить все» would have to do.
    running: bool,
    paused: bool,
    /// The downloads finished last, newest first: info hash and name.
    finished: Vec<(String, String)>,
    /// A downloaded version of BoltTorrent that waits for a restart.
    update: Option<String>,
}

impl MenuState {
    fn of(s: &crate::api::Snapshot) -> Self {
        use crate::api::{Kind, SpeedMode, StateName::*};
        let any = |is: fn(&crate::api::StateName) -> bool| s.torrents.iter().any(|t| is(&t.state));
        let mut done: Vec<_> = s
            .torrents
            .iter()
            .filter(|t| t.kind == Kind::Intake && t.finished)
            .filter_map(|t| Some((t.finished_unix?, t)))
            .collect();
        done.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
        MenuState {
            quiet: Some(s.settings.speed_mode == SpeedMode::Quiet),
            running: any(|s| matches!(s, Downloading | Seeding | Queued | Checking)),
            paused: any(|s| matches!(s, Paused)),
            finished: done
                .into_iter()
                .take(FINISHED)
                .map(|(_, t)| (t.info_hash.clone(), t.name.clone()))
                .collect(),
            update: None,
        }
    }
}

/// The menu's lines, top to bottom. A locked window names no downloads and offers no mini
/// window, as its tooltip shows no speeds. The words are those of the taskbar's jump list (`shell::title`) and the title bar.
fn entries(state: &MenuState, locked: bool) -> Vec<Entry> {
    use crate::i18n::{L, Lf};
    let item = |c: Command, label: &str| Entry::Item(c, label.to_owned());
    let item_if = |on: bool, c: Command, label: &str| {
        if on { item(c, label) } else { Entry::Off(label.to_owned()) }
    };
    let mut menu = vec![item(Command::Show, L("Show BoltTorrent", "Показать BoltTorrent"))];
    if !locked {
        menu.push(item(Command::Mini, L("Mini window", "Мини-окно")));
    }
    menu.extend([
        item(Command::Add, L("Add torrent…", "Добавить торрент…")),
        Entry::Line,
        item_if(state.running, Command::PauseAll, L("Pause all", "Приостановить все")),
        item_if(state.paused, Command::ResumeAll, L("Resume all", "Продолжить все")),
        // Not «Тихо»: alone in a menu of the taskbar that reads as no sounds.
        Entry::Check(Command::Quiet, L("Quiet mode", "Тихий режим").to_owned(), state.quiet),
        Entry::Line,
    ]);
    if !locked && !state.finished.is_empty() {
        menu.push(Entry::Note(
            L("Finished downloads", "Последние загрузки").to_owned(),
        ));
        for (hash, name) in &state.finished {
            menu.push(Entry::Item(Command::Folder(hash.clone()), menu_name(name)));
        }
        menu.push(Entry::Line);
    }
    if let Some(version) = &state.update {
        menu.push(Entry::Item(
            Command::Update,
            Lf!("Restart and update to {version}", "Обновить до {version} и перезапустить"),
        ));
    }
    menu.push(item(Command::Quit, L("Quit", "Выход")));
    menu
}

/// A torrent's name as a menu item: short (the end stays, where episodes and versions differ),
/// and with nothing Windows reads as a mnemonic or a shortcut's column.
fn menu_name(name: &str) -> String {
    const MAX: usize = 48;
    const TAIL: usize = 14;
    let name: Vec<char> = name
        .trim()
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let short: String = if name.len() <= MAX {
        name.into_iter().collect()
    } else {
        let head: String = name[..MAX - TAIL - 1].iter().collect();
        let tail: String = name[name.len() - TAIL..].iter().collect();
        format!("{}…{}", head.trim_end(), tail.trim_start())
    };
    short.replace('&', "&&")
}

/// The tray icon's tooltip: «BoltTorrent», the speeds when something moves, and the lock.
fn tip(locked: bool, down: u64, up: u64, startup: Option<&crate::api::Startup>) -> String {
    use crate::i18n::{L, Lf};
    if locked {
        return L("BoltTorrent — locked", "BoltTorrent — заблокирован").to_owned();
    }
    // A long start says how far it got, so the icon does not look hung (issue #12). Windows
    // cuts a tooltip at 127 characters: the step and the time left, without the counts.
    let mut tip = "BoltTorrent".to_owned();
    if let Some(s) = startup {
        tip.push('\n');
        tip.push_str(&crate::present::startup_text(s));
        if let Some(secs) = s.eta_secs {
            let left = crate::format::duration(secs.max(1));
            tip.push_str(&Lf!("\nAbout {left} left", "\nОсталось около {left}"));
        }
    }
    if down != 0 || up != 0 {
        let (d, u) = (crate::format::speed(down), crate::format::speed(up));
        tip.push_str(&Lf!("\nDown {d}\nUp {u}", "\nПриём {d}\nОтдача {u}"));
    }
    tip
}

/// The speeds beside the icon in a Mac's menu bar: those that are, else nothing.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn beside(down: u64, up: u64) -> String {
    [("↓", down), ("↑", up)]
        .into_iter()
        .filter(|(_, v)| *v > 0)
        .map(|(sign, v)| format!(" {sign} {}", crate::format::speed(v)))
        .collect()
}

pub use imp::*;

impl gpui_kit::Global for Tray {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        api::{Kind, Snapshot, SpeedMode, StateName},
        i18n::{Lang, TEST_LOCK, set_lang},
    };

    fn snapshot() -> Snapshot {
        use crate::api::{Backend as _, demo::DemoBackend};
        let demo = DemoBackend::without_clock(Default::default());
        futures::executor::block_on(demo.snapshot()).unwrap()
    }

    /// Intake downloads by name, with when each finished.
    fn with(list: &[(&str, Option<u64>)]) -> Snapshot {
        let mut s = snapshot();
        s.torrents = list
            .iter()
            .map(|(name, at)| {
                let mut t =
                    crate::views::list::sort::tests::torrent(name, Kind::Intake, StateName::Seeding);
                t.name = (*name).to_owned();
                t.info_hash = format!("hash-{name}");
                t.finished = at.is_some();
                t.finished_unix = *at;
                t
            })
            .collect();
        s
    }

    fn folders(menu: &[Entry]) -> Vec<(&str, &str)> {
        menu.iter()
            .filter_map(|e| match e {
                Entry::Item(Command::Folder(h), label) => Some((h.as_str(), label.as_str())),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn the_menu_names_the_last_five_finished_downloads() {
        let _lang = TEST_LOCK.lock();
        set_lang(Lang::Ru);
        let mut s = with(&[
            ("a", Some(10)),
            ("b", Some(70)),
            ("going", None),
            ("c", Some(30)),
            ("d", Some(40)),
            ("e", Some(50)),
            ("f", Some(60)),
            ("seed", Some(99)),
        ]);
        // Air's own files never were a download.
        s.torrents.last_mut().unwrap().kind = Kind::Air;
        let menu = entries(&MenuState::of(&s), false);
        let names: Vec<&str> = folders(&menu).into_iter().map(|(_, n)| n).collect();
        assert_eq!(names, ["b", "f", "e", "d", "c"], "newest first");
        assert_eq!(folders(&menu)[0].0, "hash-b");
        assert!(menu.contains(&Entry::Note("Последние загрузки".into())));
        // One more finishes: it comes first, the oldest leaves.
        s.torrents[2].finished = true;
        s.torrents[2].finished_unix = Some(80);
        let fresh = entries(&MenuState::of(&s), false);
        assert_ne!(fresh, menu);
        assert_eq!(folders(&fresh)[0].1, "going");
        assert_eq!(folders(&fresh).len(), FINISHED);
        // A locked window gives no names away, here or in the mini window.
        let locked = entries(&MenuState::of(&s), true);
        assert!(folders(&locked).is_empty());
        let mini = |menu: &[Entry]| {
            menu.iter().any(|e| matches!(e, Entry::Item(Command::Mini, _)))
        };
        assert!(mini(&menu) && !mini(&locked));
        set_lang(Lang::En);
    }

    #[test]
    fn with_nothing_finished_the_block_is_absent() {
        let _lang = TEST_LOCK.lock();
        set_lang(Lang::Ru);
        let menu = entries(&MenuState::of(&with(&[("going", None)])), false);
        assert!(!menu.iter().any(|e| matches!(e, Entry::Note(_))));
        let twice = menu.windows(2).any(|w| w == [Entry::Line, Entry::Line]);
        assert!(!twice, "no empty block between two lines");
        let labels: Vec<&str> = menu
            .iter()
            .filter_map(|e| match e {
                Entry::Item(_, l) | Entry::Check(_, l, _) | Entry::Note(l) | Entry::Off(l) => {
                    Some(l.as_str())
                }
                Entry::Line => None,
            })
            .collect();
        assert_eq!(
            labels,
            [
                "Показать BoltTorrent",
                "Мини-окно",
                "Добавить торрент…",
                "Приостановить все",
                "Продолжить все",
                "Тихий режим",
                "Выход"
            ]
        );
        set_lang(Lang::En);
        assert!(
            entries(&MenuState::default(), false)
                .contains(&Entry::Check(Command::Quiet, "Quiet mode".into(), None)),
            "greyed until the first snapshot"
        );
    }

    /// «Приостановить все» with nothing running, «Продолжить все» with nothing paused: greyed.
    #[test]
    fn a_command_with_nothing_to_do_is_greyed() {
        let live = |s: &Snapshot| {
            let menu = entries(&MenuState::of(s), false);
            let has = |c: Command| menu.iter().any(|e| matches!(e, Entry::Item(x, _) if *x == c));
            (has(Command::PauseAll), has(Command::ResumeAll))
        };
        let mut s = with(&[("a", None), ("b", Some(5))]);
        assert_eq!(live(&s), (true, false));
        s.torrents[0].state = StateName::Paused;
        assert_eq!(live(&s), (true, true), "one runs, one stands");
        s.torrents[1].state = StateName::Done;
        assert_eq!(live(&s), (false, true));
        assert_eq!(live(&with(&[])), (false, false));
    }

    #[test]
    fn the_tick_follows_the_quiet_speed_mode() {
        let mut s = with(&[]);
        let tick = |s: &Snapshot| {
            entries(&MenuState::of(s), false)
                .into_iter()
                .find_map(|e| match e {
                    Entry::Check(Command::Quiet, _, on) => Some(on),
                    _ => None,
                })
                .unwrap()
        };
        s.settings.speed_mode = SpeedMode::Full;
        assert_eq!(tick(&s), Some(false));
        s.settings.speed_mode = SpeedMode::Quiet;
        assert_eq!(tick(&s), Some(true));
    }

    #[test]
    fn long_names_are_cut_in_the_middle_and_ampersands_show() {
        assert_eq!(menu_name("Sintel (2010)"), "Sintel (2010)");
        assert_eq!(menu_name("Tom & Jerry\tA"), "Tom && Jerry A");
        let long = "Очень.длинное.название.сериала.которое.не.влезает.в.меню.S02E07.1080p.mkv";
        let cut = menu_name(long);
        assert!(cut.chars().count() <= 48, "{cut}");
        assert!(cut.starts_with("Очень.длинное") && cut.ends_with("E07.1080p.mkv"), "{cut}");
        assert!(cut.contains('…'));
    }

    #[test]
    fn every_item_comes_back_from_its_id() {
        let mut state = MenuState::of(&with(&[("a", Some(1))]));
        state.finished[0].0 = "0123abcd".into();
        state.update = Some("2.2.0".into());
        assert!(entries(&state, true).iter().any(|e| matches!(e, Entry::Item(Command::Update, _))));
        for e in entries(&state, false) {
            if let Entry::Item(c, _) | Entry::Check(c, _, _) = e {
                assert_eq!(Command::parse(&c.id()), Some(c));
            }
        }
        assert_eq!(Command::parse("1001"), None);
    }

    #[cfg(any(windows, target_os = "macos"))]
    #[test]
    fn the_items_do_what_they_say() {
        use crate::shell::Task;
        assert_eq!(Command::Add.action(), WindowAction::Do(Task::Add));
        assert!(Task::Add.opens_window(), "the window comes up with the dialog");
        assert_eq!(Command::Quiet.action(), WindowAction::Do(Task::Quiet));
        assert!(!Task::Quiet.opens_window());
        assert_eq!(
            Command::Folder("abc".into()).action(),
            WindowAction::OpenFolder("abc".into())
        );
        assert_eq!(Command::Quit.action(), WindowAction::Quit, "it may ask first");
        assert_eq!(Command::Update.action(), WindowAction::Update);
    }

    #[test]
    fn a_mac_shows_the_speeds_that_are_beside_the_icon() {
        let _lang = crate::i18n::TEST_LOCK.lock();
        assert_eq!(super::beside(0, 0), "");
        let both = super::beside(5 << 20, 1 << 20);
        assert!(both.starts_with(" ↓ 5") && both.contains(" ↑ 1"), "{both}");
        assert!(!super::beside(0, 1 << 20).contains('↓'));
    }

    #[test]
    fn the_tooltip_shows_speeds_unless_locked() {
        let _lang = crate::i18n::TEST_LOCK.lock();
        crate::i18n::set_lang(crate::i18n::Lang::Ru);
        assert_eq!(super::tip(false, 0, 0, None), "BoltTorrent");
        let t = super::tip(false, 5 << 20, 0, None);
        assert!(t.starts_with("BoltTorrent\nПриём 5"), "{t}");
        assert!(t.ends_with("Отдача —"), "{t}");
        assert_eq!(super::tip(true, 5 << 20, 1, None), "BoltTorrent — заблокирован");
        crate::i18n::set_lang(crate::i18n::Lang::En);
    }

    #[test]
    fn the_tooltip_tells_how_far_a_long_start_got() {
        let _lang = crate::i18n::TEST_LOCK.lock();
        crate::i18n::set_lang(crate::i18n::Lang::Ru);
        let mut start = crate::api::Startup {
            step: crate::api::StartupStep::Loading,
            done: 1250,
            total: 3163,
            ..Default::default()
        };
        assert_eq!(
            super::tip(false, 0, 0, Some(&start)),
            "BoltTorrent\nОткрываем раздачи: 1250 из 3163 · 39\u{a0}%"
        );
        let t = super::tip(false, 0, 1 << 20, Some(&start));
        assert!(t.contains("39\u{a0}%\nПриём"), "{t}");
        assert!(super::tip(true, 0, 0, Some(&start)).ends_with("заблокирован"));
        start.eta_secs = Some(130);
        start.current = Some("A very long name of the download it is at now".repeat(3));
        let t = super::tip(false, 5 << 20, 1 << 20, Some(&start));
        assert!(t.contains("39\u{a0}%\nОсталось около 2\u{a0}мин\nПриём"), "{t}");
        assert!(t.encode_utf16().count() < 128, "Windows keeps 127: {t}");
        crate::i18n::set_lang(crate::i18n::Lang::En);
        let t = super::tip(false, 5 << 20, 1 << 20, Some(&start));
        assert!(t.encode_utf16().count() < 128, "Windows keeps 127: {t}");
        crate::i18n::set_lang(crate::i18n::Lang::En);
    }
}
