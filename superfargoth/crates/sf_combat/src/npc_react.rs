//! NPC skill reactions (combat-npc.md "Skill reactions (C6c)"): what a fighter does about an
//! incoming swing, after a human-like delay, by skill.
//!
//! - **Delay**: a [`TargetTrace`] keeps the last [`TRACE_CAP`] tick snapshots of what the fighter
//!   sees of its target ([`Seen`]: the [`TargetView`] and the swing it shows, read from the target's
//!   `FightState`, which is the telegraph itself). The fighter reads the snapshot [`delay_ticks`] old:
//!   `lerp(delay_max_s, delay_floor_s, skill)`, never under `delay_floor_s` (its range starts at
//!   200 ms). The picker reads the same delayed view; own state is current.
//! - **One roll per incoming swing** (`(attacker, swing start)`, remembered in
//!   `NpcState.reacted_to`) once the delayed view shows a swing whose reach and arc cover the
//!   fighter: guard, dodge, parry or nothing, each odds pair `(lo, hi)` lerped by skill and
//!   partitioning `[0, 1)` (scaled down when they sum past 1). `unblockable` moves the guard and
//!   parry shares to dodge; `no_parry` drops the parry share; a class the sheet lacks or
//!   `can_start` refuses gives nothing. Guard is pressed at once, dodge at once away from the
//!   swing's arc, parry so the guarding item's window (decision 3) is centred on the predicted hit
//!   tick ± a jitter lerped by skill.
//! - **Counter** ([`counter`]): after a guarded, parried or dodged swing, the `counter` odds ask for
//!   a token with the `w_counter` placement bonus.
//! - **Aim error** ([`aim_error`]): `min(base × (1 - skill) + per_mps × target speed, max)`, signed
//!   by a roll; sampled at the press, applied to the command's view (Doom: accuracy falls as the
//!   player moves faster). A shot's ([`shot_error`]) is anywhere within that magnitude, both ways and up and down.
//!
//! Every roll is [`crate::roll`] over the world's net seed with its own salt, keyed on the swing's
//! start tick (not the tick it is seen), so every peer and every replay gets the same reaction.

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};
use glam::Vec3;
use sf_action::{CharacterId, TICK_HZ, Tick};
use sf_coords::WorldPos;
use sf_tunables::{Def, Net, Source, Unit, def};

use crate::npc::{Answer, NpcState, TargetView};
use crate::tokens::{TokenKind, TokenRequest, TokenTuning};

pub const DELAY_FLOOR_S: Def<f32> = def!(float "combat.npc.react.delay_floor_s" = 0.2)
    .range(0.2, 0.5)
    .unit(Unit::Seconds)
    .help("Reaction delay of a fighter at skill 1 (never under 200 ms: human visual reaction)")
    .source(Source::Reference("human visual reaction time ~200 ms, combat-npc.md \"Skill reactions\""))
    .net(Net::Gameplay);
pub const DELAY_MAX_S: Def<f32> = def!(float "combat.npc.react.delay_max_s" = 0.45)
    .range(0.2, 0.5)
    .unit(Unit::Seconds)
    .help("Reaction delay of a fighter at skill 0 (within the trace's 32 ticks)")
    .net(Net::Gameplay);
pub const PARRY_JITTER_MAX_S: Def<f32> = def!(float "combat.npc.react.parry_jitter_max_s" = 0.08)
    .range(0.0, 0.2)
    .unit(Unit::Seconds)
    .help("Largest error of an NPC parry's timing around the predicted hit, at skill 0")
    .net(Net::Gameplay);
pub const PARRY_JITTER_MIN_S: Def<f32> = def!(float "combat.npc.react.parry_jitter_min_s" = 0.02)
    .range(0.0, 0.2)
    .unit(Unit::Seconds)
    .help("Largest error of an NPC parry's timing around the predicted hit, at skill 1")
    .net(Net::Gameplay);
pub const SKILL_DEFAULT: Def<f32> = def!(float "combat.npc.skill.default" = 0.5)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Fighting skill (0..1) of a tactics table that sets none")
    .net(Net::Gameplay);
pub const AIM_BASE_DEG: Def<f32> = def!(float "combat.npc.aim.base_deg" = 6.0)
    .range(0.0, 15.0)
    .unit(Unit::Degrees)
    .help("Aim error of a skill-0 fighter at a standing target")
    .net(Net::Gameplay);
pub const AIM_PER_MPS_DEG: Def<f32> = def!(float "combat.npc.aim.per_mps_deg" = 1.5)
    .range(0.0, 5.0)
    .unit(Unit::Degrees)
    .help("Aim error added per m/s of the target's speed")
    .source(Source::Reference("Doom 2016: AI accuracy falls as player speed rises (GDC), combat-npc.md"))
    .net(Net::Gameplay);
pub const AIM_MAX_DEG: Def<f32> = def!(float "combat.npc.aim.max_deg" = 15.0)
    .range(0.0, 30.0)
    .unit(Unit::Degrees)
    .help("Largest aim error of an NPC swing or shot")
    .net(Net::Gameplay);

/// The reaction tunables (all `f32`).
pub const TUNABLES: [&Def<f32>; 8] = [&DELAY_FLOOR_S, &DELAY_MAX_S, &PARRY_JITTER_MAX_S, &PARRY_JITTER_MIN_S, &SKILL_DEFAULT, &AIM_BASE_DEG, &AIM_PER_MPS_DEG, &AIM_MAX_DEG];

/// Salt of the reaction roll stream.
pub const SALT_REACT: u64 = 0x7265_6163_0000_0002;
/// Salt of the parry timing jitter stream.
pub const SALT_PARRY: u64 = 0x7061_7272_0000_0003;
/// Salt of the counter roll stream.
pub const SALT_COUNTER: u64 = 0x636f_756e_0000_0004;
/// Salt of the aim error stream.
pub const SALT_AIM: u64 = 0x6169_6d00_0000_0005;
/// Salts of a shot's error, sideways and up.
pub const SALT_SHOT_YAW: u64 = 0x7368_6f74_0000_0006;
pub const SALT_SHOT_PITCH: u64 = 0x7368_6f74_0000_0007;

/// Snapshots a trace keeps (a capacity: 32 ticks hold `delay_max_s`'s 0.5 s range at 60 Hz).
// tunables: const (ring capacity; the delay itself is combat.npc.react.*)
pub const TRACE_CAP: usize = 32;

/// The reaction numbers (tunables above).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReactTuning {
    pub delay_floor_s: f32,
    pub delay_max_s: f32,
    pub parry_jitter_max_s: f32,
    pub parry_jitter_min_s: f32,
    pub skill_default: f32,
    pub aim_base_deg: f32,
    pub aim_per_mps_deg: f32,
    pub aim_max_deg: f32,
}

impl Default for ReactTuning {
    fn default() -> Self {
        Self::from_values(Def::default_value)
    }
}

impl ReactTuning {
    /// From tunable values.
    #[must_use]
    pub fn from_values(read: impl Fn(&Def<f32>) -> f32) -> Self {
        Self {
            delay_floor_s: read(&DELAY_FLOOR_S),
            delay_max_s: read(&DELAY_MAX_S),
            parry_jitter_max_s: read(&PARRY_JITTER_MAX_S),
            parry_jitter_min_s: read(&PARRY_JITTER_MIN_S),
            skill_default: read(&SKILL_DEFAULT),
            aim_base_deg: read(&AIM_BASE_DEG),
            aim_per_mps_deg: read(&AIM_PER_MPS_DEG),
            aim_max_deg: read(&AIM_MAX_DEG),
        }
    }
}

/// A table's reaction odds: `(lo, hi)` per answer, at skill 0 and skill 1.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ReactOdds {
    pub guard: (f32, f32),
    pub dodge: (f32, f32),
    pub parry: (f32, f32),
    /// Asking for a counter token after a guarded, parried or dodged swing.
    pub counter: (f32, f32),
}

/// A swing the target is making at someone, as the fighter sees it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Swing {
    pub attacker: CharacterId,
    /// The tick the attack started (with `attacker`, the swing's identity).
    pub start: Tick,
    /// The predicted tick of its first hit.
    pub hit_at: Tick,
    /// Its `reach_max` against this fighter's hurt radius, m.
    pub reach_m: f32,
    pub arc_deg: f32,
    /// This fighter's direction from the attacker's facing, degrees (signed, positive to the
    /// attacker's left).
    pub bearing_deg: f32,
    pub unblockable: bool,
    pub no_parry: bool,
}

impl Swing {
    /// Its reach and arc cover a fighter at centre distance `dist_m`.
    #[must_use]
    pub fn covers(&self, dist_m: f32) -> bool {
        dist_m <= self.reach_m && self.bearing_deg.abs() <= self.arc_deg / 2.0
    }
}

/// One tick of what the fighter sees of its target.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Seen {
    pub tick: Tick,
    pub view: TargetView,
    /// The swing the target is making, if any.
    pub swing: Option<Swing>,
    /// The middle of its body: what a shot is aimed at.
    pub middle: WorldPos,
    /// Over the ground, m/s.
    pub vel: Vec3,
}

/// The last [`TRACE_CAP`] snapshots of one target (host state, beside the fighter's `NpcState`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TargetTrace {
    seen: VecDeque<Seen>,
}

impl TargetTrace {
    /// Records this tick (a second snapshot of the same tick replaces the first; the oldest falls
    /// out past the capacity).
    pub fn push(&mut self, seen: Seen) {
        if self.seen.back().is_some_and(|s| s.tick == seen.tick) {
            self.seen.pop_back();
        }
        self.seen.push_back(seen);
        while self.seen.len() > TRACE_CAP {
            self.seen.pop_front();
        }
    }

    /// The newest snapshot at least `delay` ticks old at `now` (`None` until one is that old).
    #[must_use]
    pub fn at(&self, now: Tick, delay: u32) -> Option<&Seen> {
        let newest = now.0.checked_sub(delay)?;
        self.seen.iter().rev().find(|s| s.tick.0 <= newest)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.seen.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.seen.is_empty()
    }
}

/// `skill` clamped to `0..=1` (`NaN` reads as 0).
fn unit(skill: f32) -> f32 {
    if skill.is_nan() { 0.0 } else { skill.clamp(0.0, 1.0) }
}

fn lerp((lo, hi): (f32, f32), t: f32) -> f32 {
    lo + (hi - lo) * t
}

/// A fighter's skill: the table's (or `skill.default`) × the difficulty's `skill_scale`, clamped
/// to `0..=1`.
#[must_use]
pub fn effective_skill(table: Option<f32>, skill_scale: f32, tuning: &ReactTuning) -> f32 {
    unit(table.unwrap_or(tuning.skill_default) * skill_scale)
}

/// The reaction delay in ticks: `lerp(delay_max_s, delay_floor_s, skill)`, never under the floor,
/// rounded to the tick and kept inside the trace.
#[must_use]
pub fn delay_ticks(skill: f32, tuning: &ReactTuning) -> u32 {
    let floor = tuning.delay_floor_s;
    let s = lerp((tuning.delay_max_s.max(floor), floor), unit(skill)).max(floor);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)] // seconds of a 0.2-0.5 range
    let ticks = (s * TICK_HZ as f32).round().max(0.0) as u32;
    ticks.min(u32::try_from(TRACE_CAP - 1).unwrap_or(u32::MAX))
}

/// The guard, dodge and parry shares at `skill` (module docs: gates applied, scaled to sum ≤ 1).
#[must_use]
pub fn shares(odds: &ReactOdds, skill: f32, unblockable: bool, no_parry: bool) -> (f32, f32, f32) {
    let s = unit(skill);
    let (mut g, mut d, mut p) = (lerp(odds.guard, s).max(0.0), lerp(odds.dodge, s).max(0.0), lerp(odds.parry, s).max(0.0));
    if unblockable {
        d += g + p;
        g = 0.0;
        p = 0.0;
    } else if no_parry {
        p = 0.0;
    }
    let sum = g + d + p;
    if sum > 1.0 { (g / sum, d / sum, p / sum) } else { (g, d, p) }
}

/// Where a dodge goes, relative to the attacker's facing: out of its swing's arc.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DodgeSide {
    /// To the attacker's left (the fighter stands left of its facing).
    Left,
    Right,
    /// Straight away (dead ahead of the attacker).
    Back,
}

/// A fighter's answer to an incoming swing.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Reaction {
    /// Raise the guard now.
    Guard,
    /// Dodge now.
    Dodge(DodgeSide),
    /// Press the parry at this tick.
    Parry { press_at: Tick },
}

/// When the guarding item's parry window opens and how long it lasts (its data, decision 3).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParryTiming {
    /// Press to the window's start, ticks.
    pub open_ticks: u32,
    /// The window's length, ticks.
    pub window_ticks: u32,
}

/// Everything [`react`] reads.
#[derive(Clone, Copy)]
pub struct ReactInput<'a> {
    pub who: CharacterId,
    pub tick: Tick,
    /// The world's net seed.
    pub seed: u64,
    /// [`effective_skill`].
    pub skill: f32,
    pub trace: &'a TargetTrace,
    /// The sheet has this answer's class and `can_start` would start it now.
    pub can: &'a dyn Fn(Answer) -> bool,
    pub parry: ParryTiming,
}

/// A roll in `[0, 1)`.
fn unit_roll(seed: u64, who: CharacterId, tick: Tick) -> f64 {
    f64::from(crate::roll(seed, who, tick)) / 4_294_967_296.0
}

/// A swing's stream key: the seed, the salt and the attacker.
fn swing_seed(seed: u64, salt: u64, attacker: CharacterId) -> u64 {
    seed ^ salt ^ attacker.0.wrapping_mul(0x9e37_79b9_7f4a_7c15)
}

/// This tick's reaction to the swing the delayed view shows, if any (module docs). Rolls once
/// per swing: a swing already answered (or let through) gives `None` until the next one.
pub fn react(input: &ReactInput<'_>, odds: &ReactOdds, state: &mut NpcState, tuning: &ReactTuning) -> Option<Reaction> {
    let seen = input.trace.at(input.tick, delay_ticks(input.skill, tuning))?;
    let swing = seen.swing?;
    if !swing.covers(seen.view.dist_m) || state.reacted_to.get(&swing.attacker) == Some(&swing.start) {
        return None;
    }
    state.reacted_to.insert(swing.attacker, swing.start);
    let (g, d, p) = shares(odds, input.skill, swing.unblockable, swing.no_parry);
    let u = unit_roll(swing_seed(input.seed, SALT_REACT, swing.attacker), input.who, swing.start);
    let answer = if u < f64::from(g) {
        Answer::Guard
    } else if u < f64::from(g + d) {
        Answer::Dodge
    } else if u < f64::from(g + d + p) {
        Answer::Parry
    } else {
        return None;
    };
    if !(input.can)(answer) {
        return None;
    }
    Some(match answer {
        Answer::Guard => Reaction::Guard,
        Answer::Dodge => Reaction::Dodge(dodge_side(swing.bearing_deg)),
        Answer::Parry => Reaction::Parry { press_at: parry_press(input, &swing, tuning) },
    })
}

/// Out of the arc: the side the fighter already stands on, straight back when dead ahead.
fn dodge_side(bearing_deg: f32) -> DodgeSide {
    // tunables: const (within a degree of dead ahead counts as ahead: a numerical tie, not feel)
    const AHEAD_DEG: f32 = 1.0;
    if bearing_deg > AHEAD_DEG {
        DodgeSide::Left
    } else if bearing_deg < -AHEAD_DEG {
        DodgeSide::Right
    } else {
        DodgeSide::Back
    }
}

/// The parry press tick: the window centred on `hit_at` + a signed jitter of up to
/// `lerp(parry_jitter_max_s, parry_jitter_min_s, skill)`, never before now.
fn parry_press(input: &ReactInput<'_>, swing: &Swing, tuning: &ReactTuning) -> Tick {
    let jitter_s = lerp((tuning.parry_jitter_max_s, tuning.parry_jitter_min_s), unit(input.skill)).max(0.0);
    let u = unit_roll(swing_seed(input.seed, SALT_PARRY, swing.attacker), input.who, swing.start);
    #[allow(clippy::cast_possible_truncation)] // ticks of a 0-0.2 s jitter
    let offset = ((u * 2.0 - 1.0) * f64::from(jitter_s) * f64::from(TICK_HZ)).round() as i64;
    let centre = i64::from(input.parry.open_ticks) + i64::from(input.parry.window_ticks / 2);
    let at = i64::from(swing.hit_at.0) + offset - centre;
    Tick(u32::try_from(at.max(i64::from(input.tick.0))).unwrap_or(u32::MAX))
}

/// Everything [`counter`] reads.
#[derive(Clone, Copy, Debug)]
pub struct CounterInput {
    pub who: CharacterId,
    pub target: CharacterId,
    pub tick: Tick,
    pub seed: u64,
    pub skill: f32,
    /// How the swing was answered.
    pub answered: Answer,
    /// The counter's token kind (its move's row).
    pub kind: TokenKind,
    pub dist_m: f32,
    /// The counter move's reach.
    pub reach_max: f32,
    pub waited_s: f32,
}

/// After an answered swing, the `counter` odds ask for a token with the counter bonus.
#[must_use]
pub fn counter(input: &CounterInput, odds: &ReactOdds, tokens: &TokenTuning) -> Option<TokenRequest> {
    let chance = lerp(odds.counter, unit(input.skill)).clamp(0.0, 1.0);
    let u = unit_roll(input.seed ^ SALT_COUNTER ^ (input.answered as u64), input.who, input.tick);
    (u < f64::from(chance)).then(|| TokenRequest {
        who: input.who,
        target: input.target,
        kind: input.kind,
        placement: tokens.placement(input.dist_m, input.reach_max, input.waited_s, true),
    })
}

/// The aim error of a swing or shot pressed at `tick`, degrees: `min(base × (1 - skill) +
/// per_mps × speed, max)`, signed by a roll.
#[must_use]
pub fn aim_error(skill: f32, target_speed_mps: f32, seed: u64, who: CharacterId, tick: Tick, tuning: &ReactTuning) -> f32 {
    let mag = error_deg(skill, target_speed_mps, tuning);
    if crate::roll(seed ^ SALT_AIM, who, tick) < 1 << 31 { mag } else { -mag }
}

/// The largest aim error, degrees.
fn error_deg(skill: f32, target_speed_mps: f32, tuning: &ReactTuning) -> f32 {
    (tuning.aim_base_deg * (1.0 - unit(skill)) + tuning.aim_per_mps_deg * target_speed_mps.max(0.0)).min(tuning.aim_max_deg).max(0.0)
}

/// How far a shot goes wide, degrees `(to the left, up)`: each uniform within [`aim_error`]'s magnitude, so a poor shot misses often,
/// not always, and hits a near target. `drawn`: the tick its draw began, so the error of one shot keeps its place from the
/// draw to the loose and only its size follows the target's speed.
#[must_use]
pub fn shot_error(skill: f32, target_speed_mps: f32, seed: u64, who: CharacterId, drawn: Tick, tuning: &ReactTuning) -> (f32, f32) {
    let mag = error_deg(skill, target_speed_mps, tuning);
    #[allow(clippy::cast_possible_truncation)] // a share of -1..1
    let share = |salt: u64| (unit_roll(seed ^ salt, who, drawn) * 2.0 - 1.0) as f32;
    (mag * share(SALT_SHOT_YAW), mag * share(SALT_SHOT_PITCH))
}

#[cfg(test)]
#[path = "npc_react_tests.rs"]
mod tests;
