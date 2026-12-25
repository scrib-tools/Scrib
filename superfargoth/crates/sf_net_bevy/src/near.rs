//! The open games on this network (`sf_net::near`): [`look_near`] asks for them until [`look_away`], [`NearGames`] is the list; a
//! game opened with [`HostConfig::near`](crate::HostConfig::near) answers.
//!
//! A question goes to everybody on the network and, for a second game on this computer, to this machine alone. A computer in
//! several networks asks in the one its system picks; a network that keeps its computers apart (many guest networks) shows nothing:
//! there one types the address.

use std::hash::{BuildHasher, RandomState};
use std::io;
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::ops::RangeInclusive;

use bevy_ecs::prelude::*;
use bevy_log::{debug, info};
use bevy_time::{Real, Time};
use sf_net::near::{ASK_BYTES, NearGame, NearList, Notice, answer, answered, ask, asked};
use sf_net::tunables::{NEAR_ASK_S, NEAR_FORGET_S};
use sf_tunables_bevy::{Def, Tunables};

use crate::{line, value};

/// More packets than this are left for the next frame.
const AT_ONCE: usize = 64; // tunables: const (a capacity)

/// Which games find each other.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NearConfig {
    /// The game's own name: others are not listed.
    pub game: String,
    /// The ports questions go to. A game takes the first free one, so there are as many as may be open on one computer.
    pub ports: RangeInclusive<u16>,
}

/// The open games near by, while one looks ([`look_near`]). Changed only when the list is another one.
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub struct NearGames(pub Vec<NearGame>);

#[derive(Resource)]
pub(crate) struct Look {
    socket: UdpSocket,
    config: NearConfig,
    /// Of this look: older answers and guessed ones are not taken.
    number: u64,
    list: NearList,
    /// Until the next question, s.
    due: f32,
}

/// Looks for open games from now on.
///
/// # Errors
/// There is no network.
pub fn look_near(world: &mut World, config: NearConfig) -> io::Result<()> {
    look_away(world);
    let socket = line::socket((Ipv4Addr::UNSPECIFIED, 0).into())?;
    socket.set_broadcast(true)?;
    let number = RandomState::new().hash_one(line::clock());
    world.insert_resource(Look { socket, config, number, list: NearList::default(), due: 0.0 });
    Ok(())
}

/// Looks no longer; the list is empty again.
pub fn look_away(world: &mut World) {
    if world.remove_resource::<Look>().is_some() {
        world.insert_resource(NearGames::default());
    }
}

/// This computer's address on the network it is in, for a player to tell the others; `None` without a network. Nothing is sent.
#[must_use]
pub fn own_address() -> Option<Ipv4Addr> {
    /// An address nobody has (RFC 5737): the system only picks the way there.
    const AWAY: Ipv4Addr = Ipv4Addr::new(192, 0, 2, 1); // tunables: const (an address)
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect((AWAY, 9)).ok()?;
    match socket.local_addr().ok()?.ip() {
        std::net::IpAddr::V4(own) if !own.is_unspecified() => Some(own),
        _ => None,
    }
}

/// The packets that wait. An error is not the end of them: Windows reports a port nobody listens on that way.
fn packets(socket: &UdpSocket, mut each: impl FnMut(&[u8], SocketAddr)) {
    let mut room = [0; ASK_BYTES];
    for _ in 0..AT_ONCE {
        match socket.recv_from(&mut room) {
            Ok((length, from)) => each(&room[..length], from),
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => return,
            Err(e) => debug!("net: near: {e}"),
        }
    }
}

#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn listen(time: Res<Time<Real>>, tunables: Option<Res<Tunables>>, mut look: ResMut<Look>, mut games: ResMut<NearGames>) {
    let look = &mut *look;
    let read = |def: &Def<f32>| tunables.as_deref().map_or(def.default_value(), |t| value(t, def));
    let dt = time.delta_secs();
    look.due -= dt;
    if look.due <= 0.0 {
        look.due = read(&NEAR_ASK_S);
        let question = ask(&look.config.game, look.number);
        for port in look.config.ports.clone() {
            for to in [Ipv4Addr::LOCALHOST, Ipv4Addr::BROADCAST] {
                if let Err(e) = look.socket.send_to(&question, (to, port)) {
                    debug!("net: nobody asked at {to}:{port}: {e}");
                }
            }
        }
    }
    let mut changed = false;
    let (list, number) = (&mut look.list, look.number);
    packets(&look.socket, |said, from| {
        if let Some(notice) = answered(said, number) {
            changed |= list.hear(from, notice);
        }
    });
    changed |= list.wait(dt, read(&NEAR_FORGET_S));
    if changed {
        games.0 = list.games().to_vec();
    }
}

/// The open game's ear for questions.
pub(crate) struct Beacon {
    socket: UdpSocket,
    game: String,
    pub(crate) id: u64,
}

impl Beacon {
    /// `None`: every port is taken. The game is open all the same, for who knows its address.
    pub(crate) fn open(config: &NearConfig) -> Option<Self> {
        let socket = config.ports.clone().find_map(|port| line::socket((Ipv4Addr::UNSPECIFIED, port).into()).ok());
        if socket.is_none() {
            info!("net: ports {:?} are taken: others near by have to type the address", config.ports);
        }
        socket.map(|socket| Self { socket, game: config.game.clone(), id: RandomState::new().hash_one(line::clock()) })
    }

    pub(crate) fn answer(&self, notice: impl Fn(u64) -> Notice) {
        packets(&self.socket, |said, from| {
            if let Some(number) = asked(said, &self.game)
                && let Err(e) = self.socket.send_to(&answer(number, &notice(self.id)), from)
            {
                debug!("net: {from} got no answer: {e}");
            }
        });
    }
}
