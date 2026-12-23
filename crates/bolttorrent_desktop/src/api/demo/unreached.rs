//! `--scenario unreached`: what Settings can help with. Intake's port was busy, so it listens on
//! another; nobody came in for an hour and the router does not answer; the web interface is only
//! for this computer and has no password; the download folder is on a drive that is away.

use bolttorrent_services::WebUiView;

use super::State;
use crate::api::types::{IntakeLink, NetExtrasStatus};

/// The drive that was unplugged.
const DRIVE: &str = "e:";

pub(super) fn on_the_drive_away(path: &str) -> bool {
    path.get(..2).is_some_and(|d| d.eq_ignore_ascii_case(DRIVE))
}

pub(super) fn set(st: &mut State) {
    st.intake_link = IntakeLink::Up { listen_port: Some(50122) };
    st.settings.intake_port = Some(50122);
    st.settings.intake_port_lost = Some(6881);
    st.app.download_dir = "E:\\Films".into();
}

pub(super) fn set_net(s: &mut NetExtrasStatus) {
    *s = NetExtrasStatus {
        up_secs: 3600,
        natpmp_error: Some("the router did not answer NAT-PMP".to_owned()),
        ..Default::default()
    };
}

pub(super) fn set_web(v: &mut WebUiView) {
    let mut settings = v.settings.clone();
    settings.address = "127.0.0.1".to_owned();
    let mut status = v.status.clone();
    status.listening = vec![std::net::SocketAddr::from(([127, 0, 0, 1], settings.port))];
    *v = WebUiView::new(settings, status, v.addresses.clone());
    v.has_password = false;
}
