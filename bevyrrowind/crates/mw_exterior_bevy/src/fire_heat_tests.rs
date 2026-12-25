//! The fires of the world and the heat haze (heat-haze.md, HH-2b): a made-up light from its record and a mod's row through the
//! game's own spawner and snuffing to the camera's picture. No window, no renderer, no install.

use bevy::camera::RenderTargetInfo;
use bevy::camera::visibility::VisibilityPlugin;
use bevy::ecs::system::RunSystemOnce;
use mw_interaction_bevy::{FurnitureDefs, LightFactsTable, LightHook};
use sf_heat_bevy::{HeatPicture, HeatSource};
use sf_interaction_bevy::sf_interaction::{TagId, VERB_RELIGHT, VERB_SNUFF};
use sf_interaction_bevy::UseApproved;
use sf_records::{RecordFormat, apply_record_file};
use sf_script_bevy::sf_script::Handle as ScriptHandle;
use sf_script_bevy::{Activated, PLAYER, ScriptsPlugin};
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};
use sf_world::{Level, Placement, PlacementFlags, PlacementId, RecordRef, WorldspaceId};
use sf_world_bevy::{ActivateCx, EndInputs, StreamingConfig, WorldOverlay};
use tes3::esp::{Light, LightData, LightFlags};

use super::*;

const FIRE: PlacementId = PlacementId(7);
const SCALE: f32 = 1.5;

/// A light record as the content files have it.
fn light(id: &str, flags: LightFlags) -> Light {
    Light { id: id.into(), data: LightData { radius: 100, flags, ..LightData::default() }, ..Light::default() }
}

/// The game's haze over the shipped records and a mod's row for `quux_fire`, its lights and their snuffing, and an eye at the
/// origin that looks along -Z. The haze is on.
fn app(records: &[Light]) -> (App, Entity) {
    let mut db = mw_mods::base_record_db();
    let source = db.add_source("a mod", &[]);
    let rows = r#"[
        define(kind: "sf.heat.source", id: "quux_air", value: Plume(radius_m: 0.5, height_m: 2.0, strength: 0.2)),
        define(kind: "mw.light.heat", id: "quux_fire", value: (source: "quux_air", size: 2.0)),
        define(kind: "mw.light.heat", id: "quux_glow", value: (source: "quux_air")),
    ]"#;
    assert!(apply_record_file(&mut db, source, rows, RecordFormat::Ron).unwrap().errors.is_empty());
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), TransformPlugin, VisibilityPlugin, TunablesPlugin, ScriptsPlugin))
        .init_asset::<Mesh>()
        .init_asset::<bevy::mesh::skinning::SkinnedMeshInverseBindposes>()
        .init_asset::<StandardMaterial>()
        .add_plugins(mw_fx_bevy::GameHeatPlugin(Some(Arc::new(db))))
        .init_resource::<WorldspaceRegistry>()
        .init_resource::<LightCalibration>()
        .init_resource::<WorldOverlay>();
    mw_interaction_bevy::add_with_defs(&mut app, FurnitureDefs::default());
    let facts = records.iter().map(|l| (l.id.to_ascii_lowercase(), mw_interaction_bevy::light::light_facts(l))).collect();
    app.insert_resource(LightFactsTable(Arc::new(facts)));
    let mut camera = Camera::default();
    camera.computed.clip_from_view = bevy::math::proj::perspective_infinite_reverse(1.0, 1.5, 0.1);
    camera.computed.target_info = Some(RenderTargetInfo { physical_size: UVec2::new(1500, 1000), scale_factor: 1.0 });
    let camera = app.world_mut().spawn((Camera3d::default(), camera, Msaa::Off, Transform::IDENTITY)).id();
    app.world_mut().write_message(SetTunable::new("heat.enabled", "true", SetBy::Console));
    app.update();
    (app, camera)
}

/// Places the light `id` 10 m before the eye as the game does (the interaction's hook around the game's spawner), near enough to use.
fn place(app: &mut App, records: &[Light], id: &str) -> Entity {
    let lights = records.iter().filter_map(|l| Some((l.id.to_ascii_lowercase(), mw_world::light_info(l)?))).collect();
    let hook = LightHook(Arc::new(LightSpawner(Arc::new(NifSpawner { lights: Arc::new(lights) }))));
    let placement = Placement {
        id: FIRE,
        base: RecordRef::new("LIGH", id),
        model: None,
        transform: sf_coords::WorldTransform::from_pos(WorldPos::ORIGIN),
        class: PlacementClass::Light,
        flags: PlacementFlags::empty(),
    };
    let placement = IndexedPlacement { placement, radius: 1.0 };
    let (lod, layers, worldspace) = (StreamingConfig::default().lod, RenderLayers::default(), WorldspaceId::new("test"));
    let world = app.world_mut();
    let parent = world.spawn((Transform::IDENTITY, Visibility::Inherited)).id();
    let cx = SpawnCx {
        worldspace: &worldspace,
        cell: IVec3::ZERO,
        level: Level::Near,
        parent,
        layers: &layers,
        local: Transform::from_xyz(0.0, -2.0, -10.0).with_scale(Vec3::splat(SCALE)),
        model: None,
        max_distance: 200.0,
        end_band: 0.0,
        end: EndInputs::fixed(200.0, 0.0),
        lod: &lod,
    };
    hook.spawn(world, &cx, &placement);
    hook.activate(world, &ActivateCx { worldspace: &worldspace, cell: IVec3::ZERO, cell_entity: parent, discard: false }, &placement);
    // The interaction indexes it in a fixed step.
    app.world_mut().run_schedule(FixedUpdate);
    app.update();
    app.world_mut().run_system_once(|light: Single<Entity, With<PointLight>>| *light).expect("one light")
}

fn heat(app: &App, light: Entity) -> Option<(&str, f32)> {
    app.world().get::<HeatSource>(light).map(|s| (s.source.as_str(), s.size))
}

/// How much hot air the camera's picture holds.
fn drawn(app: &App, camera: Entity) -> usize {
    app.world().get::<HeatPicture>(camera).map_or(0, HeatPicture::count)
}

/// The player's use of the light, as the interaction answers it.
fn use_it(app: &mut App, verb: TagId) {
    let activation = Activated { target: ScriptHandle(FIRE.0), actor: PLAYER, verb: Some(verb.0) };
    app.world_mut().write_message(UseApproved { activation, verb: Some(verb), slot: None });
    app.update();
}

#[test]
fn a_made_up_fire_is_hot_while_it_burns() {
    let records = [light("Quux_Fire", LightFlags::FIRE)];
    let (mut app, camera) = app(&records);
    assert_eq!(drawn(&app, camera), 0);
    let fire = place(&mut app, &records, "Quux_Fire");
    assert_eq!(heat(&app, fire), Some(("quux_air", 2.0 * SCALE)));
    assert_eq!(drawn(&app, camera), 1);
    use_it(&mut app, VERB_SNUFF);
    assert_eq!(app.world().get::<Visibility>(fire), Some(&Visibility::Hidden), "it is out");
    assert_eq!(drawn(&app, camera), 0, "put out");
    use_it(&mut app, VERB_RELIGHT);
    assert_eq!(drawn(&app, camera), 1, "lit again");
}

/// A row for a light that is no fire, and a fire without a row.
#[test]
fn no_other_light_is_hot() {
    for (id, flags) in [("quux_glow", LightFlags::empty()), ("quux_candle", LightFlags::FIRE)] {
        let records = [light(id, flags)];
        let (mut app, camera) = app(&records);
        let other = place(&mut app, &records, id);
        assert_eq!((heat(&app, other), drawn(&app, camera)), (None, 0), "{id}");
    }
}
