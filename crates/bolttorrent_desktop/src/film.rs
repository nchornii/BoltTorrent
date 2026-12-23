//! `--film <dir>`: pictures of the window frame after frame while a little script plays, to
//! check motion off screen (`tools/gpui-film.ps1`). The script is a list of timed acts:
//!
//! ```text
//! --act "600 open settings; 1400 close; 2000 move 300,200; 2100 down 300,200; 2180 up 300,200"
//! ```
//!
//! Times are milliseconds from the moment the window is parked. Pointer acts are in the
//! window's logical pixels and go through `Window::dispatch_event`, as if a real pointer had
//! done it, so hovers, presses, menus and drags work; keys go through `dispatch_keystroke`.
//! `--slow <x>` stretches the window's own animations so the frames come closer together.

use std::path::PathBuf;

use gpui_kit::{
    App, Entity, ExternalPaths, FileDropEvent, KeyUpEvent, Keystroke, Modifiers, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, PlatformInput, ScrollDelta, ScrollEvent,
    ScrollSource, TouchPhase, Window, point, px,
};

use crate::{api::Kind, model::AppModel};

#[derive(Debug, Clone, PartialEq)]
pub enum Act {
    /// What `--open` takes (settings, gate, remove, details, palette, …).
    Open(String),
    /// Esc: the top dialog, menu or panel closes.
    Close,
    Mode(Kind),
    Stats,
    /// What «Update and restart» does; before a version is here, what «Check» does.
    Update,
    /// What «Move to Applications» does (a Mac, from the disk image).
    ToApplications,
    /// What `--toast` takes.
    Toast(String),
    Move(f32, f32),
    /// The pointer moves with the left button down: after `down` it drags what is under it.
    Pull(f32, f32),
    Down(f32, f32),
    Up(f32, f32),
    /// Down and up at once.
    Click(f32, f32),
    /// A right click (down and up of the right button).
    Menu(f32, f32),
    /// A keystroke in GPUI's words: `ctrl-p`, `escape`, `down`.
    Key(String),
    /// Text typed into what has the focus, a key a character: `type ubuntu 24`.
    Type(String),
    /// Files brought over the window from outside, as Explorer does it: `drag <path> x,y`. The
    /// path need not exist (a folder is told from a file only if it does).
    /// Several with `|` between them.
    Drag(Vec<PathBuf>, f32, f32),
    /// They move on: `dragto x,y`.
    DragTo(f32, f32),
    /// They are let go there: `drop x,y`.
    Drop(f32, f32),
    /// They leave the window.
    DragOut,
    /// Mouse wheel notches over a point: `wheel 300,400 -3` is one notch down at three lines
    /// a notch (Windows' default), as the platform reports it.
    Wheel(f32, f32, f32),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Film {
    pub dir: PathBuf,
    /// Frames are taken from `from` to `to` ms.
    pub from: u64,
    pub to: u64,
    pub acts: Vec<(u64, Act)>,
}

/// `Keystroke::parse` wants a `'static` str; a film has a handful of keys.
fn leak(s: &str) -> &'static str {
    Box::leak(s.to_owned().into_boxed_str())
}

fn xy(s: &str) -> Result<(f32, f32), String> {
    let (x, y) = s
        .split_once(',')
        .ok_or_else(|| format!("«{s}»: a point is x,y"))?;
    let x = x
        .trim()
        .parse()
        .map_err(|_| format!("«{s}»: x is not a number"))?;
    let y = y
        .trim()
        .parse()
        .map_err(|_| format!("«{s}»: y is not a number"))?;
    Ok((x, y))
}

/// `"600 open settings; 1400 close"` → the acts in time order.
pub fn parse_acts(s: &str) -> Result<Vec<(u64, Act)>, String> {
    let mut out = Vec::new();
    for part in s.split(';').map(str::trim).filter(|p| !p.is_empty()) {
        let mut words = part.split_whitespace();
        let at: u64 = words
            .next()
            .and_then(|w| w.parse().ok())
            .ok_or_else(|| format!("«{part}»: an act starts with its time in ms"))?;
        let verb = words
            .next()
            .ok_or_else(|| format!("«{part}»: what to do?"))?;
        let rest: Vec<&str> = words.collect();
        let arg = rest.join(" ");
        let act = match verb {
            "open" => Act::Open(arg),
            "close" | "esc" => Act::Close,
            "air" => Act::Mode(Kind::Air),
            "intake" => Act::Mode(Kind::Intake),
            "stats" => Act::Stats,
            "update" => Act::Update,
            "applications" => Act::ToApplications,
            "toast" => Act::Toast(arg),
            "move" => {
                let (x, y) = xy(&arg)?;
                Act::Move(x, y)
            }
            "pull" => {
                let (x, y) = xy(&arg)?;
                Act::Pull(x, y)
            }
            "down" => {
                let (x, y) = xy(&arg)?;
                Act::Down(x, y)
            }
            "up" => {
                let (x, y) = xy(&arg)?;
                Act::Up(x, y)
            }
            "click" => {
                let (x, y) = xy(&arg)?;
                Act::Click(x, y)
            }
            "menu" => {
                let (x, y) = xy(&arg)?;
                Act::Menu(x, y)
            }
            "drag" => {
                let (path, at) = arg
                    .rsplit_once(' ')
                    .ok_or_else(|| format!("«{part}»: drag <path> x,y"))?;
                let (x, y) = xy(at)?;
                Act::Drag(path.split('|').map(PathBuf::from).collect(), x, y)
            }
            "dragto" => {
                let (x, y) = xy(&arg)?;
                Act::DragTo(x, y)
            }
            "drop" => {
                let (x, y) = xy(&arg)?;
                Act::Drop(x, y)
            }
            "dragout" => Act::DragOut,
            "wheel" => {
                let (at, lines) = arg
                    .rsplit_once(' ')
                    .ok_or_else(|| format!("«{part}»: wheel x,y lines"))?;
                let (x, y) = xy(at)?;
                let lines = lines
                    .trim()
                    .parse()
                    .map_err(|_| format!("«{part}»: lines is not a number"))?;
                Act::Wheel(x, y, lines)
            }
            "key" => {
                if Keystroke::parse(leak(&arg)).is_err() {
                    return Err(format!("«{arg}» is not a keystroke"));
                }
                Act::Key(arg)
            }
            "type" if !arg.is_empty() => Act::Type(arg),
            _ => {
                return Err(format!(
                    "«{verb}»: acts are open, close, air, intake, stats, update, applications, toast, move, pull, down, up, \
                     click, menu, key, type, wheel, drag, dragto, drop, dragout"
                ));
            }
        };
        out.push((at, act));
    }
    out.sort_by_key(|(at, _)| *at);
    Ok(out)
}

/// `"200-1800"` → (200, 1800).
pub fn parse_span(s: &str) -> Result<(u64, u64), String> {
    let (a, b) = s
        .split_once('-')
        .ok_or_else(|| "a span is <from>-<to> in ms".to_owned())?;
    let a: u64 = a
        .trim()
        .parse()
        .map_err(|_| "from is not a number".to_owned())?;
    let b: u64 = b
        .trim()
        .parse()
        .map_err(|_| "to is not a number".to_owned())?;
    if b <= a {
        return Err("the span ends before it starts".into());
    }
    Ok((a, b))
}

fn pointer(window: &mut Window, cx: &mut App, e: PlatformInput) {
    window.dispatch_event(e, cx);
    window.refresh();
}

/// Plays one act on the window and its model.
pub fn perform(act: &Act, model: &Entity<AppModel>, window: &mut Window, cx: &mut App) {
    let at = |x: f32, y: f32| point(px(x), px(y));
    let m = Modifiers::default();
    match act {
        Act::Open(what) => model.update(cx, |m, cx| m.film_open(what, cx)),
        Act::Close => model.update(cx, |m, cx| m.escape(cx)),
        Act::Mode(kind) => model.update(cx, |m, cx| m.set_mode(*kind, cx)),
        Act::Stats => model.update(cx, |m, cx| m.open_stats(cx)),
        Act::Update => model.update(cx, |m, cx| {
            if m.update.phase == crate::api::UpdatePhase::Ready {
                m.install_update(cx)
            } else {
                m.check_update(cx)
            }
        }),
        Act::ToApplications => model.update(cx, |m, cx| {
            let moved = m.backend().move_to_applications();
            cx.spawn(async move |_, cx: &mut gpui_kit::AsyncApp| match moved.await {
                Ok(()) => cx.update(|cx| cx.quit()),
                Err(e) => eprintln!("not moved: {e:#}"),
            })
            .detach();
        }),
        Act::Toast(which) => model.update(cx, |m, cx| m.film_toast(which, cx)),
        Act::Move(x, y) | Act::Pull(x, y) => pointer(
            window,
            cx,
            PlatformInput::MouseMove(MouseMoveEvent {
                position: at(*x, *y),
                pressed_button: matches!(act, Act::Pull(..)).then_some(MouseButton::Left),
                modifiers: m,
            }),
        ),
        Act::Down(x, y) => pointer(
            window,
            cx,
            PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position: at(*x, *y),
                modifiers: m,
                click_count: 1,
                first_mouse: false,
            }),
        ),
        Act::Up(x, y) => pointer(
            window,
            cx,
            PlatformInput::MouseUp(MouseUpEvent {
                button: MouseButton::Left,
                position: at(*x, *y),
                modifiers: m,
                click_count: 1,
            }),
        ),
        Act::Click(x, y) | Act::Menu(x, y) => {
            let button = if matches!(act, Act::Menu(..)) {
                MouseButton::Right
            } else {
                MouseButton::Left
            };
            pointer(
                window,
                cx,
                PlatformInput::MouseMove(MouseMoveEvent {
                    position: at(*x, *y),
                    pressed_button: None,
                    modifiers: m,
                }),
            );
            pointer(
                window,
                cx,
                PlatformInput::MouseDown(MouseDownEvent {
                    button,
                    position: at(*x, *y),
                    modifiers: m,
                    click_count: 1,
                    first_mouse: false,
                }),
            );
            pointer(
                window,
                cx,
                PlatformInput::MouseUp(MouseUpEvent {
                    button,
                    position: at(*x, *y),
                    modifiers: m,
                    click_count: 1,
                }),
            );
        }
        Act::Drag(paths, x, y) => pointer(
            window,
            cx,
            PlatformInput::FileDrop(FileDropEvent::Entered {
                position: at(*x, *y),
                paths: ExternalPaths(paths.iter().cloned().collect()),
            }),
        ),
        Act::DragTo(x, y) => pointer(
            window,
            cx,
            PlatformInput::FileDrop(FileDropEvent::Pending {
                position: at(*x, *y),
            }),
        ),
        Act::Drop(x, y) => pointer(
            window,
            cx,
            PlatformInput::FileDrop(FileDropEvent::Submit {
                position: at(*x, *y),
            }),
        ),
        Act::DragOut => pointer(window, cx, PlatformInput::FileDrop(FileDropEvent::Exited)),
        Act::Key(k) => {
            if let Ok(k) = Keystroke::parse(leak(k)) {
                window.dispatch_keystroke(k.clone(), cx);
                // A focused control is pressed, and Tab scrolls, as the key comes up.
                let up = KeyUpEvent { keystroke: k };
                window.dispatch_event(PlatformInput::KeyUp(up), cx);
                window.refresh();
            }
        }
        Act::Type(text) => {
            for c in text.chars() {
                let key = if c == ' ' {
                    "space".to_owned()
                } else {
                    c.to_lowercase().to_string()
                };
                let k = Keystroke {
                    modifiers: Modifiers {
                        shift: c.is_uppercase(),
                        ..Modifiers::default()
                    },
                    key,
                    key_char: Some(c.to_string()),
                };
                window.dispatch_keystroke(k, cx);
            }
            window.refresh();
        }
        Act::Wheel(x, y, lines) => {
            pointer(
                window,
                cx,
                PlatformInput::MouseMove(MouseMoveEvent {
                    position: at(*x, *y),
                    pressed_button: None,
                    modifiers: m,
                }),
            );
            pointer(
                window,
                cx,
                PlatformInput::Scroll(ScrollEvent {
                    position: at(*x, *y),
                    delta: ScrollDelta::Lines(point(0., *lines)),
                    modifiers: m,
                    touch_phase: TouchPhase::Moved,
                    source: ScrollSource::Pointer,
                }),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn acts_read_in_time_order() {
        let a = parse_acts(
            "1400 close; 600 open settings ;2000 click 300, 200; 2100 key ctrl-p; 2200 wheel 300,400 -3",
        )
        .unwrap();
        assert_eq!(
            a,
            vec![
                (600, Act::Open("settings".into())),
                (1400, Act::Close),
                (2000, Act::Click(300., 200.)),
                (2100, Act::Key("ctrl-p".into())),
                (2200, Act::Wheel(300., 400., -3.)),
            ]
        );
        assert!(parse_acts("10 wheel 300,400").is_err());
        assert_eq!(
            parse_acts("10 drag D:\\My files 300,200; 20 dragto 900,300; 30 drop 900,300").unwrap(),
            vec![
                (10, Act::Drag(vec!["D:\\My files".into()], 300., 200.)),
                (20, Act::DragTo(900., 300.)),
                (30, Act::Drop(900., 300.)),
            ]
        );
        assert!(parse_acts("10 drag 300,200").is_err());
        assert!(parse_acts("soon close").is_err());
        assert!(parse_acts("10 fly").is_err());
        assert!(parse_acts("10 move 3").is_err());
        assert_eq!(
            parse_acts("10 type ubuntu 24.04").unwrap(),
            vec![(10, Act::Type("ubuntu 24.04".into()))]
        );
        assert!(parse_acts("10 type").is_err());
    }

    #[test]
    fn spans_read() {
        assert_eq!(parse_span("200-1800"), Ok((200, 1800)));
        assert!(parse_span("1800-200").is_err());
        assert!(parse_span("x").is_err());
    }
}
