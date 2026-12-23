#[cfg(test)]
mod tests;

mod bind_device;
mod connect;
mod error;
#[cfg(target_os = "linux")]
mod held_port;
mod multicast;
mod traits;
pub use error::{Error, Result};
#[cfg(target_os = "linux")]
pub use held_port::HeldPort;
#[cfg(target_os = "linux")]
pub use bind_device::route_from;

use crate::socket::MaybeDualstackSocket;

pub mod addr;
pub mod socket;

pub type TcpListener = MaybeDualstackSocket<tokio::net::TcpListener>;
pub type UdpSocket = MaybeDualstackSocket<tokio::net::UdpSocket>;
pub use bind_device::BindDevice;
pub use bind_device::{AdapterSummary, ipv4_default_gateway, ipv4_default_route, list_adapters};
pub use connect::{ConnectOpts, tcp_connect};
pub use multicast::{MulticastOpts, MulticastUdpSocket};
pub use socket::BindOpts;
pub use traits::PollSendToVectored;

#[cfg(feature = "axum")]
pub use socket::axum::WrappedSocketAddr;
