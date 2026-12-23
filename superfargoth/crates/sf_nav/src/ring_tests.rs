//! nav.md "Streaming": the layout's tile sets and its mapping to the scheduler's grids, and the
//! outcome table, exact. 8 m tiles for class 0 and 16 m for class 1, so the expected sets are
//! worked out by hand in each test. Planning (hysteresis, caps, anchors) is `sf_world`'s grid
//! products, tested there.

use glam::{DVec3, Vec2};
use sf_coords::WorldPos;
use sf_world::{Location, WorldspaceId};

use sf_world::{ProductGrid, ProductTile};

use crate::{
    AgentClassId, ClassTiling, NavRing, RegionFrame, RingCounts, RingLayout, TileKey, TileState,
    tile_distance,
};

const H: AgentClassId = AgentClassId(0);
const L: AgentClassId = AgentClassId(1);

fn ws(name: &str) -> WorldspaceId {
    WorldspaceId::new(name)
}

fn at(ws_name: &str, x: f64, z: f64) -> Location {
    Location::new(ws(ws_name), WorldPos::from_f64(DVec3::new(x, 0.0, z)))
}

fn key(class: AgentClassId, region: u16, x: i32, z: i32) -> TileKey {
    TileKey {
        ws: ws("w"),
        class,
        region,
        x,
        z,
    }
}

fn layout(classes: &[(AgentClassId, f32)]) -> RingLayout {
    RingLayout {
        classes: classes
            .iter()
            .map(|&(class, tile_size)| ClassTiling { class, tile_size })
            .collect(),
        regions: std::collections::BTreeMap::default(),
        default_regions: vec![RegionFrame {
            region: 0,
            origin: WorldPos::ORIGIN,
        }],
    }
}

fn resident(ring: &NavRing) -> Vec<(i32, i32)> {
    ring.resident().map(|k| (k.x, k.z)).collect()
}

#[test]
fn tile_distance_is_zero_inside_and_to_the_nearest_edge_outside() {
    assert!(tile_distance(Vec2::new(4.0, 4.0), 0, 0, 8.0).abs() < f32::EPSILON);
    assert!((tile_distance(Vec2::new(4.0, 4.0), 1, 0, 8.0) - 4.0).abs() < 1e-6);
    assert!((tile_distance(Vec2::new(4.0, 4.0), 1, 1, 8.0) - 32f32.sqrt()).abs() < 1e-6);
    assert!((tile_distance(Vec2::new(4.0, 4.0), -2, 0, 8.0) - 12.0).abs() < 1e-6);
}

#[test]
fn tiles_within_is_nearest_first_per_class_and_region_origin() {
    // (4, 4) in 8 m tiles, radius 5: the tile itself, then its four sides at 4 m in key order;
    // the corners (5.66 m) are out.
    let one = layout(&[(H, 8.0)]);
    assert_eq!(
        one.tiles_within(&at("w", 4.0, 4.0), 5.0),
        vec![
            key(H, 0, 0, 0),
            key(H, 0, -1, 0),
            key(H, 0, 0, -1),
            key(H, 0, 0, 1),
            key(H, 0, 1, 0)
        ]
    );
    // Radius 6 takes the corners too.
    assert_eq!(one.tiles_within(&at("w", 4.0, 4.0), 6.0).len(), 9);

    // Region 3 at (1000, 0, -500) and a 16 m class: the anchor is (4, 4) in the region.
    let mut two = layout(&[(H, 8.0), (L, 16.0)]);
    two.regions.insert(
        ws("w"),
        vec![RegionFrame {
            region: 3,
            origin: WorldPos::from_f64(DVec3::new(1000.0, 0.0, -500.0)),
        }],
    );
    let got = two.tiles_within(&at("w", 1004.0, -496.0), 5.0);
    let class_l: Vec<_> = got.iter().filter(|k| k.class == L).cloned().collect();
    assert_eq!(
        class_l,
        vec![key(L, 3, 0, 0), key(L, 3, -1, 0), key(L, 3, 0, -1)]
    );
    assert_eq!(got.iter().filter(|k| k.class == H).count(), 5);
    assert!(got.iter().all(|k| k.region == 3));
    // Other worldspaces keep the default region.
    assert!(
        two.tiles_within(&at("v", 4.0, 4.0), 1.0)
            .iter()
            .all(|k| k.region == 0)
    );
}

#[test]
fn the_layout_maps_to_one_grid_per_region_and_class() {
    let mut two = layout(&[(H, 8.0), (L, 16.0)]);
    let far = WorldPos::from_f64(DVec3::new(1000.0, 0.0, -500.0));
    two.regions.insert(
        ws("w"),
        vec![
            RegionFrame {
                region: 3,
                origin: far,
            },
            RegionFrame {
                region: 5,
                origin: WorldPos::ORIGIN,
            },
        ],
    );
    let grids = two.product_grids();
    assert_eq!(
        grids.of(&ws("w")),
        &[
            ProductGrid {
                origin: far,
                tile_size: 8.0
            },
            ProductGrid {
                origin: far,
                tile_size: 16.0
            },
            ProductGrid {
                origin: WorldPos::ORIGIN,
                tile_size: 8.0
            },
            ProductGrid {
                origin: WorldPos::ORIGIN,
                tile_size: 16.0
            },
        ]
    );
    assert_eq!(grids.of(&ws("other")).len(), 2);
    // Grid 3 of "w" = region 5, class L; and back.
    let tile = ProductTile {
        ws: ws("w"),
        grid: 3,
        x: -2,
        z: 7,
    };
    let key = two.tile_key(&tile).unwrap();
    assert_eq!(key, key_of(L, 5, -2, 7));
    assert_eq!(two.product_tile(&key), Some(tile.clone()));
    assert_eq!(two.tile_key(&ProductTile { grid: 4, ..tile }), None);
    // Another worldspace: the default region's grids.
    let other = ProductTile {
        ws: ws("v"),
        grid: 0,
        x: 1,
        z: 1,
    };
    assert_eq!(two.tile_key(&other).map(|k| (k.region, k.class)), Some((0, H)));
}

fn key_of(class: AgentClassId, region: u16, x: i32, z: i32) -> TileKey {
    key(class, region, x, z)
}

#[test]
fn the_table_counts_per_worldspace_and_forgets() {
    let mut ring = NavRing::new(layout(&[(H, 8.0)]));
    ring.settle(key(H, 0, 0, 0), TileState::Resident);
    ring.settle(key(H, 0, 1, 0), TileState::Empty);
    ring.settle(key(H, 0, 2, 0), TileState::Failed);
    ring.settle(key(H, 0, 3, 0), TileState::Building);
    ring.settle(
        TileKey {
            ws: ws("inside"),
            ..key(H, 0, 0, 0)
        },
        TileState::Unbaked,
    );
    assert_eq!(
        ring.counts(Some(&ws("w"))),
        RingCounts {
            resident: 1,
            empty: 1,
            building: 1,
            failed: 1,
            unbaked: 0
        }
    );
    assert_eq!(ring.counts(None).unbaked, 1);
    assert_eq!(resident(&ring), vec![(0, 0)]);
    assert_eq!(ring.forget(&key(H, 0, 0, 0)), Some(TileState::Resident));
    assert_eq!(ring.state(&key(H, 0, 0, 0)), None);
    ring.clear();
    assert_eq!(ring.counts(None), RingCounts::default());
}
