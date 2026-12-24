//! Combat noise (C15; combat-adapter.md "Events and combat noise (C15)"): each landed hit
//! (`sf_combat_bevy::HitLanded`) is one `sf_ai_bevy` [`NoiseEvent`] at the hit point, the vocabulary the footsteps
//! (`mw_walkers_bevy` `noise_emitters`) and the interaction noises (`mw_interaction_bevy` `noise`) already use.
//! Combat never depends on the AI; this module is the game's one place that knows both.
//!
//! - **Reach**: `mw.combat.noise.hit_m`, or `.clash_m` for a guarded hit ([`mw_combat::noise`]), from
//!   [`CombatTuning::noise`].
//! - **Source**: the hit's credit (the attacker for a weapon hit): the player body ([`PlayerBody`]) is
//!   [`PerceptTarget::Player`] of [`HOST_KEY`], a promoted NPC fighter its [`AiActor`] key; a source perception
//!   doesn't know (a level's dummies) is `None`. A known source is revealed (a fight shows who fights).
//! - **Kinds** ([`KIND_NAMES`] from [`KIND_BASE`]): `NoiseKind` records don't exist yet, so as the player's and the
//!   interaction tables, combat has its own small id range. Removal: once records exist, they resolve record ids.
//! - **Order**: `FixedUpdate`, after `CombatSystems::Apply` and after `AiPerceptionSystems::Hearing`: heard on the
//!   next perception tick (the interaction noises' order). Runs only while `NoiseEvent` exists (an app without the
//!   AI skips it).

use bevy_app::{App, FixedUpdate};
use bevy_ecs::message::Messages;
use bevy_ecs::prelude::*;
use mw_game_core::player::{HOST_KEY, PlayerBody};
use sf_ai::{NoiseKindId, PerceptTarget};
use sf_ai_bevy::{AiActor, AiPerceptClock, AiPerceptionSystems, NoiseEvent};
use sf_combat::GuardResult;
use sf_combat_bevy::{CombatSystems, HitLanded};

use crate::combat::CombatTuning;
use crate::hit_feel::HitSystems;

/// The first [`NoiseKindId`] of the combat kinds: after the interaction table (`mw_interaction_bevy` `KIND_BASE`
/// 0x100), until `NoiseKind` records exist.
// tunables: const (an id table, not a trade-off)
pub const KIND_BASE: u16 = 0x200;

/// The combat kinds, in [`NoiseKindId`] order from [`KIND_BASE`].
// tunables: const (an id table, not a trade-off)
pub const KIND_NAMES: [&str; 2] = ["noise.hit", "noise.clash"];

/// A landed, unguarded hit.
// tunables: const (an id of the table above)
pub const HIT: NoiseKindId = NoiseKindId(KIND_BASE);
/// A guarded hit (held or broken).
// tunables: const (an id of the table above)
pub const CLASH: NoiseKindId = NoiseKindId(KIND_BASE + 1);

/// One landed hit as a perception noise stamped `tick` (module docs); `source` is its credit's percept target.
#[must_use]
pub fn hit_noise(hit: &HitLanded, source: Option<PerceptTarget>, params: &mw_combat::noise::NoiseParams, tick: u64) -> NoiseEvent {
    let guarded = hit.guard != GuardResult::Unguarded;
    NoiseEvent {
        tick,
        at: hit.point,
        space: None,
        kind: if guarded { CLASH } else { HIT },
        loudness_m: params.reach(guarded),
        source,
        reveals_source: source.is_some(),
        notify: None,
    }
}

/// This tick's landed hits, reported to perception.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn report_hits(
    tuning: Res<CombatTuning>,
    clock: Option<Res<AiPerceptClock>>,
    players: Query<(), With<PlayerBody>>,
    actors: Query<&AiActor>,
    mut hits: MessageReader<HitLanded>,
    mut out: MessageWriter<NoiseEvent>,
) {
    let tick = clock.map_or(0, |c| c.tick);
    for hit in hits.read() {
        let source = hit.credit.and_then(|who| {
            if players.contains(who) {
                Some(PerceptTarget::Player(HOST_KEY))
            } else {
                actors.get(who).ok().map(|a| PerceptTarget::Actor(a.0))
            }
        });
        out.write(hit_noise(hit, source, &tuning.noise, tick));
    }
}

/// Adds the reporter (module docs).
pub fn add(app: &mut App) {
    app.add_systems(
        FixedUpdate,
        report_hits
            .in_set(HitSystems)
            .after(CombatSystems::Apply)
            .after(AiPerceptionSystems::Hearing)
            .run_if(resource_exists::<CombatTuning>)
            .run_if(resource_exists::<Messages<HitLanded>>)
            .run_if(resource_exists::<Messages<NoiseEvent>>),
    );
}

#[cfg(test)]
mod tests {
    use bevy_app::App;
    use sf_action::TagId;
    use sf_ai::ActorKey;
    use sf_combat::{Dealt, Side, Tier};
    use sf_coords::WorldPos;

    use super::*;

    #[derive(Resource, Default)]
    struct Heard(Vec<NoiseEvent>);

    fn hit(attacker: Entity, defender: Entity, guard: GuardResult, x: f64) -> HitLanded {
        HitLanded {
            attacker,
            defender,
            hit: 0,
            point: WorldPos::from_f64(bevy_math::DVec3::new(x, 1.0, 0.0)),
            kind: TagId::of("slash"),
            tier: Tier::Small,
            side: Side::Front,
            guard,
            feel: sf_combat::feel::MEDIUM,
            credit: Some(attacker),
            damage: Dealt::default(),
            buildup: Dealt::default(),
            push: 0.0,
            note: None,
            token: None,
            raw: 0.0,
            absorbed: 0.0,
        }
    }

    #[test]
    fn each_landed_hit_is_one_noise_from_its_credit_in_order() {
        let mut app = App::new();
        app.add_message::<HitLanded>().add_message::<NoiseEvent>().init_resource::<CombatTuning>().init_resource::<Heard>();
        add(&mut app);
        app.add_systems(FixedUpdate, (|mut n: MessageReader<NoiseEvent>, mut h: ResMut<Heard>| h.0.extend(n.read().cloned())).after(report_hits));
        let w = app.world_mut();
        let player = w.spawn(PlayerBody).id();
        let npc = w.spawn(AiActor(ActorKey(7))).id();
        let dummy = w.spawn_empty().id();
        w.write_message(hit(player, npc, GuardResult::Unguarded, 1.0));
        w.write_message(hit(npc, player, GuardResult::Held, 2.0));
        w.write_message(hit(dummy, player, GuardResult::Broken, 3.0));
        w.run_schedule(FixedUpdate);
        let p = mw_combat::noise::NoiseParams::default();
        let heard: Vec<_> = app.world().resource::<Heard>().0.iter().map(|n| (n.at, n.kind, n.loudness_m, n.source, n.reveals_source)).collect();
        let at = |x| WorldPos::from_f64(bevy_math::DVec3::new(x, 1.0, 0.0));
        assert_eq!(heard, [
            (at(1.0), HIT, p.hit_m, Some(PerceptTarget::Player(HOST_KEY)), true),
            (at(2.0), CLASH, p.clash_m, Some(PerceptTarget::Actor(ActorKey(7))), true),
            (at(3.0), CLASH, p.clash_m, None, false),
        ]);
    }
}
