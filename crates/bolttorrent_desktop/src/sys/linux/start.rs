//! What has to be right on a Linux computer before GPUI starts. It ends the program with a panic
//! when it reaches no desktop, and takes the first way to draw it finds, also one that draws nothing.

use std::{
    ffi::OsString,
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
    sync::{
        OnceLock,
        atomic::{AtomicBool, Ordering},
    },
};

use crate::i18n::{L, Lf};

type Vars<'a> = &'a dyn Fn(&str) -> Option<OsString>;

/// What `prepare` found: None, there is a desktop.
static NO_DESKTOP: OnceLock<Option<NoDesktop>> = OnceLock::new();
/// A window has been opened: from here on a panic is a mistake of ours, not of the start.
static OPENED: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Debug, PartialEq)]
enum NoDesktop {
    /// Neither of the two variables names one.
    Unnamed,
    /// It is named, and does not answer: the name and what was said.
    Silent(String, String),
}

/// Called first in `main`, before there are threads: it writes into the environment, the only place
/// GPUI asks. `offscreen`: the window is laid out and drawn nowhere, no desktop is needed.
pub fn prepare(offscreen: bool) {
    let mut found = None;
    if offscreen {
        // SAFETY: no other thread runs yet.
        unsafe { std::env::set_var("GPUI_HEADLESS", "1") };
    } else {
        let var = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty());
        match desktop(&var) {
            Ok(Desktop::Wayland) => {}
            Ok(Desktop::X11 { instead }) => {
                if instead {
                    // SAFETY: as above.
                    unsafe { std::env::remove_var("WAYLAND_DISPLAY") };
                }
                if let Some(drivers) = drivers_that_draw(&var, &driver_folders(&var)) {
                    bolttorrent_services::linux::only_for_us("VK_ICD_FILENAMES");
                    // SAFETY: as above.
                    unsafe { std::env::set_var("VK_ICD_FILENAMES", drivers) };
                }
            }
            Err(none) => found = Some(none),
        }
        say_what_stops_the_start();
    }
    let _ = NO_DESKTOP.set(found);
}

/// Says in plain words that there is no desktop to show a window on.
pub fn need_a_desktop() -> anyhow::Result<()> {
    match NO_DESKTOP.get().cloned().flatten() {
        None => Ok(()),
        Some(none) => Err(anyhow::Error::msg(in_words(&none))),
    }
}

fn in_words(none: &NoDesktop) -> String {
    match none {
        NoDesktop::Unnamed => L(
            "BoltTorrent needs a desktop to open its window on, and there is none here: neither WAYLAND_DISPLAY nor DISPLAY is set. Start it from a desktop.",
            "BoltTorrent нужен рабочий стол, чтобы открыть окно, а здесь его нет: не заданы ни WAYLAND_DISPLAY, ни DISPLAY. Запустите его с рабочего стола.",
        )
        .to_owned(),
        NoDesktop::Silent(name, why) => Lf!(
            "The desktop «{name}» does not answer, so BoltTorrent can't open its window: {why}",
            "Рабочий стол «{name}» не отвечает, поэтому BoltTorrent не может открыть окно: {why}"
        ),
    }
}

/// The window is there.
pub fn opened() {
    OPENED.store(true, Ordering::Relaxed);
}

/// What is said when the window does not open: `why` is GPUI's.
pub fn no_window(why: &str) -> String {
    let drawing = ["adapter", "surface", "GPU", "Vulkan"].iter().any(|w| why.contains(w));
    if drawing {
        Lf!(
            "BoltTorrent can't draw its window: this computer has neither Vulkan nor OpenGL that works. Install the graphics driver; most systems call the packages mesa-vulkan-drivers and libegl1 or mesa-libEGL. ({why})",
            "BoltTorrent не может нарисовать окно: на этом компьютере не работают ни Vulkan, ни OpenGL. Установите драйвер видеокарты, пакеты чаще всего называются mesa-vulkan-drivers и libegl1 или mesa-libEGL. ({why})"
        )
    } else {
        Lf!("BoltTorrent couldn't open its window: {why}", "BoltTorrent не смог открыть окно: {why}")
    }
}

/// GPUI panics where it cannot start; whoever clicked an icon would see nothing at all.
fn say_what_stops_the_start() {
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        before(panic);
        let start = std::thread::current().name() == Some("main") && !OPENED.swap(true, Ordering::Relaxed);
        if start {
            let said = panic.payload_as_str().unwrap_or("?");
            let text = no_window(said);
            // Nothing else can open a window there either: the terminal is all there is.
            if said.contains("failed to connect") {
                eprintln!("{text}");
            } else {
                super::fatal(&text);
            }
        }
    }));
}

#[derive(Debug, PartialEq)]
enum Desktop {
    Wayland,
    /// `instead`: Wayland is named and does not answer.
    X11 { instead: bool },
}

/// Where GPUI would open the window: Wayland where it is named, then X11.
fn desktop(var: Vars) -> Result<Desktop, NoDesktop> {
    let x11 = var("DISPLAY").is_some();
    // A connection that whoever started us has already made.
    if var("WAYLAND_SOCKET").is_some() {
        return Ok(Desktop::Wayland);
    }
    let Some(name) = var("WAYLAND_DISPLAY") else {
        return if x11 { Ok(Desktop::X11 { instead: false }) } else { Err(NoDesktop::Unnamed) };
    };
    let socket = var("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_default().join(&name);
    match UnixStream::connect(&socket) {
        Ok(_) => Ok(Desktop::Wayland),
        Err(_) if x11 => Ok(Desktop::X11 { instead: true }),
        Err(e) => Err(NoDesktop::Silent(name.to_string_lossy().into_owned(), e.to_string())),
    }
}

/// Vulkan for a computer without a graphics card (Mesa's lavapipe) leaves our window black on X11
/// up to Mesa 23: it sends the picture as one of 24 bits into a window of 32. GPUI takes it all the
/// same, before OpenGL, which is right in every Mesa. Seen: black with 22.3 (Debian 12) and 23.2
/// (Ubuntu 22.04), right with 25.0, 25.2 and 26.1. On Wayland it draws well.
///
/// So the list of drivers is given to Vulkan's loader without that one. None: nothing has to change.
fn drivers_that_draw(var: Vars, folders: &[PathBuf]) -> Option<OsString> {
    // Somebody has chosen already.
    let chosen = ["VK_ICD_FILENAMES", "VK_DRIVER_FILES", "VK_ADD_DRIVER_FILES", "VK_LOADER_DRIVERS_SELECT", "VK_LOADER_DRIVERS_DISABLE"];
    if chosen.iter().any(|name| var(name).is_some()) {
        return None;
    }
    let mut old = false;
    let mut others = Vec::new();
    for folder in folders {
        let Ok(files) = std::fs::read_dir(folder) else { continue };
        let mut files: Vec<PathBuf> = files.flatten().map(|f| f.path()).collect();
        files.retain(|f| f.extension().is_some_and(|e| e == "json"));
        files.sort();
        for file in files {
            if is_old_lavapipe(&file) {
                old = true;
            } else {
                others.push(file);
            }
        }
    }
    if !old {
        return None;
    }
    // An empty list would mean «look for them yourself».
    if others.is_empty() {
        return Some("/dev/null".into());
    }
    std::env::join_paths(others).ok()
}

fn is_old_lavapipe(manifest: &Path) -> bool {
    /// The third number of the version of Vulkan that Mesa 25.0 was written for.
    const MESA_25: u32 = 305;
    let named = manifest.file_name().is_some_and(|n| n.to_string_lossy().starts_with("lvp_icd"));
    let version = || -> Option<u32> {
        let text = std::fs::read_to_string(manifest).ok()?;
        let json: serde_json::Value = serde_json::from_str(&text).ok()?;
        json["ICD"]["api_version"].as_str()?.split('.').nth(2)?.parse().ok()
    };
    named && version().is_some_and(|v| v < MESA_25)
}

/// Where the loader looks for drivers, in its order.
fn driver_folders(var: Vars) -> Vec<PathBuf> {
    let home = var("HOME").map(PathBuf::from).unwrap_or_default();
    let one = |name: &str, or: &str| vec![var(name).map_or_else(|| home.join(or), PathBuf::from)];
    let list = |name: &str, or: &str| -> Vec<PathBuf> {
        std::env::split_paths(&var(name).unwrap_or_else(|| or.into())).collect()
    };
    let mut all = one("XDG_CONFIG_HOME", ".config");
    all.extend(list("XDG_CONFIG_DIRS", "/etc/xdg"));
    all.push("/etc".into());
    all.extend(one("XDG_DATA_HOME", ".local/share"));
    all.extend(list("XDG_DATA_DIRS", "/usr/local/share:/usr/share"));
    let mut seen = std::collections::HashSet::new();
    all.retain(|d| d.is_absolute() && seen.insert(d.clone()));
    all.into_iter().map(|d| d.join("vulkan/icd.d")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder of the test's own, gone with it.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Folder {
            let dir = std::env::temp_dir().join(format!("bolttorrent-start-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Folder(dir)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn vars<'a>(set: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<OsString> + 'a {
        move |name| set.iter().find(|(n, _)| *n == name).map(|(_, v)| (*v).into())
    }

    #[test]
    fn the_desktop_that_answers_is_taken() {
        let dir = Folder::new("desktop");
        let run = dir.0.to_str().unwrap();
        let _there = std::os::unix::net::UnixListener::bind(dir.0.join("wayland-1")).unwrap();
        let on = |set: &[(&str, &str)]| desktop(&vars(set));
        assert_eq!(on(&[("HOME", "/root")]), Err(NoDesktop::Unnamed));
        assert_eq!(on(&[("DISPLAY", ":0")]), Ok(Desktop::X11 { instead: false }));
        let one = ("XDG_RUNTIME_DIR", run);
        assert_eq!(on(&[one, ("WAYLAND_DISPLAY", "wayland-1"), ("DISPLAY", ":0")]), Ok(Desktop::Wayland));
        // Left over from a session that has ended.
        let gone = ("WAYLAND_DISPLAY", "wayland-9");
        assert_eq!(on(&[one, gone, ("DISPLAY", ":0")]), Ok(Desktop::X11 { instead: true }));
        let Err(silent) = on(&[one, gone]) else { panic!("nobody is there") };
        let said = in_words(&silent);
        assert!(said.contains("wayland-9") && said.contains("No such file"), "{said}");
    }

    #[test]
    fn only_the_old_vulkan_without_a_graphics_card_is_left_out() {
        let dir = Folder::new("drivers");
        let (etc, usr) = (dir.0.join("etc"), dir.0.join("usr"));
        let put = |at: &Path, name: &str, version: &str| {
            std::fs::create_dir_all(at).unwrap();
            let text = format!(r#"{{"ICD": {{"api_version": "{version}", "library_path": "x.so"}}, "file_format_version": "1.0.0"}}"#);
            std::fs::write(at.join(name), text).unwrap();
        };
        let folders = [etc.clone(), dir.0.join("not there"), usr.clone()];
        let take = |set: &[(&str, &str)]| drivers_that_draw(&vars(set), &folders);
        // Mesa 25.2, as on Ubuntu 24.04.
        put(&usr, "lvp_icd.json", "1.4.318");
        put(&usr, "radeon_icd.json", "1.4.318");
        assert_eq!(take(&[]), None);
        // Debian 12, with NVIDIA's own driver.
        put(&usr, "lvp_icd.json", "1.1.230");
        put(&etc, "nvidia_icd.json", "1.3.242");
        let want = std::env::join_paths([etc.join("nvidia_icd.json"), usr.join("radeon_icd.json")]).unwrap();
        assert_eq!(take(&[]), Some(want));
        assert_eq!(take(&[("VK_DRIVER_FILES", "/x.json")]), None, "somebody has chosen");
        std::fs::remove_file(etc.join("nvidia_icd.json")).unwrap();
        std::fs::remove_file(usr.join("radeon_icd.json")).unwrap();
        assert_eq!(take(&[]), Some("/dev/null".into()));
    }

    #[test]
    fn the_folders_are_the_loaders() {
        let all = driver_folders(&vars(&[("HOME", "/home/ann"), ("XDG_DATA_DIRS", "/usr/share:/usr/share:/opt/x")]));
        let want = ["/home/ann/.config", "/etc/xdg", "/etc", "/home/ann/.local/share", "/usr/share", "/opt/x"];
        assert_eq!(all, want.map(|d| Path::new(d).join("vulkan/icd.d")));
    }
}
