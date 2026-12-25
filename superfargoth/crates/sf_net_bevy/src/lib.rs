//! Playing together (net.md "First build"): one player's machine is the host and runs the game; a guest sends its commands there
//! and gets everybody's poses back. The rules are `sf_net`'s; here are the socket, the systems and the bodies.
//!
//! [`host`], [`join`], [`leave`]; [`Session`] says where one is, [`Happened`] what the player should hear of. While
//! [`Session::Alone`] no system of this crate runs, but the one that looks for open games between [`look_near`] and [`look_away`].
//!
//! What a game does: it marks its own player's body [`OwnBody`]. On the host it gives each [`Person`] that has an [`Arrival`] a body
//! (`ActionCharacter`, `ActionBody`, a `Transform`, no `PlayerInput`): their commands arrive in [`ActionSystems::Command`]. On a guest
//! a [`Person`] has a [`Shown`] and is only drawn: the plugin moves its `Transform`, in the frame of the own body.

// spec: superfargoth/docs/specs/net.md

use std::io;
use std::net::SocketAddr;

use bevy_app::{App, AppExit, FixedUpdate, Last, Plugin, RunFixedMainLoop, RunFixedMainLoopSystems};
use bevy_ecs::prelude::*;
use bevy_ecs::schedule::common_conditions::on_message;
use sf_action_bevy::{ActionSystems, ListOthers};
use sf_net::tunables::SILENCE_S;
use sf_net::{Hello, Place, PlayerId, PlayerKey, Refusal, Seen, Settings, Stage};
use sf_tunables_bevy::{Def, Tunables, TunablesAppExt, Type};

mod guest;
mod host;
mod line;
mod near;
#[cfg(test)]
mod tests;

use guest::Guest;
use host::Host;
pub use near::{NearConfig, NearGames, look_away, look_near, own_address};

/// Where this machine is.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Session {
    #[default]
    Alone,
    Hosting,
    /// Knocking, or waiting for the answer.
    Joining,
    /// In somebody else's game, as this player.
    Joined(PlayerId),
}

impl Session {
    /// Whether others are here, or may come: nobody may stop the clock then.
    #[must_use]
    pub fn shared(self) -> bool {
        matches!(self, Self::Hosting | Self::Joined(_))
    }
}

/// What a player hears of.
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub enum Happened {
    /// This machine is in the host's game.
    Joined,
    Came { name: String },
    Left { name: String },
    /// The host said no.
    Refused(Refusal),
    /// Nobody answered at that address.
    NoAnswer,
    /// The host closed the game.
    Ended,
    /// The line to the host broke.
    Lost,
}

/// Somebody else in the game.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct Person {
    pub player: PlayerId,
    pub name: String,
}

/// On the host: where this [`Person`] comes in. The game puts a body there.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct Arrival(pub Place);

/// On a guest: how this [`Person`] is drawn now; enough for a game to pick its clip.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct Shown(pub Seen);

/// The body this machine's player plays.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct OwnBody;

/// A game to open to others.
#[derive(Clone, Debug)]
pub struct HostConfig {
    /// 0: any free one.
    pub port: u16,
    pub name: String,
    pub key: PlayerKey,
    pub stage: Stage,
    /// Where each player comes in the first time, by [`PlayerId::index`]; the last one serves for the rest.
    pub starts: Vec<Place>,
    /// Others on this network find it ([`look_near`]); `None`: only who knows the address.
    pub near: Option<NearConfig>,
}

/// Opens the game on this machine to others; whatever was before is left first. The port it listens on.
///
/// # Errors
/// The port is taken, or there is no network.
pub fn host(world: &mut World, config: HostConfig) -> io::Result<u16> {
    leave(world);
    let (host, port) = Host::open(config)?;
    world.insert_resource(host);
    world.insert_resource(Session::Hosting);
    Ok(port)
}

/// Knocks at `address`; what comes of it is a [`Happened`].
///
/// # Errors
/// There is no network.
pub fn join(world: &mut World, address: SocketAddr, hello: Hello) -> io::Result<()> {
    leave(world);
    let silence = world.get_resource::<Tunables>().map_or(SILENCE_S.default_value(), |t| value(t, &SILENCE_S));
    let guest = Guest::knock(address, silence, hello)?;
    world.insert_resource(guest);
    world.insert_resource(Session::Joining);
    Ok(())
}

/// Ends the session, if there is one: the others hear of it at once, and their bodies go.
pub fn leave(world: &mut World) {
    let was = world.remove_resource::<Host>().is_some() | world.remove_resource::<Guest>().is_some();
    if was {
        world.insert_resource(Session::Alone);
        let people: Vec<_> = world.query_filtered::<Entity, With<Person>>().iter(world).collect();
        for person in people {
            world.despawn(person);
        }
    }
}

/// The systems of this crate (module docs). Needs `SfActionPlugin` and `TimePlugin`.
pub struct NetPlugin;

impl Plugin for NetPlugin {
    fn build(&self, app: &mut App) {
        let hosting = resource_exists::<Host>;
        let visiting = resource_exists::<Guest>;
        app.register_tunables(sf_net::TUNABLES)
            .init_resource::<Session>()
            .init_resource::<NearGames>()
            .add_message::<Happened>()
            .add_systems(RunFixedMainLoop, near::listen.run_if(resource_exists::<near::Look>).in_set(RunFixedMainLoopSystems::BeforeFixedMainLoop))
            .add_systems(RunFixedMainLoop, (host::listen.run_if(hosting), guest::listen.run_if(visiting)).in_set(RunFixedMainLoopSystems::BeforeFixedMainLoop))
            .add_systems(FixedUpdate, host::command.in_set(ActionSystems::Command).run_if(hosting))
            // Whatever the game still changes of the own command in `Command` is in it.
            .add_systems(FixedUpdate, guest::send_commands.after(ActionSystems::Command).before(ActionSystems::Step).run_if(visiting))
            .add_systems(FixedUpdate, guest::block.after(ListOthers).before(ActionSystems::Move).run_if(visiting))
            .add_systems(FixedUpdate, (host::send_poses.run_if(hosting), (guest::walked, guest::unblock).run_if(visiting)).after(ActionSystems::Move))
            .add_systems(RunFixedMainLoop, guest::draw.after(ActionSystems::Interpolate).run_if(visiting))
            .add_systems(Last, (leave.run_if(on_message::<AppExit>), host::send.run_if(hosting), guest::send.run_if(visiting)).chain());
    }
}

fn value<T>(tunables: &Tunables, def: &Def<T>) -> T
where
    T: for<'a> Type<Read<'a> = T> + Sync,
{
    tunables.id_of(def).map_or(def.default_value(), |id| tunables.read(id))
}

fn settings(tunables: Option<&Tunables>) -> Settings {
    tunables.map_or_else(Settings::default, |t| Settings::read(|d| value(t, d), |d| value(t, d)))
}
