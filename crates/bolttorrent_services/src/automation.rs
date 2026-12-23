//! RSS and speed schedule jobs, completion hooks, pause and resume all, and Windows integration.

use std::{sync::Arc, time::Duration};

use bolttorrent_core::EventKind;

use crate::{ServiceEvent, Services, notify, state::AppState, winint::Assoc};
#[cfg(windows)]
use crate::winint::{self, Root};

pub fn start(state: &Arc<AppState>) {
    let rt = state.rt.clone();
    rt.spawn(crate::rss::run(state.clone()));
    rt.spawn(crate::schedule::run(state.clone()));

    // `rss-changed` to the window, a burst of changes as one event
    let (events, mut rx) = (state.events.clone(), state.rss.changed.subscribe());
    rt.spawn(async move {
        while rx.changed().await.is_ok() {
            tokio::time::sleep(Duration::from_millis(250)).await;
            rx.borrow_and_update();
            let _ = events.send(ServiceEvent::RssChanged);
        }
    });
    notify::sync_sender(state);
    #[cfg(windows)]
    sync_file_icon(state);
    #[cfg(target_os = "linux")]
    follow_the_program(state);
    let st = state.clone();
    // Told by the journal's revision, each event once and none from before the start. Not by the
    // time on them: a clock that was set back would silence everything until it catches up.
    let (mut seen, _) = st.engine.events_since(u64::MAX);
    rt.spawn(async move {
        let mut rx = st.engine.subscribe();
        loop {
            if rx.borrow_and_update().events_rev != seen {
                let (latest, events) = st.engine.events_since(seen);
                seen = latest;
                for e in events.iter().rev() {
                    match e.kind {
                        EventKind::DownloadDone => {
                            tracing::info!(
                                "Download complete: {}",
                                e.name.as_deref().unwrap_or_default()
                            );
                            notify::on_done(&st, e);
                        }
                        EventKind::AdapterLost => notify::on_adapter_lost(&st),
                        _ => crate::alerts::on_event(&st, e),
                    }
                }
            }
            if rx.changed().await.is_err() {
                break;
            }
        }
    });
}

/// Keeps the settings, then changes what lives in Windows only where the user changed it:
/// "start with Windows" and the notification sender's name in the registry.
pub fn apply_settings(
    state: &AppState,
    edit: impl FnOnce(&crate::AppSettings) -> anyhow::Result<crate::AppSettings>,
) -> anyhow::Result<()> {
    let (cur, next) = state.update_settings(edit)?;
    let mut problem = None;
    if !state.background && !cfg!(test) {
        if next.start_with_windows != cur.start_with_windows {
            if let Err(e) = start_with_system(next.start_with_windows) {
                problem = Some(if cfg!(windows) {
                    format!("Could not change \"Start with Windows\": {e}")
                } else if cfg!(target_os = "linux") {
                    format!("Could not change \"Start when you sign in\": {e}")
                } else {
                    format!("Could not change \"Open at login\": {e}")
                });
            }
            state.settings.lock().start_with_windows = starts_with_system();
        }
        let alerts = state.alerts.get();
        if notify::wants_sender(&next, &alerts) != notify::wants_sender(&cur, &alerts) {
            notify::sync_sender(state);
        }
    }
    if next.keep_awake != cur.keep_awake
        || next.behaviour.keep_awake_seeding != cur.behaviour.keep_awake_seeding
        || next.disk_guard != cur.disk_guard
        || next.disk_guard_min_gb != cur.disk_guard_min_gb
    {
        state.power_wake.notify_one();
    }
    let _ = state.events.send(ServiceEvent::AppSettingsChanged);
    state.schedule.wake.notify_one();
    if next.rss_refresh_mins != cur.rss_refresh_mins {
        state.rss.wake.notify_one();
    }
    match problem {
        Some(p) => anyhow::bail!(p),
        None => Ok(()),
    }
}

/// `.torrent` files registered by an older version get the icon they have now.
#[cfg(windows)]
fn sync_file_icon(state: &AppState) {
    if state.background || cfg!(test) {
        return;
    }
    let done = exe().and_then(|exe| Ok(winint::update_file_icon(&Root::user(), &exe)?));
    match done {
        Ok(true) => winint::refresh_shell(),
        Ok(false) => {}
        Err(e) => tracing::warn!("Could not change the icon of .torrent files: {e}"),
    }
}

/// The desktop's files name the program by its path: an AppImage may be somewhere else today. Not
/// for a copy with a data folder of its own (`--config`): the usual one is what is started.
#[cfg(target_os = "linux")]
fn follow_the_program(state: &AppState) {
    if state.background
        || cfg!(test)
        || state.engine.data_dir() != bolttorrent_core::Config::default_dir()
    {
        return;
    }
    if let Err(e) = crate::linux::desktop::follow() {
        tracing::warn!("The menu entry still leads to where BoltTorrent was before: {e:#}");
    }
}

/// Whether the system starts BoltTorrent when the user signs in.
pub(crate) fn starts_with_system() -> bool {
    #[cfg(target_os = "macos")]
    return crate::mac::autostart();
    #[cfg(target_os = "linux")]
    return crate::linux::desktop::autostart();
    #[cfg(windows)]
    winint::autostart(&Root::user())
}

fn start_with_system(on: bool) -> anyhow::Result<()> {
    #[cfg(target_os = "macos")]
    return crate::mac::set_autostart(on);
    #[cfg(target_os = "linux")]
    return crate::linux::desktop::set_autostart(on);
    #[cfg(windows)]
    Ok(winint::set_autostart(&Root::user(), on, &exe()?)?)
}

#[cfg(target_os = "linux")]
use crate::linux::desktop as handlers;
#[cfg(target_os = "macos")]
use crate::mac as handlers;

#[cfg(unix)]
impl Services {
    pub fn associations(&self) -> anyhow::Result<Assoc> {
        Ok(handlers::associations())
    }

    pub fn set_associations(&self, torrent: bool, magnet: bool) -> anyhow::Result<Assoc> {
        if self.state.background || cfg!(test) {
            anyhow::bail!("Not changed in a background check");
        }
        handlers::set_associations(self.state.engine.data_dir(), Assoc { torrent, magnet })
            .map_err(|e| anyhow::anyhow!("Could not change the file associations: {e}"))?;
        tracing::info!("File associations: .torrent {torrent}, magnet {magnet}");
        Ok(handlers::associations())
    }
}

#[cfg(windows)]
impl Services {
    pub fn associations(&self) -> anyhow::Result<Assoc> {
        Ok(winint::associations(&Root::user(), &exe()?))
    }

    pub fn set_associations(&self, torrent: bool, magnet: bool) -> anyhow::Result<Assoc> {
        if self.state.background || cfg!(test) {
            anyhow::bail!("Not changed in a background check");
        }
        let (root, exe) = (Root::user(), exe()?);
        winint::set_associations(&root, &exe, Assoc { torrent, magnet })
            .map_err(|e| anyhow::anyhow!("Could not change the file associations: {e}"))?;
        winint::refresh_shell();
        tracing::info!("File associations: .torrent {torrent}, magnet {magnet}");
        Ok(winint::associations(&root, &exe))
    }
}

#[cfg(windows)]
fn exe() -> anyhow::Result<std::path::PathBuf> {
    std::env::current_exe().map_err(|e| anyhow::anyhow!("Could not find BoltTorrent's own file: {e}"))
}
