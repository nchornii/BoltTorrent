//! The Web UI, the network extras and the adapters as the demo has them.

use super::*;

/// The extras as a fresh install has them, with the router answering NAT-PMP.
/// The demo's Web UI: on, on every address, without HTTPS (so Settings says what that means).
pub(super) fn demo_webui() -> WebUiView {
    let settings = WebUiSettings {
        enabled: true,
        ..WebUiSettings::default()
    };
    let status = WebUiStatus {
        listening: vec![
            std::net::SocketAddr::from(([0, 0, 0, 0], 8080)),
            std::net::SocketAddr::from(([0u16; 8], 8080)),
        ],
        ..WebUiStatus::default()
    };
    let choice = |address: &str, adapter: &str, air: bool| AddressChoice {
        address: address.to_owned(),
        adapter: adapter.to_owned(),
        air,
    };
    let addresses = vec![
        choice("*", "", false),
        choice("127.0.0.1", "Loopback", false),
        choice("::1", "Loopback", false),
        choice("192.168.1.168", "Ethernet", false),
        choice("10.8.0.2", "TorrentVPN", true),
    ];
    let mut view = WebUiView::new(settings, status, addresses);
    view.has_password = true;
    view
}

pub(super) fn demo_net_extras() -> NetExtrasView {
    NetExtrasView {
        settings: NetExtras {
            add_trackers_enabled: true,
            add_trackers: "udp://tracker.opentrackr.org:1337/announce\nudp://open.demonii.com:1337/announce\n\nhttps://tracker.gbitt.info:443/announce".to_owned(),
            ..Default::default()
        },
        status: NetExtrasStatus {
            incoming: 37,
            up_secs: 3 * 3600,
            natpmp_external_ip: Some("203.0.113.24".to_owned()),
            natpmp_mapped: vec!["TCP 6881 → 6881".to_owned(), "UDP 6881 → 6881".to_owned()],
            ..Default::default()
        },
    }
}

/// What the demo's embedded tracker and tracker list say after a change of the settings.
pub(super) fn demo_net_status(s: &NetExtras, mut status: NetExtrasStatus) -> NetExtrasStatus {
    if s.tracker_enabled {
        status.tracker_listening = Some(s.tracker_port);
        status.tracker_torrents = 2;
        status.tracker_peers = 5;
    } else {
        status.tracker_listening = None;
        (status.tracker_torrents, status.tracker_peers) = (0, 0);
    }
    if s.add_trackers_url_enabled && !s.add_trackers_url.is_empty() {
        status.url_trackers = 42;
        status.url_fetched_unix = Some(
            crate::clock::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_secs()),
        );
    } else {
        status.url_trackers = 0;
        status.url_fetched_unix = None;
    }
    let mut mapped = vec![
        "TCP 6881 → 6881".to_owned(),
        "UDP 6881 → 6881".to_owned(),
    ];
    if s.tracker_enabled && s.tracker_port_forwarding {
        mapped.push(format!("TCP {0} → {0}", s.tracker_port));
    }
    status.natpmp_mapped = mapped;
    status
}

/// The network adapters of the demo's computer.
pub(super) fn demo_adapters() -> Vec<AdapterInfo> {
    let a = |name: &str, description: &str, ipv4: Option<&str>, default_route, vpn| AdapterInfo {
        name: name.into(),
        description: description.into(),
        ipv4: ipv4.map(str::to_owned),
        up: ipv4.is_some(),
        default_route,
        vpn,
        air: false,
    };
    vec![
        a(DEMO_ADAPTER, "sing-tun Tunnel", Some("172.31.254.1"), true, true),
        a("Wi-Fi", "Intel(R) Wi-Fi 6E AX210 160MHz", Some("192.168.1.168"), false, false),
        a("Ethernet", "Realtek PCIe 2.5GbE", None, false, false),
        a("Tailscale", "Tailscale Tunnel", Some("100.101.102.103"), false, true),
    ]
}
