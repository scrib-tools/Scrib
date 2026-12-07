//! Turns in place over this build's humanoid graph and clips (locomotion.md "Turns, starts, stops and pivots"): every
//! turn slot plays, gameplay is the same with the clips off, the drawn body always catches up, planted feet hold.
//! Skips without an install or the clip library.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use bevy_app::App;
use bevy_ecs::prelude::*;
use bevy_math::Vec3;
use bevy_time::{Fixed, Time, TimePlugin, TimeUpdateStrategy};
use bevy_transform::components::Transform;
use mw_graphs::build::{LOCOMOTION, Stance, gaits, params as gp, slots};
use sf_anim_bevy::{AnimAsset, AnimLod, AnimTier, Animator, SfAnimPlugin};
use sf_anim_graph::{MontageClip, SlotRequest};
use sf_controller::{GroundHit, ProbeQuery, wrap_angle};
use sf_controller_bevy::{AnimParamNames, ControllerSettings, GroundProbe, LocomotionIntent, MoveIntent, Mover, MoverParams, SfControllerPlugin, SurfaceId};
use sf_coords::WorldPos;

use crate::held_host::joint_world;
use crate::walkers::held_real_tests::current_humanoid;
use crate::walkers::{add_turn_tunables, turn_clip_names};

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

struct Rig {
    app: App,
    walker: Entity,
    animator: Entity,
}

impl Rig {
    fn new(asset: &Arc<AnimAsset>, on: bool) -> Self {
        let frame = Duration::from_secs_f64(1.0 / 60.0);
        let mut app = App::new();
        app.add_plugins((TimePlugin, SfAnimPlugin, SfControllerPlugin::<Flat>::default()))
            .insert_resource(TimeUpdateStrategy::ManualDuration(frame))
            .insert_resource(Time::<Fixed>::from_duration(frame))
            .insert_resource(Flat);
        let mut settings = ControllerSettings {
            params: AnimParamNames {
                moving: Some(gp::MOVING.into()),
                turn: Some(gp::TURN.into()),
                speed: Some(gp::SPEED.into()),
                strafing: Some(gp::STRAFING.into()),
                turn_clips: Some(turn_clip_names()),
                ..AnimParamNames::default()
            },
            ..ControllerSettings::default()
        };
        settings.turns.on = on;
        app.insert_resource(settings);
        let animator = app.world_mut().spawn((Transform::default(), Animator::new(asset.clone()), AnimLod::forced(AnimTier::A0))).id();
        let mut mover = Mover::new(WorldPos::ORIGIN, 0.0, MoverParams::default(), WorldPos::ORIGIN);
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

    fn intent(&mut self, intent: LocomotionIntent) {
        self.app.world_mut().get_mut::<MoveIntent>(self.walker).expect("an intent").0 = intent;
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
    let Some(asset) = current_humanoid() else { return };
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

#[test]
fn the_offset_is_paid_back_after_every_interruption() {
    type Break = fn(&mut Rig);
    let Some(asset) = current_humanoid() else { return };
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
    app.update();
    let turns = app.world().resource::<ControllerSettings>().turns;
    assert!(!turns.on && (turns.min_angle - 90f32.to_radians()).abs() < 1e-5, "{turns:?}");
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
    let Some(asset) = current_humanoid() else { return };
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
    let Some(asset) = current_humanoid() else { return };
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
