use std::sync::Arc;
use std::time::Duration;

use bevy::time::TimeUpdateStrategy;
use sf_controller::MoverParams;
use sf_effects_bevy::{EffectTableRes, Effects, SfEffectsPlugin};
use sf_level::{Level, Object, Shape};
use sf_stats_bevy::sf_stats::{Inputs, Settle, Sheet, StatDef, StatKind, StatOwner, StatTable, TestModel};
use sf_stats_bevy::{SfStatsPlugin, StatRules, StatTableRes, Stats};
use sf_tunables_bevy::TunablesPlugin;

use super::*;

/// The game data's `fSwimHeightScale` (Morrowind.esm; `swim.enter_fraction` on the Mod layer, swim.rs).
const SWIM_HEIGHT_SCALE: f32 = 0.9;

fn level() -> Level {
    crate::level::find(LEVEL).expect("the lab parses and validates").1
}

fn object<'a>(level: &'a Level, name: &str) -> &'a Object {
    level.objects.iter().find(|o| o.name.as_deref() == Some(name)).unwrap_or_else(|| panic!("the lab has {name}"))
}

fn top(o: &Object) -> f32 {
    o.at.y + o.shape.height()
}

/// The lab's depths against the player's capsule (`MoverParams::default`, `feel::mover_params`) and the game's
/// swim entry: the deck is dry and a walker steps off it onto the water, the ramp is walkable and passes 0.5 m,
/// 1.0 m and the swim entry, the floor is past the Water Walking refusal, the walls hold a water walker in, the
/// roof is under a standing player's head and over a swimmer's, the dock lip is WA-18's.
#[test]
fn water_lab_depths() {
    let level = level();
    let water = level.water.expect("the lab is wet").level;
    let p = MoverParams::default();
    let swim_entry = SWIM_HEIGHT_SCALE * p.height;
    let refusal = (SWIM_HEIGHT_SCALE + 1.0) * p.height;

    let deck = top(object(&level, "deck"));
    assert!(deck > water && deck - water <= p.step_down, "deck {deck} dry, within step_down of the water");

    let ramp = object(&level, "ramp");
    let Shape::Ramp { angle, .. } = ramp.shape else { panic!("the ramp is a ramp") };
    assert!(angle < p.max_slope_deg, "the ramp is walkable: {angle} deg");
    assert!((top(ramp) - deck).abs() < 1e-3, "the ramp starts at the deck's top");
    let low = water - ramp.at.y;
    let grade = angle.to_radians().tan();
    // Depth along the ramp from its high end: (s x grade) - (deck - water).
    let along = |depth: f32| (depth + deck - water) / grade;
    for depth in [0.5, 1.0, swim_entry] {
        assert!(depth < low, "the ramp reaches {depth} m");
        eprintln!("depth {depth:.2} m at {:.1} m along the ramp", along(depth));
    }
    let floor = object(&level, "floor").at.y;
    assert!(water - floor > refusal, "the floor {floor} is past the {refusal:.2} m refusal");

    for wall in ["wall_n", "wall_s", "wall_e", "wall_w"] {
        assert!(top(object(&level, wall)) - deck > p.step_up, "{wall} tops the deck by more than step_up");
    }
    let roof = object(&level, "roof").at.y;
    assert!(roof < water + p.height, "the roof's underside {roof} is under a standing head");
    assert!(roof > water - p.swim_depth + p.height, "the roof's underside {roof} is over a swimmer's head");
    assert!((top(object(&level, "dock")) - water - 0.42).abs() < 1e-3, "the dock lip is +0.42");
}

/// The `waterwalking` value stat the game's def writes (`mw_stats::MAGNITUDE_STATS`).
fn stat_table() -> StatTable {
    let def = StatDef { key: "waterwalking".into(), kind: StatKind::Value { min: 0.0, cap: None }, group: "test".into(), public: false, label: String::new() };
    StatTable::new(vec![def], &[]).expect("table builds")
}

fn press_n(app: &mut App) {
    app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::KeyN);
    app.update();
    let mut input = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
    input.release(KeyCode::KeyN);
    input.clear();
    for _ in 0..3 {
        app.update();
    }
}

fn running(app: &App, player: Entity) -> bool {
    let key = WaterWalkEffect::default().0;
    app.world().get::<Effects>(player).expect("effects").active.sources().iter().flat_map(|s| &s.effects).any(|a| a.effect == key)
}

fn text(app: &mut App) -> String {
    let mut q = app.world_mut().query_filtered::<&Text, With<WaterLabText>>();
    q.single(app.world()).expect("one overlay line").0.clone()
}

/// Headless, the game's own effect table: N gives the player's sheet a running `WaterWalking`, N again removes
/// it, and the overlay says ON then OFF.
#[test]
fn the_lab_key_toggles_water_walking() {
    let frame = Duration::from_secs_f64(1.0 / 60.0);
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, TunablesPlugin, SfStatsPlugin, SfEffectsPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(frame))
        .insert_resource(Time::<Fixed>::from_duration(frame))
        .init_resource::<ButtonInput<KeyCode>>()
        .insert_resource(StatTableRes(Arc::new(stat_table())))
        .insert_resource(StatRules(Arc::new(TestModel::default().rules())))
        .insert_resource(EffectTableRes(Arc::new(mw_effects::MwEffects::from_records(std::iter::empty()).table().clone())));
    add(&mut app);
    let owner = StatOwner::Player(HOST_KEY);
    let table = &app.world().resource::<StatTableRes>().0;
    let rules = &app.world().resource::<StatRules>().0;
    let inputs = Inputs::default();
    let mut sheet = Sheet::new(table);
    sheet.settle(table, rules, &inputs, Settle::NewCharacter);
    let player = app.world_mut().spawn((Stats::new(owner, sheet, inputs), Effects::new(owner))).id();
    app.update();
    assert!(!running(&app, player));
    assert_eq!(text(&mut app), line(false));

    press_n(&mut app);
    assert!(running(&app, player), "N lands Water Walking on the player's sheet");
    assert_eq!(text(&mut app), "N: Water Walking ON");

    press_n(&mut app);
    assert!(!running(&app, player), "N again ends it");
    assert_eq!(text(&mut app), "N: Water Walking OFF");
}

/// WT-5a (water-translucents.md "Build rows" WT-5): the lab's translucent props are reachable on the real
/// records. `resolve_placed` yields the two bubble emitters and the tiki torch with their meshes, each mesh
/// carries a particle emitter (the `mw_assets` particles, fogged through the view medium, WT-4b), the bubbles lie
/// wholly under the pool's water and the torch wholly above it. Skips (passes) without a Morrowind install.
#[test]
fn the_lab_translucents_resolve_on_the_install() {
    let level = level();
    let ids: Vec<&str> = level.placed.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(ids, ["active_bubbles00", "active_bubbles00", "light_tikitorch00"]);
    let water = level.water.as_ref().expect("the lab has water").level;
    let Ok((install, _)) = mw_install::MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return;
    };
    let vfs = mw_vfs::mount_install(&install, sf_vfs::Vfs::builder()).expect("the install mounts").vfs;
    let content = mw_records::load(&vfs, &install.game_files()).expect("the records load");
    let placed = crate::level::actors::resolve_placed(&level, &content.db);
    assert_eq!(placed.len(), 3, "every placed id resolves");
    for (p, def) in placed.iter().zip(&level.placed) {
        let id = p.base.id.as_str();
        assert_eq!(id, def.id, "in the level's order");
        let path = p.model.as_ref().unwrap_or_else(|| panic!("{id}: a mesh"));
        let model = mw_nif::load(&vfs.read(path).expect("the mesh reads")).expect("the mesh parses");
        assert!(!model.particles.is_empty(), "{id}: a particle emitter");
        // Engine space (meters, y up); a yaw about +y leaves the heights as they are.
        let (lo, hi) = mw_nif::visible_bounds(&model).unwrap_or_else(|| panic!("{id}: visible geometry"));
        let (bottom, top) = (def.at.y + lo[1], def.at.y + hi[1]);
        eprintln!("{id} ({:?}) at {:?}: {} emitter(s), {bottom:.2} to {top:.2} m (water {water})", p.class, def.at, model.particles.len());
        if id == "active_bubbles00" {
            assert!(top < water, "{id}: wholly under the water ({top} m)");
        } else {
            assert!(bottom > water, "{id}: wholly above the water ({bottom} m)");
        }
    }
}
