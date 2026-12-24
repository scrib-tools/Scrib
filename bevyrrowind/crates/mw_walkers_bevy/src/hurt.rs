//! NPCs perceive the hits they take (`MA15b`; ai.md "Stimuli" Damage): each landed hit
//! (`sf_combat_bevy::HitLanded`) is one [`AiDamaged`] for its defender, blamed on the hit's credit
//! (the attacker for a weapon hit). Combat never depends on the AI; this module, like the combat
//! noise (`mw_player_bevy::combat_noise`), is the game reading combat's events for perception.
//!
//! - **Order**: `FixedUpdate`, after `CombatSystems::Apply` and before
//!   [`AiPerceptionSystems::Damage`], which this orders after the combat step: a hit alerts its
//!   defender toward the attacker on the tick it lands, and forces the defender's sight check on
//!   the next tick (the hit's noise is heard on the next tick too).
//! - **Harm** (`AI15a2`): the hit's dealt damage over the defender's max health (combat's `Combatant` vitals), the
//!   threat its hostility builds; 0 for a defender combat gives no health.
//! - A defender without perception (the player, a level's dummies) is skipped by the AI system.

use bevy_app::{App, FixedUpdate};
use bevy_ecs::message::Messages;
use bevy_ecs::prelude::*;
use sf_ai_bevy::{AiDamaged, AiPerceptionSystems};
use sf_combat_bevy::{CombatSystems, Combatant, HitLanded};

/// Adds the bridge (needs `AiSightPlugin`, added by [`crate::sight::add`], for [`AiDamaged`]).
pub fn add(app: &mut App) {
    app.configure_sets(FixedUpdate, AiPerceptionSystems::Damage.after(CombatSystems::Apply))
        .add_systems(
            FixedUpdate,
            report_hits
                .after(CombatSystems::Apply)
                .before(AiPerceptionSystems::Damage)
                .run_if(resource_exists::<Messages<HitLanded>>),
        );
}

/// One landed hit as damage to perception, the defender's max health being `max_health` (module docs).
pub fn hurt(hit: &HitLanded, max_health: Option<f32>) -> AiDamaged {
    let harm = max_health.filter(|&m| m > 0.0).map_or(0.0, |m| (hit.damage.total() / m).max(0.0));
    AiDamaged { victim: hit.defender, by: hit.credit, at: hit.point, harm }
}

/// This tick's landed hits, reported to the defenders' perception.
#[allow(clippy::needless_pass_by_value)]
fn report_hits(mut hits: MessageReader<HitLanded>, fighters: Query<&Combatant>, mut out: MessageWriter<AiDamaged>) {
    out.write_batch(hits.read().map(|h| hurt(h, fighters.get(h.defender).ok().map(|c| c.fighter.vitals.health.max))));
}

#[cfg(test)]
mod tests {
    use bevy_ecs::world::World;
    use sf_action::TagId;
    use sf_combat::{DamageType, Dealt, GuardResult, Side, Tier};
    use sf_coords::WorldPos;

    use super::*;

    fn landed(world: &mut World, damage: &[(DamageType, f32)]) -> HitLanded {
        let attacker = world.spawn_empty().id();
        let defender = world.spawn_empty().id();
        HitLanded {
            attacker,
            defender,
            hit: 0,
            point: WorldPos::ORIGIN,
            kind: TagId::of("test.hit"),
            tier: Tier::default(),
            side: Side::default(),
            guard: GuardResult::default(),
            feel: TagId::of("test.feel"),
            credit: Some(attacker),
            damage: Dealt::from_packet(damage),
            buildup: Dealt::default(),
            push: 0.0,
            note: None,
            token: None,
            raw: 0.0,
            absorbed: 0.0,
        }
    }

    #[test]
    fn a_hit_reports_its_damage_as_a_share_of_the_defenders_max_health() {
        let mut world = World::new();
        let hit = landed(&mut world, &[(DamageType::of("physical"), 12.0), (DamageType::of("fire"), 3.0)]);
        let d = hurt(&hit, Some(60.0));
        assert_eq!((d.victim, d.by, d.at), (hit.defender, Some(hit.attacker), WorldPos::ORIGIN));
        assert!((d.harm - 0.25).abs() < 1e-6, "15 of 60: {}", d.harm);
        assert!(hurt(&hit, None).harm.abs() < f32::EPSILON, "no health: no harm");
        assert!(hurt(&hit, Some(0.0)).harm.abs() < f32::EPSILON, "a zero max never divides");
    }
}
