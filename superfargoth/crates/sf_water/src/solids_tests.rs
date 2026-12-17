//! A river 10 m wide down an even slope, with things put into it.

use super::*;
use crate::network::{Area, Inflow, Network, NetworkInput, NetworkSettings, Outlet};

const FLOW: f64 = 4.0;
const CELL: f64 = 0.5;

fn terrain(p: DVec2) -> Option<f64> {
    (0.0..=60.0).contains(&p.x).then(|| 2.0 - 0.01 * p.x + 2.0 * (p.y.abs() - 5.0).max(0.0))
}

/// A closed box.
fn block(low: [f64; 3], high: [f64; 3]) -> Solid {
    let vertices = (0..8).map(|i| DVec3::from_array(std::array::from_fn(|k| if i >> k & 1 == 0 { low[k] } else { high[k] }))).collect();
    let triangles = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]].iter().flat_map(|f: &[u32; 4]| [[f[0], f[1], f[2]], [f[0], f[2], f[3]]]).collect();
    Solid { vertices, triangles }
}

/// A heap with four sides and no underside.
fn heap(x: f64, z: f64, half: f64, foot: f64, top: f64) -> Solid {
    let corner = |i: f64, j: f64| DVec3::new(x + i * half, foot, z + j * half);
    Solid { vertices: vec![corner(-1.0, -1.0), corner(1.0, -1.0), corner(1.0, 1.0), corner(-1.0, 1.0), DVec3::new(x, top, z)], triangles: vec![[0, 1, 4], [1, 2, 4], [2, 3, 4], [3, 0, 4]] }
}

fn over(solids: Vec<Solid>) -> SolidGround {
    SolidGround::new(Arc::new(terrain), Arc::new(move |at| Some(SolidTile::new(at, &solids, &terrain, 0.3))), CELL)
}

fn run(ground: &SolidGround) -> Network {
    run_to(ground, None)
}

/// `level`: the sea's at the river's end.
fn run_to(ground: &SolidGround, level: Option<f64>) -> Network {
    let across = |x: f64| Area::Band { from: DVec2::new(x, -4.0), to: DVec2::new(x, 4.0), half_width: 1.0 };
    let drain = Area::Band { from: DVec2::new(58.0, -12.0), to: DVec2::new(58.0, 12.0), half_width: 1.0 };
    let bed = |p: DVec2| ground.at(p).map(|g| g.0);
    let water = Network::solve(&NetworkInput { ground: &bed, inflows: &[Inflow { area: across(3.0), discharge: FLOW }], outlets: &[Outlet { area: drain, level }], pools: &[] }, &NetworkSettings { cell_m: CELL, ..NetworkSettings::default() }).expect("a way out");
    assert!(water.rest.settled, "{:?}", water.rest);
    let out: f64 = water.rest.outflow.iter().sum();
    assert!((out - FLOW).abs() < 0.01 * FLOW, "in {FLOW}, out {out}");
    water
}

#[test]
fn the_river_goes_round_a_block_and_nothing_goes_through() {
    let water = run(&over(vec![block([28.0, 0.0, -2.0], [32.0, 5.0, 2.0])]));
    let inside: Vec<_> = water.cells().filter(|c| (28.0..32.0).contains(&c.centre.x) && c.centre.y.abs() < 2.0).collect();
    assert!(inside.iter().all(|c| c.water.depth == 0.0), "water in the block");
    let section = |x: f64, from: f64, to: f64| water.through(DVec2::new(x, from), DVec2::new(x, to)).abs();
    let (left, right) = (section(30.1, -9.0, 0.1), section(30.1, 0.1, 9.0));
    println!("past the block: {left:.3} + {right:.3} of {FLOW}");
    assert!((left + right - FLOW).abs() < 0.01 * FLOW && left > 1.0 && right > 1.0);
}

/// A harbour at a river's mouth: a pier across it on posts thinner than half a cell, with a deck and a rail, and a rock half
/// sunk where the sea begins. The water rests, nothing races, and it stands no higher behind the pier than without it.
#[test]
fn a_pier_and_a_rock_at_the_sea_do_not_dam_the_river() {
    let mut harbour: Vec<Solid> = (-5..=5).flat_map(|z| [30.0, 33.0].map(|x| (x, f64::from(z)))).map(|(x, z)| block([x - 0.1, 0.0, z - 0.1], [x + 0.1, 4.0, z + 0.1])).collect();
    harbour.push(block([29.5, 3.6, -8.0], [33.5, 3.8, 8.0]));
    harbour.push(block([29.5, 4.4, -8.0], [29.6, 4.5, 8.0]));
    harbour.push(heap(57.5, 1.0, 3.0, 1.0, 3.2));
    let sea = Some(2.4);
    let (bare, water) = (run_to(&over(Vec::new()), sea), run_to(&over(harbour), sea));
    let level = |w: &Network, x: f64| w.sample(DVec2::new(x, 0.25)).expect("water").level;
    let fastest = water.cells().filter(|c| c.water.depth > 0.05).map(|c| c.water.current.length()).fold(0.0, f64::max);
    println!("at rest after {} and {} steps; before the pier {:.3} (bare {:.3}), fastest {fastest:.2}", bare.rest.steps, water.rest.steps, level(&water, 20.0), level(&bare, 20.0));
    assert!((level(&water, 20.0) - level(&bare, 20.0)).abs() < 0.03, "the pier dams it");
    assert!(fastest < 2.0, "{fastest}");
}

#[test]
fn a_rock_under_water_is_bed() {
    // Its foot is in the ground, it has no underside, its top is about 0.2 m over the bed.
    let ground = over(vec![heap(30.0, 0.0, 3.0, 1.2, 1.9)]);
    let (bed, stand) = ground.at(DVec2::new(30.25, 0.25)).expect("ground");
    assert!(bed > 1.8 && bed <= 1.9 && stand.is_some(), "{bed} {stand:?}");
    let water = run(&ground).sample(DVec2::new(30.25, 0.25)).expect("water over it");
    println!("over the rock: {water:?}");
    assert!(water.depth > 0.02 && water.level > 1.9);
}

#[test]
fn a_deck_overhead_and_a_thing_hung_into_the_water_are_nothing() {
    let bare = over(Vec::new());
    // A deck on the banks; a box whose underside is under water but 0.35 m over the bed; one sheet, as a cloth.
    let sheet = Solid { vertices: vec![DVec3::new(10.0, 1.95, -4.0), DVec3::new(16.0, 1.95, -4.0), DVec3::new(13.0, 1.95, 4.0)], triangles: vec![[0, 1, 2]] };
    let ground = over(vec![block([24.0, 3.0, -8.0], [27.0, 3.4, 8.0]), block([40.0, 1.96, -1.0], [42.0, 4.0, 1.0]), sheet]);
    for (x, z) in (0..120).flat_map(|x| (-10..10).map(move |z| (x, z))) {
        let p = (DVec2::new(f64::from(x), f64::from(z)) + 0.5) * CELL;
        assert_eq!(ground.at(p), bare.at(p), "{p}");
    }
}

#[test]
fn a_thin_post_is_no_wall_but_is_told() {
    let ground = over(vec![block([30.1, 0.0, 0.1], [30.35, 5.0, 0.35])]);
    let (bed, stand) = ground.at(DVec2::new(30.25, 0.25)).expect("ground");
    let stand = stand.expect("the post");
    assert!((bed - terrain(DVec2::new(30.25, 0.25)).unwrap()).abs() < 1e-9 && (stand.width - 0.25).abs() < 0.07 && (stand.top - 5.0).abs() < 1e-6, "{bed} {stand:?}");
    // A thicker one that fills its cell is.
    let (bed, _) = over(vec![block([30.0, 0.0, 0.0], [30.5, 5.0, 0.5])]).at(DVec2::new(30.25, 0.25)).expect("ground");
    assert!((bed - 5.0).abs() < 1e-6);
}

#[test]
fn a_tile_is_the_same_after_a_save_and_names_its_edges() {
    let tile = SolidTile::new((-1, 0), &[block([-0.5, 0.0, 3.0], [0.5, 5.0, 4.0])], &|_| Some(1.0), 0.3);
    assert_eq!(tile.raised.len(), 4 * 8, "half of it lies in this tile");
    let read: SolidTile = postcard::from_bytes(&postcard::to_stdvec(&tile).unwrap()).unwrap();
    assert!(read == tile && SolidTile::containing(DVec2::new(-0.1, 3.5)) == (-1, 0));
}
