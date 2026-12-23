//! `config.toml`: which adapter to bind to and a few network knobs.

use std::{
    net::{IpAddr, SocketAddr},
    path::{Path, PathBuf},
    str::FromStr,
};

use anyhow::Context;
use serde::{Deserialize, Serialize};

/// A DNS server: `1.1.1.1` (port 53) or `10.0.0.2:5353`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DnsServer(pub SocketAddr);

impl FromStr for DnsServer {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, String> {
        let s = s.trim();
        if let Ok(a) = s.parse::<SocketAddr>() {
            return Ok(Self(a));
        }
        s.parse::<IpAddr>()
            .map(|ip| Self(SocketAddr::new(ip, 53)))
            .map_err(|_| {
                format!("\"{s}\" is not a valid DNS server address (for example, 1.1.1.1 or 10.0.0.2:5353)")
            })
    }
}

impl Serialize for DnsServer {
    fn serialize<S: serde::Serializer>(&self, ser: S) -> Result<S::Ok, S::Error> {
        if self.0.port() == 53 {
            ser.serialize_str(&self.0.ip().to_string())
        } else {
            ser.serialize_str(&self.0.to_string())
        }
    }
}

impl<'de> Deserialize<'de> for DnsServer {
    fn deserialize<D: serde::Deserializer<'de>>(de: D) -> Result<Self, D::Error> {
        let s = String::deserialize(de)?;
        s.parse().map_err(serde::de::Error::custom)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Name of Air's network adapter, as shown in "Network Connections" (for example `TorrentVPN`).
    /// On macOS: the network service's name, `utun4`, or the tunnel's own IPv4 address. On Linux: the
    /// interface's name (`wg0`), letter case included.
    /// Empty: none is chosen and Air is off, whatever adapters there are (how the server begins).
    pub interface: String,
    /// TCP port for incoming peer connections, on the adapter's address. 0 = pick any free port
    /// (default). Set a number only if the bridge forwards that port to this computer.
    pub listen_port: u16,
    /// Intake's incoming peer port on the regular network. 0 = pick a free port.
    pub intake_listen_port: u16,
    /// Port reported to the tracker when the VPN forwards a different external port.
    pub announce_port: Option<u16>,
    /// DNS servers for tracker hostnames. Queries go through the adapter, never through
    /// the system resolver.
    pub dns: Vec<DnsServer>,
    /// Also use the adapter's IPv6 address. Off by default: most tunnels carry IPv4 only.
    pub ipv6: bool,
    /// Upload speed limit in KiB/s. Unlimited when absent.
    pub upload_limit_kib: Option<u32>,
    /// Upload limit in Quiet mode, in KiB/s.
    pub quiet_upload_kib: u32,
    /// Exactly 8 characters, e.g. `-qB4650-`. Only if the tracker rejects the default
    /// client identity. Empty = the default of the underlying library.
    pub peer_id_prefix: Option<String>,
    /// How often the adapter is checked, in milliseconds.
    pub check_interval_ms: u64,
    /// Where the settings, the list of torrents and the resume data live.
    /// Default: `%APPDATA%\bolttorrent`; macOS: `~/Library/Application Support/BoltTorrent`; Linux:
    /// `~/.local/share/bolttorrent`.
    /// A relative one starts at the config file's folder: "." is that folder itself.
    pub data_dir: Option<PathBuf>,
    /// DHT for public torrents, on the adapter's address. Bootstrap names are resolved with
    /// `dns` through the adapter. Never used for private torrents. The window can switch it;
    /// this is the value until it does.
    pub dht: bool,
    /// uTP (BitTorrent over UDP) next to TCP, on the adapter's address. The window can switch
    /// it; this is the value until it does.
    pub utp: bool,
    /// How long to wait for a peer connection, in seconds. The library's default when absent.
    pub peer_connect_timeout_secs: Option<u64>,
    /// How long a peer may stay silent, in seconds. The library's default when absent.
    pub peer_read_write_timeout_secs: Option<u64>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            interface: "TorrentVPN".to_owned(),
            listen_port: 0,
            intake_listen_port: 0,
            announce_port: None,
            dns: vec![DnsServer(SocketAddr::from(([1, 1, 1, 1], 53)))],
            ipv6: false,
            upload_limit_kib: None,
            quiet_upload_kib: 256,
            peer_id_prefix: None,
            check_interval_ms: 1000,
            data_dir: None,
            dht: false,
            utp: false,
            peer_connect_timeout_secs: None,
            peer_read_write_timeout_secs: None,
        }
    }
}

const TEMPLATE: &str = r#"# bolttorrent settings. Restart the program after editing.

# Air uses this adapter for trackers, DNS and peers. Use the name from "Network Connections".
# When the adapter disappears, Air waits for it and Intake stays online. "" switches Air off.
# This value applies until you pick an adapter in the window (Settings, Network).
interface = "TorrentVPN"

# Air's TCP port for incoming connections on the adapter. 0 = any free port.
# Set a number only if your bridge forwards that port to this computer. (Windows reserves
# some port ranges for Hyper-V/WSL; if the port is unavailable, a random one is used.)
listen_port = 0

# Intake's incoming peer port on the regular network. 0 = pick a free port.
intake_listen_port = 0

# Air's port reported to the tracker, only if the VPN forwards another external port.
# announce_port = 51413

# Air's DNS servers for tracker names. Queries are sent through the adapter.
# Address or address:port, e.g. "1.1.1.1" or "172.31.254.2:5353".
dns = ["1.1.1.1"]

# Use the adapter's IPv6 address as well (most tunnels carry IPv4 only).
ipv6 = false

# Upload limit in KiB/s (remove the line for unlimited).
# upload_limit_kib = 4096

# Upload limit in Quiet mode, in KiB/s.
# quiet_upload_kib = 256

# Only if a tracker rejects the client: an 8-character peer id prefix.
# peer_id_prefix = "-qB4650-"

# Where the torrent list and resume data are kept (default: %APPDATA%\bolttorrent).
# data_dir = "D:\\bolttorrent-data"

# DHT for public torrents only. The DHT socket and DNS lookups for bootstrap
# nodes use the adapter. The DNS servers come from `dns`.
# This value applies until you change the setting in the window.
dht = false

# Use uTP (BitTorrent over UDP) alongside TCP. Both bind to the adapter address.
# This value applies until you change the setting in the window.
utp = false

# Seconds to wait for a peer connection. Omit to use the library default.
# peer_connect_timeout_secs = 10

# Seconds of peer inactivity before closing the connection. Omit to use the library default.
# peer_read_write_timeout_secs = 30
"#;

/// The file as it is first written, in the words of the system it is on. On macOS a tunnel's `utun`
/// number is another one after every reconnect, its address is not.
fn template() -> std::borrow::Cow<'static, str> {
    let (name, folder, other_folder) = if cfg!(target_os = "macos") {
        (
            "Use the VPN's name from System Settings,\n\
             # or the tunnel's own address, e.g. \"172.31.254.1\" (\"utun4\" works too, but macOS gives\n\
             # a tunnel another number after every reconnect).\n",
            "~/Library/Application Support/BoltTorrent",
            "/Volumes/Data/bolttorrent",
        )
    } else if cfg!(target_os = "linux") {
        (
            "Use its name as \"ip address\"\n# shows it, e.g. \"wg0\", \"tun0\" or \"proton0\".\n",
            "~/.local/share/bolttorrent",
            "/mnt/data/bolttorrent",
        )
    } else {
        return TEMPLATE.into();
    };
    TEMPLATE
        .replace("Use the name from \"Network Connections\".\n", name)
        .replace(
            " (Windows reserves\n# some port ranges for Hyper-V/WSL; if the port is unavailable, a random one is used.)",
            "\n# If the port is unavailable, a random one is used.",
        )
        .replace("%APPDATA%\\bolttorrent", folder)
        .replace("D:\\\\bolttorrent-data", other_folder)
        .into()
}

/// How a full path begins, for the messages that ask for one.
pub const EXAMPLE_DIR: &str = if cfg!(target_os = "macos") {
    "/Users/you/"
} else if cfg!(target_os = "linux") {
    "/home/you/"
} else {
    "D:\\"
};

impl Config {
    /// `%APPDATA%\bolttorrent`; macOS: `~/Library/Application Support/BoltTorrent`;
    /// Linux: `$XDG_DATA_HOME/bolttorrent` or `~/.local/share/bolttorrent` (or
    /// `./bolttorrent-data` when the system does not say where that is).
    pub fn default_dir() -> PathBuf {
        let base = if cfg!(target_os = "macos") {
            std::env::home_dir().map(|h| h.join("Library/Application Support/BoltTorrent"))
        } else if cfg!(target_os = "linux") {
            std::env::var_os("XDG_DATA_HOME")
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .map(|p| p.join("bolttorrent"))
                .or_else(|| std::env::home_dir().map(|h| h.join(".local/share/bolttorrent")))
        } else {
            std::env::var_os("APPDATA").map(|p| PathBuf::from(p).join("bolttorrent"))
        };
        base.unwrap_or_else(|| PathBuf::from("bolttorrent-data"))
    }

    pub fn data_dir(&self) -> PathBuf {
        self.data_dir.clone().unwrap_or_else(Self::default_dir)
    }

    /// The first `config.toml` of a server (`bolttorrent-server`): Air is off until an adapter is
    /// written into it, and the data folder is named, so the window can open the same folder.
    pub fn create_for_server(path: &Path, data_dir: &Path) -> anyhow::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)
                .with_context(|| format!("cannot create {}", dir.display()))?;
        }
        // "." and not the path: the folder may be moved, or be a container's volume.
        let own = std::path::absolute(path).ok().is_some_and(|p| {
            p.parent().map(Path::to_path_buf) == std::path::absolute(data_dir).ok()
        });
        let dir = toml::Value::String(if own {
            ".".to_owned()
        } else {
            data_dir.display().to_string()
        });
        let text: String = template()
            .lines()
            .map(|line| match line {
                "interface = \"TorrentVPN\"" => "interface = \"\"\n".to_owned(),
                l if l.starts_with("# data_dir = ") => format!("data_dir = {dir}\n"),
                l => format!("{l}\n"),
            })
            .collect();
        std::fs::write(path, text).with_context(|| format!("cannot write {}", path.display()))
    }

    /// Reads the file; writes the commented default one first when it does not exist.
    pub fn load_or_create(path: &Path) -> anyhow::Result<Self> {
        if !path.exists() {
            if let Some(dir) = path.parent() {
                create_own(dir).with_context(|| format!("cannot create {}", dir.display()))?;
            }
            std::fs::write(path, template().as_bytes())
                .with_context(|| format!("cannot write {}", path.display()))?;
        }
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("cannot read {}", path.display()))?;
        let mut cfg: Self =
            toml::from_str(&text).with_context(|| format!("error in {}", path.display()))?;
        cfg.validate()?;
        // From the file's own folder, not from wherever the program was started.
        if let Some(dir) = cfg.data_dir.as_mut().filter(|d| d.is_relative())
            && let Some(own) = std::path::absolute(path)?.parent()
        {
            *dir = std::path::absolute(own.join(&*dir))?;
        }
        Ok(cfg)
    }

    pub fn validate(&self) -> anyhow::Result<()> {
        anyhow::ensure!(
            self.quiet_upload_kib > 0,
            "`quiet_upload_kib` must be positive"
        );
        if let Some(p) = &self.peer_id_prefix
            && (p.len() != 8 || !p.is_ascii())
        {
            anyhow::bail!("`peer_id_prefix` must be exactly 8 ASCII characters");
        }
        for (name, value) in [
            ("peer_connect_timeout_secs", self.peer_connect_timeout_secs),
            (
                "peer_read_write_timeout_secs",
                self.peer_read_write_timeout_secs,
            ),
        ] {
            anyhow::ensure!(value != Some(0), "`{name}` must be positive");
        }
        Ok(())
    }
}

/// Makes the folder of the settings and the list. Homes on Linux are often open to the other users
/// of the computer: what somebody downloads is for nobody else to read. One that is there stays as it is.
pub fn create_own(dir: &Path) -> std::io::Result<()> {
    let mut new = std::fs::DirBuilder::new();
    #[cfg(target_os = "linux")]
    std::os::unix::fs::DirBuilderExt::mode(&mut new, 0o700);
    new.recursive(true).create(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn template_parses_and_equals_defaults() {
        let cfg: Config = toml::from_str(TEMPLATE).unwrap();
        cfg.validate().unwrap();
        let d = Config::default();
        assert_eq!(cfg.interface, d.interface);
        assert_eq!(cfg.listen_port, d.listen_port);
        assert_eq!(cfg.intake_listen_port, d.intake_listen_port);
        assert_eq!(cfg.dns, d.dns);
        assert_eq!((cfg.dht, cfg.utp), (d.dht, d.utp));
        assert_eq!(cfg.peer_connect_timeout_secs, None);
        assert_eq!(cfg.peer_read_write_timeout_secs, None);
    }

    /// Nothing about Windows is written on a Mac or on Linux, and what is written is read back.
    #[cfg(unix)]
    #[test]
    fn the_first_file_speaks_of_the_system_it_is_on() {
        let text = template();
        for word in ["Windows", "Network Connections", "APPDATA", "D:"] {
            assert!(!text.contains(word), "{word}: {text}");
        }
        assert!(EXAMPLE_DIR.starts_with('/'));
        let cfg: Config = toml::from_str(&text).unwrap();
        assert_eq!(cfg.interface, Config::default().interface);
    }

    #[test]
    fn network_switches_and_peer_timeouts() {
        let cfg: Config = toml::from_str(
            "dht = true\nutp = true\npeer_connect_timeout_secs = 5\npeer_read_write_timeout_secs = 20",
        )
        .unwrap();
        cfg.validate().unwrap();
        assert!(cfg.dht && cfg.utp);
        assert_eq!(cfg.peer_connect_timeout_secs, Some(5));
        assert_eq!(cfg.peer_read_write_timeout_secs, Some(20));
        let zero: Config = toml::from_str("peer_connect_timeout_secs = 0").unwrap();
        assert!(zero.validate().is_err());
    }

    #[test]
    fn dns_servers_accept_address_with_or_without_port() {
        let cfg: Config = toml::from_str(r#"dns = ["9.9.9.9", "10.0.0.2:5353"]"#).unwrap();
        assert_eq!(cfg.dns[0].0, "9.9.9.9:53".parse().unwrap());
        assert_eq!(cfg.dns[1].0, "10.0.0.2:5353".parse().unwrap());
        assert!(toml::from_str::<Config>(r#"dns = ["not an address"]"#).is_err());
        // and it is written back the same way
        let text = toml::to_string(&cfg).unwrap();
        assert!(
            text.contains("\"9.9.9.9\"") && text.contains("\"10.0.0.2:5353\""),
            "{text}"
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_folder_of_the_list_is_the_users_alone() {
        use std::os::unix::fs::PermissionsExt as _;
        let home = tempfile::tempdir().unwrap();
        let mode = |dir: &Path| std::fs::metadata(dir).unwrap().permissions().mode() & 0o777;
        std::fs::set_permissions(home.path(), std::fs::Permissions::from_mode(0o755)).unwrap();
        let dir = home.path().join("share/bolttorrent");
        Config::load_or_create(&dir.join("config.toml")).unwrap();
        assert_eq!((mode(&dir), mode(home.path())), (0o700, 0o755));
    }

    /// Whatever adapters this computer has, none of them is Air's then.
    #[test]
    fn an_empty_interface_switches_air_off() {
        use crate::AdapterProbe as _;
        for name in ["", " "] {
            let cfg = Config {
                interface: name.into(),
                ..Default::default()
            };
            cfg.validate().unwrap();
            let why = crate::SystemProbe::new(cfg.interface).probe().unwrap_err();
            assert_eq!(why, crate::adapter::NO_ADAPTER);
        }
    }

    #[test]
    fn a_server_begins_with_air_off_and_its_own_folder() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("a server's \"data\"");
        let file = dir.path().join("new").join("config.toml");
        Config::create_for_server(&file, &data).unwrap();
        let cfg = Config::load_or_create(&file).unwrap();
        assert_eq!((cfg.interface.as_str(), cfg.data_dir()), ("", data));
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains("# Air uses this adapter"), "the comments are there: {text}");
        assert_eq!(cfg.dns, Config::default().dns);

        // in the data folder itself the two move together
        let (old, new) = (dir.path().join("old"), dir.path().join("moved"));
        Config::create_for_server(&old.join("config.toml"), &old).unwrap();
        std::fs::rename(&old, &new).unwrap();
        let cfg = Config::load_or_create(&new.join("config.toml")).unwrap();
        assert_eq!(cfg.data_dir(), new);
    }
}
