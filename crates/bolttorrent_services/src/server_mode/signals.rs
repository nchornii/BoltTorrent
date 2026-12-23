//! Every way the system asks a program without a window to end.

use tokio::sync::mpsc::UnboundedSender;

/// Why the server stops.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stop {
    /// The Web UI's Shutdown, `--do quit`, the installer: as long as saving takes.
    Asked,
    /// Ctrl+C, Ctrl+Break. A second one while it is stopping makes it hurry.
    Signal,
    /// The console is closed, the user signs out, the computer shuts down, SIGTERM (`docker stop`,
    /// `systemctl stop`): whoever asks waits some seconds and then ends the program.
    System,
}

/// Sends a `Stop` to `tx` whenever the system asks. Called on the runtime.
pub fn listen(tx: &UnboundedSender<Stop>) {
    #[cfg(windows)]
    {
        use tokio::signal::windows;
        macro_rules! on {
            ($make:expr, $stop:expr) => {
                match $make {
                    Ok(mut s) => {
                        let tx = tx.clone();
                        // The receiver stays: with none, Windows ends the process at the next one.
                        tokio::spawn(async move {
                            while s.recv().await.is_some() {
                                let _ = tx.send($stop);
                            }
                        });
                    }
                    Err(e) => tracing::warn!("Could not listen to {}: {e}", stringify!($make)),
                }
            };
        }
        on!(windows::ctrl_c(), Stop::Signal);
        on!(windows::ctrl_break(), Stop::Signal);
        on!(windows::ctrl_close(), Stop::System);
        // A program that has user32.dll loaded gets neither: `session` hears of the end there.
        on!(windows::ctrl_logoff(), Stop::System);
        on!(windows::ctrl_shutdown(), Stop::System);
        if !session::is_service() {
            session::watch(tx.clone());
        }
    }
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        for (kind, stop) in [
            (SignalKind::interrupt(), Stop::Signal),
            (SignalKind::terminate(), Stop::System),
            (SignalKind::hangup(), Stop::System),
        ] {
            match signal(kind) {
                Ok(mut s) => {
                    let tx = tx.clone();
                    tokio::spawn(async move {
                        while s.recv().await.is_some() {
                            let _ = tx.send(stop);
                        }
                    });
                }
                Err(e) => tracing::warn!("Could not listen to {kind:?}: {e}"),
            }
        }
    }
}

/// The end of the user's session, which Windows tells to windows only: one that is never shown.
#[cfg(windows)]
mod session {
    use std::{cell::OnceCell, time::Duration};

    use tokio::sync::mpsc::UnboundedSender;
    use windows_sys::Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        System::{
            LibraryLoader::GetModuleHandleW, RemoteDesktop::ProcessIdToSessionId,
            Threading::GetCurrentProcessId,
        },
        UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, MSG, RegisterClassW,
            WM_ENDSESSION, WM_QUERYENDSESSION, WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
            WS_OVERLAPPED,
        },
    };

    use super::Stop;

    thread_local! {
        /// Of the window's own thread, where `on_message` runs.
        static TELL: OnceCell<UnboundedSender<Stop>> = const { OnceCell::new() };
    }

    /// Started in the session of the services (a task that runs whether anybody is signed in or
    /// not): there are no windows there, and the console events come.
    pub fn is_service() -> bool {
        let mut session = 1;
        // SAFETY: `session` is a live u32.
        unsafe { ProcessIdToSessionId(GetCurrentProcessId(), &mut session) != 0 && session == 0 }
    }

    unsafe extern "system" fn on_message(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        match msg {
            WM_QUERYENDSESSION => 1,
            WM_ENDSESSION if w != 0 => {
                TELL.with(|t| t.get().map(|tx| tx.send(Stop::System)));
                // Windows ends the process once this returns. It ends by itself, sooner.
                std::thread::sleep(Duration::from_secs(10));
                0
            }
            // SAFETY: the arguments are those Windows called with.
            _ => unsafe { DefWindowProcW(hwnd, msg, w, l) },
        }
    }

    /// Its window, once it is there; None when Windows made none.
    pub fn watch(tx: UnboundedSender<Stop>) -> Option<usize> {
        let (made, window) = std::sync::mpsc::channel();
        std::thread::Builder::new()
            .name("bolttorrent-session".into())
            .spawn(move || {
                TELL.with(|t| t.set(tx)).ok();
                let class: Vec<u16> = "BoltTorrentServer\0".encode_utf16().collect();
                // SAFETY: the class name lives as long as this thread, the window procedure is a
                // function of this program, and the window belongs to this thread's loop.
                unsafe {
                    let instance = GetModuleHandleW(std::ptr::null());
                    let mut wc: WNDCLASSW = std::mem::zeroed();
                    wc.lpfnWndProc = Some(on_message);
                    wc.hInstance = instance;
                    wc.lpszClassName = class.as_ptr();
                    RegisterClassW(&wc);
                    let hwnd = CreateWindowExW(
                        WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                        class.as_ptr(),
                        class.as_ptr(),
                        WS_OVERLAPPED,
                        0,
                        0,
                        0,
                        0,
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                        instance,
                        std::ptr::null(),
                    );
                    if hwnd.is_null() {
                        tracing::warn!(
                            "Could not watch for the end of the Windows session: {}",
                            std::io::Error::last_os_error()
                        );
                        return;
                    }
                    let _ = made.send(hwnd as usize);
                    let mut msg: MSG = std::mem::zeroed();
                    while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                        DispatchMessageW(&msg);
                    }
                }
            })
            .ok()?;
        window.recv().ok()
    }

    #[cfg(test)]
    mod tests {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            IsWindowVisible, SendMessageW, SendNotifyMessageW,
        };

        use super::*;

        #[tokio::test]
        async fn the_end_of_the_session_stops_the_server() {
            let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
            let hwnd = watch(tx).expect("a window") as HWND;
            // SAFETY: the window lives on the thread of `watch`.
            unsafe {
                assert_eq!(IsWindowVisible(hwnd), 0, "never shown");
                assert_eq!(SendMessageW(hwnd, WM_QUERYENDSESSION, 0, 0), 1, "it may end");
                SendMessageW(hwnd, WM_ENDSESSION, 0, 0);
                assert!(rx.try_recv().is_err(), "another program refused: the session goes on");
                SendNotifyMessageW(hwnd, WM_ENDSESSION, 1, 0);
            }
            let stop = tokio::time::timeout(Duration::from_secs(10), rx.recv()).await;
            assert_eq!(stop.unwrap(), Some(Stop::System));
        }
    }
}
