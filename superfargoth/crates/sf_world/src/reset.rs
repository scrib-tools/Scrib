//! Reset windows of the placement overlay's deltas (world-reactions.md "Reset and persistence
//! (IN15)", `IN15b`): how long a change of each [`ResetClass`] stays in each [`PlaceKind`] before the
//! world restores it on the cell's next load. Timings are tunables in game hours (`0` = never);
//! [`ResetRules`] is their value in game milliseconds, what `PlacementOverlay::reconcile` takes.
//!
//! Defaults are the spec table's: `OpenMW`'s corpse delays for bodies and respawns, Skyrim's 10-day cell
//! reset for broken, burnt and state changes in the wild. In settled places the table's "owner
//! tidies at the next schedule edge" needs the tidy behaviour (AI24); until then a settled change
//! resets after one day, the longest a schedule edge is away.

use sf_tunables::{AnyDef, Def, Source, Unit, def};

use crate::ResetClass;

/// Game milliseconds per game hour.
// tunables: const (a unit conversion)
const MS_PER_HOUR: f64 = 3_600_000.0;

/// What kind of place a change happened in (the spec table's columns). Owned places reset as
/// settled ones, dungeons as the wild; a pinned place (a player home, a "never reset" cell) never
/// resets.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PlaceKind {
    /// Towns, owned buildings: their people put things back.
    Settled,
    /// Wilderness and dungeons: the cell resets.
    #[default]
    Wild,
    /// Never resets.
    Pinned,
}

/// The reset window of each class in each place kind, game milliseconds (`None` = never), and
/// the per-cell cap of deltas that may reset (`IN15c1`, `PlacementOverlay::trim`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResetRules {
    settled: [Option<u64>; 8],
    wild: [Option<u64>; 8],
    /// Resettable deltas one cell keeps; the excess resets on the cell's next load.
    pub cell_cap: usize,
}

impl Default for ResetRules {
    /// The tunables' defaults.
    fn default() -> Self {
        let mut rules = Self { settled: [None; 8], wild: [None; 8], cell_cap: usize::try_from(CELL_CAP.default_value()).unwrap_or(usize::MAX) };
        for (class, settled, wild) in WINDOWS {
            rules.set_hours(*class, PlaceKind::Settled, settled.default_value());
            rules.set_hours(*class, PlaceKind::Wild, wild.default_value());
        }
        rules
    }
}

impl ResetRules {
    /// Never resets anything (no window; the cap counts only deltas with one).
    #[must_use]
    pub const fn never() -> Self {
        Self { settled: [None; 8], wild: [None; 8], cell_cap: usize::MAX }
    }

    /// The window of `class` in `place`, game milliseconds; `None` for never (a pinned class or place,
    /// a zero window).
    #[must_use]
    pub fn window(&self, class: ResetClass, place: PlaceKind) -> Option<u64> {
        let row = match place {
            PlaceKind::Settled => &self.settled,
            PlaceKind::Wild => &self.wild,
            PlaceKind::Pinned => return None,
        };
        if class == ResetClass::Pinned { None } else { row[usize::from(class.id())] }
    }

    /// Sets `class`'s window in `place` to `hours` game hours (`<= 0` or not finite = never). A
    /// pinned class or place stays never.
    pub fn set_hours(&mut self, class: ResetClass, place: PlaceKind, hours: f32) {
        let row = match place {
            PlaceKind::Settled => &mut self.settled,
            PlaceKind::Wild => &mut self.wild,
            PlaceKind::Pinned => return,
        };
        if class == ResetClass::Pinned {
            return;
        }
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // finite, positive, at most a year
        let ms = (hours.is_finite() && hours > 0.0).then(|| (f64::from(hours) * MS_PER_HOUR).round() as u64);
        row[usize::from(class.id())] = ms;
    }
}

pub const CELL_CAP: Def<u32> = def!(count "world.reset.cell_cap" = 256)
    .range(16, 4096)
    .unit(Unit::Count)
    .help("Changes that may reset one cell keeps in the save; the excess (junk first, then the oldest) resets on the cell's next load")
    .source(Source::Reference("world-reactions.md \"Reset and persistence\": per-cell cap 256 deltas"));

const fn hours(d: Def<f32>) -> Def<f32> {
    d.range(0.0, 8760.0)
}

pub const EPHEMERAL_SETTLED_H: Def<f32> = hours(def!(float "world.reset.ephemeral.settled_h" = 24.0))
    .help("Game hours before dropped or spilled junk in a town or owned place is gone on the cell's next load (0 = never)")
    .source(Source::Guess);
pub const EPHEMERAL_WILD_H: Def<f32> = hours(def!(float "world.reset.ephemeral.wild_h" = 24.0))
    .help("Game hours before dropped or spilled junk in the wild or a dungeon is gone on the cell's next load (0 = never)")
    .source(Source::Guess);
pub const BODY_SETTLED_H: Def<f32> = hours(def!(float "world.reset.body.settled_h" = 24.0))
    .help("Game hours before an unnamed body in a town or owned place is removed (guards' next shift; 0 = never)")
    .source(Source::Reference("world-reactions.md reset table: removed at the next shift, at most 24 h"));
pub const BODY_WILD_H: Def<f32> = hours(def!(float "world.reset.body.wild_h" = 72.0))
    .help("Game hours before an unnamed body in the wild or a dungeon is removed (0 = never)")
    .source(Source::Reference("OpenMW fCorpseClearDelay 72 h (world-reactions.md reset table)"));
pub const RESPAWN_SETTLED_H: Def<f32> = hours(def!(float "world.reset.respawn.settled_h" = 72.0))
    .help("Game hours before a spawn record respawns in a town or owned place (0 = never)")
    .source(Source::Reference("OpenMW fCorpseRespawnDelay 72 h (world-reactions.md reset table)"));
pub const RESPAWN_WILD_H: Def<f32> = hours(def!(float "world.reset.respawn.wild_h" = 72.0))
    .help("Game hours before a spawn record respawns in the wild or a dungeon (0 = never)")
    .source(Source::Reference("OpenMW fCorpseRespawnDelay 72 h (world-reactions.md reset table)"));
pub const BROKEN_SETTLED_H: Def<f32> = hours(def!(float "world.reset.broken.settled_h" = 24.0))
    .help("Game hours before a broken or moved object in a town or owned place is back (stands in for the owner's tidy; 0 = never)")
    .source(Source::Guess);
pub const BROKEN_WILD_H: Def<f32> = hours(def!(float "world.reset.broken.wild_h" = 240.0))
    .help("Game hours before a broken or moved object in the wild or a dungeon is back (the cell reset; 0 = never)")
    .source(Source::Reference("Skyrim iHoursToRespawnCell, 10 days (world-reactions.md reset table)"));
pub const BURNT_SETTLED_H: Def<f32> = hours(def!(float "world.reset.burnt.settled_h" = 24.0))
    .help("Game hours before a charred object in a town or owned place is replaced (stands in for the owner's tidy; 0 = never)")
    .source(Source::Guess);
pub const BURNT_WILD_H: Def<f32> = hours(def!(float "world.reset.burnt.wild_h" = 240.0))
    .help("Game hours before a charred object or burnt plant in the wild or a dungeon is back (0 = never)")
    .source(Source::Reference("Skyrim iHoursToRespawnCell, 10 days (world-reactions.md reset table)"));
pub const STATE_SETTLED_H: Def<f32> = hours(def!(float "world.reset.state.settled_h" = 24.0))
    .help("Game hours before a door, lever or light in a town or owned place is back as authored (stands in for the owner; 0 = never)")
    .source(Source::Guess);
pub const STATE_WILD_H: Def<f32> = hours(def!(float "world.reset.state.wild_h" = 240.0))
    .help("Game hours before a door, lever or light in the wild or a dungeon is back as authored (0 = never)")
    .source(Source::Reference("Skyrim iHoursToRespawnCell, 10 days (world-reactions.md reset table)"));
pub const STOCK_SETTLED_H: Def<f32> = hours(def!(float "world.reset.stock.settled_h" = 0.0))
    .help("Game hours before an owner's stock placed in the world is restocked (0 = never; the game's restock rules set it)")
    .source(Source::Reference("world-reactions.md reset table: restock window from the adapter"));
pub const STOCK_WILD_H: Def<f32> = hours(def!(float "world.reset.stock.wild_h" = 0.0))
    .help("Game hours before an owner's stock in the wild is restocked (0 = never; the game's restock rules set it)")
    .source(Source::Reference("world-reactions.md reset table: restock window from the adapter"));

/// Each resetting class with its settled and wild window (pinned has none).
pub const WINDOWS: &[(ResetClass, &Def<f32>, &Def<f32>)] = &[
    (ResetClass::Ephemeral, &EPHEMERAL_SETTLED_H, &EPHEMERAL_WILD_H),
    (ResetClass::Body, &BODY_SETTLED_H, &BODY_WILD_H),
    (ResetClass::Respawn, &RESPAWN_SETTLED_H, &RESPAWN_WILD_H),
    (ResetClass::Broken, &BROKEN_SETTLED_H, &BROKEN_WILD_H),
    (ResetClass::Burnt, &BURNT_SETTLED_H, &BURNT_WILD_H),
    (ResetClass::State, &STATE_SETTLED_H, &STATE_WILD_H),
    (ResetClass::Stock, &STOCK_SETTLED_H, &STOCK_WILD_H),
];

/// The reset tunables, for `sf_world`'s list.
pub const RESET_TUNABLES: &[&dyn AnyDef] = &[
    &CELL_CAP,
    &EPHEMERAL_SETTLED_H,
    &EPHEMERAL_WILD_H,
    &BODY_SETTLED_H,
    &BODY_WILD_H,
    &RESPAWN_SETTLED_H,
    &RESPAWN_WILD_H,
    &BROKEN_SETTLED_H,
    &BROKEN_WILD_H,
    &BURNT_SETTLED_H,
    &BURNT_WILD_H,
    &STATE_SETTLED_H,
    &STATE_WILD_H,
    &STOCK_SETTLED_H,
    &STOCK_WILD_H,
];

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: u64 = 24 * 3_600_000;

    #[test]
    fn defaults_follow_the_spec_table() {
        let r = ResetRules::default();
        assert_eq!(r.window(ResetClass::Broken, PlaceKind::Wild), Some(10 * DAY));
        assert_eq!(r.window(ResetClass::Broken, PlaceKind::Settled), Some(DAY));
        assert_eq!(r.window(ResetClass::Body, PlaceKind::Wild), Some(3 * DAY));
        assert_eq!(r.window(ResetClass::Ephemeral, PlaceKind::Settled), Some(DAY));
        assert_eq!(r.window(ResetClass::State, PlaceKind::Wild), Some(10 * DAY));
        assert_eq!(r.window(ResetClass::Stock, PlaceKind::Settled), None);
        assert_eq!(r.window(ResetClass::Pinned, PlaceKind::Wild), None);
        assert_eq!(r.window(ResetClass::Broken, PlaceKind::Pinned), None);
    }

    #[test]
    fn hours_convert_and_zero_is_never() {
        let mut r = ResetRules::never();
        r.set_hours(ResetClass::Broken, PlaceKind::Wild, 1.5);
        assert_eq!(r.window(ResetClass::Broken, PlaceKind::Wild), Some(5_400_000));
        r.set_hours(ResetClass::Broken, PlaceKind::Wild, 0.0);
        assert_eq!(r.window(ResetClass::Broken, PlaceKind::Wild), None);
        r.set_hours(ResetClass::Pinned, PlaceKind::Wild, 5.0);
        assert_eq!(r.window(ResetClass::Pinned, PlaceKind::Wild), None);
        r.set_hours(ResetClass::State, PlaceKind::Pinned, 5.0);
        assert_eq!(r.window(ResetClass::State, PlaceKind::Pinned), None);
    }

    #[test]
    fn every_resetting_class_has_both_windows() {
        let classes: Vec<ResetClass> = WINDOWS.iter().map(|w| w.0).collect();
        let expected: Vec<ResetClass> = ResetClass::ALL.into_iter().filter(|c| *c != ResetClass::Pinned).collect();
        assert_eq!(classes, expected);
        assert_eq!(RESET_TUNABLES.len(), 2 * WINDOWS.len() + 1);
        assert_eq!(ResetRules::default().cell_cap, 256);
    }
}
