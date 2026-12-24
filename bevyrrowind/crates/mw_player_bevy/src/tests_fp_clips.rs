//! The first-person clips on the arms, on the last bake's real skeletons (skipped without them): the body, the eye on its
//! head and the arms, posed as the game does it.

use bevy_math::{Affine3A, Vec2, Vec3};
use bevy_transform::prelude::Transform;
use mw_graphs::first_person::{FirstPersonBody, builtin_first_person};
use mw_graphs::names::Stance;
use sf_anim_bevy::AnimTier;
use sf_camera::{EyeParams, EyeRig, Look, StrideClock, clear_of_body};
use sf_character_bevy::{ArmsPoser, ArmsTrail, carry_pose, match_joints};

use super::*;

const DT: f32 = 1.0 / 60.0;
/// Half the view's height, radians, and its width over its height.
const HALF_VIEW: f32 = 35.0 * std::f32::consts::PI / 180.0;
const WIDE: f32 = 16.0 / 9.0;

/// What the body does.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Does {
    Idle,
    Walk,
    Run,
    Sprint,
    Sneak,
    Turn,
    Jump,
    Fall,
}

struct Sim {
    body: Animator,
    arms: ArmsPoser,
    file: FirstPersonBody,
    matched: Vec<Option<usize>>,
    eye: EyeRig,
    clock: StrideClock,
    does: Does,
    stance: Stance,
    pitch: f32,
    /// The arms' own clips (else the body's pose).
    clips: bool,
    /// Strengths over the file's.
    sprint: [f32; 2],
    out: Vec<Transform>,
    hands: InHands,
    began_with: HeldAtStart,
    /// The eye's values.
    values: EyeParams,
}

/// A frame: the arms' joints and the eye, in the body's space.
struct Shot {
    model: Vec<Affine3A>,
    eye: Vec3,
    look: Look,
}

/// The game's own value (`records/tunables.ron`) of a number, else the framework's.
fn game_value(d: &Def<f32>) -> f32 {
    static FILE: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| String::clone(&mw_base::GAME.text("records/tunables.ron")));
    let own = FILE.split_once(&format!("id: \"{}\"", d.name())).and_then(|(_, rest)| rest.split_once("value: \"")).and_then(|(_, v)| v.split('"').next());
    own.map_or_else(|| d.default_value(), |v| v.parse().expect("a number"))
}

impl Sim {
    fn new() -> Option<Self> {
        let (body, arms) = (mw_testkit::last_humanoid()?, mw_testkit::last_first_person()?);
        let matched = match_joints(&body.skeleton, &arms.skeleton);
        let file = FirstPersonBody::parse(&builtin_first_person()).expect("the shipped file");
        Some(Self { body: Animator::new(body), arms: ArmsPoser::new(Animator::new(arms)), file, matched, eye: EyeRig::new(), clock: StrideClock::default(), does: Does::Idle, stance: Stance::None, pitch: 0.0, clips: true, sprint: [1.0; 2], out: Vec::new(), hands: InHands::default(), began_with: HeldAtStart::default(), values: EyeParams::from_values(game_value) })
    }

    fn step(&mut self) -> Shot {
        let (gait, speed) = match self.does {
            Does::Walk => (StrideGait::Walk, 1.6),
            Does::Run => (StrideGait::Run, 4.5),
            Does::Sprint => (StrideGait::Sprint, 6.5),
            Does::Sneak => (StrideGait::Sneak, 1.2),
            _ => (StrideGait::Run, 0.0),
        };
        let (b, air) = (&mut self.body, matches!(self.does, Does::Jump | Does::Fall));
        b.set_bool(gp::MOVING, speed > 0.0);
        b.set_bool(gp::RUNNING, speed > 2.0);
        b.set_bool(gp::SNEAKING, self.does == Does::Sneak);
        b.set_bool(gp::ON_GROUND, !air);
        b.set_bool(gp::JUMPING, self.does == Does::Jump);
        b.set_float(gp::TURN, if self.does == Does::Turn { 1.5 } else { 0.0 });
        b.set_vec2(gp::MOVE, Vec2::Y);
        b.set_float(gp::SPEED, speed);
        b.set_float(gp::STANCE, self.stance.value());
        b.drive.velocity = Vec3::Z * speed;
        b.update(DT, AnimTier::A0);
        let skeleton = &b.asset.skeleton;
        let mut drawn: Vec<Affine3A> = Vec::new();
        for j in 0..skeleton.len() {
            drawn.push(skeleton.parent(j).map_or(Affine3A::IDENTITY, |p| drawn[p]) * b.output.pose.get(j).to_affine());
        }
        let look = Look::new(0.0, self.pitch.to_radians());
        let p = self.values;
        let (head, shape) = crate::fp_eye::drawn_body(b, &self.file, |p| p).expect("a head");
        // The eye leaves the stride out, as in the game.
        let stride = crate::fp_feel::drawn_stride(b);
        self.clock.update(stride, 0.25, DT);
        self.eye.striding(self.clock.period().filter(|_| stride.is_some()));
        let on_head = self.eye.update(head, look, None, &p, DT);
        let eye = clear_of_body(on_head, look, on_head.y, &shape.parts, p.body_gap, p.body_reach);
        let motion = &self.file.motion;
        let read = |d: &Def<f32>| match d.name() {
            n if n == ARMS_SPRINT_RAISE.name() => self.sprint[0],
            n if n == ARMS_SPRINT_SWING.name() => self.sprint[1],
            _ => d.default_value(),
        };
        let play = move_clip(&motion.moves, b, &self.arms.animator.asset, self.began_with.of(b, self.hands.clone()));
        let (params, stride) = if play.is_some() { Default::default() } else { strides(motion, b, gait, read) };
        let want = ArmsClips {
            eye: Some((eye, look.rotation())),
            on: self.clips && plays_clips(motion, Some("loco"), play.is_some(), b, false, false),
            blend_s: ARMS_BLEND_S.default_value(),
            camera: eye_joints(motion),
            chains: motion.arms.iter().map(|(root, foot)| ArmChain { root: root.clone(), ahead_on: foot.clone() }).collect(),
            place: Vec3::new(0.0, ARMS_UP_M.default_value(), ARMS_AHEAD_M.default_value()),
            close: closed(None, look.pitch),
            params,
            step: motion.step.clone(),
            catch_up: ARMS_CATCH_UP.default_value(),
            stride,
            own_params: motion.moves.own_params.clone(),
            play,
            reach: reach(motion),
        };
        let arms = std::sync::Arc::clone(&self.arms.animator.asset);
        carry_pose(&drawn, &arms.skeleton, &self.matched, &ArmsTrail::default(), &mut self.out);
        self.arms.pose(&want, b, &ArmsTrail::default(), &Transform::IDENTITY, DT, &mut self.out);
        let mut model: Vec<Affine3A> = Vec::new();
        for (j, t) in self.out.iter().enumerate() {
            model.push(arms.skeleton.parent(j).map_or(Affine3A::IDENTITY, |p| model[p]) * t.compute_affine());
        }
        Shot { model, eye, look }
    }

    fn run(&mut self, frames: usize) -> Vec<Shot> {
        (0..frames).map(|_| self.step()).collect()
    }

    fn at(&self, shot: &Shot, joint: &str) -> Vec3 {
        shot.model[self.arms.animator.asset.skeleton.find(joint).expect("a joint of the arms")].translation.into()
    }

    /// Where a joint is on a 16:9 screen of a 70 degree view through the arms' projection: -1 to 1, right and up; and its depth.
    fn on_screen(&self, shot: &Shot, joint: &str) -> Vec3 {
        let v = shot.look.rotation().inverse() * (self.at(shot, joint) - shot.eye);
        let (k, half) = (Self::scale(shot.look), HALF_VIEW.tan());
        Vec3::new(v.x / -v.z * k / half / WIDE, v.y / -v.z * k / half, -v.z)
    }

    /// The arms' projection over the world's, as `avatar::first_person` sets it.
    fn scale(look: Look) -> f32 {
        let k = sf_camera::ComfortSettings::default().view_model_projection().k;
        1.0 + (k - 1.0) * (1.0 - closed(None, look.pitch))
    }
}

#[test]
#[ignore = "measurement: where the hands are on screen, per move and stance"]
fn measure_the_hands_on_screen() {
    for stance in Stance::ALL {
        for does in [Does::Idle, Does::Walk, Does::Run, Does::Sprint, Does::Sneak, Does::Turn, Does::Jump, Does::Fall] {
            let Some(mut sim) = Sim::new() else { return };
            (sim.stance, sim.does) = (stance, does);
            sim.run(60);
            let shots = sim.run(120);
            let range = |joint: &str| {
                let all = shots.iter().map(|s| sim.on_screen(s, joint));
                let low = all.clone().fold(Vec3::MAX, Vec3::min);
                format!("{low:.2}..{:.2}", all.fold(Vec3::MIN, Vec3::max))
            };
            println!("{does:?} {}: L {} R {} Rf {}", stance.name(), range("Bip01 L Hand"), range("Bip01 R Hand"), range("Bip01 R Finger1"));
        }
    }
}

const ALL: [Does; 8] = [Does::Idle, Does::Walk, Does::Run, Does::Sprint, Does::Sneak, Does::Turn, Does::Jump, Does::Fall];

/// With a weapon out, in every move, the hand that holds it (the right one; both for fists and a spell) is ahead of the eye
/// and on screen. Sprinting with empty hands, each fist comes into view in turn; at any other pace neither does.
#[test]
fn hands_are_in_view_with_a_weapon_out_and_running() {
    for stance in Stance::ALL {
        for does in ALL {
            let Some(mut sim) = Sim::new() else { return };
            (sim.stance, sim.does) = (stance, does);
            sim.run(60);
            let shots = sim.run(120);
            let seen = |joint: &str| shots.iter().map(|s| sim.on_screen(s, joint)).filter(|p| p.z > 0.1 && p.x.abs() < 1.0 && p.y.abs() < 1.0).count();
            let (left, right) = (seen("Bip01 L Finger1"), seen("Bip01 R Finger1"));
            let always = shots.len();
            match (stance, does) {
                (Stance::None, Does::Sprint) => {
                    assert!(left > 10 && right > 10, "{does:?}: left {left}, right {right} of {always}");
                }
                (Stance::None, Does::Walk | Does::Run) => assert_eq!((left, right), (0, 0), "{does:?}: empty hands stay out of view"),
                (Stance::None, _) => {}
                (_, Does::Sprint) => assert!(right > always / 4, "{does:?} {}: right {right} of {always}", stance.name()),
                (Stance::HandToHand | Stance::Spell, _) => assert_eq!((left, right), (always, always), "{does:?} {}", stance.name()),
                _ => assert_eq!(right, always, "{does:?} {}", stance.name()),
            }
        }
    }
}

/// No arm is cut open by the near plane on screen (its rectangle in a 16:9 view of 70 degrees, through the arms'
/// projection), level and 60 degrees up and down, in every move and stance.
#[test]
fn no_arm_crosses_the_near_plane() {
    let p = EyeParams::from_values(Def::default_value);
    for pitch in [0.0, -60.0, 60.0] {
        let mut worst = (f32::MAX, String::new());
        for stance in Stance::ALL {
            for does in ALL {
                let Some(mut sim) = Sim::new() else { return };
                (sim.stance, sim.does, sim.pitch) = (stance, does, pitch);
                sim.run(60);
                for shot in sim.run(90) {
                    let near = p.near_at(shot.look.pitch);
                    let high = near * HALF_VIEW.tan() / Sim::scale(shot.look);
                    let to_view = |joint: &str| shot.look.rotation().inverse() * (sim.at(&shot, joint) - shot.eye);
                    for (from, to, radius) in &sim.file.arms {
                        let (a, b) = (to_view(from), to_view(to));
                        for i in 0..=16u8 {
                            let v = a.lerp(b, f32::from(i) / 16.0);
                            let off = Vec3::new((v.x.abs() - high * WIDE).max(0.0), (v.y.abs() - high).max(0.0), v.z + near).length() - radius;
                            if off < worst.0 {
                                worst = (off, format!("{does:?} {}: {from}", stance.name()));
                            }
                        }
                    }
                }
            }
        }
        println!("closest to the near plane looking {pitch}: {worst:?}");
        assert!(worst.0 > 0.0, "{pitch}: {worst:?}");
    }
}

/// Arms that start late fall in with the body's feet, and stay in step through a change of gait.
#[test]
fn the_arms_stride_with_the_body() {
    let Some(mut sim) = Sim::new() else { return };
    sim.stance = Stance::OneHand;
    let step = |a: &Animator| crate::fp_feel::drawn_stride(a).map(|s| if s.side > 0.0 { s.phase } else { s.phase + 1.0 });
    let mut compared = 0;
    for does in [Does::Walk, Does::Run, Does::Sprint, Does::Run] {
        sim.does = does;
        sim.run(60);
        let mut worst = 0.0f32;
        for _ in 0..120 {
            sim.step();
            let (Some(body), Some(arms)) = (step(&sim.body), step(&sim.arms.animator)) else { continue };
            let off = (body - arms).rem_euclid(2.0);
            worst = worst.max(off.min(2.0 - off));
            compared += 1;
        }
        println!("{does:?}: {worst:.3} of a step apart at most");
        assert!(worst < 0.1, "{does:?}: {worst}");
    }
    assert!(compared > 400, "both plant their feet: {compared}");
}

/// From the clips to the body's pose and back, standing and running: no hand moves in a frame by much more than its way
/// shared out over the blend.
#[test]
fn a_change_of_source_does_not_jump() {
    for (does, stance) in [(Does::Idle, Stance::OneHand), (Does::Run, Stance::TwoWide), (Does::Run, Stance::None), (Does::Idle, Stance::Crossbow)] {
        let Some(mut sim) = Sim::new() else { return };
        (sim.does, sim.stance) = (does, stance);
        for clips in [true, false, true] {
            let before = sim.run(60).pop().expect("a frame");
            sim.clips = clips;
            let mut last = ["Bip01 L Hand", "Bip01 R Hand"].map(|j| sim.at(&before, j) - before.eye);
            let mut most = 0.0f32;
            for _ in 0..30 {
                let shot = sim.step();
                let now = ["Bip01 L Hand", "Bip01 R Hand"].map(|j| sim.at(&shot, j) - shot.eye);
                most = most.max(now[0].distance(last[0])).max(now[1].distance(last[1]));
                last = now;
            }
            println!("{does:?} {} to {}: {most:.3} m in a frame at most", stance.name(), if clips { "clips" } else { "body" });
            assert!((sim.arms.weight() - if clips { 1.0 } else { 0.0 }).abs() < 1e-6);
            // A metre in the 12 frames of the blend, eased (1.5 times its mean at the middle).
            assert!(most < 0.13, "{does:?} {}: {most}", stance.name());
        }
    }
}

/// The strength of the sprint pose reaches the hands.
#[test]
fn the_sprint_poses_strength_reaches_the_hands() {
    let travel = |sprint: [f32; 2]| -> Option<(f32, f32)> {
        let mut sim = Sim::new()?;
        (sim.does, sim.sprint) = (Does::Sprint, sprint);
        sim.run(60);
        let heights: Vec<f32> = sim.run(120).iter().map(|s| sim.at(s, "Bip01 R Hand").y - s.eye.y).collect();
        let (low, high) = heights.iter().fold((f32::MAX, f32::MIN), |(l, h), y| (l.min(*y), h.max(*y)));
        Some((high - low, f32::midpoint(high, low)))
    };
    let (Some(shipped), Some(still), Some(up)) = (travel([1.0, 1.0]), travel([1.0, 0.0]), travel([5.0, 1.0])) else { return };
    println!("travel and middle of the right hand: {shipped:.3?}, swing 0 {still:.3?}, raise 5 {up:.3?}");
    assert!(shipped.0 > 0.1 && still.0 < shipped.0 * 0.5 && up.1 > shipped.1 + 0.02);
}

/// And a value set in the store is the strength the pose is given.
#[test]
fn an_override_in_the_store_is_the_sprint_poses_strength() {
    use sf_console_bevy::sf_tunables_bevy::{SetBy, SetTunable, TunablesAppExt, TunablesPlugin};
    let Some(mut sim) = Sim::new() else { return };
    sim.does = Does::Sprint;
    sim.step();
    let mut app = App::new();
    app.add_plugins(TunablesPlugin).register_tunables(sf_camera::eye::TUNABLES);
    app.update();
    let pose = |app: &App| strides(&sim.file.motion, &sim.body, StrideGait::Sprint, reader(app.world().get_resource::<Tunables>())).1;
    let shipped = pose(&app);
    app.world_mut().write_message(SetTunable::new("camera.fp.arms_sprint_swing", "2", SetBy::Console));
    app.world_mut().write_message(SetTunable::new("camera.fp.arms_sprint_raise", "0", SetBy::Console));
    app.update();
    let now = pose(&app);
    assert!(shipped.swing > 0.1 && (now.swing - 2.0 * shipped.swing).abs() < 1e-5 && now.raise.abs() < 1e-6, "{shipped:?} {now:?}");
}

/// Beasts have the joints the file names and a set of their own: its run plants both feet and its fists are up.
#[test]
fn beasts_have_their_own_first_person_set() {
    let (Some(beast), Some(stock)) = (mw_testkit::last_first_person_beast(), mw_testkit::last_first_person()) else { return };
    let motion = FirstPersonBody::parse(&builtin_first_person()).expect("the shipped file").motion;
    for (joint, _) in &motion.arms {
        assert!(beast.skeleton.find(joint).is_some(), "{joint}");
    }
    let eye = |s: &sf_anim::Skeleton| motion.camera.iter().find_map(|(name, at)| Some((s.find(name)?, Vec3::from(*at)))).expect("a joint for the eye");
    let hand = |asset: &std::sync::Arc<AnimAsset>| {
        let mut a = Animator::new(asset.clone());
        a.set_float(gp::STANCE, Stance::HandToHand.value());
        a.set_bool(gp::MOVING, true);
        a.set_bool(gp::RUNNING, true);
        a.set_vec2(gp::MOVE, Vec2::Y);
        a.drive.velocity = Vec3::Z * 4.5;
        (0..60).for_each(|_| a.update(DT, AnimTier::A0));
        let at = |j: &str| a.output.model.translation(asset.skeleton.find(j).expect("a joint"));
        (at("Bip01 R Hand") - a.output.model.translation(eye(&asset.skeleton).0) - eye(&asset.skeleton).1, crate::fp_feel::drawn_stride(&a).is_some())
    };
    let (own, other) = (hand(&beast), hand(&stock));
    println!("beast {own:.3?} of {} clips, stock {other:.3?} of {}", beast.clips.len(), stock.clips.len());
    assert!(own.1 && own.0.z > 0.1 && own.0.y > -0.5);
}

/// One weapon type of each class and the stance it is drawn in.
const CLASSES: [(Option<&str>, Stance); 7] = [
    (None, Stance::HandToHand),
    (Some("LongBladeOneHand"), Stance::OneHand),
    (Some("LongBladeTwoClose"), Stance::TwoClose),
    (Some("SpearTwoWide"), Stance::TwoWide),
    (Some("MarksmanBow"), Stance::OneHand),
    (Some("MarksmanCrossbow"), Stance::Crossbow),
    (Some("MarksmanThrown"), Stance::OneHand),
];

impl Sim {
    fn holding(weapon: Option<&str>, stance: Stance) -> Option<Self> {
        let mut sim = Self::new()?;
        (sim.hands.weapon, sim.stance) = (weapon.map(str::to_owned), stance);
        sim.run(40);
        Some(sim)
    }

    /// A clip in the body's slot as the avatar plays a move's.
    fn play(&mut self, slot: &str, clip: &str) {
        let asset = self.body.asset.clone();
        let (slot, clip) = (asset.graph.slot(slot).expect("a slot"), asset.graph.slot_clip(clip).expect("a clip"));
        let request = sf_anim_graph::SlotRequest { root_motion: sf_anim::RootMotionMode::Progress, blend_in: 0.1, blend_out: 0.25, ..sf_anim_graph::SlotRequest::new(MontageClip::Bound(clip)) };
        self.body.instance.play_slot(&asset.binding(), slot, request).expect("it plays");
    }

    fn set(&mut self, slot: &str, at: f32) -> Shot {
        let slot = self.body.asset.graph.slot(slot).expect("a slot");
        self.body.instance.set_slot_progress(slot, at);
        self.step()
    }

    fn stop(&mut self, slot: &str) {
        let asset = self.body.asset.clone();
        self.body.instance.stop_slot(&asset.binding(), asset.graph.slot(slot).expect("a slot"), 0.25);
    }

    /// A point of a weapon in the right hand, `out` metres along its blade, in the body's space.
    fn blade(&self, shot: &Shot, out: f32) -> Vec3 {
        let bone = self.arms.animator.asset.skeleton.find("Weapon Bone").expect("a weapon's joint");
        shot.model[bone].transform_point3(Vec3::NEG_Z * out)
    }

    fn view_of(shot: &Shot, at: Vec3) -> Vec3 {
        let v = shot.look.rotation().inverse() * (at - shot.eye);
        let (k, half) = (Self::scale(shot.look), HALF_VIEW.tan());
        Vec3::new(v.x / -v.z * k / half / WIDE, v.y / -v.z * k / half, -v.z)
    }

    /// The arms' clip time.
    fn arms_time(&self) -> Option<(String, f32)> {
        let a = &self.arms.animator;
        let slot = a.asset.graph.slot(slots::UPPER)?;
        let Some(MontageClip::Bound(c)) = a.instance.montage_clip(slot) else { return None };
        Some((a.asset.clips[usize::from(*c)].name.clone(), a.instance.montage(slot)?.time))
    }
}

/// The clip seconds of an event on a clip of the body's slots.
fn key(sim: &Sim, clip: &str, event: &str) -> f32 {
    let asset = &sim.body.asset;
    let clip = &asset.clips[usize::from(asset.graph.slot_clip(clip).expect("a clip"))];
    clip.events.iter().find(|e| e.name == event).unwrap_or_else(|| panic!("{} has {event}", clip.name)).time
}

/// Every class, every section of a swing: at the tick of the body's hit key the arms' clip is on its own, and what strikes (the
/// blade, a fist) is in view, near the middle.
#[test]
fn every_class_strikes_in_view_on_the_hits_tick() {
    for (weapon, stance) in CLASSES {
        for section in ["chop", "slash", "thrust"] {
            let Some(mut sim) = Sim::holding(weapon, stance) else { return };
            let move_clip = format!("attack.sword_1h.{section}");
            let hit = key(&sim, &move_clip, "attack.hit");
            sim.play(slots::FULL, &move_clip);
            let mut t = 0.0;
            let mut shot = sim.set(slots::FULL, 0.0);
            while t < hit - 1e-4 {
                t = (t + DT).min(hit);
                shot = sim.set(slots::FULL, t.min(hit - 1e-3));
            }
            let (name, at) = sim.arms_time().expect("a clip of the arms");
            let own = sim.arms.animator.asset.clone();
            let clip = own.clips.iter().find(|c| c.name == name).unwrap();
            let own_hit = clip.events.iter().find(|e| e.name == "attack.hit").expect("a hit").time;
            assert!((at - own_hit).abs() <= DT, "{weapon:?} {section}: {name} at {at}, its hit {own_hit}");
            let points = if weapon.is_some() { vec![sim.blade(&shot, 0.8)] } else { vec![sim.at(&shot, "Bip01 L Hand"), sim.at(&shot, "Bip01 R Hand")] };
            let best = points.iter().map(|p| Sim::view_of(&shot, *p)).filter(|v| v.z > 0.1).min_by(|a, b| a.length().total_cmp(&b.length())).expect("ahead");
            println!("{} {section}: {best:.2}", weapon.unwrap_or("fists"));
            assert!(best.x.abs() < 0.5 && best.y.abs() < 1.0, "{weapon:?} {section}: {best}");
        }
    }
}

/// A draw: the weapon is taken at the same moment as the body's, and the hand comes into view with it before the draw ends and
/// is in view from a quarter of a second after it.
#[test]
fn a_draw_brings_the_hand_into_view() {
    for (weapon, stance) in CLASSES {
        let Some(mut sim) = Sim::holding(weapon, Stance::None) else { return };
        let (draw, taken) = ("WeaponOneHand@equip", key(&sim, "WeaponOneHand@equip", "equip.attach"));
        sim.play(slots::UPPER, draw);
        let (mut seen, mut own_taken) = (0, None);
        for i in 0..28u8 {
            let t = f32::from(i) * DT;
            if t >= taken {
                sim.stance = stance;
                own_taken = own_taken.or_else(|| sim.arms_time());
            }
            let shot = sim.set(slots::UPPER, t);
            let v = sim.on_screen(&shot, "Bip01 R Hand");
            seen = if v.z > 0.1 && v.x.abs() < 1.0 && v.y.abs() < 1.0 { seen + 1 } else { 0 };
        }
        let (name, at) = own_taken.expect("a clip of the arms");
        println!("{} {name}: hand in view for the last {seen} of 28 frames", weapon.unwrap_or("fists"));
        assert!(seen >= 2, "{weapon:?}: {seen}");
        sim.stop(slots::UPPER);
        sim.run(15);
        for shot in sim.run(30) {
            let v = sim.on_screen(&shot, "Bip01 R Finger1");
            assert!(v.z > 0.1 && v.x.abs() < 1.0 && v.y.abs() < 1.0, "{weapon:?} after the draw: {v}");
        }
        let own = sim.arms.animator.asset.clone();
        if let Some(e) = own.clips.iter().find(|c| c.name == name).unwrap().events.iter().find(|e| e.name == "equip.attach") {
            assert!((at - e.time).abs() <= 2.0 * DT, "{name}: {at}, its own {}", e.time);
        }
    }
}

/// A swing cut short, at its windup, its hit and after, by nothing, by a hit reaction (no entry: the body's pose) or by
/// another weapon in hand: no hand jumps, and the arms end as if it had never been.
#[test]
fn a_move_cut_short_blends_back() {
    for cut in [0.2, 0.46, 0.7] {
        let mut whole = 0.0f32;
        for by in ["the whole swing", "nothing", "react.medium.front", "another weapon"] {
            let Some(mut sim) = Sim::holding(Some("LongBladeOneHand"), Stance::OneHand) else { return };
            sim.play(slots::FULL, "attack.sword_1h.slash");
            let mut t = 0.0;
            let (mut shot, mut swing) = (sim.set(slots::FULL, 0.0), 0.0f32);
            let hands = |sim: &Sim, shot: &Shot| ["Bip01 L Hand", "Bip01 R Hand"].map(|j| sim.at(shot, j) - shot.eye);
            let mut last = hands(&sim, &shot);
            let mut step = |sim: &Sim, shot: &Shot| {
                let now = hands(sim, shot);
                let far = now[0].distance(last[0]).max(now[1].distance(last[1]));
                last = now;
                far
            };
            while t < cut {
                t += DT;
                shot = sim.set(slots::FULL, t);
                swing = swing.max(step(&sim, &shot));
            }
            match by {
                "nothing" => sim.stop(slots::FULL),
                "the whole swing" => {}
                "another weapon" => (sim.hands.weapon, sim.stance) = (Some("SpearTwoWide".to_owned()), Stance::TwoWide),
                other => sim.play(slots::FULL, other),
            }
            let mut most = 0.0f32;
            for i in 1..=45u8 {
                // A swing goes on to its hit and its follow-through.
                let hit = 0.8 - 1e-3;
                let goes_on = matches!(by, "another weapon" | "the whole swing");
                if goes_on && t < hit && t + DT >= hit {
                    sim.play(slots::FULL, "attack.sword_1h.slash.small");
                }
                t += DT;
                shot = match by {
                    "nothing" => sim.step(),
                    _ if goes_on => sim.set(slots::FULL, if t < hit { t } else { (t - hit).min(0.33) }),
                    _ => sim.set(slots::FULL, f32::from(i) * DT),
                };
                most = most.max(step(&sim, &shot));
            }
            println!("cut at {cut} by {by}: {most:.3} m in a frame at most (the swing itself {swing:.3})");
            whole = whole.max(if by == "the whole swing" { most } else { 0.0 });
            assert!(most < 0.13 || most < 1.25 * whole, "{cut} {by}: {most}, the whole swing {whole}");
            if by != "nothing" {
                sim.stop(slots::FULL);
            }
            let end = sim.run(90).pop().expect("a frame");
            assert!(sim.arms_time().is_none() && sim.arms.weight() > 0.999, "{by}: nothing is left playing");
            let Some(mut never) = Sim::holding(Some("LongBladeOneHand"), sim.stance) else { return };
            let calm = never.run(90).pop().expect("a frame");
            let off = (sim.at(&end, "Bip01 R Hand") - end.eye).distance(never.at(&calm, "Bip01 R Hand") - calm.eye);
            assert!(off < 0.05, "{by}: {off}");
        }
    }
}

/// A pairing under a made-up name, by the file alone; a guard is the shield's with one in hand, else the body's pose; and a lit
/// torch stays in the arms' own hand.
#[test]
fn a_pairing_is_an_entry_in_the_file() {
    let Some(mut sim) = Sim::holding(Some("MarksmanBow"), Stance::OneHand) else { return };
    let playing = |sim: &Sim| move_clip(&sim.file.motion.moves, &sim.body, &sim.arms.animator.asset, &sim.hands).map(|p| (p.clip, p.at));
    sim.play(slots::FULL, "use.drink");
    sim.set(slots::FULL, 0.3);
    assert_eq!(playing(&sim), None, "no entry");
    assert!(!plays_clips(&sim.file.motion, Some("loco"), false, &sim.body, false, false), "so the body's pose");
    let more = builtin_first_person().replacen("(body: \"*@equip\"", "(body: \"use.dr*\", clip: \"{set}@shoot\"), (body: \"*@equip\"", 1);
    sim.file = FirstPersonBody::parse(&more).expect("one more entry");
    assert_eq!(playing(&sim).map(|p| p.0).as_deref(), Some("BowAndArrow@shoot"));
    sim.play(slots::FULL, "guard.sword_1h.raise");
    sim.set(slots::FULL, 0.2);
    assert_eq!(playing(&sim), None, "no shield");
    sim.hands.off_hand = true;
    let (clip, at) = playing(&sim).expect("a shield");
    assert!(clip == "Shield@block" && (0.25..0.34).contains(&at), "{clip} {at}");
    let Some(mut torch) = Sim::holding(Some("LongBladeOneHand"), Stance::OneHand) else { return };
    let hand = |sim: &mut Sim| { let shot = sim.run(60).pop().expect("a frame"); sim.on_screen(&shot, "Bip01 L Hand") };
    let empty = hand(&mut torch);
    torch.body.set_float(gp::TORCH, 1.0);
    let lit = hand(&mut torch);
    println!("left hand: empty {empty:.2}, with a torch {lit:.2}");
    assert!(plays_clips(&torch.file.motion, Some("loco"), false, &torch.body, false, false) && lit.y > empty.y && lit.z > 0.1);
}

/// Every class, a draw and a put-away: the hand is in view for at least half of it, from about its first third on and back out
/// near its end, without a jump and with no arm cut open by the near plane.
#[test]
fn the_hand_is_in_view_for_most_of_a_draw_and_a_put_away() {
    const FRAMES: u8 = 28;
    let mut wrong = Vec::new();
    let near = EyeParams::from_values(Def::default_value).near_at(0.0);
    for (clip, event) in [("WeaponOneHand@equip", "equip.attach"), ("WeaponOneHand@unequip", "unequip.detach")] {
        for (weapon, stance) in CLASSES {
            let draws = event == "equip.attach";
            let Some(mut sim) = Sim::holding(weapon, if draws { Stance::None } else { stance }) else { return };
            let moment = key(&sim, clip, event);
            sim.play(slots::UPPER, clip);
            let (mut seen, mut armed, mut held, mut step, mut closest) = (Vec::new(), 0, 0, 0.0f32, f32::MAX);
            let mut last: Option<Vec3> = None;
            for i in 0..FRAMES {
                let t = f32::from(i) * DT;
                if t >= moment {
                    sim.stance = if draws { stance } else { Stance::None };
                }
                let shot = sim.set(slots::UPPER, t);
                let visible = |v: Vec3| v.z > 0.1 && v.x.abs() < 1.0 && v.y.abs() < 1.0;
                if visible(sim.on_screen(&shot, "Bip01 R Hand")) {
                    seen.push(i);
                }
                if (t >= moment) == draws {
                    held += 1;
                    armed += usize::from([0.1, 0.2, 0.4, 0.6].iter().any(|out| visible(Sim::view_of(&shot, sim.blade(&shot, *out)))));
                }
                let hand = sim.at(&shot, "Bip01 R Hand") - shot.eye;
                step = step.max(last.map_or(0.0, |l| l.distance(hand)));
                last = Some(hand);
                let high = near * HALF_VIEW.tan() / Sim::scale(shot.look);
                let to_view = |joint: &str| shot.look.rotation().inverse() * (sim.at(&shot, joint) - shot.eye);
                for (from, to, radius) in &sim.file.arms {
                    for k in 0..=16u8 {
                        let v = to_view(from).lerp(to_view(to), f32::from(k) / 16.0);
                        let off = Vec3::new((v.x.abs() - high * WIDE).max(0.0), (v.y.abs() - high).max(0.0), v.z + near).length() - radius;
                        closest = closest.min(off);
                    }
                }
            }
            let (first, end) = (seen.first().copied().unwrap_or(FRAMES), seen.last().copied().unwrap_or(0));
            println!("{clip} {}: hand in view {} of {FRAMES} (frames {first} to {end}), weapon {armed} of the {held} it is in hand; {step:.3} m in a frame at most, {closest:.3} off the near plane", weapon.unwrap_or("fists"), seen.len());
            let in_time = if draws { first <= 11 && end == FRAMES - 1 } else { first == 0 && end >= 16 };
            // The bow goes from the hip over the shoulder: its own clip moves the hand up to 0.23 m in a frame.
            let fast = if weapon == Some("MarksmanBow") { 0.15 } else { 0.13 };
            if seen.len() < usize::from(FRAMES) / 2 || !in_time || step >= fast || closest <= 0.0 {
                wrong.push(format!("{clip} {weapon:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}

/// The real body stands, walks, runs, sprints and stops, with nothing of the feel layers, for some values of `camera.fp.ahead_least_m`:
/// where the drawn head is ahead of the feet, where the eye rests, and how far a start and a stop take it.
#[test]
#[ignore = "measurement: the eye ahead of the feet per gait, and what a start and a stop move it"]
fn measure_the_eye_through_a_run_and_a_stop() {
    for stance in [Stance::None, Stance::OneHand, Stance::TwoWide] {
        for ahead_least in [0.0, 0.15, 0.2, 0.25, 0.3, 0.35] {
            let Some(mut sim) = Sim::new() else { return };
            sim.stance = stance;
            sim.values.ahead_least = ahead_least;
            print!("{} least {ahead_least:.2}:", stance.name());
            let mut before = sim.run(180).pop().expect("a frame").eye;
            for does in [Does::Walk, Does::Idle, Does::Run, Does::Idle, Does::Sprint, Does::Idle] {
                sim.does = does;
                let eyes: Vec<Vec3> = sim.run(240).iter().map(|s| s.eye).collect();
                let end = eyes[239];
                let steady = eyes[180..].iter().fold((f32::MAX, f32::MIN), |(l, h), e| (l.min(e.z), h.max(e.z)));
                print!(" {does:?} {:+.3} to {:.3} (sways {:.3});", end.z - before.z, end.z, steady.1 - steady.0);
                before = end;
            }
            println!();
        }
    }
}

/// `apart` in the file takes each hand outward to its own side, and only while the body strides.
#[test]
fn hands_go_apart_by_the_files_word() {
    let wide = |apart: f32| -> Option<f32> {
        let mut sim = Sim::new()?;
        sim.does = Does::Sprint;
        for s in &mut sim.file.motion.strides {
            s.apart = apart;
        }
        sim.run(60);
        let shots = sim.run(60);
        let frames = u16::try_from(shots.len()).ok()?;
        Some(shots.iter().map(|s| sim.at(s, "Bip01 L Hand").distance(sim.at(s, "Bip01 R Hand"))).sum::<f32>() / f32::from(frames))
    };
    let (Some(together), Some(apart)) = (wide(0.0), wide(10.0)) else { return };
    println!("hands {together:.3} m from each other, {apart:.3} with 10 degrees");
    assert!(apart > together + 0.05, "{together} {apart}");
}
