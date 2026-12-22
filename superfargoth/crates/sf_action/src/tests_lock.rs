//! Locked-on locomotion (combat.md "Lock-on and camera", C1c): the body faces the target at the
//! mover's own turn rates and the stick strafes; a sprint faces its run; unlocking frees the facing.
//! Below: the same body facing its view ([`Command::turn_with_view`], first-person-eye.md FE2).
//! The decisions run on the real kinematic mover over flat ground.

use std::f32::consts::{FRAC_PI_2, PI};

use glam::{Vec2, Vec3};
use sf_controller::{KinematicMover, Locomotion, LocomotionIntent, MoveInput, MoverParams, RootMotion, TerrainProbe, TurnRates, wrap_angle};
use sf_coords::WorldPos;

use super::*;

const DT: f32 = 1.0 / 60.0;
/// The capped turn rate the tests give the mover, rad/s (180 deg/s).
const TURN: f32 = PI;

struct FlatGround;

impl sf_controller::HeightSurface for FlatGround {
    fn height(&self, _p: WorldPos) -> Option<f32> {
        Some(0.0)
    }
    fn normal(&self, _p: WorldPos) -> Option<Vec3> {
        Some(Vec3::Y)
    }
    fn raycast(&self, origin: WorldPos, dir: Vec3, max: f32) -> Option<(f32, Vec3)> {
        let t = -WorldPos::ORIGIN.delta_f32(origin).y / dir.y;
        (dir.y.abs() > 1e-6 && (0.0..=max).contains(&t)).then_some((t, Vec3::Y))
    }
}

struct Sim {
    rules: RuleSet,
    slots: SlotTable,
    params: CharacterParams,
    mover_params: MoverParams,
    state: ActionState,
    loco: Locomotion,
    mover: KinematicMover,
    out: ActionOutput,
    tick: Tick,
    /// The lock target's world position (`None`: unlocked).
    target: Option<Vec3>,
    /// The commands turn the body with a view at this yaw (`None`: they don't, the view at 0).
    view: Option<f32>,
    /// They aim by it.
    aims: bool,
}

impl Sim {
    /// Standing at the origin facing +Z, locked on a target `target`.
    fn new(target: Option<Vec3>) -> Self {
        let slots = SlotTable::new().with("loco.move", SlotInfo::looping()).with("air.fall", SlotInfo::looping());
        let mut mover_params = MoverParams::default();
        mover_params.springs.turn = Some(TurnRates::uniform(TURN));
        let mut sim = Self {
            rules: RuleSet::from_ron(&BASE_RULES).expect("base rules load"),
            slots,
            params: CharacterParams::default(),
            mover_params,
            state: ActionState::new(RuleKey::of("loco")),
            loco: Locomotion::new(WorldPos::ORIGIN, 0.0),
            mover: KinematicMover::new(),
            out: ActionOutput::default(),
            tick: Tick(0),
            target,
            view: None,
            aims: false,
        };
        // Settle onto the ground with no intent.
        let probe = TerrainProbe(FlatGround);
        sim.mover.step(MoveInput { loco: &mut sim.loco, intent: LocomotionIntent::IDLE, params: &sim.mover_params, root: RootMotion::default() }, &probe, DT);
        sim
    }

    fn pos(&self) -> Vec3 {
        WorldPos::ORIGIN.delta_f32(self.loco.position)
    }

    fn yaw(&self) -> f32 {
        self.loco.motion.yaw
    }

    /// The bearing from the body to the target.
    fn bearing(&self) -> f32 {
        let d = self.target.expect("locked") - self.pos();
        d.x.atan2(d.z)
    }

    /// One tick: the action step, then the mover on its intent.
    fn run(&mut self, stick: Vec2, held: ClassSet) -> LocomotionIntent {
        self.tick = self.tick.next();
        let view = ViewDir { yaw: self.view.unwrap_or(0.0), pitch: 0.0 };
        let mut cmd = Command { tick: self.tick, stick, view, turn_with_view: self.view.is_some(), aim_view: self.aims, ..Command::default() };
        cmd.buttons.held = held;
        let v = self.loco.motion.velocity;
        let sense = Sense {
            grounded: self.loco.grounded.is_some(),
            planar_speed: Vec3::new(v.x, 0.0, v.z).length(),
            yaw: self.loco.motion.yaw,
            lock_target: self.target.map(|t| t - self.pos()),
            ..Sense::default()
        };
        let ctx = StepCtx { rules: &self.rules, slots: &self.slots, params: &self.params, source: CharacterId(7) };
        step(&ctx, &mut self.state, &cmd, &sense, &mut self.out);
        let probe = TerrainProbe(FlatGround);
        let intent = self.out.intent;
        self.mover.step(MoveInput { loco: &mut self.loco, intent, params: &self.mover_params, root: RootMotion::default() }, &probe, DT);
        intent
    }

    /// The camera-relative "right" stick of a camera framing the target.
    fn right_stick(&self) -> Vec2 {
        let b = self.bearing();
        Vec2::new(b.cos(), -b.sin())
    }
}

fn sprint() -> ClassSet {
    let mut held = ClassSet::EMPTY;
    held.insert(ActionClass::Sprint);
    held
}

#[test]
fn locked_sideways_stick_circles_the_target_while_facing_it() {
    let mut sim = Sim::new(Some(Vec3::new(0.0, 0.0, 4.0)));
    let start = sim.pos();
    for t in 0..90 {
        let stick = sim.right_stick();
        let intent = sim.run(stick, ClassSet::EMPTY);
        assert_eq!(intent.desired_facing.map(|f| wrap_angle(f - sim.bearing()).abs() < 0.1), Some(true), "tick {t}: {intent:?}");
        // Tangential: no push toward or away from the target, at the run's side speed.
        let to = (sim.target.unwrap() - sim.pos()).normalize();
        let v = intent.desired_velocity;
        assert!(v.dot(to).abs() < 0.05 * v.length(), "tick {t}: radial {v} toward {to}");
        assert!((v.length() - sim.params.gaits.run.side).abs() < 0.05, "tick {t}: speed {}", v.length());
        assert!(wrap_angle(sim.yaw() - sim.bearing()).abs() < 0.1, "tick {t}: yaw {} bearing {}", sim.yaw(), sim.bearing());
    }
    let moved = sim.pos() - start;
    assert!(moved.length() > 3.0, "the body circled: {moved}");
    let r = (sim.target.unwrap() - sim.pos()).length();
    assert!((3.5..5.5).contains(&r), "stayed around the target: radius {r}");
}

#[test]
fn locked_back_stick_walks_backwards_facing_the_target() {
    let mut sim = Sim::new(Some(Vec3::new(0.0, 0.0, 4.0)));
    let mut intent = LocomotionIntent::IDLE;
    for _ in 0..60 {
        intent = sim.run(Vec2::new(0.0, -1.0), ClassSet::EMPTY);
    }
    assert!(intent.desired_velocity.z < 0.0 && (intent.desired_velocity.length() - sim.params.gaits.run.back).abs() < 0.05, "{intent:?}");
    assert!(sim.pos().z < -1.0 && wrap_angle(sim.yaw()).abs() < 0.05, "backed off facing +Z: {} yaw {}", sim.pos(), sim.yaw());
}

#[test]
fn locked_facing_turns_at_the_mover_rate_never_snaps() {
    // Target straight behind: standing still, the body turns round at 180 deg/s.
    let mut sim = Sim::new(Some(Vec3::new(0.0, 0.0, -4.0)));
    let mut last = sim.yaw();
    for t in 1..=90 {
        let intent = sim.run(Vec2::ZERO, ClassSet::EMPTY);
        assert!(intent.desired_facing.is_some() && intent.desired_velocity == Vec3::ZERO, "{intent:?}");
        let turned = wrap_angle(sim.yaw() - last).abs();
        assert!(turned <= TURN * DT + 1e-4, "tick {t}: turned {turned} rad");
        last = sim.yaw();
        if t == 30 {
            assert!(wrap_angle(sim.yaw() - sim.bearing()).abs() > FRAC_PI_2 * 0.9, "half way round after 0.5 s: {}", sim.yaw());
        }
    }
    assert!(wrap_angle(sim.yaw() - sim.bearing()).abs() < 1e-3, "faces the target after 1.5 s: {}", sim.yaw());
}

#[test]
fn locked_sprint_faces_its_run_and_the_lock_returns_after() {
    let mut sim = Sim::new(Some(Vec3::new(0.0, 0.0, 4.0)));
    let mut intent = LocomotionIntent::IDLE;
    for _ in 0..60 {
        intent = sim.run(Vec2::new(1.0, 0.0), sprint());
    }
    assert_eq!(sim.state.mode.mode, Mode::FreeRun);
    assert!(intent.desired_facing.is_none(), "sprint drops the lock facing: {intent:?}");
    assert!(wrap_angle(sim.yaw() - FRAC_PI_2).abs() < 0.05, "faces the run (+X): {}", sim.yaw());
    // Sprint released, stick still held: back to strafing, turning back to the target.
    for _ in 0..60 {
        intent = sim.run(Vec2::new(1.0, 0.0), ClassSet::EMPTY);
    }
    assert_eq!(intent.desired_facing.map(|f| wrap_angle(f - sim.bearing()).abs() < 0.02), Some(true), "{intent:?}");
    assert!(wrap_angle(sim.yaw() - sim.bearing()).abs() < 0.1, "faces the target again: {} vs {}", sim.yaw(), sim.bearing());
}

#[test]
fn unlocking_restores_free_facing() {
    let mut sim = Sim::new(Some(Vec3::new(0.0, 0.0, 4.0)));
    for _ in 0..20 {
        sim.run(Vec2::new(1.0, 0.0), ClassSet::EMPTY);
    }
    assert!(wrap_angle(sim.yaw() - sim.bearing()).abs() < 0.1);
    sim.target = None;
    let mut intent = LocomotionIntent::IDLE;
    for _ in 0..60 {
        intent = sim.run(Vec2::new(1.0, 0.0), ClassSet::EMPTY);
    }
    assert!(intent.desired_facing.is_none(), "{intent:?}");
    assert!(wrap_angle(sim.yaw() - FRAC_PI_2).abs() < 0.05, "faces the stick (+X) again: {}", sim.yaw());
    assert!((intent.desired_velocity.length() - sim.params.gaits.run.forward).abs() < 0.05, "forward speed: {intent:?}");
}

#[test]
fn lock_side_classifies_the_stick_against_the_target() {
    // Target ahead along +Z: right of a +Z facing is -X (Side::of's convention).
    let ahead = Vec2::new(0.0, 5.0);
    assert_eq!(StickSide::of(ahead, Vec2::new(0.0, 1.0)), Some(StickSide::Front));
    assert_eq!(StickSide::of(ahead, Vec2::new(0.0, -1.0)), Some(StickSide::Back));
    assert_eq!(StickSide::of(ahead, Vec2::new(1.0, 0.0)), Some(StickSide::Left));
    assert_eq!(StickSide::of(ahead, Vec2::new(-1.0, 0.2)), Some(StickSide::Right));
    // Relative to the target, not the world: target to the +X side, stick +Z is its right.
    assert_eq!(StickSide::of(Vec2::new(3.0, 0.0), Vec2::new(0.0, 1.0)), Some(StickSide::Right));
    assert_eq!(StickSide::of(ahead, Vec2::ZERO), None);
}

// --- The body faces the view (first-person-eye.md FE2) ---

/// Standing at the origin facing +Z, the view at `yaw` degrees turning the body.
fn looking(yaw: f32) -> Sim {
    let mut sim = Sim::new(None);
    sim.view = Some(yaw.to_radians());
    sim
}

/// The stick along the world yaw `deg`.
fn stick_at(deg: f32) -> Vec2 {
    let (s, c) = deg.to_radians().sin_cos();
    Vec2::new(s, c)
}

#[test]
fn the_view_faces_a_walking_body_and_the_stick_strafes() {
    let mut sim = looking(0.0);
    for t in 0..60 {
        let intent = sim.run(stick_at(90.0), ClassSet::EMPTY);
        assert_eq!(intent.desired_facing, Some(0.0), "tick {t}");
        assert!((intent.desired_velocity.length() - sim.params.gaits.run.side).abs() < 1e-3, "tick {t}: {intent:?}");
    }
    assert!(sim.pos().x > 2.0 && wrap_angle(sim.yaw()).abs() < 1e-3, "strafed along +X facing +Z: {} yaw {}", sim.pos(), sim.yaw());
    // Stick released: the braking body keeps the view until it stands.
    let intent = sim.run(Vec2::ZERO, ClassSet::EMPTY);
    assert!(intent.desired_facing == Some(0.0) && intent.desired_velocity == Vec3::ZERO, "{intent:?}");
}

#[test]
fn without_the_bit_the_body_faces_its_travel_wherever_the_view_is() {
    // The stick sideways, then let go, then a sprint: each tick as a command with no view at all.
    let run = |view_yaw: f32| {
        let mut sim = Sim::new(None);
        let mut intents = Vec::new();
        for t in 0..120u32 {
            let stick = if (40..60).contains(&t) { Vec2::ZERO } else { stick_at(90.0) };
            sim.tick = sim.tick.next();
            let mut cmd = Command { tick: sim.tick, stick, view: ViewDir { yaw: view_yaw, pitch: 0.0 }, ..Command::default() };
            cmd.buttons.held = if t >= 60 { sprint() } else { ClassSet::EMPTY };
            let sense = Sense { grounded: true, yaw: sim.loco.motion.yaw, ..Sense::default() };
            let ctx = StepCtx { rules: &sim.rules, slots: &sim.slots, params: &sim.params, source: CharacterId(7) };
            step(&ctx, &mut sim.state, &cmd, &sense, &mut sim.out);
            intents.push(sim.out.intent);
        }
        intents
    };
    let today = run(0.0);
    assert!(today.iter().all(|i| i.desired_facing.is_none()));
    assert_eq!(run(2.5), today);
}

#[test]
fn a_sprint_inside_the_cone_faces_its_run_and_outside_it_the_view() {
    let cone = CharacterParams::default().view_sprint_cone.to_degrees();
    let facing = |stick_deg: f32| {
        let mut sim = looking(0.0);
        let mut intent = LocomotionIntent::IDLE;
        for _ in 0..60 {
            intent = sim.run(stick_at(stick_deg), sprint());
        }
        assert_eq!(sim.state.mode.mode, Mode::FreeRun);
        (intent.desired_facing, sim.yaw())
    };
    let (inside, yaw) = facing(cone - 1.0);
    assert!(inside.is_none() && wrap_angle(yaw - (cone - 1.0).to_radians()).abs() < 0.05, "into its run: {inside:?}, yaw {yaw}");
    let (outside, yaw) = facing(cone + 1.0);
    assert!(outside == Some(0.0) && wrap_angle(yaw).abs() < 0.05, "facing the view: {outside:?}, yaw {yaw}");
    // The other side of the view, and across the +-180 seam, the same.
    assert!(facing(-(cone - 1.0)).0.is_none() && facing(-(cone + 1.0)).0.is_some());
}

#[test]
fn standing_the_feet_stay_planted_up_to_the_limit() {
    let limit = CharacterParams::default().view_turn_limit.to_degrees();
    let mut sim = looking(limit - 1.0);
    for t in 0..60 {
        let intent = sim.run(Vec2::ZERO, ClassSet::EMPTY);
        assert!(intent.desired_facing.is_none(), "tick {t}: {intent:?}");
    }
    assert!(sim.yaw().abs() < 1e-4, "the body did not turn: {}", sim.yaw());
}

#[test]
fn a_turn_begun_past_the_limit_ends_on_the_view() {
    let limit = CharacterParams::default().view_turn_limit.to_degrees();
    for deg in [limit + 1.0, -(limit + 1.0), 170.0] {
        let mut sim = looking(deg);
        for _ in 0..90 {
            sim.run(Vec2::ZERO, ClassSet::EMPTY);
        }
        assert!(wrap_angle(sim.yaw() - deg.to_radians()).abs() < 1e-3, "view {deg}: the body ended at {}", sim.yaw().to_degrees());
    }
}

#[test]
fn the_same_view_commands_give_the_same_ticks() {
    let run = || {
        let mut sim = looking(0.0);
        let mut ticks = Vec::new();
        for t in 0..240u16 {
            let a = f32::from(t) * 0.03;
            sim.view = Some(wrap_angle(a));
            let stick = if t % 80 < 50 { stick_at(a.to_degrees() + 70.0) } else { Vec2::ZERO };
            let held = if t % 160 > 100 { sprint() } else { ClassSet::EMPTY };
            let intent = sim.run(stick, held);
            ticks.push((intent, sim.state.clone(), sim.loco.motion));
        }
        ticks
    };
    assert!(run() == run(), "bit-identical");
}

/// Aiming by the view ([`Command::aim_view`]): the body faces it standing and well inside the feet's limit, over a held lock,
/// and sprinting off to the side; let go, the lock turns it again.
#[test]
fn aiming_faces_the_view_over_the_feet_the_lock_and_a_sprint() {
    let mut sim = Sim::new(Some(Vec3::new(0.0, 0.0, 4.0)));
    sim.view = Some(0.3);
    sim.aims = true;
    for (stick, held) in [(Vec2::ZERO, ClassSet::EMPTY), (stick_at(90.0), ClassSet::EMPTY), (stick_at(90.0), sprint())] {
        for _ in 0..60 {
            sim.run(stick, held);
        }
        assert!(wrap_angle(sim.yaw() - 0.3).abs() < 1e-3, "{stick}: {}", sim.yaw());
    }
    sim.aims = false;
    for _ in 0..90 {
        sim.run(Vec2::ZERO, ClassSet::EMPTY);
    }
    assert!(wrap_angle(sim.yaw() - sim.bearing()).abs() < 1e-3, "{}", sim.yaw());
}
