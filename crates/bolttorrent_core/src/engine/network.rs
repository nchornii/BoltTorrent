//! What the window sets of the network: DHT and its like, the ports, the adapters, encryption.
//! Each is saved first; the session it changes starts again (`supervisor.rs`).

use super::{
    sessions::{port_free_for_tcp_and_udp, port_probe_ip},
    *,
};
use crate::adapter::AdapterRow;

impl Engine {
    /// Saves the networking settings and restarts the affected session when they change.
    pub fn set_network(&self, kind: Kind, dht: bool, utp: bool, lsd: bool, upnp: bool) -> Answer<()> {
        self.run(|sh| async move { sh.set_network(kind, dht, utp, lsd, upnp).await })
    }

    pub fn set_ports(&self, air: Option<i64>, intake: Option<i64>) -> Answer<()> {
        self.run(|sh| async move { sh.set_ports(air, intake).await })
    }

    /// Changes Intake's port alone (`set_ports` picks a new one for a port left out). Air keeps
    /// its port and its session.
    pub fn set_intake_port(&self, port: i64) -> Answer<()> {
        self.run(|sh| async move { sh.set_intake_port(port).await })
    }

    /// The ports of Air and Intake that config.toml sets: `set_ports` cannot change those.
    pub fn fixed_ports(&self) -> (Option<u16>, Option<u16>) {
        let cfg = &self.shared.cfg;
        let set = |p: u16| (p != 0).then_some(p);
        (set(cfg.listen_port), set(cfg.intake_listen_port))
    }

    pub fn adapters(&self) -> anyhow::Result<Vec<AdapterRow>> {
        let intake = self.shared.store.lock().settings.intake_adapter.clone();
        adapter::adapters(&self.shared.air_adapter(), intake.as_deref())
    }

    /// The name of Air's adapter: the one chosen in the window, else `interface` of config.toml.
    pub fn air_adapter(&self) -> String {
        self.shared.air_adapter()
    }

    /// Binds Air to the adapter called `name` (None: `interface` of config.toml). Saved. A
    /// running Air stops first and starts again on the new adapter; one that is not there yet
    /// is waited for, like any other.
    pub fn set_air_adapter(&self, name: Option<String>) -> Answer<()> {
        self.run(|sh| async move { sh.set_air_adapter(name).await })
    }

    pub fn set_intake_adapter(&self, name: Option<String>) -> Answer<()> {
        self.run(|sh| async move { sh.set_intake_adapter(name).await })
    }

    /// Protocol encryption of a session's peer connections ("prefer", "require", "allow"
    /// or "off"). Saved, and that session restarts when it changes.
    pub fn set_encryption(&self, kind: Kind, mode: EncryptionMode) -> Answer<()> {
        self.run(|sh| async move { sh.set_encryption(kind, mode).await })
    }

    /// (DHT, uTP) as they are in effect: the window's choice, else config.toml.
    pub fn network(&self) -> (bool, bool) {
        self.shared.network()
    }
}

impl Shared {
    pub(super) fn network(&self) -> (bool, bool) {
        let store = self.store.lock();
        (
            store.settings.dht.unwrap_or(self.cfg.dht),
            store.settings.utp.unwrap_or(self.cfg.utp),
        )
    }

    async fn set_network(
        self: &Arc<Self>,
        kind: Kind,
        dht: bool,
        utp: bool,
        lsd: bool,
        upnp: bool,
    ) -> anyhow::Result<()> {
        ensure!(
            kind != Kind::Air || !(lsd || upnp),
            "LSD and UPnP are not available on Air: they would bypass the adapter"
        );
        let _guard = self.lock_open().await?;
        let air_before = self.network();
        let (before, after) = self.edit_settings(|s| {
            match kind {
                // Only the one switched becomes the window's: config.toml still holds the other.
                Kind::Air => {
                    if dht != air_before.0 {
                        s.dht = Some(dht);
                    }
                    if utp != air_before.1 {
                        s.utp = Some(utp);
                    }
                }
                Kind::Intake => {
                    s.intake_dht = dht;
                    s.intake_utp = utp;
                    s.intake_lsd = lsd;
                    s.intake_upnp = upnp;
                }
            }
            Ok(())
        })?;
        let changed = match kind {
            Kind::Air => air_before != (dht, utp),
            Kind::Intake => before != after,
        };
        if changed {
            let reason = match kind {
                Kind::Air => "Changing Air network settings",
                Kind::Intake => "Changing the network settings",
            };
            self.restart_session(kind, reason).await;
        }
        self.publish();
        Ok(())
    }

    async fn set_ports(
        self: &Arc<Self>,
        air: Option<i64>,
        intake: Option<i64>,
    ) -> anyhow::Result<()> {
        let air = validate_port(air)?;
        let intake = validate_port(intake)?;
        let _guard = self.lock_open().await?;

        let previous = self.store.lock().settings.clone();
        // A port set in config.toml is the one used: another one would be saved, never opened.
        for (key, fixed, had, want) in [
            ("listen_port", self.cfg.listen_port, previous.air_port, air),
            ("intake_listen_port", self.cfg.intake_listen_port, previous.intake_port, intake),
        ] {
            ensure!(
                fixed == 0 || want.is_none_or(|p| p == fixed || Some(p) == had),
                "The port is set in config.toml ({key} = {fixed}). Change it there and restart BoltTorrent"
            );
        }
        let keep = |fixed: u16, had: Option<u16>, want: Option<u16>| match fixed {
            0 => want,
            fixed => want.or(had).or(Some(fixed)),
        };
        let air = keep(self.cfg.listen_port, previous.air_port, air);
        let intake = keep(self.cfg.intake_listen_port, previous.intake_port, intake);
        let air_ip = self.probe.probe().ok().and_then(|a| a.ipv4);
        let intake_ip = self
            .intake_binding()
            .ok()
            .flatten()
            .and_then(|b| b.adapter.ipv4);
        let pick = |ip, exclude: [Option<u16>; 2]| {
            port_free_for_tcp_and_udp(ip, &exclude)
                .context("Could not find a free TCP and UDP port")
        };
        let air = match air {
            Some(port) => port,
            None => pick(
                port_probe_ip(Kind::Air, air_ip),
                [previous.air_port, intake],
            )?,
        };
        let intake = match intake {
            Some(port) => port,
            None => pick(
                port_probe_ip(Kind::Intake, intake_ip),
                [previous.intake_port, Some(air)],
            )?,
        };
        self.edit_settings(|s| {
            s.air_port = Some(air);
            s.intake_port = Some(intake);
            // A port the owner sets is the one to keep from now on.
            if previous.air_port != Some(air) {
                s.air_port_lost = None;
            }
            if previous.intake_port != Some(intake) {
                s.intake_port_lost = None;
            }
            Ok(())
        })?;

        let air_changed = self.cfg.listen_port == 0 && previous.air_port != Some(air);
        let intake_changed =
            self.cfg.intake_listen_port == 0 && previous.intake_port != Some(intake);
        let restart_air = air_changed && self.session(Kind::Air).is_some();
        if restart_air {
            self.stop_session(Kind::Air, "Changing Air's port").await;
        }
        if intake_changed {
            self.restart_session(Kind::Intake, "Changing the port")
                .await;
        }
        if restart_air {
            self.resume_air().await;
        }
        self.publish();
        Ok(())
    }

    async fn set_intake_port(self: &Arc<Self>, port: i64) -> anyhow::Result<()> {
        let port = validate_port(Some(port))?;
        let _guard = self.lock_open().await?;
        // A port set in config.toml is the one used: another one would be saved, never opened.
        let fixed = self.cfg.intake_listen_port;
        if fixed != 0 && port == Some(fixed) {
            return Ok(());
        }
        ensure!(
            fixed == 0,
            "The port is set in config.toml (intake_listen_port = {fixed}). Change it there and restart BoltTorrent"
        );
        let had = self.store.lock().settings.clone();
        if had.intake_port == port {
            return Ok(());
        }
        ensure!(had.air_port != port, "Air uses this port: choose another one for downloads");
        self.edit_settings(|s| {
            s.intake_port = port;
            s.intake_port_lost = None;
            Ok(())
        })?;
        self.restart_session(Kind::Intake, "Changing the port")
            .await;
        self.publish();
        Ok(())
    }

    /// The name of Air's adapter: the one chosen in the window, else config.toml's.
    pub(super) fn air_adapter(&self) -> String {
        self.store
            .lock()
            .settings
            .air_adapter
            .clone()
            .unwrap_or_else(|| self.cfg.interface.clone())
    }

    async fn set_air_adapter(self: &Arc<Self>, name: Option<String>) -> anyhow::Result<()> {
        // config.toml's own adapter is no choice of the window's: a later edit of the file holds.
        let name = name
            .map(|n| n.trim().to_owned())
            .filter(|n| !n.eq_ignore_ascii_case(self.cfg.interface.trim()));
        ensure!(
            name.as_deref() != Some(""),
            "Choose a network adapter for Air"
        );
        let _guard = self.lock_open().await?;
        let wanted = name.clone().unwrap_or_else(|| self.cfg.interface.clone());
        let intake = self.store.lock().settings.intake_adapter.clone();
        ensure!(
            !intake.is_some_and(|intake| adapter::same_adapter(&wanted, &intake)),
            "Downloads use this adapter: choose another one for them first"
        );
        if self.store.lock().settings.air_adapter == name {
            return Ok(());
        }
        self.edit_settings(|s| {
            s.air_adapter = name;
            // Picked by hand, whichever VPN has the name now is the one that was meant.
            s.air_vpns.retain(|vpn| vpn.name != wanted);
            Ok(())
        })?;
        // Air leaves the old adapter before anything looks at the new one.
        if self.session(Kind::Air).is_some() {
            self.stop_session(Kind::Air, "Changing Air's adapter").await;
        }
        self.probe.look_at(&wanted);
        self.view.lock().air_question = None;
        *self.next_air_start_after.lock() = None;
        // Nothing came back: this is another one than the one that was lost, or the first of all.
        *self.adapter_was_down.lock() = false;
        match self.probe.probe() {
            Ok(adapter) => self.start_air(adapter).await,
            Err(reason) => self.view.lock().link = Link::Waiting { reason },
        }
        self.publish();
        Ok(())
    }

    async fn set_intake_adapter(self: &Arc<Self>, name: Option<String>) -> anyhow::Result<()> {
        let name = name.map(|n| n.trim().to_owned());
        ensure!(
            name.as_deref() != Some(""),
            "Choose an adapter or use system routing"
        );
        if let Some(name) = &name {
            adapter::dns_known(name, Duration::from_secs(3)).await;
        }
        let _guard = self.lock_open().await?;
        if let Some(name) = name.as_deref() {
            ensure!(
                !adapter::same_adapter(&self.air_adapter(), name),
                "Downloads cannot use Air's adapter"
            );
        }
        if self.store.lock().settings.intake_adapter == name {
            return Ok(());
        }
        self.edit_settings(|s| {
            s.intake_adapter = name;
            Ok(())
        })?;
        self.restart_session(Kind::Intake, "Changing the adapter")
            .await;
        self.publish();
        Ok(())
    }

    async fn set_encryption(
        self: &Arc<Self>,
        kind: Kind,
        mode: EncryptionMode,
    ) -> anyhow::Result<()> {
        let _guard = self.lock_open().await?;
        let (before, after) = self.edit_settings(|s| {
            *match kind {
                Kind::Air => &mut s.air_encryption,
                Kind::Intake => &mut s.intake_encryption,
            } = mode;
            Ok(())
        })?;
        if before != after {
            let reason = match kind {
                Kind::Air => "Changing Air encryption",
                Kind::Intake => "Changing encryption",
            };
            self.restart_session(kind, reason).await;
        }
        self.publish();
        Ok(())
    }
}

fn validate_port(port: Option<i64>) -> anyhow::Result<Option<u16>> {
    port.map(|port| {
        ensure!(
            (1024..=65535).contains(&port),
            "Port must be between 1024 and 65535"
        );
        Ok(port as u16)
    })
    .transpose()
}
