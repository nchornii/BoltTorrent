//! Whether the adapter behind a name is still the VPN it was.
//!
//! Linux gives `tun0`, `tap0` and `ppp0` in turn: whichever VPN connects first is `tun0`. Air chosen
//! for one VPN would seed through another tomorrow, an employer's for example. So Air remembers what
//! it has gone through under such a name, and asks when plainly another VPN has it. The other names
//! are somebody's choice, and on a Mac a tunnel is called by its address already.

use std::net::{Ipv4Addr, Ipv6Addr};

use serde::{Deserialize, Serialize};

use crate::adapter::AdapterInfo;

/// How many VPNs are remembered: the servers of one provider can be in many networks.
const REMEMBERED: usize = 32;

/// What tells one VPN from another.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KnownVpn {
    /// The adapter's name when Air went through it.
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ipv4: Option<Ipv4Addr>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ipv6: Option<Ipv6Addr>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub wireguard: bool,
    /// The connection's name in NetworkManager, where that program made it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub connection: Option<String>,
}

impl KnownVpn {
    pub fn of(adapter: &AdapterInfo) -> Self {
        Self {
            name: adapter.name.clone(),
            ipv4: adapter.ipv4,
            ipv6: adapter.ipv6,
            wireguard: false,
            connection: None,
        }
    }

    /// Whether this is the same VPN, for all that can be told. A VPN gives another address of its
    /// network at each connection. A connection's name says more: under one name, or names of one
    /// provider, the servers can be in different networks, and two companies can both use 10.8.0.0.
    fn is(&self, now: &Self) -> bool {
        if self.wireguard != now.wireguard {
            return false;
        }
        if let (Some(was), Some(is)) = (&self.connection, &now.connection) {
            return was == is || of_one_provider(was, is);
        }
        match (self.ipv4, now.ipv4, self.ipv6, now.ipv6) {
            (Some(was), Some(is), ..) => network(was) == network(is),
            (_, _, Some(was), Some(is)) => was.segments()[..3] == is.segments()[..3],
            _ => false,
        }
    }

    /// "10.8.0.6 (Work)".
    pub fn says(&self) -> String {
        let ip = self.ipv4.map(|ip| ip.to_string()).or(self.ipv6.map(|ip| ip.to_string()));
        match (ip, &self.connection) {
            (Some(ip), Some(name)) => format!("{ip} ({name})"),
            (Some(ip), None) => ip,
            (None, name) => name.clone().unwrap_or_default(),
        }
    }
}

/// "ProtonVPN NL#1" and "ProtonVPN US#7", "nl880.nordvpn.com.udp" and "us3.nordvpn.com.udp": a word
/// in common that is not said of any VPN.
fn of_one_provider(a: &str, b: &str) -> bool {
    let words = |s: &str| -> Vec<String> {
        s.to_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| w.chars().count() >= 5)
            .filter(|w| !["openvpn", "wireguard", "connection", "tunnel", "server"].contains(w))
            .map(str::to_owned)
            .collect()
    };
    let b = words(b);
    words(a).iter().any(|w| b.contains(w))
}

/// Wide enough for the servers of a VPN that hand out addresses of 10.8.0.0/24, 10.8.1.0/24 and so
/// on. The 192.168 of one company is next to that of another.
fn network(ip: Ipv4Addr) -> [u8; 3] {
    let [a, b, c, _] = ip.octets();
    if (a, b) == (192, 168) { [a, b, c] } else { [a, b, 0] }
}

/// `tun0`, `tap3`, `ppp1`: the next free number, whoever comes.
pub fn given_in_turn(name: &str) -> bool {
    ["tun", "tap", "ppp"].iter().any(|kind| {
        name.strip_prefix(kind)
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    })
}

/// Another VPN has the name of Air's adapter: is it the user's for Air?
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VpnQuestion {
    /// The last one Air went through under this name.
    pub was: KnownVpn,
    pub now: KnownVpn,
}

/// What to do about the VPN that has the name now, from those Air has gone through.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Verdict {
    /// Known, as it is.
    Go,
    /// Air may go, and remembers this: the first under its name, or more is known of it.
    Remember,
    Ask(VpnQuestion),
}

pub(crate) fn judge(known: &[KnownVpn], now: &KnownVpn) -> Verdict {
    let mut under_the_name = known.iter().filter(|k| k.name == now.name).peekable();
    if under_the_name.peek().is_none() {
        return Verdict::Remember;
    }
    let same: Vec<_> = under_the_name.clone().filter(|k| k.is(now)).collect();
    if same.is_empty() {
        let was = under_the_name.next_back().expect("looked at above").clone();
        return Verdict::Ask(VpnQuestion { was, now: now.clone() });
    }
    let nothing_new = same.iter().any(|k| {
        (now.connection.is_none() || k.connection == now.connection)
            && k.ipv4.map(network) == now.ipv4.map(network)
    });
    if nothing_new { Verdict::Go } else { Verdict::Remember }
}

/// Air goes through this one: the newest is the last.
pub(crate) fn remember(known: &mut Vec<KnownVpn>, now: KnownVpn) {
    known.push(now);
    let too_many = known.len().saturating_sub(REMEMBERED);
    known.drain(..too_many);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vpn(name: &str, ip: [u8; 4], connection: Option<&str>) -> KnownVpn {
        KnownVpn {
            name: name.into(),
            ipv4: Some(ip.into()),
            ipv6: None,
            wireguard: false,
            connection: connection.map(str::to_owned),
        }
    }

    #[test]
    fn only_names_with_a_number_for_whoever_comes_are_doubted() {
        for name in ["tun0", "tun12", "tap0", "ppp1"] {
            assert!(given_in_turn(name), "{name}");
        }
        for name in ["wg0", "tun", "tunnel0", "tun-work", "proton0", "utun4", "TorrentVPN", "TUN 10.0.0.2"] {
            assert!(!given_in_turn(name), "{name}");
        }
    }

    /// A new address in the same network, another server of the same connection: no question.
    #[test]
    fn a_vpn_that_connects_again_is_the_same() {
        let mut known = Vec::new();
        let first = vpn("tun0", [10, 8, 0, 6], None);
        assert_eq!(judge(&known, &first), Verdict::Remember);
        remember(&mut known, first);
        assert_eq!(judge(&known, &vpn("tun0", [10, 8, 0, 14], None)), Verdict::Go);
        assert_eq!(judge(&known, &vpn("tun0", [10, 8, 3, 2], None)), Verdict::Go);
        // Its connection has got a name: remembered, and then its servers may be anywhere.
        let named = vpn("tun0", [10, 8, 0, 9], Some("Mullvad"));
        assert_eq!(judge(&known, &named), Verdict::Remember);
        remember(&mut known, named);
        assert_eq!(judge(&known, &vpn("tun0", [10, 8, 5, 5], Some("Mullvad"))), Verdict::Go);
        let elsewhere = vpn("tun0", [10, 44, 1, 7], Some("Mullvad"));
        assert_eq!(judge(&known, &elsewhere), Verdict::Remember);
        remember(&mut known, elsewhere);
        assert_eq!(judge(&known, &vpn("tun0", [10, 44, 2, 2], None)), Verdict::Go);
        // Another server of the provider's.
        assert_eq!(judge(&known, &vpn("tun0", [10, 91, 0, 3], Some("mullvad_us_nyc"))), Verdict::Remember);
        // Another name of that kind is another choice.
        assert_eq!(judge(&known, &vpn("tun1", [172, 16, 0, 9], None)), Verdict::Remember);
    }

    #[test]
    fn plainly_another_one_is_asked_about() {
        let was = vpn("tun0", [10, 8, 0, 6], Some("Mullvad"));
        let known = vec![was.clone()];
        for now in [
            vpn("tun0", [172, 16, 4, 9], Some("Work")),
            vpn("tun0", [172, 16, 4, 9], None),
            // Both in the network OpenVPN takes when nobody chooses one.
            vpn("tun0", [10, 8, 0, 9], Some("Work")),
            vpn("tun0", [192, 168, 77, 5], None),
            KnownVpn { wireguard: true, ..vpn("tun0", [10, 8, 0, 6], None) },
            KnownVpn { ipv4: None, ipv6: Some("fd00::5".parse().unwrap()), ..vpn("tun0", [0; 4], None) },
        ] {
            let question = VpnQuestion { was: was.clone(), now: now.clone() };
            assert_eq!(judge(&known, &now), Verdict::Ask(question), "{now:?}");
        }
        let home = [vpn("tun0", [192, 168, 1, 5], None)];
        assert!(matches!(judge(&home, &vpn("tun0", [192, 168, 77, 5], None)), Verdict::Ask(_)));
        // Once it was allowed it is asked about no more, and neither is the first.
        let mut known = known;
        remember(&mut known, vpn("tun0", [172, 16, 4, 9], Some("Work")));
        assert_eq!(judge(&known, &vpn("tun0", [172, 16, 9, 9], Some("Work"))), Verdict::Go);
        assert_eq!(judge(&known, &vpn("tun0", [10, 8, 0, 7], Some("Mullvad"))), Verdict::Go);
        for n in 0..100 {
            remember(&mut known, vpn("tun0", [10, n, 0, 1], None));
        }
        assert_eq!(known.len(), REMEMBERED);
        assert_eq!(known.last().unwrap().ipv4, Some([10, 99, 0, 1].into()));
    }
}
