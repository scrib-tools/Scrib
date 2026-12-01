//! Combat hits as physics stagger tints (`superfargoth/docs/specs/physics-tint.md` "Hits: bands and combat tiers",
//! `AN41a`; values `mw_combat::tint`): a landed Medium or Large hit on a fighter (a dummy, the sparring partner, a
//! promoted NPC fighter) asks for a `Stagger` on its animated body, so its upper body gives around the blow while
//! the reaction clip, its root motion and its windows play on; the body is back on the clip ~0.5 s later.
//!
//! - **Who.** The hit's defender's dressed body: its own `CharacterBody` (a promoted NPC fighter) or its avatar
//!   child's (the dummies), the tint's root being that body's animated entity (`CharacterBody::body`). Never the
//!   player (owner 2026-11-26: no tint on the player's own body before `AN42`): no request, the clip alone as today.
//!   Beast races and creatures are asked like anyone; the provider has no body for them, so the framework refuses
//!   (`Unsupported`) and plays the fallback (owner rule: they play the fallback).
//! - **What.** Intensity `mw.tint.{medium,large}.intensity` (0: no request, the clip alone: the A/B arm), the blow
//!   `mw.tint.{medium,large}.impulse_ns` at the hit point, from the attacker toward the defender (level; from the hit
//!   point inward when the attacker has no body), priority `Hit`, the profile's regions (UPPER: the hit carries no
//!   struck joint yet). A held guard is no reaction (its tier is `Additive`), so it never asks.
//! - **Refused** (cap, distance, tier, preset, no provider): the framework kicks the graph's `HitReact` springs with
//!   the same blow (`sf_anim_bevy::tint::play_fallback`), on top of the reaction clip.
//! - **Order.** `FixedUpdate`, after `CombatSystems::Apply` (the hits) and before `TintSystems::Admit` (same tick).
//!   Runs only when both message types exist (the app has the tint seam: Delirium, feature `delirium`).

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_log::prelude::*;
use bevy_math::prelude::*;
use sf_action_bevy::{ActionBody, ActionTick};
use sf_anim::tint::{TintImpulse, TintKind, TintPriority, TintRequest};
use sf_anim_bevy::tint::{TintRequested, TintSystems};
use sf_character_bevy::CharacterBody;
use sf_combat::GuardResult;
use sf_combat_bevy::{CombatSystems, HitLanded};
use sf_coords::WorldPos;
use sf_world_bevy::WorldPosOf;

use crate::PlayerBody;
use crate::combat::CombatTuning;

/// Adds the trigger (module docs). Called from [`crate::add`]; a host with the tint seam but no player plugin may
/// call it on its own.
pub fn add(app: &mut App) {
    app.add_systems(
        FixedUpdate,
        request_staggers
            .after(CombatSystems::Apply)
            .before(TintSystems::Admit)
            .run_if(resource_exists::<Messages<HitLanded>>)
            .run_if(resource_exists::<Messages<TintRequested>>),
    );
}

/// The level unit vector from `from` toward `to`, if they are apart.
fn level_dir(v: Vec3) -> Option<Vec3> {
    Vec3::new(v.x, 0.0, v.z).try_normalize()
}

/// The stagger request for a hit on a body at `body` (world), from an attacker at `attacker` (none: from the hit
/// point inward); `None` for a tier that asks for no tint or at intensity 0.
#[must_use]
pub fn stagger_request(hit: &HitLanded, tuning: &mw_combat::tint::HitTintParams, body: WorldPos, attacker: Option<WorldPos>, defender: WorldPos, tick: u64) -> Option<TintRequest> {
    if hit.guard == GuardResult::Held {
        return None;
    }
    let (intensity, ns) = tuning.stagger(hit.tier)?;
    let point = body.delta_f32(hit.point);
    let dir = attacker.and_then(|a| level_dir(a.delta_f32(defender))).or_else(|| level_dir(hit.point.delta_f32(defender)));
    let impulse = dir.filter(|_| ns > 0.0).map(|d| TintImpulse { point, impulse: d * ns, joint: None });
    let seed = u32::try_from(tick & u64::from(u32::MAX)).unwrap_or(0) ^ u32::from(hit.hit);
    Some(TintRequest {
        impulse,
        direction: dir.unwrap_or(Vec3::ZERO),
        seed,
        ..TintRequest::new(TintKind::Stagger, intensity, TintPriority::Hit, tick)
    })
}

/// This tick's Medium and Large hits on fighters' bodies -> one `TintRequested` each (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
fn request_staggers(
    (tuning, tick): (Option<Res<CombatTuning>>, Option<Res<ActionTick>>),
    mut hits: MessageReader<HitLanded>,
    players: Query<(), With<PlayerBody>>,
    places: Query<&ActionBody>,
    bodies: Query<(Entity, &CharacterBody, Option<&ChildOf>)>,
    pos_of: WorldPosOf,
    mut out: MessageWriter<TintRequested>,
) {
    let params = tuning.map(|t| t.tint).unwrap_or_default();
    let tick = tick.map_or(0, |t| u64::from(t.0.0));
    for hit in hits.read() {
        if players.contains(hit.defender) {
            continue;
        }
        // The defender's own dressed body, else its avatar's.
        let own = bodies.get(hit.defender).ok().or_else(|| bodies.iter().find(|b| b.2.is_some_and(|p| p.parent() == hit.defender)));
        let Some((_, cb, _)) = own else { continue };
        let Some(body) = pos_of.get(cb.body) else { continue };
        let defender = places.get(hit.defender).map_or(body, |p| p.loco.position);
        let attacker = places.get(hit.attacker).ok().map(|p| p.loco.position);
        let Some(request) = stagger_request(hit, &params, body, attacker, defender, tick) else { continue };
        info!(
            "hit tint: stagger asked on {} ({:?} hit, intensity {:.2}, {:.0} N·s)",
            cb.body,
            hit.tier,
            request.intensity,
            request.impulse.map_or(0.0, |i| i.impulse.length())
        );
        out.write(TintRequested { root: cb.body, request });
    }
}

#[cfg(test)]
mod tests {
    use bevy_ecs::world::World;
    use sf_action::TagId;
    use sf_combat::{Dealt, Side, Tier};

    use super::*;

    fn hit(world: &mut World, tier: Tier, guard: GuardResult, point: WorldPos) -> HitLanded {
        let attacker = world.spawn_empty().id();
        let defender = world.spawn_empty().id();
        HitLanded {
            attacker,
            defender,
            hit: 1,
            point,
            kind: TagId::of("test.hit"),
            tier,
            side: Side::default(),
            guard,
            feel: TagId::of("test.feel"),
            credit: Some(attacker),
            damage: Dealt::default(),
            buildup: Dealt::default(),
        }
    }

    /// Spec "Hits: bands and combat tiers": Medium and Large ask for a `Stagger` with the tier's intensity and blow,
    /// pushed from the attacker toward the defender at the hit point (relative to the body); other tiers, a held
    /// guard and intensity 0 ask for nothing.
    #[test]
    fn medium_and_large_hits_ask_for_a_stagger_along_the_blow() {
        let mut w = World::new();
        let p = mw_combat::tint::HitTintParams::default();
        let defender = WorldPos::ORIGIN.offset(Vec3::new(10.0, 0.0, 5.0));
        let attacker = Some(defender.offset(Vec3::new(-1.0, 0.0, 0.0)));
        let point = defender.offset(Vec3::new(-0.2, 1.3, 0.0));
        let large = stagger_request(&hit(&mut w, Tier::Large, GuardResult::Unguarded, point), &p, defender, attacker, defender, 7).expect("large");
        assert_eq!((large.kind, large.priority, large.intensity, large.tick), (TintKind::Stagger, TintPriority::Hit, 1.0, 7));
        assert!(large.regions.is_empty(), "the profile's regions (UPPER)");
        let blow = large.impulse.expect("a blow");
        assert!((blow.impulse - Vec3::new(25.0, 0.0, 0.0)).length() < 1e-4, "attacker -> defender, 25 N s: {}", blow.impulse);
        assert!((blow.point - Vec3::new(-0.2, 1.3, 0.0)).length() < 1e-4, "relative to the body: {}", blow.point);
        assert!((large.direction - Vec3::X).length() < 1e-4);
        let medium = stagger_request(&hit(&mut w, Tier::Medium, GuardResult::Broken, point), &p, defender, None, defender, 7).expect("medium");
        assert!((medium.intensity - 0.6).abs() < 1e-6);
        assert!((medium.impulse.unwrap().impulse - Vec3::new(15.0, 0.0, 0.0)).length() < 1e-4, "no attacker body: from the hit point inward");
        for tier in [Tier::Additive, Tier::Small, Tier::Knockdown, Tier::Death] {
            assert!(stagger_request(&hit(&mut w, tier, GuardResult::Unguarded, point), &p, defender, attacker, defender, 7).is_none(), "{tier:?}");
        }
        assert!(stagger_request(&hit(&mut w, Tier::Large, GuardResult::Held, point), &p, defender, attacker, defender, 7).is_none(), "held guard");
    }

    /// Wired, not only declared: the tunables store's value reaches the trigger (`CombatTuning::read_tunables`, the
    /// combat plugin's reader); intensity 0 is the A/B arm (no request).
    #[test]
    fn the_intensity_tunable_switches_the_stagger_off() {
        let mut w = World::new();
        let mut tuning = CombatTuning::default();
        tuning.read_tunables(|d| if d.name() == mw_combat::tint::LARGE_INTENSITY.name() { 0.0 } else { d.default_value() });
        let point = WorldPos::ORIGIN.offset(Vec3::Y);
        assert!(stagger_request(&hit(&mut w, Tier::Large, GuardResult::Unguarded, point), &tuning.tint, WorldPos::ORIGIN, None, WorldPos::ORIGIN, 0).is_none());
        assert!(stagger_request(&hit(&mut w, Tier::Medium, GuardResult::Unguarded, point), &tuning.tint, WorldPos::ORIGIN, None, WorldPos::ORIGIN, 0).is_some());
        assert!(crate::combat::live_tunables().any(|d| d.name() == "mw.tint.large.impulse_ns"), "read from the store");
    }
}
