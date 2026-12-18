//! The first-person eye on a real ride: the game's player, rules, fixed ticks and camera rig, the last bake's body (skipped
//! without one), at an uneven frame rate round 130 fps. What the view does besides travelling must be one even motion.

use std::time::Duration;

use bevy_camera::{PerspectiveProjection, Projection};
use bevy_time::TimeUpdateStrategy;
use mw_graphs::first_person::builtin_first_person;
use sf_anim_bevy::{AnimLod, AnimTier, Animator, SfAnimPlugin};
use sf_camera::ViewChoice;
use sf_camera_bevy::{EyeAnchor, EyeBody, PlayerCamera, SfCameraPlugin};
use sf_console_bevy::sf_tunables_bevy::{Tunables, TunablesPlugin, Value};
use sf_level::Level;

use super::*;
use crate::avatar::PlayerFeed;
use crate::tests::{Statics, action, app_on, hold_key, mock, root};

/// An open floor, and what `objects` puts on it.
pub(crate) fn floor(objects: &str) -> Level {
    Level::parse(&format!(
        "(name: \"ride\", description: \"a floor\", cameras: [(name: \"start\", eye: (0.0, 2.0, 8.0), target: (0.0, 1.0, 0.0))], spawns: [(name: \"start\", at: (0.0, 0.0, 0.0))], objects: [(name: \"floor\", shape: Ground(size: (400.0, 400.0)), at: (0.0, 0.0, 0.0)), {objects}])"
    ))
    .expect("the floor parses")
}

/// The player in first person on their drawn body.
pub(crate) struct Ride {
    pub app: App,
    pub player: Entity,
    pub cam: Entity,
    pub animator: Entity,
    frame: u16,
    at: f32,
    yaw: f32,
}

/// A frame of it, metres and radians.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Seen {
    pub t: f32,
    pub root: Vec3,
    /// The eye from the root in the look's own frame: to the right, up, ahead.
    pub eye: Vec3,
    /// The same in world axes.
    pub eye_at: Vec3,
    pub yaw: f32,
    /// These eyes leave their own body out.
    pub in_body: bool,
    /// From the eye to its own drawn chest, metres.
    pub clear: f32,
    /// The near plane, and half its height and width, metres.
    pub near: Vec3,
    /// Over the look's own.
    pub pitch: f32,
    pub roll: f32,
    /// The drawn stride: phase, and the planted foot.
    pub stride: Option<(f32, f32)>,
}

impl Ride {
    pub fn new(level: &Level, set: &[(&str, f64)]) -> Option<Self> {
        let asset = mw_testkit::last_humanoid()?;
        let (mut app, player) = app_on(level, 130, &mw_controls_bevy::keymap(), |app| {
            app.add_plugins((TunablesPlugin, SfAnimPlugin, AssetPlugin::default(), SfCameraPlugin::<Statics>::default()));
            mw_walkers_bevy::walkers::add_body_tunables(app);
            app.init_resource::<combat::PlayerView>();
            app.add_systems(RunFixedMainLoop, combat::face_view.in_set(ActionSystems::Gather));
            app.add_systems(PostUpdate, avatar::feed::<Statics>.in_set(sf_anim_bevy::AnimSystems::Probe));
            fp_eye::add(app, &builtin_first_person());
            fp_feel::add(app);
        });
        let mut t = app.world_mut().resource_mut::<Tunables>();
        for (name, v) in set {
            let id = t.0.id(name).unwrap_or_else(|| panic!("{name} is registered"));
            t.0.set(id, Value::Float(*v)).expect("a number");
        }
        let animator = app.world_mut().spawn((Animator::new(asset), AnimLod::forced(AnimTier::A0), Transform::default(), ChildOf(player))).id();
        let mut feed = PlayerFeed::default();
        feed.animator = Some(animator);
        app.world_mut().entity_mut(player).insert((PlayerBody, feed, EyeAnchor::default(), EyeBody::default()));
        let cam = app.world_mut().spawn((PlayerCamera::new(player), Transform::default(), Projection::Perspective(PerspectiveProjection { fov: 75f32.to_radians(), aspect_ratio: 16.0 / 9.0, ..Default::default() }))).id();
        app.world_mut().get_mut::<PlayerCamera>(cam).expect("the camera").set_view(ViewChoice::FirstPerson);
        let mut ride = Self { app, player, cam, animator, frame: 0, at: 0.0, yaw: 0.0 };
        ride.go(Vec2::ZERO, false, 0.5);
        Some(ride)
    }

    pub fn look(&mut self, yaw: f32, pitch_deg: f32) {
        self.yaw = yaw;
        self.app.world_mut().get_mut::<PlayerCamera>(self.cam).expect("the camera").set_look(Look::new(yaw, pitch_deg.to_radians()));
    }

    /// `secs` with the stick (x right, y along the look) held.
    pub fn go(&mut self, stick: Vec2, sprint: bool, secs: f32) -> Vec<Seen> {
        self.turn(stick, sprint, secs, 0.0)
    }

    /// The same, the look turning by `rate` rad/s.
    pub fn turn(&mut self, stick: Vec2, sprint: bool, secs: f32, rate: f32) -> Vec<Seen> {
        let pad = action(&mut self.app, PlayerAction::Stick);
        hold_key(&mut self.app, KeyCode::ShiftLeft, sprint);
        let until = self.at + secs;
        let mut seen = Vec::new();
        while self.at < until {
            // 5.9 to 9.5 ms, no pattern that beats with the ticks.
            self.frame += 1;
            let dt = 0.0077 + 0.0018 * ((f32::from(self.frame) * 2.399).sin());
            self.at += dt;
            if rate != 0.0 {
                let yaw = self.yaw + rate * dt;
                self.look(yaw, 0.0);
            }
            self.app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(dt)));
            mock(&mut self.app, pad, stick);
            self.app.update();
            seen.push(self.seen());
        }
        seen
    }

    /// The drawn chest, from the root.
    pub fn chest(&self) -> Vec<sf_camera::BodyPart> {
        self.app.world().get::<EyeBody>(self.player).expect("a drawn body").parts.iter().take(2).copied().collect()
    }

    pub fn seen(&self) -> Seen {
        let w = self.app.world();
        let root = root(&self.app, self.player);
        let pose = *w.get::<PlayerCamera>(self.cam).and_then(PlayerCamera::pose).expect("a pose");
        let (_, pitch, roll) = (pose.look.rotation().inverse() * pose.rotation).to_euler(EulerRot::YXZ);
        let a = w.get::<Animator>(self.animator).expect("the body");
        let stride = fp_feel::drawn_stride(a).map(|s| (s.phase, s.side));
        let eye_at = WorldPos::ORIGIN.delta_f32(pose.eye) - root;
        let (yaw, right) = (pose.look.yaw, pose.look.right());
        let eye = Vec3::new(eye_at.dot(right), eye_at.y, eye_at.dot(Vec3::new(yaw.sin(), 0.0, yaw.cos())));
        let clear = self.chest().iter().map(|part| part.distance(eye_at)).fold(f32::MAX, f32::min);
        let Some(Projection::Perspective(p)) = w.get::<Projection>(self.cam) else { panic!("a projection") };
        let high = p.near * (p.fov * 0.5).tan();
        Seen { t: self.at, root, clear, eye, eye_at, yaw, in_body: pose.in_body, near: Vec3::new(p.near, high, high * p.aspect_ratio), pitch, roll, stride }
    }
}

/// What a curve does between frames: its range, and the change of its rate per second (an even sway of
/// size a and rate w peaks at a w^2; a corner shows as a spike whose size follows the frame rate).
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Shape {
    pub range: f32,
    /// Most change of rate from a frame to the next.
    pub kink: f32,
    /// Most and mean square change of rate, per second.
    pub peak: f32,
    pub rms: f32,
}

pub(crate) fn shape(seen: &[Seen], of: impl Fn(&Seen) -> f32) -> Shape {
    let rates: Vec<(f32, f32)> = seen.windows(2).map(|w| (f32::midpoint(w[0].t, w[1].t), (of(&w[1]) - of(&w[0])) / (w[1].t - w[0].t))).collect();
    let turns: Vec<(f32, f32)> = rates.windows(2).map(|w| (w[1].1 - w[0].1, (w[1].1 - w[0].1) / (w[1].0 - w[0].0))).collect();
    let (low, high) = seen.iter().map(of).fold((f32::MAX, f32::MIN), |(l, h), v| (l.min(v), h.max(v)));
    #[allow(clippy::cast_precision_loss)]
    let rms = (turns.iter().map(|t| t.1 * t.1).sum::<f32>() / turns.len().max(1) as f32).sqrt();
    Shape { range: high - low, kink: turns.iter().map(|t| t.0.abs()).fold(0.0, f32::max), peak: turns.iter().map(|t| t.1.abs()).fold(0.0, f32::max), rms }
}

const GAITS: [(&str, f32, bool); 3] = [("walk", 0.4, false), ("run", 1.0, false), ("sprint", 1.0, true)];

/// Most the step's own curve changes the height's speed from a frame to the next, m/s: half a lift, at its beat, over the longest frame.
fn curve(lift: f32, steps_per_s: f32) -> f32 {
    let beat = std::f32::consts::TAU * steps_per_s;
    0.5 * lift * beat * beat * 0.0095
}

/// Every change of pace and a few turns, from standing to standing: what it is, and what was seen.
fn changes(ride: &mut Ride) -> Vec<(&'static str, Vec<Seen>)> {
    let on = Vec2::Y;
    vec![
        ("start walking", ride.go(on * 0.4, false, 1.5)),
        ("walk to run", ride.go(on, false, 1.5)),
        ("run to sprint", ride.go(on, true, 1.5)),
        ("sprint to run", ride.go(on, false, 1.5)),
        ("run, turning", ride.turn(on, false, 1.5, 2.0)),
        ("turn back", ride.turn(on, false, 1.5, -3.0)),
        ("run to strafe", ride.go(Vec2::X, false, 1.5)),
        ("strafe to run", ride.go(on, false, 1.5)),
        ("run to walk", ride.go(on * 0.4, false, 1.5)),
        ("stop walking", ride.go(Vec2::ZERO, false, 1.2)),
        ("start running", ride.go(on, false, 1.5)),
        ("stop running", ride.go(Vec2::ZERO, false, 1.2)),
        ("start sprint", ride.go(on, true, 2.0)),
        ("stop sprint", ride.go(Vec2::ZERO, false, 1.2)),
        ("turn in place", ride.turn(Vec2::ZERO, false, 1.5, 2.5)),
    ]
}

#[test]
#[ignore = "measurement: the eye's path per gait and through every change of pace, at strength 1 and 2"]
fn measure_the_ride() {
    let cm = 100.0;
    for strength in [1.0, 2.0] {
        let set = [("camera.fp.feel.strength", strength)];
        let line = |seen: &[Seen]| {
            let p = |unit: f32, s: Shape| format!("{:5.1} {:6.2} {:4.1}", s.range * unit, s.kink * unit, s.peak / s.rms.max(1e-9));
            format!("chest {:.2} | up {} | side {} | ahead {} | pitch {} | roll {}", seen.iter().map(|s| s.clear).fold(f32::MAX, f32::min), p(cm, shape(seen, |s| s.eye.y)), p(cm, shape(seen, |s| s.eye.x)), p(cm, shape(seen, |s| s.eye.z)), p(1.0, shape(seen, |s| s.pitch.to_degrees())), p(1.0, shape(seen, |s| s.roll.to_degrees())))
        };
        println!("== strength {strength}; each: range, kink per s, peak/rms (an even sway: 1.4)");
        for (gait, stick, sprint) in GAITS {
            let Some(mut ride) = Ride::new(&floor(""), &set) else { return };
            ride.go(Vec2::Y * stick, sprint, 2.5);
            let seen = ride.go(Vec2::Y * stick, sprint, 4.0);
            println!("{gait:14} {}", line(&seen));
        }
        let Some(mut ride) = Ride::new(&floor(""), &set) else { return };
        for (name, seen) in changes(&mut ride) {
            println!("{name:14} {}", line(&seen));
        }
    }
}

/// The owner's "uneven" camera: whatever the body does, the view does no more than the step's own curve in one frame.
#[test]
fn the_view_rides_one_even_curve_through_every_change_of_pace() {
    for strength in [1.0f32, 2.0] {
        let Some(mut ride) = Ride::new(&floor(""), &[("camera.fp.feel.strength", f64::from(strength))]) else { return };
        // The sprint's: the fastest beat and the highest lift there is.
        let most = curve(0.028 * 7.0 / 5.6 * strength, 4.5);
        for (name, seen) in changes(&mut ride) {
            for (axis, of) in [("up", (|s: &Seen| s.eye.y) as fn(&Seen) -> f32), ("side", |s| s.eye.x), ("ahead", |s| s.eye.z)] {
                let kink = shape(&seen, of).kink;
                // A body that leans into a run takes the eye along, or its chest would come into view.
                let most = if axis == "ahead" { most.max(0.17) } else { most };
                assert!(kink <= most * 1.25, "strength {strength}, {name}, {axis}: {kink} m/s in one frame, the curve itself {most}");
            }
            let clear = seen.iter().map(|s| s.clear).fold(f32::MAX, f32::min);
            assert!(clear > 0.0, "strength {strength}, {name}: the eye is in its own chest, {clear}");
        }
    }
}

#[test]
fn the_view_is_lowest_on_the_footsteps_on_average() {
    for (gait, stick, sprint) in GAITS {
        let Some(mut ride) = Ride::new(&floor(""), &[]) else { return };
        ride.go(Vec2::Y * stick, sprint, 3.0);
        let seen = ride.go(Vec2::Y * stick, sprint, 5.5);
        let plants: Vec<f32> = seen.windows(2).filter(|w| matches!((w[0].stride, w[1].stride), (Some(a), Some(b)) if a.1.to_bits() != b.1.to_bits())).map(|w| w[1].t).collect();
        let lows: Vec<f32> = seen.windows(3).filter(|w| w[1].eye.y < w[0].eye.y && w[1].eye.y <= w[2].eye.y).map(|w| w[1].t).collect();
        let step = (plants[plants.len() - 1] - plants[0]) / f32::from(u16::try_from(plants.len() - 1).expect("a few"));
        let off: Vec<f32> = plants[1..plants.len() - 1].iter().map(|t| lows.iter().map(|l| (l - t) / step).min_by(|a, b| a.abs().total_cmp(&b.abs())).expect("a low")).collect();
        // Both feet count the same.
        let off = &off[..off.len() / 2 * 2];
        let mean = off.iter().sum::<f32>() / f32::from(u16::try_from(off.len()).expect("a few"));
        println!("{gait}: {} plants, {} lows, off by {mean:.3} of a step", plants.len(), lows.len());
        assert!(lows.len().abs_diff(plants.len()) <= 1, "{gait}: one low per step");
        assert!(mean.abs() < 0.08, "{gait}: {mean}");
    }
}

/// Corners of the near plane, from the root.
fn corners(s: &Seen) -> [Vec3; 4] {
    let (ahead, right) = (Vec3::new(s.yaw.sin(), 0.0, s.yaw.cos()), Vec3::new(s.yaw.cos(), 0.0, -s.yaw.sin()));
    [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)].map(|(x, y)| s.eye_at + ahead * s.near.x + right * x * s.near.z + Vec3::Y * y * s.near.y)
}

/// Into a wall every way the owner can: these eyes never see their own chest before them, nor through the wall.
#[test]
fn against_a_wall_the_view_is_never_behind_its_own_chest() {
    // The wall's face at 4 m ahead.
    let wall = floor("(name: \"wall\", shape: Box(size: (60.0, 4.0, 0.4)), at: (0.0, 0.0, 4.2))");
    let eighth = std::f32::consts::FRAC_PI_4;
    for (name, yaw, stick, sprint) in [
        ("running", 0.0, Vec2::Y, false),
        ("sprinting", 0.0, Vec2::Y, true),
        ("walking", 0.0, Vec2::Y * 0.4, false),
        ("at 45 degrees", eighth, Vec2::Y, false),
        ("sprinting at 45", eighth, Vec2::Y, true),
        ("backing", 4.0 * eighth, Vec2::NEG_Y, false),
        ("sideways", 2.0 * eighth, Vec2::X, false),
    ] {
        let Some(mut ride) = Ride::new(&wall, &[]) else { return };
        ride.look(yaw, 0.0);
        ride.go(Vec2::ZERO, false, 0.5);
        let (mut hidden, mut behind, mut gap, mut closest) = (0, f32::MIN, f32::MAX, f32::MAX);
        let frames = if stick.length() < 0.5 { 650 } else { 390 };
        for _ in 0..frames {
            let seen = ride.go(stick, sprint, 0.001);
            let s = seen.last().expect("a frame");
            let ahead = Vec3::new(s.yaw.sin(), 0.0, s.yaw.cos());
            if s.in_body {
                hidden += 1;
            } else {
                behind = ride.chest().iter().flat_map(|p| [p.a, p.b]).map(|p| (p - s.eye_at).dot(ahead)).fold(behind, f32::max);
            }
            for c in corners(s) {
                gap = gap.min(4.0 - (s.root + c).z);
            }
            closest = closest.min(s.near.x);
        }
        println!("{name}: chest at most {behind:.2} m ahead of the eye while drawn, left out for {hidden} frames; near plane {closest:.3} m, its corners {gap:.3} m off the wall");
        assert!(behind < 0.0, "{name}: the chest is before the eye, {behind}");
        assert!(gap > 0.0, "{name}: the near plane is in the wall, {gap}");
        if name == "backing" {
            assert!(hidden == 0 && closest > 0.09, "nothing to hide");
        }
    }
}

/// Sneaking under a beam that leaves room for a low body only.
#[test]
fn a_low_eye_stays_under_a_beam() {
    let beam = floor("(name: \"beam\", shape: Box(size: (20.0, 1.0, 1.0)), at: (0.0, 1.3, 3.0)), (name: \"end\", shape: Box(size: (20.0, 4.0, 0.4)), at: (0.0, 0.0, 3.7))");
    for pitch in [0.0, -60.0] {
        let Some(mut ride) = Ride::new(&beam, &[]) else { return };
        hold_key(&mut ride.app, KeyCode::ControlLeft, true);
        ride.look(0.0, pitch);
        ride.go(Vec2::ZERO, false, 0.8);
        let (mut under, mut high) = (0, f32::MIN);
        for s in ride.go(Vec2::Y, false, 5.0) {
            let at = s.root + s.eye_at;
            if (2.5..3.5).contains(&at.z) {
                under += 1;
                high = high.max(at.y);
            }
        }
        println!("pitch {pitch}: {under} frames under it, eye at most {high:.2} m up");
        assert!(under > 100 && high < 1.3 - 0.05, "{pitch}: {under} {high}");
    }
}
