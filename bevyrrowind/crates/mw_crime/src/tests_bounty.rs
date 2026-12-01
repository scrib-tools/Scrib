//! `LW9b` tests (crime-adapter.md "Bounty stats (`LW9b`)"): the counters and the single-value mirror.

use std::collections::BTreeMap;

use sf_crime::JurisdictionId;
use sf_stats::{StatKey, StatKind};

use crate::{MirrorStep, MwBountyMirror, MwJurisdictionRows, bounty_stat_defs, bounty_stat_of, jurisdiction_id};

fn j(s: &str) -> JurisdictionId {
    jurisdiction_id(s)
}

#[test]
fn modern_keeps_one_counter_per_authority_classic_the_one_bounty() {
    let rows = MwJurisdictionRows::vanilla();
    let defs = bounty_stat_defs(&rows);
    assert_eq!(defs.len(), rows.defs.len());
    assert_eq!(defs[0].key, StatKey::new("bounty.imperial"));
    assert!(defs.iter().all(|d| matches!(d.kind, StatKind::Counter { min, .. } if min == 0.0)));
    assert_eq!(bounty_stat_of(&rows, &j("hlaalu"), false), Some(StatKey::new("bounty.hlaalu")));
    assert_eq!(bounty_stat_of(&rows, &j("hlaalu"), true), Some(StatKey::new("bounty")));
    assert_eq!(bounty_stat_of(&rows, &j("nowhere"), false), None);
}

/// A tiny stand-in for the sheet: counters by jurisdiction plus the single value, applying a step.
struct Sheet {
    single: i32,
    per: BTreeMap<JurisdictionId, i32>,
}

impl Sheet {
    fn step(&mut self, m: &mut MwBountyMirror, at: &str) -> MirrorStep {
        let per = self.per.clone();
        let s = m.step(&j(at), self.single, |x| per.get(x).copied().unwrap_or(0));
        if let Some((x, v)) = &s.fold {
            self.per.insert(x.clone(), *v);
        }
        if let Some(v) = s.single {
            self.single = v;
        }
        s
    }
}

#[test]
fn single_value_follows_the_current_jurisdiction_and_writes_touch_only_it() {
    let mut m = MwBountyMirror::default();
    let mut sheet = Sheet { single: 0, per: BTreeMap::from([(j("hlaalu"), 100)]) };
    // Fresh state in Sadrith Mora: nothing to fold, `bounty` already 0 = telvanni's.
    assert_eq!(sheet.step(&mut m, "telvanni"), MirrorStep::default());
    // Into Balmora: `bounty` reads Hlaalu's 100.
    assert_eq!(sheet.step(&mut m, "hlaalu"), MirrorStep { fold: None, single: Some(100) });
    assert_eq!(sheet.single, 100);
    // A script's `SetPCCrimeLevel 0` in Balmora clears Hlaalu only.
    sheet.single = 0;
    assert_eq!(sheet.step(&mut m, "hlaalu"), MirrorStep { fold: Some((j("hlaalu"), 0)), single: None });
    sheet.per.insert(j("telvanni"), 40);
    // Back in Sadrith Mora: Telvanni's 40, Hlaalu stays 0.
    assert_eq!(sheet.step(&mut m, "telvanni").single, Some(40));
    assert_eq!(sheet.per.get(&j("hlaalu")), Some(&0));
}

#[test]
fn an_old_saves_one_bounty_moves_to_the_jurisdiction_at_the_player() {
    let mut m = MwBountyMirror::default();
    let mut sheet = Sheet { single: 500, per: BTreeMap::new() };
    assert_eq!(sheet.step(&mut m, "hlaalu").fold, Some((j("hlaalu"), 500)));
    // Next step: settled, nothing more.
    assert_eq!(sheet.step(&mut m, "hlaalu"), MirrorStep::default());
}

#[test]
fn a_write_the_host_made_is_not_folded_again() {
    let mut m = MwBountyMirror::default();
    let mut sheet = Sheet { single: 0, per: BTreeMap::new() };
    sheet.step(&mut m, "hlaalu");
    // A delivery charged Hlaalu 25: the game writes the counter and the single value, telling the mirror.
    sheet.per.insert(j("hlaalu"), 25);
    sheet.single = 25;
    m.wrote(25);
    assert_eq!(sheet.step(&mut m, "hlaalu"), MirrorStep::default());
}
