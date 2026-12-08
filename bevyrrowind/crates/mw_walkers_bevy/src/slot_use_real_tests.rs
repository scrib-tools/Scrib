//! The pose lab's NPC proof (`docs/specs/test-levels.md` "Pose lab", owner check IN-POSE): over the real install, each
//! piece of `levels/pose-lab.ron` (its record, origin lift and yaw copied below; the level's own test checks them on
//! the models) and the wall lean spot (the base mod's `mw/lean_wall`), one NPC whose body is the real humanoid graph
//! gets the lab's `UseNear` (the piece's place, 1.5 m, the slot's tag) on the walker host's harness
//! ([`super::drive_tests`]): it picks the slot, walks, enters, ends within 3 cm and 5 degrees of the slot frame with
//! its loop's montage playing and its claim held; the `UseNear` cancelled (the lab's next press), it gets up, holds no
//! claim and plays no montage. Prints per piece whether the enter is a real clip or the procedural blend.
//!
//! `#[ignore]`: it bakes the first humanoid set's animation and the pieces' defs with this checkout's code into its
//! own store (`mw_bake::proof`, minutes cold). Run: `cargo test -p mw_walkers_bevy slot_use_real -- --ignored
//! --nocapture`.
#![allow(clippy::default_trait_access, reason = "empty disabled lists: this crate has no smallvec dependency")]

use std::fmt::Write as _;
use std::sync::Arc;

use bevy_math::{Quat, Vec3};
use mw_ai::MorrowindPolicy;
use sf_ai::{DirectiveKind, DirectiveSource, DirectiveSpec, DirectiveStack, GameTime, SlotWant};
use sf_ai_bevy::{AiActor, AiAwareness, AiDirectives};
use sf_anim_bevy::{AnimAsset, Animator};
use sf_controller_bevy::Mover;
use sf_ids::{ActorKey, GameInstant};
use sf_interaction_bevy::sf_interaction::data::{ObjectFacts, register_kinds};
use sf_interaction_bevy::sf_interaction::{Frame, InteractableDef, Side, SlotKind, TagId, UserKey, compose};
use sf_interaction_bevy::{IndexChange, InteractionClaims, InteractionData, InteractionPlugin, Resolved, SeatClipSets};
use sf_records::{RecordDb, RecordFormat, RecordId, apply_record_file};
use sf_sky_bevy::GameClock;
use sf_world::{Location, PlacementId};

use super::drive_tests::{app_with, home, nav_ws, spawn_wanderer};
use super::slot_use_tests::{HZ, held, using};
use crate::directive_drive::DirectiveDrive;
use crate::slot_use::WalkerSlotUse;

static INTERACTION: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| mw_base::GAME.text("records/interaction.ron"));
/// The lab's pieces: (name, record, origin lift m, yaw deg) as `levels/pose-lab.ron` places them.
const PIECES: [(&str, &str, f32, f32); 6] = [
    ("chair", "furn_com_r_chair_01", 0.642, 0.0),
    ("stool", "furn_de_p_stool_01", 0.323, 0.0),
    ("bench", "furn_com_rm_bench_02", 0.269, 0.0),
    ("prayer stool", "furn_velothi_prayer_stool_01", 0.085, 0.0),
    ("bed", "active_de_r_bed_01", 0.442, 90.0),
    ("counter", "furn_de_bar_01", 0.472, 0.0),
];
/// The lab's stop radius (`mw_exterior_bevy` `pose_lab::STOP_RADIUS_M`).
const STOP_RADIUS_M: f32 = 1.5;
const POS_TOL_M: f32 = 0.03;
const YAW_TOL_DEG: f32 = 5.0;
/// Where the piece stands from the NPC's home, m.
const PIECE_AT: Vec3 = Vec3::new(2.5, 0.0, 0.0);
const PLACEMENT: PlacementId = PlacementId(1);
const KEY: u128 = 1;

/// The real humanoid body and the pieces' defs (the lean spot's from the base mod's data).
struct Real {
    asset: Arc<AnimAsset>,
    sets: SeatClipSets,
    /// (name, def, origin lift, yaw degrees).
    pieces: Vec<(&'static str, Arc<InteractableDef>, f32, f32)>,
}

fn load() -> Option<Real> {
    let Ok((install, _)) = mw_install::MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return None;
    };
    let vfs = Arc::new(mw_vfs::mount_install(&install, sf_vfs::Vfs::builder().mount(mw_graphs::builtin_source())).ok()?.vfs);
    let content = mw_records::load(&vfs, &install.game_files()).ok()?;
    let records: Vec<&str> = PIECES.iter().map(|p| p.1).collect();
    let dir = std::env::temp_dir().join("scrib-proof-bake").join("pose-lab-npc");
    let bake = mw_bake::proof::humanoid_and_defs(&dir, &install, vfs, &content.db, &records).unwrap_or_else(|e| panic!("the proof bake: {e}"));
    let a = bake.library.load(mw_graphs::HUMANOID_SETS[0].skeleton, mw_graphs::Template::Humanoid.path()).expect("the humanoid graph");
    let asset = Arc::new(AnimAsset::new(a.skeleton, a.graph, a.clips).expect("an animation asset"));
    let sets = SeatClipSets::from_names(asset.graph.slot_clips.iter().map(|(n, _)| n.as_str()), "");
    let mut pieces = Vec::new();
    for (name, record, lift, yaw) in PIECES {
        let def = bake.defs.def(&RecordId::new(record)).unwrap_or_else(|| panic!("{name}: no def for {record}"));
        pieces.push((name, Arc::new(def.clone()), lift, yaw));
    }
    let mut db = RecordDb::new();
    register_kinds(&mut db).expect("kinds");
    let src = db.add_source("mw", &[]);
    apply_record_file(&mut db, src, &INTERACTION, RecordFormat::Ron).expect("interaction.ron");
    let mut data = InteractionData::default();
    data.rebuild(&db, &mw_interaction::data::vocabulary());
    let facts = ObjectFacts { record: RecordId::new("mw/lean_wall"), model: None, class: TagId::of("level") };
    let Resolved::Data(spot) = data.resolve(&facts, None) else { panic!("mw/lean_wall does not resolve") };
    pieces.push(("lean spot", Arc::new(spot.def.clone()), 0.0, 0.0));
    Some(Real { asset, sets, pieces })
}

/// `sf_interaction_bevy/src/seat.rs` `yaw_of`: facing of a world rotation (yaw 0 faces +Z).
fn yaw_of(rotation: Quat) -> f32 {
    let f = rotation * Vec3::Z;
    f.x.atan2(f.z)
}

/// The NPC's use of slot `want` of `def` (module docs): its report line and whether it passed.
#[allow(clippy::too_many_lines, reason = "one use, step by step, with its report line")]
fn run(real: &Real, name: &str, def: &Arc<InteractableDef>, (lift, yaw_deg): (f32, f32), want: usize) -> (String, bool) {
    let slot = &def.slots[want];
    let SlotKind::Pose { family } = slot.kind else { unreachable!("a pose slot") };
    // The tag the lab's stop wants: the slot's pose family.
    let tag = ["seat", "bed", "counter", "lean"].into_iter().find(|t| TagId::of(t) == family).expect("a lab family");
    let mut app = app_with(|app| {
        app.add_plugins(InteractionPlugin).insert_resource(GameClock::new(GameInstant::from_minutes(12 * 60), 1.0));
    });
    let base = home().offset(PIECE_AT + Vec3::Y * lift).to_f64().as_vec3();
    let object = Frame { translation: base, rotation: Quat::from_rotation_y(yaw_deg.to_radians()) };
    let owner = app.world_mut().spawn_empty().id();
    app.world_mut().write_message(IndexChange::Insert { placement: PLACEMENT, def: Arc::clone(def), object, owner, disabled: Default::default() });
    app.update();
    let e = spawn_wanderer(&mut app, &nav_ws(), home(), KEY, 11);
    let body = app.world_mut().spawn(Animator::new(Arc::clone(&real.asset))).id();
    app.world_mut().get_mut::<Mover>(e).expect("mover").animator = Some(body);
    let now = GameTime::from(GameInstant::from_minutes(12 * 60));
    let mut stack = DirectiveStack::new(ActorKey(KEY), now);
    let mut events = Vec::new();
    let here = Location::new(nav_ws(), home());
    stack.push(DirectiveSpec::new(DirectiveKind::StayNear { home: here, radius: 3.0 }, DirectiveSource::Record).repeating(), now, &MorrowindPolicy, &mut events);
    let place = Location::new(nav_ws(), home().offset(PIECE_AT));
    let use_near = DirectiveKind::UseNear { place, radius: STOP_RADIUS_M, want: SlotWant { all: vec![tag.to_owned()] } };
    let id = stack.push(DirectiveSpec::new(use_near, DirectiveSource::Script), now, &MorrowindPolicy, &mut events);
    app.world_mut().resource_mut::<AiDirectives>().insert(stack);
    app.world_mut().entity_mut(e).insert((AiActor(ActorKey(KEY)), DirectiveDrive::default(), AiAwareness::default()));

    let set = real.sets.resolve(&slot.clips.0, crate::slot_use::band_cm(slot.band));
    let names = |key: Option<sf_action::SlotKey>| {
        key.and_then(|k| real.asset.graph.slot_clips.iter().find(|(n, _)| sf_action::SlotKey::of(n) == k)).map(|(n, _)| n.clone())
    };
    let side = slot.entrances.first().map_or(Side::Front, |e| e.side);
    let enter = names(set.and_then(|s| s.enter(side))).unwrap_or_else(|| "procedural blend".to_owned());
    let looped = names(set.and_then(sf_interaction_bevy::SeatSet::seated));
    let mut line = format!("{name} slot {want} ({}, tag {tag}): enter {enter}, loop {looped:?};", slot.clips.0);
    // Sit: up to 30 s, then hold 2 s (past the enter).
    let mut seated = None;
    for _ in 0..30 * HZ {
        app.update();
        if let Some(s) = using(&app, e) {
            seated = Some(s);
            break;
        }
    }
    let Some(s) = seated else {
        let phase = app.world().get::<WalkerSlotUse>(e).map(WalkerSlotUse::phase);
        let _ = write!(line, " NEVER USED in 30 s (phase {phase:?})");
        return (line, false);
    };
    for _ in 0..2 * HZ {
        app.update();
    }
    let used = &def.slots[usize::from(s.slot)];
    let world = compose(&object, &used.local);
    let mover = app.world().get::<Mover>(e).expect("mover");
    let off = (mover.loco.position.to_f64().as_vec3() - world.translation).length();
    let yaw_off = (mover.loco.motion.yaw - yaw_of(world.rotation) + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
    let a = app.world().get::<Animator>(body).expect("animator");
    let montage = a.asset.graph.slot(mw_graphs::build::slots::FULL).and_then(|full| a.instance.montage(full)).is_some();
    let claimed = held(&app, KEY);
    let _ = write!(line, " slot {} posed {:.1} cm / {:.1} deg off, montage {montage}, claim {claimed};", s.slot, off * 100.0, yaw_off.to_degrees());
    // Leave: the lab's next press cancels the `UseNear`.
    {
        let mut events = Vec::new();
        let mut d = app.world_mut().resource_mut::<AiDirectives>();
        let stack = d.get_mut(ActorKey(KEY)).expect("stack");
        stack.cancel_where(now, &MorrowindPolicy, &mut events, |d| d.id == id);
    }
    for _ in 0..4 * HZ {
        app.update();
    }
    let gone = app.world().get::<WalkerSlotUse>(e).is_none();
    let released = app.world().resource::<InteractionClaims>().0.hold(UserKey::Actor(ActorKey(KEY))).is_none();
    let a = app.world().get::<Animator>(body).expect("animator");
    let still = a.asset.graph.slot(mw_graphs::build::slots::FULL).and_then(|full| a.instance.montage(full)).is_some();
    let _ = write!(line, " left {gone}, claim released {released}, montage after {still}");
    let pass = off <= POS_TOL_M && yaw_off.to_degrees().abs() <= YAW_TOL_DEG && montage && claimed && looped.is_some() && gone && released && !still;
    (line, pass)
}

/// The first pose slot of each clip family (the bed: lie and its edge).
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
fn the_npc_uses_every_pose_lab_piece() {
    let Some(real) = load() else { return };
    let mut failed = Vec::new();
    for (name, def, lift, yaw) in &real.pieces {
        for want in wanted(def) {
            let (line, pass) = run(&real, name, def, (*lift, *yaw), want);
            println!("{} {line}", if pass { "PASS" } else { "FAIL" });
            if !pass {
                failed.push(line);
            }
        }
    }
    assert!(failed.is_empty(), "pieces the NPC could not use: {failed:#?}");
}
