//! The crime game settings (crime-adapter.md "GMSTs read"): the ladder, the arrest dialogue
//! globals, the offence bounties, jail days, the witness radius and disposition per bounty. Each is
//! read from the records; a missing one falls back to its Morrowind.esm value (checked against the
//! install by the `needs Morrowind.esm` test). Offence disposition and fight rows come with `A2`.

use sf_records::{RecordDb, RecordId};
use tes3::esp::{GameSetting, GameSettingValue};

/// A float game setting, or `fallback` when missing or not a number.
#[must_use]
#[allow(clippy::cast_precision_loss)] // GMST integers are small
pub fn gmst_float(db: &RecordDb, id: &str, fallback: f32) -> f32 {
    match db.get::<GameSetting>(&RecordId::new(id)).map(|g| &g.value) {
        Some(GameSettingValue::Float(v)) => *v,
        Some(GameSettingValue::Integer(v)) => *v as f32,
        _ => fallback,
    }
}

/// An integer game setting, or `fallback` when missing or not a number (a float one truncates, as
/// `ESM::Variant::getInteger` does).
#[must_use]
#[allow(clippy::cast_possible_truncation)]
pub fn gmst_int(db: &RecordDb, id: &str, fallback: i32) -> i32 {
    match db.get::<GameSetting>(&RecordId::new(id)).map(|g| &g.value) {
        Some(GameSettingValue::Integer(v)) => *v,
        Some(GameSettingValue::Float(v)) => *v as i32,
        _ => fallback,
    }
}

/// The crime GMSTs, field per setting (names as in the esm).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MwCrimeGmst {
    /// `iCrimeThreshold`: guards act from this bounty.
    pub crime_threshold: i32,
    /// `iCrimeThresholdMultiplier`: x the threshold, guards attack.
    pub crime_threshold_multiplier: i32,
    /// `fCrimeGoldDiscountMult`: `CrimeGoldDiscount`.
    pub crime_gold_discount_mult: f32,
    /// `fCrimeGoldTurnInMult`: `CrimeGoldTurnIn`.
    pub crime_gold_turn_in_mult: f32,
    /// `iCrimeKilling`.
    pub crime_killing: i32,
    /// `iCrimeAttack`.
    pub crime_attack: i32,
    /// `iCrimePickPocket`.
    pub crime_pickpocket: i32,
    /// `iCrimeTresspass` (sic).
    pub crime_trespass: i32,
    /// `fCrimeStealing`: bounty per gold of value.
    pub crime_stealing: f32,
    /// `iDaysinPrisonMod`: bounty per jail day.
    pub days_in_prison_mod: i32,
    /// `fAlarmRadius`, game units.
    pub alarm_radius: f32,
    /// `fDispCrimeMod`: disposition per bounty.
    pub disp_crime_mod: f32,
    /// `iDispTresspass` (read as a float, MM 1241): trespass and bed disposition.
    pub disp_trespass: f32,
    /// `fDispPickPocketMod`.
    pub disp_pickpocket: f32,
    /// `iDispAttackMod`: assault, witnesses.
    pub disp_attack_witness: f32,
    /// `fDispAttacking`: assault, the victim.
    pub disp_attack_victim: f32,
    /// `iDispKilling`.
    pub disp_killing: f32,
    /// `fDispStealing`: per gold of value.
    pub disp_stealing: f32,
    /// `iFightTrespass`.
    pub fight_trespass: i32,
    /// `iFightPickpocket` (the victim's is x 4, MM 1291-1294).
    pub fight_pickpocket: i32,
    /// `iFightAttacking`: assault, witnesses.
    pub fight_attack_witness: i32,
    /// `iFightAttack`: assault, the victim.
    pub fight_attack_victim: i32,
    /// `iFightKilling`.
    pub fight_killing: i32,
    /// `fFightStealing`, read through `getInteger()` (truncated, MM 1307): per gold of value.
    pub fight_stealing: i32,
    /// `fFightDispMult`: fight per point of disposition below 50 (`combat.cpp` 567-574).
    pub fight_disp_mult: f32,
    /// `iFightDistanceBase` (`combat.cpp` 576-591).
    pub fight_distance_base: i32,
    /// `fFightDistanceMultiplier`: fight lost per game unit of distance.
    pub fight_distance_mult: f32,
    /// `fPickLockMult`: the pick term per lock level (`security.cpp` 45-53, A5).
    pub pick_lock_mult: f32,
    /// `fTrapCostMult`: the probe term per trap spell point (`security.cpp` 95-102, A5).
    pub trap_cost_mult: f32,
    /// `fFatigueBase` and `fFatigueMult`: the fatigue term (`creaturestats.cpp` 39-54, A5).
    pub fatigue_base: f32,
    pub fatigue_mult: f32,
}

impl Default for MwCrimeGmst {
    /// The Morrowind.esm values (read from the install by `gmst_fallbacks_match_the_install`,
    /// 2026-11-29).
    fn default() -> Self {
        Self {
            crime_threshold: 1000,          // tunables: const (vanilla GMST fallback; the game reads its records)
            crime_threshold_multiplier: 10, // tunables: const (vanilla GMST fallback; the game reads its records)
            crime_gold_discount_mult: 0.5,  // tunables: const (vanilla GMST fallback; the game reads its records)
            crime_gold_turn_in_mult: 0.9,   // tunables: const (vanilla GMST fallback; the game reads its records)
            crime_killing: 1000,            // tunables: const (vanilla GMST fallback; the game reads its records)
            crime_attack: 40,               // tunables: const (vanilla GMST fallback; the game reads its records)
            crime_pickpocket: 25,           // tunables: const (vanilla GMST fallback; the game reads its records)
            crime_trespass: 5,              // tunables: const (vanilla GMST fallback; the game reads its records)
            crime_stealing: 1.0,            // tunables: const (vanilla GMST fallback; the game reads its records)
            days_in_prison_mod: 100,        // tunables: const (vanilla GMST fallback; the game reads its records)
            alarm_radius: 2000.0,           // tunables: const (vanilla GMST fallback; the game reads its records)
            disp_crime_mod: 0.0,            // tunables: const (vanilla GMST fallback; the game reads its records)
            disp_trespass: -20.0,           // tunables: const (vanilla GMST fallback; the game reads its records)
            disp_pickpocket: -25.0,         // tunables: const (vanilla GMST fallback; the game reads its records)
            disp_attack_witness: -50.0,     // tunables: const (vanilla GMST fallback; the game reads its records)
            disp_attack_victim: -10.0,      // tunables: const (vanilla GMST fallback; the game reads its records)
            disp_killing: -50.0,            // tunables: const (vanilla GMST fallback; the game reads its records)
            disp_stealing: -0.5,            // tunables: const (vanilla GMST fallback; the game reads its records)
            fight_trespass: 25,             // tunables: const (vanilla GMST fallback; the game reads its records)
            fight_pickpocket: 25,           // tunables: const (vanilla GMST fallback; the game reads its records)
            fight_attack_witness: 50,       // tunables: const (vanilla GMST fallback; the game reads its records)
            fight_attack_victim: 100,       // tunables: const (vanilla GMST fallback; the game reads its records)
            fight_killing: 50,              // tunables: const (vanilla GMST fallback; the game reads its records)
            fight_stealing: 50,             // tunables: const (vanilla GMST fallback; the game reads its records)
            fight_disp_mult: 0.2,           // tunables: const (vanilla GMST fallback; the game reads its records)
            fight_distance_base: 20,        // tunables: const (vanilla GMST fallback; the game reads its records)
            fight_distance_mult: 0.005,     // tunables: const (vanilla GMST fallback; the game reads its records)
            pick_lock_mult: -1.0,           // tunables: const (vanilla GMST fallback; the game reads its records)
            trap_cost_mult: 0.0,            // tunables: const (vanilla GMST fallback; the game reads its records)
            fatigue_base: 1.25,             // tunables: const (vanilla GMST fallback; the game reads its records)
            fatigue_mult: 0.5,              // tunables: const (vanilla GMST fallback; the game reads its records)
        }
    }
}

impl MwCrimeGmst {
    /// Reads the settings, each missing one at its vanilla value.
    #[must_use]
    pub fn from_db(db: &RecordDb) -> Self {
        let d = Self::default();
        Self {
            crime_threshold: gmst_int(db, "iCrimeThreshold", d.crime_threshold),
            crime_threshold_multiplier: gmst_int(db, "iCrimeThresholdMultiplier", d.crime_threshold_multiplier),
            crime_gold_discount_mult: gmst_float(db, "fCrimeGoldDiscountMult", d.crime_gold_discount_mult),
            crime_gold_turn_in_mult: gmst_float(db, "fCrimeGoldTurnInMult", d.crime_gold_turn_in_mult),
            crime_killing: gmst_int(db, "iCrimeKilling", d.crime_killing),
            crime_attack: gmst_int(db, "iCrimeAttack", d.crime_attack),
            crime_pickpocket: gmst_int(db, "iCrimePickPocket", d.crime_pickpocket),
            crime_trespass: gmst_int(db, "iCrimeTresspass", d.crime_trespass),
            crime_stealing: gmst_float(db, "fCrimeStealing", d.crime_stealing),
            days_in_prison_mod: gmst_int(db, "iDaysinPrisonMod", d.days_in_prison_mod),
            alarm_radius: gmst_float(db, "fAlarmRadius", d.alarm_radius),
            disp_crime_mod: gmst_float(db, "fDispCrimeMod", d.disp_crime_mod),
            disp_trespass: gmst_float(db, "iDispTresspass", d.disp_trespass),
            disp_pickpocket: gmst_float(db, "fDispPickPocketMod", d.disp_pickpocket),
            disp_attack_witness: gmst_float(db, "iDispAttackMod", d.disp_attack_witness),
            disp_attack_victim: gmst_float(db, "fDispAttacking", d.disp_attack_victim),
            disp_killing: gmst_float(db, "iDispKilling", d.disp_killing),
            disp_stealing: gmst_float(db, "fDispStealing", d.disp_stealing),
            fight_trespass: gmst_int(db, "iFightTrespass", d.fight_trespass),
            fight_pickpocket: gmst_int(db, "iFightPickpocket", d.fight_pickpocket),
            fight_attack_witness: gmst_int(db, "iFightAttacking", d.fight_attack_witness),
            fight_attack_victim: gmst_int(db, "iFightAttack", d.fight_attack_victim),
            fight_killing: gmst_int(db, "iFightKilling", d.fight_killing),
            fight_stealing: gmst_int(db, "fFightStealing", d.fight_stealing),
            fight_disp_mult: gmst_float(db, "fFightDispMult", d.fight_disp_mult),
            fight_distance_base: gmst_int(db, "iFightDistanceBase", d.fight_distance_base),
            fight_distance_mult: gmst_float(db, "fFightDistanceMultiplier", d.fight_distance_mult),
            pick_lock_mult: gmst_float(db, "fPickLockMult", d.pick_lock_mult),
            trap_cost_mult: gmst_float(db, "fTrapCostMult", d.trap_cost_mult),
            fatigue_base: gmst_float(db, "fFatigueBase", d.fatigue_base),
            fatigue_mult: gmst_float(db, "fFatigueMult", d.fatigue_mult),
        }
    }

    /// The bounty from which guards attack (`iCrimeThreshold x iCrimeThresholdMultiplier`).
    #[must_use]
    pub fn attack_threshold(&self) -> i32 {
        self.crime_threshold.saturating_mul(self.crime_threshold_multiplier)
    }
}
