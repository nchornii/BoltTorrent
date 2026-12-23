//! Linux system tray icon over D-Bus StatusNotifierItem (`ksni`), compatible with
//! Hyprland / Omarchy / QuickShell, Waybar, KDE, and GNOME AppIndicator Support (ext 615).
//!
//! All D-Bus I/O (`spawn`, `Handle::update`, `shutdown`) runs on a dedicated background thread
//! so the GPUI UI thread is never blocked by D-Bus calls.

use std::{
    cell::{Cell, RefCell},
    io::Cursor,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
};

use async_channel::Sender;
use bolttorrent_services::Services;
use ksni::{
    Category, Icon, MenuItem, OfflineReason, ToolTip,
    blocking::TrayMethods as _,
    menu::{CheckmarkItem, StandardItem},
};

use super::{Entry, MenuState, WindowAction, entries};
use crate::api::Snapshot;

const ID: &str = "bolttorrent";

/// The tray icon PNGs at multiple sizes so SNI hosts pick the sharpest match for the bar DPI.
const ICONS: [&[u8]; 4] = [
    include_bytes!("../../icons/tray-16.png"),
    include_bytes!("../../icons/tray-20.png"),
    include_bytes!("../../icons/tray-24.png"),
    include_bytes!("../../icons/tray-32.png"),
];

enum TrayCmd {
    UpdateMenu(Vec<Entry>),
    UpdateTip(String),
}

struct SniTray {
    win_tx: Sender<WindowAction>,
    watcher_online: Arc<AtomicBool>,
    icons: Vec<Icon>,
    tooltip: String,
    lines: Vec<Entry>,
}

impl ksni::Tray for SniTray {
    fn id(&self) -> String {
        ID.to_owned()
    }

    fn category(&self) -> Category {
        Category::ApplicationStatus
    }

    fn title(&self) -> String {
        "BoltTorrent".to_owned()
    }

    fn icon_pixmap(&self) -> Vec<Icon> {
        self.icons.clone()
    }

    fn tool_tip(&self) -> ToolTip {
        ToolTip {
            title: "BoltTorrent".to_owned(),
            description: self.tooltip.clone(),
            ..Default::default()
        }
    }

    /// Left-click on QuickShell / Waybar / KDE brings up the main window (qBittorrent convention).
    fn activate(&mut self, _x: i32, _y: i32) {
        self.ask(WindowAction::Show);
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        build_menu(&self.lines)
    }

    fn watcher_online(&self) {
        self.watcher_online.store(true, Ordering::Release);
        let _ = self.win_tx.try_send(WindowAction::Panel(true));
    }

    fn watcher_offline(&self, _reason: OfflineReason) -> bool {
        self.watcher_online.store(false, Ordering::Release);
        let _ = self.win_tx.try_send(WindowAction::Panel(false));
        // Stay registered so the icon reappears if QuickShell or GNOME Shell restarts.
        true
    }
}

impl SniTray {
    /// Hands over a press, with the leave the panel gave for it to bring a window forward.
    fn ask(&self, action: WindowAction) {
        if let Some(token) = ksni::current_xdg_activation_token() {
            let _ = self.win_tx.try_send(WindowAction::Leave(token));
        }
        let _ = self.win_tx.try_send(action);
    }
}

fn build_menu(lines: &[Entry]) -> Vec<MenuItem<SniTray>> {
    lines
        .iter()
        .map(|line| match line {
            Entry::Item(command, label) => {
                let action = command.clone().action();
                MenuItem::Standard(StandardItem {
                    label: unescape_label(label),
                    activate: Box::new(move |this: &mut SniTray| {
                        this.ask(action.clone());
                    }),
                    ..Default::default()
                })
            }
            Entry::Check(command, label, on) => {
                let action = command.clone().action();
                MenuItem::Checkmark(CheckmarkItem {
                    label: unescape_label(label),
                    enabled: on.is_some(),
                    checked: *on == Some(true),
                    activate: Box::new(move |this: &mut SniTray| {
                        this.ask(action.clone());
                    }),
                    ..Default::default()
                })
            }
            Entry::Note(label) | Entry::Off(label) => MenuItem::Standard(StandardItem {
                label: unescape_label(label),
                enabled: false,
                ..Default::default()
            }),
            Entry::Line => MenuItem::Separator,
        })
        .collect()
}

/// Undoes Windows's `&&` mnemonic escaping so DBusMenu displays `&` literally.
fn unescape_label(label: &str) -> String {
    label.replace("&&", "&")
}

/// Decodes a PNG into an SNI network-byte-order ARGB32 icon.
fn decode_icon(png: &[u8]) -> anyhow::Result<Icon> {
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
    let data = rgba_to_argb(&rgba);
    Ok(Icon {
        width: i32::try_from(frame.width)?,
        height: i32::try_from(frame.height)?,
        data,
    })
}

fn rgba_to_argb(rgba: &[u8]) -> Vec<u8> {
    let mut argb = Vec::with_capacity(rgba.len());
    for px in rgba.as_chunks::<4>().0 {
        argb.extend_from_slice(&[px[3], px[0], px[1], px[2]]);
    }
    argb
}

fn load_icons() -> Vec<Icon> {
    ICONS
        .into_iter()
        .filter_map(|png| match decode_icon(png) {
            Ok(icon) => Some(icon),
            Err(e) => {
                tracing::warn!("Could not decode Linux tray icon: {e:#}");
                None
            }
        })
        .collect()
}

fn run_tray_worker(sni: SniTray, rx: mpsc::Receiver<TrayCmd>) {
    let (online, win_tx) = (sni.watcher_online.clone(), sni.win_tx.clone());
    // `watcher_online` is called only after an absence: while the icon is put up, no news is good.
    online.store(true, Ordering::Release);
    let handle = match sni.assume_sni_available(true).spawn() {
        Ok(handle) => handle,
        Err(e) => {
            tracing::warn!("Could not start the Linux tray icon: {e}");
            online.store(false, Ordering::Release);
            let _ = win_tx.try_send(WindowAction::Panel(false));
            return;
        }
    };
    if online.load(Ordering::Acquire) {
        let _ = win_tx.try_send(WindowAction::Panel(true));
    }
    while let Ok(cmd) = rx.recv() {
        match cmd {
            TrayCmd::UpdateMenu(lines) => {
                handle.update(move |tray| {
                    tray.lines = lines;
                });
            }
            TrayCmd::UpdateTip(tooltip) => {
                handle.update(move |tray| {
                    tray.tooltip = tooltip;
                });
            }
        }
    }
    handle.shutdown();
}

#[derive(Default)]
pub struct Tray {
    /// To the thread with the icon; without it the thread ends and takes the icon away.
    tx: Option<mpsc::Sender<TrayCmd>>,
    watcher_online: Arc<AtomicBool>,
    close_to_tray: bool,
    locked: Cell<bool>,
    speeds: Cell<(u64, u64)>,
    startup: RefCell<Option<crate::api::Startup>>,
    tip: RefCell<String>,
    state: RefCell<MenuState>,
    shown: RefCell<Vec<Entry>>,
}

impl Tray {
    /// True only when an SNI watcher is online and "Close to the tray" is enabled in Settings,
    /// so closing the window never hides it without a visible tray host to bring it back.
    pub fn active(&self) -> bool {
        self.wanted() && self.watcher_online.load(Ordering::Acquire)
    }

    /// The user keeps BoltTorrent in the tray, whether or not somebody shows its icon.
    pub fn wanted(&self) -> bool {
        self.tx.is_some() && self.close_to_tray
    }

    pub fn sync_language(&self) {
        self.sync_menu();
        self.sync_tip();
    }

    pub fn set_locked(&self, locked: bool) {
        self.locked.set(locked);
        self.sync_menu();
        self.sync_tip();
    }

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

    pub fn set_update(&self, version: Option<String>) {
        self.state.borrow_mut().update = version;
        self.sync_menu();
    }

    pub fn set_speeds(&self, down: u64, up: u64) {
        self.speeds.set((down, up));
        self.sync_tip();
    }

    fn sync_menu(&self) {
        let Some(tx) = &self.tx else { return };
        let want = entries(&self.state.borrow(), self.locked.get());
        if *self.shown.borrow() == want {
            return;
        }
        let _ = tx.send(TrayCmd::UpdateMenu(want.clone()));
        *self.shown.borrow_mut() = want;
    }

    fn sync_tip(&self) {
        let Some(tx) = &self.tx else { return };
        let (down, up) = self.speeds.get();
        let tip = super::tip(self.locked.get(), down, up, self.startup.borrow().as_ref());
        if *self.tip.borrow() == tip {
            return;
        }
        let _ = tx.send(TrayCmd::UpdateTip(tip.clone()));
        *self.tip.borrow_mut() = tip;
    }

    pub fn sync(
        &mut self,
        services: &Services,
        offscreen: bool,
        win_tx: &Sender<WindowAction>,
    ) {
        if offscreen {
            return;
        }
        let was_close_to_tray = self.close_to_tray;
        self.close_to_tray = services.app_settings().tray;
        if !self.close_to_tray {
            self.tx = None;
            self.watcher_online = Arc::default();
        } else if self.tx.is_none() {
            let want = entries(&self.state.borrow(), self.locked.get());
            let (down, up) = self.speeds.get();
            let tip = super::tip(self.locked.get(), down, up, self.startup.borrow().as_ref());
            let sni = SniTray {
                win_tx: win_tx.clone(),
                watcher_online: self.watcher_online.clone(),
                icons: load_icons(),
                tooltip: tip.clone(),
                lines: want.clone(),
            };
            let (tx, rx) = mpsc::channel();
            match std::thread::Builder::new()
                .name("bolttorrent-tray".into())
                .spawn(move || run_tray_worker(sni, rx))
            {
                Ok(_) => {
                    self.tx = Some(tx);
                    *self.shown.borrow_mut() = want;
                    *self.tip.borrow_mut() = tip;
                }
                Err(e) => tracing::warn!("Could not spawn Linux tray thread: {e}"),
            }
        }
        if was_close_to_tray && !self.close_to_tray {
            let _ = win_tx.try_send(WindowAction::Show);
        }
    }
}

/// What the close button does. Without anybody to show the icon a hidden window would have no way
/// back: it is put away where the desktop can do that, else BoltTorrent quits, as it does with
/// the setting off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OnClose {
    Hide,
    Minimize,
    Quit,
}

pub fn on_close(wanted: bool, shown: bool, can_minimize: bool) -> OnClose {
    match (wanted, shown) {
        (false, _) => OnClose::Quit,
        (true, true) => OnClose::Hide,
        (true, false) if can_minimize => OnClose::Minimize,
        (true, false) => OnClose::Quit,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_rgba_to_argb_big_endian() {
        let rgba = [0x11, 0x22, 0x33, 0xFF, 0xAA, 0xBB, 0xCC, 0x80];
        assert_eq!(
            rgba_to_argb(&rgba),
            vec![0xFF, 0x11, 0x22, 0x33, 0x80, 0xAA, 0xBB, 0xCC]
        );
    }

    #[test]
    fn decodes_all_embedded_tray_icons() {
        let icons = load_icons();
        assert_eq!(icons.len(), ICONS.len());
        for icon in icons {
            assert!(icon.width > 0 && icon.height > 0);
            assert_eq!(icon.data.len(), (icon.width * icon.height * 4) as usize);
        }
    }

    #[test]
    fn builds_dbus_menu_and_unescapes_ampersands() {
        let state = MenuState {
            quiet: Some(true),
            finished: vec![("abc".into(), "Tom & Jerry".into())],
            ..MenuState::default()
        };
        let lines = entries(&state, false);
        let items = build_menu(&lines);
        assert_eq!(items.len(), lines.len());
        let has_folder = items.iter().any(|item| {
            matches!(item, MenuItem::Standard(s) if s.label == "Tom & Jerry")
        });
        assert!(has_folder, "finished download label should unescape && to &");
    }

    #[test]
    fn the_cross_never_hides_the_window_for_good() {
        use OnClose::*;
        assert_eq!(on_close(true, true, true), Hide);
        assert_eq!(on_close(true, true, false), Hide);
        // GNOME without the extension, and a tiling desktop without a tray.
        assert_eq!(on_close(true, false, true), Minimize);
        assert_eq!(on_close(true, false, false), Quit);
        for (shown, can) in [(true, true), (false, false)] {
            assert_eq!(on_close(false, shown, can), Quit, "the setting is off");
        }
    }

    #[test]
    fn active_requires_watcher_online_and_close_to_tray() {
        let (tx, _rx) = mpsc::channel();
        let tray = Tray { tx: Some(tx), close_to_tray: true, ..Tray::default() };
        assert!(!tray.active(), "offline watcher must not hide the window");
        tray.watcher_online.store(true, Ordering::Release);
        assert!(tray.active());
    }
}
