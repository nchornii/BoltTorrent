//! Commands on many torrents at once (the picked rows, "Pause all", the Web UI's lists): one
//! change of the list, one save, one look at the queue, and word on every torrent it could not
//! be done to. A command on one torrent is a list of one.

use super::*;

/// What a command on many torrents did.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Batch {
    /// The torrents it changed, by info hash.
    pub done: Vec<String>,
    /// Of these, the finished ones that had reached a share limit and now seed without any.
    pub unlimited: Vec<String>,
    /// Finished ones left as they were: past their share limits, they would stop again at once
    /// (issue #39). The window asks about them (`Engine::resume`, `Engine::pause_all`).
    pub past_limit: Vec<String>,
    /// Those that "Resume all" left as they are: paused each by itself, not with the others.
    pub own_pause: Vec<String>,
    /// The torrents it could not be done to, each with the reason.
    pub failed: Vec<(String, String)>,
    /// Of `done`, the removed ones some of whose files could not be deleted, each with what
    /// stays and why ("Removed from the list, but ...").
    pub left: Vec<(String, String)>,
}

impl Batch {
    pub(super) fn fail(&mut self, hash: &str, error: &anyhow::Error) {
        self.failed.push((hash.to_owned(), format!("{error:#}")));
    }

    pub(super) fn join(&mut self, other: Batch) {
        self.done.extend(other.done);
        self.unlimited.extend(other.unlimited);
        self.past_limit.extend(other.past_limit);
        self.own_pause.extend(other.own_pause);
        self.failed.extend(other.failed);
        self.left.extend(other.left);
    }

    /// The answer of a command on one torrent: its failure, if any.
    pub fn one(self) -> anyhow::Result<Self> {
        match self.failed.into_iter().next() {
            Some((_, why)) => Err(anyhow!(why)),
            None => Ok(Self {
                failed: Vec::new(),
                ..self
            }),
        }
    }
}

/// A torrent's name in the list, category and tags, as `set_torrents_meta` takes them.
#[derive(Debug, Clone)]
pub struct TorrentMeta {
    pub hash: String,
    /// None or empty: the torrent's own name.
    pub name: Option<String>,
    pub category: Option<String>,
    pub tags: Vec<String>,
}

/// What a resume does with a finished torrent that is past its share limits: started as it is,
/// it would stop again at once, or leave the list with an action that removes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PastLimit {
    /// One stopped at them seeds on without any, with no question: the Web API's `start`.
    SeedOn,
    /// It stays as it is and comes back in `Batch::past_limit`: the window asks.
    Tell,
    /// The answer to that question: it seeds on without any, whatever stopped it.
    Lift,
}

/// Which torrents a pause or a resume is for.
#[derive(Debug, Clone)]
pub(super) enum Which {
    /// One torrent, on purpose.
    One(String),
    Picked(Vec<String>),
    /// "Pause all" and "Resume all" of one network, or of both.
    All(Option<Kind>),
}

impl Which {
    fn named(mut hashes: Vec<String>) -> Self {
        match hashes.len() {
            1 => Which::One(hashes.remove(0)),
            _ => Which::Picked(hashes),
        }
    }
}

impl Engine {
    /// Pauses or resumes one torrent. Resuming a download that stopped at its share limit means
    /// seeding on without one (said in `Batch::unlimited`), unless the limit was raised since;
    /// resuming one in error starts it again from its saved pieces.
    pub fn pause_one(&self, hash: &str, paused: bool) -> Answer<Batch> {
        let which = Which::One(hash.to_owned());
        self.run(|sh| async move { sh.pause_many(which, paused, PastLimit::SeedOn).await?.one() })
    }

    /// Pauses or resumes the torrents named. Several at once: the ones done at their share limit
    /// are not paused by hand on top, and are resumed only when none of the others was paused,
    /// so "start these" over a mixed list does not take the limits off the finished ones.
    pub fn set_paused_many(&self, hashes: Vec<String>, paused: bool) -> Answer<Batch> {
        self.run(|sh| async move {
            sh.pause_many(Which::named(hashes), paused, PastLimit::SeedOn).await
        })
    }

    /// Resumes the torrents named for somebody at the window: every one of them but those past
    /// their share limits, which stay as they are and are told (`Batch::past_limit`), so one
    /// question can ask about them all. `seed_past_limits` is its answer.
    pub fn resume(&self, hashes: Vec<String>) -> Answer<Batch> {
        self.run(|sh| async move {
            sh.pause_many(Which::named(hashes), false, PastLimit::Tell).await
        })
    }

    /// Seeds the torrents named on without any share limit (said in `Batch::unlimited`),
    /// whatever had stopped them.
    pub fn seed_past_limits(&self, hashes: Vec<String>) -> Answer<Batch> {
        self.run(|sh| async move {
            sh.pause_many(Which::named(hashes), false, PastLimit::Lift).await
        })
    }

    /// Pauses every torrent that runs or waits (of `kind`, or of both networks), or resumes the
    /// ones it has paused: those paused each by itself stay so (`Batch::own_pause`), unless there
    /// are no others to resume. Those done at their limits or in error stay as they are, and so
    /// does one paused by hand that is past its limits (`Batch::past_limit`).
    pub fn pause_all(&self, kind: Option<Kind>, paused: bool) -> Answer<Batch> {
        self.run(|sh| async move { sh.pause_many(Which::All(kind), paused, PastLimit::Tell).await })
    }

    /// `recheck` for many.
    pub fn recheck_many(&self, hashes: Vec<String>) -> Answer<Batch> {
        self.run(|sh| async move {
            // An original a move of their files left goes now if it can.
            for hash in &hashes {
                sh.settle_left_now(hash).await;
            }
            sh.recheck_many(hashes).await
        })
    }

    /// `remove` for many. With `delete_files`, a torrent of Air is refused and stays.
    /// `attended`: somebody is at this computer to answer a question of Windows, see
    /// `remove_unattended`.
    pub fn remove_many(&self, hashes: Vec<String>, delete_files: bool, attended: bool) -> Answer<Batch> {
        self.run(|sh| async move { sh.remove_many(hashes, delete_files, attended).await })
    }

    /// `set_torrent_meta` for many.
    pub fn set_torrents_meta(&self, edits: Vec<TorrentMeta>) -> Answer<Batch> {
        self.run(|sh| async move { sh.set_meta_following(edits).await })
    }
}

/// What a pause or a resume does to one torrent; None when it stays as it is. `some_held`: one
/// of the torrents meant is plainly paused, not only done at its limit.
fn pause_step(
    seed: &Seed,
    which: &Which,
    paused: bool,
    errored: bool,
    some_held: bool,
) -> Option<Step> {
    let reason = seed.pause_reason;
    let at_limit = reason == Some(PauseReason::Ratio);
    let several = matches!(which, Which::Picked(_));
    if let Which::All(kind) = which {
        if kind.is_some_and(|k| k != seed.kind) {
            return None;
        }
        return if paused {
            (!errored && !at_limit && reason != Some(PauseReason::Manual)).then_some(Step::Pause)
        } else {
            (reason == Some(PauseReason::Manual)).then_some(Step::Resume)
        };
    }
    if paused {
        return (reason != Some(PauseReason::Manual) && !(several && at_limit))
            .then_some(Step::Pause);
    }
    if several && at_limit && some_held {
        return None;
    }
    if errored {
        return Some(Step::TryAgain);
    }
    // One waiting in the queue is told so by the queue; there is nothing to resume.
    (seed.paused && reason != Some(PauseReason::Queue)).then_some(Step::Resume)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Pause,
    Resume,
    /// Resume, and start it again after its error.
    TryAgain,
}

impl Shared {
    /// Direct downloads (issue #46) and torrents, each their own way.
    pub(super) async fn pause_many(
        self: &Arc<Self>,
        which: Which,
        paused: bool,
        past_limit: PastLimit,
    ) -> anyhow::Result<Batch> {
        let all = matches!(which, Which::All(_));
        let (directs, rest) = match which {
            Which::One(hash) if self.directs.has(&hash) => (vec![hash], None),
            Which::Picked(hashes) => {
                let (directs, rest) = self.split_directs(hashes);
                (directs, (!rest.is_empty()).then_some(Which::Picked(rest)))
            }
            Which::All(Some(Kind::Air)) | Which::One(_) => (Vec::new(), Some(which)),
            Which::All(_) => (self.direct_ids(), Some(which)),
        };
        let mut batch = self.pause_directs(&directs, paused, all);
        if let Some(which) = rest {
            batch.join(self.pause_torrents(which, paused, past_limit).await?);
        }
        Ok(batch)
    }

    async fn pause_torrents(
        &self,
        which: Which,
        paused: bool,
        past_limit: PastLimit,
    ) -> anyhow::Result<Batch> {
        if paused {
            // A check of a folder pointed at by hand stops: the torrent stays where it was.
            match &which {
                Which::One(hash) => self.stop_folder_checks(std::iter::once(hash.as_str())),
                Which::Picked(hashes) => self.stop_folder_checks(hashes.iter().map(String::as_str)),
                Which::All(_) => {}
            }
        }
        // Issue #50: said at once, and a pause stops the traffic, whatever holds the lock.
        let ticket = self.ask_pause(&which, paused);
        if paused {
            self.brake(&ticket).await;
        }
        let _guard = self.my_turn().await;
        // Started by name: if it still has to check its files, that check comes next.
        if !paused {
            match &which {
                Which::One(hash) => self.check_soon(hash),
                Which::Picked(hashes) => hashes.iter().for_each(|h| self.check_soon(h)),
                Which::All(_) => {}
            }
        }
        let sessions = self.view.lock().sessions.clone();
        for kind in [Kind::Air, Kind::Intake] {
            self.collected(kind);
        }
        let mut batch = Batch::default();
        let mut again = Vec::new();
        {
            let mut store = self.store.lock();
            let settings = store.settings.clone();
            let metadata = self.metadata.lock();
            let errored = self.errored();
            let wanted: Option<HashSet<&str>> = match &which {
                Which::One(hash) => Some(HashSet::from([hash.as_str()])),
                Which::Picked(hashes) => Some(hashes.iter().map(String::as_str).collect()),
                Which::All(_) => None,
            };
            let is_wanted = |s: &Seed| {
                wanted.as_ref().is_none_or(|w| w.contains(s.info_hash.as_str()))
            };
            if let Some(wanted) = &wanted {
                let known: HashSet<&str> = store
                    .seeds
                    .iter()
                    .filter(|s| is_wanted(s))
                    .map(|s| s.info_hash.as_str())
                    .collect();
                for hash in wanted.iter().filter(|h| !known.contains(*h)) {
                    batch.fail(hash, &anyhow!("Torrent not found in the list"));
                }
            }
            // Told or lifted, the ones at their limits are not left out without a word.
            let some_held = past_limit == PastLimit::SeedOn && store.seeds.iter().any(|s| {
                is_wanted(s)
                    && matches!(
                        s.pause_reason,
                        Some(PauseReason::Manual | PauseReason::DiskGuard | PauseReason::Session)
                    )
            });
            // "Resume all" undoes "Pause all": what was paused by itself before it waits on.
            let together = !paused && store.seeds.iter().any(|s| {
                let ours = matches!(which, Which::All(kind) if kind.is_none_or(|k| k == s.kind));
                ours && s.paused_with_all && s.found_part.is_none()
            });
            let mut before = Vec::new();
            for (at, seed) in store.seeds.iter_mut().enumerate() {
                if !is_wanted(seed) || ticket.overtaken(&seed.info_hash) {
                    continue;
                }
                if together && !seed.paused_with_all {
                    if pause_step(seed, &which, false, false, false).is_some() {
                        batch.own_pause.push(seed.info_hash.clone());
                    }
                    continue;
                }
                // A part of its files was found in a folder pointed at by hand: the rest downloads
                // there only when the user says so (`download_rest`).
                if !paused && seed.found_part.is_some() {
                    if !matches!(which, Which::All(_)) {
                        batch.fail(&seed.info_hash, &anyhow!(super::relocate::REST_FIRST));
                    }
                    continue;
                }
                let failed = errored.contains(&seed.info_hash);
                let Some(step) = pause_step(seed, &which, paused, failed, some_held) else {
                    continue;
                };
                let past = past_limit != PastLimit::SeedOn
                    && step != Step::Pause
                    && crate::share::stops_at_once(
                        seed,
                        selected_seed_bytes(seed, &metadata),
                        &settings,
                    );
                if past && past_limit == PastLimit::Tell && step == Step::Resume {
                    batch.past_limit.push(seed.info_hash.clone());
                    continue;
                }
                before.push((at, seed.clone()));
                if step == Step::Pause {
                    seed.forced = false;
                    seed.set_pause_reason(Some(PauseReason::Manual));
                    seed.paused_with_all = matches!(which, Which::All(_));
                } else if !past {
                    if past_limit == PastLimit::SeedOn
                        && resume_past_limits(seed, &metadata, &settings)
                    {
                        batch.unlimited.push(seed.info_hash.clone());
                    }
                    seed.set_pause_reason(None);
                } else if past_limit == PastLimit::Lift {
                    seed.clear_share_limits();
                    batch.unlimited.push(seed.info_hash.clone());
                    seed.set_pause_reason(None);
                }
                // Past its limits and in error, it is tried again with what held it: without
                // that it would stop once more the moment the error is gone.
                if step == Step::TryAgain {
                    again.push(seed.clone());
                }
                batch.done.push(seed.info_hash.clone());
            }
            if !before.is_empty()
                && let Err(e) = store.save()
            {
                for (at, seed) in before {
                    store.seeds[at] = seed;
                }
                return Err(e);
            }
        }
        if paused {
            // The list has it now; the queue below may still start others.
            ticket.all_done();
        }
        for seed in again {
            if let Some(session) = sessions.get(seed.kind) {
                self.try_again(session, &seed).await;
            }
        }
        if !paused && !matches!(which, Which::All(_)) {
            // Started by name while the start has not loaded them yet: they go in now.
            self.load_now(&batch.done).await;
        }
        self.decide(&sessions).await;
        // What the window hears next is what came of it.
        drop(ticket);
        self.save_events();
        self.publish();
        Ok(batch)
    }

    /// The torrents in error: the ones that never got into their session too.
    fn errored(&self) -> HashSet<String> {
        let faults = self.seed_errors.lock();
        let telemetry = self.telemetry.lock();
        let failed = telemetry.observed.iter().filter(|(_, o)| o.errored);
        faults.keys().chain(failed.map(|(h, _)| h)).cloned().collect()
    }

    /// Notes a pause or a resume for the torrents it will change, as the list has them now: what
    /// comes of it is decided when its turn comes.
    fn ask_pause(&self, which: &Which, paused: bool) -> asked::Ticket<'_> {
        let what = if paused { Asked::Pause } else { Asked::Start };
        let errored = self.errored();
        let torrents: Vec<(String, bool)> = {
            let store = self.store.lock();
            let named: Option<HashSet<&str>> = match which {
                Which::One(hash) => Some(HashSet::from([hash.as_str()])),
                Which::Picked(hashes) => Some(hashes.iter().map(String::as_str).collect()),
                Which::All(_) => None,
            };
            let meant = |s: &&Seed| match (&named, which) {
                (Some(named), _) => named.contains(s.info_hash.as_str()),
                (None, Which::All(Some(kind))) => s.kind == *kind,
                (None, _) => true,
            };
            // "Resume all" leaves alone what was paused by itself, when there are others.
            let together = !paused
                && named.is_none()
                && store.seeds.iter().filter(meant).any(|s| s.paused_with_all && s.found_part.is_none());
            store
                .seeds
                .iter()
                .filter(meant)
                .filter(|s| !together || s.paused_with_all)
                .map(|s| {
                    let failed = errored.contains(&s.info_hash);
                    let changes = pause_step(s, which, paused, failed, false).is_some();
                    (s.info_hash.clone(), changes)
                })
                .collect()
        };
        self.asked.ask(what, torrents)
    }

    /// Those of `hashes` that are in the list, as `AskedFor::ask` takes them.
    pub(super) fn in_list<'h>(
        &self,
        hashes: impl IntoIterator<Item = &'h str>,
    ) -> Vec<(String, bool)> {
        let store = self.store.lock();
        let known: HashSet<&str> = store.seeds.iter().map(|s| s.info_hash.as_str()).collect();
        hashes.into_iter().filter(|h| known.contains(h)).map(|h| (h.to_owned(), true)).collect()
    }

    /// Starts a torrent in error again the way a start of the program does: from the pieces it
    /// is known to have, without reading every byte. Its error comes back when the cause is
    /// still there.
    async fn try_again(&self, session: &Arc<Session>, seed: &Seed) {
        let hash = &seed.info_hash;
        let retry = async {
            let id = Id20::from_str(hash).map_err(|e| anyhow!("{e}"))?;
            if let Some(handle) = session.get(TorrentIdOrHash::Hash(id)) {
                let stats = handle.stats();
                if !matches!(stats.state, TorrentStatsState::Error) {
                    // It could not be paused or resumed: the queue does that again now.
                    return Ok(());
                }
                // Air's files did not match when they were checked: that is what the saved
                // pieces say, so only another check can find them mended.
                if stats.error.is_some_and(|e| e.contains("do not match the torrent")) {
                    session.delete(TorrentIdOrHash::Hash(id), false).await?;
                } else {
                    session
                        .forget_keep_fastresume(TorrentIdOrHash::Hash(id))
                        .await?;
                }
            } else if seed.kind == Kind::Intake {
                // It never got into the session: its files may be another download's.
                let (_, meta) = read_seed_metainfo(seed)?;
                self.check_seed_paths(seed, &meta)?;
            }
            self.seed_errors.lock().remove(hash);
            self.telemetry.lock().observed.remove(hash);
            self.attach(session, seed, Vec::new(), false).await;
            anyhow::Ok(())
        };
        // Before the attempt, so that the same failure is told again.
        self.seed_errors.lock().remove(hash);
        if let Err(e) = retry.await {
            self.record_fault(seed, e);
        }
    }

    /// After a command that has saved its change: the queue decides, the window hears of it.
    pub(super) async fn settle(&self, sessions: &Sessions) {
        self.decide(sessions).await;
        self.save_events();
        self.publish();
    }

    /// The queue decides for both networks.
    async fn decide(&self, sessions: &Sessions) {
        for kind in [Kind::Air, Kind::Intake] {
            let session = sessions.get(kind);
            if let Some(session) = session {
                self.collect(kind, session);
            }
            self.reconcile(kind, session).await;
        }
    }

    async fn recheck_many(&self, hashes: Vec<String>) -> anyhow::Result<Batch> {
        let ticket = self.asked.ask(Asked::Check, self.in_list(hashes.iter().map(String::as_str)));
        let mut batch = Batch::default();
        // One at a time (issue #50): another command goes in between, and one paused meanwhile
        // is not checked.
        for hash in hashes {
            let _guard = self.my_turn().await;
            if ticket.overtaken(&hash) {
                continue;
            }
            match self.check_again(&hash).await {
                Ok(_) => batch.done.push(hash.clone()),
                Err(e) => batch.fail(&hash, &e),
            }
            ticket.done(&hash);
        }
        let _guard = self.my_turn().await;
        let sessions = self.view.lock().sessions.clone();
        self.settle(&sessions).await;
        self.save().await?;
        Ok(batch)
    }

    async fn remove_many(
        self: &Arc<Self>,
        hashes: Vec<String>,
        delete_files: bool,
        attended: bool,
    ) -> anyhow::Result<Batch> {
        let (directs, hashes) = self.split_directs(hashes);
        let removed = self.remove_directs(directs, delete_files, attended).await;
        if hashes.is_empty() {
            return Ok(removed);
        }
        // As in `remove`: closing the program waits for the files, which go without the lock.
        let _in_flight = self.moves_in_flight.read().await;
        let (mut batch, deletions) = self.take_off(hashes, delete_files, attended).await?;
        for deletion in deletions {
            let hash = deletion.seed.info_hash.clone();
            if let Err(e) = self.delete_content(Some(deletion)).await {
                batch.left.push((hash, format!("{e:#}")));
            }
        }
        batch.join(removed);
        Ok(batch)
    }

    /// Takes the torrents off the list, with `op_lock` held. Their files are left to
    /// `delete_content`.
    pub(super) async fn take_off(
        &self,
        hashes: Vec<String>,
        delete_files: bool,
        attended: bool,
    ) -> anyhow::Result<(Batch, Vec<placing::Deletion>)> {
        let _guard = self.my_turn().await;
        ensure!(!self.shutdown.is_cancelled(), "Engine stopped");
        let sessions = self.view.lock().sessions.clone();
        for kind in [Kind::Air, Kind::Intake] {
            self.collected(kind);
        }
        let mut batch = Batch::default();
        let mut going: HashMap<String, Option<placing::Deletion>> = HashMap::new();
        for hash in hashes {
            match self.removal_of(&hash, delete_files, attended) {
                Ok(deletion) => {
                    going.insert(hash, deletion);
                }
                Err(e) => batch.fail(&hash, &e),
            }
        }
        let mut deletions = Vec::new();
        if going.is_empty() {
            return Ok((batch, deletions));
        }
        // What the window takes off without its files can come back (`undo`), to its own place.
        let keep = attended && !delete_files;
        let gone: Vec<(usize, Seed)> = {
            let mut store = self.store.lock();
            let all = std::mem::take(&mut store.seeds);
            let (gone, kept): (Vec<_>, Vec<_>) = all
                .iter()
                .cloned()
                .enumerate()
                .partition(|(_, s)| going.contains_key(&s.info_hash));
            store.seeds = kept.into_iter().map(|(_, s)| s).collect();
            if let Err(e) = store.save() {
                store.seeds = all;
                return Err(e);
            }
            gone
        };
        let now = Instant::now();
        for (at, seed) in gone {
            let deletion = going.remove(&seed.info_hash).flatten();
            let session = sessions.get(seed.kind);
            self.after_removal(&seed, session, deletion.as_ref(), keep.then_some((at, now))).await;
            deletions.extend(deletion);
            batch.done.push(seed.info_hash);
        }
        self.settle(&sessions).await;
        Ok((batch, deletions))
    }

    /// The names, categories and tags in one change of the list. `Vec<(hash, old category)>`:
    /// the torrents that have another category now.
    pub(super) async fn set_meta_many(
        &self,
        edits: Vec<TorrentMeta>,
    ) -> anyhow::Result<(Batch, Vec<(String, Option<String>)>)> {
        let _guard = self.op_lock.lock().await;
        let mut batch = Batch::default();
        let mut moved = Vec::new();
        {
            let mut store = self.store.lock();
            // The store first, as everywhere.
            let metadata = self.metadata.lock();
            let categories: HashSet<String> = {
                let list = &store.settings.categories;
                list.iter().map(|c| c.name.clone()).collect()
            };
            let places: HashMap<String, usize> = {
                let seeds = store.seeds.iter().enumerate();
                seeds.map(|(at, s)| (s.info_hash.clone(), at)).collect()
            };
            let mut before = Vec::new();
            for edit in edits {
                let category = edit
                    .category
                    .map(|c| c.trim().to_owned())
                    .filter(|c| !c.is_empty());
                if let Some(category) = category.as_ref().filter(|c| !categories.contains(*c)) {
                    let e = anyhow!("There is no category \"{category}\". Add it in Settings first");
                    batch.fail(&edit.hash, &e);
                    continue;
                }
                let Some(&at) = places.get(&edit.hash) else {
                    batch.fail(&edit.hash, &anyhow!("Torrent not found in the list"));
                    continue;
                };
                let mut tags: Vec<String> = Vec::new();
                for tag in edit.tags.iter().map(|t| t.trim()).filter(|t| !t.is_empty()) {
                    if !tags.iter().any(|t| t == tag) {
                        tags.push(tag.to_owned());
                    }
                }
                let st = &mut *store;
                let seed = &mut st.seeds[at];
                let old = seed.clone();
                let recategorized = seed.category != category;
                if recategorized {
                    moved.push((edit.hash.clone(), seed.category.clone()));
                }
                seed.display_name = edit
                    .name
                    .as_deref()
                    .map(str::trim)
                    .filter(|n| !n.is_empty() && *n != seed.name)
                    .map(str::to_owned);
                seed.category = category;
                seed.tags = tags;
                if recategorized {
                    keep_from_category_removal(&old, seed, &metadata, &st.settings);
                }
                before.push((at, old));
                batch.done.push(edit.hash);
            }
            drop(metadata);
            if !before.is_empty()
                && let Err(e) = store.save()
            {
                for (at, seed) in before.into_iter().rev() {
                    store.seeds[at] = seed;
                }
                return Err(e);
            }
        }
        if !moved.is_empty() {
            // A download without speed limits of its own takes its new category's.
            let hashes: HashSet<String> = moved.iter().map(|(h, _)| h.clone()).collect();
            self.apply_speed_limits(Some(&hashes));
        }
        self.publish();
        Ok((batch, moved))
    }
}

/// A download moved to another category is never removed at once by the new category's
/// action: one already past the new category's limits, which its old category did not remove,
/// keeps seeding with "stop" as its own action (as "Only from now on" keeps them when the
/// global action changes). Moving a torrent is quick to do by mistake (a drag, a menu), and its
/// files must not go with it.
fn keep_from_category_removal(
    old: &Seed,
    seed: &mut Seed,
    metadata: &HashMap<String, Arc<Metainfo>>,
    settings: &EngineSettings,
) {
    let bytes = selected_seed_bytes(seed, metadata);
    let now = crate::share::due_removal(seed, bytes, settings);
    if now.is_some() && crate::share::due_removal(old, bytes, settings).is_none() {
        seed.share.action = Some(crate::share::ShareAction::Stop);
        tracing::info!(
            "\"{}\" is past the limits of its new category, whose action would remove it: it \
             stops seeding instead",
            seed.shown_name()
        );
    }
}

/// Resuming a torrent that stopped at its share limit means seeding on without any, if it is
/// still over one. A limit raised since then stays: there is seeding to do up to it.
pub(super) fn resume_past_limits(
    seed: &mut Seed,
    metadata: &HashMap<String, Arc<Metainfo>>,
    settings: &EngineSettings,
) -> bool {
    let over = seed.pause_reason == Some(PauseReason::Ratio)
        && seed_limit_reached(seed, selected_seed_bytes(seed, metadata), settings);
    if over {
        seed.clear_share_limits();
    }
    over
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seed(reason: Option<PauseReason>) -> Seed {
        let mut seed = Seed {
            info_hash: "a".into(),
            kind: Kind::Intake,
            ..Seed::default()
        };
        seed.set_pause_reason(reason);
        seed
    }

    /// Who is touched by each command, by what stopped the torrent.
    #[test]
    fn each_command_takes_its_own_torrents() {
        use PauseReason::*;
        use Step::*;
        let one = Which::One("a".into());
        let picked = Which::Picked(vec!["a".into(), "b".into()]);
        let all = Which::All(None);
        // (why it stands, errored) → one, several with one paused by hand, several without, all
        let rows = [
            (None, false, [Some(Pause), Some(Pause), Some(Pause)], [None, None, None, None]),
            (Some(Queue), false, [Some(Pause), Some(Pause), Some(Pause)], [None, None, None, None]),
            (
                Some(Manual),
                false,
                [None, None, None],
                [Some(Resume), Some(Resume), Some(Resume), Some(Resume)],
            ),
            (
                Some(DiskGuard),
                false,
                [Some(Pause), Some(Pause), Some(Pause)],
                [Some(Resume), Some(Resume), Some(Resume), None],
            ),
            // Done at its limit: only on purpose.
            (
                Some(Ratio),
                false,
                [Some(Pause), None, None],
                [Some(Resume), None, Some(Resume), None],
            ),
            // In error: "all" leaves it alone, starting it tries again.
            (
                None,
                true,
                [Some(Pause), Some(Pause), None],
                [Some(TryAgain), Some(TryAgain), Some(TryAgain), None],
            ),
        ];
        for (reason, errored, pause, resume) in rows {
            let s = seed(reason);
            let step = |which, paused, held| pause_step(&s, which, paused, errored, held);
            let what = format!("{reason:?}, errored {errored}");
            assert_eq!([step(&one, true, false), step(&picked, true, true), step(&all, true, true)], pause, "pause, {what}");
            assert_eq!(
                [
                    step(&one, false, false),
                    step(&picked, false, true),
                    step(&picked, false, false),
                    step(&all, false, true)
                ],
                resume,
                "resume, {what}"
            );
        }
        let air = Which::All(Some(Kind::Air));
        assert_eq!(pause_step(&seed(None), &air, true, false, false), None);
    }

    #[test]
    fn a_limit_raised_since_the_stop_is_kept() {
        let mut settings = EngineSettings {
            default_ratio_limit: Some(2.0),
            ..EngineSettings::default()
        };
        let stopped = || {
            let mut s = seed(Some(PauseReason::Ratio));
            s.total_bytes = 100;
            s.uploaded_total = 210;
            s.share.ratio_global = true;
            s
        };
        let none = HashMap::new();
        let mut s = stopped();
        assert!(resume_past_limits(&mut s, &none, &settings));
        assert!(!s.share.ratio_global && s.ratio_limit.is_none(), "no limit at all");

        settings.default_ratio_limit = Some(5.0);
        let mut s = stopped();
        assert!(!resume_past_limits(&mut s, &none, &settings));
        assert!(s.share.ratio_global, "it seeds up to the new limit");
        // Running: there is nothing to take off.
        let mut s = stopped();
        s.set_pause_reason(None);
        settings.default_ratio_limit = Some(1.0);
        assert!(!resume_past_limits(&mut s, &none, &settings));
        assert!(s.share.ratio_global);
    }
}
