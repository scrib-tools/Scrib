//! The pose lab's kit, layout and the proof of what its owner check (IN-POSE) asks, over the real install
//! (CONTRIBUTING "A check is proven reachable first"):
//! - the kit's rows are the lab's actions on Alt+5 and Alt+6, each press answers; every NPC stop names a piece of
//!   the level; the lean spot's hook indexes the base mod's `mw/lean_wall` def at the mat;
//! - the furniture stands on the floor (BG-212);
//! - **the player's proof** (`#[ignore]`: it bakes the first humanoid set's animation and the pieces' defs with this
//!   checkout's code into its own store, `mw_bake::proof`, so it neither needs nor rewrites the game's last bake):
//!   for each pose family of each piece, placed as the level places it, the player standing at the slot's entrance
//!   is offered the slot's verb on a prompt key, sits (lies, leans) through the game's real rules
//!   (`mw_player_bevy::rules`) and the baked clips, ends within 3 cm and 5 degrees of the slot frame in the loop,
//!   leaves on an Interact press, is back out of the seat rules and holds no claim. No refusal for a missing clip.
//!   Prints per piece whether its enter is a real clip or the procedural ease-in.
//!   Run: `cargo test -p mw_exterior_bevy pose_lab -- --ignored --nocapture`.
#![allow(clippy::default_trait_access, reason = "empty tag and disabled lists: this crate has no smallvec dependency")]

use std::fmt::Write as _;
use std::sync::Arc;
use std::time::Duration;

use bevy::app::{FixedUpdate, Last};
use bevy::time::{TimePlugin, TimeUpdateStrategy};
use mw_interaction_bevy::input::PLAYER_USER;
use mw_player_bevy::PlayerClips;
use sf_action::{ActionClass, ActionState, CharacterId, CharacterParams, Command, RuleKey, SlotKey};
use sf_action_bevy::{ActionBody, ActionCharacter, ActionSystems, ActionTick, SfActionPlugin};
use sf_controller::{Locomotion, TerrainProbe};
use sf_coords::WorldPos;
use sf_interaction_bevy::sf_interaction::data::register_kinds;
use sf_interaction_bevy::sf_interaction::{Frame, InteractableDef, Side, SlotKind, TagId, VerbTarget, compose};
use sf_interaction_bevy::{
    FocusCandidates, IndexChange, InteractionClaims, InteractionPlugin, InteractionSettings, InteractionUser, PlayerFocus, SeatClipSets, SeatReport, SeatStep, SeatSystems, rebuild_interaction_data,
};
use sf_records::{RecordDb, RecordFormat, RecordId, apply_record_file};
use sf_scenekit_bevy::{ActiveKit, ScenekitPlugin, press};
use sf_script_bevy::{PLAYER, ScriptsPlugin};
use sf_tunables_bevy::TunablesPlugin;
use sf_world::PlacementId;

use super::*;
use crate::sit_repro_tests::{Flat, Plane, band_cm, score, yaw_of};

static INTERACTION: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| mw_base::GAME.text("records/interaction.ron"));
/// The pieces (the level's `placed` names).
const PIECES: [&str; 6] = ["chair", "stool", "bench", "prayer stool", "bed", "counter"];
/// The proof's limits: the seated root on the slot frame.
const POS_TOL_M: f32 = 0.03;
const YAW_TOL_DEG: f32 = 5.0;
/// Fixed ticks (60 Hz) a use may take to sit, and to stand again.
const SIT_TICKS: usize = 900;
const HOLD_TICKS: usize = 60;
const STAND_TICKS: usize = 600;
const SEAT_RULES: [&str; 4] = ["interact.sit.approach", "interact.sit.enter", "interact.sit.loop", "interact.sit.exit"];
const LOOP: &str = "interact.sit.loop";

fn level() -> Level {
    crate::level::find(LEVEL).expect("the pose lab level").1
}

/// The kit's rows are the lab's actions on Alt+5 and Alt+6; without an NPC each press says so.
#[test]
fn the_pose_lab_kit_answers_each_press() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins).init_resource::<ButtonInput<KeyCode>>();
    let kit = crate::level::kit::find(LEVEL).expect("parses").expect("the pose lab has a kit");
    app.insert_resource(ActiveKit { scene: "level-pose-lab".into(), kit });
    app.add_plugins(ScenekitPlugin);
    add(&mut app, &level());
    app.update();
    let kit = app.world().resource::<ActiveKit>().kit.clone();
    let actions = app.world().resource::<sf_scenekit_bevy::KitActions>();
    kit.check_bindings(|_| false, |a| actions.has(a)).expect("every row is an action");
    for id in ACTIONS {
        assert!(actions.has(id), "{id}");
    }
    let keys: Vec<u8> = kit.quick_keys().iter().map(|(k, _)| k.digit()).collect();
    assert_eq!(keys, [5, 6]);
    assert_eq!(press(app.world_mut(), "next", None), Ok("no lab NPC".to_owned()));
    assert_eq!(press(app.world_mut(), "stand", None), Ok("no lab NPC".to_owned()));
}

/// Every NPC stop names a piece of the level; the lean spot's hook indexes the base mod's `mw/lean_wall` at the mat
/// (one `lean` pose slot of clip family `lean.wall`), and again after a data rebuild.
#[test]
fn the_pose_lab_stops_and_the_lean_spot_are_in_the_level() {
    let level = level();
    let places = places(&level);
    for ((name, ..), at) in STOPS.iter().zip(&places) {
        assert!(at.is_some(), "stop {name}: no piece of that name in the level");
    }
    for name in PIECES {
        assert!(level.placed.iter().any(|p| p.name.as_deref() == Some(name)), "{name}");
    }
    let points = crate::level::points::points(&level);
    assert_eq!(points.len(), 1, "one hook object, the lean spot");
    let spot = level.objects.iter().find(|o| o.name.as_deref() == Some("lean spot")).expect("the lean spot");
    assert_eq!(points[0].object.translation, spot.at);
    assert_eq!(points[0].def, RecordId::new("mw/lean_wall"));
    assert!(!spot.collide, "the mat is no obstacle");

    let mut app = App::new();
    app.add_plugins(MinimalPlugins).add_message::<sf_interaction_bevy::InteractionDataChanged>();
    crate::level::points::add(&mut app, &level);
    app.update();
    assert!(app.world_mut().resource_mut::<Messages<IndexChange>>().drain().next().is_none(), "nothing before the data");
    let mut db = RecordDb::new();
    register_kinds(&mut db).expect("kinds");
    let src = db.add_source("mw", &[]);
    assert!(apply_record_file(&mut db, src, &INTERACTION, RecordFormat::Ron).expect("interaction.ron").errors.is_empty());
    rebuild_interaction_data(app.world_mut(), &db, &mw_interaction::data::vocabulary());
    app.update();
    let inserts: Vec<IndexChange> = app.world_mut().resource_mut::<Messages<IndexChange>>().drain().collect();
    assert_eq!(inserts.len(), 1);
    let IndexChange::Insert { placement, def, object, .. } = &inserts[0] else { panic!("{inserts:?}") };
    assert_eq!(*placement, points[0].placement);
    assert_eq!(object.translation, spot.at);
    assert_eq!(def.slots.len(), 1);
    assert!(matches!(def.slots[0].kind, SlotKind::Pose { family } if family == TagId::of("lean")));
    assert_eq!(def.slots[0].clips.0, "lean.wall");
    app.update();
    assert!(app.world_mut().resource_mut::<Messages<IndexChange>>().drain().next().is_none(), "indexed once per data generation");
}

/// BG-212: the lab's furniture stands on the floor (its model's lowest visible point at the ground, within 2 cm).
#[test]
fn the_pose_lab_furniture_stands_on_the_floor() {
    let level = level();
    let Ok((install, _)) = mw_install::MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return;
    };
    let vfs = mw_vfs::mount_install(&install, sf_vfs::Vfs::builder()).expect("the install mounts").vfs;
    let content = mw_records::load(&vfs, &install.game_files()).expect("the records load");
    let mut wrong = Vec::new();
    for (p, def) in crate::level::actors::resolve_placed(&level, &content.db).iter().zip(&level.placed) {
        let model = mw_nif::load(&vfs.read(p.model.as_ref().expect("a mesh")).expect("reads")).expect("parses");
        let (lo, _) = mw_nif::visible_bounds(&model).expect("visible geometry");
        let bottom = def.at.y + lo[1];
        println!("{}: origin {:.3} m, bottom {bottom:.3} m (origin for the floor: {:.3})", p.base.id, def.at.y, -lo[1]);
        if bottom.abs() >= 0.02 {
            wrong.push(format!("{}: bottom {bottom:.3} m", p.base.id));
        }
    }
    assert!(wrong.is_empty(), "furniture off the floor: {wrong:?}");
}

// --- The player's proof ---------------------------------------------------------------------------------------

/// The real content the proof runs on.
struct Real {
    clips: PlayerClips,
    sets: SeatClipSets,
    /// Per piece: its name, its def and its object frame as the level places it.
    pieces: Vec<(&'static str, Arc<InteractableDef>, Frame)>,
}

/// The pieces' records, defs (baked by this checkout) and the player's clips; `None` without an install.
fn load() -> Option<Real> {
    let Ok((install, _)) = mw_install::MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return None;
    };
    let level = level();
    let vfs = Arc::new(mw_vfs::mount_install(&install, sf_vfs::Vfs::builder().mount(mw_graphs::builtin_source())).ok()?.vfs);
    let content = mw_records::load(&vfs, &install.game_files()).ok()?;
    let records: Vec<&str> = level.placed.iter().map(|p| p.id.as_str()).collect();
    let dir = std::env::temp_dir().join("scrib-proof-bake").join("pose-lab-player");
    let bake = mw_bake::proof::humanoid_and_defs(&dir, &install, vfs, &content.db, &records).unwrap_or_else(|e| panic!("the proof bake: {e}"));
    let clips = player_clips(&bake.library);
    let sets = mw_player_bevy::pose_clip_sets(clips.slots.iter().map(|c| c.slot.as_str()), &clips.families);
    let mut pieces = Vec::new();
    for (p, def) in crate::level::actors::resolve_placed(&level, &content.db).iter().zip(&level.placed) {
        let name = PIECES.iter().copied().find(|n| def.name.as_deref() == Some(*n)).expect("a lab piece");
        let d = bake.defs.def(&RecordId::new(&def.id)).unwrap_or_else(|| panic!("{name}: no furniture def for {}", def.id));
        pieces.push((name, Arc::new(d.clone()), frame_of(&p.transform)));
    }
    Some(Real { clips, sets, pieces })
}

/// The player's slots, then every baked pose clip of the humanoid graph (as `exterior.rs` `player_clips`).
fn player_clips(library: &mw_bake::anim::AnimLibrary) -> PlayerClips {
    let skeleton_name = mw_graphs::HUMANOID_SETS[0].skeleton;
    let graph = library.graph(mw_graphs::Template::Humanoid.path(), skeleton_name).expect("the humanoid graph baked");
    let families = mw_player_bevy::pose_clip_families(&crate::sit_repro_tests::base_db());
    let mut wanted = mw_player_bevy::player_slots();
    for (name, _) in &graph.slot_clips {
        if mw_player_bevy::is_pose_clip(name, &families) && !wanted.contains(name) {
            wanted.push(name.clone());
        }
    }
    let slots = wanted
        .iter()
        .filter_map(|slot| {
            let product = &graph.clips.get(usize::from(graph.slot_clip(slot)?))?.product;
            let clip = library.clip(product).ok()?;
            Some(mw_player_bevy::SlotClip { slot: slot.clone(), clip: Arc::new(clip) })
        })
        .collect();
    let skeleton = library.skeleton(skeleton_name).ok().map(Arc::new);
    PlayerClips { slots, families, skeleton, ..PlayerClips::default() }
}

/// The index frame of a placement (`mw_interaction_bevy` `index.rs` `frame_of`).
fn frame_of(t: &sf_coords::WorldTransform) -> Frame {
    Frame { translation: t.pos.to_f64().as_vec3(), rotation: t.rotation }
}

/// The slot clip named by `key`.
fn clip_name(clips: &PlayerClips, key: Option<SlotKey>) -> Option<String> {
    let key = key?;
    clips.slots.iter().find(|c| SlotKey::of(&c.slot) == key).map(|c| c.slot.clone())
}

/// The command each tick: nothing, or one Interact press (the stand-up) when asked.
#[derive(Resource, Default)]
struct PressInteract(bool);

fn commands(tick: Res<ActionTick>, mut press: ResMut<PressInteract>, mut characters: Query<&mut ActionCharacter>) {
    for mut c in &mut characters {
        let mut cmd = Command::empty(tick.0);
        if press.0 {
            cmd.buttons.pressed.insert(ActionClass::Interact);
            cmd.buttons.held.insert(ActionClass::Interact);
        }
        c.command = cmd;
    }
    press.0 = false;
}

#[derive(Resource, Default)]
struct Log {
    movs: Vec<RuleKey>,
    reports: Vec<SeatReport>,
}

fn record(mut log: ResMut<Log>, characters: Query<&ActionCharacter>) {
    for c in &characters {
        log.movs.push(c.state.mov);
    }
}

fn record_reports(mut log: ResMut<Log>, mut reports: MessageReader<SeatReport>) {
    log.reports.extend(reports.read().cloned());
}

const PLACEMENT: PlacementId = PlacementId(9_101);

fn app(real: &Real, def: &Arc<InteractableDef>, object: Frame) -> App {
    let mut app = App::new();
    app.add_plugins((TimePlugin, TunablesPlugin, ScriptsPlugin, InteractionPlugin, SfActionPlugin::<Flat>::default()))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(Flat(TerrainProbe(Plane)))
        .insert_resource(mw_player_bevy::rules(&real.clips.slots, None))
        .insert_resource(real.sets.clone())
        .init_resource::<Log>()
        .init_resource::<PressInteract>()
        .add_systems(FixedUpdate, commands.in_set(ActionSystems::Command))
        .add_systems(FixedUpdate, record.after(SeatSystems::Events))
        .add_systems(Last, record_reports);
    app.update();
    let owner = app.world_mut().spawn_empty().id();
    app.world_mut().write_message(IndexChange::Insert { placement: PLACEMENT, def: Arc::clone(def), object, owner, disabled: Default::default() });
    app
}

/// One proof row: what the player's use of `slot` of a piece did.
struct Row {
    line: String,
    pass: bool,
}

/// The player's use of slot `want` of `def` placed at `object` (module docs).
#[allow(clippy::too_many_lines, reason = "one use, step by step, with its report line")]
fn run(real: &Real, name: &str, def: &Arc<InteractableDef>, object: Frame, want: usize) -> Row {
    let slot = &def.slots[want];
    let world = compose(&object, &slot.local);
    let family = slot.clips.0.clone();
    let entrance = slot.entrances.first();
    // The player stands at the slot's entrance (its approach point on the floor), facing the slot.
    let mut feet = entrance.map_or(world.translation + world.rotation * Vec3::Z * 0.8, |e| {
        compose(&object, &Frame { translation: e.approach, rotation: Quat::IDENTITY }).translation
    });
    feet.y = 0.0;
    let to = world.translation - feet;
    let yaw = to.x.atan2(to.z);
    let mut app = app(real, def, object);
    let priority = app.world().resource::<InteractionSettings>().0.priority_player;
    let params = mw_player_bevy::feel::mover_params();
    let measures = CharacterParams { gravity: params.gravity, height: params.height, radius: params.radius, ..CharacterParams::default() };
    let character = ActionCharacter::new(CharacterId(1), ActionState::new(RuleKey::of("loco")), measures);
    let body = ActionBody::new(Locomotion::new(WorldPos::from_f64(feet.as_dvec3()), yaw), params, WorldPos::ORIGIN);
    let interaction_user = InteractionUser { user: PLAYER_USER, actor: PLAYER, priority, tags: Default::default() };
    let e = app.world_mut().spawn((character, body, interaction_user)).id();
    let focus = |app: &mut App| {
        let candidates = vec![(PLACEMENT, score((world.translation - feet).length()))];
        app.world_mut().write_message(FocusCandidates { player: PLAYER_USER, candidates, held: false, priority, tags: Default::default() });
        app.update();
    };
    let mut line = format!("{name} slot {want} ({family}, verb {:?}):", slot.verb.verb);
    // 1. The prompt: the slot's verb, on a key.
    let mut chosen = None;
    for _ in 0..40 {
        focus(&mut app);
        let Some(state) = app.world().resource::<PlayerFocus>().get(PLAYER_USER) else { continue };
        let verbs = state.verbs();
        let at = |i: usize| match verbs[i].target {
            VerbTarget::Slot(r) => Some(r.slot),
            VerbTarget::Slotless { .. } => None,
        };
        let pick = (0..verbs.len())
            .find(|&i| at(i) == u8::try_from(want).ok())
            .or_else(|| (0..verbs.len()).find(|&i| verbs[i].verb == slot.verb.verb && at(i).is_some()));
        if let Some(i) = pick {
            let slots = state.slots();
            let key = if slots.primary == Some(i) {
                "E"
            } else if slots.secondary == Some(i) {
                "secondary"
            } else {
                "hold list"
            };
            chosen = state.command(PLAYER_USER, PLAYER, Some(i)).map(|c| (c, key, verbs.len()));
            break;
        }
    }
    let Some((command, key, offered)) = chosen else {
        let _ = write!(line, " NOT OFFERED (the focus offers no {:?} for this slot)", slot.verb.verb);
        return Row { line, pass: false };
    };
    let used = usize::from(command.slot.unwrap_or(0));
    let used_def = &def.slots[used];
    let world = compose(&object, &used_def.local);
    let _ = write!(line, " offered on {key} ({offered} verbs), slot {used};");
    // 2. Sit.
    app.world_mut().resource_mut::<Log>().reports.clear();
    let t0 = app.world().resource::<Log>().movs.len();
    app.world_mut().write_message(command);
    let entered = |app: &App| app.world().resource::<Log>().reports.iter().any(|r| r.entity == e && r.step == SeatStep::Entered);
    let failed = |app: &App| {
        app.world().resource::<Log>().reports.iter().find(|r| r.entity == e && matches!(r.step, SeatStep::EnterRefused(_) | SeatStep::ClaimRefused(_) | SeatStep::NoEntrance | SeatStep::Lost(_))).map(|r| r.step.clone())
    };
    while !entered(&app) && failed(&app).is_none() && app.world().resource::<Log>().movs.len() < t0 + SIT_TICKS {
        focus(&mut app);
    }
    let side = app.world().resource::<Log>().reports.iter().find_map(|r| match r.step {
        SeatStep::Offered { entry, .. } => Some(entry.unwrap_or(Side::Front)),
        _ => None,
    });
    // The seat rules play the nearest whole chain (`resolve_chain`, BG-220), else the loop with procedural parts.
    let set = real.sets.resolve_chain(&used_def.clips.0, band_cm(used_def.band));
    let enter = set.and_then(|s| s.enter(side.unwrap_or(Side::Front)));
    let enter_name = clip_name(&real.clips, enter).unwrap_or_else(|| "procedural ease-in".to_owned());
    let loop_name = clip_name(&real.clips, set.and_then(sf_interaction_bevy::SeatSet::seated));
    let _ = write!(line, " enter {enter_name} (side {side:?}), loop {loop_name:?};");
    if let Some(step) = failed(&app) {
        let _ = write!(line, " FAILED to sit: {step:?}");
        return Row { line, pass: false };
    }
    if !entered(&app) {
        let steps: Vec<SeatStep> = app.world().resource::<Log>().reports.iter().filter(|r| r.entity == e).map(|r| r.step.clone()).collect();
        let _ = write!(line, " NEVER SAT in {SIT_TICKS} ticks: {steps:?}");
        return Row { line, pass: false };
    }
    for _ in 0..HOLD_TICKS {
        focus(&mut app);
    }
    let b = app.world().get::<ActionBody>(e).expect("the body");
    let at = b.loco.position.to_f64().as_vec3();
    let off = (at - world.translation).length();
    let yaw_off = (b.loco.motion.yaw - yaw_of(world.rotation) + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
    let mov = *app.world().resource::<Log>().movs.last().expect("ticks");
    let in_loop = mov == RuleKey::of(LOOP);
    let _ = write!(line, " posed {:.1} cm / {:.1} deg off the slot, loop rule {in_loop};", off * 100.0, yaw_off.to_degrees());
    // 3. Leave.
    app.world_mut().resource_mut::<PressInteract>().0 = true;
    let t1 = app.world().resource::<Log>().movs.len();
    let exited = |app: &App| app.world().resource::<Log>().reports.iter().any(|r| r.entity == e && r.step == SeatStep::Exited);
    while !exited(&app) && app.world().resource::<Log>().movs.len() < t1 + STAND_TICKS {
        focus(&mut app);
    }
    for _ in 0..10 {
        focus(&mut app);
    }
    let mov = *app.world().resource::<Log>().movs.last().expect("ticks");
    let loco = !SEAT_RULES.iter().any(|r| RuleKey::of(r) == mov);
    let released = app.world().resource::<InteractionClaims>().0.hold(PLAYER_USER).is_none();
    let _ = write!(line, " left {}, back in locomotion {loco}, claim released {released}", exited(&app));
    let pass = off <= POS_TOL_M && yaw_off.to_degrees().abs() <= YAW_TOL_DEG && in_loop && loop_name.is_some() && exited(&app) && loco && released;
    Row { line, pass }
}

/// For each piece, the first pose slot of each clip family (the bed: lie and its edge).
fn wanted(def: &InteractableDef) -> Vec<usize> {
    let mut seen: Vec<&str> = Vec::new();
    let mut out = Vec::new();
    for (i, s) in def.slots.iter().enumerate() {
        if matches!(s.kind, SlotKind::Pose { .. }) && !seen.contains(&s.clips.0.as_str()) {
            seen.push(&s.clips.0);
            out.push(i);
        }
    }
    out
}

#[test]
#[ignore = "needs a Morrowind install; bakes the humanoid animation and the pieces' defs into its own store (minutes cold)"]
fn the_player_uses_every_pose_lab_piece() {
    let Some(real) = load() else { return };
    let pose: Vec<&str> = real.clips.slots.iter().map(|c| c.slot.as_str()).filter(|s| mw_player_bevy::is_pose_clip(s, &real.clips.families)).collect();
    println!("pose clips on the player ({}): {pose:?}", pose.len());
    let mut failed = Vec::new();
    for (name, def, object) in &real.pieces {
        for want in wanted(def) {
            let row = run(&real, name, def, *object, want);
            println!("{} {}", if row.pass { "PASS" } else { "FAIL" }, row.line);
            if !row.pass {
                failed.push(row.line);
            }
        }
    }
    assert!(failed.is_empty(), "pieces the player could not use: {failed:#?}");
}

// --- What the 2026-12-07 sitting showed ----------------------------------------------------------------------

/// The NPC's toasts follow its body: sent on to the bench while it still uses the stool, nothing is announced; its
/// getting up names the stool; the bench is announced when its use there starts (the sitting logged "NPC sits on the
/// bench" in the press's frame and "NPC left the bench" 10 ms later, before it had walked anywhere).
#[test]
fn the_npc_toasts_name_the_piece_its_body_uses() {
    let (stool, bench) = (Some(1), Some(2));
    let mut using = None;
    assert_eq!(npc_change(&mut using, stool, false), None, "walking to the stool");
    assert_eq!(npc_change(&mut using, stool, true).as_deref(), Some("NPC sits on the stool"));
    assert_eq!(npc_change(&mut using, stool, true), None, "holds");
    // `next`: the lab now sends it to the bench, its body still sits on the stool.
    assert_eq!(npc_change(&mut using, bench, true), None, "the bench is not announced while it sits on the stool");
    assert_eq!(npc_change(&mut using, bench, false).as_deref(), Some("NPC left the stool"));
    assert_eq!(npc_change(&mut using, bench, false), None, "walking to the bench");
    assert_eq!(npc_change(&mut using, bench, true).as_deref(), Some("NPC sits on the bench"));
    assert_eq!(npc_change(&mut using, None, false).as_deref(), Some("NPC left the bench"));
}

/// The player's lines name the piece (the nearest stop place), the verb, the enter's clip path and a drop's reason.
#[test]
fn the_player_lines_name_piece_verb_clip_and_reason() {
    let places = places(&level());
    assert_eq!(piece_at(&places, Vec3::new(-10.1, 0.45, -0.2)), Some("chair"));
    assert_eq!(piece_at(&places, Vec3::new(7.6, 1.0, 0.3)), Some("counter"));
    assert_eq!(piece_at(&places, Vec3::new(0.0, 0.0, 8.0)), None, "the spawn is near no piece");
    assert_eq!(player_line(&SeatStep::Entered, "Sit", "chair", "baked enter clip").as_deref(), Some("player Sit on the chair: entered (baked enter clip)"));
    assert_eq!(player_line(&SeatStep::Exited, "Lie", "bed", "").as_deref(), Some("player Lie on the bed: left"));
    assert_eq!(player_line(&SeatStep::NoEntrance, "Sit", "stool", "").as_deref(), Some("player Sit on the stool: dropped: no free entrance"));
    assert_eq!(player_line(&SeatStep::Asked, "Sit", "stool", ""), None, "no line for the steps of a use that runs");
    assert_eq!(band_cm(0.45), 45);
    assert_eq!(band_cm(-1.0), 0);
}

/// BG-249 (items 1 and 5 of the sitting): the level's navmesh is built from its `objects` only
/// (`level/nav.rs` `LevelGeometry::of`), so the six `placed` pieces stand on walkable navmesh. The chair's pull-out
/// (`chair.pull_out`: stand 0.85 m behind the seat, slide the chair 0.4 m toward the stander, then `slot:sit`) leaves
/// the NPC behind the moved chair; its walk back to the front entrance (`mw_walkers_bevy` `slot_use.rs` re-approach)
/// gets a corridor straight through the chair, whose collider stops the body. A baked cell's tiles have every
/// static's collision cut out: here a path from behind the chair to its front must go round it (the NPC's radius
/// plus the chair's half depth from its centre).
#[test]
fn the_level_navmesh_routes_round_the_lab_chair() {
    use sf_nav::{Goal, NavBackend, PathQuery, PathStatus, QueryFilter};
    use sf_nav_recast::{RecastBackend, RecastConfig};
    use sf_world::Location;
    let level = level();
    let ws = crate::level::worldspace(&level.name);
    let Ok((install, _)) = mw_install::MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return;
    };
    let baked = mw_bake::default_cache_root().and_then(|root| sf_bake::Store::open(root).ok());
    let Some((store, manifest)) = baked.and_then(|s| s.load_manifest(&mw_bake::profile_name(&install)).ok().map(|m| (s, m))) else {
        eprintln!("no bake for this install (run `bevyrrowind bake`); skipping");
        return;
    };
    let (_, db) = crate::level::live::content(&install);
    let solids = crate::level::nav::solids(&crate::level::actors::resolve_placed(&level, &db), &store, &manifest);
    assert_eq!(solids.len(), level.placed.len(), "every piece is solid");
    let dir = tempfile::tempdir().unwrap();
    let nav = crate::level::nav::build(&level, &solids, &ws, sf_bake::Store::open(dir.path()).unwrap()).unwrap();
    let mut backend = RecastBackend::new(RecastConfig::new(mw_bake::nav::classes())).unwrap();
    assert_eq!(crate::level::nav::insert(&mut backend, &nav), 0);
    let filter = QueryFilter::for_class(&mw_bake::nav::areas(), mw_bake::nav::HUMANOID);
    let at = |v: Vec3| Location::new(ws.clone(), WorldPos::from_f64(v.as_dvec3()));
    let chair = level.placed.iter().find(|p| p.name.as_deref() == Some("chair")).expect("the chair").at.with_y(0.0);
    let (behind, front) = (chair + Vec3::new(0.0, 0.0, 0.85), chair - Vec3::new(0.0, 0.0, 0.85));
    let path = backend.find_path_now(PathQuery::new(mw_bake::nav::HUMANOID, at(behind), Goal::Point(at(front)), filter)).expect("a path query");
    assert_eq!(path.status, PathStatus::Complete);
    let points: Vec<Vec3> = std::iter::once(behind).chain(path.waypoints.iter().map(|w| w.pos.to_f64().as_vec3())).collect();
    // The closest the corridor's polyline comes to the chair's centre, on the floor.
    let closest = points
        .windows(2)
        .map(|w| {
            let (a, b) = (w[0].with_y(0.0), w[1].with_y(0.0));
            let ab = b - a;
            let t = if ab.length_squared() > 0.0 { ((chair - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0) } else { 0.0 };
            (a + ab * t - chair).length()
        })
        .fold(f32::INFINITY, f32::min);
    println!("behind -> front of the chair: {} waypoints, closest {closest:.2} m to its centre", points.len());
    // The chair's half depth (~0.25 m) plus a walker's radius (~0.3 m).
    assert!(closest >= 0.5, "the corridor runs {closest:.2} m from the chair's centre: through the chair");
}
