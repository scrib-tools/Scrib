//! Headless tests of the game's light inputs (`MA16`, [`crate::light_inputs`]) through the game's
//! sight wiring ([`crate::sight::add`]) on `sf_physics_bevy::Physics`: two `LIGH` placements enter
//! R0 through [`LightHook`] (one lit, one `OFF_BY_DEFAULT`) under a midnight sky; a target beside
//! each is sampled by `sf_ai_bevy`'s light system. And the sky curve: noon outdoors above midnight.

use std::sync::Arc;
use std::time::Duration;

use bevy_app::{App, TaskPoolPlugin};
use bevy_ecs::prelude::*;
use bevy_math::{IVec3, Vec3};
use bevy_time::{Fixed, Time, TimePlugin, TimeUpdateStrategy};
use mw_game_core::player::HOST_KEY;
use sf_ai::{LightSource, PerceptTarget};
use sf_ai_bevy::{AiLightExposure, AiLightInputs, Perceivable, PerceivablePose};
use sf_character::{Hand, HeldItem, HeldLight, Mount};
use sf_character_bevy::{HeldProp, HeldProps};
use sf_controller_bevy::{Mover, MoverParams};
use sf_coords::{WorldPos, WorldTransform};
use sf_ids::ActorKey;
use sf_physics::{BodyDesc, Layer, PhysicsParams, PhysicsWorlds, ShapeRef};
use sf_physics_bevy::Physics;
use sf_records::RecordId;
use sf_sky_bevy::CurrentSky;
use sf_sky_bevy::sf_sky::{SkyClock, SkySettings, Weather};
use sf_world::{IndexedPlacement, Placement, PlacementClass, PlacementFlags, PlacementId, RecordRef, WorldspaceId};
use sf_world_bevy::{ActivateCx, ActiveWorldspace, PlacementSpawner, SpawnCx};
use tes3::esp::{Light, LightFlags};

use super::{
    ASTRONOMICAL_TWILIGHT_DEG, CIVIL_TWILIGHT_DEG, LightHook, LightInputSettings, LightRecords, PlacedLights, PlacedLightsRead, exterior_sky,
    horizontal_lux, interior_sky, light_record, log_level, twilight_lux, weather_dimming,
};

use crate::walkers::ActorSpace;

const HZ: f64 = 60.0;
/// The `LIGH` radius of both fixtures, game units (256 u = 3.66 m).
const RADIUS_UNITS: u32 = 256;
/// The lamps stand at x = ∓`LAMP_X_M`, each target 1 m toward the middle.
const LAMP_X_M: f32 = 8.0;

/// A spawner that spawns nothing (the hook's inner one).
struct Nothing;
impl PlacementSpawner for Nothing {
    fn spawn(&self, _: &mut World, _: &SpawnCx<'_>, _: &IndexedPlacement) -> u32 {
        0
    }
}

fn at(x: f32, y: f32, z: f32) -> WorldPos {
    WorldPos::ORIGIN.offset(Vec3::new(x, y, z))
}

fn lamp(radius: u32, flags: LightFlags) -> Light {
    let mut l = Light::default();
    l.data.radius = radius;
    l.data.flags = flags;
    l
}

/// The sky at `hour` of day 0 under clear weather (the framework's default model).
fn sky_at(hour: f64) -> sf_sky_bevy::sf_sky::SkyState {
    let settings = SkySettings::default();
    settings.evaluate(&SkyClock::at(0.0, hour, &settings.calendar), &Weather::default())
}

fn app(ws: &WorldspaceId) -> App {
    let mut physics = Physics { worlds: PhysicsWorlds::default(), params: PhysicsParams::default(), terrain: None };
    let floor = WorldTransform { pos: at(0.0, -0.5, 0.0), ..WorldTransform::IDENTITY };
    physics.insert(ws, &BodyDesc::fixed(floor, ShapeRef::Box(Vec3::new(30.0, 0.5, 30.0)), Layer::STATIC));
    physics.worlds.set_active(Some(ws.clone()));
    physics.worlds.active_world_mut().expect("active world").refresh_queries();

    let mut app = App::new();
    app.add_plugins((TaskPoolPlugin::default(), TimePlugin))
        .insert_resource(Time::<Fixed>::from_hz(HZ))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / HZ)))
        .insert_resource(physics)
        .insert_resource(ActiveWorldspace(Some(ws.clone())))
        .insert_resource(CurrentSky(sky_at(0.0)));
    crate::sight::add::<Physics>(&mut app);
    let lights = [("lit_lamp", lamp(RADIUS_UNITS, LightFlags::empty())), ("dark_lamp", lamp(RADIUS_UNITS, LightFlags::OFF_BY_DEFAULT))]
        .into_iter()
        .filter_map(|(id, l)| Some((id.to_owned(), light_record(&l)?)))
        .collect();
    app.insert_resource(LightRecords { lights: Arc::new(lights), ..LightRecords::default() });
    app.update();
    app
}

/// `id` enters R0 through the hook at `origin`.
fn activate(app: &mut App, ws: &WorldspaceId, n: u128, id: &str, origin: WorldPos) {
    through_hook(app, ws, n, id, origin, true);
}

/// `id` enters (`enter`) or leaves R0 through the hook at `origin`.
fn through_hook(app: &mut App, ws: &WorldspaceId, n: u128, id: &str, origin: WorldPos, enter: bool) {
    let placement = IndexedPlacement {
        placement: Placement {
            id: PlacementId(n),
            base: RecordRef::new("LIGH", id),
            model: None,
            transform: WorldTransform { pos: origin, ..WorldTransform::IDENTITY },
            class: PlacementClass::Light,
            flags: PlacementFlags::empty(),
        },
        radius: 0.0,
    };
    let world = app.world_mut();
    let cell_entity = world.spawn_empty().id();
    let cx = ActivateCx { worldspace: ws, cell: IVec3::ZERO, cell_entity, discard: false };
    if enter {
        LightHook(Arc::new(Nothing)).activate(world, &cx, &placement);
    } else {
        LightHook(Arc::new(Nothing)).deactivate(world, &cx, &placement);
    }
}

/// A sampled target (an actor) standing at `feet`, 1.8 m tall.
fn target(app: &mut App, key: u128, feet: WorldPos) -> Entity {
    app.world_mut()
        .spawn((
            Perceivable {
                target: PerceptTarget::Actor(ActorKey(key)),
                chest_m: crate::sight::CHEST_RATIO * 1.8,
                head_m: crate::sight::HEAD_RATIO * 1.8,
            },
            PerceivablePose { feet, velocity: Vec3::ZERO },
        ))
        .id()
}

#[test]
fn a_lit_lamp_lights_its_neighbour_and_an_unlit_one_leaves_the_sky() {
    let ws = WorldspaceId::new("light_yard");
    let mut app = app(&ws);
    activate(&mut app, &ws, 1, "Lit_Lamp", at(-LAMP_X_M, 0.0, 0.0));
    activate(&mut app, &ws, 2, "dark_lamp", at(LAMP_X_M, 0.0, 0.0));
    let near_lit = target(&mut app, 11, at(-LAMP_X_M + 1.0, 0.0, 0.0));
    let near_off = target(&mut app, 12, at(LAMP_X_M - 1.0, 0.0, 0.0));
    for _ in 0..3 {
        app.update();
    }

    let inputs = app.world().resource::<AiLightInputs>().clone();
    let exposure = |e: Entity| app.world().get::<AiLightExposure>(e).expect("sampled").0;
    let (lit, off) = (exposure(near_lit), exposure(near_off));
    println!("midnight sky {:.4}; exposure beside the lit lamp {lit:.4}, beside the unlit one {off:.4}", inputs.sky);
    println!("sources: {:?}", inputs.sources);

    assert!(!inputs.interior);
    assert_eq!(inputs.sources.len(), 2, "{:?}", inputs.sources);
    let lift_m = LightInputSettings::default().source_lift_m;
    let lit_src = inputs.sources.iter().find(|s| s.on).expect("the lit lamp");
    assert_eq!(lit_src.pos, at(-LAMP_X_M, lift_m, 0.0));
    assert!((lit_src.radius_m - mw_world::convert::meters(256.0)).abs() < 1e-6, "{lit_src:?}");
    assert_eq!(inputs.sources.iter().filter(|s| !s.on).count(), 1, "the OFF_BY_DEFAULT lamp is listed, off");
    assert!(inputs.sky < 0.15, "midnight reads dark: {}", inputs.sky);
    assert!(lit > 0.5, "beside a lit lamp: {lit}");
    // Exact: the falloff window `(1 - (d/r)^k)^2` (k = 2, sf_ai's default) from the chest to the
    // lifted source, plus the sky term.
    let chest = at(-LAMP_X_M + 1.0, crate::sight::CHEST_RATIO * 1.8, 0.0);
    let d = chest.delta_f32(lit_src.pos).length();
    let window = (1.0 - (d / lit_src.radius_m).powf(sf_ai::LightConfig::default().light_falloff_exp)).max(0.0).powi(2);
    assert!((lit - (window + inputs.sky).min(1.0)).abs() < 1e-5, "{lit} vs {window} + {}", inputs.sky);
    assert!((off - inputs.sky).abs() < 1e-6, "beside an unlit lamp the sky term alone: {off} vs {}", inputs.sky);
}

#[test]
fn noon_outdoors_reads_brighter_than_midnight() {
    let s = LightInputSettings::default();
    let (noon, midnight) = (exterior_sky(&sky_at(12.0), 1.0, &s), exterior_sky(&sky_at(0.0), 1.0, &s));
    let (lit_room, cave) = (interior_sky(Some([0.5; 3]), &s), interior_sky(Some([0.08; 3]), &s));
    println!("sky level: noon {noon:.4}, midnight {midnight:.4}; interior AMBI 0.5 grey {lit_room:.4}, 0.08 grey {cave:.4}");
    let hours: Vec<String> = [7.5, 7.75, 8.0, 9.0, 15.0, 16.0, 16.25, 16.5].iter().map(|&h| format!("{h}h {:.3}", exterior_sky(&sky_at(h), 1.0, &s))).collect();
    println!("sky level by hour (day 0, a winter day: sun up ~7.7-16.3 h, clear): {}", hours.join(", "));
    assert!(noon > midnight, "noon {noon} <= midnight {midnight}");
    assert!((0.0..=1.0).contains(&noon) && (0.0..=1.0).contains(&midnight));
    assert!(lit_room > cave);
}

/// MA17: the twilight curve itself (exact at its anchors), then the dusk sky of day 0 at fixed
/// hours after sunset: with the sun down its own term is the twilight curve alone, so each hour's
/// level is exactly `log_level(twilight(elevation) + moon)`; it falls monotonically, still reads
/// light a quarter hour after sunset, and reads 0 once the sun is past civil twilight (moon down).
#[test]
#[allow(clippy::float_cmp)] // exact zeros and ones by construction (early returns, clamps)
fn dusk_follows_the_twilight_curve_down_to_civil_dark() {
    let s = LightInputSettings::default();
    let close = |a: f32, b: f32| (a - b).abs() <= 1e-4 * b.abs().max(1.0);
    assert!(close(twilight_lux(0.0, &s), 400.0), "{}", twilight_lux(0.0, &s));
    assert!(close(twilight_lux(10.0, &s), 400.0), "a floor above the horizon");
    assert!(close(twilight_lux(-CIVIL_TWILIGHT_DEG, &s), 3.4), "{}", twilight_lux(-6.0, &s));
    assert!(close(twilight_lux(-3.0, &s), (400.0_f32 * 3.4).sqrt()), "log-linear midway: {}", twilight_lux(-3.0, &s));
    assert_eq!(twilight_lux(-ASTRONOMICAL_TWILIGHT_DEG, &s), 0.0);
    assert_eq!(twilight_lux(f32::NAN, &s), 0.0);

    let sunset = (0..2400).map(|i| 12.0 + f64::from(i) / 300.0).find(|&h| sky_at(h).sun.elevation <= 0.0).expect("the sun sets");
    let mut rows = Vec::new();
    let mut last = f32::INFINITY;
    for minutes in [0.25, 5.0, 15.0, 30.0, 45.0, 60.0, 90.0] {
        let state = sky_at(sunset + minutes / 60.0);
        let elev = state.sun.elevation.to_degrees();
        let level = exterior_sky(&state, 1.0, &s);
        assert_eq!(horizontal_lux(&state.sun), 0.0, "the sky model's own sun term is 0 once set");
        let expected = log_level(twilight_lux(elev, &s) + horizontal_lux(&state.moon), s.sky_dark_lux, s.sky_day_lux);
        assert!((level - expected).abs() < 1e-6, "{minutes} min: {level} vs {expected}");
        assert!(level <= last, "dusk never brightens: {minutes} min {level} after {last}");
        last = level;
        rows.push(format!("+{minutes} min ({elev:.2} deg) {level:.3}"));
        if elev <= -(CIVIL_TWILIGHT_DEG + 0.5) && horizontal_lux(&state.moon) == 0.0 {
            assert_eq!(level, 0.0, "past civil twilight with no moon: dark");
        }
    }
    println!("day 0 sunset {sunset:.3} h; sky level after it: {}", rows.join(", "));
    let quarter = sky_at(sunset + 0.25);
    assert!(exterior_sky(&quarter, 1.0, &s) > 0.1, "a quarter hour after sunset still reads light");

    // Cloud cover dims the twilight as it dims the sun.
    let settings = SkySettings::default();
    let overcast = Weather { cloud_cover: 1.0, ..Weather::default() };
    let cloudy = settings.evaluate(&SkyClock::at(0.0, sunset + 0.25, &settings.calendar), &overcast);
    let dim = weather_dimming(&cloudy, Some(&settings));
    assert!((dim - overcast.direct_light_factor()).abs() < 1e-5, "{dim}");
    assert!((weather_dimming(&quarter, Some(&settings)) - 1.0).abs() < 1e-5 && weather_dimming(&quarter, None) == 1.0);
    assert!(exterior_sky(&cloudy, dim, &s) < exterior_sky(&quarter, 1.0, &s), "overcast dusk reads darker");
}

/// MA17: a script `Disable` takes the lamp's placement out of R0 through the spawner's
/// `deactivate` (module docs "Scripts switching lights"): the next tick's inputs drop it and the
/// exposure of the player beside it falls to the sky term; `Enable` brings it back the same way.
#[test]
fn a_disabled_lamp_stops_lighting_its_neighbour_next_tick() {
    let ws = WorldspaceId::new("light_yard");
    let mut app = app(&ws);
    let origin = at(-LAMP_X_M, 0.0, 0.0);
    activate(&mut app, &ws, 1, "lit_lamp", origin);
    // The player beside it: sampled every tick (actors on their staggered sight period).
    let near = target(&mut app, 11, at(-LAMP_X_M + 1.0, 0.0, 0.0));
    app.world_mut().get_mut::<Perceivable>(near).expect("spawned").target = PerceptTarget::Player(HOST_KEY);
    for _ in 0..3 {
        app.update();
    }
    let exposure = |app: &App| app.world().get::<AiLightExposure>(near).expect("sampled").0;
    let lit = exposure(&app);
    assert!(lit > 0.5, "lit: {lit}");

    through_hook(&mut app, &ws, 1, "lit_lamp", origin, false);
    app.update();
    let inputs = app.world().resource::<AiLightInputs>().clone();
    assert!(inputs.sources.is_empty(), "{:?}", inputs.sources);
    let dark = exposure(&app);
    assert!((dark - inputs.sky).abs() < 1e-6, "the sky term alone: {dark} vs {}", inputs.sky);

    through_hook(&mut app, &ws, 1, "lit_lamp", origin, true);
    app.update();
    assert!((exposure(&app) - lit).abs() < 1e-6, "enabled again: {} vs {lit}", exposure(&app));
}

/// Times the placed lights were gone over since the start.
fn read(app: &App) -> u64 {
    app.world().resource::<PlacedLightsRead>().0
}

/// The inputs' sources, and what gathering all of them from nothing gives: the placed ones in their map's order, then `carried`.
fn sources(app: &App, ws: &WorldspaceId, carried: &[WorldPos]) -> (Vec<LightSource>, Vec<LightSource>) {
    let (world, s) = (app.world(), app.world().resource::<LightInputSettings>());
    let source = |pos, radius_m, on| LightSource { pos, radius_m, intensity: s.lamp_intensity, on };
    let placed = world.resource::<PlacedLights>().0.values().filter(|l| l.worldspace == *ws);
    let mut all: Vec<_> = placed.map(|l| source(l.origin.offset(Vec3::Y * s.source_lift_m), l.record.radius_m, l.record.on)).collect();
    all.extend(carried.iter().map(|p| source(*p, TORCH_M, true)));
    (world.resource::<AiLightInputs>().sources.clone(), all)
}

const TORCH_M: f32 = 5.0;

/// Somebody at `feet` in `ws` holding one item, a torch when `lit`.
fn carrier(app: &mut App, ws: &WorldspaceId, feet: WorldPos, lit: bool) -> Entity {
    let model = sf_vfs::VfsPath::new("meshes/held.nif").unwrap();
    let mut item = HeldItem::always(RecordId::new("held"), model, Hand::Off, Mount::at("Shield Bone"));
    item.light = lit.then_some(HeldLight { attach_node: None, color: Vec3::ONE, radius: TORCH_M });
    let mut held = HeldProps::default();
    held.props.push(HeldProp::bare(item, Entity::PLACEHOLDER));
    app.world_mut().spawn((held, Mover::new(feet, 0.0, MoverParams::default(), WorldPos::ORIGIN), ActorSpace(ws.clone()))).id()
}

/// A hundred ticks with a torch going by: the placed lights are not gone over again, the torch is at its carrier each tick.
#[test]
fn placed_lights_stay_while_a_torch_goes_by() {
    let ws = WorldspaceId::new("light_yard");
    let mut app = app(&ws);
    for n in 0..40_u8 {
        activate(&mut app, &ws, 1 + u128::from(n), if n % 3 == 0 { "dark_lamp" } else { "lit_lamp" }, at(f32::from(n), 0.0, 0.0));
    }
    let torch = carrier(&mut app, &ws, at(0.0, 0.0, 5.0), true);
    carrier(&mut app, &ws, at(0.0, 0.0, 6.0), false);
    app.update();
    let before = read(&app);
    for n in 0..100_u8 {
        let feet = at(f32::from(n) * 0.1, 0.0, 5.0);
        app.world_mut().get_mut::<Mover>(torch).unwrap().loco.position = feet;
        app.update();
        let chest = feet.offset(Vec3::Y * (crate::sight::CHEST_RATIO * MoverParams::default().height));
        let (is, all) = sources(&app, &ws, &[chest]);
        assert_eq!(is.len(), 41);
        assert_eq!(is, all, "tick {n}");
    }
    assert_eq!(read(&app) - before, 0, "gone over with nothing placed, taken or set");
}

/// Everything the placed sources are made of brings them up to date in the next tick: a light that comes or goes, a setting,
/// the worldspace (another, none, its resource gone), and somebody else's hand in the inputs.
#[test]
fn placed_lights_are_gathered_again_for_each_cause() {
    let (ws, other) = (WorldspaceId::new("light_yard"), WorldspaceId::new("next_door"));
    let mut app = app(&ws);
    for n in 0..8_u8 {
        activate(&mut app, if n < 5 { &ws } else { &other }, 1 + u128::from(n), "lit_lamp", at(f32::from(n), 0.0, 0.0));
    }
    app.update();
    let nowhere = WorldspaceId::new("nowhere");
    let mut check = |cause: &str, here: &WorldspaceId, n: usize, change: &dyn Fn(&mut App)| {
        let before = read(&app);
        change(&mut app);
        app.update();
        let (is, all) = sources(&app, here, &[]);
        assert_eq!((is.len(), read(&app) - before), (n, 1), "{cause}");
        assert_eq!(is, all, "{cause}");
        app.update();
        assert_eq!(read(&app) - before, 1, "{cause}: once");
    };
    check("one comes", &ws, 6, &|app| activate(app, &ws, 20, "lit_lamp", at(0.0, 0.0, 9.0)));
    check("one goes", &ws, 5, &|app| through_hook(app, &ws, 20, "lit_lamp", at(0.0, 0.0, 9.0), false));
    check("the lift", &ws, 5, &|app| app.world_mut().resource_mut::<LightInputSettings>().source_lift_m = 0.7);
    check("the intensity", &ws, 5, &|app| app.world_mut().resource_mut::<LightInputSettings>().lamp_intensity = 0.4);
    check("another worldspace", &other, 3, &|app| app.world_mut().resource_mut::<ActiveWorldspace>().0 = Some(other.clone()));
    check("none", &nowhere, 0, &|app| app.world_mut().resource_mut::<ActiveWorldspace>().0 = None);
    check("back", &ws, 5, &|app| app.world_mut().resource_mut::<ActiveWorldspace>().0 = Some(ws.clone()));
    check("no worldspace resource", &nowhere, 0, &|app| drop(app.world_mut().remove_resource::<ActiveWorldspace>()));
    check("the resource again", &ws, 5, &|app| app.world_mut().insert_resource(ActiveWorldspace(Some(ws.clone()))));
    check("somebody else's sources", &ws, 5, &|app| app.world_mut().resource_mut::<AiLightInputs>().sources.clear());
    check("inputs put in anew", &ws, 5, &|app| app.world_mut().insert_resource(AiLightInputs::default()));
}
