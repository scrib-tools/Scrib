//! The host's half: who knocks, the guests' commands into the tick, everybody's poses out.

use std::collections::HashMap;
use std::io;
use std::time::Duration;

use bevy_ecs::prelude::*;
use bevy_log::{info, warn};
use bevy_time::{Real, Time};
use renet::{ClientId, RenetServer, ServerEvent};
use renet_netcode::NetcodeServerTransport;
use sf_action::TICK_HZ;
use sf_action_bevy::{ActionBody, ActionCharacter, ActionTick};
use sf_controller::MoverMode;
use sf_net::tunables::SILENCE_S;
use sf_net::wire::{Poses, decode, decode_first, encode, encode_first, tidy_name};
use sf_net::{Hello, HostFeed, MAX_PLAYERS, News, Notice, Place, PlayerId, PlayerKey, Pose, Refusal, Taken, Welcome};
use sf_tunables_bevy::Tunables;

use crate::line::{FAST, SURE, channels, listen as open};
use crate::near::Beacon;
use crate::{Arrival, Happened, HostConfig, OwnBody, Person, settings, value};

struct Visitor {
    client: ClientId,
    player: PlayerId,
    key: PlayerKey,
    name: String,
    feed: HostFeed,
    body: Entity,
}

#[derive(Resource)]
pub(crate) struct Host {
    server: RenetServer,
    transport: NetcodeServerTransport,
    port: u16,
    beacon: Option<Beacon>,
    config: HostConfig,
    /// Connected and not in the game: nothing said yet, or refused. For how long.
    knocking: HashMap<ClientId, Duration>,
    guests: Vec<Visitor>,
    /// Where each was who left.
    places: HashMap<PlayerKey, Place>,
    /// The part of the next packet of poses that is due.
    due: f32,
}

impl Drop for Host {
    fn drop(&mut self) {
        self.transport.disconnect_all(&mut self.server);
    }
}

impl Host {
    pub(crate) fn open(mut config: HostConfig) -> io::Result<(Self, u16)> {
        config.name = tidy_name(&config.name, PlayerId::HOST);
        let (transport, port) = open(config.port)?;
        info!("net: hosting on port {port}");
        let server = RenetServer::new(channels());
        let beacon = config.near.as_ref().and_then(Beacon::open);
        Ok((Self { server, transport, port, beacon, config, knocking: HashMap::new(), guests: Vec::new(), places: HashMap::new(), due: 0.0 }, port))
    }

    /// The answer to what a stranger said first.
    fn admit(&self, said: &[u8]) -> Result<(Hello, PlayerId), Refusal> {
        let hello: Hello = decode_first(said).map_err(|theirs| match theirs {
            Some(guest) => Refusal::Protocol { host: sf_net::wire::PROTOCOL, guest },
            None => Refusal::Garbled,
        })?;
        let me = Taken { player: PlayerId::HOST, key: self.config.key };
        let taken: Vec<_> = std::iter::once(me).chain(self.guests.iter().map(|g| Taken { player: g.player, key: g.key })).collect();
        let player = self.config.stage.admit(&hello, &taken)?;
        Ok((hello, player))
    }

    /// What this game tells of itself to who looks for one.
    fn notice(&self, id: u64) -> Notice {
        let stage = &self.config.stage;
        let here = u8::try_from(1 + self.guests.len()).unwrap_or(MAX_PLAYERS);
        Notice { id, name: self.config.name.clone(), level: stage.level.name.clone(), build: stage.build.clone(), here, most: MAX_PLAYERS, port: self.port }
    }

    fn start(&self, player: PlayerId, key: PlayerKey) -> Place {
        let starts = &self.config.starts;
        self.places.get(&key).or_else(|| starts.get(usize::from(player.index()))).or(starts.last()).copied().unwrap_or_default()
    }

    fn tell_all(&mut self, news: &News, but: ClientId) {
        for guest in self.guests.iter().filter(|g| g.client != but) {
            self.server.send_message(guest.client, SURE, encode(news));
        }
    }
}

/// Who came, who went, what they say.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn listen(
    mut commands: Commands,
    time: Res<Time<Real>>,
    tunables: Option<Res<Tunables>>,
    mut host: ResMut<Host>,
    mut happened: MessageWriter<Happened>,
    bodies: Query<&ActionBody>,
) {
    let host = &mut *host;
    let dt = time.delta();
    host.server.update(dt);
    if let Err(e) = host.transport.update(dt, &mut host.server) {
        warn!("net: {e}");
    }
    if let Some(beacon) = &host.beacon {
        beacon.answer(|id| host.notice(id));
    }
    while let Some(event) = host.server.get_event() {
        match event {
            ServerEvent::ClientConnected { client_id } => {
                host.knocking.insert(client_id, Duration::ZERO);
            }
            ServerEvent::ClientDisconnected { client_id, reason } => {
                host.knocking.remove(&client_id);
                let Some(at) = host.guests.iter().position(|g| g.client == client_id) else { continue };
                let gone = host.guests.remove(at);
                info!("net: {} left ({reason})", gone.name);
                if let Ok(body) = bodies.get(gone.body) {
                    host.places.insert(gone.key, Place { feet: body.loco.position, yaw: body.loco.motion.yaw });
                }
                commands.entity(gone.body).despawn();
                host.tell_all(&News::Left { player: gone.player }, client_id);
                happened.write(Happened::Left { name: gone.name });
            }
        }
    }
    let silence = Duration::from_secs(tunables.as_deref().map_or(SILENCE_S.default_value(), |t| value(t, &SILENCE_S)).into());
    let mut said = Vec::new();
    for (&client, waited) in &mut host.knocking {
        *waited += dt;
        if let Some(message) = host.server.receive_message(client, SURE) {
            said.push((client, message));
        } else if *waited > silence {
            // It had its answer, or never asked.
            host.server.disconnect(client);
        }
    }
    for (client, message) in said {
        let (hello, player) = match host.admit(&message) {
            Ok(guest) => guest,
            Err(refusal) => {
                info!("net: somebody was refused: {refusal:?}");
                host.server.send_message(client, SURE, encode_first(&Err::<Welcome, _>(refusal)));
                continue;
            }
        };
        let name = tidy_name(&hello.name, player);
        let start = host.start(player, hello.key);
        let others = std::iter::once((PlayerId::HOST, host.config.name.clone())).chain(host.guests.iter().map(|g| (g.player, g.name.clone()))).collect();
        host.server.send_message(client, SURE, encode_first(&Ok::<_, Refusal>(Welcome { player, start, others })));
        host.tell_all(&News::Came { player, name: name.clone() }, client);
        host.knocking.remove(&client);
        let body = commands.spawn((Person { player, name: name.clone() }, Arrival(start))).id();
        info!("net: {name} came as player {} at {:?}", player.index(), start.feet);
        host.guests.push(Visitor { client, player, key: hello.key, name: name.clone(), feed: HostFeed::default(), body });
        happened.write(Happened::Came { name });
    }
    for guest in &mut host.guests {
        while host.server.receive_message(guest.client, SURE).is_some() {}
        while let Some(message) = host.server.receive_message(guest.client, FAST) {
            guest.feed.hear(decode::<Vec<_>>(&message).unwrap_or_default());
        }
    }
}

/// What each guest does in this tick. One whose body the game has not made yet loses nothing: its commands wait.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn command(tick: Res<ActionTick>, tunables: Option<Res<Tunables>>, mut host: ResMut<Host>, mut characters: Query<&mut ActionCharacter>) {
    let settings = settings(tunables.as_deref());
    for guest in &mut host.guests {
        if let Ok(mut character) = characters.get_mut(guest.body) {
            character.command = guest.feed.take(tick.0, guest.player, &settings);
        }
    }
}

/// Where everybody is after this tick, to everybody, as often as the setting says.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn send_poses(
    tick: Res<ActionTick>,
    tunables: Option<Res<Tunables>>,
    mut host: ResMut<Host>,
    own: Query<(&ActionCharacter, &ActionBody), With<OwnBody>>,
    bodies: Query<(&ActionCharacter, &ActionBody)>,
) {
    let host = &mut *host;
    #[allow(clippy::cast_precision_loss)] // a rate
    let each = settings(tunables.as_deref()).poses_hz / TICK_HZ as f32;
    host.due += each;
    if host.due < 1.0 || host.guests.is_empty() {
        return;
    }
    host.due = host.due.fract();
    let own = own.iter().next().map(|(c, b)| (PlayerId::HOST, pose(c, b, None)));
    let theirs = host.guests.iter().filter_map(|g| bodies.get(g.body).ok().map(|(c, b)| (g.player, pose(c, b, g.feed.ack()))));
    let poses = encode(&Poses { tick: tick.0, people: own.into_iter().chain(theirs).collect() });
    for guest in &host.guests {
        host.server.send_message(guest.client, FAST, poses.clone());
    }
}

fn pose(character: &ActionCharacter, body: &ActionBody, ack: Option<sf_action::Tick>) -> Pose {
    let (before, now) = body.poses();
    #[allow(clippy::cast_precision_loss)] // a rate
    let velocity = before.position.delta_f32(now.position) * TICK_HZ as f32;
    Pose {
        feet: now.position,
        yaw: body.loco.motion.yaw,
        velocity,
        grounded: body.loco.grounded.is_some(),
        swims: matches!(body.loco.mode, MoverMode::Swim { .. }),
        mov: character.state.mov,
        mov_start: character.state.started,
        ack,
    }
}

/// The frame's packets out.
pub(crate) fn send(mut host: ResMut<Host>) {
    let host = &mut *host;
    host.transport.send_packets(&mut host.server);
}
