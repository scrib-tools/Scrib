//! The game's navmesh (nav.md `NV4c`, ai-adapter.md "Navigation"): `sf_nav_bevy`'s [`NavPlugin`]
//! with a Recast backend over the records' walking agents, and its baked ring
//! ([`NavRingPlugin`]) fed from this session's bake store. The world streaming scheduler plans the
//! ring from its own anchors (the player's `Gameplay` streaming anchor, open doors), so nothing
//! here feeds it. Region and agents are `mw_bake::nav`'s, so the ring reads the subjects the bake
//! wrote. Every agent's tiles are kept resident. Tiles the bake left out are built during play ([`GameTiles`]).
//!
//! Debug: `nav.draw tiles` draws the resident tiles in the floating origin's frame
//! ([`NavDrawFrame`], from [`WorldOrigin`]); `nav.stats` prints the counts.

use std::collections::BTreeMap;
use std::sync::Arc;

use bevy_app::{App, PostUpdate};
use bevy_camera::Camera;
use bevy_ecs::prelude::*;
use bevy_log::{info, warn};
use bevy_math::Vec3;
use bevy_transform::components::GlobalTransform;
use mw_bake::nav::live::other_tiles;
use mw_bake::nav::{REGION, REGION_ORIGIN, agents, build_configs};
use sf_bake::{Manifest, ProductKey, Store};
use sf_coords::WorldPos;
use sf_nav::{BuildConfig, ClassTiling, RegionFrame, RingLayout};
use sf_nav_bevy::rebuild::LiveTiles;
use sf_nav_bevy::{
    DrawEye, NavCorridorPlugin, NavDrawFrame, NavMeshes, NavPlugin, NavQueryPlugin, NavRingPlugin,
    NavSystems,
};
use sf_nav_recast::{RecastBackend, RecastConfig};
use sf_records::RecordDb;
use sf_tunables_bevy::TunablesAppExt;
use sf_world_bevy::{WorldOrigin, WorldOriginSystems};

use crate::nav_tiles::GameTiles;

/// The framework navmesh plugins' tunables this module registers (for the game's tunables catalog).
pub use sf_nav_bevy::corridor::TUNABLES as CORRIDOR_TUNABLES;
pub use sf_nav_bevy::queries::TUNABLES as QUERY_TUNABLES;
pub use sf_nav_bevy::arrival::TUNABLES as ARRIVAL_TUNABLES;
pub use sf_nav_bevy::rebuild::TUNABLES as REBUILD_TUNABLES;
pub use sf_nav_bevy::residency::TUNABLES as RING_TUNABLES;
pub use sf_nav_bevy::link_view::TUNABLES as LINK_VIEW_TUNABLES;
pub use sf_nav_bevy::free_place::TUNABLES as FREE_PLACE_TUNABLES;
/// The people's walking class, for whoever asks the mesh for one of them.
pub use mw_bake::nav::{HUMANOID, areas};
/// The navmesh bake's lists (`bevyrrowind bake --set ...`), for the catalog.
pub use mw_bake::nav::routes::TUNABLES as ROUTE_JOIN_TUNABLES;
pub use sf_nav::TRAVERSE_TUNABLES;
pub use sf_nav_bake::area::TUNABLES as AREA_BAKE_TUNABLES;
pub use sf_nav_bake::links::TUNABLES as LINK_BAKE_TUNABLES;
pub use sf_nav_bake::routes::TUNABLES as ROUTE_BAKE_TUNABLES;
/// How near a door an arrival marker is still its approach (`mw_exterior_bevy` registers it; the bake reads its default).
pub const DOOR_APPROACH_TUNABLES: &[&dyn sf_tunables_bevy::AnyDef] = &[&mw_ai::nav::DOOR_APPROACH_M];

/// Whether the manifest holds any `nav.tiles` product.
fn has_tiles(manifest: &Manifest) -> bool {
    manifest
        .products
        .range(ProductKey::new(sf_nav_bake::TILES, "")..)
        .next()
        .is_some_and(|(k, _)| k.step == sf_nav_bake::TILES)
}

/// Declares the lists no plugin of a run does: the bake's, read by `bevyrrowind bake`, and the link
/// crossing's. A tunables file meant for the bake too must not be refused by the game.
fn register(app: &mut App) {
    app.register_tunables(LINK_BAKE_TUNABLES)
        .register_tunables(ROUTE_BAKE_TUNABLES)
        .register_tunables(AREA_BAKE_TUNABLES)
        .register_tunables(sf_ai_bevy::link_cross::TUNABLES);
}

/// What the ring keeps around the player: the tiles of every one of `classes`.
fn layout(classes: &[BuildConfig]) -> RingLayout {
    RingLayout {
        classes: classes.iter().map(ClassTiling::of).collect(),
        regions: BTreeMap::new(),
        default_regions: vec![RegionFrame { region: REGION, origin: REGION_ORIGIN }],
    }
}

/// Adds the navmesh and its baked ring for the walking agents of `db` (the shipped ones without it), and a builder of the
/// tiles the bake left out. An agent whose tiles have another size now than in the bake is left out with a warning. Over a bake
/// that has no tiles and can't have any built (an incomplete one), or without an agent, it logs one line and adds nothing.
pub fn add(app: &mut App, store: Store, manifest: Arc<Manifest>, db: Option<&RecordDb>) {
    register(app);
    let agents = agents(db);
    for (id, why) in &agents.refused {
        warn!("nav: walking agent {:?} left out: {why}", id.as_str());
    }
    if agents.list.is_empty() {
        warn!("nav: no walking agent in the records ({}): no navmesh this run", sf_nav::agents::KIND);
        return;
    }
    let mut classes = build_configs(&agents.list, None);
    // The ring would put the bake's tiles where the records' grid has other places.
    for other in other_tiles(&manifest, &store, &classes) {
        warn!("nav: no navmesh for a walking agent this run: {other}");
        classes.retain(|c| c.class.id != other.agent);
    }
    if classes.is_empty() {
        warn!("nav: no navmesh this run: no walking agent has tiles that fit");
        return;
    }
    let live = match GameTiles::new(manifest.clone(), store.clone(), &classes) {
        Ok(tiles) => Some(Arc::new(tiles) as Arc<dyn LiveTiles>),
        Err(why) if has_tiles(&manifest) => {
            info!("nav: navmesh tiles the bake left out stay missing this run: {why}");
            None
        }
        Err(why) => {
            info!("nav: the bake has no navmesh tiles: no navmesh this run ({why})");
            return;
        }
    };
    let backend = match RecastBackend::new(RecastConfig::new(classes.clone())) {
        Ok(b) => b,
        Err(e) => {
            warn!("nav: no navmesh backend: {e}");
            return;
        }
    };
    let layout = layout(&classes);
    app.add_plugins((
        NavPlugin,
        NavQueryPlugin,
        NavCorridorPlugin,
        NavRingPlugin { store, manifest, layout, live },
    ))
        .insert_resource(NavMeshes(Box::new(backend)))
        .add_systems(PostUpdate, draw_frame.after(WorldOriginSystems).before(NavSystems::Draw));
}

/// Debug draw in the floating origin's frame, active worldspace only, seen from the player's camera.
fn draw_frame(
    origin: Option<Res<WorldOrigin>>,
    cameras: Query<(&Camera, &GlobalTransform), Without<sf_view_bevy::Offscreen>>,
    mut frame: ResMut<NavDrawFrame>,
) {
    let Some(o) = origin else {
        return;
    };
    let eye = cameras.iter().filter(|(c, _)| c.is_active).max_by_key(|(c, _)| c.order);
    let eye = eye.map(|(_, t)| DrawEye { at: t.translation(), facing: t.rotation() });
    frame.set_if_neq(NavDrawFrame { worldspace: o.worldspace.clone(), origin: WorldPos::new(o.cell, Vec3::ZERO), eye });
}

#[cfg(test)]
mod tests {
    use sf_bake::Digest;

    use super::*;

    #[test]
    fn a_run_takes_a_tunables_file_written_for_the_bake() {
        let mut app = App::new();
        let set = |s: &str| sf_tunables_bevy::overrides::parse_set(s).unwrap();
        let overrides = vec![set("ai.nav.link.enabled=true"), set("ai.nav.link.wait_s=3"), set("ai.nav.link.spacing_m=2")];
        let sets = vec![sf_tunables_bevy::overrides::OverrideSet { origin: "a file".into(), overrides }];
        app.add_plugins(sf_tunables_bevy::CommandLineOverrides(sets));
        register(&mut app);
        app.finish();
        assert!(app.world().get_resource::<sf_tunables_bevy::OverrideRefusals>().is_none_or(|r| r.0.is_empty()));
        let t = app.world().resource::<sf_tunables_bevy::Tunables>();
        assert!(t.read(t.id_of(&sf_nav_bake::links::LINK_ENABLED).unwrap()));
    }

    /// A database with these walking agents: (name, class, radius).
    fn db(made_up: &[(&str, u8, f32)]) -> RecordDb {
        let mut db = RecordDb::new();
        sf_nav::agents::register_kinds(&mut db).unwrap();
        let source = db.add_source("made up", &[]);
        for &(name, class, radius) in made_up {
            let def = sf_nav::agents::AgentDef {
                class,
                radius,
                height: 2.0,
                max_climb: 0.4,
                max_slope_deg: None,
                can_swim: false,
                links: false,
                cell_size: 0.5,
                cell_height: 0.2,
                tile_cells: 64,
                detail_spacing: 0.9,
                detail_error: 0.2,
            };
            db.define(source, sf_records::RecordId::new(name), def).unwrap();
        }
        db
    }

    #[test]
    fn the_ring_keeps_every_agent_of_the_records() {
        let of = |db: Option<&RecordDb>| layout(&build_configs(&agents(db).list, None)).classes.iter().map(|c| c.class.0).collect::<Vec<_>>();
        assert_eq!(of(None), [0], "the shipped one");
        assert_eq!(of(Some(&db(&[("ox", 5, 1.0), ("cat", 2, 0.2)]))), [2, 5]);
    }

    #[test]
    fn without_an_agent_there_is_no_navmesh_and_the_game_runs() {
        let mut manifest = Manifest::default();
        manifest.products.insert(ProductKey::new(sf_nav_bake::TILES, "0/0/1/2/ws"), Digest::of(b"x"));
        let dir = std::env::temp_dir().join(format!("scrib-nav-agents-{}", std::process::id()));
        for db in [db(&[]), db(&[("nobody", 0, f32::NAN)])] {
            let mut app = App::new();
            app.add_plugins(sf_tunables_bevy::TunablesPlugin);
            add(&mut app, Store::open(&dir).unwrap(), Arc::new(manifest.clone()), Some(&db));
            assert!(!app.world().contains_resource::<NavMeshes>());
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn tiles_are_found_among_other_steps() {
        let mut m = Manifest::default();
        assert!(!has_tiles(&m));
        let d = Digest::of(b"x");
        m.products.insert(ProductKey::new("nav.links", "ws"), d);
        m.products.insert(ProductKey::new("terrain.tile", "a"), d);
        assert!(!has_tiles(&m));
        m.products.insert(ProductKey::new(sf_nav_bake::TILES, "0/0/1/2/ws"), d);
        assert!(has_tiles(&m));
    }
}
