//! The options of a start, laid over what is saved: the Web UI's sign-in and address, the download
//! folder. What was given at the last start is kept in `server.json`, so an option acts when it is
//! new or another one now, and never undoes what the person changed since in the Web UI.

use std::{net::IpAddr, path::Path};

use anyhow::{Context as _, bail, ensure};
use serde::{Deserialize, Serialize};

use super::args::{Password, ServerArgs};
use crate::{
    Services,
    webui::{WebUiSettings, auth::canonical, password},
};

/// `server.json`: the options the last start was given.
#[derive(Serialize, Deserialize, Default, Clone, PartialEq)]
#[serde(default)]
pub struct Given {
    /// The hash of the password that was given, as `webui.json` keeps its own.
    password_hash: String,
    username: Option<String>,
    address: Option<String>,
    port: Option<u16>,
    proxy: Option<String>,
    peer_port: Option<u16>,
    download_dir: Option<String>,
}

/// An option given now that was not given last time, or not the same.
fn news<T: PartialEq + Clone>(now: &Option<T>, last: &mut Option<T>, anew: bool) -> Option<T> {
    let news = now.clone().filter(|n| anew || last.as_ref() != Some(n));
    last.clone_from(now);
    news
}

/// The most a password file may hold.
const MAX_PASSWORD_FILE: u64 = 4096;

/// The password in `path`: the whole file but a BOM and the line ending at its end.
pub fn read_password_file(path: &Path) -> anyhow::Result<String> {
    let cannot = || format!("Could not read the password file {}", path.display());
    let meta = std::fs::metadata(path).with_context(cannot)?;
    ensure!(meta.is_file(), "{} is not a file", path.display());
    ensure!(
        meta.len() <= MAX_PASSWORD_FILE,
        "{} is too large for a password file",
        path.display()
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        // The secrets of Docker are so, and nobody else is in a container to read them.
        if meta.permissions().mode() & 0o077 != 0 && !super::in_container() {
            tracing::warn!(
                "The password file {} can be read by other users (chmod 600)",
                path.display()
            );
        }
    }
    let bytes = std::fs::read(path).with_context(cannot)?;
    // What `>` and Set-Content of Windows PowerShell write.
    let text = match bytes.as_slice() {
        [0xff, 0xfe, rest @ ..] => {
            let units: Vec<u16> = rest.as_chunks::<2>().0.iter().map(|b| u16::from_le_bytes(*b)).collect();
            String::from_utf16(&units).ok()
        }
        _ => String::from_utf8(bytes).ok(),
    };
    let text = text.with_context(|| format!("{} is not UTF-8 text", path.display()))?;
    let password = text.trim_start_matches('\u{feff}').trim_end_matches(['\r', '\n']);
    ensure!(
        !password.contains(['\r', '\n', '\0']),
        "{} must hold the password on one line",
        path.display()
    );
    password::validate_new(password).with_context(|| path.display().to_string())?;
    Ok(password.to_owned())
}

/// The Web UI's settings for this start, and the password made for it when there is no other.
pub struct WebSetup {
    pub settings: WebUiSettings,
    pub one_time: Option<String>,
}

/// What the options make of the saved Web UI settings. `given`: those of the last start, which
/// become this one's. `air`: Air's addresses now.
pub fn web_setup(
    cur: &WebUiSettings,
    args: &ServerArgs,
    password: Option<&str>,
    given: &mut Given,
    air: &[IpAddr],
) -> anyhow::Result<WebSetup> {
    // Off until now: the first start on this folder, or `webui.json` is gone.
    let anew = !cur.enabled;
    let mut next = cur.clone();
    if let Some(p) = password {
        let same = password::verify(p, &given.password_hash);
        if !same {
            given.password_hash = password::hash(p);
        }
        if (!same || anew || cur.password_hash.is_empty()) && !password::verify(p, &cur.password_hash) {
            next.password_hash.clone_from(&given.password_hash);
        }
    }
    if let Some(name) = news(&args.username, &mut given.username, anew) {
        next.username = name;
    }
    if let Some(port) = news(&args.port, &mut given.port, anew) {
        next.port = port;
    }
    match news(&args.address, &mut given.address, anew) {
        Some(a) => next.address = a,
        // Switched on here: nothing beyond this computer until asked.
        None if anew => next.address = "127.0.0.1".to_owned(),
        None => {}
    }
    if let Some(proxy) = news(&args.proxy, &mut given.proxy, anew) {
        next.reverse_proxy = true;
        next.trusted_proxies = proxy;
    }
    next.enabled = true;
    let one_time = next.password_hash.is_empty().then(one_time_password);
    if let Some(p) = &one_time {
        next.password_hash = password::hash(p);
    }
    let next = next.normalized();
    next.validate()?;
    let ip = next.address.parse::<IpAddr>().ok();
    if args.offline {
        ensure!(
            ip.is_some_and(|ip| ip.is_loopback()),
            "--offline is for checks: the Web UI listens on 127.0.0.1 only, not {}",
            next.address
        );
    }
    if let Some(ip) = ip
        && air.iter().any(|a| canonical(*a) == canonical(ip))
    {
        bail!(
            "{} is the address of Air's VPN adapter: the server never offers the Web UI there",
            next.address
        );
    }
    Ok(WebSetup {
        settings: next,
        one_time,
    })
}

/// Four groups of four, without the letters and digits that look alike: 79 bits.
fn one_time_password() -> String {
    const LETTERS: &[u8] = b"abcdefghjkmnpqrstuvwxyz23456789";
    let mut out = String::new();
    while out.len() < 19 {
        if out.len() % 5 == 4 {
            out.push('-');
        }
        // 248 = 8 * 31: every letter as likely as the others
        let b = rand::random::<u8>();
        if b < 248 {
            out.push(LETTERS[usize::from(b) % LETTERS.len()] as char);
        }
    }
    out
}

impl Services {
    /// Lays the options over what is saved, before anything listens. Returns the password made for
    /// this run, when the Web UI has none of its own.
    pub(super) async fn set_up_server(&self, args: &ServerArgs) -> anyhow::Result<Option<String>> {
        let file = self.state.engine.data_dir().join("server.json");
        let last: Given = crate::files::load(&file);
        let mut given = last.clone();

        let folder = match &args.download_dir {
            Some(dir) => {
                let dir = std::path::absolute(dir)?;
                std::fs::create_dir_all(&dir).with_context(|| super::cannot_write(&dir))?;
                Some(dir.display().to_string())
            }
            None => None,
        };
        // The user of a service often has no home, and with it no "Downloads".
        if folder.is_none() && !self.state.engine.data_dir().join("window.json").exists() {
            let mut s = self.app_settings();
            if std::fs::create_dir_all(&s.download_dir).is_err() {
                s.download_dir = self.state.engine.data_dir().join("downloads").display().to_string();
                std::fs::create_dir_all(&s.download_dir)?;
                self.set_app_settings(s).await?;
            }
        }
        if let Some(dir) = news(&folder, &mut given.download_dir, false) {
            let mut s = self.app_settings();
            s.download_dir = dir;
            self.set_app_settings(s).await?;
        }

        if let Some(port) = news(&args.peer_port, &mut given.peer_port, false) {
            self.state.engine.set_intake_port(i64::from(port)).await?;
        }

        let (state, args) = (self.state.clone(), args.clone());
        tokio::task::spawn_blocking(move || {
            let cur = state.webui.settings.lock().clone();
            let password = match &args.password {
                // Removed after the first start: the password saved then stays.
                Some(Password::File(f)) if !cur.password_hash.is_empty() && !f.exists() => {
                    tracing::info!("Web UI: {} is not there; the saved password stays", f.display());
                    None
                }
                Some(Password::File(f)) => Some(read_password_file(f)?),
                Some(Password::Given(p)) => {
                    password::validate_new(p).context(super::args::PASSWORD)?;
                    Some(p.clone())
                }
                None => None,
            };
            let air = state.webui.air_addresses(&state);
            let web = web_setup(&cur, &args, password.as_deref(), &mut given, &air)?;
            if web.one_time.is_some() {
                state.webui.keep_for_this_run(&web.settings.password_hash);
            }
            if web.settings != cur {
                state.webui.store_settings(web.settings)?;
            }
            if given != last {
                crate::files::save(&file, &given)?;
            }
            Ok(web.one_time)
        })
        .await?
    }
}
