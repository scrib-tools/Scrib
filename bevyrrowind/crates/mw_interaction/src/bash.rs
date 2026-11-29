//! Bashing (interaction-adapter.md "Bashing (`IN37c`)", row `IN37c1`): the game's side of the shell's
//! bash (`sf_interaction::bash`, IN37a/b). Pure:
//!
//! - [`blow`]: the host player's [`Blow`] from [`BlowFacts`] (strength, readiness, the right-hand
//!   weapon): armed `best_max x condition / max x str_term`, kind by [`weapon_kind`]; fists
//!   `bash_fist_force x str_term`, kind `hand`. `str_term = fDamageStrengthBase + strength x
//!   fDamageStrengthMult x 0.1` (`OpenMW` `adjustWeaponDamage`, `apps/openmw/mwmechanics/combat.cpp`,
//!   commit `c5fbd66f`).
//! - [`bash_rules`]: [`BashParams`] (+ GMST `fWeaponDamageMult`, the wear per force) to the shell's
//!   [`BashRules`].
//! - [`fragile`]: what a blow on a container may break inside (potions, glass, pottery);
//!   [`wear_points`]: a blow's weapon wear in condition points (`OpenMW` `reduceWeaponCondition`:
//!   `max(1, fWeaponDamageMult x damage)` truncated).
//! - [`with_bash`] / [`bash_def`]: the `bash` verb, last on the hold list ([`BASH_PRIORITY`]),
//!   offered only while crime's `locked` tag is on the target.
//!
//! Modern only: the shell reads [`BashParams::enabled`] (`mw.rules.interaction.bash`); Classic turns it
//! off (no verb, no blows).

use sf_interaction::{BashRules, Blow, InteractableDef, TagFilter, TagId, VERB_BASH, VerbDef};
use sf_records::RecordId;
use smallvec::{SmallVec, smallvec};
use tes3::esp::WeaponType;

use crate::activation::RecordClass;
use crate::breakable::{self, BreakClass, Source, kind};
use crate::defs::{POSE_VERB_PRIORITY, class_verb};
use crate::material;
pub use crate::tunables::BashParams;

/// Focus order of `bash`: below every pose verb, so it is the hold list's last entry and a locked
/// door's press still says "Locked" (crime-locks.md "The gate": no escalation to force).
// tunables: const (ordering: bash is a deliberate pick, never the press, interaction-adapter.md)
pub const BASH_PRIORITY: i16 = POSE_VERB_PRIORITY - 1;

/// Crime's lock tag (`sf_crime_bevy` mirrors `LockState` into the target's state tags, crime-locks.md
/// "The gate"): `bash` requires it.
pub const LOCKED: TagId = TagId::of("locked");

/// The strength term's scale (`OpenMW` `adjustWeaponDamage`: `fDamageStrengthBase + fDamageStrengthMult
/// x strength x 0.1`).
// tunables: const (formula: OpenMW's strength scale, combat-adapter.md "Physical packet")
const STRENGTH_SCALE: f32 = 0.1;

/// The weapon in the basher's right hand, as the loadout has it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeldWeapon {
    /// The `WEAP` record's type.
    pub kind: WeaponType,
    /// The largest of its chop, slash and thrust maxima (a bash is a full swing).
    pub best_max: f32,
    /// Its condition (`mw_rpg::item_health`: the stack's `mw.health`, absent = full).
    pub condition: i32,
    /// The record's full condition (`health`).
    pub max_condition: i32,
}

/// What [`blow`] reads of the basher.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BlowFacts {
    /// Modified Strength.
    pub strength: f32,
    /// The weapon is drawn (`CharacterReadiness::Drawn`).
    pub drawn: bool,
    /// The right hand's weapon, if any.
    pub weapon: Option<HeldWeapon>,
    /// GMST `fDamageStrengthBase`.
    pub str_base: f32,
    /// GMST `fDamageStrengthMult`.
    pub str_mult: f32,
}

/// The blow kind of a weapon type: `blunt` for maces, hammers and staves, `blade` for short and long
/// blades, axes and spears; `None` for a marksman weapon or ammunition (never a bash).
#[must_use]
pub const fn weapon_kind(t: WeaponType) -> Option<TagId> {
    use WeaponType as W;
    match t {
        W::BluntOneHand | W::BluntTwoClose | W::BluntTwoWide => Some(kind::BLUNT),
        W::ShortBladeOneHand
        | W::LongBladeOneHand
        | W::LongBladeTwoClose
        | W::SpearTwoWide
        | W::AxeOneHand
        | W::AxeTwoHand => Some(kind::BLADE),
        W::MarksmanBow | W::MarksmanCrossbow | W::MarksmanThrown | W::Arrow | W::Bolt => None,
    }
}

/// The basher's blow: armed with a drawn, unbroken melee weapon, `best_max x condition / max x
/// str_term` of the weapon's kind; otherwise fists, `fist_force x str_term`, kind `hand`, bare-handed.
/// Never `None`: while bashing is on, a press always swings. Pure.
#[must_use]
#[allow(clippy::cast_precision_loss, reason = "conditions are small integers, exact in an f32")]
pub fn blow(facts: &BlowFacts, params: &BashParams) -> Blow {
    let str_term = facts.str_base + facts.strength * facts.str_mult * STRENGTH_SCALE;
    let armed = facts.weapon.filter(|_| facts.drawn).and_then(|w| {
        let k = weapon_kind(w.kind)?;
        (w.condition > 0 && w.max_condition > 0).then_some((w, k))
    });
    match armed {
        Some((w, k)) => {
            let share = w.condition.min(w.max_condition) as f32 / w.max_condition as f32;
            Blow { force: w.best_max * share * str_term, kind: k, bare_handed: false }
        }
        None => Blow { force: params.fist_force * str_term, kind: kind::HAND, bare_handed: true },
    }
}

/// The shell's [`BashRules`] from `params`; `weapon_damage_mult` is GMST `fWeaponDamageMult` (content,
/// not a tunable: the wear per unit force).
#[must_use]
pub fn bash_rules(params: &BashParams, weapon_damage_mult: f32) -> BashRules {
    BashRules {
        bare_kind: Some(kind::HAND),
        kind_factor: [(kind::BLUNT, params.blunt), (kind::BLADE, params.blade), (kind::HAND, params.hand)]
            .into_iter()
            .collect(),
        threshold: [(material::METAL, params.threshold_metal), (material::STONE, params.threshold_stone)]
            .into_iter()
            .collect(),
        self_per_force: params.self_per_force,
        wear_per_force: weapon_damage_mult,
        contents_risk_per_force: params.contents_risk_per_force,
        contents_risk_max: params.contents_risk_max,
    }
}

/// Whether a blow on a container may break item `id` of record class `class`: every potion, and the
/// misc items the breakables table calls glass or pottery (a dwemer bowl is metal, never).
#[must_use]
pub fn fragile(class: RecordClass, id: &str) -> bool {
    match class {
        RecordClass::Alchemy => true,
        RecordClass::MiscItem => {
            matches!(breakable::class_of(Source::Misc, id, ""), Some((BreakClass::Glass | BreakClass::Pottery, _)))
        }
        _ => false,
    }
}

/// A blow's weapon wear `wear` (force x `fWeaponDamageMult`) in condition points, on a weapon at
/// `condition`: at least 1, truncated, never past the condition (`OpenMW` `reduceWeaponCondition`). No
/// wear (`wear` not positive, or not a number) or a broken weapon: 0.
#[must_use]
#[allow(clippy::cast_possible_truncation, reason = "`as` saturates; the result is clamped to the condition")]
pub fn wear_points(wear: f32, condition: i32) -> i32 {
    if condition <= 0 || wear.is_nan() || wear <= 0.0 {
        return 0;
    }
    (wear.floor() as i32).max(1).min(condition)
}

/// The `bash` verb: last on the hold list, offered only while the target is `locked`.
#[must_use]
pub fn bash_verb() -> VerbDef {
    VerbDef { verb: VERB_BASH, priority: BASH_PRIORITY, requires: TagFilter { all: smallvec![LOCKED], ..TagFilter::default() } }
}

/// `def` with the `bash` verb appended (once: a def that has it already is unchanged).
#[must_use]
pub fn with_bash(mut def: InteractableDef) -> InteractableDef {
    if !def.verbs.iter().any(|v| v.verb == VERB_BASH) {
        def.verbs.push(bash_verb());
    }
    def
}

/// The material a bash target's threshold reads: `metal` or `stone` from its id
/// ([`material::classify`]); anything else (wood) `None`, so a door never becomes fire fuel.
#[must_use]
pub fn bash_material(id: &str) -> Option<TagId> {
    material::classify(id).filter(|&m| m == material::METAL || m == material::STONE)
}

/// The slotless def of a door or container with no other def (a travel door, a chest, a closet, a
/// desk): its class verb (`open`) and `bash`, its [`bash_material`].
#[must_use]
pub fn bash_def(base: &RecordId, class: RecordClass) -> InteractableDef {
    let mut verbs: SmallVec<[VerbDef; 2]> = class_verb(class).into_iter().collect();
    verbs.push(bash_verb());
    InteractableDef {
        id: base.clone(),
        slots: Vec::new(),
        verbs,
        material: bash_material(base.as_str()),
        destructible: None,
        carry: None,
        adverts: Vec::new(),
    }
}
