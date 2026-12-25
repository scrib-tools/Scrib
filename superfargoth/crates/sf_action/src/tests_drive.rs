//! Free-run moves (parkour.md) on a flat course with a wall and a beam: a small body stands in for the mover.

use glam::{Vec2, Vec3};

use super::*;

const DT: f32 = 1.0 / 60.0;
const G: f32 = 9.81;

fn rules(freerun: bool) -> RuleSet {
    let mut b = RuleSetBuilder::new();
    b.add_ron(&Origin::Framework, &BASE_RULES);
    if freerun {
        b.add_ron(&Origin::Framework, &FREERUN_RULES);
    }
    b.build().expect("rules load")
}

struct Sim {
    rules: RuleSet,
    slots: SlotTable,
    params: CharacterParams,
    state: ActionState,
    out: ActionOutput,
    tick: Tick,
    pos: Vec3,
    v: Vec3,
    grounded: bool,
    /// A wall at the right hand (x < 0 side) for z in this range.
    wall: Option<(f32, f32)>,
    /// A beam too low to stand under, for z in this range.
    beam: Option<(f32, f32)>,
    seen: Vec<String>,
}

impl Sim {
    fn new(enabled: bool) -> Self {
        let slots = SlotTable::new()
            .with("loco.move", SlotInfo::looping())
            .with("air.fall", SlotInfo::looping())
            .with("air.jump", SlotInfo::once(0.3))
            .with("air.land.normal", SlotInfo::once(0.25))
            .with("air.land.hard", SlotInfo::once(0.5));
        let mut params = CharacterParams::default();
        params.freerun.enabled = enabled;
        Self {
            rules: rules(true),
            slots,
            params,
            state: ActionState::new(RuleKey::of("loco")),
            out: ActionOutput::default(),
            tick: Tick(0),
            pos: Vec3::ZERO,
            v: Vec3::ZERO,
            grounded: true,
            wall: None,
            beam: None,
            seen: Vec::new(),
        }
    }

    fn run(&mut self, mut cmd: Command) {
        self.tick = self.tick.next();
        cmd.tick = self.tick;
        let at = |r: Option<(f32, f32)>, z: f32| r.is_some_and(|(a, b)| (a..b).contains(&z));
        let sense = Sense {
            grounded: self.grounded,
            vertical_speed: self.v.y,
            planar_speed: Vec2::new(self.v.x, self.v.z).length(),
            wall: (at(self.wall, self.pos.z) && self.pos.x < 0.5 && !self.grounded).then_some(WallSense { normal: Vec3::X, distance: self.pos.x + 0.65 }),
            low_ceiling: at(self.beam, self.pos.z),
            ..Sense::default()
        };
        let ctx = StepCtx { rules: &self.rules, slots: &self.slots, params: &self.params, source: CharacterId(1) };
        step(&ctx, &mut self.state, &cmd, &sense, &mut self.out);
        let want = self.out.intent.desired_velocity;
        self.v = Vec3::new(want.x, self.v.y - if self.grounded { 0.0 } else { G * DT }, want.z);
        if let Some(l) = self.out.launch {
            (self.v.y, self.grounded) = (l, false);
        }
        if let Some(r) = self.out.rise {
            self.v.y = r;
        }
        self.pos += self.v * DT;
        self.pos.x = if self.wall.is_some() { self.pos.x.max(0.0) } else { self.pos.x };
        if self.pos.y <= 0.0 && self.v.y <= 0.0 {
            (self.pos.y, self.v.y, self.grounded) = (0.0, 0.0, true);
        }
        let id = self.rules.get(self.out.rule).map_or("?", |r| r.id()).to_string();
        if self.seen.last() != Some(&id) {
            self.seen.push(id);
        }
    }

    fn sprint(&mut self, ticks: usize) {
        for _ in 0..ticks {
            self.run(ahead());
        }
    }

    fn until_ground(&mut self) {
        for _ in 0..600 {
            self.run(ahead());
            if self.grounded {
                return;
            }
        }
        panic!("never landed: {:?}", self.seen);
    }

    fn rule(&self) -> &str {
        self.rules.get(self.out.rule).map_or("?", |r| r.id())
    }
}

fn holding(stick: Vec2, held: &[ActionClass], pressed: &[ActionClass]) -> Command {
    let mut c = Command { stick, ..Command::default() };
    c.buttons.held = ClassSet::of(held);
    c.buttons.pressed = ClassSet::of(pressed);
    c
}

fn ahead() -> Command {
    holding(Vec2::Y, &[ActionClass::Sprint], &[])
}

fn jump() -> Command {
    holding(Vec2::Y, &[ActionClass::Sprint, ActionClass::Jump], &[ActionClass::Jump])
}

fn crouch() -> Command {
    holding(Vec2::Y, &[ActionClass::Sprint, ActionClass::Sneak], &[ActionClass::Sneak])
}

/// A run with every kind of input: what a switched-off free run must not change.
fn script(i: usize) -> Command {
    match i {
        60 | 200 => jump(),
        90..=95 | 230..=260 => crouch(),
        300..=330 => holding(Vec2::X, &[], &[]),
        _ => ahead(),
    }
}

#[test]
fn switched_off_every_tick_is_as_without_the_rules() {
    let (mut with, mut without) = (Sim::new(false), Sim::new(false));
    without.rules = rules(false);
    (with.wall, without.wall) = (Some((0.0, 100.0)), Some((0.0, 100.0)));
    for i in 0..400 {
        with.run(script(i));
        without.run(script(i));
        assert_eq!(with.out, without.out, "tick {i}");
    }
}

#[test]
fn a_straight_sprint_grows_faster_and_a_turn_costs_it() {
    let mut s = Sim::new(true);
    s.sprint(10);
    let early = s.v.z;
    s.sprint(300);
    assert!((s.v.z - early).abs() > 0.5 && s.v.z > early, "{early} then {}", s.v.z);
    assert!((s.state.freerun.speed - 1.0).abs() < 1e-3);
    s.run(holding(-Vec2::Y, &[ActionClass::Sprint], &[]));
    assert!(s.state.freerun.speed < 0.05, "{}", s.state.freerun.speed);
}

#[test]
fn a_slide_keeps_going_ends_by_itself_and_a_jump_breaks_it_off() {
    let mut s = Sim::new(true);
    s.sprint(60);
    s.run(crouch());
    assert_eq!(s.rule(), "move.slide");
    assert_eq!(s.out.body_height, Some(0.5));
    let from = s.pos.z;
    let mut ticks = 0;
    while s.rule() == "move.slide" {
        s.sprint(1);
        ticks += 1;
        assert!(ticks < 300, "the slide never ends");
    }
    assert!(ticks > 30 && s.pos.z - from > 3.0, "{ticks} ticks, {} m", s.pos.z - from);
    assert_eq!((s.rule(), s.out.body_height), ("loco", None));

    s.sprint(60);
    s.run(crouch());
    s.sprint(5);
    s.run(jump());
    assert_ne!(s.rule(), "move.slide");
    assert!(!s.grounded);
}

#[test]
fn a_slide_goes_on_under_a_beam_and_no_jump_ends_it_there() {
    let mut s = Sim::new(true);
    s.sprint(60);
    s.beam = Some((s.pos.z + 1.0, s.pos.z + 20.0));
    let end = s.pos.z + 20.0;
    s.run(crouch());
    s.sprint(60);
    s.run(jump());
    while s.pos.z < end {
        assert_eq!(s.rule(), "move.slide", "at {}", s.pos.z);
        s.sprint(1);
        assert!(s.tick.0 < 3000, "stuck under the beam");
    }
    s.sprint(5);
    assert_eq!(s.rule(), "loco");
}

#[test]
fn a_sprinting_jump_goes_farther_than_the_plain_one() {
    let reach = |enabled| {
        let mut s = Sim::new(enabled);
        s.sprint(200);
        let from = s.pos.z;
        s.run(jump());
        s.until_ground();
        (s.pos.z - from, s.seen.contains(&"jump.long".to_string()))
    };
    let ((plain, a), (long, b)) = (reach(false), reach(true));
    assert!(!a && b);
    assert!(long > plain + 1.0, "{long} against {plain}");
}

#[test]
fn crouch_just_before_a_landing_rolls_and_keeps_the_speed() {
    let land = |press: bool| {
        let mut s = Sim::new(true);
        s.sprint(240);
        (s.pos.y, s.grounded, s.v.y) = (8.0, false, 0.0);
        while !s.grounded {
            // A press well inside the buffer, not on the landing tick.
            let c = if press && s.v.y < 0.0 && s.pos.y < 1.5 { crouch() } else { ahead() };
            s.run(c);
        }
        s.sprint(1);
        let rolled = s.rule() == "land.roll";
        s.sprint(60);
        (rolled, s.rule().to_string(), s.state.freerun.speed)
    };
    let (roll, after, kept) = land(true);
    assert!(roll && after == "loco" && kept > 0.9, "{roll} {after} {kept}");
    let (roll, _, kept) = land(false);
    assert!(!roll && kept < 0.5, "{kept}");
}

#[test]
fn a_wall_carries_one_run_and_a_jump_leaves_it() {
    let mut s = Sim::new(true);
    s.sprint(120);
    s.wall = Some((s.pos.z, s.pos.z + 200.0));
    s.run(jump());
    s.sprint(30);
    assert_eq!(s.rule(), "wall.run", "{:?}", s.seen);
    // Running toward +Z, the wall is at -X: on the right.
    assert_eq!(s.state.freerun.wall_side(), Some(sf_controller::Side::Right));
    s.until_ground();
    assert_eq!(s.state.freerun.wall_side(), None);
    assert_eq!(s.seen.iter().filter(|r| *r == "wall.run").count(), 1, "{:?}", s.seen);

    s.sprint(30);
    s.run(jump());
    s.sprint(30);
    assert_eq!(s.rule(), "wall.run", "{:?}", s.seen);
    s.run(jump());
    assert_eq!(s.rule(), "wall.jump");
    s.sprint(20);
    assert!(s.pos.x > 0.8, "off the wall: {}", s.pos.x);
}

#[test]
fn a_wall_run_ends_with_its_wall_and_with_the_stick() {
    let mut s = Sim::new(true);
    s.sprint(120);
    s.wall = Some((s.pos.z, s.pos.z + 5.0));
    s.run(jump());
    s.sprint(5);
    assert_eq!(s.rule(), "wall.run");
    while s.pos.z < s.wall.unwrap().1 {
        s.sprint(1);
    }
    s.sprint(2);
    assert_ne!(s.rule(), "wall.run");

    let mut s = Sim::new(true);
    s.sprint(120);
    s.wall = Some((s.pos.z, s.pos.z + 200.0));
    s.run(jump());
    s.sprint(5);
    s.run(Command::default());
    s.run(Command::default());
    assert_ne!(s.rule(), "wall.run");
}

#[test]
fn a_save_loaded_mid_slide_and_the_switch_going_off_stand_the_body_up() {
    for load in [true, false] {
        let mut s = Sim::new(true);
        s.sprint(60);
        s.run(crouch());
        if load {
            s.state = postcard::from_bytes(&postcard::to_allocvec(&s.state).unwrap()).unwrap();
        } else {
            s.params.freerun.enabled = false;
        }
        s.sprint(2);
        assert_eq!(s.rule(), "loco", "load {load}");
    }
}

#[test]
fn a_drive_without_an_end_or_with_nonsense_is_refused_at_load() {
    for (drive, exits, says) in [
        ("Glide(brake: 1.0)", "", "exit on Spent"),
        ("Glide(height: 0.0)", "(on: Spent, to: Loco)", "drive"),
        ("WallRun(time: 0.0, rise: 1.0, gravity: 1.0)", "(on: Spent, to: Loco)", "drive"),
    ] {
        let text = format!(r#"[(id: "loco", kind: Locomotion, category: Locomotion), (id: "made.up", kind: Air, category: Jump, entry: (classes: [Jump]), drive: Some({drive}), exits: [{exits}])]"#);
        let errors = RuleSet::from_ron(&text).expect_err(drive);
        assert!(errors.iter().any(|e| e.to_string().contains(says)), "{drive}: {errors:?}");
    }
}
