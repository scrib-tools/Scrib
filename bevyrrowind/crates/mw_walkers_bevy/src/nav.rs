//! The game's navmesh (nav.md `NV4c`, ai-adapter.md "Navigation"): `sf_nav_bevy`'s [`NavPlugin`]
//! with a Recast backend over Morrowind's two agent classes, and its baked ring
//! ([`NavRingPlugin`]) fed from this session's bake store. The world streaming scheduler plans the
//! ring from its own anchors (the player's `Gameplay` streaming anchor, open doors), so nothing
//! here feeds it. Region and classes are `mw_bake::nav`'s, so the ring reads the subjects the bake
//! wrote. Only the humanoid class is kept resident: no actor paths on the large mesh yet.
//!
//! Debug: `nav.draw tiles` draws the resident tiles in the floating origin's frame
//! ([`NavDrawFrame`], from [`WorldOrigin`]); `nav.stats` prints the counts.

use std::collections::BTreeMap;
use std::sync::Arc;

use bevy_app::{App, PostUpdate};
use bevy_ecs::prelude::*;
use bevy_log::{info, warn};
use bevy_camera::Camera;
use bevy_math::Vec3;
use bevy_transform::components::GlobalTransform;
use mw_bake::nav::{HUMANOID, REGION, REGION_ORIGIN, classes};
use sf_bake::{Manifest, ProductKey, Store};
use sf_coords::WorldPos;
use sf_nav::{ClassTiling, RegionFrame, RingLayout};
use sf_nav_bevy::{
    DrawEye, NavCorridorPlugin, NavDrawFrame, NavMeshes, NavPlugin, NavQueryPlugin, NavRingPlugin,
    NavSystems,
};
use sf_nav_recast::{RecastBackend, RecastConfig};
use sf_tunables_bevy::TunablesAppExt;
use sf_world_bevy::{WorldOrigin, WorldOriginSystems};

/// The framework navmesh plugins' tunables this module registers (for the game's tunables catalog).
pub use sf_nav_bevy::corridor::TUNABLES as CORRIDOR_TUNABLES;
pub use sf_nav_bevy::queries::TUNABLES as QUERY_TUNABLES;
pub use sf_nav_bevy::residency::TUNABLES as RING_TUNABLES;
pub use sf_nav_bevy::link_view::TUNABLES as LINK_VIEW_TUNABLES;
/// The navmesh bake's lists (`bevyrrowind bake --set ...`), for the catalog.
pub use mw_ai::nav::TUNABLES as DOOR_TUNABLES;
pub use mw_bake::nav::routes::TUNABLES as ROUTE_JOIN_TUNABLES;
pub use sf_nav::TRAVERSE_TUNABLES;
pub use sf_nav_bake::links::TUNABLES as LINK_BAKE_TUNABLES;
pub use sf_nav_bake::routes::TUNABLES as ROUTE_BAKE_TUNABLES;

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
        .register_tunables(sf_ai_bevy::link_cross::TUNABLES);
}

/// Adds the navmesh and its baked ring. Without baked tiles (an incomplete bake)
/// it logs one line and adds nothing.
pub fn add(app: &mut App, store: Store, manifest: Arc<Manifest>) {
    register(app);
    if !has_tiles(&manifest) {
        info!("nav: the bake has no navmesh tiles: no navmesh this run");
        return;
    }
    let classes = classes();
    let backend = match RecastBackend::new(RecastConfig::new(classes.clone())) {
        Ok(b) => b,
        Err(e) => {
            warn!("nav: no navmesh backend: {e}");
            return;
        }
    };
    let layout = RingLayout {
        classes: classes.iter().filter(|c| c.class.id == HUMANOID).map(ClassTiling::of).collect(),
        regions: BTreeMap::new(),
        default_regions: vec![RegionFrame { region: REGION, origin: REGION_ORIGIN }],
    };
    app.add_plugins((
        NavPlugin,
        NavQueryPlugin,
        NavCorridorPlugin,
        NavRingPlugin { store, manifest, layout },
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
