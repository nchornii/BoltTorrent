//! Whose adapter Air is about to go through (`known_vpn.rs`): the look before each start, the
//! question when another VPN has got its name, and the answer.

use super::*;
use crate::known_vpn::{self, KnownVpn, Verdict};

impl Engine {
    /// The answer to `Snapshot::air_question`: yes, this VPN is for Air. It is remembered, and Air
    /// starts. Another adapter is chosen with `set_air_adapter`.
    pub fn allow_air_vpn(&self, vpn: KnownVpn) -> Answer<()> {
        self.run(|sh| async move { sh.allow_air_vpn(vpn).await })
    }
}

impl Shared {
    /// None: the system is still being asked about the adapter.
    pub(super) fn judge_air_vpn(&self, adapter: &AdapterInfo) -> Option<Verdict> {
        if !(cfg!(target_os = "linux") && known_vpn::given_in_turn(&adapter.name)) {
            return Some(Verdict::Go);
        }
        let now = self.probe.vpn(adapter)?;
        Some(known_vpn::judge(&self.store.lock().settings.air_vpns, &now))
    }

    /// The look before Air starts on `adapter`. When it says no, the link says why. Call with
    /// `op_lock` held.
    pub(super) fn may_go_through(&self, adapter: &AdapterInfo) -> bool {
        let question = match self.judge_air_vpn(adapter) {
            Some(Verdict::Go) => None,
            Some(Verdict::Remember) => {
                if let Some(vpn) = self.probe.vpn(adapter)
                    && let Err(e) = self.remember_air_vpn(vpn)
                {
                    tracing::warn!("Air's VPN could not be remembered: {e:#}");
                }
                None
            }
            Some(Verdict::Ask(question)) => Some(question),
            None => {
                let reason = "Starting session…".to_owned();
                self.view.lock().link = Link::Starting { reason };
                return false;
            }
        };
        let Some(question) = question else {
            self.view.lock().air_question = None;
            return true;
        };
        let reason = format!("Adapter \"{}\" is another VPN than before", adapter.name);
        let new = {
            let mut v = self.view.lock();
            v.link = Link::Waiting { reason: reason.clone() };
            v.air_question.replace(question.clone()).as_ref() != Some(&question)
        };
        if new {
            tracing::warn!("{reason}: it was {}, now it is {}", question.was.says(), question.now.says());
            // A VPN that went away before this one came was told about then.
            if !*self.adapter_was_down.lock() {
                self.adapter_lost(&reason);
            }
        }
        false
    }

    fn remember_air_vpn(&self, vpn: KnownVpn) -> anyhow::Result<()> {
        self.edit_settings(|s| {
            known_vpn::remember(&mut s.air_vpns, vpn);
            Ok(())
        })?;
        Ok(())
    }

    async fn allow_air_vpn(self: &Arc<Self>, vpn: KnownVpn) -> anyhow::Result<()> {
        let _guard = self.lock_open().await?;
        let adapter = self.probe.probe().map_err(|reason| anyhow!(reason))?;
        // The one the user was shown, not one that has come since.
        ensure!(
            self.probe.vpn(&adapter).as_ref() == Some(&vpn),
            "The adapter has changed again. Look at it once more"
        );
        self.remember_air_vpn(vpn)?;
        *self.next_air_start_after.lock() = None;
        if self.session(Kind::Air).is_none() {
            self.start_air(adapter).await;
        }
        self.publish();
        Ok(())
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    /// A tun0 that anybody can have: what the test says it is.
    struct Tun(Mutex<(Ipv4Addr, Option<&'static str>)>);

    impl AdapterProbe for Tun {
        fn probe(&self) -> Result<AdapterInfo, String> {
            let ipv4 = Some(self.0.lock().0);
            Ok(AdapterInfo { name: "tun0".into(), index: 7, ipv4, ipv6: None })
        }

        fn look_at(&self, _: &str) {}

        fn vpn(&self, adapter: &AdapterInfo) -> Option<KnownVpn> {
            let connection = self.0.lock().1.map(str::to_owned);
            Some(KnownVpn { connection, ..KnownVpn::of(adapter) })
        }
    }

    /// Air is asked about once, waits, and the answer holds after a restart of the program.
    #[tokio::test]
    async fn air_waits_when_another_vpn_has_its_name() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = Config {
            interface: "tun0".into(),
            data_dir: Some(dir.path().to_owned()),
            ..Config::default()
        };
        let tun = Arc::new(Tun(Mutex::new(([10, 8, 0, 6].into(), Some("Mullvad")))));
        let start = || Engine::start_offline(cfg.clone(), tun.clone(), tokio::runtime::Handle::current()).unwrap();
        let engine = start();
        let sh = &engine.shared;
        let may = |sh: &Shared| sh.may_go_through(&tun.probe().unwrap());
        assert!(may(sh), "the first one is the one that was chosen");
        *tun.0.lock() = ([10, 8, 0, 77].into(), Some("Mullvad"));
        assert!(may(sh));

        *tun.0.lock() = ([172, 16, 4, 9].into(), Some("Work"));
        for _ in 0..3 {
            assert!(!may(sh));
        }
        sh.publish();
        let snap = engine.snapshot();
        assert!(matches!(&snap.link, Link::Waiting { reason } if reason.contains("another VPN")));
        let question = snap.air_question.clone().unwrap();
        assert_eq!(question.was.says(), "10.8.0.6 (Mullvad)");
        assert_eq!(question.now.says(), "172.16.4.9 (Work)");
        let lost = |e: &Engine| e.events().iter().filter(|e| e.kind == EventKind::AdapterLost).count();
        assert_eq!(lost(&engine), 1, "said once");

        // An answer about one that is no longer there counts for nobody.
        *tun.0.lock() = ([172, 16, 4, 10].into(), Some("Other"));
        assert!(engine.allow_air_vpn(question.now.clone()).await.is_err());
        assert!(!may(sh));
        *tun.0.lock() = ([172, 16, 4, 9].into(), Some("Work"));
        sh.remember_air_vpn(question.now).unwrap();
        assert!(may(sh));
        assert_eq!(sh.view.lock().air_question, None);
        engine.shutdown().await;
        drop(engine);

        let engine = start();
        assert!(may(&engine.shared), "it is remembered");
        *tun.0.lock() = ([10, 8, 0, 6].into(), Some("Mullvad"));
        assert!(may(&engine.shared), "and so is the first");
        *tun.0.lock() = ([10, 8, 0, 6].into(), Some("Third"));
        assert!(!may(&engine.shared));
        engine.shutdown().await;
    }
}
