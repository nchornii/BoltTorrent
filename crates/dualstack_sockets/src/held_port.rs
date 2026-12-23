//! BoltTorrent: a port that answers nobody.
//!
//! What arrives at a port nobody has open is refused by the kernel itself, and a refusal belongs to
//! no socket: it goes the way the routes say, not through the adapter it came by. A VPN that is not
//! the computer's way out has its peers refused over the ordinary line, with the tunnel's address
//! in the packet. Windows sends such answers through the adapter that has the address, or, with its
//! firewall on, none; macOS sends them back where the packet came from. So this is for Linux.

use std::net::{IpAddr, SocketAddr};

use socket2::{Domain, Protocol, Socket, Type};

use crate::{BindDevice, Error, Result};

/// Sockets nobody reads: what comes to them is dropped without a word.
#[derive(Debug)]
pub struct HeldPort(Vec<Socket>);

impl HeldPort {
    /// Takes `port` on every address of the adapter, over UDP and TCP, wherever nobody has it open.
    /// Where somebody has, theirs stays.
    pub fn of(device: &BindDevice, port: u16) -> Self {
        let addresses = [device.ipv4().map(IpAddr::V4), device.ipv6().map(IpAddr::V6)];
        let mut held = Vec::new();
        for ip in addresses.into_iter().flatten() {
            let addr = SocketAddr::new(ip, port);
            for ty in [Type::DGRAM, Type::STREAM] {
                match hold(device, addr, ty) {
                    Ok(socket) => held.push(socket),
                    Err(e) => tracing::debug!("{addr} is not held: {e:#}"),
                }
            }
        }
        Self(held)
    }

    /// How many sockets it took.
    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

fn hold(device: &BindDevice, addr: SocketAddr, ty: Type) -> Result<Socket> {
    let tcp = ty == Type::STREAM;
    let protocol = if tcp { Protocol::TCP } else { Protocol::UDP };
    let socket = Socket::new(Domain::for_address(addr), ty, Some(protocol)).map_err(Error::SocketNew)?;
    device.bind_sref(&socket, addr.is_ipv6())?;
    if tcp {
        // As the look for a free port does: connections that are over do not count.
        socket.set_reuse_address(true).map_err(Error::ReuseAddress)?;
    } else {
        // Full at once, and then the kernel drops what comes.
        let _ = socket.set_recv_buffer_size(0);
    }
    socket.bind(&addr.into()).map_err(Error::Bind)?;
    if tcp {
        // One caller waits for ever, the others get no answer.
        socket.listen(0).map_err(Error::Listen)?;
    }
    Ok(socket)
}
