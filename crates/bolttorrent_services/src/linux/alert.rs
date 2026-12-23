//! A message before there is a window, or when there can be none. Linux has no message box of its
//! own: the desktop's small tools show one (zenity with GNOME, kdialog with KDE), and where there
//! is none a notification does, or the old xmessage of X11.

use std::{
    process::{Command, Stdio},
    sync::{Arc, mpsc},
    time::Duration,
};

use parking_lot::Mutex;

use super::toast::{self, Toast};

/// How an [`alert`] looks.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Alert {
    Stop,
    Caution,
}

/// Says something and waits for the answer: true when the user pressed `other` rather than `ok`.
/// None: there is no desktop to say it on, or nobody answered.
pub fn alert(kind: Alert, title: &str, text: &str, ok: &str, other: Option<&str>) -> Option<bool> {
    let is_set = |name| std::env::var_os(name).is_some_and(|v| !v.is_empty());
    if !is_set("DISPLAY") && !is_set("WAYLAND_DISPLAY") {
        return None;
    }
    for (program, args) in [
        ("zenity", zenity(kind, title, text, ok, other)),
        ("kdialog", kdialog(kind, title, text, ok, other)),
    ] {
        let mut cmd = Command::new(program);
        cmd.args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        let Ok(Some(end)) = super::start_and_see(cmd, Duration::from_secs(24 * 3600)) else {
            continue;
        };
        // 0: the button that does something; 1: the other one, or closed. Anything else: it could
        // not show a window.
        match end.code() {
            Some(0) => return Some(other.is_some()),
            Some(1) => return Some(false),
            _ => {}
        }
    }
    let toast = by_toast(title, text, ok, other);
    if toast.is_some() || other.is_some() {
        return toast;
    }
    let mut cmd = Command::new("xmessage");
    cmd.args(["-center", "-buttons", &format!("{ok}:0"), text]);
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    let end = super::start_and_see(cmd, Duration::from_secs(24 * 3600)).ok()??;
    // 1: closed by its corner.
    matches!(end.code(), Some(0 | 1)).then_some(false)
}

fn zenity(kind: Alert, title: &str, text: &str, ok: &str, other: Option<&str>) -> Vec<String> {
    let mut args = match (kind, other) {
        (_, Some(other)) => {
            vec!["--question".into(), "--default-cancel".into(), format!("--ok-label={other}"), format!("--cancel-label={ok}")]
        }
        (Alert::Stop, None) => vec!["--error".into(), format!("--ok-label={ok}")],
        (Alert::Caution, None) => vec!["--warning".into(), format!("--ok-label={ok}")],
    };
    args.extend(["--no-markup".into(), "--width=460".into(), format!("--title={title}"), format!("--text={text}")]);
    args
}

fn kdialog(kind: Alert, title: &str, text: &str, ok: &str, other: Option<&str>) -> Vec<String> {
    let mut args = vec!["--title".to_owned(), title.to_owned()];
    match other {
        Some(other) => args.extend(
            ["--yes-label", other, "--no-label", ok, "--warningyesno", text].map(str::to_owned),
        ),
        None => {
            let how = if kind == Alert::Stop { "--error" } else { "--sorry" };
            args.extend(["--ok-label", ok, how, text].map(str::to_owned));
        }
    }
    args
}

fn by_toast(title: &str, text: &str, ok: &str, other: Option<&str>) -> Option<bool> {
    let toast = Toast::new("").title(title).text1(text).duration(toast::Duration::Long);
    let Some(other) = other else {
        return toast.show().ok().map(|()| false);
    };
    let (tx, rx) = mpsc::channel();
    let tx = Arc::new(Mutex::new(tx));
    toast
        .add_button(other, "other")
        .add_button(ok, "ok")
        .on_activated(move |id| {
            if let Some(id) = id {
                let _ = tx.lock().send(id == "other");
            }
            Ok(())
        })
        .show()
        .ok()?;
    rx.recv_timeout(Duration::from_secs(120)).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_button_that_changes_something_is_never_the_one_of_return() {
        let z = zenity(Alert::Caution, "T", "<b> & x", "Leave it", Some("Recover"));
        assert!(z.contains(&"--default-cancel".into()) && z.contains(&"--no-markup".into()), "{z:?}");
        assert!(z.contains(&"--ok-label=Recover".into()) && z.contains(&"--text=<b> & x".into()));
        let k = kdialog(Alert::Caution, "T", "x", "Leave it", Some("Recover"));
        assert_eq!(k[2..6], ["--yes-label", "Recover", "--no-label", "Leave it"]);
        assert!(zenity(Alert::Stop, "T", "x", "OK", None).contains(&"--error".into()));
    }
}
