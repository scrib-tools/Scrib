//! A creature with `senses` attacks the player: it notices by the engine's sight (`sf_ai_bevy`: how far, in front of it, nothing
//! solid between), hunts and searches by the engine's combat drive, and picks its moves from its table (`tactics/*.ron`,
//! `sf_combat_bevy::npc`). The sample's own part: whoever it notices it is hostile to, a blow is noticed, and with nobody left to
//! look for it goes back to its place. There is no navmesh: it walks straight.

use bevy::prelude::*;
use sf_action_bevy::ActionBody;
use sf_ai::{AwarenessBand, HostileReason, PerceptTarget};
use sf_ai_bevy::{
    AiActor, AiAwareness, AiCombat, AiCombatConfig, AiCombatSystems, AiConcernPlugin, AiDamaged, AiFighterConfig, AiFighterSystems, AiHostilities, AiObserver, AiPerceptClock,
    AiPerceptionProfile, AiPerceptionSystems, AiSightPlugin, AiWatchful, Perceivable, fighter::arrive,
};
use sf_combat_bevy::npc::{NpcEngage, NpcFightPlugin, NpcLook, NpcSteer, NpcTuning, TacticsBook};
use sf_combat_bevy::{CombatSystems, Combatant, HitLanded};
use sf_coords::WorldPos;
use sf_ids::{ActorKey, PlayerKey};
use sf_physics_bevy::Physics;
use sf_tunables::Def;
use sf_tunables_bevy::{TunableSystems, Tunables, TunablesAppExt};

use crate::Creature;

/// The player, to whoever notices them.
const PLAYER: PerceptTarget = PerceptTarget::Player(PlayerKey(1));
// tunables: const (where the eyes and the chest are in a body of any height)
const EYES: f32 = 0.9;
// tunables: const (as above)
const CHEST: f32 = 0.65;

/// Where a creature stands while it has nobody to look for.
#[derive(Component, Clone, Copy)]
pub(crate) struct Post {
    at: WorldPos,
    yaw: f32,
}

pub(crate) fn add(app: &mut App, book: TacticsBook) {
    app.add_plugins((NpcFightPlugin, AiSightPlugin::<Physics>::default(), AiConcernPlugin::<Physics>::default())).insert_resource(book);
    for def in sf_combat::ALL_TUNABLES.iter().filter(|d| d.name().starts_with("combat.npc.")) {
        app.register_tunables(&[*def]);
    }
    app.configure_sets(FixedUpdate, AiPerceptionSystems::Sight.after(CombatSystems::Apply))
        .add_systems(PreUpdate, tune.after(TunableSystems::Bind))
        .add_systems(FixedUpdate, feel_blows.after(CombatSystems::Apply).before(AiPerceptionSystems::Damage))
        .add_systems(FixedUpdate, hate.after(AiPerceptionSystems::Damage).before(AiCombatSystems))
        .add_systems(FixedUpdate, go_back.after(AiFighterSystems));
}

/// The engine's numbers for how one fights (`combat.npc.*`), from the store.
fn tune(tunables: Res<Tunables>, mut tuning: ResMut<NpcTuning>, mut seen: Local<Option<u64>>) {
    if seen.replace(tunables.revision()) == Some(tunables.revision()) {
        return;
    }
    let read = |d: &Def<f32>| tunables.id_of(d).map_or_else(|_| d.default_value(), |id| tunables.read(id));
    let count = |d: &Def<u32>| tunables.id_of(d).map_or_else(|_| d.default_value(), |id| tunables.read(id));
    tuning.set_if_neq(NpcTuning { seed: tuning.seed, ..NpcTuning::from_values(read, count) });
}

/// What others see of the player.
pub(crate) fn seen(height: f32) -> Perceivable {
    Perceivable { target: PLAYER, chest_m: CHEST * height, head_m: EYES * height }
}

/// Eyes for a creature that has `senses`.
pub(crate) fn wake(commands: &mut Commands, body: Entity, key: ActorKey, creature: &Creature, (at, yaw): (WorldPos, f32)) {
    if let Some(senses) = creature.senses {
        commands.entity(body).insert((AiActor(key), AiObserver { eye_m: EYES * creature.height }, AiPerceptionProfile(senses), AiWatchful, Post { at, yaw }));
    }
}

/// It minds nobody any more.
pub(crate) fn calm(book: &mut AiHostilities, key: ActorKey) {
    let _ = book.remove(key);
}

/// The dead notice nobody, and nobody looks for them. (`NpcEngage` goes with the fight, after the engine has seen it dead.)
pub(crate) fn sleep(commands: &mut Commands, body: Entity) {
    commands.entity(body).remove::<(AiActor, AiObserver, AiAwareness, AiCombat, Post, Perceivable)>();
}

fn feel_blows(mut hits: MessageReader<HitLanded>, bodies: Query<(&ActionBody, &Combatant)>, mut out: MessageWriter<AiDamaged>) {
    for hit in hits.read() {
        let (Ok((by, _)), Ok((_, hurt))) = (bodies.get(hit.attacker), bodies.get(hit.defender)) else { continue };
        let harm = hit.damage.total() / hurt.fighter.vitals.health.max.max(1.0);
        out.write(AiDamaged { victim: hit.defender, by: Some(hit.attacker), at: by.loco.position, harm });
    }
}

fn hate(clock: Res<AiPerceptClock>, cfg: Res<AiCombatConfig>, mut book: ResMut<AiHostilities>, creatures: Query<(&AiActor, &AiAwareness), With<Post>>) {
    for (actor, noticed) in &creatures {
        if noticed.0.band(PLAYER) == AwarenessBand::Alerted && !book.hostile(actor.0, PLAYER) {
            let _ = book.entry(actor.0).add(PLAYER, HostileReason::Rating, clock.clock(), &cfg.0);
        }
    }
}

type Idle = (Entity, &'static Post, &'static ActionBody, &'static AiAwareness, Has<NpcEngage>);

/// Back to its place, then turned as it stood.
fn go_back(mut commands: Commands, near: Res<AiFighterConfig>, tuning: Res<NpcTuning>, idle: Query<Idle, Without<AiCombat>>) {
    for (entity, post, body, noticed, moves) in &idle {
        if noticed.0.strongest().is_some() {
            continue;
        }
        let (at, facing, ahead) = (body.loco.position, sf_controller::forward(body.loco.motion.yaw), sf_controller::forward(post.yaw));
        let mut creature = commands.entity(entity);
        if at.delta_f32(post.at).with_y(0.0).length() > near.arrive_m {
            creature.insert((NpcEngage::default(), arrive(at, post.at, near.arrive_m))).remove::<NpcLook>();
        } else if facing.angle_between(ahead) > tuning.turn_limit_deg.to_radians() {
            creature.insert((NpcEngage::default(), NpcLook(at.offset(ahead)))).remove::<NpcSteer>();
        } else if moves {
            creature.remove::<(NpcEngage, NpcSteer, NpcLook)>();
        }
    }
}
