//! Every landed blow pushes the defender's body (`bevyrrowind/docs/specs/delirium-reactions.md` "Every hit";
//! BG-175, replaces the Medium/Large tier tints of `AN41a`): a landed hit on a fighter (a dummy, the sparring partner,
//! a promoted NPC fighter) asks for a `Stagger` on its animated body carrying the rules' push (`HitLanded::push`, the
//! data formula `mw_combat::push`: the attacker's Strength and skill, the weapon, the defender's footing; never the
//! blade's momentum) at the hit point. Delirium's partial ragdoll takes it as its own `applyImpulse` (the legs on the
//! clip, the upper body gives and comes back); a push past Delirium's hard hit (`partial::HARD_HIT`, 50 N s) breaks it
//! into the full takeover (`mw_delirium_bevy::tint`).
//!
//! - **Who.** The hit's defender's dressed body: its own `CharacterBody` (a promoted NPC fighter) or its avatar
//!   child's (the dummies), the tint's root being that body's animated entity (`CharacterBody::body`). Never the
//!   player (owner 2026-11-26: no physics on the player's own body while it has control, before `AN42`). Beast races
//!   and creatures are asked like anyone; the provider has no body for them, so the framework refuses
//!   (`Unsupported`) and plays the fallback.
//! - **What.** Every reaction tier (Additive, Small, Medium, Large) with a push: `push × mw.tint.hit.scale` N s at the
//!   hit point, from the attacker toward the defender (level; from the hit point inward when the attacker has no
//!   body), intensity 1 (Delirium's own hold), priority `Hit`. A held guard never asks (the guard took it).
//!   Knockdowns and deaths are the full takeover's (`crate::takeover`). Scale 0: no request (the A/B arm).
//! - **Refused** (cap, distance, preset, no provider): the framework kicks the graph's `HitReact` springs with the
//!   same blow (`sf_anim_bevy::tint::play_fallback`), on top of the reaction clip.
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
use crate::hit_feel::HitSystems;

/// Adds the trigger (module docs). Called from [`crate::add`]; a host with the tint seam but no player plugin may
/// call it on its own.
pub fn add(app: &mut App) {
    app.add_systems(
        FixedUpdate,
        request_staggers
            .in_set(HitSystems)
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

/// The push request for a hit on a body at `body` (world), from an attacker at `attacker` (none: from the hit point
/// inward); `None` for a held guard, a knockdown or death, no push, or scale 0.
#[must_use]
pub fn stagger_request(hit: &HitLanded, tuning: &mw_combat::tint::HitTintParams, body: WorldPos, attacker: Option<WorldPos>, defender: WorldPos, tick: u64) -> Option<TintRequest> {
    if hit.guard == GuardResult::Held {
        return None;
    }
    let ns = tuning.push(hit.tier, hit.push)?;
    let point = body.delta_f32(hit.point);
    let dir = attacker.and_then(|a| level_dir(a.delta_f32(defender))).or_else(|| level_dir(hit.point.delta_f32(defender)));
    let impulse = dir.filter(|_| ns > 0.0).map(|d| TintImpulse { point, impulse: d * ns, joint: None });
    let seed = u32::try_from(tick & u64::from(u32::MAX)).unwrap_or(0) ^ u32::from(hit.hit);
    Some(TintRequest {
        impulse,
        direction: dir.unwrap_or(Vec3::ZERO),
        seed,
        ..TintRequest::new(TintKind::Stagger, 1.0, TintPriority::Hit, tick)
    })
}

/// This tick's landed blows on fighters' bodies -> one `TintRequested` each (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn request_staggers(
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
            "hit push: {:.0} N·s asked on {} ({:?} hit, rules' push {:.0} N·s)",
            request.impulse.map_or(0.0, |i| i.impulse.length()),
            cb.body,
            hit.tier,
            hit.push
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

    fn hit(world: &mut World, tier: Tier, guard: GuardResult, point: WorldPos, push: f32) -> HitLanded {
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
            push,
            note: None,
            token: None,
            raw: 0.0,
            absorbed: 0.0,
        }
    }

    /// Spec "Every hit": every reaction tier with a push asks for a `Stagger` carrying the rules' push, from the
    /// attacker toward the defender at the hit point (relative to the body), at Delirium's own hold (intensity 1);
    /// knockdowns, deaths, a held guard and no push ask for nothing.
    #[test]
    fn every_landed_blow_asks_for_its_push_along_the_blow() {
        let mut w = World::new();
        let p = mw_combat::tint::HitTintParams::default();
        let defender = WorldPos::ORIGIN.offset(Vec3::new(10.0, 0.0, 5.0));
        let attacker = Some(defender.offset(Vec3::new(-1.0, 0.0, 0.0)));
        let point = defender.offset(Vec3::new(-0.2, 1.3, 0.0));
        for tier in [Tier::Additive, Tier::Small, Tier::Medium, Tier::Large] {
            let r = stagger_request(&hit(&mut w, tier, GuardResult::Unguarded, point, 42.0), &p, defender, attacker, defender, 7).expect("a push");
            assert_eq!((r.kind, r.priority, r.intensity, r.tick), (TintKind::Stagger, TintPriority::Hit, 1.0, 7), "{tier:?}");
            let blow = r.impulse.expect("a blow");
            assert!((blow.impulse - Vec3::new(42.0, 0.0, 0.0)).length() < 1e-4, "attacker -> defender, the rules' push: {}", blow.impulse);
            assert!((blow.point - Vec3::new(-0.2, 1.3, 0.0)).length() < 1e-4, "relative to the body: {}", blow.point);
            assert!((r.direction - Vec3::X).length() < 1e-4);
        }
        let broken = stagger_request(&hit(&mut w, Tier::Medium, GuardResult::Broken, point, 30.0), &p, defender, None, defender, 7).expect("guard broken");
        assert!((broken.impulse.unwrap().impulse - Vec3::new(30.0, 0.0, 0.0)).length() < 1e-4, "no attacker body: from the hit point inward");
        for tier in [Tier::Knockdown, Tier::Death] {
            assert!(stagger_request(&hit(&mut w, tier, GuardResult::Unguarded, point, 42.0), &p, defender, attacker, defender, 7).is_none(), "{tier:?}");
        }
        assert!(stagger_request(&hit(&mut w, Tier::Large, GuardResult::Held, point, 42.0), &p, defender, attacker, defender, 7).is_none(), "held guard");
        assert!(stagger_request(&hit(&mut w, Tier::Large, GuardResult::Unguarded, point, 0.0), &p, defender, attacker, defender, 7).is_none(), "no push");
    }

    /// Wired, not only declared: the tunables store's value reaches the trigger (`CombatTuning::read_tunables`, the
    /// combat plugin's reader); scale 0 is the A/B arm (no request), 0.5 halves the push.
    #[test]
    fn the_scale_tunable_switches_the_push_off() {
        let mut w = World::new();
        // Beside the body (a level direction: from the hit point inward when there is no attacker).
        let point = WorldPos::ORIGIN.offset(Vec3::new(-0.3, 1.2, 0.0));
        let mut tuning = CombatTuning::default();
        tuning.read_tunables(|d| if d.name() == mw_combat::tint::SCALE.name() { 0.0 } else { d.default_value() });
        assert!(stagger_request(&hit(&mut w, Tier::Large, GuardResult::Unguarded, point, 40.0), &tuning.tint, WorldPos::ORIGIN, None, WorldPos::ORIGIN, 0).is_none());
        tuning.read_tunables(|d| if d.name() == mw_combat::tint::SCALE.name() { 0.5 } else { d.default_value() });
        let r = stagger_request(&hit(&mut w, Tier::Small, GuardResult::Unguarded, point, 40.0), &tuning.tint, WorldPos::ORIGIN, None, WorldPos::ORIGIN, 0).expect("half");
        assert!((r.impulse.unwrap().impulse.length() - 20.0).abs() < 1e-4);
        assert!(crate::combat::live_tunables().any(|d| d.name() == "mw.tint.hit.scale"), "read from the store");
        assert!(crate::combat::live_tunables().any(|d| d.name() == "mw.combat.push.base_ns"), "the push formula too");
    }
}
