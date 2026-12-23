//! `--health`: whether the server of a data folder answers now, for a container's health check and for
//! scripts. It looks from outside like a browser, changes nothing and needs no password.

use std::{
    io::{Read as _, Write as _},
    net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream},
    path::Path,
    time::Duration,
};

use anyhow::{Context as _, ensure};

use crate::webui::WebUiSettings;

/// Less than what Docker waits (`--timeout` of the image's HEALTHCHECK).
const PATIENCE: Duration = Duration::from_secs(4);

/// Where the Web UI of `data_dir` answers this computer: what its settings say, not what the server
/// was started with, for the port may have been changed in the Web UI since.
fn address(data_dir: &Path) -> anyhow::Result<(SocketAddr, bool)> {
    let file = data_dir.join("webui.json");
    let bytes = std::fs::read(&file).with_context(|| format!("no server has run on {}", data_dir.display()))?;
    let json: serde_json::Value =
        serde_json::from_slice(&bytes).with_context(|| format!("cannot read {}", file.display()))?;
    let web: WebUiSettings = serde_json::from_value(json["settings"].clone())
        .with_context(|| format!("cannot read {}", file.display()))?;
    ensure!(web.enabled, "the Web UI is off");
    let ip = web.address.parse::<IpAddr>().ok().filter(|ip| !ip.is_unspecified());
    Ok((SocketAddr::new(ip.unwrap_or(Ipv4Addr::LOCALHOST.into()), web.port), web.https))
}

pub fn check(data_dir: &Path) -> anyhow::Result<String> {
    let (at, https) = address(data_dir)?;
    let mut page = TcpStream::connect_timeout(&at, PATIENCE).with_context(|| format!("nothing listens on {at}"))?;
    if https {
        return Ok(format!("listens on {at} (HTTPS)"));
    }
    page.set_read_timeout(Some(PATIENCE))?;
    page.set_write_timeout(Some(PATIENCE))?;
    // Any answer will do: without a sign-in this one is a refusal, and it says that the server is alive.
    write!(page, "GET /api/v2/app/version HTTP/1.1\r\nHost: {at}\r\nConnection: close\r\n\r\n")?;
    let mut said = [0u8; 12];
    page.read_exact(&mut said).with_context(|| format!("no answer from {at}"))?;
    ensure!(said.starts_with(b"HTTP/1.1 "), "{at} is not the Web UI");
    ensure!(said[9] != b'5', "the Web UI on {at} answers with an error");
    Ok(format!("answers on {at}"))
}
