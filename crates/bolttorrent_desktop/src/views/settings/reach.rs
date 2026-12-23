//! Network: whether others can connect to you, told by who did, and what the router answered. No
//! server outside is asked. Peers of the home network count too, so it says who came in and never
//! that the port is open.

use gpui_kit::{Context, StatefulInteractiveElement as _};

use super::{
    SettingsView,
    advice::{Advice, advices},
    ui,
};
use crate::{
    api::{AdapterInfo, EngineSettings, IntakeLink, Kind, NetExtrasStatus, Snapshot, StateName},
    i18n::{L, Lf},
    theme::Palette,
    trouble,
};

/// How long nobody may come in before it is said to be so.
const SOON_SECS: u64 = 10 * 60;

/// Whether anybody got in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reach {
    /// So many connections since the session came up.
    Yes(u64),
    /// Too early to say, or there is nothing to come for.
    Unknown,
    Nobody,
}

fn reach(st: &NetExtrasStatus, sharing: bool) -> Reach {
    match st.incoming {
        0 if sharing && st.up_secs >= SOON_SECS => Reach::Nobody,
        0 => Reach::Unknown,
        n => Reach::Yes(n),
    }
}

/// The ports of "TCP 6881 → 6881", the inner and the outer one of each, once.
fn mapped(list: &[String]) -> Vec<(u16, u16)> {
    let mut out = Vec::new();
    for line in list {
        let mut ports = line.split(|c: char| !c.is_ascii_digit()).filter_map(|n| n.parse().ok());
        if let (Some(inner), Some(outer)) = (ports.next(), ports.next())
            && !out.contains(&(inner, outer))
        {
            out.push((inner, outer));
        }
    }
    out
}

/// What the router did, in the reader's words; the log has its own.
fn router_said(st: &NetExtrasStatus) -> String {
    if let Some(e) = &st.natpmp_error {
        let e = e.to_lowercase();
        return if e.contains("no router") {
            L(
                "No router found on this network.",
                "Роутера в\u{a0}этой сети не нашлось",
            )
        } else if e.contains("not authorized") || e.contains("refused") {
            L(
                "The router doesn't let programs open ports. Turn on UPnP or NAT-PMP in its settings.",
                "Роутер не разрешает программам открывать порты. Включите в\u{a0}его настройках UPnP или NAT-PMP",
            )
        } else {
            L(
                "The router didn't answer one of the two ways to ask (NAT-PMP). It may still have opened the port by the other, UPnP.",
                "На один из двух способов (NAT-PMP) роутер не ответил. Открыть порт он мог по второму, UPnP",
            )
        }
        .to_owned();
    }
    let ports = mapped(&st.natpmp_mapped);
    if ports.is_empty() {
        return L("Asking the router…", "Спрашиваем роутер…").to_owned();
    }
    let list: Vec<String> = ports
        .iter()
        .map(|(inner, outer)| {
            if inner == outer {
                inner.to_string()
            } else {
                Lf!("{inner} (outside {outer})", "{inner} (снаружи {outer})")
            }
        })
        .collect();
    let list = list.join(crate::i18n::comma());
    let ip = st.natpmp_external_ip.as_ref();
    let at = ip.map_or(String::new(), |ip| {
        Lf!(" Your address on the internet: {ip}.", ". Ваш адрес в\u{a0}интернете: {ip}")
    });
    if ports.len() == 1 {
        Lf!("It forwards port {list} to this computer.{at}", "Ведёт порт {list} на этот компьютер{at}")
    } else {
        Lf!("It forwards ports {list} to this computer.{at}", "Ведёт порты {list} на этот компьютер{at}")
    }
}

/// Whether an address belongs to a home network.
fn at_home(ip: &str) -> bool {
    ip.parse::<std::net::Ipv4Addr>().is_ok_and(|ip| ip.is_private())
}

/// This computer's address on the home network: of the adapter `chosen` for downloads, else of the
/// one the system goes out through, else of any at home. Never a VPN's, Air's least of all.
fn home_address(adapters: &[AdapterInfo], chosen: Option<&str>) -> Option<String> {
    let fit = |a: &&AdapterInfo| {
        a.up && !a.vpn && !a.air && a.ipv4.as_deref().is_some_and(at_home)
    };
    let mine: Vec<&AdapterInfo> = adapters.iter().filter(fit).collect();
    let by_name = mine.iter().find(|a| Some(a.name.as_str()) == chosen);
    let best = by_name.or_else(|| mine.iter().find(|a| a.default_route)).or(mine.first());
    best.and_then(|a| a.ipv4.clone())
}

impl SettingsView {
    pub(super) fn home_ip(&self, chosen: Option<&str>) -> Option<String> {
        home_address(self.adapters.as_deref().unwrap_or_default(), chosen)
    }

    /// Under the port: another program had the one it was told to use.
    pub(super) fn moved_port(
        &self,
        snap: &Snapshot,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<Advice> {
        let trouble::PortMove { wanted, now } = trouble::port_moved(snap, Kind::Intake)?;
        let text = Lf!(
            "Another program had port {wanted}, so {now} is in use now. If your router forwards {wanted}, others don't get to you.",
            "Порт {wanted} был занят другой программой, сейчас работает {now}. Если на роутере открыт {wanted}, до вас не доберутся",
        );
        let label = Lf!("Go back to port {wanted}", "Вернуть порт {wanted}");
        Some(Advice::warn(text).act(
            ui::button("set-in-port-back", Some("rotate-ccw"), label, p).on_click(cx.listener(
                move |this, _, _, cx| this.set_intake(Some(wanted), Some(now), cx),
            )),
        ))
    }

    /// «Входящие подключения», while the regular network is up. Through a proxy nobody can.
    pub(super) fn reach_row(
        &self,
        s: &EngineSettings,
        snap: &Snapshot,
        by_vpn: bool,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<ui::Row> {
        let IntakeLink::Up { listen_port } = snap.intake_link else { return None };
        let st = &self.net.form.view.as_ref()?.status;
        if s.intake_proxy.is_some() {
            return None;
        }
        let sharing = snap.torrents.iter().any(|t| {
            t.kind == Kind::Intake && matches!(t.state, StateName::Seeding | StateName::Downloading)
        });
        let row = ui::Row::new("set-in-reach", L("Incoming connections", "Входящие подключения"))
            .keywords("do others connect to you reachable connectable check port подключаются ли к вам доступен проверить порт");
        let advice = match reach(st, sharing) {
            Reach::Yes(n) => {
                return Some(row.hint(Lf!("{n} since the start", "{n} с\u{a0}запуска", n = super::fmt_num(n))));
            }
            Reach::Unknown => {
                return Some(row.hint(L(
                    "Not known yet: nobody has tried. Ten minutes with something seeding are usually enough.",
                    "Пока неясно: никто не пробовал. Обычно хватает десяти минут, когда что-то раздаётся",
                )));
            }
            // The port above has its own button: one thing at a time.
            Reach::Nobody if trouble::port_moved(snap, Kind::Intake).is_some() => {
                return Some(row.hint(L(
                    "Nobody so far. The port above may be why.",
                    "Пока никто. Возможно, дело в\u{a0}порте выше",
                )));
            }
            Reach::Nobody if by_vpn => Advice::warn(L(
                "Nobody so far. You are on the internet through a VPN, so it has to forward a port to you: look for “port forwarding” in its settings. Downloads work without it.",
                "Пока никто. Вы в\u{a0}интернете через VPN, и\u{a0}порт до вас должен вести он: поищите в\u{a0}его настройках «проброс портов». Качать можно и\u{a0}без этого",
            )),
            Reach::Nobody if !s.intake_upnp => Advice::warn(L(
                "Nobody so far. Downloads work without it, but fewer peers can take from you. BoltTorrent can ask the router to open the port.",
                "Пока никто. Качать это не мешает, но забирать у\u{a0}вас смогут не все. BoltTorrent может попросить роутер открыть порт",
            ))
            .act(
                ui::button("set-reach-upnp", None, L("Ask the router", "Попросить роутер"), p)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.edit_net(Kind::Intake, cx, |n| n.upnp = true)
                    })),
            ),
            Reach::Nobody => {
                let port = listen_port.or(s.intake_port)?;
                let home = self.home_ip(s.intake_adapter.as_deref());
                let to = match &home {
                    Some(ip) => Lf!("for {ip}", "для {ip}"),
                    None => L("for this computer", "для этого компьютера").to_owned(),
                };
                let copied = home.map_or(format!("{port} TCP + UDP"), |ip| format!("{port} TCP + UDP → {ip}"));
                Advice::warn(Lf!(
                    "Nobody so far. Downloads work without it, but fewer peers can take from you. Open port {port} (TCP and UDP) {to} in your router's settings.",
                    "Пока никто. Качать это не мешает, но забирать у\u{a0}вас смогут не все. Откройте в\u{a0}настройках роутера порт {port} (TCP и\u{a0}UDP) {to}",
                ))
                .act(
                    ui::button("set-reach-copy", Some("copy"), L("Copy", "Скопировать"), p)
                        .on_click(cx.listener(move |this, _, _, cx| this.copy(&copied, cx))),
                )
            }
        };
        Some(row.below_all(advices(vec![advice], p)))
    }

    /// Under UPnP / NAT-PMP while it is on: what the router did.
    pub(super) fn router_row(&self, s: &EngineSettings) -> Option<ui::Row> {
        let on = s.intake_upnp && s.intake_proxy.is_none();
        let st = &self.net.form.view.as_ref().filter(|_| on)?.status;
        Some(
            ui::Row::new("set-net-router", L("The router", "Роутер"))
                .hint(router_said(st))
                .keywords("nat-pmp natpmp upnp router external address роутер внешний адрес")
                .sub(true),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nobody_is_said_only_after_a_while_and_when_there_is_something_to_come_for() {
        let st = |incoming, up_secs| NetExtrasStatus { incoming, up_secs, ..Default::default() };
        assert_eq!(reach(&st(0, 60), true), Reach::Unknown);
        assert_eq!(reach(&st(0, 3600), false), Reach::Unknown, "nothing is shared");
        assert_eq!(reach(&st(0, 3600), true), Reach::Nobody);
        assert_eq!(reach(&st(3, 5), false), Reach::Yes(3));
    }

    #[test]
    fn the_ports_of_the_router_are_read_once_each() {
        let list = ["TCP 6881 → 6881", "UDP 6881 → 6881", "TCP 9000 → 40000"].map(str::to_owned);
        assert_eq!(mapped(&list), [(6881, 6881), (9000, 40000)]);
        assert!(mapped(&["?".to_owned()]).is_empty());
    }

    #[test]
    fn the_home_address_is_never_a_vpns() {
        let a = |name: &str, ip: &str, default_route, vpn, air| AdapterInfo {
            name: name.into(),
            description: String::new(),
            ipv4: Some(ip.into()),
            up: true,
            default_route,
            vpn,
            air,
        };
        let vpn = a("TorrentVPN", "10.8.0.2", true, true, true);
        let tun = a("Work", "192.168.80.2", false, true, false);
        let lan = a("Ethernet", "192.168.1.34", false, false, false);
        let wifi = a("Wi-Fi", "192.168.1.50", false, false, false);
        let all = [vpn.clone(), tun.clone(), lan, wifi];
        assert_eq!(home_address(&all, None).as_deref(), Some("192.168.1.34"));
        assert_eq!(home_address(&all, Some("Wi-Fi")).as_deref(), Some("192.168.1.50"));
        assert_eq!(home_address(&all, Some("Work")).as_deref(), Some("192.168.1.34"));
        assert_eq!(home_address(&[vpn, tun], None), None);
        assert_eq!(home_address(&[a("PPP", "91.10.20.30", true, false, false)], None), None, "not a home's");
    }
}
