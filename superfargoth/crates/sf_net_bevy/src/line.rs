//! The line: renet's messages over renetcode's UDP connection. Not encrypted against somebody in between and not proof of who
//! somebody is: anybody who knows the address may knock (net.md "Topology and transport").

use std::hash::{BuildHasher, RandomState};
use std::io;
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, UdpSocket};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use renet::{ChannelConfig, ConnectionConfig, SendType};
use renet_netcode::{ClientAuthentication, ConnectToken, NETCODE_KEY_BYTES, NetcodeClientTransport, NetcodeServerTransport, ServerAuthentication, ServerConfig};
use sf_net::MAX_PLAYERS;

/// Never changes: a guest of another version has to get as far as our own answer (`sf_net::wire`), which names what differs.
const GAME: u64 = 0x5343_5249_424E_4554; // tunables: const (a format's name)
/// More than can play, so that one too many hears that it is full instead of nothing.
const CONNECTIONS: usize = MAX_PLAYERS as usize * 4; // tunables: const (a capacity)
/// Computers' clocks may be this far apart, s: the transport compares them, and nothing here needs that.
const CLOCKS_APART_S: u64 = 10 * 365 * 24 * 3600; // tunables: const (ten years: not checked)

/// For sure and in order: who may join, who came and went.
pub(crate) const SURE: u8 = 0; // tunables: const (a format)
/// The newest only: commands one way, poses the other.
pub(crate) const FAST: u8 = 1; // tunables: const (a format)

pub(crate) fn channels() -> ConnectionConfig {
    let channel = |channel_id, send_type| ChannelConfig { channel_id, max_memory_usage_bytes: 1 << 20, send_type };
    let both = vec![channel(SURE, SendType::ReliableOrdered { resend_time: Duration::from_millis(200) }), channel(FAST, SendType::Unreliable)];
    ConnectionConfig { server_channels_config: both.clone(), client_channels_config: both, ..ConnectionConfig::default() }
}

pub(crate) fn clock() -> Duration {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default()
}

pub(crate) fn socket(at: SocketAddr) -> io::Result<UdpSocket> {
    let socket = UdpSocket::bind(at)?;
    socket.set_nonblocking(true)?;
    Ok(socket)
}

/// Listens on `port` of every network (0: any free one). The transport, and the port it got.
pub(crate) fn listen(port: u16) -> io::Result<(NetcodeServerTransport, u16)> {
    let socket = socket((Ipv4Addr::UNSPECIFIED, port).into())?;
    let at = socket.local_addr()?;
    let config = ServerConfig { current_time: clock(), max_clients: CONNECTIONS, protocol_id: GAME, public_addresses: vec![at], authentication: ServerAuthentication::Unsecure };
    Ok((NetcodeServerTransport::new(config, socket)?, at.port()))
}

/// Starts to knock at `host`. Either side takes the other for gone after `silence` seconds without a word.
pub(crate) fn knock(host: SocketAddr, silence: u32) -> io::Result<NetcodeClientTransport> {
    let any = if host.is_ipv4() { (Ipv4Addr::UNSPECIFIED, 0).into() } else { (Ipv6Addr::UNSPECIFIED, 0).into() };
    let socket = socket(any)?;
    // A new number each time: who comes back is known by the key in `Hello`.
    let id = RandomState::new().hash_one(clock());
    let silence = i32::try_from(silence).unwrap_or(i32::MAX);
    // What `ClientAuthentication::Unsecure` does, with our own times.
    let connect_token = ConnectToken::generate(clock(), GAME, CLOCKS_APART_S, id, silence, vec![host], None, &[0; NETCODE_KEY_BYTES]).map_err(io::Error::other)?;
    NetcodeClientTransport::new(clock(), ClientAuthentication::Secure { connect_token }, socket).map_err(io::Error::other)
}
