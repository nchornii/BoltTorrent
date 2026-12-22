//! The server's end of the windows in browsers: answers their calls and tells each the news.

use std::{
    collections::HashMap,
    sync::Arc,
    time::{Duration, Instant},
};

use bolttorrent_services::Services;
use parking_lot::Mutex;
use tokio::{runtime::Handle, sync::Notify};

use super::{
    live::{Ask, LiveBackend},
    wire::{self, Ear, News, Now, SnapshotStep},
    *,
};

/// A question for news is answered after this long at the latest, with none: proxies cut
/// longer silences.
const WAIT: Duration = Duration::from_secs(20);
/// Between two answers to one window: many changes at once come as one difference.
const REST: Duration = Duration::from_millis(150);
/// A window that has not asked for so long is forgotten (its tab is closed or out of sight).
const FORGET: Duration = Duration::from_secs(60);
/// What a window that is slow to ask gets at most; it is told all anew after that.
const QUEUE: usize = 1000;

pub struct Hub {
    services: Services,
    rt: Handle,
    fault_words: fn(&UpdateFault) -> String,
    room: Mutex<Room>,
    bell: Notify,
}

#[derive(Default)]
struct Room {
    /// Exists while there are windows: without them no snapshot is made for nobody.
    backend: Option<Arc<LiveBackend>>,
    latest: Option<Arc<Snapshot>>,
    windows: HashMap<String, Window>,
}

struct Window {
    asked: Instant,
    answered: Option<Instant>,
    batch: u64,
    fresh: bool,
    /// What the last batch had, until the window says that it came.
    sent: Vec<BackendEvent>,
    events: Vec<BackendEvent>,
    settings_changed: bool,
    settings_imported: bool,
    snapshot: Option<Arc<Snapshot>>,
}

impl Hub {
    pub fn new(
        services: Services,
        rt: Handle,
        fault_words: fn(&UpdateFault) -> String,
    ) -> Arc<Self> {
        Arc::new(Self {
            services,
            rt,
            fault_words,
            room: Mutex::default(),
            bell: Notify::new(),
        })
    }

    /// The engine as the windows see it, started when the first one comes.
    fn backend(self: &Arc<Self>) -> Arc<LiveBackend> {
        let mut room = self.room.lock();
        if let Some(b) = &room.backend {
            return b.clone();
        }
        let hub = Arc::downgrade(self);
        let backend = LiveBackend::new(
            self.services.clone(),
            self.rt.clone(),
            move |ask| {
                let Some(hub) = hub.upgrade() else { return };
                match ask {
                    Ask::SettingsChanged => hub.tell(|w| w.settings_changed = true),
                    Ask::SettingsImported => hub.tell(|w| w.settings_imported = true),
                    Ask::Show | Ask::Exit => {}
                }
            },
            self.fault_words,
        );
        room.backend = Some(backend.clone());
        let (hub, events, first) = (Arc::downgrade(self), backend.events(), backend.snapshot());
        self.rt.spawn(async move {
            let first = first.await.ok().map(Arc::new);
            if let Some(hub) = hub.upgrade()
                && let Some(s) = first
            {
                hub.room.lock().latest.get_or_insert(s);
                hub.bell.notify_waiters();
            }
            while let Ok(event) = events.recv().await {
                let Some(hub) = hub.upgrade() else { break };
                if !hub.pass_on(event) {
                    break;
                }
            }
        });
        backend
    }

    /// False when the last window is gone.
    fn pass_on(&self, event: BackendEvent) -> bool {
        if let BackendEvent::Snapshot(s) = event {
            let mut room = self.room.lock();
            room.windows.retain(|_, w| w.asked.elapsed() < FORGET + WAIT);
            if room.windows.is_empty() {
                *room = Room::default();
                return false;
            }
            room.latest = Some(s);
            drop(room);
            self.bell.notify_waiters();
        } else {
            self.tell(|w| w.events.push(event.clone()));
        }
        true
    }

    fn tell(&self, f: impl Fn(&mut Window)) {
        let mut room = self.room.lock();
        room.windows.values_mut().for_each(f);
        room.windows.retain(|_, w| w.events.len() < QUEUE);
        drop(room);
        self.bell.notify_waiters();
    }

    /// The news for one window: at once when there are any, else when they come.
    pub async fn news(self: &Arc<Self>, ear: Ear) -> anyhow::Result<News> {
        anyhow::ensure!(
            (8..=64).contains(&ear.client.len()),
            "A window needs a name of its own"
        );
        // First its place in the room, so that the engine is not let go of in between.
        let answered = {
            let mut room = self.room.lock();
            let w = room.windows.entry(ear.client.clone()).or_insert_with(|| Window {
                asked: Instant::now(),
                answered: None,
                batch: 0,
                fresh: true,
                sent: Vec::new(),
                events: Vec::new(),
                settings_changed: false,
                settings_imported: false,
                snapshot: None,
            });
            w.asked = Instant::now();
            if w.batch != ear.got || ear.got == 0 {
                let missed = std::mem::take(&mut w.sent);
                w.events.splice(0..0, missed);
                w.snapshot = None;
                w.fresh = true;
            }
            w.sent.clear();
            w.answered
        };
        if let Some(rest) = answered.and_then(|at| REST.checked_sub(at.elapsed())) {
            tokio::time::sleep(rest).await;
        }
        let backend = self.backend();
        let until = tokio::time::Instant::now() + WAIT;
        let mut last_call = false;
        let (batch, fresh, events, settings_changed, settings_imported, before, now) = loop {
            let bell = self.bell.notified();
            tokio::pin!(bell);
            // Heard from here on: what comes after the look below is not missed.
            bell.as_mut().enable();
            {
                let mut room = self.room.lock();
                let latest = room.latest.clone();
                let w = room
                    .windows
                    .get_mut(&ear.client)
                    .ok_or_else(|| anyhow::anyhow!("The window was forgotten"))?;
                let moved = match (&w.snapshot, &latest) {
                    (Some(a), Some(b)) => !Arc::ptr_eq(a, b),
                    (None, Some(_)) => true,
                    _ => false,
                };
                // A new window waits for its first snapshot: it has nothing to show without.
                let ready = moved || (!w.fresh && (!w.events.is_empty() || w.settings_changed || w.settings_imported));
                if ready || last_call {
                    // Never 0, which says "nothing yet".
                    w.batch += 1;
                    w.answered = Some(Instant::now());
                    w.sent = std::mem::take(&mut w.events);
                    let before = std::mem::replace(&mut w.snapshot, latest.clone());
                    break (
                        w.batch,
                        std::mem::take(&mut w.fresh),
                        w.sent.clone(),
                        std::mem::take(&mut w.settings_changed),
                        std::mem::take(&mut w.settings_imported),
                        before,
                        latest.filter(|_| moved),
                    );
                }
            }
            last_call = tokio::time::timeout_at(until, bell).await.is_err();
        };
        Ok(News {
            batch,
            fresh,
            events,
            settings_changed,
            settings_imported,
            snapshot: now.map(|now| SnapshotStep::between(before.as_deref(), &now)),
            now: Now::of(&*backend),
        })
    }

    /// One of the window's calls (`wire::answer`).
    pub fn call(self: &Arc<Self>, name: &str, args: &[u8]) -> Call<Vec<u8>> {
        wire::answer(&*self.backend(), name, args)
    }

    /// A torrent's .torrent file; `cached`: of one seen only in a preview.
    pub async fn torrent_file(
        self: &Arc<Self>,
        hash: &str,
        cached: bool,
        scratch: &std::path::Path,
    ) -> anyhow::Result<Vec<u8>> {
        anyhow::ensure!(
            hash.len() >= 40 && hash.bytes().all(|b| b.is_ascii_hexdigit()),
            "Not an info hash"
        );
        static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let file = scratch.join(format!("{hash}-{n}.torrent"));
        let to = file.display().to_string();
        let backend = self.backend();
        let saved = if cached {
            backend.save_cached_torrent(hash, to).await
        } else {
            backend.save_torrent(hash, to).await
        };
        let bytes = match saved {
            Ok(()) => tokio::fs::read(&file).await.map_err(Into::into),
            Err(e) => Err(e),
        };
        let _ = tokio::fs::remove_file(&file).await;
        bytes
    }
}
