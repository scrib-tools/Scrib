//! The rules seam (combat.md "The rules seam"): the framework owns timing and never computes
//! damage; a [`CombatRules`] implementor decides hit or miss, damage, costs and regeneration.
//! [`StandardRules`] is the modern default; classic rules live in the content pack (C5).
//!
//! Guard (C2b): the framework tests a raised guard and its arc before the rules
//! ([`DefenderState::guarded`]); the rules decide what a guarded hit costs and report
//! [`Outcome::guarded`] and [`Outcome::guard_break`], which pick the guard reaction instead of a hit
//! reaction. The classic seam (C5, not built): Morrowind has no held guard, so a classic
//! `resolve_contact` rolls the block itself (`OpenMW` `apps/openmw/mwmechanics/combat.cpp`
//! `blockMeleeAttack` at `ca5e2576`: a shield in the left hand, the attacker inside
//! `fCombatBlockLeftAngle..fCombatBlockRightAngle` of the facing from `Contact::direction`, a Block
//! skill roll with `fBlockStillBonus` when standing still) and sets `Outcome::guarded` on success:
//! the same guard reaction then plays (`Shield@block`), with no guard move or arc from here.

use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};
use sf_action::{ActionClass, CharacterId, RuleKey, TICK_HZ, TagId, Tick};
use smallvec::SmallVec;

use crate::fighter::Fighter;
use crate::packet::{BuildupPacket, DamagePacket, DamageSplit, add_capped, packet_sum};
use crate::react::{Side, Tier};
use crate::sheet::HitMask;

/// Pool changes (added: negative spends).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PoolDelta {
    pub health: f32,
    pub stamina: f32,
    pub poise: f32,
}

impl PoolDelta {
    pub const ZERO: Self = Self { health: 0.0, stamina: 0.0, poise: 0.0 };

    pub fn stamina(d: f32) -> Self {
        Self { stamina: d, ..Self::ZERO }
    }
}

/// A combat move about to swing.
#[derive(Clone, Copy, Debug)]
pub struct Swing<'a> {
    pub attacker: CharacterId,
    pub move_key: RuleKey,
    pub strength: f32,
    /// A cone query for cone-resolved moves (classic, C5); empty for sweeps.
    pub candidates: &'a [CharacterId],
}

/// What the rules decided for a swing.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SwingPlan {
    pub connects: bool,
    /// 0..1, scales costs and damage.
    pub strength: f32,
    pub target: Option<CharacterId>,
}

impl SwingPlan {
    pub const FULL: Self = Self { connects: true, strength: 1.0, target: None };
}

/// The defender's state at contact.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[allow(clippy::struct_excessive_bools)]
pub struct DefenderState {
    /// A raised guard (past its raise time) with the attacker inside its arc (C2b).
    pub guarded: bool,
    /// Knocked down: a knockdown's reaction or its get-up plays.
    pub down: bool,
    pub unaware: bool,
    pub in_reaction: bool,
    /// Poise-broken (C3a): riposte-eligible.
    pub poise_broken: bool,
    /// In a swing of its own, from its start to the end of the move.
    #[serde(default)]
    pub swinging: bool,
    /// The way it moves by its own will, seen from itself, m/s: x to its right, y ahead; zero: it stands.
    #[serde(default)]
    pub moving: Vec2,
}

/// A sweep met a defender, after the i-frame and guard tests.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Contact {
    pub attacker: CharacterId,
    pub defender: CharacterId,
    pub move_key: RuleKey,
    pub hit: u8,
    pub strength: f32,
    pub kind: TagId,
    pub mv: f32,
    /// The hit row's split of `mv` across damage types (C12; the sheet's default type when the
    /// row names none).
    pub damage: DamageSplit,
    /// The hit row's poise damage (C3a; `mv x combat.poise.per_mv` when the row authors none).
    pub poise: f32,
    /// The defender's `armor` window scale at contact (C3a hyper-armour; 1 outside one).
    pub armor: f32,
    pub flags: HitMask,
    /// The hit row's stamina damage when guarded, before the rules scale it.
    pub guard_damage: f32,
    /// Contact point, in the frame the shell placed the bodies in.
    pub point: Vec3,
    /// The defender's hurt region the blade met (index into its rig's `HurtSet::regions`: head,
    /// limbs; rules may scale damage or pick the reaction by it). `None`: its capsule.
    #[serde(default)]
    pub region: Option<u8>,
    /// Planar unit direction attacker to defender.
    pub direction: Vec3,
    pub side: Side,
    pub defender_state: DefenderState,
    /// The swing's own chance, `0..1` ([`swing_luck`]): one number per swing, the same for every defender, hit row and
    /// peer. For rules that deal damage inside a range; [`StandardRules`] ignores it. A shot has none (0): its numbers were
    /// fixed as it left ([`Self::shot`]).
    #[serde(default)]
    pub luck: f32,
    /// How far the swing was drawn, `0..=1`: its draw move's strength, else what its sheet says ([`crate::MoveDef::drawn`]); a shot's
    /// strength. `None`: the move tells nothing. [`StandardRules`] ignores it.
    #[serde(default)]
    pub drawn: Option<f32>,
    /// The way the defender faces (planar, unit); [`Self::bearing_deg`].
    #[serde(default)]
    pub facing: Vec3,
    /// What a shot left with ([`crate::Shot`]); `None`: a blow, by the attacker's own numbers.
    #[serde(default)]
    pub shot: Option<crate::ShotPower>,
}

impl Contact {
    /// Where the blow comes from, seen by the defender, degrees: 0 ahead, negative to its left, positive to its right, 180 behind.
    #[must_use]
    pub fn bearing_deg(&self) -> f32 {
        bearing(self.facing, self.direction)
    }
}

fn bearing(facing: Vec3, direction: Vec3) -> f32 {
    let right = Vec3::new(-facing.z, 0.0, facing.x);
    (-direction).dot(right).atan2((-direction).dot(facing)).to_degrees()
}

/// What a pool cost is paid for ([`CombatRules::cost`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Paid {
    /// A move of these classes starts.
    Start(sf_action::ClassSet),
    /// A hit row's window opens, landed or not; `drawn`, `luck`: as [`Contact`]'s.
    Swing { drawn: Option<f32>, luck: f32 },
    Jump,
    /// One tick of sprinting.
    Sprint,
}

/// What a contact does.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Outcome {
    pub landed: bool,
    pub defender: PoolDelta,
    pub attacker: PoolDelta,
    /// The hit was guarded: the guard reaction plays instead of a hit reaction (C2b).
    pub guarded: bool,
    /// A guarded hit broke the guard: the forced guard-break reaction.
    pub guard_break: bool,
    /// Damage dealt per type, after the rules' armour and resistances (C12): for the hit event,
    /// sound and VFX. `defender.health` is minus its sum.
    pub damage: DamagePacket,
    /// Status buildup per status (C12), for the effects system (`(target, status, amount,
    /// credit)`); content rules fill it, [`StandardRules`] never does.
    pub buildup: BuildupPacket,
    pub tier_hint: Option<Tier>,
    /// The hit feel weight class (C29; the adapter reads it off the attacker's weapon). `None`:
    /// the attacker sheet's `defaults.feel`.
    pub feel: Option<TagId>,
    /// Content tags (other pools, effects).
    pub events: SmallVec<[TagId; 2]>,
    /// The push the blow gives the defender's body, N·s, for its physical reaction (an active ragdoll's impulse at
    /// the hit point): the game's rules compute it from data (abilities, weapon), never from the blade's momentum.
    /// 0: no push ([`StandardRules`] models none).
    #[serde(default)]
    pub push: f32,
    /// Health damage the blow carried before the defender's guard, armour and resistances, and before the difficulty: what
    /// the weapon itself did (its wear).
    #[serde(default)]
    pub raw: f32,
    /// Health damage the armour alone took off, of what the guard let through; before the difficulty: what the armour did.
    #[serde(default)]
    pub absorbed: f32,
}

impl Outcome {
    pub fn miss() -> Self {
        Self {
            landed: false,
            defender: PoolDelta::ZERO,
            attacker: PoolDelta::ZERO,
            guarded: false,
            guard_break: false,
            damage: DamagePacket::new(),
            buildup: BuildupPacket::new(),
            tier_hint: None,
            feel: None,
            events: SmallVec::new(),
            push: 0.0,
            raw: 0.0,
            absorbed: 0.0,
        }
    }
}

/// When regeneration runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegenState {
    Open,
    /// Guard raised (C2).
    Guarding,
    /// Poise, past the fighter's `PoiseSpec::regen_delay` since its last poise damage (C3a).
    Poise,
}

pub trait CombatRules: Send + Sync {
    /// Before the move's first hit window (classic decides hit or miss here). Modern: connects,
    /// strength 1.
    fn begin_swing(&self, swing: &Swing<'_>) -> SwingPlan;
    /// A sweep (or cone) met a defender, after the i-frame and guard tests.
    fn resolve_contact(&self, contact: &Contact, attacker: &Fighter, defender: &Fighter) -> Outcome;
    /// May `who` start a move of `class` now? Modern: stamina > 0 for costed classes. Classic:
    /// always.
    fn can_start(&self, who: &Fighter, class: ActionClass) -> bool;
    /// Pool cost of `paid` (`base` from the sheet, also when it is 0; `strength` 0..1).
    fn cost(&self, who: &Fighter, paid: Paid, base: f32, strength: f32) -> PoolDelta;
    /// The rules count a difficulty of their own: the row's two damage numbers are left out, the rest of it stays.
    fn own_difficulty(&self) -> bool {
        false
    }
    /// Per-tick regeneration while regen is open.
    fn regen(&self, who: &Fighter, state: RegenState) -> PoolDelta;
}

/// The modern rules: no hit roll, damage `attack x mv x strength x (1 - absorb)` split by the
/// row's ratios with one flat absorb for every type (C12; content rules own per-type resistances)
/// and no status buildup, unguarded poise damage `poise x armor` (C3a; guarded hits cost stamina,
/// not poise), starts need
/// stamina > 0 (the last action may overdraw), costs = base, regen 45/s (x0.5 guarding). Guarded
/// (C2b): damage also x `(1 - guard_absorb)`, stamina damage `guard_damage x guard_stamina /
/// guard_stability`, and the guard breaks when that empties the pool (at 0 exactly too).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct StandardRules {
    pub regen_per_s: f32,
    /// Regeneration multiplier while guarding.
    pub guard_regen: f32,
    /// Share of a guarded hit's `guard_damage` the defender's stamina takes at stability 1.
    #[serde(default = "guard_stamina")]
    pub guard_stamina: f32,
}

fn guard_stamina() -> f32 {
    0.55
}

impl Default for StandardRules {
    fn default() -> Self {
        Self { regen_per_s: 45.0, guard_regen: 0.5, guard_stamina: guard_stamina() }
    }
}

impl StandardRules {
    /// Classes whose start costs stamina.
    pub const COSTED: [ActionClass; 4] = [ActionClass::Light, ActionClass::Heavy, ActionClass::Offhand, ActionClass::Dodge];
    /// The least `Defense::guard_stability` counts as (an unset 0 would divide by zero).
    pub const MIN_STABILITY: f32 = 0.1;

    /// A guarded hit's stamina damage on `defender` (positive).
    pub fn guard_stamina_damage(&self, guard_damage: f32, defender: &Fighter) -> f32 {
        (guard_damage.max(0.0) * self.guard_stamina / defender.defense.guard_stability.max(Self::MIN_STABILITY)).max(0.0)
    }
}

impl CombatRules for StandardRules {
    fn begin_swing(&self, swing: &Swing<'_>) -> SwingPlan {
        SwingPlan { strength: swing.strength, ..SwingPlan::FULL }
    }

    fn resolve_contact(&self, c: &Contact, attacker: &Fighter, defender: &Fighter) -> Outcome {
        let blow = c.shot.map_or(attacker.offense.attack * c.strength, |s| s.damage) * c.mv;
        let absorb = defender.defense.absorb.clamp(0.0, 1.0);
        let mut total = blow * (1.0 - absorb);
        let guarded = c.defender_state.guarded;
        let through = if guarded { 1.0 - defender.defense.guard_absorb.clamp(0.0, 1.0) } else { 1.0 };
        if guarded {
            total *= through;
        }
        let (mut raw, mut absorbed) = (0.0, 0.0);
        let mut damage = DamagePacket::new();
        for &(ty, ratio) in c.damage.parts() {
            raw += (blow * ratio).max(0.0);
            absorbed += (blow * ratio * through * absorb).max(0.0);
            add_capped(&mut damage, ty, total * ratio);
        }
        let health = -packet_sum(&damage);
        if !guarded {
            let poise = -(c.poise * c.armor).max(0.0);
            return Outcome { landed: true, defender: PoolDelta { health, stamina: 0.0, poise }, damage, raw, absorbed, ..Outcome::miss() };
        }
        let stamina = self.guard_stamina_damage(c.guard_damage, defender);
        let guard_break = defender.vitals.stamina.cur - stamina <= 0.0;
        Outcome { landed: true, defender: PoolDelta { health, stamina: -stamina, poise: 0.0 }, guarded: true, guard_break, damage, raw, absorbed, ..Outcome::miss() }
    }

    fn can_start(&self, who: &Fighter, class: ActionClass) -> bool {
        !Self::COSTED.contains(&class) || who.vitals.stamina.cur > 0.0
    }

    fn cost(&self, _who: &Fighter, _paid: Paid, base: f32, _strength: f32) -> PoolDelta {
        PoolDelta::stamina(-base)
    }

    fn regen(&self, who: &Fighter, state: RegenState) -> PoolDelta {
        #[allow(clippy::cast_precision_loss)]
        let hz = TICK_HZ as f32;
        let per_tick = self.regen_per_s / hz;
        match state {
            RegenState::Open => PoolDelta::stamina(per_tick),
            RegenState::Guarding => PoolDelta::stamina(per_tick * self.guard_regen),
            RegenState::Poise => {
                let max = who.vitals.poise.map_or(0.0, |p| p.max);
                PoolDelta { poise: who.poise.regen_per_s.max(0.0) * max / hz, ..PoolDelta::ZERO }
            }
        }
    }
}

/// A deterministic random pick: a hash of (seed, character, tick), so every peer rolls the same.
pub fn roll(seed: u64, character: CharacterId, tick: Tick) -> u32 {
    // splitmix64 over the three inputs.
    let mut x = seed ^ character.0.rotate_left(17) ^ (u64::from(tick.0) << 1);
    x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^= x >> 31;
    // The high half: the better-mixed bits.
    #[allow(clippy::cast_possible_truncation)]
    let r = (x >> 32) as u32;
    r
}

/// Salt of the swings' luck stream.
const SALT_LUCK: u64 = 0x6c75_636b;

/// [`Contact::luck`]: `0..1` (even) from the attacker and the tick its move started.
#[must_use]
pub fn swing_luck(attacker: CharacterId, started: Tick) -> f32 {
    #[allow(clippy::cast_possible_truncation)]
    let luck = (f64::from(roll(SALT_LUCK, attacker, started)) / f64::from(u32::MAX)) as f32;
    luck
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Facing +Z, the right hand is at -X (`Side::of`); turned to +X it is at +Z. A blow from the left is negative.
    #[test]
    fn a_blows_bearing_is_negative_on_the_defenders_left() {
        let of = |facing: Vec3, from: Vec3| bearing(facing, -from);
        assert!((of(Vec3::Z, Vec3::X) + 90.0).abs() < 1e-3 && (of(Vec3::Z, -Vec3::X) - 90.0).abs() < 1e-3);
        assert!((of(Vec3::X, Vec3::Z) - 90.0).abs() < 1e-3 && of(Vec3::Z, Vec3::Z).abs() < 1e-3);
        assert_eq!(Side::of(0.0, Vec3::X), Side::Left);
        assert!((of(Vec3::Z, -Vec3::Z).abs() - 180.0).abs() < 1e-3, "behind");
    }

    #[test]
    fn roll_is_stable_and_spreads() {
        let a = roll(1, CharacterId(5), Tick(10));
        assert_eq!(a, roll(1, CharacterId(5), Tick(10)));
        assert_ne!(a, roll(1, CharacterId(5), Tick(11)));
        assert_ne!(a, roll(2, CharacterId(5), Tick(10)));
        let hi = (0..1000).filter(|&t| roll(0, CharacterId(1), Tick(t)) > u32::MAX / 2).count();
        assert!((400..600).contains(&hi), "{hi}");
    }
}
