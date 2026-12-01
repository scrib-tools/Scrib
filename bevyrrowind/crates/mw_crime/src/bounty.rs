//! Where Morrowind keeps bounty (crime-adapter.md "Jurisdictions (A3b)", "Bounty stats (`LW9b`)").
//!
//! - **Counters**: Modern keeps one per authority, `bounty.<id>` ([`bounty_stat_defs`], appended to the
//!   stat table after its own stats, so saves find them by key); Classic keeps vanilla's one, `bounty`.
//! - **The single value** (`bounty`): every single-value reader (`GetPCCrimeLevel`, the `PcCrimeLevel`
//!   filter, the arrest globals, `fDispCrimeMod x bounty`) reads the **current** jurisdiction's bounty. In
//!   Modern `bounty` is that mirror, kept by [`MwBountyMirror`]: a change nobody made through the mirror
//!   (a script's `Set/ModPCCrimeLevel`, the console, an old save's one bounty) is written into the current
//!   jurisdiction's counter ("writes touch the current one only"; the old save migrates to the jurisdiction
//!   at the player's position, as [`crate::to_modern`]); otherwise `bounty` follows the current counter
//!   (the player crossed into another authority, or a delivery charged the current one).
//!
//! Not a port: vanilla has one bounty (`OpenMW` `MechanicsManager`, `ca5e2576`); the split per authority is
//! the owner's (Q3, 2026-11-26).

use sf_crime::JurisdictionId;
use sf_stats::{StatDef, StatKey, StatKind};

use crate::jurisdiction::{CLASSIC_BOUNTY, MwJurisdictionRows};

/// The per-jurisdiction bounty counters of Modern (`bounty.<id>`, `0..`, hidden: the crime record, LW17,
/// lists them). Classic adds none: it keeps vanilla's `bounty`.
#[must_use]
pub fn bounty_stat_defs(rows: &MwJurisdictionRows) -> Vec<StatDef> {
    rows.defs
        .iter()
        .map(|d| StatDef {
            key: StatKey::new(&d.bounty_stat(false)),
            kind: StatKind::Counter { min: 0.0, max: f32::MAX },
            group: "character".into(),
            public: false,
            label: String::new(),
        })
        .collect()
}

/// The stat a jurisdiction's bounty lives in: `bounty` in Classic; in Modern its row's counter (`None`
/// for an id no row defines).
#[must_use]
pub fn bounty_stat_of(rows: &MwJurisdictionRows, j: &JurisdictionId, classic: bool) -> Option<StatKey> {
    if classic {
        return Some(StatKey::new(CLASSIC_BOUNTY));
    }
    rows.defs.iter().find(|d| &d.id == j).map(|d| StatKey::new(&d.bounty_stat(false)))
}

/// What one mirror step writes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MirrorStep {
    /// Into a jurisdiction's counter: the single value changed outside the mirror.
    pub fold: Option<(JurisdictionId, i32)>,
    /// Into `bounty`: the current counter's value.
    pub single: Option<i32>,
}

/// Modern's `bounty` as the current jurisdiction's bounty (module docs).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MwBountyMirror {
    /// The single value as the mirror last left it (`None`: never ran, so whatever `bounty` holds is
    /// folded: a fresh game holds 0 everywhere, an old save its one bounty).
    pub seen: Option<i32>,
}

impl MwBountyMirror {
    /// One step at the current jurisdiction `current`: `single` is `bounty` now, `of` a counter's value.
    pub fn step(&mut self, current: &JurisdictionId, single: i32, of: impl Fn(&JurisdictionId) -> i32) -> MirrorStep {
        let mut out = MirrorStep::default();
        let here = of(current);
        if self.seen == Some(single) {
            if here != single {
                out.single = Some(here);
            }
            self.seen = Some(here);
        } else {
            if here != single {
                out.fold = Some((current.clone(), single));
            }
            self.seen = Some(single);
        }
        out
    }

    /// A write the mirror makes itself (a delivery charged the current jurisdiction): not a fold next step.
    pub fn wrote(&mut self, single: i32) {
        self.seen = Some(single);
    }
}
