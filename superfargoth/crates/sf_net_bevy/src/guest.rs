//! The guest's half: the knock, the own commands out, the host's poses in.

use std::collections::VecDeque;
use std::io;
use std::net::SocketAddr;

use bevy_ecs::prelude::*;
use bevy_log::{debug, info};
use bevy_math::Quat;
use bevy_time::{Real, Time};
use bevy_transform::components::Transform;
use renet::RenetClient;
use renet_netcode::{NetcodeClientTransport, NetcodeDisconnectReason};
use sf_action::{Command, Tick};
use sf_action_bevy::{ActionBody, ActionCharacter, ActionTick, OtherBodies, OtherBody};
use sf_coords::WorldPos;
use sf_net::feed::after;
use sf_net::wire::{Poses, decode, decode_first, encode, encode_first};
use sf_net::{Hello, News, OwnPath, Place, PlayerId, PoseTrack, Refusal, ViewClock, Welcome};
use sf_tunables_bevy::Tunables;

use crate::line::{FAST, SURE, channels, knock};
use crate::{Happened, OwnBody, Person, Session, Shown, settings};

struct Other {
    person: Person,
    track: PoseTrack,
    /// There from the first pose on, so that nobody is drawn where nobody is.
    body: Option<Entity>,
}

#[derive(Resource)]
pub(crate) struct Guest {
    client: RenetClient,
    transport: NetcodeClientTransport,
    /// Said as soon as somebody listens.
    hello: Option<Hello>,
    me: Option<PlayerId>,
    /// Where the host put this player; until the own body is there, it is not steered.
    start: Option<Place>,
    /// The newest commands, for the ones that get lost.
    sent: VecDeque<Command>,
    path: OwnPath,
    clock: ViewClock,
    newest: Option<Tick>,
    others: Vec<Other>,
    /// How many of [`OtherBodies`] were somebody else's.
    listed: usize,
}

impl Drop for Guest {
    fn drop(&mut self) {
        self.transport.disconnect();
    }
}

impl Guest {
    pub(crate) fn knock(address: SocketAddr, silence: u32, hello: Hello) -> io::Result<Self> {
        let transport = knock(address, silence)?;
        info!("net: joining {address}");
        Ok(Self {
            client: RenetClient::new(channels()),
            transport,
            hello: Some(hello),
            me: None,
            start: None,
            sent: VecDeque::new(),
            path: OwnPath::default(),
            clock: ViewClock::default(),
            newest: None,
            others: Vec::new(),
            listed: 0,
        })
    }

    fn meet(&mut self, player: PlayerId, name: String) {
        self.others.push(Other { person: Person { player, name }, track: PoseTrack::default(), body: None });
    }

    fn playing(&self) -> bool {
        self.me.is_some() && self.start.is_none()
    }

    /// Why the line is closed, if it is.
    fn over(&self) -> Option<Happened> {
        let reason = self.transport.disconnect_reason();
        if reason.is_none() && !self.client.is_disconnected() {
            return None;
        }
        info!("net: the line closed: {reason:?} {:?}", self.client.disconnect_reason());
        Some(match reason {
            Some(NetcodeDisconnectReason::DisconnectedByServer) => Happened::Ended,
            _ if self.me.is_none() => Happened::NoAnswer,
            _ => Happened::Lost,
        })
    }
}

/// The line, the host's answer and its news, and the own body put right.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn listen(
    mut commands: Commands,
    time: Res<Time<Real>>,
    tunables: Option<Res<Tunables>>,
    mut session: ResMut<Session>,
    mut guest: ResMut<Guest>,
    mut happened: MessageWriter<Happened>,
    mut own: Query<(&mut ActionBody, Ref<OwnBody>)>,
) {
    let guest = &mut *guest;
    let dt = time.delta();
    guest.client.update(dt);
    if let Err(e) = guest.transport.update(dt, &mut guest.client) {
        // Not the end: Windows says "refused" on a UDP socket whose other end is not open yet. The transport's silence is the end.
        debug!("net: {e}");
    }
    if guest.client.is_connected()
        && let Some(hello) = guest.hello.take()
    {
        guest.client.send_message(SURE, encode_first(&hello));
    }
    let mut end = None;
    while let Some(message) = guest.client.receive_message(SURE) {
        if guest.me.is_some() {
            match decode(&message) {
                Some(News::Came { player, name }) => {
                    happened.write(Happened::Came { name: name.clone() });
                    guest.meet(player, name);
                }
                Some(News::Left { player }) => {
                    if let Some(at) = guest.others.iter().position(|o| o.person.player == player) {
                        let gone = guest.others.remove(at);
                        if let Some(body) = gone.body {
                            commands.entity(body).despawn();
                        }
                        happened.write(Happened::Left { name: gone.person.name });
                    }
                }
                None => {}
            }
            continue;
        }
        match decode_first::<Result<Welcome, Refusal>>(&message) {
            Ok(Ok(welcome)) => {
                info!("net: joined as player {} at {:?}", welcome.player.index(), welcome.start.feet);
                guest.me = Some(welcome.player);
                guest.start = Some(welcome.start);
                for (player, name) in welcome.others {
                    guest.meet(player, name);
                }
                *session = Session::Joined(welcome.player);
                happened.write(Happened::Joined);
            }
            Ok(Err(refusal)) => end = Some(Happened::Refused(refusal)),
            Err(theirs) => {
                end = Some(Happened::Refused(match theirs {
                    Some(host) => Refusal::Protocol { host, guest: sf_net::wire::PROTOCOL },
                    None => Refusal::Garbled,
                }));
            }
        }
    }
    if let Some(end) = end.or_else(|| guest.over()) {
        info!("net: out: {end:?}");
        happened.write(end);
        commands.queue(crate::leave);
        return;
    }

    let settings = settings(tunables.as_deref());
    let mut heard = None;
    while let Some(message) = guest.client.receive_message(FAST) {
        let Some(poses) = decode::<Poses>(&message) else { continue };
        for (player, pose) in poses.people {
            if Some(player) == guest.me {
                // Packets may overtake each other: only the newest says where this body is.
                if guest.newest.is_none_or(|n| after(poses.tick, n)) {
                    heard = pose.ack.map(|ack| (ack, pose.feet));
                }
            } else if let Some(other) = guest.others.iter_mut().find(|o| o.person.player == player) {
                other.track.hear(poses.tick, pose, &settings);
            }
        }
        if guest.newest.is_none_or(|n| after(poses.tick, n)) {
            guest.newest = Some(poses.tick);
            guest.clock.hear(poses.tick);
        }
    }
    let Some((mut body, new)) = own.iter_mut().next() else { return };
    if new.is_added() {
        guest.path.forget();
    }
    if guest.me.is_some()
        && let Some(start) = guest.start.take()
    {
        body.teleport(start.feet, start.yaw);
        guest.path.forget();
    } else if let Some((ack, feet)) = heard
        && let Some(put) = guest.path.heard(ack, feet, &settings)
    {
        debug!("net: put right by {:.2} m", put.shift.length());
        let mut loco = body.loco.clone();
        loco.position = loco.position.offset(put.shift);
        if put.jump {
            body.restore(loco);
        } else {
            body.reconcile(loco);
        }
    }
}

/// The own command of this tick, with the last ones again.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn send_commands(tick: Res<ActionTick>, tunables: Option<Res<Tunables>>, mut guest: ResMut<Guest>, own: Query<&ActionCharacter, With<OwnBody>>) {
    let Some(character) = own.iter().next().filter(|_| guest.playing()) else { return };
    guest.sent.push_back(Command { tick: tick.0, ..character.command });
    while guest.sent.len() > settings(tunables.as_deref()).command_repeats.max(1) as usize {
        guest.sent.pop_front();
    }
    let commands = encode(&Vec::from_iter(guest.sent.iter().copied()));
    guest.client.send_message(FAST, commands);
}

/// The others stand in the own body's way where they are drawn.
pub(crate) fn block(mut guest: ResMut<Guest>, mut bodies: ResMut<OtherBodies>, others: Query<&Shown>, own: Query<&ActionBody, With<OwnBody>>) {
    guest.listed = bodies.0.len();
    let Some(own) = own.iter().next() else { return };
    // Everybody here has the same body.
    bodies.0.extend(others.iter().map(|o| OtherBody { position: o.0.feet, radius: own.params.radius }));
}

pub(crate) fn unblock(guest: Res<Guest>, mut bodies: ResMut<OtherBodies>) {
    bodies.0.truncate(guest.listed);
}

pub(crate) fn walked(tick: Res<ActionTick>, mut guest: ResMut<Guest>, own: Query<&ActionBody, With<OwnBody>>) {
    if let Some(body) = own.iter().next().filter(|_| guest.playing()) {
        guest.path.walked(tick.0, body.poses().1.position);
    }
}

/// The others, a little in the past.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn draw(
    mut commands: Commands,
    time: Res<Time<Real>>,
    tunables: Option<Res<Tunables>>,
    mut guest: ResMut<Guest>,
    own: Query<(&ActionBody, Option<&ChildOf>), With<OwnBody>>,
    mut drawn: Query<(&mut Transform, &mut Shown)>,
) {
    let guest = &mut *guest;
    let settings = settings(tunables.as_deref());
    let dt = time.delta_secs();
    guest.clock.advance(dt, &settings);
    let Some(now) = guest.clock.now() else { return };
    let (frame, parent) = own.iter().next().map_or((WorldPos::ORIGIN, None), |(b, p)| (b.frame_origin, p));
    for other in &mut guest.others {
        let Some(seen) = other.track.at(now, dt, &settings) else { continue };
        let place = Transform::from_translation(frame.delta_f32(seen.feet)).with_rotation(Quat::from_rotation_y(seen.yaw));
        if let Some(body) = other.body {
            if let Ok((mut transform, mut shown)) = drawn.get_mut(body) {
                *transform = place;
                shown.0 = seen;
            }
        } else {
            let mut body = commands.spawn((other.person.clone(), Shown(seen), place));
            if let Some(parent) = parent {
                body.insert(parent.clone());
            }
            other.body = Some(body.id());
        }
    }
}

/// The frame's packets out.
pub(crate) fn send(mut guest: ResMut<Guest>) {
    let guest = &mut *guest;
    if guest.client.is_connected()
        && let Err(e) = guest.transport.send_packets(&mut guest.client)
    {
        debug!("net: {e}");
    }
}
