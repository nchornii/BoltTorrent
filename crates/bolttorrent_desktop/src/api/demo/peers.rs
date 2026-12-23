//! Peers, trackers and the network of the demo.

use super::*;

impl State {
    pub(super) fn peers(&mut self, h: &str) -> anyhow::Result<Vec<PeerDetail>> {
        let app = self.app.clone();
        let dt = self.find(h)?;
        let files: Vec<String> = dt
            .files
            .iter()
            .filter_map(|f| f.path.last().cloned())
            .collect();
        let t = &dt.t;
        let seed = u32::from_str_radix(&t.info_hash[..6], 16).unwrap_or(0);
        let mut r = Rng::new(seed);
        let clients: [Option<&str>; 7] = [
            Some("qBittorrent 5.0.3"),
            Some("Transmission 4.0.6"),
            Some("µTorrent 3.6.0"),
            Some("libtorrent 2.0.10"),
            Some("Deluge 2.1.1"),
            Some("rqbit 9.1.0"),
            None,
        ];
        let live = t.peers_connected;
        let total = live + r.below(6.0) as u32 + if live > 0 { 2 } else { 0 };
        let share = if live > 0 { 1.0 / live as f64 } else { 0.0 };
        let mut extra_rng = Rng::new(seed ^ 0x5eed);
        let mut out = Vec::with_capacity(total as usize);
        for i in 0..total {
            let state = if i < live {
                "live"
            } else {
                ["connecting", "queued", "dead", "not_needed"][r.below(4.0) as usize]
            };
            let is_live = state == "live";
            let first = [185, 94, 46, 79, 213, 2][(i % 6) as usize];
            let (b, c, d, port) = (
                r.below(255.0),
                r.below(255.0),
                r.below(254.0) + 1.0,
                10000.0 + r.below(50000.0),
            );
            let client = if is_live {
                clients[r.below(clients.len() as f64) as usize].map(str::to_owned)
            } else {
                None
            };
            let conn_kind = is_live.then(|| if r.next() < 0.75 { "tcp" } else { "utp" }.to_owned());
            let encrypted = is_live && r.next() < 0.6;
            let progress = is_live.then(|| ((r.next() * 100.0).round() / 100.0) as f32);
            let downloaded = if is_live && t.kind == Kind::Intake {
                r.below(400.0 * MB) as u64
            } else {
                0
            };
            let uploaded = if is_live {
                r.below(900.0 * MB) as u64
            } else {
                0
            };
            let down_bps = if is_live {
                (t.down_bps as f64 * share * (0.6 + r.next() * 0.8)).floor() as u64
            } else {
                0
            };
            let up_bps = if is_live {
                (t.up_bps as f64 * share * (0.6 + r.next() * 0.8)).floor() as u64
            } else {
                0
            };
            // The qBittorrent columns from a stream of their own, so the old ones stay as they
            // were.
            let extra = demo_peer_extra(
                &mut extra_rng,
                t,
                &files,
                is_live,
                conn_kind.as_deref() == Some("utp"),
                encrypted,
                progress,
                uploaded,
                &format!("{first}.{b}.{c}.{d}"),
                &app,
            );
            out.push(PeerDetail {
                addr: format!("{first}.{b}.{c}.{d}:{port}"),
                client,
                conn_kind,
                state: state.to_owned(),
                progress,
                downloaded_bytes: downloaded,
                uploaded_bytes: uploaded,
                down_bps,
                up_bps,
                encrypted,
                flags: extra.flags,
                relevance: extra.relevance,
                files: extra.files,
                contribution: extra.contribution,
                country: extra.country,
                host: extra.host,
                reconnect_in: (state == "dead").then_some(40),
            });
        }
        // I2P peers on running downloads (`demo/i2p.rs`).
        i2p::add_peers(
            &mut out,
            seed,
            t.kind == Kind::Intake && live > 0,
            t.total_bytes,
        );
        Ok(out)
    }

    pub(super) fn session_stats(&self) -> SessionStats {
        let live: u32 = self
            .torrents
            .iter()
            .filter(|t| self.live(t.t.kind))
            .map(|t| t.t.peers_connected)
            .sum();
        let s = &self.settings;
        SessionStats {
            uptime_secs: self.now - self.started + 7700,
            downloaded_bytes: self.sess_down as u64,
            uploaded_bytes: self.sess_up as u64,
            peers_live: live,
            peers_connecting: 4,
            peers_queued: 11,
            peers_seen: live + 63,
            peers_dead: 27,
            peers_not_needed: 5,
            tcp: ConnStat {
                attempts: 412,
                successes: 158,
                errors: 211,
            },
            utp: if s.utp || s.intake_utp {
                ConnStat {
                    attempts: 96,
                    successes: 41,
                    errors: 38,
                }
            } else {
                ConnStat::default()
            },
            blocked_incoming: 0,
            blocked_outgoing: 0,
            dht: (s.dht || s.intake_dht).then(|| DhtStats {
                nodes: if s.dht { 140 } else { 0 } + if s.intake_dht { 312 } else { 0 },
                outstanding_requests: 4,
                intake: s.intake_dht.then_some(DhtPart {
                    nodes_v4: 248,
                    nodes_v6: 64,
                    buckets_v4: 21,
                    buckets_v6: 9,
                    searched: 7,
                    lookups_running: 2,
                    rounds: 184,
                    manual_rounds: self.journal.searches,
                    sent_bytes: 1_920_441,
                    sent_packets: 21_870,
                    received_bytes: 4_811_205,
                    received_packets: 19_402,
                }),
                air: s.dht.then_some(DhtPart {
                    nodes_v4: 140,
                    buckets_v4: 17,
                    searched: 3,
                    rounds: 52,
                    sent_bytes: 412_380,
                    sent_packets: 4_960,
                    received_bytes: 988_114,
                    received_packets: 4_102,
                    ..DhtPart::default()
                }),
            }),
            wasted_bytes: (self.sess_down * 0.0021) as u64,
            requests_answered: 48_211,
            request_latency_ms_total: 48_211 * 184,
            io_queued_jobs: 3,
            io_queued_bytes: 3 * 16 * 1024,
            io_started_jobs: 96_402,
            io_wait_us_total: 96_402 * 310,
            io_written_jobs: 41_870,
            io_write_us_total: 41_870 * 420,
            announces_in_flight: 2,
            read_cache: demo_read_cache(&s.behaviour),
            all_time_up: (self.sess_up + 1873.4 * GB) as u64,
            all_time_down: (self.sess_down + 642.9 * GB) as u64,
        }
    }

    pub(super) fn set_network(&mut self, kind: Kind, net: NetworkSettings) -> anyhow::Result<()> {
        let on_off = |b: bool| if b { "on" } else { "off" };
        if kind == Kind::Air {
            if net.lsd || net.upnp {
                bail!("LSD and UPnP are not available on Air: they would bypass the adapter");
            }
            self.settings.dht = net.dht;
            self.settings.utp = net.utp;
            self.add_log(
                LogLevel::Info,
                "bolttorrent_core::engine",
                format!(
                    "Air session restarted: DHT {}, uTP {}",
                    on_off(net.dht),
                    on_off(net.utp)
                ),
            );
        } else {
            self.settings.intake_dht = net.dht;
            self.settings.intake_utp = net.utp;
            self.settings.intake_lsd = net.lsd;
            self.settings.intake_upnp = net.upnp;
            self.add_log(
                LogLevel::Info,
                "bolttorrent_core::engine",
                format!(
                    "Download session restarted: DHT {}, uTP {}, LSD {}, UPnP {}",
                    on_off(net.dht),
                    on_off(net.utp),
                    on_off(net.lsd),
                    on_off(net.upnp)
                ),
            );
        }
        self.emit();
        Ok(())
    }

    pub(super) fn trackers(&mut self, h: &str) -> anyhow::Result<Vec<TrackerRow>> {
        let extra = self.extra_trackers.get(h).cloned().unwrap_or_default();
        let t = self.find(h)?;
        let private = t.t.trackers.iter().any(|x| x.host.ends_with("example.org"));
        let base: Vec<String> =
            t.t.trackers
                .iter()
                .map(|x| {
                    if private {
                        format!("http://{}/ann?pk=••••••••", x.host)
                    } else {
                        format!("udp://{}:1337/announce", x.host)
                    }
                })
                .collect();
        let n = base.len();
        Ok(base
            .into_iter()
            .chain(extra)
            .enumerate()
            .map(|(index, url)| TrackerRow {
                id: address_id(&url),
                url,
                tier: if index < n { 0 } else { 1 },
            })
            .collect())
    }

    /// The engine's prefix change over the made-up addresses of `trackers`: the hosts of the
    /// torrent's own trackers follow, the added ones change in place.
    pub(super) fn replace_trackers(
        &mut self,
        hashes: &[String],
        from: &str,
        to: &str,
    ) -> anyhow::Result<TrackerReplace> {
        let whole = |u: &str| {
            ["http://", "https://", "udp://"].iter().any(|p| u.to_lowercase().starts_with(p))
                && !u.contains('…')
        };
        if !whole(from) || !whole(to) {
            bail!("The old and the new address must start with http://, https:// or udp:// and a host");
        }
        let starts = |u: &str| {
            u.get(..from.len()).is_some_and(|head| head.eq_ignore_ascii_case(from))
        };
        let mut report = TrackerReplace::default();
        for h in hashes {
            let urls = self.trackers(h)?;
            let n_base = self.find(h)?.t.trackers.len();
            let mut changed = 0;
            for (i, row) in urls.iter().enumerate() {
                if !starts(&row.url) {
                    continue;
                }
                let new = format!("{to}{}", &row.url[from.len()..]);
                if i < n_base {
                    let host = bolttorrent_core::host_of(&new);
                    self.find(h)?.t.trackers[i].host = host;
                } else if let Some(extra) = self.extra_trackers.get_mut(h) {
                    extra[i - n_base] = new;
                }
                changed += 1;
            }
            if changed > 0 {
                report.torrents += 1;
                report.trackers += changed;
            }
        }
        self.emit();
        Ok(report)
    }

    pub(super) fn remove_tracker(&mut self, h: &str, id: u64) -> anyhow::Result<RemovedTracker> {
        let rows = self.trackers(h)?;
        let Some(at) = rows.iter().position(|r| r.id == id) else {
            bail!("This tracker is not on the list any more");
        };
        let url = rows[at].url.clone();
        let t = self.find(h)?;
        let n = t.t.trackers.len();
        if at < n {
            if t.t.kind == Kind::Air && n == 1 {
                bail!("This is the private torrent's only tracker; it can't be removed");
            }
            let gone = t.t.trackers.remove(at);
            self.gone_trackers.insert(url.clone(), gone);
        } else if let Some(extra) = self.extra_trackers.get_mut(h) {
            extra.remove(at - n);
        }
        self.emit();
        Ok(RemovedTracker {
            entry: bolttorrent_core::TrackerEntry {
                url,
                tier: rows[at].tier,
            },
            at,
        })
    }

    pub(super) fn restore_tracker(&mut self, h: &str, r: RemovedTracker) -> anyhow::Result<()> {
        let gone = self.gone_trackers.remove(&r.entry.url);
        let t = self.find(h)?;
        let n = t.t.trackers.len();
        match gone {
            Some(tracker) => t.t.trackers.insert(r.at.min(n), tracker),
            None => {
                let extra = self.extra_trackers.entry(h.to_owned()).or_default();
                extra.insert(r.at.saturating_sub(n).min(extra.len()), r.entry.url);
            }
        }
        self.emit();
        Ok(())
    }
}
