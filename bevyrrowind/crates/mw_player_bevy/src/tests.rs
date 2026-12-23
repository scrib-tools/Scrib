//! A2 verification (action.md build plan): the player's bindings and rules on `level-flat-slopes`'
//! colliders, headless at 30/60/144 fps (manual frame times): walking draws even frame steps at
//! the same speed at every rate, and a jump has the same apex and lands.

use std::sync::Arc;
use std::time::Duration;

use bevy_time::TimeUpdateStrategy;
use sf_controller::{CollisionMesh, GroundHit, GroundProbe, MoverMode, ProbeQuery, StaticShape, StaticWorld, SurfaceId, SurfaceNames};
use sf_controller_bevy::Surfaces;
use sf_coords::WorldTransform;
use sf_level::Level;

use super::*;

static LEVEL: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| mw_base::GAME.text("levels/flat-slopes.ron"));

#[derive(Resource)]
pub(crate) struct Statics(StaticWorld);

impl Statics {
    /// No ground anywhere.
    pub(crate) fn empty() -> Self {
        Self(StaticWorld::new(WorldPos::ORIGIN))
    }
}

impl GroundProbe for Statics {
    fn probe(&self, queries: &[ProbeQuery], out: &mut [Option<GroundHit>]) {
        self.0.probe(queries, out);
    }
}

fn pos(v: Vec3) -> WorldPos {
    WorldPos::from_f64(v.as_dvec3())
}

/// `level`'s colliders, their surfaces numbered by `names`.
fn statics(level: &Level, names: &mut SurfaceNames) -> Statics {
    let mut world = StaticWorld::new(WorldPos::ORIGIN);
    for o in level.objects.iter().filter(|o| o.collide && o.dynamic.is_none()) {
        let data = o.mesh();
        let mesh = CollisionMesh {
            positions: data.positions.clone(),
            triangles: data.triangles(),
            surfaces: vec![o.surface.as_deref().map_or(SurfaceId::DEFAULT, |s| names.id(s)); data.indices.len() / 3],
        };
        let shape = Arc::new(StaticShape::new(&mesh).expect("non-empty mesh"));
        world.insert(&shape, WorldTransform { pos: pos(o.at), rotation: o.rotation(), scale: Vec3::ONE });
    }
    world.rebuild();
    Statics(world)
}

/// The game's player (bindings, rules) at the level's `start` spawn, no camera (the stick is
/// world XZ).
pub(crate) fn app(fps: u32) -> (App, Entity) {
    app_with(fps, &mw_controls_bevy::keymap())
}

/// [`app`] with the bindings of `keymap`.
fn app_with(fps: u32, keymap: &sf_ui::Keymap) -> (App, Entity) {
    app_setup(fps, keymap, |_| {})
}

/// [`app_with`], `setup` adding plugins before the app finishes.
pub(crate) fn app_setup(fps: u32, keymap: &sf_ui::Keymap, setup: impl FnOnce(&mut App)) -> (App, Entity) {
    app_on(&Level::parse(&LEVEL).expect("flat-slopes parses"), fps, keymap, setup)
}

/// [`app_setup`] on `level`.
pub(crate) fn app_on(level: &Level, fps: u32, keymap: &sf_ui::Keymap, setup: impl FnOnce(&mut App)) -> (App, Entity) {
    let mut names = SurfaceNames::default();
    let mut app = App::new();
    app.add_plugins((TaskPoolPlugin::default(), bevy_time::TimePlugin, bevy_input::InputPlugin, EnhancedInputPlugin))
        .add_plugins((SfActionPlugin::<Statics>::default(), ActionInputPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / f64::from(fps))))
        .insert_resource(statics(level, &mut names))
        .insert_resource(Surfaces(names))
        .insert_resource(rules(&[], None));
    setup(&mut app);
    // `EnhancedInputPlugin` creates its context registry in `finish` (`App::run` calls it).
    app.finish();
    app.cleanup();
    let feet = level.spawn("start").expect("start spawn").at;
    let character = ActionCharacter::new(PLAYER_CHARACTER, ActionState::new(RuleKey::of("loco")), CharacterParams::default());
    let body = ActionBody::new(Locomotion::new(pos(feet), 0.0), MoverParams::default(), WorldPos::ORIGIN);
    let player = app
        .world_mut()
        .spawn((character, body, PlayerControls, PlayerInput::new(PlayerId::new(0).unwrap()), Transform::from_translation(feet)))
        .id();
    spawn_controls(&mut app.world_mut().commands(), keymap, player);
    app.world_mut().flush();
    (app, player)
}

pub(crate) fn action(app: &mut App, tag: PlayerAction) -> Entity {
    let mut q = app.world_mut().query::<(Entity, &PlayerAction)>();
    q.iter(app.world()).find(|(_, t)| **t == tag).expect("player action").0
}

pub(crate) fn mock<T: Into<ActionValue>>(app: &mut App, e: Entity, value: T) {
    app.world_mut().entity_mut(e).insert(ActionMock::new(TriggerState::Fired, value, MockSpan::Manual));
}

fn unmock(app: &mut App, e: Entity) {
    app.world_mut().entity_mut(e).remove::<ActionMock>();
}

/// The drawn root.
pub(crate) fn root(app: &App, player: Entity) -> Vec3 {
    let body = app.world().get::<ActionBody>(player).unwrap();
    let t = app.world().get::<Transform>(player).unwrap();
    WorldPos::ORIGIN.delta_f32(body.frame_origin.offset(t.translation))
}

fn frames(fps: u32, secs: f32) -> usize {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss, reason = "a few hundred frames")]
    let n = (secs * fps as f32).round() as usize;
    n
}

struct Run {
    /// Mean drawn speed over the steady part of the walk, m/s.
    speed: f32,
    /// Coefficient of variation of the per-frame drawn speed.
    cv: f32,
    /// Slowest frame step / mean (monotonic: > 0).
    min_ratio: f32,
    apex: f32,
    landed: f32,
    /// Frames where the height reversed direction during the jump (smooth: exactly one).
    reversals: usize,
}

fn run(fps: u32) -> Run {
    let (mut app, player) = app(fps);
    #[allow(clippy::cast_precision_loss, reason = "small")]
    let dt = 1.0 / fps as f32;
    for _ in 0..frames(fps, 0.5) {
        app.update();
    }
    let ground = root(&app, player).y;
    let stick = action(&mut app, PlayerAction::Stick);
    mock(&mut app, stick, Vec2::Y);
    // Accelerate, then measure 1.5 s of steady walking.
    for _ in 0..frames(fps, 1.0) {
        app.update();
    }
    let mut speeds = Vec::new();
    let mut last = root(&app, player);
    for _ in 0..frames(fps, 1.5) {
        app.update();
        let now = root(&app, player);
        speeds.push(Vec2::new(now.x - last.x, now.z - last.z).length() / dt);
        last = now;
    }
    unmock(&mut app, stick);
    for _ in 0..frames(fps, 1.0) {
        app.update();
    }
    let jump = action(&mut app, PlayerAction::Button(ActionClass::Jump));
    mock(&mut app, jump, true);
    let (mut apex, mut prev, mut rising, mut reversals) = (f32::NEG_INFINITY, root(&app, player).y, true, 0);
    for i in 0..frames(fps, 2.0) {
        if i == frames(fps, 0.1) {
            unmock(&mut app, jump);
        }
        app.update();
        let y = root(&app, player).y;
        apex = apex.max(y - ground);
        if (y > prev + 1e-5) != rising && (y - prev).abs() > 1e-5 {
            rising = !rising;
            reversals += 1;
        }
        prev = y;
    }
    #[allow(clippy::cast_precision_loss, reason = "small")]
    let n = speeds.len() as f32;
    let mean = speeds.iter().sum::<f32>() / n;
    let var = speeds.iter().map(|s| (s - mean).powi(2)).sum::<f32>() / n;
    let min = speeds.iter().copied().fold(f32::INFINITY, f32::min);
    Run { speed: mean, cv: var.sqrt() / mean, min_ratio: min / mean, apex, landed: root(&app, player).y - ground, reversals }
}

#[test]
fn walk_and_jump_match_at_30_60_144_fps() {
    let runs: Vec<(u32, Run)> = [30, 60, 144].into_iter().map(|fps| (fps, run(fps))).collect();
    let (_, base) = &runs[1];
    for (fps, r) in &runs {
        eprintln!(
            "{fps} fps: speed {:.3} m/s, cv {:.4}, min step {:.3}, apex {:.3} m, landed {:.3} m, reversals {}",
            r.speed, r.cv, r.min_ratio, r.apex, r.landed, r.reversals
        );
        assert!(r.speed > 1.0, "{fps} fps: walks ({:.2} m/s)", r.speed);
        assert!(r.cv < 0.02, "{fps} fps: even frame steps (cv {:.4})", r.cv);
        assert!(r.min_ratio > 0.9, "{fps} fps: no stalled frame ({:.3})", r.min_ratio);
        assert!((r.speed - base.speed).abs() < 0.02 * base.speed, "{fps} fps: speed {:.3} vs {:.3} at 60", r.speed, base.speed);
        assert!(r.apex > 0.3, "{fps} fps: jumps ({:.3} m)", r.apex);
        assert!((r.apex - base.apex).abs() < 0.02, "{fps} fps: apex {:.3} vs {:.3} at 60", r.apex, base.apex);
        assert!(r.landed.abs() < 0.05, "{fps} fps: lands ({:.3} m)", r.landed);
        assert_eq!(r.reversals, 1, "{fps} fps: one smooth arc");
    }
}

/// A physics world of fixed boxes (center, half extents, layer) and their bodies.
fn boxes(list: &[(Vec3, Vec3, Layer)]) -> (Physics, Vec<BodyId>) {
    let ws = WorldspaceId::new("test");
    let mut physics = Physics::default();
    let ids = list
        .iter()
        .map(|(c, h, layer)| physics.insert(&ws, &sf_physics::BodyDesc::fixed(WorldTransform::from_pos(pos(*c)), sf_physics::ShapeRef::Box(*h), *layer)))
        .collect();
    physics.world_mut(&ws).expect("world").refresh_queries();
    (physics, ids)
}

#[test]
fn focus_ray_takes_the_nearest_hit_and_an_actor_in_front_wins() {
    let ws = WorldspaceId::new("test");
    let small = Vec3::splat(0.1);
    let (physics, ids) = boxes(&[(Vec3::new(0.0, 0.0, -1.5), small, Layer::PROP), (Vec3::new(0.0, 0.0, -2.5), small, Layer::PROP)]);
    let world = physics.world(&ws);
    let owner = |b: BodyId| ids.iter().position(|i| *i == b).map(|i| ScriptHandle(i as u128 + 1));
    let ray = |actors: &[ActorShape]| focus_ray(world, WorldPos::ORIGIN, Vec3::NEG_Z, 0.0, 5.0, owner, actors);
    let (h, t) = ray(&[]).expect("hits the boxes");
    assert_eq!(h, ScriptHandle(1), "the nearer of two items");
    assert!((t - 1.4).abs() < 1e-3, "at its face ({t})");
    // An NPC (feet 1 m down, 1.8 m tall) standing in front of the item.
    let npc = ActorShape { handle: ScriptHandle(9), feet: pos(Vec3::new(0.0, -1.0, -1.0)), radius: 0.3, height: 1.8 };
    let (h, t) = ray(&[npc]).expect("hits the NPC");
    assert_eq!(h, ScriptHandle(9), "the NPC in front wins");
    assert!((t - 0.7).abs() < 1e-3, "at its chest ({t})");
    // Behind the item, the NPC loses; off the ray, it is missed.
    let behind = ActorShape { feet: pos(Vec3::new(0.0, -1.0, -2.0)), ..npc };
    assert_eq!(ray(&[behind]).map(|(h, _)| h), Some(ScriptHandle(1)));
    let aside = ActorShape { feet: pos(Vec3::new(1.0, -1.0, -1.0)), ..npc };
    assert_eq!(ray(&[aside]).map(|(h, _)| h), Some(ScriptHandle(1)));
    // A wall (a body with no placement) in front blocks everything behind it.
    let (physics, _) = boxes(&[(Vec3::new(0.0, 0.0, -0.5), small, Layer::STATIC), (Vec3::new(0.0, 0.0, -1.5), small, Layer::PROP)]);
    assert_eq!(focus_ray(physics.world(&ws), WorldPos::ORIGIN, Vec3::NEG_Z, 0.0, 5.0, |_| None, &[npc]), None);
}

/// BG-405: in third person somebody between the camera and the player is behind them: what is in front stays in focus.
#[test]
fn who_stands_behind_the_player_takes_no_focus() {
    let ws = WorldspaceId::new("test");
    let (physics, _) = boxes(&[(Vec3::new(0.0, 0.0, -4.5), Vec3::splat(0.1), Layer::PROP)]);
    let behind = ActorShape { handle: ScriptHandle(9), feet: pos(Vec3::new(0.0, -1.0, -1.5)), radius: 0.3, height: 1.8 };
    let front = ActorShape { handle: ScriptHandle(8), feet: pos(Vec3::new(0.0, -1.0, -3.8)), ..behind };
    let ray = |arm, actors: &[ActorShape]| focus_ray(physics.world(&ws), WorldPos::ORIGIN, Vec3::NEG_Z, arm, 2.0, |_| Some(ScriptHandle(1)), actors);
    let (h, t) = ray(3.0, &[behind]).expect("the item in front");
    assert_eq!(h, ScriptHandle(1));
    assert!((t - 1.4).abs() < 1e-3, "measured from the player ({t})");
    assert_eq!(ray(3.0, &[behind, front]).map(|(h, _)| h), Some(ScriptHandle(8)));
    assert_eq!(ray(0.0, &[behind]).map(|(h, _)| h), Some(ScriptHandle(9)), "first person: they are in front");
}

/// BG-371: a view high over a town starts the player just over the ground, not in a fall that kills.
#[test]
fn a_high_camera_drops_the_player_in_near_the_ground() {
    let ws = WorldspaceId::new("test");
    let (physics, _) = boxes(&[(Vec3::new(0.0, -0.15, 0.0), Vec3::new(5.0, 0.15, 5.0), Layer::STATIC)]);
    let world = physics.world(&ws);
    let height = |eye: Vec3| WorldPos::ORIGIN.delta_f32(drop_in(world, pos(eye))).y;
    assert!((height(Vec3::new(0.0, 60.0, 0.0)) - DROP_IN_M).abs() < 1e-3);
    assert!((height(Vec3::new(0.0, 1.5, 0.0)) - 1.5).abs() < 1e-3, "near the ground it starts at the eye");
    assert!((height(Vec3::new(50.0, 60.0, 0.0)) - 60.0).abs() < 1e-3, "no ground: the eye");
}

#[test]
fn interior_floor_is_under_the_roof() {
    let ws = WorldspaceId::new("test");
    let slab = Vec3::new(5.0, 0.15, 5.0);
    let (physics, _) =
        boxes(&[(Vec3::new(0.0, -0.15, 0.0), slab, Layer::STATIC), (Vec3::new(0.0, 3.15, 0.0), slab, Layer::STATIC)]);
    let world = physics.world(&ws).expect("world");
    let height = MoverParams::default().height;
    for eye in [10.0, 1.5] {
        let floor = floor_below(world, pos(Vec3::new(0.5, eye, 0.5)), height).expect("finds the floor");
        assert!(WorldPos::ORIGIN.delta_f32(floor).y.abs() < 1e-3, "eye {eye}: floor at 0, got {:?}", floor.to_f64());
    }
    // No ceiling: not an interior floor.
    let (open, _) = boxes(&[(Vec3::new(0.0, -0.15, 0.0), slab, Layer::STATIC)]);
    assert_eq!(floor_below(open.world(&ws).expect("world"), pos(Vec3::new(0.0, 10.0, 0.0)), height), None);
    // An arrival marker wins over the floor and gives the heading.
    let marker = WorldTransform::from_pos(pos(Vec3::new(2.0, 1.2, 0.0)));
    let (at, yaw) = interior_spawn(&[marker], Some(world), pos(Vec3::new(0.0, 10.0, 0.0))).expect("spawn");
    assert_eq!(at, marker.pos);
    assert!(yaw.is_some());
}

// ---- keymap (ROADMAP 2.1b, controls.rs) -----------------------------------------------------

/// A keymap with a profile's `[bindings.gameplay]` entries applied (what a restart loads).
fn keymap_with(gameplay: &str) -> sf_ui::Keymap {
    let mut keymap = mw_controls_bevy::keymap();
    let profile = sf_mods::Profile::from_toml("test", &format!("[bindings.gameplay]\n{gameplay}\n")).expect("profile parses");
    assert!(keymap.load_from(&profile).is_empty());
    keymap
}

pub(crate) fn hold_key(app: &mut App, key: KeyCode, down: bool) {
    let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
    if down { keys.press(key) } else { keys.release(key) }
}

/// A connected gamepad at rest.
pub(crate) fn spawn_pad(app: &mut App) -> Entity {
    app.world_mut().spawn(Gamepad::default()).id()
}

/// Presses or lets go a button of `pad`, as the device's events would leave it.
pub(crate) fn hold_button(app: &mut App, pad: Entity, button: GamepadButton, down: bool) {
    let mut pad = app.world_mut().get_mut::<Gamepad>(pad).expect("a pad");
    if down { pad.digital_mut().press(button) } else { pad.digital_mut().release(button) }
    pad.analog_mut().set(button, if down { 1.0 } else { 0.0 });
}

/// Highest rise above the start over `secs`, holding `key` for the first 0.1 s.
fn rise_on(app: &mut App, player: Entity, key: KeyCode) -> f32 {
    for _ in 0..frames(60, 0.5) {
        app.update();
    }
    let ground = root(app, player).y;
    let mut apex = 0.0_f32;
    for i in 0..frames(60, 1.0) {
        hold_key(app, key, i < frames(60, 0.1));
        app.update();
        apex = apex.max(root(app, player).y - ground);
    }
    apex
}

#[test]
fn rebound_jump_in_the_keymap_drives_the_jump() {
    let keymap = keymap_with(r#"jump = { kbm = ["key:KeyJ"] }"#);
    assert_eq!(keymap.bound(&mw_controls_bevy::Control::Jump.id(), sf_ui::Device::Kbm), ["key:KeyJ"]);
    let (mut app, player) = app_with(60, &keymap);
    assert!(rise_on(&mut app, player, KeyCode::Space) < 0.05, "Space no longer jumps");
    let apex = rise_on(&mut app, player, KeyCode::KeyJ);
    assert!(apex > 0.5, "J jumps: apex {apex}");
}

fn mode(app: &App, player: Entity) -> sf_action::Mode {
    app.world().get::<ActionCharacter>(player).unwrap().state.mode.mode
}

/// Sneak's mode after each step of `presses` (key down for 3 frames, then up for 3).
fn sneak_modes(keymap: &sf_ui::Keymap, presses: usize) -> Vec<(sf_action::Mode, sf_action::Mode)> {
    let (mut app, player) = app_with(60, keymap);
    for _ in 0..10 {
        app.update();
    }
    (0..presses)
        .map(|_| {
            hold_key(&mut app, KeyCode::ControlLeft, true);
            for _ in 0..3 {
                app.update();
            }
            let down = mode(&app, player);
            hold_key(&mut app, KeyCode::ControlLeft, false);
            for _ in 0..3 {
                app.update();
            }
            (down, mode(&app, player))
        })
        .collect()
}

#[test]
fn sneak_holds_by_default_and_toggles_when_set() {
    use sf_action::Mode::{Normal, Sneak};
    assert_eq!(sneak_modes(&mw_controls_bevy::keymap(), 1), [(Sneak, Normal)], "hold: sneak while Ctrl is down");
    let toggle = keymap_with(r#"sneak = { press = "toggle" }"#);
    assert_eq!(toggle.press_mode(&mw_controls_bevy::Control::Sneak.id()), Some(sf_ui::PressMode::Toggle));
    assert_eq!(sneak_modes(&toggle, 2), [(Sneak, Sneak), (Normal, Normal)], "toggle: a press on, the next off");
}

/// ROADMAP 2.1e, from the default keys: W jogs, W + Caps Lock walks, Shift on top sprints; the toggle option
/// keeps walking after the key is up.
#[test]
fn the_walk_key_walks_until_released_or_toggled_off() {
    use KeyCode::{CapsLock, KeyW, ShiftLeft};
    use sf_controller::Gait;
    let gait_after = |keymap: &sf_ui::Keymap, steps: &[(KeyCode, bool)]| {
        let (mut app, player) = app_setup(60, keymap, |_| {});
        for _ in 0..10 {
            app.update();
        }
        for &(key, down) in steps {
            hold_key(&mut app, key, down);
            for _ in 0..30 {
                app.update();
            }
        }
        app.world().get::<ActionCharacter>(player).unwrap().output.intent.gait
    };
    let hold = keymap_with("");
    assert_eq!(gait_after(&hold, &[(KeyW, true)]), Gait::Run);
    assert_eq!(gait_after(&hold, &[(KeyW, true), (CapsLock, true)]), Gait::Walk);
    assert_eq!(gait_after(&hold, &[(KeyW, true), (CapsLock, true), (CapsLock, false)]), Gait::Run);
    assert_eq!(gait_after(&hold, &[(KeyW, true), (CapsLock, true), (ShiftLeft, true)]), Gait::Sprint);
    let toggle = keymap_with(r#"walk = { press = "toggle" }"#);
    assert_eq!(gait_after(&toggle, &[(KeyW, true), (CapsLock, true), (CapsLock, false)]), Gait::Walk);
}

/// SW-5b (swimming.md): a toggled sneak clears when the body starts swimming; in water Ctrl is
/// the dive key, held only while held; on land (once the key is up) the toggle works as before.
#[test]
fn sneak_toggle_clears_in_water_and_holds_there() {
    let toggle = keymap_with(r#"sneak = { press = "toggle" }"#);
    let (mut app, player) = app_setup(60, &toggle, |app| {
        app.add_systems(Update, swim_keys::swim_sneak_hold);
    });
    let held = |app: &App| app.world().get::<ActionCharacter>(player).unwrap().command.held(ActionClass::Sneak);
    let set_mode = |app: &mut App, mode: MoverMode| app.world_mut().get_mut::<ActionBody>(player).unwrap().loco.mode = mode;
    let run = |app: &mut App, ctrl: bool| {
        hold_key(app, KeyCode::ControlLeft, ctrl);
        for _ in 0..3 {
            app.update();
        }
    };
    for _ in 0..10 {
        app.update();
    }
    run(&mut app, true);
    run(&mut app, false);
    assert!(held(&app), "on land a press toggles sneak on");

    set_mode(&mut app, MoverMode::Swim { surface: 1.0 });
    run(&mut app, false);
    assert!(!held(&app), "the toggle clears once the body swims");
    run(&mut app, true);
    assert!(held(&app), "in water Ctrl held dives");
    run(&mut app, false);
    assert!(!held(&app), "in water the release stops the dive (no toggle)");

    run(&mut app, true);
    set_mode(&mut app, MoverMode::Ground);
    run(&mut app, true);
    assert!(held(&app), "climbing out with Ctrl down: held, as a hold");
    run(&mut app, false);
    assert!(!held(&app), "released on land: no toggle turned on by the held key");
    run(&mut app, true);
    run(&mut app, false);
    assert!(held(&app), "on land the toggle is back: a press on");
    run(&mut app, true);
    run(&mut app, false);
    assert!(!held(&app), "the next press off");
}

/// ROADMAP 2.1f: Ctrl held standing still (the real key, bindings and `sf_action` step) gives
/// the intent the avatar feed turns into the graph's `sneaking` ([`crate::avatar::sneaking`]):
/// on at zero velocity for as long as the key is held, off after release.
#[test]
fn sneak_key_held_standing_still_feeds_sneaking() {
    let (mut app, player) = app(60);
    let intent = |app: &App| app.world().get::<ActionCharacter>(player).unwrap().output.intent;
    for _ in 0..10 {
        app.update();
    }
    assert!(!avatar::sneaking(&intent(&app)), "standing, no key");
    hold_key(&mut app, KeyCode::ControlLeft, true);
    for f in 0..frames(60, 1.0) {
        app.update();
        if f < 3 {
            continue; // the press reaches the step on the next fixed tick
        }
        assert_eq!(mode(&app, player), sf_action::Mode::Sneak);
        let i = intent(&app);
        assert!(avatar::sneaking(&i), "frame {f}: Ctrl held, standing still");
        assert_eq!(i.desired_velocity, Vec3::ZERO);
    }
    hold_key(&mut app, KeyCode::ControlLeft, false);
    for _ in 0..3 {
        app.update();
    }
    assert_eq!(mode(&app, player), sf_action::Mode::Normal);
    assert!(!avatar::sneaking(&intent(&app)), "released");
}

#[test]
fn rebinds_and_press_modes_round_trip_through_the_profile_file() {
    use mw_controls_bevy::Control;
    let mut keymap = mw_controls_bevy::keymap();
    let jump = sf_ui::SlotRef { action: Control::Jump.id(), device: sf_ui::Device::Kbm, slot: 0 };
    let proposal = keymap.propose(&jump, "key:KeyJ").unwrap();
    keymap.apply(&proposal, sf_ui::Resolution::Swap).unwrap();
    assert_eq!(keymap.set_press_mode(&Control::Sneak.id(), sf_ui::PressMode::Toggle), Ok(true));
    assert!(keymap.set_press_mode(&Control::Jump.id(), sf_ui::PressMode::Toggle).is_err(), "jump offers no choice");
    let mut profile = sf_mods::Profile { name: "keymap-test".into(), ..Default::default() };
    assert!(keymap.save_to(&mut profile));
    let dir = std::env::temp_dir().join(format!("bw-keymap-{}", std::process::id()));
    profile.save(&dir).unwrap();
    // A restart: a fresh keymap from the file.
    let mut restarted = mw_controls_bevy::keymap();
    assert!(restarted.load_from(&mw_controls_bevy::reload(&dir, "keymap-test")).is_empty());
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(restarted.bound(&Control::Jump.id(), sf_ui::Device::Kbm), ["key:KeyJ"]);
    assert_eq!(restarted.bound(&Control::Jump.id(), sf_ui::Device::Gamepad), ["pad:South"], "pad untouched");
    assert_eq!(restarted.press_mode(&Control::Sneak.id()), Some(sf_ui::PressMode::Toggle));
    assert_eq!(restarted.press_mode(&Control::Sprint.id()), Some(sf_ui::PressMode::Hold));
    assert!(restarted.conflicts().is_empty(), "defaults conflict: {:?}", restarted.conflicts());
}

/// S4-a (physics-fix-plan.md slice 2): a body restored 1.5 m above a floor whose cell activates
/// frames later holds still while gated (a witness without the gate falls through the missing
/// floor), then lands on it. Sanity only: no NaN, not below the floor top.
#[test]
fn arrival_waits_for_the_floor_cell_then_lands() {
    use sf_world::{
        Anchor, AnchorId, AnchorRole, IndexParams, Location, ModelInfo, Placement, PlacementClass, PlacementFlags, RecordRef, Scheduler,
        Stage, StageStep, TickInput, build_directory, build_pages,
    };
    use sf_world_bevy::{Streaming, StreamingConfig};

    let ws = WorldspaceId::new("test");
    let level = Level::parse(&LEVEL).expect("flat-slopes parses");
    let floor_y = 0.0;
    let (mut app, player) = app(60);
    let above = pos(level.spawn("start").unwrap().at + Vec3::Y * 1.5);
    // The floor's cell: a scheduler that knows it, not yet activated; no collision yet.
    let floor = Placement {
        id: PlacementId(1),
        base: RecordRef::new("TEST", "floor"),
        model: Some(sf_vfs::VfsPath::new("floor.nif").unwrap()),
        transform: WorldTransform { pos: above, ..WorldTransform::IDENTITY },
        class: PlacementClass::Static,
        flags: PlacementFlags::empty(),
    };
    let params = IndexParams::default();
    let models = |_: &sf_vfs::VfsPath| Some(ModelInfo { min: Vec3::splat(-0.5), max: Vec3::splat(0.5), bytes: 1000, lod_distance: 100.0 });
    let (pages, _) = build_pages(&params, [floor], &models);
    let mut streaming = Streaming::new(StreamingConfig::default());
    let mut scheduler = Scheduler::new(StreamingConfig::default().scheduler);
    assert!(scheduler.add_worldspace(build_directory(ws.clone(), &params, &pages), None));
    *streaming.scheduler_mut() = scheduler;
    app.insert_resource(Statics(StaticWorld::new(WorldPos::ORIGIN)))
        .insert_resource(streaming)
        .insert_resource(PhysicsStreaming::default())
        .insert_resource(ActiveWorldspace(Some(ws.clone())))
        .init_resource::<FadeTransition>()
        .insert_resource(PlayerMode { on: true, paused: false, body: Some(player), last_ground: None })
        .init_resource::<ArrivalSpot>()
        .add_message::<StartTravel>()
        .add_systems(Update, await_ground::<Statics>);
    let witness = app.world_mut().spawn(ActionBody::new(Locomotion::new(above, 0.0), MoverParams::default(), WorldPos::ORIGIN)).id();
    let character = ActionCharacter::new(CharacterId(2), ActionState::new(RuleKey::of("loco")), CharacterParams::default());
    app.world_mut().entity_mut(witness).insert(character);
    app.world_mut().get_mut::<ActionBody>(player).unwrap().teleport(above, 0.0);
    app.world_mut().entity_mut(player).insert((PlayerBody, AwaitingGround));
    let y = |app: &App, e: Entity| WorldPos::ORIGIN.delta_f32(app.world().get::<ActionBody>(e).unwrap().loco.position).y;

    for _ in 0..60 {
        app.update();
        assert!((y(&app, player) - 1.5).abs() < 1e-4, "the gated body moved: {}", y(&app, player));
    }
    assert!(app.world().get::<AwaitingGround>(player).is_some(), "released before the floor's cell activated");
    assert!(y(&app, witness) < floor_y - 0.5, "witness: an ungated body falls through the missing floor: {}", y(&app, witness));

    // The floor's cell activates and its collision is in.
    let mut now = 0.0;
    let mut frames = 0;
    loop {
        let mut streaming = app.world_mut().resource_mut::<Streaming>();
        let s = streaming.scheduler_mut();
        let cell = s.directory(&ws).unwrap().partition.cell_of(above);
        if s.level(&ws, cell) >= sf_world::Level::Active {
            break;
        }
        let anchors: Vec<Anchor> =
            [AnchorRole::Gameplay, AnchorRole::Visual].into_iter().zip(0..).map(|(role, i)| Anchor::new(AnchorId(i), role, Location::new(ws.clone(), above))).collect();
        let report = s.update(&TickInput { now, anchors: &anchors });
        for id in report.start {
            match s.request(id).map(|r| r.stage) {
                Some(Stage::Fetch) => s.fetched(id, now, 1, 1),
                Some(Stage::Assets) => s.assets_loaded(id, now),
                _ => false,
            };
        }
        for stage in [Stage::Deactivate, Stage::Despawn, Stage::Spawn, Stage::Upload, Stage::Activate] {
            s.run_stage(stage, &mut |_| StageStep { cost: 0.01, done: true });
        }
        now += 1.0 / 60.0;
        frames += 1;
        assert!(frames < 2000, "the floor's cell never activated");
    }
    app.insert_resource(statics(&level, &mut SurfaceNames::default()));
    for _ in 0..120 {
        app.update();
    }
    assert!(app.world().get::<AwaitingGround>(player).is_none(), "the body was never released");
    let landed = y(&app, player);
    assert!(landed.is_finite() && landed > floor_y - 0.05 && landed < 0.5, "the released body lands on the floor: {landed}");
}

/// The arrival gate of [`app`]'s player on `flat-slopes` (`Statics` as its ground), with no
/// collision streaming (the release waits only for the fade) and `physics` for the fall guards.
fn gated(physics: Physics) -> (App, Entity) {
    let (mut app, player) = app(60);
    app.insert_resource(physics)
        .insert_resource(ActiveWorldspace(Some(WorldspaceId::new("test"))))
        .init_resource::<FadeTransition>()
        .insert_resource(PlayerMode { on: true, paused: false, body: Some(player), last_ground: None })
        .init_resource::<ArrivalSpot>()
        .add_message::<StartTravel>();
    add_ground_guards::<Statics>(&mut app);
    app.world_mut().entity_mut(player).insert(PlayerBody);
    (app, player)
}

fn feet_y(app: &App, player: Entity) -> f32 {
    WorldPos::ORIGIN.delta_f32(app.world().get::<ActionBody>(player).unwrap().loco.position).y
}

/// S4-b (physics-fix-plan.md slice 3): a body released above the floor, or sunk into it, is
/// put on its top (two-stage ground find) and seeds `last_ground`. Sanity only.
#[test]
fn release_places_the_feet_on_the_floor_and_seeds_last_ground() {
    let start = pos(Level::parse(&LEVEL).unwrap().spawn("start").unwrap().at);
    for dy in [0.4, -0.3] {
        let (mut app, player) = gated(Physics::default());
        app.world_mut().get_mut::<ActionBody>(player).unwrap().teleport(start.offset(Vec3::Y * dy), 0.0);
        app.world_mut().entity_mut(player).insert(AwaitingGround);
        app.update();
        assert!(app.world().get::<AwaitingGround>(player).is_none(), "{dy}: released");
        let y = feet_y(&app, player);
        assert!(y.is_finite() && (0.0..0.06).contains(&y), "{dy}: feet on the floor top: {y}");
        let ground = app.world().resource::<PlayerMode>().last_ground.expect("last_ground seeded");
        assert!(WorldPos::ORIGIN.delta_f32(ground).y.abs() < 0.06, "{dy}: last_ground on the floor");
        assert!(app.world().resource::<ArrivalSpot>().0.is_some(), "{dy}: arrival spot refined");
    }
}

/// S4-b: in an interior, a body over a hole falls; past the cell's lowest fixed body (the
/// floor's bottom, from the physics world) it goes back to the arrival spot and lands there.
/// Sanity only: returned, no NaN, on the floor.
#[test]
fn fall_into_the_interior_void_returns_to_the_arrival_spot() {
    let start = pos(Level::parse(&LEVEL).unwrap().spawn("start").unwrap().at);
    // The 80 m floor's bounds: the lowest fixed body is its bottom, y -0.5.
    let (physics, _) = boxes(&[(Vec3::new(0.0, -0.25, 0.0), Vec3::new(40.0, 0.25, 40.0), Layer::STATIC)]);
    let (mut app, player) = gated(physics);
    app.world_mut().resource_mut::<ArrivalSpot>().0 = Some((start, 0.0));
    // Off the floor's edge: nothing below.
    app.world_mut().get_mut::<ActionBody>(player).unwrap().teleport(pos(Vec3::new(60.0, 0.5, 0.0)), 0.0);
    let mut lowest = f32::MAX;
    let mut returned = false;
    for _ in 0..frames(60, 4.0) {
        app.update();
        let at = WorldPos::ORIGIN.delta_f32(app.world().get::<ActionBody>(player).unwrap().loco.position);
        assert!(at.is_finite(), "NaN: {at}");
        lowest = lowest.min(at.y);
        returned |= at.x.abs() < 1.0;
    }
    assert!(lowest < -0.5, "the body over the hole fell: {lowest}");
    assert!(returned, "returned to the arrival spot");
    let at = WorldPos::ORIGIN.delta_f32(app.world().get::<ActionBody>(player).unwrap().loco.position);
    assert!(start.delta_f32(pos(at)).xz().length() < 0.5 && (-0.05..0.5).contains(&at.y), "lands at the arrival spot: {at}");
}

/// The player arrives at `at` on `flat-slopes` (its 80 m floor ends at 40 m) and lives on for two seconds.
fn arrives(at: Vec3, stood: Option<(Location, f32)>) -> (App, Entity, Vec<StartTravel>) {
    // Bounds only: the fall guard's lowest body is far up, so that it acts at once.
    let (physics, _) = boxes(&[(Vec3::new(0.0, -0.25, 0.0), Vec3::new(40.0, 0.25, 40.0), Layer::STATIC)]);
    let (mut app, player) = gated(physics);
    app.world_mut().spawn(PlayerCamera::new(player));
    app.world_mut().get_mut::<ActionBody>(player).unwrap().teleport(pos(at), 0.0);
    *app.world_mut().resource_mut::<ArrivalSpot>() = ArrivalSpot(Some((pos(at), 0.0)), stood);
    app.world_mut().entity_mut(player).insert(AwaitingGround);
    let mut sent = Vec::new();
    for _ in 0..frames(60, 2.0) {
        app.update();
        sent.extend(app.world_mut().resource_mut::<Messages<StartTravel>>().drain());
    }
    (app, player, sent)
}

/// BG-33: an arrival spot with nothing below ends on the nearest ground, instead of falling and coming back for ever.
#[test]
fn an_arrival_over_a_hole_ends_on_the_ground_beside_it() {
    let (app, player, sent) = arrives(Vec3::new(0.0, 0.5, 45.0), None);
    let at = WorldPos::ORIGIN.delta_f32(app.world().get::<ActionBody>(player).unwrap().loco.position);
    assert!((-0.05..0.1).contains(&at.y) && at.z < 40.0 && at.z > 35.0, "on the floor, near its edge: {at}");
    let spot = WorldPos::ORIGIN.delta_f32(app.world().resource::<ArrivalSpot>().0.unwrap().0);
    assert!(spot.z < 40.0, "the fall guards bring the player here from now on: {spot}");
    assert!(sent.is_empty());
}

/// BG-33: a place whose ground never loaded sends the player back to where they last stood, once.
#[test]
fn an_arrival_with_no_ground_around_goes_back_to_where_the_player_stood() {
    let stood = Location::new(WorldspaceId::new("before"), pos(Vec3::new(3.0, 1.0, 2.0)));
    let (app, _, sent) = arrives(Vec3::new(500.0, 0.5, 0.0), Some((stood.clone(), 0.7)));
    assert_eq!(sent.len(), 1, "once");
    assert_eq!(sent[0].to.worldspace, stood.worldspace);
    assert!((stood.pos.delta_f32(sent[0].to.pos) - Vec3::Y * mw_doors_bevy::ARRIVAL_EYE_M).length() < 1e-4, "the eye over the feet");
    let facing = Look::from_dir(sent[0].rotation * Vec3::NEG_Z).yaw;
    assert!((facing - 0.7).abs() < 1e-4, "facing as they stood: {facing}");
    assert!(app.world().resource::<ArrivalSpot>().1.is_none(), "forgotten until they stand again");
}

/// BG-33 through the real fade: a door into a place without ground, and the way back to where the player stood before
/// it, in the place they stood in. Held all the way, and no moment in between in which a save could be made.
#[test]
fn the_way_back_from_a_place_without_ground_leads_to_where_the_player_stood() {
    let (home, cellar) = (WorldspaceId::new("test"), WorldspaceId::new("a made-up cellar"));
    let start = home.clone();
    let level = Level::parse(&LEVEL).expect("flat-slopes parses");
    let (mut app, player) = app_on(&level, 60, &mw_controls_bevy::keymap(), move |app| {
        app.add_plugins((AssetPlugin::default(), bevy_mesh::MeshPlugin));
        app.init_asset::<StandardMaterial>();
        app.add_plugins(sf_world_bevy::WorldStreamingPlugin { config: sf_world_bevy::StreamingConfig::default() })
            .insert_resource(ActiveWorldspace(Some(start)))
            .init_resource::<Physics>()
            .init_resource::<ArrivalSpot>()
            .init_resource::<RestoreBody>()
            .insert_resource(PlayerMode { on: true, paused: false, body: None, last_ground: None })
            .add_systems(Update, arrive);
        add_ground_guards::<Statics>(app);
        let mut fade = app.world_mut().resource_mut::<FadeTransition>();
        (fade.fade_secs, fade.max_hold_secs) = (0.1, 0.2);
    });
    app.world_mut().resource_mut::<PlayerMode>().body = Some(player);
    app.world_mut().entity_mut(player).insert(PlayerBody);
    let root = sf_world_bevy::WorldspaceRegistry::ensure_in(app.world_mut(), &home).root;
    let stood = app.world().get::<ActionBody>(player).unwrap().loco.position;
    let (cell, transform) = to_grid(stood);
    let camera = app.world_mut().spawn((cell, transform, PlayerCamera::new(player), ChildOf(root))).id();
    for _ in 0..30 {
        app.update();
    }
    let to = Location::new(cellar.clone(), pos(Vec3::new(500.0, 2.0, 0.0)));
    app.world_mut().write_message(StartTravel { traveler: camera, to, rotation: Quat::IDENTITY, reload: false, party: true });
    app.update();
    let mut been = Vec::new();
    for _ in 0..3000 {
        app.update();
        let world = app.world();
        let active = world.resource::<ActiveWorldspace>().0.clone().unwrap();
        if been.last() != Some(&active) {
            been.push(active);
        }
        if !world.resource::<FadeTransition>().is_active() {
            break;
        }
        let held = world.get::<AwaitingGround>(player).is_some();
        assert!(held || !(world.resource::<FadeTransition>().travel_ahead() && been.len() == 2), "let go while it waited for the way back");
    }
    assert_eq!(been, [home.clone(), cellar, home.clone()], "there and back, with nothing in between");
    let feet = app.world().get::<ActionBody>(player).unwrap().loco.position;
    assert!(stood.delta_f32(feet).length() < 0.5, "where they stood: {:?}, now {:?}", stood.to_f64(), feet.to_f64());
    let kept = app.world().resource::<ArrivalSpot>().1.clone().map(|(l, _)| l.worldspace);
    assert!(kept.is_none_or(|ws| ws == home));
}

/// Standing records the place [`await_ground`] goes back to; a load forgets the one of the life before.
#[test]
fn the_player_remembers_where_they_stood_until_a_load() {
    let (mut app, _, _) = arrives(Vec3::new(0.0, 0.0, 0.0), None);
    let stood = app.world().resource::<ArrivalSpot>().1.clone().expect("stands").0;
    assert_eq!(stood.worldspace, WorldspaceId::new("test"));
    app.init_resource::<RestoreBody>().add_message::<TravelArrived>().add_systems(Update, arrive.before(guard_fall));
    let camera = app.world_mut().query_filtered::<Entity, With<PlayerCamera>>().single(app.world()).unwrap();
    for (reload, kept) in [(false, true), (true, false)] {
        let to = Location::new(WorldspaceId::new("test"), pos(Vec3::new(500.0, 2.0, 0.0)));
        app.world_mut().write_message(TravelArrived { traveler: camera, to, rotation: Quat::IDENTITY, reload });
        app.world_mut().run_system_cached(arrive).unwrap();
        assert_eq!(app.world().resource::<ArrivalSpot>().1.is_some(), kept, "reload {reload}");
    }
}

/// Gameplay grabs the cursor in either view while a body is driven, and in the free camera (F11);
/// pausing (menus, dialogue), the console, losing focus or waiting for the body frees it.
#[test]
fn cursor_grab_follows_gameplay() {
    let body = Some(Entity::from_raw_u32(1).unwrap());
    let mode = |on, body, paused| PlayerMode { on, paused, body, last_ground: None };
    assert!(wants_grab(&mode(true, body, false), true, false));
    assert!(wants_grab(&mode(false, None, false), true, false), "free camera (F11)");
    assert!(!wants_grab(&mode(true, body, true), true, false), "paused");
    assert!(!wants_grab(&mode(false, None, true), true, false), "a menu over the free camera");
    assert!(!wants_grab(&mode(true, body, false), true, true), "console open");
    assert!(!wants_grab(&mode(true, body, false), false, false), "unfocused");
    assert!(!wants_grab(&mode(true, None, false), true, false), "no body yet");
    // Windows' `Locked` pins the cursor wherever it is, possibly outside the window.
    assert_eq!(GAMEPLAY_GRAB == CursorGrabMode::Confined, cfg!(target_os = "windows"));
}

/// Owner 2026-10-27: a click showed the cursor again. Bevy's free camera controller frees and shows
/// it on its grab button's release; while gameplay wants the grab, the next frame takes it back.
/// A menu frees it once and leaves it to the menu.
#[test]
fn a_click_that_frees_the_cursor_is_grabbed_back() {
    let mut app = App::new();
    app.insert_resource(PlayerMode { on: false, paused: false, body: None, last_ground: None })
        .add_systems(Update, grab_cursor);
    let window = app.world_mut().spawn((Window { focused: true, ..Window::default() }, CursorOptions::default(), PrimaryWindow)).id();
    let cursor = |app: &App| {
        let c = app.world().get::<CursorOptions>(window).unwrap();
        (c.visible, c.grab_mode)
    };
    app.update();
    assert_eq!(cursor(&app), (false, GAMEPLAY_GRAB), "the free camera grabs");
    // As `run_freecamera_controller` on the right button's release.
    let mut c = app.world_mut().get_mut::<CursorOptions>(window).unwrap();
    c.visible = true;
    c.grab_mode = CursorGrabMode::None;
    app.update();
    assert_eq!(cursor(&app), (false, GAMEPLAY_GRAB), "grabbed back");
    app.world_mut().resource_mut::<PlayerMode>().paused = true;
    app.update();
    assert_eq!(cursor(&app), (true, CursorGrabMode::None), "a menu frees it");
    let mut c = app.world_mut().get_mut::<CursorOptions>(window).unwrap();
    c.grab_mode = CursorGrabMode::Confined;
    app.update();
    assert_eq!(cursor(&app).1, CursorGrabMode::Confined, "freed once, then left alone");
}

/// CB-1: Shift is the shared Dodge / Sprint button; held with W for a second it sprints and
/// never rolls (each tick's mode and whether the sampled command pressed Dodge).
#[test]
fn held_shift_sprints_and_never_dodges() {
    let (mut app, player) = app_with(60, &mw_controls_bevy::keymap());
    for _ in 0..10 {
        app.update();
    }
    hold_key(&mut app, KeyCode::KeyW, true);
    for _ in 0..10 {
        app.update();
    }
    hold_key(&mut app, KeyCode::ShiftLeft, true);
    let mut seen = Vec::new();
    for _ in 0..60 {
        app.update();
        let c = app.world().get::<ActionCharacter>(player).unwrap();
        seen.push((c.state.mode.mode, c.command.pressed(ActionClass::Dodge), c.command.held(ActionClass::Sprint)));
    }
    assert!(seen.iter().all(|&(_, dodge, _)| !dodge), "held Shift rolled: {seen:?}");
    // From the 18th held tick on, every tick sprints (CB-1: it sprinted one tick, then dropped).
    let free_run = seen.iter().filter(|&&(m, _, _)| m == sf_action::Mode::FreeRun).count();
    assert!(free_run >= 30, "held Shift didn't keep sprinting ({free_run} ticks): {seen:?}");
}

/// Sprint set to toggle, running: one tap of Shift starts the sprint at once and it stays; the next ends it, with no
/// roll (the two are further apart than a tap may last).
#[test]
fn a_toggled_sprint_starts_on_the_press_and_ends_on_the_next() {
    let mut keymap = mw_controls_bevy::keymap();
    assert_eq!(keymap.set_press_mode(&mw_controls_bevy::Control::Sprint.id(), sf_ui::PressMode::Toggle), Ok(true));
    let (mut app, player) = app_with(60, &keymap);
    for _ in 0..10 {
        app.update();
    }
    hold_key(&mut app, KeyCode::KeyW, true);
    for _ in 0..10 {
        app.update();
    }
    let mut tap = |frames: usize| {
        hold_key(&mut app, KeyCode::ShiftLeft, true);
        let mut seen = Vec::new();
        for frame in 0..frames {
            if frame == 3 {
                hold_key(&mut app, KeyCode::ShiftLeft, false);
            }
            app.update();
            let c = app.world().get::<ActionCharacter>(player).unwrap();
            assert!(!c.command.pressed(ActionClass::Dodge), "frame {frame}: rolled");
            seen.push(c.state.mode.mode == sf_action::Mode::FreeRun);
        }
        seen
    };
    let on = tap(40);
    assert!(on[2..].iter().all(|&s| s), "sprinting from the press on: {on:?}");
    let off = tap(40);
    assert!(off[2..].iter().all(|&s| !s), "ended by the next press: {off:?}");
}

/// Records made in play reach the focus prompt; a run without records stays without.
#[test]
fn the_focus_prompt_takes_the_replaced_records() {
    let mut db = RecordDb::new();
    db.register::<tes3::esp::Alchemy>("ALCH").unwrap();
    let base = Arc::new(db);
    let mut layer = RecordDb::over(base.clone());
    let src = layer.add_source("play", &[]);
    layer.define(src, RecordId::new("save:potion.0"), tes3::esp::Alchemy { name: "Tonic".into(), ..Default::default() }).unwrap();
    let layer = Arc::new(layer);
    let mut world = World::new();
    set_focus_records(&mut world, layer.clone());
    world.insert_resource(Activation { db: None, reach_m: 1.0 });
    set_focus_records(&mut world, layer.clone());
    assert!(world.resource::<Activation>().db.is_none());
    world.insert_resource(Activation { db: Some(base), reach_m: 1.0 });
    set_focus_records(&mut world, layer);
    let (name, verb) = activatable(world.resource::<Activation>().db.as_deref().unwrap(), "save:potion.0").unwrap();
    assert_eq!((name.as_str(), verb.is_some()), ("Tonic", true));
}
