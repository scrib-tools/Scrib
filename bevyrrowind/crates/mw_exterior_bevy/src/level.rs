//! Synthetic test levels (TS1, `docs/specs/test-levels.md`): greybox spaces
//! from `levels/<name>.ron` (`sf_level`), opened as `view level:<name>` or a
//! `scenes.ron` entry with `level:`.
//!
//! A level is its own worldspace (`level/<name>`) in the streamed viewer
//! (`exterior.rs`), so the sky (fixed hour), clouds, fog, wind, physics,
//! BRP, the F1 A/B keys and `--screenshot` all work unchanged. Its
//! streaming index is empty ([`LevelIndex`], layered over the bake's), so
//! nothing of Vvardenfell streams in; the greybox is spawned directly: one
//! mesh per primitive under the worldspace root and the same triangles as a
//! `Fixed` mesh collider on the `STATIC` layer, as world statics get from
//! their `collision.cook`. Not a separate app: actors, walkers and items come
//! with the viewer (TS1 part 2 spawns actors through the level's index).

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::Instant;

use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::RenderLayers;
use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use mw_player_bevy::{FocusBodies, FocusBody};
use sf_controller::{CollisionMesh, SurfaceId, SurfaceNames};
use sf_controller_bevy::Surfaces;
use sf_coords::{WorldPos, WorldTransform};
use sf_interaction_bevy::{DoorBodies, DoorBody, DoorPivot, InteractionData, Mover, Movers, Resolved};
use sf_level::{Level, Material, Shape};
use sf_physics::{BodyDesc, BodyId, BodyKind, Layer, MeshShape, ShapeRef};
use sf_physics_bevy::{Physics, PhysicsBody, PhysicsStreaming};
use sf_world::{IndexParams, IndexReader, MemoryIndex, Placement, WorldIndex, WorldspaceId, build_directory, build_pages};
use sf_world_bevy::big_space::prelude::CellCoord;
use sf_app_bevy::WorldAlive;
use sf_app_bevy::bevy_state::prelude::{OnEnter, OnExit};
use sf_world_bevy::{Streaming, StreamingSystems, TravelArrived, WorldIndexSource, WorldspaceRegistry, to_grid};

pub mod actors;
pub mod ai_lab;
pub mod ai_lab_data;
pub mod cloud_lab;
pub mod day;
pub mod effects;
pub mod nav;
mod pack;
pub mod rock_lab;
pub mod kit;
mod link_names;
pub mod screen_edges_lab;
pub mod shadow_lab;
pub mod talk_lab;
pub mod grip_lab;
pub mod held;
pub mod object_use_lab;
pub mod pose_lab;
pub mod texture_lab;
pub mod inventory_lab;
pub mod sparring_drinks;
pub mod sparring_lab;
pub mod steps;
pub mod street_life;
#[cfg(test)]
mod fight_music_tests;
#[cfg(test)]
mod impact_sounds_tests;
#[cfg(test)]
mod sneak_eye_tests;
#[cfg(test)]
mod aim_tests;
#[cfg(test)]
mod touch_lab_tests;
#[cfg(test)]
#[path = "level/throw_tests.rs"]
mod throw_tests;
#[cfg(test)]
mod live;
#[cfg(test)]
mod turns_tests;
#[cfg(test)]
mod village_tests;
#[cfg(test)]
mod climb_lab_tests;
#[cfg(test)]
mod ridge_patch_tests;
pub mod storm_light;
pub mod lightning;
#[cfg(test)]
mod lightning_tests;
#[cfg(test)]
mod storm_light_tests;
#[cfg(test)]
mod valley_fog_tests;
#[cfg(test)]
mod sky_light_tests;
#[cfg(test)]
mod steps_reach_tests;
#[cfg(test)]
mod life_actions_reach_tests;
#[cfg(test)]
mod life_joins_measure_tests;
#[cfg(test)]
mod creature_lab_reach_tests;
pub mod texture_stream_lab;
pub mod water_lab;
pub mod known;
pub mod land;
pub mod scatter;
#[cfg(test)]
mod forest_lab_tests;
pub mod shore;
pub mod terrain;
pub mod standing;
#[cfg(test)]
mod land_tests;
#[cfg(test)]
mod terrain_tests;
#[cfg(test)]
mod beach_lab_tests;
#[cfg(test)]
mod coast_lab_tests;
#[cfg(test)]
mod coast_lab_probe_tests;
#[cfg(test)]
mod swash_lab_probe_tests;
#[cfg(test)]
mod ground_texture_probe_tests;
#[cfg(test)]
mod swash_lab_tests;
#[cfg(test)]
mod archer_tests;
#[cfg(test)]
mod archery_tests;
#[cfg(test)]
mod sparring_heights_tests;
#[cfg(test)]
mod spell_words_tests;
#[cfg(test)]
mod open_sea_tests;

/// `view level:<name>`.
pub const PREFIX: &str = "level:";

/// When `view level:` started: the load time is measured from here.
pub static STARTED: OnceLock<Instant> = OnceLock::new();

/// What the viewer needs to show a level.
pub struct LevelSetup {
    pub level: Arc<Level>,
    pub worldspace: WorldspaceId,
    /// The level's actors and the walk-mode player, resolved against the records.
    pub actors: Arc<[actors::ActorSetup]>,
    /// The level's `placed` records as world placements (`actors::resolve_placed`).
    pub placed: Vec<Placement>,
    /// The collision of the solid ones, cut out of the navmesh ([`nav::solids`]).
    pub solids: Vec<nav::Solid>,
    /// The texture lab's swatches and models (`level:texture-lab`, or any level with `--lab-textures` / `--lab-models`).
    pub texture_lab: Option<texture_lab::LabContent>,
    /// The rock lab's textures (`level:rock-lab`, rockgen RG-3).
    pub rock_lab: Option<rock_lab::RockLabContent>,
    /// The start camera's name ([`pick_camera`]): a lab can hold its conditions for one view.
    pub camera: String,
}

/// The level's worldspace id.
pub fn worldspace(name: &str) -> WorldspaceId {
    WorldspaceId::new(&format!("level/{name}"))
}

/// WL-1 (test-levels.md "Water lab"): a level with `water` as the water adapter reads a flooded
/// worldspace (no terrain, its `sea_level` at the plane), so `mw_environment_bevy::water::add`
/// gives it the CPU pool and the drawn pool of a flooded interior; `None` for a dry level.
pub fn water_worldspace(setup: &LevelSetup) -> Option<(WorldspaceId, sf_world::Worldspace)> {
    let water = setup.level.water?;
    let mut ws = sf_world::Worldspace::new(setup.worldspace.as_str());
    ws.has_terrain = false;
    ws.sea_level = Some(water.level);
    Some((setup.worldspace.clone(), ws))
}

/// A level with a `sea` has the one sea in its own worldspace (`mw_environment_bevy::water::WaterInputs::with_sea`): its
/// level and wind, and the shore of its land sampled on the sea's `cell` over the land's plain (`None` without a land: open
/// sea everywhere). `None` for a level without a sea.
#[must_use]
pub fn sea(setup: &LevelSetup) -> Option<(mw_environment_bevy::water::SeaInput, Option<sf_water::WetMask>)> {
    sea_of(&setup.level, &setup.worldspace)
}

/// [`sea`] of a level in `worldspace`.
#[must_use]
#[allow(clippy::cast_possible_truncation)]
pub fn sea_of(level: &Level, worldspace: &WorldspaceId) -> Option<(mw_environment_bevy::water::SeaInput, Option<sf_water::WetMask>)> {
    let sea = level.sea?;
    let wind = sf_water::WindInput { speed: sea.wind, toward: sea.toward.normalize() };
    let input = mw_environment_bevy::water::SeaInput { worldspace: worldspace.clone(), level: sea.level as f32, wind };
    let mask = level.land.as_ref().map(|land| {
        let (lo, hi) = land.bounds();
        sf_water::WetMask::from_ground(lo, hi, sea.cell, sea.level, |p| land.ground(p))
    });
    Some((input, mask))
}

/// The worldspaces the water adapter reads: `world`'s (the doors' map, never edited), plus a wet
/// level's ([`water_worldspace`]) in a copy, only when there is one.
pub fn water_worldspaces(
    world: &std::collections::BTreeMap<WorldspaceId, sf_world::Worldspace>,
    wet: Option<(WorldspaceId, sf_world::Worldspace)>,
) -> std::borrow::Cow<'_, std::collections::BTreeMap<WorldspaceId, sf_world::Worldspace>> {
    match wet {
        None => std::borrow::Cow::Borrowed(world),
        Some((id, ws)) => {
            let mut all = world.clone();
            all.insert(id, ws);
            std::borrow::Cow::Owned(all)
        }
    }
}

/// The start camera: the level camera `--camera` names (case-insensitive;
/// the flag is then consumed), else the first one, with a raw
/// "ex,ey,ez,tx,ty,tz" flag left for the viewer to apply.
pub fn pick_camera<'a>(level: &'a Level, flag: &mut Option<String>) -> &'a sf_level::CameraDef {
    let named = flag.as_deref().and_then(|p| level.cameras.iter().find(|c| c.name.eq_ignore_ascii_case(p)));
    if named.is_some() {
        *flag = None;
    }
    named.unwrap_or(&level.cameras[0])
}

/// A test level performs every move, with its clip or a stand-in (`perform.stand_ins`, `mw_walkers_bevy::stand_in`),
/// and its walkers and fighters cross navmesh links (`ai.nav.link.walkers`, `.fighters`): on at the preset layer, so a command line or the console still turns it off.
fn stand_ins_on(tunables: Option<ResMut<sf_tunables_bevy::Tunables>>) {
    use sf_ai_bevy::link_cross::{LINK_FIGHTERS, LINK_WALKERS};
    let Some(mut t) = tunables else { return };
    for switch in [&mw_walkers_bevy::stand_in::PERFORM_STAND_INS, &LINK_WALKERS, &LINK_FIGHTERS] {
        if let Ok(id) = t.0.id_of(switch) {
            let _ = t.0.write(id, true, sf_tunables_bevy::sf_tunables::SetBy::Preset);
        }
    }
}

/// `levels/<file>` of a base folder: the file and its path. Read at run time, so a level edited or dropped in while a
/// dev build runs is found.
fn file_text_in(base: &mw_base::BaseFolder, file: &str) -> Option<(PathBuf, String)> {
    let path = format!("levels/{file}");
    let text = base.read(&path).ok()?;
    Some((base.dir().ok()?.join(path), text))
}

/// [`file_text_in`] the game's base folder (`mw_base::GAME`: `bevyrrowind/base/` in a checkout, `base/game` beside the exe).
fn file_text(file: &str) -> Option<(PathBuf, String)> {
    file_text_in(&mw_base::GAME, file)
}

/// The names of the levels in `levels/` of a base folder (every `<name>.ron` that is not a kit), sorted.
pub fn names_in(base: &mw_base::BaseFolder) -> Vec<String> {
    base.files("levels", "ron")
        .iter()
        .filter_map(|f| f.strip_prefix("levels/")?.strip_suffix(".ron"))
        .filter(|n| !Path::new(n).extension().is_some_and(|e| e.eq_ignore_ascii_case("kit")))
        .map(str::to_owned)
        .collect()
}

/// The names of the game's levels, from its folder: there is no list in Rust.
pub fn names() -> Vec<String> {
    names_in(&mw_base::GAME)
}

/// A level by name (`levels/<name>.ron` of the game's base folder) or by `.ron` path; parsed and validated.
pub fn find(name: &str) -> Result<(String, Level), Box<dyn std::error::Error>> {
    find_in(&mw_base::GAME, name)
}

/// [`find`] in a given base folder.
pub fn find_in(base: &mw_base::BaseFolder, name: &str) -> Result<(String, Level), Box<dyn std::error::Error>> {
    let parse = |text: &str, source: &str| Level::parse(text).map_err(|e| format!("{source}: {e}"));
    if Path::new(name).extension().is_some_and(|e| e.eq_ignore_ascii_case("ron")) {
        let text = std::fs::read_to_string(name).map_err(|e| format!("{name}: {e}"))?;
        return Ok((name.to_owned(), parse(&text, name)?));
    }
    let Some((path, text)) = file_text_in(base, &format!("{name}.ron")) else {
        return Err(format!("no level {name:?} (levels/<name>.ron of the base folder; there: {})", names_in(base).join(", ")).into());
    };
    let source = path.display().to_string();
    Ok((source.clone(), parse(&text, &source)?))
}

/// The level's streaming index (its actors and coverage markers:
/// `actors::placements`) over the bake's: the level worldspace has a
/// directory, so streaming settles at once and nothing else streams in.
struct LevelIndex {
    level: MemoryIndex,
    base: Arc<dyn IndexReader>,
}

impl LevelIndex {
    fn new(ws: &WorldspaceId, base: Arc<dyn IndexReader>, placements: Vec<Placement>) -> Self {
        let params = IndexParams::default();
        let (pages, stats) = build_pages(&params, placements, &|_| None);
        let directory = build_directory(ws.clone(), &params, &pages);
        let mut level = MemoryIndex::new();
        level.insert(&WorldIndex { directory, pages, stats });
        Self { level, base }
    }
}

impl IndexReader for LevelIndex {
    fn directory(&self, ws: &WorldspaceId) -> Result<Option<Vec<u8>>, String> {
        match self.level.directory(ws)? {
            Some(d) => Ok(Some(d)),
            None => self.base.directory(ws),
        }
    }

    fn page(&self, ws: &WorldspaceId, page: IVec3) -> Result<Option<Vec<u8>>, String> {
        if self.level.directory(ws)?.is_some() {
            return self.level.page(ws, page);
        }
        self.base.page(ws, page)
    }
}

#[derive(Resource)]
struct ActiveLevel(LevelSetup);

/// Adds the level to the viewer; call after `WorldIndexSource` is inserted and after the game's
/// navmesh (`mw_walkers_bevy::nav::add`): the level's tiles are built from `store` into it (slice `AI47b`).
pub fn add(app: &mut App, setup: LevelSetup, store: &sf_bake::Store) {
    let base = app.world().resource::<WorldIndexSource>().0.clone();
    // Only a level something walks in needs its navmesh (an 8 km cloud lab built ~600 tiles for
    // nobody, minutes at load: owner 2026-11-29).
    if needs_nav(&setup.level, &setup.actors) {
        nav::add(app, &setup.level, &setup.solids, &setup.worldspace, store);
    } else {
        info!("level {}: no actors or walker spawns, no navmesh", setup.level.name);
    }
    let mut placements = actors::placements(&setup.level, &setup.actors);
    placements.extend(setup.placed.iter().cloned());
    actors::add(app, Arc::clone(&setup.actors));
    steps::add(app, &setup.level);
    kit::add(app, Some(&setup.level.name));
    if let Some(content) = setup.texture_lab.clone() {
        texture_lab::add(app, content);
    }
    if let Some(content) = setup.rock_lab.clone() {
        rock_lab::add(app, content);
    }
    if setup.level.name == sparring_lab::LEVEL {
        sparring_lab::add(app);
    }
    pack::add(app, &setup.level);
    if setup.level.name == inventory_lab::LEVEL {
        inventory_lab::add(app, &setup.level);
    }
    if setup.level.name == talk_lab::LEVEL {
        talk_lab::add(app);
    }
    if setup.level.name == grip_lab::LEVEL {
        grip_lab::add(app);
    }
    if setup.level.name == object_use_lab::LEVEL {
        object_use_lab::add(app, object_use_lab::cup_of(&setup.worldspace, &setup.placed));
    }
    if setup.level.name == pose_lab::LEVEL {
        pose_lab::add(app, &setup.level);
    }
    held::add(app, &setup.level);
    sf_level_bevy::points::add(app, &setup.level);
    link_names::add(app, &setup.level);
    known::add(app, &setup.level);
    sparring_drinks::add(app, &setup.level);
    effects::add(app, &setup.level, &setup.worldspace);
    if setup.level.name == ai_lab::LEVEL
        && let Some(lab) = ai_lab::LabParts::of(&setup)
    {
        ai_lab::add(app, lab.cast());
    }
    day::add(app, &setup.worldspace);
    land::add(app, &setup.level, &setup.worldspace, store);
    scatter::add(app, &setup.level);
    shore::add(app, &setup.level);
    standing::add(app, &setup.level, &setup.worldspace);
    if setup.level.name == street_life::LEVEL {
        street_life::add(app, &setup.worldspace);
    }
    if setup.level.name == water_lab::LEVEL {
        water_lab::add(app);
    }
    if setup.level.name == cloud_lab::LEVEL {
        cloud_lab::add(app);
    }
    if setup.level.name == screen_edges_lab::LEVEL {
        screen_edges_lab::add(app);
    }
    if setup.level.name == shadow_lab::NAME {
        shadow_lab::add(app, &setup.camera);
    }
    if setup.level.name == texture_stream_lab::NAME {
        texture_stream_lab::add(app);
    }
    if setup.level.surface_weather {
        app.insert_resource(crate::exterior::LevelSurface);
    }
    app.init_resource::<Surfaces>();
    app.insert_resource(WorldIndexSource(Arc::new(LevelIndex::new(&setup.worldspace, base, placements))))
        .insert_resource(ActiveLevel(setup))
        .add_systems(PreStartup, interior_environment)
        .add_systems(Startup, stand_ins_on)
        // After the viewer's `setup` (its commands applied): it creates the worldspace root.
        .init_resource::<FocusBodies>()
        .add_systems(OnEnter(WorldAlive), (spawn, spawn_lights).chain().after(crate::exterior::WorldSetup))
        .add_systems(Update, orbit_lights)
        .add_systems(Last, report_ready);
    hold(app);
    follow_world(app);
}

/// The level's hook objects are in the interaction index while the world stands, and come back with what a loaded save
/// kept of them: after the main menu, and in place (the cut of the load's fade, once the overlay is the save's).
fn follow_world(app: &mut App) {
    app.add_systems(OnEnter(WorldAlive), sf_level_bevy::points::enter)
        .add_systems(OnExit(WorldAlive), (take_down, sf_level_bevy::points::leave))
        .add_systems(
            Update,
            sf_level_bevy::points::reload
                .after(StreamingSystems::Transition)
                .run_if(|mut arrived: MessageReader<TravelArrived>| arrived.read().filter(|a| a.reload).count() > 0),
        );
}

/// The bodies of the level's objects that are not props: they stand in no cell, so nothing else takes them out.
#[derive(Resource, Debug, Default)]
struct FixedBodies(Vec<BodyId>);

/// The world is left: a level built again must not stand in its old bodies, which the player's ray would meet first.
fn take_down(level: Res<ActiveLevel>, mut aims: ResMut<FocusBodies>, fixed: Option<ResMut<FixedBodies>>, physics: Option<ResMut<Physics>>) {
    aims.clear();
    let (Some(mut fixed), Some(mut physics)) = (fixed, physics) else { return };
    if let Some(world) = physics.world_mut(&level.0.worldspace) {
        for id in fixed.0.drain(..) {
            world.remove(id);
        }
    }
}

/// Labels a level primitive (BRP `world_find_entities_by_name` finds it by its name).
#[derive(Component)]
pub struct LevelObject;

/// A level prop (a dynamic body). `interact`: the level's interaction hook (P11); the index reads it from the
/// level ([`sf_level_bevy::points`]), not from here.
#[derive(Component)]
#[allow(dead_code)] // `interact`: the P11 hook, read by nothing yet
pub struct LevelProp {
    pub interact: Option<String>,
}

/// Which placement the loose object `i` of a level is, when no hook says so: what sticks in it rides that.
pub(crate) fn prop_id(level: &str, i: usize) -> sf_world::PlacementId {
    sf_world::PlacementId::from_key("level", format!("{level}/prop/{i}").as_bytes())
}

/// Tells physics that `body` is `placement`'s.
fn place(streamed: &mut Option<ResMut<PhysicsStreaming>>, ws: &WorldspaceId, placement: Option<sf_world::PlacementId>, body: BodyId) {
    if let (Some(placement), Some(streamed)) = (placement, streamed) {
        streamed.insert_placed(ws, placement, body);
    }
}

/// What an object's own fields ask of its entity.
fn mark(spawned: &mut EntityCommands, object: &sf_level::Object) {
    // Ground and floors the surface layer's shelter maps would otherwise take for a roof.
    if object.no_shelter {
        spawned.insert(sf_surface_bevy::NoSurfaceShelter);
    }
    if let Some(sheet) = held::LevelHeld::of(object) {
        spawned.insert((sheet, sf_sky_bevy::lamp_cache::LampShadowMobility::Movable));
    }
}

/// Moves a mesh's points down, so it sits about its body's center.
fn lower(positions: &mut [[f32; 3]], by_m: f32) {
    for p in positions {
        p[1] -= by_m;
    }
}

#[allow(clippy::too_many_arguments)] // system parameters
fn spawn(
    mut commands: Commands,
    mut registry: ResMut<WorldspaceRegistry>,
    level: Res<ActiveLevel>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut physics: Option<ResMut<Physics>>,
    mut surfaces: ResMut<Surfaces>,
    aims: Option<ResMut<FocusBodies>>,
    mut interaction: Option<ResMut<InteractionData>>,
    mut doors: Option<ResMut<DoorBodies>>,
    mut movers: Option<ResMut<Movers>>,
    mut streamed: Option<ResMut<PhysicsStreaming>>,
) {
    let started = Instant::now();
    let ActiveLevel(LevelSetup { level, worldspace: ws, .. }) = &*level;
    let entry = registry.ensure(&mut commands, ws);
    let grid = images.add(grid_image());
    let mut palette: Vec<(Material, Handle<StandardMaterial>)> = Vec::new();
    let (mut bodies, mut props, mut triangles) = (0, 0, 0);
    let mut fixed = Vec::new();
    // What the player can aim at: each hook object's body, under the placement its def is indexed at (BG-240).
    let mut unread = FocusBodies::default();
    let aims = aims.map_or(&mut unread, ResMut::into_inner);
    aims.clear();
    let points = sf_level_bevy::points::points(level);
    for (i, object) in level.objects.iter().enumerate() {
        let mut data = object.mesh();
        triangles += data.indices.len() / 3;
        let material = paint(&mut palette, object.material, &grid, &mut materials);
        let at = WorldPos::from_f64(object.at.as_dvec3());
        let (cell, mut transform) = to_grid(at);
        transform.rotation = object.rotation();
        let name = object.name.clone().unwrap_or_else(|| format!("level object {i}"));
        // A prop: a dynamic box body about its center (the mesh shifts down
        // to match); `PhysicsBody` writes its pose back to the entity.
        if let (Some(mass), Shape::Box { size }, Some(physics)) = (object.dynamic, &object.shape, physics.as_deref_mut()) {
            let center = at.offset(Vec3::Y * 0.5 * size.y);
            lower(&mut data.positions, 0.5 * size.y);
            let pose = WorldTransform { pos: center, rotation: object.rotation(), scale: Vec3::ONE };
            let desc = BodyDesc::new(BodyKind::Dynamic { asleep: false }, pose, ShapeRef::Box(*size * 0.5), Layer::PROP);
            let id = physics.insert(ws, &BodyDesc { mass: Some(mass), ..desc }.with_surface(surface_of(object, &mut surfaces.0)));
            let point = points.iter().find(|p| p.index == i);
            list_aim(aims, ws, id, point, &name);
            place(&mut streamed, ws, Some(point.map_or_else(|| prop_id(&level.name, i), |p| p.placement)), id);
            let (cell, mut transform) = to_grid(center);
            transform.rotation = object.rotation();
            commands.spawn((
                Name::new(name),
                LevelObject,
                LevelProp { interact: object.interact.clone() },
                Mesh3d(meshes.add(render_mesh(&data))),
                MeshMaterial3d(material),
                cell,
                transform,
                RenderLayers::layer(entry.layer),
                ChildOf(entry.root),
                PhysicsBody { worldspace: ws.clone(), id },
            ));
            props += 1;
            continue;
        }
        let pose = WorldTransform { pos: at, rotation: object.rotation(), scale: Vec3::ONE };
        // One whose def is a door's: its body and its mesh follow the leaf (`sf_interaction_bevy::door_body`).
        let swings = points.iter().find(|p| p.index == i).filter(|p| interaction.as_deref_mut().is_some_and(|data| is_door(data, p)));
        let mut hit = None;
        let mut leaf = swings.map(|_| DoorBody::streamed(ws.clone(), pose));
        if object.collide
            && let Some(physics) = physics.as_deref_mut()
        {
            let mesh = collision(object, &data, &mut surfaces.0);
            if let Some(shape) = MeshShape::new(&mesh) {
                let kind = if leaf.is_some() { BodyKind::Kinematic } else { BodyKind::Fixed };
                let id = physics.insert(ws, &BodyDesc::new(kind, pose, ShapeRef::Mesh(shape), Layer::STATIC));
                if let Some(leaf) = &mut leaf {
                    *leaf = DoorBody::owned(ws.clone(), pose, id);
                }
                let point = points.iter().find(|p| p.index == i);
                list_aim(aims, ws, id, point, &name);
                place(&mut streamed, ws, point.map(|p| p.placement), id);
                hit = Some(id);
                fixed.push(id);
                bodies += 1;
            }
        }
        let mut spawned = commands.spawn((
            Name::new(name),
            LevelObject,
            Mesh3d(meshes.add(render_mesh(&data))),
            MeshMaterial3d(material),
            cell,
            transform,
            RenderLayers::layer(entry.layer),
            ChildOf(entry.root),
        ));
        if let (Some(p), Some(leaf), Some(doors)) = (swings, leaf, doors.as_deref_mut()) {
            doors.insert(p.placement, leaf);
            let origin = at.offset(-transform.translation);
            spawned.insert(DoorPivot { worldspace: ws.clone(), id: p.placement, origin, doorway: middle(&data) });
        } else if let (Some(p), Some(movers)) = (points.iter().find(|p| p.index == i), movers.as_deref_mut()) {
            // One with a def: it moves as its record says (`sf_interaction_bevy::motion`), now or after a live reload.
            let mover = Mover::new(spawned.id(), transform);
            movers.insert(p.placement, if let Some(id) = hit { mover.with_body(ws.clone(), pose, id) } else { mover });
        } else {
            // Level geometry: world statics for the lamp shadows (a lab that animates one marks
            // it movable, `shadow_lab::animate_movers`).
            spawned.insert(sf_sky_bevy::lamp_cache::LampShadowMobility::Static);
        }
        mark(&mut spawned, object);
        if let Some(id) = hit {
            // The console's click finds it by its body: its mesh is the renderer's alone.
            spawned.insert(mw_player_bevy::console_pick::BodyVisual { worldspace: ws.clone(), id });
        }
    }
    spawn_dummies(&mut commands, level, entry.root);
    commands.insert_resource(FixedBodies(fixed));
    info!(
        "level {}: {} objects ({triangles} triangles), {bodies} static colliders, {props} props, {} to aim at, {} actors, spawned in {:.2} ms (F11: player)",
        level.name,
        level.objects.len(),
        aims.len(),
        level.actors.len(),
        started.elapsed().as_secs_f64() * 1e3
    );
}

/// The grid material of `colour`, one per colour of the level (`palette`).
fn paint(
    palette: &mut Vec<(Material, Handle<StandardMaterial>)>,
    colour: Material,
    grid: &Handle<Image>,
    materials: &mut Assets<StandardMaterial>,
) -> Handle<StandardMaterial> {
    if let Some((_, h)) = palette.iter().find(|(m, _)| *m == colour) {
        return h.clone();
    }
    let [r, g, b] = colour.srgb();
    let h = materials.add(StandardMaterial {
        base_color: Color::srgb(r, g, b),
        base_color_texture: Some(grid.clone()),
        perceptual_roughness: 0.85,
        ..StandardMaterial::default()
    });
    palette.push((colour, h.clone()));
    h
}

/// `dummy*` spawns: training dummies (scaffold `TrainingDummy`, combat C1b, `levels/arena.ron`);
/// `sparring*`: sparring dummies that duel the player (combat C2a, C6e, `levels/sparring.ron`).
fn spawn_dummies(commands: &mut Commands, level: &Level, root: Entity) {
    let mut dummies = 0;
    for (s, kind) in level.spawns.iter().filter_map(|s| Some((s, mw_player_bevy::dummy::DummyKind::of_spawn(&s.name)?))) {
        // Level yaw: degrees, 0 faces -z; the mover's 0 faces +z.
        let yaw = s.yaw.to_radians() + std::f32::consts::PI;
        let body = mw_player_bevy::dummy::spawn_kind(commands, dummies, kind, (WorldPos::from_f64(s.at.as_dvec3()), yaw), root);
        if let (Some((weapon, _)), Some((ammo, left))) = (s.carries.first(), s.carries.last()) {
            let quiver = mw_player_bevy::fighter_arms::Quiver { ammo: sf_records::RecordId::new(ammo), left: *left };
            commands.entity(body).insert((InHand(weapon.clone()), quiver));
        }
        dummies += 1;
    }
    if dummies > 0 {
        info!("level {}: {dummies} dummies (training and sparring)", level.name);
    }
}

/// Whether the def that hook object `p` names is a swing door's. Asked once, as the level is built: a def that becomes
/// one in a live reload swings after the next start.
fn is_door(data: &mut InteractionData, p: &sf_level_bevy::points::Point) -> bool {
    matches!(data.resolve(&p.facts(), None), Resolved::Data(d) if d.def.door().is_some())
}

/// The middle of a mesh's bounds.
fn middle(data: &sf_level::MeshData) -> Vec3 {
    let (low, high) = data.positions.iter().map(|p| Vec3::from(*p)).fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(a, b), p| (a.min(p), b.max(p)));
    if low.is_finite() { (low + high) * 0.5 } else { Vec3::ZERO }
}

/// The body `id` of a hook object (`point`) is one the player can aim at.
fn list_aim(aims: &mut FocusBodies, ws: &WorldspaceId, id: BodyId, point: Option<&sf_level_bevy::points::Point>, name: &str) {
    if let Some(p) = point {
        aims.insert(ws, id, FocusBody { placement: p.placement, record: p.def.as_str().to_owned(), fallback: name.to_owned() });
    }
}

/// What a dummy holds instead of the level's `player_held`: the first item its spawn point `carries`.
#[derive(Component)]
struct InHand(String);

/// [`equip_player`], then the player's own gear: what they have on (`player_worn`) takes its place in their hands.
fn hold(app: &mut App) {
    app.add_systems(Update, equip_player.before(mw_rpg_bevy::item_use::hold_equipped));
}

/// The level's `player_held` items are the player's equipment (each new avatar; CB-3): its
/// weapon shows while drawn (F). A sparring dummy (C2a) holds the same, or its own ([`InHand`]), always drawn.
#[allow(clippy::type_complexity)] // system parameters
fn equip_player(
    mut commands: Commands,
    level: Res<ActiveLevel>,
    avatars: Query<(Entity, Option<&ChildOf>), Or<(Added<mw_game_core::player::PlayerAvatar>, Added<mw_player_bevy::dummy::SparringAvatar>)>>,
    own: Query<&InHand>,
) {
    for (avatar, body) in &avatars {
        let own = body.and_then(|b| own.get(b.parent()).ok());
        let held = own.map_or_else(|| level.0.level.player_held.clone(), |own| vec![own.0.clone()]);
        if held.is_empty() {
            continue;
        }
        commands.entity(avatar).insert(mw_actors_bevy::held::EquippedHeld(held));
    }
}

/// A light of the level's [`sf_level::LightRig`] (its index in [`sf_level::LightRig::positions`]).
#[derive(Component)]
pub struct LabLight(usize);

/// The rig's lights through the game's own path (`mw_assets::lights::spawn_light`: the
/// calibration's range and power for the radius, `BudgetedShadow`, so the point-shadow budget,
/// contact shadows and the shadow cache treat them as lamps), on the worldspace's light layers.
fn spawn_lights(mut commands: Commands, mut registry: ResMut<WorldspaceRegistry>, level: Res<ActiveLevel>, calibration: Res<mw_assets::LightCalibration>) {
    let ActiveLevel(LevelSetup { level, worldspace: ws, .. }) = &*level;
    let Some(rig) = &level.lights else { return };
    let entry = registry.ensure(&mut commands, ws);
    let info = mw_world::LightInfo { color: rig.color.to_array(), radius: rig.radius, animation: mw_world::LightAnimation::Steady, fire: false };
    let positions = rig.positions(0.0);
    for (i, at) in positions.iter().enumerate() {
        let (cell, transform) = to_grid(WorldPos::from_f64(at.as_dvec3()));
        #[allow(clippy::cast_possible_truncation)]
        let light = mw_assets::lights::spawn_light(&mut commands, &calibration, &info, None, transform, i as u32);
        commands.entity(light).try_insert((Name::new(format!("lab light {i}")), LabLight(i), cell, transform, entry.layers().light(), ChildOf(entry.root)));
    }
    info!("level {}: {} lights ({:?}, radius {} m, orbit {} deg/s)", level.name, positions.len(), rig.layout, rig.radius, rig.orbit);
}

/// Orbiting rig lights (`orbit` deg/s): carried torches, for the cost of moving shadowed lights.
fn orbit_lights(time: Res<Time>, level: Res<ActiveLevel>, mut lights: Query<(&LabLight, &mut CellCoord, &mut Transform)>) {
    let Some(rig) = level.0.level.lights.as_ref().filter(|r| r.orbit != 0.0) else { return };
    let positions = rig.positions(time.elapsed_secs());
    for (light, mut cell, mut transform) in &mut lights {
        if let Some(at) = positions.get(light.0) {
            let (c, t) = to_grid(WorldPos::from_f64(at.as_dvec3()));
            cell.set_if_neq(c);
            transform.translation = t.translation;
        }
    }
}

/// An enclosed level (`interior`) is an interior to the viewer: no sky, sun or moon in its
/// worldspace, the level's ambient (`doors::worldspace_look`, as for a Morrowind interior cell).
pub(crate) fn enclosed(level: &Level) -> Option<mw_world::CellEnvironment> {
    let ambient = level.interior.as_ref()?.ambient.to_array();
    let atmosphere = mw_world::worldspaces::Atmosphere { ambient, sunlight: [0.0; 3], fog_color: [0.0; 3], fog_density: 0.0 };
    Some(mw_world::CellEnvironment { atmosphere: Some(atmosphere), sky: false, water_level: None })
}

fn interior_environment(level: Res<ActiveLevel>, mut envs: ResMut<mw_doors_bevy::Environments>) {
    if let Some(env) = enclosed(&level.0.level) {
        envs.0.insert(level.0.worldspace.clone(), env);
    }
}

/// Logs the time from `view level:` to the first frame with streaming settled.
fn report_ready(streaming: Res<Streaming>, level: Res<ActiveLevel>, mut done: Local<bool>, mut frames: Local<u32>) {
    if *done {
        return;
    }
    *frames += 1;
    if *frames > 2 && streaming.has_directory(&level.0.worldspace) && streaming.is_idle() {
        *done = true;
        if let Some(t) = STARTED.get() {
            info!("level {} ready {:.2} s after start ({} frames)", level.0.level.name, t.elapsed().as_secs_f32(), *frames);
        }
    }
}

/// The id of what `object` is made of.
fn surface_of(object: &sf_level::Object, names: &mut SurfaceNames) -> SurfaceId {
    object.surface.as_deref().map_or(SurfaceId::DEFAULT, |name| names.id(name))
}

/// A static object's collision: its triangles, all of its `surface`.
fn collision(object: &sf_level::Object, data: &sf_level::MeshData, names: &mut SurfaceNames) -> CollisionMesh {
    let surface = surface_of(object, names);
    CollisionMesh { positions: data.positions.clone(), triangles: data.triangles(), surfaces: vec![surface; data.indices.len() / 3] }
}

fn render_mesh(data: &sf_level::MeshData) -> Mesh {
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, data.positions.clone())
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, data.normals.clone())
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, data.uvs.clone())
        .with_inserted_indices(Indices::U32(data.indices.clone()))
}

/// The prototype grid: one tile per meter (UVs are meters), a dark line on
/// the meter, a faint one on the half meter; white, so the material's colour
/// tints it. Full mip chain, so it doesn't shimmer at grazing angles.
fn grid_image() -> Image {
    const SIZE: u32 = 128;
    let shade = |x: u32, y: u32| -> u8 {
        let edge = |v: u32| !(2..SIZE - 2).contains(&v);
        let half = |v: u32| v.abs_diff(SIZE / 2) < 1;
        if edge(x) || edge(y) {
            150
        } else if half(x) || half(y) {
            215
        } else {
            245
        }
    };
    let mut level: Vec<u8> = (0..SIZE * SIZE).map(|i| shade(i % SIZE, i / SIZE)).collect();
    let mut data = Vec::new();
    let mut size = SIZE;
    let mut mips = 0;
    loop {
        data.extend(level.iter().flat_map(|&v| [v, v, v, 255]));
        mips += 1;
        if size == 1 {
            break;
        }
        let next = size / 2;
        level = (0..next * next)
            .map(|i| {
                let (x, y) = ((i % next) * 2, (i / next) * 2);
                let at = |dx: u32, dy: u32| u32::from(level[((y + dy) * size + x + dx) as usize]);
                u8::try_from((at(0, 0) + at(1, 0) + at(0, 1) + at(1, 1)) / 4).unwrap_or(u8::MAX)
            })
            .collect();
        size = next;
    }
    // `Image::new` asserts one level's worth of data: fill the chain after.
    let mut image = Image::new_uninit(
        Extent3d { width: SIZE, height: SIZE, depth_or_array_layers: 1 },
        TextureDimension::D2,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.data = Some(data);
    image.texture_descriptor.mip_level_count = mips;
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        anisotropy_clamp: 16,
        ..ImageSamplerDescriptor::default()
    });
    image
}

/// Whether `level` needs a navmesh: it has actors, or spawn points other than the player's `start`
/// (walkers, e.g. the light lab's `walker-a`). The player walks on physics, not the navmesh.
pub fn needs_nav(level: &Level, actors: &[actors::ActorSetup]) -> bool {
    !actors.is_empty() || !level.actors.is_empty() || level.spawns.iter().any(|s| s.name != "start")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A level setup of `ron` (no actors, no labs).
    fn setup(ron: &str) -> LevelSetup {
        let level = Level::parse(ron).expect("level parses");
        let ws = worldspace(&level.name);
        LevelSetup { level: Arc::new(level), worldspace: ws, actors: Arc::from(Vec::new()), placed: Vec::new(), solids: Vec::new(), texture_lab: None, rock_lab: None, camera: String::new() }
    }

    fn pool_level(water: &str) -> String {
        format!("(name: \"pool\", cameras: [(name: \"c\", eye: (0.0, 2.0, 5.0), target: (0.0, 0.0, 0.0))], objects: [(shape: Ground(size: (10.0, 10.0)))]{water})")
    }

    /// The water source's defaults: a worldspace's own water (`WaterBody::from_worldspace`).
    struct Plain;
    impl sf_water::WaterSource for Plain {}

    /// WL-1: a level with `water` reaches the water adapter as a flooded worldspace: no terrain,
    /// its sea level at the plane, so `add_interiors` gives it a pool at that level.
    #[test]
    fn a_wet_level_gets_a_pool() {
        let wet = setup(&pool_level(", water: Some((level: 0.0))"));
        let (id, ws) = water_worldspace(&wet).expect("a wet level");
        assert_eq!((id.clone(), ws.has_terrain, ws.sea_level), (worldspace("pool"), false, Some(0.0)));
        let world = std::collections::BTreeMap::new();
        let all = water_worldspaces(&world, Some((id.clone(), ws)));
        assert!(world.is_empty(), "the doors' map is not edited");
        let mut water = sf_water::WaterWorld::new();
        let levels = mw_environment_bevy::water::add_interiors(&mut water, &Plain, &all, &mw_world::ids::exterior());
        assert_eq!(levels, [(id.clone(), 0.0)].into_iter().collect(), "the level's pool at 0");
        assert!(water.get(&id).is_some(), "the level answers the CPU query");
    }

    #[test]
    fn a_dry_level_stays_dry() {
        let dry = setup(&pool_level(""));
        assert!(water_worldspace(&dry).is_none());
        let world = std::collections::BTreeMap::new();
        assert!(matches!(water_worldspaces(&world, None), std::borrow::Cow::Borrowed(_)), "no copy for a dry level");
    }

    #[test]
    fn only_levels_with_walkers_build_a_navmesh() {
        let lab = |name: &str| find(name).expect("level parses").1;
        assert!(!needs_nav(&lab("cloud-lab"), &[]), "the cloud lab: nothing walks");
        assert!(!needs_nav(&lab("rock-lab"), &[]), "the rock lab: nothing walks");
        assert!(needs_nav(&lab("light-lab"), &[]), "the light lab's walkers");
        assert!(needs_nav(&lab("arena"), &[]), "the arena's dummies");
    }

    /// Base content slice 5: a level file dropped into `levels/` is listed and opens by name, with no line of Rust
    /// (a made-up folder and name; its kit is not a level).
    #[test]
    fn a_level_file_dropped_into_levels_is_listed_and_opens_by_name() {
        let tmp = tempfile::tempdir().unwrap();
        let root: &'static str = Box::leak(tmp.path().to_str().unwrap().to_owned().into_boxed_str());
        let base = mw_base::BaseFolder::new("made-up", root);
        std::fs::create_dir_all(tmp.path().join("levels")).unwrap();
        assert!(names_in(&base).is_empty() && find_in(&base, "zz-dropped").is_err());
        let level = mw_base::GAME.text("levels/flat-slopes.ron").replace("name: \"flat-slopes\"", "name: \"zz-dropped\"");
        std::fs::write(tmp.path().join("levels/zz-dropped.ron"), level).unwrap();
        std::fs::write(tmp.path().join("levels/zz-dropped.kit.ron"), "not a level").unwrap();
        assert_eq!(names_in(&base), ["zz-dropped"]);
        assert_eq!(find_in(&base, "zz-dropped").expect("opens by name").1.name, "zz-dropped");
    }

    #[test]
    fn every_level_file_parses() {
        let names = names();
        assert!(names.len() >= 25, "the levels folder is read: {names:?}");
        for name in &names {
            let (_, level) = find(name).expect("level parses");
            assert_eq!(&level.name, name, "file name and level name agree");
        }
    }

    /// The framework's headless course tests run on a copy of `ledges`.
    #[test]
    fn framework_copy_of_ledges_agrees() {
        let framework = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../superfargoth/crates/sf_level/tests/levels/ledges.ron")).unwrap();
        let ours = mw_base::GAME.text("levels/ledges.ron");
        assert_eq!(framework.replace("\r\n", "\n"), ours.replace("\r\n", "\n"), "copy base/levels/ledges.ron to superfargoth's sf_level/tests/levels/");
    }

    /// Placements: every actor plus markers
    /// covering the floor's streaming cells.
    #[test]
    fn robe_walk_placements_cover_the_level() {
        let (_, level) = find("robe-walk").expect("level parses");
        let setups: Vec<actors::ActorSetup> = level
            .actors
            .iter()
            .cloned()
            .enumerate()
            .map(|(i, def)| actors::ActorSetup { def, kind: "NPC_", placement: sf_world::PlacementId(i as u128) })
            .collect();
        let placements = actors::placements(&level, &setups);
        let actors = placements.iter().filter(|p| p.class == sf_world::PlacementClass::Actor).count();
        assert_eq!(actors, level.actors.len());
        let cells: std::collections::HashSet<IVec3> =
            placements.iter().map(|p| sf_world::Partition::STREAMING.cell_of(p.transform.pos)).collect();
        assert!(cells.len() >= 4, "the floor spans the four cells around the origin: {cells:?}");
    }

    /// `--camera <name>` (as `scene level-robe-walk --camera course` passes
    /// it) picks that camera and is consumed; a raw pose stays for the viewer.
    #[test]
    fn camera_flag_picks_a_named_camera() {
        let (_, level) = find("robe-walk").expect("level parses");
        let mut flag = Some("Course".to_owned());
        assert_eq!(pick_camera(&level, &mut flag).name, "course");
        assert_eq!(flag, None);
        let mut raw = Some("1,2,3,4,5,6".to_owned());
        assert_eq!(pick_camera(&level, &mut raw).name, level.cameras[0].name);
        assert!(raw.is_some(), "a raw pose reaches the viewer");
        assert_eq!(pick_camera(&level, &mut None).name, level.cameras[0].name);
    }

    #[test]
    fn grid_image_has_a_full_mip_chain() {
        let image = grid_image();
        assert_eq!(image.texture_descriptor.mip_level_count, 8);
        let bytes: u32 = (0..8).map(|m| (128u32 >> m).pow(2) * 4).sum();
        assert_eq!(image.data.as_ref().map(Vec::len), Some(bytes as usize));
    }
}
