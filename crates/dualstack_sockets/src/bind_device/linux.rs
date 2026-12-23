//! The network adapters of Linux: `getifaddrs` for addresses and flags, netlink for what kind of
//! interface each one is, `/proc/net` for the state of IPv6 addresses and for IPv4 gateways.
//! Their DNS servers are asked for apart (`dns`): a listing is made every second.

use std::{
    collections::{BTreeMap, HashMap},
    ffi::CStr,
    io::{self, Read as _},
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, UdpSocket},
    num::NonZeroU32,
    path::Path,
};

use super::adapter::AdapterSummary;
use crate::Error;

#[path = "linux_dns.rs"]
pub(super) mod dns;

/// What `getifaddrs` says about one interface.
#[derive(Default)]
struct Interface {
    index: u32,
    flags: u32,
    ipv4: Vec<Ipv4Addr>,
    ipv6: Vec<Ipv6Addr>,
}

fn interfaces() -> io::Result<BTreeMap<String, Interface>> {
    let mut list: *mut libc::ifaddrs = std::ptr::null_mut();
    // SAFETY: `list` is writable; it is freed below with `freeifaddrs`.
    if unsafe { libc::getifaddrs(&mut list) } != 0 {
        return Err(io::Error::last_os_error());
    }
    let mut out: BTreeMap<String, Interface> = BTreeMap::new();
    let mut cur = list;
    while !cur.is_null() {
        // SAFETY: `cur` is a valid node returned by `getifaddrs`, alive until `freeifaddrs`.
        let entry = unsafe { &*cur };
        cur = entry.ifa_next;
        if entry.ifa_name.is_null() {
            continue;
        }
        // SAFETY: `ifa_name` is a NUL-terminated interface name owned by `list`.
        let c_name = unsafe { CStr::from_ptr(entry.ifa_name) };
        let name = c_name.to_string_lossy().into_owned();
        let one = out.entry(name).or_default();
        one.flags |= entry.ifa_flags;
        if one.index == 0 {
            // SAFETY: `c_name` is a valid NUL-terminated C string.
            one.index = unsafe { libc::if_nametoindex(c_name.as_ptr()) };
        }
        let address = entry.ifa_addr;
        if address.is_null() {
            continue;
        }
        // SAFETY: `ifa_addr` points to a `sockaddr` whose layout matches `sa_family`.
        unsafe {
            match i32::from((*address).sa_family) {
                libc::AF_INET => {
                    let sin = &*address.cast::<libc::sockaddr_in>();
                    one.ipv4
                        .push(Ipv4Addr::from(sin.sin_addr.s_addr.to_ne_bytes()));
                }
                libc::AF_INET6 => {
                    let sin6 = &*address.cast::<libc::sockaddr_in6>();
                    one.ipv6.push(Ipv6Addr::from(sin6.sin6_addr.s6_addr));
                }
                _ => {}
            }
        }
    }
    // SAFETY: `list` was allocated by `getifaddrs` and is freed once.
    unsafe { libc::freeifaddrs(list) };
    Ok(out)
}

/// Asks the kernel over netlink and hands on each message of its answer without the header. One
/// message is the whole answer, unless `dump` asks for all there is.
fn netlink(kind: u16, dump: bool, body: &[u8], mut each: impl FnMut(&[u8])) -> io::Result<()> {
    const HEADER: usize = 16; // struct nlmsghdr
    let mut sock = socket2::Socket::new(
        libc::AF_NETLINK.into(),
        socket2::Type::RAW,
        Some(libc::NETLINK_ROUTE.into()),
    )?;
    sock.set_read_timeout(Some(std::time::Duration::from_secs(1)))?;
    let flags = libc::NLM_F_REQUEST | if dump { libc::NLM_F_DUMP } else { 0 };
    let mut request = Vec::with_capacity(HEADER + body.len());
    request.extend(((HEADER + body.len()) as u32).to_ne_bytes());
    request.extend(kind.to_ne_bytes());
    request.extend((flags as u16).to_ne_bytes());
    request.resize(HEADER, 0);
    request.extend(body);
    sock.send(&request)?;

    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = sock.read(&mut buf)?;
        let mut rest = &buf[..n];
        while let (Some(len), Some(what)) = (word(rest, 0), half(rest, 4)) {
            let Some(message) = rest.get(..len as usize).filter(|m| m.len() >= HEADER) else {
                return Err(io::ErrorKind::InvalidData.into());
            };
            match i32::from(what) {
                libc::NLMSG_DONE => return Ok(()),
                // struct nlmsgerr: the error, below zero.
                libc::NLMSG_ERROR => {
                    let code = word(message, HEADER).map_or(0, |e| (e as i32).wrapping_neg());
                    return Err(io::Error::from_raw_os_error(code));
                }
                _ => each(&message[HEADER..]),
            }
            if !dump {
                return Ok(());
            }
            rest = rest.get(message.len().next_multiple_of(4)..).unwrap_or_default();
        }
        if n == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
    }
}

fn word(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_ne_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

fn half(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_ne_bytes(b.get(at..at + 2)?.try_into().ok()?))
}

/// The value of attribute `wanted` in a run of attributes.
fn attribute(mut b: &[u8], wanted: u16) -> Option<&[u8]> {
    loop {
        let (len, kind) = (usize::from(half(b, 0)?), half(b, 2)?);
        let value = b.get(4..len)?;
        if kind & 0x3fff == wanted {
            return Some(value);
        }
        b = b.get(len.next_multiple_of(4)..)?;
    }
}

/// The kernel's own word for each interface that is not a device ("wireguard", "tun", "bridge",
/// "veth"), by its index.
fn kinds() -> io::Result<HashMap<u32, String>> {
    const LINK: usize = 16; // struct ifinfomsg, its index at 4
    const IFLA_LINKINFO: u16 = 18;
    const IFLA_INFO_KIND: u16 = 1;
    let mut out = HashMap::new();
    netlink(libc::RTM_GETLINK, true, &[0; LINK], |link| {
        let kind = link
            .get(LINK..)
            .and_then(|attributes| attribute(attributes, IFLA_LINKINFO))
            .and_then(|info| attribute(info, IFLA_INFO_KIND));
        if let (Some(index), Some(kind)) = (word(link, 4), kind) {
            let kind = String::from_utf8_lossy(kind);
            out.insert(index, kind.trim_end_matches('\0').to_owned());
        }
    })?;
    Ok(out)
}

/// The index of the interface that a packet from this address of ours takes to the Internet when no
/// socket ties it to one: a refusal the kernel sends by itself. None: it goes nowhere.
pub fn route_from(source: IpAddr) -> io::Result<Option<u32>> {
    const RTA_DST: u16 = 1;
    const RTA_SRC: u16 = 2;
    const RTA_OIF: u16 = 4;
    const ROUTE: usize = 12; // struct rtmsg: family, dst_len, src_len, tos, table, protocol, scope, type, flags
    const RTN_UNICAST: u8 = 1;
    let (family, from, to) = match source {
        IpAddr::V4(ip) => (libc::AF_INET, ip.octets().to_vec(), vec![1, 1, 1, 1]),
        IpAddr::V6(ip) => {
            let to = Ipv6Addr::new(0x2606, 0x4700, 0x4700, 0, 0, 0, 0, 0x1111);
            (libc::AF_INET6, ip.octets().to_vec(), to.octets().to_vec())
        }
    };
    let bits = (from.len() * 8) as u8;
    let mut body = vec![family as u8, bits, bits, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    for (kind, address) in [(RTA_DST, to), (RTA_SRC, from)] {
        body.extend(((4 + address.len()) as u16).to_ne_bytes());
        body.extend(kind.to_ne_bytes());
        body.extend(address);
    }
    let mut out = None;
    let asked = netlink(libc::RTM_GETROUTE, false, &body, |route| {
        if route.get(7) == Some(&RTN_UNICAST) {
            out = route
                .get(ROUTE..)
                .and_then(|attributes| word(attribute(attributes, RTA_OIF)?, 0));
        }
    });
    match asked.map_err(|e| (e.raw_os_error(), e)) {
        Ok(()) => Ok(out),
        // No route, or a rule that forbids the way.
        Err((Some(libc::ENETUNREACH | libc::EHOSTUNREACH | libc::EACCES | libc::EINVAL), _)) => Ok(None),
        Err((_, e)) => Err(e),
    }
}

/// What a list says about the adapter `name`, and whether it is another program's own business.
/// `kind` is the kernel's word for it, `net` is `/sys/class/net`.
fn describe(net: &Path, name: &str, kind: Option<&str>, loopback: bool) -> (String, bool) {
    let dir = net.join(name);
    let text = |file: &str| std::fs::read_to_string(dir.join(file)).unwrap_or_default();
    // ARPHRD_NONE: packets without a link layer, which only tunnels have.
    let bare = || text("type").trim() == "65534";
    let said = |s: &str| s.to_owned();
    let what = match kind {
        Some("wireguard") => said("WireGuard tunnel"),
        Some("amneziawg") => said("AmneziaWG tunnel"),
        Some("ovpn" | "ovpn-dco" | "ovpn-dco-v2") => said("OpenVPN tunnel"),
        // IFF_TAP: such a one carries whole Ethernet frames.
        Some("tun") => {
            let flags = u32::from_str_radix(text("tun_flags").trim().trim_start_matches("0x"), 16);
            said(if flags.is_ok_and(|f| f & 2 != 0) { "Tunnel (TAP)" } else { "Tunnel (TUN)" })
        }
        Some(k @ ("ipip" | "sit" | "gre" | "gretap" | "ip6tnl" | "ip6gre" | "vti" | "vti6" | "xfrm")) => {
            format!("Tunnel ({k})")
        }
        Some("ppp") => said("PPP connection"),
        Some("bridge") => {
            // The computer's own network can stand on a bridge too (virtual machines): that one
            // has a real card in it.
            let real = std::fs::read_dir(dir.join("brif")).is_ok_and(|members| {
                members
                    .flatten()
                    .any(|m| net.join(m.file_name()).join("device").exists())
            });
            return (said("Network bridge"), !real);
        }
        Some(k @ ("dummy" | "ifb")) => return (format!("Virtual adapter ({k})"), true),
        Some("bond" | "team") => said("Bonded adapters"),
        Some("vlan") => said("VLAN"),
        Some(k) => format!("Virtual adapter ({k})"),
        None if loopback => said("Loopback"),
        None if bare() => said("Tunnel"),
        None => {
            let uevent = text("uevent");
            let device = uevent.lines().find_map(|l| l.strip_prefix("DEVTYPE="));
            let what = match device {
                _ if dir.join("phy80211").exists() || dir.join("wireless").exists() => "Wi-Fi",
                Some("wlan") => "Wi-Fi",
                Some("wwan") => "Mobile broadband",
                Some("bluetooth") => "Bluetooth",
                _ => "Ethernet",
            };
            let driver = std::fs::read_link(dir.join("device/driver")).ok();
            match driver.as_deref().and_then(Path::file_name) {
                Some(driver) => format!("{what} ({})", driver.to_string_lossy()),
                None => said(what),
            }
        }
    };
    (what, false)
}

/// Whether `describe` said so of a tunnel.
pub fn is_tunnel(description: &str) -> bool {
    description.contains("tunnel") || description.starts_with("Tunnel") || description == "PPP connection"
}

/// The state of every IPv6 address: `/proc/net/if_inet6`, "address index prefix scope flags name",
/// all in hexadecimal.
fn ipv6_flags(table: &str) -> HashMap<(u32, Ipv6Addr), u8> {
    table
        .lines()
        .filter_map(|line| {
            let mut cols = line.split_whitespace();
            let ip = u128::from_str_radix(cols.next()?, 16).ok()?;
            let index = u32::from_str_radix(cols.next()?, 16).ok()?;
            let flags = u8::from_str_radix(cols.nth(2)?, 16).ok()?;
            Some(((index, ip.into()), flags))
        })
        .collect()
}

/// The addresses new connections may start from, the best first. Not one that is still checked, was
/// refused, or is on its way out; a temporary one, which is another tomorrow, only when there is
/// nothing else. An address `flags` does not know is taken: binding to it says the rest.
fn usable_ipv6(index: u32, all: &[Ipv6Addr], flags: &HashMap<(u32, Ipv6Addr), u8>) -> Vec<Ipv6Addr> {
    const TEMPORARY: u8 = 0x01;
    const OPTIMISTIC: u8 = 0x04;
    const DAD_FAILED: u8 = 0x08;
    const DEPRECATED: u8 = 0x20;
    const TENTATIVE: u8 = 0x40;
    let of = |ip: &Ipv6Addr| flags.get(&(index, *ip)).copied().unwrap_or(0);
    let mut out: Vec<Ipv6Addr> = all
        .iter()
        .copied()
        .filter(|ip| !ip.is_unspecified() && !ip.is_unicast_link_local())
        .filter(|ip| of(ip) & (DAD_FAILED | DEPRECATED) == 0)
        .filter(|ip| of(ip) & (TENTATIVE | OPTIMISTIC) != TENTATIVE)
        .collect();
    out.sort_by_key(|ip| of(ip) & TEMPORARY);
    out
}

/// Lists all network adapters with their unicast addresses, as they are at this moment. An answer
/// kept for later would let Air go on after its VPN has gone, and miss one that has just come; asking
/// takes about a tenth of a millisecond.
pub fn list_adapters() -> crate::Result<Vec<AdapterSummary>> {
    let found =
        interfaces().map_err(|e| Error::ListAdapters(e.raw_os_error().unwrap_or(0) as u32))?;
    // Without either of them an adapter has less to say about itself, and is there all the same.
    let kinds = kinds().unwrap_or_default();
    let flags = ipv6_flags(&std::fs::read_to_string("/proc/net/if_inet6").unwrap_or_default());
    let running = (libc::IFF_UP | libc::IFF_RUNNING) as u32;
    let mut out = Vec::with_capacity(found.len());
    for (system_name, i) in found {
        let mut ipv4 = i.ipv4.clone();
        ipv4.retain(|ip| !ip.is_unspecified());
        // Prefer a configured address to a self-assigned link-local address.
        ipv4.sort_by_key(Ipv4Addr::is_link_local);
        let ipv6 = usable_ipv6(i.index, &i.ipv6, &flags);
        let (description, internal) = describe(
            Path::new("/sys/class/net"),
            &system_name,
            kinds.get(&i.index).map(String::as_str),
            i.flags & libc::IFF_LOOPBACK as u32 != 0,
        );
        let all_addresses = i
            .ipv4
            .into_iter()
            .map(IpAddr::V4)
            .chain(i.ipv6.into_iter().map(IpAddr::V6))
            .collect();
        out.push(AdapterSummary {
            name: system_name.clone(),
            description,
            internal,
            guid: system_name,
            ipv4_metric: 0,
            index: i.index,
            up: i.flags & running == running,
            ipv4,
            ipv6,
            all_addresses,
            ipv6_index: i.index,
        });
    }
    Ok(out)
}

/// The interface that traffic to the Internet takes now. Asked of the kernel, not read from the
/// table: VPN programs often leave the default route alone and put narrower ones over it.
/// Connecting a UDP socket sends nothing.
pub fn ipv4_default_route(adapters: &[AdapterSummary]) -> crate::Result<Option<u32>> {
    let local = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))
        .and_then(|s| s.connect((Ipv4Addr::new(1, 1, 1, 1), 53)).and_then(|()| s.local_addr()));
    let Ok(SocketAddr::V4(local)) = local else {
        return Ok(None); // no route: the computer is offline
    };
    Ok(adapters
        .iter()
        .find(|a| a.up && a.ipv4.contains(local.ip()))
        .map(|a| a.index))
}

/// Parses `/proc/net/route` for the lowest-metric default IPv4 gateway on `iface`.
fn parse_default_gateway(table: &str, iface: &str) -> Option<Ipv4Addr> {
    const RTF_UP: u32 = 0x0001;
    const RTF_GATEWAY: u32 = 0x0002;
    table
        .lines()
        .skip(1)
        .filter_map(|line| {
            let mut cols = line.split_whitespace();
            let name = cols.next()?;
            let dest = cols.next()?;
            let gw = cols.next()?;
            let flags = u32::from_str_radix(cols.next()?, 16).ok()?;
            let _refcnt = cols.next()?;
            let _use = cols.next()?;
            let metric: u32 = cols.next()?.parse().ok()?;
            if name != iface || dest != "00000000" || (flags & (RTF_UP | RTF_GATEWAY)) != (RTF_UP | RTF_GATEWAY) {
                return None;
            }
            let raw = u32::from_str_radix(gw, 16).ok()?;
            let ip = Ipv4Addr::from(raw.to_ne_bytes());
            (!ip.is_unspecified()).then_some((metric, ip))
        })
        .min_by_key(|(metric, _)| *metric)
        .map(|(_, ip)| ip)
}

/// The IPv4 router of adapter `index`, or (None) of the one `ipv4_default_route` picks.
/// Returns (adapter index, gateway).
pub fn ipv4_default_gateway(
    adapters: &[AdapterSummary],
    index: Option<u32>,
) -> crate::Result<Option<(u32, Ipv4Addr)>> {
    let index = match index {
        Some(i) => Some(i),
        None => ipv4_default_route(adapters)?,
    };
    let Some(adapter) = adapters.iter().find(|a| Some(a.index) == index) else {
        return Ok(None);
    };
    let Ok(table) = std::fs::read_to_string("/proc/net/route") else {
        return Ok(None);
    };
    Ok(parse_default_gateway(&table, &adapter.guid).map(|gw| (adapter.index, gw)))
}

/// Pins the socket to the interface: it neither sends nor receives through another one. By its
/// index, which no other interface gets later, unlike its name.
pub fn pin(sref: &socket2::Socket, index: NonZeroU32, _is_v6: bool) -> io::Result<()> {
    use std::os::fd::AsRawFd as _;
    let value = index.get() as libc::c_int;
    // SAFETY: the option takes an int, which lives through the call.
    let set = unsafe {
        libc::setsockopt(
            sref.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_BINDTOIFINDEX,
            (&raw const value).cast(),
            size_of::<libc::c_int>() as libc::socklen_t,
        )
    };
    if set == 0 {
        return Ok(());
    }
    let error = io::Error::last_os_error();
    match error.raw_os_error() {
        // Linux before 5.0 has only the name.
        Some(libc::ENOPROTOOPT) => pin_by_name(sref, index),
        // Refused too: the socket is of no use. Bound to the adapter's address alone it would go
        // whichever way the routes say, with the VPN's address on it.
        _ => Err(error),
    }
}

fn pin_by_name(sref: &socket2::Socket, index: NonZeroU32) -> io::Result<()> {
    let mut buf = [0 as libc::c_char; libc::IFNAMSIZ];
    // SAFETY: `buf` has length `IFNAMSIZ` as required by `if_indextoname`.
    let ptr = unsafe { libc::if_indextoname(index.get(), buf.as_mut_ptr()) };
    if ptr.is_null() {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `if_indextoname` NUL-terminates `buf` on success.
    let name = unsafe { CStr::from_ptr(buf.as_ptr()) };
    sref.bind_device(Some(name.to_bytes_with_nul()))
}

pub fn pinned_index(sref: &socket2::Socket, _is_v6: bool) -> io::Result<u32> {
    let Some(name) = sref.device()? else {
        return Ok(0);
    };
    let c_name = std::ffi::CString::new(name)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "interface name contains NUL"))?;
    // SAFETY: `c_name` is a valid NUL-terminated C string.
    Ok(unsafe { libc::if_nametoindex(c_name.as_ptr()) })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An address of yesterday, one still checked and one refused start no connection; a temporary
    /// one comes after the lasting one.
    #[test]
    fn only_lasting_ipv6_addresses_are_picked() {
        let table = "\
20010db8000000000000000000000001 02 40 00 a0     eth0
20010db8000000000000000000000002 02 40 00 01     eth0
20010db8000000000000000000000003 02 40 00 80     eth0
20010db8000000000000000000000004 02 40 00 c0     eth0
20010db8000000000000000000000005 02 40 00 88     eth0
20010db8000000000000000000000006 02 40 00 44     eth0
20010db8000000000000000000000003 03 40 00 21     wlan0
fe800000000000000000000000000001 02 40 20 80     eth0
";
        let flags = ipv6_flags(table);
        assert_eq!(flags.len(), 8);
        let ip = |last| Ipv6Addr::new(0x2001, 0xdb8, 0, 0, 0, 0, 0, last);
        let all: Vec<_> = (1..=6).map(ip).chain(["fe80::1".parse().unwrap()]).collect();
        assert_eq!(usable_ipv6(2, &all, &flags), [ip(3), ip(6), ip(2)]);
        assert!(usable_ipv6(3, &[ip(3)], &flags).is_empty(), "the same address elsewhere is another");
        assert_eq!(usable_ipv6(9, &[ip(3)], &flags), [ip(3)], "nothing known about it");
    }

    /// What the list says about an adapter comes from its kind, whatever its name.
    #[test]
    fn adapters_are_described_by_their_kind() {
        let net = std::env::temp_dir().join(format!("bt-sysfs-{}", std::process::id()));
        let put = |file: &str, text: &str| {
            let path = net.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        put("home/type", "65534\n");
        put("tap0/tun_flags", "0x1002\n");
        put("office/tun_flags", "0x1001\n");
        put("wlp3s0/uevent", "DEVTYPE=wlan\nINTERFACE=wlp3s0\n");
        put("enp4s0/device/vendor", "0x10ec\n");
        std::os::unix::fs::symlink("../../../bus/pci/drivers/r8169", net.join("enp4s0/device/driver")).unwrap();
        put("docker0/brif/veth1/state", "3\n");
        put("br0/brif/enp4s0/state", "3\n");
        let say = |name, kind| describe(&net, name, kind, false);
        let of = |text: &str, internal| (text.to_owned(), internal);
        assert_eq!(say("proton0", Some("wireguard")), of("WireGuard tunnel", false));
        assert_eq!(say("tap0", Some("tun")), of("Tunnel (TAP)", false));
        assert_eq!(say("office", Some("tun")), of("Tunnel (TUN)", false));
        assert_eq!(say("home", None), of("Tunnel", false));
        assert_eq!(say("wlp3s0", None), of("Wi-Fi", false));
        assert_eq!(say("enp4s0", None), of("Ethernet (r8169)", false));
        assert_eq!(say("docker0", Some("bridge")), of("Network bridge", true));
        assert_eq!(say("br0", Some("bridge")), of("Network bridge", false));
        assert_eq!(describe(&net, "lo", None, true), of("Loopback", false));
        let tunnel = |name, kind| is_tunnel(&say(name, kind).0);
        assert!(["wireguard", "amneziawg", "ovpn", "tun", "ipip", "ppp"].iter().all(|k| tunnel("office", Some(k))));
        assert!(tunnel("home", None) && tunnel("tap0", Some("tun")));
        // A container's own network, whatever it is called.
        assert!(!["veth", "macvlan", "ipvlan", "bridge", "vxlan"].iter().any(|k| tunnel("wg0", Some(k))));
        assert!(!tunnel("enp4s0", None) && !tunnel("wlp3s0", None));
        std::fs::remove_dir_all(net).unwrap();
    }

    #[test]
    fn parses_proc_net_route_default_gateway() {
        // 0101A8C0 on little-endian = 192.168.1.1; 0100A8C0 = 192.168.0.1
        let gw_low = u32::from_ne_bytes([192, 168, 1, 1]);
        let gw_high = u32::from_ne_bytes([192, 168, 0, 1]);
        let table = format!(
            "Iface\tDestination\tGateway\tFlags\tRefCnt\tUse\tMetric\tMask\tMTU\tWindow\tIRTT\n\
             wlan0\t00000000\t{gw_high:08X}\t0003\t0\t0\t600\t00000000\t0\t0\t0\n\
             wlan0\t00000000\t{gw_low:08X}\t0003\t0\t0\t100\t00000000\t0\t0\t0\n\
             eth0\t00000000\t{gw_high:08X}\t0003\t0\t0\t50\t00000000\t0\t0\t0\n"
        );
        assert_eq!(
            parse_default_gateway(&table, "wlan0"),
            Some(Ipv4Addr::new(192, 168, 1, 1))
        );
        assert_eq!(parse_default_gateway(&table, "wg0"), None);
    }

    /// The way of a packet from an address of ours, as the kernel would send it. Only the leak test
    /// has more than one way.
    #[test]
    fn the_way_out_of_an_address_is_the_systems() {
        let adapters = list_adapters().unwrap();
        let Some(index) = ipv4_default_route(&adapters).unwrap() else {
            println!("offline, nothing to test");
            return;
        };
        let ip = adapters.iter().find(|a| a.index == index).unwrap().ipv4[0];
        assert_eq!(route_from(ip.into()).unwrap(), Some(index));
        // An address that is not ours sends nothing.
        assert_eq!(route_from(Ipv4Addr::new(192, 0, 2, 77).into()).unwrap(), None);
    }

    #[test]
    fn lists_loopback_adapter() {
        let adapters = list_adapters().expect("list_adapters on Linux");
        let lo = adapters
            .iter()
            .find(|a| a.name == "lo")
            .expect("loopback adapter present");
        assert!(lo.up, "loopback should be up");
        assert!(lo.ipv4.contains(&Ipv4Addr::LOCALHOST));
        assert_eq!(lo.description, "Loopback");
        assert_ne!(lo.index, 0);
        // The kernel answers in the form that is read here.
        kinds().unwrap();
    }
}
