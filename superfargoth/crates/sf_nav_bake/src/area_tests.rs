//! Which tiles are near a start: on a made-up plain whose origin is not the world's, and a room beside it.

use std::sync::Arc;

use glam::{DVec3, Vec2};
use sf_bake::{BakeError, RunCx};
use sf_nav::{AgentClass, NavLinks};
use sf_nav_recast::{BAKE_TAG, RecastBackend, RecastConfig};

use super::*;
use crate::tests::{HUMANOID, areas, classes};
use crate::{NavBakeConfig, NavGeometrySource, NavRegion, NavTileBounds, NavTileSource};

const ORIGIN: DVec3 = DVec3::new(5000.0, 0.0, -3000.0);

struct Plain;

impl NavGeometrySource for Plain {
    fn regions(&self, _: &WorldspaceId) -> Vec<NavRegion> {
        vec![NavRegion { region: 0, origin: WorldPos::from_f64(ORIGIN), min: Vec2::ZERO, max: Vec2::splat(200.0) }]
    }
    fn tile_input(&self, _: &mut RunCx<'_>, _: &WorldspaceId, _: &AgentClass, _: &NavTileBounds) -> Result<NavTileSource, BakeError> {
        unreachable!("no tile is built")
    }
    fn links(&self, _: &mut RunCx<'_>, _: &WorldspaceId) -> Result<NavLinks, BakeError> {
        unreachable!()
    }
}

#[test]
fn near_is_the_rings_distance_and_a_room_is_whole() {
    let class = classes(0.15, 128).remove(0);
    let size = class.tile_size();
    let backend = RecastBackend::new(RecastConfig::new(vec![class.clone()])).unwrap();
    let cfg = NavBakeConfig { classes: vec![class], areas: areas(), backend_tag: BAKE_TAG.into() };
    let bake = NavBake::new(Arc::new(Plain), Arc::new(backend), cfg).unwrap();
    let (plain, room) = (WorldspaceId::new("plain"), WorldspaceId::new("room"));
    let near = |ws: &WorldspaceId, areas: &[NavArea]| -> Vec<(i32, i32)> {
        bake.tile_keys(ws, HUMANOID).iter().filter(|k| bake.is_in(k, areas)).map(|k| (k.x, k.z)).collect()
    };
    // The middle of tile (3, 4), its height far off: only the ground distance counts.
    let at = WorldPos::from_f64(ORIGIN + DVec3::new(f64::from(3.5 * size), 900.0, f64::from(4.5 * size)));
    let around = |radius| [NavArea::Around { ws: plain.clone(), at, radius }];
    assert_eq!(near(&plain, &around(0.0)), [(3, 4)]);
    assert_eq!(near(&plain, &around(0.6 * size)), [(2, 4), (3, 3), (3, 4), (3, 5), (4, 4)]);
    assert_eq!(near(&plain, &around(0.8 * size)).len(), 9);
    assert!(near(&room, &around(1e6)).is_empty(), "another world");
    let all = bake.tile_keys(&room, HUMANOID).len();
    assert_eq!(near(&room, &[NavArea::Whole(room.clone())]).len(), all);
    assert!(near(&plain, &[NavArea::Whole(room.clone())]).is_empty() && near(&plain, &[]).is_empty());
}

#[test]
fn the_switch_and_the_distance_are_read() {
    let mut t = Tunables::default();
    assert_eq!(start_radius(&t), None);
    t.register_all(TUNABLES).unwrap();
    assert_eq!(start_radius(&t), None, "off until looked at");
    t.set_text(t.id("ai.nav.bake.start_first").unwrap(), "true").unwrap();
    assert_eq!(start_radius(&t), Some(256.0));
    t.set_text(t.id("ai.nav.bake.start_m").unwrap(), "40").unwrap();
    assert_eq!(start_radius(&t), Some(40.0));
}
