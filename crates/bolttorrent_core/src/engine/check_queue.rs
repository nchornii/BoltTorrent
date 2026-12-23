//! One line of checks for the whole program (issues #6, #10, #17). The files of at most
//! `Behaviour::max_checking` torrents are read at once, downloads and Air together: a hard disk
//! read by several checks at once seeks between them, and a check of a big torrent takes hours.
//! The free places go first to what the user asked for, then to Air (seeding through the VPN
//! starts first, as at a start, #11), then to the downloads with a saved bitfield (a short
//! sample), then to the full checks. Within each background group the checks expected to read
//! the fewest bytes go first, so many small torrents can seed while a big one checks (#26).
//! Each network's turn comes: Air's list is the user's own releases, and asked checks are the
//! ones the user just asked for. A check under way is never paused for another: it would start
//! again from the first piece.
//!
//! While downloads of a drive are still to be opened at a start (`load.rs`), no full check begins there but
//! one the user asked for: it would hold the drive for hours, and the list with it (issue #62). A
//! short check that finds its torrent has to be read whole ends and comes back into the line as a
//! full one (`ManagedTorrent::needs_full_check`).
//!
//! Only the count and the order are shared: each session starts its own torrents, in its own
//! network, when the queue decides for that session (`Shared::reconcile`), and a check that ends
//! passes its place on at once (`Shared::pass_checks_on`).

use super::*;

/// How long after the end of a check the next ones start: those that end together are looked at
/// together, and a look at a long list is no more than a part of the processor's time.
const NEXT_CHECKS: Duration = Duration::from_millis(20);

/// A torrent waiting for its check, as `checks_to_start` sees it.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct CheckWait {
    /// The user asked for it: added, rechecked, started or "Check first".
    pub(super) asked: bool,
    /// Air's: its check comes before the downloads' own.
    pub(super) air: bool,
    /// It has a saved bitfield: its check reads a sample, not every piece.
    pub(super) sample: bool,
    /// Its bitfield was confirmed in this run: it reads nothing and takes no check.
    pub(super) trusted: bool,
    /// None of its files are on the disk (issue #32): it reads nothing and takes no check.
    pub(super) nothing_to_read: bool,
    /// Some of its pieces may be known to be missing (issue #32): it need not wait for its check
    /// with those (`rest.rs`).
    pub(super) may_start_first: bool,
    /// Estimated bytes to read, used only to order background checks.
    pub(super) bytes: u64,
    /// Downloads on its drive are still to be opened (issue #62): it waits for them when it reads
    /// every piece and nobody asked for it.
    pub(super) drive_opens: bool,
}

impl CheckWait {
    /// It starts at once, whatever the line: it reads nothing.
    fn reads_nothing(&self) -> bool {
        self.trusted || self.nothing_to_read
    }

    /// Issue #62: a check that reads for hours takes the drive from the start of the list, which asks it
    /// for thousands of small things. A sample is as small as those, and the user knows what he
    /// asks for.
    fn makes_way(&self) -> bool {
        self.drive_opens && !self.sample && !self.asked
    }
}

/// Issue #32: the files of a download that `prepare` found on the disk under none of their
/// names when it was attached.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Absent {
    /// By index.
    pub(super) files: Vec<usize>,
    /// Every file with bytes of its own: the check reads nothing.
    pub(super) all: bool,
}

impl Absent {
    /// From where `prepare` found each file (`Prepared::found`). None when it did not look, or
    /// found every file with bytes there.
    pub(super) fn of(meta: &Metainfo, found: &[(usize, Option<PathBuf>)]) -> Option<Self> {
        let files: Vec<usize> = found
            .iter()
            .filter(|(_, on_disk)| on_disk.is_none())
            .map(|(index, _)| *index)
            .collect();
        let with_bytes = |f: &&crate::engine::PreviewFile| f.length > 0;
        if !meta.files.iter().filter(with_bytes).any(|f| files.contains(&f.index)) {
            return None;
        }
        let all = meta.files.iter().filter(with_bytes).all(|f| files.contains(&f.index));
        Some(Self { files, all })
    }
}

/// A check started as one that reads nothing (trusted, or none of its files there) that found
/// otherwise (a file turned up since the look) and reads after all: it takes a place in the line
/// like any other.
fn reads_after_all(t: &ManagedTorrent) -> bool {
    t.stats()
        .check
        .is_some_and(|c| c.phase != librqbit::CheckPhase::Waiting)
}

/// Use the metadata already in memory. Loading each .bitv to count the pieces would itself
/// make the queue seek all over the disk. `validate_fastresume` takes one claimed piece per
/// file and samples up to 64 remaining candidates with probability 1/min(i, 50), about five
/// extra reads in all. Files may share a piece, or have no pieces yet, so this is an estimate.
/// A full check does not read the files on no disk (issue #32).
fn estimated_bytes(
    meta: &Metainfo,
    selection: Option<&[usize]>,
    sample: bool,
    absent: &[usize],
) -> u64 {
    if !sample {
        let absent_bytes: u64 = meta
            .files
            .iter()
            .filter(|f| absent.contains(&f.index))
            .filter(|f| selection.is_none_or(|s| s.contains(&f.index)))
            .map(|f| f.length)
            .sum();
        return meta.selected_bytes(selection).saturating_sub(absent_bytes);
    }
    let pieces = (meta.files.len() + 5).min(meta.pieces as usize);
    (pieces as u64 * u64::from(meta.piece_length)).min(meta.total_bytes)
}

/// Which of the waiting torrents (indices, in the order of the line) start their check now, with
/// `running` checks under way and at most `max` at once: every one that reads nothing (trusted,
/// or none of its files on the disk), then the free places to the ones the user asked for, then
/// to Air's, then to the short checks, then to the full ones.
pub(super) fn checks_to_start(waiting: &[CheckWait], running: usize, max: usize) -> Vec<usize> {
    let mut start: Vec<usize> =
        (0..waiting.len()).filter(|&i| waiting[i].reads_nothing()).collect();
    if running >= max {
        return start;
    }
    let mut rest: Vec<usize> = (0..waiting.len())
        .filter(|&i| !waiting[i].reads_nothing() && !waiting[i].makes_way())
        .collect();
    // Stable: ties and checks the user requested keep their previous order.
    rest.sort_by_key(|&i| {
        let w = waiting[i];
        (!w.asked, !w.air, !w.sample, if w.asked { 0 } else { w.bytes })
    });
    start.extend(rest.into_iter().take(max - running));
    start
}

/// Whether a torrent waits for its check to be started: added with the check deferred, or paused
/// before its check began (a check paused midway has ended and waits again).
fn waits_for_check(handle: &ManagedTorrent) -> bool {
    !handle.is_checking()
        && handle.with_state(|s| matches!(s, ManagedTorrentState::Initializing(_)))
}

/// A torrent in the line of checks.
struct Waiting {
    kind: Kind,
    hash: String,
    handle: Arc<ManagedTorrent>,
    /// Paused by someone, its files to be checked all the same (`Shared::paused_checks`): it
    /// stays paused after its check. Otherwise the queue lets it run and the check comes first.
    paused: bool,
    /// It runs already, with the pieces known to be missing: the rest waits (issue #32).
    runs: bool,
    /// It is on its way to run so: it only keeps its place, for the rest of it.
    starts: bool,
    wait: CheckWait,
}

impl Waiting {
    /// What it does now, with a place in the line (`place`) or without one. Whether its check is
    /// to be started by the caller.
    fn start(&self, place: bool) -> bool {
        if self.starts {
            return false;
        }
        if self.runs {
            // It goes on downloading meanwhile.
            if place {
                self.handle.check_rest();
            }
            return false;
        }
        if place {
            if self.wait.may_start_first {
                self.handle.download_before_check(true);
            }
            return true;
        }
        self.wait.may_start_first
            && self.handle.may_know_missing()
            && self.handle.download_before_check(false)
    }
}

impl Shared {
    /// A check that ends gives its place to the next one in the line. While only the look of every
    /// second did, no more than `max_checking` checks started in a second, however short: after a
    /// start with three thousand torrents the last one seeded a quarter of an hour later.
    pub(super) async fn pass_checks_on(&self) {
        loop {
            tokio::select! {
                _ = self.shutdown.cancelled() => return,
                _ = self.check_ended.notified() => {}
            }
            tokio::time::sleep(NEXT_CHECKS).await;
            let _guard = self.op_lock.lock().await;
            if self.shutdown.is_cancelled() {
                return;
            }
            self.start_next_checks().await;
        }
    }

    /// Starts the checks there is a place for now, of the torrents the last look at the queue lets
    /// run. Call with `op_lock` held.
    async fn start_next_checks(&self) {
        let sessions = self.view.lock().sessions.clone();
        for kind in [Kind::Air, Kind::Intake] {
            let Some(session) = sessions.get(kind) else { continue };
            // Of a list that is being opened thousands wait: only those that start are copied.
            let start = self.checks_now(kind, session);
            let start = start.into_iter().filter_map(|w| Some((self.seed(&w.hash).ok()?, w.handle)));
            self.start_these(kind, session, start.collect()).await;
        }
    }

    /// Of the torrents of `kind` the queue lets run (`resume`), the ones that still have to check
    /// their files start as checks become free; the others go as they are. Paused ones whose
    /// check is wanted all the same start theirs here too. A place the line gives to the other
    /// session is left free for it: its own `reconcile` takes it, in the same tick. A download
    /// without a place starts too when pieces of it are known to be missing (issue #32), and the
    /// rest of it takes a place later.
    pub(super) fn queue_checks(
        &self,
        kind: Kind,
        session: &Arc<Session>,
        resume: Vec<(Seed, Arc<ManagedTorrent>)>,
    ) -> Vec<(Seed, Arc<ManagedTorrent>)> {
        let (checks, mut go): (Vec<_>, Vec<_>) =
            resume.into_iter().partition(|(_, h)| waits_for_check(h));
        let start = self.checks_now(kind, session);
        let start: HashSet<&str> = start.iter().map(|w| w.hash.as_str()).collect();
        go.extend(
            checks
                .into_iter()
                .filter(|(seed, _)| start.contains(seed.info_hash.as_str())),
        );
        go
    }

    /// Of `kind`, the torrents let run whose check starts now; the caller starts them. The paused
    /// ones have theirs started here.
    fn checks_now(&self, kind: Kind, session: &Arc<Session>) -> Vec<Waiting> {
        let max = {
            let max = self.store.lock().settings.behaviour.max_checking;
            max.clamp(1, crate::behaviour::MAX_CHECKING) as usize
        };
        let (mut line, mut running) = self.check_line(kind, session, max);
        // Issue #42: chosen files somebody waits for go before everything else that waits, and
        // their torrent's own check after them.
        running += self.start_file_checks(kind, session, max.saturating_sub(running));
        line.retain(|w| !self.file_checks.is_reading(&w.hash));
        if line.is_empty() {
            return Vec::new();
        }
        let waits: Vec<CheckWait> = line.iter().map(|w| w.wait).collect();
        let places: HashSet<usize> =
            checks_to_start(&waits, running, max).into_iter().collect();
        let mut chosen: Vec<Waiting> = line
            .into_iter()
            .enumerate()
            .filter(|(i, w)| w.kind == kind && w.start(places.contains(i)))
            .map(|(_, w)| w)
            .collect();
        if chosen.is_empty() {
            return chosen;
        }
        {
            // Their checks begin now: wanted while paused no more. A short one may come back to
            // the line for all of its pieces, and is wanted until it is over (`collect`).
            let mut paused_checks = self.paused_checks.lock();
            for w in chosen.iter().filter(|w| !w.wait.sample && !w.wait.reads_nothing()) {
                paused_checks.remove(&w.hash);
            }
        }
        for w in chosen.iter().filter(|w| w.paused) {
            match session.check_paused(&w.handle) {
                Ok(()) => {
                    let mut telemetry = self.telemetry.lock();
                    telemetry.observed.entry(w.hash.clone()).or_default().checking = true;
                }
                Err(e) => tracing::warn!("Could not start the check of {}: {e:#}", w.hash),
            }
        }
        chosen.retain(|w| !w.paused);
        chosen
    }

    /// Every torrent of both sessions that waits for its check, in the order of the line, and
    /// how many checks are under way in both (the trusted ones read nothing and are not counted).
    /// `kind`'s session is `session`: a starting one is not published yet.
    fn check_line(&self, kind: Kind, session: &Arc<Session>, max: usize) -> (Vec<Waiting>, usize) {
        let sessions = self.view.lock().sessions.clone();
        let session_of = |k: Kind| {
            if k == kind {
                Some(session)
            } else {
                sessions.get(k)
            }
        };
        // Whether the check under way of this torrent reads nothing: trusted, or none of its files there.
        let reads_nothing = |t: &ManagedTorrent| {
            let hash = t.info_hash().as_string();
            self.verified.lock().contains_key(&hash)
                || self.absent_files.lock().get(&hash).is_some_and(|a| a.all)
        };
        let mut running = 0;
        // With what waits of one that runs already (issue #32).
        type Waits = HashMap<Id20, (Arc<ManagedTorrent>, Option<librqbit::RestOfCheck>)>;
        let mut waiting: [Waits; 2] = Default::default();
        // Issue #21: the ones whose saved bitfield is taken without reading (each piece hashed
        // before its first upload). Their check takes no slot; one whose bitfield turns out not to
        // fit waits for a slot inside its check.
        let mut taken_on_trust = HashSet::new();
        for (at, k) in [Kind::Air, Kind::Intake].into_iter().enumerate() {
            let Some(s) = session_of(k) else { continue };
            let (under_way, waits, on_trust) = s.with_torrents(|all| {
                let mut under_way = 0;
                let mut waits = HashMap::new();
                let mut on_trust = Vec::new();
                for (_, t) in all {
                    if t.looks_for_missing() {
                        waits.insert(t.info_hash(), (t.clone(), None));
                    } else if t.is_checking() {
                        under_way += usize::from(!reads_nothing(t) || reads_after_all(t));
                    } else if waits_for_check(t) {
                        if t.trusts_saved_pieces() {
                            on_trust.push(t.info_hash());
                        }
                        waits.insert(t.info_hash(), (t.clone(), None));
                    } else if k == Kind::Intake
                        && let Some(rest) = t.rest_of_check()
                    {
                        if rest.checking {
                            under_way += 1;
                        } else {
                            waits.insert(t.info_hash(), (t.clone(), Some(rest)));
                        }
                    }
                }
                (under_way, waits, on_trust)
            });
            running += under_way;
            waiting[at] = waits;
            taken_on_trust.extend(on_trust);
        }
        // A folder pointed at by hand is read outside the sessions (`relocate.rs`): it starts at
        // once, as the user asked, and takes a place in the line while it reads.
        running += self.verifying.lock().len();
        // Chosen files being read (issue #42).
        running += self.file_checks.reading();
        if waiting.iter().all(HashMap::is_empty) {
            return (Vec::new(), running);
        }
        let unloaded = self.unloaded();
        let mut line = Vec::new();
        let store = self.store.lock();
        // The drives with downloads the start has not opened yet, looked up when it matters.
        let opening = std::cell::OnceCell::new();
        let drive_opens = |seed: &Seed| {
            !unloaded.is_empty()
                && opening
                    .get_or_init(|| {
                        let waits = |s: &&Seed| unloaded.contains(&s.info_hash);
                        let drive = |s: &Seed| crate::disk::volume_root(&s.folder);
                        store.seeds.iter().filter(waits).map(drive).collect::<HashSet<_>>()
                    })
                    .contains(&crate::disk::volume_root(&seed.folder))
        };
        // Most ticks find every place taken. Don't walk file selections on those ticks.
        let metadata = (running < max).then(|| self.metadata.lock());
        let errors = self.seed_errors.lock();
        let telemetry = self.telemetry.lock();
        // After the store, as `collect` takes them.
        let verified = self.verified.lock();
        let first = self.check_first.lock();
        let paused_checks = self.paused_checks.lock();
        let absent = self.absent_files.lock();
        let fastresume = self.has_fastresume.lock();
        for (at, k) in [Kind::Air, Kind::Intake].into_iter().enumerate() {
            if waiting[at].is_empty() {
                continue;
            }
            let mut seeds: Vec<&Seed> = store
                .seeds
                .iter()
                .filter(|s| s.kind == k && !unloaded.contains(&s.info_hash))
                .collect();
            match k {
                // As the queue of downloads has them (`reconcile`).
                Kind::Intake => seeds.sort_by_key(|s| (s.finished_unix.is_some(), s.queue_pos)),
                // The ones that seed once checked before the paused ones.
                Kind::Air => seeds.sort_by_key(|s| s.paused),
            }
            for seed in seeds {
                let hash = &seed.info_hash;
                let Some((handle, rest)) =
                    Id20::from_str(hash).ok().and_then(|id| waiting[at].get(&id))
                else {
                    continue;
                };
                let errored = errors.contains_key(hash)
                    || telemetry.observed.get(hash).is_some_and(|o| o.errored);
                let starts = handle.looks_for_missing();
                // As `reconcile` decides: let run, or paused with its check wanted.
                let paused = match (seed.paused, handle.is_paused()) {
                    _ if errored => continue,
                    // The rest waits while chosen files of it are asked for (issue #42).
                    _ if rest.is_some() && self.file_checks.is_on(hash) => continue,
                    (false, false) if rest.is_some() || starts => false,
                    _ if rest.is_some() => continue,
                    (false, true) => false,
                    (true, true) if paused_checks.contains(hash) => true,
                    _ => continue,
                };
                // Whatever was thought of it: a check has found that it is to be read (issue #62).
                let full = rest.is_none() && handle.needs_full_check();
                let sample =
                    rest.map_or_else(|| !full && fastresume.contains(hash), |rest| rest.sample);
                let absent = absent.get(hash);
                let bytes = metadata.as_ref().and_then(|m| m.get(hash)).map_or(
                    seed.total_bytes,
                    |meta| {
                        let absent = absent.map_or(&[][..], |a| &a.files);
                        estimated_bytes(meta, seed.only_files.as_deref(), sample, absent)
                    },
                );
                let bytes = match rest {
                    // Read piece by piece, only these.
                    Some(rest) if !rest.sample => rest.unread_bytes,
                    _ => bytes,
                };
                line.push(Waiting {
                    kind: k,
                    hash: hash.clone(),
                    handle: handle.clone(),
                    paused,
                    runs: rest.is_some(),
                    starts,
                    wait: CheckWait {
                        asked: first.contains(hash),
                        air: k == Kind::Air,
                        sample,
                        // What waits of one that runs is read, whatever was known before.
                        trusted: rest.is_none()
                            && !full
                            && (verified.get(hash).is_some_and(|f| *f == seed.folder)
                                || Id20::from_str(hash)
                                    .is_ok_and(|id| taken_on_trust.contains(&id))),
                        nothing_to_read: !full && absent.is_some_and(|a| a.all),
                        may_start_first: rest::may_start_first(seed),
                        bytes,
                        drive_opens: !sample && drive_opens(seed),
                    },
                });
            }
        }
        (line, running)
    }
}

#[cfg(test)]
pub(in crate::engine) mod tests {
    use librqbit::SessionPersistenceConfig;

    use super::*;

    /// The free checks go to what the user asked for, then to Air, then to the short checks of
    /// downloads with a saved bitfield, then to the full ones. Trusted ones take none, and a
    /// running check is never made room for (issues #6, #10, #17).
    #[test]
    fn checks_start_in_the_users_order_and_never_more_than_the_limit() {
        let w = |asked, sample, trusted| CheckWait {
            asked,
            air: false,
            sample,
            trusted,
            nothing_to_read: false,
            may_start_first: false,
            bytes: 0,
            drive_opens: false,
        };
        let full = w(false, false, false);
        let short = w(false, true, false);
        let asked = w(true, false, false);
        let trusted = w(false, false, true);
        let waiting = [full, short, full, asked, trusted, short];
        assert_eq!(checks_to_start(&waiting, 0, 3), [4, 3, 1, 5]);
        assert_eq!(checks_to_start(&waiting, 1, 3), [4, 3, 1]);
        // Every place taken: only the trusted one goes; more running than the limit (the
        // setting was lowered) is no reason to stop any.
        assert_eq!(checks_to_start(&waiting, 3, 3), [4]);
        assert_eq!(checks_to_start(&waiting, 5, 3), [4]);
        assert_eq!(checks_to_start(&[full, full, full], 0, 2), [0, 1]);
        assert!(checks_to_start(&[], 0, 3).is_empty());
        // Air's go after the asked ones and before every download's own check.
        let air = CheckWait {
            air: true,
            ..full
        };
        let waiting = [short, full, air, asked, air];
        assert_eq!(checks_to_start(&waiting, 0, 1), [3]);
        assert_eq!(checks_to_start(&waiting, 0, 3), [3, 2, 4]);
        assert_eq!(checks_to_start(&waiting, 0, 5), [3, 2, 4, 0, 1]);
    }

    /// Issue #62: a drive with downloads still to be opened starts no full check but an asked one.
    #[test]
    fn a_full_check_waits_while_its_drive_opens_the_list() {
        let full = |bytes| CheckWait { bytes, ..Default::default() };
        let opens = CheckWait { drive_opens: true, ..full(1) };
        let waiting = [
            opens,
            full(9),
            CheckWait { sample: true, ..opens },
            CheckWait { asked: true, ..opens },
            CheckWait { air: true, ..opens },
            CheckWait { trusted: true, ..opens },
        ];
        assert_eq!(checks_to_start(&waiting, 0, 9), [5, 3, 2, 1]);
        assert!(checks_to_start(&[opens, opens], 0, 2).is_empty());
    }

    #[test]
    fn only_background_checks_of_the_same_priority_go_smallest_first() {
        let full = |bytes| CheckWait { bytes, ..Default::default() };
        let waiting = [
            full(10),
            full(1),
            CheckWait { sample: true, ..full(100) },
            CheckWait { sample: true, ..full(2) },
            CheckWait { air: true, ..full(900) },
            CheckWait { air: true, ..full(8) },
            CheckWait { asked: true, ..full(500) },
            CheckWait { asked: true, ..full(1) },
            CheckWait { trusted: true, ..full(2000) },
            full(1),
        ];
        assert_eq!(checks_to_start(&waiting, 0, 10), [8, 6, 7, 5, 4, 3, 2, 1, 9, 0]);
        assert_eq!(checks_to_start(&waiting, 1, 2), [8, 6]);
        assert_eq!(checks_to_start(&waiting, 2, 2), [8]);
    }

    /// Issue #32: a download none of whose files are on the disk reads nothing: it starts at
    /// once wherever it stands in the line, like a trusted one, and takes no place in it.
    #[test]
    fn a_download_with_nothing_on_the_disk_never_waits() {
        let full = |bytes| CheckWait { bytes, ..Default::default() };
        let empty = CheckWait { nothing_to_read: true, ..full(5000) };
        let waiting = [full(10), full(20), empty, CheckWait { asked: true, ..full(1) }];
        assert_eq!(checks_to_start(&waiting, 2, 2), [2]);
        assert_eq!(checks_to_start(&waiting, 0, 1), [2, 3]);
        assert_eq!(checks_to_start(&waiting, 0, 9), [2, 3, 0, 1]);
    }

    /// Issue #32: `prepare` said which files are on no disk; none of those, or none with bytes,
    /// is nothing to say.
    #[test]
    fn what_prepare_found_says_which_files_are_absent() {
        let meta = meta_of(&[("a.mkv", 100), ("empty.txt", 0), ("b.srt", 10)]);
        let there = |i| (i, Some(PathBuf::from(format!("{i}"))));
        assert_eq!(Absent::of(&meta, &[]), None, "not looked at");
        assert_eq!(Absent::of(&meta, &[there(0), there(1), there(2)]), None);
        assert_eq!(Absent::of(&meta, &[there(0), (1, None), there(2)]), None, "only the empty one");
        assert_eq!(
            Absent::of(&meta, &[there(0), (1, None), (2, None)]),
            Some(Absent { files: vec![1, 2], all: false })
        );
        assert_eq!(
            Absent::of(&meta, &[(0, None), there(1), (2, None)]),
            Some(Absent { files: vec![0, 2], all: true }),
            "an empty file there is no byte to read"
        );
    }

    /// A torrent of files with these names and lengths, pieces of 16 KiB.
    fn meta_of(files: &[(&str, u64)]) -> Metainfo {
        let list: String = files
            .iter()
            .map(|(name, len)| format!("d6:lengthi{len}e4:pathl{}:{name}ee", name.len()))
            .collect();
        let total: u64 = files.iter().map(|(_, len)| len).sum();
        let pieces = total.div_ceil(16_384).max(1) as usize;
        let mut bytes = format!(
            "d4:infod5:filesl{list}e4:name1:n12:piece lengthi16384e6:pieces{}:",
            pieces * 20
        )
        .into_bytes();
        bytes.extend(vec![0; pieces * 20]);
        bytes.extend(b"ee");
        Metainfo::parse(&bytes).unwrap()
    }

    #[test]
    fn a_full_check_counts_selected_bytes_and_a_sample_counts_pieces_per_file() {
        // 64 full pieces in a.mkv and the last half-piece in b.srt.
        let mut bytes = b"d4:infod5:filesl\
                          d6:lengthi1048576e4:pathl5:a.mkvee\
                          d6:lengthi8192e4:pathl5:b.srteee\
                          4:name1:n12:piece lengthi16384e6:pieces1300:".to_vec();
        bytes.extend([0; 1300]);
        bytes.extend(b"ee");
        let mut meta = Metainfo::parse(&bytes).unwrap();
        assert_eq!(estimated_bytes(&meta, None, false, &[]), 1_048_576 + 8192);
        assert_eq!(estimated_bytes(&meta, Some(&[1]), false, &[]), 8192);
        assert_eq!(estimated_bytes(&meta, None, true, &[]), 7 * 16_384);
        // Issue #32: a full check does not read the files on no disk.
        assert_eq!(estimated_bytes(&meta, None, false, &[0]), 8192);
        assert_eq!(estimated_bytes(&meta, Some(&[1]), false, &[0]), 8192);
        assert_eq!(estimated_bytes(&meta, Some(&[1]), false, &[1]), 0);
        // Many small files may share a piece. Never charge for more than the whole torrent.
        meta.files.resize(1000, meta.files[0].clone());
        assert_eq!(estimated_bytes(&meta, None, true, &[]), meta.total_bytes);
    }

    /// A session whose checks never get a slot of its own: a check once started stays under way
    /// (`is_checking`) until its torrent is taken out, so a test sees which ones the engine
    /// started and how many. No ports, no DHT.
    async fn stuck_session(root: &Path, name: &str) -> Arc<Session> {
        session_with_slots(root, name, 0).await
    }

    /// A session that reads `slots` torrents' files at once.
    pub(in crate::engine) async fn session_with_slots(root: &Path, name: &str, slots: usize) -> Arc<Session> {
        session_that_tells(root, name, slots, None).await
    }

    /// The same, and it says when a check ends.
    async fn session_that_tells(
        root: &Path,
        name: &str,
        slots: usize,
        check_ended: Option<Arc<tokio::sync::Notify>>,
    ) -> Arc<Session> {
        Session::new_with_opts(
            root.join(name),
            SessionOptions {
                fastresume: true,
                disable_persistence_restore: true,
                persistence: Some(SessionPersistenceConfig::Json {
                    folder: Some(root.join("state").join(name)),
                }),
                listen: None,
                concurrent_init_limit: Some(slots),
                check_ended,
                ..Default::default()
            },
        )
        .await
        .unwrap()
    }

    /// A torrent of one 4-byte file `<name>` in `root/<folder>`, put into the list as `kind`.
    /// The file is on the disk (not what the torrent has): its check has something to read.
    fn listed(engine: &Engine, root: &Path, kind: Kind, name: &str, id: u8) -> Seed {
        listed_with_size(engine, root, kind, name, id, 4)
    }

    fn listed_with_size(
        engine: &Engine,
        root: &Path,
        kind: Kind,
        name: &str,
        id: u8,
        size: u32,
    ) -> Seed {
        let mut bytes = format!(
            "d4:infod6:lengthi{size}e4:name{}:{name}12:piece lengthi16384e6:pieces20:",
            name.len()
        )
        .into_bytes();
        bytes.extend([id; 20]);
        bytes.extend(b"ee");
        let torrent = root.join(format!("{id}.torrent"));
        std::fs::write(&torrent, &bytes).unwrap();
        let meta = Metainfo::parse(&bytes).unwrap();
        let folder = root.join(match kind {
            Kind::Air => "air",
            Kind::Intake => "in",
        });
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join(name), vec![0xAB; size as usize]).unwrap();
        let seed = Seed {
            info_hash: meta.info_hash.clone(),
            name: name.to_owned(),
            folder,
            torrent_file: torrent,
            kind,
            queue_pos: u32::from(id),
            ..Default::default()
        };
        let sh = &engine.shared;
        sh.metadata.lock().insert(seed.info_hash.clone(), Arc::new(meta));
        sh.store.lock().seeds.push(seed.clone());
        seed
    }

    /// Two stuck sessions, published as Intake's and Air's, and `max` checks at once.
    async fn two_sessions(engine: &Engine, root: &Path, max: u32) -> Sessions {
        let sh = &engine.shared;
        let sessions = Sessions {
            air: Some(stuck_session(root, "session").await),
            intake: Some(stuck_session(root, "session-intake").await),
        };
        sh.view.lock().sessions = sessions.clone();
        let mut store = sh.store.lock();
        store.settings.behaviour.max_checking = max;
        store.settings.max_active_downloads = 10;
        sessions
    }

    /// The names of the torrents whose check is under way, in both sessions.
    fn checking(engine: &Engine, sessions: &Sessions) -> Vec<String> {
        let sh = &engine.shared;
        let mut names: Vec<String> = sh
            .store
            .lock()
            .seeds
            .iter()
            .filter(|s| {
                torrent_handle(sessions.get(s.kind), &s.info_hash).is_some_and(|h| h.is_checking())
            })
            .map(|s| s.name.clone())
            .collect();
        names.sort();
        names
    }

    /// The queue decides for both sessions, Air first, as a tick does.
    pub(in crate::engine) async fn tick(engine: &Engine, sessions: &Sessions) {
        let sh = &engine.shared;
        for kind in [Kind::Air, Kind::Intake] {
            let session = sessions.get(kind);
            if let Some(s) = session {
                sh.collect(kind, s);
            }
            sh.reconcile(kind, session).await;
            // The looks for missing pieces the queue asked for (issue #32) are taken.
            let looks = || {
                session.is_some_and(|s| {
                    s.with_torrents(|all| all.filter(|(_, t)| t.looks_for_missing()).count() > 0)
                })
            };
            while looks() {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        }
    }

    /// Its check is over: the torrent leaves its session, its place in the line is free.
    async fn check_done(sessions: &Sessions, seed: &Seed) {
        let id = Id20::from_str(&seed.info_hash).unwrap();
        let session = sessions.get(seed.kind).unwrap();
        session.delete(TorrentIdOrHash::Hash(id), false).await.unwrap();
    }

    pub(in crate::engine) fn state(engine: &Engine, seed: &Seed) -> SeedState {
        engine.shared.publish();
        let snap = engine.snapshot();
        let row = snap.torrents.iter().find(|r| r.info_hash == seed.info_hash);
        row.unwrap().state.clone()
    }

    #[tokio::test]
    async fn a_small_download_can_check_before_an_earlier_large_one() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let engine = offline(root);
        let sh = &engine.shared;
        let sessions = two_sessions(&engine, root, 1).await;
        let large = listed_with_size(&engine, root, Kind::Intake, "large", 1, 16_384);
        let small = listed(&engine, root, Kind::Intake, "small", 2);
        {
            let _guard = sh.op_lock.lock().await;
            for seed in [&large, &small] {
                sh.attach(sessions.get(Kind::Intake).unwrap(), seed, Vec::new(), false)
                    .await;
            }
            tick(&engine, &sessions).await;
        }
        assert_eq!(checking(&engine, &sessions), ["small"]);
        assert_eq!(state(&engine, &large), SeedState::CheckWaiting);
        check_done(&sessions, &small).await;
        tick(&engine, &sessions).await;
        assert_eq!(checking(&engine, &sessions), ["large"]);
        for s in [&sessions.air, &sessions.intake].into_iter().flatten() {
            s.stop().await;
        }
    }

    /// A check that ends passes its place on at once, and never takes more than there are: a long
    /// list is checked to its end after a single look at the queue. (With a look a second it took
    /// as many seconds as there are places in the list.)
    #[tokio::test]
    async fn a_check_that_ends_starts_the_next_one() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let engine = offline(root);
        let sh = engine.shared.clone();
        let told = Some(sh.check_ended.clone());
        let session = session_that_tells(root, "session-intake", 2, told).await;
        let sessions = Sessions { air: None, intake: Some(session.clone()) };
        sh.view.lock().sessions = sessions.clone();
        {
            let mut store = sh.store.lock();
            store.settings.behaviour.max_checking = 2;
            store.settings.max_active_downloads = 100;
        }
        for id in 0..30 {
            let seed = listed(&engine, root, Kind::Intake, &format!("d{id}"), id);
            let _guard = sh.op_lock.lock().await;
            sh.attach(&session, &seed, Vec::new(), false).await;
        }
        let next = tokio::spawn({
            let sh = sh.clone();
            async move { sh.pass_checks_on().await }
        });
        tick(&engine, &sessions).await;
        let end = Instant::now() + Duration::from_secs(60);
        while session.with_torrents(|all| all.filter(|(_, t)| waits_for_check(t) || t.is_checking()).count()) > 0 {
            assert!(checking(&engine, &sessions).len() <= 2);
            assert!(Instant::now() < end, "the line stands");
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        sh.shutdown.cancel();
        next.await.unwrap();
        session.stop().await;
    }

    /// Issue #62: while downloads of a drive wait to be opened at a start, a check that reads every
    /// piece does not begin there. A sample does, and one the user asks for, and any on another
    /// drive.
    #[tokio::test]
    async fn a_full_check_makes_way_for_the_start_of_the_list() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let engine = offline(root);
        let sh = engine.shared.clone();
        let sessions = two_sessions(&engine, root, 4).await;
        let drives = [root.join("in"), root.join("air")];
        crate::disk::MORE_DRIVES.lock().extend(drives.clone());
        let full = listed(&engine, root, Kind::Intake, "full", 1);
        let short = listed(&engine, root, Kind::Intake, "short", 2);
        let asked = listed(&engine, root, Kind::Intake, "asked", 3);
        let waits = listed(&engine, root, Kind::Intake, "waits", 4);
        let other = listed(&engine, root, Kind::Air, "other", 5);
        sh.wait_for_load([waits.info_hash.clone()].into());
        {
            let _guard = sh.op_lock.lock().await;
            for seed in [&full, &short, &asked, &other] {
                sh.attach(sessions.get(seed.kind).unwrap(), seed, Vec::new(), false).await;
            }
            sh.has_fastresume.lock().insert(short.info_hash.clone());
            sh.check_first.lock().insert(asked.info_hash.clone());
        }
        for _ in 0..2 {
            tick(&engine, &sessions).await;
            assert_eq!(checking(&engine, &sessions), ["asked", "other", "short"]);
        }
        assert_eq!(state(&engine, &full), SeedState::CheckWaiting);
        sh.loaded(&waits.info_hash);
        tick(&engine, &sessions).await;
        assert_eq!(checking(&engine, &sessions), ["asked", "full", "other", "short"]);
        crate::disk::MORE_DRIVES.lock().retain(|d| !drives.contains(d));
        stop(&sessions).await;
    }

    /// Issue #62: a complete download with a saved bitfield, and a chosen file of it was cut short. The
    /// check that expected to read nothing finds that all of it is to be read. It does not begin with
    /// that on the spot: the download goes back into the line, as a full check, and waits while its
    /// drive opens the list. So does one that is paused and was to be checked all the same.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_short_check_that_becomes_a_full_one_waits_for_its_turn() {
        for paused in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path();
            let engine = offline(root);
            let sh = engine.shared.clone();
            let session = session_with_slots(root, "session-intake", 2).await;
            let sessions = Sessions { air: None, intake: Some(session.clone()) };
            sh.view.lock().sessions = sessions.clone();
            sh.store.lock().settings.behaviour.verify_on_upload = true;
            let data = noise(1, 3 * PIECE);
            let seed = listed_real(&engine, root, "cut", &[("a.bin", data.clone())], 1).await;
            put_file(&engine, &seed, "a.bin", &data[..data.len() - 1]);
            {
                let mut store = sh.store.lock();
                let seed = store.find_mut(&seed.info_hash).unwrap();
                seed.finished_unix = Some(5);
                seed.set_pause_reason(paused.then_some(PauseReason::Manual));
            }
            let seed = sh.seed(&seed.info_hash).unwrap();
            let id = Id20::from_str(&seed.info_hash).unwrap();
            session.store_fastresume(id, Box::new([0xE0])).await.unwrap();
            let waits = listed(&engine, root, Kind::Intake, "waits", 9);
            sh.wait_for_load([waits.info_hash.clone()].into());
            {
                let _guard = sh.op_lock.lock().await;
                sh.attach(&session, &seed, Vec::new(), false).await;
            }
            if paused {
                sh.paused_checks.lock().insert(seed.info_hash.clone());
            }
            let handle = torrent_handle(Some(&session), &seed.info_hash).unwrap();
            for _ in 0..2000 {
                if handle.needs_full_check() && !handle.is_checking() {
                    break;
                }
                tick(&engine, &sessions).await;
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            for _ in 0..5 {
                tick(&engine, &sessions).await;
                assert!(handle.needs_full_check() && !handle.is_checking(), "paused {paused}");
                assert_eq!(handle.stats().progress_bytes, 0, "nothing of it is read");
            }
            sh.loaded(&waits.info_hash);
            tick(&engine, &sessions).await;
            assert_eq!(pieces_after_check(&sessions, &seed).await, [true, true, false]);
            assert_eq!(handle.is_paused(), paused);
            stop(&sessions).await;
        }
    }

    /// Issue #17: with one check at a time, one is under way in both sessions together, never
    /// more; the next goes to what the user asked for, then to Air (a paused one, checked as
    /// before, after the ones that seed), then to the downloads in their order. Air's torrents
    /// wait for their turn as downloads do, and say so.
    #[tokio::test]
    async fn one_check_at_a_time_in_both_sessions() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let engine = offline(root);
        let sh = engine.shared.clone();
        let sessions = two_sessions(&engine, root, 1).await;
        let d1 = listed(&engine, root, Kind::Intake, "d1", 1);
        let d2 = listed(&engine, root, Kind::Intake, "d2", 2);
        let a0 = listed(&engine, root, Kind::Air, "a0", 3);
        let a1 = listed(&engine, root, Kind::Air, "a1", 4);
        let a2 = listed(&engine, root, Kind::Air, "a2", 5);
        let paused = Some(PauseReason::Manual);
        sh.store.lock().find_mut(&a0.info_hash).unwrap().set_pause_reason(paused);
        let a0 = sh.seed(&a0.info_hash).unwrap();
        {
            let _guard = sh.op_lock.lock().await;
            for seed in [&d1, &d2, &a0, &a1, &a2] {
                sh.attach(sessions.get(seed.kind).unwrap(), seed, Vec::new(), false)
                    .await;
            }
            assert_eq!(checking(&engine, &sessions), [] as [&str; 0], "none before the queue");
            tick(&engine, &sessions).await;
        }
        assert_eq!(checking(&engine, &sessions), ["a1"], "Air first");
        assert_eq!(state(&engine, &a2), SeedState::CheckWaiting);
        assert_eq!(state(&engine, &d1), SeedState::CheckWaiting);

        check_done(&sessions, &a1).await;
        engine.check_first(vec![d2.info_hash.clone()]).await.unwrap();
        tick(&engine, &sessions).await;
        assert_eq!(checking(&engine, &sessions), ["d2"], "asked for, before Air");
        check_done(&sessions, &d2).await;
        tick(&engine, &sessions).await;
        assert_eq!(checking(&engine, &sessions), ["a2"]);
        check_done(&sessions, &a2).await;
        tick(&engine, &sessions).await;
        assert_eq!(checking(&engine, &sessions), ["a0"]);
        let handle = torrent_handle(sessions.get(Kind::Air), &a0.info_hash).unwrap();
        assert!(handle.is_paused(), "checked, it stays paused");
        assert_eq!(state(&engine, &a0), SeedState::Paused);
        // A download's turn comes; nothing waits for good.
        check_done(&sessions, &a0).await;
        tick(&engine, &sessions).await;
        assert_eq!(checking(&engine, &sessions), ["d1"]);
        // "Check first" takes Air's torrents too.
        engine.check_first(vec![a2.info_hash.clone()]).await.unwrap();
        for s in [&sessions.air, &sessions.intake].into_iter().flatten() {
            s.stop().await;
        }
    }

    /// Issue #17: the setting takes effect at the next look, without a restart; lowered, it stops
    /// no check under way (it would start again from the first piece).
    #[tokio::test]
    async fn the_limit_changes_without_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let engine = offline(root);
        let sh = engine.shared.clone();
        let sessions = two_sessions(&engine, root, 1).await;
        let seeds = [
            listed(&engine, root, Kind::Intake, "d1", 1),
            listed(&engine, root, Kind::Intake, "d2", 2),
            listed(&engine, root, Kind::Air, "a1", 3),
            listed(&engine, root, Kind::Air, "a2", 4),
        ];
        {
            let _guard = sh.op_lock.lock().await;
            for seed in &seeds {
                sh.attach(sessions.get(seed.kind).unwrap(), seed, Vec::new(), false)
                    .await;
            }
        }
        tick(&engine, &sessions).await;
        assert_eq!(checking(&engine, &sessions), ["a1"]);
        sh.store.lock().settings.behaviour.max_checking = 3;
        tick(&engine, &sessions).await;
        assert_eq!(checking(&engine, &sessions), ["a1", "a2", "d1"]);
        sh.store.lock().settings.behaviour.max_checking = 1;
        tick(&engine, &sessions).await;
        assert_eq!(checking(&engine, &sessions), ["a1", "a2", "d1"], "none stopped");
        check_done(&sessions, &seeds[2]).await;
        check_done(&sessions, &seeds[3]).await;
        tick(&engine, &sessions).await;
        assert_eq!(checking(&engine, &sessions), ["d1"], "one at a time again");
        check_done(&sessions, &seeds[0]).await;
        tick(&engine, &sessions).await;
        assert_eq!(checking(&engine, &sessions), ["d2"]);
        for s in [&sessions.air, &sessions.intake].into_iter().flatten() {
            s.stop().await;
        }
    }

    /// Issues #14 and #17: a folder pointed at by hand is read at once, outside the sessions, and
    /// takes a place in the line meanwhile: with one check at a time, the others wait for it.
    #[tokio::test]
    async fn a_folder_check_takes_a_place_in_the_line() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let engine = offline(root);
        let sh = engine.shared.clone();
        let sessions = two_sessions(&engine, root, 1).await;
        let d1 = listed(&engine, root, Kind::Intake, "d1", 1);
        let pointed = listed(&engine, root, Kind::Intake, "pointed", 2);
        let bytes = Bytes::from(std::fs::read(&pointed.torrent_file).unwrap());
        let job = Arc::new(relocate::Verifying {
            check: librqbit::ReadOnlyCheck::new(bytes, librqbit::NameRules::Utf8, |_, _| None)
                .unwrap(),
            files: Vec::new(),
        });
        // As `use_folder` holds it: out of its session, its folder being read.
        sh.moving.lock().insert(pointed.info_hash.clone(), root.join("found"));
        sh.verifying.lock().insert(pointed.info_hash.clone(), job);
        {
            let _guard = sh.op_lock.lock().await;
            sh.attach(sessions.get(Kind::Intake).unwrap(), &d1, Vec::new(), false)
                .await;
        }
        tick(&engine, &sessions).await;
        assert_eq!(checking(&engine, &sessions), [] as [&str; 0], "the folder's check first");
        assert_eq!(state(&engine, &d1), SeedState::CheckWaiting);
        sh.verifying.lock().remove(&pointed.info_hash);
        sh.moving.lock().remove(&pointed.info_hash);
        tick(&engine, &sessions).await;
        assert_eq!(checking(&engine, &sessions), ["d1"]);
        for s in [&sessions.air, &sessions.intake].into_iter().flatten() {
            s.stop().await;
        }
    }

    /// Issue #17: several torrents rechecked at once are checked one after another, the
    /// paused ones too: they stay paused, as before. Asked for all, Air's goes first, then the
    /// downloads in their order.
    #[tokio::test]
    async fn a_recheck_of_several_goes_one_at_a_time() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let engine = offline(root);
        let sh = engine.shared.clone();
        let sessions = two_sessions(&engine, root, 1).await;
        let d1 = listed(&engine, root, Kind::Intake, "d1", 1);
        let d2 = listed(&engine, root, Kind::Intake, "d2", 2);
        let d3 = listed(&engine, root, Kind::Intake, "d3", 3);
        let a1 = listed(&engine, root, Kind::Air, "a1", 4);
        for seed in [&d1, &d2, &a1] {
            sh.store
                .lock()
                .find_mut(&seed.info_hash)
                .unwrap()
                .set_pause_reason(Some(PauseReason::Manual));
        }
        let all = [&a1, &d1, &d2, &d3];
        let hashes = all.iter().map(|s| s.info_hash.clone()).collect();
        let batch = engine.recheck_many(hashes).await.unwrap();
        assert_eq!(batch.done.len(), 4, "{batch:?}");
        let handle = |s: &Seed| torrent_handle(sessions.get(s.kind), &s.info_hash).unwrap();
        for (i, seed) in all.iter().enumerate() {
            assert_eq!(checking(&engine, &sessions), [seed.name.as_str()]);
            // A paused one is checked and stays paused; the one the queue lets run, runs.
            let paused = seed.name != "d3";
            assert_eq!(handle(seed).is_paused(), paused, "{}", seed.name);
            assert_eq!(sh.seed(&seed.info_hash).unwrap().paused, paused);
            for later in &all[i + 1..] {
                assert!(!handle(later).is_checking(), "{}", later.name);
            }
            check_done(&sessions, seed).await;
            tick(&engine, &sessions).await;
        }
        assert_eq!(checking(&engine, &sessions), [] as [&str; 0]);
        for s in [&sessions.air, &sessions.intake].into_iter().flatten() {
            s.stop().await;
        }
    }

    pub(in crate::engine) const PIECE: usize = 16_384;

    pub(in crate::engine) fn noise(seed: u64, len: usize) -> Vec<u8> {
        let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        (0..len)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                (x >> 24) as u8
            })
            .collect()
    }

    /// A download of `files`, with the real hashes of pieces of 16 KiB, put into the list with
    /// a folder of its own, `root/in/<name>`. None of its files is put there.
    pub(in crate::engine) async fn listed_real(
        engine: &Engine,
        root: &Path,
        name: &str,
        files: &[(&str, Vec<u8>)],
        pos: u32,
    ) -> Seed {
        let source = root.join("made").join(name);
        for (rel, data) in files {
            let path = source.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, data).unwrap();
        }
        let created = librqbit::create_torrent(
            &source,
            librqbit::CreateTorrentOptions {
                piece_length: Some(PIECE as u32),
                ..Default::default()
            },
            &librqbit::spawn_utils::BlockingSpawner::new(2),
        )
        .await
        .unwrap();
        std::fs::remove_dir_all(root.join("made")).unwrap();
        let bytes = created.as_bytes().unwrap();
        let torrent = root.join(format!("{name}.torrent"));
        std::fs::write(&torrent, &bytes).unwrap();
        let meta = Metainfo::parse(&bytes).unwrap();
        let folder = root.join("in").join(name);
        std::fs::create_dir_all(&folder).unwrap();
        let seed = Seed {
            info_hash: meta.info_hash.clone(),
            name: name.to_owned(),
            folder,
            torrent_file: torrent,
            kind: Kind::Intake,
            queue_pos: pos,
            ..Default::default()
        };
        let sh = &engine.shared;
        sh.metadata.lock().insert(seed.info_hash.clone(), Arc::new(meta));
        sh.store.lock().seeds.push(seed.clone());
        seed
    }

    /// Puts `data` where the download keeps its file whose path ends with `rel`.
    pub(in crate::engine) fn put_file(engine: &Engine, seed: &Seed, rel: &str, data: &[u8]) {
        put_file_as(engine, seed, rel, "", data);
    }

    /// `put_file` with `ending` after its name (qBittorrent's `.!qB`).
    pub(in crate::engine) fn put_file_as(engine: &Engine, seed: &Seed, rel: &str, ending: &str, data: &[u8]) {
        let meta = engine.shared.metadata.lock().get(&seed.info_hash).cloned().unwrap();
        let file = meta.files.iter().find(|f| f.path.join("/").ends_with(rel)).unwrap();
        let mut path = seed.folder.join(file.path.iter().collect::<PathBuf>()).into_os_string();
        path.push(ending);
        let path = PathBuf::from(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, data).unwrap();
    }

    /// Waits for the download's check to be over: the pieces it found whole.
    async fn pieces_after_check(sessions: &Sessions, seed: &Seed) -> Vec<bool> {
        let handle = torrent_handle(sessions.get(seed.kind), &seed.info_hash).unwrap();
        for _ in 0..2000 {
            if handle.with_state(|s| !matches!(s, ManagedTorrentState::Initializing(_))) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let (bits, count) = handle
            .have_pieces()
            .unwrap_or_else(|e| panic!("{} is not checked: {e:#}", seed.name));
        (0..count as usize).map(|i| bits[i / 8] & (0x80 >> (i % 8)) != 0).collect()
    }

    pub(in crate::engine) async fn stop(sessions: &Sessions) {
        for s in [&sessions.air, &sessions.intake].into_iter().flatten() {
            s.stop().await;
        }
    }

    /// Issue #32: a download none of whose files are on the disk does not wait for the checks
    /// that read. Every piece of it is missing at once, without a check slot (this session gives
    /// none), and it goes on to download: a new one, and one whose folder is not there at all
    /// (moved away). One whose files are there waits for its turn, under qBittorrent's `.!qB`
    /// names too. One whose file was put there after the look reads after all.
    #[tokio::test]
    async fn a_download_with_nothing_on_the_disk_starts_without_a_check() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let engine = offline(root);
        let sh = &engine.shared;
        let sessions = two_sessions(&engine, root, 1).await;
        let full = listed(&engine, root, Kind::Intake, "full", 1);
        let two = |a, b| [("a.bin", noise(a, 40_000)), ("b.bin", noise(b, 9_000))];
        let fresh = listed_real(&engine, root, "fresh", &two(1, 2), 2).await;
        let later_files = two(3, 4);
        let later = listed_real(&engine, root, "later", &later_files, 3).await;
        let marked_files = two(5, 6);
        let marked = listed_real(&engine, root, "marked", &marked_files, 4).await;
        for (rel, data) in &marked_files {
            put_file_as(&engine, &marked, rel, crate::disk::INCOMPLETE_EXT, data);
        }
        let moved = listed_real(&engine, root, "moved", &two(7, 8), 5).await;
        std::fs::remove_dir(&moved.folder).unwrap();
        let all_five = [&full, &fresh, &later, &marked, &moved];
        {
            let _guard = sh.op_lock.lock().await;
            for seed in all_five {
                sh.attach(sessions.get(Kind::Intake).unwrap(), seed, Vec::new(), false)
                    .await;
            }
            let all = |s: &Seed| sh.absent_files.lock().get(&s.info_hash).map(|a| a.all);
            assert_eq!(
                all_five.map(all),
                [None, Some(true), Some(true), None, Some(true)],
                "full, fresh, later, marked, moved"
            );
            // Before the queue's first look: in the line, like any other.
            assert_eq!(state(&engine, &fresh), SeedState::CheckWaiting);
            for (rel, data) in &later_files {
                put_file(&engine, &later, rel, data);
            }
            tick(&engine, &sessions).await;
        }
        assert_eq!(pieces_after_check(&sessions, &fresh).await, [false; 3]);
        assert_eq!(pieces_after_check(&sessions, &moved).await, [false; 3]);
        tick(&engine, &sessions).await;
        assert!(
            !sh.absent_files.lock().contains_key(&fresh.info_hash),
            "used up once its check is over: a later check reads as ever"
        );
        // The list says what it does now: it downloads.
        assert_eq!(state(&engine, &fresh), SeedState::Downloading);
        assert_eq!(state(&engine, &moved), SeedState::Downloading);
        assert_eq!(checking(&engine, &sessions), ["full", "later"]);
        assert_eq!(state(&engine, &marked), SeedState::CheckWaiting, "its .!qB files are read");
        let later_handle = torrent_handle(sessions.get(Kind::Intake), &later.info_hash).unwrap();
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert!(
            later_handle.with_state(|s| matches!(s, ManagedTorrentState::Initializing(_))),
            "its file turned up: it waits for a slot to read it"
        );
        stop(&sessions).await;
    }

    /// Issue #32: the look at the disk is taken again just before the check relies on it. A
    /// download whose files were put there after it was attached is read and found whole.
    #[tokio::test]
    async fn files_put_there_after_the_look_are_read() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let engine = offline(root);
        let sh = &engine.shared;
        let sessions = Sessions {
            air: None,
            intake: Some(session_with_slots(root, "session-intake", 1).await),
        };
        sh.view.lock().sessions = sessions.clone();
        {
            let mut store = sh.store.lock();
            store.settings.behaviour.max_checking = 1;
            store.settings.max_active_downloads = 10;
        }
        let files = [("a.bin", noise(5, 2 * PIECE)), ("b.bin", noise(6, 100))];
        let late = listed_real(&engine, root, "late", &files, 1).await;
        {
            let _guard = sh.op_lock.lock().await;
            sh.attach(sessions.get(Kind::Intake).unwrap(), &late, Vec::new(), false)
                .await;
            assert!(sh.absent_files.lock()[&late.info_hash].all);
            for (rel, data) in &files {
                put_file(&engine, &late, rel, data);
            }
            tick(&engine, &sessions).await;
        }
        // It was to read nothing, and goes back into the line to be read (issue #62).
        let handle = torrent_handle(sessions.get(Kind::Intake), &late.info_hash).unwrap();
        for _ in 0..2000 {
            if handle.needs_full_check() && !handle.is_checking() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        tick(&engine, &sessions).await;
        assert_eq!(pieces_after_check(&sessions, &late).await, [true; 3]);
        stop(&sessions).await;
    }

    /// Issue #32: of a download whose files are partly there, a file on no disk and the part
    /// past the end of one cut short are missing without a read; the rest is read and found
    /// whole.
    #[tokio::test]
    async fn a_download_partly_on_the_disk_is_checked_where_it_is() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let engine = offline(root);
        let sh = &engine.shared;
        let sessions = Sessions {
            air: None,
            intake: Some(session_with_slots(root, "session-intake", 1).await),
        };
        sh.view.lock().sessions = sessions.clone();
        {
            let mut store = sh.store.lock();
            store.settings.behaviour.max_checking = 1;
            store.settings.max_active_downloads = 10;
        }
        // a.bin in pieces 0-1, b/b.bin in 2-4, c.bin in 5-6.
        let files = [
            ("a.bin", noise(7, 2 * PIECE)),
            ("b/b.bin", noise(8, 3 * PIECE)),
            ("c.bin", noise(9, PIECE + 100)),
        ];
        let part = listed_real(&engine, root, "part", &files, 1).await;
        put_file(&engine, &part, "a.bin", &files[0].1);
        put_file(&engine, &part, "c.bin", &files[2].1[..100]);
        {
            let _guard = sh.op_lock.lock().await;
            sh.attach(sessions.get(Kind::Intake).unwrap(), &part, Vec::new(), false)
                .await;
            let absent = sh.absent_files.lock()[&part.info_hash].clone();
            assert_eq!((absent.files.len(), absent.all), (1, false));
        }
        // It starts with what it lacks, and the next look gives the rest of it its place.
        let handle = torrent_handle(sessions.get(Kind::Intake), &part.info_hash).unwrap();
        for _ in 0..1000 {
            tick(&engine, &sessions).await;
            if handle.live().is_some() && handle.stats().rest.is_none() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(
            pieces_after_check(&sessions, &part).await,
            [true, true, false, false, false, false, false]
        );
        stop(&sessions).await;
    }

    /// Issue #32: a saved bitfield, even one this run confirmed (`trust_fastresume`), does not
    /// bring back files that are gone: with none of them on the disk every piece is missing, at
    /// once and without a slot.
    #[tokio::test]
    async fn a_saved_bitfield_does_not_bring_back_files_that_are_gone() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let engine = offline(root);
        let sh = &engine.shared;
        let sessions = two_sessions(&engine, root, 1).await;
        let files = [("a.bin", noise(10, 2 * PIECE)), ("b.bin", noise(11, 10))];
        let gone = listed_real(&engine, root, "gone", &files, 1).await;
        let id = Id20::from_str(&gone.info_hash).unwrap();
        let bitv = root.join("state/session-intake").join(format!("{id:?}.bitv"));
        std::fs::create_dir_all(bitv.parent().unwrap()).unwrap();
        std::fs::write(&bitv, [0xFF; 1]).unwrap();
        sh.verified.lock().insert(gone.info_hash.clone(), gone.folder.clone());
        {
            let _guard = sh.op_lock.lock().await;
            sh.attach(sessions.get(Kind::Intake).unwrap(), &gone, Vec::new(), false)
                .await;
            tick(&engine, &sessions).await;
        }
        assert_eq!(pieces_after_check(&sessions, &gone).await, [false; 3]);
        stop(&sessions).await;
    }
}
