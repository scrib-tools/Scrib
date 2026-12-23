//! The NPC move picker (combat-npc.md "Move picker (C6b)"): Elden Ring-style selection with
//! Veloren's gate fields. For one fighter engaged on one target, [`pick`] filters a [`Tactics`]
//! table by legality (startable, off cooldown, gates, reach band and arc, token), weights what is
//! left (`weight × Π bias × repeat_mult^(times in memory) × punish`) and makes a seeded choice
//! ([`crate::roll`] with [`SALT_PICK`]), so every peer picks the same.
//!
//! - **Reach** per move ([`MoveReach`]): the timing comes from the compiled move ([`MoveReach::timing`]);
//!   the geometry (`travel_m`, `sweep_m`, `arc_deg`) from the bake's root motion and socket track.
//!   A blade's sweep comes from the weapon in the fighter's hand ([`blade_reach`]), less `combat.npc.pick.reach_inset_m`.
//!   Legal when `reach_min ≤ d ≤ sweep + travel + target radius` (a row's `band` overrides both),
//!   `|bearing| ≤ arc / 2` and the strike gets to the target's height ([`MoveReach::goes_to`]: its feet at most
//!   `combat.npc.pick.height_reach_m` above or below, or farther as long as the strike itself still touches it, [`blade_heights`]).
//!   A fighter that cannot come nearer asks the same of its openers ([`Standing::hits`]).
//! - **Punish**: against a target in `Recovery { ticks_left }`, rows that hit within `ticks_left`
//!   (startup; the root travel is inside it) × `punish_mult`, slower ones × `punish_slow_mult`.
//! - **Chains**: while a move runs, only its row's `chain` continuations are candidates, and only
//!   inside its `Accept` window; `on_hit` ones only after the move landed. Openers are the rows not
//!   `chain_only`.
//! - **Outcome**: an attack when a legal row is in reach with its token held (or needing none);
//!   else `Wait` on the ring with a token request for the best row that lacks one; else `Close` to
//!   the band of the best row out of reach; else `Wait`. Moves never read a swing direction
//!   (decision 7): the move names its clip.
//! - **Shooting** rows (their move is a draw, [`TacticRow::shoots`]): the fighter stands and waits where it is, but inside the row's
//!   band by `combat.delivery.ranged.band_margin_m`: too near it backs off, in band it stays.
//! - Reactions (C6c) are [`crate::npc_react`] (the table's `react` odds, `NpcState.reacted_to`); boss
//!   phases (C6f) come later and their table field is ignored until then.

use std::collections::BTreeMap;

use glam::Vec3;
use serde::{Deserialize, Serialize};
use sf_action::{CharacterId, ClockTime, TICK_HZ, TagId, Tick};
use sf_tunables::{Def, Net, Source, Unit, def};

use crate::npc_react::{ReactOdds, Reaction};
use crate::react::Tier;
use crate::shape::{HurtSet, HurtShape, PosedLimbs, WeaponShape};
use crate::sheet::{HitSource, MoveSpec};
use crate::step::SocketSource;
use crate::tokens::{TokenBook, TokenKind, TokenRequest, TokenTuning};

pub const MEMORY_LEN: Def<u32> = def!(count "combat.npc.pick.memory_len" = 3)
    .range(0, 4)
    .unit(Unit::Count)
    .help("Recent picks the repeat penalty counts (capacity 4)")
    .net(Net::Gameplay);
pub const REPEAT_MULT: Def<f32> = def!(float "combat.npc.pick.repeat_mult" = 0.5)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Weight multiplier per time a move is in the recent picks (anti-repetition)")
    .net(Net::Gameplay);
pub const PUNISH_MULT: Def<f32> = def!(float "combat.npc.pick.punish_mult" = 3.0)
    .range(1.0, 5.0)
    .unit(Unit::Ratio)
    .help("Weight multiplier of a move that hits before the target's recovery ends")
    .net(Net::Gameplay);
pub const PUNISH_SLOW_MULT: Def<f32> = def!(float "combat.npc.pick.punish_slow_mult" = 0.25)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Weight multiplier of a move too slow to hit inside the target's recovery")
    .net(Net::Gameplay);
pub const HABIT_DECAY_S: Def<f32> = def!(float "combat.npc.pick.habit_decay_s" = 10.0)
    .range(2.0, 30.0)
    .unit(Unit::Seconds)
    .help("Time over which one noted answer of the target (dodge, guard, parry) fades")
    .net(Net::Gameplay);
pub const HABIT_MIN: Def<f32> = def!(float "combat.npc.pick.habit_min" = 1.0)
    .range(0.5, 5.0)
    .unit(Unit::Count)
    .help("Decayed answers from which a TargetHabit gate counts the target as having the habit")
    .net(Net::Gameplay);
pub const RING_MARGIN_M: Def<f32> = def!(float "combat.npc.ring_margin_m" = 1.5)
    .range(0.5, 4.0)
    .unit(Unit::Meters)
    .help("A waiting fighter circles this far outside its own best reach")
    .net(Net::Gameplay);

pub const REACH_INSET_M: Def<f32> = def!(float "combat.npc.pick.reach_inset_m" = 0.2)
    .range(0.0, 0.5)
    .unit(Unit::Meters)
    .help("A fighter swings once its target stands this far inside the reach measured from its own blade (it may turn or lean away while the swing runs)")
    .net(Net::Gameplay);

pub const BAND_MARGIN_M: Def<f32> = def!(float "combat.delivery.ranged.band_margin_m" = 1.0)
    .range(0.0, 5.0)
    .unit(Unit::Meters)
    .help("A fighter that shoots stands at least this far inside its shot's distance band, on both ends")
    .net(Net::Gameplay);

pub const HEIGHT_REACH_M: Def<f32> = def!(float "combat.npc.pick.height_reach_m" = 1.2)
    .range(0.3, 4.0)
    .unit(Unit::Meters)
    .help("A fighter swings at a target whose feet are at most this far above or below its own, and farther as long as its strike touches; beyond it closes in")
    .source(Source::Guess)
    .net(Net::Gameplay);

/// The duelist's steering scaffold (C6e `DuelistSteer`, removed when AI15/AI36 steer fighters): the stick share of
/// its sidestep while it waits on its ring.
pub const DUELIST_STRAFE: Def<f32> = def!(float "combat.npc.duelist.strafe" = 0.4)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Stick share of a waiting duelist's sidestep around its target (steering scaffold)")
    .net(Net::Gameplay);

/// How far a standing fighter lets its target drift off its facing before it turns to it (a turn once begun ends on the
/// target). Never more than half of what its narrowest attack covers ([`turn_limit`]): a fighter that stands with its
/// target outside every arc and does not turn would never attack again.
pub const TURN_LIMIT_DEG: Def<f32> = def!(float "combat.npc.turn_limit_deg" = 10.0)
    .range(0.0, 60.0)
    .unit(Unit::Degrees)
    .help("A standing fighter turns to its target once it is this far off its facing")
    .net(Net::Gameplay);

/// The turn limit of a fighter with this table, radians: `limit_deg`, at most half of the half arc of its narrowest
/// move (`reach` gives a move's; a move without one does not count).
#[must_use]
pub fn turn_limit(limit_deg: f32, tactics: &Tactics, reach: &dyn Fn(&str) -> Option<MoveReach>) -> f32 {
    // tunables: const (inside the half arc with room for the target's movement; the limit itself is the tunable)
    const SHARE_OF_ARC: f32 = 0.25;
    tactics.rows.iter().filter_map(|r| reach(&r.mov)).map(|r| r.arc_deg * SHARE_OF_ARC).fold(limit_deg.max(0.0), f32::min).to_radians()
}

/// The picker tunables of `f32` type.
pub const TUNABLES: [&Def<f32>; 9] = [&REPEAT_MULT, &PUNISH_MULT, &PUNISH_SLOW_MULT, &HABIT_DECAY_S, &HABIT_MIN, &RING_MARGIN_M, &REACH_INSET_M, &HEIGHT_REACH_M, &BAND_MARGIN_M];

/// The pick stream's salt (each random stream of a fighter has its own: pick, react, aim).
pub const SALT_PICK: u64 = 0x7069_636b_0000_0001;

/// The picker numbers (tunables above).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PickTuning {
    pub memory_len: u8,
    pub repeat_mult: f32,
    pub punish_mult: f32,
    pub punish_slow_mult: f32,
    pub habit_decay_s: f32,
    pub habit_min: f32,
    pub ring_margin_m: f32,
    pub reach_inset_m: f32,
    pub band_margin_m: f32,
    pub height_reach_m: f32,
}

impl Default for PickTuning {
    fn default() -> Self {
        Self::from_values(Def::default_value, Def::default_value)
    }
}

impl PickTuning {
    /// From tunable values (`read` for the `f32` ones, `count` for the counts).
    #[must_use]
    pub fn from_values(read: impl Fn(&Def<f32>) -> f32, count: impl Fn(&Def<u32>) -> u32) -> Self {
        Self {
            memory_len: u8::try_from(count(&MEMORY_LEN)).unwrap_or(u8::MAX).min(MEMORY_CAP_U8),
            repeat_mult: read(&REPEAT_MULT),
            punish_mult: read(&PUNISH_MULT),
            punish_slow_mult: read(&PUNISH_SLOW_MULT),
            habit_decay_s: read(&HABIT_DECAY_S),
            habit_min: read(&HABIT_MIN),
            ring_margin_m: read(&RING_MARGIN_M),
            reach_inset_m: read(&REACH_INSET_M),
            band_margin_m: read(&BAND_MARGIN_M),
            height_reach_m: read(&HEIGHT_REACH_M),
        }
    }
}

/// A move's reach and timing (combat-npc.md "Move picker": baked per move).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MoveReach {
    /// Start to the first hit window.
    pub startup_ticks: u32,
    /// First hit window start to the last one's end.
    pub active_ticks: u32,
    /// Last hit window end to the move's end.
    pub recovery_ticks: u32,
    /// Root-motion travel to the last hit window (lunges included), m.
    pub travel_m: f32,
    /// Farthest horizontal weapon point inside the hit windows, m.
    pub sweep_m: f32,
    /// Swept yaw span plus the turn the move allows during its startup, degrees.
    pub arc_deg: f32,
    /// How far over the fighter's feet a target's may be for the strike to touch it still, m (0: not measured, the tunable alone
    /// counts).
    pub rise_m: f32,
    /// The same below them.
    pub drop_m: f32,
}

impl MoveReach {
    /// `(startup, active, recovery)` ticks of a compiled move (whole ticks, rounded down; a move
    /// without hits is all recovery).
    #[must_use]
    pub fn timing(spec: &MoveSpec) -> (u32, u32, u32) {
        let t = |c: ClockTime| c.0 / ClockTime::TICK.0;
        let first = spec.hits.iter().map(|h| h.start).min();
        let last = spec.hits.iter().map(|h| h.end).max();
        match (first, last) {
            (Some(a), Some(b)) => (t(a), t(b).saturating_sub(t(a)), t(spec.length).saturating_sub(t(b))),
            _ => (0, 0, t(spec.length)),
        }
    }

    /// A compiled move's timing with the bake's geometry.
    #[must_use]
    pub fn of(spec: &MoveSpec, travel_m: f32, sweep_m: f32, arc_deg: f32) -> Self {
        let (startup_ticks, active_ticks, recovery_ticks) = Self::timing(spec);
        Self { startup_ticks, active_ticks, recovery_ticks, travel_m, sweep_m, arc_deg, rise_m: 0.0, drop_m: 0.0 }
    }

    /// Farthest centre distance it hits at, against a target of `radius_m`.
    #[must_use]
    pub fn reach_max(&self, radius_m: f32) -> f32 {
        self.sweep_m + self.travel_m + radius_m
    }

    /// Whether the strike gets to a target whose feet are `height_m` over the fighter's: the one rule for heights in a fight.
    #[must_use]
    pub fn goes_to(&self, height_m: f32, height_reach_m: f32) -> bool {
        (-self.drop_m.max(height_reach_m)..=self.rise_m.max(height_reach_m)).contains(&height_m)
    }
}

/// What the target is doing, as the picker sees it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum TargetPhase {
    #[default]
    Idle,
    Startup {
        ticks_to_hit: u32,
    },
    Active,
    Recovery {
        ticks_left: u32,
    },
    Guarding,
    Dodging,
    Reacting(Tier),
    Down,
    Casting,
}

/// [`TargetPhase`] without its data (for gates).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PhaseKind {
    Idle,
    Startup,
    Active,
    Recovery,
    Guarding,
    Dodging,
    Reacting,
    Down,
    Casting,
}

impl TargetPhase {
    /// Its kind.
    #[must_use]
    pub fn kind(&self) -> PhaseKind {
        match self {
            Self::Idle => PhaseKind::Idle,
            Self::Startup { .. } => PhaseKind::Startup,
            Self::Active => PhaseKind::Active,
            Self::Recovery { .. } => PhaseKind::Recovery,
            Self::Guarding => PhaseKind::Guarding,
            Self::Dodging => PhaseKind::Dodging,
            Self::Reacting(_) => PhaseKind::Reacting,
            Self::Down => PhaseKind::Down,
            Self::Casting => PhaseKind::Casting,
        }
    }
}

/// The target as the fighter sees it (C6c delays it; view-independent: nothing of the target's
/// camera).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TargetView {
    /// Centre distance, m.
    pub dist_m: f32,
    /// The target's direction from the fighter's facing, degrees (signed).
    pub bearing_deg: f32,
    /// Its feet over the fighter's, m.
    pub height_m: f32,
    pub speed_mps: f32,
    pub phase: TargetPhase,
    pub poise_broken: bool,
    /// The fighter is behind the target.
    pub behind: bool,
    pub guard_up: bool,
}

/// A target's answer to this fighter's attacks (the anti-spam habit).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Answer {
    Dodge,
    Guard,
    Parry,
}

/// A table condition.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Gate {
    TargetPhase(PhaseKind),
    TargetGuarding,
    TargetBehind,
    TargetPoiseBroken,
    TargetHabit(Answer),
    /// Own health fraction under this.
    SelfHealthBelow(f32),
    Not(Box<Gate>),
}

/// A row's answer to a swing that landed on no one (combat-npc.md "Creatures (C6f)").
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Whiff {
    /// A lunge into a wall: a forced Large front reaction (a punish window); a clean whiff plays the recovery.
    WallStagger,
}

/// One row of a tactics table.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TacticRow {
    /// The sheet move.
    #[serde(rename = "move")]
    pub mov: String,
    /// The token it needs (`None`: guard, dodge, step).
    pub token: Option<TokenKind>,
    pub weight: f32,
    pub cooldown_s: f32,
    /// Distance band `(min, max)`, m, overriding `0..reach_max`.
    pub band: Option<(f32, f32)>,
    /// All must pass.
    pub gates: Vec<Gate>,
    /// Weight multipliers while their gate passes.
    pub bias: Vec<(Gate, f32)>,
    /// Continuations `(move, weight, on_hit)`: `on_hit` only after this move landed.
    pub chain: Vec<(String, f32, bool)>,
    /// Only as a continuation, never an opener.
    pub chain_only: bool,
    /// This move's geometry, over the table's [`Tactics::geometry`].
    pub reach: Option<MoveGeometry>,
    /// What a whiffed swing of this row does to its own fighter (C6f; the runtime effect is not built yet).
    pub whiff: Option<Whiff>,
    /// Its move is a draw (`MoveDef::draw`): it shoots. Read off the sheet by whoever holds the table, not table data; such a row
    /// needs a `band`.
    #[serde(skip)]
    pub shoots: bool,
}

impl Default for TacticRow {
    fn default() -> Self {
        // tunables: const (a content row's unset fields: neutral weight, no cooldown; the table data sets them)
        Self { mov: String::new(), token: None, weight: 1.0, cooldown_s: 0.0, band: None, gates: Vec::new(), bias: Vec::new(), chain: Vec::new(), chain_only: false, reach: None, whiff: None, shoots: false }
    }
}

/// A fighter kind's tactics (content RON, record kind `Tactics`; one per species or sheet).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tactics {
    pub sheet: String,
    /// 0..1; unset: `combat.npc.skill.default` ([`crate::npc_react::effective_skill`]).
    pub skill: Option<f32>,
    /// Reaction odds (C6c).
    pub react: ReactOdds,
    pub rows: Vec<TacticRow>,
    /// The rows' move geometry unless a row gives its own (until the bake measures it from the swing tracks).
    pub geometry: MoveGeometry,
}

/// A move's travel, sweep and arc ([`MoveReach`]'s geometry): table data until the bake measures them (C6e).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MoveGeometry {
    /// Root travel to the last hit window, m.
    pub travel_m: f32,
    /// Farthest horizontal weapon point inside the hit windows, m.
    pub sweep_m: f32,
    /// Swept yaw span, degrees.
    pub arc_deg: f32,
}

impl MoveGeometry {
    /// A move's geometry measured from its strike volume (spec "Baked reach"): `points` are the volume's segment ends in
    /// the character's root frame (+Z forward) at sampled times inside its hit windows, `radius_m` the volume's radius,
    /// `body_m` the radius of a target's body, `turn_deg` the turn its startup allows (its turn rate × startup).
    ///
    /// A fighter turns to its target before it strikes, so what counts is the way ahead: `sweep_m` + `body_m` = the
    /// farthest centre distance straight ahead at which some point touches a body (a tail that whips two metres behind it
    /// reaches nobody). `arc_deg` = twice the smaller side the points cover around straight ahead, plus `turn_deg`, at
    /// most a full turn. `None`: no point touches a body ahead.
    #[must_use]
    pub fn measure(travel_m: f32, points: impl IntoIterator<Item = Vec3>, radius_m: f32, body_m: f32, turn_deg: f32) -> Option<Self> {
        let touch = radius_m.max(0.0) + body_m.max(0.0);
        let (mut far, mut lo, mut hi) = (f32::NEG_INFINITY, f32::INFINITY, f32::NEG_INFINITY);
        for p in points {
            let flat = glam::Vec2::new(p.x, p.z);
            let d = flat.length();
            if !d.is_finite() {
                continue;
            }
            if flat.x.abs() <= touch {
                far = far.max(flat.y + (touch * touch - flat.x * flat.x).sqrt());
            }
            // The bearings of the bodies it touches: every one, for a point inside that distance.
            let (yaw, half) = if d <= touch { (0.0, 180.0) } else { (flat.x.atan2(flat.y).to_degrees(), (touch / d).asin().to_degrees()) };
            (lo, hi) = (lo.min(yaw - half), hi.max(yaw + half));
        }
        let side = hi.min(-lo).max(0.0);
        // tunables: const (maths: both sides; a full turn)
        let arc_deg = (2.0 * side + turn_deg.max(0.0)).min(360.0);
        (far > 0.0).then(|| Self { travel_m: travel_m.max(0.0), sweep_m: (far - body_m.max(0.0)).max(0.0), arc_deg })
    }
}

/// The farthest centre distance straight ahead at which a move's blade touches `target` standing there and facing the
/// attacker, m: the blade the fighter really holds (`weapon`, fitted to its item) along the move's baked track, against the
/// very volumes a hit is tested on (the limbs at rest, else the capsule), so a dagger's swings are chosen from closer than a
/// claymore's. `None`: no blade row, no baked track, or nothing touches ahead.
#[must_use]
pub fn blade_reach(spec: &MoveSpec, sockets: &dyn SocketSource, weapon: &WeaponShape, target: &HurtShape, limbs: Option<&HurtSet>) -> Option<f32> {
    let swing = Swept::new(spec, sockets, weapon, target, limbs);
    let mut d = swing.far();
    while d > 0.0 {
        if swing.touches(Vec3::new(0.0, 0.0, d)) {
            return Some(d);
        }
        d -= PRECISION_M;
    }
    None
}

/// How far over and how far below the attacker's feet a target's may be for that same blade ([`blade_reach`]) to touch it still,
/// `at_m` ahead, m (each 0 where it touches nobody that way). `None`: it touches nothing there at any height.
#[must_use]
pub fn blade_heights(spec: &MoveSpec, sockets: &dyn SocketSource, weapon: &WeaponShape, target: &HurtShape, limbs: Option<&HurtSet>, at_m: f32) -> Option<(f32, f32)> {
    let swing = Swept::new(spec, sockets, weapon, target, limbs);
    let (low, high) = (swing.bottom(), swing.top());
    let touches = |h: &f32| swing.touches(Vec3::new(0.0, *h, at_m));
    let step = |from: f32, by: f32| std::iter::successors(Some(from), move |h| Some(h + by));
    let highest = step(high, -PRECISION_M).take_while(|h| *h >= low).find(touches)?;
    let lowest = step(low, PRECISION_M).take_while(|h| *h <= high).find(touches)?;
    Some((highest.max(0.0), (-lowest).max(0.0)))
}

// tunables: const (numerical precision of the measured distances)
const PRECISION_M: f32 = 0.02;

/// A move's blade at every step of its hit windows, and the body it is measured against (facing the attacker).
struct Swept<'a> {
    blades: Vec<(Vec3, Vec3)>,
    weapon: &'a WeaponShape,
    target: &'a HurtShape,
    scale: f32,
    /// The limbs at rest; `None`: the capsule counts.
    posed: Option<PosedLimbs>,
}

impl<'a> Swept<'a> {
    fn new(spec: &MoveSpec, sockets: &dyn SocketSource, weapon: &'a WeaponShape, target: &'a HurtShape, limbs: Option<&HurtSet>) -> Self {
        // tunables: const (sampling: steps per hit window, a swing's window is 5 to 15 ticks)
        const STEPS: u16 = 16;
        let mut blades = Vec::new();
        for hit in spec.hits.iter().filter(|h| h.source == HitSource::Blade) {
            for i in 0..=STEPS {
                let t = hit.start.0 + (hit.end.0.saturating_sub(hit.start.0)) * u32::from(i) / u32::from(STEPS);
                let Some((slot, clip_t)) = spec.slot_at(ClockTime(t)) else { continue };
                let Some(track) = sockets.socket(slot) else { continue };
                blades.push((track.point(clip_t, weapon.a), track.point(clip_t, weapon.b)));
            }
        }
        let posed = limbs.map(|l| {
            let mut posed = PosedLimbs::new();
            l.pose(&l.rest, Vec3::ZERO, std::f32::consts::PI, &mut posed);
            posed
        });
        Self { blades, weapon, target, scale: target.rig_scale.max(1e-3), posed }
    }

    /// No body is touched farther out than its rim past the blade's farthest point.
    fn far(&self) -> f32 {
        let rim = |own: f32, (a, b, radius): &(Vec3, Vec3, f32)| own.max((a.with_y(0.0).length().max(b.with_y(0.0).length()) + radius) * self.scale);
        let extent = self.posed.as_ref().map_or_else(|| self.target.radius.max(self.target.head_radius), |p| p.iter().fold(0.0, rim));
        self.blades.iter().map(|(p, q)| p.z.max(q.z)).filter(|z| z.is_finite()).fold(f32::NEG_INFINITY, f32::max) + self.weapon.radius + extent
    }

    /// No body whose feet are higher than the blade's highest point is touched (its limbs and capsule start at the feet).
    fn top(&self) -> f32 {
        self.blades.iter().map(|(p, q)| p.y.max(q.y)).filter(|y| y.is_finite()).fold(f32::NEG_INFINITY, f32::max) + self.weapon.radius
    }

    /// Nor is one whose highest point is under the blade's lowest.
    fn bottom(&self) -> f32 {
        let tall = self.posed.as_ref().map_or_else(
            || (self.target.top.y + self.target.radius).max(self.target.head.y + self.target.head_radius),
            |p| p.iter().fold(0.0, |tall: f32, (a, b, radius)| tall.max((a.y.max(b.y) + radius) * self.scale)),
        );
        self.blades.iter().map(|(p, q)| p.y.min(q.y)).filter(|y| y.is_finite()).fold(f32::INFINITY, f32::min) - self.weapon.radius - tall
    }

    /// Whether the blade touches the target with its feet at `at`.
    fn touches(&self, at: Vec3) -> bool {
        let (radius, scale) = (self.weapon.radius, self.scale);
        self.blades.iter().any(|&(p, q)| match &self.posed {
            None => self.target.gap(at, std::f32::consts::PI, p, q, radius) <= 0.0,
            Some(posed) => HurtSet::nearest(posed, (p - at) / scale, (q - at) / scale, radius / scale).is_some_and(|(g, ..)| g <= 0.0),
        })
    }
}

impl Tactics {
    /// Parses a table (`Option` fields take a bare value; unknown fields, such as C6f's `phases`,
    /// are ignored for now).
    ///
    /// # Errors
    /// The RON error.
    pub fn from_ron(text: &str) -> Result<Self, ron::error::SpannedError> {
        ron::Options::default().with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME).from_str(text)
    }

    /// The row of a move.
    #[must_use]
    pub fn row(&self, mov: &str) -> Option<&TacticRow> {
        self.rows.iter().find(|r| r.mov == mov)
    }

    /// A row move's reach: the compiled move's timing with its row's geometry (else the table's, its sweep replaced by
    /// `sweep_m` where the fighter's own blade was measured: [`blade_reach`] less the target's radius).
    #[must_use]
    pub fn reach_of(&self, mov: &str, spec: &MoveSpec, sweep_m: Option<f32>) -> MoveReach {
        let row = self.row(mov).and_then(|r| r.reach);
        let g = row.unwrap_or(MoveGeometry { sweep_m: sweep_m.unwrap_or(self.geometry.sweep_m), ..self.geometry });
        MoveReach::of(spec, g.travel_m, g.sweep_m, g.arc_deg)
    }
}

/// The memory capacity (recent picks).
// tunables: const (capacity of the Copy memory array; the window is combat.npc.pick.memory_len)
pub const MEMORY_CAP: usize = 4;
/// [`MEMORY_CAP`] as the memory length type.
const MEMORY_CAP_U8: u8 = 4;

/// What the picker remembers of its own picks and the target's answers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PickMemory {
    /// Most recent first.
    pub last: [TagId; MEMORY_CAP],
    pub len: u8,
    /// Decayed answer counts: dodge, guard, parry.
    pub habit: [f32; 3],
    /// The tick `habit` was last decayed to.
    pub habit_at: Tick,
}

impl PickMemory {
    /// Remembers a pick (the oldest falls out past the capacity).
    pub fn push(&mut self, mov: TagId) {
        self.last.copy_within(0..MEMORY_CAP - 1, 1);
        self.last[0] = mov;
        self.len = self.len.saturating_add(1).min(MEMORY_CAP_U8);
    }

    /// Times `mov` is among the `window` most recent picks.
    #[must_use]
    pub fn times(&self, mov: TagId, window: u8) -> u32 {
        let n = usize::from(self.len.min(window));
        u32::try_from(self.last[..n].iter().filter(|m| **m == mov).count()).unwrap_or(u32::MAX)
    }

    /// Fades the answers to `tick` (each loses 1 per `decay_s`, floored at 0).
    pub fn decay(&mut self, tick: Tick, decay_s: f32) {
        let dt = tick.0.saturating_sub(self.habit_at.0);
        if dt == 0 {
            return;
        }
        #[allow(clippy::cast_precision_loss)] // ticks of one fight, far under 2^24
        let fade = if decay_s > 0.0 { dt as f32 / (decay_s * TICK_HZ as f32) } else { f32::INFINITY };
        for h in &mut self.habit {
            *h = (*h - fade).max(0.0);
        }
        self.habit_at = tick;
    }

    /// The target answered one of this fighter's attacks (decayed to `tick` first).
    pub fn note(&mut self, answer: Answer, tick: Tick, decay_s: f32) {
        self.decay(tick, decay_s);
        self.habit[answer as usize] += 1.0;
    }

    /// The decayed count of `answer` as of the last decay.
    #[must_use]
    pub fn habit(&self, answer: Answer) -> f32 {
        self.habit[answer as usize]
    }
}

/// A fighter's picker state (host, serde, beside its `FightState`; not saved).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct NpcState {
    pub memory: PickMemory,
    /// Move → the first tick it may be picked again.
    pub cooldowns: BTreeMap<TagId, Tick>,
    /// Since when it has waited for a token (its placement's wait term).
    pub waiting_since: Option<Tick>,
    /// Attacker → the start tick of the last swing it rolled a reaction for (one roll per swing).
    pub reacted_to: BTreeMap<CharacterId, Tick>,
    /// The aim error of the swing being pressed, degrees ([`crate::npc_react::aim_error`]).
    pub aim_err_deg: f32,
}

/// The move running on the fighter.
#[derive(Clone, Copy, Debug)]
pub struct Running<'a> {
    pub mov: &'a str,
    /// Its `Accept` window is open (a continuation may start).
    pub accept_open: bool,
    /// It landed a hit.
    pub landed: bool,
}

/// Everything [`pick`] reads.
#[derive(Clone, Copy)]
pub struct PickInput<'a> {
    pub who: CharacterId,
    pub target: CharacterId,
    pub tick: Tick,
    /// The world's net seed.
    pub seed: u64,
    pub view: TargetView,
    /// The target's hurt radius, m.
    pub target_radius_m: f32,
    /// Own health fraction.
    pub health_frac: f32,
    pub running: Option<Running<'a>>,
    /// The sheet and rules would start this move now (opener from locomotion, or the running
    /// move's chain inside its window; `rules.can_start`).
    pub can_start: &'a dyn Fn(&str) -> bool,
    /// A move's reach (`None`: never picked).
    pub reach: &'a dyn Fn(&str) -> Option<MoveReach>,
    pub book: &'a TokenBook,
}

/// What the fighter does this tick.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum NpcIntent {
    /// Press this move (it holds the token it needs).
    Attack { mov: String },
    /// Answer an incoming swing ([`crate::npc_react::react`]).
    React(Reaction),
    /// Close in to this centre distance (inside the best row's band).
    Close { to_m: f32 },
    /// Circle on this ring (no token yet, or nothing legal).
    Wait { ring_m: f32 },
    /// Finish the running move.
    Hold,
}

/// The legal rows of one tick, weighted (for the choice and the debug trace).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Candidates {
    /// In reach, token held or none needed.
    pub ready: Vec<(String, f32)>,
    /// In reach, waiting on a token.
    pub wanting: Vec<(String, TokenKind, f32, f32)>,
    /// Out of reach: move, band `(min, max)`, weight.
    pub far: Vec<(String, (f32, f32), f32)>,
}

fn passes(gate: &Gate, input: &PickInput<'_>, memory: &PickMemory, tuning: &PickTuning) -> bool {
    let v = &input.view;
    match gate {
        Gate::TargetPhase(kind) => v.phase.kind() == *kind,
        Gate::TargetGuarding => v.guard_up || v.phase.kind() == PhaseKind::Guarding,
        Gate::TargetBehind => v.behind,
        Gate::TargetPoiseBroken => v.poise_broken,
        Gate::TargetHabit(a) => memory.habit(*a) >= tuning.habit_min,
        Gate::SelfHealthBelow(f) => input.health_frac < *f,
        Gate::Not(g) => !passes(g, input, memory, tuning),
    }
}

/// A legal row's weight: `weight × Π bias × repeat_mult^(times in memory) × punish`.
#[must_use]
pub fn row_weight(base: f32, row: &TacticRow, reach: &MoveReach, input: &PickInput<'_>, memory: &PickMemory, tuning: &PickTuning) -> f32 {
    let mut w = base;
    for (gate, mult) in &row.bias {
        if passes(gate, input, memory, tuning) {
            w *= mult;
        }
    }
    let times = memory.times(TagId::of(&row.mov), tuning.memory_len);
    w *= tuning.repeat_mult.powi(i32::try_from(times).unwrap_or(i32::MAX));
    if let TargetPhase::Recovery { ticks_left } = input.view.phase {
        w *= if reach.startup_ticks <= ticks_left { tuning.punish_mult } else { tuning.punish_slow_mult };
    }
    if w.is_finite() { w.max(0.0) } else { 0.0 }
}

/// An opener as it hits from where the fighter stands: its sweep without its travel, which a wall or a ledge stops, or its shot.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Standing {
    /// How far it gets, centre to centre, m.
    pub far_m: f32,
    pub shoots: bool,
    pub reach: MoveReach,
}

impl Standing {
    /// Whether it hits a target `dist_m` off seen from above, its feet `height_m` over the fighter's: by the picker's own rule for
    /// heights ([`candidates`]), so nobody stands where nothing is ever picked.
    #[must_use]
    pub fn hits(&self, dist_m: f32, height_m: f32, height_reach_m: f32) -> bool {
        dist_m <= self.far_m && (self.shoots || self.reach.goes_to(height_m, height_reach_m))
    }
}

/// The openers a fighter that cannot come nearer has left ([`Standing`]); a band that begins farther out than its move gets is
/// no way to hit.
pub fn standing<'a>(tactics: &'a Tactics, reach: &'a dyn Fn(&str) -> Option<MoveReach>, target_radius_m: f32) -> impl Iterator<Item = Standing> + 'a {
    tactics.rows.iter().filter(|r| !r.chain_only).filter_map(move |row| {
        let reach = reach(&row.mov)?;
        let sweep = reach.sweep_m + target_radius_m;
        let far_m = match row.band {
            Some((_, max)) if row.shoots => max,
            Some((min, _)) if min > sweep => return None,
            Some((_, max)) => sweep.min(max),
            None => sweep,
        };
        Some(Standing { far_m, shoots: row.shoots, reach })
    })
}

/// The candidate rows of this tick (module docs): openers, or the running move's continuations.
#[must_use]
pub fn candidates(input: &PickInput<'_>, tactics: &Tactics, state: &NpcState, tuning: &PickTuning) -> Candidates {
    let mut out = Candidates::default();
    let pool: Vec<(&TacticRow, f32)> = match input.running {
        Some(run) => tactics
            .row(run.mov)
            .map(|r| r.chain.iter().filter(|(_, _, on_hit)| !on_hit || run.landed).filter_map(|(m, w, _)| tactics.row(m).map(|row| (row, *w))).collect())
            .unwrap_or_default(),
        None => tactics.rows.iter().filter(|r| !r.chain_only).map(|r| (r, r.weight)).collect(),
    };
    let v = &input.view;
    for (row, base) in pool {
        let Some(reach) = (input.reach)(&row.mov) else { continue };
        let cooling = state.cooldowns.get(&TagId::of(&row.mov)).is_some_and(|t| t.0 > input.tick.0);
        if cooling || !(input.can_start)(&row.mov) || !row.gates.iter().all(|g| passes(g, input, &state.memory, tuning)) {
            continue;
        }
        let w = row_weight(base, row, &reach, input, &state.memory, tuning);
        if w <= 0.0 {
            continue;
        }
        let reach_max = reach.reach_max(input.target_radius_m);
        let band = row.band.unwrap_or((0.0, reach_max));
        // Distances are seen from above: a target on a ledge overhead is near, and out of a blade's reach all the same. A shot goes up and down.
        let in_band = band.0 <= v.dist_m && v.dist_m <= band.1 && (row.shoots || reach.goes_to(v.height_m, tuning.height_reach_m));
        let in_arc = v.bearing_deg.abs() <= reach.arc_deg / 2.0;
        if !(in_band && in_arc) {
            out.far.push((row.mov.clone(), band, w));
        } else if row.token.is_none_or(|k| input.book.holds(input.who, input.target, k)) {
            out.ready.push((row.mov.clone(), w));
        } else if let Some(kind) = row.token {
            out.wanting.push((row.mov.clone(), kind, w, band.1));
        }
    }
    out
}

/// The heaviest entry (the first on a tie).
fn heaviest<T>(items: &[T], weight: impl Fn(&T) -> f32) -> Option<&T> {
    items.iter().fold(None, |best: Option<&T>, x| match best {
        Some(b) if weight(b) >= weight(x) => Some(b),
        _ => Some(x),
    })
}

/// Own best reach over the table's rows (for the waiting ring).
fn own_reach(input: &PickInput<'_>, tactics: &Tactics) -> f32 {
    tactics.rows.iter().filter_map(|r| (input.reach)(&r.mov)).map(|r| r.reach_max(input.target_radius_m)).fold(0.0, f32::max)
}

/// Where a fighter `dist_m` off stands to shoot by `row`: right there, but `margin_m` inside its band (a band too narrow for
/// that: its middle). `None`: the row does not shoot.
#[must_use]
pub fn shooting_m(row: &TacticRow, dist_m: f32, margin_m: f32) -> Option<f32> {
    let band = row.band.filter(|_| row.shoots)?;
    let (lo, hi) = (band.0 + margin_m, band.1 - margin_m);
    Some(if lo < hi { dist_m.clamp(lo, hi) } else { f32::midpoint(band.0, band.1) })
}

/// Picks this tick's intent (module docs) and the token to ask for. A chosen attack enters the
/// memory and starts its row's cooldown.
pub fn pick(input: &PickInput<'_>, tactics: &Tactics, state: &mut NpcState, tuning: &PickTuning, tokens: &TokenTuning) -> (NpcIntent, Option<TokenRequest>) {
    state.memory.decay(input.tick, tuning.habit_decay_s);
    if input.running.is_some_and(|r| !r.accept_open) {
        return (NpcIntent::Hold, None);
    }
    let c = candidates(input, tactics, state, tuning);
    let total: f64 = c.ready.iter().map(|(_, w)| f64::from(*w)).sum();
    if total > 0.0 {
        let r = crate::roll(input.seed ^ SALT_PICK, input.who, input.tick);
        let mut at = f64::from(r) / f64::from(u32::MAX) * total;
        let mut chosen = &c.ready[c.ready.len() - 1].0;
        for (m, w) in &c.ready {
            if at < f64::from(*w) {
                chosen = m;
                break;
            }
            at -= f64::from(*w);
        }
        let row = tactics.row(chosen);
        let key = TagId::of(chosen);
        state.memory.push(key);
        if let Some(row) = row.filter(|r| r.cooldown_s > 0.0) {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)] // a tunable's seconds, clamped
            let ticks = (row.cooldown_s * TICK_HZ as f32).round().max(0.0) as u32;
            state.cooldowns.insert(key, Tick(input.tick.0.saturating_add(ticks)));
        }
        state.cooldowns.retain(|_, t| t.0 > input.tick.0);
        state.waiting_since = None;
        return (NpcIntent::Attack { mov: chosen.clone() }, None);
    }
    if input.running.is_some() {
        return (NpcIntent::Hold, None);
    }
    let stand = |row: Option<&TacticRow>| row.and_then(|r| shooting_m(r, input.view.dist_m, tuning.band_margin_m));
    let ring = |row: Option<&TacticRow>| stand(row).unwrap_or_else(|| own_reach(input, tactics) + tuning.ring_margin_m);
    if let Some((mov, kind, _, reach_max)) = heaviest(&c.wanting, |w| w.2) {
        let since = *state.waiting_since.get_or_insert(input.tick);
        #[allow(clippy::cast_precision_loss)] // ticks of one fight
        let waited_s = input.tick.0.saturating_sub(since.0) as f32 / TICK_HZ as f32;
        let placement = tokens.placement(input.view.dist_m, *reach_max, waited_s, false);
        let request = TokenRequest { who: input.who, target: input.target, kind: *kind, placement };
        return (NpcIntent::Wait { ring_m: ring(tactics.row(mov)) }, Some(request));
    }
    if let Some((mov, band, _)) = heaviest(&c.far, |f| f.2) {
        return (NpcIntent::Close { to_m: stand(tactics.row(mov)).unwrap_or_else(|| f32::midpoint(band.0, band.1)) }, None);
    }
    // Nothing legal. A fighter with a shot (one that still has a reach) waits where it shoots from.
    let shots: Vec<&TacticRow> = tactics.rows.iter().filter(|r| r.shoots && (input.reach)(&r.mov).is_some()).collect();
    (NpcIntent::Wait { ring_m: ring(heaviest(&shots, |r| r.weight).copied()) }, None)
}

#[cfg(test)]
#[path = "npc_tests.rs"]
mod tests;
