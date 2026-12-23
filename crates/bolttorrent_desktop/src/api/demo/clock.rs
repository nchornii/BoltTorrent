//! The demo's second: speeds drift, downloads finish, the queue advances, and what the window is told of it.

use super::*;

fn push_capped<T>(a: &mut Vec<T>, v: T) {
    a.push(v);
    if a.len() > SPAN {
        a.remove(0);
    }
}

/// An event noted while the torrents are borrowed, logged right after.
struct Pending {
    pub(super) kind: EventKind,
    pub(super) text: String,
    pub(super) hash: String,
    pub(super) name: String,
    pub(super) scope: Kind,
}

impl State {
    pub(super) fn up(&self) -> bool {
        self.link.is_up()
    }

    /// Whether a torrent's session is running: Air needs the adapter, Intake only the regular
    /// network.
    pub(super) fn live(&self, kind: Kind) -> bool {
        match kind {
            Kind::Air => self.up(),
            Kind::Intake => self.intake_link.is_up(),
        }
    }

    pub(super) fn tick(&mut self) {
        self.now += 1;
        let now = self.now;
        // `--scenario waking`: one more download comes in, those that can seed first.
        if self.opts.scenario == Scenario::Waking
            && let Some(t) = self
                .torrents
                .iter_mut()
                .filter(|t| t.t.state == StateName::Loading)
                .min_by_key(|t| !t.t.finished)
        {
            t.t.state = match (t.t.finished, t.t.pause_reason) {
                (true, Some(PauseReason::Ratio)) => StateName::Done,
                (true, _) => StateName::Seeding,
                (false, Some(PauseReason::Manual)) => StateName::Paused,
                (false, _) => StateName::Queued,
            };
        }
        let mut up_all = 0.0;
        let mut air_up = 0.0;
        let mut down_all = 0.0;
        let mut active = 0;
        let mut queue: Vec<usize> = (0..self.torrents.len())
            .filter(|&i| self.torrents[i].t.kind == Kind::Intake && !self.torrents[i].t.finished)
            // A file from a link has places of its own (issue #46).
            .filter(|&i| self.torrents[i].t.direct.is_none())
            .collect();
        queue.sort_by_key(|&i| self.torrents[i].t.queue_pos.unwrap_or(0));
        for i in queue {
            let t = &mut self.torrents[i];
            if t.t.state == StateName::Paused || t.t.pause_reason == Some(PauseReason::Manual) {
                continue;
            }
            if active < self.settings.max_active_downloads {
                if t.t.state == StateName::Queued {
                    t.t.state = StateName::Downloading;
                    t.t.pause_reason = None;
                    t.down_base = (1.0 + self.r.next() * 4.0) * MB;
                    t.t.peers_connected = 4 + self.r.below(10.0) as u32;
                }
                active += 1;
            } else if t.t.state == StateName::Downloading {
                t.t.state = StateName::Queued;
                t.t.pause_reason = Some(PauseReason::Queue);
            }
        }
        let quiet_cap = if self.settings.speed_mode == SpeedMode::Quiet {
            f64::from(self.settings.quiet_up_kib()) * 1024.0
        } else {
            f64::INFINITY
        };
        let up_wanted = or_one(
            self.torrents
                .iter()
                .filter(|t| matches!(t.t.state, StateName::Seeding | StateName::Downloading))
                .map(|t| t.up_base)
                .sum(),
        );
        let up_scale = (quiet_cap / up_wanted).min(1.0);
        let (air_on, intake_on) = (self.up(), self.intake_link.is_up());
        let match_all = self.settings.share.match_all;
        let mut pending: Vec<Pending> = Vec::new();

        for t in &mut self.torrents {
            let on = match t.t.kind {
                Kind::Air => air_on,
                Kind::Intake => intake_on,
            };
            let running = on && matches!(t.t.state, StateName::Seeding | StateName::Downloading);
            let drift = 0.85 + self.r.next() * 0.3;
            t.t.up_bps = if running {
                (t.up_base * drift * up_scale).floor() as u64
            } else {
                0
            };
            t.t.down_bps = if on && t.t.state == StateName::Downloading {
                let category = t.t.category.as_ref().and_then(|n| {
                    self.settings.categories.iter().find(|c| c.name == *n)?.rules.down_limit_kib
                });
                let cap = t.t.down_limit_kib.or(category).map_or(u64::MAX, |k| u64::from(k) * 1024);
                ((t.down_base * drift).floor() as u64).min(cap)
            } else {
                0
            };
            let mut note = |t: &Torrent, kind, text: &str| {
                pending.push(Pending {
                    kind,
                    text: text.to_owned(),
                    hash: t.info_hash.clone(),
                    name: t.name.clone(),
                    scope: t.kind,
                })
            };
            // One waiting in the line of checks (no fraction) waits for "Check first".
            checks::read_rest(t);
            t.read_chosen();
            if t.t.state == StateName::Checking && t.t.check_fraction.is_some() && on {
                let f = (t.t.check_fraction.unwrap_or(0.0) as f64 + 0.004).min(1.0);
                t.t.check_fraction = Some(f as f32);
                t.t.progress_bytes = (t.t.total_bytes as f64 * f).floor() as u64;
                if f >= 1.0 {
                    t.t.state = StateName::Seeding;
                    t.t.check_fraction = None;
                    t.up_base = 0.4 * MB;
                    note(&t.t, EventKind::CheckDone, "File check complete");
                }
                t.sync_check();
            }
            t.t.uploaded_bytes += t.t.up_bps;
            links::tick(t);
            if t.t.down_bps > 0 && t.t.direct.as_ref().is_some_and(|d| !d.size_known) {
                t.t.progress_bytes += t.t.down_bps;
                t.t.downloaded_bytes += t.t.down_bps;
            } else if t.t.down_bps > 0 {
                // What waits for its check is not asked for.
                let unread = t.t.rest.map_or(0, |r| r.bytes);
                let need = t.t.selected_bytes.saturating_sub(t.t.progress_bytes + unread);
                let got = need.min(t.t.down_bps);
                t.t.progress_bytes += got;
                t.t.downloaded_bytes += got;
                t.t.eta_secs = Some((need - got).div_ceil(t.t.down_bps.max(1)));
                if t.t.progress_bytes >= t.t.selected_bytes {
                    t.t.finished = true;
                    t.t.finished_unix = Some(now);
                    t.t.queue_pos = None;
                    t.t.state = if t.t.direct.is_some() { StateName::Done } else { StateName::Seeding };
                    t.t.down_bps = 0;
                    t.t.eta_secs = None;
                    t.up_base = 0.3 * MB;
                    note(&t.t, EventKind::DownloadDone, "Download complete");
                }
            } else {
                t.t.eta_secs = None;
            }
            if t.t.kind == Kind::Intake
                && t.t.finished
                && t.t.state == StateName::Seeding
                && limits::past(&t.t, match_all)
            {
                t.t.state = StateName::Done;
                t.t.pause_reason = Some(PauseReason::Ratio);
                note(&t.t, EventKind::RatioReached, "Ratio limit reached");
            }
            if t.t.kind == Kind::Air
                && t.t.first_copy_unix.is_none()
                && t.t.uploaded_bytes >= t.t.total_bytes
            {
                t.t.first_copy_unix = Some(now);
                t.t.copy_marks.push(CopyMark {
                    copies: 1,
                    at_unix: Some(now),
                });
                note(&t.t, EventKind::FirstCopy, "Uploaded one full copy");
            }
            // The next milestone, marked and told as the engine does.
            let last = t.t.copy_marks.last().map_or(0, |m| m.copies);
            if last > 0
                && let Some(next) = copy_milestones().find(|&m| m > last)
                && t.t.uploaded_bytes >= u64::from(next) * t.t.selected_bytes
            {
                t.t.copy_marks.push(CopyMark {
                    copies: next,
                    at_unix: Some(now),
                });
                note(&t.t, EventKind::Copies, &next.to_string());
            }
            t.t.peers = if running {
                peers_for(&mut self.r, t.t.peers_connected, t.t.up_bps as f64)
            } else {
                Vec::new()
            };
            for tr in &mut t.t.trackers {
                if let Some(n) = tr.next_announce_secs {
                    tr.next_announce_secs = Some(if n > 0 { n - 1 } else { 1800 });
                }
            }
            up_all += t.t.up_bps as f64;
            if t.t.kind == Kind::Air {
                air_up += t.t.up_bps as f64;
            }
            down_all += t.t.down_bps as f64;
            if !t.hist.up.is_empty() {
                push_capped(&mut t.hist.up, t.t.up_bps as f64);
                push_capped(&mut t.hist.down, t.t.down_bps as f64);
                push_capped(
                    &mut t.hist.peers,
                    if running { t.t.peers_connected } else { 0 },
                );
            }
        }
        for p in pending {
            self.event_raw(p.kind, &p.text, Some((p.hash, p.name)), Some(p.scope));
        }
        self.sess_up += up_all;
        self.sess_down += down_all;
        if self.r.next() < 0.35 {
            let (level, target, text) = LOGS[self.r.below(LOGS.len() as f64) as usize];
            self.add_log(level, target, text.to_owned());
        }
        let prev_down = self.hist.down.last().copied().unwrap_or(0.0);
        push_capped(&mut self.hist.up, up_all);
        push_capped(&mut self.hist.air_up, air_up);
        push_capped(&mut self.hist.down, down_all);
        let disk = (prev_down * (0.92 + self.r.next() * 0.1)).floor();
        push_capped(&mut self.hist.disk, disk);
        self.hist.end_unix = now;
        self.trend_tick();
        if let Some(today) = self.days.last_mut() {
            today.up += up_all as u64;
            today.down += down_all as u64;
            if let Some(air) = &mut today.air {
                air.up += air_up as u64;
            }
        }
        self.emit();
    }

    pub(super) fn event_raw(
        &mut self,
        kind: EventKind,
        text: &str,
        torrent: Option<(String, String)>,
        scope: Option<Kind>,
    ) {
        let (info_hash, name) = match torrent {
            Some((h, n)) => (Some(h), Some(n)),
            None => (None, None),
        };
        self.events_rev += 1;
        self.log.insert(
            0,
            EngineEvent {
                id: self.events_rev,
                at_unix: self.now,
                kind,
                info_hash,
                name,
                text: text.to_owned(),
                scope: Some(scope.unwrap_or(Kind::Air)),
                hidden: false,
            },
        );
    }

    pub(super) fn event(&mut self, kind: EventKind, text: &str, hash: &str) {
        let t = self
            .torrents
            .iter()
            .find(|t| t.t.info_hash == hash)
            .map(|t| (t.t.info_hash.clone(), t.t.name.clone(), t.t.kind));
        match t {
            Some((h, n, k)) => self.event_raw(kind, text, Some((h, n)), Some(k)),
            None => self.event_raw(kind, text, None, None),
        }
    }

    pub(super) fn snap(&self) -> Snapshot {
        let last = |a: &Vec<f64>| a.last().copied().unwrap_or(0.0) as u64;
        let mut torrents: Vec<Torrent> = self
            .torrents
            .iter()
            .map(|t| {
                let mut s = t.t.clone();
                s.limits_hit = limits::hits(&s, self.settings.share.match_all);
                if !self.live(s.kind)
                    && matches!(
                        s.state,
                        StateName::Seeding | StateName::Downloading | StateName::Checking
                    )
                {
                    s.state = match s.kind {
                        Kind::Air => StateName::WaitingAdapter,
                        Kind::Intake => StateName::WaitingNetwork,
                    };
                }
                s
            })
            .collect();
        // As `live.rs`: a download that finished leaves a gap in the demo's queue too.
        crate::views::list::queue::settle(&mut torrents);
        Snapshot {
            link: self.link.clone(),
            intake_link: self.intake_link.clone(),
            air_reach: self.air_reach(),
            intake_reach: self.intake_reach(),
            torrents,
            up_bps: self.torrents.iter().map(|t| t.t.up_bps).sum(),
            down_bps: self.torrents.iter().map(|t| t.t.down_bps).sum(),
            notice: (self.up() && !self.opts.scenario.empty())
                .then(|| PORT_MOVED.to_owned()),
            settings: self.settings.clone(),
            sample: Some(Sample {
                at_unix: self.hist.end_unix,
                up: last(&self.hist.up),
                air_up: last(&self.hist.air_up),
                down: last(&self.hist.down),
                disk: last(&self.hist.disk),
            }),
            events_rev: self.events_rev,
            parts_gone: self.parts_gone.clone(),
            air_question: self.air_question.clone(),
            startup: (self.opts.scenario == Scenario::Loading && self.intake_link.is_up()).then(
                || Startup {
                    step: StartupStep::Loading,
                    done: 1250,
                    total: 3163,
                    eta_secs: Some(1140),
                    current: self
                        .torrents
                        .iter()
                        .find(|t| t.t.state == StateName::Loading)
                        .map(|t| t.t.name.clone()),
                    load_waiting: 1913,
                    check_waiting: 12,
                    checking: 2,
                    ready: 1100,
                    seeding: 136,
                },
            )
            .or_else(|| self.waking()),
        }
    }

    /// What the start of `--scenario waking` says: the list counted in, 240 downloads a second
    /// from 1250 of 3163, then the checks of the 40 it found unchecked, three a second from 12.
    fn waking(&self) -> Option<Startup> {
        if self.opts.scenario != Scenario::Waking {
            return None;
        }
        let secs = (self.now - self.started) as usize;
        let loaded = (1250 + secs * 240).min(3163);
        let checked = 12 + secs.saturating_sub(8) * 3;
        if checked >= 40 {
            return None;
        }
        let (step, done, total, left) = if loaded < 3163 {
            (StartupStep::Loading, loaded, 3163, (3163 - loaded) / 240)
        } else {
            (StartupStep::Checking, checked, 40, (40 - checked) / 3)
        };
        Some(Startup {
            step,
            done,
            total,
            eta_secs: Some(left as u64 + 1),
            current: self
                .torrents
                .iter()
                .find(|t| t.t.state == StateName::Loading)
                .map(|t| t.t.name.clone()),
            load_waiting: 3163 - loaded,
            check_waiting: 40 - checked,
            checking: 2,
            ready: loaded - 40,
            seeding: loaded / 9,
        })
    }

    pub(super) fn emit(&self) {
        #[cfg(test)]
        if self.quiet {
            return;
        }
        let _ = self
            .tx
            .try_send(BackendEvent::Snapshot(Arc::new(self.snap())));
    }

    pub(super) fn toggle_adapter(&mut self) {
        if self.up() {
            self.link = Link::Waiting {
                reason: NO_ADAPTER.into(),
                adapter: DEMO_ADAPTER.into(),
            };
            self.lost_since = Some(self.now);
            self.event_raw(EventKind::AdapterLost, NO_ADAPTER, None, None);
        } else {
            self.link = Link::Up {
                adapter: "TorrentVPN".into(),
                address: "10.8.0.6".into(),
                listen_port: Some(51413),
            };
            self.lost_since = None;
            self.event_raw(
                EventKind::AdapterBack,
                "Adapter available again",
                None,
                None,
            );
        }
        self.emit();
    }
}
