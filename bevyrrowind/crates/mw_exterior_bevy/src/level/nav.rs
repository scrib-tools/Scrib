//! A level's navmesh (slice `AI47b`): its tiles are built at load from the level's own static colliders
//! through the same `nav.tiles` bake as Vvardenfell's (`sf_nav_bake`, Recast), and made resident
//! in [`NavMeshes`], so wander and search plan paths in `level:` scenes. The standard for a small
//! authored space (UE/Unity build the navmesh from level collision in the editor or at load);
//! nothing bakes during play in the open world.
//!
//! [`LevelNavSource`] is the level's `NavGeometrySource`: the triangles of every static collider
//! (`collide`, not a prop), as `level::spawn` gives them to physics, and the baked collision of every `placed`
//! record that is solid ([`solids`], the towns' own rule: movable chairs too, BG-249), in the level worldspace's one
//! nav region (`mw_bake::nav::REGION`, origin the worldspace's). The geometry's digest is the
//! tiles' recorded input (a virtual file, [`GEOMETRY`]), so the level's own store
//! (`<bake store>/level-nav`, apart from the shared bake's trace log) serves a warm load from cache
//! and an edited level re-bakes. Every walking agent of the records, as the baked ring keeps (`mw_walkers_bevy::nav`);
//! no doors. Links between ledges (nav.md "Links") are always on here, whatever the game's bake does:
//! [`LevelNavClasses`].

use std::sync::Arc;
use std::time::Instant;

use bevy::prelude::*;
use sf_bake::{BakeError, Baker, Digest, Inputs, Manifest, ProductKey, RunCx, Store};
use sf_controller::CollisionMesh;
use sf_controller::steps::COLLISION_COOK;
use sf_coords::{WorldPos, WorldTransform};
use sf_level::{Level, Shape};
use sf_nav::{AgentClass, BakedTile, BuildConfig, NavBackend, NavLinks, TileInput, TileKey};
use sf_nav_bake::{NavBake, NavBakeConfig, NavGeometrySource, NavRegion, NavTileBounds, NavTileSource};
use sf_nav_bevy::{NavCorridorPlugin, NavLinkReports, NavMeshes, NavPlugin, NavQueryPlugin};
use sf_nav_recast::{RecastBackend, RecastConfig};
use sf_world::{Placement, PlacementClass, WorldspaceId};

use mw_bake::nav::{GROUND, HUMANOID, LinkMoves, REGION, REGION_ORIGIN, agents, areas, base_classes, build_configs};
use sf_records::RecordDb;
use sf_tunables_bevy::overrides::{OverrideSet, apply_overrides};
use sf_tunables_bevy::{SetBy, Tunables, TunablesAppExt};

/// The virtual input file the tiles record: the level geometry's digest.
pub const GEOMETRY: &str = "level/nav-geometry";

/// A placed record's baked collision and where it stands.
#[derive(Clone, Debug)]
pub struct Solid {
    pub at: WorldTransform,
    pub mesh: Arc<CollisionMesh>,
}

/// The collision of `placed` as a town's bake cuts it out of the navmesh (`mw_bake::nav::is_solid`: furniture, chairs and
/// things too; a door only marks its volume there, so it is left out here).
#[must_use]
pub fn solids(placed: &[Placement], store: &Store, manifest: &Manifest) -> Vec<Solid> {
    let solid = placed.iter().filter(|p| mw_bake::nav::is_solid(p) && p.class != PlacementClass::Door);
    solid
        .filter_map(|p| {
            let bytes = store.get(&manifest.get(COLLISION_COOK, p.model.as_ref()?.as_str())?).ok()?;
            let mesh = CollisionMesh::from_bytes(&bytes).ok().filter(|m| !m.is_empty())?;
            Some(Solid { at: p.transform, mesh: Arc::new(mesh) })
        })
        .collect()
}

/// Lifts each placed record that `stands` (`sf_level::Placed`): the lowest point of its baked collision is at the file's `at`
/// then. One without baked collision keeps its origin there.
pub fn stand(level: &Level, placed: &mut [Placement], store: &Store, manifest: &Manifest) {
    stand_by(level, placed, |model| {
        let mesh = CollisionMesh::from_bytes(&store.get(&manifest.get(COLLISION_COOK, model)?).ok()?).ok()?;
        mesh.positions.iter().map(|p| p[1]).reduce(f32::min)
    });
}

/// [`stand`], with the lowest point of a model under its origin (metres, its scale is 1).
pub(crate) fn stand_by(level: &Level, placed: &mut [Placement], lowest: impl Fn(&str) -> Option<f32>) {
    for (i, _) in level.placed.iter().enumerate().filter(|(_, def)| def.stands) {
        let Some(p) = placed.iter_mut().find(|p| p.id == super::actors::placed_id(&level.name, i)) else { continue };
        if let Some(y) = p.model.as_ref().and_then(|m| lowest(m.as_str())) {
            p.transform.pos = p.transform.pos.offset(Vec3::Y * -y);
        } else {
            warn!("level {}: {} has no baked collision, its origin is where it should stand", level.name, p.base.id);
        }
    }
}

/// A level's static collision, region-local meters (+Y up).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LevelGeometry {
    pub verts: Vec<Vec3>,
    pub tris: Vec<[u32; 3]>,
    /// XZ extent of the vertices (`x`, `z`).
    pub min: Vec2,
    pub max: Vec2,
}

impl LevelGeometry {
    /// Every static collider of `level`: objects with `collide`, minus props (dynamic boxes), as
    /// `level::spawn` inserts them into physics, and its placed `solids`.
    pub fn of(level: &Level, solids: &[Solid]) -> Self {
        let mut g = Self { min: Vec2::splat(f32::MAX), max: Vec2::splat(f32::MIN), ..Self::default() };
        for o in &level.objects {
            if !o.collide || (o.dynamic.is_some() && matches!(o.shape, Shape::Box { .. })) {
                continue;
            }
            let data = o.mesh();
            let at = REGION_ORIGIN.delta_f32(WorldPos::from_f64(o.at.as_dvec3()));
            let rot = o.rotation();
            let base = u32::try_from(g.verts.len()).expect("level vertices fit u32");
            for p in &data.positions {
                let v = at + rot * Vec3::from(*p);
                g.min = g.min.min(v.xz());
                g.max = g.max.max(v.xz());
                g.verts.push(v);
            }
            g.tris.extend(data.triangles().iter().map(|t| t.map(|i| base + i)));
        }
        for s in solids {
            let at = REGION_ORIGIN.delta_f32(s.at.pos);
            let base = u32::try_from(g.verts.len()).expect("level vertices fit u32");
            for p in &s.mesh.positions {
                let v = at + s.at.rotation * (Vec3::from(*p) * s.at.scale);
                g.min = g.min.min(v.xz());
                g.max = g.max.max(v.xz());
                g.verts.push(v);
            }
            g.tris.extend(s.mesh.triangles.iter().map(|t| t.map(|i| base + i)));
        }
        if g.verts.is_empty() {
            g.min = Vec2::ZERO;
            g.max = Vec2::ZERO;
        }
        g
    }

    /// The bytes' digest: vertices then triangles, little-endian.
    pub fn digest(&self) -> Digest {
        let mut bytes = Vec::with_capacity(self.verts.len() * 12 + self.tris.len() * 12);
        for v in &self.verts {
            for c in v.to_array() {
                bytes.extend(c.to_le_bytes());
            }
        }
        for t in &self.tris {
            for i in t {
                bytes.extend(i.to_le_bytes());
            }
        }
        Digest::of(&bytes)
    }

    /// The triangles over `b`, as `mw_bake::nav`'s `push_mesh` cuts a model (whole triangles).
    pub(crate) fn tile_input(&self, b: &NavTileBounds) -> TileInput {
        let mut input = TileInput::default();
        let mut remap = vec![u32::MAX; self.verts.len()];
        for t in &self.tris {
            let [a, bb, c] = t.map(|i| self.verts[i as usize]);
            let (lo, hi) = (a.xz().min(bb.xz()).min(c.xz()), a.xz().max(bb.xz()).max(c.xz()));
            if !b.overlaps(lo, hi) {
                continue;
            }
            let tri = t.map(|i| {
                let slot = &mut remap[i as usize];
                if *slot == u32::MAX {
                    *slot = u32::try_from(input.verts.len()).expect("tile vertices fit u32");
                    input.verts.push(self.verts[i as usize]);
                }
                *slot
            });
            input.tris.push(tri);
            input.tri_areas.push(GROUND);
        }
        input
    }
}

/// The level's `NavGeometrySource`: one region over the geometry, its triangles per tile.
struct LevelNavSource {
    ws: WorldspaceId,
    geometry: Arc<LevelGeometry>,
}

impl NavGeometrySource for LevelNavSource {
    fn regions(&self, ws: &WorldspaceId) -> Vec<NavRegion> {
        if *ws != self.ws || self.geometry.tris.is_empty() {
            return Vec::new();
        }
        vec![NavRegion { region: REGION, origin: REGION_ORIGIN, min: self.geometry.min, max: self.geometry.max }]
    }

    fn tile_input(&self, cx: &mut RunCx<'_>, ws: &WorldspaceId, _class: &AgentClass, bounds: &NavTileBounds) -> Result<NavTileSource, BakeError> {
        // The whole level is one input: any edit re-bakes every tile (a greybox has few).
        cx.file_fingerprint(GEOMETRY)?;
        if *ws != self.ws {
            return Ok(NavTileSource::default());
        }
        Ok(NavTileSource { input: self.geometry.tile_input(bounds), doors: Vec::new() })
    }

    fn links(&self, _cx: &mut RunCx<'_>, _ws: &WorldspaceId) -> Result<NavLinks, BakeError> {
        Ok(NavLinks::default())
    }
}

/// The bake's inputs: only [`GEOMETRY`], fingerprinted by the geometry's digest.
struct LevelInputs(Digest);

impl Inputs for LevelInputs {
    fn file_fingerprint(&self, path: &str) -> Result<Option<Digest>, BakeError> {
        Ok((path == GEOMETRY).then_some(self.0))
    }

    fn read_file(&self, path: &str) -> Result<Vec<u8>, BakeError> {
        Err(BakeError::Other(format!("level nav: no file {path}")))
    }

    fn record_fingerprint(&self, _: &str, _: &str) -> Result<Option<Digest>, BakeError> {
        Ok(None)
    }
}

/// A level's built tiles.
#[derive(Debug, Default)]
pub struct LevelNav {
    /// Tiles with polygons (empty tiles are left out), in subject order, as `BakedTile` blobs.
    pub tiles: Vec<(TileKey, BakedTile)>,
    /// Tiles planned over the level's extent.
    pub planned: usize,
    /// Tiles built this run (the rest came from the store's cache).
    pub built: usize,
    /// Wall time, ms (reported only).
    pub ms: f64,
}

/// What a level's tiles are built with; without it, the shipped agents with no links.
#[derive(Resource, Clone, Debug)]
pub struct LevelNavClasses(pub Vec<BuildConfig>);

/// Gives the levels the walking agents of `db` (the shipped ones without it) and links from the move rules in `vfs` and the
/// run's `ai.nav.link.*` (`sets`; read once, at load). Call before [`add`].
pub fn with_links(app: &mut App, vfs: &sf_vfs::Vfs, sets: &[OverrideSet], db: Option<&RecordDb>) {
    let mut t = Tunables::default();
    t.0.register_all(sf_nav_bake::links::TUNABLES).expect("valid tunables");
    // The walkers' plugin registers them too, before or after.
    app.register_tunables(sf_nav_bake::links::TUNABLES);
    for s in sets {
        // A name of another crate is refused here and judged by the run's own check.
        let _ = apply_overrides(&mut t.0, &s.overrides, SetBy::CommandLine, Some(&s.origin));
    }
    let moves = LinkMoves::new(vfs, &t.0).inspect_err(|e| warn!("nav: levels without links: {e}")).ok();
    // What the records' own check refuses is named where the game's navmesh is added (`mw_walkers_bevy::nav`).
    app.insert_resource(LevelNavClasses(build_configs(&agents(db).list, moves.as_ref())));
}

/// [`build_with`] the shipped agents, without links.
///
/// # Errors
/// As [`build_with`].
pub fn build(level: &Level, solids: &[Solid], ws: &WorldspaceId, store: Store) -> Result<LevelNav, String> {
    build_with(level, solids, ws, store, base_classes())
}

/// Builds the tiles of every class in `classes` for `level` and its placed `solids` in worldspace `ws` with the `nav.tiles` bake over `store`.
///
/// # Errors
/// The backend or bake config is invalid, or a tile failed to build or decode.
pub fn build_with(level: &Level, solids: &[Solid], ws: &WorldspaceId, store: Store, classes: Vec<BuildConfig>) -> Result<LevelNav, String> {
    let started = Instant::now();
    let geometry = Arc::new(LevelGeometry::of(level, solids));
    let mut baker = Baker::new(store, Arc::new(LevelInputs(geometry.digest())));
    let source = Arc::new(LevelNavSource { ws: ws.clone(), geometry });
    let backend = RecastBackend::new(RecastConfig::new(classes.clone())).map_err(|e| e.to_string())?;
    let ids: Vec<_> = classes.iter().map(|c| c.class.id).collect();
    let cfg = NavBakeConfig { classes, areas: areas(), backend_tag: sf_nav_recast::BAKE_TAG.into() };
    let bake = NavBake::new(source, Arc::new(backend), cfg).map_err(|e| e.to_string())?;
    bake.register(&mut baker);
    let keys: Vec<TileKey> = ids.into_iter().flat_map(|class| bake.tile_keys(ws, class)).collect();
    let products: Vec<ProductKey> = keys.iter().map(|k| ProductKey::new(sf_nav_bake::TILES, sf_nav_bake::tile_subject(k))).collect();
    let report = baker.bake(&products);
    if let Some((k, e)) = report.failures().next() {
        return Err(format!("{k}: {e}"));
    }
    let mut tiles = Vec::new();
    for (key, product) in keys.into_iter().zip(&products) {
        let digest = baker.product(product).map_err(|e| e.to_string())?;
        let bytes = baker.store().get(&digest).map_err(|e| format!("{product}: {e}"))?;
        if let Some(tile) = BakedTile::decode(&bytes).map_err(|e| format!("{product}: {e}"))? {
            tiles.push((key, tile));
        }
    }
    let built = baker.step_stats().get(sf_nav_bake::TILES).map_or(0, |s| usize::try_from(s.built).unwrap_or(usize::MAX));
    Ok(LevelNav { tiles, planned: products.len(), built, ms: started.elapsed().as_secs_f64() * 1e3 })
}

/// The level's geometry kept for `nav.draw links`: a tile's link generation run again, with the reasons where
/// there is none. `None` without humanoid tiles in `built_with`, or for a tile that isn't this level's.
pub fn link_reports(geometry: LevelGeometry, ws: &WorldspaceId, built_with: Vec<BuildConfig>) -> Option<NavLinkReports> {
    let cfg = built_with.iter().find(|c| c.class.id == HUMANOID)?.clone();
    let backend = RecastBackend::new(RecastConfig::new(built_with)).ok()?;
    let ws = ws.clone();
    Some(NavLinkReports(Arc::new(move |key| {
        if key.ws != ws || key.class != HUMANOID || key.region != REGION {
            return None;
        }
        let mut input = geometry.tile_input(&NavTileBounds::of(key, &cfg));
        (input.tile_x, input.tile_z) = (key.x, key.z);
        Some(backend.link_report(&input, &cfg, &areas()))
    })))
}

/// Builds the level's tiles at load and makes them resident. Without a navmesh in the app (a bake
/// with no tiles), adds the nav plugins and a Recast backend as `mw_walkers_bevy::nav` does.
pub fn add(app: &mut App, level: &Level, solids: &[Solid], ws: &WorldspaceId, store: &Store) {
    let root = store.root().join("level-nav");
    let built_with = app.world().get_resource::<LevelNavClasses>().map_or_else(base_classes, |c| c.0.clone());
    if built_with.is_empty() {
        warn!("nav: level {}: no navmesh: no walking agent in the records ({})", level.name, sf_nav::agents::KIND);
        return;
    }
    let nav = match Store::open(&root).map_err(|e| format!("{}: {e}", root.display())).and_then(|s| build_with(level, solids, ws, s, built_with.clone())) {
        Ok(nav) => nav,
        Err(e) => {
            warn!("nav: level {}: no navmesh: {e}", level.name);
            return;
        }
    };
    if !app.world().contains_resource::<NavMeshes>() {
        let backend = match RecastBackend::new(RecastConfig::new(built_with.clone())) {
            Ok(b) => b,
            Err(e) => {
                warn!("nav: level {}: no navmesh backend: {e}", level.name);
                return;
            }
        };
        app.add_plugins((NavPlugin, NavQueryPlugin, NavCorridorPlugin)).insert_resource(NavMeshes(Box::new(backend)));
    }
    if let Some(reports) = link_reports(LevelGeometry::of(level, solids), ws, built_with) {
        app.insert_resource(reports);
    }
    let failed = insert(&mut *app.world_mut().resource_mut::<NavMeshes>().0, &nav);
    info!(
        "nav: level tiles {} with {} placed solids in {:.1} ms ({} planned, {} built, {} cached{})",
        nav.tiles.len(),
        solids.len(),
        nav.ms,
        nav.planned,
        nav.built,
        nav.planned.saturating_sub(nav.built),
        if failed > 0 { format!(", {failed} failed to load") } else { String::new() }
    );
}

/// Makes `nav`'s tiles resident; returns how many failed.
pub fn insert(backend: &mut dyn NavBackend, nav: &LevelNav) -> usize {
    let mut failed = 0;
    for (key, tile) in &nav.tiles {
        match backend.add_tile(key.clone(), &tile.blob) {
            Ok(_) | Err(sf_nav::NavError::TileLoaded(_)) => {}
            Err(e) => {
                warn!("nav: level tile {}: {e}", sf_nav_bake::tile_subject(key));
                failed += 1;
            }
        }
    }
    failed
}

#[cfg(test)]
mod tests {
    /// a level's tiles carry links once [`with_links`] ran, and a run's `--set` reaches them.
    #[test]
    fn a_level_gets_links_and_an_override_changes_them() {
        let level = Level::parse(
            r#"(name: "links", cameras: [(name: "overview", eye: (0.0, 45.0, 60.0), target: (0.0, 0.0, 0.0))], objects: [
                (name: "floor", shape: Box(size: (20.0, 1.0, 20.0)), at: (0.0, -1.0, 0.0), material: White),
                (name: "block", shape: Box(size: (6.0, 1.0, 6.0)), at: (0.0, 0.0, 0.0), material: White),
            ])"#,
        )
        .unwrap();
        let rules = sf_vfs::MemSource::new("rules").with(sf_action::BASE_RULES_PATH, sf_action::BASE_RULES.as_str());
        let vfs = sf_vfs::Vfs::builder().mount(rules.with(sf_action::TRAVERSAL_RULES_PATH, sf_action::TRAVERSAL_RULES.as_str())).build();
        let links = |sets: &[OverrideSet]| {
            let mut app = App::new();
            // The game registers the same tunables with its walkers (BG-480: every level stopped at its start).
            app.register_tunables(mw_walkers_bevy::nav::LINK_BAKE_TUNABLES);
            with_links(&mut app, &vfs, sets, None);
            app.register_tunables(mw_walkers_bevy::nav::LINK_BAKE_TUNABLES);
            let built_with = app.world().resource::<LevelNavClasses>().0.clone();
            let dir = tempfile::tempdir().unwrap();
            let nav = build_with(&level, &[], &WorldspaceId::new("level/links"), Store::open(dir.path()).unwrap(), built_with).unwrap();
            let b = RecastBackend::new(RecastConfig::new(base_classes())).unwrap();
            nav.tiles.iter().map(|(_, t)| b.read_tile_blob(&t.blob).unwrap().links.len()).sum::<usize>()
        };
        let all = links(&[]);
        assert!(all >= 24, "a mantle and a drop per metre of a 6 m block: {all}");
        let overrides = vec![sf_tunables_bevy::overrides::parse_set("ai.nav.link.spacing_m=3").unwrap()];
        assert!(links(&[OverrideSet { origin: "--set".into(), overrides }]) < all);
    }

    /// One more record is one more navmesh of the level: two blocks with a 1.2 m gap that only the thin one walks through.
    #[test]
    fn a_level_gets_the_tiles_of_every_agent_in_the_records() {
        let level = Level::parse(
            r#"(name: "gap", cameras: [(name: "overview", eye: (0.0, 45.0, 60.0), target: (0.0, 0.0, 0.0))], objects: [
                (name: "floor", shape: Box(size: (20.0, 1.0, 20.0)), at: (0.0, -1.0, 0.0), material: White),
                (name: "left", shape: Box(size: (9.4, 5.0, 1.0)), at: (-5.3, 0.0, 0.0), material: White),
                (name: "right", shape: Box(size: (9.4, 5.0, 1.0)), at: (5.3, 0.0, 0.0), material: White),
            ])"#,
        )
        .unwrap();
        let mut db = RecordDb::new();
        sf_nav::agents::register_kinds(&mut db).unwrap();
        let source = db.add_source("made up", &[]);
        let text = r#"[
            define(kind: "sf.nav.agent", id: "thin", value: (class: 0, radius: 0.3, height: 1.8, max_climb: 0.4,
                cell_size: 0.15, cell_height: 0.1, tile_cells: 128, detail_spacing: 0.9, detail_error: 0.2)),
            define(kind: "sf.nav.agent", id: "ox", value: (class: 6, radius: 1.0, height: 2.0, max_climb: 0.4,
                cell_size: 0.25, cell_height: 0.1, tile_cells: 64, detail_spacing: 0.9, detail_error: 0.2)),
        ]"#;
        assert!(sf_records::apply_record_file(&mut db, source, text, sf_records::RecordFormat::Ron).unwrap().errors.is_empty());
        let mut app = App::new();
        with_links(&mut app, &sf_vfs::Vfs::builder().build(), &[], Some(&db));
        let classes = app.world().resource::<LevelNavClasses>().0.clone();
        let (dir, ws) = (tempfile::tempdir().unwrap(), WorldspaceId::new("level/gap"));
        let nav = build_with(&level, &[], &ws, Store::open(dir.path()).unwrap(), classes.clone()).unwrap();
        let mut backend = RecastBackend::new(RecastConfig::new(classes)).unwrap();
        assert_eq!(insert(&mut backend, &nav), 0);
        let at = |z: f64| Location::new(ws.clone(), WorldPos::from_f64(bevy::math::DVec3::new(0.0, 0.0, z)));
        let crosses = |class: u8, to: f64| {
            let class = sf_nav::AgentClassId(class);
            let q = PathQuery::new(class, at(-5.0), Goal::Point(at(to)), QueryFilter::for_class(&areas(), class));
            backend.find_path_now(q).unwrap().status == PathStatus::Complete
        };
        assert!(crosses(0, 5.0) && crosses(6, -3.0));
        assert!(!crosses(6, 5.0), "too wide for the gap");
    }

    /// the reports of `nav.draw links` are the baked tiles' own links, and say why there is none elsewhere.
    #[test]
    fn a_levels_link_reports_match_its_tiles() {
        let level = Level::parse(
            r#"(name: "links", cameras: [(name: "overview", eye: (0.0, 45.0, 60.0), target: (0.0, 0.0, 0.0))], objects: [
                (name: "floor", shape: Box(size: (50.0, 1.0, 30.0)), at: (0.0, -1.0, 0.0), material: White),
                (name: "block", shape: Box(size: (6.0, 1.0, 6.0)), at: (0.0, 0.0, 0.0), material: White),
                (name: "tower", shape: Box(size: (4.0, 5.0, 4.0)), at: (12.0, 0.0, 0.0), material: White),
            ])"#,
        )
        .unwrap();
        let rules = sf_vfs::MemSource::new("rules").with(sf_action::BASE_RULES_PATH, sf_action::BASE_RULES.as_str());
        let vfs = sf_vfs::Vfs::builder().mount(rules.with(sf_action::TRAVERSAL_RULES_PATH, sf_action::TRAVERSAL_RULES.as_str())).build();
        let mut app = App::new();
        with_links(&mut app, &vfs, &[], None);
        let built_with = app.world().resource::<LevelNavClasses>().0.clone();
        let ws = WorldspaceId::new("level/links");
        let dir = tempfile::tempdir().unwrap();
        let nav = build_with(&level, &[], &ws, Store::open(dir.path()).unwrap(), built_with.clone()).unwrap();
        let reports = link_reports(LevelGeometry::of(&level, &[]), &ws, built_with).unwrap().0;
        let b = RecastBackend::new(RecastConfig::new(base_classes())).unwrap();
        let mut refused = Vec::new();
        for (key, tile) in &nav.tiles {
            let r = reports(key).expect("the level's own tile").unwrap();
            assert_eq!(r.links.len(), b.read_tile_blob(&tile.blob).unwrap().links.len(), "{key:?}");
            refused.extend(r.refused);
        }
        let near_tower = |why, y: f32| refused.iter().any(|(p, w)| *w == why && (p.x - 12.0).abs() < 4.0 && p.z.abs() < 4.0 && (p.y - y).abs() < 0.3);
        assert!(near_tower(sf_nav::LinkRefusal::TooHigh, 0.0) && near_tower(sf_nav::LinkRefusal::TooDeep, 5.0));
        let elsewhere = TileKey { ws: WorldspaceId::new("elsewhere"), ..nav.tiles[0].0.clone() };
        assert!(reports(&elsewhere).is_none());
    }

    use sf_nav::{Goal, PathQuery, PathStatus, QueryFilter};
    use sf_world::Location;

    use super::*;

    fn perception_lab() -> Level {
        crate::level::find("perception-lab").expect("built-in level").1
    }

    #[test]
    fn perception_lab_gets_a_navmesh_and_a_path_around_the_search_boxes() {
        let level = perception_lab();
        let ws = crate::level::worldspace(&level.name);
        let dir = tempfile::tempdir().unwrap();
        let nav = build(&level, &[], &ws, Store::open(dir.path()).unwrap()).unwrap();
        println!("nav: level tiles {} of {} in {:.1} ms ({} built)", nav.tiles.len(), nav.planned, nav.ms, nav.built);
        // 180 x 100 m floor on 19.2 m humanoid tiles: 10 x 6, every one with floor polygons.
        assert_eq!(nav.planned, 60);
        assert_eq!(nav.tiles.len(), 60);
        assert_eq!(nav.built, 60);

        let mut backend = RecastBackend::new(RecastConfig::new(base_classes())).unwrap();
        assert_eq!(insert(&mut backend, &nav), 0);
        // The search guard's post to the far side of the search boxes (through and around them),
        // across tile borders.
        let at = |x: f64, z: f64| Location::new(ws.clone(), WorldPos::from_f64(bevy::math::DVec3::new(x, 0.0, z)));
        let (from, to) = (at(60.0, 0.0), at(60.0, -16.0));
        let filter = QueryFilter::for_class(&areas(), HUMANOID);
        let r = backend.find_path_now(PathQuery::new(HUMANOID, from.clone(), Goal::Point(to.clone()), filter)).unwrap();
        assert_eq!(r.status, PathStatus::Complete);
        let (first, last) = (r.waypoints.first().unwrap(), r.waypoints.last().unwrap());
        let planar = |a: &Location, b: &Location| a.pos.delta_f32(b.pos).xz().length();
        assert!(planar(first, &from) < 0.05, "start on the mesh: {first:?}");
        assert!(planar(last, &to) < 0.05, "goal on the mesh: {last:?}");
        assert!(r.cost > 16.0, "detours around search-box-3: cost {}", r.cost);

        // A warm load reads every tile from the store's cache.
        let warm = build(&level, &[], &ws, Store::open(dir.path()).unwrap()).unwrap();
        println!("nav: level tiles {} warm in {:.1} ms", warm.tiles.len(), warm.ms);
        assert_eq!((warm.tiles.len(), warm.built), (60, 0));
    }
}
