//! Telegraph lint (combat-npc.md "Telegraph lint (C6d)"): every move a [`Tactics`] row names must
//! wind up long enough to be read before its first hit window.
//!
//! - `startup_s` is the move time from its start to its first `Hit` window: an authored hold before
//!   the hit (a slow windup phase, AN34 `phases`) counts, since move time runs through the warp.
//!   That is how delayed swings are made (decision 10).
//! - Floor: `telegraph.heavy_s` for a `Heavy` move or a row that needs the `Charged` token, else
//!   `telegraph.light_s` (`Light`, `Offhand` and the rest). Unblockable and grab rows join the heavy
//!   floor once those row flags exist (C6e).
//! - Below the floor: [`SheetWarning::TelegraphBelowFloor`] for the load log; nothing refuses
//!   (warns, never refuses). A row naming a move the sheet lacks warns too. Moves no row names
//!   (player-only) are not linted; moves without hits (guard, dodge) have no startup to read.

use std::fmt;

use sf_action::ActionClass;
use sf_tunables::{Def, Net, Source, Unit, def};

use crate::npc::Tactics;
use crate::sheet::CompiledSheet;
use crate::tokens::TokenKind;

pub const LIGHT_S: Def<f32> = def!(float "combat.npc.telegraph.light_s" = 0.25)
    .range(0.15, 0.6)
    .unit(Unit::Seconds)
    .help("Shortest readable windup of an NPC's light attack (start to first hit window)")
    .source(Source::Reference("human reaction ~250 ms to a light attack, combat roadmap decision 10"))
    .net(Net::Gameplay);
pub const HEAVY_S: Def<f32> = def!(float "combat.npc.telegraph.heavy_s" = 0.5)
    .range(0.3, 1.0)
    .unit(Unit::Seconds)
    .help("Shortest readable windup of an NPC's heavy or charged attack (start to first hit window)")
    .source(Source::Reference("human reaction ~500 ms to a heavy attack, combat roadmap decision 10"))
    .net(Net::Gameplay);

/// The lint tunables.
pub const TUNABLES: [&Def<f32>; 2] = [&LIGHT_S, &HEAVY_S];

/// The telegraph floors, s.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TelegraphFloors {
    pub light_s: f32,
    pub heavy_s: f32,
}

impl Default for TelegraphFloors {
    fn default() -> Self {
        Self::from_values(Def::default_value)
    }
}

impl TelegraphFloors {
    /// From tunable values.
    #[must_use]
    pub fn from_values(read: impl Fn(&Def<f32>) -> f32) -> Self {
        Self { light_s: read(&LIGHT_S), heavy_s: read(&HEAVY_S) }
    }
}

/// A load warning of a tactics table against its sheet (logged; the table and sheet still load).
#[derive(Clone, Debug, PartialEq)]
pub enum SheetWarning {
    /// The move's windup is shorter than its floor.
    TelegraphBelowFloor { tactics: String, mov: String, startup_s: f32, floor_s: f32 },
    /// A row or its chain names a move the sheet does not have (the picker never picks it).
    MoveMissing { tactics: String, mov: String },
}

impl fmt::Display for SheetWarning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TelegraphBelowFloor { tactics, mov, startup_s, floor_s } => {
                write!(f, "tactics {tactics}: move {mov} winds up {startup_s:.3} s before its first hit, under the {floor_s:.3} s telegraph floor")
            }
            Self::MoveMissing { tactics, mov } => write!(f, "tactics {tactics}: move {mov} is not in the sheet"),
        }
    }
}

/// Lints every move `tactics` (record `id`) names against `sheet` (module docs).
#[must_use]
pub fn telegraph(id: &str, tactics: &Tactics, sheet: &CompiledSheet, floors: &TelegraphFloors) -> Vec<SheetWarning> {
    let mut out = Vec::new();
    for row in &tactics.rows {
        for (mov, ..) in row.chain.iter().filter(|(mov, ..)| !sheet.moves.moves.contains_key(&sheet.rule_key(mov))) {
            out.push(SheetWarning::MoveMissing { tactics: id.to_owned(), mov: mov.clone() });
        }
        let Some(spec) = sheet.moves.moves.get(&sheet.rule_key(&row.mov)) else {
            out.push(SheetWarning::MoveMissing { tactics: id.to_owned(), mov: row.mov.clone() });
            continue;
        };
        let Some(first) = spec.hits.iter().map(|h| h.start).min() else { continue };
        let heavy = spec.classes.contains(ActionClass::Heavy) || row.token == Some(TokenKind::Charged);
        let min_s = if heavy { floors.heavy_s } else { floors.light_s };
        let startup_s = first.secs();
        if startup_s < min_s {
            out.push(SheetWarning::TelegraphBelowFloor { tactics: id.to_owned(), mov: row.mov.clone(), startup_s, floor_s: min_s });
        }
    }
    out
}

#[cfg(test)]
#[path = "lint_tests.rs"]
mod tests;
