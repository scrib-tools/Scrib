//! Scripted-input tests (action.md "Input buffering and first response: tests").

use glam::{Vec2, Vec3};

use super::*;

const DT: f32 = 1.0 / 60.0;

fn slots() -> SlotTable {
    SlotTable::new()
        .with("loco.move", SlotInfo::looping())
        .with("air.fall", SlotInfo::looping())
        .with("air.jump", SlotInfo::once(0.3))
        .with("air.land.normal", SlotInfo::once(0.25))
        .with("air.land.hard", SlotInfo::once(0.5))
}

fn base() -> RuleSet {
    RuleSet::from_ron(&BASE_RULES).expect("base rules load")
}

/// A ballistic stand-in for the kinematic mover (A1 tests the decisions, not the mover): flat
/// ground at y = 0 for z < `edge`, a pit (`floor`) beyond it. Planar velocity follows the intent.
#[derive(Clone, Debug)]
struct Body {
    pos: Vec3,
    vy: f32,
    grounded: bool,
    edge: f32,
    floor: f32,
    /// Water surface height: below it the body swims (no gravity; `NEG_INFINITY` = dry).
    water: f32,
}

impl Body {
    fn at(y: f32) -> Self {
        Self { pos: Vec3::new(0.0, y, 0.0), vy: 0.0, grounded: y <= 0.0, edge: f32::INFINITY, floor: -50.0, water: f32::NEG_INFINITY }
    }

    fn ground(&self) -> f32 {
        if self.pos.z < self.edge { 0.0 } else { self.floor }
    }

    fn swims(&self) -> bool {
        self.pos.y < self.water
    }

    fn apply(&mut self, out: &ActionOutput) {
        if let Some(v) = out.launch {
            self.vy = v;
            self.grounded = false;
        }
        self.pos += out.intent.desired_velocity * DT;
        if self.swims() {
            self.vy = 0.0;
            self.grounded = false;
            return;
        }
        if self.grounded && self.ground() < self.pos.y - 0.01 {
            self.grounded = false;
        }
        if !self.grounded {
            self.vy -= 9.81 * DT;
            self.pos.y += self.vy * DT;
            if self.pos.y <= self.ground() {
                self.pos.y = self.ground();
                self.vy = 0.0;
                self.grounded = true;
            }
        }
    }

    fn sense(&self) -> Sense {
        Sense { grounded: self.grounded, vertical_speed: self.vy, planar_speed: 0.0, yaw: 0.0, focus: None, obstacle: None, swim: self.swims().then_some(SwimSense { below_top: self.water - self.pos.y }), ..Sense::default() }
    }
}

struct Sim {
    rules: RuleSet,
    slots: SlotTable,
    params: CharacterParams,
    state: ActionState,
    body: Body,
    out: ActionOutput,
    tick: Tick,
    focus: Option<Focus>,
    /// Classes the gate refuses (`Sense::refused`).
    refused: ClassSet,
}

impl Sim {
    fn new(rules: RuleSet, body: Body) -> Self {
        let state = ActionState::new(RuleKey::of("loco"));
        Self { rules, slots: slots(), params: CharacterParams::default(), state, body, out: ActionOutput::default(), tick: Tick(0), focus: None, refused: ClassSet::EMPTY }
    }

    fn base(body: Body) -> Self {
        Self::new(base(), body)
    }

    /// One tick with `cmd` (its tick is overwritten).
    fn run(&mut self, mut cmd: Command) -> &ActionOutput {
        self.tick = self.tick.next();
        cmd.tick = self.tick;
        let ctx = StepCtx { rules: &self.rules, slots: &self.slots, params: &self.params, source: CharacterId(7) };
        let sense = Sense { focus: self.focus, refused: self.refused, ..self.body.sense() };
        step(&ctx, &mut self.state, &cmd, &sense, &mut self.out);
        self.body.apply(&self.out);
        &self.out
    }

    fn idle(&mut self) -> &ActionOutput {
        self.run(Command::default())
    }

    fn press(&mut self, c: ActionClass) -> &ActionOutput {
        self.run(cmd_press(c))
    }

    fn rule(&self) -> RuleKey {
        self.state.mov
    }
}

fn cmd_press(c: ActionClass) -> Command {
    let mut cmd = Command::default();
    cmd.buttons.pressed.insert(c);
    cmd.buttons.held.insert(c);
    cmd
}

fn started(out: &ActionOutput, id: &str) -> bool {
    out.events.iter().any(|e| e.kind == EventKind::MoveStart(RuleKey::of(id)))
}

// ---- Loading -----------------------------------------------------------------------------

#[test]
fn base_rules_load_and_know_their_slots() {
    let rules = base();
    assert_eq!(rules.len(), 7);
    assert!(rules.check_slots(&slots()).is_empty(), "{:?}", rules.check_slots(&slots()));
    let missing = rules.check_slots(&SlotTable::new());
    assert!(missing.iter().any(|e| e.message.contains("air.land.hard")), "{missing:?}");
    // Priority order: landing before jump before interact before locomotion.
    let order: Vec<&str> = rules.iter().map(CompiledRule::id).collect();
    assert_eq!(order, ["land.hard", "land.normal", "air.jump", "interact.use", "loco", "air.fall", "loco.swim"]);
}

#[test]
fn load_errors_name_the_mod_and_rule() {
    let bad = r#"[
        (id: "my.land", kind: Air, category: Landing, slots: ["x"]),
        (id: "my.jump", kind: Air, category: Jump, slots: ["x"], exits: [(on: End, to: Rule("nowhere"))]),
        (id: "my.band", kind: Air, category: Jump, slots: ["x"], entry: (classes: [Jump], speed: Some((3.0, 1.0)))),
        (id: "my.auto", kind: Air, category: Passover, slots: ["x"], entry: (auto_in: [FreeRun])),
        (id: "my.move", kind: Air, category: Jump, slots: ["x"], entry: (classes: [Move])),
    ]"#;
    let errors = RuleSetBuilder::new().add_ron(&Origin::Framework, &BASE_RULES).add_ron(&Origin::Mod("Parkour+".into()), bad).build().unwrap_err();
    let text: Vec<String> = errors.iter().map(ToString::to_string).collect();
    assert_eq!(errors.len(), 5, "{text:#?}");
    assert!(text[0].starts_with("mod 'Parkour+', rule 'my.land': category Landing is framework-only"), "{text:#?}");
    assert!(text.iter().any(|t| t.contains("exit to unknown rule 'nowhere'")));
    assert!(text.iter().any(|t| t.contains("speed band")));
    // Unknown fields are load errors too (no silent typos).
    let typo = RuleSetBuilder::new().add_ron(&Origin::Mod("T".into()), r#"[(id: "a", kind: Air, category: Jump, rnak: 3)]"#).build();
    assert!(typo.unwrap_err()[0].to_string().contains("rnak"));
    // A set without an automatic Locomotion rule has no fallback.
    assert!(RuleSet::from_ron(r#"[(id: "j", kind: Air, category: Jump, entry: (classes: [Jump]))]"#).is_err());
}

#[test]
fn a_later_rule_with_the_same_id_replaces_the_earlier() {
    let patch = r#"[(id: "air.jump", kind: Air, category: Jump, slots: ["air.jump"], entry: (classes: [Jump], states: [Grounded]), launch: Some(Speed(2.0)))]"#;
    let rules = RuleSetBuilder::new().add_ron(&Origin::Framework, &BASE_RULES).add_ron(&Origin::Mod("Moon".into()), patch).build().unwrap();
    assert_eq!(rules.len(), 7);
    let mut sim = Sim::new(rules, Body::at(0.0));
    assert_eq!(sim.press(ActionClass::Jump).launch, Some(2.0));
}

// ---- First response, jump, coyote, landing ---------------------------------------------

#[test]
fn jump_first_response_on_the_press_tick() {
    let mut sim = Sim::base(Body::at(0.0));
    sim.idle();
    let out = sim.press(ActionClass::Jump).clone();
    assert!(out.started && started(&out, "air.jump"));
    let v = out.launch.expect("launch");
    assert!((v - (2.0f32 * 9.81).sqrt()).abs() < 1e-4, "jump by height: 1 m → {v}");
    // Rises, falls, lands with a normal landing, back to locomotion when it ends.
    let mut land = None;
    for _ in 0..120 {
        let out = sim.idle();
        if out.events.iter().any(|e| e.kind == EventKind::Land) {
            land = Some(started(out, "land.normal"));
        }
    }
    assert_eq!(land, Some(true));
    assert_eq!(sim.rule(), RuleKey::of("loco"));
}

/// The fall height on the landing tick is the descent of the airtime: a 5 m drop holds ~5 m, a
/// jump on flat ground its own ~1 m (the rise never counts; leaving the ground resets it).
#[test]
fn the_landing_tick_holds_the_fall_height() {
    let land_height = |sim: &mut Sim, first: Command| {
        let mut cmd = first;
        for _ in 0..600 {
            let landed = sim.run(cmd).events.iter().any(|e| e.kind == EventKind::Land);
            cmd = Command::default();
            if landed {
                return sim.state.body.fall_height;
            }
        }
        panic!("no landing");
    };
    let mut sim = Sim::base(Body::at(5.0));
    let drop = land_height(&mut sim, Command::default());
    assert!((drop - 5.0).abs() < 0.2, "a 5 m drop: {drop}");
    for _ in 0..120 {
        sim.idle(); // the landing ends
    }
    let jump = land_height(&mut sim, cmd_press(ActionClass::Jump));
    assert!((jump - 1.0).abs() < 0.1, "a 1 m jump: {jump}");
}

/// Ticks from a jump press to touchdown (inclusive), with the stand-in body.
fn landing_tick() -> u32 {
    let mut sim = Sim::base(Body::at(0.0));
    sim.press(ActionClass::Jump);
    loop {
        if sim.idle().events.iter().any(|e| e.kind == EventKind::Land) {
            return sim.tick.0;
        }
    }
}

#[test]
fn jump_buffer_fires_on_the_landing_tick_within_its_window() {
    let land = landing_tick();
    let n = CharacterParams::default().jump_buffer_ticks;
    for before in [1, u32::from(n), u32::from(n) + 1] {
        let mut sim = Sim::base(Body::at(0.0));
        sim.press(ActionClass::Jump);
        while sim.tick.0 + 1 < land - before {
            sim.idle();
        }
        sim.press(ActionClass::Jump);
        assert!(sim.out.launch.is_none(), "an airborne press doesn't jump");
        while sim.tick.0 + 1 < land {
            sim.idle();
        }
        let out = sim.idle().clone();
        assert_eq!(out.tick.0, land);
        let fired = out.launch.is_some();
        assert_eq!(fired, before <= u32::from(n), "press {before} ticks before landing");
        if fired {
            // Landing first, then the jump in the settle round, on the same tick.
            let kinds: Vec<EventKind> = out.events.iter().map(|e| e.kind).collect();
            let l = kinds.iter().position(|k| *k == EventKind::MoveStart(RuleKey::of("land.normal"))).unwrap();
            let j = kinds.iter().position(|k| *k == EventKind::MoveStart(RuleKey::of("air.jump"))).unwrap();
            assert!(l < j, "{kinds:?}");
        }
    }
}

fn walk_off_edge() -> Sim {
    let mut body = Body::at(0.0);
    body.edge = 0.2;
    let mut sim = Sim::base(body);
    let walk = Command { stick: Vec2::new(0.0, 1.0), ..Command::default() };
    while sim.body.grounded {
        sim.run(walk);
    }
    sim
}

#[test]
fn coyote_jump_counts_airborne_ticks() {
    let n = u32::from(CharacterParams::default().coyote_ticks);
    for late in [0, n - 2, n - 1] {
        let mut sim = walk_off_edge();
        let off = sim.tick.0 + 1; // first tick the step senses the air
        sim.idle();
        assert_eq!(sim.rule(), RuleKey::of("air.fall"), "walking off falls");
        for _ in 1..=late {
            sim.idle();
        }
        let out = sim.press(ActionClass::Jump).clone();
        assert_eq!(out.tick.0 - off, late + 1);
        assert_eq!(out.launch.is_some(), late + 1 < n, "jump on airborne tick {}", late + 1);
    }
}

#[test]
fn hard_landing_never_stops_the_stick() {
    let mut sim = Sim::base(Body::at(6.0));
    sim.state.body.grounded = false;
    let mut t = 0;
    while !started(sim.idle(), "land.hard") {
        t += 1;
        assert!(t < 300);
    }
    let land = sim.tick.0;
    let walk = Command { stick: Vec2::new(0.0, 1.0), ..Command::default() };
    while sim.tick.0 < land + 30 {
        // 0.5 s, the whole clip.
        assert_ne!(sim.run(walk).intent.desired_velocity, Vec3::ZERO, "no damage, no lock: the stick steers");
    }
}

// ---- Two-stage buffer and priorities ---------------------------------------------------

const COMBAT: &str = r#"[
    (id: "light", kind: Combat, category: Attack, slots: ["atk.light"], entry: (classes: [Light], states: [Grounded])),
    (id: "light.alt", kind: Combat, category: Attack, rank: -1, slots: ["atk.light"], entry: (classes: [Light])),
    (id: "dodge", kind: Combat, category: Dodge, slots: ["dodge"], entry: (classes: [Dodge])),
    (id: "guard", kind: Combat, category: Guard, slots: ["guard"], entry: (classes: [Guard])),
    (id: "jump.vault", kind: Traversal, category: Traversal, slots: [], entry: (classes: [Jump], modes: [Normal, FreeRun], need_forward: true)),
]"#;

fn combat() -> Sim {
    let rules = RuleSetBuilder::new().add_ron(&Origin::Framework, &BASE_RULES).add_ron(&Origin::Mod("Combat".into()), COMBAT).build().unwrap();
    let mut sim = Sim::new(rules, Body::at(0.0));
    let light = SlotInfo::once(0.8)
        .with(Window::secs(WindowKind::Accept(ClassSet::LATCHABLE), 0.2, 0.8))
        .with(Window::secs(WindowKind::Cancel(ClassSet::of(&[ActionClass::Light, ActionClass::Dodge, ActionClass::Guard])), 0.4, 0.8));
    sim.slots = std::mem::take(&mut sim.slots).with("atk.light", light).with("dodge", SlotInfo::once(0.5)).with("guard", SlotInfo::looping());
    sim
}

/// Starts a light attack; returns its start tick.
fn attack(sim: &mut Sim) -> u32 {
    assert!(started(sim.press(ActionClass::Light), "light"));
    sim.tick.0
}

#[test]
fn press_inside_accept_fires_exactly_on_the_cancel_tick() {
    let mut sim = combat();
    let s = attack(&mut sim);
    while sim.tick.0 < s + 14 {
        sim.idle();
    }
    sim.press(ActionClass::Dodge); // tick s+15: 0.25 s, inside accept
    assert_eq!(sim.state.buffer.latched, ClassSet::of(&[ActionClass::Dodge]));
    while sim.tick.0 + 1 < s + 24 {
        assert_eq!(sim.idle().rule, RuleKey::of("light"));
    }
    let out = sim.idle().clone(); // s+24: 0.4 s, cancel opens
    assert!(started(&out, "dodge"), "{:?}", out.events);
    assert!(sim.state.buffer.latched.is_empty(), "starting a move clears the buffer");
}

#[test]
fn press_before_accept_is_lost() {
    let mut sim = combat();
    let s = attack(&mut sim);
    while sim.tick.0 < s + 5 {
        sim.idle();
    }
    sim.press(ActionClass::Dodge); // 0.1 s: early mashing does nothing
    for _ in 0..60 {
        assert!(!started(sim.idle(), "dodge"));
    }
}

/// C28b2 (combat-difficulty.md "Tests"): a Dodge pressed 6 ticks before the light attack's
/// accept opens (0.2 s = s+12) with `accept_early_ticks` `early`; returns whether it fired at the
/// cancel tick (s+24) and the buffer's bytes on the tick after the press.
fn early_press(early: u8, before: u32) -> (bool, Vec<u8>) {
    let mut sim = combat();
    sim.params.accept_early_ticks = early;
    let s = attack(&mut sim);
    while sim.tick.0 + 1 < s + 12 - before {
        sim.idle();
    }
    sim.press(ActionClass::Dodge);
    assert!(sim.state.buffer.latched.is_empty(), "accept is still shut");
    let pending = sim.state.buffer.early[ActionClass::Dodge as usize].is_some();
    assert_eq!(pending, early > 0, "kept only while the early buffer is on");
    // The early memory is never saved: the state serializes as without it.
    let bytes = postcard::to_allocvec(&sim.state).unwrap();
    let mut cleared = sim.state.clone();
    cleared.buffer.early = [None; 16];
    assert_eq!(postcard::to_allocvec(&cleared).unwrap(), bytes);
    while sim.tick.0 + 1 < s + 24 {
        assert_eq!(sim.idle().rule, RuleKey::of("light"));
    }
    let fired = started(sim.idle(), "dodge");
    assert!(sim.state.buffer.early.iter().all(Option::is_none), "nothing early is left");
    (fired, bytes)
}

#[test]
fn early_buffer_latches_a_press_just_before_accept_only_when_on() {
    let (off, _) = early_press(0, 6);
    assert!(!off, "0 early ticks: dropped, as today");
    let (on, bytes) = early_press(9, 6);
    assert!(on, "9 early ticks: latched when accept opens, fired on the cancel tick");
    let (late, _) = early_press(9, 10);
    assert!(!late, "10 ticks early is past the 9-tick buffer");
    // ... and loads with none.
    let loaded: ActionState = postcard::from_bytes(&bytes).unwrap();
    assert!(loaded.buffer.early.iter().all(Option::is_none));
}

#[test]
fn guard_fires_from_the_buffer_only_if_still_held() {
    for keep_holding in [false, true] {
        let mut sim = combat();
        let s = attack(&mut sim);
        while sim.tick.0 < s + 14 {
            sim.idle();
        }
        sim.press(ActionClass::Guard);
        let hold = |held| {
            let mut c = Command::default();
            if held {
                c.buttons.held.insert(ActionClass::Guard);
            }
            c
        };
        let mut guarded = false;
        while sim.tick.0 < s + 30 {
            guarded |= started(sim.run(hold(keep_holding)), "guard");
        }
        assert_eq!(guarded, keep_holding);
    }
}

/// A command holding Guard (no new press).
fn holding_guard() -> Command {
    let mut c = Command::default();
    c.buttons.held.insert(ActionClass::Guard);
    c
}

/// A hold move (C2b guard) lasts while its class is held, past any clip length, and lapses to Loco
/// on the release tick.
#[test]
fn a_hold_move_lasts_while_held_and_lapses_on_release() {
    let mut sim = combat();
    assert!(sim.rules.get(RuleKey::of("guard")).unwrap().holds());
    assert!(!sim.rules.get(RuleKey::of("light")).unwrap().holds());
    assert!(started(sim.press(ActionClass::Guard), "guard"));
    for _ in 0..300 {
        assert_eq!(sim.run(holding_guard()).rule, RuleKey::of("guard"));
    }
    let out = sim.idle().clone();
    assert_eq!(out.rule, RuleKey::of("loco"), "released: back to Loco on the release tick");
    assert!(out.events.iter().any(|e| e.kind == EventKind::MoveEnd(RuleKey::of("guard"))));
}

/// A guard held through an attack, never pressed inside it, latches each tick and rises exactly
/// when the attack's `Cancel(Guard)` opens; held from before the attack's accept, too.
#[test]
fn a_held_guard_rises_at_the_attacks_guard_cancel() {
    let mut sim = combat();
    let s = attack(&mut sim);
    while sim.tick.0 + 1 < s + 24 {
        assert_eq!(sim.run(holding_guard()).rule, RuleKey::of("light"));
    }
    assert!(started(sim.run(holding_guard()), "guard"), "0.4 s: Cancel(Guard) opens");
    assert_eq!(sim.tick.0, s + 24);
}

/// A refused hold class held down is refused once (its press), not on every tick it stays down.
#[test]
fn a_held_refused_guard_is_refused_once() {
    let mut sim = combat();
    sim.refused = ClassSet::of(&[ActionClass::Guard]);
    let mut refusals = sim.press(ActionClass::Guard).refusals.len();
    assert_eq!(refusals, 1, "the press is refused");
    for _ in 0..30 {
        let out = sim.run(holding_guard());
        assert_eq!(out.rule, RuleKey::of("loco"));
        refusals += out.refusals.len();
    }
    assert_eq!(refusals, 1, "held, it doesn't latch again while refused");
    sim.refused = ClassSet::EMPTY;
    assert!(started(sim.run(holding_guard()), "guard"), "the gate opens while it is held: it rises");
}

/// A straight-ahead root track `len` seconds long (the looped-progress test).
struct Track(f32);

impl RootPath for Track {
    fn duration(&self) -> f32 {
        self.0
    }

    fn root_at(&self, t: f32) -> sf_anim::RootPose {
        sf_anim::RootPose::new(Vec3::Z * (t / self.0).clamp(0.0, 1.0) * 0.1, 0.0)
    }
}

/// A hold move's looping last slot wraps the Clip progress inside its clip (the raise plays once);
/// a non-hold Clip move clamps at its chain's end.
#[test]
fn a_hold_moves_looping_slot_wraps_its_progress() {
    let text = r#"[
        (id: "guard", kind: Combat, category: Guard, slots: ["raise", "pose"], entry: (classes: [Guard]),
         owner: Clip(root_scale: 1.0, square_up: Keep)),
        (id: "swing", kind: Combat, category: Attack, slots: ["raise"], entry: (classes: [Light]),
         owner: Clip(root_scale: 1.0, square_up: Keep)),
    ]"#;
    let rules = RuleSetBuilder::new().add_ron(&Origin::Framework, &BASE_RULES).add_ron(&Origin::Mod("C".into()), text).build().unwrap();
    let mut sim = Sim::new(rules, Body::at(0.0));
    sim.slots = std::mem::take(&mut sim.slots)
        .with("raise", SlotInfo::once(0.2))
        .with("pose", SlotInfo::looping())
        .with_root("raise", std::sync::Arc::new(Track(0.2)))
        .with_root("pose", std::sync::Arc::new(Track(0.5)));
    assert!(started(sim.press(ActionClass::Guard), "guard"));
    for n in 2..=120u16 {
        let p = sim.run(holding_guard()).clip.expect("clip").progress;
        let c = f32::from(n) / 60.0;
        let want = if c <= 0.2 { c } else { 0.2 + (c - 0.2).rem_euclid(0.5) };
        assert!((p - want).abs() < 1e-4, "tick {n}: {p} vs {want}");
        assert!(p < 0.7 + 1e-4);
    }
    sim.idle();
    assert!(started(sim.press(ActionClass::Light), "swing"));
    for _ in 0..30 {
        let p = sim.idle().clip.map(|c| c.progress);
        assert!(p.is_none_or(|p| p <= 0.2 + 1e-6), "{p:?}");
    }
}

#[test]
fn priority_list_dodge_beats_attack_and_rank_orders_a_category() {
    let mut sim = combat();
    let mut both = cmd_press(ActionClass::Light);
    both.buttons.pressed.insert(ActionClass::Dodge);
    assert!(started(sim.run(both), "dodge"));
    // In the air `light` (Grounded) refuses and the lower-ranked `light.alt` wins.
    let mut sim = combat();
    sim.press(ActionClass::Jump);
    sim.idle();
    let out = sim.press(ActionClass::Light).clone();
    assert!(started(&out, "light.alt"));
    assert!(out.refusals.contains(&Refusal { rule: RuleKey::of("light"), reason: Refused::State }));
}

#[test]
fn hit_stop_rate_slows_the_window_clock() {
    let mut sim = combat();
    let s = attack(&mut sim);
    sim.state.clock.rate = RATE_ONE / 2;
    while sim.tick.0 < s + 30 {
        sim.idle();
    }
    sim.press(ActionClass::Dodge); // 0.25 s on the action clock after 30 ticks at half rate
    while sim.tick.0 + 1 < s + 48 {
        assert!(!started(sim.idle(), "dodge"));
    }
    assert!(started(sim.idle(), "dodge"), "cancel at 0.4 s action time = 48 ticks at half rate");
}

#[test]
fn modes_sneak_held_sprint_free_run_and_mode_gated_rules() {
    let mut sim = combat();
    let mut crouch = cmd_press(ActionClass::Sneak);
    sim.run(crouch);
    assert_eq!(sim.state.mode.mode, Mode::Sneak);
    crouch.buttons.pressed = ClassSet::EMPTY;
    let mut sneak_walk = Command { stick: Vec2::new(0.0, 1.0), ..crouch };
    assert_eq!(sim.run(sneak_walk).intent.gait, sf_controller::Gait::Sneak);
    // Sneak never triggers traversal: `jump.vault` is refused, the plain `air.jump` wins.
    let mut jump = cmd_press(ActionClass::Jump);
    jump.buttons.held.insert(ActionClass::Sneak);
    let out = sim.run(jump).clone();
    assert!(out.refusals.contains(&Refusal { rule: RuleKey::of("jump.vault"), reason: Refused::Mode }));
    assert!(started(&out, "air.jump"));
    // Sprint held with the stick: free-run over sneak; back to sneak while it is still held,
    // Normal once it is released too.
    let mut sprint = sneak_walk;
    sprint.buttons.held.insert(ActionClass::Sprint);
    assert_eq!(sim.run(sprint).intent.gait, sf_controller::Gait::Sprint);
    assert_eq!(sim.state.mode.mode, Mode::FreeRun);
    sim.run(sneak_walk);
    assert_eq!(sim.state.mode.mode, Mode::Sneak);
    sneak_walk.buttons.held = ClassSet::EMPTY;
    assert_eq!(sim.run(sneak_walk).intent.gait, sf_controller::Gait::Run);
    assert_eq!(sim.state.mode.mode, Mode::Normal);
}

/// ROADMAP 2.1f: crouch is a stance held by its button, independent of speed. Sneak held with
/// the stick at rest keeps the sneak gait at zero velocity; Normal at rest stays `Walk`; a move
/// that does not steer (an attack started crouched) keeps the stance too.
#[test]
fn sneak_at_rest_and_through_a_non_steering_move_keeps_the_sneak_gait() {
    use sf_controller::Gait;
    let mut sim = combat();
    let mut crouch = cmd_press(ActionClass::Sneak);
    sim.run(crouch);
    crouch.buttons.pressed = ClassSet::EMPTY;
    for _ in 0..30 {
        let i = sim.run(crouch).intent;
        assert_eq!(sim.state.mode.mode, Mode::Sneak);
        assert_eq!(i.gait, Gait::Sneak, "sneak held, stick at rest");
        assert_eq!(i.desired_velocity, Vec3::ZERO);
    }
    let mut swing = cmd_press(ActionClass::Light);
    swing.buttons.held.insert(ActionClass::Sneak);
    let out = sim.run(swing).clone();
    assert!(started(&out, "light"));
    assert_eq!(sim.state.mode.mode, Mode::Sneak);
    assert_eq!(out.intent.gait, Gait::Sneak, "a non-steering move started crouched");
    assert_eq!(out.intent.desired_velocity, Vec3::ZERO);
    assert_eq!(sim.run(crouch).intent.gait, Gait::Sneak, "the attack runs on, sneak still held");
    for _ in 0..60 {
        sim.idle();
    }
    assert_eq!(sim.state.mode.mode, Mode::Normal);
    let i = sim.idle().intent;
    assert_eq!((i.gait, i.desired_velocity), (Gait::Walk, Vec3::ZERO), "Normal at rest");
}

// ---- Interaction prompt ----------------------------------------------------------------

#[test]
fn press_to_use_prompt_and_activation() {
    let door = Focus { target: TargetId(42), tag: TagId::of("door") };
    let mut sim = Sim::base(Body::at(0.0));
    // No focus: refused, and the stale press doesn't fire when a focus appears later.
    let out = sim.press(ActionClass::Interact).clone();
    assert!(out.prompt.is_none());
    assert!(out.refusals.contains(&Refusal { rule: RuleKey::of("interact.use"), reason: Refused::Focus }));
    sim.focus = Some(door);
    let out = sim.idle().clone();
    assert!(!out.events.iter().any(|e| matches!(e.kind, EventKind::Activate(_))));
    assert_eq!(out.prompt, Some(Prompt { target: TargetId(42), tag: door.tag, rule: RuleKey::of("interact.use"), ready: true }));
    // Press: an instant move activates and settles back to locomotion on the same tick.
    let out = sim.press(ActionClass::Interact).clone();
    let act = out.events.iter().find(|e| matches!(e.kind, EventKind::Activate(_))).expect("activate");
    assert_eq!((act.target, act.source, act.tick), (Some(TargetId(42)), CharacterId(7), out.tick));
    assert!(started(&out, "interact.use") && started(&out, "loco"));
    assert_eq!(out.rule, RuleKey::of("loco"));
    // In the air the prompt is not offered (the rule needs Grounded).
    sim.press(ActionClass::Jump);
    assert!(sim.idle().prompt.is_none());
}

// ---- Input sampling, frame-rate independence, net feed ---------------------------------

#[test]
fn shared_button_taps_dodge_on_release_and_holds_sprint() {
    let mut s = InputSampler::new();
    let b = s.bind_tap_hold(ActionClass::Dodge, ActionClass::Sprint, 10);
    s.press_shared(b);
    let c = s.sample(Tick(1), None);
    assert!(!c.pressed(ActionClass::Dodge) && !c.held(ActionClass::Sprint));
    s.release_shared(b);
    let c = s.sample(Tick(2), None);
    assert!(c.pressed(ActionClass::Dodge) && c.released(ActionClass::Dodge) && !c.held(ActionClass::Dodge));
    // Held past the threshold: Sprint, and no Dodge on release.
    s.press_shared(b);
    let mut sprint_at = None;
    for t in 3..20 {
        let c = s.sample(Tick(t), None);
        assert!(!c.pressed(ActionClass::Dodge));
        if c.held(ActionClass::Sprint) && sprint_at.is_none() {
            sprint_at = Some(t);
            assert!(c.pressed(ActionClass::Sprint));
        }
    }
    assert_eq!(sprint_at, Some(12));
    s.release_shared(b);
    let c = s.sample(Tick(20), None);
    assert!(c.released(ActionClass::Sprint) && !c.pressed(ActionClass::Dodge) && c.hold_ticks[ActionClass::Sprint.index()] == 0);
}

/// Mid-move (the move buffers Dodge), the shared button's press is the tap on its first sample:
/// no wait for the release, none fired again on release, and held on it still sprints.
#[test]
fn a_shared_press_mid_move_taps_on_press() {
    let mut s = InputSampler::new();
    let b = s.bind_tap_hold(ActionClass::Dodge, ActionClass::Sprint, 10);
    s.set_buffering(ClassSet::of(&[ActionClass::Dodge, ActionClass::Light]));
    s.press_shared(b);
    let c = s.sample(Tick(1), None);
    assert!(c.pressed(ActionClass::Dodge) && c.released(ActionClass::Dodge));
    s.release_shared(b);
    let c = s.sample(Tick(2), None);
    assert!(!c.pressed(ActionClass::Dodge), "no second tap on release");
    // Held on past the threshold: Sprint at sample 10 of the hold, the tap only on the first.
    s.press_shared(b);
    for t in 3..=14 {
        let c = s.sample(Tick(t), None);
        assert_eq!(c.pressed(ActionClass::Dodge), t == 3, "tick {t}");
        assert_eq!(c.held(ActionClass::Sprint), t >= 12, "tick {t}");
    }
    s.release_shared(b);
    let c = s.sample(Tick(15), None);
    assert!(c.released(ActionClass::Sprint) && !c.pressed(ActionClass::Dodge));
    // A move that doesn't buffer Dodge: back to tap on release.
    s.set_buffering(ClassSet::of(&[ActionClass::Light]));
    s.press_shared(b);
    assert!(!s.sample(Tick(16), None).pressed(ActionClass::Dodge));
    s.release_shared(b);
    assert!(s.sample(Tick(17), None).pressed(ActionClass::Dodge));
}

#[test]
fn the_dodge_sprint_threshold_is_its_tunable_in_ticks() {
    assert_eq!(TapHold::DODGE_SPRINT.ticks, 18);
    assert_eq!(TapHold::ticks_of(TAP_HOLD_S.default_value()), TapHold::DODGE_SPRINT.ticks);
    assert_eq!(TapHold::ticks_of(0.0), 1);
}

/// Where a swing goes up or down is the look's pitch, sampled every tick, while the view choice asks for it; a command
/// written before the field was there says nothing.
#[test]
fn a_swing_goes_with_the_view_only_when_asked() {
    let mut s = InputSampler::new();
    let mut at = |pitch: f32, by_view: bool| {
        s.set_swing_by_view(by_view);
        s.set_view(ViewDir { yaw: 0.3, pitch });
        s.sample(Tick(1), None)
    };
    assert_eq!([at(-0.5, true), at(0.2, true), at(0.2, false)].map(|c| c.swing_pitch), [Some(-0.5), Some(0.2), None]);
    let mut old = ron::to_string(&Command { swing_pitch: None, ..at(0.2, false) }).expect("written");
    let from = old.find(",swing_pitch:None").expect("the field");
    old.replace_range(from..from + ",swing_pitch:None".len(), "");
    assert_eq!(ron::from_str::<Command>(&old).expect("an old command").swing_pitch, None);
}

/// The sampler of a body the stick steers, its stick at `stick`, with the Dodge/Sprint button bound.
fn moving(stick: Vec2) -> (InputSampler, usize) {
    let mut s = InputSampler::new();
    let b = s.bind(TapHold::DODGE_SPRINT);
    s.set_free(true, CharacterParams::default().deadzone);
    s.set_stick(stick);
    (s, b)
}

/// Sprint on press (owner 2026-12-17): already moving, Sprint goes down on the press tick and stays;
/// a release within the threshold ends it and is the roll, on that tick, as a tap always was.
#[test]
fn already_moving_the_sprint_starts_on_the_press() {
    for held in [1u32, 5, 17, 18, 40] {
        let (mut s, b) = moving(Vec2::Y);
        assert!(!s.sample(Tick(0), None).held(ActionClass::Sprint));
        for t in 1..=held {
            // The host holds the button and releases the idle separate Sprint every frame (CB-1).
            s.press_shared(b);
            s.release(ActionClass::Sprint);
            let c = s.sample(Tick(t), None);
            assert!(c.held(ActionClass::Sprint) && c.pressed(ActionClass::Sprint) == (t == 1), "held {held}, tick {t}");
            assert_eq!(u32::from(c.hold_ticks[ActionClass::Sprint.index()]), t);
            assert!(!c.released(ActionClass::Sprint) && !c.pressed(ActionClass::Dodge), "held {held}, tick {t}");
        }
        s.release_shared(b);
        let c = s.sample(Tick(held + 1), None);
        assert!(c.released(ActionClass::Sprint) && !c.held(ActionClass::Sprint));
        assert_eq!(c.pressed(ActionClass::Dodge), held < 18, "held {held}: a roll only within the threshold");
        // Nothing is left over.
        assert_eq!(s.sample(Tick(held + 2), None).buttons, ButtonEdges::default());
    }
}

/// What "already moving" reads is the stick at the press, past the deadzone, with the stick steering
/// the body: otherwise the button waits as before, even if the stick or the move's end comes meanwhile.
#[test]
fn pressed_before_the_stick_or_mid_move_the_sprint_waits_for_the_threshold() {
    let late = |s: &mut InputSampler, b: usize, meanwhile: &dyn Fn(&mut InputSampler)| {
        s.press_shared(b);
        (1..=30u32).find(|&t| {
            if t == 3 {
                meanwhile(s);
            }
            s.sample(Tick(t), None).held(ActionClass::Sprint)
        })
    };
    let (mut s, b) = moving(Vec2::ZERO);
    assert_eq!(late(&mut s, b, &|s| s.set_stick(Vec2::Y)), Some(18), "the stick starts after the press");
    let (mut s, b) = moving(Vec2::new(0.1, 0.0));
    assert_eq!(late(&mut s, b, &|_| ()), Some(18), "inside the deadzone");
    let (mut s, b) = moving(Vec2::Y);
    s.set_free(false, 0.15);
    assert_eq!(late(&mut s, b, &|s| s.set_free(true, 0.15)), Some(18), "a move had the body at the press");
    let (mut s, b) = moving(Vec2::Y);
    s.set_tap_hold(b, TapHold::tuned(0.30, false));
    assert_eq!(late(&mut s, b, &|_| ()), Some(18), "switched off");
    // Moving, while the move buffers the dodge: the press rolls and no sprint starts with it.
    let (mut s, b) = moving(Vec2::Y);
    s.set_buffering(ClassSet::of(&[ActionClass::Dodge]));
    s.press_shared(b);
    let c = s.sample(Tick(1), None);
    assert!(c.pressed(ActionClass::Dodge) && !c.held(ActionClass::Sprint));
}

/// Released and pressed again between two ticks: the roll of the first press comes out, its sprint
/// ends, and the second press starts its own on the next tick.
#[test]
fn a_quick_second_press_is_a_new_one() {
    let (mut s, b) = moving(Vec2::Y);
    s.press_shared(b);
    assert!(s.sample(Tick(1), None).held(ActionClass::Sprint));
    s.release_shared(b);
    s.press_shared(b);
    let c = s.sample(Tick(2), None);
    assert!(c.pressed(ActionClass::Dodge) && c.released(ActionClass::Sprint) && !c.held(ActionClass::Sprint));
    let c = s.sample(Tick(3), None);
    assert!(c.pressed(ActionClass::Sprint) && c.held(ActionClass::Sprint) && !c.pressed(ActionClass::Dodge));
}

/// The roll a tap gives is the same one, sprint on press or not: started on the same tick from the
/// same stick and mode, so no sprint variant can answer it; a refused sprint (winded) only runs on.
#[test]
fn a_tap_on_the_move_rolls_the_same_with_and_without_the_early_sprint() {
    use sf_controller::Gait;
    const ROLLS: &str = r#"[
        (id: "roll.sprint", kind: Combat, category: Dodge, slots: ["roll"], entry: (classes: [Dodge], modes: [FreeRun])),
        (id: "roll", kind: Combat, category: Dodge, slots: ["roll"], entry: (classes: [Dodge], modes: [Normal])),
    ]"#;
    let rules = RuleSetBuilder::new().add_ron(&Origin::Framework, &BASE_RULES).add_ron(&Origin::Mod("C".into()), ROLLS).build().unwrap();
    let slots = SlotTable::new().with("loco.move", SlotInfo::looping()).with("air.fall", SlotInfo::looping()).with("roll", SlotInfo::once(0.6));
    let params = CharacterParams::default();
    let run = |early: bool, refused: ClassSet| {
        let ctx = StepCtx { rules: &rules, slots: &slots, params: &params, source: CharacterId(7) };
        let (mut state, mut out) = (ActionState::new(RuleKey::of("loco")), ActionOutput::default());
        let (mut s, b) = moving(Vec2::X);
        s.set_tap_hold(b, TapHold::tuned(0.30, early));
        let (mut gaits, mut rolled) = (Vec::new(), None);
        for t in 1..=20u32 {
            match t {
                5 => s.press_shared(b),
                11 => s.release_shared(b),
                _ => {}
            }
            s.set_buffering(out.buffering);
            s.set_free(out.steers, params.deadzone);
            let cmd = s.sample(Tick(t), None);
            step(&ctx, &mut state, &cmd, &Sense { grounded: true, refused, ..Sense::default() }, &mut out);
            gaits.push(out.intent.gait);
            if out.started {
                rolled = rolled.or(Some((t, out.rule, state.mode.mode, cmd.stick)));
            }
        }
        (gaits, rolled)
    };
    let (early, with) = run(true, ClassSet::EMPTY);
    let (late, without) = run(false, ClassSet::EMPTY);
    assert_eq!(with, without);
    assert_eq!(with, Some((11, RuleKey::of("roll"), Mode::Normal, Vec2::X)));
    assert_eq!((&early[..4], &early[4..10]), (&[Gait::Run; 4][..], &[Gait::Sprint; 6][..]), "a burst from the press to the roll");
    assert_eq!(late[..10], [Gait::Run; 10]);
    let (winded, rolled) = run(true, ClassSet::of(&[ActionClass::Sprint]));
    assert_eq!((&winded[..10], rolled), (&[Gait::Run; 10][..], without), "winded: no burst, the same roll");
    let (_, none) = run(true, ClassSet::of(&[ActionClass::Dodge]));
    assert_eq!(none, None, "the gate refuses the roll as before");
}

/// CB-1: the input glue releases every idle separate button each frame, including an unbound
/// Sprint beside the shared Dodge/Sprint button; that must not end a held shared sprint.
#[test]
fn a_held_shared_sprint_survives_releases_of_the_separate_button() {
    let mut s = InputSampler::new();
    let b = s.bind(TapHold::DODGE_SPRINT);
    s.press_shared(b);
    let mut sprinting = 0;
    for t in 1..=60 {
        s.press_shared(b);
        s.release(ActionClass::Sprint);
        let c = s.sample(Tick(t), None);
        assert!(!c.released(ActionClass::Sprint), "tick {t}: Sprint released while the button is down");
        if t >= 18 {
            assert!(c.held(ActionClass::Sprint), "tick {t}: not sprinting");
            sprinting += 1;
        }
    }
    assert_eq!(sprinting, 43);
    s.release_shared(b);
    s.release(ActionClass::Sprint);
    let c = s.sample(Tick(61), None);
    assert!(c.released(ActionClass::Sprint) && !c.held(ActionClass::Sprint) && !c.pressed(ActionClass::Dodge));
}

#[test]
fn a_press_and_release_between_ticks_still_counts() {
    let mut s = InputSampler::new();
    s.press(ActionClass::Jump);
    s.release(ActionClass::Jump);
    let c = s.sample(Tick(1), PlayerId::new(1));
    assert!(c.pressed(ActionClass::Jump) && !c.held(ActionClass::Jump) && c.player == PlayerId::new(1));
    assert!(!s.sample(Tick(2), None).pressed(ActionClass::Jump), "consumed by the first tick");
}

/// Runs a scripted session at a render rate: device events at fixed times (µs), frames at
/// `fps`, fixed ticks at 60 Hz run inside frames. Returns (tick, rule, launched) per tick.
fn session(fps: u64) -> Vec<(u32, RuleKey, bool)> {
    // (time µs, press?, class): Jump at 1/3 s, a buffered Jump just before landing, Interact on the ground.
    let script: [(u64, bool, ActionClass); 6] = [
        (333_333, true, ActionClass::Jump),
        (366_667, false, ActionClass::Jump),
        (1_200_000, true, ActionClass::Jump),
        (1_233_333, false, ActionClass::Jump),
        (2_666_666, true, ActionClass::Interact),
        (2_700_000, false, ActionClass::Interact),
    ];
    let mut sim = Sim::base(Body::at(0.0));
    sim.focus = Some(Focus { target: TargetId(1), tag: TagId::of("lever") });
    let mut input = InputSampler::new();
    let mut log = Vec::new();
    let (mut next_event, mut ticks) = (0, 0u64);
    let frame_us = 1_000_000 / fps;
    let mut now = 0u64;
    while now < 3_000_000 {
        while next_event < script.len() && script[next_event].0 <= now {
            let (_, down, c) = script[next_event];
            if down { input.press(c) } else { input.release(c) }
            next_event += 1;
        }
        while (ticks + 1) * 1_000_000 / 60 <= now {
            ticks += 1;
            let cmd = input.sample(Tick(0), None);
            let out = sim.run(cmd);
            log.push((out.tick.0, out.rule, out.launch.is_some()));
        }
        now += frame_us;
    }
    log.truncate(170);
    log
}

#[test]
fn identical_outcomes_at_30_60_144_fps() {
    let a = session(30);
    assert!(a.iter().filter(|e| e.2).count() >= 2, "both jumps (one from the jump buffer) fired");
    assert_eq!(a, session(60));
    assert_eq!(a, session(144));
}

#[test]
fn command_feed_orders_dedupes_and_repeats_then_goes_empty() {
    let mut feed = CommandFeed::new();
    let mut c = Command { player: PlayerId::new(2), stick: Vec2::new(0.0, 1.0), ..cmd_press(ActionClass::Guard) };
    c.tick = Tick(11);
    let mut c10 = c;
    c10.tick = Tick(10);
    feed.insert(c);
    feed.insert(c10);
    feed.insert(c); // redundant resend
    assert_eq!(feed.take(Tick(10)).tick, Tick(10));
    assert_eq!(feed.take(Tick(11)), c);
    feed.insert(c10); // late, already taken
    for t in 12..12 + u32::from(REPEAT_MISSING_TICKS) {
        let r = feed.take(Tick(t));
        assert_eq!((r.tick, r.stick), (Tick(t), c.stick), "repeat the stick and view");
        assert!(r.held(ActionClass::Guard) && !r.pressed(ActionClass::Guard), "held stays, no new presses");
    }
    let r = feed.take(Tick(18));
    assert_eq!((r.stick, r.buttons, r.player), (Vec2::ZERO, ButtonEdges::default(), PlayerId::new(2)));
}

// ---- Net readiness: serde, determinism -------------------------------------------------

#[test]
fn state_command_and_events_round_trip_through_postcard() {
    let mut sim = combat();
    attack(&mut sim);
    sim.press(ActionClass::Dodge);
    sim.state.timers.redo.push((RuleKey::of("dodge"), Tick(99)));
    let bytes = postcard::to_allocvec(&sim.state).unwrap();
    assert!(bytes.len() < 64, "snapshot stays small: {} bytes", bytes.len());
    assert_eq!(postcard::from_bytes::<ActionState>(&bytes).unwrap(), sim.state);
    let cmd = Command { tick: Tick(5), player: PlayerId::new(3), stick: Vec2::new(0.5, -0.5), lock_request: LockRequest::Next(LockSide::Right), ..cmd_press(ActionClass::Up) };
    assert_eq!(postcard::from_bytes::<Command>(&postcard::to_allocvec(&cmd).unwrap()).unwrap(), cmd);
    let ev = sim.out.events.clone();
    assert_eq!(postcard::from_bytes::<Vec<ActionEvent>>(&postcard::to_allocvec(&ev).unwrap()).unwrap(), ev);
    let rule = base().iter().next().unwrap().rule.clone();
    assert_eq!(ron::from_str::<MoveRule>(&ron::to_string(&rule).unwrap()).unwrap(), rule);
}

#[test]
fn same_commands_give_bit_identical_states() {
    let run = || {
        let mut sim = combat();
        let mut snaps = Vec::new();
        for t in 0..200u16 {
            let mut cmd = Command { stick: Vec2::new((f32::from(t) * 0.1).sin(), 1.0) * 0.8, ..Command::default() };
            for (k, c) in [(3, ActionClass::Jump), (7, ActionClass::Light), (11, ActionClass::Dodge), (13, ActionClass::Sneak)] {
                if t % k == 0 {
                    cmd.buttons.pressed.insert(c);
                }
            }
            sim.run(cmd);
            snaps.push(postcard::to_allocvec(&sim.state).unwrap());
        }
        snaps
    };
    assert_eq!(run(), run());
}

#[test]
fn rule_keys_are_stable_fnv1a() {
    // Pinned: keys go on the wire and into saves, so the hash must never change.
    assert_eq!(fnv1a32(b""), 0x811c_9dc5);
    assert_eq!(fnv1a32(b"a"), 0xe40c_292c);
    assert_eq!(ClockTime::from_secs(0.4), ClockTime::from_ticks(24));
}

/// Flat ground at y = 0 for the real mover.
struct FlatGround;

impl sf_controller::HeightSurface for FlatGround {
    fn height(&self, _p: sf_coords::WorldPos) -> Option<f32> {
        Some(0.0)
    }
    fn normal(&self, _p: sf_coords::WorldPos) -> Option<Vec3> {
        Some(Vec3::Y)
    }
    fn raycast(&self, origin: sf_coords::WorldPos, dir: Vec3, max: f32) -> Option<(f32, Vec3)> {
        let t = -sf_coords::WorldPos::ORIGIN.delta_f32(origin).y / dir.y;
        (dir.y.abs() > 1e-6 && (0.0..=max).contains(&t)).then_some((t, Vec3::Y))
    }
}

#[test]
fn a_jump_launch_flies_the_real_mover_to_its_apex() {
    use sf_controller::{KinematicMover, Locomotion, MoveInput, MoverParams, RootMotion, TerrainProbe};
    let mut sim = Sim::base(Body::at(0.0));
    sim.idle();
    let out = sim.press(ActionClass::Jump).clone();
    let (probe, params) = (TerrainProbe(FlatGround), MoverParams::default());
    let mut loco = Locomotion::new(sf_coords::WorldPos::ORIGIN, 0.0);
    let mut mover = KinematicMover::new();
    let mut step = |loco: &mut Locomotion| mover.step(MoveInput { loco, intent: out.intent, params: &params, root: RootMotion::default() }, &probe, DT);
    step(&mut loco);
    assert!(loco.grounded.is_some());
    // The shell's whole mapping of `ActionOutput::launch`.
    loco.launch(out.launch.expect("launch"));
    let (mut apex, mut ticks) = (0.0f32, 0);
    while ticks < 120 {
        step(&mut loco);
        ticks += 1;
        apex = apex.max(sf_coords::WorldPos::ORIGIN.delta_f32(loco.position).y);
        if loco.grounded.is_some() {
            break;
        }
    }
    // Jump by height: the base rule asks for a 1 m apex.
    assert!((apex - 1.0).abs() < 0.02 && loco.grounded.is_some() && ticks > 50, "apex {apex} after {ticks} ticks");
}

// ---- First-person look limits (MoveRule.look) --------------------------------------------

/// `look` holds while the move is committed and lifts when `Cancel(Move)` opens or the chain
/// ends; a rule without `look`, or an unrestricted one, never limits; bad numbers are load errors.
#[test]
fn look_limits_hold_until_cancel_move_and_only_with_look() {
    let text = r#"[
        (id: "swing", kind: Combat, category: Attack, slots: ["atk"], entry: (classes: [Light]),
         look: Some((yaw: 45.0, pitch: (-45.0, 20.0), ease: 0.1))),
        (id: "plain", kind: Combat, category: Attack, slots: ["atk"], entry: (classes: [Light])),
        (id: "loop", kind: Combat, category: Guard, slots: ["loop"], entry: (classes: [Guard]), windows: Unrestricted,
         look: Some((yaw: 45.0, pitch: (-45.0, 20.0)))),
    ]"#;
    let rules = RuleSetBuilder::new().add_ron(&Origin::Framework, &BASE_RULES).add_ron(&Origin::Mod("C".into()), text).build().unwrap();
    let atk = SlotInfo::once(0.8)
        .with(Window::secs(WindowKind::Cancel(ClassSet::of(&[ActionClass::Light])), 0.3, 0.8))
        .with(Window::secs(WindowKind::Cancel(ClassSet::of(&[ActionClass::Move])), 0.5, 0.8));
    let slots = SlotTable::new().with("atk", atk).with("loop", SlotInfo::looping());
    let at = |id: &str, t: f32| rules.get(RuleKey::of(id)).unwrap().look_at(&slots, ClockTime::from_secs(t));
    let want = LookRule { yaw: 45.0, pitch: (-45.0, 20.0), ease: 0.1 };
    for t in [0.0, 0.29, 0.31, 0.49] {
        assert_eq!(at("swing", t), Some(want), "committed at {t}");
    }
    for t in [0.5, 0.79, 0.8, 2.0] {
        assert_eq!(at("swing", t), None, "released at {t}");
    }
    assert_eq!(at("plain", 0.1), None, "no look, no limits");
    assert_eq!(at("loop", 0.1), None, "an unrestricted move cancels Move from its start");

    for bad in ["(yaw: 0.0, pitch: (-10.0, 10.0))", "(yaw: 200.0, pitch: (-10.0, 10.0))", "(yaw: 45.0, pitch: (10.0, -10.0))", "(yaw: 45.0, pitch: (-95.0, 0.0))", "(yaw: 45.0, pitch: (0.0, 0.0), ease: -1.0)"] {
        let r = format!(r#"[(id: "x", kind: Combat, category: Attack, slots: ["atk"], entry: (classes: [Light]), look: Some({bad}))]"#);
        let errors = RuleSetBuilder::new().add_ron(&Origin::Framework, &BASE_RULES).add_ron(&Origin::Mod("C".into()), &r).build().unwrap_err();
        assert!(errors.iter().any(|e| e.message.starts_with("look:")), "{bad}: {errors:?}");
    }
}

// ---- Swimming (swimming.md SW-4) ---------------------------------------------------------

/// A body 2 m under a water surface at y = 0 (the stand-in floats: no gravity in water).
fn swimmer() -> Sim {
    let mut body = Body::at(-2.0);
    body.grounded = false;
    body.water = 0.0;
    Sim::base(body)
}

#[test]
fn a_swimming_body_runs_the_swim_rule_never_a_fall() {
    let mut sim = swimmer();
    for _ in 0..120 {
        let out = sim.idle();
        assert!(!started(out, "air.fall"), "a swimmer never falls (tick {})", out.tick.0);
        assert_eq!(sim.rule(), RuleKey::of("loco.swim"));
    }
    let stroke = Command { stick: Vec2::new(0.0, 1.0), ..Command::default() };
    for _ in 0..60 {
        sim.run(stroke);
        assert_eq!(sim.rule(), RuleKey::of("loco.swim"));
    }
}

#[test]
fn a_jump_into_water_ends_the_jump_with_no_landing() {
    let mut body = Body::at(0.0);
    body.edge = -1.0; // standing on the quay's lip: the pit (and the water in it) under the jump
    body.water = -0.5;
    let mut sim = Sim::base(body);
    let wait = Command::default();
    let mut jump = wait;
    jump.buttons.pressed.insert(ActionClass::Jump);
    jump.buttons.held.insert(ActionClass::Jump);
    assert!(sim.run(jump).launch.is_some(), "the jump launches from the quay");
    assert_eq!(sim.rule(), RuleKey::of("air.jump"));
    let mut entered = false;
    for _ in 0..300 {
        let wet = sim.body.swims();
        let out = sim.run(wait).clone();
        if !wet {
            assert_eq!(sim.rule(), RuleKey::of("air.jump"), "the jump holds through the air");
            continue;
        }
        assert!(out.events.iter().any(|e| e.kind == EventKind::MoveEnd(RuleKey::of("air.jump"))), "{:?}", out.events);
        assert_eq!(sim.rule(), RuleKey::of("loco.swim"));
        assert!(!out.events.iter().any(|e| e.kind == EventKind::Land), "water entry is no landing");
        assert!(!started(&out, "land.normal") && !started(&out, "land.hard"), "no landing band in water: {:?}", out.events);
        entered = true;
        break;
    }
    assert!(entered, "the jump reaches the water");
}

#[test]
fn a_jump_press_while_swimming_is_latched_and_starts_no_jump() {
    let mut sim = swimmer();
    sim.idle();
    let out = sim.press(ActionClass::Jump).clone();
    assert!(out.launch.is_none());
    assert!(!started(&out, "air.jump"));
    assert!(sim.state.timers.jump_pressed.is_none(), "not the air jump buffer");
    // Latched and fired: the jump rule refuses it on its states (a swim-state Jump rule could take it).
    assert!(out.refusals.contains(&Refusal { rule: RuleKey::of("air.jump"), reason: Refused::State }), "{:?}", out.refusals);
    assert_eq!(sim.rule(), RuleKey::of("loco.swim"));
}

#[test]
fn walking_off_a_ledge_into_water_has_no_coyote_jump() {
    let n = u32::from(CharacterParams::default().coyote_ticks);
    let mut body = Body::at(0.0);
    body.edge = 0.2;
    body.water = -0.01;
    let mut sim = Sim::base(body);
    let walk = Command { stick: Vec2::new(0.0, 1.0), ..Command::default() };
    while sim.body.grounded {
        sim.run(walk);
    }
    let off = sim.tick.0 + 1; // first tick the step senses the air
    while !sim.body.swims() {
        sim.run(walk);
    }
    let out = sim.press(ActionClass::Jump).clone();
    assert!(out.tick.0 - off < n, "the press falls inside the coyote window ({} ticks)", out.tick.0 - off);
    assert!(out.launch.is_none(), "no coyote jump from the water");
    assert_eq!(sim.rule(), RuleKey::of("loco.swim"));
}

#[test]
fn sneak_held_in_water_is_no_sneak_gait() {
    let mut sim = swimmer();
    let mut dive = Command::default();
    dive.buttons.held.insert(ActionClass::Sneak);
    assert_ne!(sim.run(dive).intent.gait, sf_controller::Gait::Sneak);
    assert_eq!(sim.state.mode.mode, Mode::Normal);
    let mut stroke = Command { stick: Vec2::new(0.0, 1.0), ..Command::default() };
    stroke.buttons.held.insert(ActionClass::Sneak);
    assert_ne!(sim.run(stroke).intent.gait, sf_controller::Gait::Sneak);
    assert_eq!(sim.state.mode.mode, Mode::Normal);
}

// ---- Dive and pitch steering (swimming.md SW-5) ------------------------------------------

/// A swimmer whose feet are `depth` under the swim top (the stand-in's water surface at y = 0).
fn swimmer_at(depth: f32) -> Sim {
    let mut body = Body::at(-depth);
    body.grounded = false;
    body.water = 0.0;
    Sim::base(body)
}

fn held(classes: &[ActionClass]) -> Command {
    let mut cmd = Command::default();
    for &c in classes {
        cmd.buttons.held.insert(c);
    }
    cmd
}

/// Forward along the view (yaw 0 = +Z), looking 45 degrees down.
fn forward_looking_down() -> Command {
    Command { stick: Vec2::new(0.0, 1.0), view: ViewDir { yaw: 0.0, pitch: -std::f32::consts::FRAC_PI_4 }, ..Command::default() }
}

fn planar(v: Vec3) -> f32 {
    Vec2::new(v.x, v.z).length()
}

#[test]
fn at_the_top_sneak_held_dives_with_no_stick() {
    let mut sim = swimmer_at(0.1);
    let v = sim.run(held(&[ActionClass::Sneak])).intent.desired_velocity;
    assert!(v.y < 0.0, "Sneak held dives: {v}");
    assert!(planar(v) < 1e-6, "no stick, no stroke: {v}");
}

#[test]
fn at_the_top_the_view_pitch_does_not_steer() {
    let mut sim = swimmer_at(0.1);
    let v = sim.run(forward_looking_down()).intent.desired_velocity;
    assert!(planar(v) > 1.0, "the stroke goes forward: {v}");
    assert!(v.y.abs() < 1e-6, "no accidental dive at the surface: {v}");
}

#[test]
fn under_the_top_the_stroke_follows_the_view_pitch() {
    let mut sim = swimmer_at(1.0);
    let v = sim.run(forward_looking_down()).intent.desired_velocity;
    assert!(planar(v) > 1.0, "{v}");
    assert!((v.y / planar(v) + 1.0).abs() < 1e-3, "45 degrees down: {v}");
}

#[test]
fn jump_and_sneak_held_together_neither_rise_nor_dive() {
    let mut sim = swimmer_at(1.0);
    assert!(sim.run(held(&[ActionClass::Jump, ActionClass::Sneak])).intent.desired_velocity.y.abs() < 1e-6, "both held: neither");
    assert!(sim.run(held(&[ActionClass::Jump])).intent.desired_velocity.y > 0.0, "Jump held rises");
}

#[test]
fn on_land_the_swim_keys_and_the_pitch_do_nothing() {
    let mut sim = Sim::base(Body::at(0.0));
    let mut cmd = forward_looking_down();
    cmd.buttons.held.insert(ActionClass::Sneak);
    let v = sim.run(cmd).intent.desired_velocity;
    assert!(v.y.abs() < 1e-6, "{v}");
    assert!(planar(v) > 0.5, "{v}");
}

// ---- Physics owner (C2c) ------------------------------------------------------------------

#[test]
fn a_physics_owner_needs_a_hand_back_exit_and_only_it_takes_one() {
    let load = |r: &str| RuleSetBuilder::new().add_ron(&Origin::Framework, &BASE_RULES).add_ron(&Origin::Mod("C".into()), r).build();
    let up = r#"(id: "up", kind: Forced, category: Forced, slots: ["up"])"#;
    let good = format!(r#"[(id: "down", kind: Forced, category: Forced, slots: ["down"], owner: Physics, exits: [(on: HandBack, to: Rule("up"))]), {up}]"#);
    assert!(load(&good).is_ok(), "{:?}", load(&good).err());
    let no_exit = format!(r#"[(id: "down", kind: Forced, category: Forced, slots: ["down"], owner: Physics), {up}]"#);
    let errors = load(&no_exit).unwrap_err();
    assert!(errors.iter().any(|e| e.message.starts_with("a Physics owner needs")), "{errors:?}");
    let no_slot = format!(r#"[(id: "down", kind: Forced, category: Forced, owner: Physics, exits: [(on: HandBack, to: Rule("up"))]), {up}]"#);
    assert!(load(&no_slot).unwrap_err().iter().any(|e| e.message.starts_with("a Physics owner needs")));
    let clip = format!(r#"[(id: "down", kind: Forced, category: Forced, slots: ["down"], exits: [(on: HandBack, to: Rule("up"))]), {up}]"#);
    assert!(load(&clip).unwrap_err().iter().any(|e| e.message == "exit on HandBack needs a Physics owner"));
}
