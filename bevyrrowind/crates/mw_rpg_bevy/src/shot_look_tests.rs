//! What is spawned for a flying arrow, headless, on the rig of [`crate::shot_tests`]: made-up records, models in memory, no
//! picture. How it looks nobody has judged here.

use std::sync::Arc;
use std::time::Duration;

use bevy_asset::Assets;
use bevy_ecs::prelude::*;
use bevy_light::PointLight;
use bevy_math::Vec3;
use bevy_mesh::Mesh;
use bevy_time::{Fixed, Time, TimeUpdateStrategy};
use bevy_transform::components::Transform;
use bevy_world_serialization::WorldAssetRoot;
use big_space::prelude::CellCoord;
use mw_boot_bevy::hot_reload::LiveRecords;
use sf_combat::projectile::{PROJECTILE_KIND, ProjectileSpec};
use sf_combat_bevy::projectile::{ClearProjectiles, Projectiles};
use sf_records::{RecordDb, RecordId};
use sf_shots_bevy::look::{FlightBody, FlightLook, Warned};
use sf_world::WorldspaceId;
use sf_world_bevy::{ActiveWorldspace, WorldspaceRegistry, from_grid};
use tes3::esp::{Weapon, WeaponData, WeaponType};

use crate::cast::bolt_look_tests::drawable;
use crate::shot_look::ArrowLook;
use crate::shot_tests::{Rig, Yard};

const MODEL: &str = "meshes/t/twig.nif";

/// The bow in hand and arrows of a record with `mesh`, in a loaded worldspace; [`MODEL`] is the only file.
fn rig(mesh: &str) -> Rig {
    rig_of(mesh, None)
}

/// The same with arrows that are gone after `life_s`.
fn rig_of(mesh: &str, life_s: Option<f32>) -> Rig {
    let here = WorldspaceId::new("here");
    Rig::with(true, "blunt_twig", |app, db| {
        drawable(app, &[MODEL], &here);
        app.insert_resource(ActiveWorldspace(Some(here.clone())));
        let mut live = RecordDb::new();
        mw_records::register_kinds(&mut live).unwrap();
        live.register_serde::<ProjectileSpec>(PROJECTILE_KIND).unwrap();
        let src = live.add_source("test", &[]);
        let arrow = RecordId::new("arrow");
        let shipped = db.get::<ProjectileSpec>(&arrow).unwrap();
        live.define(src, arrow, ProjectileSpec { life_s: life_s.unwrap_or(shipped.life_s), ..shipped.clone() }).unwrap();
        let data = WeaponData { weapon_type: WeaponType::Arrow, ..Default::default() };
        live.define(src, RecordId::new("blunt_twig"), Weapon { id: "blunt_twig".into(), mesh: mesh.into(), data, ..Default::default() }).unwrap();
        app.insert_resource(LiveRecords(Arc::new(live)));
    })
}

fn all<C: Component + Clone>(rig: &mut Rig) -> Vec<C> {
    rig.app.world_mut().query::<&C>().iter(rig.app.world()).cloned().collect()
}

/// Asserts that every arrow has one look, without a light, and nothing else has one.
fn one_look_each(rig: &mut Rig, what: &str) -> usize {
    let flying = rig.flying();
    let looks = (all::<FlightLook>(rig).len(), all::<ArrowLook>(rig).len(), all::<FlightBody>(rig).len(), all::<PointLight>(rig).len());
    assert_eq!(looks, (flying, flying, flying, 0), "{what}");
    flying
}

#[test]
fn an_arrow_has_its_records_model_in_the_worldspace() {
    let mut rig = rig("t\\Twig.nif");
    assert_eq!(one_look_each(&mut rig, "before the draw"), 0);
    rig.draw(90);
    assert_eq!(one_look_each(&mut rig, "in the air"), 1);
    let models: Vec<_> = all::<WorldAssetRoot>(&mut rig).iter().map(|m| m.0.path().unwrap().to_string()).collect();
    assert_eq!((models, all::<FlightBody>(&mut rig)), (vec![MODEL.to_owned()], vec![FlightBody::Model]));
    let root = rig.app.world().resource::<WorldspaceRegistry>().get(&WorldspaceId::new("here")).unwrap().root;
    let parent = rig.app.world_mut().query_filtered::<&ChildOf, With<ArrowLook>>().single(rig.app.world()).unwrap().parent();
    assert_eq!(parent, root);
    assert!(rig.app.world().resource::<Warned>().0.is_empty());
}

/// Four frames for five ticks, the arrow dropping on its way: always between its last two ticks, its front along the flight.
#[test]
fn it_is_drawn_between_the_ticks_and_tips_over_with_the_drop() {
    let mut rig = rig("t\\Twig.nif");
    rig.app.world_mut().despawn(rig.target);
    rig.app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.25 / 60.0)));
    rig.draw(75);
    let (mut between, mut fronts) = (0, Vec::new());
    while rig.flying() == 1 {
        let world = rig.app.world_mut();
        let (cell, transform) = world.query_filtered::<(&CellCoord, &Transform), With<ArrowLook>>().single(world).map(|(c, t)| (*c, *t)).unwrap();
        let alpha = world.resource::<Time<Fixed>>().overstep_fraction();
        let (_, p) = world.resource::<Projectiles>().0.iter().next().unwrap();
        let expected = p.pos.offset(-p.vel / 60.0 * (1.0 - alpha));
        assert!(expected.delta_f32(from_grid(&cell, &transform)).length() < 1e-2);
        let front = transform.rotation * Vec3::NEG_Z;
        assert!(front.distance(p.vel.normalize()) < 1e-4, "{front} along {}", p.vel);
        between += usize::from((0.2..0.8).contains(&alpha));
        fronts.push(front.y);
        rig.ticks(1);
    }
    assert!(between > 10 && fronts.len() > 20, "{between} of {}", fronts.len());
    assert!(fronts.last().unwrap() < &(fronts[0] - 0.02), "it tips over: {fronts:?}");
}

#[test]
fn it_is_gone_on_the_tick_its_flight_is() {
    type Ends<'a> = (&'a str, &'a dyn Fn(&mut Rig));
    let ends: [Ends; 4] = [
        ("a hit", &|_| {}),
        ("a wall", &|rig| rig.app.world_mut().resource_mut::<Yard>().0 = Some(5.0)),
        ("a clear", &|rig| _ = rig.app.world_mut().write_message(ClearProjectiles)),
        ("expiry", &|rig| {
            // Nothing to hit, and the ground too far for this one's life.
            _ = rig.app.world_mut().despawn(rig.target);
        }),
    ];
    for mesh in ["t\\Twig.nif", ""] {
        for (what, end) in ends {
            let mut rig = rig_of(mesh, (what == "expiry").then_some(0.4));
            rig.draw(90);
            assert_eq!(one_look_each(&mut rig, what), 1);
            end(&mut rig);
            let gone = (0..200).any(|_| {
                rig.ticks(1);
                one_look_each(&mut rig, what) == 0
            });
            assert!(gone, "{what}: it ends");
            rig.ticks(3);
            assert_eq!(rig.app.world().resource::<Assets<Mesh>>().len(), 0, "{what}: nothing left");
        }
    }
}

/// No model in the record, or no such file: a stick along the flight, one warning for any number of arrows.
#[test]
fn without_a_model_it_is_a_thin_stick() {
    for mesh in ["", "t\\not_there.nif"] {
        let mut rig = rig(mesh);
        rig.draw(90);
        // A load fails on another thread: frames without a tick until it has.
        rig.app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::ZERO));
        for _ in 0..1000 {
            if all::<FlightBody>(&mut rig) == [FlightBody::StandIn] {
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
            rig.ticks(1);
        }
        assert_eq!(one_look_each(&mut rig, mesh), 1);
        assert_eq!((all::<FlightBody>(&mut rig), all::<WorldAssetRoot>(&mut rig).len()), (vec![FlightBody::StandIn], 0));
        let meshes = rig.app.world().resource::<Assets<Mesh>>();
        let (_, stick) = meshes.iter().next().expect("the stick");
        let points = stick.attribute(Mesh::ATTRIBUTE_POSITION).unwrap().as_float3().unwrap();
        let half = points.iter().fold(Vec3::ZERO, |m, p| m.max(Vec3::from(*p).abs()));
        assert!(half.z > 10.0 * half.x && half.z > 10.0 * half.y, "long along the front: {half}");
        assert_eq!(rig.app.world().resource::<Warned>().0.len(), 1);
    }
}
