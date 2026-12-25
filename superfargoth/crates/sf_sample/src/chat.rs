//! People talk among themselves, the engine's (`sf_rpg::exchange`, dialogue-exchanges.md): who passes on news (`word.rs`) says it aloud,
//! and whoever stands near reads along. The two turn to each other, and back when they are done. What they say is a rule of the concept
//! `chat.gossip.<deed>` (`records/deeds.ron`).

use std::time::Instant;

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use sf_action_bevy::ActionBody;
use sf_ai_bevy::{AiActor, AiNewsTold, AiPerceptionSystems, AiStands};
use sf_controller::{GroundProbe, ProbeQuery};
use sf_coords::WorldPos;
use sf_ids::ActorKey;
use sf_interaction_bevy::InteractionTick;
use sf_physics_bevy::Physics;
use sf_records::RecordId;
use sf_rpg::PlayerId;
use sf_rpg::barks::{BarkHost, BarkParams, BarkQueue};
use sf_rpg::exchange::{ExchangeHost, ExchangeRunner, LineTiming};
use sf_rpg::rules::{DialogueTick, LineRef};
use sf_ui_bevy::Subtitles;
use sf_ui_screens::talk_host::{self, ExchangeSettings};
use smallvec::SmallVec;

use crate::foes::EYES;
use crate::people::Standing;
use crate::talk::{HZ, Host, Lines, Talk};
use crate::{Feel, Player};

/// Needs `word::add` and `talk::add_settings`.
pub(crate) fn add(app: &mut App) {
    talk_host::bind_exchanges(app);
    let params = app.world().resource::<ExchangeSettings>().params(HZ);
    // Nobody here calls out: the queue only knows who is saying a line.
    app.insert_resource(ExchangeRunner::new(params))
        .insert_resource(BarkQueue::new(BarkParams::defaults(HZ)))
        .add_systems(FixedUpdate, go_on.after(AiPerceptionSystems::Sight))
        .add_systems(Update, (turn, speak).chain().run_if(any_turned));
}

/// Nobody is talking any more: another game begins.
pub(crate) fn hush(world: &mut World) {
    let params = world.resource::<ExchangeRunner>().params();
    world.insert_resource(ExchangeRunner::new(params));
    world.insert_resource(BarkQueue::new(BarkParams::defaults(HZ)));
}

/// Somebody who turned to another, and how they stood before.
#[derive(Component)]
pub(crate) struct Turned(Quat);

/// Who says something just now.
#[derive(Component)]
pub(crate) struct Speaks;

struct Somebody<'a> {
    key: ActorKey,
    id: &'a RecordId,
    at: [f32; 3],
    ears: f32,
    radius: f32,
}

/// Who stands where, as the engine asks for it.
pub(crate) struct Room<'a> {
    people: Vec<Somebody<'a>>,
    /// The player's feet, and their ears above them.
    player: Option<([f32; 3], f32)>,
    /// Whom the player talks with.
    talking: Option<ActorKey>,
    physics: &'a Physics,
    pub(crate) lines: Option<&'a Lines>,
}

impl Room<'_> {
    fn of(&self, key: ActorKey) -> Option<&Somebody<'_>> {
        self.people.iter().find(|p| p.key == key)
    }
}

fn point(at: WorldPos) -> [f32; 3] {
    WorldPos::ORIGIN.delta_f32(at).to_array()
}

impl BarkHost for Room<'_> {
    fn speaker_base(&self, speaker: ActorKey) -> Option<RecordId> {
        self.of(speaker).map(|p| p.id.clone())
    }

    fn position(&self, speaker: ActorKey) -> Option<[f32; 3]> {
        self.of(speaker).map(|p| p.at)
    }

    fn nearest_player(&self, pos: [f32; 3]) -> Option<(PlayerId, f32)> {
        self.player.map(|(at, _)| (PlayerId::HOST, Vec3::from(at).distance(pos.into())))
    }
}

impl ExchangeHost for Room<'_> {
    fn players_near(&self, pos: [f32; 3], range_m: f32) -> SmallVec<[(PlayerId, f32); 4]> {
        self.nearest_player(pos).filter(|(_, d)| *d <= range_m).into_iter().collect()
    }

    fn player_position(&self, _: PlayerId) -> Option<[f32; 3]> {
        self.player.map(|(at, _)| at)
    }

    fn line_of_sight(&self, from: [f32; 3], to: [f32; 3]) -> bool {
        // Their own body is solid to the ray.
        let (ears, radius) = self.people.iter().find(|p| Vec3::from(p.at).distance_squared(from.into()) < 1e-6).map_or((0.0, 0.0), |p| (p.ears, p.radius));
        let (a, b) = (Vec3::from(from) + Vec3::Y * ears, Vec3::from(to) + Vec3::Y * self.player.map_or(0.0, |(_, ears)| ears));
        let Ok((dir, far)) = Dir3::new_and_length(b - a) else { return true };
        let way = far - radius;
        way <= 0.0 || self.physics.probe_one(ProbeQuery::ray(WorldPos::ORIGIN.offset(a + *dir * radius), *dir, way)).is_none()
    }

    fn line_timing(&self, line: &LineRef) -> LineTiming {
        LineTiming { voice_s: None, chars: self.lines.map_or(0, |l| l.chars(line)) }
    }

    fn busy(&self, actor: ActorKey) -> bool {
        self.talking == Some(actor)
    }
}

#[derive(SystemParam)]
struct Around<'w, 's> {
    people: Query<'w, 's, (&'static AiActor, &'static Standing, &'static AiStands)>,
    players: Query<'w, 's, &'static ActionBody, With<Player>>,
    talk: Option<Res<'w, Talk>>,
    physics: Res<'w, Physics>,
    feel: Res<'w, Feel>,
}

impl Around<'_, '_> {
    fn room(&self) -> Room<'_> {
        let people = self.people.iter().map(|(key, who, stands)| Somebody {
            key: key.0,
            id: &who.id,
            at: point(stands.feet),
            ears: EYES * who.person.height,
            radius: stands.radius,
        });
        Room {
            people: people.collect(),
            player: self.players.iter().next().map(|body| (point(body.loco.position), EYES * self.feel.height)),
            talking: self.talk.as_deref().map(|t| t.talk.ctx().speaker),
            physics: &self.physics,
            lines: None,
        }
    }
}

type Unturned = (With<Standing>, Without<Turned>);

/// Who learned something is told it aloud, and every talk under way goes on.
#[allow(clippy::too_many_arguments)] // system parameters
fn go_on(
    mut commands: Commands,
    mut news: MessageReader<AiNewsTold>,
    mut runner: ResMut<ExchangeRunner>,
    mut barks: ResMut<BarkQueue>,
    settings: Res<ExchangeSettings>,
    tick: Res<InteractionTick>,
    around: Around,
    mut host: Host,
    mut subtitles: Option<ResMut<Subtitles>>,
    standing: Query<(Entity, &AiActor, &Transform), Unturned>,
) {
    if news.is_empty() && runner.is_idle() {
        return;
    }
    let (now, params) = (DialogueTick(tick.0.0), settings.params(HZ));
    if runner.params() != params {
        runner.set_params(params);
    }
    for cue in news.read().filter_map(|told| host.word.cue(told, now)) {
        runner.push(cue);
    }
    let said = host.chat(&mut runner, &mut barks, around.room(), params.budget(Instant::now()), now);
    if let Some(subtitles) = &mut subtitles {
        for line in said {
            subtitles.push(line);
        }
    }
    for (entity, key, at) in &standing {
        if runner.partner_of(key.0).is_some() {
            commands.entity(entity).insert(Turned(at.rotation));
        }
    }
}

fn any_turned(turned: Query<(), With<Turned>>, speaking: Query<(), With<Speaks>>, talk: Option<Res<Talk>>) -> bool {
    talk.is_some() || !turned.is_empty() || !speaking.is_empty()
}

/// The two face each other, and stand as before when they are done.
fn turn(
    mut commands: Commands,
    time: Res<Time>,
    feel: Res<Feel>,
    runner: Res<ExchangeRunner>,
    talk: Option<Res<Talk>>,
    places: Query<(&AiActor, &AiStands)>,
    mut turned: Query<(Entity, &AiActor, &AiStands, &Turned, &mut Transform)>,
) {
    let talking = talk.map(|t| t.talk.ctx().speaker);
    for (entity, key, stands, before, mut at) in &mut turned {
        // The player asked: they face the player.
        if talking == Some(key.0) {
            commands.entity(entity).remove::<Turned>();
            continue;
        }
        let partner = runner.partner_of(key.0).and_then(|p| places.iter().find(|(k, _)| k.0 == p));
        let to = partner.map_or(before.0, |(_, other)| {
            let way = stands.feet.delta_f32(other.feet);
            Quat::from_rotation_y(way.x.atan2(way.z))
        });
        if at.rotation.angle_between(to) > 1e-3 {
            at.rotation = at.rotation.rotate_towards(to, feel.turn.to_radians() * time.delta_secs());
        } else if partner.is_none() {
            commands.entity(entity).remove::<Turned>();
        }
    }
}

/// Marks who says something just now, to the player or to another.
fn speak(
    mut commands: Commands,
    barks: Res<BarkQueue>,
    tick: Res<InteractionTick>,
    talk: Option<Res<Talk>>,
    people: Query<(Entity, &AiActor, Has<Speaks>), With<Standing>>,
) {
    let talking = talk.map(|t| t.talk.ctx().speaker);
    for (entity, key, was) in &people {
        let speaks = talking == Some(key.0) || barks.speaking(key.0, DialogueTick(tick.0.0));
        if speaks && !was {
            commands.entity(entity).insert(Speaks);
        } else if was && !speaks {
            commands.entity(entity).remove::<Speaks>();
        }
    }
}
