//! Moveset sheets (combat.md "Moveset sheet"): one RON file per weapon class and rig, compiled
//! into generated [`MoveRule`]s (`<sheet>.<move>`, Clip owner, `moveset` and `from` predicates),
//! the slots' windows ([`SlotInfo`]) and a combat [`MoveTable`] (costs, hits, i-frames).
//!
//! Times in a sheet are move time (after `rate`), from the move's start across its slot chain;
//! `End` is the chain's end. A move with `phases` (per-phase rates, AN34) authors its times in clip
//! time instead (seconds into its slot chain at rate 1, as cooked from the clips' keys); they are
//! converted to move time through its [`TimeWarp`] at load. Slots whose clip the content doesn't have are dropped from the chain
//! at compile (a warning); a move with every slot dropped is not loaded. Windows live on the slot:
//! moves may share a slot only with the same timing there, or the sheet is rejected (BG-121).

use std::collections::{BTreeMap, HashMap};

use glam::Vec3;
use serde::de::{self, Deserializer};
use serde::{Deserialize, Serialize, Serializer};
use sf_action::{
    ActionClass, Category, ClassSet, ClockTime, Entry, Exit, ExitOn, ExitTo, Layer, LoadClass, LookRule, StickSide, MoveKind, MoveRule, MovesetKey, Origin, Owner, Prev, RuleKey, RuleSetBuilder, SlotInfo, SlotKey,
    SlotTable, SquareUp, TagId, TimeWarp, Window, WindowKind, WindowPolicy,
};

pub use sf_action::HitMask;

use crate::packet::{DAMAGE_TYPES, DamageSplit, DamageType};
use crate::react::{ReactionTable, Side, Tier};
use crate::shape::WeaponShape;

/// A window end: seconds, or the end of the move.
/// Authored bare: `0.32` or `End`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum At {
    Secs(f32),
    End,
}

/// `At` as read: an untagged number or name. Untagged goes through serde's buffered content, for
/// which RON keeps a bare identifier's name (a plain `deserialize_any` gets a nameless unit).
#[derive(Deserialize)]
#[serde(untagged)]
enum AtRepr {
    Secs(f32),
    Name(String),
}

impl<'de> Deserialize<'de> for At {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        match AtRepr::deserialize(d)? {
            AtRepr::Secs(s) => Ok(Self::Secs(s)),
            AtRepr::Name(n) if n == "End" => Ok(Self::End),
            AtRepr::Name(n) => Err(de::Error::invalid_value(de::Unexpected::Str(&n), &"seconds or End")),
        }
    }
}

impl Serialize for At {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match *self {
            Self::Secs(v) => s.serialize_f32(v),
            Self::End => s.serialize_unit_variant("At", 1, "End"),
        }
    }
}

/// An i-frame mask in a sheet: `All` or bits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MaskDef {
    All,
    Bits(u8),
}

impl MaskDef {
    pub fn mask(self) -> HitMask {
        match self {
            Self::All => HitMask::ALL,
            Self::Bits(b) => HitMask(b),
        }
    }
}

/// An authored window (move time).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum WindowDef {
    Accept(Vec<ActionClass>, f32, At),
    Cancel(Vec<ActionClass>, f32, At),
    /// deg/s.
    Turn(f32, f32, At),
    NoTurn(f32, At),
    /// Attack step-in (combat.md "Attack step-in (C4w)"): max m, stop m, cone half-angle deg, from,
    /// to. One per move, inside one slot.
    Step(f32, f32, f32, f32, At),
}

/// What carries a hit row's hit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum HitSource {
    /// The sheet's weapon segment, swept through the window.
    #[default]
    Blade,
    /// Something that leaves the hand as the window opens (`CombatEvent::ShotReleased`; the window's end means
    /// nothing). The host launches it; its contact lands with this row's numbers ([`crate::Shot`]).
    Shot,
}

/// A hit row.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HitDef {
    #[serde(default)]
    pub source: HitSource,
    pub window: (f32, At),
    /// Motion value.
    pub mv: f32,
    /// Stamina charged when the window opens.
    #[serde(default)]
    pub stamina: f32,
    /// Content tag for the rules (`"slash"`).
    pub kind: String,
    /// Unguarded reaction tier.
    pub tier: Tier,
    /// Hit-stop hold, s (`None`: the hit feel table by weight class and tier, C29).
    #[serde(default)]
    pub stop: Option<f32>,
    #[serde(default)]
    pub flags: u8,
    /// Stamina damage when the hit is guarded (`None`: the row's `stamina`); the rules scale it
    /// (`StandardRules`: x0.55 / the defender's `guard_stability`).
    #[serde(default)]
    pub guard_damage: Option<f32>,
    /// The motion value's split across damage types, `[("physical", 0.75), ("fire", 0.25)]`
    /// (C12): duplicates merge, ratios scale to sum 1, more than three types keep the largest
    /// (load warnings). Empty: all of it as the sheet's `defaults.damage`.
    #[serde(default)]
    pub damage: Vec<(String, f32)>,
    /// Poise damage (C3a; `None`: `mv x combat.poise.per_mv`).
    #[serde(default)]
    pub poise: Option<f32>,
}

/// A guard move's guard (combat.md "C2b"): hits inside the arc count as guarded once it is raised.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GuardDef {
    /// Seconds from the move's start before the guard counts (rounded to whole 60 Hz ticks).
    pub raise: f32,
    /// Half-angle around the defender's facing that the guard covers, degrees (0, 180].
    pub arc: f32,
}

fn one() -> f32 {
    1.0
}

/// One move of a sheet.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MoveDef {
    pub category: Category,
    pub classes: Vec<ActionClass>,
    /// Moves it may start from (sheet-local names or global rule ids); empty = only through
    /// another move's `next`, or any move if none chains to it.
    #[serde(default)]
    pub from: Vec<Prev>,
    #[serde(default)]
    pub rank: i32,
    /// How far its swing counts as drawn, `0..=1`, for rules that ask ([`crate::Contact::drawn`]); a real draw goes first.
    #[serde(default)]
    pub drawn: Option<f32>,
    pub slots: Vec<String>,
    #[serde(default = "one")]
    pub rate: f32,
    /// Per-phase rates `(clip start s, rate)` over the slot chain, each x `rate` (AN34; first at 0):
    /// the move's times are then clip time. Empty = one `rate`, times in move time.
    #[serde(default)]
    pub phases: Vec<(f32, f32)>,
    #[serde(default = "one")]
    pub root_scale: f32,
    #[serde(default)]
    pub square_up: SquareUp,
    /// Stamina at start (roll, backstep).
    #[serde(default)]
    pub cost: f32,
    #[serde(default)]
    pub iframes: Vec<(f32, At, MaskDef)>,
    /// Hyper-armour (C3a): `(from, to, scale)`, poise damage taken inside x `scale` (0 = none).
    #[serde(default)]
    pub armor: Vec<(f32, At, f32)>,
    #[serde(default)]
    pub windows: Vec<WindowDef>,
    #[serde(default)]
    pub hits: Vec<HitDef>,
    /// Chains: a press of the class inside this move's windows starts the named move.
    #[serde(default)]
    pub next: BTreeMap<ActionClass, String>,
    /// Lock-on variants by side (C1c).
    #[serde(default)]
    pub locked: BTreeMap<Side, String>,
    /// First-person look limits while the move is committed (`MoveRule.look`, degrees): the view
    /// stays near the body the swing hangs off until `Cancel(Move)` (combat.md "C4b").
    #[serde(default)]
    pub look: Option<LookRule>,
    /// A guard move (C2b; classes `[Guard]`: a hold move whose last slot loops while held).
    #[serde(default)]
    pub guard: Option<GuardDef>,
    /// Starts only with the stick inside the deadzone (C2c: a dodge with no direction is the
    /// backstep; rank it above the roll).
    #[serde(default)]
    pub still: bool,
    /// Starts only in these load classes (C27, combat-load.md; empty = any): one roll move per
    /// class (`roll` `[Light]`, `roll_mid` `[Medium]` ...), none listing `Over` for no roll there.
    #[serde(default)]
    pub load: Vec<LoadClass>,
    /// An item-use move (C32; classes `[Item]`): drinking, eating. `sip` (move time) is where the
    /// item is spent and applied (`CombatEvent::ItemUse`).
    #[serde(default)]
    pub use_item: Option<UseItemDef>,
    /// A casting move (classes `[Cast]`): `release` (move time) is where the ability leaves the hand
    /// (`CombatEvent::CastRelease`); the host decides what it is.
    #[serde(default)]
    pub cast: Option<CastDef>,
    /// A draw (a bow bent while the button is held; combat-delivery.md "Ranged sheet"): the move lasts while one of its
    /// `classes` is held, its last slot holding the drawn pose.
    #[serde(default)]
    pub draw: Option<DrawDef>,
    /// Starts only while the host's variant is one of these names (`Entry::variant`; empty = any): one
    /// cast move per way a spell leaves the hand.
    #[serde(default)]
    pub variant: Vec<String>,
    /// The body hits the ground: `(when, how hard 0..1)`, timed as the windows. Presentation (the
    /// player's gamepads, `combat.feel.thud.*`): never gameplay.
    #[serde(default)]
    pub thuds: Vec<(f32, f32)>,
    /// Walk while it plays (C32, C8): `Some(s)` makes a body-steered move (`Owner::Sim`), walking
    /// at most, x `s` (0 = rooted); `None` (default) a clip-driven one.
    #[serde(default)]
    pub move_scale: Option<f32>,
    /// Where the host plays its clips (`Upper`: over locomotion, a masked slot).
    #[serde(default)]
    pub layer: Layer,
}

/// An item-use move's timing (C32).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UseItemDef {
    /// The sip: the item is spent and applied here (move time, clip time for a phased move).
    pub sip: f32,
}

/// A casting move's timing.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CastDef {
    /// The release: the cast happens here (move time, clip time for a phased move).
    pub release: f32,
}

/// A draw move's timing: let go at `min` or later, the sheet's move `loose` starts with strength
/// `floor + (1 - floor) x (held - min) / (full - min)` (`min == full`: always 1); let go sooner, nothing leaves.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DrawDef {
    /// Move time, clip time for a phased move.
    pub min: f32,
    pub full: f32,
    /// The strength at `min`, 0..=1.
    #[serde(default)]
    pub floor: f32,
    /// The move the release starts (no `classes`, only a draw starts it).
    pub loose: String,
    /// A click is enough: let go before `min`, the draw goes on and shoots there. Held, it aims until let go.
    #[serde(default)]
    pub commit: bool,
    /// Seconds after its shot left before the draw's `classes` may start anything on this sheet again; 0: at once.
    /// Real seconds: it runs on through other moves, other weapons and hit-stop.
    #[serde(default)]
    pub reload: f32,
}

/// A draw, compiled.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DrawSpec {
    pub min: ClockTime,
    pub full: ClockTime,
    pub floor: f32,
    pub loose: RuleKey,
    pub reload: ClockTime,
}

impl DrawSpec {
    /// How far a draw held for `held` is, 0..=1 from its first moment to its full strength (what a gauge shows; strength is
    /// [`Self::strength`]).
    #[must_use]
    #[allow(clippy::cast_precision_loss)]
    pub fn share(&self, held: ClockTime) -> f32 {
        if held >= self.full { 1.0 } else { held.0 as f32 / self.full.0.max(1) as f32 }
    }

    /// The strength after `held` (move time), `floor`..=1.
    #[must_use]
    pub fn strength(&self, held: ClockTime) -> f32 {
        if held >= self.full {
            return 1.0;
        }
        let span = self.full.0.saturating_sub(self.min.0);
        #[allow(clippy::cast_precision_loss)]
        let s = held.0.saturating_sub(self.min.0) as f32 / span.max(1) as f32;
        self.floor + (1.0 - self.floor) * s
    }
}

/// The hit-stop's ease back to full rate. The hold comes from the hit row's `stop` or the hit feel
/// table (C29, [`crate::HitFeelTable::hit_stop`]).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct HitStopDef {
    pub ease: f32,
}

impl Default for HitStopDef {
    fn default() -> Self {
        Self { ease: 0.10 }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Defaults {
    /// deg/s, for content tools (sheet `Turn` windows name their own rate).
    pub turn: f32,
    pub hit_stop: HitStopDef,
    /// Slot blend-in, s (presentation).
    pub blend_in: f32,
    /// The hit feel weight class of this sheet's hits when the rules name none
    /// (`Outcome::feel`; C29).
    pub feel: String,
    /// The damage type of hit rows that name no split (C12).
    pub damage: String,
}

impl Default for Defaults {
    fn default() -> Self {
        Self { turn: 360.0, hit_stop: HitStopDef::default(), blend_in: 0.10, feel: "medium".into(), damage: "physical".into() }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WeaponDef {
    pub socket: String,
    pub segment: ((f32, f32, f32), (f32, f32, f32)),
    pub radius: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Costs {
    pub jump: f32,
    pub sprint_per_s: f32,
}

/// A sheet file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SheetDef {
    pub id: String,
    /// What this sheet takes from others ([`SheetDef::resolve`]): a roll is written once for every weapon.
    #[serde(default)]
    pub include: Vec<IncludeDef>,
    /// The graph family whose slots it names.
    pub rig: String,
    #[serde(default)]
    pub defaults: Defaults,
    pub weapon: WeaponDef,
    pub moves: BTreeMap<String, MoveDef>,
    /// (tier, side) -> the reaction entry.
    #[serde(default)]
    pub reactions: BTreeMap<(Tier, Side), ReactionDef>,
    /// A guarded hit's reaction (C2b; `None`: the guard holds, an `Additive` flinch only).
    #[serde(default)]
    pub guard_hit: Option<ReactionDef>,
    /// The guard break's reaction (stamina gone on a guarded hit; `None`: the `Large`
    /// reaction).
    #[serde(default)]
    pub guard_break: Option<ReactionDef>,
    #[serde(default)]
    pub costs: Costs,
    /// Its swings lean toward a lower or higher target ([`crate::lean`]); `None`: never.
    #[serde(default)]
    pub lean: Option<crate::LeanDef>,
}

/// What a sheet takes from another, authored `(sheet: "sword", moves: ["roll", "drink"], reactions: true)`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IncludeDef {
    /// The other sheet's name, as the host's reader knows it.
    pub sheet: String,
    /// Its moves taken, by name; the including sheet's own move of a name wins.
    #[serde(default)]
    pub moves: Vec<String>,
    /// Takes its reactions, guard reactions included, where the including sheet has none.
    #[serde(default)]
    pub reactions: bool,
}

/// One reaction entry (combat.md "Reactions, ragdoll and Delirium", AN35): the forced move's slot,
/// its play rate and its free point. Authored `(slot: "react.small.front")`; content may fill
/// `rate` and `free` from its own tunables before compiling.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReactionDef {
    pub slot: String,
    /// Play rate (the move lasts the clip's length / `rate`).
    #[serde(default = "one")]
    pub rate: f32,
    /// Seconds played (move time) where [`REACTION_FREE`] cancels open, to the end; `None`: no
    /// window, the reaction plays out.
    #[serde(default)]
    pub free: Option<f32>,
    /// A knockdown (C2c): the reaction is a physics takeover ([`sf_action::Owner::Physics`]).
    /// `slot` is the pose until the physics layer takes the body (and the pose it holds when
    /// none does; `rate` and `free` are unused), the fighter is invulnerable while down, and the
    /// hand-back plays this get-up.
    #[serde(default)]
    pub get_up: Option<GetUpDef>,
}

impl ReactionDef {
    /// `slot` at rate 1, playing out.
    pub fn slot(slot: impl Into<String>) -> Self {
        Self { slot: slot.into(), rate: 1.0, free: None, get_up: None }
    }
}

/// A knockdown's get-up (C2c), authored `(slot: "react.get_up", roll_out: 0.6)`: a forced Clip
/// move. The fighter stays invulnerable until `roll_out`, where a dodge may cut it short (the
/// roll-out); [`REACTION_FREE`] opens at `free`, else it plays out.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GetUpDef {
    pub slot: String,
    #[serde(default = "one")]
    pub rate: f32,
    /// Seconds played (move time) where `Dodge` cancels open and the i-frames end.
    pub roll_out: f32,
    /// Seconds played where [`REACTION_FREE`] cancels open, to the end; `None`: plays out.
    #[serde(default)]
    pub free: Option<f32>,
}

/// What a reaction's free point opens (AN35): walk, dodge, guard or attack out of it. Idle, the
/// reaction plays to its end.
pub const REACTION_FREE: [ActionClass; 5] = [ActionClass::Move, ActionClass::Dodge, ActionClass::Guard, ActionClass::Light, ActionClass::Heavy];

/// A sheet problem, naming the sheet and move.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("moveset '{sheet}'{}: {message}", .mov.as_ref().map(|m| format!(", move '{m}'")).unwrap_or_default())]
pub struct SheetError {
    pub sheet: String,
    pub mov: Option<String>,
    pub message: String,
}

/// One hit row, compiled (move time).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct HitRow {
    #[serde(default)]
    pub source: HitSource,
    pub start: ClockTime,
    pub end: ClockTime,
    pub mv: f32,
    pub stamina: f32,
    pub kind: TagId,
    pub tier: Tier,
    /// Authored hit-stop hold, s (`None`: the hit feel table, C29).
    pub stop: Option<f32>,
    pub flags: HitMask,
    /// Stamina damage when guarded, before the rules scale it.
    pub guard_damage: f32,
    /// The motion value's split across damage types (C12).
    pub damage: DamageSplit,
    /// Authored poise damage (C3a; `None`: from `mv`, [`Movesets::poise`]).
    pub poise: Option<f32>,
}

/// A guard move's guard, compiled.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct GuardSpec {
    /// Move time from which the guard counts (whole ticks).
    pub raise: ClockTime,
    /// Cosine of the half-arc: an attacker whose direction from the defender has at least this
    /// dot with the defender's facing is inside the guard.
    pub arc_cos: f32,
}

impl GuardSpec {
    /// Raised at move time `t` (the time before this tick) with the attacker in the arc:
    /// `facing_dot` = defender facing . unit direction to the attacker.
    pub fn covers(&self, t: ClockTime, facing_dot: f32) -> bool {
        t >= self.raise && facing_dot >= self.arc_cos
    }
}

/// A present slot of a move's chain, in move time.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SlotSpan {
    pub key: SlotKey,
    pub start: ClockTime,
    pub len: ClockTime,
}

/// A move's combat data.
#[derive(Clone, Debug, PartialEq)]
pub struct MoveSpec {
    pub id: String,
    pub category: Category,
    pub classes: ClassSet,
    /// Move time -> clip time (one `rate`, or per phase).
    pub warp: TimeWarp,
    /// Stamina at start.
    pub cost: f32,
    pub slots: Vec<SlotSpan>,
    pub length: ClockTime,
    pub hits: Vec<HitRow>,
    pub iframes: Vec<(ClockTime, ClockTime, HitMask)>,
    /// Hyper-armour windows `(start, end, poise scale)` (C3a).
    pub armor: Vec<(ClockTime, ClockTime, f32)>,
    /// Regeneration opens here: the first `Cancel(Move)` (else the end).
    pub regen_from: ClockTime,
    /// A guard move's guard (regeneration then runs at the guarding rate throughout).
    pub guard: Option<GuardSpec>,
    /// An item-use move's sip (C32): the item is spent and applied when the clock reaches it.
    pub sip: Option<ClockTime>,
    /// A casting move's release: the cast happens when the clock reaches it.
    pub release: Option<ClockTime>,
    /// A draw move's timing, and the move its release starts.
    pub draw: Option<DrawSpec>,
    /// The body's thuds (`MoveDef::thuds`), move time.
    pub thuds: Vec<(ClockTime, f32)>,
    /// [`MoveDef::drawn`].
    pub drawn: Option<f32>,
    /// A knockdown, or the get-up from one.
    pub down: bool,
}

impl MoveSpec {
    /// The slot playing at move time `t` and the clip time inside it (seconds, through the warp).
    pub fn slot_at(&self, t: ClockTime) -> Option<(SlotKey, f32)> {
        let s = self.slots.iter().find(|s| t < ClockTime(s.start.0 + s.len.0)).or(self.slots.last())?;
        let end = ClockTime(s.start.0 + t.0.saturating_sub(s.start.0).min(s.len.0));
        Some((s.key, self.warp.clip_span(s.start, end)))
    }

    /// The i-frame mask open at `t`.
    pub fn iframes_at(&self, t: ClockTime) -> HitMask {
        HitMask(self.iframes.iter().filter(|(a, b, _)| *a <= t && t < *b).fold(0, |m, (_, _, k)| m | k.0))
    }

    /// The poise damage scale at `t`: the lowest open `armor` window's, else 1 (C3a).
    pub fn armor_at(&self, t: ClockTime) -> f32 {
        self.armor.iter().filter(|(a, b, _)| *a <= t && t < *b).map(|w| w.2).fold(1.0, f32::min)
    }
}

/// Combat data by generated rule key.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MoveTable {
    pub moves: HashMap<RuleKey, MoveSpec>,
}

/// A compiled sheet.
#[derive(Clone, Debug, PartialEq)]
pub struct CompiledSheet {
    pub id: String,
    pub key: MovesetKey,
    pub rig: String,
    pub rules: Vec<MoveRule>,
    /// Slot name and its timing with the sheet's windows (length in move time).
    pub slots: Vec<(String, SlotInfo)>,
    pub moves: MoveTable,
    pub reactions: ReactionTable,
    pub socket: String,
    pub weapon: WeaponShape,
    pub hit_stop: HitStopDef,
    /// The hit feel weight class when the rules name none (C29).
    pub feel: TagId,
    pub costs: Costs,
    pub lean: Option<crate::LeanDef>,
    pub warnings: Vec<String>,
}

impl CompiledSheet {
    /// Adds the generated rules (after the base rules).
    pub fn add_rules(&self, builder: &mut RuleSetBuilder, origin: &Origin) {
        for r in &self.rules {
            builder.add(origin.clone(), r.clone());
        }
    }

    /// Inserts the sheet's slots into a slot table.
    #[must_use]
    pub fn fill(&self, mut table: SlotTable) -> SlotTable {
        for (name, info) in &self.slots {
            table = table.with(name, info.clone());
        }
        table
    }

    pub fn rule_key(&self, mov: &str) -> RuleKey {
        RuleKey::of(&format!("{}.{mov}", self.id))
    }
}

/// Every loaded sheet, by key.
#[derive(Clone, Debug, Default)]
pub struct Movesets {
    pub sheets: HashMap<MovesetKey, CompiledSheet>,
    /// The hit feel table (C29; the built-in values until the content loads one).
    pub feel: crate::HitFeelTable,
    /// Poise numbers (C3a; the built-in values until the content sets them).
    pub poise: crate::PoiseTuning,
    /// Who can be struck while knocked down (the built-in values until the shell sets them).
    pub down: crate::DownTuning,
    /// Item-use rule (C32; the built-in value until the content sets it).
    pub use_item: crate::UseTuning,
}

impl Movesets {
    pub fn insert(&mut self, sheet: CompiledSheet) {
        self.sheets.insert(sheet.key, sheet);
    }

    pub fn spec(&self, moveset: MovesetKey, mov: RuleKey) -> Option<&MoveSpec> {
        self.sheets.get(&moveset)?.moves.moves.get(&mov)
    }
}

/// Parses and compiles a sheet; `clip_len(slot)` is the slot's clip length in seconds, `None` when
/// the content has no clip for it (dropped).
pub fn load(text: &str, clip_len: &dyn Fn(&str) -> Option<f32>) -> Result<CompiledSheet, Vec<SheetError>> {
    let def = SheetDef::from_ron(text).map_err(|e| vec![SheetError { sheet: "?".into(), mov: None, message: e.to_string() }])?;
    compile(&def, clip_len)
}

impl SheetDef {
    /// Reads a sheet file's text. Optional fields read bare (`stop: 0.05`, as authored in the spec), not `Some(0.05)`.
    ///
    /// # Errors
    /// The file's RON error.
    pub fn from_ron(text: &str) -> Result<Self, ron::error::SpannedError> {
        ron::Options::default().with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME).from_str(text)
    }

    /// Fills in what [`Self::include`] names from the sheets `read` finds (each resolved the same way) and empties the
    /// list. An entry of this sheet wins over an included one, an earlier include over a later one.
    ///
    /// # Errors
    /// A sheet `read` doesn't find, a move it doesn't have, or a circle of includes.
    pub fn resolve(&mut self, read: &dyn Fn(&str) -> Result<Self, String>) -> Result<(), SheetError> {
        self.resolve_in(read, &mut Vec::new())
    }

    fn resolve_in(&mut self, read: &dyn Fn(&str) -> Result<Self, String>, above: &mut Vec<String>) -> Result<(), SheetError> {
        for inc in std::mem::take(&mut self.include) {
            let fail = |why: String| SheetError { sheet: self.id.clone(), mov: None, message: format!("include '{}': {why}", inc.sheet) };
            if above.contains(&inc.sheet) {
                return Err(fail("the sheets include each other in a circle".into()));
            }
            let mut other = read(&inc.sheet).map_err(&fail)?;
            above.push(inc.sheet.clone());
            other.resolve_in(read, above)?;
            above.pop();
            for name in &inc.moves {
                let m = other.moves.get(name).ok_or_else(|| fail(format!("it has no move '{name}'")))?;
                self.moves.entry(name.clone()).or_insert_with(|| m.clone());
            }
            if inc.reactions {
                for (k, r) in other.reactions {
                    self.reactions.entry(k).or_insert(r);
                }
                self.guard_hit = self.guard_hit.take().or(other.guard_hit);
                self.guard_break = self.guard_break.take().or(other.guard_break);
            }
        }
        Ok(())
    }

    /// Every slot the sheet names (moves and reactions, a get-up's too), sorted, each once.
    #[must_use]
    pub fn slots(&self) -> Vec<String> {
        let guard = self.guard_hit.iter().chain(&self.guard_break);
        let reactions = self.reactions.values().chain(guard).flat_map(|r| std::iter::once(&r.slot).chain(r.get_up.as_ref().map(|g| &g.slot)));
        let mut out: Vec<String> = self.moves.values().flat_map(|m| &m.slots).chain(reactions).cloned().collect();
        out.sort();
        out.dedup();
        out
    }
}

/// A move that may open from Loco or anything (`from` has `Any` or `Loco`).
fn opens(m: &MoveDef) -> bool {
    m.from.iter().any(|p| matches!(p, Prev::Any | Prev::Loco))
}

/// Chain ranks: a chain-only target (no `Any`/`Loco`) ranks above its sources and above every
/// opener taking the chained class, transitively (light3 > light2 > light1), so the chooser's
/// priority list picks the chain over a fresh opener. Bounded passes: a chain loop of chain-only
/// moves stops climbing after one pass per move.
fn chain_ranks<'a>(def: &'a SheetDef, chained: &BTreeMap<&'a str, Vec<(&'a str, ActionClass)>>) -> BTreeMap<&'a str, i32> {
    let mut ranks: BTreeMap<&str, i32> = def.moves.iter().map(|(n, m)| (n.as_str(), m.rank)).collect();
    for _ in 0..def.moves.len() {
        let mut changed = false;
        for (&target, sources) in chained {
            let Some(t) = def.moves.get(target).filter(|t| !opens(t)) else { continue };
            let mut r = t.rank;
            for &(src, class) in sources {
                r = r.max(ranks[src] + 1);
                for (n, _) in def.moves.iter().filter(|(_, o)| opens(o) && o.classes.contains(&class)) {
                    r = r.max(ranks[n.as_str()] + 1);
                }
            }
            if ranks.insert(target, r) != Some(r) {
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    ranks
}

/// A sheet `locked` side as the chooser's [`StickSide`].
const fn lock_side(s: Side) -> StickSide {
    match s {
        Side::Front => StickSide::Front,
        Side::Back => StickSide::Back,
        Side::Left => StickSide::Left,
        Side::Right => StickSide::Right,
    }
}

/// A window end through `at` (authored time -> move time), `End` as is.
fn at_or_end(a: At, end: ClockTime, at: &impl Fn(f32) -> ClockTime) -> ClockTime {
    match a {
        At::Secs(s) => at(s),
        At::End => end,
    }
}

/// The load lint (combat-load.md, C27): once any loaded Dodge move names a load class, every class
/// but `Over` needs a directed Dodge move (not `still`, not a lock-on variant) that admits it, else
/// that fighter could not roll at that load. Sheets with no `load` anywhere raise nothing.
fn lint_load(sheet: &str, rules: &[MoveRule], warnings: &mut Vec<String>) {
    let dodges: Vec<&Entry> = rules.iter().map(|r| &r.entry).filter(|e| e.classes.contains(&ActionClass::Dodge)).collect();
    if dodges.iter().all(|e| e.load.is_empty()) {
        return;
    }
    for class in [LoadClass::Light, LoadClass::Medium, LoadClass::Heavy] {
        if !dodges.iter().any(|e| !e.still && e.lock.is_none() && (e.load.is_empty() || e.load.contains(&class))) {
            warnings.push(format!("moveset '{sheet}': no roll at load {class:?}"));
        }
    }
}

/// Compiles a parsed sheet (see [`load`]).
#[allow(clippy::too_many_lines)]
pub fn compile(def: &SheetDef, clip_len: &dyn Fn(&str) -> Option<f32>) -> Result<CompiledSheet, Vec<SheetError>> {
    let mut errors = Vec::new();
    let mut warnings = Vec::new();
    let err = |m: Option<&str>, message: String| SheetError { sheet: def.id.clone(), mov: m.map(str::to_owned), message };
    let full = |name: &str| format!("{}.{name}", def.id);
    if def.id.is_empty() {
        errors.push(err(None, "empty id".into()));
    }
    // Chain sources per target, with the chained class.
    let mut chained: BTreeMap<&str, Vec<(&str, ActionClass)>> = BTreeMap::new();
    for (name, m) in &def.moves {
        for (class, target) in &m.next {
            match def.moves.get(target) {
                None => errors.push(err(Some(name), format!("next {class:?} names unknown move '{target}'"))),
                Some(t) if !t.classes.contains(class) => errors.push(err(Some(name), format!("next {class:?}: '{target}' doesn't take {class:?}"))),
                Some(_) => chained.entry(target.as_str()).or_default().push((name.as_str(), *class)),
            }
        }
    }
    // Lock-on variants (`locked`): a variant starts where its base starts, ranked above it, only
    // while locked on with the stick on its side ([`Entry::lock`]); other sides keep the base.
    let mut variants: BTreeMap<&str, (&str, StickSide)> = BTreeMap::new();
    for (name, m) in &def.moves {
        for (side, target) in &m.locked {
            match def.moves.get(target) {
                None => errors.push(err(Some(name), format!("locked {side:?} names unknown move '{target}'"))),
                Some(_) if target == name => errors.push(err(Some(name), format!("locked {side:?} names the move itself"))),
                Some(t) if !m.classes.iter().all(|c| t.classes.contains(c)) => {
                    errors.push(err(Some(name), format!("locked {side:?}: '{target}' doesn't take every class of this move")));
                }
                Some(_) => {
                    if variants.insert(target.as_str(), (name.as_str(), lock_side(*side))).is_some() {
                        errors.push(err(Some(name), format!("locked {side:?}: '{target}' is already another lock-on variant")));
                    }
                }
            }
        }
    }
    if !def.include.is_empty() {
        errors.push(err(None, "its includes were never resolved".into()));
    }
    // The moves a draw's release starts: `(loose, draw)`.
    let mut loosed: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (name, m) in &def.moves {
        let Some(d) = &m.draw else { continue };
        if !(d.min.is_finite() && d.min >= 0.0 && d.full.is_finite() && d.full >= d.min) {
            errors.push(err(Some(name), "draw: min must be >= 0 and full >= min".into()));
        }
        if !(0.0..=1.0).contains(&d.floor) {
            errors.push(err(Some(name), "draw: floor must be in [0, 1]".into()));
        }
        if !(d.reload.is_finite() && d.reload >= 0.0) {
            errors.push(err(Some(name), "draw: reload must be >= 0".into()));
        }
        if m.classes.is_empty() {
            errors.push(err(Some(name), "draw: a draw needs classes (the button held)".into()));
        }
        match def.moves.get(&d.loose) {
            None => errors.push(err(Some(name), format!("draw: loose names unknown move '{}'", d.loose))),
            Some(l) if !l.classes.is_empty() || !l.from.is_empty() || l.draw.is_some() => {
                errors.push(err(Some(name), format!("draw: '{}' takes no classes, no from and no draw (only the release starts it)", d.loose)));
            }
            Some(_) => loosed.entry(d.loose.as_str()).or_default().push(name),
        }
    }
    let mut ranks = chain_ranks(def, &chained);
    for (&v, &(base, _)) in &variants {
        let above = ranks[base] + 1;
        ranks.entry(v).and_modify(|r| *r = (*r).max(above));
    }
    let mut rules = Vec::new();
    // Every slot a move or reaction plays, with its timing and who plays it (merged below).
    let mut played: Vec<(String, SlotInfo, String)> = Vec::new();
    let mut moves = MoveTable::default();
    for (name, m) in &def.moves {
        if m.look.is_some_and(|l| !l.valid()) {
            errors.push(err(Some(name), "look: yaw must be in (0, 180], pitch min <= max inside +-90, ease >= 0".into()));
        }
        let numbers_ok = m.rate.is_finite() && m.rate > 0.0 && m.root_scale.is_finite() && m.root_scale >= 0.0;
        if !numbers_ok {
            errors.push(err(Some(name), "rate must be > 0 and root_scale >= 0".into()));
            continue;
        }
        let warp = match TimeWarp::from_phases(&m.phases, m.rate) {
            Ok(w) => w,
            Err(e) => {
                errors.push(err(Some(name), format!("phases: {e}")));
                continue;
            }
        };
        // Authored times -> move time: clip time through the warp for a phased move, as is otherwise.
        let phased = !m.phases.is_empty();
        let at = |s: f32| if phased { ClockTime::from_secs(warp.move_at(s)) } else { ClockTime::from_secs(s) };
        if m.slots.is_empty() {
            errors.push(err(Some(name), "no slots".into()));
            continue;
        }
        let mut spans = Vec::new();
        let mut t = ClockTime::ZERO;
        let mut clip_t = 0.0_f32;
        let mut present = Vec::new();
        for s in &m.slots {
            match clip_len(s) {
                Some(len) => {
                    // A phased move's slot ends where its clip end maps (no drift from summed rounding).
                    let len_m =
                        if phased { ClockTime(at(clip_t + len).0.saturating_sub(t.0)) } else { ClockTime::from_secs(warp.move_len(clip_t, len)) };
                    spans.push(SlotSpan { key: SlotKey::of(s), start: t, len: len_m });
                    present.push(s.clone());
                    t = ClockTime(t.0 + len_m.0);
                    clip_t += len;
                }
                None => warnings.push(format!("moveset '{}', move '{name}': slot '{s}' has no clip; dropped from the chain", def.id)),
            }
        }
        if spans.is_empty() {
            warnings.push(format!("moveset '{}', move '{name}': every slot dropped; move not loaded", def.id));
            continue;
        }
        // A hold move (Guard) lasts while held: its last slot loops, and `End` never comes.
        let guards = !m.classes.is_empty() && m.classes.iter().all(|c| c.needs_hold());
        let holds = guards || m.draw.is_some();
        let length = t;
        let end = if holds { ClockTime(u32::MAX) } else { length };
        let guard = match m.guard {
            Some(g) if !(g.raise.is_finite() && g.raise >= 0.0 && g.arc.is_finite() && g.arc > 0.0 && g.arc <= 180.0) => {
                errors.push(err(Some(name), "guard: raise must be >= 0 and arc in (0, 180] degrees".into()));
                None
            }
            Some(_) if !guards => {
                errors.push(err(Some(name), "guard: only a hold move (classes [Guard]) guards".into()));
                None
            }
            // Whole ticks: `raise: 0.067` is the spec's 4 frames.
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)]
            Some(g) => Some(GuardSpec { raise: ClockTime::from_ticks((g.raise * sf_action::TICK_HZ as f32).round() as u32), arc_cos: g.arc.to_radians().cos() }),
            None => None,
        };
        // Windows in move time.
        let mut windows = Vec::new();
        for w in &m.windows {
            let (kind, a, b) = match w {
                WindowDef::Accept(c, a, b) => (WindowKind::Accept(ClassSet::of(c)), *a, *b),
                WindowDef::Cancel(c, a, b) => (WindowKind::Cancel(ClassSet::of(c)), *a, *b),
                // Saturating float-to-int cast: rates above u16 are no turn limit anyway.
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                WindowDef::Turn(rate, a, b) => (WindowKind::Turn(rate.max(0.0) as u16), *a, *b),
                WindowDef::NoTurn(a, b) => (WindowKind::NoTurn, *a, *b),
                WindowDef::Step(max, stop, cone, a, b) => {
                    let ok = |v: f32, hi: f32| v.is_finite() && (0.0..=hi).contains(&v);
                    if !(ok(*max, 100.0) && ok(*stop, 100.0) && ok(*cone, 180.0)) {
                        errors.push(err(Some(name), "step: max and stop must be in [0, 100] m, cone in [0, 180] degrees".into()));
                        continue;
                    }
                    // In range above: metres to whole cm and degrees fit u16 / u8.
                    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                    let kind = WindowKind::Step { max_cm: (max * 100.0).round() as u16, stop_cm: (stop * 100.0).round() as u16, cone_deg: cone.round() as u8 };
                    (kind, *a, *b)
                }
            };
            windows.push(Window { kind, start: at(a), end: at_or_end(b, end, &at) });
        }
        let mut hits = Vec::new();
        for (i, h) in m.hits.iter().enumerate() {
            let (start, end) = (at(h.window.0), at_or_end(h.window.1, end, &at));
            if start >= end || !h.mv.is_finite() || !h.stamina.is_finite() || h.poise.is_some_and(|p| !p.is_finite() || p < 0.0) {
                errors.push(err(Some(name), format!("hit {i}: empty window or bad numbers")));
                continue;
            }
            if end > length {
                warnings.push(format!("moveset '{}', move '{name}': hit {i} runs past the move's end", def.id));
            }
            let damage = if h.damage.is_empty() {
                DamageSplit::single(DamageType::of(&def.defaults.damage))
            } else {
                let parts: Vec<_> = h.damage.iter().map(|(t, r)| (DamageType::of(t), *r)).collect();
                match DamageSplit::from_ratios(&parts) {
                    Ok((split, fixes)) => {
                        if fixes.trimmed {
                            warnings.push(format!("moveset '{}', move '{name}': hit {i} names more than {DAMAGE_TYPES} damage types; kept the largest", def.id));
                        }
                        if fixes.normalized {
                            warnings.push(format!("moveset '{}', move '{name}': hit {i} damage ratios don't sum to 1; scaled", def.id));
                        }
                        split
                    }
                    Err(e) => {
                        errors.push(err(Some(name), format!("hit {i}: {e}")));
                        continue;
                    }
                }
            };
            let n = u8::try_from(i).unwrap_or(u8::MAX);
            windows.push(Window { kind: WindowKind::Hit(n), start, end });
            hits.push(HitRow {
                source: h.source,
                start,
                end,
                mv: h.mv,
                stamina: h.stamina,
                kind: TagId::of(&h.kind),
                tier: h.tier,
                stop: h.stop,
                flags: HitMask(h.flags),
                guard_damage: h.guard_damage.unwrap_or(h.stamina),
                damage,
                poise: h.poise,
            });
        }
        if hits.len() > 32 {
            errors.push(err(Some(name), "more than 32 hit rows".into()));
        }
        let iframes: Vec<_> = m.iframes.iter().map(|&(a, b, k)| (at(a), at_or_end(b, end, &at), k.mask())).collect();
        for &(start, end, k) in &iframes {
            windows.push(Window { kind: WindowKind::IFrames(k), start, end });
        }
        let armor: Vec<_> = m.armor.iter().map(|&(a, b, k)| (at(a), at_or_end(b, end, &at), k)).collect();
        if armor.iter().any(|&(a, b, k)| a >= b || !k.is_finite() || k < 0.0) {
            errors.push(err(Some(name), "armor: empty window or a negative scale".into()));
        }
        // One step-in per move, inside one slot (its cap spans the whole window: action `step_in`).
        let steps: Vec<&Window> = windows.iter().filter(|w| matches!(w.kind, WindowKind::Step { .. })).collect();
        let split = steps.iter().any(|w| spans.iter().filter(|s| w.start.0 < s.start.0 + s.len.0 && s.start.0 < w.end.0).count() > 1);
        if steps.len() > 1 || split {
            errors.push(err(Some(name), "step: at most one step window per move, inside one slot".into()));
        }
        // Split the move's windows into its slots' local windows.
        let last = spans.len() - 1;
        for (i, (span, slot)) in spans.iter().zip(&present).enumerate() {
            // A hold move's last slot loops: no length, its windows run on past one pass.
            let looping = holds && i == last;
            let (s0, s1) = (span.start.0, if looping { u32::MAX } else { span.start.0 + span.len.0 });
            let mut info = SlotInfo { length: (!looping).then_some(span.len), windows: Vec::new() };
            for w in &windows {
                let (a, b) = (w.start.0.max(s0), w.end.0.min(s1));
                // A window open to the end of the move stays open to the end of its last slot.
                if a < b || (a == b && w.end == end && b == s1) {
                    info.windows.push(Window { kind: w.kind, start: ClockTime(a - s0), end: ClockTime(b - s0) });
                }
            }
            played.push((slot.clone(), info, name.clone()));
        }
        let regen_from = windows
            .iter()
            .filter(|w| matches!(w.kind, WindowKind::Cancel(c) if c.contains(ActionClass::Move)))
            .map(|w| w.start)
            .min()
            .unwrap_or(end);
        // Item use (C32): the sip inside the move; no cancel before it (the drink commits).
        if m.move_scale.is_some_and(|s| !(s.is_finite() && (0.0..=1.0).contains(&s))) {
            errors.push(err(Some(name), "move_scale must be in [0, 1]".into()));
        }
        if m.use_item.is_some() && !m.classes.contains(&ActionClass::Item) {
            errors.push(err(Some(name), "use_item: only an Item move (classes [Item]) uses an item".into()));
        }
        if m.cast.is_some() && !m.classes.contains(&ActionClass::Cast) {
            errors.push(err(Some(name), "cast: only a Cast move (classes [Cast]) casts".into()));
        }
        if m.use_item.is_some() && m.cast.is_some() {
            errors.push(err(Some(name), "use_item and cast: a move does one or the other".into()));
        }
        // The tick the move does its thing on (`field.what`: use_item's sip, cast's release).
        let mut commit = |field: &str, what: &str, secs: f32| {
            if !(secs.is_finite() && secs >= 0.0) {
                errors.push(err(Some(name), format!("{field}: {what} must be a time >= 0")));
                return None;
            }
            // A shorter clip than authored (a mod's) keeps the move: it lands on its last tick.
            let mut t = at(secs);
            if t >= length {
                warnings.push(format!("moveset '{}', move '{name}': the {what} lies past the move's end; it lands on the last tick", def.id));
                t = ClockTime(length.0.saturating_sub(1));
            }
            if windows.iter().any(|w| matches!(w.kind, WindowKind::Cancel(_)) && w.start < t) {
                warnings.push(format!("moveset '{}', move '{name}': a cancel window opens before the {what} (the move can end without it)", def.id));
            }
            Some(t)
        };
        let sip = m.use_item.and_then(|u| commit("use_item", "sip", u.sip));
        let release = m.cast.and_then(|c| commit("cast", "release", c.release));
        if m.thuds.iter().any(|&(t, hard)| !(t.is_finite() && t > 0.0 && (0.0..=1.0).contains(&hard))) {
            errors.push(err(Some(name), "thuds: each needs a time > 0 and a strength in [0, 1]".into()));
        }
        let thuds = m.thuds.iter().map(|&(t, hard)| (at(t), hard)).collect();
        // `from`: authored (sheet names prefixed) plus chain sources; a lock-on variant with none
        // authored takes its base's.
        let variant = variants.get(name.as_str()).copied();
        let mut origins = vec![(name.as_str(), m)];
        if let Some((base, _)) = variant.filter(|_| m.from.is_empty()) {
            origins.push((base, &def.moves[base]));
        }
        let mut from: Vec<Prev> = Vec::new();
        for (o, om) in origins {
            from.extend(om.from.iter().map(|p| match p {
                Prev::Rule(id) if def.moves.contains_key(id) => Prev::Rule(full(id)),
                p => p.clone(),
            }));
            let sources = chained.get(o).map(Vec::as_slice).unwrap_or_default();
            from.extend(sources.iter().map(|(src, _)| Prev::Rule(full(src))));
        }
        let draws = loosed.get(name.as_str());
        from.extend(draws.into_iter().flatten().map(|d| Prev::Rule(full(d))));
        let draw = m.draw.as_ref().map(|d| DrawSpec { min: at(d.min), full: at(d.full), floor: d.floor, loose: RuleKey::of(&full(&d.loose)), reload: ClockTime::from_secs(d.reload) });
        let exits = m.draw.iter().zip(&draw).map(|(d, c)| Exit { on: ExitOn::Released { after: c.min }, to: ExitTo::Rule(full(&d.loose)) }).collect();
        let rank = ranks.get(name.as_str()).copied().unwrap_or(m.rank);
        let id = full(name);
        rules.push(MoveRule {
            id: id.clone(),
            kind: MoveKind::Combat,
            category: m.category,
            rank,
            slots: present,
            // A walking move (C32) is body-steered; the rest are clip-driven.
            owner: if m.move_scale.is_some() { Owner::Sim } else { Owner::Clip { root_scale: m.root_scale, square_up: m.square_up, warp } },
            entry: Entry { classes: m.classes.clone(), still: m.still, load: m.load.clone(), variant: m.variant.clone(), moveset: Some(def.id.clone()), from, lock: variant.map(|(_, s)| s), by_exit: draws.is_some(), ..Entry::default() },
            windows: WindowPolicy::Committed,
            exits,
            hold: draw.is_some(),
            commit: m.draw.as_ref().is_some_and(|d| d.commit),
            launch: None,
            steer: m.move_scale.is_some_and(|s| s > 0.0),
            redo_ticks: 0,
            look: m.look,
            eye_follow: None,
            move_scale: m.move_scale.unwrap_or(1.0),
            drive: None,
            breaks: Vec::new(),
            layer: m.layer,
        });
        moves.moves.insert(
            RuleKey::of(&id),
            MoveSpec {
                id,
                category: m.category,
                classes: ClassSet::of(&m.classes),
                warp,
                cost: m.cost,
                slots: spans,
                length,
                hits,
                iframes,
                armor,
                regen_from,
                guard,
                sip,
                release,
                draw,
                thuds,
                drawn: m.drawn.map(|d| d.clamp(0.0, 1.0)),
                down: false,
            },
        );
    }
    let mut reactions = ReactionTable::default();
    let guard_reactions = [("guard.hit", def.guard_hit.as_ref()), ("guard.break", def.guard_break.as_ref())];
    let tiered = def.reactions.iter().map(|(&(tier, side), r)| (Some((tier, side)), format!("react.{tier:?}.{side:?}").to_lowercase(), r));
    let guarded = guard_reactions.into_iter().filter_map(|(n, r)| r.map(|r| (None, n.to_owned(), r)));
    for (key, name, r) in tiered.chain(guarded) {
        let slot = &r.slot;
        if !(r.rate.is_finite() && r.rate > 0.0 && r.free.is_none_or(|f| f.is_finite() && f >= 0.0)) {
            errors.push(err(Some(name.as_str()), "reaction: rate must be > 0 and free >= 0".into()));
            continue;
        }
        let Some(clip) = clip_len(slot) else {
            warnings.push(format!("moveset '{}': reaction slot '{slot}' has no clip; dropped", def.id));
            continue;
        };
        let id = full(&name);
        if let Some(g) = &r.get_up {
            // A knockdown (C2c): down under the physics layer, then the get-up on the hand-back.
            if !(g.rate.is_finite() && g.rate > 0.0 && g.roll_out.is_finite() && g.roll_out >= 0.0 && g.free.is_none_or(|f| f.is_finite() && f >= 0.0)) {
                errors.push(err(Some(name.as_str()), "get_up: rate must be > 0, roll_out and free >= 0".into()));
                continue;
            }
            let Some(up_clip) = clip_len(&g.slot) else {
                warnings.push(format!("moveset '{}': get-up slot '{}' has no clip; knockdown '{name}' dropped", def.id, g.slot));
                continue;
            };
            // Down: its slot loops (no end) until the hand-back; i-frames throughout, for whom `crate::down` leaves them.
            let up_id = format!("{id}.get_up");
            played.push((slot.clone(), SlotInfo { length: None, windows: Vec::new() }, name.clone()));
            let exits = vec![Exit { on: ExitOn::HandBack, to: ExitTo::Rule(up_id.clone()) }];
            rules.push(forced_rule(&id, &def.id, slot, Owner::Physics, exits));
            let down = vec![(ClockTime::ZERO, ClockTime(u32::MAX), HitMask::ALL)];
            moves.moves.insert(RuleKey::of(&id), MoveSpec { down: true, ..forced_spec(id.clone(), TimeWarp::uniform(1.0), slot, ClockTime::from_secs(clip), down, ClockTime::ZERO) });
            // Get-up: invulnerable to the roll-out, a dodge from there, the free point's classes after.
            let warp = TimeWarp::uniform(g.rate);
            let len = ClockTime::from_secs(warp.move_len(0.0, up_clip));
            let roll = ClockTime::from_secs(g.roll_out).min(len);
            let free = free_point(g.free, len).inspect_err(|()| warnings.push(format!("moveset '{}': get-up of '{name}' frees at or past its end; it plays out", def.id))).ok().flatten();
            let mut windows = Vec::new();
            if roll < len {
                windows.extend(freed(&[ActionClass::Dodge], roll, len));
            }
            windows.extend(free.into_iter().flat_map(|f| freed(&REACTION_FREE, f, len)));
            if roll > ClockTime::ZERO {
                windows.push(Window { kind: WindowKind::IFrames(HitMask::ALL), start: ClockTime::ZERO, end: roll });
            }
            played.push((g.slot.clone(), SlotInfo { length: Some(len), windows }, format!("{name}.get_up")));
            rules.push(forced_rule(&up_id, &def.id, &g.slot, Owner::Clip { root_scale: 1.0, square_up: SquareUp::Keep, warp }, Vec::new()));
            let up = vec![(ClockTime::ZERO, roll, HitMask::ALL)];
            moves.moves.insert(RuleKey::of(&up_id), MoveSpec { down: true, ..forced_spec(up_id, warp, &g.slot, len, up, free.unwrap_or(len)) });
        } else {
            let warp = TimeWarp::uniform(r.rate);
            let len = ClockTime::from_secs(warp.move_len(0.0, clip));
            // The free point: the classes are taken (accept) and cancel there, to the end.
            let free = free_point(r.free, len).inspect_err(|()| warnings.push(format!("moveset '{}': reaction '{name}' frees at or past its end; it plays out", def.id))).ok().flatten();
            let windows: Vec<Window> = free.into_iter().flat_map(|f| freed(&REACTION_FREE, f, len)).collect();
            played.push((slot.clone(), SlotInfo { length: Some(len), windows }, name.clone()));
            rules.push(forced_rule(&id, &def.id, slot, Owner::Clip { root_scale: 1.0, square_up: SquareUp::Keep, warp }, Vec::new()));
            moves.moves.insert(RuleKey::of(&id), forced_spec(id.clone(), warp, slot, len, Vec::new(), free.unwrap_or(len)));
        }
        let rule = RuleKey::of(&id);
        match key {
            Some(k) => {
                reactions.moves.insert(k, rule);
            }
            None if name == "guard.hit" => reactions.guard_hit = Some(rule),
            None => reactions.guard_break = Some(rule),
        }
    }
    let slots = merge_slots(played, |m, message| errors.push(err(Some(m), message)));
    lint_load(&def.id, &rules, &mut warnings);
    if !errors.is_empty() {
        return Err(errors);
    }
    let ((ax, ay, az), (bx, by, bz)) = def.weapon.segment;
    Ok(CompiledSheet {
        id: def.id.clone(),
        key: MovesetKey::of(&def.id),
        rig: def.rig.clone(),
        rules,
        slots,
        moves,
        reactions,
        socket: def.weapon.socket.clone(),
        weapon: WeaponShape { a: Vec3::new(ax, ay, az), b: Vec3::new(bx, by, bz), radius: def.weapon.radius },
        hit_stop: def.defaults.hit_stop,
        feel: TagId::of(&def.defaults.feel),
        costs: def.costs,
        lean: def.lean,
        warnings,
    })
}

/// One entry per slot name (BG-121): windows live on the slot, so moves (or reactions) that play
/// one slot must give it the same timing (the same length and windows, in any order), and they
/// then share it; different timing is reported through `conflict(player, message)`, never left
/// to the last one silently.
fn merge_slots(played: Vec<(String, SlotInfo, String)>, mut conflict: impl FnMut(&str, String)) -> Vec<(String, SlotInfo)> {
    let same = |a: &SlotInfo, b: &SlotInfo| {
        a.length == b.length && a.windows.len() == b.windows.len() && a.windows.iter().all(|w| b.windows.contains(w)) && b.windows.iter().all(|w| a.windows.contains(w))
    };
    let mut out: Vec<(String, SlotInfo, String)> = Vec::new();
    for (slot, info, by) in played {
        match out.iter().find(|(s, _, _)| *s == slot) {
            Some((_, first, _)) if same(first, &info) => {}
            Some((_, _, first_by)) => conflict(
                &by,
                format!("slot '{slot}' is also played by '{first_by}' with other timing (windows live on the slot: give each its own slot)"),
            ),
            None => out.push((slot, info, by)),
        }
    }
    out.into_iter().map(|(s, i, _)| (s, i)).collect()
}

/// A reaction's free point inside its length (`Ok(None)`: none authored; `Err`: at or past the
/// end, so the reaction plays out).
fn free_point(free: Option<f32>, len: ClockTime) -> Result<Option<ClockTime>, ()> {
    match free.map(ClockTime::from_secs) {
        Some(f) if f >= len => Err(()),
        f => Ok(f),
    }
}

/// The rule of a one-slot forced move (a reaction, a knockdown's down or get-up).
fn forced_rule(id: &str, moveset: &str, slot: &str, owner: Owner, exits: Vec<Exit>) -> MoveRule {
    MoveRule {
        id: id.to_owned(),
        kind: MoveKind::Forced,
        category: Category::Forced,
        rank: 0,
        slots: vec![slot.to_owned()],
        owner,
        entry: Entry { moveset: Some(moveset.to_owned()), ..Entry::default() },
        windows: WindowPolicy::Committed,
        exits,
        launch: None,
        steer: false,
        hold: false,
        commit: false,
        redo_ticks: 0,
        look: None,
        eye_follow: None,
        move_scale: 1.0,
        drive: None,
        breaks: Vec::new(),
        layer: Layer::Full,
    }
}

/// The [`MoveSpec`] of a one-slot forced move.
fn forced_spec(id: String, warp: TimeWarp, slot: &str, len: ClockTime, iframes: Vec<(ClockTime, ClockTime, HitMask)>, regen_from: ClockTime) -> MoveSpec {
    MoveSpec {
        id,
        category: Category::Forced,
        classes: ClassSet::EMPTY,
        warp,
        cost: 0.0,
        slots: vec![SlotSpan { key: SlotKey::of(slot), start: ClockTime::ZERO, len }],
        length: len,
        hits: Vec::new(),
        iframes,
        armor: Vec::new(),
        regen_from,
        guard: None,
        sip: None,
        release: None,
        draw: None,
        thuds: Vec::new(),
        drawn: None,
        down: false,
    }
}

/// A reaction's way out from `from` to its end `len`: `classes` latch (accept) and cancel there.
fn freed(classes: &[ActionClass], from: ClockTime, len: ClockTime) -> [Window; 2] {
    let set = ClassSet::of(classes);
    [Window { kind: WindowKind::Accept(set), start: from, end: len }, Window { kind: WindowKind::Cancel(set), start: from, end: len }]
}
