//! The peer list's settings under Connections (qBittorrent's "Resolve peer countries" and
//! "Resolve peer host names").

use gpui_kit::{Context, Window, prelude::FluentBuilder as _};

use super::{SettingsView, defaults, help::Term, ui};
use crate::{api::AppSettings, i18n::L, theme::Palette};

type Flag = fn(&mut AppSettings) -> &mut bool;

impl SettingsView {
    /// The rows of «Список пиров»: what the peer tables show of each peer.
    pub(super) fn peer_list(
        &mut self,
        app: &AppSettings,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<ui::Row> {
        type Words = &'static str;
        let air = self.air_on(cx);
        let rows: [(&'static str, bool, bool, &'static str, &'static str, Flag, Words); 2] = [
            (
                "set-peer-countries",
                app.resolve_peer_countries,
                defaults::PEER_COUNTRIES,
                L("Resolve peer countries", "Показывать страны пиров"),
                if air {
                    L(
                        "A Country column in the peer tables. The country database (DB-IP, CC BY 4.0) is downloaded monthly, never through the VPN's adapter.",
                        "Колонка «Страна» в\u{a0}таблице пиров. База стран (DB-IP, CC BY 4.0) скачивается раз в\u{a0}месяц, не через адаптер VPN",
                    )
                } else {
                    L(
                        "A Country column in the peer tables. The country database (DB-IP, CC BY 4.0) is downloaded monthly.",
                        "Колонка «Страна» в\u{a0}таблице пиров. База стран (DB-IP, CC BY 4.0) скачивается раз в\u{a0}месяц",
                    )
                },
                |a| &mut a.resolve_peer_countries,
                "geoip geo country countries flag страна страны флаг",
            ),
            (
                "set-peer-hosts",
                app.resolve_peer_hosts,
                defaults::PEER_HOSTS,
                L("Resolve peer host names", "Показывать имена хостов пиров"),
                if air {
                    L(
                        "Only for peers of the regular network, and not while a proxy is set: the name is asked from the system's DNS, which would go around the VPN's adapter and around the proxy.",
                        "Только для пиров обычной сети и\u{a0}только пока не\u{a0}задан прокси: имя спрашивается у\u{a0}системного DNS, а\u{a0}такой запрос прошёл бы мимо адаптера VPN и\u{a0}мимо прокси",
                    )
                } else {
                    L(
                        "Not while a proxy is set: the name is asked from the system's DNS, which would go around the proxy.",
                        "Только пока не\u{a0}задан прокси: имя спрашивается у\u{a0}системного DNS, а\u{a0}такой запрос прошёл бы мимо прокси",
                    )
                },
                |a| &mut a.resolve_peer_hosts,
                "dns host hostname resolve хост имя",
            ),
        ];
        rows.into_iter()
            .map(|(id, on, default, title, hint, flag, words)| {
                ui::switch_row(id, on, title, p, window, cx)
                    .hint(hint)
                    .keywords(words)
                    .when(id == "set-peer-countries", |r| r.help(Term::GeoIp))
                    .flips(on, default, cx, move |this, cx, to| this.edit_app(cx, |a| to(flag(a))))
            })
            .collect()
    }
}
