//! What the server is started with: the command line, and the same as `BOLTTORRENT_*` environment
//! variables, which is how a container is set up. The command line wins.

use std::{ffi::OsString, path::PathBuf, time::Duration};

use bolttorrent_core::Config;

/// The help of the server's options, shared by both programs.
const HELP: &str = "BoltTorrent server: the engine and the Web UI without a window

  bolttorrent-server [options]            (or: bolttorrent --server [options])

  --data-dir <folder>           where the list, the settings and config.toml are kept
                                default: {SERVER}
                                (the window has its own: {WINDOW})
  --config <file>               another config.toml; the data is where its data_dir says,
                                else in the file's own folder
  --download-dir <folder>       where downloads go
  --webui-password-file <file>  the Web UI password, one line in this file. Without one the
                                server makes a password for each run and prints it
  --webui-username <name>       the Web UI user name (default: admin)
  --webui-address <ip|*>        where the Web UI listens (default: 127.0.0.1, this computer only;
                                * is every address of this computer except the VPN's)
  --webui-port <port>           the Web UI port (default: 8080)
  --webui-proxy <addresses>     the reverse proxy in front of the Web UI, an address or a network
                                (172.16.0.0/12), several with commas: the visitor's address and
                                https are taken from its X-Forwarded headers
  --peer-port <port>            the port for incoming peers of downloads, to open on the router or
                                publish from a container (default: a free one, kept)
  --restore-list                after \"seeds.json is damaged\": start with its last good copy;
                                the damaged file is kept beside it
  --stop-timeout <seconds>      the most a stop by the system may take (default: {STOP}): the list is
                                saved first, then the trackers are told
{UNIX}  --health                      ask the running server of this folder whether it answers: exit
                                code 0 or 1
  --offline                     for checks: the torrents stay off the network and the Web UI is
                                on 127.0.0.1 only
  --version, --help

  The same as environment variables: BOLTTORRENT_DATA_DIR, BOLTTORRENT_DOWNLOAD_DIR,
  BOLTTORRENT_WEBUI_PASSWORD_FILE, BOLTTORRENT_WEBUI_PASSWORD (the password itself),
  BOLTTORRENT_WEBUI_USERNAME, BOLTTORRENT_WEBUI_ADDRESS, BOLTTORRENT_WEBUI_PORT,
  BOLTTORRENT_WEBUI_PROXY, BOLTTORRENT_PEER_PORT, BOLTTORRENT_STOP_TIMEOUT{UMASK}.
  An option is applied when it is new or has changed since the last start, so what you change
  later in the Web UI stays.

  Stop it with Ctrl+C, the Web UI's Shutdown or `bolttorrent --do quit --config <config.toml>`.
  More: https://github.com/Piwqust/BoltTorrent/blob/main/docs/SERVER.md
";

/// The help as it is on this computer.
pub fn help() -> String {
    let (umask, variable) = if cfg!(unix) {
        (
            "  --umask <mode>                the rights new files are made without: 022, 002 (default: as\n\
             \u{20}                               the system has it)\n",
            ", BOLTTORRENT_UMASK",
        )
    } else {
        ("", "")
    };
    HELP.replace("{UNIX}", umask)
        .replace("{UMASK}", variable)
        .replace("{STOP}", &super::system_wait(None).as_secs().to_string())
        .replace("{SERVER}", &default_dir().display().to_string())
        .replace("{WINDOW}", &Config::default_dir().display().to_string())
}

/// The server's own data folder, beside the window's: the window's list is served only when
/// `--data-dir` or `--config` names it.
pub fn default_dir() -> PathBuf {
    Config::default_dir().with_file_name(if cfg!(target_os = "macos") {
        "BoltTorrent Server"
    } else {
        "bolttorrent-server"
    })
}

pub const DATA_DIR: &str = "BOLTTORRENT_DATA_DIR";
pub const DOWNLOAD_DIR: &str = "BOLTTORRENT_DOWNLOAD_DIR";
pub const PASSWORD_FILE: &str = "BOLTTORRENT_WEBUI_PASSWORD_FILE";
/// Taken out of the environment once it is read: the programs the server starts do not get it.
pub const PASSWORD: &str = "BOLTTORRENT_WEBUI_PASSWORD";
pub const USERNAME: &str = "BOLTTORRENT_WEBUI_USERNAME";
pub const ADDRESS: &str = "BOLTTORRENT_WEBUI_ADDRESS";
pub const PORT: &str = "BOLTTORRENT_WEBUI_PORT";
pub const PROXY: &str = "BOLTTORRENT_WEBUI_PROXY";
pub const PEER_PORT: &str = "BOLTTORRENT_PEER_PORT";
pub const STOP_TIMEOUT: &str = "BOLTTORRENT_STOP_TIMEOUT";
pub const UMASK: &str = "BOLTTORRENT_UMASK";

#[derive(Default, Clone, PartialEq)]
pub struct ServerArgs {
    pub data_dir: Option<PathBuf>,
    pub config: Option<PathBuf>,
    pub download_dir: Option<PathBuf>,
    pub password: Option<Password>,
    pub username: Option<String>,
    pub address: Option<String>,
    pub port: Option<u16>,
    /// The reverse proxies in front of the Web UI, as `WebUiSettings::trusted_proxies` has them.
    pub proxy: Option<String>,
    pub peer_port: Option<u16>,
    pub stop_timeout: Option<Duration>,
    pub umask: Option<u32>,
    pub health: bool,
    pub restore_list: bool,
    pub offline: bool,
    pub version: bool,
    pub help: bool,
}

/// Where the Web UI password comes from.
#[derive(Clone, PartialEq)]
pub enum Password {
    File(PathBuf),
    /// From `BOLTTORRENT_WEBUI_PASSWORD`; never from the command line, which others can read.
    Given(String),
}

fn port(name: &str, v: &str) -> Result<u16, String> {
    v.trim()
        .parse::<u16>()
        .ok()
        .filter(|p| *p >= 1024)
        .ok_or_else(|| format!("{name} accepts a port from 1024 to 65535"))
}

fn seconds(name: &str, v: &str) -> Result<Duration, String> {
    let n = v.trim().parse::<u64>().ok().filter(|n| (1..=3600).contains(n));
    n.map(Duration::from_secs).ok_or_else(|| format!("{name} accepts 1 to 3600 seconds"))
}

/// `022`, `0022` or `22`: always in the way `chmod` and `umask` count.
fn umask(name: &str, v: &str) -> Result<u32, String> {
    if cfg!(not(unix)) {
        return Err(format!("{name} is for Linux and macOS"));
    }
    u32::from_str_radix(v.trim(), 8)
        .ok()
        .filter(|m| *m <= 0o777)
        .ok_or_else(|| format!("{name} accepts a mode such as 022 or 002"))
}

/// Parses the server's options; `--server` itself is taken and ignored, so that
/// `bolttorrent --server ...` hands its whole command line here. The first item is the program.
/// `env`: the environment; an empty variable counts as none (`${VAR:-}` of a compose file).
pub fn parse(
    args: impl IntoIterator<Item = OsString>,
    env: impl Fn(&str) -> Option<OsString>,
) -> Result<ServerArgs, String> {
    let env = |name: &str| env(name).filter(|v| !v.is_empty());
    let text = |v: OsString| v.to_string_lossy().into_owned();
    let mut out = ServerArgs::default();
    let mut password_file = None;
    let mut it = args.into_iter().skip(1);
    while let Some(a) = it.next() {
        let key = text(a);
        let mut value = |what: &str| it.next().ok_or_else(|| format!("{key} requires {what}"));
        match key.as_str() {
            "--server" => {}
            "--help" | "-h" | "/?" => out.help = true,
            "--version" | "-V" => out.version = true,
            "--offline" => out.offline = true,
            "--restore-list" => out.restore_list = true,
            "--health" => out.health = true,
            "--data-dir" => out.data_dir = Some(value("a folder")?.into()),
            "--config" => out.config = Some(value("a file path")?.into()),
            "--download-dir" => out.download_dir = Some(value("a folder")?.into()),
            "--webui-password-file" => password_file = Some(PathBuf::from(value("a file path")?)),
            "--webui-username" => out.username = Some(text(value("a user name")?)),
            "--webui-address" => out.address = Some(text(value("an IP address or *")?)),
            "--webui-port" => out.port = Some(port(&key, &text(value("a port")?))?),
            "--webui-proxy" => out.proxy = Some(text(value("an address or a network")?)),
            "--peer-port" => out.peer_port = Some(port(&key, &text(value("a port")?))?),
            "--stop-timeout" => {
                out.stop_timeout = Some(seconds(&key, &text(value("a number of seconds")?))?);
            }
            "--umask" => out.umask = Some(umask(&key, &text(value("a mode")?))?),
            // A password typed on the command line would be in the process list and the shell's
            // history: it is refused, whatever it is called.
            k if k.starts_with("--webui-password") || k.starts_with("--password") => {
                let name = k.split('=').next().unwrap_or(k);
                return Err(format!(
                    "{name}: the password is read from a file, --webui-password-file <file>, or \
                     from the variable {PASSWORD}, never from the command line"
                ));
            }
            other if other.starts_with('-') => return Err(format!("Unknown option: {other}")),
            other => {
                return Err(format!(
                    "{other}: the server takes no files or links on its command line; add them in \
                     the Web UI"
                ));
            }
        }
    }
    out.data_dir = out.data_dir.or_else(|| env(DATA_DIR).map(PathBuf::from));
    out.download_dir = out.download_dir.or_else(|| env(DOWNLOAD_DIR).map(PathBuf::from));
    out.username = out.username.or_else(|| env(USERNAME).map(text));
    out.address = out.address.or_else(|| env(ADDRESS).map(text));
    if out.port.is_none() {
        out.port = env(PORT).map(|v| port(PORT, &text(v))).transpose()?;
    }
    out.proxy = out.proxy.or_else(|| env(PROXY).map(text));
    if out.peer_port.is_none() {
        out.peer_port = env(PEER_PORT).map(|v| port(PEER_PORT, &text(v))).transpose()?;
    }
    if out.stop_timeout.is_none() {
        out.stop_timeout = env(STOP_TIMEOUT).map(|v| seconds(STOP_TIMEOUT, &text(v))).transpose()?;
    }
    if out.umask.is_none() {
        out.umask = env(UMASK).map(|v| umask(UMASK, &text(v))).transpose()?;
    }
    out.password = match (password_file, env(PASSWORD_FILE), env(PASSWORD)) {
        (Some(f), _, _) => Some(Password::File(f)),
        (None, Some(_), Some(_)) => {
            return Err(format!("{PASSWORD_FILE} and {PASSWORD} are both set: keep one of them"));
        }
        (None, Some(f), None) => Some(Password::File(f.into())),
        (None, None, Some(p)) => Some(Password::Given(
            p.into_string()
                .map_err(|_| format!("{PASSWORD} is not readable text"))?,
        )),
        (None, None, None) => None,
    };
    Ok(out)
}
