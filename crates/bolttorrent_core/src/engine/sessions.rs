//! A session from its settings to its start: what librqbit is told for Air and for Intake, the
//! port it listens on, its blocklist and bans, and Air's list on its way into it (Intake's goes in
//! batches, `load.rs`). Who starts one and when: `supervisor.rs`.

use std::net::Ipv6Addr;

use librqbit::{
    ConnectionOptions, ListenerMode, ListenerOptions, PeerConnectionOptions,
    dht::DhtPersistenceConfig,
    dualstack::socket::probe_listen_port,
    storage::readonly::ReadOnlyStorageFactory,
};

use super::*;

/// DHT entry points, resolved through the adapter's DNS client only.
pub(super) const DHT_BOOTSTRAP: [&str; 4] = [
    "router.bittorrent.com:6881",
    "dht.transmissionbt.com:6881",
    "dht.libtorrent.org:25401",
    "router.utorrent.com:6881",
];

/// Intake's DHT, uTP, LSD and UPnP as they apply. While a proxy is set all four are off: they
/// use UDP or the local network directly, around the proxy. The saved switches stay as they
/// are and apply again once the proxy is gone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct IntakeNet {
    pub(super) dht: bool,
    pub(super) utp: bool,
    pub(super) lsd: bool,
    pub(super) upnp: bool,
}

impl IntakeNet {
    pub(super) fn of(settings: &EngineSettings) -> Self {
        let direct = settings.intake_proxy.is_none();
        Self {
            dht: settings.intake_dht && direct,
            utp: settings.intake_utp && direct,
            lsd: settings.intake_lsd && direct,
            upnp: settings.intake_upnp && direct,
        }
    }
}

impl Shared {
    pub(super) async fn start_air(self: &Arc<Self>, adapter: AdapterInfo) {
        if !self.may_go_through(&adapter) {
            return;
        }
        {
            let mut v = self.view.lock();
            v.link = Link::Starting {
                reason: "Starting session…".to_owned(),
            };
        }
        match self
            .build_session(Kind::Air, adapter.ipv4, |port| {
                self.air_options(&adapter, port)
            })
            .await
        {
            Ok((session, notice)) => {
                let up_since = unix_now();
                #[cfg(target_os = "linux")]
                self.hold_air_port(&adapter, session.listen_addr());
                self.restore_air(&session).await;
                let listen = session.listen_addr();
                {
                    let mut v = self.view.lock();
                    v.link = Link::Up { adapter, listen };
                    v.air_up_since_unix = Some(up_since);
                    v.sessions.air = Some(session.clone());
                }
                // A blocklist or ban that arrived while the session was starting reached only
                // the published sessions; this one is published now.
                self.apply_filters(&session);
                *self.next_air_start_after.lock() = None;
                if std::mem::take(&mut *self.adapter_was_down.lock()) {
                    self.link_event(EventKind::AdapterBack, Kind::Air, "Adapter available again");
                }
                if let Some(text) = &notice {
                    self.link_event(EventKind::PortFallback, Kind::Air, text);
                }
                self.set_notice(notice);
                self.save_logged().await;
                self.publish();
            }
            Err(e) => {
                let reason = format!("Could not start session: {}", why_not_started(&e));
                tracing::error!("{reason}");
                *self.next_air_start_after.lock() = Some(Instant::now() + Duration::from_secs(5));
                let mut v = self.view.lock();
                v.link = Link::Waiting { reason };
            }
        }
    }

    /// A peer that tries Air over uTP while it is off must not be answered by the kernel: its
    /// answer is tied to no adapter.
    #[cfg(target_os = "linux")]
    fn hold_air_port(&self, adapter: &AdapterInfo, listen: Option<SocketAddr>) {
        use librqbit::dualstack::{BindDevice, HeldPort};
        let device = BindDevice::new_from_name(&adapter.name).ok();
        let held = match (device, listen) {
            (Some(device), Some(listen)) if device.index().get() == adapter.index => {
                Some(HeldPort::of(&device, listen.port()))
            }
            _ => None,
        };
        let past = crate::adapter::answers_past(adapter, self.cfg.ipv6);
        let mut v = self.view.lock();
        v.air_held_port = held;
        v.air_answers_past = past;
    }

    fn air_options(&self, adapter: &AdapterInfo, listen_port: u16) -> SessionOptions {
        let cfg = &self.cfg;
        let mut peer_id = None;
        if let Some(prefix) = &cfg.peer_id_prefix {
            let mut id = [0u8; 20];
            id[..8].copy_from_slice(prefix.as_bytes());
            for b in &mut id[8..] {
                *b = rand::random_range(b'0'..=b'9');
            }
            peer_id = Some(Id20::new(id));
        }
        let (dht, utp) = self.network();
        let mut opts = SessionOptions {
            // Off by default. When on: bound to the adapter, bootstrap names resolved by the
            // adapter's DNS client, never asked about private torrents.
            dht: dht.then(|| DhtSessionConfig {
                bootstrap_addrs: Some(DHT_BOOTSTRAP.iter().map(|&a| a.to_owned()).collect()),
                port: None,
                persistence: Some(DhtPersistenceConfig {
                    dump_interval: None,
                    config_filename: Some(self.data_dir.join("dht.json")),
                }),
            }),
            bind_device_name: Some(adapter.name.clone()),
            fastresume: true,
            disable_persistence_restore: true,
            persistence: Some(SessionPersistenceConfig::Json {
                folder: Some(self.data_dir.join("session")),
            }),
            peer_id,
            listen: Some(ListenerOptions {
                // uTP listens on the UDP port with the TCP port's number, on the adapter's
                // address; outgoing uTP uses the same socket.
                mode: if utp {
                    ListenerMode::TcpAndUtp
                } else {
                    ListenerMode::TcpOnly
                },
                listen_addr: SocketAddr::from((Ipv4Addr::UNSPECIFIED, listen_port)),
                enable_upnp_port_forwarding: false,
                utp_opts: None,
                announce_port: cfg.announce_port,
                ipv4_only: !cfg.ipv6 || adapter.ipv6.is_none(),
                ..Default::default()
            }),
            connect: Some(ConnectionOptions {
                enable_tcp: true,
                proxy_url: None,
                peer_opts: Some(PeerConnectionOptions {
                    connect_timeout: cfg.peer_connect_timeout_secs.map(Duration::from_secs),
                    read_write_timeout: cfg.peer_read_write_timeout_secs.map(Duration::from_secs),
                    ..Default::default()
                }),
            }),
            default_storage_factory: Some(ReadOnlyStorageFactory::default().boxed()),
            disable_local_service_discovery: true,
            ipv4_only: !cfg.ipv6 || adapter.ipv6.is_none(),
            dns_servers: cfg.dns.iter().map(|d| d.0).collect(),
            shared_upload_limit: Some(self.upload_limiter.clone()),
            // Before `encryption`: its lock of the store lasts to the end of this expression.
            peer_rules: self.session_rules(Kind::Air),
            max_connected_peers: self.peer_limit_global(),
            // As Intake's: the one line of checks of both sessions decides (`check_queue.rs`).
            concurrent_init_limit: Some(crate::behaviour::MAX_CHECKING as usize),
            encryption: self.store.lock().settings.air_encryption,
            ..Default::default()
        };
        // Peer timeouts and DHT entry points of the Advanced page (`session_ctl.rs`).
        let settings = self.store.lock().settings.clone();
        self.apply_behaviour(Kind::Air, &mut opts, &settings);
        opts.journal = Some(self.journal.clone());
        opts
    }

    pub(super) fn peer_limit_global(&self) -> Option<usize> {
        self.store
            .lock()
            .settings
            .peer_limit_global
            .map(|n| n as usize)
    }

    async fn build_session(
        &self,
        kind: Kind,
        ipv4: Option<Ipv4Addr>,
        options: impl Fn(u16) -> SessionOptions,
    ) -> anyhow::Result<(Arc<Session>, Option<String>)> {
        let (fixed, remembered, label) = match kind {
            Kind::Air => (
                self.cfg.listen_port,
                self.store.lock().settings.air_port,
                "Air port",
            ),
            Kind::Intake => (
                self.cfg.intake_listen_port,
                self.store.lock().settings.intake_port,
                "Port",
            ),
        };
        let wanted = if fixed != 0 { Some(fixed) } else { remembered };
        let ip = port_probe_ip(kind, ipv4);
        if let Some(port) = wanted {
            // Check UDP even when uTP is off so enabling it later can keep this port.
            let available = probe_listen_port(SocketAddr::new(ip, port), fixed == 0);
            let result = match available {
                Ok(()) => self.open_session(options(port)).await,
                Err(e) => Err(e.into()),
            };
            match result {
                Ok(session) => return Ok((session, None)),
                Err(e) if port_unavailable(&e) => {
                    tracing::warn!("{label} {port} is unavailable: {e:#}")
                }
                Err(e) => return Err(e),
            }
        }

        for _ in 0..20 {
            let port = port_free_for_tcp_and_udp(ip, &[wanted])
                .context("Could not find a free TCP and UDP port")?;
            match self.open_session(options(port)).await {
                Ok(session) => {
                    if fixed == 0 {
                        let saved = self.edit_settings(|s| {
                            let (slot, lost) = match kind {
                                Kind::Air => (&mut s.air_port, &mut s.air_port_lost),
                                Kind::Intake => (&mut s.intake_port, &mut s.intake_port_lost),
                            };
                            *slot = Some(port);
                            // Busy twice in a row: the first one is the one that was chosen.
                            *lost = lost.or(remembered);
                            Ok(())
                        });
                        if let Err(e) = saved {
                            session.cancellation_token().cancel();
                            return Err(e);
                        }
                    }
                    let notice = wanted.map(|old| {
                        format!("{label} {old} is reserved or in use. Using port {port}.")
                    });
                    return Ok((session, notice));
                }
                Err(e) if port_unavailable(&e) => tracing::debug!("{label} {port}: {e:#}"),
                Err(e) => return Err(e),
            }
        }
        bail!("Could not open a free TCP and UDP port")
    }

    pub(super) async fn start_intake(self: &Arc<Self>) {
        let failing = matches!(self.view.lock().intake_link, IntakeLink::Error { .. });
        self.view.lock().intake_link = IntakeLink::Starting {
            reason: "Starting the download session".to_owned(),
        };
        self.open_load();
        self.publish();
        match self.build_intake().await {
            Ok((session, binding, notice)) => {
                let generation = self.begin_load();
                {
                    let mut v = self.view.lock();
                    v.intake_link = IntakeLink::Up {
                        listen_port: session.listen_addr().map(|addr| addr.port()),
                    };
                    v.intake_up_since_unix = Some(unix_now());
                    v.intake_binding = binding;
                    v.sessions.intake = Some(session.clone());
                }
                // See `start_air`: what changed during the start reaches this session too.
                self.apply_filters(&session);
                *self.next_intake_start_after.lock() = None;
                if let Some(text) = &notice {
                    self.link_event(EventKind::PortFallback, Kind::Intake, text);
                }
                // Up and published now: the list follows a batch at a time, and each download
                // seeds or checks as soon as it is in, not after the last one (issue #11). Every
                // one is registered with its storage, its check deferred: only the queue starts it.
                self.load_in_background(generation, &session);
            }
            Err(e) => {
                let reason = format!("Could not start the download session: {}", why_not_started(&e));
                tracing::error!("{reason}");
                if !failing {
                    self.link_event(EventKind::SessionError, Kind::Intake, &reason);
                }
                self.end_load();
                self.view.lock().intake_link = IntakeLink::Error { reason };
                *self.next_intake_start_after.lock() =
                    Some(Instant::now() + Duration::from_secs(5));
            }
        }
        self.save_logged().await;
        self.publish();
    }

    fn intake_options(
        &self,
        listen_port: u16,
        persistence: PathBuf,
        binding: Option<&IntakeBinding>,
    ) -> SessionOptions {
        let settings = self.store.lock().settings.clone();
        let net = IntakeNet::of(&settings);
        let mut listen = ListenerOptions::default();
        listen.listen_addr.set_port(listen_port);
        if binding.is_some() {
            listen.listen_addr = (Ipv4Addr::UNSPECIFIED, listen_port).into();
        }
        if net.utp {
            listen.mode = ListenerMode::TcpAndUtp;
            listen.require_utp = true;
        }
        listen.enable_upnp_port_forwarding = net.upnp;
        let mut opts = SessionOptions {
            dht: net.dht.then(|| DhtSessionConfig {
                persistence: Some(DhtPersistenceConfig {
                    config_filename: Some(self.data_dir.join("dht-intake.json")),
                    ..Default::default()
                }),
                ..Default::default()
            }),
            bind_device_name: binding.map(|b| b.adapter.name.clone()),
            // Until the list is in (`tick`).
            hold_quiet_reads: true,
            dns_servers: binding.map_or_else(Vec::new, IntakeBinding::dns_servers),
            // an adapter without IPv6 (most Wi-Fi at home) can't take the dual-stack [::] sockets
            ipv4_only: binding.is_some_and(|b| b.adapter.ipv6.is_none()),
            fastresume: true,
            disable_persistence_restore: true,
            persistence: Some(SessionPersistenceConfig::Json {
                folder: Some(persistence),
            }),
            listen: Some(listen),
            disable_local_service_discovery: !net.lsd,
            ratelimits: LimitsConfig {
                download_bps: kib_to_bps(crate::speed_rules::download_kib(&settings)),
                ..Default::default()
            },
            peer_rules: settings.rules.for_session(Kind::Intake),
            shared_upload_limit: Some(self.upload_limiter.clone()),
            max_connected_peers: settings.peer_limit_global.map(|n| n as usize),
            // The engine lets as many checks start as the setting says, in both sessions together
            // (`check_queue.rs`); the library's own slots only stand above that, so the setting
            // needs no restart.
            concurrent_init_limit: Some(crate::behaviour::MAX_CHECKING as usize),
            // Peers and HTTP trackers through the proxy; what cannot go through it is off
            // (`IntakeNet`), udp:// trackers are skipped (`session_trackers`). Air never gets one.
            connect: settings
                .intake_proxy
                .clone()
                .map(|proxy_url| ConnectionOptions {
                    proxy_url: Some(proxy_url),
                    ..Default::default()
                }),
            encryption: settings.intake_encryption,
            ..Default::default()
        };
        // Anonymous mode, tracker behaviour (`extras.rs`).
        self.intake_extras(&mut opts, &settings);
        // I2P (`i2p_api.rs`): Intake only.
        opts.i2p = settings.i2p.session_options(&self.data_dir);
        self.apply_behaviour(Kind::Intake, &mut opts, &settings);
        opts.journal = Some(self.journal.clone());
        opts
    }

    pub(super) fn intake_binding(&self) -> anyhow::Result<Option<IntakeBinding>> {
        let name = self.store.lock().settings.intake_adapter.clone();
        name.map(|name| {
            ensure!(
                !adapter::same_adapter(&self.air_adapter(), &name),
                "Downloads cannot use Air's adapter"
            );
            adapter::intake_binding(&name)
        })
        .transpose()
    }

    async fn build_intake(
        &self,
    ) -> anyhow::Result<(Arc<Session>, Option<IntakeBinding>, Option<String>)> {
        let binding = self.intake_binding()?;
        let persistence = self.data_dir.join("session-intake");
        self.move_intake_fastresume(&persistence).await?;
        let ipv4 = binding.as_ref().and_then(|b| b.adapter.ipv4);
        let (session, notice) = self
            .build_session(Kind::Intake, ipv4, |port| {
                self.intake_options(port, persistence.clone(), binding.as_ref())
            })
            .await?;
        Ok((session, binding, notice))
    }

    async fn open_session(&self, mut opts: SessionOptions) -> anyhow::Result<Arc<Session>> {
        let token = self.shutdown.child_token();
        let cancel_on_error = token.clone().drop_guard();
        opts.cancellation_token = Some(token);
        let session = Session::new_with_opts(self.data_dir.join("unused-downloads"), opts)
            .await
            .context("session")?;
        cancel_on_error.disarm();
        // Before any torrent is added to it.
        self.apply_filters(&session);
        Ok(session)
    }

    /// Gives the session the loaded blocklist and the banned addresses.
    fn apply_filters(&self, session: &Session) {
        let list = self
            .blocklist
            .lock()
            .as_ref()
            .map_or_else(|| Arc::new(IpRanges::default()), |(_, list)| list.clone());
        session.set_blocklist(list);
        let (banned, ranges) = crate::netx::split_bans(&self.store.lock().settings.banned);
        session.set_banned(banned);
        session.set_banned_ranges(Arc::new(ranges));
    }

    pub(super) fn apply_filters_to_sessions(&self) {
        let sessions = self.view.lock().sessions.clone();
        for session in [sessions.air, sessions.intake].into_iter().flatten() {
            self.apply_filters(&session);
        }
    }

    async fn move_intake_fastresume(&self, persistence: &Path) -> anyhow::Result<()> {
        tokio::fs::create_dir_all(persistence)
            .await
            .context("Could not create the download session's storage")?;
        let hashes: Vec<_> = self
            .store
            .lock()
            .seeds
            .iter()
            .filter(|seed| seed.kind == Kind::Intake)
            .filter_map(|seed| Id20::from_str(&seed.info_hash).ok())
            .collect();
        for hash in hashes {
            let file = format!("{hash:?}.bitv");
            let old = self.data_dir.join("session").join(&file);
            let new = persistence.join(file);
            if tokio::fs::try_exists(&new).await? {
                continue;
            }
            if let Err(e) = tokio::fs::rename(&old, &new).await
                && e.kind() != std::io::ErrorKind::NotFound
            {
                tracing::warn!(
                    "Could not move saved piece data of {hash:?} to the download session ({e}); it will be checked again"
                );
            }
        }
        Ok(())
    }

    /// Air's list into its starting session, all of it before the session is published: it is
    /// the user's own releases and short. Intake's goes in batches (`load.rs`).
    async fn restore_air(&self, session: &Arc<Session>) {
        let seeds: Vec<_> = self
            .store
            .lock()
            .seeds
            .iter()
            .filter(|seed| seed.kind == Kind::Air)
            .cloned()
            .collect();
        for chunk in seeds.chunks(64) {
            let prepared = self.prepare_many(chunk).await;
            for (seed, prepared) in chunk.iter().zip(prepared) {
                self.attach_ready(session, seed, Some(prepared), Vec::new(), false)
                    .await;
            }
        }
        self.collect(Kind::Air, session);
        self.reconcile(Kind::Air, Some(session)).await;
    }

    pub(super) fn reset_observations(&self, kind: Kind) {
        let store = self.store.lock();
        let hashes: HashSet<_> = store
            .seeds
            .iter()
            .filter(|seed| seed.kind == kind)
            .map(|seed| seed.info_hash.as_str())
            .collect();
        let mut telemetry = self.telemetry.lock();
        for hash in &hashes {
            telemetry.observed.remove(*hash);
        }
        if kind == Kind::Air {
            telemetry.air_stopped();
        }
        drop(telemetry);
        self.seed_errors
            .lock()
            .retain(|hash, _| !hashes.contains(hash.as_str()));
        self.peer_detail_samples
            .lock()
            .retain(|(hash, _), _| !hashes.contains(hash.as_string().as_str()));
    }
}

/// Why a session did not start, for the person to read. One reason says everything by itself.
fn why_not_started(e: &anyhow::Error) -> String {
    use librqbit::dualstack::Error;
    let refused = e
        .chain()
        .filter_map(|cause| cause.downcast_ref::<Error>())
        .find(|cause| matches!(cause, Error::AdapterRefused));
    match refused {
        Some(refused) => refused.to_string(),
        None => sanitize(&format!("{e:#}")),
    }
}

pub(super) fn port_probe_ip(kind: Kind, ipv4: Option<Ipv4Addr>) -> IpAddr {
    ipv4.map(IpAddr::V4).unwrap_or(match kind {
        Kind::Air => Ipv4Addr::UNSPECIFIED.into(),
        Kind::Intake => Ipv6Addr::UNSPECIFIED.into(),
    })
}

/// A port on `ip` that both a TCP listener and a UDP socket can take right now.
pub(super) fn port_free_for_tcp_and_udp(ip: IpAddr, exclude: &[Option<u16>]) -> Option<u16> {
    for _ in 0..64 {
        // Windows hands out blocks of ephemeral ports that can include excluded ranges.
        // Try explicit, independently chosen ports so one reserved block cannot stall startup.
        let port = rand::random_range(32768..=65535);
        if exclude.contains(&Some(port)) {
            continue;
        }
        if probe_listen_port(SocketAddr::new(ip, port), true).is_ok() {
            return Some(port);
        }
    }
    None
}

/// WSAEACCES (10013, reserved port range) or WSAEADDRINUSE (10048) while binding the listener. On
/// Linux EACCES (13): a port below 1024 is not for an ordinary user.
fn port_unavailable(e: &anyhow::Error) -> bool {
    if e.chain()
        .filter_map(|cause| cause.downcast_ref::<std::io::Error>())
        .any(|io| {
            io.kind() == std::io::ErrorKind::AddrInUse
                || matches!(io.raw_os_error(), Some(10013 | 10048))
                || cfg!(target_os = "linux") && io.raw_os_error() == Some(13)
        })
    {
        return true;
    }
    let text = format!("{e:#}");
    text.contains("os error 10013") || text.contains("os error 10048")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A port kept for administrators is taken like a busy one: another is opened. That the system
    /// will not tie a socket to the adapter (EPERM) is no matter of ports.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_port_that_needs_an_administrator_is_unavailable() {
        let error = |code| anyhow::Error::from(std::io::Error::from_raw_os_error(code)).context("session");
        assert!(port_unavailable(&error(13)) && port_unavailable(&error(98)));
        assert!(!port_unavailable(&error(1)) && !port_unavailable(&error(19)));
    }

    #[test]
    fn intake_sends_nothing_around_its_proxy() {
        let mut s = EngineSettings {
            intake_dht: true,
            intake_utp: true,
            intake_lsd: true,
            intake_upnp: true,
            ..Default::default()
        };
        let all = IntakeNet {
            dht: true,
            utp: true,
            lsd: true,
            upnp: true,
        };
        assert_eq!(IntakeNet::of(&s), all);
        s.intake_proxy = Some("socks5h://127.0.0.1:1080".into());
        let off = IntakeNet {
            dht: false,
            utp: false,
            lsd: false,
            upnp: false,
        };
        assert_eq!(IntakeNet::of(&s), off);
        assert!(s.intake_dht && s.intake_utp, "the saved switches stay");
    }
}
