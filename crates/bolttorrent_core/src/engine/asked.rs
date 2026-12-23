//! What the user asked of torrents and the engine has not come to yet (issue #50).
//!
//! Commands change the list and the sessions one at a time, under `op_lock`, and something else can
//! hold it for long: a big list that loads from a busy disk, a queue that starts a hundred
//! torrents. So that a click never goes unanswered meanwhile:
//! * a command first notes what it is asked for (`ask`), and the rows say it at once
//!   (`TorrentRow::asked`), whatever the engine is doing;
//! * a pause stops the traffic of its torrents right there (`brake`), before its turn comes, and
//!   nothing starts them again meanwhile;
//! * long work in the background lets commands in: the loading of the list after each torrent
//!   (`load.rs`), the queue between two torrents it starts (`somebody_waits`);
//! * a later command takes back one that has not begun (`Ticket::overtaken`).

use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

use tokio::sync::MutexGuard;

use super::*;

/// The commands of the user that have not had their turn.
#[derive(Default)]
pub(super) struct AskedFor {
    /// By info hash: what was asked last, and by which command (they count up).
    by_hash: Mutex<HashMap<String, (u64, Asked)>>,
    last: AtomicU64,
    /// How many commands wait for `op_lock` now.
    waiting: AtomicUsize,
}

impl AskedFor {
    pub(super) fn all(&self) -> HashMap<String, (u64, Asked)> {
        self.by_hash.lock().clone()
    }

    pub(super) fn is(&self, hash: &str, what: Asked) -> bool {
        self.by_hash.lock().get(hash).is_some_and(|(_, asked)| *asked == what)
    }

    /// A command of the user waits for what is under way: that lets it in where it can.
    pub(super) fn somebody_waits(&self) -> bool {
        self.waiting.load(Ordering::Relaxed) > 0
    }

    /// Notes a command. `torrents`: the ones it is for, and whether it will change them as they
    /// are now; one it would not is noted all the same when another command waits for it, which
    /// this one takes back.
    pub(super) fn ask(
        &self,
        what: Asked,
        torrents: impl IntoIterator<Item = (String, bool)>,
    ) -> Ticket<'_> {
        let id = self.last.fetch_add(1, Ordering::Relaxed) + 1;
        let mut by_hash = self.by_hash.lock();
        for (hash, changes) in torrents {
            if changes || by_hash.contains_key(&hash) {
                by_hash.insert(hash, (id, what));
            }
        }
        Ticket { asked: self, id, what }
    }
}

/// One command that was noted. Whatever comes of it, its rows stop saying so when it goes.
pub(super) struct Ticket<'a> {
    asked: &'a AskedFor,
    id: u64,
    what: Asked,
}

impl Ticket<'_> {
    /// The user has changed their mind since: a start takes back a pause, and a pause a start or a
    /// check. A start and a check take nothing from each other.
    pub(super) fn overtaken(&self, hash: &str) -> bool {
        let by_hash = self.asked.by_hash.lock();
        let Some((id, now)) = by_hash.get(hash) else {
            return false;
        };
        *id > self.id
            && matches!(
                (self.what, now),
                (Asked::Pause, Asked::Start) | (Asked::Start | Asked::Check, Asked::Pause)
            )
    }

    /// It is done with this one: the row shows its state again.
    pub(super) fn done(&self, hash: &str) {
        let mut by_hash = self.asked.by_hash.lock();
        if by_hash.get(hash).is_some_and(|(id, _)| *id == self.id) {
            by_hash.remove(hash);
        }
    }

    pub(super) fn all_done(&self) {
        self.asked.by_hash.lock().retain(|_, (id, _)| *id != self.id);
    }

    fn hashes(&self) -> Vec<String> {
        let by_hash = self.asked.by_hash.lock();
        by_hash.iter().filter(|(_, (id, _))| *id == self.id).map(|(h, _)| h.clone()).collect()
    }
}

impl Drop for Ticket<'_> {
    fn drop(&mut self) {
        self.all_done();
    }
}

impl Shared {
    /// `op_lock` for a command of the user. When something else holds it, the window hears at once
    /// what was asked, and what is under way knows that somebody waits.
    pub(super) async fn my_turn(&self) -> MutexGuard<'_, ()> {
        struct Waits<'a>(&'a AtomicUsize);
        impl Drop for Waits<'_> {
            fn drop(&mut self) {
                self.0.fetch_sub(1, Ordering::Relaxed);
            }
        }
        if let Ok(guard) = self.op_lock.try_lock() {
            return guard;
        }
        self.asked.waiting.fetch_add(1, Ordering::Relaxed);
        let _waits = Waits(&self.asked.waiting);
        self.publish();
        self.op_lock.lock().await
    }

    /// Stops the traffic of the torrents a pause was asked for, while something else holds
    /// `op_lock`: the list and the queue follow when its turn comes.
    pub(super) async fn brake(&self, ticket: &Ticket<'_>) {
        if self.op_lock.try_lock().is_ok() {
            return;
        }
        self.publish();
        let sessions = self.view.lock().sessions.clone();
        for hash in ticket.hashes() {
            for kind in [Kind::Air, Kind::Intake] {
                let Some(session) = sessions.get(kind) else {
                    continue;
                };
                if let Some(handle) = torrent_handle(Some(session), &hash)
                    && handle.live().is_some()
                    && let Err(e) = pause_handle(session, &handle).await
                {
                    // The pause itself tries again, and tells.
                    tracing::debug!("Could not stop {hash} ahead of its turn: {e:#}");
                }
            }
        }
    }
}

/// Pauses a torrent of a session; one that is paused already stays so (`brake` may have come first).
pub(super) async fn pause_handle(
    session: &Arc<Session>,
    handle: &Arc<ManagedTorrent>,
) -> anyhow::Result<()> {
    if handle.is_paused() {
        return Ok(());
    }
    match session.pause(handle).await {
        Err(_) if handle.is_paused() => Ok(()),
        done => done,
    }
}

#[cfg(test)]
mod tests {
    use super::{
        super::check_queue::tests::{listed_real, noise, session_with_slots, tick},
        *,
    };

    async fn until(what: &str, mut is: impl FnMut() -> bool) {
        for _ in 0..1000 {
            if is() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        panic!("never: {what}");
    }

    /// What the window shows was asked of it.
    fn asked(engine: &Engine, hash: &str) -> Option<Asked> {
        let snap = engine.snapshot();
        snap.torrents.iter().find(|r| r.info_hash == hash).and_then(|r| r.asked)
    }

    /// Two downloads of nothing here yet, both running.
    async fn two_running(root: &Path) -> (Engine, Sessions, [String; 2]) {
        let engine = offline(root);
        let sessions = Sessions {
            air: None,
            intake: Some(session_with_slots(root, "session-intake", 2).await),
        };
        let sh = engine.shared.clone();
        sh.view.lock().sessions = sessions.clone();
        sh.store.lock().settings.max_active_downloads = 10;
        let one = listed_real(&engine, root, "one", &[("a", noise(1, 40_000))], 1).await;
        let two = listed_real(&engine, root, "two", &[("b", noise(2, 40_000))], 2).await;
        let session = sessions.intake.clone().unwrap();
        for seed in [&one, &two] {
            sh.attach(&session, seed, Vec::new(), false).await;
        }
        let live = |s: &Seed| {
            torrent_handle(Some(&session), &s.info_hash).is_some_and(|h| h.live().is_some())
        };
        for _ in 0..200 {
            tick(&engine, &sessions).await;
            if live(&one) && live(&two) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert!(live(&one) && live(&two), "both run");
        (engine, sessions, [one.info_hash, two.info_hash])
    }

    /// Issue #50: whatever the engine is doing, a pause is said at once and stops the traffic, and
    /// a start takes it back before it has begun.
    #[tokio::test]
    async fn a_pause_is_answered_while_the_engine_is_busy() {
        let dir = tempfile::tempdir().unwrap();
        let (engine, sessions, [one, two]) = two_running(dir.path()).await;
        let sh = engine.shared.clone();
        let handle = |h: &str| torrent_handle(sessions.intake.as_ref(), h).unwrap();

        let busy = sh.op_lock.lock().await;
        let pause = engine.set_paused_many(vec![one.clone(), two.clone()], true);
        until("the traffic stops", || handle(&one).is_paused() && handle(&two).is_paused()).await;
        assert_eq!(asked(&engine, &one), Some(Asked::Pause));
        assert!(!sh.seed(&one).unwrap().paused, "its turn has not come");
        until("it waits", || sh.asked.somebody_waits()).await;
        // What is under way starts none of them again.
        sh.reconcile(Kind::Intake, sessions.intake.as_ref()).await;
        assert!(handle(&one).is_paused() && handle(&two).is_paused());

        let start = engine.set_paused_many(vec![two.clone()], false);
        until("the start is said", || asked(&engine, &two) == Some(Asked::Start)).await;
        drop(busy);
        let (paused, started) = (pause.await.unwrap(), start.await.unwrap());
        assert_eq!(paused.done, std::slice::from_ref(&one), "the other pause was taken back");
        assert!(started.failed.is_empty(), "{started:?}");
        assert_eq!(sh.seed(&one).unwrap().pause_reason, Some(PauseReason::Manual));
        assert_eq!(sh.seed(&two).unwrap().pause_reason, None);
        assert!(handle(&one).is_paused() && !handle(&two).is_paused());
        for hash in [&one, &two] {
            assert_eq!(asked(&engine, hash), None);
            assert!(!sh.seed_errors.lock().contains_key(hash));
        }
        sessions.intake.unwrap().stop().await;
    }

    /// A check that has not begun is taken back by a pause, not by a start.
    #[tokio::test]
    async fn a_check_that_waits_is_taken_back_by_a_pause() {
        let dir = tempfile::tempdir().unwrap();
        let (engine, sessions, [one, two]) = two_running(dir.path()).await;
        let sh = engine.shared.clone();
        let busy = sh.op_lock.lock().await;
        let check = engine.recheck_many(vec![one.clone(), two.clone()]);
        until("both are said", || {
            [&one, &two].iter().all(|h| asked(&engine, h) == Some(Asked::Check))
        })
        .await;
        let pause = engine.set_paused_many(vec![one.clone()], true);
        until("the pause is said", || asked(&engine, &one) == Some(Asked::Pause)).await;
        let start = engine.set_paused_many(vec![two.clone()], false);
        drop(busy);
        let checked = check.await.unwrap();
        assert_eq!(checked.done, std::slice::from_ref(&two));
        assert_eq!(pause.await.unwrap().done, std::slice::from_ref(&one));
        start.await.unwrap();
        assert_eq!(sh.seed(&one).unwrap().pause_reason, Some(PauseReason::Manual));
        assert!([&one, &two].iter().all(|h| asked(&engine, h).is_none()));
        sessions.intake.unwrap().stop().await;
    }

    /// The list loads one torrent at a time: a command waits for one of them, not for the batch.
    #[tokio::test]
    async fn a_list_that_loads_lets_commands_in_between() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let engine = offline(root);
        let sh = engine.shared.clone();
        let session = session_with_slots(root, "session-intake", 2).await;
        for i in 0..6u32 {
            let data = noise(u64::from(i) + 1, 20_000);
            listed_real(&engine, root, &format!("n{i}"), &[("a", data)], i).await;
        }
        let generation = sh.begin_load();
        let load = tokio::spawn(sh.clone().load_list(generation, session.clone()));
        let mut seen = HashSet::new();
        while !sh.unloaded().is_empty() {
            let _command = sh.my_turn().await;
            seen.insert(sh.unloaded().len());
            tokio::task::yield_now().await;
        }
        load.await.unwrap();
        assert!(seen.iter().any(|left| (1..6).contains(left)), "only {seen:?}");
        assert_eq!(session.with_torrents(|all| all.count()), 6);
        session.stop().await;
    }
}
