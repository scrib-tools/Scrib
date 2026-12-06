//! [`report_shadow_casters`] in a bare `World`: the messages and the caster index it keeps for a
//! scripted run of commits, stream-outs, late tables and promotions (exact), and its cost per call
//! with every cell resident and nothing changed (measurement, perf pass 2026-12-06).

use std::time::Instant;

use bevy::asset::{Assets, Handle};
use bevy::ecs::message::Messages;
use bevy::ecs::schedule::Schedule;
use bevy::prelude::*;
use glam::{Affine3A, IVec3, Vec3};
use sf_scene::{Aabb, InstanceFlags, LodChain, LodLevel, MaterialClass, Sphere, SpaceConfig, StaticCellTable, StaticInstance};
use sf_world::{PlacementId, WorldspaceId};
use sf_world_bevy::{BatchedStaticCasters, StaticCastersChanged, WorldOrigin};

use crate::residency::{PromotePlacement, SceneSpaces, SpaceState};
use crate::shadows::{ReportedCells, report_shadow_casters};
use crate::SceneTableAsset;

fn ws(name: &str) -> WorldspaceId {
    WorldspaceId::new(name)
}

/// A cell table at `origin_cell`: `instances` casters spread over `chains` chains, every other
/// one casting a shadow, its box `-x..x` (so each cell's message is told apart by its size).
fn table(origin_cell: IVec3, x: f32, instances: u32, chains: u16) -> SceneTableAsset {
    let chains = chains.max(1);
    let instances = (0..instances)
        .map(|placement| {
            let center = Vec3::new(f32::from(u16::try_from(placement % 100).unwrap()), 1.0, 2.0);
            StaticInstance {
                placement,
                transform: StaticInstance::rows(&Affine3A::from_translation(center)),
                sphere: Sphere { center, radius: 0.5 },
                chain: placement % u32::from(chains),
                material_override: 0,
                flags: if placement % 2 == 0 { InstanceFlags::CASTS_SHADOW } else { InstanceFlags::empty() },
            }
        })
        .collect();
    let table = StaticCellTable {
        origin_cell,
        aabb: Aabb { min: Vec3::splat(-x), max: Vec3::splat(x) },
        land_min: -1.5,
        layers: 1,
        instances,
        chains: (0..chains)
            .map(|k| LodChain {
                mesh: 0x100 + u64::from(k),
                material: 0xA5A5,
                material_class: MaterialClass::Opaque,
                model: k,
                part: 0,
                levels: vec![LodLevel { first_index: 0, index_count: 600, error: 0.0 }],
            })
            .collect(),
        models: (0..chains).map(|k| format!("meshes/{k:04}.mdl")).collect(),
    };
    SceneTableAsset(table.write().expect("writes"))
}

fn world() -> World {
    let mut world = World::new();
    world.init_resource::<Assets<SceneTableAsset>>();
    world.init_resource::<SceneSpaces>();
    world.init_resource::<ReportedCells>();
    world.init_resource::<BatchedStaticCasters>();
    world.init_resource::<Messages<StaticCastersChanged>>();
    world.init_resource::<Messages<PromotePlacement>>();
    world
}

fn space<'w>(world: &'w mut World, name: &str) -> &'w mut SpaceState {
    world.resource_mut::<SceneSpaces>().into_inner().0.entry(ws(name)).or_insert_with(|| SpaceState::new(SpaceConfig::default(), IVec3::ZERO))
}

/// Makes `cell` of `name` resident with `asset` (none: its table not loaded yet); its handle.
fn commit(world: &mut World, name: &str, cell: IVec3, asset: Option<SceneTableAsset>) -> Handle<SceneTableAsset> {
    let mut assets = world.resource_mut::<Assets<SceneTableAsset>>();
    let handle = match asset {
        Some(a) => assets.add(a),
        None => assets.reserve_handle(),
    };
    space(world, name).tables.insert(cell, handle.clone());
    handle
}

/// One run: the messages it wrote, as `(min.x, max.x)`, sorted.
fn run(world: &mut World, schedule: &mut Schedule) -> Vec<(f32, f32)> {
    schedule.run(world);
    let mut out: Vec<_> = world.resource_mut::<Messages<StaticCastersChanged>>().drain().map(|m| (m.min.x, m.max.x)).collect();
    out.sort_by(|a, b| a.partial_cmp(b).unwrap());
    world.resource_mut::<Messages<PromotePlacement>>().clear();
    out
}

/// Listed spheres per worldspace, every cell.
fn listed(world: &World, name: &str) -> usize {
    world.resource::<BatchedStaticCasters>().spheres_near(Some(&ws(name)), IVec3::ZERO, Vec3::ZERO, 1e9).count()
}

#[test]
fn reports_commits_stream_outs_late_tables_and_promotions_once() {
    let mut world = world();
    let mut schedule = Schedule::default();
    schedule.add_systems(report_shadow_casters);
    world.insert_resource(WorldOrigin::new(Some(ws("a")), IVec3::ZERO));

    // Two committed cells and one whose table has not loaded: the two are reported and listed.
    commit(&mut world, "a", IVec3::new(0, 0, 0), Some(table(IVec3::ZERO, 1.0, 8, 2)));
    commit(&mut world, "a", IVec3::new(1, 0, 0), Some(table(IVec3::ZERO, 2.0, 6, 3)));
    let late = commit(&mut world, "a", IVec3::new(2, 0, 0), None);
    assert_eq!(run(&mut world, &mut schedule), vec![(-2.0, 2.0), (-1.0, 1.0)]);
    assert_eq!(world.resource::<ReportedCells>().0.len(), 2);
    assert_eq!(listed(&world, "a"), 4 + 3);
    let generation = world.resource::<BatchedStaticCasters>().generation();

    // Nothing changed: nothing reported, the index untouched.
    assert!(run(&mut world, &mut schedule).is_empty());
    assert!(run(&mut world, &mut schedule).is_empty());
    assert_eq!(world.resource::<BatchedStaticCasters>().generation(), generation);

    // The late table arrives: reported once, listed.
    world.resource_mut::<Assets<SceneTableAsset>>().insert(late.id(), table(IVec3::ZERO, 3.0, 4, 1)).unwrap();
    assert_eq!(run(&mut world, &mut schedule), vec![(-3.0, 3.0)]);
    assert!(run(&mut world, &mut schedule).is_empty());
    assert_eq!(listed(&world, "a"), 4 + 3 + 2);

    // A cell streams out: reported with the bounds it was reported with, dropped from the index.
    space(&mut world, "a").tables.remove(&IVec3::new(1, 0, 0));
    assert_eq!(run(&mut world, &mut schedule), vec![(-2.0, 2.0)]);
    assert!(run(&mut world, &mut schedule).is_empty());
    assert_eq!(listed(&world, "a"), 4 + 2);

    // A cell recommitted in place after streaming out (BG-72: its batches rewritten) is reported again.
    commit(&mut world, "a", IVec3::new(1, 0, 0), Some(table(IVec3::ZERO, 2.5, 6, 3)));
    assert_eq!(run(&mut world, &mut schedule), vec![(-2.5, 2.5)]);

    // A promotion out of a reported cell: one message around it; out of a cell not resident: none.
    world.write_message(PromotePlacement { worldspace: ws("a"), cell: IVec3::ZERO, placement: PlacementId(0) });
    world.write_message(PromotePlacement { worldspace: ws("a"), cell: IVec3::new(9, 0, 0), placement: PlacementId(0) });
    assert_eq!(run(&mut world, &mut schedule), vec![(-1.0, 1.0)]);

    // Another worldspace's cell is listed but not reported (it is not the rendered one).
    commit(&mut world, "b", IVec3::ZERO, Some(table(IVec3::ZERO, 4.0, 10, 1)));
    assert!(run(&mut world, &mut schedule).is_empty());
    assert_eq!(listed(&world, "b"), 5);
    world.write_message(PromotePlacement { worldspace: ws("b"), cell: IVec3::ZERO, placement: PlacementId(0) });
    assert!(run(&mut world, &mut schedule).is_empty());

    // Every space reset (`reset_scene`): every reported cell goes.
    world.insert_resource(SceneSpaces::default());
    assert_eq!(run(&mut world, &mut schedule), vec![(-3.0, 3.0), (-2.5, 2.5), (-1.0, 1.0)]);
    assert!(world.resource::<ReportedCells>().0.is_empty());
    assert!(world.resource::<BatchedStaticCasters>().is_empty());
}

#[test]
fn without_the_message_it_reads_nothing_and_keeps_no_memory() {
    let mut world = world();
    world.remove_resource::<Messages<StaticCastersChanged>>();
    let mut schedule = Schedule::default();
    schedule.add_systems(report_shadow_casters);
    commit(&mut world, "a", IVec3::ZERO, Some(table(IVec3::ZERO, 1.0, 8, 2)));
    schedule.run(&mut world);
    assert!(world.resource::<ReportedCells>().0.is_empty());
    assert!(world.resource::<BatchedStaticCasters>().is_empty());
}

/// The steady state of a walk: every cell resident, nothing committed, streamed out or promoted.
/// `balmora_walk` holds 117 scene cells (trace 2026-12-06, where the system cost 1.70 ms a frame).
#[test]
#[ignore = "measurement: report_shadow_casters per call, nothing changed"]
fn measure_report_shadow_casters_idle() {
    for (cells, instances, chains) in [(117u32, 200u32, 40u16), (117, 600, 120), (400, 200, 40)] {
        let mut world = world();
        let mut schedule = Schedule::default();
        schedule.add_systems(report_shadow_casters);
        world.insert_resource(WorldOrigin::new(Some(ws("a")), IVec3::ZERO));
        let side = 16;
        for k in 0..cells {
            #[allow(clippy::cast_possible_wrap)]
            let cell = IVec3::new((k % side) as i32, 0, (k / side) as i32);
            commit(&mut world, "a", cell, Some(table(cell, 100.0, instances, chains)));
        }
        assert_eq!(run(&mut world, &mut schedule).len(), cells as usize);
        let calls = 200u32;
        let start = Instant::now();
        for _ in 0..calls {
            schedule.run(&mut world);
        }
        let per_call = start.elapsed() / calls;
        assert!(run(&mut world, &mut schedule).is_empty());
        println!("report_shadow_casters idle: {cells} cells x {instances} instances x {chains} chains: {per_call:?} per call");
    }
}
