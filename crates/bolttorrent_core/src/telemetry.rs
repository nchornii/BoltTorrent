use std::{
    collections::{BTreeMap, HashMap, VecDeque},
    path::{Path, PathBuf},
    sync::Arc,
    time::{Instant, SystemTime, UNIX_EPOCH},
};

use anyhow::Context;
use chrono::{DateTime, Local, NaiveDate};

use crate::{
    miles::copy_milestones,
    status::{Event, EventKind, History, Sample, WindowShare, largest_first, sanitize},
    store::{AirHours, CopyMark, DayTotals, Kind, Seed, UpDown, save_json},
    trend::{
        ChartSpan, GivenDays, LastUploads, MonthGiven, Moved, Part, Received, Trend, UploadDays,
    },
};

const EVENT_CAP: usize = 1000;
/// What comes by the hundred (a list of dead trackers, the checks of every start) leaves a full
/// journal before anything else does, until this many of the kind are left.
const ROUTINE_CAPS: [(EventKind, usize); 3] = [
    (EventKind::TrackerError, 200),
    (EventKind::CheckDone, 100),
    (EventKind::Upload, 400),
];
const HISTORY_MINUTES: usize = 30;
const SECONDS_PER_MINUTE: usize = 60;
const HISTORY_SECONDS: usize = HISTORY_MINUTES * SECONDS_PER_MINUTE;

#[derive(Default)]
pub(crate) struct Observation {
    pub traffic: (u64, u64, u64),
    pub checking: bool,
    pub finished: Option<bool>,
    pub errored: bool,
    /// When the torrent was last seen seeding, to add the time since to `seeding_secs`.
    pub seeding_mark: Option<Instant>,
    /// Milliseconds of seeding not yet counted as a whole second.
    pub seeding_carry_ms: u64,
    /// When the download was last seen receiving nothing, and the milliseconds not counted yet.
    stall_mark: Option<Instant>,
    stall_carry_ms: u64,
    /// Since when it runs (not checking, not paused).
    running_since: Option<Instant>,
}

/// What a download is doing, for the time it stands (`Seed::stalled_secs`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Fetching {
    /// Running and unfinished.
    Going,
    /// Not running, and nobody stopped it: the session starts or stops, or the check every start
    /// begins with. The time stands still, so a restart does not begin it again.
    Held,
    /// Paused, queued, finished or failed.
    Over,
}

/// The longest step of a counter: the PC slept, or the program hung, for the rest.
const LONGEST_STEP_SECS: u64 = 60;

/// How far back the clock may step as part of its ordinary correction.
const CLOCK_SLACK_SECS: u64 = 5;

impl Observation {
    /// Adds the time seeding since the last look to the seed's total.
    pub fn count_seeding(&mut self, seed: &mut Seed, seeding: bool, now: Instant) {
        if !seeding {
            self.seeding_mark = None;
            return;
        }
        if let Some(mark) = self.seeding_mark {
            // `Instant` runs on while the PC sleeps. A night asleep is neither seeding nor idle
            // time: counted, it would reach a share limit (and its action) at the first look.
            let step = u64::try_from(now.saturating_duration_since(mark).as_millis()).unwrap_or(0);
            let ms = self.seeding_carry_ms + step.min(LONGEST_STEP_SECS * 1000);
            seed.seeding_secs = seed.seeding_secs.saturating_add(ms / 1000);
            self.seeding_carry_ms = ms % 1000;
        }
        self.seeding_mark = Some(now);
    }

    /// Adds the time without a received byte since the last look to the seed's `stalled_secs`.
    pub fn count_stall(&mut self, seed: &mut Seed, fetching: Fetching, received: bool, now: Instant) {
        if fetching == Fetching::Over || received {
            seed.stalled_secs = 0;
            self.stall_carry_ms = 0;
        }
        if fetching != Fetching::Going {
            self.stall_mark = None;
            return;
        }
        if let Some(mark) = self.stall_mark.filter(|_| !received) {
            let step = u64::try_from(now.saturating_duration_since(mark).as_millis()).unwrap_or(0);
            let ms = self.stall_carry_ms + step.min(LONGEST_STEP_SECS * 1000);
            seed.stalled_secs = seed.stalled_secs.saturating_add(ms / 1000);
            self.stall_carry_ms = ms % 1000;
        }
        self.stall_mark = Some(now);
    }

    pub fn note_running(&mut self, running: bool, now: Instant) {
        self.running_since = running.then(|| self.running_since.unwrap_or(now));
    }

    pub fn running_secs(&self, now: Instant) -> u64 {
        self.running_since
            .map_or(0, |since| now.saturating_duration_since(since).as_secs())
    }
}

#[derive(Default)]
pub(crate) struct PendingTraffic {
    name: String,
    /// An Air torrent's: the daily history keeps Air's part apart.
    air: bool,
    up: u64,
    down: u64,
    disk: u64,
    peers_max: u32,
}

/// What a tick adds to the day besides its sample: Air's part of the traffic and how many peers
/// exchanged data in it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct TickDetail {
    pub air: UpDown,
    pub peers: u32,
}

struct Frame {
    sample: Sample,
    /// BoltTorrent ran in this second; false for the time it was closed or the computer slept.
    ran: bool,
    shares: HashMap<String, PendingTraffic>,
}

impl Frame {
    fn empty(at_unix: u64, ran: bool) -> Self {
        Self {
            sample: Sample {
                at_unix,
                up: 0,
                air_up: 0,
                down: 0,
                disk: 0,
            },
            ran,
            shares: HashMap::new(),
        }
    }
}

struct UploadSpell {
    name: String,
    kind: Kind,
    start: u64,
    date: Option<NaiveDate>,
    last: u64,
    bytes: u64,
    peers: u32,
}

impl UploadSpell {
    fn ended(&self, at_unix: u64, date: Option<NaiveDate>) -> bool {
        at_unix.saturating_sub(self.last) >= 600 || date != self.date
    }
}

pub(crate) struct Telemetry {
    path: PathBuf,
    /// Newest first, each with the revision it made.
    events: VecDeque<(u64, Event)>,
    events_rev: u64,
    dirty: bool,
    /// The last half hour, a frame a second without holes.
    history: VecDeque<Frame>,
    /// This run has counted a second: the ones before it are an earlier run's.
    counted: bool,
    /// What is remembered past the half hour; `trend_new`: nothing was kept before this start.
    trend: Trend,
    trend_new: bool,
    pub observed: HashMap<String, Observation>,
    pending: HashMap<String, PendingTraffic>,
    spells: HashMap<String, UploadSpell>,
    /// The incoming counter of Air's session at the last look, and when that was.
    air_seen: Option<(u64, u64)>,
    /// Issue #37: every event goes into the journal of torrents too.
    pub told: Option<Arc<librqbit::Journal>>,
}

impl Telemetry {
    pub fn load(data_dir: &Path) -> anyhow::Result<Self> {
        let path = data_dir.join("events.json");
        let mut events: VecDeque<Event> = match std::fs::read(&path) {
            Ok(bytes) => match serde_json::from_slice(&bytes) {
                Ok(events) => events,
                Err(e) => {
                    tracing::warn!(
                        "{} is damaged ({e}); starting a new journal",
                        path.display()
                    );
                    let _ = std::fs::rename(&path, path.with_extension("json.damaged"));
                    VecDeque::new()
                }
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => VecDeque::new(),
            Err(e) => return Err(e).with_context(|| format!("cannot read {}", path.display())),
        };
        events.truncate(EVENT_CAP);
        let events_rev = events.len() as u64;
        let (trend, kept) = Trend::load(data_dir);
        let mut out = Self {
            path,
            events_rev,
            events: (1..=events_rev).rev().zip(events).collect(),
            dirty: false,
            history: VecDeque::new(),
            counted: false,
            trend,
            trend_new: !kept,
            observed: HashMap::new(),
            pending: HashMap::new(),
            spells: HashMap::new(),
            air_seen: None,
            told: None,
        };
        out.resume(unix_now());
        Ok(out)
    }

    /// The half hour goes on over a restart: its seconds before this start are those of the ten
    /// second steps kept.
    fn resume(&mut self, now: u64) {
        for (at, secs, moved, shares) in self.trend.recent(now) {
            self.pad(at, false);
            // The whole of a step, the rest of the division in its first second.
            let of = |v: u64, i: u64| v / secs + if i == 0 { v % secs } else { 0 };
            for i in 0..secs {
                let mut frame = Frame::empty(at + i, true);
                frame.sample.up = of(moved.up, i);
                frame.sample.air_up = of(moved.air_up, i);
                frame.sample.down = of(moved.down, i);
                frame.sample.disk = of(moved.disk, i);
                frame.shares = shares
                    .iter()
                    .map(|s| {
                        let share = PendingTraffic {
                            name: s.name.clone(),
                            air: s.air,
                            up: of(s.up, i),
                            down: of(s.down, i),
                            disk: 0,
                            peers_max: s.peers_max,
                        };
                        (s.info_hash.clone(), share)
                    })
                    .collect();
                self.push_frame(frame);
            }
        }
    }

    /// Frames for the seconds between the last one and `at_unix`, with nothing moved in them.
    fn pad(&mut self, at_unix: u64, ran: bool) {
        let Some(last) = self.history.back().map(|f| f.sample.at_unix) else {
            return;
        };
        let start = (last + 1).max(at_unix.saturating_sub(HISTORY_SECONDS as u64 - 1));
        for at_unix in start..at_unix {
            self.push_frame(Frame::empty(at_unix, ran));
        }
    }

    /// What the list knows, at the start: the hours the long history misses, and the torrents
    /// that are still there.
    pub fn settle(&mut self, daily: &BTreeMap<String, DayTotals>, seeds: &[Seed], now: u64) {
        self.trend.import(daily, seeds, now, self.trend_new);
        self.trend.keep_only(seeds);
    }

    /// A copy to write with no lock held.
    pub fn trend(&self) -> Trend {
        self.trend.clone()
    }

    pub fn record_event(&mut self, kind: EventKind, seed: Option<&Seed>, text: &str) {
        self.record_event_at(kind, seed, text, unix_now());
    }

    fn record_event_at(&mut self, kind: EventKind, seed: Option<&Seed>, text: &str, at_unix: u64) {
        self.push_event(
            kind,
            seed.map(|s| s.kind),
            seed.map(|s| (s.info_hash.as_str(), s.shown_name())),
            text,
            at_unix,
        );
    }

    pub fn record_link_event(&mut self, kind: EventKind, scope: Kind, text: &str) {
        self.push_event(kind, Some(scope), None, text, unix_now());
    }

    fn push_event(
        &mut self,
        kind: EventKind,
        scope: Option<Kind>,
        torrent: Option<(&str, &str)>,
        text: &str,
        at_unix: u64,
    ) {
        self.events_rev += 1;
        let event = Event {
            at_unix,
            kind,
            scope,
            info_hash: torrent.map(|(hash, _)| hash.to_owned()),
            name: torrent.map(|(_, name)| name.to_owned()),
            text: sanitize(text),
            hidden: false,
        };
        if let Some(journal) = &self.told {
            crate::engine::tell_event(journal, &event, false);
        }
        self.events.push_front((self.events_rev, event));
        if self.events.len() > EVENT_CAP {
            self.drop_one_event();
        }
        self.dirty = true;
    }

    /// Makes room in a full journal: the oldest of a routine kind that has more than its share,
    /// else the oldest of all.
    fn drop_one_event(&mut self) {
        let too_many = |kind: EventKind| {
            ROUTINE_CAPS.iter().any(|&(routine, cap)| {
                routine == kind && self.events.iter().filter(|(_, e)| e.kind == kind).count() > cap
            })
        };
        let crowded: Vec<EventKind> = ROUTINE_CAPS
            .iter()
            .map(|&(kind, _)| kind)
            .filter(|&kind| too_many(kind))
            .collect();
        match self
            .events
            .iter()
            .rposition(|(_, e)| crowded.contains(&e.kind))
        {
            Some(oldest) => {
                self.events.remove(oldest);
            }
            None => {
                self.events.pop_back();
            }
        }
    }

    pub fn save_events(&mut self) -> anyhow::Result<()> {
        if self.dirty {
            let events: Vec<&Event> = self.events.iter().map(|(_, e)| e).collect();
            save_json(&self.path, &events)?;
            self.dirty = false;
        }
        Ok(())
    }

    pub fn events_rev(&self) -> u64 {
        self.events_rev
    }

    pub fn events(&self) -> Vec<Event> {
        self.events.iter().map(|(_, e)| e.clone()).collect()
    }

    /// Revisions identify rows for this run, even after a new event moves them down the list.
    pub fn journal(&self) -> (u64, Vec<(u64, Event)>) {
        (self.events_rev, self.events.iter().cloned().collect())
    }

    /// Clears rows (by their revisions) from the journal's lists, or brings them back
    /// (`hidden` false). Nothing is removed: what counts events (the charts' losses of the
    /// adapter, Health, the awards, the programs) reads hidden ones as before. The file is
    /// written first: a failed write leaves the rows as they were. Returns the new revision.
    pub fn hide_events(&mut self, ids: &[u64], hidden: bool) -> anyhow::Result<u64> {
        let ids: std::collections::HashSet<_> = ids.iter().copied().collect();
        let changed: Vec<usize> = (0..self.events.len())
            .filter(|&i| ids.contains(&self.events[i].0) && self.events[i].1.hidden != hidden)
            .collect();
        if changed.is_empty() {
            return Ok(self.events_rev);
        }
        for &i in &changed {
            self.events[i].1.hidden = hidden;
        }
        let events: Vec<&Event> = self.events.iter().map(|(_, e)| e).collect();
        if let Err(e) = save_json(&self.path, &events) {
            for &i in &changed {
                self.events[i].1.hidden = !hidden;
            }
            return Err(e);
        }
        self.dirty = false;
        // A new revision without a new row: the window reads the journal again, and nothing
        // in it is news (`events_since` goes by the rows' own revisions).
        self.events_rev += 1;
        Ok(self.events_rev)
    }

    pub fn events_since(&self, revision: u64) -> (u64, Vec<Event>) {
        let new = self.events.iter().take_while(|(rev, _)| *rev > revision);
        (self.events_rev, new.map(|(_, e)| e.clone()).collect())
    }

    pub fn update_copy_marks(
        &mut self,
        seed: &mut Seed,
        selected_bytes: u64,
        at_unix: u64,
    ) -> bool {
        let total = seed.uploaded_total.checked_div(selected_bytes).unwrap_or(0);
        let first_copy_unix = seed.first_copy_unix;
        let reached = copy_milestones().take_while(|&copies| {
            u64::from(copies) <= total || (copies == 1 && first_copy_unix.is_some())
        });
        if seed.copy_marks_since.is_none() {
            seed.copy_marks.extend(reached.map(|copies| CopyMark {
                copies,
                at_unix: if copies == 1 { first_copy_unix } else { None },
            }));
            seed.copy_marks_since = Some(at_unix);
            return true;
        }
        let mut highest = None;
        for copies in reached {
            if seed.copy_marks.iter().any(|mark| mark.copies == copies) {
                continue;
            }
            seed.copy_marks.push(CopyMark {
                copies,
                at_unix: Some(if copies == 1 {
                    first_copy_unix.unwrap_or(at_unix)
                } else {
                    at_unix
                }),
            });
            if copies == 1 && first_copy_unix.is_none() {
                seed.first_copy_unix = Some(at_unix);
                self.record_event_at(
                    EventKind::FirstCopy,
                    Some(seed),
                    "Uploaded one full copy",
                    at_unix,
                );
            }
            highest = Some(copies);
        }
        if let Some(copies) = highest.filter(|&copies| copies > 1) {
            self.record_event_at(EventKind::Copies, Some(seed), &copies.to_string(), at_unix);
        }
        highest.is_some()
    }

    pub fn add_traffic(&mut self, seed: &mut Seed, now: (u64, u64, u64), peers: u32, at_unix: u64) {
        let last = &mut self
            .observed
            .entry(seed.info_hash.clone())
            .or_default()
            .traffic;
        let up = counter_delta(last.0, now.0);
        let down = counter_delta(last.1, now.1);
        let disk = counter_delta(last.2, now.2);
        *last = now;
        seed.uploaded_total = seed.uploaded_total.saturating_add(up);
        seed.downloaded_total = seed.downloaded_total.saturating_add(down);
        if up > 0 {
            seed.up_hours.add(at_unix, up);
            self.trend.count_day(&seed.info_hash, at_unix, up);
            let name = seed.shown_name();
            self.trend.count_month(&seed.info_hash, name, seed.total_bytes, at_unix, up);
            self.add_spell_upload(seed, up, peers, at_unix);
        }
        if up != 0 || down != 0 || disk != 0 {
            let pending = self
                .pending
                .entry(seed.info_hash.clone())
                .or_insert_with(|| PendingTraffic {
                    name: seed.shown_name().to_owned(),
                    air: seed.kind == Kind::Air,
                    ..Default::default()
                });
            pending.up = pending.up.saturating_add(up);
            pending.down = pending.down.saturating_add(down);
            pending.disk = pending.disk.saturating_add(disk);
            pending.peers_max = pending.peers_max.max(peers);
        }
    }

    /// What a direct download (issue #46) received since the last look: it counts with the
    /// torrents' traffic, in the chart, the day and its own.
    pub fn count_direct(&mut self, id: &str, name: &str, bytes: u64) {
        let traffic = self.pending.entry(id.to_owned()).or_insert_with(|| PendingTraffic {
            name: name.into(),
            ..Default::default()
        });
        traffic.down = traffic.down.saturating_add(bytes);
        traffic.disk = traffic.disk.saturating_add(bytes);
    }

    pub fn record_direct_event(&mut self, kind: EventKind, id: &str, name: &str, text: &str) {
        self.push_event(kind, Some(Kind::Intake), Some((id, name)), text, unix_now());
    }

    /// A look at Air's running session: the peers that connected since the last one, and the
    /// time it ran.
    pub fn count_air(&mut self, hours: &mut AirHours, incoming: u64, at_unix: u64) {
        let (seen, last) = self.air_seen.unwrap_or((0, at_unix));
        let secs = at_unix.saturating_sub(last).min(LONGEST_STEP_SECS);
        hours.add(at_unix, counter_delta(seen, incoming), secs);
        self.air_seen = Some((incoming, at_unix));
    }

    /// Air's session is over: the next one counts from zero.
    pub fn air_stopped(&mut self) {
        self.air_seen = None;
    }

    fn add_spell_upload(&mut self, seed: &Seed, up: u64, peers: u32, at_unix: u64) {
        let date = local_date(at_unix);
        // A refresh can see fresh traffic before the next tick closes the previous spell.
        if self
            .spells
            .get(&seed.info_hash)
            .is_some_and(|s| s.ended(at_unix, date))
            && let Some(spell) = self.spells.remove(&seed.info_hash)
        {
            self.record_upload_spell(&seed.info_hash, spell);
        }
        let spell = self
            .spells
            .entry(seed.info_hash.clone())
            .or_insert_with(|| UploadSpell {
                name: seed.shown_name().to_owned(),
                kind: seed.kind,
                start: at_unix,
                date,
                last: at_unix,
                bytes: 0,
                peers: 0,
            });
        spell.last = spell.last.max(at_unix);
        spell.bytes = spell.bytes.saturating_add(up);
        spell.peers = spell.peers.max(peers);
    }

    /// A spell that ended goes into the journal at the time of its last upload, so it stays on
    /// the day its traffic went out (a spell cut by midnight is dated 23:59, not 00:00).
    fn record_upload_spell(&mut self, hash: &str, spell: UploadSpell) {
        if spell.bytes >= 64 * 1024 {
            let secs = spell.last.saturating_sub(spell.start).saturating_add(1);
            let text = format!("bytes={};secs={secs};peers={}", spell.bytes, spell.peers);
            self.push_event(
                EventKind::Upload,
                Some(spell.kind),
                Some((hash, &spell.name)),
                &text,
                spell.last,
            );
        }
    }

    /// A tab's session stops (the app closes, the adapter goes): its spells of uploading end
    /// here and go into the journal, instead of being lost with the memory they live in.
    pub fn close_spells(&mut self, kind: Kind) {
        let ended: Vec<_> = self
            .spells
            .extract_if(|_, spell| spell.kind == kind)
            .collect();
        for (hash, spell) in ended {
            self.record_upload_spell(&hash, spell);
        }
    }

    /// The torrent leaves the list. What it sent day by day, for one that may come back
    /// (`Trend::put`).
    pub fn remove_seed(&mut self, hash: &str) -> Vec<(u64, u64)> {
        self.observed.remove(hash);
        self.spells.remove(hash);
        self.trend.take(hash)
    }

    /// The torrent is back with what `remove_seed` gave.
    pub fn put_days(&mut self, hash: &str, days: Vec<(u64, u64)>) {
        self.trend.put(hash, days);
    }

    /// These torrents are back in the list: the newest «removed» of each leaves the journal, as
    /// if they had never left (`hide_events`: it is kept for what counts events).
    pub fn hide_removals(&mut self, hashes: &[String]) {
        let ids: Vec<u64> = hashes
            .iter()
            .filter_map(|hash| {
                (self.events.iter())
                    .find(|(_, e)| {
                        e.kind == EventKind::Removed && e.info_hash.as_ref() == Some(hash)
                    })
                    .map(|(id, _)| *id)
            })
            .collect();
        if let Err(e) = self.hide_events(&ids, true) {
            tracing::warn!("The journal still says removed: {e:#}");
        }
    }

    pub fn tick(&mut self, at_unix: u64) -> (Sample, TickDetail) {
        self.follow_clock(at_unix);
        if !self.spells.is_empty() {
            let date = local_date(at_unix);
            let ended: Vec<_> = self
                .spells
                .extract_if(|_, spell| spell.ended(at_unix, date))
                .collect();
            for (hash, spell) in ended {
                self.record_upload_spell(&hash, spell);
            }
        }
        let mut sample = Sample {
            at_unix,
            up: 0,
            air_up: 0,
            down: 0,
            disk: 0,
        };
        let mut detail = TickDetail::default();
        let shares = std::mem::take(&mut self.pending);
        for traffic in shares.values() {
            sample.up = sample.up.saturating_add(traffic.up);
            sample.down = sample.down.saturating_add(traffic.down);
            sample.disk = sample.disk.saturating_add(traffic.disk);
            if traffic.air {
                detail.air.up = detail.air.up.saturating_add(traffic.up);
                detail.air.down = detail.air.down.saturating_add(traffic.down);
            }
            detail.peers = detail.peers.saturating_add(traffic.peers_max);
        }
        sample.air_up = detail.air.up;
        let moved = Moved {
            up: sample.up,
            air_up: sample.air_up,
            down: sample.down,
            disk: sample.disk,
        };
        let parts = shares
            .iter()
            .filter(|(_, s)| s.up > 0 || s.down > 0)
            .map(|(hash, s)| Part {
                info_hash: hash,
                name: &s.name,
                air: s.air,
                up: s.up,
                down: s.down,
                peers: s.peers_max,
            });
        self.trend.add(at_unix, moved, parts);
        let first = !std::mem::replace(&mut self.counted, true);
        if let Some(last) = self.history.back_mut()
            && sample.at_unix <= last.sample.at_unix
        {
            sample.at_unix = last.sample.at_unix;
            last.sample.up = last.sample.up.saturating_add(sample.up);
            last.sample.air_up = last.sample.air_up.saturating_add(sample.air_up);
            last.sample.down = last.sample.down.saturating_add(sample.down);
            last.sample.disk = last.sample.disk.saturating_add(sample.disk);
            last.ran = true;
            for (hash, share) in shares {
                let prev = last.shares.entry(hash).or_insert_with(|| PendingTraffic {
                    name: share.name.clone(),
                    air: share.air,
                    ..Default::default()
                });
                prev.up = prev.up.saturating_add(share.up);
                prev.down = prev.down.saturating_add(share.down);
                prev.peers_max = prev.peers_max.max(share.peers_max);
            }
        } else {
            // A look that came late still looked; after a minute the computer slept, and before
            // the first look BoltTorrent was closed.
            let late = self
                .history
                .back()
                .is_some_and(|f| at_unix - f.sample.at_unix <= LONGEST_STEP_SECS);
            self.pad(at_unix, late && !first);
            self.push_frame(Frame { sample, ran: true, shares });
        }
        (sample, detail)
    }

    /// The clock was set back (a PC that started with a wrong time, then asked a time server):
    /// what was recorded moves with it, so the graph goes on from here. Without this every
    /// second would be added to the last one until the clock is there again.
    fn follow_clock(&mut self, at_unix: u64) {
        let Some(last) = self.history.back().map(|f| f.sample.at_unix) else {
            return;
        };
        if at_unix.saturating_add(CLOCK_SLACK_SECS) >= last {
            return;
        }
        let back = last - at_unix + 1;
        for frame in &mut self.history {
            frame.sample.at_unix = frame.sample.at_unix.saturating_sub(back);
        }
        for spell in self.spells.values_mut() {
            spell.start = spell.start.saturating_sub(back);
            spell.last = spell.last.saturating_sub(back);
            spell.date = local_date(spell.start);
        }
        self.trend.set_back(back);
    }

    fn push_frame(&mut self, frame: Frame) {
        if self.history.len() == HISTORY_SECONDS {
            self.history.pop_front();
        }
        self.history.push_back(frame);
    }

    /// The last second this run counted.
    pub fn sample(&self) -> Option<Sample> {
        self.history
            .back()
            .filter(|_| self.counted)
            .map(|frame| frame.sample)
    }

    pub fn history(&self, span: ChartSpan) -> History {
        let last = self.history.back().map(|f| f.sample.at_unix);
        if span != ChartSpan::HalfHour {
            return self.trend.history(span, last.unwrap_or_else(unix_now));
        }
        History {
            end_unix: last.unwrap_or(0),
            step: 1,
            secs: self.history.iter().map(|f| u32::from(f.ran)).collect(),
            up: self.history.iter().map(|f| f.sample.up).collect(),
            air_up: self.history.iter().map(|f| f.sample.air_up).collect(),
            down: self.history.iter().map(|f| f.sample.down).collect(),
            disk: self.history.iter().map(|f| f.sample.disk).collect(),
            ..History::default()
        }
    }

    /// What came down in the last `secs` seconds, bytes: in all, and by torrent (or file from a
    /// link). None until this run has counted that many in a row.
    pub fn down_of_late(&self, secs: u64) -> Option<(u64, HashMap<&str, u64>)> {
        let secs = usize::try_from(secs).ok()?;
        let late = || self.history.iter().rev().take(secs);
        if late().filter(|f| f.ran).count() < secs {
            return None;
        }
        let mut came: HashMap<&str, u64> = HashMap::new();
        for (hash, share) in late().flat_map(|f| &f.shares) {
            *came.entry(hash).or_default() += share.down;
        }
        Some((late().map(|f| f.sample.down).sum(), came))
    }

    pub fn minutes(&self, hash: &str) -> Vec<u64> {
        let mut buckets = vec![0u64; HISTORY_MINUTES];
        for (age, frame) in self.history.iter().rev().enumerate() {
            if let Some(share) = frame.shares.get(hash) {
                let bucket = &mut buckets[HISTORY_MINUTES - 1 - age / SECONDS_PER_MINUTE];
                *bucket = bucket.saturating_add(share.up);
            }
        }
        buckets
    }

    /// What the torrent received since `since`, when it was added.
    pub fn received(&self, hash: &str, since: u64) -> Received {
        let mut minutes = vec![0u64; HISTORY_MINUTES];
        for (age, frame) in self.history.iter().rev().enumerate() {
            if frame.sample.at_unix < since {
                break;
            }
            if let Some(share) = frame.shares.get(hash) {
                let bucket = &mut minutes[HISTORY_MINUTES - 1 - age / SECONDS_PER_MINUTE];
                *bucket = bucket.saturating_add(share.down);
            }
        }
        let now = self.history.back().map_or_else(unix_now, |f| f.sample.at_unix);
        Received { minutes, ..self.trend.received(hash, since, now) }
    }

    pub fn upload_days(&self, hash: &str) -> UploadDays {
        self.trend.upload_days(hash, unix_now())
    }

    pub fn last_uploads(&self) -> LastUploads {
        self.trend.last_uploads(unix_now())
    }

    pub fn months(&self) -> Vec<MonthGiven> {
        self.trend.months()
    }

    pub fn given(&self, days: u64) -> GivenDays {
        self.trend.given(days, unix_now())
    }

    pub fn window(&self, span: ChartSpan, from_unix: u64, to_unix: u64) -> Vec<WindowShare> {
        if span != ChartSpan::HalfHour {
            return self.trend.window(span, from_unix, to_unix);
        }
        let mut totals: HashMap<&str, WindowShare> = HashMap::new();
        for frame in &self.history {
            if !(from_unix..=to_unix).contains(&frame.sample.at_unix) {
                continue;
            }
            for (hash, share) in &frame.shares {
                let total = totals.entry(hash).or_insert_with(|| WindowShare {
                    info_hash: hash.clone(),
                    name: share.name.clone(),
                    air: share.air,
                    up: 0,
                    down: 0,
                    peers_max: 0,
                });
                total.up = total.up.saturating_add(share.up);
                total.down = total.down.saturating_add(share.down);
                total.peers_max = total.peers_max.max(share.peers_max);
            }
        }
        let mut shares: Vec<_> = totals
            .into_values()
            .filter(|s| s.up > 0 || s.down > 0)
            .collect();
        largest_first(&mut shares);
        shares
    }
}

fn counter_delta(last: u64, now: u64) -> u64 {
    now.checked_sub(last).unwrap_or(now)
}

fn local_date(at_unix: u64) -> Option<NaiveDate> {
    DateTime::from_timestamp(i64::try_from(at_unix).ok()?, 0)
        .map(|time| time.with_timezone(&Local).date_naive())
}

pub(crate) fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

#[cfg(test)]
mod tests;
