//! Whom a torrent takes its pieces from and gives them to: the peers and their speeds, banned
//! addresses, web seeds.

use librqbit::{ConnectionKind, PeerStatsFilter, PeerStatsFilterState};

use super::*;
use crate::status::{PeerDetail, PeerRow};

#[derive(Clone, Copy)]
pub(super) struct PeerUploadSample {
    uploaded_bytes: u64,
    at: Instant,
}

pub(super) type PeerUploadSamples = HashMap<(Id20, SocketAddr), PeerUploadSample>;

#[derive(Clone, Copy)]
pub(super) struct PeerTrafficSample {
    pub(super) downloaded_bytes: u64,
    pub(super) uploaded_bytes: u64,
    pub(super) at: Instant,
}

impl Engine {
    /// Every peer the torrent knows in this session, connected or not.
    pub fn peers(&self, hash: &str) -> anyhow::Result<Vec<PeerDetail>> {
        let kind = self.shared.seed(hash)?.kind;
        let live = torrent_handle(self.shared.session(kind).as_ref(), hash).and_then(|h| h.live());
        let Some(live) = live else {
            return Ok(Vec::new());
        };
        let meta = self.shared.metainfo(hash).ok();
        Ok(self.shared.peer_details(&live, meta.as_deref()))
    }

    /// How many connected peers have each piece of a running torrent; empty while it is not
    /// running.
    pub fn piece_availability(&self, hash: &str) -> anyhow::Result<Vec<u32>> {
        let kind = self.shared.seed(hash)?.kind;
        Ok(torrent_handle(self.shared.session(kind).as_ref(), hash)
            .and_then(|h| h.live())
            .map(|live| live.piece_availability())
            .unwrap_or_default())
    }

    /// Connects the torrent to these peers using its session.
    /// Returns how many were new to it.
    pub fn add_peers(&self, hash: &str, peers: Vec<SocketAddr>) -> Answer<usize> {
        let hash = hash.to_owned();
        self.run(|sh| async move {
            let kind = sh.seed(&hash)?.kind;
            let session = sh.require_session(kind)?;
            let live = torrent_handle(Some(&session), &hash)
                .with_context(|| sh.not_open(&hash))?
                .live()
                .context("Torrent is not running")?;
            let mut added = 0;
            for addr in peers {
                if addr.port() == 0 || addr.ip().is_unspecified() {
                    continue;
                }
                if live
                    .add_peer_if_not_seen(addr)
                    .map_err(|e| anyhow!("Torrent is not running: {e}"))?
                {
                    added += 1;
                }
            }
            Ok(added)
        })
    }

    /// Refuses this peer (an IP, or IP:port) in both sessions from now on and disconnects it.
    pub fn ban_peer(&self, addr: &str) -> Answer<()> {
        let addr = addr.to_owned();
        self.run(|sh| async move { sh.set_ban(&addr, true).await })
    }

    pub fn unban_peer(&self, ip: &str) -> Answer<()> {
        let ip = ip.to_owned();
        self.run(|sh| async move { sh.set_ban(&ip, false).await })
    }

    /// The torrent's HTTP sources, BEP 19 web seeds and BEP 17 HTTP seeds in one list: the
    /// ones set from the window, else the .torrent's (a magnet's `ws=` are kept in it).
    pub fn web_seeds(&self, hash: &str) -> anyhow::Result<Vec<crate::web_seeds::HttpSource>> {
        let seed = self.shared.seed(hash)?;
        // In a session the torrent's own lists are the ones it uses (a magnet's ws= too, before
        // its metadata is known).
        if let Some(h) = torrent_handle(self.shared.session(seed.kind).as_ref(), hash) {
            let text = |l: Vec<url::Url>| l.into_iter().map(String::from).collect::<Vec<_>>();
            return Ok(crate::web_seeds::join(
                &text(h.web_seeds()),
                &text(h.http_seeds()),
            ));
        }
        let meta = if seed.web_seeds.is_none() || seed.http_seeds.is_none() {
            self.shared.metainfo(hash).ok()
        } else {
            None
        };
        let web = match (&seed.web_seeds, &meta) {
            (Some(list), _) => list.clone(),
            (None, Some(m)) => m.web_seed_urls.clone(),
            (None, None) => Vec::new(),
        };
        let http = match (&seed.http_seeds, &meta) {
            (Some(list), _) => list.clone(),
            (None, Some(m)) => m.http_seed_urls.clone(),
            (None, None) => Vec::new(),
        };
        Ok(crate::web_seeds::join(&web, &http))
    }

    /// Replaces the web seeds of an Intake torrent (Air never uses web seeds: they are HTTP
    /// outside the adapter). A running torrent restarts to take them.
    pub fn set_web_seeds(&self, hash: &str, urls: Vec<crate::web_seeds::HttpSource>) -> Answer<()> {
        let hash = hash.to_owned();
        self.run(|sh| async move { sh.set_web_seeds(&hash, urls).await })
    }
}

impl Shared {
    fn peer_details(
        &self,
        live: &librqbit::TorrentStateLive,
        meta: Option<&Metainfo>,
    ) -> Vec<PeerDetail> {
        let total_bytes = meta.map_or(0, |m| m.total_bytes);
        let file_name = |index: usize| -> Option<String> {
            let m = meta?;
            let pos = m.files.binary_search_by_key(&index, |f| f.index).ok()?;
            m.own_path(&m.files[pos]).last().cloned()
        };
        let snapshot = live.per_peer_stats_snapshot(PeerStatsFilter {
            state: PeerStatsFilterState::All,
        });
        let id = live.info_hash();
        let at = Instant::now();
        let mut samples = self.peer_detail_samples.lock();
        let mut fresh = Vec::with_capacity(snapshot.peers.len());
        let mut rows = Vec::with_capacity(snapshot.peers.len());
        for (addr, peer) in snapshot.peers {
            let key = (id, addr);
            let previous = samples.get(&key).copied();
            let sample = PeerTrafficSample {
                downloaded_bytes: peer.counters.fetched_bytes,
                uploaded_bytes: peer.counters.uploaded_bytes,
                at,
            };
            let connected = peer.conn_kind.is_some();
            let flags = if connected {
                crate::peer_facts::flags(&crate::peer_facts::FlagInput {
                    am_interested: peer.am_interested,
                    peer_choking: peer.peer_choking,
                    peer_interested: peer.peer_interested,
                    am_choking: peer.am_choking,
                    incoming: peer.incoming,
                    encrypted: peer.encrypted,
                    utp: matches!(peer.conn_kind, Some(ConnectionKind::Utp)),
                    sources: peer.sources,
                })
            } else {
                String::new()
            };
            rows.push(PeerDetail {
                flags,
                relevance: peer.relevance,
                files: peer.files.iter().filter_map(|&i| file_name(i)).collect(),
                contribution: crate::peer_facts::contribution(
                    sample.uploaded_bytes,
                    peer.progress,
                    total_bytes,
                ),
                country: None,
                host: None,
                reconnect_in: peer.reconnect_in,
                // An I2P peer shows as its `.b32.i2p` address.
                addr: crate::i2p::peer_address(&key.1).unwrap_or_else(|| key.1.clone()),
                client: peer.client_name,
                conn_kind: peer.conn_kind.map(|kind| {
                    match kind {
                        ConnectionKind::Tcp => "tcp",
                        ConnectionKind::Utp => "utp",
                        ConnectionKind::Socks => "socks",
                        ConnectionKind::I2p => "i2p",
                    }
                    .to_owned()
                }),
                encrypted: peer.encrypted,
                state: peer.state.replace(' ', "_"),
                progress: peer.progress,
                downloaded_bytes: sample.downloaded_bytes,
                uploaded_bytes: sample.uploaded_bytes,
                down_bps: counter_rate(
                    previous.map(|p| (p.downloaded_bytes, p.at)),
                    sample.downloaded_bytes,
                    at,
                ),
                up_bps: counter_rate(
                    previous.map(|p| (p.uploaded_bytes, p.at)),
                    sample.uploaded_bytes,
                    at,
                ),
            });
            fresh.push((key, sample));
        }
        samples.retain(|(hash, _), _| *hash != id);
        samples.extend(fresh);
        rows.sort_by(|a, b| {
            (b.state == "live")
                .cmp(&(a.state == "live"))
                .then_with(|| (b.up_bps + b.down_bps).cmp(&(a.up_bps + a.down_bps)))
                .then_with(|| b.uploaded_bytes.cmp(&a.uploaded_bytes))
                .then_with(|| a.addr.cmp(&b.addr))
        });
        rows
    }

    async fn set_ban(&self, addr: &str, banned: bool) -> anyhow::Result<()> {
        // An address, a CIDR block or a from-to range (qBittorrent 5.3).
        let rule = crate::netx::BanRule::parse(addr)?;
        let _guard = self.op_lock.lock().await;
        let mut list = self.store.lock().settings.banned.clone();
        let before = list.clone();
        list.retain(|known| crate::netx::BanRule::parse(known).ok() != Some(rule));
        if banned {
            list.push(rule.to_text());
            tracing::info!("Banned {} in both sessions", rule.to_text());
        }
        if list == before {
            return Ok(());
        }
        self.edit_settings(|s| {
            s.banned = list;
            Ok(())
        })?;
        self.apply_filters_to_sessions();
        self.publish();
        Ok(())
    }

    async fn set_web_seeds(
        &self,
        hash: &str,
        urls: Vec<crate::web_seeds::HttpSource>,
    ) -> anyhow::Result<()> {
        let _guard = self.op_lock.lock().await;
        let seed = self.seed(hash)?;
        ensure!(
            seed.kind == Kind::Intake,
            "Air does not use web seeds: they would go around the adapter"
        );
        let (web, http) = crate::web_seeds::clean_sources(urls)?;
        self.edit_seed(&seed.info_hash, |s| {
            s.web_seeds = Some(web.clone());
            s.http_seeds = Some(http.clone());
            Ok(())
        })?;
        let session = self.session(seed.kind);
        if let (Some(session), Some(handle)) =
            (&session, torrent_handle(session.as_ref(), &seed.info_hash))
        {
            self.collect(seed.kind, session);
            session.update_web_seeds(&handle, web, http).await.context(
                "Saved, but the torrent could not switch to the new web seeds. Pause and resume it",
            )?;
        }
        self.finish_action(seed.kind).await
    }
}

pub(super) fn snapshot_peers(
    handle: &ManagedTorrent,
    previous: &PeerUploadSamples,
    samples: &mut PeerUploadSamples,
) -> Vec<PeerRow> {
    let Some(live) = handle.live() else {
        return Vec::new();
    };
    let at = Instant::now();
    let mut peers = Vec::new();
    live.each_connected_peer(|addr, progress, uploaded_bytes| {
        let key = (handle.info_hash(), addr);
        let sample = PeerUploadSample { uploaded_bytes, at };
        let up_bps = peer_upload_bps(previous.get(&key).copied(), sample);
        samples.insert(key, sample);
        peers.push(PeerRow { progress, up_bps });
    });
    peers.sort_unstable_by(|a, b| {
        b.up_bps.cmp(&a.up_bps).then_with(|| {
            b.progress
                .partial_cmp(&a.progress)
                .unwrap_or(std::cmp::Ordering::Equal)
        })
    });
    peers.truncate(50);
    peers
}

fn peer_upload_bps(previous: Option<PeerUploadSample>, sample: PeerUploadSample) -> u64 {
    counter_rate(
        previous.map(|p| (p.uploaded_bytes, p.at)),
        sample.uploaded_bytes,
        sample.at,
    )
}

/// Bytes per second from two readings of a counter; 0 for the first reading or after a reset.
fn counter_rate(previous: Option<(u64, Instant)>, bytes: u64, at: Instant) -> u64 {
    let Some((previous_bytes, previous_at)) = previous else {
        return 0;
    };
    let bytes = bytes.saturating_sub(previous_bytes);
    let nanos = at.saturating_duration_since(previous_at).as_nanos();
    let bps = (u128::from(bytes) * 1_000_000_000)
        .checked_div(nanos)
        .unwrap_or_default();
    u64::try_from(bps).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn peer_upload_speed_uses_the_counter_delta_and_handles_resets() {
        let start = Instant::now();
        let sample = |millis, uploaded_bytes| PeerUploadSample {
            uploaded_bytes,
            at: start + Duration::from_millis(millis),
        };
        let first = sample(0, 1000);
        let second = sample(500, 1400);
        let reset = sample(1000, 100);
        assert_eq!(peer_upload_bps(None, first), 0);
        assert_eq!(peer_upload_bps(Some(first), second), 800);
        assert_eq!(peer_upload_bps(Some(second), reset), 0);
        assert_eq!(peer_upload_bps(Some(reset), sample(1250, 300)), 800);
        assert_eq!(peer_upload_bps(Some(reset), sample(1000, 300)), 0);
    }
}
