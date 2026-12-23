//! Seeding through a VPN adapter: whether it is on, whether an adapter was ever chosen, what is said when
//! it goes.

use super::*;

/// Settings → Network's row of Air's adapter, where «Выбрать адаптер» leads
/// (`AppModel::pick_adapter`).
pub const ADAPTER_ROW: &str = "set-air-adapter";

/// Settings → Network's switch that turns seeding through a VPN on (`AppModel::set_air`).
pub const AIR_ROW: &str = "set-air-on";

impl AppModel {
    /// Seeding through a VPN adapter (Air) shows in the window: its tiles, its settings, its
    /// place in the add dialog. A feature for the few who publish torrents, so it is off
    /// until it is turned on (`set_air`), or until this copy has used it: an adapter that was
    /// up once, or a torrent that is there. With torrents in it, it cannot hide.
    pub fn air_on(&self) -> bool {
        self.prefs.air.unwrap_or(self.prefs.air_worked) || self.air_torrents() > 0
    }

    /// The torrents seeded through the VPN adapter: with any, the feature stays.
    pub fn air_torrents(&self) -> usize {
        self.snap
            .as_deref()
            .map_or(0, |s| s.torrents.iter().filter(|t| t.kind == Kind::Air).count())
    }

    /// Turns seeding through a VPN on or off. While torrents are seeded there it stays on: they
    /// have nowhere else to go.
    pub fn set_air(&mut self, on: bool, cx: &mut Context<Self>) {
        if !on && self.air_torrents() > 0 {
            return;
        }
        let was = self.merged();
        self.prefs.air = Some(on);
        self.settle_mode();
        self.relist(was);
        self.keep(|path| crate::prefs::save_air(path, on), cx);
        cx.notify();
    }

    /// Without Air there is nothing of it to speak of.
    pub(super) fn settle_mode(&mut self) {
        if self.mode == Kind::Air && self.snap.is_some() && !self.air_on() {
            self.mode = Kind::Intake;
        }
    }

    /// `kind` while Air is on; with Air off everything belongs to the regular network.
    pub fn open_kind(&self, kind: Kind) -> Kind {
        if self.air_on() { kind } else { Kind::Intake }
    }

    pub(super) fn adapter_lost(&mut self, name: String, cx: &mut Context<Self>) {
        if !self.air_on() {
            return;
        }
        let text = match name.is_empty() {
            false => Lf!(
                "Adapter {name} is gone: seeding through the VPN stopped. It resumes when the adapter is back.",
                "Адаптер {name} пропал: раздача через VPN стоит. Вернётся — продолжим.",
            ),
            true => L(
                "The VPN's adapter is gone: seeding through it stopped. It resumes when the adapter is back.",
                "Адаптер VPN пропал: раздача через него стоит. Вернётся — продолжим.",
            ).to_owned(),
        };
        let pick = ToastAction::new(L("Choose adapter", "Выбрать адаптер"), |m, cx| m.pick_adapter(cx));
        self.lost_toast = Some(self.toast(text, ToastTone::Error, Some(12), Some(pick), cx));
    }

    /// Air has an adapter the user set up: it is up now, or was up once (window.json, the
    /// engine's journal), or it was chosen in Settings, or config.toml names another one than
    /// the default, or Air's torrents have given something away. False only before any of that, on a first start with the
    /// default name and no such adapter: the window then says «Адаптер не выбран» instead of
    /// «Нет адаптера» and shows how to choose one (`needs_adapter`).
    fn adapter_chosen(&self) -> bool {
        let Some(s) = self.snap.as_deref() else {
            return true;
        };
        // Until the journal is here nothing is known of earlier runs: no hint flashes by.
        if s.link.is_up()
            || s.settings.air_adapter.is_some()
            || self.prefs.air_worked
            || !self.journal_read
        {
            return true;
        }
        let named = self
            .app
            .as_ref()
            .map(|a| a.interface.trim())
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| s.link.adapter().trim());
        let default = bolttorrent_core::Config::default().interface;
        (!named.is_empty() && !named.eq_ignore_ascii_case(&default))
            || s.torrents
                .iter()
                .any(|t| t.kind == Kind::Air && t.uploaded_bytes > 0)
    }

    /// Air waits for an adapter that was never chosen: the bar over Air's list, «Адаптер не
    /// выбран» in the title and the status bar. Not while the engine still looks for one.
    pub fn needs_adapter(&self) -> bool {
        self.air_on()
            && self
                .snap
                .as_deref()
                .is_some_and(|s| matches!(s.link, Link::Waiting { .. }))
            && !self.adapter_chosen()
    }

    /// «Выбрать адаптер»: Settings → Network, brought to the adapter's row and lit; while Air
    /// is off, to the switch that brings the row there.
    pub fn pick_adapter(&mut self, cx: &mut Context<Self>) {
        let row = if self.air_on() { ADAPTER_ROW } else { AIR_ROW };
        self.open_network_at(row, cx);
    }

    /// "Yes, use this VPN": the answer to `Snapshot::air_question`.
    pub fn allow_air_vpn(&mut self, vpn: crate::api::KnownVpn, cx: &mut Context<Self>) {
        let call = self.backend().allow_air_vpn(vpn);
        self.act(L("Couldn't start Air", "Не удалось запустить Эфир"), call, cx).detach();
    }

    /// «Раздача через VPN…»: Settings → Network, brought to the feature's switch and lit.
    pub fn open_air_setting(&mut self, cx: &mut Context<Self>) {
        self.open_network_at(AIR_ROW, cx);
    }

    /// Air's adapter is or was up: noted once in window.json, so that a missing one reads «Нет
    /// адаптера» from then on (`adapter_chosen`).
    pub(super) fn note_air_worked(&mut self) {
        if self.prefs.air_worked {
            return;
        }
        self.prefs.air_worked = true;
        self.keep_quietly("the window's settings", crate::prefs::save_air_worked);
    }

    /// Air's adapter by name: the one the engine reports, else the one the settings name; none
    /// before either is known.
    pub fn adapter_name(&self) -> Option<String> {
        self.snap
            .as_deref()
            .map(|s| s.link.adapter().to_owned())
            .filter(|n| !n.is_empty())
            .or_else(|| {
                self.app
                    .as_ref()
                    .map(|a| a.interface.clone())
                    .filter(|n| !n.is_empty())
            })
    }
}
