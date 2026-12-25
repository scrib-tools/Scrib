//! The push a landed blow gives the defender's body (`bevyrrowind/docs/specs/delirium-reactions.md` "The push"): a
//! data formula over the attacker's abilities, the weapon's own data and the defender's footing, never the blade's
//! momentum (owner 2026-12-03: "a data computed on character abilities (strength, long sword skills, etc), not
//! momentum with Rapier"; swing speed is animation and never drives the push). Delirium's own way: its weapon table
//! authors a push per weapon (`delirium-sdk` `WEAPONS_DEFAULT`: 25-90 N s) and picks the reaction set by the
//! attacker's weapon and the defender's agility and health (`delirium::nm::weapon_set`, `balance_set`).
//!
//! `push = base × mv × strength × weapon × attacker × defender`, clamped to `[0, max]`, N s:
//! - `mv × strength`: the move's motion value and charge (the sheet's data: a heavy pushes more than a light);
//! - `weapon`: [`crate::modern::ModernParams::poise_mult`] of the attacker's weapon (its weight against the
//!   reference weight, the swing type, blunt): 1 without attack stats;
//! - `attacker`: `(Strength / ref)^str_exp × skill^skill_exp` (`skill`: [`skill_of`] its hit chance's attack term; each 1 when
//!   unknown);
//! - `defender`: `1 / footing`, `footing = (Agility / ref)^agi_exp × (tired + (1 - tired) × stamina share)`: an agile
//!   rested body gives less, an exhausted one more (Delirium's WEAK set: low agility or low health).
//!
//! The framework only carries the number (`sf_combat::Outcome::push`); this is the Morrowind adapter's model.

use sf_tunables::{Def, Lifetime, Net, Scope, Source, Unit, def};

/// The push of a motion-value-1 blow at full charge, average attacker, reference weapon, average defender, N s.
/// Delirium's partial ragdoll breaks at 50 N s (`partial::HARD_HIT`), so lights (mv 1.0-1.2) stay a stagger of the
/// upper body and heavies (mv 1.5-1.8) of a strong attacker take the full body (Delirium's weapon table: 25-90).
pub const BASE_NS: Def<f32> = def!(float "mw.combat.push.base_ns" = 35.0)
    .range(0.0, 150.0)
    .unit(Unit::None)
    .help("Hit push: N s of a motion-value-1 blow from an average attacker on an average defender (0 = no push)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// The largest push one blow gives, N s (Delirium's shotgun: 90).
pub const MAX_NS: Def<f32> = def!(float "mw.combat.push.max_ns" = 120.0)
    .range(0.0, 300.0)
    .unit(Unit::None)
    .help("Hit push: the most one blow pushes, N s")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// The attribute value that counts as average (Strength, Agility): Morrowind's attributes run 0-100.
pub const REF_ATTR: Def<f32> = def!(float "mw.combat.push.ref_attr" = 50.0)
    .range(1.0, 200.0)
    .unit(Unit::None)
    .help("Hit push: the Strength / Agility that counts as average")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// How much the attacker's Strength scales the push (exponent on Strength / ref; 0 = none).
pub const STR_EXP: Def<f32> = def!(float "mw.combat.push.str_exp" = 1.0)
    .range(0.0, 3.0)
    .unit(Unit::Ratio)
    .help("Hit push: exponent on the attacker's Strength / ref")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// How much the attacker's weapon skill scales the push (exponent on [`skill_of`]).
pub const SKILL_EXP: Def<f32> = def!(float "mw.combat.push.skill_exp" = 0.5)
    .range(0.0, 3.0)
    .unit(Unit::Ratio)
    .help("Hit push: exponent on how well the attacker hits, 1 at average skill, Agility and Luck")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// How much the defender's Agility steadies it (exponent on Agility / ref).
pub const AGI_EXP: Def<f32> = def!(float "mw.combat.push.agi_exp" = 0.5)
    .range(0.0, 3.0)
    .unit(Unit::Ratio)
    .help("Hit push: exponent on the defender's Agility / ref (its footing)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// The footing of an exhausted defender (stamina 0) against a rested one.
pub const TIRED: Def<f32> = def!(float "mw.combat.push.tired" = 0.6)
    .range(0.05, 1.0)
    .unit(Unit::Ratio)
    .help("Hit push: footing at no stamina, as a share of the rested footing")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// Every push tunable, in [`PushParams::from_values`] order.
pub const TUNABLES: [&Def<f32>; 7] = [&BASE_NS, &MAX_NS, &REF_ATTR, &STR_EXP, &SKILL_EXP, &AGI_EXP, &TIRED];

/// The push tunables' values ([`Default`]: the declared defaults).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PushParams {
    pub base_ns: f32,
    pub max_ns: f32,
    pub ref_attr: f32,
    pub str_exp: f32,
    pub skill_exp: f32,
    pub agi_exp: f32,
    pub tired: f32,
}

impl Default for PushParams {
    fn default() -> Self {
        Self::from_values(Def::default_value)
    }
}

/// A body's attributes the push reads (the adapter fills them from the character sheet).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BodyStats {
    pub strength: f32,
    pub agility: f32,
}

/// The attack term of a rested average attacker: skill, Agility and Luck 50, `(50 + 10 + 5) × 1.25`.
const AVERAGE_AIM: f32 = 81.25; // tunables: const (the reference that keeps the push of an average blow at its base)

/// How well an attacker hits against an average one's 1, of its hit chance's attack term (`crate::classic::ClassicParams::attack_term`).
#[must_use]
pub(crate) fn skill_of(aim: Option<f32>) -> f32 {
    aim.map_or(1.0, |aim| aim / AVERAGE_AIM)
}

/// One blow's inputs (module docs).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blow {
    /// The move's motion value times its charge.
    pub mv: f32,
    /// The weapon's poise multiplier (1: unknown).
    pub weapon: f32,
    /// [`skill_of`] the attacker's aim (1: unknown).
    pub skill: f32,
    pub attacker: Option<BodyStats>,
    pub defender: Option<BodyStats>,
    /// The defender's stamina share 0-1 (1: rested).
    pub stamina: f32,
}

impl PushParams {
    /// From `read` (the tunables store's live values).
    pub fn from_values(read: impl Fn(&Def<f32>) -> f32) -> Self {
        Self {
            base_ns: read(&BASE_NS),
            max_ns: read(&MAX_NS),
            ref_attr: read(&REF_ATTR),
            str_exp: read(&STR_EXP),
            skill_exp: read(&SKILL_EXP),
            agi_exp: read(&AGI_EXP),
            tired: read(&TIRED),
        }
    }

    /// The attacker's factor (module docs).
    #[must_use]
    pub fn attacker(&self, body: Option<BodyStats>, skill: f32) -> f32 {
        let r = self.ref_attr.max(1.0);
        let strength = body.map_or(1.0, |b| (b.strength.max(0.0) / r).powf(self.str_exp));
        strength * skill.max(0.0).powf(self.skill_exp)
    }

    /// The defender's footing (module docs); never under a tenth.
    #[must_use]
    pub fn footing(&self, body: Option<BodyStats>, stamina: f32) -> f32 {
        let r = self.ref_attr.max(1.0);
        let agility = body.map_or(1.0, |b| (b.agility.max(0.0) / r).powf(self.agi_exp));
        let tired = self.tired.clamp(0.0, 1.0);
        (agility * (tired + (1.0 - tired) * stamina.clamp(0.0, 1.0))).max(0.1)
    }

    /// The push of `blow`, N s.
    #[must_use]
    pub fn push(&self, blow: &Blow) -> f32 {
        let p = self.base_ns * blow.mv.max(0.0) * blow.weapon.max(0.0) * self.attacker(blow.attacker, blow.skill) / self.footing(blow.defender, blow.stamina);
        if p.is_finite() { p.clamp(0.0, self.max_ns.max(0.0)) } else { 0.0 }
    }
}

#[cfg(test)]
#[allow(clippy::float_cmp)] // 0 and the clamp are exact
mod tests {
    use super::*;

    fn blow(mv: f32) -> Blow {
        Blow { mv, weapon: 1.0, skill: 1.0, attacker: None, defender: None, stamina: 1.0 }
    }

    /// Average everything: base × mv; a light stays under Delirium's hard hit (50), a heavy passes it.
    #[test]
    fn average_blows_scale_with_the_move() {
        let p = PushParams::default();
        assert!((p.push(&blow(1.0)) - 35.0).abs() < 1e-4);
        assert!(p.push(&blow(1.0)) < 50.0 && p.push(&blow(1.8)) > 50.0);
        assert_eq!(p.push(&blow(0.0)), 0.0);
    }

    /// A strong skilled attacker pushes more, an agile rested defender gives less, an exhausted one more; the clamp holds.
    #[test]
    fn abilities_and_footing_scale_the_push() {
        let p = PushParams::default();
        let avg = BodyStats { strength: 50.0, agility: 50.0 };
        let base = p.push(&Blow { attacker: Some(avg), defender: Some(avg), ..blow(1.0) });
        assert!((base - 35.0).abs() < 1e-3);
        let strong = p.push(&Blow { attacker: Some(BodyStats { strength: 100.0, ..avg }), skill: 1.44, defender: Some(avg), ..blow(1.0) });
        assert!((strong - 35.0 * 2.0 * 1.2).abs() < 1e-2, "{strong}");
        let agile = p.push(&Blow { attacker: Some(avg), defender: Some(BodyStats { agility: 100.0, ..avg }), ..blow(1.0) });
        assert!(agile < base);
        let tired = p.push(&Blow { attacker: Some(avg), defender: Some(avg), stamina: 0.0, ..blow(1.0) });
        assert!((tired - 35.0 / 0.6).abs() < 1e-2, "{tired}");
        assert_eq!(p.push(&Blow { weapon: 100.0, ..blow(3.0) }), p.max_ns);
    }

    /// An override in the store changes the push (tunables wired through `from_values`).
    #[test]
    fn an_override_changes_the_push() {
        let p = PushParams::from_values(|d| if d.name() == BASE_NS.name() { 70.0 } else { d.default_value() });
        assert!((p.push(&blow(1.0)) - 70.0).abs() < 1e-4);
    }
}
