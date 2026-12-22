//! Area bursts of target spells end to end, headless: who gets which entries when the readied spell's bolt strikes
//! ([`super::bolts`] "Burst"). The rig is [`super::bolts_tests`]'s over made-up boxes.

#![allow(clippy::float_cmp)]

use bevy_ecs::prelude::*;
use bevy_math::Vec3;
use mw_walkers_bevy::physics::Dead;
use mw_walkers_bevy::walkers::ActorSpace;
use sf_action::{ActionState, CharacterId, CharacterParams, RuleKey};
use sf_action_bevy::{ActionBody, ActionCharacter};
use sf_character_bevy::Character;
use sf_controller::{GroundHit, GroundProbe, MoverParams, ProbeQuery, SurfaceId};
use sf_controller_bevy::Mover;
use sf_coords::WorldPos;
use sf_effects_bevy::Effects;
use sf_records::RecordId;
use sf_tunables_bevy::{SetBy, SetTunable};

use super::bolts_tests::{A_WHOLE_FLIGHT, Rig, at, space};
use crate::effects::test_records::{BURST_SPELL, TARGET_SPELL};

/// What the made-up spell drains: the body hit gets all of it, someone within 10 feet two entries, within 20 one.
const ALL: &[f32] = &[7.0, 10.0, 5.0];
const NEAR: &[f32] = &[10.0, 5.0];
const FAR: &[f32] = &[5.0];
const NOTHING: &[f32] = &[];
/// 10 and 20 feet.
const NEAR_M: f32 = 3.048;
const FAR_M: f32 = 6.096;
/// The test record's flying sphere.
const BOLT_RADIUS: f32 = 0.15;

/// The world: boxes, `(min, max)`; a sphere meets them grown by its radius.
#[derive(Resource, Default)]
struct Boxes(Vec<(Vec3, Vec3)>);

impl GroundProbe for Boxes {
    fn probe(&self, queries: &[ProbeQuery], out: &mut [Option<GroundHit>]) {
        for (q, o) in queries.iter().zip(out) {
            let from = WorldPos::ORIGIN.delta_f32(q.origin);
            let hit = |&(min, max): &(Vec3, Vec3)| {
                let (a, b) = ((min - q.radius - from) / q.dir, (max + q.radius - from) / q.dir);
                let (near, far) = (a.min(b), a.max(b));
                let enter = near.max_element();
                let axis = Vec3::select(near.cmpeq(Vec3::splat(enter)), Vec3::ONE, Vec3::ZERO);
                (enter >= 0.0 && enter <= far.min_element() && enter <= q.max).then_some((enter, axis * -q.dir.signum()))
            };
            *o = self.0.iter().filter_map(hit).min_by(|a, b| a.0.total_cmp(&b.0)).map(|(d, n)| GroundHit::new(q.origin.offset(q.dir * d), n, d, SurfaceId::default()));
        }
    }
}

/// How thick a body's side is, m (`HurtShape::from_capsule`).
fn side() -> f32 {
    MoverParams::default().radius * 0.8
}

fn set(rig: &mut Rig, name: &str, value: bool) {
    rig.app.world_mut().write_message(SetTunable::new(name, value.to_string(), SetBy::Console));
    rig.ticks(1);
}

/// A walker with stats, minding its own business.
fn walker(rig: &mut Rig, feet: Vec3) -> Entity {
    let mover = Mover::new(at(feet), 0.0, MoverParams::default(), WorldPos::ORIGIN);
    let e = rig.app.world_mut().spawn((Character::record("CREA", RecordId::new("rat")), mover)).id();
    rig.ticks(1);
    e
}

/// The magnitudes that landed on `who`, in the spell's order; from one source at most, so nothing landed twice.
fn landed(rig: &Rig, who: Entity) -> Vec<f32> {
    let sources = rig.app.world().get::<Effects>(who).unwrap().active.sources();
    assert!(sources.len() <= 1, "landed {} times", sources.len());
    sources.iter().flat_map(|s| s.effects.iter().map(|e| e.magnitude)).collect()
}

/// Casts and waits a whole flight; no token is left after it.
fn strike(rig: &mut Rig) {
    rig.cast();
    assert_eq!(rig.flying(), 1);
    rig.ticks(A_WHOLE_FLIGHT);
    assert_eq!(rig.flying(), 0, "its token is gone");
}

/// Each entry by its own radius, measured to the bystander's side: 5 cm decide.
#[test]
fn everyone_around_the_body_it_hits_gets_the_entries_that_reach_them() {
    let mut rig = Rig::ahead(BURST_SPELL);
    // The bolt stops where the two touch; beside that point, `d` from it to a bystander's side.
    let z = 10.0 - side() - BOLT_RADIUS;
    let beside = |rig: &mut Rig, sign: f32, d: f32| walker(rig, Vec3::new(sign * (d + side()), 0.0, z));
    let (near, farther) = (beside(&mut rig, 1.0, NEAR_M - 0.05), beside(&mut rig, -1.0, NEAR_M + 0.05));
    let (far, out) = (beside(&mut rig, 1.0, FAR_M - 0.05), beside(&mut rig, -1.0, FAR_M + 0.05));
    strike(&mut rig);
    assert_eq!(landed(&rig, rig.rat), ALL, "the body hit: every entry, once");
    assert_eq!((landed(&rig, near), landed(&rig, farther)), (NEAR.to_vec(), FAR.to_vec()), "its feet are 3.2 m off, its side 3.0");
    assert_eq!((landed(&rig, far), landed(&rig, out)), (FAR.to_vec(), NOTHING.to_vec()));
    assert_eq!(landed(&rig, rig.hero), NOTHING, "10 m away");
}

#[test]
fn a_spell_without_an_area_lands_on_the_body_it_hits_alone() {
    let mut rig = Rig::ahead(TARGET_SPELL);
    let beside = walker(&mut rig, Vec3::new(1.0, 0.0, 10.0));
    strike(&mut rig);
    assert_eq!((landed(&rig, rig.rat), landed(&rig, beside)), (vec![10.0], NOTHING.to_vec()));
}

/// Nobody is hit: the entry without an area lands on no one, the others on this side of the wall.
#[test]
fn a_burst_on_a_wall_spares_whoever_stands_behind_it() {
    for los in [true, false] {
        let mut rig = Rig::over::<Boxes>(BURST_SPELL, Vec3::new(1.5, 0.0, 4.0));
        rig.app.insert_resource(Boxes(vec![(Vec3::new(-20.0, 0.0, 5.0), Vec3::new(20.0, 9.0, 5.3))]));
        let behind = walker(&mut rig, Vec3::new(1.5, 0.0, 6.0));
        set(&mut rig, "combat.delivery.area.los", los);
        strike(&mut rig);
        assert_eq!(landed(&rig, rig.rat), NEAR, "on this side");
        assert_eq!(landed(&rig, behind), if los { NOTHING } else { NEAR }, "behind it, walls shield: {los}");
    }
}

/// Cast at one's own feet: the floor it strikes shields nobody, and the caster is in it, unless the switch says otherwise.
#[test]
fn a_burst_on_the_floor_reaches_the_caster_too_unless_told_not_to() {
    for hits_caster in [true, false] {
        let mut rig = Rig::over::<Boxes>(BURST_SPELL, Vec3::new(0.0, 0.0, 3.0));
        rig.app.insert_resource(Boxes(vec![(Vec3::new(-20.0, -1.0, -20.0), Vec3::new(20.0, 0.0, 20.0))]));
        set(&mut rig, "magic.bolt.burst_hits_caster", hits_caster);
        rig.app.world_mut().get_mut::<ActionCharacter>(rig.body).unwrap().command.view.pitch = -1.0;
        strike(&mut rig);
        assert_eq!(landed(&rig, rig.rat), NEAR);
        assert_eq!(landed(&rig, rig.hero), if hits_caster { NEAR } else { NOTHING }, "{hits_caster}");
    }
}

/// Walkers and action bodies alike.
#[test]
fn corpses_and_those_of_another_worldspace_are_spared() {
    let mut rig = Rig::ahead(BURST_SPELL);
    let around: Vec<Entity> = [(-1.0, 9.0), (1.0, 9.0), (-1.0, 10.5), (1.0, 10.5), (-2.0, 10.0), (2.0, 10.0)].map(|(x, z)| walker(&mut rig, Vec3::new(x, 0.0, z))).to_vec();
    for (id, &e) in (20u64..).zip(&around[3..]) {
        let mover = rig.app.world_mut().entity_mut(e).take::<Mover>().unwrap();
        let character = ActionCharacter::new(CharacterId(id), ActionState::new(RuleKey::of("loco")), CharacterParams::default());
        rig.app.world_mut().entity_mut(e).insert((character, ActionBody::new(mover.loco, mover.params, WorldPos::ORIGIN)));
    }
    for (i, &e) in around.iter().enumerate() {
        let mut e = rig.app.world_mut().entity_mut(e);
        match i % 3 {
            0 => e.insert(Dead),
            1 => e.insert(ActorSpace(space("elsewhere"))),
            _ => e.insert(ActorSpace(space("here"))),
        };
    }
    strike(&mut rig);
    let got: Vec<Vec<f32>> = around.iter().map(|&e| landed(&rig, e)).collect();
    assert_eq!(got, [NOTHING, NOTHING, NEAR, NOTHING, NOTHING, NEAR]);
}

/// Over the horizon: 2 s at 14.3 m/s, then gone beside a bystander.
#[test]
fn a_bolt_that_runs_out_in_the_air_bursts_nowhere() {
    let mut rig = Rig::new(BURST_SPELL, Vec3::new(1.5, 0.0, 28.5));
    strike(&mut rig);
    assert_eq!(landed(&rig, rig.rat), NOTHING);
}
