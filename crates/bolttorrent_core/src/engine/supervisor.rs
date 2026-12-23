//! The loop that keeps both sessions as they should be, and what stops and starts them.
//! Air's half of it is the kill switch (the second layer in `engine.rs`): the adapter gone or
//! changed, its session is stopped at once, also while a long command holds `op_lock` (`cut_off`).

use super::*;
use crate::known_vpn::Verdict;

/// How often the chart's long history is written: losing the last minutes of it to a power cut
/// costs little.
const TREND_EVERY: Duration = Duration::from_secs(600);

/// Restarts of the sessions put off while settings change together.
#[derive(Default)]
pub(super) struct HeldRestarts {
    depth: u32,
    /// One per session, with the first reason given.
    pub(super) pending: Vec<(Kind, String)>,
}

/// While it lives, a setting that needs a session restarted is saved at once and the restart
/// waits: `finish` (or the drop) restarts each session once. One `app/setPreferences` with the
/// port, DHT and encryption restarted Intake three times, and each restart attaches the whole
/// list again (issue #6).
pub struct RestartHold {
    shared: Option<Arc<Shared>>,
    handle: tokio::runtime::Handle,
}

impl RestartHold {
    pub async fn finish(mut self) {
        if let Some(sh) = self.shared.take() {
            let _ = self.handle.spawn(async move { sh.release_restarts().await }).await;
        }
    }
}

impl Drop for RestartHold {
    fn drop(&mut self) {
        // A request dropped half-way (the client went away) must not leave restarts held.
        if let Some(sh) = self.shared.take() {
            self.handle.spawn(async move { sh.release_restarts().await });
        }
    }
}

impl Engine {
    /// Settings changed together restart each session once, when the hold ends.
    pub fn hold_restarts(&self) -> RestartHold {
        self.shared.held_restarts.lock().depth += 1;
        RestartHold {
            shared: Some(self.shared.clone()),
            handle: self.handle.clone(),
        }
    }

    /// Stops both sessions and saves state. Call before the program exits.
    pub async fn shutdown(&self) {
        self.shared.shutdown.cancel();
        self.finish_shutdown().await;
        self.drain_moves().await;
    }

    /// Limit the network goodbye, never the copy, rollback or commit of a file move.
    pub async fn shutdown_with_timeout(&self, wait: Duration) {
        self.shared.shutdown.cancel();
        self.save_now();
        if tokio::time::timeout(wait, self.finish_shutdown())
            .await
            .is_err()
        {
            tracing::warn!("The sessions did not close in {} s", wait.as_secs());
        }
        self.drain_moves().await;
    }

    async fn finish_shutdown(&self) {
        self.shared.finish_directs().await;
        let task = self.shared.supervisor.lock().take();
        if let Some(task) = task {
            let _ = task.await;
        }
        self.stop_extras().await;
    }

    /// Whether a download's files are on their way to another folder now. `shutdown` waits for that,
    /// and between two disks it can take an hour.
    pub fn moves_running(&self) -> bool {
        self.shared.moves_in_flight.try_write().is_err()
    }

    /// BoltTorrent quits as soon as `moves_running` is over: finished downloads that wait for
    /// their move stay where they are, and move after the next start.
    pub fn hold_new_moves(&self) {
        self.shared.moves_held.store(true, Ordering::SeqCst);
    }

    async fn drain_moves(&self) {
        // No new move can start after cancellation. Do not hold op_lock here: each
        // move needs it once more to save its new path or roll the files back.
        let _drained = self.shared.moves_in_flight.write().await;
    }
}

impl Shared {
    /// The peers and trackers have forgotten this computer while it slept: every running
    /// torrent announces and looks in the DHT now, and the router forwards the port again.
    fn after_sleep(&self) {
        tracing::info!("The computer was asleep: announcing again");
        let sessions = self.view.lock().sessions.clone();
        for session in [sessions.air, sessions.intake].into_iter().flatten() {
            if let Some(dht) = session.get_dht() {
                dht.wake();
            }
            session.with_torrents(|all| {
                for (_, handle) in all {
                    if handle.live().is_some() {
                        handle.reannounce();
                    }
                }
            });
        }
        self.extras.forward_again();
    }

    /// The checks below change the sessions, so they wait for `op_lock`, and a long command or a
    /// session that starts with a long list can hold it for many seconds. A session whose adapter is
    /// gone or changed does not wait: while the lock is held, it is cancelled from here, which closes
    /// its sockets at once. What goes with a stop, and a new session, comes with the check.
    async fn watch_adapters(&self) {
        let mut look = tokio::time::interval(Duration::from_millis(self.cfg.check_interval_ms.max(100)));
        look.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tokio::select! {
                _ = self.shutdown.cancelled() => return,
                _ = look.tick() => {}
            }
            if self.op_lock.try_lock().is_err() {
                self.cut_off();
            }
            self.follow_the_way();
        }
    }

    /// Cancels the sessions whose adapter is not what they were bound to. One that a command under
    /// way is about to stop for another adapter may be hit too: it goes in any case.
    fn cut_off(&self) {
        let (air, intake) = {
            let v = self.view.lock();
            let air = match &v.link {
                Link::Up { adapter, .. } => v.sessions.air.clone().map(|s| (adapter.clone(), s)),
                _ => None,
            };
            (air, v.intake_binding.clone().zip(v.sessions.intake.clone()))
        };
        if let Some((bound, session)) = air
            && !session.cancellation_token().is_cancelled()
            && !self.probe.probe().is_ok_and(|now| bound.same_for_air(&now, self.cfg.ipv6))
        {
            tracing::warn!("Air's adapter is gone or changed while a command is under way: stopping Air at once");
            session.cancellation_token().cancel();
        }
        if let Some((bound, session)) = intake
            && !session.cancellation_token().is_cancelled()
            && !self.binding_holds(&bound)
        {
            tracing::warn!("The downloads' adapter is gone or changed while a command is under way: stopping them at once");
            session.cancellation_token().cancel();
        }
    }

    /// The adapter chosen for downloads is as it was when their session was bound to it.
    fn binding_holds(&self, bound: &IntakeBinding) -> bool {
        self.intake_binding().is_ok_and(|now| now.is_some_and(|now| bound.still_holds(&now)))
    }

    async fn check_link(self: &Arc<Self>) {
        let _guard = self.op_lock.lock().await;
        if self.shutdown.is_cancelled() {
            return;
        }
        // Before the adapter is asked about: `cut_off` may cancel the session in between, and an
        // answer from before that would start Air again on an adapter that has just gone.
        let (current, cut) = {
            let v = self.view.lock();
            match (&v.link, &v.sessions.air) {
                (Link::Up { adapter, .. }, Some(s)) => {
                    (Some(adapter.clone()), s.cancellation_token().is_cancelled())
                }
                _ => (None, false),
            }
        };
        // Asked with the lock held: what was seen before waiting for it may be the adapter Air
        // was bound to before the user chose another, and Air would start on the old one.
        match (current, self.probe.probe()) {
            (Some(cur), Ok(now)) if !cut && cur.same_for_air(&now, self.cfg.ipv6) => {
                #[cfg(target_os = "linux")]
                {
                    // Routes change while the adapter stays.
                    let past = adapter::answers_past(&now, self.cfg.ipv6);
                    self.view.lock().air_answers_past = past;
                }
                // Whose connection it is may be known only now.
                if matches!(self.judge_air_vpn(&now), Some(Verdict::Ask(_))) {
                    self.stop_session(Kind::Air, "Adapter address changed").await;
                    self.start_air(now).await;
                    return;
                }
                if cur != now
                    && let Link::Up { adapter, .. } = &mut self.view.lock().link
                {
                    *adapter = now;
                }
            }
            (Some(_), Ok(now)) => {
                self.adapter_lost("Adapter address changed");
                self.stop_session(Kind::Air, "Adapter address changed")
                    .await;
                self.start_air(now).await;
            }
            (Some(_), Err(reason)) => {
                self.adapter_lost(&reason);
                self.stop_session(Kind::Air, &reason).await;
            }
            (None, Ok(now)) => {
                let due = self
                    .next_air_start_after
                    .lock()
                    .map(|t| Instant::now() >= t)
                    .unwrap_or(true);
                if due {
                    self.start_air(now).await;
                }
            }
            (None, Err(reason)) => {
                *self.adapter_was_down.lock() = true;
                let mut v = self.view.lock();
                v.air_question = None;
                v.link = Link::Waiting { reason };
            }
        }
    }

    async fn check_intake(self: &Arc<Self>) {
        let name = self.store.lock().settings.intake_adapter.clone();
        let dns_known = match name {
            Some(name) => adapter::dns_known(&name, Duration::from_millis(200)).await,
            None => true,
        };
        let _guard = self.op_lock.lock().await;
        let due = self
            .next_intake_start_after
            .lock()
            .is_none_or(|t| Instant::now() >= t);
        if self.shutdown.is_cancelled() {
            return;
        }
        match self.session(Kind::Intake) {
            None if due && dns_known => self.start_intake().await,
            None => {}
            Some(session) => {
                let bound = self.view.lock().intake_binding.clone();
                // `cut_off`: the adapter may be back, its session is not.
                let cut = session.cancellation_token().is_cancelled();
                if bound.is_some_and(|b| cut || !self.binding_holds(&b)) {
                    if dns_known {
                        self.restart_session(Kind::Intake, "The adapter changed").await;
                    } else {
                        // Its start waits for the new DNS servers, a second or two.
                        self.stop_session(Kind::Intake, "The adapter changed").await;
                    }
                }
            }
        }
    }

    pub(super) async fn stop_session(&self, kind: Kind, reason: &str) {
        let session = {
            let mut v = self.view.lock();
            match kind {
                Kind::Air => {
                    v.link = Link::Waiting {
                        reason: reason.to_owned(),
                    };
                    v.air_up_since_unix = None;
                    v.air_question = None;
                    #[cfg(target_os = "linux")]
                    {
                        v.air_held_port = None;
                    }
                    v.sessions.air.take()
                }
                Kind::Intake => {
                    v.intake_link = IntakeLink::Starting {
                        reason: reason.to_owned(),
                    };
                    v.intake_up_since_unix = None;
                    v.intake_binding = None;
                    v.sessions.intake.take()
                }
            }
        };
        if kind == Kind::Intake {
            // What was still to go into it waits for the next session.
            self.end_load();
        }
        if let Some(session) = session {
            tracing::info!(?kind, "stopping session: {reason}");
            // Cancel first: everything stops now. `stop` then pauses torrents and waits a bit.
            session.cancellation_token().cancel();
            self.collect(kind, &session);
            self.publish();
            session.stop().await;
            self.collect(kind, &session);
            self.reset_observations(kind);
        }
        // Its spells of uploading end with it (closing the app included).
        self.telemetry.lock().close_spells(kind);
        self.flush_sample();
        self.save_logged().await;
    }

    /// Stops a running session and starts it again with the current settings. Air restarts
    /// only while it runs (otherwise the supervisor starts it when the adapter is up).
    /// Call with `op_lock` held.
    pub(super) async fn restart_session(self: &Arc<Self>, kind: Kind, reason: &str) {
        if kind == Kind::Air && self.session(Kind::Air).is_none() {
            return;
        }
        {
            let mut held = self.held_restarts.lock();
            if held.depth > 0 {
                if !held.pending.iter().any(|(k, _)| *k == kind) {
                    held.pending.push((kind, reason.to_owned()));
                }
                return;
            }
        }
        match kind {
            Kind::Air => {
                self.stop_session(Kind::Air, reason).await;
                self.resume_air().await;
            }
            Kind::Intake => {
                self.stop_session(Kind::Intake, reason).await;
                self.start_intake().await;
            }
        }
    }

    /// The last hold of `Engine::hold_restarts` let go: each session asked for restarts once.
    async fn release_restarts(self: &Arc<Self>) {
        let pending = {
            let mut held = self.held_restarts.lock();
            held.depth = held.depth.saturating_sub(1);
            if held.depth > 0 {
                return;
            }
            std::mem::take(&mut held.pending)
        };
        if pending.is_empty() {
            return;
        }
        let _guard = self.op_lock.lock().await;
        if self.shutdown.is_cancelled() {
            return;
        }
        for (kind, reason) in pending {
            self.restart_session(kind, &reason).await;
        }
        self.publish();
    }

    pub(super) async fn resume_air(self: &Arc<Self>) {
        match self.probe.probe() {
            Ok(adapter) => self.start_air(adapter).await,
            Err(reason) => {
                self.adapter_lost(&reason);
                self.view.lock().link = Link::Waiting { reason };
            }
        }
    }

    pub(super) fn adapter_lost(&self, reason: &str) {
        *self.adapter_was_down.lock() = true;
        self.link_event(EventKind::AdapterLost, Kind::Air, reason);
    }
}

pub(super) async fn supervise(sh: Arc<Shared>) {
    // Publishing and saving run in their own task: the link loop below may spend seconds
    // starting a session, and a `select!` would cancel that work half-way.
    let background = tokio::spawn({
        let sh = sh.clone();
        async move {
            // Two snapshots a second, evenly: `tick` publishes on the whole seconds (after it has
            // collected the counters), this one on the halves in between. A 500 ms interval of
            // its own met the tick on every whole second and built the snapshot twice there.
            // The half ones are for the eye: nobody looks, and there are none.
            let second = Duration::from_secs(1);
            let now = tokio::time::Instant::now();
            let mut publish = tokio::time::interval_at(now + second / 2, second);
            publish.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            let mut sample = tokio::time::interval_at(now + second, second);
            sample.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            let mut save = tokio::time::interval(Duration::from_secs(30));
            save.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            let mut trend = tokio::time::interval_at(now + TREND_EVERY, TREND_EVERY);
            trend.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                tokio::select! {
                    _ = sh.shutdown.cancelled() => break,
                    _ = publish.tick() => if sh.watched.load(Ordering::Relaxed) {
                        sh.publish()
                    },
                    _ = sample.tick() => sh.tick().await,
                    _ = save.tick() => sh.save_logged().await,
                    _ = trend.tick() => {
                        let sh = sh.clone();
                        tokio::task::spawn_blocking(move || {
                            sh.save_trend();
                            sh.save_peers(false);
                        });
                    }
                }
            }
        }
    });

    // The blocklist may come over the network: the sessions start with the copy of last time
    // and take the new one when it is loaded.
    sh.load_blocklist_copy().await;
    tokio::spawn({
        let sh = sh.clone();
        async move { sh.keep_blocklist().await }
    });
    // Beside the loop below, which waits for whatever command is under way.
    tokio::spawn({
        let sh = sh.clone();
        async move { sh.watch_adapters().await }
    });
    tokio::spawn({
        let sh = sh.clone();
        async move { sh.pass_checks_on().await }
    });
    // Air first: its list is the user's own releases and short, while Intake may attach
    // thousands of torrents, and Air's seeding waited for all of them.
    sh.check_link().await;
    sh.check_intake().await;
    let period = Duration::from_millis(sh.cfg.check_interval_ms.max(100));
    let mut check = tokio::time::interval(period);
    check.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        let before = SystemTime::now();
        tokio::select! {
            _ = sh.shutdown.cancelled() => break,
            _ = check.tick() => {}
        }
        if slept(before, SystemTime::now(), period) {
            sh.after_sleep();
        }
        // Not inside `select!`: this must run to the end.
        sh.check_link().await;
        sh.check_intake().await;
    }
    let _ = background.await;
    let _guard = sh.op_lock.lock().await;
    let peers = sh.clone();
    let _ = tokio::task::spawn_blocking(move || peers.save_peers(true)).await;
    tokio::join!(
        sh.stop_session(Kind::Air, "BoltTorrent closed"),
        sh.stop_session(Kind::Intake, "BoltTorrent closed"),
    );
    sh.publish();
    drop(_guard);
    let _ = tokio::task::spawn_blocking(move || sh.save_trend()).await;
}

/// Whether the computer slept during a wait of `period` (a clock set forward looks the same and
/// does no harm).
fn slept(before: SystemTime, now: SystemTime, period: Duration) -> bool {
    now.duration_since(before)
        .is_ok_and(|waited| waited > period + Duration::from_secs(30))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_gap_in_a_short_wait_is_sleep() {
        let before = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
        let second = Duration::from_secs(1);
        let after = |secs| slept(before, before + Duration::from_secs(secs), second);
        assert!(!after(1) && !after(20), "a slow computer");
        assert!(after(60) && after(8 * 3600));
        assert!(!slept(before, before - second, second), "the clock was set back");
    }

    /// Settings changed together put their restarts off and restart each session once; a hold
    /// that is dropped (a request the client left) lets go too (issue #6).
    #[tokio::test]
    async fn settings_changed_together_restart_a_session_once() {
        let dir = tempfile::tempdir().unwrap();
        let engine = offline_in(dir.path());
        let sh = engine.shared.clone();
        let outer = engine.hold_restarts();
        let inner = engine.hold_restarts();
        for reason in ["Changing the port", "Changing the network settings", "Changing the proxy"] {
            sh.restart_session(Kind::Intake, reason).await;
        }
        // Air has no session here: nothing to restart.
        sh.restart_session(Kind::Air, "Changing the peer limit").await;
        let pending = sh.held_restarts.lock().pending.clone();
        assert_eq!(pending, [(Kind::Intake, "Changing the port".to_owned())]);
        inner.finish().await;
        assert_eq!(sh.held_restarts.lock().pending.len(), 1, "the outer hold still holds");
        // Not started for real in a test: the restart would open a session on the network.
        sh.held_restarts.lock().pending.clear();
        drop(outer);
        for _ in 0..50 {
            if sh.held_restarts.lock().depth == 0 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert_eq!(sh.held_restarts.lock().depth, 0);
    }
}
