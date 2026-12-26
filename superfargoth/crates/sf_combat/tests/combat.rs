//! Headless combat tests (combat.md "Tests"): scripted `Command` streams through
//! `sf_action::step` + `sf_combat::step` on `data/test_sword.ron`, with synthetic slots,
//! straight-line socket tracks for the blade and a straight-line root track for the roll.
//!
//! Logic keeps exact assertions (timing in ticks, contact order, costs, refusals); feel numbers are
//! printed by the `#[ignore = "measurement: ..."]` tests.

// Exact float asserts are the point (pool arithmetic, times on the 60 Hz grid); tick counts print
// as seconds.
#![allow(clippy::float_cmp, clippy::cast_precision_loss)]

#[path = "combat/draw.rs"]
mod draw;
#[path = "combat/lean.rs"]
mod lean;

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use glam::{Quat, Vec2, Vec3};
use sf_action::{
    ActionClass, ActionEvent, ActionOutput, ActionState, BASE_RULES, CharacterId, CharacterParams, Command, EventKind, InputSampler, LoadClass, Origin,
    RATE_ONE, Refused, RootPath, RuleKey, RuleSet, RuleSetBuilder, Sense, SlotInfo, SlotKey, SlotTable, StepCtx, SwimSense, TagId, TapHold, TargetId,
    Tick, ViewDir,
};
use sf_anim::{RootPose, SocketTrack, Trs};
use sf_camera::{Candidate, SoftAimParams};
use sf_coords::WorldPos;
use sf_combat::{
    At, Body, CombatCtx, CombatEvent, CombatOutput, CombatRules, CompiledSheet, Contact, DamageSplit, DamageType, DefenderState, Defense, HitMask, FightState, Fighter, HitStop, HurtShape,
    GuardResult, Movesets, Offense, Outcome, Pool, PoolDelta, RegenState, Side, SocketSource, SocketTracks, SoftAimInput, StandardRules, Swing, SwingPlan, Tier, Unit, Vitals, WhiffReason, gate,
    load, packet_sum, soft_aim_axis, update_soft_aim,
};

const SHEET: &str = include_str!("data/test_sword.ron");
const DT: f32 = 1.0 / 60.0;
const BLADE_Y: f32 = 1.2;
const BLADE_Z: f32 = 0.3;

/// Synthetic clip lengths (clip seconds).
const CLIPS: &[(&str, f32)] = &[
    ("attack.test.light1", 0.5),
    ("attack.test.light1_rec", 0.5),
    ("attack.test.light2", 0.9),
    ("attack.test.light3", 1.0),
    ("attack.test.thrust", 0.8),
    ("dodge.test.roll", 1.0),
    ("dodge.test.roll.left", 1.0),
    ("dodge.test.roll.mid", 1.0),
    ("dodge.test.roll.heavy", 1.0),
    ("react.test.small.front", 0.4),
    ("react.test.medium.front", 0.6),
    ("guard.test.raise", 0.2),
    ("guard.test.idle", 0.5),
    ("react.test.guard.break", 0.8),
    ("react.test.down", 1.0),
    ("react.test.get_up", 1.2),
    ("dodge.test.backstep", 0.6),
    ("use.test.drink", 1.4),
    ("shoot.test.draw", 1.0),
    ("shoot.test.hold", 0.1),
    ("shoot.test.loose", 0.3),
];

/// Roll root track: straight ahead over the clip.
const ROLL_CLIP_DIST: f32 = 3.0;

fn clip_len(slot: &str) -> Option<f32> {
    CLIPS.iter().find(|(s, _)| *s == slot).map(|&(_, l)| l)
}

fn sheet() -> CompiledSheet {
    load(SHEET, &clip_len).expect("test sheet loads")
}

/// A straight line from the origin to `to` (clip axes: +Z forward, +X left) over `len` seconds.
struct Line {
    len: f32,
    to: Vec3,
}

impl RootPath for Line {
    fn duration(&self) -> f32 {
        self.len
    }

    fn root_at(&self, t: f32) -> RootPose {
        RootPose::new(self.to * (t / self.len).clamp(0.0, 1.0), 0.0)
    }
}

fn blade_at(x: f32) -> Trs {
    Trs { translation: Vec3::new(x, BLADE_Y, BLADE_Z), ..Trs::IDENTITY }
}

fn ramp(t: f32, a: f32, b: f32, from: f32, to: f32) -> f32 {
    from + (to - from) * ((t - a) / (b - a)).clamp(0.0, 1.0)
}

/// Straight-line socket tracks: a horizontal slash crosses x = 0 (the blade points forward, +Z);
/// the thrust holds the blade straight ahead.
fn sockets() -> HashMap<SlotKey, SocketTrack> {
    let mut m = HashMap::new();
    let mut add = |slot: &str, f: &dyn Fn(f32) -> f32| {
        m.insert(SlotKey::of(slot), SocketTrack::from_fn(clip_len(slot).unwrap(), 60.0, |t| blade_at(f(t))));
    };
    add("attack.test.light1", &|t| ramp(t, 0.18, 0.32, -1.0, 1.0));
    add("attack.test.light1_rec", &|_| 1.0);
    add("attack.test.light2", &|t| ramp(t, 0.20, 0.34, 1.0, -1.0));
    add("attack.test.light3", &|t| if t < 0.35 { ramp(t, 0.18, 0.30, -1.0, 1.0) } else { ramp(t, 0.40, 0.52, 1.0, -1.0) });
    add("attack.test.thrust", &|_| 0.0);
    m
}

/// Loco slots as in `sf_action`'s tests, the sheet's slots, the roll's root track (unless the
/// character rolls in place).
fn slot_table(sheet: &CompiledSheet, roll_root: bool) -> SlotTable {
    let base = SlotTable::new()
        .with("loco.move", SlotInfo::looping())
        .with("air.fall", SlotInfo::looping())
        .with("air.jump", SlotInfo::once(0.3))
        .with("air.land.normal", SlotInfo::once(0.25))
        .with("air.land.hard", SlotInfo::once(0.5));
    let t = sheet.fill(base);
    if roll_root {
        t.with_root("dodge.test.roll", Arc::new(Line { len: 1.0, to: Vec3::Z * ROLL_CLIP_DIST }))
            .with_root("dodge.test.roll.left", Arc::new(Line { len: 1.0, to: Vec3::X * ROLL_CLIP_DIST }))
            .with_root("dodge.test.roll.mid", Arc::new(Line { len: 1.0, to: Vec3::Z * ROLL_CLIP_DIST }))
            .with_root("dodge.test.roll.heavy", Arc::new(Line { len: 1.0, to: Vec3::Z * ROLL_CLIP_DIST }))
    } else {
        t
    }
}

fn rule_set(sheet: &CompiledSheet) -> RuleSet {
    let mut b = RuleSetBuilder::new();
    b.add_ron(&Origin::Framework, &BASE_RULES);
    sheet.add_rules(&mut b, &Origin::Mod("test".into()));
    b.build().expect("rules build")
}

struct Actor {
    fighter: Fighter,
    fight: FightState,
    state: ActionState,
    out: ActionOutput,
    body: Body,
    slots: SlotTable,
    /// Lock-on target (actor index): its position goes out as `Sense::lock_target`.
    lock: Option<usize>,
    /// Picks its attacks' soft-aim target (`sf_combat::update_soft_aim`) among the other actors.
    soft_aim: bool,
    /// Swimming (`Sense::swim`; not grounded while set): the mover's swim mode, as the shell senses it.
    swim: Option<SwimSense>,
    /// (tick, event) of every action event.
    events: Vec<ActionEvent>,
    /// The physics layer hands the body back on the next tick (`Sense::handed_back`; C2c).
    hand_back: bool,
    /// The body's load class (`Sense::load`; C27).
    load: LoadClass,
    variant: Option<TagId>,
    /// A player character (C28 damage scales).
    player: bool,
    assists: sf_combat::difficulty::Assists,
    /// Whom it fights, when no player.
    foe: Option<CharacterId>,
    /// `Unit::lying`.
    lying: Option<Vec<(Vec3, Vec3, f32)>>,
}

struct World {
    sheet: CompiledSheet,
    rules: RuleSet,
    movesets: Movesets,
    sockets: Box<dyn SocketSource>,
    params: CharacterParams,
    combat: Box<dyn CombatRules>,
    actors: Vec<Actor>,
    tick: Tick,
    /// The active difficulty row (C28).
    difficulty: Option<sf_combat::difficulty::DifficultyRow>,
    /// Whether and how fast fighters lean into their swings (default: never).
    lean: sf_combat::LeanRules,
    /// Every combat event with its tick, but whiffs.
    log: Vec<(Tick, CombatEvent)>,
    /// Every whiff (diagnostics) with its tick.
    whiffs: Vec<(Tick, CombatEvent)>,
    /// Shots that land on the next step.
    shots: Vec<sf_combat::ShotContact>,
}

fn loco() -> RuleKey {
    RuleKey::of("loco")
}

impl World {
    fn new(combat: Box<dyn CombatRules>) -> Self {
        Self::with_sheet(combat, &sheet())
    }

    fn with_sheet(combat: Box<dyn CombatRules>, sheet: &CompiledSheet) -> Self {
        let sheet = sheet.clone();
        let rules = rule_set(&sheet);
        let mut movesets = Movesets::default();
        movesets.insert(sheet.clone());
        Self { sheet, rules, movesets, sockets: Box::new(sockets()), params: CharacterParams::default(), combat, actors: Vec::new(), tick: Tick(0), difficulty: None, lean: sf_combat::LeanRules::default(), log: Vec::new(), whiffs: Vec::new(), shots: Vec::new() }
    }

    fn standard() -> Self {
        Self::new(Box::new(StandardRules::default()))
    }

    /// Adds a fighter at `pos` facing `yaw` (0 faces +Z); returns its index.
    fn spawn(&mut self, pos: Vec3, yaw: f32) -> usize {
        let i = self.actors.len();
        let mut state = ActionState::new(loco());
        state.mode.moveset = Some(self.sheet.key);
        let fighter = Fighter {
            id: CharacterId(100 + i as u64),
            moveset: self.sheet.key,
            vitals: Vitals { health: Pool::full(100.0), stamina: Pool::full(100.0), poise: None },
            weapon: self.sheet.weapon,
            hurt: HurtShape::from_capsule(0.4, 1.8),
            offense: Offense { attack: 10.0 },
            defense: Defense { absorb: 0.0, guard_absorb: 0.0, guard_stability: 0.0 },
            hostile: true,
            min_tier: Tier::Small,
            poise: sf_combat::PoiseSpec::default(),
        };
        self.actors.push(Actor {
            fighter,
            fight: FightState::default(),
            state,
            out: ActionOutput::default(),
            body: Body::at(pos, yaw),
            slots: slot_table(&self.sheet, true),
            lock: None,
            soft_aim: false,
            swim: None,
            events: Vec::new(),
            hand_back: false,
            load: LoadClass::Light,
            variant: None,
            player: false,
            assists: sf_combat::difficulty::Assists::default(),
            foe: None,
            lying: None,
        });
        i
    }

    /// Attacker at the origin facing +Z, a dummy `dist` ahead facing it; settled in Loco.
    fn duel(dist: f32) -> Self {
        let mut w = Self::standard();
        w.spawn(Vec3::ZERO, 0.0);
        w.spawn(Vec3::new(0.0, 0.0, dist), std::f32::consts::PI);
        w.settle();
        w
    }

    fn settle(&mut self) {
        for _ in 0..5 {
            self.idle();
        }
        for a in &self.actors {
            assert_eq!(a.state.mov, loco());
        }
    }

    fn key(&self, mov: &str) -> RuleKey {
        self.sheet.rule_key(mov)
    }

    /// One fixed tick: gate -> `sf_action::step` -> flat-ground mover -> `sf_combat::step`.
    /// `cmds[i]` drives actor `i` (missing: idle).
    fn run(&mut self, cmds: &[Command]) -> CombatOutput {
        self.tick = self.tick.next();
        let tick = self.tick;
        let locks: Vec<Option<Vec3>> = self.actors.iter().map(|a| a.lock.map(|j| self.actors[j].body.pos - a.body.pos)).collect();
        let aims: Vec<(TargetId, Vec3)> = self.actors.iter().map(|a| (TargetId(a.fighter.id.0), a.body.pos)).collect();
        let soft = SoftAimParams::default();
        for (i, a) in self.actors.iter_mut().enumerate() {
            let mut cmd = cmds.get(i).copied().unwrap_or_default();
            cmd.tick = tick;
            let refused = gate(&*self.combat, &a.fighter, &a.fight);
            let soft_target = a.soft_aim.then(|| {
                let at = |p: Vec3| WorldPos::ORIGIN.offset(p + Vec3::Y * 1.3);
                let candidates: Vec<_> = aims.iter().enumerate().filter(|&(j, _)| j != i).map(|(_, &(id, p))| Candidate { id, pos: at(p), los: true }).collect();
                let input = SoftAimInput { origin: at(a.body.pos), axis_yaw: soft_aim_axis(&cmd, a.body.yaw, self.params.deadzone), candidates: &candidates, locked: locks[i].is_some() };
                let target = update_soft_aim(&mut a.fight, &a.state, &input, &soft)?;
                aims.iter().find(|t| t.0 == target).map(|t| t.1 - a.body.pos)
            });
            let sense = Sense {
                grounded: a.swim.is_none(),
                yaw: a.body.yaw,
                refused,
                lock_target: locks[i],
                soft_target: soft_target.flatten(),
                swim: a.swim,
                handed_back: std::mem::take(&mut a.hand_back),
                load: a.load,
                variant: a.variant,
                ..Sense::default()
            };
            let ctx = StepCtx { rules: &self.rules, slots: &a.slots, params: &self.params, source: a.fighter.id };
            sf_action::step(&ctx, &mut a.state, &cmd, &sense, &mut a.out);
            a.events.extend(a.out.events.iter().copied());
            a.body.prev_pos = a.body.pos;
            a.body.prev_yaw = a.body.yaw;
            a.body.pos += a.out.intent.desired_velocity * DT;
            if let Some(c) = a.out.clip {
                a.body.pos += c.delta;
                a.body.yaw = c.yaw;
            }
        }
        let ctx = CombatCtx { tick, movesets: &self.movesets, sockets: &*self.sockets, difficulty: self.difficulty.as_ref(), assist: sf_combat::difficulty::AssistTuning::default(), lean: self.lean, shots: &std::mem::take(&mut self.shots), trace: false };
        let mut units: Vec<Unit<'_>> = self
            .actors
            .iter_mut()
            .enumerate()
            .map(|(i, a)| Unit { fighter: &mut a.fighter, fight: &mut a.fight, action: &mut a.state, output: &a.out, body: a.body, lying: a.lying.as_deref(), swing_pitch: cmds.get(i).and_then(|c| c.swing_pitch), player: a.player, assists: a.assists, foe: a.foe })
            .collect();
        let mut out = CombatOutput::default();
        sf_combat::step(&ctx, &mut units, &*self.combat, &mut out);
        for &e in &out.events {
            if matches!(e, CombatEvent::Whiff { .. }) { self.whiffs.push((tick, e)) } else { self.log.push((tick, e)) }
        }
        out
    }

    fn idle(&mut self) -> CombatOutput {
        self.run(&[])
    }

    /// Actor 0 presses `c` this tick.
    fn press(&mut self, c: ActionClass) -> CombatOutput {
        self.run(&[press(c)])
    }

    fn started(&self, i: usize, mov: RuleKey) -> bool {
        self.actors[i].out.started && self.actors[i].state.mov == mov
    }

    /// Runs idle ticks until actor `i` is back in Loco (at most `max`).
    fn until_loco(&mut self, i: usize, max: u32) {
        for _ in 0..max {
            if self.actors[i].state.mov == loco() {
                return;
            }
            self.idle();
        }
        panic!("actor {i} not back in Loco after {max} ticks");
    }

    fn landings(&self) -> Vec<(Tick, CharacterId, CharacterId, u8)> {
        self.log
            .iter()
            .filter_map(|&(t, e)| match e {
                CombatEvent::HitLanded { attacker, defender, hit, .. } => Some((t, attacker, defender, hit)),
                _ => None,
            })
            .collect()
    }
}

fn press(c: ActionClass) -> Command {
    let mut cmd = Command::default();
    cmd.buttons.pressed.insert(c);
    cmd.buttons.held.insert(c);
    cmd
}

// ---------------------------------------------------------------------------------------------
// Sheet

#[test]
fn at_parses_seconds_integers_and_end() {
    let v: Vec<At> = ron::from_str("[0.25, 1, End]").unwrap();
    assert_eq!(v, vec![At::Secs(0.25), At::Secs(1.0), At::End]);
    let (a, b): (f32, At) = ron::from_str("(0.1, End)").unwrap();
    assert_eq!((a, b), (0.1, At::End));
    assert!(ron::from_str::<At>("Later").is_err());
    assert!(ron::from_str::<At>("()").is_err());
    for a in [At::Secs(0.5), At::End] {
        assert_eq!(ron::from_str::<At>(&ron::to_string(&a).unwrap()).unwrap(), a);
    }
}

#[test]
fn sheet_compiles_rules_slots_and_table() {
    let s = sheet();
    assert!(s.warnings.is_empty(), "{:?}", s.warnings);
    // Seven moves (the guard included), two reactions and the guard break.
    assert_eq!(s.rules.len(), 10);
    let rank = |m: &str| s.rules.iter().find(|r| r.id == format!("test_sword.{m}")).unwrap().rank;
    // Chain targets outrank the opener that could also take the press (light1, from Any).
    assert!(rank("light2") > rank("light1"));
    assert!(rank("light3") > rank("light1"));
    let l1 = &s.moves.moves[&s.rule_key("light1")];
    assert_eq!(l1.length.secs(), 1.0);
    assert_eq!(l1.regen_from.secs(), 0.80);
    assert_eq!(l1.hits.len(), 1);
    assert_eq!(l1.hits[0].stop, Some(0.05));
    let roll = &s.moves.moves[&s.rule_key("roll")];
    // 1 s clip at rate 1.25.
    assert_eq!(roll.length.secs(), 0.8);
    assert_eq!(roll.cost, 12.0);
    // The thrust row authors no stop: the hit feel table decides (C29).
    assert_eq!(s.moves.moves[&s.rule_key("thrust")].hits[0].stop, None);
    // Windows split per slot: light1's hit window lives in its first slot only.
    let slot = |n: &str| &s.slots.iter().find(|(k, _)| k == n).unwrap().1;
    let hit = |i: &SlotInfo| i.windows.iter().filter(|w| matches!(w.kind, sf_action::WindowKind::Hit(0))).count();
    assert_eq!(hit(slot("attack.test.light1")), 1);
    assert_eq!(hit(slot("attack.test.light1_rec")), 0);
    assert!(s.reactions.lookup(Tier::Small, Side::Back).is_some());
}

#[test]
fn sheet_load_errors_name_the_move() {
    let bad = SHEET.replace(r#"next: { Light: "light2" }"#, r#"next: { Light: "light9" }"#);
    let errs = load(&bad, &clip_len).unwrap_err();
    assert_eq!(errs.len(), 1, "{errs:?}");
    assert_eq!(errs[0].mov.as_deref(), Some("light1"));
    assert!(errs[0].message.contains("unknown move 'light9'"), "{}", errs[0]);
    // A chain into a move that doesn't take the class.
    let bad = SHEET.replace(r#"next: { Light: "light2" }"#, r#"next: { Light: "thrust" }"#);
    assert!(load(&bad, &clip_len).is_err());
}

/// BG-121: windows live on the slot, so two moves on one slot with different timing there are a load
/// error naming the later move (never the last one's windows silently shared); the same timing shares it.
#[test]
fn two_moves_on_one_slot_share_it_only_with_the_same_timing() {
    let shared = SHEET.replace(r#"slots: ["dodge.test.roll.left"]"#, r#"slots: ["dodge.test.roll"]"#);
    // `roll_left`'s i-frames end at 0.36 s, `roll`'s at 0.40 s: other windows on the one slot.
    let errs = load(&shared, &clip_len).unwrap_err();
    assert_eq!(errs.len(), 1, "{errs:?}");
    assert_eq!(errs[0].mov.as_deref(), Some("roll_left"));
    assert!(errs[0].message.contains("slot 'dodge.test.roll' is also played by 'roll'"), "{}", errs[0]);
    // Another length (rate) on the one slot is refused too.
    let rate = shared.replace(r#"slots: ["dodge.test.roll"], rate: 1.25, root_scale: 0.75, square_up: Lock"#, r#"slots: ["dodge.test.roll"], rate: 1.0, root_scale: 0.75, square_up: Lock"#);
    assert_ne!(rate, shared);
    assert!(load(&rate.replace("(0.02, 0.36, All)", "(0.02, 0.40, All)"), &clip_len).is_err());
    // The same timing: both moves play the slot, which the sheet lists once with that timing.
    let same = shared.replace("(0.02, 0.36, All)", "(0.02, 0.40, All)");
    let s = load(&same, &clip_len).expect("one slot, the same timing");
    let entries: Vec<_> = s.slots.iter().filter(|(n, _)| n == "dodge.test.roll").collect();
    assert_eq!(entries.len(), 1, "{entries:?}");
    let roll = s.moves.moves.get(&s.rule_key("roll")).unwrap();
    let left = s.moves.moves.get(&s.rule_key("roll_left")).unwrap();
    assert_eq!(roll.slots[0].key, left.slots[0].key);
    assert_eq!(entries[0].1.length, Some(roll.length));
}

/// C4w: a `Step` window (m, m, deg) reaches its slot in whole cm and degrees; bad numbers, two steps on one
/// move and a step spanning two slots are load errors naming the move.
#[test]
fn a_step_window_compiles_into_its_slot_and_bad_ones_are_refused() {
    let at = r"NoTurn(0.15, 0.32),";
    let with = |step: &str| SHEET.replacen(at, &format!("{at} {step}"), 1);
    let s = load(&with("Step(0.75, 1.1, 45.0, 0.10, 0.32),"), &clip_len).expect("sheet with a step compiles");
    let slot = |n: &str| &s.slots.iter().find(|(k, _)| k == n).unwrap().1;
    let steps = |i: &SlotInfo| i.windows.iter().filter_map(|w| matches!(w.kind, sf_action::WindowKind::Step { .. }).then_some((w.kind, w.start.secs(), w.end.secs()))).collect::<Vec<_>>();
    let got = steps(slot("attack.test.light1"));
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(got[0].0, sf_action::WindowKind::Step { max_cm: 75, stop_cm: 110, cone_deg: 45 });
    assert!((got[0].1 - 0.10).abs() < 1e-3 && (got[0].2 - 0.32).abs() < 1e-3, "{got:?}");
    assert!(steps(slot("attack.test.light1_rec")).is_empty());
    for bad in [
        "Step(-0.1, 1.1, 45.0, 0.10, 0.32),",
        "Step(0.75, 1.1, 200.0, 0.10, 0.32),",
        "Step(0.75, 1.1, 45.0, 0.10, 0.2), Step(0.75, 1.1, 45.0, 0.2, 0.32),",
        "Step(0.75, 1.1, 45.0, 0.10, 0.7),",
    ] {
        let errs = load(&with(bad), &clip_len).unwrap_err();
        assert_eq!(errs.len(), 1, "{bad}: {errs:?}");
        assert_eq!(errs[0].mov.as_deref(), Some("light1"));
        assert!(errs[0].message.starts_with("step:"), "{bad}: {}", errs[0]);
    }
}

/// A sheet move's `look` (bare, as authored) becomes its generated rule's `MoveRule.look`;
/// moves without one and reactions get none; bad numbers name the move.
#[test]
fn a_moves_look_limits_reach_its_rule() {
    let with = SHEET.replace(r#"next: { Light: "light2" }"#, r#"next: { Light: "light2" }, look: (yaw: 45.0, pitch: (-45.0, 20.0), ease: 0.1)"#);
    let s = load(&with, &clip_len).expect("sheet with look compiles");
    let look = |m: &str| s.rules.iter().find(|r| r.id == format!("test_sword.{m}")).unwrap().look;
    assert_eq!(look("light1"), Some(sf_action::LookRule { yaw: 45.0, pitch: (-45.0, 20.0), ease: 0.1 }));
    assert_eq!(look("light2"), None);
    assert_eq!(look("roll"), None);
    assert!(s.rules.iter().filter(|r| r.kind == sf_action::MoveKind::Forced).all(|r| r.look.is_none()), "reactions never limit");
    let bad = SHEET.replace(r#"next: { Light: "light2" }"#, r#"next: { Light: "light2" }, look: (yaw: 0.0, pitch: (-45.0, 20.0))"#);
    let errs = load(&bad, &clip_len).unwrap_err();
    assert_eq!(errs.len(), 1, "{errs:?}");
    assert_eq!(errs[0].mov.as_deref(), Some("light1"));
    assert!(errs[0].message.starts_with("look:"), "{}", errs[0]);
}

/// AN35: a reaction entry's rate sets its length, its free point opens the reaction's cancels to the end and starts
/// regeneration; a free point past the end plays out (a warning), bad numbers are errors.
#[test]
fn a_reaction_entry_plays_at_its_rate_and_frees_at_its_point() {
    use sf_action::{ClassSet, ClockTime, WindowKind};
    let with = SHEET.replace(
        r#"(Small, Front): (slot: "react.test.small.front")"#,
        r#"(Small, Front): (slot: "react.test.small.front", rate: 2.0, free: 0.1)"#,
    );
    let s = load(&with, &clip_len).expect("compiles");
    let key = s.reactions.lookup(Tier::Small, Side::Back).expect("small falls back to front");
    let spec = &s.moves.moves[&key];
    // 0.4 s at rate 2 = 0.2 s = 12 ticks; free at 0.1 s = 6 ticks.
    assert_eq!(spec.length, ClockTime::from_ticks(12));
    assert_eq!(spec.regen_from, ClockTime::from_ticks(6));
    assert!(spec.warp.is_uniform() && (spec.warp.first_rate() - 2.0).abs() < 1e-6);
    let info = &s.slots.iter().find(|(n, _)| n == "react.test.small.front").unwrap().1;
    assert_eq!(info.length, Some(ClockTime::from_ticks(12)));
    let w = info.windows.as_slice();
    let free = ClassSet::of(&sf_combat::REACTION_FREE);
    let got: Vec<_> = w.iter().map(|w| (w.kind, w.start, w.end)).collect();
    let (f, end) = (ClockTime::from_ticks(6), ClockTime::from_ticks(12));
    // Accepted and cancelling from the free point: a press there fires (C2c fix).
    assert_eq!(got, vec![(WindowKind::Accept(free), f, end), (WindowKind::Cancel(free), f, end)]);
    // The medium entry stays at rate 1 with no window: it plays out.
    let medium = &s.slots.iter().find(|(n, _)| n == "react.test.medium.front").unwrap().1;
    assert!(medium.windows.is_empty() && medium.length == Some(ClockTime::from_secs(0.6)));

    let past = SHEET.replace(r#"(Small, Front): (slot: "react.test.small.front")"#, r#"(Small, Front): (slot: "react.test.small.front", free: 0.4)"#);
    let s = load(&past, &clip_len).expect("compiles");
    assert_eq!(s.warnings, vec!["moveset 'test_sword': reaction 'react.small.front' frees at or past its end; it plays out".to_owned()]);
    assert!(s.slots.iter().find(|(n, _)| n == "react.test.small.front").unwrap().1.windows.is_empty());

    let bad = SHEET.replace(r#"(Small, Front): (slot: "react.test.small.front")"#, r#"(Small, Front): (slot: "react.test.small.front", rate: 0.0)"#);
    let errs = load(&bad, &clip_len).unwrap_err();
    assert_eq!(errs.len(), 1, "{errs:?}");
    assert!(errs[0].message.starts_with("reaction:"), "{}", errs[0]);
}

#[test]
fn a_dropped_slot_shortens_the_move_with_a_warning() {
    let s = load(SHEET, &|n| if n == "attack.test.light1_rec" { None } else { clip_len(n) }).unwrap();
    assert_eq!(s.warnings.len(), 1, "{:?}", s.warnings);
    assert_eq!(s.moves.moves[&s.rule_key("light1")].length.secs(), 0.5);
}

// ---------------------------------------------------------------------------------------------
// Chain, input, latency

#[test]
fn chain_fires_on_the_cancel_tick_and_wraps() {
    let mut w = World::duel(10.0);
    let (l1, l2, l3) = (w.key("light1"), w.key("light2"), w.key("light3"));
    // First response on the press tick from Loco.
    w.press(ActionClass::Light);
    assert!(w.started(0, l1));
    let refusals = &w.actors[0].out.refusals;
    assert!(refusals.iter().any(|r| r.rule == l2 && r.reason == Refused::Prev), "{refusals:?}");
    // A press inside Accept (0.10 s = tick 6) fires on Cancel(Light) (0.45 s = tick 27).
    for (mov, next, cancel) in [(l1, l2, 27), (l2, l3, 27), (l3, l1, 39)] {
        assert_eq!(w.actors[0].state.mov, mov);
        for k in 1..=cancel {
            let out = if k == 10 { w.press(ActionClass::Light) } else { w.idle() };
            assert!(out.events.is_empty());
            if k < cancel {
                assert_eq!(w.actors[0].state.mov, mov, "tick {k}");
            }
        }
        assert!(w.started(0, next), "{next:?} on the Cancel(Light) tick");
    }
    // Leaving the move resets the chain: back in Loco, Light opens with light1.
    w.until_loco(0, 120);
    w.press(ActionClass::Light);
    assert!(w.started(0, l1));
}

#[test]
fn a_press_before_accept_is_lost() {
    let mut w = World::duel(10.0);
    let l1 = w.key("light1");
    let seen = w.actors[0].events.len();
    w.press(ActionClass::Light);
    assert!(w.started(0, l1));
    for _ in 1..5 {
        w.idle();
    }
    // Tick 5: clock 5/60 s < Accept 0.10 s.
    w.press(ActionClass::Light);
    assert_eq!(w.actors[0].state.buffer.latched, sf_action::ClassSet::EMPTY);
    w.until_loco(0, 120);
    let starts = w.actors[0].events[seen..].iter().filter(|e| matches!(e.kind, EventKind::MoveStart(_))).count();
    // light1, then Loco.
    assert_eq!(starts, 2);
}

#[test]
fn dodge_starts_on_the_press_tick_from_loco() {
    let mut w = World::duel(10.0);
    w.press(ActionClass::Dodge);
    assert!(w.started(0, w.key("roll")));
}

/// Rolls toward `stick` (world x, z) from the duel start, locked on the dummy or not; returns the
/// started move, then the body's position and yaw once back in Loco.
fn roll_with(locked: bool, stick: Vec2) -> (RuleKey, Vec3, f32) {
    let mut w = World::duel(10.0);
    w.actors[0].lock = locked.then_some(1);
    let mut cmd = press(ActionClass::Dodge);
    cmd.stick = stick;
    w.run(&[cmd]);
    assert!(w.actors[0].out.started);
    let mov = w.actors[0].state.mov;
    w.until_loco(0, 120);
    (mov, w.actors[0].body.pos, w.actors[0].body.yaw)
}

#[test]
fn locked_side_stick_rolls_around_the_target_facing_it() {
    use std::f32::consts::PI;
    // The dummy is 10 m ahead (+Z); the attacker's left is +X. Root travel: 3 m clip x 0.75.
    let w = World::duel(10.0);
    let (mov, pos, yaw) = roll_with(true, Vec2::X);
    assert_eq!(mov, w.key("roll_left"));
    assert!((pos.x - 2.25).abs() < 0.05 && pos.z.abs() < 0.05, "tangential: {pos}");
    assert!(yaw.abs() < 1e-3, "faces the target: {yaw}");
    // No `Right` variant in the test sheet: the plain roll, squared up to the stick.
    let (mov, pos, _) = roll_with(true, -Vec2::X);
    assert_eq!(mov, w.key("roll"));
    assert!((pos.x + 2.25).abs() < 0.05, "{pos}");
    // Back stick: the plain roll turned away from the target (no back-roll clip).
    let (mov, pos, yaw) = roll_with(true, -Vec2::Y);
    assert_eq!(mov, w.key("roll"));
    assert!((pos.z + 2.25).abs() < 0.05, "{pos}");
    assert!((yaw.abs() - PI).abs() < 1e-3, "{yaw}");
}

#[test]
fn unlocked_side_stick_keeps_the_plain_roll_toward_the_stick() {
    let w = World::duel(10.0);
    let (mov, pos, yaw) = roll_with(false, Vec2::X);
    assert_eq!(mov, w.key("roll"));
    assert!((pos.x - 2.25).abs() < 0.05 && pos.z.abs() < 0.05, "{pos}");
    assert!((yaw - std::f32::consts::FRAC_PI_2).abs() < 1e-3, "{yaw}");
}

#[test]
fn locked_variants_rank_above_their_base_and_need_the_lock() {
    let s = sheet();
    let rule = |m: &str| s.rules.iter().find(|r| r.id == format!("test_sword.{m}")).unwrap();
    assert!(rule("roll_left").rank > rule("roll").rank);
    assert_eq!(rule("roll_left").entry.lock, Some(sf_action::StickSide::Left));
    assert_eq!(rule("roll_left").entry.from, rule("roll").entry.from);
    assert_eq!(rule("roll").entry.lock, None);
    let bad = SHEET.replace(r#"locked: { Left: "roll_left" }"#, r#"locked: { Left: "roll_up" }"#);
    let errs = load(&bad, &clip_len).unwrap_err();
    assert!(errs.iter().any(|e| e.message.contains("unknown move 'roll_up'")), "{errs:?}");
}

#[test]
fn tap_hold_dodge_and_sprint() {
    // Released after 17 held samples: Dodge on the release tick.
    let mut w = World::duel(10.0);
    let roll = w.key("roll");
    let mut input = InputSampler::new();
    let b = input.bind(TapHold::DODGE_SPRINT);
    input.press_shared(b);
    for k in 1..=17 {
        let cmd = input.sample(Tick(k), None);
        assert!(!cmd.pressed(ActionClass::Dodge) && !cmd.held(ActionClass::Sprint), "sample {k}");
        w.run(&[cmd]);
        assert_eq!(w.actors[0].state.mov, loco());
    }
    input.release_shared(b);
    let cmd = input.sample(Tick(18), None);
    assert!(cmd.pressed(ActionClass::Dodge));
    w.run(&[cmd]);
    assert!(w.started(0, roll));

    // Held 30 samples: Sprint from sample 18, never a Dodge.
    let mut w = World::duel(10.0);
    let mut input = InputSampler::new();
    let b = input.bind(TapHold::DODGE_SPRINT);
    input.press_shared(b);
    for k in 1..=31 {
        if k == 31 {
            input.release_shared(b);
        }
        let cmd = input.sample(Tick(k), None);
        assert!(!cmd.pressed(ActionClass::Dodge), "sample {k}");
        assert_eq!(cmd.held(ActionClass::Sprint), (18..=30).contains(&k), "sample {k}");
        w.run(&[cmd]);
        assert_ne!(w.actors[0].state.mov, roll);
    }
}

#[test]
fn refusals_name_the_moveset_and_prev() {
    let mut w = World::duel(10.0);
    w.actors[0].state.mode.moveset = None;
    w.press(ActionClass::Light);
    assert_eq!(w.actors[0].state.mov, loco());
    let r = &w.actors[0].out.refusals;
    assert!(r.iter().any(|r| r.rule == w.key("light1") && r.reason == Refused::Moveset), "{r:?}");
}

#[test]
fn difficulty_scales_damage_between_players_and_npcs_only() {
    // C28b: the story row's 0.5 to / 1.5 by the player, after the rules; a light1 deals 10.
    let story = sf_combat::difficulty::DifficultyTable::builtin().row("story").clone();
    for (row, attacker_player, defender_player, health) in [
        (None, false, true, 90.0),
        (Some(story.clone()), false, true, 95.0),
        (Some(story.clone()), true, false, 85.0),
        (Some(story.clone()), true, true, 90.0),
        (Some(story), false, false, 90.0),
    ] {
        let mut w = World::duel(1.0);
        w.difficulty = row;
        w.actors[0].player = attacker_player;
        w.actors[1].player = defender_player;
        w.press(ActionClass::Light);
        w.until_loco(0, 200);
        assert_eq!(w.landings().len(), 1);
        assert_eq!(w.actors[1].fighter.vitals.health.cur, health, "attacker player {attacker_player}, defender player {defender_player}");
    }
}

#[test]
fn a_foes_windup_runs_slower_by_the_difficulty_and_by_its_targets_assist() {
    use sf_combat::difficulty::{Assists, DifficultyTable};
    // The tick a light1 lands in, and the tick it is over in.
    let ticks = |row: &str, player: bool, slow: bool, aimed: bool| {
        let mut w = World::duel(1.0);
        w.difficulty = Some(DifficultyTable::builtin().row(row).clone());
        w.actors[0].player = player;
        w.actors[1].player = !player;
        // Its own assist never slows a swing, only its target's does.
        w.actors[0].assists.slow_windups = true;
        w.actors[1].assists = Assists { slow_windups: slow, ..Assists::default() };
        let from = w.tick.0;
        w.actors[0].foe = aimed.then_some(w.actors[1].fighter.id);
        w.press(ActionClass::Light);
        w.until_loco(0, 300);
        (w.landings()[0].0.0 - from, w.tick.0 - from)
    };
    let (hit, end) = ticks("normal", false, false, true);
    // What the windup takes longer at `rate`; after it the swing goes on as fast as ever.
    let late = |(h, e): (u32, u32), rate: f64| {
        let want = f64::from(hit) * (1.0 / rate - 1.0);
        let more = f64::from(h - hit);
        assert!((more - want).abs() <= 2.0, "at {rate}: {more} ticks later, not {want}");
        assert!((e - end).abs_diff(h - hit) <= 1, "only the windup: {e} {end}");
    };
    late(ticks("story", false, false, true), 0.85);
    late(ticks("normal", false, true, true), 0.7);
    late(ticks("story", false, true, true), 0.7);
    assert_eq!(ticks("normal", true, true, true), (hit, end), "a player's own swing keeps its speed");
    assert_eq!(ticks("story", true, true, true), (hit, end), "whatever the difficulty");
    assert_eq!(ticks("normal", false, true, false), (hit, end), "aimed at nobody: nobody's assist");
}

// ---------------------------------------------------------------------------------------------
// Sweeps, contact order, forced moves

#[test]
fn one_landing_per_hit_and_defender_then_a_forced_reaction() {
    let mut w = World::duel(1.0);
    w.press(ActionClass::Light);
    w.until_loco(0, 200);
    let landed = w.landings();
    assert_eq!(landed.len(), 1, "{:?}", w.log);
    let (t, attacker, defender, hit) = landed[0];
    assert_eq!((attacker, defender, hit), (w.actors[0].fighter.id, w.actors[1].fighter.id, 0));
    assert_eq!(w.actors[1].fighter.vitals.health.cur, 90.0);
    let ev = w.log.iter().find(|(tt, e)| *tt == t && matches!(e, CombatEvent::HitLanded { .. })).unwrap().1;
    let CombatEvent::HitLanded { tier, side, kind, .. } = ev else { unreachable!() };
    assert_eq!((tier, side, kind), (Tier::Small, Side::Front, TagId::of("slash")));
    // The forced reaction starts on the next tick, whatever the dummy was doing.
    let react = w.sheet.reactions.lookup(Tier::Small, Side::Front).unwrap();
    let start = w.actors[1].events.iter().find(|e| e.kind == EventKind::MoveStart(react)).expect("reaction started");
    assert_eq!(start.tick, t.next());
}

#[test]
fn light3_lands_twice_and_the_chain_lands_four_hits() {
    let mut w = World::duel(1.0);
    let l3 = w.key("light3");
    let mut by_move: Vec<(RuleKey, u8)> = Vec::new();
    // Mash Light until light3 plays, then let it finish.
    for _ in 0..400 {
        let out = if w.actors[0].state.mov == l3 { w.idle() } else { w.press(ActionClass::Light) };
        for e in &out.events {
            if let CombatEvent::HitLanded { hit, .. } = e {
                by_move.push((w.actors[0].state.mov, *hit));
            }
        }
        if w.actors[0].state.mov == loco() && by_move.iter().any(|&(m, _)| m == l3) {
            break;
        }
    }
    assert_eq!(by_move, vec![(w.key("light1"), 0), (w.key("light2"), 0), (l3, 0), (l3, 1)]);
}

#[test]
fn out_of_reach_never_hits() {
    let mut w = World::duel(3.0);
    for _ in 0..300 {
        w.press(ActionClass::Light);
    }
    w.press(ActionClass::Heavy);
    w.until_loco(0, 200);
    assert!(w.log.is_empty(), "{:?}", w.log);
}

/// A whiff names the nearest fighter and why the row landed on no one: a landed swing has none;
/// with no reach bound (plain socket tables) a swing 3 m short passes the body by a gap; with the
/// baked reach bound ([`SocketTracks`]) the defender is out of reach; 2 m beyond reach nobody is
/// near enough to name.
#[test]
fn whiffs_say_who_was_missed_and_why() {
    let reasons = |w: &World| -> Vec<WhiffReason> {
        w.whiffs.iter().filter_map(|&(_, e)| if let CombatEvent::Whiff { reason, .. } = e { Some(reason) } else { None }).collect()
    };
    let swing = |w: &mut World| {
        w.press(ActionClass::Light);
        w.until_loco(0, 200);
    };
    let mut w = World::duel(1.0);
    swing(&mut w);
    assert_eq!(w.landings().len(), 1);
    assert!(w.whiffs.is_empty(), "{:?}", w.whiffs);

    let mut w = World::duel(3.0);
    swing(&mut w);
    let r = reasons(&w);
    assert_eq!(r.len(), 1, "{:?}", w.whiffs);
    let CombatEvent::Whiff { attacker, defender, hit, move_key, .. } = w.whiffs[0].1 else { unreachable!() };
    assert_eq!((attacker, defender, hit, move_key), (w.actors[0].fighter.id, w.actors[1].fighter.id, 0, w.key("light1")));
    // The blade's far end reaches BLADE_Z + 1 (the blade is 1 m long) + its radius; the body is 3 m away.
    let WhiffReason::Gap { gap, shape: None } = r[0] else { panic!("{r:?}") };
    let CombatEvent::Whiff { blade, .. } = w.whiffs[0].1 else { unreachable!() };
    assert!(blade.z < -0.5 && blade.y > 0.0, "the blade ends short of the body: {blade}");
    let expected = 3.0 - 0.32 - (BLADE_Z + 1.0) - w.sheet.weapon.radius;
    assert!(gap > 0.5 && gap < expected + 0.05, "gap {gap}, at most {expected}");

    let tracks = || {
        let mut t = SocketTracks::default();
        for (slot, track) in sockets() {
            t.insert(slot, track);
        }
        t
    };
    let mut w = World::duel(3.0);
    w.sockets = Box::new(tracks());
    swing(&mut w);
    let r = reasons(&w);
    let [WhiffReason::OutOfReach { dist, reach }] = r[..] else { panic!("{r:?}") };
    assert!((dist - 3.0).abs() < 0.05 && reach < dist, "{dist} {reach}");

    let mut w = World::duel(6.0);
    w.sockets = Box::new(tracks());
    swing(&mut w);
    assert!(w.whiffs.is_empty(), "nobody near: {:?}", w.whiffs);
}

/// A test rig's limbs (character-shapes.md S5): a torso (skeleton joint 0, radius 0.15, 0.6-1.4 m) and one arm
/// (joint 1 at the shoulder, 0.2 m to the right, 1.2 m up) reaching `forward` (0.5 m ahead of the shoulder) or hanging
/// down; the socket tracks of [`sockets`] beside them.
fn limbed_sockets(forward: bool) -> SocketTracks {
    let mut t = SocketTracks::default();
    for (slot, track) in sockets() {
        t.insert(slot, track);
    }
    let rest = [Trs { translation: Vec3::new(0.0, 1.0, 0.0), ..Trs::IDENTITY }, Trs { translation: Vec3::new(0.2, 1.2, 0.0), ..Trs::IDENTITY }];
    // Capsules lie along their frame's Y: the arm turned to +Z (forward) or left along -Y (down), centred 0.3 m out.
    let arm = if forward { (Vec3::new(0.0, 0.0, 0.3), Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)) } else { (Vec3::new(0.0, -0.3, 0.0), Quat::IDENTITY) };
    let shapes = [(0, (Vec3::ZERO, Quat::IDENTITY), 0.15, 0.4, 0), (1, arm, 0.06, 0.25, 1)];
    let set = sf_combat::HurtSet::from_capsules(shapes, vec!["core".into(), "arm_r".into()], &rest);
    t.set_limbs(sheet().key, set);
    t
}

/// S5 two-phase sweep: with the rig's limbs the blade hits what it passes through and nothing else. The test light1
/// reaches 1.35 m ahead (blade z 0.3-1.3, radius 0.05). At 1.9 m only the arm held forward reaches it (the old capsule,
/// 0.32 m, and the torso stay out): it lands with the arm's region. At 1.6 m the old capsule would be hit (surface
/// 1.28 m) but the torso (1.45 m) and the hanging arm are not: a whiff naming the nearest limb.
#[test]
fn limbs_take_the_hit_the_capsule_would_misjudge() {
    let swing = |w: &mut World| {
        w.press(ActionClass::Light);
        w.until_loco(0, 200);
    };
    let mut w = World::duel(1.9);
    w.sockets = Box::new(limbed_sockets(true));
    swing(&mut w);
    let regions: Vec<Option<u8>> = w.log.iter().filter_map(|&(_, e)| if let CombatEvent::HitLanded { region, .. } = e { Some(region) } else { None }).collect();
    assert_eq!(regions, [Some(1)], "{:?}", w.log);

    let mut w = World::duel(1.9);
    swing(&mut w);
    assert!(w.landings().is_empty(), "the capsule alone is out of reach at 1.9 m");

    let mut w = World::duel(1.6);
    swing(&mut w);
    assert_eq!(w.landings().len(), 1, "the capsule at 1.6 m is hit");
    let mut w = World::duel(1.6);
    w.sockets = Box::new(limbed_sockets(false));
    swing(&mut w);
    assert!(w.landings().is_empty(), "{:?}", w.log);
    // The blade's tip comes within 0.1 mm of the limbs' bounding capsule (reach 0.26 m: the hanging arm), but what
    // counts is the nearest limb: the torso, 10 cm away.
    let [(_, CombatEvent::Whiff { reason: WhiffReason::Gap { gap, shape: Some(0) }, .. })] = w.whiffs[..] else { panic!("{:?}", w.whiffs) };
    assert!((gap - 0.1).abs() < 1e-3, "{gap}");
}

/// A body larger than its rig is hit where the grown body stands: the torso the blade misses at 1.6 m by 5 cm at the rig's
/// own size is 15 cm thicker at twice it.
#[test]
fn a_body_larger_than_its_rig_is_hit_at_its_own_size() {
    for (scale, lands) in [(1.0, 0), (2.0, 1), (0.5, 0)] {
        let mut w = World::duel(1.6);
        w.sockets = Box::new(limbed_sockets(false));
        w.actors[1].fighter.hurt.rig_scale = scale;
        w.press(ActionClass::Light);
        w.until_loco(0, 200);
        assert_eq!(w.landings().len(), lands, "scale {scale}: {:?} {:?}", w.log, w.whiffs);
    }
}

/// A target far below the blade's height is met by leaning down to it, only by a moveset that leans, and only while it can.
#[test]
fn a_swing_leans_down_to_a_low_target() {
    let low = HurtShape::from_capsule(0.25, 0.5);
    let swing = |lean: Option<sf_combat::LeanDef>, rate: f32, hurt: Option<HurtShape>, soft_aim: bool| {
        let mut sheet = sheet();
        sheet.lean = lean;
        let mut w = World::with_sheet(Box::new(StandardRules::default()), &sheet);
        w.spawn(Vec3::ZERO, 0.0);
        w.spawn(Vec3::new(0.0, 0.0, 1.1), std::f32::consts::PI);
        w.settle();
        w.lean = sf_combat::LeanRules { rate, to_target: true, by_view: false };
        w.actors[0].soft_aim = soft_aim;
        if let Some(h) = hurt {
            w.actors[1].fighter.hurt = h;
        }
        w.press(ActionClass::Light);
        let mut most = 0.0f32;
        for _ in 0..200 {
            w.idle();
            most = most.max(w.actors[0].fight.lean.now);
        }
        (w.landings().len(), most, w.actors[0].fight.lean.now)
    };
    let def = Some(sf_combat::LeanDef { pivot: 0.68, down: 45.0, up: 25.0, sink: 0.0, seek: 0.0, cone: 0.0 });
    let seeking = def.map(|d| sf_combat::LeanDef { seek: 1.5, cone: 45.0, ..d });
    let (hits, most, end) = swing(def, 8.0, Some(low), true);
    assert!(hits == 1 && most > 0.3 && end.abs() < 1e-6, "{hits} {most} {end}");
    // Nobody chosen: only a moveset that seeks finds the one ahead.
    assert_eq!((swing(seeking, 8.0, Some(low), false).0, swing(def, 8.0, Some(low), false).0), (1, 0));
    for (def, rate, hurt) in [(None, 8.0, Some(low)), (def, 0.0, Some(low))] {
        let (hits, most, _) = swing(def, rate, hurt, true);
        assert!(hits == 0 && most.abs() < 1e-6, "{hits} {most}");
    }
    // A body of the same size on the same ground: no lean at all.
    let (hits, most, _) = swing(def, 8.0, None, true);
    assert!(hits == 1 && most.abs() < 1e-4, "{hits} {most}");
}

/// S2: a fighter's hurt joints come from its playing slot's baked track at the move's clock, else the rig's rest
/// pose; a rig without limbs has none.
#[test]
fn hurt_poses_follow_the_slots_tracks() {
    let w = World::duel(2.0);
    let mut t = limbed_sockets(true);
    let raised = Trs { translation: Vec3::new(0.2, 1.6, 0.0), ..Trs::IDENTITY };
    let torso = Trs { translation: Vec3::new(0.0, 1.0, 0.0), ..Trs::IDENTITY };
    // light1's strike slot: the shoulder rises from 1.2 to 1.6 m over its 0.5 s.
    t.insert_hurt(SlotKey::of("attack.test.light1"), sf_anim::JointTracks { duration: 0.5, joints: 2, frames: vec![torso, Trs { translation: Vec3::new(0.2, 1.2, 0.0), ..Trs::IDENTITY }, torso, raised] });
    let mut pose = sf_combat::HurtPose::new();
    let set = sf_combat::hurt_pose(&w.movesets, &t, w.sheet.key, loco(), sf_action::ClockTime(0), &mut pose).expect("limbs");
    assert_eq!(pose[1].translation, Vec3::new(0.2, 1.2, 0.0), "loco: the rest pose");
    let spec = &w.sheet.moves.moves[&w.key("light1")];
    let (slot, clip_t) = spec.slot_at(spec.slots[0].start).unwrap();
    assert_eq!(slot, SlotKey::of("attack.test.light1"));
    let end = sf_action::ClockTime(spec.slots[0].start.0 + spec.slots[0].len.0 - 1);
    sf_combat::hurt_pose(&w.movesets, &t, w.sheet.key, w.key("light1"), end, &mut pose);
    assert!((pose[1].translation.y - 1.6).abs() < 1e-4, "end of the strike: raised ({clip_t}) {:?}", pose[1]);
    assert_eq!(set.joints, [0, 1]);
    assert!(sf_combat::hurt_pose(&w.movesets, &*w.sockets, w.sheet.key, loco(), sf_action::ClockTime(0), &mut pose).is_none(), "no limbs: the capsule");
}

/// Counts `resolve_contact` calls; otherwise standard.
#[derive(Default)]
struct Counting {
    contacts: Arc<AtomicUsize>,
}

impl CombatRules for Counting {
    fn begin_swing(&self, s: &Swing<'_>) -> SwingPlan {
        StandardRules::default().begin_swing(s)
    }
    fn resolve_contact(&self, c: &Contact, a: &Fighter, d: &Fighter) -> Outcome {
        self.contacts.fetch_add(1, Ordering::Relaxed);
        StandardRules::default().resolve_contact(c, a, d)
    }
    fn can_start(&self, who: &Fighter, class: ActionClass) -> bool {
        StandardRules::default().can_start(who, class)
    }
    fn cost(&self, who: &Fighter, paid: sf_combat::Paid, base: f32, strength: f32) -> PoolDelta {
        StandardRules::default().cost(who, paid, base, strength)
    }
    fn regen(&self, who: &Fighter, state: RegenState) -> PoolDelta {
        StandardRules::default().regen(who, state)
    }
}

#[test]
fn iframes_leave_the_pair_unspent_until_they_close() {
    let counting = Counting::default();
    let contacts = Arc::clone(&counting.contacts);
    let mut w = World::new(Box::new(counting));
    w.spawn(Vec3::ZERO, 0.0);
    let d = w.spawn(Vec3::new(0.0, 0.0, 1.0), std::f32::consts::PI);
    // The dummy rolls in place (no root track), so only its i-frames matter.
    w.actors[d].slots = slot_table(&w.sheet, false);
    w.settle();
    // Same tick: the attacker thrusts (hit 0.10-0.60 s, blade held on the dummy), the dummy rolls
    // (i-frames 0.02-0.40 s, tested at the end of its tick).
    w.run(&[press(ActionClass::Heavy), press(ActionClass::Dodge)]);
    let a0 = w.tick;
    assert!(w.started(0, w.key("thrust")) && w.started(d, w.key("roll")));
    for _ in 0..40 {
        w.idle();
    }
    let evaded: Vec<u32> = w.log.iter().filter(|(_, e)| matches!(e, CombatEvent::Evaded { .. })).map(|(t, _)| t.0 - a0.0).collect();
    assert_eq!(evaded, (5..=22).collect::<Vec<_>>());
    let landed = w.landings();
    assert_eq!(landed.len(), 1);
    assert_eq!(landed[0].0.0 - a0.0, 23);
    // I-frames come before the rules: one contact reached them.
    assert_eq!(contacts.load(Ordering::Relaxed), 1);
}

#[test]
fn a_dead_defender_is_skipped_and_refuses_everything() {
    let mut w = World::duel(1.0);
    w.actors[1].fighter.vitals.health.cur = 5.0;
    for _ in 0..120 {
        w.press(ActionClass::Light);
    }
    let died: Vec<_> = w.log.iter().filter(|(_, e)| matches!(e, CombatEvent::Died { .. })).collect();
    assert_eq!(died.len(), 1);
    assert_eq!(w.landings().len(), 1, "no contact after death: {:?}", w.log);
    assert_eq!(w.log.len(), 2);
    assert_eq!(w.actors[1].fighter.vitals.health.cur, 0.0);
    assert_eq!(gate(&StandardRules::default(), &w.actors[1].fighter, &w.actors[1].fight), sf_action::ClassSet::LATCHABLE);
}

#[test]
fn a_killing_hit_reports_its_credit_and_packet_then_the_death_naming_the_killer() {
    // C15: the events other systems read, in order, on the same tick.
    let mut w = World::duel(1.0);
    let (a, d) = (w.actors[0].fighter.id, w.actors[1].fighter.id);
    w.actors[1].fighter.vitals.health.cur = 5.0;
    for _ in 0..120 {
        w.press(ActionClass::Light);
    }
    assert_eq!(w.log.len(), 2, "{:?}", w.log);
    let ((t0, hit), (t1, died)) = (w.log[0], w.log[1]);
    assert_eq!(t0, t1, "the death comes on its hit's tick");
    let CombatEvent::HitLanded { attacker, defender, credit, damage, buildup, .. } = hit else { panic!("first: {hit:?}") };
    assert_eq!((attacker, defender, credit), (a, d, Some(a)));
    assert_eq!(damage.parts().len(), 1);
    assert_eq!(damage.parts()[0].0, DamageType::of("physical"));
    assert!(damage.total() >= 5.0, "dealt {}", damage.total());
    assert!(buildup.parts().is_empty(), "StandardRules deals no buildup");
    assert_eq!(died, CombatEvent::Died { who: d, killer: Some(a) });
}

#[test]
fn a_killing_hit_on_a_fighter_that_keeps_its_health_is_no_death() {
    let run = |keeps: bool| {
        let mut w = World::duel(1.0);
        w.actors[1].fighter.vitals.health.cur = 5.0;
        w.actors[1].fight.keeps_health = keeps;
        w.press(ActionClass::Light);
        for _ in 0..60 {
            w.idle();
        }
        let died = w.log.iter().filter(|(_, e)| matches!(e, CombatEvent::Died { .. })).count();
        let CombatEvent::HitLanded { tier, damage, .. } = w.log[0].1 else { panic!("{:?}", w.log) };
        (w.landings().len(), died, w.actors[1].fighter.vitals.health.cur, tier == Tier::Death, damage.total() >= 5.0)
    };
    assert_eq!(run(true), (1, 0, 5.0, false, true), "the hit lands and tells its damage");
    assert_eq!(run(false), (1, 1, 0.0, true, true));
}

// ---------------------------------------------------------------------------------------------
// A partner's swings on the player through its own `Command` (C2a; the fixture presses Light on a beat:
// first at 15 ticks, then every 90, while the player is within 2 m)

/// The partner's command at `since` ticks: face the player, press Light on the beat in reach.
fn beat(tick: Tick, since: u32, to: Option<Vec3>) -> Command {
    let mut cmd = Command::empty(tick);
    let Some(to) = to else { return cmd };
    let flat = Vec3::new(to.x, 0.0, to.z);
    if flat.length_squared() > 1e-8 {
        cmd.view = ViewDir { yaw: flat.x.atan2(flat.z), pitch: 0.0 };
        cmd.face_view = true;
    }
    if since >= 15 && (since - 15).is_multiple_of(90) && flat.length() <= 2.0 {
        cmd.buttons.pressed.insert(ActionClass::Light);
        cmd.buttons.held.insert(ActionClass::Light);
        cmd.hold_ticks[ActionClass::Light.index()] = 1;
    }
    cmd
}

/// Partner (actor 0) and player (actor 1) `dist` apart along +Z, both facing away from each other
/// (the partner must square up to its view of the player), settled in Loco.
fn sparring(dist: f32) -> World {
    let mut w = World::new(Box::new(Counting::default()));
    w.spawn(Vec3::ZERO, std::f32::consts::PI);
    w.spawn(Vec3::new(0.0, 0.0, dist), 0.0);
    w.settle();
    w
}

/// `n` ticks: actor 0 runs [`beat`] toward actor 1 (no target once it is dead), actor 1 gets
/// `player(since)`. Returns the partner's light1 start ticks, since its start.
fn spar(w: &mut World, n: u32, player: impl Fn(u32) -> Command) -> Vec<u32> {
    let start = w.tick.next().0;
    let light1 = w.key("light1");
    let mut strikes = Vec::new();
    for _ in 0..n {
        let since = w.tick.next().0 - start;
        let alive = !w.actors[1].fighter.dead();
        let to = w.actors[1].body.pos - w.actors[0].body.pos;
        w.run(&[beat(w.tick.next(), since, alive.then_some(to)), player(since)]);
        if w.started(0, light1) {
            strikes.push(since);
        }
    }
    strikes
}

#[test]
fn a_sparring_partner_squares_up_and_lands_on_its_schedule() {
    let mut w = sparring(1.0);
    let start = w.tick.next().0;
    let strikes = spar(&mut w, 220, |_| Command::default());
    assert_eq!(strikes, [15, 105, 195]);
    let (partner, player) = (w.actors[0].fighter.id, w.actors[1].fighter.id);
    let landed = w.landings();
    assert_eq!(landed.iter().map(|l| (l.1, l.2, l.3)).collect::<Vec<_>>(), [(partner, player, 0); 3], "{:?}", w.log);
    // Every swing lands the same number of ticks after its press (deterministic).
    let after: Vec<u32> = landed.iter().zip(&strikes).map(|(l, s)| l.0.0 - start - s).collect();
    assert!(after.iter().all(|&a| a == after[0]) && after[0] > 0, "{after:?}");
    assert_eq!(w.actors[1].fighter.vitals.health.cur, 70.0);
    // The player, facing away, is hit in the back: its reaction falls back to the front one.
    let back = w.log.iter().filter_map(|&(_, e)| match e {
        CombatEvent::HitLanded { side, tier, .. } => Some((tier, side)),
        _ => None,
    });
    assert!(back.clone().count() == 3 && back.into_iter().all(|ts| ts == (Tier::Small, Side::Back)));
    let react = w.sheet.reactions.lookup(Tier::Small, Side::Back).unwrap();
    assert_eq!(react, w.sheet.reactions.lookup(Tier::Small, Side::Front).unwrap());
    let reacted: Vec<Tick> = w.actors[1].events.iter().filter(|e| e.kind == EventKind::MoveStart(react)).map(|e| e.tick).collect();
    assert_eq!(reacted, landed.iter().map(|l| l.0.next()).collect::<Vec<_>>());
}

#[test]
fn a_sparring_partner_never_presses_out_of_reach() {
    let mut w = sparring(2.5);
    assert_eq!(spar(&mut w, 220, |_| Command::default()), Vec::<u32>::new());
    assert!(w.log.is_empty(), "{:?}", w.log);
}

/// Contact order on the player: a roll's i-frames evade the whole swing (no contact reaches the
/// rules, no landing, health kept); the next swing lands; a dead player is skipped and the
/// partner stops pressing.
#[test]
fn the_contact_order_holds_for_the_partners_swings_on_the_player() {
    let counting = Counting::default();
    let contacts = Arc::clone(&counting.contacts);
    let mut w = World::new(Box::new(counting));
    w.spawn(Vec3::ZERO, 0.0);
    let p = w.spawn(Vec3::new(0.0, 0.0, 1.0), std::f32::consts::PI);
    // The player rolls in place (no root track), so only its i-frames matter.
    w.actors[p].slots = slot_table(&w.sheet, false);
    w.settle();
    // It rolls 2 ticks before the first strike (since 15): i-frames cover the hit window.
    let strikes = spar(&mut w, 100, |since| if since == 13 { press(ActionClass::Dodge) } else { Command::default() });
    assert_eq!(strikes, [15]);
    let evaded = w.log.iter().filter(|(_, e)| matches!(e, CombatEvent::Evaded { .. })).count();
    assert!(evaded > 0 && w.landings().is_empty(), "{:?}", w.log);
    assert_eq!((contacts.load(Ordering::Relaxed), w.actors[p].fighter.vitals.health.cur), (0, 100.0));
    // The next strike lands; with 5 health left it kills, and the partner stops.
    w.actors[p].fighter.vitals.health.cur = 5.0;
    let strikes = spar(&mut w, 300, |_| Command::default());
    assert_eq!(strikes.len(), 1, "{strikes:?}");
    assert_eq!(w.landings().len(), 1);
    assert_eq!(contacts.load(Ordering::Relaxed), 1);
    assert_eq!(w.log.iter().filter(|(_, e)| matches!(e, CombatEvent::Died { .. })).count(), 1);
}

// ---------------------------------------------------------------------------------------------
// Stamina

#[test]
fn zero_stamina_refuses_light_and_dodge() {
    let mut w = World::duel(10.0);
    for (c, mov) in [(ActionClass::Light, "light1"), (ActionClass::Dodge, "roll")] {
        w.actors[0].fighter.vitals.stamina.cur = 0.0;
        w.press(c);
        assert_eq!(w.actors[0].state.mov, loco());
        let r = &w.actors[0].out.refusals;
        assert!(r.iter().any(|r| r.rule == w.key(mov) && r.reason == Refused::Gate), "{r:?}");
    }
}

#[test]
fn cancelled_before_its_hit_window_costs_nothing() {
    let mut w = World::duel(10.0);
    let (l2, roll) = (w.key("light2"), w.key("roll"));
    w.press(ActionClass::Light);
    for k in 1..=27 {
        if k == 10 { w.press(ActionClass::Light) } else { w.idle() };
    }
    assert!(w.started(0, l2));
    // light2: Accept from 0.05 s (tick 3), Cancel(Dodge) from 0.10 s (tick 6), hit from 0.20 s.
    for k in 1..=6 {
        if k == 4 { w.press(ActionClass::Dodge) } else { w.idle() };
    }
    assert!(w.started(0, roll));
    // light1's row (12) and the roll (12); light2's row never opened.
    assert_eq!(w.actors[0].fighter.vitals.stamina.cur, 76.0);
}

#[test]
fn regen_waits_for_cancel_move() {
    let mut w = World::duel(10.0);
    w.actors[0].fighter.vitals.stamina.cur = 50.0;
    w.press(ActionClass::Light);
    let mut stamina = vec![w.actors[0].fighter.vitals.stamina.cur];
    for _ in 1..60 {
        w.idle();
        stamina.push(w.actors[0].fighter.vitals.stamina.cur);
    }
    // No regen at the start; the row charges when its window opens (0.18 s: tick 10); regen opens
    // at Cancel(Move) (0.80 s: tick 48) at 45/s.
    assert!(stamina[..10].iter().all(|&s| s == 50.0), "{stamina:?}");
    assert!(stamina[10..48].iter().all(|&s| s == 38.0), "{stamina:?}");
    assert_eq!(stamina[48], 38.75);
}

#[test]
fn overdraw_clamps_at_zero() {
    let mut w = World::duel(10.0);
    w.actors[0].fighter.vitals.stamina.cur = 5.0;
    w.press(ActionClass::Light);
    assert!(w.started(0, w.key("light1")));
    for _ in 1..=10 {
        w.idle();
    }
    assert_eq!(w.actors[0].fighter.vitals.stamina.cur, 0.0);
}

#[test]
fn sprint_and_jump_cost_only_near_a_hostile() {
    let regen = 45.0 / 60.0;
    for (dist, near) in [(5.0, true), (25.0, false)] {
        let mut w = World::duel(dist);
        w.actors[0].fighter.vitals.stamina.cur = 50.0;
        let mut held = sf_action::ClassSet::EMPTY;
        held.insert(ActionClass::Sprint);
        let sprint = Command { stick: Vec2::new(0.0, -1.0), buttons: sf_action::ButtonEdges { held, ..Default::default() }, ..Command::default() };
        w.run(&[sprint]);
        // Draining ticks don't regenerate; calm-world sprinting is free.
        let want = if near { 50.0 - 11.0 / 60.0 } else { 50.0 + regen };
        assert_eq!(w.actors[0].fighter.vitals.stamina.cur, want, "sprint at {dist} m");
        w.actors[0].fighter.vitals.stamina.cur = 50.0;
        w.press(ActionClass::Jump);
        assert!(w.actors[0].out.launch.is_some());
        let want = if near { 50.0 - 10.0 + regen } else { 50.0 + regen };
        assert_eq!(w.actors[0].fighter.vitals.stamina.cur, want, "jump at {dist} m");
    }
}

#[test]
fn sprint_stops_when_winded_and_resumes_after_refilling() {
    let mut w = World::duel(5.0);
    w.actors[0].fighter.vitals.stamina.cur = 0.3;
    let mut held = sf_action::ClassSet::EMPTY;
    held.insert(ActionClass::Sprint);
    let sprint = Command { stick: Vec2::new(0.0, -1.0), buttons: sf_action::ButtonEdges { held, ..Default::default() }, ..Command::default() };
    let mut modes = Vec::new();
    for _ in 0..120 {
        w.run(&[sprint]);
        modes.push((w.actors[0].state.mode.mode, w.actors[0].fight.winded, w.actors[0].fighter.vitals.stamina.cur));
    }
    let first_winded = modes.iter().position(|m| m.1).expect("sprinting drains the pool");
    // Winded (from the next tick's gate): no sprint until the pool is back to the resume share,
    // then sprint again.
    let back = modes[first_winded..].iter().position(|m| !m.1).expect("refills") + first_winded;
    for &(mode, _, cur) in &modes[first_winded + 1..back] {
        assert_ne!(mode, sf_action::Mode::FreeRun, "sprinting while winded at {cur}");
    }
    assert!(modes[back].2 >= 100.0 * FightState::SPRINT_RESUME);
    assert!(modes[back + 1..].iter().any(|m| m.0 == sf_action::Mode::FreeRun));
}

/// SW-13 (swimming.md; owner Q2 2026-11-29: "it's like walking, sprinting does cost stamina"): in
/// water the plain stroke is free and regenerates, the sprint stroke drains by the land sprint rule
/// (near a hostile only), and exhaustion only ends the sprint stroke: the swimmer keeps stroking.
#[test]
fn swim_sprint_costs_by_the_land_rule_and_exhaustion_only_ends_it() {
    let regen = 45.0 / 60.0;
    let stick = Vec2::new(0.0, -1.0);
    let mut held = sf_action::ClassSet::EMPTY;
    held.insert(ActionClass::Sprint);
    let stroke = Command { stick, ..Command::default() };
    let sprint = Command { stick, buttons: sf_action::ButtonEdges { held, ..Default::default() }, ..Command::default() };
    for (dist, near) in [(5.0, true), (25.0, false)] {
        let mut w = World::duel(dist);
        w.actors[0].swim = Some(SwimSense { below_top: 0.0 });
        w.actors[0].fighter.vitals.stamina.cur = 50.0;
        w.run(&[stroke]);
        assert_eq!(w.actors[0].state.mode.mode, sf_action::Mode::Normal);
        assert_ne!(w.actors[0].out.intent.desired_velocity, Vec3::ZERO, "plain stroke moves");
        assert_eq!(w.actors[0].fighter.vitals.stamina.cur, 50.0 + regen, "plain stroke at {dist} m");
        w.actors[0].fighter.vitals.stamina.cur = 50.0;
        w.run(&[sprint]);
        assert_eq!(w.actors[0].state.mode.mode, sf_action::Mode::FreeRun);
        let want = if near { 50.0 - 11.0 / 60.0 } else { 50.0 + regen };
        assert_eq!(w.actors[0].fighter.vitals.stamina.cur, want, "sprint stroke at {dist} m");
    }
    // Exhaustion near a hostile: winded ends the sprint stroke, the plain stroke goes on (stamina
    // never touches breath: drowning is breath only, `sf_water::breath`).
    let mut w = World::duel(5.0);
    w.actors[0].swim = Some(SwimSense { below_top: 0.0 });
    w.actors[0].fighter.vitals.stamina.cur = 0.3;
    let mut ticks = Vec::new();
    for _ in 0..60 {
        w.run(&[sprint]);
        let a = &w.actors[0];
        assert_ne!(a.out.intent.desired_velocity, Vec3::ZERO, "the swimmer keeps stroking");
        ticks.push((a.state.mode.mode, a.fight.winded, a.fighter.vitals.stamina.cur));
    }
    let first_winded = ticks.iter().position(|t| t.1).expect("the sprint stroke drains the pool");
    let back = ticks[first_winded..].iter().position(|t| !t.1).expect("refills") + first_winded;
    assert!(back > first_winded + 1);
    for &(mode, _, cur) in &ticks[first_winded + 1..back] {
        assert_eq!(mode, sf_action::Mode::Normal, "plain stroke while winded at {cur}");
    }
}

// ---------------------------------------------------------------------------------------------
// Reach prefilter

fn tracks() -> SocketTracks {
    let mut t = SocketTracks::default();
    for (slot, track) in sockets() {
        t.insert(slot, track);
    }
    t
}

#[test]
fn reach_prefilter_keeps_every_landing_and_bounds_the_track() {
    let t = tracks();
    // Blade sockets sit at x in [-1, 1], z = 0.3: the furthest is sqrt(1 + 0.09).
    let r = t.reach(SlotKey::of("attack.test.light1")).unwrap();
    assert!((r - (1.0f32 + BLADE_Z * BLADE_Z).sqrt()).abs() < 1e-4, "{r}");
    let run = |prefilter: bool, dist: f32| {
        let mut w = World::duel(dist);
        if prefilter {
            w.sockets = Box::new(tracks());
        }
        for _ in 0..300 {
            w.press(ActionClass::Light);
        }
        w.landings()
    };
    for dist in [1.0, 1.6, 3.0] {
        assert_eq!(run(true, dist), run(false, dist), "at {dist} m");
    }
    assert!(!run(true, 1.0).is_empty());
}

// ---------------------------------------------------------------------------------------------
// Hit-stop

#[test]
fn hit_stop_holds_both_clocks_then_eases_and_latched_input_fires_after() {
    let mut w = World::duel(1.0);
    let l2 = w.key("light2");
    w.press(ActionClass::Light);
    let mut landed = None;
    for _ in 0..30 {
        let out = w.idle();
        if out.events.iter().any(|e| matches!(e, CombatEvent::HitLanded { .. })) {
            landed = Some(w.tick);
            break;
        }
    }
    landed.expect("light1 lands at 1 m");
    // stop 0.05 s = 3 ticks hold, sheet ease 0.10 s = 6 ticks.
    let expect = HitStop { t: 0, hold: 3, ease: 6 };
    assert_eq!(w.actors[0].fight.hit_stop, Some(expect));
    assert_eq!(w.actors[1].fight.hit_stop, Some(expect));
    let mut rates = vec![(w.actors[0].state.clock.rate, w.actors[1].state.clock.rate)];
    let frozen = w.actors[0].state.clock.elapsed;
    // The tick on which the attacker's clock (advanced by last tick's rate) reaches Cancel(Light).
    let mut reach = None;
    let mut fired = None;
    for k in 1..=40 {
        // Light pressed during the hold latches (Accept is open) and waits for the clock.
        let clock = w.actors[0].state.clock;
        if reach.is_none() && clock.elapsed.0 + u32::from(clock.rate) >= 27_000 {
            reach = Some(k);
        }
        if k == 1 { w.press(ActionClass::Light) } else { w.idle() };
        if k <= 3 {
            assert_eq!(w.actors[0].state.clock.elapsed, frozen, "attacker clock held on tick {k}");
        }
        if k == 9 {
            assert_eq!((w.actors[0].fight.hit_stop, w.actors[1].fight.hit_stop), (None, None), "over after hold + ease");
        }
        if k < 10 {
            rates.push((w.actors[0].state.clock.rate, w.actors[1].state.clock.rate));
        }
        if fired.is_none() && w.started(0, l2) {
            fired = Some(k);
        }
    }
    assert!(rates.iter().all(|(a, d)| a == d), "{rates:?}");
    let a: Vec<u16> = rates.iter().map(|r| r.0).collect();
    assert_eq!(&a[..3], &[0, 0, 0], "{a:?}");
    assert!(a[3..9].iter().all(|&r| 0 < r && r < RATE_ONE) && a[3..9].windows(2).all(|p| p[0] < p[1]), "{a:?}");
    assert_eq!(a[9], RATE_ONE);
    // The latched Light fires on the first tick the slowed clock reaches Cancel(Light) (0.45 s).
    assert_eq!(fired, reach);
    assert!(fired.is_some(), "latched Light fired after the stop");
}

#[test]
fn a_second_hit_replaces_the_stop() {
    let mut w = World::standard();
    w.spawn(Vec3::ZERO, 0.0);
    let d = w.spawn(Vec3::new(0.0, 0.0, 1.0), std::f32::consts::PI);
    let b = w.spawn(Vec3::new(0.0, 0.0, 2.0), std::f32::consts::PI);
    w.settle();
    // Two attackers either side of the dummy, the second two ticks behind.
    w.press(ActionClass::Light);
    w.idle();
    w.run(&[Command::default(), Command::default(), press(ActionClass::Light)]);
    let mut stop = HashMap::new();
    for _ in 0..30 {
        w.idle();
        stop.insert(w.tick, w.actors[d].fight.hit_stop.map(|s| s.t));
    }
    let landed = w.landings();
    assert_eq!(landed.len(), 2, "{:?}", w.log);
    let (t1, t2) = (landed[0].0, landed[1].0);
    assert_eq!(t2.0 - t1.0, 2);
    assert_eq!(landed[1].1, w.actors[b].fighter.id);
    assert_eq!(stop[&t1], Some(0));
    assert_eq!(stop[&t1.next()], Some(1));
    assert_eq!(stop[&t2], Some(0), "the second hit restarts the dummy's stop");
    assert_eq!(w.actors[d].fighter.vitals.health.cur, 80.0);
}

// ---------------------------------------------------------------------------------------------
// The rules seam

struct AlwaysMiss;

impl CombatRules for AlwaysMiss {
    fn begin_swing(&self, _: &Swing<'_>) -> SwingPlan {
        SwingPlan::FULL
    }
    fn resolve_contact(&self, _: &Contact, _: &Fighter, _: &Fighter) -> Outcome {
        Outcome::miss()
    }
    fn can_start(&self, _: &Fighter, _: ActionClass) -> bool {
        true
    }
    fn cost(&self, _: &Fighter, _: sf_combat::Paid, _: f32, _: f32) -> PoolDelta {
        PoolDelta::ZERO
    }
    fn regen(&self, _: &Fighter, _: RegenState) -> PoolDelta {
        PoolDelta::ZERO
    }
}

#[test]
fn an_always_miss_double_changes_no_pool_and_stops_nothing() {
    let mut w = World::new(Box::new(AlwaysMiss));
    w.spawn(Vec3::ZERO, 0.0);
    w.spawn(Vec3::new(0.0, 0.0, 1.0), std::f32::consts::PI);
    w.settle();
    let before: Vec<Vitals> = w.actors.iter().map(|a| a.fighter.vitals).collect();
    w.press(ActionClass::Light);
    for _ in 0..80 {
        w.idle();
        assert!(w.actors.iter().all(|a| a.fight.hit_stop.is_none() && a.state.clock.rate == RATE_ONE));
    }
    let after: Vec<Vitals> = w.actors.iter().map(|a| a.fighter.vitals).collect();
    assert_eq!(before, after);
    let missed = w.log.iter().filter(|(_, e)| matches!(e, CombatEvent::Missed { .. })).count();
    assert_eq!((missed, w.landings().len()), (1, 0), "{:?}", w.log);
    assert_eq!(w.actors[1].state.mov, loco());
}

#[test]
fn an_always_can_start_double_never_refuses() {
    let mut w = World::new(Box::new(AlwaysMiss));
    w.spawn(Vec3::ZERO, 0.0);
    w.settle();
    w.actors[0].fighter.vitals.stamina.cur = 0.0;
    w.press(ActionClass::Light);
    assert!(w.started(0, w.key("light1")));
    assert!(!w.actors[0].out.refusals.iter().any(|r| r.reason == Refused::Gate));
    w.until_loco(0, 200);
    w.press(ActionClass::Dodge);
    assert!(w.started(0, w.key("roll")));
}

// ---------------------------------------------------------------------------------------------
// Determinism

fn scripted_run() -> Vec<Vec<u8>> {
    let mut w = World::duel(1.2);
    let mut frames = Vec::new();
    for k in 0..360u32 {
        let c = match k % 90 {
            0 | 10 | 40 => Some(ActionClass::Light),
            55 => Some(ActionClass::Dodge),
            70 => Some(ActionClass::Heavy),
            _ => None,
        };
        let dummy = if k == 200 { press(ActionClass::Dodge) } else { Command::default() };
        w.run(&[c.map(press).unwrap_or_default(), dummy]);
        for a in &w.actors {
            frames.push(postcard::to_stdvec(&(&a.state, &a.fight, &a.fighter)).unwrap());
        }
    }
    assert!(!w.landings().is_empty(), "the script lands hits");
    frames
}

#[test]
fn one_command_stream_twice_is_byte_identical() {
    assert_eq!(scripted_run(), scripted_run());
}

// ---------------------------------------------------------------------------------------------
// Feel: sanity only (rule 5); numbers in the measurement tests.

#[test]
fn roll_travels_the_scaled_root_track_and_stays_finite() {
    let mut w = World::duel(10.0);
    let roll = w.key("roll");
    w.press(ActionClass::Dodge);
    assert!(w.started(0, roll));
    w.until_loco(0, 120);
    let p = w.actors[0].body.pos;
    assert!(p.is_finite() && w.actors[0].body.yaw.is_finite());
    assert_eq!(p.y, 0.0);
    // Data, not feel: the clip's 3 m root track x root_scale 0.75, all of it (rate 1.25 included).
    assert!((p.z - ROLL_CLIP_DIST * 0.75).abs() < 1e-3, "{p}");
    assert!(p.x.abs() < 1e-4);
}

#[test]
fn square_up_snaps_the_roll_to_the_stick() {
    let mut w = World::duel(10.0);
    let mut cmd = press(ActionClass::Dodge);
    cmd.stick = Vec2::new(1.0, 0.0);
    w.run(&[cmd]);
    assert!(w.started(0, w.key("roll")));
    assert!((w.actors[0].body.yaw - std::f32::consts::FRAC_PI_2).abs() < 1e-5);
}

#[test]
#[ignore = "measurement: first contact time vs dummy distance"]
fn measure_contact_time_vs_distance() {
    println!("light1: first contact after the press, by dummy distance");
    for i in 0..=17 {
        let d = 0.8 + 0.1 * i as f32;
        let mut w = World::duel(d);
        w.press(ActionClass::Light);
        let t0 = w.tick;
        w.until_loco(0, 200);
        match w.landings().first() {
            Some(l) => println!("  {d:.1} m: {:.3} s", (l.0.0 - t0.0) as f32 * DT),
            None => println!("  {d:.1} m: out of reach"),
        }
    }
}

#[test]
#[ignore = "measurement: stamina per chain"]
fn measure_stamina_per_chain() {
    let mut w = World::duel(1.0);
    let l3 = w.key("light3");
    let s0 = w.actors[0].fighter.vitals.stamina.cur;
    let mut min = s0;
    for _ in 0..400 {
        if w.actors[0].state.mov == l3 { w.idle() } else { w.press(ActionClass::Light) };
        min = min.min(w.actors[0].fighter.vitals.stamina.cur);
        if w.actors[0].state.mov == loco() && w.landings().len() >= 4 {
            break;
        }
    }
    println!("light1-2-3 chain: stamina {s0} -> lowest {min} (spent {}), back to {}", s0 - min, w.actors[0].fighter.vitals.stamina.cur);
}

#[test]
#[ignore = "measurement: roll distance and i-frame share"]
fn measure_roll() {
    let mut w = World::duel(10.0);
    let roll = w.key("roll");
    w.press(ActionClass::Dodge);
    let t0 = w.tick;
    let mut iframe_ticks = 0;
    let spec = w.movesets.spec(w.sheet.key, roll).unwrap().clone();
    while w.actors[0].state.mov == roll {
        if spec.iframes_at(w.actors[0].out.clock.1).0 != 0 {
            iframe_ticks += 1;
        }
        w.idle();
    }
    let ticks = w.tick.0 - t0.0;
    println!(
        "roll: {:.2} m in {:.3} s ({ticks} ticks), i-frames {iframe_ticks} ticks = {:.0}%",
        w.actors[0].body.pos.length(),
        ticks as f32 * DT,
        100.0 * iframe_ticks as f32 / ticks as f32
    );
}

/// Standard rules that name the attacker's hit feel weight class (C29).
struct Classed(Option<TagId>);

impl CombatRules for Classed {
    fn begin_swing(&self, s: &Swing<'_>) -> SwingPlan {
        StandardRules::default().begin_swing(s)
    }
    fn resolve_contact(&self, c: &Contact, a: &Fighter, d: &Fighter) -> Outcome {
        Outcome { feel: self.0, ..StandardRules::default().resolve_contact(c, a, d) }
    }
    fn can_start(&self, w: &Fighter, c: ActionClass) -> bool {
        StandardRules::default().can_start(w, c)
    }
    fn cost(&self, w: &Fighter, paid: sf_combat::Paid, b: f32, s: f32) -> PoolDelta {
        StandardRules::default().cost(w, paid, b, s)
    }
    fn regen(&self, w: &Fighter, s: RegenState) -> PoolDelta {
        StandardRules::default().regen(w, s)
    }
}

/// C29: a hit row with no authored `stop` (the thrust, tier Medium) takes its hold from the hit
/// feel table by the rules' weight class, else the sheet's `defaults.feel` (medium): both sides
/// hold the same ticks, and `HitLanded` carries the class.
#[test]
fn unauthored_stop_comes_from_the_hit_feel_table_by_weight_class() {
    use sf_combat::feel::{HEAVY, MEDIUM};
    let land = |class: Option<TagId>| {
        let mut w = World::new(Box::new(Classed(class)));
        w.spawn(Vec3::ZERO, 0.0);
        w.spawn(Vec3::new(0.0, 0.0, 1.0), std::f32::consts::PI);
        w.settle();
        w.press(ActionClass::Heavy);
        for _ in 0..60 {
            let out = w.idle();
            let hit = out.events.iter().find_map(|e| match *e {
                CombatEvent::HitLanded { tier, feel, .. } => Some((tier, feel)),
                _ => None,
            });
            if let Some((tier, feel)) = hit {
                assert_eq!(tier, Tier::Medium);
                let (a, d) = (w.actors[0].fight.hit_stop.unwrap(), w.actors[1].fight.hit_stop.unwrap());
                assert_eq!(a, d);
                return (feel, a.hold);
            }
        }
        panic!("the thrust lands at 1 m");
    };
    // Sheet default class medium: 0.06 s = 4 ticks (today's owner-confirmed hold).
    assert_eq!(land(None), (MEDIUM, 4));
    // Heavy: 0.06 x 1.3 = 0.078 s = 5 ticks.
    assert_eq!(land(Some(HEAVY)), (HEAVY, 5));
}

#[test]
#[ignore = "measurement: hit-stop total"]
fn measure_hit_stop() {
    let mut w = World::duel(1.0);
    w.press(ActionClass::Light);
    let (mut slow, mut lost) = (0, 0u32);
    for _ in 0..80 {
        w.idle();
        let r = w.actors[0].state.clock.rate;
        if r < RATE_ONE {
            slow += 1;
            lost += u32::from(RATE_ONE - r);
        }
    }
    println!("light1 hit-stop: {slow} slow ticks, {:.3} s of clock lost", lost as f32 / (f32::from(RATE_ONE) * 60.0));
}

// ---------- Soft aim (combat.md "Lock-on and camera" C4, camera.md "First person") ----------

/// `deg` degrees from +Z, `dist` m from the origin, on the floor.
fn bearing_at(dist: f32, deg: f32) -> Vec3 {
    let (s, c) = deg.to_radians().sin_cos();
    Vec3::new(dist * s, 0.0, dist * c)
}

/// First person: the view (yaw 0) is the aim, the body starts turned `body_deg` away from it,
/// and a dummy stands `dist` m off at `deg` degrees. Settled in Loco.
fn first_person_duel(body_deg: f32, dist: f32, deg: f32) -> World {
    let mut w = World::standard();
    let a = w.spawn(Vec3::ZERO, body_deg.to_radians());
    w.actors[a].soft_aim = true;
    w.spawn(bearing_at(dist, deg), std::f32::consts::PI);
    w.settle();
    w
}

fn looking(view_deg: f32, pressed: Option<ActionClass>) -> Command {
    let mut cmd = pressed.map_or_else(Command::default, press);
    cmd.face_view = true;
    cmd.view.yaw = view_deg.to_radians();
    cmd
}

fn yaw_deg(w: &World) -> f32 {
    w.actors[0].body.yaw.to_degrees()
}

fn elapsed(w: &World) -> f32 {
    w.actors[0].state.clock.elapsed.secs()
}

/// An attack in first person squares up to the view on its first tick, then its `Turn` window
/// (0-0.15 s, 360 deg/s) turns the body onto the soft-aim target 20 deg off the view, 6 deg a
/// tick; after the window the body holds its line whatever the view or the target do (no
/// dragging: R8 §2), and the camera was never asked to turn.
#[test]
fn first_person_attack_squares_to_the_view_then_turns_onto_the_soft_target_in_its_turn_window() {
    let mut w = first_person_duel(-50.0, 2.5, 20.0);
    let dummy = TargetId(w.actors[1].fighter.id.0);
    w.run(&[looking(0.0, Some(ActionClass::Light))]);
    assert!(w.started(0, w.key("light1")));
    assert!(yaw_deg(&w).abs() < 1e-3, "squared up to the view: {}", yaw_deg(&w));
    let mut last = yaw_deg(&w);
    while elapsed(&w) < 0.15 {
        w.run(&[looking(0.0, None)]);
        let y = yaw_deg(&w);
        assert!(y - last >= -1e-3 && y - last <= 6.0 + 1e-3, "turns toward the target at the window's rate: {last} -> {y}");
        last = y;
    }
    assert_eq!(w.actors[0].fight.swing.as_ref().and_then(|s| s.aim), Some(dummy));
    assert!((last - 20.0).abs() < 1e-2, "on the target by the window's end: {last}");
    // After the window: the view swings 60 deg and the dummy steps to 40 deg; the body holds.
    w.actors[1].body.pos = bearing_at(2.5, 40.0);
    while w.actors[0].state.mov == w.key("light1") {
        w.run(&[looking(60.0, None)]);
        assert!((yaw_deg(&w) - last).abs() < 1e-3, "no turn after the window at {:.3} s: {}", elapsed(&w), yaw_deg(&w));
    }
}

/// A target that only enters the cone after the first 1/6 s isn't picked: the attack keeps the
/// view's line. One already out of reach or cone at the start is never picked either.
#[test]
fn soft_aim_acquires_only_in_the_attacks_first_sixth_of_a_second() {
    let mut w = first_person_duel(0.0, 2.5, 60.0);
    w.run(&[looking(0.0, Some(ActionClass::Light))]);
    while elapsed(&w) <= 1.0 / 6.0 {
        w.run(&[looking(0.0, None)]);
    }
    assert_eq!(w.actors[0].fight.swing.as_ref().map(|s| s.aim), Some(None), "60 deg is outside the cone");
    w.actors[1].body.pos = bearing_at(2.5, 20.0);
    for _ in 0..5 {
        w.run(&[looking(0.0, None)]);
    }
    assert_eq!(w.actors[0].fight.swing.as_ref().map(|s| s.aim), Some(None), "entered the cone too late");
    assert!(yaw_deg(&w).abs() < 1e-3, "{}", yaw_deg(&w));
    // Out of reach (3.5 m at 10 deg): none.
    let mut w = first_person_duel(0.0, 3.5, 10.0);
    w.run(&[looking(0.0, Some(ActionClass::Light))]);
    for _ in 0..8 {
        w.run(&[looking(0.0, None)]);
    }
    assert_eq!(w.actors[0].fight.swing.as_ref().map(|s| s.aim), Some(None));
    assert!(yaw_deg(&w).abs() < 1e-3);
}

/// A chained light starts its own swing and picks again; the lock, when there is one, wins.
#[test]
fn each_swing_picks_its_own_soft_target_and_a_lock_wins() {
    let mut w = first_person_duel(0.0, 2.0, 20.0);
    let dummy = TargetId(w.actors[1].fighter.id.0);
    w.run(&[looking(0.0, Some(ActionClass::Light))]);
    for _ in 0..12 {
        w.run(&[looking(0.0, None)]);
    }
    assert_eq!(w.actors[0].fight.swing.as_ref().and_then(|s| s.aim), Some(dummy));
    w.run(&[looking(0.0, Some(ActionClass::Light))]);
    let light2 = w.key("light2");
    for _ in 0..40 {
        if w.started(0, light2) {
            break;
        }
        w.run(&[looking(0.0, None)]);
    }
    assert_eq!(w.actors[0].state.mov, light2, "chained");
    assert_eq!(w.actors[0].fight.swing.as_ref().map(|s| (s.mov, s.aim)), Some((light2, None)), "a new swing starts empty");
    w.run(&[looking(0.0, None)]);
    assert_eq!(w.actors[0].fight.swing.as_ref().and_then(|s| s.aim), Some(dummy), "and picks again");
    // Third person, locked: the lock aims the turn, the soft aim stays off.
    let mut w = World::duel(2.0);
    w.actors[0].soft_aim = true;
    w.actors[0].lock = Some(1);
    w.press(ActionClass::Light);
    for _ in 0..5 {
        w.idle();
    }
    assert_eq!(w.actors[0].fight.swing.as_ref().map(|s| s.aim), Some(None));
}

/// Third person without a lock falls out of the same rule (Sekiro): the cone's axis is the stick,
/// else the facing, and the `Turn` window steers onto the target instead of the stick.
#[test]
fn third_person_unlocked_attacks_soft_aim_around_the_facing() {
    let mut w = World::standard();
    let a = w.spawn(Vec3::ZERO, 0.0);
    w.actors[a].soft_aim = true;
    w.spawn(bearing_at(2.0, -25.0), 0.0);
    w.settle();
    w.press(ActionClass::Light);
    for _ in 0..9 {
        w.idle();
    }
    assert!((yaw_deg(&w) + 25.0).abs() < 1e-2, "turned onto the target: {}", yaw_deg(&w));
}

/// Facing the view changes attacks only: a roll still squares up to the stick.
#[test]
fn facing_the_view_leaves_rolls_squared_to_the_stick() {
    let mut w = first_person_duel(0.0, 10.0, 0.0);
    let mut cmd = looking(0.0, Some(ActionClass::Dodge));
    cmd.stick = Vec2::X;
    w.run(&[cmd]);
    assert!(w.started(0, w.key("roll")));
    assert!((yaw_deg(&w) - 90.0).abs() < 1e-3, "{}", yaw_deg(&w));
}

// ---------- Guard (combat.md "C2b") ----------

/// The guard numbers of these tests: 70 % of the damage absorbed, stamina at stability 1.
const GUARD: Defense = Defense { absorb: 0.0, guard_absorb: 0.7, guard_stability: 1.0 };

/// Guard held this tick (`press`: its first tick, the press edge too).
fn guarding(press: bool) -> Command {
    let mut cmd = Command::default();
    cmd.buttons.held.insert(ActionClass::Guard);
    if press {
        cmd.buttons.pressed.insert(ActionClass::Guard);
    }
    cmd
}

/// Attacker at the origin facing +Z; the defender 1 m ahead turned `defender_deg` from facing it
/// (0: face to face), with [`GUARD`]. Settled in Loco.
fn guard_duel(rules: StandardRules, defender_deg: f32) -> World {
    let mut w = World::new(Box::new(rules));
    w.spawn(Vec3::ZERO, 0.0);
    w.spawn(Vec3::new(0.0, 0.0, 1.0), std::f32::consts::PI + defender_deg.to_radians());
    w.actors[1].fighter.defense = GUARD;
    w.settle();
    w
}

/// Actor 0 swings light1 while actor 1 raises a guard `lead` ticks before the attack's press
/// (negative: after it) and holds it; returns the tick of the attack press and runs until the
/// attacker is back in Loco.
fn swing_into_guard(w: &mut World, lead: i32) -> Tick {
    let mut t = -lead.max(0);
    let mut press_tick = Tick(0);
    while t < 200 {
        let attack = if t == 0 { press(ActionClass::Light) } else { Command::default() };
        if t == 0 {
            press_tick = w.tick.next();
        }
        let guard = if t >= -lead { guarding(t == -lead) } else { Command::default() };
        w.run(&[attack, guard]);
        t += 1;
        if t > 0 && w.actors[0].state.mov == loco() {
            break;
        }
    }
    press_tick
}

/// The single hit of the log.
fn the_hit(w: &World) -> (Tick, Tier, Side, GuardResult) {
    let hits: Vec<_> = w
        .log
        .iter()
        .filter_map(|&(t, e)| match e {
            CombatEvent::HitLanded { tier, side, guard, .. } => Some((t, tier, side, guard)),
            _ => None,
        })
        .collect();
    assert_eq!(hits.len(), 1, "{:?}", w.log);
    hits[0]
}

/// The contact order's guard test: a front hit on a raised guard is guarded (damage x `(1 -
/// guard_absorb)`, stamina `guard_damage x 0.55 / stability`, tier `Additive`, no reaction, the
/// guard stays up); a hit from behind is not.
#[test]
fn a_front_hit_on_a_raised_guard_is_guarded_and_a_back_hit_is_not() {
    let mut w = guard_duel(StandardRules::default(), 0.0);
    swing_into_guard(&mut w, 30);
    let (t, tier, side, guard) = the_hit(&w);
    assert_eq!((tier, side, guard), (Tier::Additive, Side::Front, GuardResult::Held));
    let d = &w.actors[1];
    assert_eq!(d.fighter.vitals.health.cur, 100.0 - 10.0 * (1.0 - 0.7));
    assert_eq!(d.state.mov, w.key("guard"), "no reaction: the guard stays up");
    assert!(!d.events.iter().any(|e| e.tick > t && matches!(e.kind, EventKind::MoveStart(_))), "nothing started after the hit");
    // Stamina: the guarded hit's 12 x 0.55 at the hit tick, then guarding regen (x0.5) after it.
    let at_hit = 100.0 + -(12.0 * 0.55 / 1.0);
    let regen = StandardRules::default().regen(&d.fighter, RegenState::Guarding).stamina;
    let ticks = w.tick.0 - t.0;
    let mut want = Pool { cur: at_hit, max: 100.0 };
    for _ in 0..ticks {
        want.add(regen);
    }
    assert_eq!(d.fighter.vitals.stamina.cur, want.cur);

    let mut w = guard_duel(StandardRules::default(), 180.0);
    swing_into_guard(&mut w, 30);
    let (_, tier, side, guard) = the_hit(&w);
    assert_eq!((tier, side, guard), (Tier::Small, Side::Back, GuardResult::Unguarded));
    assert_eq!(w.actors[1].fighter.vitals.health.cur, 90.0, "unguarded: the full hit");
    assert_eq!(w.actors[1].fighter.vitals.stamina.max, 100.0);
}

/// The arc is +-80 deg around the defender's facing, measured toward the attacker's position.
#[test]
fn the_guard_arc_is_eighty_degrees_either_side() {
    for (deg, held) in [(79.0, true), (-79.0, true), (81.0, false), (-81.0, false)] {
        let mut w = guard_duel(StandardRules::default(), deg);
        swing_into_guard(&mut w, 30);
        let (_, _, _, guard) = the_hit(&w);
        assert_eq!(guard == GuardResult::Held, held, "{deg} deg: {guard:?}");
    }
}

/// The guard counts from its fourth tick on (raise 0.067 s = 4 ticks before the contact's tick):
/// raised 4 ticks before the hit it holds, 3 ticks before it is a plain hit.
#[test]
fn during_its_raise_ticks_the_guard_does_not_count_yet() {
    // When does light1 land unguarded on a face-to-face dummy?
    let mut w = guard_duel(StandardRules::default(), 0.0);
    let p = swing_into_guard(&mut w, -1000);
    let (land, ..) = the_hit(&w);
    let after = i32::try_from(land.0 - p.0).unwrap();
    for (raised_before, held) in [(4, true), (3, false)] {
        let mut w = guard_duel(StandardRules::default(), 0.0);
        swing_into_guard(&mut w, raised_before - after);
        let (t, _, _, guard) = the_hit(&w);
        assert_eq!(t.0 - p.0, land.0 - p.0, "the same contact tick");
        assert_eq!(guard == GuardResult::Held, held, "raised {raised_before} ticks before: {guard:?}");
    }
}

/// A guarded hit that empties the stamina (to exactly 0) breaks the guard: tier `Large`, the
/// sheet's guard-break move forced on the next tick. One unit of stamina more and it holds.
#[test]
fn a_guarded_hit_that_empties_stamina_breaks_the_guard_into_its_reaction() {
    let no_regen = StandardRules { regen_per_s: 0.0, ..StandardRules::default() };
    let cost = no_regen.guard_stamina_damage(12.0, &w_fighter_with(GUARD));
    for (stamina, broke) in [(cost, true), (cost + 1.0, false)] {
        let mut w = guard_duel(no_regen, 0.0);
        w.actors[1].fighter.vitals.stamina.cur = stamina;
        swing_into_guard(&mut w, 30);
        let (t, tier, _, guard) = the_hit(&w);
        let d = &w.actors[1];
        if broke {
            assert_eq!((tier, guard), (Tier::Large, GuardResult::Broken));
            assert_eq!(d.fighter.vitals.stamina.cur, 0.0);
            let brk = w.sheet.reactions.guard_break.expect("the sheet's guard break");
            assert_eq!(brk, w.key("guard.break"));
            let start = d.events.iter().find(|e| e.kind == EventKind::MoveStart(brk)).expect("guard break started");
            assert_eq!(start.tick, t.next());
        } else {
            assert_eq!((tier, guard), (Tier::Additive, GuardResult::Held));
            assert_eq!(d.fighter.vitals.stamina.cur, stamina - cost);
            assert_eq!(d.state.mov, w.key("guard"));
        }
    }
}

/// A fighter with `defense` (the guard-damage helper reads only the defence).
fn w_fighter_with(defense: Defense) -> Fighter {
    let mut w = World::standard();
    w.spawn(Vec3::ZERO, 0.0);
    let mut f = w.actors[0].fighter.clone();
    f.defense = defense;
    f
}

/// Stamina regenerates at half rate while guarding (from the guard's first tick, the raise too),
/// at the full rate in Loco.
#[test]
fn guarding_regenerates_stamina_at_half_rate() {
    let rules = StandardRules::default();
    let mut w = guard_duel(rules, 0.0);
    w.actors[1].fighter.vitals.stamina.cur = 50.0;
    let full = rules.regen(&w.actors[1].fighter, RegenState::Open).stamina;
    let half = rules.regen(&w.actors[1].fighter, RegenState::Guarding).stamina;
    assert_eq!(half, full * 0.5);
    let mut last = 50.0;
    for n in 0..30 {
        w.run(&[Command::default(), guarding(n == 0)]);
        let cur = w.actors[1].fighter.vitals.stamina.cur;
        assert_eq!(w.actors[1].state.mov, w.key("guard"));
        assert_eq!(cur - last, half, "tick {n}");
        last = cur;
    }
    w.idle();
    let cur = w.actors[1].fighter.vitals.stamina.cur;
    assert_eq!(w.actors[1].state.mov, loco(), "released");
    assert_eq!(cur - last, full);
}

/// In first person (`face_view`) a held guard squares up to the view and then follows it at its
/// `Turn` rate (360 deg/s: 6 deg a tick); third person it turns toward the stick, holds without
/// one, and faces a lock target. Its `look` rule holds the whole guard (no `Cancel(Move)`).
#[test]
fn a_held_guard_follows_the_view_at_its_turn_rate() {
    let mut w = World::standard();
    w.spawn(Vec3::ZERO, 0.0);
    w.spawn(Vec3::new(0.0, 0.0, 30.0), 0.0);
    w.settle();
    let fp = |view_deg: f32, press: bool| {
        let mut c = guarding(press);
        c.face_view = true;
        c.view.yaw = view_deg.to_radians();
        c
    };
    w.run(&[fp(10.0, true)]);
    assert_eq!(w.actors[0].state.mov, w.key("guard"));
    assert!((yaw_deg(&w) - 10.0).abs() < 1e-4, "squared up to the view: {}", yaw_deg(&w));
    // The view swings to 70 deg: the body follows, 6 deg a tick, and stops on it.
    for n in 1..=10 {
        w.run(&[fp(70.0, false)]);
        assert!((yaw_deg(&w) - (10.0 + 6.0 * n as f32)).abs() < 1e-3, "tick {n}: {}", yaw_deg(&w));
    }
    for _ in 0..5 {
        w.run(&[fp(70.0, false)]);
        assert!((yaw_deg(&w) - 70.0).abs() < 1e-3, "{}", yaw_deg(&w));
    }
    let r = w.rules.get(w.key("guard")).unwrap();
    for t in [0.0, 0.5, 10.0, 600.0] {
        let look = r.look_at(&w.actors[0].slots, sf_action::ClockTime::from_secs(t)).expect("look holds");
        assert_eq!((look.yaw, look.pitch), (180.0, (-45.0, 20.0)));
    }
    // Third person: the view is ignored; no stick, the body holds; the stick turns it.
    let tp = |stick: Vec2| {
        let mut c = guarding(false);
        c.view.yaw = 0.0;
        c.stick = stick;
        c
    };
    for _ in 0..5 {
        w.run(&[tp(Vec2::ZERO)]);
        assert!((yaw_deg(&w) - 70.0).abs() < 1e-3);
    }
    w.run(&[tp(Vec2::new(0.0, 1.0))]);
    assert!((yaw_deg(&w) - 64.0).abs() < 1e-3, "toward the stick (+Z): {}", yaw_deg(&w));
    // Locked on the actor 30 m ahead (+Z): it faces the target whatever the stick.
    w.actors[0].lock = Some(1);
    for _ in 0..20 {
        w.run(&[tp(Vec2::new(1.0, 0.0))]);
    }
    assert!(yaw_deg(&w).abs() < 1e-3, "faces the lock target: {}", yaw_deg(&w));
    assert_eq!(w.actors[0].state.mov, w.key("guard"));
}

/// Guard load errors: a guard on a move that isn't a hold move, a bad arc.
#[test]
fn guard_load_errors_name_the_move() {
    let on_attack = SHEET.replace("hits: [(window: (0.10, 0.60)", "guard: (raise: 0.05, arc: 80.0), hits: [(window: (0.10, 0.60)");
    let e = load(&on_attack, &clip_len).unwrap_err();
    assert!(e.iter().any(|e| e.mov.as_deref() == Some("thrust") && e.message.starts_with("guard: only a hold move")), "{e:?}");
    let wide = SHEET.replace("arc: 80.0", "arc: 190.0");
    let e = load(&wide, &clip_len).unwrap_err();
    assert!(e.iter().any(|e| e.mov.as_deref() == Some("guard") && e.message.starts_with("guard: raise")), "{e:?}");
    // The guard compiles to whole ticks, its idle slot loops.
    let s = sheet();
    let g = s.moves.moves[&s.rule_key("guard")].guard.expect("guard");
    assert_eq!(g.raise, sf_action::ClockTime::from_ticks(4));
    let idle = &s.slots.iter().find(|(k, _)| k == "guard.test.idle").unwrap().1;
    assert_eq!(idle.length, None, "the held pose loops");
}

// --- Damage packet (C12) -------------------------------------------------------------------------

/// A hit row's `damage` splits its motion value (ratios scale to 1, more than three types keep the
/// largest, both with a load warning); a row without one is all the sheet's `defaults.damage`
/// ("physical" when unset); a negative ratio is refused.
#[test]
fn a_hit_row_splits_its_motion_value_or_takes_the_default_type() {
    let row = r#"mv: 1.0, stamina: 12.0, kind: "slash", tier: Small, stop: 0.05)],
            next: { Light: "light2" },"#;
    let with = |damage: &str| SHEET.replacen(row, &row.replacen("stop: 0.05)", &format!("stop: 0.05, damage: {damage})"), 1), 1);
    let (phys, fire, frost, shock) = (DamageType::of("physical"), DamageType::of("fire"), DamageType::of("frost"), DamageType::of("shock"));
    let split = |s: &CompiledSheet, mov: &str| s.moves.moves[&s.rule_key(mov)].hits[0].damage;

    let s = sheet();
    assert_eq!(split(&s, "light1").parts(), &[(phys, 1.0)]);
    let s = load(&SHEET.replace("blend_in: 0.10)", r#"blend_in: 0.10, damage: "fire")"#), &clip_len).unwrap();
    assert_eq!(split(&s, "light1").parts(), &[(fire, 1.0)]);

    let s = load(&with(r#"[("physical", 0.75), ("fire", 0.25)]"#), &clip_len).unwrap();
    assert_eq!(split(&s, "light1").parts(), &[(phys, 0.75), (fire, 0.25)]);
    assert_eq!(split(&s, "light2").parts(), &[(phys, 1.0)], "only the edited row splits");
    assert!(!s.warnings.iter().any(|w| w.contains("damage")), "{:?}", s.warnings);

    let s = load(&with(r#"[("physical", 3.0), ("fire", 1.0)]"#), &clip_len).unwrap();
    assert_eq!(split(&s, "light1").parts(), &[(phys, 0.75), (fire, 0.25)]);
    assert!(s.warnings.iter().any(|w| w.contains("light1") && w.contains("don't sum to 1")), "{:?}", s.warnings);

    let s = load(&with(r#"[("physical", 0.5), ("fire", 0.25), ("frost", 0.125), ("shock", 0.125)]"#), &clip_len).unwrap();
    assert_eq!(split(&s, "light1").parts(), &[(phys, 0.5 / 0.875), (fire, 0.25 / 0.875), (frost, 0.125 / 0.875)]);
    assert!(!split(&s, "light1").parts().iter().any(|p| p.0 == shock));
    assert!(s.warnings.iter().any(|w| w.contains("more than 3 damage types")), "{:?}", s.warnings);

    let e = load(&with(r#"[("physical", -1.0)]"#), &clip_len).unwrap_err();
    assert_eq!(e.len(), 1, "{e:?}");
    assert_eq!(e[0].mov.as_deref(), Some("light1"));
    assert!(e[0].message.starts_with("hit 0: damage ratio"), "{}", e[0]);
}

fn packet_fighter(id: u64, defense: Defense, stamina: f32) -> Fighter {
    let s = sheet();
    Fighter {
        id: CharacterId(id),
        moveset: s.key,
        vitals: Vitals { health: Pool::full(100.0), stamina: Pool::full(stamina), poise: None },
        weapon: s.weapon,
        hurt: HurtShape::from_capsule(0.4, 1.8),
        offense: Offense { attack: 20.0 },
        defense,
        hostile: true,
        min_tier: Tier::Small,
        poise: sf_combat::PoiseSpec::default(),
    }
}

fn packet_contact(damage: DamageSplit, guarded: bool) -> Contact {
    Contact {
        attacker: CharacterId(1),
        defender: CharacterId(2),
        move_key: RuleKey::of("test.light1"),
        hit: 0,
        strength: 0.5,
        kind: TagId::of("slash"),
        mv: 1.5,
        damage,
        poise: 0.0,
        armor: 1.0,
        flags: HitMask(0),
        guard_damage: 20.0,
        point: Vec3::ZERO,
        region: None,
        direction: Vec3::Z,
        side: Side::Front,
        defender_state: DefenderState { guarded, ..DefenderState::default() },
        luck: 0.5,
        drawn: None,
        facing: Vec3::Z,
        shot: None,
    }
}

/// `StandardRules` (flat default): `attack x mv x strength x (1 - absorb)` (20 x 1.5 x 0.5 x 0.5 =
/// 7.5) split by the row's ratios with one absorb for every type, `defender.health` is minus the
/// packet's sum, a guard scales every type by `(1 - guard_absorb)`, and no buildup.
#[test]
fn standard_rules_split_damage_by_the_row_with_one_flat_absorb() {
    let rules = StandardRules::default();
    let (phys, fire) = (DamageType::of("physical"), DamageType::of("fire"));
    let attacker = packet_fighter(1, Defense { absorb: 0.0, guard_absorb: 0.0, guard_stability: 1.0 }, 100.0);
    let defender = packet_fighter(2, Defense { absorb: 0.5, guard_absorb: 0.75, guard_stability: 1.0 }, 100.0);
    let (split, _) = DamageSplit::from_ratios(&[(phys, 0.75), (fire, 0.25)]).unwrap();

    let o = rules.resolve_contact(&packet_contact(split, false), &attacker, &defender);
    assert!(o.landed && !o.guarded);
    assert_eq!(o.damage.as_slice(), &[(phys, 5.625), (fire, 1.875)]);
    assert_eq!(o.defender, PoolDelta { health: -7.5, stamina: 0.0, poise: 0.0 });
    assert!(o.buildup.is_empty());

    // Guarded: 7.5 x (1 - 0.75) = 1.875, split alike; stamina 20 x 0.55 / 1 = 11.
    let o = rules.resolve_contact(&packet_contact(split, true), &attacker, &defender);
    assert!(o.guarded && !o.guard_break);
    assert_eq!(o.damage.as_slice(), &[(phys, 1.40625), (fire, 0.46875)]);
    assert_eq!(o.defender, PoolDelta { health: -1.875, stamina: -11.0, poise: 0.0 });
    assert!(o.buildup.is_empty());

    // One type: the whole hit, the same number as before the packet.
    let o = rules.resolve_contact(&packet_contact(DamageSplit::single(phys), false), &attacker, &defender);
    assert_eq!(o.damage.as_slice(), &[(phys, 7.5)]);
    assert_eq!(o.defender.health, -7.5);
    // Full absorb: an empty packet, no health change.
    let wall = packet_fighter(3, Defense { absorb: 1.0, guard_absorb: 0.0, guard_stability: 1.0 }, 100.0);
    let o = rules.resolve_contact(&packet_contact(split, false), &attacker, &wall);
    assert!(o.landed && o.damage.is_empty());
    assert_eq!(o.defender.health, 0.0);
}

/// Through the pipeline: the hit row's split reaches the rules' `Contact` and the defender loses
/// the packet's sum.
#[test]
fn the_rows_split_reaches_the_contact_through_the_pipeline() {
    let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
    let rules = Recording(StandardRules::default(), seen.clone());
    let mut w = World::new(Box::new(rules));
    w.spawn(Vec3::ZERO, 0.0);
    w.spawn(Vec3::new(0.0, 0.0, 1.0), std::f32::consts::PI);
    w.settle();
    for t in 0..60 {
        w.run(&[if t == 0 { press(ActionClass::Light) } else { Command::default() }]);
    }
    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 1, "{seen:?}");
    assert_eq!(seen[0].0.parts(), &[(DamageType::of("physical"), 1.0)]);
    assert_eq!(seen[0].1, 10.0, "attack 10 x mv 1 x strength 1");
    assert_eq!(w.actors[1].fighter.vitals.health.cur, 90.0);
}

/// Wraps rules and records each contact's split and the outcome's damage sum.
struct Recording(StandardRules, Arc<std::sync::Mutex<Vec<(DamageSplit, f32)>>>);

impl CombatRules for Recording {
    fn begin_swing(&self, swing: &Swing<'_>) -> SwingPlan {
        self.0.begin_swing(swing)
    }
    fn resolve_contact(&self, c: &Contact, a: &Fighter, d: &Fighter) -> Outcome {
        let o = self.0.resolve_contact(c, a, d);
        self.1.lock().unwrap().push((c.damage, packet_sum(&o.damage)));
        o
    }
    fn can_start(&self, who: &Fighter, class: ActionClass) -> bool {
        self.0.can_start(who, class)
    }
    fn cost(&self, who: &Fighter, paid: sf_combat::Paid, base: f32, strength: f32) -> PoolDelta {
        self.0.cost(who, paid, base, strength)
    }
    fn regen(&self, who: &Fighter, state: RegenState) -> PoolDelta {
        self.0.regen(who, state)
    }
}

// --- Poise (C3a) ---------------------------------------------------------------------------------

/// Actor 0 swings light1 (mv 1, tier Small: poise 1 x `combat.poise.per_mv` 10) and runs until it
/// is back in Loco; returns the landed hits' tiers.
fn swing_light(w: &mut World) -> Vec<Tier> {
    let from = w.log.len();
    w.press(ActionClass::Light);
    for _ in 0..200 {
        w.idle();
        if w.actors[0].state.mov == loco() {
            break;
        }
    }
    w.log[from..].iter().filter_map(|&(_, e)| if let CombatEvent::HitLanded { tier, .. } = e { Some(tier) } else { None }).collect()
}

/// A defender with a 15-poise pool: the first light (10 poise) only flinches (`Additive`, pool 5);
/// the second empties it: `Small` one up = `Medium`, the pool refills to 15 and the defender is
/// poise-broken for `combat.poise.broken_s` (1 s = 60 ticks).
#[test]
fn a_poise_pool_flinches_then_breaks_one_tier_up_and_refills() {
    let mut w = World::duel(1.0);
    w.actors[1].fighter.vitals.poise = Some(Pool::full(15.0));
    assert_eq!(swing_light(&mut w), [Tier::Additive]);
    assert_eq!(w.actors[1].fighter.vitals.poise.unwrap().cur, 5.0);
    assert!(!w.actors[1].fight.poise_broken(w.tick));
    let from = w.log.len();
    assert_eq!(swing_light(&mut w), [Tier::Medium]);
    let hit = w.log[from..].iter().find(|(_, e)| matches!(e, CombatEvent::HitLanded { .. })).unwrap().0;
    assert_eq!(w.actors[1].fight.poise_broken_until, Some(Tick(hit.0 + 60)));
    assert_eq!(w.actors[1].fight.poise_hit, Some(hit));
    // Refilled at the break (no regen yet: the delay runs from the hit).
    assert_eq!(w.actors[1].fighter.vitals.poise.unwrap().cur, 15.0);
    // Without a pool every light staggers at its row tier, as before.
    let mut w = World::duel(1.0);
    assert_eq!(swing_light(&mut w), [Tier::Small]);
    assert_eq!(swing_light(&mut w), [Tier::Small]);
}

/// A boss's `break_tier` replaces the step up; a breaking hit that overflows the pool by more than
/// `combat.poise.knockdown_overflow` (0.5) x max knocks down.
#[test]
fn break_tier_and_overflow_escalate_through_the_pipeline() {
    let mut w = World::duel(1.0);
    w.actors[1].fighter.vitals.poise = Some(Pool { cur: 5.0, max: 15.0 });
    w.actors[1].fighter.poise.break_tier = Some(Tier::Large);
    w.actors[1].fight.poise_hit = Some(w.tick);
    assert_eq!(swing_light(&mut w), [Tier::Large]);
    // 10 poise on 2 left: 8 over > 7.5.
    let mut w = World::duel(1.0);
    w.actors[1].fighter.vitals.poise = Some(Pool { cur: 2.0, max: 15.0 });
    w.actors[1].fight.poise_hit = Some(w.tick);
    assert_eq!(swing_light(&mut w), [Tier::Knockdown]);
}

/// Poise regenerates only `regen_delay` (2 s = 120 ticks) after the last poise damage, at
/// `regen_per_s` (0.25 x max 15 = 3.75/s = 0.0625 per tick), up to the maximum.
#[test]
fn poise_regenerates_after_its_delay() {
    let mut w = World::duel(10.0);
    w.actors[1].fighter.vitals.poise = Some(Pool { cur: 5.0, max: 15.0 });
    w.actors[1].fight.poise_hit = Some(w.tick);
    for _ in 0..119 {
        w.idle();
    }
    assert_eq!(w.actors[1].fighter.vitals.poise.unwrap().cur, 5.0);
    w.idle();
    assert_eq!(w.actors[1].fighter.vitals.poise.unwrap().cur, 5.0625);
    w.idle();
    assert_eq!(w.actors[1].fighter.vitals.poise.unwrap().cur, 5.125);
    for _ in 0..400 {
        w.idle();
    }
    assert_eq!(w.actors[1].fighter.vitals.poise.unwrap().cur, 15.0);
}

/// `StandardRules`: unguarded poise damage = the contact's poise x the defender's armor scale;
/// guarded hits cost stamina, not poise.
#[test]
fn standard_rules_poise_damage_scales_by_armor_and_skips_guarded_hits() {
    let rules = StandardRules::default();
    let a = packet_fighter(1, Defense { absorb: 0.0, guard_absorb: 0.0, guard_stability: 1.0 }, 100.0);
    let d = packet_fighter(2, Defense { absorb: 0.0, guard_absorb: 0.0, guard_stability: 1.0 }, 100.0);
    let mut c = packet_contact(DamageSplit::single(DamageType::of("physical")), false);
    c.poise = 12.0;
    assert_eq!(rules.resolve_contact(&c, &a, &d).defender.poise, -12.0);
    c.armor = 0.25;
    assert_eq!(rules.resolve_contact(&c, &a, &d).defender.poise, -3.0);
    c.armor = 0.0;
    assert_eq!(rules.resolve_contact(&c, &a, &d).defender.poise, 0.0);
    c.armor = 1.0;
    c.defender_state.guarded = true;
    assert_eq!(rules.resolve_contact(&c, &a, &d).defender.poise, 0.0);
}

/// A row's `poise` overrides `mv x per_mv`; a move's `armor` windows compile to move time (the
/// lowest open scale wins, 1 outside); bad ones are refused.
#[test]
fn poise_rows_and_armor_windows_compile() {
    let s = sheet();
    assert_eq!(s.moves.moves[&s.rule_key("light1")].hits[0].poise, None);
    let row = r#"mv: 1.0, stamina: 12.0, kind: "slash", tier: Small, stop: 0.05)],
            next: { Light: "light2" },"#;
    let edit = |with: &str| SHEET.replacen(row, &row.replacen("stop: 0.05)", &format!("stop: 0.05{with})"), 1), 1);
    let s = load(&edit(", poise: 25.0"), &clip_len).unwrap();
    assert_eq!(s.moves.moves[&s.rule_key("light1")].hits[0].poise, Some(25.0));
    assert!(load(&edit(", poise: -1.0"), &clip_len).is_err());

    let hits = "hits: [(window: (0.18, 0.32), mv: 1.0";
    let armored = |w: &str| SHEET.replacen(hits, &format!("armor: [{w}], {hits}"), 1);
    let s = load(&armored("(0.10, 0.30, 0.5), (0.20, End, 0.25)"), &clip_len).expect("armor windows compile");
    let l1 = &s.moves.moves[&s.rule_key("light1")];
    let t = sf_action::ClockTime::from_ticks;
    assert_eq!(l1.armor_at(t(3)), 1.0);
    assert_eq!(l1.armor_at(t(7)), 0.5);
    assert_eq!(l1.armor_at(t(15)), 0.25);
    assert_eq!(l1.armor_at(t(29)), 0.25);
    assert_eq!(l1.armor_at(l1.length), 1.0);
    let e = load(&armored("(0.10, 0.30, -0.5)"), &clip_len).unwrap_err();
    assert!(e.iter().any(|e| e.mov.as_deref() == Some("light1") && e.message.starts_with("armor:")), "{e:?}");
}

// ---------------------------------------------------------------------------------------------
// Knockdown and backstep (C2c)

/// The test sheet with a knockdown: the thrust knocks down, `(Knockdown, Front)` goes down under
/// physics and gets up (roll-out 0.5 s, free 0.8 s of a 1.2 s clip), and a neutral-stick backstep.
fn knockdown_text() -> String {
    let text = SHEET
        .replace(r#"kind: "pierce", tier: Medium"#, r#"kind: "pierce", tier: Knockdown"#)
        .replace(
            r#"(Medium, Front): (slot: "react.test.medium.front") }"#,
            r#"(Medium, Front): (slot: "react.test.medium.front"), (Knockdown, Front): (slot: "react.test.down", get_up: (slot: "react.test.get_up", roll_out: 0.5, free: 0.8)) }"#,
        )
        .replace(
            r#"        "roll": ("#,
            r#"        "backstep": (
            category: Dodge, classes: [Dodge], from: [Any], rank: 20, still: true,
            slots: ["dodge.test.backstep"], cost: 12.0, iframes: [(0.0, 0.2, All)],
            windows: [Cancel([Move], 0.5, End)],
        ),
        "roll": ("#,
        );
    assert!(text.contains("tier: Knockdown") && text.contains("react.test.down") && text.contains("\"backstep\""), "the test sheet changed");
    text
}

fn knockdown_sheet() -> CompiledSheet {
    load(&knockdown_text(), &clip_len).expect("knockdown sheet loads")
}

#[test]
fn a_knockdown_compiles_to_a_physics_down_and_a_get_up_with_exact_windows() {
    use sf_action::{ClassSet, ClockTime, ExitOn, ExitTo, Owner, WindowKind};
    let s = knockdown_sheet();
    assert!(s.warnings.is_empty(), "{:?}", s.warnings);
    let down = s.rule_key("react.knockdown.front");
    let up = s.rule_key("react.knockdown.front.get_up");
    assert_eq!(s.reactions.lookup(Tier::Knockdown, Side::Back), Some(down), "a missing side falls back to front");
    assert_eq!(s.reactions.lookup(Tier::Death, Side::Left), Some(down), "a death goes down under physics too");
    // Down: physics-owned, out only on the hand-back into the get-up; its slot loops; invulnerable.
    let rule = s.rules.iter().find(|r| RuleKey::of(&r.id) == down).unwrap();
    assert_eq!(rule.owner, Owner::Physics);
    assert_eq!(rule.exits.len(), 1);
    assert_eq!(rule.exits[0].on, ExitOn::HandBack);
    assert!(matches!(&rule.exits[0].to, ExitTo::Rule(id) if RuleKey::of(id) == up));
    let info = |slot: &str| &s.slots.iter().find(|(n, _)| n == slot).unwrap().1;
    assert_eq!(info("react.test.down").length, None);
    assert!(info("react.test.down").windows.is_empty());
    assert_eq!(s.moves.moves[&down].iframes, vec![(ClockTime::ZERO, ClockTime(u32::MAX), HitMask::ALL)]);
    // Get-up: 1.2 s = 72 ticks; i-frames to the roll-out (30), dodge from it, the free classes from 48.
    let spec = &s.moves.moves[&up];
    let (roll, free, end) = (ClockTime::from_ticks(30), ClockTime::from_ticks(48), ClockTime::from_ticks(72));
    assert_eq!((spec.length, spec.regen_from), (end, free));
    assert_eq!(spec.iframes, vec![(ClockTime::ZERO, roll, HitMask::ALL)]);
    let (dodge, all) = (ClassSet::of(&[ActionClass::Dodge]), ClassSet::of(&sf_combat::REACTION_FREE));
    let got: Vec<_> = info("react.test.get_up").windows.iter().map(|w| (w.kind, w.start, w.end)).collect();
    assert_eq!(
        got,
        vec![
            (WindowKind::Accept(dodge), roll, end),
            (WindowKind::Cancel(dodge), roll, end),
            (WindowKind::Accept(all), free, end),
            (WindowKind::Cancel(all), free, end),
            (WindowKind::IFrames(HitMask::ALL), ClockTime::ZERO, roll),
        ]
    );

    let bad = knockdown_text().replace("roll_out: 0.5", "roll_out: -1.0");
    let errs = load(&bad, &clip_len).unwrap_err();
    assert!(errs.iter().any(|e| e.message.starts_with("get_up:")), "{errs:?}");
    let missing = load(&knockdown_text().replace("react.test.get_up", "react.test.nothing"), &clip_len).expect("compiles");
    assert_eq!(missing.warnings, vec!["moveset 'test_sword': get-up slot 'react.test.nothing' has no clip; knockdown 'react.knockdown.front' dropped".to_owned()]);
    assert_eq!(missing.reactions.lookup(Tier::Knockdown, Side::Front), missing.reactions.lookup(Tier::Medium, Side::Front));
}

#[test]
fn a_players_knockdown_holds_under_physics_invulnerable_until_the_hand_back_then_rolls_out() {
    let mut w = World::with_sheet(Box::new(StandardRules::default()), &knockdown_sheet());
    w.spawn(Vec3::ZERO, 0.0);
    let d = w.spawn(Vec3::new(0.0, 0.0, 1.0), std::f32::consts::PI);
    w.actors[d].player = true;
    w.settle();
    let (down, up) = (w.key("react.knockdown.front"), w.key("react.knockdown.front.get_up"));
    w.press(ActionClass::Heavy);
    let landed = (0..60).find_map(|_| {
        w.idle().events.iter().find_map(|e| match *e {
            CombatEvent::HitLanded { tier, .. } => Some(tier),
            _ => None,
        })
    });
    assert_eq!(landed, Some(Tier::Knockdown));
    // The blow rides with the forced move: along the attack (+Z), the thrust's motion value.
    let push = w.actors[d].state.push.expect("pushed");
    assert_eq!((push.direction, push.strength, push.terminal), (Vec3::Z, 1.5, false));
    w.idle();
    assert!(w.started(d, down));
    assert_eq!(w.actors[d].out.takeover, Some(push), "the start tick asks for the takeover");
    assert!(w.actors[d].state.push.is_none());
    // Down: held past its clip's length, nothing latches, a second thrust is evaded.
    let defender = w.actors[d].fighter.id;
    let thrust = w.key("thrust");
    let mut second = false;
    for i in 0..150u32 {
        let attack = if i == 90 { press(ActionClass::Heavy) } else { Command::default() };
        let mash = match i % 10 {
            0 => press(ActionClass::Light),
            5 => press(ActionClass::Dodge),
            _ => Command::default(),
        };
        w.run(&[attack, mash]);
        second |= w.started(0, thrust);
        let a = &w.actors[d];
        assert_eq!(a.state.mov, down, "tick {i}: held until the hand-back");
        assert!(a.out.takeover.is_none() && a.state.buffer.latched.is_empty(), "tick {i}");
    }
    assert!(second, "the second thrust ran");
    assert_eq!(w.landings().len(), 1, "invulnerable while down");
    assert!(w.log.iter().any(|(_, e)| matches!(*e, CombatEvent::Evaded { defender: who, .. } if who == defender)));
    // The hand-back plays the get-up; a dodge mashed from its first tick rolls out at 0.5 s exactly.
    w.actors[d].hand_back = true;
    w.idle();
    assert!(w.started(d, up));
    let t0 = w.tick;
    loop {
        w.run(&[Command::default(), press(ActionClass::Dodge)]);
        if w.actors[d].state.mov != up {
            break;
        }
        assert!(w.tick.0 - t0.0 < 72, "no roll-out");
    }
    assert!(w.started(d, w.key("backstep")), "a neutral dodge out of the get-up is the backstep");
    assert_eq!(w.tick.0 - t0.0, 30);
}

/// One knocked down by a first thrust, who then takes a second one; `set` changes it in between. Landings, and the world.
fn thrust_at_the_downed(health: f32, set: impl FnOnce(&mut World)) -> (Vec<Tier>, World) {
    let mut w = World::with_sheet(Box::new(StandardRules::default()), &knockdown_sheet());
    w.spawn(Vec3::ZERO, 0.0);
    w.spawn(Vec3::new(0.0, 0.0, 1.0), std::f32::consts::PI);
    w.settle();
    w.press(ActionClass::Heavy);
    w.until_loco(0, 200);
    assert_eq!(w.actors[1].state.mov, w.key("react.knockdown.front"));
    w.actors[1].fighter.vitals.health.cur = health;
    w.log.clear();
    set(&mut w);
    w.press(ActionClass::Heavy);
    for _ in 0..60 {
        w.idle();
    }
    let tiers = w.log.iter().filter_map(|(_, e)| if let CombatEvent::HitLanded { tier, .. } = e { Some(*tier) } else { None }).collect();
    (tiers, w)
}

#[test]
fn one_that_lies_is_struck_without_a_reaction_and_can_die_of_it() {
    let (tiers, w) = thrust_at_the_downed(90.0, |_| ());
    assert_eq!(tiers, [Tier::Additive]);
    assert!(w.actors[1].fighter.vitals.health.cur < 90.0 && w.actors[1].state.forced.is_none());
    assert_eq!(w.actors[1].state.mov, w.key("react.knockdown.front"), "it still lies");
    let (tiers, w) = thrust_at_the_downed(1.0, |_| ());
    assert_eq!(tiers, [Tier::Death]);
    assert!(w.actors[1].fighter.dead());
    assert_eq!(w.actors[1].state.mov, w.key("react.knockdown.front"), "dead on the ground, under physics");
}

#[test]
fn who_can_be_struck_while_down_is_tuned() {
    assert!(thrust_at_the_downed(90.0, |w| w.movesets.down.others = false).0.is_empty());
    assert!(thrust_at_the_downed(90.0, |w| w.actors[1].player = true).0.is_empty());
    assert_eq!(thrust_at_the_downed(90.0, |w| { w.actors[1].player = true; w.movesets.down.players = true; }).0.len(), 1);
}

#[test]
fn a_blade_meets_the_body_where_it_lies() {
    let lie = |x: f32| move |w: &mut World| w.actors[1].lying = Some(vec![(Vec3::new(x, 1.0, 0.0), Vec3::new(x, 1.0, 1.0), 0.2)]);
    assert_eq!(thrust_at_the_downed(90.0, lie(0.0)).0.len(), 1);
    assert!(thrust_at_the_downed(90.0, lie(2.0)).0.is_empty(), "it slid 2 m aside");
    let hurt = sf_combat::laid(&HurtShape::from_capsule(0.4, 1.8), &[(Vec3::new(0.0, 0.2, -0.8), Vec3::new(0.0, 0.2, 0.8), 0.15)]);
    let fly = |y: f32| sf_combat::projectile::entry(&hurt, 0.0, Vec3::new(-2.0, y, 0.0), Vec3::new(2.0, y, 0.0), 0.03);
    assert!(fly(0.25).is_some() && fly(1.0).is_none(), "an arrow over it goes on");
}

#[test]
fn a_neutral_dodge_backsteps_and_a_directed_one_rolls() {
    let mut w = World::with_sheet(Box::new(StandardRules::default()), &knockdown_sheet());
    w.spawn(Vec3::ZERO, 0.0);
    w.settle();
    w.press(ActionClass::Dodge);
    assert!(w.started(0, w.key("backstep")));
    w.until_loco(0, 120);
    let mut cmd = press(ActionClass::Dodge);
    cmd.stick = Vec2::Y;
    w.run(&[cmd]);
    assert!(w.started(0, w.key("roll")));
    let backstep = w.key("backstep");
    assert!(w.actors[0].out.refusals.iter().any(|r| r.rule == backstep && r.reason == Refused::Still));
}

// ---------------------------------------------------------------------------------------------
// Consumables mid-fight (C32)

/// An item-use move: sip at 0.8 s of 1.4 s, walking at half the walk speed on the upper body,
/// half poise damage throughout, no cancel before 1.1 s.
const USE_MOVE: &str = r#"moves: {
        "use": (
            category: Interact, classes: [Item], from: [Any], rank: 10,
            slots: ["use.test.drink"], use_item: (sip: 0.8), move_scale: Some(0.5), layer: Upper,
            armor: [(0.0, End, 0.5)],
            windows: [Cancel([Move, Dodge, Guard], 1.1, End)],
        ),"#;

fn use_sheet_with(moves: &str) -> Result<CompiledSheet, Vec<sf_combat::SheetError>> {
    let text = SHEET.replacen("moves: {", moves, 1);
    assert_ne!(text, SHEET, "the test sheet has a moves map");
    load(&text, &clip_len)
}

/// Two casting moves told apart by the host's variant; the release at 0.5 s.
const CAST_MOVES: &str = r#"moves: {
        "cast_a": (
            category: Interact, classes: [Cast], from: [Any], rank: 10, variant: ["glow"],
            slots: ["use.test.drink"], cast: (release: 0.5), move_scale: Some(0.5), layer: Upper,
            windows: [Cancel([Move, Dodge, Guard], 0.8, End)],
        ),
        "cast_b": (
            category: Interact, classes: [Cast], from: [Any], rank: 10, variant: ["throw", "spit"],
            slots: ["use.test.drink"], cast: (release: 0.5), move_scale: Some(0.5), layer: Upper,
            windows: [Cancel([Move, Dodge, Guard], 0.8, End)],
        ),"#;

fn cast_world(variant: Option<&str>) -> World {
    let sheet = use_sheet_with(CAST_MOVES).expect("cast sheet loads");
    assert!(sheet.warnings.is_empty(), "{:?}", sheet.warnings);
    let mut w = World::with_sheet(Box::new(StandardRules::default()), &sheet);
    w.spawn(Vec3::ZERO, 0.0);
    w.spawn(Vec3::new(0.0, 0.0, 1.0), std::f32::consts::PI);
    w.settle();
    w.actors[1].variant = variant.map(TagId::of);
    w
}

fn casts(w: &World) -> Vec<(Tick, CombatEvent)> {
    let cast = |e: &CombatEvent| matches!(e, CombatEvent::CastStart { .. } | CombatEvent::CastRelease { .. } | CombatEvent::CastCancelled { .. });
    w.log.iter().filter(|(_, e)| cast(e)).copied().collect()
}

#[test]
fn a_cast_plays_the_move_of_the_readied_variant_and_releases_once() {
    for (variant, mov) in [(Some("glow"), Some("cast_a")), (Some("spit"), Some("cast_b")), (Some("other"), None), (None, None)] {
        let mut w = cast_world(variant);
        let who = w.actors[1].fighter.id;
        w.run(&[Command::default(), press(ActionClass::Cast)]);
        let start = w.tick;
        assert_eq!(mov.is_some_and(|m| w.started(1, w.key(m))), mov.is_some(), "{variant:?}");
        w.until_loco(1, 400);
        let want = if mov.is_some() { vec![(start, CombatEvent::CastStart { who }), (Tick(start.0 + 29), CombatEvent::CastRelease { who })] } else { vec![] };
        assert_eq!(casts(&w), want, "{variant:?}");
        assert!(uses(&w, 1).is_empty(), "a cast is no item use");
    }
}

#[test]
fn a_hit_before_the_release_cancels_the_cast() {
    let mut w = cast_world(Some("glow"));
    let who = w.actors[1].fighter.id;
    w.run(&[press(ActionClass::Light), press(ActionClass::Cast)]);
    w.until_loco(1, 400);
    assert_eq!(w.landings().len(), 1, "{:?}", w.log);
    let ev: Vec<_> = casts(&w).into_iter().map(|(_, e)| e).collect();
    let released = w.landings()[0].0.0 >= casts(&w)[0].0.0 + 29;
    assert_eq!(ev, [CombatEvent::CastStart { who }, if released { CombatEvent::CastRelease { who } } else { CombatEvent::CastCancelled { who } }]);
    assert!(!released, "the test's swing lands before the release");
}

#[test]
fn cast_load_checks() {
    for (from, to, why) in [
        ("classes: [Cast], from: [Any], rank: 10, variant: [\"glow\"]", "classes: [Interact], from: [Any], rank: 10, variant: [\"glow\"]", "only a Cast move"),
        ("cast: (release: 0.5)", "cast: (release: -1.0)", "a time >= 0"),
        ("cast: (release: 0.5)", "cast: (release: 0.5), use_item: (sip: 0.5)", "one or the other"),
    ] {
        let err = use_sheet_with(&CAST_MOVES.replace(from, to)).unwrap_err();
        assert!(err.iter().any(|e| e.message.contains(why)), "{to}: {err:?}");
    }
}

fn use_world() -> World {
    let sheet = use_sheet_with(USE_MOVE).expect("use sheet loads");
    let mut w = World::with_sheet(Box::new(StandardRules::default()), &sheet);
    w.spawn(Vec3::ZERO, 0.0);
    w.spawn(Vec3::new(0.0, 0.0, 1.0), std::f32::consts::PI);
    w.settle();
    w
}

/// `(tick, event)` of actor `i`'s item-use events.
fn uses(w: &World, i: usize) -> Vec<(Tick, CombatEvent)> {
    let who = w.actors[i].fighter.id;
    w.log
        .iter()
        .filter(|(_, e)| matches!(*e, CombatEvent::ItemUse { who: x, .. } | CombatEvent::ItemUseCancelled { who: x } if x == who))
        .copied()
        .collect()
}

/// Actor 1 (the drinker) presses Item; actor 0 presses `attack` on the same tick (if any). Runs until
/// the drinker is back in Loco; returns the drinker's start tick.
fn drink(w: &mut World, attack: Option<ActionClass>) -> Tick {
    let a0 = attack.map(press).unwrap_or_default();
    w.run(&[a0, press(ActionClass::Item)]);
    assert!(w.started(1, w.key("use")), "the drink starts on its press");
    let start = w.tick;
    w.until_loco(1, 400);
    start
}

#[test]
fn an_item_use_move_compiles_to_a_walking_upper_body_move_and_others_stay_clip() {
    let s = use_sheet_with(USE_MOVE).unwrap();
    let rule = |m: &str| s.rules.iter().find(|r| r.id == format!("test_sword.{m}")).unwrap().clone();
    let drink = rule("use");
    assert_eq!((drink.owner, drink.steer, drink.move_scale, drink.layer), (sf_action::Owner::Sim, true, 0.5, sf_action::Layer::Upper));
    let light = rule("light1");
    assert!(matches!(light.owner, sf_action::Owner::Clip { .. }));
    assert_eq!((light.steer, light.move_scale, light.layer), (false, 1.0, sf_action::Layer::Full));
    let spec = &s.moves.moves[&s.rule_key("use")];
    assert_eq!(spec.sip, Some(sf_action::ClockTime::from_secs(0.8)));
    assert_eq!(s.moves.moves[&s.rule_key("light1")].sip, None);
    assert!(s.warnings.is_empty(), "{:?}", s.warnings);
}

#[test]
fn item_use_load_checks() {
    // A cancel before the sip warns (the use could end unspent).
    let early = USE_MOVE.replace("Cancel([Move, Dodge, Guard], 1.1, End)", "Cancel([Dodge], 0.5, End)");
    let s = use_sheet_with(&early).unwrap();
    assert!(s.warnings.iter().any(|w| w.contains("before the sip")), "{:?}", s.warnings);
    // A clip shorter than the sip (a mod's) keeps the move: a warning, the sip on the last tick.
    let late = use_sheet_with(&USE_MOVE.replace("sip: 0.8", "sip: 1.4")).unwrap();
    assert!(late.warnings.iter().any(|w| w.contains("past the move's end")), "{:?}", late.warnings);
    let spec = &late.moves.moves[&late.rule_key("use")];
    assert!(spec.sip.unwrap() < spec.length, "{:?} vs {:?}", spec.sip, spec.length);
    // Only an Item move uses an item; the sip is a time >= 0; the scale in [0, 1].
    for (from, to) in [("classes: [Item]", "classes: [Interact]"), ("sip: 0.8", "sip: -1.0"), ("Some(0.5)", "Some(1.5)")] {
        let err = use_sheet_with(&USE_MOVE.replace(from, to)).unwrap_err();
        assert!(err.iter().any(|e| e.message.contains("use_item") || e.message.contains("move_scale")), "{to}: {err:?}");
    }
}

#[test]
fn a_drink_sips_once_on_its_tick_walking_at_the_cap() {
    let mut w = use_world();
    // Full stick forward the whole time: the drink walks (it never runs) and keeps playing.
    let stick = Command { stick: Vec2::Y, ..Command::default() };
    let mut first = press(ActionClass::Item);
    first.stick = Vec2::Y;
    w.run(&[Command::default(), first]);
    assert!(w.started(1, w.key("use")));
    let start = w.tick;
    for _ in 0..30 {
        w.run(&[Command::default(), stick]);
        assert_eq!(w.actors[1].state.mov, w.key("use"));
        assert_eq!(format!("{:?}", w.actors[1].out.intent.gait), "Walk");
        assert!(w.actors[1].out.intent.desired_velocity.length() > 0.0, "the stick steers the drink");
    }
    w.until_loco(1, 400);
    // 0.8 s = 48 ticks; the start tick plays the first.
    assert_eq!(uses(&w, 1), vec![(Tick(start.0 + 47), CombatEvent::ItemUse { who: w.actors[1].fighter.id, spend: true, apply: true })]);
}

#[test]
fn a_hit_on_a_fighter_without_a_pool_cancels_the_drink_unspent() {
    let mut w = use_world();
    drink(&mut w, Some(ActionClass::Light));
    assert_eq!(w.landings().len(), 1, "{:?}", w.log);
    let who = w.actors[1].fighter.id;
    let ev = uses(&w, 1);
    assert_eq!(ev.len(), 1, "{ev:?}");
    assert_eq!(ev[0].1, CombatEvent::ItemUseCancelled { who });
    // Cancelled on the tick the reaction replaced the drink (the tick after the landing).
    assert_eq!(ev[0].0, w.landings()[0].0.next());
}

#[test]
fn a_held_poise_pool_flinches_and_the_drink_sips_after_the_hold() {
    let mut w = use_world();
    w.actors[1].fighter.vitals.poise = Some(Pool::full(100.0));
    let start = drink(&mut w, Some(ActionClass::Light));
    assert_eq!(w.landings().len(), 1, "{:?}", w.log);
    let ev = uses(&w, 1);
    assert_eq!(ev.len(), 1, "{ev:?}");
    assert_eq!(ev[0].1, CombatEvent::ItemUse { who: w.actors[1].fighter.id, spend: true, apply: true });
    // The flinch's hit-stop holds the drinker's clock: the sip comes later than unhit.
    assert!(ev[0].0.0 > start.0 + 47, "{ev:?}");
    // The armour halved the poise damage (light1 mv 1.0 x 10 per mv).
    assert_eq!(w.actors[1].fighter.vitals.poise.unwrap().cur, 95.0);
}

#[test]
fn spend_on_start_spends_on_the_press_and_applies_at_the_sip() {
    let mut w = use_world();
    w.movesets.use_item.spend_on_start = true;
    let who = w.actors[1].fighter.id;
    let start = drink(&mut w, None);
    assert_eq!(
        uses(&w, 1),
        vec![
            (start, CombatEvent::ItemUse { who, spend: true, apply: false }),
            (Tick(start.0 + 47), CombatEvent::ItemUse { who, spend: false, apply: true }),
        ]
    );
    // Interrupted: spent on the press, then cancelled, never applied.
    let mut w = use_world();
    w.movesets.use_item.spend_on_start = true;
    let start = drink(&mut w, Some(ActionClass::Light));
    let ev: Vec<_> = uses(&w, 1).into_iter().map(|(_, e)| e).collect();
    assert_eq!(ev, vec![CombatEvent::ItemUse { who, spend: true, apply: false }, CombatEvent::ItemUseCancelled { who }]);
    assert_eq!(uses(&w, 1)[0].0, start);
}

// ---------------------------------------------------------------------------------------------
// Roll by load (C27, combat-load.md)

/// The knockdown sheet (roll + backstep) with a roll per load class: `roll` light, `roll_mid`
/// medium (shorter), `roll_heavy` heavy (slower, shortest), each on its own slot (windows live on
/// the slot, BG-121); the backstep in all but Over.
fn load_text() -> String {
    let text = knockdown_text()
        .replace("rank: 20, still: true,", "rank: 20, still: true, load: [Light, Medium, Heavy],")
        .replace(
            "category: Dodge, classes: [Dodge], from: [Any], rank: 10,\n            slots: [\"dodge.test.roll\"],",
            "category: Dodge, classes: [Dodge], from: [Any], rank: 10, load: [Light],\n            slots: [\"dodge.test.roll\"],",
        )
        .replacen(
            "        \"roll\": (",
            r#"        "roll_mid": (
            category: Dodge, classes: [Dodge], from: [Any], rank: 10, load: [Medium],
            slots: ["dodge.test.roll.mid"], rate: 1.25, root_scale: 0.65, square_up: Stick,
            cost: 12.0, iframes: [(0.02, 0.40, All)],
            windows: [Cancel([Light, Heavy], 0.66, End), Cancel([Dodge], 0.71, End), Cancel([Move], 0.76, End), NoTurn(0.0, End)],
        ),
        "roll_heavy": (
            category: Dodge, classes: [Dodge], from: [Any], rank: 10, load: [Heavy],
            slots: ["dodge.test.roll.heavy"], rate: 1.0, root_scale: 0.55, square_up: Stick,
            cost: 12.0, iframes: [(0.02, 0.37, All)],
            windows: [Cancel([Light, Heavy], 0.75, End), Cancel([Dodge], 0.80, End), Cancel([Move], 0.85, End), NoTurn(0.0, End)],
        ),
        "roll": ("#,
            1,
        );
    assert!(text.contains("load: [Light],") && text.contains("load: [Light, Medium, Heavy]") && text.contains("\"roll_heavy\""), "the test sheet changed");
    text
}

/// A fresh world with the load sheet, actor 0 at `load`, settled.
fn load_world(text: &str, load: LoadClass) -> World {
    let sheet = sf_combat::load(text, &clip_len).expect("load sheet loads");
    let mut w = World::with_sheet(Box::new(StandardRules::default()), &sheet);
    w.spawn(Vec3::ZERO, 0.0);
    w.actors[0].load = load;
    w.settle();
    w
}

fn directed_dodge() -> Command {
    let mut cmd = press(ActionClass::Dodge);
    cmd.stick = Vec2::Y;
    cmd
}

#[test]
fn a_load_sheet_compiles_its_classes_without_warnings() {
    let s = load(&load_text(), &clip_len).expect("loads");
    assert!(s.warnings.is_empty(), "{:?}", s.warnings);
    let entry = |m: &str| &s.rules.iter().find(|r| RuleKey::of(&r.id) == s.rule_key(m)).unwrap().entry;
    assert_eq!(entry("roll").load, vec![LoadClass::Light]);
    assert_eq!(entry("roll_mid").load, vec![LoadClass::Medium]);
    assert_eq!(entry("roll_heavy").load, vec![LoadClass::Heavy]);
    assert_eq!(entry("backstep").load, vec![LoadClass::Light, LoadClass::Medium, LoadClass::Heavy]);
    assert!(entry("light1").load.is_empty(), "attacks name no load");
}

#[test]
fn a_directed_dodge_rolls_the_variant_of_its_load_class() {
    let text = load_text();
    for (load, mov) in [(LoadClass::Light, "roll"), (LoadClass::Medium, "roll_mid"), (LoadClass::Heavy, "roll_heavy")] {
        let mut w = load_world(&text, load);
        w.run(&[directed_dodge()]);
        assert!(w.started(0, w.key(mov)), "{load:?} rolls {mov}, got {:?}", w.actors[0].state.mov);
        // Variants tried before the pick were refused on the load class (the chooser stops at the first that passes).
        assert!(w.actors[0].out.refusals.iter().all(|r| r.reason != Refused::Load || [w.key("roll"), w.key("roll_mid"), w.key("roll_heavy")].contains(&r.rule)));
    }
}

#[test]
fn over_the_cap_no_dodge_starts() {
    let text = load_text();
    let mut w = load_world(&text, LoadClass::Over);
    w.run(&[directed_dodge()]);
    assert!(!w.actors[0].out.started && w.actors[0].state.mov == loco(), "{:?}", w.actors[0].state.mov);
    let roll = w.key("roll");
    assert!(w.actors[0].out.refusals.iter().any(|r| r.rule == roll && r.reason == Refused::Load));
    // A still press: the backstep is refused on load too, nothing starts.
    let mut w = load_world(&text, LoadClass::Over);
    w.press(ActionClass::Dodge);
    let backstep = w.key("backstep");
    assert!(!w.actors[0].out.started && w.actors[0].state.mov == loco());
    assert!(w.actors[0].out.refusals.iter().any(|r| r.rule == backstep && r.reason == Refused::Load));
    // Nothing fires from the buffer either.
    for _ in 0..30 {
        w.idle();
        assert_eq!(w.actors[0].state.mov, loco());
    }
}

#[test]
fn a_still_dodge_backsteps_at_every_load_below_the_cap() {
    let text = load_text();
    for load in [LoadClass::Light, LoadClass::Medium, LoadClass::Heavy] {
        let mut w = load_world(&text, load);
        w.press(ActionClass::Dodge);
        assert!(w.started(0, w.key("backstep")), "{load:?}");
    }
}

#[test]
fn a_sheet_without_load_rolls_in_every_class() {
    let text = knockdown_text();
    for load in [LoadClass::Light, LoadClass::Medium, LoadClass::Heavy, LoadClass::Over] {
        let mut w = load_world(&text, load);
        w.run(&[directed_dodge()]);
        assert!(w.started(0, w.key("roll")), "{load:?}");
    }
    assert!(knockdown_sheet().warnings.is_empty());
}

#[test]
fn a_load_sheet_missing_a_class_roll_warns() {
    // Only the light roll: no roll at Medium or Heavy (the backstep is still, it doesn't count).
    let text = knockdown_text()
        .replace("rank: 20, still: true,", "rank: 20, still: true, load: [Light, Medium, Heavy],")
        .replace(
            "category: Dodge, classes: [Dodge], from: [Any], rank: 10,\n            slots: [\"dodge.test.roll\"],",
            "category: Dodge, classes: [Dodge], from: [Any], rank: 10, load: [Light],\n            slots: [\"dodge.test.roll\"],",
        );
    let s = load(&text, &clip_len).expect("loads");
    let load_warnings: Vec<_> = s.warnings.iter().filter(|w| w.contains("no roll at load")).collect();
    assert_eq!(load_warnings.len(), 2, "{:?}", s.warnings);
    assert!(load_warnings[0].ends_with("Medium") && load_warnings[1].ends_with("Heavy"), "{load_warnings:?}");
}
