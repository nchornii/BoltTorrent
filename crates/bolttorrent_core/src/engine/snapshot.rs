//! What the window and the Web API see: a `Snapshot` with a row for each torrent, twice a second
//! and after each command.

use librqbit::TrackerStatus;

use super::*;
use crate::{
    status::{AirReach, DhtStats, IntakeReach, SessionStats, TorrentRecord, TrackerRow},
    store::DayPeak,
};

impl Engine {
    /// Whether somebody looks at the torrents. While nobody does there is a snapshot a second, not
    /// two; the first one for somebody who looks again comes at once.
    pub fn set_watched(&self, watched: bool) {
        if !self.shared.watched.swap(watched, Ordering::Relaxed) && watched {
            let sh = self.shared.clone();
            self.handle.spawn(async move { sh.publish() });
        }
    }

    pub fn session_stats(&self) -> SessionStats {
        let sessions = self.shared.view.lock().sessions.clone();
        let mut totals = SessionStats::default();
        let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
        let both = [(true, sessions.intake), (false, sessions.air)];
        for (is_intake, session) in both.into_iter().filter_map(|(i, s)| Some((i, s?))) {
            let snap = session.stats_snapshot();
            let c = &snap.connections;
            totals.uptime_secs = totals.uptime_secs.max(snap.uptime_seconds);
            totals.downloaded_bytes += snap.counters.fetched_bytes;
            totals.uploaded_bytes += snap.counters.uploaded_bytes;
            totals.peers_live += snap.peers.live;
            totals.peers_connecting += snap.peers.connecting;
            totals.peers_queued += snap.peers.queued;
            totals.peers_seen += snap.peers.seen;
            totals.peers_dead += snap.peers.dead;
            totals.peers_not_needed += snap.peers.not_needed;
            totals.tcp.attempts += c.tcp.v4.attempts + c.tcp.v6.attempts;
            totals.tcp.successes += c.tcp.v4.successes + c.tcp.v6.successes;
            totals.tcp.errors += c.tcp.v4.errors + c.tcp.v6.errors;
            totals.utp.attempts += c.utp.v4.attempts + c.utp.v6.attempts;
            totals.utp.successes += c.utp.v4.successes + c.utp.v6.successes;
            totals.utp.errors += c.utp.v4.errors + c.utp.v6.errors;
            totals.incoming += snap.counters.incoming;
            totals.blocked_incoming += snap.counters.blocked_incoming;
            totals.blocked_outgoing += snap.counters.blocked_outgoing;
            totals.wasted_bytes += snap.counters.wasted_bytes;
            totals.requests_answered += snap.counters.requests_answered;
            totals.request_latency_ms_total += snap.counters.request_latency_ms;
            let io = session.io_stats();
            totals.io_queued_jobs += io.queued_jobs;
            totals.io_queued_bytes += io.queued_bytes;
            totals.io_started_jobs += io.started_jobs;
            totals.io_wait_us_total += io.wait_us_total;
            totals.io_written_jobs += io.written_jobs;
            totals.io_write_us_total += io.write_us_total;
            if let Some(dht) = session.get_dht() {
                let s = dht.stats();
                let total_dht = totals.dht.get_or_insert_with(|| DhtStats {
                    port: dht.listen_addr().port(),
                    ..Default::default()
                });
                total_dht.nodes = total_dht
                    .nodes
                    .saturating_add(count(s.routing_table_size + s.routing_table_size_v6));
                total_dht.outstanding_requests = total_dht
                    .outstanding_requests
                    .saturating_add(count(s.outstanding_requests));
                // Issue #37: each session's DHT apart.
                let part = Some(journal_api::dht_part(dht));
                if is_intake {
                    total_dht.intake = part;
                } else {
                    total_dht.air = part;
                }
            }
        }
        totals.announces_in_flight = librqbit::announces_in_flight();
        totals.read_cache = self.shared.read_cache.stats();
        {
            let store = self.shared.store.lock();
            let (up, down) = crate::peer_facts::all_time(&store.daily, &store.daily_archive);
            totals.all_time_up = up;
            totals.all_time_down = down;
        }
        totals
    }
}

impl Shared {
    pub(super) fn publish(&self) {
        // Periodic and user-triggered publishes share the upload samples, and the list as the
        // last of them had it.
        let mut samples = self.peer_upload_samples.lock();
        let previous = std::mem::take(&mut *samples);
        let mut list = self.last_list.lock();
        let snap = self.build_snapshot(&previous, &mut samples, &mut list);
        self.snap_tx.send_replace(Arc::new(snap));
    }

    fn build_snapshot(
        &self,
        previous: &PeerUploadSamples,
        samples: &mut PeerUploadSamples,
        list: &mut LastList,
    ) -> Snapshot {
        let (answers_past, air_question);
        let (link, intake_link, sessions, up_since_unix, intake_up_since_unix) = {
            let v = self.view.lock();
            answers_past = v.link.is_up() && v.air_answers_past;
            air_question = v.air_question.clone();
            (
                v.link.clone(),
                v.intake_link.clone(),
                v.sessions.clone(),
                v.air_up_since_unix,
                v.intake_up_since_unix,
            )
        };
        let now = SystemTime::now();
        let at_unix = now
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        // Before the list: a torrent whose event is counted here is in the rows below.
        let events_rev = self.telemetry.lock().events_rev();
        let (settings, air_hours) = {
            let store = self.store.lock();
            list.follow(&store.seeds);
            (store.settings.clone(), store.air_hours.aligned(at_unix))
        };
        list.note_metadata(&self.metadata.lock());
        list.note_running(&self.telemetry.lock());
        let air_reach = AirReach {
            incoming: sessions
                .air
                .as_ref()
                .map_or(0, |s| s.stats_snapshot().counters.incoming),
            private_address: matches!(&link, Link::Up { adapter, .. }
                if adapter.ipv4.is_some_and(private_address)),
            up_since_unix,
            hours: air_hours,
            answers_past,
        };
        let intake_reach = IntakeReach {
            incoming: sessions
                .intake
                .as_ref()
                .map_or(0, |s| s.stats_snapshot().counters.incoming),
            up_since_unix: intake_up_since_unix,
        };
        let at = self.lists(now, at_unix, settings);
        let mut rows = Vec::with_capacity(list.0.len());
        let mut total_up_speed_bps = 0u64;
        let mut total_down_speed_bps = 0u64;
        let mut tab_speeds = [(0u64, 0u64); 2];
        for listed in &mut list.0 {
            let kind = listed.seed.kind;
            let row = self.row(listed, sessions.get(kind), &at, previous, samples);
            total_up_speed_bps = total_up_speed_bps.saturating_add(row.up_speed_bps);
            total_down_speed_bps = total_down_speed_bps.saturating_add(row.down_speed_bps);
            let (up, down) = &mut tab_speeds[usize::from(kind == Kind::Intake)];
            *up = up.saturating_add(row.up_speed_bps);
            *down = down.saturating_add(row.down_speed_bps);
            rows.push(row);
        }
        let directs = {
            let held = self.store.lock().paused_sessions.contains(&Kind::Intake);
            self.direct_rows(sessions.intake.is_some(), held)
        };
        for row in &directs {
            total_down_speed_bps = total_down_speed_bps.saturating_add(row.down_speed_bps);
            tab_speeds[1].1 = tab_speeds[1].1.saturating_add(row.down_speed_bps);
        }
        let [air, intake] = tab_speeds.map(|(up, down)| up.max(down));
        self.note_peak(now, air, intake);
        // Of the torrents: a file from a link needs no loading and no check.
        let startup = self.startup(&intake_link, &rows);
        rows.extend(directs);
        let telemetry = self.telemetry.lock();
        Snapshot {
            link,
            intake_link,
            air_reach,
            air_question,
            intake_reach,
            torrents: rows,
            total_up_speed_bps,
            total_down_speed_bps,
            updated: now,
            notice: self.notice.lock().clone(),
            settings: at.settings,
            events_rev,
            sample: telemetry.sample(),
            blocklist_count: self
                .blocklist
                .lock()
                .as_ref()
                .map_or(0, |(_, list)| list.len()),
            startup,
            parts_gone: self.parts_gone(),
        }
    }

    fn lists(&self, now: SystemTime, at_unix: u64, settings: EngineSettings) -> Lists {
        // Moving with how far it is, or only waiting for its turn.
        let moves: HashMap<String, Option<f32>> = {
            let moving = self.moving.lock();
            let shares = self.move_shares.lock();
            let of = |(hash, share): (&String, &Arc<moves::MoveShare>)| {
                let fraction = moving.contains_key(hash).then(|| share.fraction());
                (hash.clone(), fraction)
            };
            shares.iter().map(of).collect()
        };
        // One after another, never in the literal below: a guard there lives to its end, and
        // these locks are not held together.
        let errors = self.seed_errors.lock().clone();
        let verifying = self.verifying.lock().clone();
        let unloaded = self.unloaded();
        let asked = self.asked.all();
        Lists {
            now,
            at_unix,
            settings,
            errors,
            verifying,
            unloaded,
            asked,
            moves,
        }
    }

    fn row(
        &self,
        listed: &mut Listed,
        session: Option<&Arc<Session>>,
        at: &Lists,
        previous: &PeerUploadSamples,
        samples: &mut PeerUploadSamples,
    ) -> TorrentRow {
        let mut row = self.row_of_record(listed, at);
        let seed = &listed.seed;
        let handle = listed.id.and_then(|id| session?.get(TorrentIdOrHash::Hash(id)));
        if let Some(handle) = handle {
            row_in_session(&mut row, listed, &handle, at, previous, samples);
        }
        match at.moves.get(&seed.info_hash) {
            Some(&Some(fraction)) => row.state = SeedState::Moving { fraction },
            waits => row.move_waits = waits.is_some(),
        }
        // Its files are checked in a folder pointed at by hand (`relocate.rs`), out of its
        // session: the check's own state.
        if let Some(job) = at.verifying.get(&seed.info_hash) {
            row.state = SeedState::Checking {
                fraction: job.fraction(),
            };
            row.check = Some(checking::check_row(&job.check.stats(), &job.files));
            row.error = None;
        }
        row.file_check = self.file_checks.row(&seed.info_hash);
        if let Some(error) = at.errors.get(&seed.info_hash)
            && (seed.kind == Kind::Air || session.is_some())
        {
            row.state = SeedState::Error;
            row.error = Some(error.clone());
        }
        if seed.kind == Kind::Intake && !row.finished {
            row.queue_pos = Some(seed.queue_pos);
        }
        row
    }

    /// What the list itself says of a torrent.
    fn row_of_record(&self, listed: &mut Listed, at: &Lists) -> TorrentRow {
        let record = listed.record(at.at_unix);
        let (seed, meta) = (&listed.seed, listed.meta.as_deref());
        let stopped = stopped_state(seed);
        let selected_bytes =
            meta.map_or(seed.total_bytes, |m| m.selected_bytes(seed.only_files.as_deref()));
        let limits = crate::share::resolve(seed, &at.settings);
        TorrentRow {
            record,
            up_limit_kib: seed.up_limit_kib,
            down_limit_kib: seed.down_limit_kib,
            peer_limit: seed.peer_limit,
            seed_time_limit_mins: limits.seed_time_mins,
            seeding_secs: seed.seeding_secs,
            forced: seed.forced,
            asked: at.asked.get(&seed.info_hash).map(|(_, what)| *what),
            kind: seed.kind,
            state: match seed.kind {
                Kind::Air => stopped.unwrap_or(SeedState::WaitingAdapter),
                // Its session runs and takes the list in steps: this one's turn comes.
                Kind::Intake if at.unloaded.contains(&seed.info_hash) => {
                    load::unloaded_state(seed)
                }
                Kind::Intake => stopped.unwrap_or(SeedState::WaitingNetwork),
            },
            total_bytes: seed.total_bytes,
            selected_bytes,
            progress_bytes: if seed.finished_unix.is_some() {
                selected_bytes
            } else {
                0
            },
            uploaded_bytes: seed.uploaded_total,
            downloaded_bytes: seed.downloaded_total,
            added_unix: seed.added_unix,
            finished: seed.finished_unix.is_some(),
            finished_unix: seed.finished_unix,
            first_copy_unix: seed.first_copy_unix,
            ratio_limit: limits.ratio,
            pause_reason: seed.pause_reason,
            paused_with_all: seed.paused_with_all,
            super_seeding: seed.super_seeding,
            web_seeds: match (&seed.web_seeds, &seed.http_seeds) {
                (Some(web), Some(http)) => {
                    u32::try_from(web.len() + http.len()).unwrap_or(u32::MAX)
                }
                _ => meta.map_or(0, |meta| meta.web_seeds),
            },
            sequential: seed.sequential,
            first_last_pieces: seed.first_last_pieces,
            note: self.file_move_note(&seed.info_hash).map(|note| sanitize(&note)),
            share: seed.share_limits(),
            inactive_limit_mins: limits.inactive_mins,
            idle_secs: seed.share.idle_secs,
            stalled_secs: seed.stalled_secs,
            share_action: limits.action,
            share_from: limits.from,
            limits_hit: if seed.finished_unix.is_some() {
                crate::share::Given::of(seed, selected_bytes).hits(&limits)
            } else {
                Default::default()
            },
            auto_tmm: seed.auto_tmm,
            folder_by_hand: seed.folder_by_hand,
            private: meta.is_some_and(|meta| meta.private),
            ..TorrentRow::default()
        }
    }

    /// The most a network moved in a second of this day.
    fn note_peak(&self, now: SystemTime, air: u64, intake: u64) {
        if air.max(intake) == 0 {
            return;
        }
        let local = chrono::DateTime::<chrono::Local>::from(now);
        let mut store = self.store.lock();
        let day = store
            .daily
            .entry(local.format("%Y-%m-%d").to_string())
            .or_default();
        let bytes_per_sec = air.max(intake);
        if day
            .peak
            .is_none_or(|peak| bytes_per_sec > peak.bytes_per_sec)
        {
            day.peak = Some(DayPeak {
                bytes_per_sec,
                at_unix: local.timestamp().max(0) as u64,
                kind: if air >= intake {
                    Kind::Air
                } else {
                    Kind::Intake
                },
            });
        }
        store.trim_daily();
    }
}

/// The list as the last snapshot had it (`Shared::last_list`): the next one brings it up to date and
/// makes anew only what has changed.
#[derive(Default)]
pub(super) struct LastList(Vec<Listed>);

#[derive(Default)]
struct Listed {
    seed: Seed,
    id: Option<Id20>,
    meta: Option<Arc<Metainfo>>,
    /// How long it has been running, seconds.
    running_secs: u64,
    /// What the rows say in words, and the clock hour it was made in; None once it is out of date.
    record: Option<(u64, Arc<TorrentRecord>)>,
}

impl LastList {
    /// Called with the list locked: nothing is copied that is the same.
    fn follow(&mut self, seeds: &[Seed]) {
        let same = |(listed, seed): (&Listed, &Seed)| listed.seed.info_hash == seed.info_hash;
        if self.0.len() != seeds.len() || !self.0.iter().zip(seeds).all(same) {
            let mut old: HashMap<String, Listed> =
                self.0.drain(..).map(|listed| (listed.seed.info_hash.clone(), listed)).collect();
            self.0.extend(seeds.iter().map(|seed| {
                old.remove(&seed.info_hash).unwrap_or_else(|| Listed {
                    id: Id20::from_str(&seed.info_hash).ok(),
                    ..Listed::default()
                })
            }));
        }
        for (listed, seed) in self.0.iter_mut().zip(seeds) {
            listed.follow(seed);
        }
    }

    fn note_metadata(&mut self, metadata: &HashMap<String, Arc<Metainfo>>) {
        for listed in &mut self.0 {
            let meta = metadata.get(&listed.seed.info_hash);
            if meta.map(Arc::as_ptr) != listed.meta.as_ref().map(Arc::as_ptr) {
                (listed.meta, listed.record) = (meta.cloned(), None);
            }
        }
    }

    fn note_running(&mut self, telemetry: &Telemetry) {
        let now = Instant::now();
        for listed in &mut self.0 {
            let observed = telemetry.observed.get(&listed.seed.info_hash);
            listed.running_secs = observed.map_or(0, |o| o.running_secs(now));
        }
    }
}

impl Listed {
    fn follow(&mut self, seed: &Seed) {
        // The counters that run on by themselves are in no record: they alone change nothing.
        let own = &mut self.seed;
        own.uploaded_total = seed.uploaded_total;
        own.downloaded_total = seed.downloaded_total;
        own.seeding_secs = seed.seeding_secs;
        own.stalled_secs = seed.stalled_secs;
        own.share.idle_secs = seed.share.idle_secs;
        if own != seed {
            own.clone_from(seed);
            self.record = None;
        }
    }

    fn record(&mut self, at_unix: u64) -> Arc<TorrentRecord> {
        let hour = at_unix / 3600;
        if let Some((made, record)) = &self.record
            && *made == hour
        {
            return record.clone();
        }
        let record = Arc::new(record_of(&self.seed, self.meta.as_deref(), at_unix));
        self.record = Some((hour, record.clone()));
        record
    }
}

fn record_of(seed: &Seed, meta: Option<&Metainfo>, at_unix: u64) -> TorrentRecord {
    #[cfg(test)]
    RECORDS.set(RECORDS.get() + 1);
    TorrentRecord {
        info_hash: seed.info_hash.clone(),
        name: seed.shown_name().to_owned(),
        original_name: seed.name.clone(),
        display_name: seed.display_name.clone(),
        category: seed.category.clone(),
        tags: seed.tags.clone(),
        folder: seed.folder.clone(),
        root: match meta {
            Some(meta) => seed.root_name(meta.multi_file),
            // Its files are not read yet: a record that keeps its root says it, and an
            // older one has its own folder when that is named like the torrent.
            None if seed.root.is_some() => seed.root_name(true),
            None => seed
                .folder
                .file_name()
                .filter(|n| n.to_string_lossy().eq_ignore_ascii_case(&seed.name)),
        }
        .map(|n| n.to_string_lossy().into_owned()),
        copy_marks: seed.copy_marks.clone(),
        up_hours: seed.up_hours.aligned(at_unix).to_vec(),
        final_folder: seed.final_folder.clone(),
        apart_folder: seed.split.as_ref().map(|s| s.folder.clone()),
        info_hash_v2: meta.and_then(|meta| meta.info_hash_v2.clone()),
        found_part: seed.found_part.clone(),
    }
}

#[cfg(test)]
thread_local! {
    /// How many records were made (`record_of`).
    static RECORDS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The engine's lists at one moment, for the rows of a snapshot.
struct Lists {
    now: SystemTime,
    at_unix: u64,
    settings: EngineSettings,
    errors: HashMap<String, String>,
    verifying: HashMap<String, Arc<relocate::Verifying>>,
    unloaded: HashSet<String>,
    asked: HashMap<String, (u64, Asked)>,
    /// Moving with how far it is, or only waiting for its turn.
    moves: HashMap<String, Option<f32>>,
}

/// The state of a torrent that somebody or something stopped.
fn stopped_state(seed: &Seed) -> Option<SeedState> {
    match seed.pause_reason {
        Some(PauseReason::Manual | PauseReason::DiskGuard | PauseReason::Session) => {
            Some(SeedState::Paused)
        }
        Some(PauseReason::Queue) => Some(SeedState::Queued),
        Some(PauseReason::Ratio) => Some(SeedState::Done),
        None => None,
    }
}

/// What the session of a torrent adds to its row.
fn row_in_session(
    row: &mut TorrentRow,
    listed: &Listed,
    handle: &ManagedTorrent,
    at: &Lists,
    previous: &PeerUploadSamples,
    samples: &mut PeerUploadSamples,
) {
    let (seed, meta) = (&listed.seed, listed.meta.as_deref());
    let stats = handle.stats();
    row.running_secs = listed.running_secs;
    let rest = rest::row(&stats);
    row.rest = rest.as_ref().map(|(row, _)| *row);
    row.state = match stats.state {
        TorrentStatsState::Error => SeedState::Error,
        state => stopped_state(seed).unwrap_or_else(|| match state {
            // Not paused by anyone: it waits for one of the few checks at once.
            TorrentStatsState::Initializing { paused: true } => SeedState::CheckWaiting,
            TorrentStatsState::Paused => SeedState::Paused,
            TorrentStatsState::Initializing { paused: false } => SeedState::Checking {
                fraction: if stats.total_bytes == 0 {
                    0.0
                } else {
                    (stats.progress_bytes as f32 / stats.total_bytes as f32).min(1.0)
                },
            },
            TorrentStatsState::Live if stats.finished => SeedState::Seeding,
            TorrentStatsState::Live => {
                rest.map_or(SeedState::Downloading, |(_, state)| state)
            }
            TorrentStatsState::Error => SeedState::Error,
        }),
    };
    if matches!(
        stats.state,
        TorrentStatsState::Live | TorrentStatsState::Paused
    ) {
        row.finished = stats.finished;
        row.progress_bytes = match &seed.only_files {
            Some(files) => files
                .iter()
                .filter_map(|&i| stats.file_progress.get(i))
                .sum(),
            None => stats.file_progress.iter().sum::<u64>().min(row.selected_bytes),
        };
    }
    row.error = stats.error.as_deref().map(sanitize);
    // Issue #9: the file the check reads now. One paused midway keeps its row (the
    // window says the check stopped); one paused before it read anything has none.
    let paused = checking::held(stats.state, seed.pause_reason.is_some());
    let files = meta.map(|m| &m.files[..]).unwrap_or_default();
    row.check = stats
        .check
        .as_ref()
        .filter(|c| checking::shows_check(c, paused))
        .map(|c| checking::check_row(c, files))
        .or_else(|| rest::check_row(&stats, files));
    // By its own name, not the one of what is kept of it (issue #34).
    if let Some(file) = row.check.as_mut().and_then(|c| c.file.as_mut())
        && let Some(gone) = meta.and_then(|m| m.deleted.get(&file.index))
    {
        file.path.clone_from(&gone.path);
    }
    if let Some(live) = &stats.live {
        row.up_speed_bps = live.upload_speed.as_bytes();
        row.down_speed_bps = live.download_speed.as_bytes();
        row.eta_secs = live.time_remaining.as_ref().map(|eta| eta.as_secs());
        row.peers_connected = live.snapshot.peer_stats.live;
        if !seed.paused {
            row.peers = snapshot_peers(handle, previous, samples);
        }
        if stats.finished && row.peers_connected == 0 && stats.total_bytes > 0 {
            // Nobody's pieces to count, and none are missed.
            (row.availability, row.lone_pieces) = (Some(0.0), Some(0));
        } else if let Some(l) = handle.live() {
            let copies = l.piece_availability();
            row.availability = crate::peer_facts::distributed_copies(&copies);
            // Of a finished one no piece is missed.
            row.lone_pieces = match stats.finished {
                true => Some(0),
                false => handle.pieces_without_a_source(&copies).ok(),
            };
        }
    }
    let not_asked = TrackerStatus::default();
    handle.each_tracker(|url, known| {
        let t = known.unwrap_or(&not_asked);
        row.trackers.push(TrackerRow {
            host: host_of(url),
            seeders: t.seeders,
            leechers: t.leechers,
            last_ok_secs: t
                .last_ok
                .and_then(|ok| at.now.duration_since(ok).ok())
                .map(|d| d.as_secs()),
            next_announce_secs: next_announce_secs(t, at.now),
            error: t.error.as_deref().map(sanitize),
            contacted: t.last_attempt.is_some(),
            updating: t.request.strong_count() > 0,
            warning: t.warning.as_deref().map(sanitize),
            sent_peers: t.sent_peers,
        });
    });
    row.seeders = row.trackers.iter().filter_map(|t| t.seeders).max();
    row.leechers = row.trackers.iter().filter_map(|t| t.leechers).max();
}

fn next_announce_secs(tracker: &TrackerStatus, now: SystemTime) -> Option<u64> {
    if tracker.error.is_some() {
        return None;
    }
    let interval = tracker.interval?;
    let remaining = match now.duration_since(tracker.last_ok?) {
        Ok(elapsed) => interval.saturating_sub(elapsed),
        Err(until_last_ok) => interval.saturating_add(until_last_ok.duration()),
    };
    Some(remaining.as_secs())
}

fn private_address(ip: Ipv4Addr) -> bool {
    let [a, b, _, _] = ip.octets();
    ip.is_private() || ip.is_link_local() || (a == 100 && (64..=127).contains(&b))
}

#[cfg(test)]
mod tests {
    use std::time::UNIX_EPOCH;

    use super::*;

    /// The rows of the engine's next snapshot, and how many records were made for them.
    fn next_rows(engine: &Engine) -> (Vec<TorrentRow>, usize) {
        let before = RECORDS.get();
        engine.shared.publish();
        (engine.snapshot().torrents.clone(), RECORDS.get() - before)
    }

    fn list_of(engine: &Engine, n: usize) {
        let seed = |i: usize| Seed {
            info_hash: format!("{i:040}"),
            name: format!("Pack {i}"),
            total_bytes: 100,
            folder: PathBuf::from(format!("D:\\Seeds\\Pack {i}")),
            kind: Kind::Intake,
            finished_unix: Some(5),
            queue_pos: i as u32,
            ..Default::default()
        };
        engine.shared.store.lock().seeds.extend((0..n).map(seed));
    }

    /// A row of a torrent that only counts on shares its record with the row before. One that was
    /// changed gets a new one, and nobody else does, wherever it stands in the list.
    #[tokio::test]
    async fn only_what_changed_is_made_anew() {
        let dir = tempfile::tempdir().unwrap();
        let engine = offline_in(dir.path());
        list_of(&engine, 5);
        let (first, made) = next_rows(&engine);
        assert_eq!((first.len(), made), (5, 5));
        {
            let mut store = engine.shared.store.lock();
            for seed in &mut store.seeds {
                seed.seeding_secs += 1;
                seed.share.idle_secs += 1;
                seed.uploaded_total += 700;
            }
        }
        let (second, made) = next_rows(&engine);
        assert_eq!(made, 0);
        assert!(second.iter().all(|r| (r.seeding_secs, r.idle_secs, r.uploaded_bytes) == (1, 1, 700)));
        let same = |a: &TorrentRow, b: &TorrentRow| Arc::ptr_eq(&a.record, &b.record);
        assert!(first.iter().zip(&second).all(|(a, b)| same(a, b)));

        {
            let mut store = engine.shared.store.lock();
            store.seeds[2].display_name = Some("Mine".into());
            store.seeds.remove(0);
            store.seeds.swap(0, 3);
        }
        let (third, made) = next_rows(&engine);
        assert_eq!(made, 1);
        let names: Vec<&str> = third.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["Pack 4", "Mine", "Pack 3", "Pack 1"]);
        assert!(same(&third[0], &first[4]) && same(&third[2], &first[3]) && same(&third[3], &first[1]));
        assert_eq!(first[2].name, "Pack 2", "the row of before is as it was");
    }

    /// Whatever is changed in the list or in what is known of a torrent's files, its row says what
    /// one made from nothing does.
    #[tokio::test]
    async fn a_kept_record_is_never_out_of_date() {
        let dir = tempfile::tempdir().unwrap();
        let engine = offline_in(dir.path());
        list_of(&engine, 1);
        next_rows(&engine);
        let changes: [fn(&mut Seed); 9] = [
            |s| s.name = "Other".into(),
            |s| s.display_name = Some("Shown".into()),
            |s| s.category = Some("Films".into()),
            |s| s.tags = vec!["new".into()],
            |s| s.folder = PathBuf::from("E:\\Moved\\Other"),
            |s| s.final_folder = Some(PathBuf::from("E:\\There")),
            |s| s.up_hours.add(unix_now(), 5000),
            |s| s.copy_marks = vec![crate::store::CopyMark { copies: 1, at_unix: None }],
            |s| s.root = Some(crate::adding::Root::Own),
        ];
        for (i, change) in changes.into_iter().enumerate() {
            change(&mut engine.shared.store.lock().seeds[0]);
            let (rows, made) = next_rows(&engine);
            assert_eq!(made, 1, "change {i}");
            let seed = engine.shared.store.lock().seeds[0].clone();
            assert_eq!(*rows[0].record, record_of(&seed, None, unix_now()), "change {i}");
        }
        let file = b"d4:infod6:lengthi4e4:name1:n12:piece lengthi16384e6:pieces20:aaaaaaaaaaaaaaaaaaaaee";
        let meta = Arc::new(Metainfo::parse(file).unwrap());
        let hash = format!("{:040}", 0);
        engine.shared.metadata.lock().insert(hash, meta);
        assert_eq!(next_rows(&engine).1, 1, "its files are known now");
        assert_eq!(next_rows(&engine).1, 0);
    }

    #[test]
    fn next_announce_is_estimated_from_the_last_success() {
        let last_ok = UNIX_EPOCH + Duration::from_secs(100);
        let mut tracker = TrackerStatus {
            last_ok: Some(last_ok),
            interval: Some(Duration::from_secs(60)),
            ..Default::default()
        };
        let now = last_ok + Duration::from_secs(25);
        assert_eq!(next_announce_secs(&tracker, now), Some(35));
        assert_eq!(
            next_announce_secs(&tracker, last_ok + Duration::from_secs(61)),
            Some(0)
        );
        tracker.error = Some("timeout".to_owned());
        assert_eq!(next_announce_secs(&tracker, now), None);
        tracker.error = None;
        tracker.interval = None;
        assert_eq!(next_announce_secs(&tracker, now), None);
        tracker.interval = Some(Duration::from_secs(60));
        tracker.last_ok = None;
        assert_eq!(next_announce_secs(&tracker, now), None);
    }
}
