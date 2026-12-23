//! The DNS servers of one adapter, and the connection it belongs to. `/etc/resolv.conf` knows only one list for the whole computer,
//! and with systemd-resolved (Ubuntu, Fedora) that list is a program on 127.0.0.53, which nothing
//! bound to an adapter can reach. So systemd-resolved is asked, then NetworkManager, both over the
//! system's D-Bus; the file comes last, and of it only what this adapter leads to.
//!
//! A server or a container has no D-Bus: the file is all there is then.
//!
//! Nobody waits for D-Bus here: a question goes on in a thread of its own, one at a time for an
//! adapter and never longer than `LIMIT`, and the callers read what is known so far.

use std::{
    collections::{BTreeMap, HashMap},
    net::{IpAddr, Ipv6Addr, SocketAddr, SocketAddrV6, UdpSocket},
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

use zbus::{Connection, Proxy, connection::Builder, fdo::DBusProxy, zvariant::{OwnedObjectPath, OwnedValue}};

use super::AdapterSummary;

/// How long an answer holds, a failure too. The engine looks at its adapter every second.
const FRESH: Duration = Duration::from_secs(10);
/// The longest one question takes, from the first greeting to the last answer. A D-Bus that takes
/// the connection and then says nothing is known.
const LIMIT: Duration = Duration::from_secs(2);
/// An adapter nobody has asked about for this long is forgotten: a VPN gets a new number at each
/// connection.
const FORGET: Duration = Duration::from_secs(3600);

/// What the system says about an adapter.
#[derive(Clone, Default, Debug, PartialEq, Eq)]
pub(crate) struct About {
    pub servers: Vec<SocketAddr>,
    /// The name NetworkManager's user gave the connection ("Work").
    pub connection: Option<String>,
}

struct Known {
    addresses: Vec<IpAddr>,
    /// None: the first answer is still to come.
    about: Option<About>,
    from_bus: bool,
    asked: Instant,
    /// A question about this adapter is under way.
    asking: bool,
}

type Book = Mutex<BTreeMap<u32, Known>>;
static KNOWN: Book = Mutex::new(BTreeMap::new());

/// What is known about the adapter now, asked anew every few seconds; None until the first answer
/// about it, or about its new addresses. Never waits.
pub(crate) fn about(adapter: &AdapterSummary) -> Option<About> {
    about_of(&KNOWN, adapter.index, &adapter.all_addresses, |index, addresses| {
        answer(Builder::system(), index, addresses)
    })
}

fn about_of(
    book: &'static Book,
    index: u32,
    addresses: &[IpAddr],
    ask: impl FnOnce(u32, &[IpAddr]) -> zbus::Result<About> + Send + 'static,
) -> Option<About> {
    let lock = || book.lock().unwrap_or_else(PoisonError::into_inner);
    let now = Instant::now();
    {
        let mut known = lock();
        known.retain(|_, k| k.asking || now - k.asked < FORGET);
        let one = known.entry(index).or_insert_with(|| Known {
            addresses: addresses.to_vec(),
            about: None,
            from_bus: false,
            asked: now,
            asking: false,
        });
        if one.addresses != addresses {
            // What was said about it as it was before does not count, the answer on its way too.
            one.addresses = addresses.to_vec();
            one.about = None;
            one.from_bus = false;
        }
        if one.asking || one.about.is_some() && now - one.asked < FRESH {
            return one.about.clone();
        }
        one.asking = true;
    }

    /// The question is over, whatever became of it.
    struct Over(&'static Book, u32);
    impl Drop for Over {
        fn drop(&mut self) {
            let mut known = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(one) = known.get_mut(&self.1) {
                one.asking = false;
                one.asked = Instant::now();
            }
        }
    }
    let over = Over(book, index);
    let addresses = addresses.to_vec();
    // zbus blocks or brings a runtime of its own, and the callers stand in the program's: a
    // thread, which ends with the question.
    let asking = std::thread::Builder::new().name("adapter-dns".to_owned()).spawn(move || {
        let _over = over;
        let found = ask(index, &addresses);
        let from_file = match &found {
            Ok(found) if !found.servers.is_empty() => Vec::new(),
            _ => of_the_file(index, &addresses),
        };
        let mut known = book.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(one) = known.get_mut(&index).filter(|k| k.addresses == addresses) else {
            return;
        };
        match found {
            Ok(found) if !found.servers.is_empty() => {
                one.about = Some(found);
                one.from_bus = true;
            }
            // No answer this once: nothing changed by it.
            Err(_) if one.from_bus => {}
            found => {
                let connection = found.ok().and_then(|f| f.connection);
                one.about = Some(About { servers: from_file, connection });
                one.from_bus = false;
            }
        }
    });
    let mut known = lock();
    let one = known.get_mut(&index)?;
    if asking.is_err() {
        // No thread to be had: the adapter names none, and is asked about again later.
        one.about.get_or_insert_default();
    }
    one.about.clone()
}

/// The whole question with its limit. Dropped at the end of it, the connection and all that zbus
/// started for it go with the runtime.
fn answer(
    bus: zbus::Result<Builder<'_>>,
    index: u32,
    addresses: &[IpAddr],
) -> zbus::Result<About> {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
    let asked = runtime.block_on(async {
        tokio::time::timeout(LIMIT, async { ask(&bus?.build().await?, index, addresses).await }).await
    });
    asked.unwrap_or_else(|_| {
        tracing::debug!("D-Bus did not say the DNS servers of adapter {index} within {LIMIT:?}");
        Err(zbus::Error::Failure("no answer in time".to_owned()))
    })
}

/// Those who know; neither is started for the question. systemd-resolved has the last word on the
/// servers. An error: one of them did not answer, and nobody else had any.
async fn ask(bus: &Connection, index: u32, addresses: &[IpAddr]) -> zbus::Result<About> {
    let names = DBusProxy::new(bus).await?;
    let mut about = About::default();
    let mut failed = None;
    for name in [NETWORK_MANAGER, RESOLVED] {
        if !names.name_has_owner(name.try_into()?).await? {
            continue;
        }
        let found = match name {
            RESOLVED => of_resolved(bus, index)
                .await
                .map(|servers| About { servers, connection: None }),
            _ => of_network_manager(bus, index, addresses).await,
        };
        match found {
            Ok(found) => {
                if !found.servers.is_empty() {
                    about.servers = found.servers;
                }
                about.connection = about.connection.or(found.connection);
            }
            Err(e) => {
                tracing::debug!("{name} said nothing about adapter {index}: {e:#}");
                failed = Some(e);
            }
        }
    }
    match failed {
        Some(e) if about.servers.is_empty() => Err(e),
        _ => Ok(about),
    }
}

/// A server that can be asked through adapter `index`: not one of this computer. A link-local
/// address says nothing without the adapter it is on.
fn server(ip: IpAddr, port: u16, index: u32) -> Option<SocketAddr> {
    let port = if port == 0 { 53 } else { port };
    match ip {
        ip if ip.is_loopback() || ip.is_unspecified() => None,
        IpAddr::V6(ip) if ip.is_unicast_link_local() => {
            Some(SocketAddrV6::new(ip, port, 0, index).into())
        }
        ip => Some(SocketAddr::new(ip, port)),
    }
}

fn ip_of(bytes: &[u8]) -> Option<IpAddr> {
    match bytes.len() {
        4 => <[u8; 4]>::try_from(bytes).ok().map(IpAddr::from),
        16 => <[u8; 16]>::try_from(bytes).ok().map(IpAddr::from),
        _ => None,
    }
}

async fn proxy<'a>(bus: &Connection, to: &'a str, path: &'a str, interface: &'a str) -> zbus::Result<Proxy<'a>> {
    zbus::proxy::Builder::new(bus)
        .destination(to)?
        .path(path)?
        .interface(interface)?
        .cache_properties(zbus::proxy::CacheProperties::No)
        .build()
        .await
}

const RESOLVED: &str = "org.freedesktop.resolve1";

async fn of_resolved(bus: &Connection, index: u32) -> zbus::Result<Vec<SocketAddr>> {
    let manager = proxy(bus, RESOLVED, "/org/freedesktop/resolve1", "org.freedesktop.resolve1.Manager").await?;
    let link: OwnedObjectPath = manager.call("GetLink", &(index as i32,)).await?;
    let link = proxy(bus, RESOLVED, link.as_str(), "org.freedesktop.resolve1.Link").await?;
    // Family, address, port, name; before systemd 246 only the first two.
    let list: Vec<(i32, Vec<u8>, u16, String)> = match link.get_property("DNSEx").await {
        Ok(list) => list,
        Err(_) => {
            let short: Vec<(i32, Vec<u8>)> = link.get_property("DNS").await?;
            short.into_iter().map(|(family, ip)| (family, ip, 0, String::new())).collect()
        }
    };
    let servers = list.iter().filter_map(|(_, ip, port, _)| server(ip_of(ip)?, *port, index));
    Ok(servers.collect())
}

const NETWORK_MANAGER: &str = "org.freedesktop.NetworkManager";

/// NetworkManager keeps the servers with each connection. A VPN's is found by its address: its
/// devices are the ones it runs over, not its tunnel.
async fn of_network_manager(bus: &Connection, index: u32, addresses: &[IpAddr]) -> zbus::Result<About> {
    type Rows = Vec<HashMap<String, OwnedValue>>;
    let address_of = |row: &HashMap<String, OwnedValue>| -> Option<IpAddr> {
        row.get("address")?.downcast_ref::<&str>().ok()?.parse().ok()
    };
    let manager = proxy(bus, NETWORK_MANAGER, "/org/freedesktop/NetworkManager", NETWORK_MANAGER).await?;
    let active: Vec<OwnedObjectPath> = manager.get_property("ActiveConnections").await?;
    let mut out = About::default();
    for path in active {
        let connection = proxy(
            bus,
            NETWORK_MANAGER,
            path.as_str(),
            "org.freedesktop.NetworkManager.Connection.Active",
        )
        .await?;
        for (property, interface) in [
            ("Ip4Config", "org.freedesktop.NetworkManager.IP4Config"),
            ("Ip6Config", "org.freedesktop.NetworkManager.IP6Config"),
        ] {
            // It may have ended since it was listed; without this family its path is "/".
            let Ok(config) = connection.get_property::<OwnedObjectPath>(property).await else {
                continue;
            };
            if config.as_str() == "/" {
                continue;
            }
            let config = proxy(bus, NETWORK_MANAGER, config.as_str(), interface).await?;
            let own: Rows = config.get_property("AddressData").await.unwrap_or_default();
            // Of link-local addresses other adapters may have the same.
            let here = |ip: IpAddr| {
                addresses.contains(&ip) && !matches!(ip, IpAddr::V6(v6) if v6.is_unicast_link_local())
            };
            if !own.iter().filter_map(address_of).any(here) {
                continue;
            }
            if out.connection.is_none() {
                out.connection = connection.get_property("Id").await.ok();
            }
            if property == "Ip4Config" {
                let rows: Rows = config.get_property("NameserverData").await?;
                out.servers.extend(rows.iter().filter_map(address_of).filter_map(|ip| server(ip, 53, index)));
            } else {
                let rows: Vec<Vec<u8>> = config.get_property("Nameservers").await?;
                out.servers.extend(rows.iter().filter_map(|ip| server(ip_of(ip)?, 53, index)));
            }
        }
    }
    Ok(out)
}

/// The servers of `/etc/resolv.conf` that the system reaches through this adapter. With
/// systemd-resolved the file names only itself; the real ones stand in another.
fn of_the_file(index: u32, addresses: &[IpAddr]) -> Vec<SocketAddr> {
    ["/etc/resolv.conf", "/run/systemd/resolve/resolv.conf"]
        .into_iter()
        .filter_map(|file| std::fs::read_to_string(file).ok())
        .map(|text| parse_resolv_conf(&text, index))
        .find(|servers| !servers.is_empty())
        .unwrap_or_default()
        .into_iter()
        .filter(|server| leads_to(*server, addresses))
        .collect()
}

/// Whether the system would ask this server from one of these addresses. Connecting a UDP socket
/// sends nothing.
fn leads_to(server: SocketAddr, addresses: &[IpAddr]) -> bool {
    let any: IpAddr = match server {
        SocketAddr::V4(_) => std::net::Ipv4Addr::UNSPECIFIED.into(),
        SocketAddr::V6(_) => Ipv6Addr::UNSPECIFIED.into(),
    };
    UdpSocket::bind((any, 0))
        .and_then(|s| s.connect(server).and_then(|()| s.local_addr()))
        .is_ok_and(|local| addresses.contains(&local.ip()))
}

/// The servers a program could ask through adapter `index`, as `resolv.conf(5)` writes them. A
/// link-local one names its adapter after a `%`, by name or by number, and is of no use to others.
fn parse_resolv_conf(text: &str, index: u32) -> Vec<SocketAddr> {
    let number = |zone: &str| {
        zone.parse().ok().or_else(|| {
            let name = std::ffi::CString::new(zone).ok()?;
            // SAFETY: `name` is a valid NUL-terminated C string. 0: no such adapter.
            Some(unsafe { libc::if_nametoindex(name.as_ptr()) })
        })
    };
    text.lines()
        .filter_map(|line| {
            let line = line.split(['#', ';']).next()?;
            let rest = line.trim().strip_prefix("nameserver")?;
            let (ip, zone) = match rest.split_whitespace().next()?.split_once('%') {
                Some((ip, zone)) => (ip, Some(zone)),
                None => (rest.split_whitespace().next()?, None),
            };
            let ip: IpAddr = ip.parse().ok()?;
            let link_local = matches!(ip, IpAddr::V6(v6) if v6.is_unicast_link_local());
            if link_local && zone.and_then(number) != Some(index) {
                return None;
            }
            server(ip, 53, index)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;
    use std::sync::{Arc, atomic::{AtomicUsize, Ordering}};
    use tokio::net::UnixStream;
    use zbus::zvariant::{ObjectPath, Value};

    #[test]
    fn the_file_gives_no_server_of_this_computer_and_keeps_the_adapter_of_a_link_local_one() {
        // SAFETY: a literal C string.
        let lo = unsafe { libc::if_nametoindex(c"lo".as_ptr()) };
        let text = "\
# comment
nameserver 127.0.0.53
nameserver ::1
nameserver 1.1.1.1
nameserver 2606:4700:4700::1111 # inline
nameserver fe80::1%lo
nameserver fe80::2%7
nameserver fe80::3
search example.local
options edns0
";
        let everybody = ["1.1.1.1:53".parse().unwrap(), "[2606:4700:4700::1111]:53".parse().unwrap()];
        let link = |last, scope| {
            SocketAddr::from(SocketAddrV6::new(Ipv6Addr::new(0xfe80, 0, 0, 0, 0, 0, 0, last), 53, 0, scope))
        };
        assert_eq!(parse_resolv_conf(text, 99), everybody);
        assert_eq!(parse_resolv_conf(text, 7), [everybody[0], everybody[1], link(2, 7)]);
        assert_eq!(parse_resolv_conf(text, lo), [everybody[0], everybody[1], link(1, lo)]);
    }

    #[test]
    fn a_server_another_adapter_leads_to_is_not_taken() {
        let here = "127.0.0.9:53".parse().unwrap();
        assert!(leads_to(here, &[Ipv4Addr::LOCALHOST.into()]));
        assert!(!leads_to(here, &[Ipv4Addr::new(10, 2, 0, 2).into()]));
    }

    /// Two ends of a wire, one of them with the services a test wants, without a bus between them.
    async fn talk_to(serve: impl FnOnce(Builder<'_>) -> Builder<'_>) -> (Connection, Connection) {
        let (ours, theirs) = UnixStream::pair().unwrap();
        let guid = zbus::Guid::generate();
        let service = serve(Builder::unix_stream(theirs).server(guid).unwrap().p2p());
        let client = Builder::unix_stream(ours).p2p();
        tokio::try_join!(client.build(), service.build()).unwrap()
    }

    struct Resolved;
    #[zbus::interface(name = "org.freedesktop.resolve1.Manager")]
    impl Resolved {
        fn get_link(&self, index: i32) -> zbus::fdo::Result<OwnedObjectPath> {
            match index {
                7 => Ok(ObjectPath::from_static_str_unchecked("/org/freedesktop/resolve1/link/_37").into()),
                8 => Ok(ObjectPath::from_static_str_unchecked("/org/freedesktop/resolve1/link/_38").into()),
                _ => Err(zbus::fdo::Error::Failed("no such link".to_owned())),
            }
        }
    }
    struct Link;
    #[zbus::interface(name = "org.freedesktop.resolve1.Link")]
    impl Link {
        #[zbus(property, name = "DNSEx")]
        fn dns_ex(&self) -> Vec<(i32, Vec<u8>, u16, String)> {
            let v6 = "fe80::1".parse::<Ipv6Addr>().unwrap().octets().to_vec();
            vec![
                (2, vec![10, 2, 0, 1], 0, String::new()),
                (2, vec![10, 2, 0, 3], 5353, "dns.example".to_owned()),
                (2, vec![127, 0, 0, 1], 0, String::new()),
                (10, v6, 0, String::new()),
            ]
        }
    }
    struct OldLink;
    #[zbus::interface(name = "org.freedesktop.resolve1.Link")]
    impl OldLink {
        #[zbus(property, name = "DNS")]
        fn dns(&self) -> Vec<(i32, Vec<u8>)> {
            vec![(2, vec![192, 168, 1, 1])]
        }
    }

    #[tokio::test]
    async fn systemd_resolved_says_the_servers_of_one_link() {
        let (bus, _service) = talk_to(|b| {
            b.serve_at("/org/freedesktop/resolve1", Resolved)
                .unwrap()
                .serve_at("/org/freedesktop/resolve1/link/_37", Link)
                .unwrap()
                .serve_at("/org/freedesktop/resolve1/link/_38", OldLink)
                .unwrap()
        })
        .await;
        let link_local = SocketAddrV6::new("fe80::1".parse().unwrap(), 53, 0, 7);
        assert_eq!(
            of_resolved(&bus, 7).await.unwrap(),
            ["10.2.0.1:53".parse().unwrap(), "10.2.0.3:5353".parse().unwrap(), link_local.into()]
        );
        assert_eq!(of_resolved(&bus, 8).await.unwrap(), ["192.168.1.1:53".parse().unwrap()]);
        assert!(of_resolved(&bus, 9).await.is_err());
    }

    struct Manager;
    #[zbus::interface(name = "org.freedesktop.NetworkManager")]
    impl Manager {
        #[zbus(property)]
        fn active_connections(&self) -> Vec<OwnedObjectPath> {
            ["/active/1", "/active/2", "/active/gone"]
                .map(|p| ObjectPath::from_static_str_unchecked(p).into())
                .to_vec()
        }
    }
    struct Active(&'static str, &'static str, &'static str);
    #[zbus::interface(name = "org.freedesktop.NetworkManager.Connection.Active")]
    impl Active {
        #[zbus(property)]
        fn id(&self) -> String {
            self.2.to_owned()
        }
        #[zbus(property)]
        fn ip4_config(&self) -> OwnedObjectPath {
            ObjectPath::from_static_str_unchecked(self.0).into()
        }
        #[zbus(property)]
        fn ip6_config(&self) -> OwnedObjectPath {
            ObjectPath::from_static_str_unchecked(self.1).into()
        }
    }
    fn rows(ip: &str) -> Vec<HashMap<String, OwnedValue>> {
        let value = Value::from(ip.to_owned()).try_into().unwrap();
        vec![HashMap::from([("address".to_owned(), value)])]
    }
    struct Ip4(&'static str, &'static str);
    #[zbus::interface(name = "org.freedesktop.NetworkManager.IP4Config")]
    impl Ip4 {
        #[zbus(property)]
        fn address_data(&self) -> Vec<HashMap<String, OwnedValue>> {
            rows(self.0)
        }
        #[zbus(property)]
        fn nameserver_data(&self) -> Vec<HashMap<String, OwnedValue>> {
            rows(self.1)
        }
    }
    struct Ip6;
    #[zbus::interface(name = "org.freedesktop.NetworkManager.IP6Config")]
    impl Ip6 {
        #[zbus(property)]
        fn address_data(&self) -> Vec<HashMap<String, OwnedValue>> {
            rows("fd00::2")
        }
        #[zbus(property)]
        fn nameservers(&self) -> Vec<Vec<u8>> {
            vec!["fd00::1".parse::<Ipv6Addr>().unwrap().octets().to_vec()]
        }
    }

    /// The Wi-Fi's router is no server of the VPN's, whose own one is.
    #[tokio::test]
    async fn network_manager_says_the_servers_of_the_connection_with_this_address() {
        let (bus, _service) = talk_to(|b| {
            b.serve_at("/org/freedesktop/NetworkManager", Manager)
                .unwrap()
                .serve_at("/active/1", Active("/ip4/1", "/", "Home Wi-Fi"))
                .unwrap()
                .serve_at("/active/2", Active("/ip4/2", "/ip6/2", "Work"))
                .unwrap()
                .serve_at("/ip4/1", Ip4("192.168.1.5", "192.168.1.1"))
                .unwrap()
                .serve_at("/ip4/2", Ip4("10.2.0.2", "10.2.0.1"))
                .unwrap()
                .serve_at("/ip6/2", Ip6)
                .unwrap()
        })
        .await;
        let of = async |ips: &[&str]| {
            let ips: Vec<IpAddr> = ips.iter().map(|ip| ip.parse().unwrap()).collect();
            of_network_manager(&bus, 7, &ips).await.unwrap()
        };
        let about = |servers: &[&str], connection: &str| About {
            servers: servers.iter().map(|s| s.parse().unwrap()).collect(),
            connection: Some(connection.to_owned()),
        };
        assert_eq!(of(&["192.168.1.5"]).await, about(&["192.168.1.1:53"], "Home Wi-Fi"));
        assert_eq!(of(&["10.2.0.2", "fd00::2"]).await, about(&["10.2.0.1:53", "[fd00::1]:53"], "Work"));
        assert_eq!(of(&["172.17.0.1"]).await, About::default());
    }

    fn until(what: &str, mut done: impl FnMut() -> bool) {
        let end = Instant::now() + 3 * LIMIT;
        while !done() {
            assert!(Instant::now() < end, "{what}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// A D-Bus that takes the connection and never greets: the question ends at its limit.
    #[test]
    fn a_silent_bus_holds_nobody() {
        let path = std::env::temp_dir().join(format!("bt-silent-bus-{}", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let bus = std::os::unix::net::UnixListener::bind(&path).unwrap();
        let address = format!("unix:path={}", path.display());
        let begun = Instant::now();
        let found = answer(Builder::address(address.as_str()), 7, &[]);
        assert!(found.is_err());
        let took = begun.elapsed();
        assert!(took >= LIMIT && took < LIMIT + Duration::from_secs(1), "{took:?}");
        // The program hung up: nothing of it goes on.
        use std::io::Read as _;
        let (mut asked, _) = bus.accept().unwrap();
        asked.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
        asked.read_to_end(&mut Vec::new()).unwrap();
        std::fs::remove_file(path).unwrap();
    }

    /// However often it is asked: one question at a time, nobody waits for it, and its failure is
    /// remembered.
    #[test]
    fn one_question_at_a_time_and_its_failure_holds_for_a_while() {
        static BOOK: Book = Mutex::new(BTreeMap::new());
        let asked = Arc::new(AtomicUsize::new(0));
        let here = [IpAddr::from([10, 2, 0, 2])];
        let look = |addresses: &[IpAddr]| {
            let asked = asked.clone();
            about_of(&BOOK, 7, addresses, move |_, _| {
                asked.fetch_add(1, Ordering::SeqCst);
                std::thread::sleep(Duration::from_millis(200));
                Err(zbus::Error::Failure("silent".to_owned()))
            })
        };
        let begun = Instant::now();
        for _ in 0..100 {
            assert_eq!(look(&here), None);
        }
        assert!(begun.elapsed() < Duration::from_millis(150), "a caller waited");
        until("the question ends", || look(&here).is_some());
        for _ in 0..100 {
            assert!(look(&here).is_some());
        }
        assert_eq!(asked.load(Ordering::SeqCst), 1);

        // The adapter has another address: what is known is of the old one.
        let moved = [IpAddr::from([10, 9, 0, 2])];
        assert_eq!(look(&moved), None);
        assert_eq!(look(&here), None, "and back, while the question about the other is under way");
        until("the next question ends", || look(&here).is_some());
        assert_eq!(asked.load(Ordering::SeqCst), 3);
    }
}
