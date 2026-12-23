//! What the window asks of a Linux desktop past GPUI. A window has no place of its own on Wayland
//! and cannot be hidden by its program, so most of what Windows does here has no counterpart:
//! a window out of sight is one that is not there (`views::mini::put_away`).

use std::{
    path::Path,
    process::{Command, Stdio},
};

use gpui_kit::Window;

#[path = "linux/start.rs"]
pub mod start;

/// Says why BoltTorrent cannot start, with whatever the desktop has for it: it is mostly started
/// from a menu, where nobody reads the terminal.
pub fn fatal(text: &str) {
    use bolttorrent_services::linux::alert::{Alert, alert};
    eprintln!("{text}");
    alert(Alert::Stop, "BoltTorrent", text, "OK", None);
}

pub fn attach_console() {}

/// Nothing is done to a window from outside GPUI.
#[derive(Clone, Copy, PartialEq)]
pub enum WindowTarget {}

pub fn window_target(_: &Window) -> Option<WindowTarget> {
    None
}
pub fn set_main_window(_: WindowTarget) {}
pub fn main_in_tray() -> bool {
    false
}
pub fn set_window_shown(_: WindowTarget, _: bool) {}
pub fn frame_mini(_: WindowTarget) {}
pub fn park_window(_: WindowTarget, _: (f32, f32)) {}
pub fn fit_window(_: WindowTarget, _: (f32, f32), _: super::Grow) {}
/// Only the desktop knows, and it places the window itself.
pub fn pointer_display() -> Option<u64> {
    None
}
pub fn show_mini(_: WindowTarget, _: (f32, f32), _: Option<[i32; 2]>) {}
pub fn window_position(_: &Window) -> Option<[i32; 2]> {
    None
}
pub fn maximized(_: &Window) -> Option<bool> {
    None
}
pub fn start_mini_move(window: &Window) {
    window.start_window_move();
}
pub fn round_window_corners(_: WindowTarget) {}
pub fn capture_window(_: Option<WindowTarget>, _: &Path) -> anyhow::Result<(u32, u32)> {
    anyhow::bail!("tools/linux/desktop.sh takes the pictures on Linux")
}
pub fn grab_window(_: Option<WindowTarget>) -> anyhow::Result<(u32, u32, Vec<u8>)> {
    anyhow::bail!("there are no films on Linux")
}
pub fn windows_build() -> u32 {
    0
}
/// GNOME's switch for animations, as it was at the start; other desktops say nothing of theirs.
pub fn animations_enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        let said = Command::new("gsettings")
            .args(["get", "org.gnome.desktop.interface", "enable-animations"])
            .stderr(Stdio::null())
            .output();
        said.map_or(true, |o| o.stdout.trim_ascii() != b"false")
    })
}

/// Brings the window to the front. `token`: the leave of whoever the user pressed (the program
/// that opened a link, the panel with our icon). Without it GNOME and KDE only mark the window
/// as asking for attention, and GPUI has no way to hand one over.
pub fn raise(window: &Window, token: Option<String>) {
    match token {
        Some(token) if wayland::activate(window, &token).is_some() => {}
        _ => window.activate_window(),
    }
}

mod wayland {
    use gpui_kit::Window;
    use raw_window_handle::{HasDisplayHandle as _, RawDisplayHandle, RawWindowHandle};
    use wayland_client::{
        Connection, Dispatch, Proxy as _, QueueHandle,
        backend::{Backend, ObjectId},
        globals::{GlobalListContents, registry_queue_init},
        protocol::{wl_registry, wl_surface::WlSurface},
    };
    use wayland_protocols::xdg::activation::v1::client::xdg_activation_v1::{self, XdgActivationV1};

    struct Nothing;

    impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Nothing {
        fn event(
            _: &mut Self,
            _: &wl_registry::WlRegistry,
            _: wl_registry::Event,
            _: &GlobalListContents,
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
        }
    }

    impl Dispatch<XdgActivationV1, ()> for Nothing {
        fn event(
            _: &mut Self,
            _: &XdgActivationV1,
            _: xdg_activation_v1::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
        }
    }

    /// GPUI's own connection, with a queue of ours beside its own. None: X11, or a desktop
    /// without this protocol.
    pub fn activate(window: &Window, token: &str) -> Option<()> {
        let RawDisplayHandle::Wayland(display) = window.display_handle().ok()?.as_raw() else {
            return None;
        };
        let RawWindowHandle::Wayland(surface) =
            raw_window_handle::HasWindowHandle::window_handle(window).ok()?.as_raw()
        else {
            return None;
        };
        // SAFETY: both belong to a window that is open now, and GPUI keeps its connection for
        // longer than this call.
        let (conn, surface) = unsafe {
            let conn = Connection::from_backend(Backend::from_foreign_display(
                display.display.as_ptr().cast(),
            ));
            let id = ObjectId::from_ptr(WlSurface::interface(), surface.surface.as_ptr().cast());
            (conn, id.ok()?)
        };
        let surface = WlSurface::from_id(&conn, surface).ok()?;
        let (globals, queue) = registry_queue_init::<Nothing>(&conn).ok()?;
        let activation: XdgActivationV1 = globals.bind(&queue.handle(), 1..=1, ()).ok()?;
        activation.activate(token.to_owned(), &surface);
        activation.destroy();
        conn.flush().ok()
    }
}
