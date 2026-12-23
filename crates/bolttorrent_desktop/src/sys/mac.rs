//! What the window needs of macOS around GPUI: its windows shown and hidden, the mini window's
//! place, less motion, a box for fatal errors. The names are those of the Windows half.

use std::{
    path::Path,
    sync::atomic::{AtomicUsize, Ordering},
};

use objc2::{MainThreadMarker, msg_send, rc::Retained, sel};
use objc2_app_kit::{
    NSApplication, NSFloatingWindowLevel, NSScreen, NSView, NSWindow, NSWindowButton,
    NSWindowStyleMask, NSWorkspace,
};
use objc2_foundation::{
    NSArray, NSLocale, NSObjectNSDelayedPerforming as _, NSPoint, NSRect, NSSize, NSString, NSURL,
    NSUserDefaults,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

/// A window by its address: it is looked for among the app's windows before every use, so one
/// that is gone is simply not found.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct WindowTarget(usize);

pub fn window_target(window: &gpui_kit::Window) -> Option<WindowTarget> {
    let handle = HasWindowHandle::window_handle(window).ok()?;
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
        return None;
    };
    // SAFETY: GPUI's own view, alive as long as the window that was passed in.
    let view: &NSView = unsafe { handle.ns_view.cast().as_ref() };
    Some(WindowTarget(Retained::as_ptr(&view.window()?) as usize))
}

impl WindowTarget {
    /// The window, on the main thread and while it exists.
    fn get(self) -> Option<Retained<NSWindow>> {
        app()?
            .windows()
            .to_vec()
            .into_iter()
            .find(|w| Retained::as_ptr(w) as usize == self.0)
    }
}

fn app() -> Option<Retained<NSApplication>> {
    MainThreadMarker::new().map(NSApplication::sharedApplication)
}

/// The main window, for the menu bar's and the Dock's show and hide.
static MAIN: AtomicUsize = AtomicUsize::new(0);

pub fn set_main_window(target: WindowTarget) {
    MAIN.store(target.0, Ordering::Relaxed);
}

fn main_window() -> Option<Retained<NSWindow>> {
    match MAIN.load(Ordering::Relaxed) {
        0 => None,
        at => WindowTarget(at).get(),
    }
}

/// The main window is closed: hidden, not merely in the Dock, and not with the whole app (⌘H).
pub fn main_in_tray() -> bool {
    main_window().is_some_and(|w| !w.isVisible() && !w.isMiniaturized())
        && app().is_some_and(|a| !a.isHidden())
}

/// Brings the main window up, wherever it was: closed, in the Dock or behind other programs.
pub fn show_main_window() {
    let (Some(app), Some(window)) = (app(), main_window()) else {
        return;
    };
    if app.isHidden() {
        app.unhide(None);
    }
    if window.isMiniaturized() {
        window.deminiaturize(None);
    }
    window.makeKeyAndOrderFront(None);
    // Asked for by the user: a click in the menu bar, the Dock, a notification or a link.
    #[allow(deprecated)] // the new `activate` waits for the other program to give way
    app.activateIgnoringOtherApps(true);
}

pub fn hide_main_window() {
    let Some(window) = main_window() else { return };
    if window.styleMask().contains(NSWindowStyleMask::FullScreen) {
        // It leaves the full screen first: hidden there, it would leave an empty one behind.
        window.toggleFullScreen(None);
        // SAFETY: a selector NSWindow has, with the argument it takes.
        unsafe { window.performSelector_withObject_afterDelay(sel!(orderOut:), None, 1.) };
    } else {
        window.orderOut(None);
    }
}

/// Closes the window the keys go to, as its red button does.
pub fn close_key_window() {
    if let Some(window) = app().and_then(|a| a.keyWindow()) {
        window.performClose(None);
    }
}

/// Shows a window that was hidden, as it was and without giving it the focus, or hides it.
pub fn set_window_shown(target: WindowTarget, shown: bool) {
    let Some(window) = target.get() else { return };
    if shown {
        window.orderFront(None);
    } else {
        window.orderOut(None);
    }
}

/// The mini window has no title bar of its own: no buttons either.
pub fn frame_mini(target: WindowTarget) {
    let Some(window) = target.get() else { return };
    for b in [
        NSWindowButton::CloseButton,
        NSWindowButton::MiniaturizeButton,
        NSWindowButton::ZoomButton,
    ] {
        if let Some(b) = window.standardWindowButton(b) {
            b.setHidden(true);
        }
    }
    // Over other programs' windows, but under the menus and the Dock.
    window.setLevel(NSFloatingWindowLevel);
}

/// Checks off screen take the picture from the renderer: the window is never shown.
pub fn park_window(_: WindowTarget, _: (f32, f32)) {}

/// The height everything is measured from: AppKit counts up from the foot of the first screen,
/// the saved places count down from its top, as the Windows ones do.
fn top() -> Option<f64> {
    let screens = NSScreen::screens(MainThreadMarker::new()?);
    let first = screens.to_vec().into_iter().next()?;
    Some(first.frame().size.height)
}

pub fn show_mini(target: WindowTarget, (w, h): (f32, f32), position: Option<[i32; 2]>) {
    let (Some(window), Some(top), Some(mtm)) = (target.get(), top(), MainThreadMarker::new())
    else {
        return;
    };
    let (w, h) = (f64::from(w), f64::from(h));
    // Where its upper left corner was, if a screen is still there.
    let kept = position.and_then(|[x, y]| {
        let at = NSPoint::new(f64::from(x), top - f64::from(y));
        NSScreen::screens(mtm)
            .to_vec()
            .into_iter()
            .find(|s| holds(s.frame(), at))
            .map(|s| (s.visibleFrame(), at))
    });
    let origin = match kept {
        Some((room, at)) => NSPoint::new(
            at.x.min(room.origin.x + room.size.width - w).max(room.origin.x),
            (at.y - h).min(room.origin.y + room.size.height - h).max(room.origin.y),
        ),
        None => {
            let Some(screen) = NSScreen::mainScreen(mtm) else { return };
            let room = screen.visibleFrame();
            NSPoint::new(
                room.origin.x + (room.size.width - w).max(0.) / 2.,
                room.origin.y + (room.size.height - h).max(0.) / 2.,
            )
        }
    };
    window.setFrame_display(NSRect::new(origin, NSSize::new(w, h)), true);
    window.orderFrontRegardless();
}

/// `fit_window` finds it itself, among AppKit's own screens.
pub fn pointer_display() -> Option<u64> {
    None
}

/// Gives the add dialog's own window (`views::add_window`) this room, all of which is ours to draw
/// in. Coming up, it takes the keys: a link was pressed in another program.
pub fn fit_window(target: WindowTarget, (w, h): (f32, f32), how: super::Grow) {
    use super::Grow;
    let (Some(app), Some(window), Some(mtm)) = (app(), target.get(), MainThreadMarker::new())
    else {
        return;
    };
    let was = window.frame();
    let screens = NSScreen::screens(mtm).to_vec();
    let at: NSPoint = if how == Grow::Open {
        // SAFETY: a class method of NSEvent without arguments.
        unsafe { msg_send![objc2::class!(NSEvent), mouseLocation] }
    } else {
        NSPoint::new(was.origin.x + was.size.width / 2., was.origin.y + was.size.height / 2.)
    };
    let screen = screens.into_iter().find(|s| holds(s.frame(), at));
    let Some(screen) = screen.or_else(|| NSScreen::mainScreen(mtm)) else { return };
    let room = screen.visibleFrame();
    let (w, h) = (f64::from(w), f64::from(h).min(room.size.height));
    let (x, y) = match how {
        Grow::Parked => return,
        Grow::Open => (
            room.origin.x + (room.size.width - w) / 2.,
            room.origin.y + (room.size.height - h) / 2.,
        ),
        Grow::Middle => (
            was.origin.x + (was.size.width - w) / 2.,
            was.origin.y + (was.size.height - h) / 2.,
        ),
        // AppKit counts from the foot up.
        Grow::Foot => (was.origin.x + (was.size.width - w) / 2., was.origin.y),
    };
    let origin = NSPoint::new(
        x.min(room.origin.x + room.size.width - w).max(room.origin.x),
        y.min(room.origin.y + room.size.height - h).max(room.origin.y),
    );
    window.setFrame_display(NSRect::new(origin, NSSize::new(w, h)), true);
    if how == Grow::Open {
        window.makeKeyAndOrderFront(None);
        #[allow(deprecated)] // the new `activate` waits for the other program to give way
        app.activateIgnoringOtherApps(true);
    }
}

fn holds(r: NSRect, p: NSPoint) -> bool {
    p.x >= r.origin.x
        && p.x < r.origin.x + r.size.width
        && p.y > r.origin.y
        && p.y <= r.origin.y + r.size.height
}

/// A Mac's window comes back at the size it had, whatever its green button did.
pub fn maximized(_: &gpui_kit::Window) -> Option<bool> {
    Some(false)
}

/// The window's upper left corner, down from the top of the first screen.
pub fn window_position(window: &gpui_kit::Window) -> Option<[i32; 2]> {
    let frame = window_target(window)?.get()?.frame();
    Some([
        frame.origin.x.round() as i32,
        (top()? - frame.origin.y - frame.size.height).round() as i32,
    ])
}

pub fn start_mini_move(window: &gpui_kit::Window) {
    window.start_window_move();
}

/// macOS rounds them itself.
pub fn round_window_corners(_: WindowTarget) {}

/// The picture comes from the renderer, on the window's own thread (`app::picture`).
pub fn capture_window(_: Option<WindowTarget>, _: &Path) -> anyhow::Result<(u32, u32)> {
    anyhow::bail!("pictures need a build with `--features pictures` on a Mac")
}

pub fn grab_window(_: Option<WindowTarget>) -> anyhow::Result<(u32, u32, Vec<u8>)> {
    anyhow::bail!("films are taken on Windows only")
}

/// «Reduce motion» of macOS (Accessibility → Motion) is off.
pub fn animations_enabled() -> bool {
    !NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
}

/// Not Windows.
pub fn windows_build() -> u32 {
    0
}

pub fn fatal(text: &str) {
    use bolttorrent_services::mac::{Alert, alert};
    eprintln!("{text}");
    alert(Alert::Stop, "BoltTorrent", text, "OK", None);
}

/// A program of a Mac always has the terminal it was started from.
pub fn attach_console() {}

/// An app opened from the Dock knows only the system's own folders; what was installed with
/// Homebrew (Python for the search plugins, a program of the user's) is looked for too.
/// Called first in `main`, before there are threads.
pub fn path_of_a_shell() {
    let path = std::env::var("PATH").unwrap_or_else(|_| "/usr/bin:/bin:/usr/sbin:/sbin".into());
    let mut all: Vec<&str> = path.split(':').collect();
    for more in ["/opt/homebrew/bin", "/usr/local/bin"] {
        if !all.contains(&more) {
            all.push(more);
        }
    }
    // SAFETY: no other thread runs yet.
    unsafe { std::env::set_var("PATH", all.join(":")) };
}

/// What macOS hands over as an URL: a file as its path, a link as it is.
pub fn item_of_url(url: &str) -> Option<String> {
    if !url.starts_with("file:") {
        return Some(url.to_owned());
    }
    let url = NSURL::URLWithString(&NSString::from_str(url))?;
    Some(url.path()?.to_string())
}

/// What macOS itself says in the app (its file panels, the lines it adds to the menus) is in
/// the window's language: at once when called before there is an app object, else from the next
/// start. System Settings → Language & Region → Applications shows the same choice.
pub fn speak(lang: crate::i18n::Lang) {
    if bolttorrent_services::mac::bundle().is_none() {
        return;
    }
    let want = lang.as_str();
    let now = NSLocale::preferredLanguages().firstObject();
    if now.is_some_and(|l| l.to_string().starts_with(want)) {
        return;
    }
    let list = NSArray::from_retained_slice(&[NSString::from_str(want)]);
    // SAFETY: the key holds a list of languages, and this is one.
    unsafe {
        NSUserDefaults::standardUserDefaults()
            .setObject_forKey(Some(&list), &NSString::from_str("AppleLanguages"));
    }
}

/// The name of the disk macOS started from: the entry of /Volumes that leads to the root.
pub fn startup_disk() -> String {
    static NAME: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    NAME.get_or_init(|| {
        std::fs::read_dir("/Volumes")
            .into_iter()
            .flatten()
            .flatten()
            .find(|e| std::fs::read_link(e.path()).is_ok_and(|to| to == Path::new("/")))
            .map_or_else(
                || "Macintosh HD".to_owned(),
                |e| e.file_name().to_string_lossy().into_owned(),
            )
    })
    .clone()
}

/// The user's languages, the most wanted first ("pt-BR", "en-US").
#[cfg_attr(test, allow(dead_code))]
pub fn languages() -> Vec<String> {
    NSLocale::preferredLanguages().to_vec().iter().map(|l| l.to_string()).collect()
}

/// macOS opened the app at login, not the user: it starts with its window closed.
pub fn opened_at_login() -> bool {
    use objc2_foundation::{NSAppleEventDescriptor, NSAppleEventManager};
    /// 'prdt' and 'lgit' of AERegistry.h.
    const PROPERTY: u32 = u32::from_be_bytes(*b"prdt");
    const LOGIN_ITEM: u32 = u32::from_be_bytes(*b"lgit");
    let Some(event) = NSAppleEventManager::sharedAppleEventManager().currentAppleEvent() else {
        return false;
    };
    // SAFETY: the method's own types (an AEKeyword is a u32).
    let about: Option<Retained<NSAppleEventDescriptor>> =
        unsafe { msg_send![&*event, paramDescriptorForKeyword: PROPERTY] };
    about.is_some_and(|d| d.enumCodeValue() == LOGIN_ITEM)
}

/// A menu of this app is open, or something is dragged: AppKit runs its own loop, and what it
/// is drawing from must not be taken away.
pub fn tracking() -> bool {
    use objc2_app_kit::NSEventTrackingRunLoopMode;
    use objc2_foundation::NSRunLoop;
    NSRunLoop::currentRunLoop()
        .currentMode()
        // SAFETY: a constant of AppKit.
        .is_some_and(|m| *m == *unsafe { NSEventTrackingRunLoopMode })
}
