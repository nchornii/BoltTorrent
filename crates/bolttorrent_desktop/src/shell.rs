//! Windows taskbar and jump list integration; what the Dock of a Mac shows is in `shell/mac.rs`.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Task {
    Add,
    Magnet,
    Create,
    Search,
    Rss,
    PauseAll,
    ResumeAll,
    /// `--do quit`: asks the open BoltTorrent to quit as the tray menu's Quit does (it saves its list
    /// and stops announcing). Not in the jump list; `tools\deploy.ps1` restarts the app with it.
    Quit,
    Quiet,
}

impl Task {
    const JUMP_LIST: [Self; 7] = [
        Self::Add,
        Self::Magnet,
        Self::Create,
        Self::Search,
        Self::Rss,
        Self::PauseAll,
        Self::ResumeAll,
    ];

    fn key(self) -> &'static str {
        match self {
            Self::Add => "add",
            Self::Magnet => "magnet",
            Self::Create => "create",
            Self::Search => "search",
            Self::Rss => "rss",
            Self::PauseAll => "pause-all",
            Self::ResumeAll => "resume-all",
            Self::Quit => "quit",
            Self::Quiet => "quiet",
        }
    }

    pub fn parse(key: &str) -> Option<Self> {
        Self::JUMP_LIST
            .into_iter()
            .chain([Self::Quit])
            .find(|task| task.key() == key)
    }

    pub fn launch_item(self) -> String {
        format!("bolttorrent:do/{}", self.key())
    }

    pub fn from_launch_item(item: &str) -> Option<Self> {
        Self::parse(item.strip_prefix("bolttorrent:do/")?)
    }

    pub fn opens_window(self) -> bool {
        matches!(
            self,
            Self::Add | Self::Magnet | Self::Create | Self::Search | Self::Rss
        )
    }

    /// It opens the add dialog, which can have a window of its own.
    pub fn adds(self) -> bool {
        matches!(self, Self::Add | Self::Magnet)
    }
}

/// A task's name in the jump list and the Dock's menu.
#[cfg(any(windows, target_os = "macos"))]
fn title(task: Task) -> &'static str {
    use crate::i18n::L;
    match task {
        Task::Add => L("Add torrent…", "Добавить торрент…"),
        Task::Magnet => L(
            "Add magnet from clipboard",
            "Добавить magnet-ссылку из буфера обмена",
        ),
        Task::Create => L("Share a folder or file…", "Поделиться папкой или файлом…"),
        Task::Search => L("Find torrents", "Найти торрент"),
        Task::Rss => L("RSS feeds", "Ленты RSS"),
        Task::PauseAll => L("Pause all", "Приостановить все"),
        Task::ResumeAll => L("Resume all", "Продолжить все"),
        Task::Quiet => L("Quiet mode", "Тихий режим"),
        Task::Quit => L("Quit", "Выход"),
    }
}

#[cfg(any(windows, target_os = "macos", test))]
mod progress {
    use crate::api::{Kind, Snapshot, StateName, Torrent};

    #[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
    pub enum TaskbarState {
        #[default]
        None,
        Normal(u64, u64),
        Paused(u64, u64),
        Error(u64, u64),
        Checking,
    }

    pub fn taskbar_state(snap: &Snapshot) -> TaskbarState {
        let unfinished = || {
            snap.torrents
                .iter()
                .filter(|t| t.kind == Kind::Intake && !t.finished)
        };
        let running = || unfinished().filter(|t| t.state == StateName::Downloading);
        let (done, total) = bytes(running());
        if snap.torrents.iter().any(|t| t.state == StateName::Error) {
            if running().next().is_some() {
                return TaskbarState::Error(done, total);
            }
            return TaskbarState::Error(1, 1);
        }
        if running().next().is_some() {
            return TaskbarState::Normal(done, total);
        }
        if snap.torrents.iter().any(|t| t.state.on_files()) {
            return TaskbarState::Checking;
        }
        if unfinished().next().is_some() && unfinished().all(|t| t.state == StateName::Paused) {
            // A check paused midway knows nothing of what is here yet (issue #9): no share of it.
            let known = || unfinished().filter(|t| !crate::present::share_unknown(t));
            let (done, total) = bytes(known());
            if known().next().is_some() {
                return TaskbarState::Paused(done, total);
            }
        }
        TaskbarState::None
    }

    fn bytes<'a>(torrents: impl Iterator<Item = &'a Torrent>) -> (u64, u64) {
        let (done, total) = torrents.fold((0u128, 0u128), |(done, total), t| {
            (
                done + u128::from(t.progress_bytes.min(t.selected_bytes)),
                total + u128::from(t.selected_bytes),
            )
        });
        let scale = total.div_ceil(u128::from(u64::MAX)).max(1);
        ((done / scale) as u64, ((total / scale) as u64).max(1))
    }
}

#[cfg(windows)]
mod win {
    use std::{
        ffi::c_void,
        mem::{ManuallyDrop, size_of},
        ptr,
        sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        },
    };

    use async_channel::Sender;
    use gpui_kit::{App, Entity, Global, Window};
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::{
        Win32::{
            Foundation::{HWND, LPARAM, LRESULT, WPARAM},
            Storage::EnhancedStorage::PKEY_Title,
            System::{
                Com::{
                    CLSCTX_INPROC_SERVER, CoCreateInstance,
                    StructuredStorage::{
                        PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0,
                        PropVariantClear,
                    },
                },
                Variant::VT_LPWSTR,
            },
            UI::{
                Shell::{
                    Common::{IObjectArray, IObjectCollection},
                    DefSubclassProc, DestinationList, EnumerableObjectCollection,
                    ICustomDestinationList, IShellLinkW, ITaskbarList3,
                    PropertiesSystem::IPropertyStore,
                    RemoveWindowSubclass, SHGSI_ICON, SHGSI_SMALLICON, SHGetStockIconInfo,
                    SHSTOCKICONINFO, SHStrDupW, SIID_ERROR,
                    SetCurrentProcessExplicitAppUserModelID, SetWindowSubclass, ShellLink,
                    TBPF_ERROR, TBPF_INDETERMINATE, TBPF_NOPROGRESS, TBPF_NORMAL, TBPF_PAUSED,
                    THB_FLAGS, THB_ICON, THB_TOOLTIP, THBF_ENABLED, THBN_CLICKED, THUMBBUTTON,
                    TaskbarList,
                },
                WindowsAndMessaging::{
                    CreateIconFromResourceEx, DestroyIcon, HICON, LR_DEFAULTCOLOR,
                    RegisterWindowMessageW, WM_COMMAND, WM_ENDSESSION, WM_NCDESTROY,
                    WM_QUERYENDSESSION,
                },
            },
        },
        core::{HSTRING, Interface, PCWSTR, w},
    };

    use super::{
        Task,
        progress::{TaskbarState, taskbar_state},
        title,
    };
    use crate::{
        api::{Snapshot, SpeedMode},
        i18n::L,
        model::AppModel,
        tray::WindowAction,
    };

    const BUTTONS: [Task; 4] = [Task::PauseAll, Task::ResumeAll, Task::Quiet, Task::Add];
    const FIRST_BUTTON: u32 = 100;
    const SUBCLASS_ID: usize = 1;

    pub fn set_app_id() {
        if let Err(e) = unsafe {
            SetCurrentProcessExplicitAppUserModelID(&HSTRING::from(bolttorrent_services::APP_ID))
        } {
            tracing::warn!("Could not set the BoltTorrent AppUserModelID: {e}");
        }
    }

    pub fn install(
        window: &Window,
        cx: &mut App,
        model: &Entity<AppModel>,
        tx: Sender<WindowAction>,
    ) {
        if let Err(e) = write_jump_list() {
            tracing::warn!("Could not write the BoltTorrent jump list: {e:#}");
        }
        if let Err(e) = install_taskbar(window, cx, model, tx) {
            tracing::warn!("Could not install BoltTorrent taskbar integration: {e:#}");
        }
    }

    fn install_taskbar(
        window: &Window,
        cx: &mut App,
        model: &Entity<AppModel>,
        tx: Sender<WindowAction>,
    ) -> anyhow::Result<()> {
        let handle = HasWindowHandle::window_handle(window).map_err(|e| anyhow::anyhow!("{e}"))?;
        let RawWindowHandle::Win32(handle) = handle.as_raw() else {
            anyhow::bail!("Expected a Win32 window handle");
        };
        let hwnd = HWND(handle.hwnd.get() as *mut c_void);
        let created = unsafe { RegisterWindowMessageW(w!("TaskbarButtonCreated")) };
        anyhow::ensure!(created != 0, "Could not register TaskbarButtonCreated");
        let toolbar = Toolbar::new()?;
        let callback = Box::into_raw(Box::new(Subclass { created, tx }));
        if !unsafe { SetWindowSubclass(hwnd, Some(subclass), SUBCLASS_ID, callback as usize) }
            .as_bool()
        {
            unsafe {
                drop(Box::from_raw(callback));
            }
            return Err(std::io::Error::last_os_error().into());
        }

        cx.set_global(Shell {
            hwnd,
            toolbar,
            progress: TaskbarState::None,
            quiet: false,
            last: None,
            taskbar: None,
        });
        // The button may already exist if Explorer sent its notification during window creation.
        cx.global_mut::<Shell>().refresh().ok();
        cx.observe(model, |model, cx| {
            if let Some(snapshot) = model.read(cx).snap.clone() {
                cx.global_mut::<Shell>().sync(snapshot);
            }
        })
        .detach();
        Ok(())
    }

    /// The language changed: the jump list and the buttons of the thumbnail say it anew.
    pub fn sync_language(cx: &mut App) {
        if !cx.has_global::<Shell>() {
            return;
        }
        if let Err(e) = write_jump_list() {
            tracing::warn!("Could not write the BoltTorrent jump list: {e:#}");
        }
        let shell = cx.global::<Shell>();
        let buttons = std::array::from_fn::<_, { BUTTONS.len() }, _>(|i| {
            shell.toolbar.button(i, shell.quiet)
        });
        if let Some(taskbar) = &shell.taskbar
            && let Err(e) = unsafe { taskbar.ThumbBarUpdateButtons(shell.hwnd, &buttons) }
        {
            tracing::debug!("Could not update the taskbar buttons: {e}");
        }
    }

    pub fn taskbar_created(cx: &mut App) {
        if let Err(e) = cx.global_mut::<Shell>().refresh() {
            tracing::warn!("Could not refresh the BoltTorrent taskbar button: {e}");
        }
    }

    static ENDING: AtomicBool = AtomicBool::new(false);

    /// The user logs off or Windows shuts down: the program is ended right after its quit
    /// callbacks (`App::on_app_quit`), and nothing after the window's loop runs.
    pub fn session_ending() -> bool {
        ENDING.load(Ordering::Relaxed)
    }

    struct Subclass {
        created: u32,
        tx: Sender<WindowAction>,
    }

    unsafe extern "system" fn subclass(
        hwnd: HWND,
        message: u32,
        w: WPARAM,
        l: LPARAM,
        id: usize,
        data: usize,
    ) -> LRESULT {
        let callback = data as *mut Subclass;
        if message == WM_NCDESTROY {
            unsafe {
                let _ = RemoveWindowSubclass(hwnd, Some(subclass), id);
                drop(Box::from_raw(callback));
            }
        } else {
            let callback = unsafe { &*callback };
            if message == callback.created {
                let _ = callback.tx.try_send(WindowAction::TaskbarCreated);
            } else if message == WM_COMMAND
                && ((w.0 >> 16) & 0xffff) as u32 == THBN_CLICKED
                && let Some(task) = (w.0 as u16 as u32)
                    .checked_sub(FIRST_BUTTON)
                    .and_then(|i| BUTTONS.get(i as usize))
            {
                let _ = callback.tx.try_send(WindowAction::Do(*task));
                return LRESULT(0);
            } else if message == WM_QUERYENDSESSION {
                ENDING.store(true, Ordering::Relaxed);
            } else if message == WM_ENDSESSION && w.0 == 0 {
                // Another program held the log-off.
                ENDING.store(false, Ordering::Relaxed);
            }
        }
        unsafe { DefSubclassProc(hwnd, message, w, l) }
    }

    struct Shell {
        hwnd: HWND,
        toolbar: Toolbar,
        progress: TaskbarState,
        quiet: bool,
        last: Option<Arc<Snapshot>>,
        taskbar: Option<ITaskbarList3>,
    }

    impl Global for Shell {}

    impl Shell {
        fn refresh(&mut self) -> windows::core::Result<()> {
            self.taskbar = None;
            unsafe {
                let taskbar: ITaskbarList3 =
                    CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER)?;
                taskbar.HrInit()?;
                let buttons = std::array::from_fn::<_, { BUTTONS.len() }, _>(|i| {
                    self.toolbar.button(i, self.quiet)
                });
                // A notification queued during installation can follow a successful initial add.
                let toolbar = taskbar
                    .ThumbBarAddButtons(self.hwnd, &buttons)
                    .or_else(|_| taskbar.ThumbBarUpdateButtons(self.hwnd, &buttons));
                let progress = self.apply_progress(&taskbar, true);
                self.taskbar = Some(taskbar);
                toolbar.and(progress)
            }
        }

        fn sync(&mut self, snapshot: Arc<Snapshot>) {
            if self
                .last
                .as_ref()
                .is_some_and(|last| Arc::ptr_eq(last, &snapshot))
            {
                return;
            }
            let progress = taskbar_state(&snapshot);
            let quiet = snapshot.settings.speed_mode == SpeedMode::Quiet;
            self.last = Some(snapshot);
            if self.progress != progress {
                let overlay_changed = matches!(self.progress, TaskbarState::Error(..))
                    != matches!(progress, TaskbarState::Error(..));
                self.progress = progress;
                if let Some(taskbar) = &self.taskbar
                    && let Err(e) = self.apply_progress(taskbar, overlay_changed)
                {
                    tracing::debug!("Could not update taskbar progress: {e}");
                }
            }
            if self.quiet != quiet {
                self.quiet = quiet;
                let button = self.toolbar.button(2, quiet);
                if let Some(taskbar) = &self.taskbar
                    && let Err(e) = unsafe { taskbar.ThumbBarUpdateButtons(self.hwnd, &[button]) }
                {
                    tracing::debug!("Could not update the quiet mode taskbar button: {e}");
                }
            }
        }

        fn apply_progress(
            &self,
            taskbar: &ITaskbarList3,
            overlay_changed: bool,
        ) -> windows::core::Result<()> {
            use TaskbarState::*;
            let (flag, value) = match self.progress {
                None => (TBPF_NOPROGRESS, Option::None),
                Checking => (TBPF_INDETERMINATE, Option::None),
                Normal(done, total) => (TBPF_NORMAL, Some((done, total))),
                Paused(done, total) => (TBPF_PAUSED, Some((done, total))),
                Error(done, total) => (TBPF_ERROR, Some((done, total))),
            };
            unsafe {
                let value_result = if let Some((done, total)) = value {
                    taskbar.SetProgressValue(self.hwnd, done, total)
                } else {
                    Ok(())
                };
                let state_result = taskbar.SetProgressState(self.hwnd, flag);
                let overlay_result = if overlay_changed {
                    let error = flag == TBPF_ERROR;
                    let icon = self
                        .toolbar
                        .error
                        .as_ref()
                        .filter(|_| error)
                        .map_or(HICON::default(), |i| i.0);
                    let label = HSTRING::from(L("Torrent error", "Ошибка раздачи"));
                    taskbar.SetOverlayIcon(
                        self.hwnd,
                        icon,
                        if error {
                            PCWSTR(label.as_ptr())
                        } else {
                            PCWSTR::null()
                        },
                    )
                } else {
                    Ok(())
                };
                value_result.and(state_result).and(overlay_result)
            }
        }
    }

    struct Icon(HICON);

    impl Drop for Icon {
        fn drop(&mut self) {
            let _ = unsafe { DestroyIcon(self.0) };
        }
    }

    struct Toolbar {
        icons: [Icon; 4],
        quiet_on: Icon,
        error: Option<Icon>,
    }

    impl Toolbar {
        fn new() -> windows::core::Result<Self> {
            let mut stock = SHSTOCKICONINFO {
                cbSize: size_of::<SHSTOCKICONINFO>() as u32,
                ..Default::default()
            };
            let error =
                unsafe { SHGetStockIconInfo(SIID_ERROR, SHGSI_ICON | SHGSI_SMALLICON, &mut stock) }
                    .ok()
                    .map(|()| Icon(stock.hIcon));
            Ok(Self {
                icons: [
                    glyph(Task::PauseAll, false)?,
                    glyph(Task::ResumeAll, false)?,
                    glyph(Task::Quiet, false)?,
                    glyph(Task::Add, false)?,
                ],
                quiet_on: glyph(Task::Quiet, true)?,
                error,
            })
        }

        fn button(&self, index: usize, quiet: bool) -> THUMBBUTTON {
            let task = BUTTONS[index];
            let mut button = THUMBBUTTON {
                dwMask: THB_FLAGS | THB_ICON | THB_TOOLTIP,
                iId: FIRST_BUTTON + index as u32,
                hIcon: if task == Task::Quiet && quiet {
                    self.quiet_on.0
                } else {
                    self.icons[index].0
                },
                dwFlags: THBF_ENABLED,
                ..Default::default()
            };
            let label = match task {
                Task::Add => L("Add torrent", "Добавить торрент"),
                Task::Quiet if quiet => L("Turn off Quiet mode", "Выключить тихий режим"),
                _ => title(task),
            };
            for (dest, ch) in button.szTip.iter_mut().zip(label.encode_utf16()) {
                *dest = ch;
            }
            button
        }
    }

    fn glyph(task: Task, quiet: bool) -> windows::core::Result<Icon> {
        const SIZE: i32 = 32;
        let shape = |x: i32, y: i32| {
            let from_mid = (y - SIZE / 2).abs();
            match task {
                Task::PauseAll => {
                    (8..24).contains(&y) && ((9..14).contains(&x) || (18..23).contains(&x))
                }
                Task::ResumeAll => x >= 10 && x + 2 * from_mid <= 25,
                Task::Quiet => {
                    let speaker = ((7..12).contains(&x) && from_mid <= 3)
                        || ((12..18).contains(&x) && from_mid <= x - 8);
                    let wave = if quiet {
                        (20..28).contains(&x)
                            && ((x - 24 - (y - 16)).abs() <= 1 || (x - 24 + y - 16).abs() <= 1)
                    } else {
                        (20..=24).contains(&x)
                            && (x + from_mid / 2 - 24).abs() <= 1
                            && from_mid <= 6
                    };
                    speaker || wave
                }
                Task::Add => {
                    ((14..18).contains(&x) && (7..25).contains(&y))
                        || ((7..25).contains(&x) && (14..18).contains(&y))
                }
                _ => false,
            }
        };
        // RT_ICON uses a BITMAPINFOHEADER followed by bottom-up BGRA and a 1-bit AND mask.
        let mut dib = vec![0u8; 40];
        dib[..4].copy_from_slice(&40u32.to_le_bytes());
        dib[4..8].copy_from_slice(&SIZE.to_le_bytes());
        dib[8..12].copy_from_slice(&(SIZE * 2).to_le_bytes());
        dib[12..14].copy_from_slice(&1u16.to_le_bytes());
        dib[14..16].copy_from_slice(&32u16.to_le_bytes());
        let mut mask = [0u32; SIZE as usize];
        for y in (0..SIZE).rev() {
            for x in 0..SIZE {
                if shape(x, y) {
                    dib.extend([255, 255, 255, 255]);
                } else if shape(x - 1, y) || shape(x + 1, y) || shape(x, y - 1) || shape(x, y + 1) {
                    // A translucent dark edge keeps the white glyph legible on a light taskbar.
                    dib.extend([0, 0, 0, 192]);
                } else {
                    dib.extend([0, 0, 0, 0]);
                    mask[(SIZE - 1 - y) as usize] |= 1 << (31 - x);
                }
            }
        }
        for row in mask {
            dib.extend(row.to_be_bytes());
        }
        unsafe {
            CreateIconFromResourceEx(&dib, true, 0x0003_0000, SIZE, SIZE, LR_DEFAULTCOLOR).map(Icon)
        }
    }

    fn write_jump_list() -> anyhow::Result<()> {
        let exe = HSTRING::from(std::env::current_exe()?.as_os_str());
        unsafe {
            let list: ICustomDestinationList =
                CoCreateInstance(&DestinationList, None, CLSCTX_INPROC_SERVER)?;
            list.SetAppID(&HSTRING::from(bolttorrent_services::APP_ID))?;
            let _: IObjectArray = list.BeginList(&mut 0)?;
            let result = (|| {
                let tasks: IObjectCollection =
                    CoCreateInstance(&EnumerableObjectCollection, None, CLSCTX_INPROC_SERVER)?;
                for task in Task::JUMP_LIST {
                    let link: IShellLinkW =
                        CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
                    link.SetPath(&exe)?;
                    link.SetIconLocation(&exe, 0)?;
                    link.SetArguments(&HSTRING::from(format!("--do {}", task.key())))?;
                    let store = link.cast::<IPropertyStore>()?;
                    set_title(&store, title(task))?;
                    tasks.AddObject(&link)?;
                }
                list.AddUserTasks(&tasks.cast::<IObjectArray>()?)?;
                list.CommitList()
            })();
            if result.is_err() {
                let _ = list.AbortList();
            }
            result?;
        }
        Ok(())
    }

    fn set_title(store: &IPropertyStore, title: &str) -> windows::core::Result<()> {
        unsafe {
            let mut value = PROPVARIANT {
                Anonymous: PROPVARIANT_0 {
                    Anonymous: ManuallyDrop::new(PROPVARIANT_0_0 {
                        vt: VT_LPWSTR,
                        Anonymous: PROPVARIANT_0_0_0 {
                            pwszVal: SHStrDupW(&HSTRING::from(title))?,
                        },
                        ..Default::default()
                    }),
                },
            };
            let set = store.SetValue(&PKEY_Title, &value);
            let _ = PropVariantClear(ptr::addr_of_mut!(value));
            set?;
            store.Commit()
        }
    }

    #[test]
    fn windows_accepts_the_thumbnail_glyph_resources() {
        assert!(Toolbar::new().is_ok());
    }
}

#[cfg(target_os = "macos")]
#[path = "shell/mac.rs"]
mod win;

#[cfg(not(any(windows, target_os = "macos")))]
mod win {
    pub fn set_app_id() {}
    pub fn sync_language(_: &mut gpui_kit::App) {}
    pub fn session_ending() -> bool {
        bolttorrent_services::sys::windows_is_closing()
    }

    pub fn install(
        _: &gpui_kit::Window,
        _: &mut gpui_kit::App,
        _: &gpui_kit::Entity<crate::model::AppModel>,
        _: async_channel::Sender<crate::tray::WindowAction>,
    ) {
    }
}

pub use win::*;

#[cfg(test)]
mod tests {
    use super::{
        Task,
        progress::{TaskbarState, taskbar_state},
    };
    use crate::api::{
        Backend, Kind, Snapshot, StateName,
        demo::{DemoBackend, DemoOptions},
    };

    fn snapshot() -> Snapshot {
        let demo = DemoBackend::without_clock(DemoOptions::default());
        futures::executor::block_on(demo.snapshot()).unwrap()
    }

    #[test]
    fn progress_uses_only_unfinished_running_intake_downloads() {
        let mut snap = snapshot();
        let mut running = snap.torrents[0].clone();
        running.kind = Kind::Intake;
        running.state = StateName::Downloading;
        running.finished = false;
        running.progress_bytes = 30;
        running.selected_bytes = 100;
        let mut larger = running.clone();
        larger.progress_bytes = 100;
        larger.selected_bytes = 300;
        let mut ignored = running.clone();
        ignored.finished = true;
        let mut paused = running.clone();
        paused.state = StateName::Paused;
        let mut air = running.clone();
        air.kind = Kind::Air;
        snap.torrents = vec![running, larger, ignored, paused, air];
        assert_eq!(taskbar_state(&snap), TaskbarState::Normal(130, 400));
        snap.torrents.last_mut().unwrap().state = StateName::Error;
        assert_eq!(taskbar_state(&snap), TaskbarState::Error(130, 400));
    }

    #[test]
    fn progress_shows_paused_checking_and_idle_states() {
        let mut snap = snapshot();
        snap.torrents.truncate(1);
        let t = &mut snap.torrents[0];
        t.kind = Kind::Intake;
        t.state = StateName::Paused;
        t.finished = false;
        t.selected_bytes = 100;
        t.progress_bytes = 30;
        assert_eq!(taskbar_state(&snap), TaskbarState::Paused(30, 100));
        // Issue #9: its check was paused midway; what is here is not known, no share is shown.
        snap.torrents[0].check = Some(crate::api::CheckRow {
            phase: crate::api::CheckPhase::Waiting,
            file: None,
        });
        assert_eq!(taskbar_state(&snap), TaskbarState::None);
        let mut other = snap.torrents[0].clone();
        other.check = None;
        snap.torrents.push(other);
        assert_eq!(taskbar_state(&snap), TaskbarState::Paused(30, 100));
        snap.torrents.truncate(1);
        snap.torrents[0].check = None;
        snap.torrents[0].state = StateName::Checking;
        assert_eq!(taskbar_state(&snap), TaskbarState::Checking);
        snap.torrents[0].state = StateName::Queued;
        assert_eq!(taskbar_state(&snap), TaskbarState::None);
        snap.torrents[0].state = StateName::Error;
        assert_eq!(taskbar_state(&snap), TaskbarState::Error(1, 1));
    }

    #[test]
    fn jump_list_items_round_trip() {
        for task in Task::JUMP_LIST {
            assert_eq!(Task::from_launch_item(&task.launch_item()), Some(task));
        }
        assert_eq!(Task::from_launch_item("C:\\Downloads\\linux.torrent"), None);
    }

    #[test]
    fn quit_is_a_task_but_not_a_jump_list_entry() {
        assert_eq!(Task::from_launch_item("bolttorrent:do/quit"), Some(Task::Quit));
        // a server without a window knows this one by its words
        assert_eq!(Task::Quit.launch_item(), bolttorrent_services::launch::QUIT_ITEM);
        assert!(!Task::JUMP_LIST.contains(&Task::Quit));
        assert!(!Task::Quit.opens_window());
    }
}
