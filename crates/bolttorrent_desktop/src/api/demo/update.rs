//! The demo engine's update: a newer version is found, downloaded in a few seconds and
//! «installed» without a restart, so the whole way can be seen (and filmed) offline. `--update
//! <state>` begins at any point of it.
//!
//! The news are the real ones, those the program carries (`bolttorrent_services::update::news`): the demo
//! runs as a version two steps back and finds the present one, so there is a skipped version too.
//! Their pictures come from the repository the program was built in; where that is not there, none
//! come, as offline.

use std::{path::Path, sync::Arc, time::Duration};

use bolttorrent_services::update::{
    manifest::Version,
    news::{between, own},
    pictures,
};
use futures_timer::Delay;

use super::{Call, DemoBackend, State};
use crate::api::{
    BackendEvent, FoundUpdate, News, Package, Picture, UpdateFault, UpdateMode, UpdatePhase, UpdatePlace,
    UpdateView, ready,
};

const SIZE: u64 = 61_400_000;

/// What `--update` takes.
pub const STATES: [&str; 18] = [
    "idle",
    "fresh",
    "checking",
    "found",
    "downloading",
    "ready",
    "installing",
    "updated",
    // Downloaded, and no picture comes.
    "plain",
    "offline",
    "failed",
    "refused",
    "portable",
    "package",
    "image",
    "image-stuck",
    "no-right",
    // A build nobody released: no news of its own.
    "unknown",
];

fn number(v: &str) -> Version {
    Version::parse(v).unwrap_or(Version(0, 0, 0))
}

/// The version the demo runs as when a newer one is out.
fn before() -> &'static str {
    own().get(2).or(own().last()).map_or("2.4.1", |r| r.version.as_str())
}

/// The news of `to` and of what lies between it and `from`.
fn news(from: &str, to: &str) -> Arc<News> {
    Arc::new(News::of(&between(own(), number(from), number(to))))
}

fn found() -> FoundUpdate {
    let version = own().first().map_or_else(|| "9.0.0".to_owned(), |r| r.version.clone());
    FoundUpdate {
        news: news(before(), &version),
        size: SIZE,
        version,
    }
}

/// How things stand in the state called `state`.
pub(super) fn view(state: &str, now: u64) -> UpdateView {
    let current = UpdateView::default().current;
    let mut v = UpdateView {
        place: match state {
            "portable" => UpdatePlace::Portable,
            "package" => UpdatePlace::Package(Package::Deb),
            "image" => UpdatePlace::Image { can_move: true },
            "image-stuck" => UpdatePlace::Image { can_move: false },
            "no-right" => UpdatePlace::NoRight,
            _ => UpdatePlace::Installed,
        },
        phase: match state {
            "idle" => UpdatePhase::Idle,
            "checking" => UpdatePhase::Checking,
            "found" | "portable" | "package" | "image" | "image-stuck" | "no-right" => UpdatePhase::Found,
            "downloading" => UpdatePhase::Downloading { done: SIZE * 42 / 100, total: SIZE },
            "ready" | "plain" | "failed" | "refused" => UpdatePhase::Ready,
            "installing" => UpdatePhase::Installing,
            _ => UpdatePhase::Fresh,
        },
        fault: match state {
            "offline" => Some(UpdateFault::Offline("no route".into())),
            "failed" => Some(UpdateFault::Install(Some(8))),
            "refused" => Some(UpdateFault::NotAllowed),
            _ => None,
        },
        checked_unix: (state != "idle").then(|| now - 3 * 3600),
        ..UpdateView::default()
    };
    let waits = !matches!(v.phase, UpdatePhase::Idle | UpdatePhase::Fresh | UpdatePhase::Checking);
    if waits {
        v.found = Some(found());
        v.current = before().to_owned();
    }
    v.news = match state {
        "unknown" => Arc::default(),
        "updated" => {
            v.updated_from = Some(before().to_owned());
            news(before(), &current)
        }
        _ => Arc::new(News::of(
            &own().iter().filter(|r| r.version == v.current).cloned().collect::<Vec<_>>(),
        )),
    };
    v
}

impl State {
    fn set_update(&mut self, f: impl FnOnce(&mut UpdateView)) {
        f(&mut self.update);
        let _ = self
            .tx
            .try_send(BackendEvent::Update(Box::new(self.update.clone())));
    }
}

impl DemoBackend {
    pub(super) fn demo_update_view(&self) -> UpdateView {
        self.state.lock().update.clone()
    }

    pub(super) fn demo_check_update(&self) -> Call<()> {
        let state = self.state.clone();
        let download = self.demo_download_update();
        Box::pin(async move {
            state.lock().set_update(|v| v.phase = UpdatePhase::Checking);
            Delay::new(Duration::from_millis(900)).await;
            let auto = {
                let mut s = state.lock();
                s.set_update(|v| {
                    v.phase = UpdatePhase::Found;
                    v.fault = None;
                    v.current = before().to_owned();
                    v.found = Some(found());
                    v.checked_unix = Some(crate::model::unix_now());
                });
                s.app.behaviour.updates == UpdateMode::Auto && s.update.installed()
            };
            if auto {
                download.await?;
            }
            Ok(())
        })
    }

    pub(super) fn demo_download_update(&self) -> Call<()> {
        let state = self.state.clone();
        Box::pin(async move {
            const STEPS: u64 = 30;
            for i in 0..STEPS {
                {
                    let mut s = state.lock();
                    if i > 0 && s.update.phase == UpdatePhase::Found {
                        return Ok(()); // cancelled
                    }
                    s.set_update(|v| {
                        v.phase = UpdatePhase::Downloading {
                            done: SIZE * i / STEPS,
                            total: SIZE,
                        }
                    });
                }
                Delay::new(Duration::from_millis(100)).await;
            }
            state.lock().set_update(|v| v.phase = UpdatePhase::Ready);
            Ok(())
        })
    }

    pub(super) fn demo_cancel_update(&self) -> Call<()> {
        self.now(|s| {
            s.set_update(|v| v.phase = UpdatePhase::Found);
            Ok(())
        })
    }

    pub(super) fn demo_install_update(&self) -> Call<()> {
        let state = self.state.clone();
        Box::pin(async move {
            state.lock().set_update(|v| v.phase = UpdatePhase::Installing);
            Delay::new(Duration::from_millis(1600)).await;
            state.lock().set_update(|v| {
                let f = v.found.take().unwrap_or_else(found);
                v.updated_from = Some(std::mem::replace(&mut v.current, f.version));
                v.news = f.news;
                v.phase = UpdatePhase::Fresh;
                v.fault = None;
                v.checked_unix = Some(crate::model::unix_now());
            });
            Ok(())
        })
    }

    pub(super) fn demo_update_picture(&self, p: &Picture) -> Call<std::path::PathBuf> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let path = pictures::in_repository(&root, p);
        let comes = self.state.lock().opts.update != Some("plain") && path.is_file();
        Box::pin(async move {
            // As from a page near by.
            Delay::new(Duration::from_millis(250)).await;
            anyhow::ensure!(comes, "offline");
            Ok(path)
        })
    }

    pub(super) fn demo_move_to_applications(&self) -> Call<()> {
        let mut s = self.state.lock();
        if s.update.place != (UpdatePlace::Image { can_move: true }) {
            return ready(Err(anyhow::anyhow!("there is no way there")));
        }
        s.set_update(|v| v.place = UpdatePlace::Installed);
        ready(Ok(()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_state_is_whole() {
        for state in STATES {
            let v = view(state, 1_800_000_000);
            let waits = matches!(
                v.phase,
                UpdatePhase::Found
                    | UpdatePhase::Downloading { .. }
                    | UpdatePhase::Ready
                    | UpdatePhase::Installing
            );
            assert_eq!(v.found.is_some(), waits, "{state}");
            assert_eq!(v.news.is_empty(), state == "unknown", "{state}");
            if let Some(f) = &v.found {
                assert_eq!(f.news.en.len(), 2, "{state}: the new version and a skipped one");
                assert_eq!(f.news.en[0].version, f.version);
                assert!(f.news.ru[0].cover.is_some() && f.news.ru[0].highlights.len() >= 3);
                assert!(number(&f.version) > number(&v.current));
            }
        }
        let v = view("downloading", 1_800_000_000);
        assert!((v.phase.share().unwrap() - 0.42).abs() < 0.001);
        assert_eq!(view("ready", 1_800_000_000).phase.share(), None);
    }

    #[test]
    fn a_copy_on_the_disk_image_moves_once() {
        let demo = |update| {
            DemoBackend::without_clock(crate::api::demo::DemoOptions {
                update: Some(update),
                ..Default::default()
            })
        };
        let there = |d: &DemoBackend| futures::executor::block_on(d.demo_move_to_applications());
        let d = demo("image");
        assert!(!d.demo_update_view().installed());
        there(&d).unwrap();
        assert!(d.demo_update_view().installed());
        assert!(there(&d).is_err());
        assert!(there(&demo("image-stuck")).is_err());
    }

    #[test]
    fn its_pictures_are_there() {
        let demo = DemoBackend::without_clock(Default::default());
        for p in found().news.pictures() {
            let path = futures::executor::block_on(demo.demo_update_picture(&p)).unwrap();
            assert_eq!(std::fs::metadata(path).unwrap().len(), p.size, "{}", p.file);
        }
    }
}
