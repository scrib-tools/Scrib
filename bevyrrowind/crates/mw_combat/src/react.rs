//! Reaction map (`AN35`; `docs/specs/combat-clips.md` "Reactions"): Morrowind's `Hit1-5` have no inner keys, direction
//! or strength, so a tier is the clip + a play rate + a free point (played seconds where the reaction's cancels open,
//! [`sf_combat::REACTION_FREE`]; idle, it plays out). Small plays `Hit1-4` by side, Medium and Large share `Hit5` at
//! their own rates; Knockdown and Death are the physics takeover (not here). Lengths after Veloren's stuns.
//!
//! [`cook_reactions`] writes the tunables into a sheet's reaction entries before it compiles; the slots stay the
//! sheet's own (`sources.ron` `react.*`).

use sf_combat::{SheetDef, Tier};
use sf_tunables::{Def, Lifetime, Net, Scope, Source, Unit, def};

/// Small reaction play rate (`Hit1-4`, ~1.0-1.13 s at rate 1).
pub const SMALL_RATE: Def<f32> = def!(float "mw.combat.clips.react.small.rate" = 1.6)
    .range(0.5, 3.0)
    .unit(Unit::Ratio)
    .help("Morrowind hit reactions: play rate of a small hit (Hit1-4 by side)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// Medium reaction play rate (`Hit5`).
pub const MEDIUM_RATE: Def<f32> = def!(float "mw.combat.clips.react.medium.rate" = 1.2)
    .range(0.5, 3.0)
    .unit(Unit::Ratio)
    .help("Morrowind hit reactions: play rate of a medium hit (Hit5)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// Large reaction play rate (`Hit5`, slower: the longest stagger short of a knockdown).
pub const LARGE_RATE: Def<f32> = def!(float "mw.combat.clips.react.large.rate" = 0.75)
    .range(0.5, 3.0)
    .unit(Unit::Ratio)
    .help("Morrowind hit reactions: play rate of a large hit (Hit5); it plays out, no free point")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// Small reaction free point: seconds played before walk, dodge, guard or attack cancel it.
pub const SMALL_FREE: Def<f32> = def!(float "mw.combat.clips.react.small.free_s" = 0.4)
    .range(0.1, 2.0)
    .unit(Unit::Seconds)
    .help("Morrowind hit reactions: seconds into a small hit before moving, dodging, guarding or attacking cancels it")
    .source(Source::Reference("Veloren stun 0.4 s (combat-clips.md \"Reactions\", combat-veloren.md)"))
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// Medium reaction free point.
pub const MEDIUM_FREE: Def<f32> = def!(float "mw.combat.clips.react.medium.free_s" = 0.7)
    .range(0.1, 2.0)
    .unit(Unit::Seconds)
    .help("Morrowind hit reactions: seconds into a medium hit before moving, dodging, guarding or attacking cancels it")
    .source(Source::Reference("Veloren stun 0.7 s (combat-clips.md \"Reactions\", combat-veloren.md)"))
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// Guard-hit reaction play rate (`Shield@block`, a shield sheet's `guard_hit`).
pub const BLOCK_RATE: Def<f32> = def!(float "mw.combat.clips.block.rate" = 1.5)
    .range(0.5, 3.0)
    .unit(Unit::Ratio)
    .help("Morrowind block: play rate of the guard-hit recoil (Shield block)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// Knockdown get-up (`Knockout@tail`, C2c): seconds played before a dodge rolls out of it; invulnerable until then.
pub const GET_UP_ROLL_OUT: Def<f32> = def!(float "mw.combat.clips.knockdown.roll_out_s" = 0.5)
    .range(0.0, 3.0)
    .unit(Unit::Seconds)
    .help("Morrowind knockdown: seconds into the get-up before a dodge rolls out of it (invulnerable until then)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// Knockdown get-up free point: seconds played before walk, dodge, guard or attack cancel it.
pub const GET_UP_FREE: Def<f32> = def!(float "mw.combat.clips.knockdown.free_s" = 1.0)
    .range(0.0, 3.0)
    .unit(Unit::Seconds)
    .help("Morrowind knockdown: seconds into the get-up before moving, guarding or attacking cancels it")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// A knockdown blow's push per motion value of the hit, N·s (C2c): the physics layer that takes the body (Delirium, the
/// walkers' ragdoll) gets `direction x mv x this` as its impulse. 20 puts a heavy (mv 1.5-1.8) at 30-36 N·s, twice the
/// walkers' own impact knockdown threshold (15 N·s, `mw_walkers_bevy::physics::KNOCKDOWN_IMPULSE`).
pub const KNOCKDOWN_IMPULSE_PER_MV: Def<f32> = def!(float "mw.combat.knockdown.impulse_per_mv" = 20.0)
    .range(0.0, 100.0)
    .unit(Unit::Ratio)
    .help("Combat knockdown: push per motion value of the knockdown blow handed to the physics layer (N s)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// Every reaction tunable, in [`ReactParams::from_values`] order.
pub const TUNABLES: [&Def<f32>; 8] =
    [&SMALL_RATE, &MEDIUM_RATE, &LARGE_RATE, &SMALL_FREE, &MEDIUM_FREE, &BLOCK_RATE, &GET_UP_ROLL_OUT, &GET_UP_FREE];

/// The reaction tunables' values ([`Default`]: the declared defaults).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReactParams {
    /// Play rates: small, medium, large.
    pub rates: [f32; 3],
    /// Free points (played s): small, medium (large plays out).
    pub free: [f32; 2],
    /// The guard-hit reaction's rate.
    pub block_rate: f32,
    /// A knockdown's get-up: roll-out and free point (played s).
    pub get_up: (f32, f32),
}

impl Default for ReactParams {
    fn default() -> Self {
        Self::from_values(Def::default_value)
    }
}

impl ReactParams {
    /// The params with each of [`TUNABLES`] read by `read` (live values: the tunables store).
    pub fn from_values(read: impl Fn(&Def<f32>) -> f32) -> Self {
        Self {
            rates: [read(&SMALL_RATE), read(&MEDIUM_RATE), read(&LARGE_RATE)],
            free: [read(&SMALL_FREE), read(&MEDIUM_FREE)],
            block_rate: read(&BLOCK_RATE),
            get_up: (read(&GET_UP_ROLL_OUT), read(&GET_UP_FREE)),
        }
    }

    /// Morrowind's own timing: every reaction at rate 1, free points kept (the feel gate's raw clip source).
    #[must_use]
    pub const fn raw(self) -> Self {
        Self { rates: [1.0; 3], block_rate: 1.0, ..self }
    }

    /// `(rate, free)` of tier `tier`; `None` for a tier this map doesn't time (Additive: no move; Knockdown and Death:
    /// the takeover).
    pub fn of(&self, tier: Tier) -> Option<(f32, Option<f32>)> {
        match tier {
            Tier::Small => Some((self.rates[0], Some(self.free[0]))),
            Tier::Medium => Some((self.rates[1], Some(self.free[1]))),
            Tier::Large => Some((self.rates[2], None)),
            Tier::Additive | Tier::Knockdown | Tier::Death => None,
        }
    }
}

/// Writes `p` into `def`'s reaction entries: Small / Medium / Large get their tier's rate and free point (every
/// side), the guard-hit reaction the block rate, every knockdown's get-up its roll-out and free point; the knockdown's
/// down clip, its rates and the guard break keep what the sheet authors.
pub fn cook_reactions(def: &mut SheetDef, p: &ReactParams) {
    for (&(tier, _), r) in &mut def.reactions {
        if let Some((rate, free)) = p.of(tier) {
            r.rate = rate;
            r.free = free;
        }
        if let Some(g) = &mut r.get_up {
            (g.roll_out, g.free) = (p.get_up.0, Some(p.get_up.1));
        }
    }
    if let Some(r) = &mut def.guard_hit {
        r.rate = p.block_rate;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sf_combat::{ReactionDef, Side};

    /// `AN35`: the exact (slot, rate, free tick) rows of the sword sheet per tier and side, cooked and compiled
    /// against `Hit1-5` lengths of the male set (`AN32a`: `Hit1-5` 1.0-1.13 s; here
    /// synthetic round lengths so the ticks are exact).
    #[test]
    fn sword_rows_per_tier_and_side() {
        let mut def = crate::parse_sheet(&crate::SWORD_1H).expect("sword sheet");
        cook_reactions(&mut def, &ReactParams::default());
        let row = |t, s| def.reactions.get(&(t, s)).map(|r: &ReactionDef| (r.slot.as_str(), r.rate, r.free));
        assert_eq!(row(Tier::Small, Side::Front), Some(("react.small.front", 1.6, Some(0.4))));
        assert_eq!(row(Tier::Small, Side::Left), Some(("react.small.left", 1.6, Some(0.4))));
        assert_eq!(row(Tier::Small, Side::Right), Some(("react.small.right", 1.6, Some(0.4))));
        assert_eq!(row(Tier::Small, Side::Back), Some(("react.small.back", 1.6, Some(0.4))));
        assert_eq!(row(Tier::Medium, Side::Front), Some(("react.medium.front", 1.2, Some(0.7))));
        assert_eq!(row(Tier::Large, Side::Front), Some(("react.large.front", 0.75, None)));
        // C2c: the knockdown is Morrowind's fall under physics, its get-up `Knockout@tail` timed by the tunables.
        let kd = def.reactions.get(&(Tier::Knockdown, Side::Front)).expect("knockdown");
        let up = kd.get_up.as_ref().expect("a knockdown gets up");
        assert_eq!((kd.slot.as_str(), up.slot.as_str(), up.roll_out, up.free), ("react.knockdown", "react.knockdown.get_up", 0.5, Some(1.0)));
        assert_eq!(def.reactions.len(), 7);
        assert_eq!(def.guard_break.as_ref().map(|r| (r.slot.as_str(), r.rate, r.free)), Some(("guard.sword_1h.break", 1.0, None)));
        assert!(def.guard_hit.is_none(), "a sword has no shield recoil");

        // Compiled at 1.2 s per Hit clip (60 Hz ticks): length = 1.2 / rate, the cancels open at the free tick.
        let sheet = sf_combat::compile(&def, &|_| Some(1.2)).expect("compiles");
        let ticks = |t: Tier, s: Side| {
            let key = sheet.reactions.lookup(t, s).expect("reaction");
            let spec = &sheet.moves.moves[&key];
            let slot = &sheet.slots.iter().find(|(n, _)| sf_action::SlotKey::of(n) == spec.slots[0].key).expect("slot").1;
            let free = slot.windows.iter().find_map(|w| matches!(w.kind, sf_action::WindowKind::Cancel(_)).then_some((w.start.0 / 1000, w.end.0 / 1000)));
            (spec.length.0 / 1000, free)
        };
        // 1.2 / 1.6 = 0.75 s = 45 ticks, free at 0.4 s = 24.
        assert_eq!(ticks(Tier::Small, Side::Back), (45, Some((24, 45))));
        // A side the sheet lacks falls back to Front.
        assert_eq!(ticks(Tier::Medium, Side::Left), (60, Some((42, 60))));
        // 1.2 / 0.75 = 1.6 s = 96 ticks, no free point.
        assert_eq!(ticks(Tier::Large, Side::Right), (96, None));
        // A death (no entry of its own) and a knockdown from any side go down under physics.
        let down = sheet.reactions.lookup(Tier::Death, Side::Left).expect("death");
        assert_eq!(Some(down), sheet.reactions.lookup(Tier::Knockdown, Side::Back));
        assert_eq!(sheet.rules.iter().find(|r| sf_action::RuleKey::of(&r.id) == down).map(|r| r.owner), Some(sf_action::Owner::Physics));
        let key = sheet.reactions.lookup(Tier::Small, Side::Front).expect("small");
        assert_eq!(sheet.moves.moves[&key].regen_from, sf_action::ClockTime::from_ticks(24), "regeneration opens at the free point");
        let cancel = sheet
            .slots
            .iter()
            .find(|(n, _)| n == "react.small.front")
            .map(|(_, i)| i.windows.iter().map(|w| w.kind).collect::<Vec<_>>());
        // The free classes latch (accept) and cancel from the free point (C2c fix).
        let free = sf_action::ClassSet::of(&sf_combat::REACTION_FREE);
        assert_eq!(cancel, Some(vec![sf_action::WindowKind::Accept(free), sf_action::WindowKind::Cancel(free)]));
    }

    #[test]
    fn raw_keeps_free_points_and_times_at_rate_one() {
        let p = ReactParams::default().raw();
        assert_eq!(p.of(Tier::Small), Some((1.0, Some(0.4))));
        assert_eq!(p.of(Tier::Large), Some((1.0, None)));
        assert_eq!(p.of(Tier::Knockdown), None);
        let mut def = crate::parse_sheet(&crate::SWORD_1H).expect("sword sheet");
        def.guard_hit = Some(ReactionDef::slot("Shield@block"));
        cook_reactions(&mut def, &ReactParams::default());
        assert_eq!(def.guard_hit.map(|r| r.rate), Some(1.5));
    }
}
