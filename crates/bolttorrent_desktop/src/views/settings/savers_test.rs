use std::{sync::Arc, time::Duration};

use gpui_kit::{Context, Entity, TestAppContext};

use super::{Key, SettingsView};
use crate::{
    api::{
        Backend as _, EngineSettings, Kind, ShareTry,
        demo::{DemoBackend, DemoOptions},
    },
    model::{AppModel, Lane, StartOptions},
    prefs::Prefs,
};

struct Card {
    demo: Arc<DemoBackend>,
    model: Entity<AppModel>,
    view: Entity<SettingsView>,
    cx: TestAppContext,
}

fn card(cx: &mut TestAppContext) -> Card {
    cx.executor().allow_parking();
    let demo = Arc::new(DemoBackend::without_clock(DemoOptions::default()));
    let (view, model) = cx.update(|cx| {
        use gpui_kit::AppContext as _;
        let backend = demo.clone();
        let model = cx.new(|cx| {
            AppModel::new_with_prefs(backend, Prefs::default(), None, StartOptions::default(), cx)
        });
        (cx.new(|cx| SettingsView::new(model.clone(), cx)), model)
    });
    let mut c = Card {
        demo,
        model,
        view,
        cx: cx.clone(),
    };
    c.until("the demo engine answers", |c| c.cx.update(|cx| c.model.read(cx).snap.is_some()));
    c
}

impl Card {
    fn until(&mut self, what: &str, done: impl Fn(&mut Card) -> bool) {
        for _ in 0..400 {
            self.cx.run_until_parked();
            if done(self) {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("never: {what}");
    }

    fn edit(&mut self, f: impl FnOnce(&mut SettingsView, &mut Context<SettingsView>)) {
        let view = self.view.clone();
        self.cx.update(|cx| view.update(cx, f));
    }

    /// What the engine has, whatever the window was told.
    fn engine(&mut self) -> EngineSettings {
        self.cx.run_until_parked();
        let call = self.demo.snapshot();
        futures::executor::block_on(call).expect("the demo answers").settings
    }

    /// What the card shows.
    fn shown(&mut self) -> EngineSettings {
        self.cx
            .update(|cx| self.model.read(cx).engine_now())
            .expect("the settings are there")
    }

    fn toast(&mut self) -> bool {
        self.cx.run_until_parked();
        self.cx.update(|cx| self.view.read(cx).saved.is_some())
    }

    fn undo(&mut self) {
        self.edit(|v, cx| v.undo_saved(cx));
        self.cx.run_until_parked();
    }

    fn failures(&mut self) -> usize {
        self.cx.run_until_parked();
        self.cx.update(|cx| {
            let m = self.model.read(cx);
            m.toasts
                .iter()
                .filter(|t| t.tone == crate::model::ToastTone::Error)
                .count()
        })
    }
}

/// Finding 1: two changes of settings that travel together, made before a snapshot came back
/// (the engine restarts a session, say). The second used to be built on the old snapshot and
/// put the first one back.
#[gpui_kit::test]
fn two_quick_changes_keep_each_other_in_every_saver(cx: &mut TestAppContext) {
    let mut c = card(cx);
    c.demo.hold_snapshots(true);
    c.edit(|v, cx| {
        v.save_number(Key::Up, Some(700), cx);
        v.save_number(Key::Down, Some(800), cx);
        v.save_limit_number(Key::AltUp, Some(70), cx);
        v.save_limit_number(Key::AltDown, Some(80), cx);
        v.save_share(cx, |s| s.inactive_mins = Some(30));
        v.save_share(cx, |s| s.max_active_torrents = Some(9));
        v.save_rules(cx, |r| r.limit_lan = !r.limit_lan);
        v.save_rules(cx, |r| r.upload_slots_per_torrent = Some(9));
        v.save_disk(cx, |d| d.preallocate = true);
        v.save_disk(cx, |d| d.ext = true);
        v.save_disk(cx, |d| d.one_by_one = true);
        v.save_suffix(".part".into(), cx);
        v.save_adding(cx, |a| a.start_paused = true);
        v.save_adding(cx, |a| a.add_to_top = true);
        v.edit_engine_behaviour(cx, |b| b.peer_connect_timeout_secs = Some(7));
        v.edit_engine_behaviour(cx, |b| b.peer_read_write_timeout_secs = Some(77));
        v.save_engine("", cx, |o| o.peer_limit_global = Some(321));
        v.save_engine("", cx, |o| o.max_active_seeds = Some(12));
        v.edit_net(Kind::Intake, cx, |n| n.lsd = !n.lsd);
        v.edit_net(Kind::Intake, cx, |n| n.upnp = !n.upnp);
        v.edit_net(Kind::Air, cx, |n| n.dht = !n.dht);
        v.edit_net(Kind::Air, cx, |n| n.utp = !n.utp);
        v.set_air(Some(51001), None, cx);
        v.set_intake(Some(51002), None, cx);
        v.edit_categories(cx, |l| l.push(crate::api::Category::new("One", None)));
        v.edit_categories(cx, |l| l.push(crate::api::Category::new("Two", None)));
    });
    let before = c.cx.update(|cx| c.model.read(cx).snap.clone().unwrap().settings.clone());
    let check = |s: &EngineSettings, who: &str| {
        assert_eq!((s.upload_limit_kib, s.download_limit_kib), (Some(700), Some(800)), "{who}");
        assert_eq!((s.alt.up_kib, s.alt.down_kib), (Some(70), Some(80)), "{who}");
        assert_eq!((s.share.inactive_mins, s.share.max_active_torrents), (Some(30), Some(9)), "{who}");
        assert_eq!((s.rules.limit_lan, s.rules.upload_slots_per_torrent), (!before.rules.limit_lan, Some(9)), "{who}");
        assert!(s.preallocate && s.incomplete_ext && s.move_completed_files, "{who}");
        assert_eq!(s.incomplete_suffix, ".part", "{who}");
        assert!(s.adding.start_paused && s.adding.add_to_top, "{who}");
        assert_eq!(s.behaviour.peer_connect_timeout_secs, Some(7), "{who}");
        assert_eq!(s.behaviour.peer_read_write_timeout_secs, Some(77), "{who}");
        assert_eq!((s.peer_limit_global, s.max_active_seeds), (Some(321), Some(12)), "{who}");
        assert_eq!((s.intake_lsd, s.intake_upnp), (!before.intake_lsd, !before.intake_upnp), "{who}");
        assert_eq!((s.dht, s.utp), (!before.dht, !before.utp), "{who}");
        assert_eq!((s.air_port, s.intake_port), (Some(51001), Some(51002)), "{who}");
        let has = |n: &str| s.categories.iter().any(|c| c.name == n);
        assert!(has("One") && has("Two"), "{who}");
    };
    // The card shows each change at once, and the engine ends with all of them.
    check(&c.shown(), "shown");
    check(&c.engine(), "the engine");
    // With the snapshot the changes made here are not needed on top of it any more.
    c.demo.hold_snapshots(false);
    for _ in 0..4 {
        c.demo.tick();
    }
    c.cx.run_until_parked();
    check(&c.shown(), "after the snapshot");
    let left = c.cx.update(|cx| c.model.read(cx).engine_edits_left());
    assert_eq!(left, 0);
}

/// The calls go one after another: the engine runs them side by side, and the older of two
/// used to be able to land last. A refused one is dropped without touching the others.
#[gpui_kit::test]
fn changes_reach_the_engine_in_their_order_and_a_refused_one_goes(cx: &mut TestAppContext) {
    let mut c = card(cx);
    c.demo.hold_snapshots(true);
    let order = Arc::new(parking_lot::Mutex::new(Vec::new()));
    let (hold, held) = futures::channel::oneshot::channel::<()>();
    let model = c.model.clone();
    c.cx.update(|cx| {
        model.update(cx, |m, cx| {
            let o = order.clone();
            m.save_engine_settings(
                Lane::Settings,
                "first",
                |s| s.max_active_downloads = 7,
                move |_| {
                    Box::pin(async move {
                        let _ = held.await;
                        o.lock().push(1);
                        anyhow::bail!("no")
                    })
                },
                cx,
            );
            let o = order.clone();
            m.save_engine_settings(
                Lane::Settings,
                "second",
                |s| s.intake_proxy = Some("x".into()),
                move |_| {
                    o.lock().push(2);
                    Box::pin(async { Ok(()) })
                },
                cx,
            );
        })
    });
    c.cx.run_until_parked();
    assert!(order.lock().is_empty(), "the second waits for the first");
    let s = c.shown();
    assert_eq!((s.max_active_downloads, s.intake_proxy.as_deref()), (7, Some("x")));
    let _ = hold.send(());
    c.cx.run_until_parked();
    assert_eq!(*order.lock(), [1, 2]);
    let s = c.shown();
    assert_ne!(s.max_active_downloads, 7, "the refused change is not shown any more");
    assert_eq!(s.intake_proxy.as_deref(), Some("x"), "the other one stays");
}

/// Finding 15: «Сохранено» waits for the engine. A refused change says why, and only that; its
/// row goes back. A change that was taken offers «Отменить», which puts back its own value and
/// nothing saved since.
#[gpui_kit::test]
fn saved_is_said_after_the_engine_agreed(cx: &mut TestAppContext) {
    let mut c = card(cx);
    let was = c.shown();
    c.demo.refuse_next("The disk is full");
    c.edit(|v, cx| v.save_number(Key::Up, Some(700), cx));
    assert!(!c.toast(), "a refused change is not «Сохранено»");
    assert_eq!(c.failures(), 1);
    assert_eq!(c.shown().upload_limit_kib, was.upload_limit_kib, "the row shows what holds");
    c.demo.refuse_next("The disk is full");
    c.edit(|v, cx| v.edit_app(cx, |a| a.eta_seconds = !a.eta_seconds));
    assert!(!c.toast(), "the app's settings too");

    c.edit(|v, cx| v.save_number(Key::Up, Some(700), cx));
    assert!(c.toast());
    let toast = c.cx.update(|cx| c.view.update(cx, |v, _| v.saved.take()));
    // The other limit changes while the toast stands.
    c.edit(|v, cx| v.save_number(Key::Down, Some(800), cx));
    c.cx.run_until_parked();
    c.cx.update(|cx| c.view.update(cx, |v, _| v.saved = toast));
    c.undo();
    let s = c.engine();
    assert_eq!(s.upload_limit_kib, was.upload_limit_kib, "«Отменить» puts the limit back");
    assert_eq!(s.download_limit_kib, Some(800), "and leaves the other one");
}

/// Findings 2 and 26: rows saved together go back in the opposite order, so each ends as it was.
#[gpui_kit::test]
fn undo_of_reset_all_runs_backwards(cx: &mut TestAppContext) {
    let mut c = card(cx);
    c.edit(|v, cx| {
        v.save_share(cx, |s| {
            s.inactive_mins = Some(25);
            s.max_active_torrents = Some(45);
        })
    });
    c.cx.run_until_parked();
    c.edit(|v, cx| {
        v.saved = None;
        v.bulk = Some(super::Bulk { todo: Vec::new(), current: None, undos: Vec::new(), done: 0 });
        // The same field twice: the first undo alone would leave the value in between.
        v.save_share(cx, |s| s.inactive_mins = Some(10));
        v.save_share(cx, |s| s.inactive_mins = None);
        v.save_share(cx, |s| s.max_active_torrents = None);
        let undos = v.bulk.take().map(|b| b.undos).unwrap_or_default();
        assert_eq!(undos.len(), 3);
        v.start_undo_all(undos, cx);
    });
    let s = c.engine();
    assert_eq!((s.share.inactive_mins, s.share.max_active_torrents), (Some(25), Some(45)));
}

/// Finding 11: a category removed by mistake comes back with its torrents; a new name goes to
/// everything filed under the old one.
#[gpui_kit::test]
fn a_category_comes_back_with_its_torrents_and_can_be_renamed(cx: &mut TestAppContext) {
    let mut c = card(cx);
    let of = |c: &mut Card, name: &str| -> Vec<String> {
        let snap = futures::executor::block_on(c.demo.snapshot()).unwrap();
        snap.torrents
            .iter()
            .filter(|t| t.category.as_deref() == Some(name))
            .map(|t| t.info_hash.clone())
            .collect()
    };
    let list = c.engine().categories;
    let name = list
        .iter()
        .map(|x| x.name.clone())
        .find(|n| !of(&mut c, n).is_empty())
        .expect("the demo files torrents under a category");
    let filed = of(&mut c, &name);
    let n = name.clone();
    c.edit(|v, cx| v.edit_categories(cx, |l| l.retain(|x| x.name != n)));
    c.cx.run_until_parked();
    assert!(of(&mut c, &name).is_empty());
    c.undo();
    assert_eq!(c.engine().categories, list, "the category is back in its place");
    assert_eq!(of(&mut c, &name), filed, "with its torrents");

    let n = name.clone();
    c.edit(|v, cx| v.rename_category(n, "Renamed".into(), cx));
    c.cx.run_until_parked();
    assert_eq!(of(&mut c, "Renamed"), filed);
    assert!(c.engine().categories.iter().any(|x| x.name == "Renamed"));
    c.undo();
    assert_eq!(c.engine().categories, list);
    assert_eq!(of(&mut c, &name), filed);
}

/// Finding 9: in the schedule's hours the boxes hold the limits that come back after them, and
/// a change there waits for its time instead of undoing the schedule.
#[gpui_kit::test]
fn the_speed_boxes_hold_the_normal_limits_in_the_schedules_hours(cx: &mut TestAppContext) {
    let mut c = card(cx);
    c.demo.edit_settings(|s| {
        (s.upload_limit_kib, s.download_limit_kib) = (Some(100), None);
        s.schedule_now = Some(crate::api::ScheduleNow {
            normal: (Some(500), Some(2000)),
            until: Some("18:00".into()),
        });
    });
    c.cx.run_until_parked();
    c.edit(|v, cx| v.save_number(Key::Up, Some(700), cx));
    let s = c.engine();
    assert_eq!(s.normal_limits(), (Some(700), Some(2000)));
    assert_eq!(s.limits_now(), (Some(100), None), "the schedule still acts");
    c.undo();
    assert_eq!(c.engine().normal_limits(), (Some(500), Some(2000)));
}

/// Finding 5: the Quiet mode's limits are its own, wherever they are shown.
#[gpui_kit::test]
fn the_quiet_limits_shown_are_the_ones_in_effect(cx: &mut TestAppContext) {
    let mut s = card(cx).engine();
    s.speed_mode = crate::api::SpeedMode::Full;
    (s.upload_limit_kib, s.download_limit_kib) = (None, None);
    s.quiet_upload_bps = 256 * 1024;
    s.upload_limit_kib = Some(500);
    assert_eq!(s.limits_now(), (Some(500), None));
    s.speed_mode = crate::api::SpeedMode::Quiet;
    assert_eq!(s.limits_now(), (Some(256), None), "config.toml's");
    s.upload_limit_kib = Some(100);
    assert_eq!(s.limits_now(), (Some(100), None), "never more than the full speed");
    (s.alt.up_kib, s.alt.down_kib) = (Some(40), Some(900));
    assert_eq!(s.limits_now(), (Some(40), Some(900)));
}

/// "Delete with files" used to delete, in the same second, every download already stopped at
/// its limit. Now it says how many first: cancel, keep those, or go on.
#[gpui_kit::test]
fn a_removing_action_asks_about_the_downloads_it_would_take_now(cx: &mut TestAppContext) {
    use crate::api::ShareAction::{RemoveWithFiles, Stop};
    let mut c = card(cx);
    let try_ = |c: &mut Card| {
        let t = c.cx.update(|cx| {
            let s = c.model.read(cx).engine_now().unwrap();
            ShareTry {
                share: crate::api::ShareSettings { action: RemoveWithFiles, ..s.share },
                ratio: s.default_ratio_limit,
                seed_time_mins: s.default_seed_time_mins,
                categories: None,
            }
        });
        futures::executor::block_on(c.demo.would_remove(t)).unwrap()
    };
    let due = try_(&mut c);
    assert!(!due.is_empty(), "the demo has downloads at their limit");
    let ask = |c: &mut Card| {
        c.edit(|v, cx| v.save_share(cx, |s| s.action = RemoveWithFiles));
        c.cx.run_until_parked();
        let q = c.cx.update(|cx| c.model.read(cx).win.confirm.clone());
        assert_eq!(c.engine().share.action, Stop, "nothing is saved before the answer");
        q.expect("the question")
    };
    let answer = |c: &mut Card, run: Option<crate::model::ToastRun>| {
        let model = c.model.clone();
        c.cx.update(|cx| {
            model.update(cx, |m, cx| {
                m.win.confirm = None;
                if let Some(run) = run {
                    run(m, cx);
                }
            })
        });
        c.cx.run_until_parked();
    };
    let q = ask(&mut c);
    assert!(q.title.contains(&due.len().to_string()) && q.danger, "{}", q.title);
    drop(q);
    answer(&mut c, None);
    assert_eq!(c.engine().share.action, Stop, "cancelled");
    assert!(!c.toast());
    // «Только с этого момента»: those downloads keep their own "stop".
    let q = ask(&mut c);
    answer(&mut c, q.other.map(|(_, run)| run));
    assert_eq!(c.engine().share.action, RemoveWithFiles);
    assert!(c.toast());
    c.undo();
    assert_eq!(c.engine().share.action, Stop);
    assert!(try_(&mut c).is_empty(), "they are safe from it");
    // Nothing is taken at once any more: no question.
    c.edit(|v, cx| v.save_share(cx, |s| s.action = RemoveWithFiles));
    c.cx.run_until_parked();
    assert!(c.cx.update(|cx| c.model.read(cx).win.confirm.is_none()));
    assert_eq!(c.engine().share.action, RemoveWithFiles);
}

/// Findings 8 and 22: what changed elsewhere (the Web UI) is shown, and after a failed save the
/// window shows what is really saved, not what it remembers.
#[gpui_kit::test]
fn the_apps_settings_shown_are_the_saved_ones(cx: &mut TestAppContext) {
    let mut c = card(cx);
    let app = |c: &mut Card| c.cx.update(|cx| c.model.read(cx).app.clone().unwrap());
    let elsewhere = |c: &mut Card, dir: &str| {
        let mut a = app(c);
        a.download_dir = dir.into();
        futures::executor::block_on(c.demo.set_app_settings(a)).unwrap();
    };
    elsewhere(&mut c, "E:\\Web");
    let model = c.model.clone();
    c.cx.update(|cx| model.update(cx, |m, cx| m.refresh_app_settings(cx)));
    c.cx.run_until_parked();
    assert_eq!(app(&mut c).download_dir, "E:\\Web");

    elsewhere(&mut c, "F:\\Later");
    let eta = app(&mut c).eta_seconds;
    c.demo.refuse_next("The entry of \"Start with Windows\" was not written");
    c.edit(|v, cx| v.edit_app(cx, |a| a.eta_seconds = !a.eta_seconds));
    c.cx.run_until_parked();
    assert_eq!(c.failures(), 1);
    let a = app(&mut c);
    assert_eq!((a.download_dir.as_str(), a.eta_seconds), ("F:\\Later", eta));
}

/// "When done" is used once and is "nothing" again: the same choice made anew must reach the
/// services, though it is what the window saved last.
#[gpui_kit::test]
fn the_same_choice_after_the_downloads_is_saved_again(cx: &mut TestAppContext) {
    use crate::api::{AfterDone, BackendEvent};
    let mut c = card(cx);
    let model = c.model.clone();
    let choose = |c: &mut Card| {
        c.cx.update(|cx| model.update(cx, |m, cx| m.set_after_done(AfterDone::Sleep, cx)));
        c.cx.run_until_parked();
        futures::executor::block_on(c.demo.app_settings()).unwrap()
    };
    let mut saved = choose(&mut c);
    assert_eq!(saved.after_done, AfterDone::Sleep);
    saved.after_done = AfterDone::Nothing;
    futures::executor::block_on(c.demo.set_app_settings(saved)).unwrap();
    let model = c.model.clone();
    c.cx.update(|cx| model.update(cx, |m, cx| m.on_event(BackendEvent::AfterDoneOver, cx)));
    c.cx.run_until_parked();
    assert_eq!(choose(&mut c).after_done, AfterDone::Sleep);
}

/// "Use the system proxy" is off at first; its switch reaches the engine, and «Отменить» puts it
/// back.
#[gpui_kit::test]
fn the_system_proxy_switch_is_saved_and_undone(cx: &mut TestAppContext) {
    let mut c = card(cx);
    let saved = |c: &mut Card| {
        c.cx.run_until_parked();
        futures::executor::block_on(c.demo.net_extras()).unwrap().settings.system_proxy
    };
    c.edit(|v, cx| v.load_net_extras(cx));
    assert!(!saved(&mut c));
    c.edit(|v, cx| v.save_net(cx, |s| s.system_proxy = !s.system_proxy));
    c.until("the engine has it", |c| saved(c));
    assert!(c.toast());
    c.undo();
    c.until("it is off again", |c| !saved(c));
}
