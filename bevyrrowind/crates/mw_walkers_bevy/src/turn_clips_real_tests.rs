//! Turns in place over this build's humanoid graph and clips (locomotion.md "Turns, starts, stops and pivots"): every
//! turn slot plays, gameplay is the same with the clips off, the drawn body always catches up, planted feet hold.
//! Skips without an install, the clip library or its turn clips.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use bevy_app::App;
use bevy_ecs::prelude::*;
use bevy_math::Vec3;
use bevy_time::{Fixed, Time, TimePlugin, TimeUpdateStrategy};
use bevy_transform::components::Transform;
use mw_graphs::names::{LOCOMOTION, Stance, gaits, params as gp, slots};
use sf_anim_bevy::{AnimAsset, AnimLod, AnimTier, Animator, SfAnimPlugin};
use sf_anim_graph::{MontageClip, SlotRequest};
use sf_controller::{GroundHit, ProbeQuery, wrap_angle};
use sf_controller_bevy::{ControllerSettings, GroundProbe, LocomotionIntent, MoveIntent, Mover, MoverParams, SfControllerPlugin, SurfaceId};
use sf_coords::WorldPos;

use sf_people_bevy::held_host::joint_world;
use crate::walkers::held_real_tests::{SKELETON, current_body};
use crate::walkers::{add_foot_tunables, add_join_tunables, add_turn_tunables, anim_params};

/// How far a planted ankle may travel over one stance, through the joins with the idle too, meters. The owner accepted up
/// to 4.5 cm at the joins of standing actions (BG-192); measured here at most 1.2 (`measure_turn_slides`).
const STANCE_SLIDE_M: f32 = 0.02;

#[derive(Resource)]
struct Flat;

impl GroundProbe for Flat {
    fn probe(&self, queries: &[ProbeQuery], out: &mut [Option<GroundHit>]) {
        for (q, o) in queries.iter().zip(out.iter_mut()) {
            let bottom = WorldPos::ORIGIN.delta_f32(q.origin).y - q.half_height - q.radius;
            *o = (q.dir.y < -1e-6)
                .then(|| bottom / -q.dir.y)
                .filter(|t| (0.0..=q.max).contains(t))
                .map(|t| GroundHit::new(q.origin.offset(q.dir * t - Vec3::Y * (q.half_height + q.radius)), Vec3::Y, t, SurfaceId::default()));
        }
    }
}

/// This build's body on `skeleton` with the clip library's turns. `None`: no install, or a library without one of
/// the files (the graph then turns as before the clips).
pub(crate) fn turning_body(skeleton: &str) -> Option<Arc<AnimAsset>> {
    let check = mw_bake::sources::AnimSources::local().check();
    for (_, slot) in gaits::TURNS {
        if check.slots.iter().find(|s| s.slot == slot).unwrap_or_else(|| panic!("no slot {slot} in the sources manifest")).from.is_none() {
            println!("SKIPPED: no file for {slot} under {}", check.dir.display());
            return None;
        }
    }
    current_body(skeleton)
}

/// The turn states `asset`'s graph has.
fn turns_of(asset: &AnimAsset) -> BTreeSet<String> {
    let names = asset.graph.state_names(asset.graph.node(LOCOMOTION).expect("the machine"));
    gaits::TURNS.iter().filter(|(t, _)| names.contains(t)).map(|(t, _)| (*t).to_owned()).collect()
}

pub(super) struct Rig {
    pub(super) app: App,
    pub(super) walker: Entity,
    pub(super) animator: Entity,
}

impl Rig {
    pub(super) fn new(asset: &Arc<AnimAsset>, on: bool) -> Self {
        let frame = Duration::from_secs_f64(1.0 / 60.0);
        let mut app = App::new();
        app.add_plugins((TimePlugin, SfAnimPlugin, SfControllerPlugin::<Flat>::default()))
            .insert_resource(TimeUpdateStrategy::ManualDuration(frame))
            .insert_resource(Time::<Fixed>::from_duration(frame))
            .insert_resource(Flat);
        let mut settings = ControllerSettings {
            params: anim_params(),
            ..ControllerSettings::default()
        };
        settings.turns.on = on;
        app.insert_resource(settings);
        let animator = app.world_mut().spawn((Transform::default(), Animator::new(asset.clone()), AnimLod::forced(AnimTier::A0))).id();
        let mut mover = Mover::new(WorldPos::ORIGIN, 0.0, MoverParams::default(), WorldPos::ORIGIN);
        mover.settles = true;
        mover.animator = Some(animator);
        let walker = app.world_mut().spawn((mover, MoveIntent::default(), Transform::default())).id();
        let mut rig = Self { app, walker, animator };
        rig.face(0.0, 60);
        rig
    }

    fn mover(&self) -> &Mover {
        self.app.world().get::<Mover>(self.walker).expect("a mover")
    }

    fn anim(&self) -> &Animator {
        self.app.world().get::<Animator>(self.animator).expect("an animator")
    }

    pub(super) fn intent(&mut self, intent: LocomotionIntent) {
        self.app.world_mut().get_mut::<MoveIntent>(self.walker).expect("an intent").0 = intent;
    }

    fn play(&mut self, clip: &str, keep_feet: bool) {
        let asset = self.anim().asset.clone();
        let req = SlotRequest { keep_feet, ..SlotRequest::new(MontageClip::Bound(asset.graph.slot_clip(clip).expect(clip))) };
        let mut a = self.app.world_mut().get_mut::<Animator>(self.animator).expect("an animator");
        a.instance.play_slot(&asset.binding(), asset.graph.slot(slots::FULL).expect("the full slot"), req).expect("plays");
    }

    /// Each ankle and toe in character space.
    fn stance(&self) -> Vec<[Vec3; 2]> {
        let a = self.anim();
        let at = |j: u16| a.output.model.translation(usize::from(j));
        a.asset.graph.legs.iter().map(|l| [at(l.effector()), at(l.toe.map_or(l.effector(), |t| t.0))]).collect()
    }

    fn face(&mut self, yaw: f32, frames: usize) {
        self.intent(LocomotionIntent { desired_facing: Some(yaw), ..LocomotionIntent::IDLE });
        for _ in 0..frames {
            self.app.update();
        }
    }

    fn state(&self) -> String {
        let a = self.anim();
        let node = a.asset.graph.node(LOCOMOTION).expect("the machine");
        a.asset.graph.state_names(node)[a.instance.current_state(node).expect("a state")].to_owned()
    }

    /// Each leg's contact curve and its ankle and toe in the world as drawn.
    fn feet(&self) -> Vec<(f32, [Vec3; 2])> {
        let (a, m) = (self.anim(), self.mover());
        a.asset
            .graph
            .legs
            .iter()
            .map(|l| {
                let contact = l.contact.map_or(0.0, |c| a.output.curves[usize::from(c)]);
                let at = |j: u16| WorldPos::ORIGIN.delta_f32(joint_world(a, usize::from(j), &m.drawn_frame(), m.body_scale).expect("posed").pos);
                (contact, [at(l.effector()), at(l.toe.map_or(l.effector(), |t| t.0))])
            })
            .collect()
    }
}

#[test]
fn every_turn_clip_plays_and_gameplay_does_not_see_it() {
    let Some(asset) = turning_body(SKELETON) else { return };
    let (mut on, mut off) = (Rig::new(&asset, true), Rig::new(&asset, false));
    let (mut seen, mut seen_off) = (BTreeSet::new(), BTreeSet::new());
    let mut goal = 0.0f32;
    for deg in [90.0f32, -90.0, 175.0, -175.0, 65.0, -125.0, 130.0, -130.0, 30.0] {
        goal = wrap_angle(goal + deg.to_radians());
        for r in [&mut on, &mut off] {
            r.intent(LocomotionIntent { desired_facing: Some(goal), ..LocomotionIntent::IDLE });
        }
        // Per foot: where this stance began and its largest excursion.
        let mut stance: Vec<Option<Vec3>> = vec![None; on.feet().len()];
        let (mut slide, mut lag, mut played) = (0.0f32, 0.0f32, None);
        for _ in 0..210 {
            on.app.update();
            off.app.update();
            let (a, b) = (on.mover(), off.mover());
            assert_eq!((a.loco.position, a.loco.motion), (b.loco.position, b.loco.motion), "{deg}: gameplay is the same");
            lag = lag.max(a.body_turn().offset().abs());
            assert!(!b.turning());
            let is_turn = |s: &String| gaits::TURNS.iter().any(|(t, _)| t == s);
            seen_off.extend(Some(off.state()).filter(is_turn));
            if let Some(s) = Some(on.state()).filter(is_turn) {
                seen.insert(s.clone());
                played = Some(s);
            }
            for (from, (contact, [at, _])) in stance.iter_mut().zip(on.feet()) {
                *from = (contact > 0.99).then(|| from.unwrap_or(at));
                slide = slide.max(from.map_or(0.0, |f| (at - f).with_y(0.0).length()));
            }
        }
        println!("measurement: turn {deg:+} deg: {played:?}, lag up to {:.0} deg, planted foot moved up to {:.1} cm", lag.to_degrees(), slide * 100.0);
        assert!(!on.mover().turning(), "{deg}: caught up");
        assert!(wrap_angle(Mover::yaw_of(on.mover().drawn().rotation) - goal).abs() < 0.02, "{deg}: the drawn body faces the goal");
        assert_eq!(played.is_some(), deg.abs() >= 60.0, "{deg}");
        assert!(played.is_none() || slide <= STANCE_SLIDE_M, "{deg}: a planted foot slid {slide} m");
    }
    assert_eq!(seen.len(), gaits::TURNS.len(), "every slot plays: {seen:?}");
    assert!(seen_off.is_empty(), "{seen_off:?}");
}

/// The turn clips the body enters, in order, told to stand and face `yaw` over `frames` (milliseconds each); `each` runs before
/// every one.
fn clips_of(r: &mut Rig, yaw: f32, frames: impl Iterator<Item = u64>, mut each: impl FnMut(&mut Rig, u32)) -> Vec<String> {
    r.intent(LocomotionIntent { desired_facing: Some(yaw), ..LocomotionIntent::IDLE });
    let (mut out, mut was) = (Vec::new(), String::new());
    for (f, ms) in frames.enumerate() {
        each(r, u32::try_from(f).expect("few frames"));
        r.app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(ms)));
        r.app.update();
        let state = r.state();
        if state != was && gaits::TURNS.iter().any(|(t, _)| *t == state) {
            out.push(state.clone());
        }
        was = state;
    }
    out
}

/// Frames between 8 and 100 ms, `secs` in all.
fn uneven(seed: u64, secs: u64) -> impl Iterator<Item = u64> {
    let (mut x, mut left) = (seed, secs * 1000);
    std::iter::from_fn(move || {
        x = x.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        let ms = 8 + (x >> 33) % 93;
        left = left.checked_sub(ms)?;
        Some(ms)
    })
}

/// The frame rate does not choose the clips: each turn plays its own, once, at every animation rate.
#[test]
fn uneven_frames_play_one_clip_a_turn() {
    let Some(asset) = turning_body(SKELETON) else { return };
    for tier in [AnimTier::A0, AnimTier::A2] {
        let mut r = Rig::new(&asset, true);
        *r.app.world_mut().get_mut::<AnimLod>(r.animator).expect("a tier") = AnimLod::forced(tier);
        let mut goal = 0.0f32;
        for round in 0..20u64 {
            for (i, (deg, clip)) in [(90.0f32, "turn_left_90"), (-90.0, "turn_right_90"), (175.0, "turn_left_180"), (-175.0, "turn_right_180"), (140.0, "turn_left_180"), (-140.0, "turn_right_180"), (70.0, "turn_left_90"), (-120.0, "turn_right_90")]
                .into_iter()
                .enumerate()
            {
                goal = wrap_angle(goal + deg.to_radians());
                let played = clips_of(&mut r, goal, uneven(round * 8 + i as u64, 4), |_, _| ());
                assert_eq!(played, [clip], "{tier:?}, round {round}, {deg}");
                assert!(!r.mover().turning(), "{tier:?}, round {round}, {deg}: caught up");
            }
        }
    }
}

/// BG-254: what the game does to a body in the middle of a turn (the switch, a gesture that ends, a walk that stops), at every
/// frame of it: a half turn plays the half turn's clip or none, never the 90 for what is left.
#[test]
fn a_half_turn_never_plays_a_quarter_for_its_rest() {
    let Some(asset) = turning_body(SKELETON) else { return };
    let half = ["turn_left_180".to_owned()];
    let check = |what: &str, at: u32, played: &[String]| assert!(played.is_empty() || played == half, "{what} {at}: {played:?}");
    for at in 0..40 {
        let frames = || std::iter::repeat_n(16, 240);
        let mut r = Rig::new(&asset, false);
        let played = clips_of(&mut r, 175f32.to_radians(), frames(), |r, f| r.app.world_mut().resource_mut::<ControllerSettings>().turns.on = f >= at);
        check("switched on at frame", at, &played);
        assert!(at > 0 || played == half);

        let mut r = Rig::new(&asset, true);
        let gesture = asset.graph.slot_clips.iter().map(|c| c.0.clone()).find(|c| c.starts_with("gesture.") || c.starts_with("mannerism.")).unwrap_or_else(|| asset.graph.slot_clips[0].0.clone());
        r.play(&gesture, true);
        let full = asset.graph.slot(slots::FULL).expect("the full slot");
        let played = clips_of(&mut r, 175f32.to_radians(), frames(), |r, f| {
            if f == at {
                r.app.world_mut().get_mut::<Animator>(r.animator).expect("an animator").instance.stop_slot(&asset.binding(), full, 0.3);
            }
        });
        check("a gesture ends at frame", at, &played);

        // Walking one way, it stops and is told to face back.
        #[allow(clippy::cast_precision_loss)]
        let speed = 0.05 * at as f32;
        let mut r = Rig::new(&asset, true);
        r.intent(LocomotionIntent { desired_velocity: Vec3::Z * speed, desired_facing: Some(0.0), ..LocomotionIntent::IDLE });
        for _ in 0..90 {
            r.app.update();
        }
        let played = clips_of(&mut r, 175f32.to_radians(), frames(), |_, _| ());
        println!("measurement: stopped from {speed:.2} m/s: {played:?}");
        check("a walk stops, speed in 5 cm/s:", at, &played);
    }
}

/// The other third-person skeletons, a biped creature's too: every turn plays its clip and leaves nothing running.
#[test]
fn the_other_bodies_turn_with_the_clips() {
    for name in ["meshes/base_anim_female.nif", "meshes/base_animkna.nif", "meshes/r/skeleton.nif"] {
        let Some(asset) = turning_body(name) else { return };
        let has = turns_of(&asset);
        assert_eq!(has, gaits::TURNS.iter().map(|t| t.0.to_owned()).collect(), "{name}: the turns of its graph");
        let mut r = Rig::new(&asset, true);
        let (mut goal, mut seen) = (0.0f32, BTreeSet::new());
        for deg in [90.0f32, -90.0, 175.0, -175.0, 100.0, -100.0] {
            goal = wrap_angle(goal + deg.to_radians());
            r.intent(LocomotionIntent { desired_facing: Some(goal), ..LocomotionIntent::IDLE });
            let (mut stance, mut slide, mut played) = (vec![None; r.feet().len()], 0.0f32, None);
            for _ in 0..210 {
                r.app.update();
                played = Some(r.state()).filter(|s| gaits::TURNS.iter().any(|(t, _)| t == s)).or(played);
                for (from, (contact, [at, _])) in stance.iter_mut().zip(r.feet()) {
                    *from = (contact > 0.99).then(|| from.unwrap_or(at));
                    slide = slide.max(from.map_or(0.0, |f: Vec3| (at - f).with_y(0.0).length()));
                }
            }
            println!("measurement: {name} {deg:+}: {played:?}, planted foot moved up to {:.1} cm", slide * 100.0);
            assert!(!r.mover().turning() && r.mover().body_turn().clip().is_none(), "{name} {deg}: caught up");
            assert!(wrap_angle(Mover::yaw_of(r.mover().drawn().rotation) - goal).abs() < 0.02, "{name} {deg}: the drawn body faces the goal");
            assert!(!gaits::TURNS.iter().any(|(t, _)| *t == r.state()), "{name} {deg}: stuck in {}", r.state());
            assert!(r.anim().instance.params.get(asset.graph.param(gp::TURN_CLIP).expect("the parameter"))[0].abs() < 1e-6, "{name} {deg}");
            assert!(played.is_some(), "{name} {deg}: no clip");
            seen.extend(played);
        }
        assert_eq!(seen, has, "{name}: every clip it has plays");
    }
}

/// A turn leaves planted feet off the idle's stance. A seat entry right after puts them where its clip has them, as on a body
/// that never turned; a gesture leaves them.
#[test]
fn a_seat_after_a_turn_has_its_own_feet() {
    let Some(asset) = turning_body(SKELETON) else { return };
    let seat = asset.graph.slot_clips.iter().map(|c| c.0.clone()).find(|c| c.starts_with("seat.chair.") && c.contains(".enter.")).expect("a seat entry");
    let off = |a: &Rig, b: &Rig| a.stance().iter().flatten().zip(b.stance().iter().flatten()).map(|(a, b)| (*a - *b).with_y(0.0).length()).fold(0.0f32, f32::max);
    let mut left = 0.0f32;
    for deg in [90.0f32, -90.0, 125.0] {
        for seated in [true, false] {
            let (mut turned, mut fresh) = (Rig::new(&asset, true), Rig::new(&asset, true));
            turned.face(deg.to_radians(), 210);
            fresh.face(0.0, 210);
            left = left.max(off(&turned, &fresh));
            let before = off(&turned, &fresh);
            for r in [&mut turned, &mut fresh] {
                r.play(&seat, !seated);
            }
            for _ in 0..30 {
                turned.app.update();
                fresh.app.update();
            }
            println!("measurement: {deg:+}: {seat} seated {seated}: feet {before:.3} m off before, {:.3} m after 0.5 s", off(&turned, &fresh));
            assert!(!seated || off(&turned, &fresh) < 0.01, "{deg}: a foot stayed locked {} m off the seat's", off(&turned, &fresh));
        }
    }
    assert!(left > 0.02, "the turns left nothing to let go of: {left} m");
}

/// `anim.graph.foot.hold` at 0, set as a player or a mod sets it: the feet slide to the stance at the joins again.
#[test]
fn the_foot_tunables_reach_the_feet() {
    use sf_anim_bevy::FootPlacementTuning;
    use sf_anim_graph::asset::{FOOT_HOLD, FOOT_LIFT};
    use sf_tunables_bevy::sf_tunables::Value;
    use sf_tunables_bevy::{Tunables, TunablesPlugin};
    let mut app = App::new();
    app.add_plugins(TunablesPlugin);
    add_foot_tunables(&mut app);
    app.update();
    let tuning = |app: &App| app.world().resource::<FootPlacementTuning>().0;
    assert_eq!(tuning(&app), sf_anim_bevy::FootTuning::default(), "at the defaults every graph keeps its own values");
    let mut t = app.world_mut().resource_mut::<Tunables>();
    for (def, to) in [(&FOOT_HOLD, 0.0), (&FOOT_LIFT, 3.0)] {
        let id = t.0.id_of(def).expect("registered").untyped();
        t.0.set(id, Value::Float(to)).expect("in range");
    }
    app.update();
    let set = tuning(&app);
    assert_eq!((set.hold, set.lift, set.hold_angle), (Some(0.0), Some(3.0), None));

    let Some(asset) = turning_body(SKELETON) else { return };
    let slid = |tuning| {
        let mut r = Rig::new(&asset, true);
        r.app.insert_resource(FootPlacementTuning(tuning));
        let idle = r.stance();
        r.face(90f32.to_radians(), 210);
        idle.iter().flatten().zip(r.stance().iter().flatten()).map(|(a, b)| (*a - *b).with_y(0.0).length()).fold(0.0f32, f32::max)
    };
    let (held, free) = (slid(sf_anim_bevy::FootTuning::default()), slid(set));
    println!("measurement: feet off the idle's stance after a turn: {held:.3} m held, {free:.3} m with `hold` 0");
    assert!(held > free + 0.01, "held {held} m, free {free} m");
}

/// `anim.join.*`, set as a player or a mod sets them: the time of a turn's join with the idle follows.
#[test]
fn the_join_tunables_reach_the_joins() {
    use sf_anim_bevy::{AnimJoins, JoinTuning};
    use sf_anim_graph::join::{JOIN_AIR_S, JOIN_GAIT_S, JOIN_SETTLE_MAX_S, JOIN_SETTLE_MPS, JOIN_STAND_S};
    use sf_tunables_bevy::sf_tunables::Value;
    use sf_tunables_bevy::{Tunables, TunablesPlugin};
    let mut app = App::new();
    app.add_plugins(TunablesPlugin);
    add_join_tunables(&mut app);
    app.update();
    let tuning = |app: &App| app.world().resource::<AnimJoins>().0;
    assert_eq!(tuning(&app), JoinTuning::default(), "at the defaults every graph keeps its own times");
    let mut t = app.world_mut().resource_mut::<Tunables>();
    for (def, to) in [(&JOIN_GAIT_S, 0.4), (&JOIN_STAND_S, 0.25), (&JOIN_AIR_S, 0.3), (&JOIN_SETTLE_MPS, 0.0), (&JOIN_SETTLE_MAX_S, 0.5)] {
        let id = t.0.id_of(def).expect("registered").untyped();
        t.0.set(id, Value::Float(to)).expect("in range");
    }
    app.update();
    let set = tuning(&app);
    assert_eq!(set, JoinTuning { gait: Some(0.4), stand: Some(0.25), air: Some(0.3), speed: 0.0, max: 0.5 });

    let Some(asset) = turning_body(SKELETON) else { return };
    let last_join = |asset: &Arc<AnimAsset>, tuning| {
        let mut r = Rig::new(asset, true);
        r.app.insert_resource(AnimJoins(tuning));
        r.intent(LocomotionIntent { desired_facing: Some(90f32.to_radians()), ..LocomotionIntent::IDLE });
        let mut last = None;
        for _ in 0..210 {
            r.app.update();
            last = r.anim().instance.switched().or(last);
        }
        assert_eq!(r.state(), "idle");
        last.expect("a join")
    };
    let fixed = last_join(&asset, set);
    assert!((fixed - 0.25).abs() < 1e-6, "`stand_s` with no settling: {fixed} s");
    // A turn ends in the idle's pose (its slot names it), so it has nothing to settle. Over an idle that stands otherwise, it has.
    let clip = |slot: &str| {
        let found = asset.graph.resolutions.iter().find(|r| r.name == slot).and_then(|r| r.slot);
        usize::from(found.unwrap_or_else(|| panic!("{slot} plays a clip")))
    };
    let mut clips = asset.clips.clone();
    clips[clip("loco.stand.cycle")] = clips[clip("use.carry.cup")].clone();
    let apart = Arc::new(AnimAsset::new(asset.skeleton.clone(), asset.graph.clone(), clips).expect("an asset"));
    let (matched, settled) = (last_join(&asset, JoinTuning::default()), last_join(&apart, JoinTuning::default()));
    assert!(matched < settled && settled <= JoinTuning::default().max, "matched {matched} s, over another idle {settled} s");
}

#[test]
fn the_offset_is_paid_back_after_every_interruption() {
    type Break = fn(&mut Rig);
    let Some(asset) = turning_body(SKELETON) else { return };
    let breaks: [(&str, Break); 5] = [
        ("an attack", |r| {
            let asset = r.anim().asset.clone();
            let slot = asset.graph.slot(slots::UPPER).expect("the upper slot");
            let clip = asset.graph.slot_clip("WeaponOneHand@slash.strike").or_else(|| asset.graph.slot_clips.first().map(|c| c.1)).expect("a slot clip");
            let mut a = r.app.world_mut().get_mut::<Animator>(r.animator).expect("an animator");
            a.instance.play_slot(&asset.binding(), slot, SlotRequest::new(MontageClip::Bound(clip))).expect("plays");
        }),
        ("a hit", |r| assert!(r.app.world_mut().get_mut::<Animator>(r.animator).expect("an animator").fire(gp::HIT))),
        ("a drawn weapon", |r| assert!(r.app.world_mut().get_mut::<Animator>(r.animator).expect("an animator").set_float(gp::STANCE, Stance::OneHand.value()))),
        ("a new order", |r| r.face(-0.6, 1)),
        ("a walk", |r| r.intent(LocomotionIntent { desired_velocity: Vec3::Z * 1.5, ..LocomotionIntent::IDLE })),
    ];
    for (name, brk) in breaks {
        let mut r = Rig::new(&asset, true);
        r.face(2.9, 35);
        assert!(r.mover().body_turn().clip().is_some() && r.mover().body_turn().offset().abs() > 0.5, "{name}: mid-turn");
        brk(&mut r);
        for _ in 0..4 {
            r.app.update();
        }
        // A new order may play its own clip from where the body is (`body_turn` tests); anything else ends the turn.
        assert!(name == "a new order" || r.mover().body_turn().clip().is_none(), "{name}: ends the clip");
        for _ in 0..260 {
            r.app.update();
        }
        assert!(!r.mover().turning(), "{name}");
        assert!(!gaits::TURNS.iter().any(|(t, _)| *t == r.state()), "{name}: {}", r.state());
    }
}

#[test]
fn the_turn_tunables_reach_the_controller() {
    use sf_tunables_bevy::sf_tunables::Value;
    use sf_tunables_bevy::{Tunables, TunablesPlugin};
    let mut app = App::new();
    app.add_plugins(TunablesPlugin);
    add_turn_tunables(&mut app);
    app.update();
    assert!(app.world().resource::<ControllerSettings>().turns.on);
    let mut t = app.world_mut().resource_mut::<Tunables>();
    let (on, min) = (t.0.id_of(&sf_controller::TURN_CLIPS_ON).expect("registered").untyped(), t.0.id_of(&sf_controller::TURN_MIN_DEG).expect("registered").untyped());
    t.0.set(on, Value::Bool(false)).expect("a bool");
    t.0.set(min, Value::Float(90.0)).expect("in range");
    let step = t.0.id_of(&sf_controller::TURN_STEP_DEG).expect("registered").untyped();
    t.0.set(step, Value::Float(45.0)).expect("in range");
    app.update();
    let turns = app.world().resource::<ControllerSettings>().turns;
    assert!(!turns.on && (turns.min_angle - 90f32.to_radians()).abs() < 1e-5, "{turns:?}");
    assert!((turns.step_angle - 45f32.to_radians()).abs() < 1e-5, "{turns:?}");
}

/// The largest move of a planted foot: its ankle and its toe, meters, and its swivel about the up axis, radians.
type Moved = [f32; 3];

/// How planted feet move in one turn: over the join at the start, in the clip, over the join at the end, and over a whole
/// stance whatever state it crosses.
#[derive(Clone, Copy, Debug, Default)]
struct Slides {
    start: Moved,
    clip: Moved,
    exit: Moved,
    whole: Moved,
}

/// Frames a join covers from the state switch: the blend (0.15 s) and the decay of what the feet had left.
const JOIN_FRAMES: usize = 21;

/// Turns a settled body by `deg` and measures its feet from the order to a second after the end.
fn turn_slides(asset: &Arc<AnimAsset>, on: bool, deg: f32) -> (Option<String>, Slides) {
    let mut r = Rig::new(asset, on);
    r.intent(LocomotionIntent { desired_facing: Some(deg.to_radians()), ..LocomotionIntent::IDLE });
    let mut frames = Vec::new();
    let mut played: Option<(String, usize, usize)> = None;
    for f in 0..260 {
        r.app.update();
        let state = r.state();
        if gaits::TURNS.iter().any(|(t, _)| *t == state) {
            let from = played.as_ref().map_or(f, |p| p.1);
            played = Some((state, from, f));
        }
        frames.push(r.feet());
    }
    let excursion = |from: usize, to: usize| {
        let mut out = [0.0f32; 3];
        let heading = |j: [Vec3; 2]| (j[1].x - j[0].x).atan2(j[1].z - j[0].z);
        for leg in 0..frames[0].len() {
            let mut at: Option<[Vec3; 2]> = None;
            for f in &frames[from..to.min(frames.len())] {
                let (contact, joints) = f[leg];
                at = (contact > 0.99).then(|| at.unwrap_or(joints));
                if let Some(a) = at {
                    for j in 0..2 {
                        out[j] = out[j].max((joints[j] - a[j]).with_y(0.0).length());
                    }
                    out[2] = out[2].max(wrap_angle(heading(joints) - heading(a)).abs());
                }
            }
        }
        out
    };
    let mut s = Slides { whole: excursion(0, frames.len()), ..Slides::default() };
    if let Some((_, from, to)) = played {
        s.start = excursion(from.saturating_sub(1), from + JOIN_FRAMES);
        s.clip = excursion(from + JOIN_FRAMES, to + 1);
        s.exit = excursion(to, to + 1 + 2 * JOIN_FRAMES);
    }
    (played.map(|p| p.0), s)
}

#[test]
#[ignore = "measurement: how far planted feet move per angle: the joins, the clip, the clip stretched, and the turn without a clip"]
fn measure_turn_slides() {
    let Some(asset) = turning_body(SKELETON) else { return };
    for (i, c) in asset.graph.clips.iter().enumerate().filter(|(_, c)| c.reference.contains("turn.")) {
        let clip = &asset.clips[i];
        println!("measurement: {}: {:.0} degrees in {:.2} s", c.reference, clip.root_at(clip.duration).1.to_degrees(), clip.duration);
    }
    let cm = |v: Moved| format!("{:4.1}/{:4.1}/{:2.0}", v[0] * 100.0, v[1] * 100.0, v[2].to_degrees());
    println!("measurement: ankle cm/toe cm/foot swivel degrees | angle | clip | start join | clip | exit join | whole stance | without a clip");
    for side in [1.0f32, -1.0] {
        for deg in [60.5f32, 70.0, 80.0, 90.0, 100.0, 110.0, 120.0, 125.0, 130.0, 140.0, 150.0, 160.0, 170.0, 178.0] {
            let (played, s) = turn_slides(&asset, true, side * deg);
            let (_, off) = turn_slides(&asset, false, side * deg);
            println!("measurement: {:+6.1} | {:14} | {} | {} | {} | {} | {}", side * deg, played.unwrap_or_default(), cm(s.start), cm(s.clip), cm(s.exit), cm(s.whole), cm(off.whole));
        }
    }
}

/// Each turn starts on the feet the last one left, off the idle's own stance.
#[test]
#[ignore = "measurement: how far planted feet move over a long row of turns, and what the hips pay for it"]
fn measure_turns_in_a_row() {
    let Some(asset) = turning_body(SKELETON) else { return };
    let (mut r, mut free) = (Rig::new(&asset, true), Rig::new(&asset, true));
    // The same turns with the feet as the clips have them.
    free.app.world_mut().resource_mut::<ControllerSettings>().foot_probes = false;
    let hips = |r: &Rig| r.anim().output.model.translation(usize::from(asset.graph.legs[0].girdle));
    let (mut goal, mut seed, mut drop) = (0.0f32, 7u32, 0.0f32);
    let mut slides = Vec::new();
    for _ in 0..200 {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        let deg = f32::from(u16::try_from(seed >> 16 & 0xff).expect("a byte")) / 255.0 * 118.0 + 61.0;
        let deg = if seed >> 24 & 1 == 0 { deg } else { -deg };
        goal = wrap_angle(goal + deg.to_radians());
        for r in [&mut r, &mut free] {
            r.intent(LocomotionIntent { desired_facing: Some(goal), ..LocomotionIntent::IDLE });
        }
        let (mut stance, mut slide, mut played) = (vec![None; r.feet().len()], 0.0f32, None);
        for _ in 0..180 {
            r.app.update();
            free.app.update();
            drop = drop.max((hips(&free) - hips(&r)).y);
            played = Some(r.state()).filter(|s| gaits::TURNS.iter().any(|(t, _)| t == s)).or(played);
            for (from, (contact, [at, _])) in stance.iter_mut().zip(r.feet()) {
                *from = (contact > 0.99).then(|| from.unwrap_or(at));
                slide = slide.max(from.map_or(0.0, |f: Vec3| (at - f).with_y(0.0).length()));
            }
        }
        slides.push((slide, deg, played.unwrap_or_default()));
    }
    slides.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (slide, deg, played) in slides.iter().take(12) {
        println!("measurement: in a row: {:.1} cm at {deg:+.0} ({played})", slide * 100.0);
    }
    println!("measurement: in a row: {} of {} turns over 2 cm, median {:.1} cm; hips lowered up to {:.1} cm", slides.iter().filter(|s| s.0 > STANCE_SLIDE_M).count(), slides.len(), slides[slides.len() / 2].0 * 100.0, drop * 100.0);
}
