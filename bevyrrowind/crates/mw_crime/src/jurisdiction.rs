//! Jurisdictions (crime-adapter.md "Jurisdictions (A3b)"): whose law holds in each cell, who enforces it, and
//! which jurisdiction a single-value script or dialogue line reads.
//!
//! - Records `mw.crime.jurisdiction.<id>` ([`MwJurisdictionDef`]); Modern keeps one bounty per authority
//!   (`bounty.<id>`), Classic vanilla's one (`bounty`) and [`MwJurisdictionMap::at`] is always the default.
//! - [`MwJurisdictionMap::build`] resolves every cell once at content load ([`MwCellRow`] in, a lookup out).
//!   The key is the **settlement** (an exterior's name, an interior's before its first comma), never `REGN`.
//!   [`MwJurisdictionMap::at`], first hit wins: a cell row; the settlement's row, else the authority most of
//!   its guards enforce (`of_law` NPC and faction rows over the guards placed in its cells); an interior
//!   still open follows its doors (through interiors) to the exterior they lead to; an exterior with no
//!   settlement takes its region row; else the default (`imperial`).
//! - [`MwJurisdictionMap::of_law`] (class `guard`): an NPC row, a faction row, else its post's `at`.
//! - [`current_jurisdiction`]: the open arrest's, the law actor's in dialogue, else the player's.
//! - [`MwCrimeScriptScope`]: which bounties a pardoning script or info clears; [`to_modern`] and
//!   [`to_classic`]: the save and preset migration.
//!
//! Not a port: vanilla Morrowind has one bounty (`OpenMW` `MechanicsManager`, `ca5e2576`); the split per
//! authority is the owner's (Q3, 2026-11-26).

use std::collections::{BTreeMap, HashMap, VecDeque};

use sf_crime::{BountyCause, CrimeId, CrimeLedger, JurisdictionId, JurisdictionRules, LawActorView, PlaceView};
use sf_ids::ActorKey;
use sf_records::{RecordDb, RecordId, SourceId};
use sf_world::PlacementId;
use tes3::esp::{Cell, Npc};

use crate::refs::clean;

/// Record id prefix of a jurisdiction (`mw.crime.jurisdiction.<id>`).
pub const JURISDICTION_PREFIX: &str = "mw.crime.jurisdiction.";
/// The default jurisdiction's short id: Vvardenfell is an Imperial district.
pub const DEFAULT_JURISDICTION: &str = "imperial";
/// The class whose members enforce a law (as `A2`).
pub const GUARD_CLASS: &str = "guard";
/// The ref id of the markers a jail sends the player to.
pub const PRISON_MARKER: &str = "prisonmarker";
/// Vanilla's one bounty stat (Classic).
pub const CLASSIC_BOUNTY: &str = "bounty";

/// A jurisdiction's id from its short id.
#[must_use]
pub fn jurisdiction_id(short: &str) -> JurisdictionId {
    JurisdictionId(RecordId::new(&format!("{JURISDICTION_PREFIX}{short}")))
}

/// A jurisdiction record: id, HUD name and bounty stat.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MwJurisdictionDef {
    pub id: JurisdictionId,
    /// The authority as the HUD and the stats screen name it.
    pub name: String,
}

impl MwJurisdictionDef {
    /// The short id (`imperial`).
    #[must_use]
    pub fn short(&self) -> &str {
        self.id.0.as_str().strip_prefix(JURISDICTION_PREFIX).unwrap_or(self.id.0.as_str())
    }

    /// The bounty stat: `bounty.<id>` in Modern, `bounty` in Classic.
    #[must_use]
    pub fn bounty_stat(&self, classic: bool) -> String {
        if classic { CLASSIC_BOUNTY.to_owned() } else { format!("{CLASSIC_BOUNTY}.{}", self.short()) }
    }
}

/// A cell row's key.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum MwCellKey {
    /// An interior by its clean name.
    Interior(String),
    /// An exterior grid square.
    Exterior(i32, i32),
}

/// Which bounties a pardoning script or dialogue info clears ([`MwCrimeScriptScope`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MwScriptScope {
    /// The current jurisdiction only (the default).
    Current,
    /// Every jurisdiction.
    All,
    /// One named jurisdiction.
    Jurisdiction(JurisdictionId),
}

/// Script or info id (clean) -> scope. Empty in vanilla: the A3b esm check found no full pardon.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MwCrimeScriptScope(pub BTreeMap<String, MwScriptScope>);

impl MwCrimeScriptScope {
    /// The scope of a script or info id: its row, else [`MwScriptScope::Current`].
    #[must_use]
    pub fn of(&self, id: &str) -> MwScriptScope {
        self.0.get(&clean(id)).cloned().unwrap_or(MwScriptScope::Current)
    }

    /// The jurisdictions a write from `id` touches: Classic keeps one bounty, so always the current one.
    #[must_use]
    pub fn targets(&self, id: &str, current: &JurisdictionId, all: &[MwJurisdictionDef], classic: bool) -> Vec<JurisdictionId> {
        match self.of(id) {
            _ if classic => vec![current.clone()],
            MwScriptScope::Current => vec![current.clone()],
            MwScriptScope::All => all.iter().map(|d| d.id.clone()).collect(),
            MwScriptScope::Jurisdiction(j) => vec![j],
        }
    }
}

/// The rows a game (and every mod) adds; [`MwJurisdictionRows::vanilla`] is Morrowind's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MwJurisdictionRows {
    /// In order: the guard-majority tie-break and the stats screen's order.
    pub defs: Vec<MwJurisdictionDef>,
    pub default: JurisdictionId,
    /// Enclaves: a cell inside another authority's town.
    pub cells: BTreeMap<MwCellKey, JurisdictionId>,
    /// Clean settlement name.
    pub settlements: BTreeMap<String, JurisdictionId>,
    /// Clean region id.
    pub regions: BTreeMap<String, JurisdictionId>,
    /// Clean faction id: its guards enforce this law.
    pub factions: BTreeMap<String, JurisdictionId>,
    /// Clean NPC id: this guard enforces this law.
    pub npcs: BTreeMap<String, JurisdictionId>,
}

impl MwJurisdictionRows {
    /// Morrowind, Tribunal and Bloodmoon (crime-adapter.md table, checked by the A3b esm test).
    #[must_use]
    pub fn vanilla() -> Self {
        let defs = [
            ("imperial", "Imperial Legion"),
            ("hlaalu", "House Hlaalu"),
            ("redoran", "House Redoran"),
            ("telvanni", "House Telvanni"),
            ("temple", "Tribunal Temple"),
            ("mournhold", "Royal Guard of Mournhold"),
            ("solstheim", "Solstheim"),
        ]
        .map(|(id, name)| MwJurisdictionDef { id: jurisdiction_id(id), name: name.to_owned() })
        .to_vec();
        let rows = |pairs: &[(&str, &str)]| -> BTreeMap<String, JurisdictionId> {
            pairs.iter().map(|(k, j)| (clean(k), jurisdiction_id(j))).collect()
        };
        Self {
            defs,
            default: jurisdiction_id(DEFAULT_JURISDICTION),
            cells: BTreeMap::new(),
            settlements: rows(VANILLA_SETTLEMENTS),
            regions: rows(&[("Felsaad Coast Region", "solstheim"), ("Hirstaang Forest Region", "solstheim"),
                ("Isinfier Plains Region", "solstheim"), ("Moesring Mountains Region", "solstheim"),
                ("Brodir Grove Region", "solstheim"), ("Thirsk Region", "solstheim")]),
            factions: rows(&[("Hlaalu", "hlaalu"), ("Redoran", "redoran"), ("Telvanni", "telvanni"),
                ("Imperial Legion", "imperial")]),
            npcs: BTreeMap::new(),
        }
    }
}

/// Settlements whose guards don't name their law by faction (Ordinators, the Royal Guard, the East Empire
/// Company) or that need a row anyway.
const VANILLA_SETTLEMENTS: &[(&str, &str)] = &[
    ("Seyda Neen", "imperial"),
    ("Pelagiad", "imperial"),
    ("Ebonheart", "imperial"),
    ("Caldera", "imperial"),
    ("Vivec", "temple"),
    ("Ghostgate", "temple"),
    ("Mournhold", "mournhold"),
    ("Old Mournhold", "mournhold"),
    ("Fort Frostmoth", "solstheim"),
    ("Raven Rock", "solstheim"),
    ("Solstheim", "solstheim"),
    ("Tel Branora", "telvanni"),
];

/// One merged cell as [`MwJurisdictionMap::build`] reads it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MwCellRow {
    /// Interior name (raw) or `None` for an exterior.
    pub interior: Option<String>,
    /// An exterior's grid square (ignored for an interior).
    pub grid: (i32, i32),
    /// An exterior's name (may be empty).
    pub name: String,
    pub region: Option<String>,
    /// Guards placed here: (NPC id, faction).
    pub guards: Vec<(String, String)>,
    /// Door destinations: `Some(name)` an interior, `None` the exterior at `(grid)`.
    pub doors: Vec<MwDoor>,
    /// Prison markers placed here.
    pub prison_markers: Vec<MwPrisonMarker>,
}

/// A `prisonmarker`: where the jailed player waits and is released (`teleportToClosestMarker` moves to the
/// marker itself), and the prison its door destination names, whose `stolen_goods` holds the evidence
/// (`World::confiscateStolenItems`, `worldimp.cpp` 3515-3537).
#[derive(Clone, Debug, PartialEq)]
pub struct MwPrisonMarker {
    pub place: PlaceView,
    /// The destination interior (clean); `None` = not linked (`OpenMW` warns and confiscates nothing).
    pub prison: Option<String>,
}

/// Where a door leads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MwDoor {
    Interior(String),
    Exterior(i32, i32),
}

/// How a cell was resolved (the esm test's table).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum MwResolvedBy {
    CellRow,
    SettlementRow,
    Guards,
    Doors,
    RegionRow,
    Default,
}

/// Every cell's jurisdiction, resolved once at content load.
#[derive(Clone, Debug, PartialEq)]
pub struct MwJurisdictionMap {
    pub rows: MwJurisdictionRows,
    /// One bounty (vanilla): `at` and `of_law` are always the default.
    pub classic: bool,
    pub cells: HashMap<MwCellKey, (JurisdictionId, MwResolvedBy)>,
    /// Settlement (clean) -> its jurisdiction and how (the esm test's table).
    pub settlements: BTreeMap<String, (JurisdictionId, MwResolvedBy)>,
    /// A guard's NPC row, by its first placement.
    pub npc_law: HashMap<ActorKey, JurisdictionId>,
    /// Prison markers by the jurisdiction of their cell, in load order.
    pub prison_markers: Vec<(JurisdictionId, MwPrisonMarker)>,
}

/// A name's settlement: before the first comma, clean.
#[must_use]
pub fn settlement_of(name: &str) -> String {
    clean(name.split(',').next().unwrap_or(""))
}

fn key_of(row: &MwCellRow) -> MwCellKey {
    match &row.interior {
        Some(n) => MwCellKey::Interior(clean(n)),
        None => MwCellKey::Exterior(row.grid.0, row.grid.1),
    }
}

fn name_of(row: &MwCellRow) -> &str {
    row.interior.as_deref().unwrap_or(&row.name)
}

impl MwJurisdictionMap {
    /// Resolves every cell (module docs). `npc_placement` maps a clean NPC id to its first placement (the
    /// NPC rows' keys).
    #[must_use]
    pub fn build(
        rows: MwJurisdictionRows,
        cells: &[MwCellRow],
        classic: bool,
        npc_placement: impl Fn(&str) -> Option<PlacementId>,
    ) -> Self {
        let guard_law = |npc: &str, faction: &str| -> Option<JurisdictionId> {
            rows.npcs.get(&clean(npc)).or_else(|| rows.factions.get(&clean(faction))).cloned()
        };
        // Step 2: settlement rows, else the guard majority over the settlement's cells.
        let mut votes: BTreeMap<String, HashMap<JurisdictionId, usize>> = BTreeMap::new();
        for c in cells {
            let s = settlement_of(name_of(c));
            if s.is_empty() {
                continue;
            }
            for (npc, faction) in &c.guards {
                if let Some(j) = guard_law(npc, faction) {
                    *votes.entry(s.clone()).or_default().entry(j).or_default() += 1;
                }
            }
        }
        let rank = |j: &JurisdictionId| rows.defs.iter().position(|d| &d.id == j).unwrap_or(usize::MAX);
        let mut settlements: BTreeMap<String, (JurisdictionId, MwResolvedBy)> =
            rows.settlements.iter().map(|(s, j)| (s.clone(), (j.clone(), MwResolvedBy::SettlementRow))).collect();
        for (s, v) in votes {
            settlements.entry(s).or_insert_with(|| {
                let best = v.into_iter().max_by(|a, b| a.1.cmp(&b.1).then(rank(&b.0).cmp(&rank(&a.0))));
                (best.map_or_else(|| rows.default.clone(), |b| b.0), MwResolvedBy::Guards)
            });
        }
        let direct = |c: &MwCellRow| -> Option<(JurisdictionId, MwResolvedBy)> {
            if let Some(j) = rows.cells.get(&key_of(c)) {
                return Some((j.clone(), MwResolvedBy::CellRow));
            }
            settlements.get(&settlement_of(name_of(c))).cloned()
        };
        let mut resolved: HashMap<MwCellKey, (JurisdictionId, MwResolvedBy)> = HashMap::new();
        for c in cells.iter().filter(|c| c.interior.is_none()) {
            let r = direct(c)
                .or_else(|| {
                    let region = c.region.as_deref().map(clean)?;
                    rows.regions.get(&region).map(|j| (j.clone(), MwResolvedBy::RegionRow))
                })
                .unwrap_or_else(|| (rows.default.clone(), MwResolvedBy::Default));
            resolved.insert(key_of(c), r);
        }
        // Step 3: interiors still open follow their doors, breadth first, to the first exterior.
        let by_key: HashMap<MwCellKey, &MwCellRow> = cells.iter().map(|c| (key_of(c), c)).collect();
        for c in cells.iter().filter(|c| c.interior.is_some()) {
            let r = direct(c).unwrap_or_else(|| {
                exit_of(c, &by_key, &resolved, &rows, &direct)
                    .map_or_else(|| (rows.default.clone(), MwResolvedBy::Default), |j| (j, MwResolvedBy::Doors))
            });
            resolved.insert(key_of(c), r);
        }
        let prison_markers = cells
            .iter()
            .flat_map(|c| {
                let j = resolved.get(&key_of(c)).map_or_else(|| rows.default.clone(), |r| r.0.clone());
                c.prison_markers.iter().map(move |m| (j.clone(), m.clone()))
            })
            .collect();
        let npc_law = rows
            .npcs
            .iter()
            .filter_map(|(npc, j)| npc_placement(npc).map(|p| (ActorKey(p.0), j.clone())))
            .collect();
        Self { rows, classic, cells: resolved, settlements, npc_law, prison_markers }
    }

    /// The map of every merged cell of `db` (refs in `(source, refr_index)` order, as `RefLaw`).
    #[must_use]
    pub fn from_records(db: &RecordDb, rows: MwJurisdictionRows, classic: bool) -> Self {
        let mut first: BTreeMap<String, ((u32, u32), PlacementId)> = BTreeMap::new();
        let mut cells = Vec::new();
        for (_, cell) in db.iter::<Cell>() {
            let mut row = MwCellRow {
                interior: cell.is_interior().then(|| cell.name.clone()),
                grid: cell.data.grid,
                name: cell.name.clone(),
                region: cell.region.clone(),
                ..MwCellRow::default()
            };
            let ws = mw_world::ids::worldspace_of(cell);
            for (&(source, refr_index), r) in &cell.references {
                let base = clean(&r.id);
                if let Some(npc) = db.get::<Npc>(&RecordId::new(&base)) {
                    let p = mw_world::ids::placement_id(&db.source(SourceId(source)).name, refr_index);
                    let e = first.entry(base.clone()).or_insert(((source, refr_index), p));
                    if (source, refr_index) < e.0 {
                        *e = ((source, refr_index), p);
                    }
                    if clean(&npc.class) == GUARD_CLASS {
                        row.guards.push((base.clone(), npc.faction.clone()));
                    }
                }
                if let Some(d) = &r.destination {
                    let to = clean(&d.cell);
                    row.doors.push(if to.is_empty() {
                        let (x, y) = mw_world::convert::grid_of(d.translation);
                        MwDoor::Exterior(x, y)
                    } else {
                        MwDoor::Interior(to)
                    });
                }
                if base == PRISON_MARKER {
                    row.prison_markers.push(MwPrisonMarker {
                        place: PlaceView { worldspace: Some(ws.clone()), pos: mw_world::convert::world_pos(r.translation) },
                        prison: r.destination.as_ref().map(|d| clean(&d.cell)).filter(|c| !c.is_empty()),
                    });
                }
            }
            cells.push(row);
        }
        Self::build(rows, &cells, classic, |npc| first.get(npc).map(|f| f.1))
    }

    /// A cell's jurisdiction and how it was resolved; `None` = no such cell (the default holds).
    #[must_use]
    pub fn cell(&self, key: &MwCellKey) -> Option<&(JurisdictionId, MwResolvedBy)> {
        self.cells.get(key)
    }

    /// The jail a jurisdiction sends to: the closest prison marker in `from`'s worldspace among those whose
    /// cell resolves to `j`, else the first of those; with none, the same over every marker (the Legion
    /// holds the Houses' prisoners).
    #[must_use]
    pub fn jail_for(&self, j: &JurisdictionId, from: &PlaceView) -> Option<&MwPrisonMarker> {
        let pick = |own: bool| -> Option<&MwPrisonMarker> {
            let mut cands = self.prison_markers.iter().filter(|(mj, _)| !own || mj == j).map(|(_, p)| p).peekable();
            let first = *cands.peek()?;
            let near = cands
                .filter(|m| m.place.worldspace == from.worldspace)
                .min_by(|a, b| dist2(from, &a.place).total_cmp(&dist2(from, &b.place)));
            Some(near.unwrap_or(first))
        };
        pick(true).or_else(|| pick(false))
    }
}

fn dist2(a: &PlaceView, b: &PlaceView) -> f64 {
    a.pos.delta(b.pos).length_squared()
}

/// Breadth first over doors to the first exterior (its jurisdiction, the default for a grid with no cell)
/// or interior that resolves on its own.
fn exit_of(
    start: &MwCellRow,
    by_key: &HashMap<MwCellKey, &MwCellRow>,
    exteriors: &HashMap<MwCellKey, (JurisdictionId, MwResolvedBy)>,
    rows: &MwJurisdictionRows,
    direct: &dyn Fn(&MwCellRow) -> Option<(JurisdictionId, MwResolvedBy)>,
) -> Option<JurisdictionId> {
    let mut seen = vec![key_of(start)];
    let mut queue = VecDeque::from([start]);
    while let Some(c) = queue.pop_front() {
        if c.interior.is_some() && !std::ptr::eq(c, start) && let Some(r) = direct(c) {
            return Some(r.0);
        }
        for d in &c.doors {
            let key = match d {
                MwDoor::Exterior(x, y) => {
                    let k = MwCellKey::Exterior(*x, *y);
                    return Some(exteriors.get(&k).map_or_else(|| rows.default.clone(), |r| r.0.clone()));
                }
                MwDoor::Interior(n) => MwCellKey::Interior(n.clone()),
            };
            if seen.contains(&key) {
                continue;
            }
            seen.push(key.clone());
            if let Some(next) = by_key.get(&key) {
                queue.push_back(next);
            }
        }
    }
    None
}

/// The exterior cell `pos` lies in.
#[must_use]
pub fn exterior_grid(pos: sf_coords::WorldPos) -> (i32, i32) {
    let e = pos.to_f64() / mw_world::convert::UNIT_METERS_F64;
    mw_world::convert::grid_of(mw_coords(e.x, -e.z))
}

impl JurisdictionRules for MwJurisdictionMap {
    fn at(&self, p: &PlaceView) -> JurisdictionId {
        if self.classic {
            return self.rows.default.clone();
        }
        let Some(ws) = &p.worldspace else { return self.rows.default.clone() };
        let key = if *ws == mw_world::ids::exterior() {
            let (x, y) = exterior_grid(p.pos);
            MwCellKey::Exterior(x, y)
        } else {
            MwCellKey::Interior(clean(ws.as_str()))
        };
        self.cells.get(&key).map_or_else(|| self.rows.default.clone(), |r| r.0.clone())
    }

    fn of_law(&self, a: &LawActorView) -> Option<JurisdictionId> {
        if a.class.as_ref().is_none_or(|c| clean(c.as_str()) != GUARD_CLASS) {
            return None;
        }
        if self.classic {
            return Some(self.rows.default.clone());
        }
        if let Some(j) = self.npc_law.get(&a.actor) {
            return Some(j.clone());
        }
        if let Some(j) = a.groups.iter().find_map(|g| self.rows.factions.get(&clean(g.as_str()))) {
            return Some(j.clone());
        }
        Some(self.at(&a.post))
    }
}

#[allow(clippy::cast_possible_truncation)]
fn mw_coords(x: f64, y: f64) -> [f32; 3] {
    [x as f32, y as f32, 0.0]
}

/// The jurisdiction a single-value script or dialogue line reads: the open arrest's, else the law actor's
/// in dialogue, else the player's current one (travel resolves on arrival).
#[must_use]
pub fn current_jurisdiction(
    arrest: Option<&JurisdictionId>,
    dialogue_law: Option<&JurisdictionId>,
    player: &JurisdictionId,
) -> JurisdictionId {
    arrest.or(dialogue_law).unwrap_or(player).clone()
}

/// An old save's one bounty (or a Classic to Modern switch): bounty and ledger move whole to the
/// jurisdiction at the player's position.
#[must_use]
pub fn to_modern(bounty: i32, ledger: CrimeLedger, at_player: JurisdictionId) -> BTreeMap<JurisdictionId, (i32, CrimeLedger)> {
    BTreeMap::from([(at_player, (bounty, ledger))])
}

/// A Modern to Classic switch: every bounty sums into the one, every cause kept in tick order. Crime ids are
/// per jurisdiction and cannot merge, so the one ledger starts past all of them with everything before the
/// switch closed (`paid_through`): reports still walking for an old jurisdiction no longer charge, and sums
/// held for an unidentified player are dropped (as a pardon drops them).
#[must_use]
pub fn to_classic(per: BTreeMap<JurisdictionId, (i32, CrimeLedger)>) -> (i32, CrimeLedger) {
    let mut bounty = 0i32;
    let mut causes: Vec<BountyCause> = Vec::new();
    let mut last = 0u64;
    let mut offset = 0u64;
    for (b, l) in per.into_values() {
        bounty = bounty.saturating_add(b);
        let used = l.next_id.0.saturating_sub(1);
        causes.extend(l.causes.into_iter().map(|mut c| {
            c.crime = CrimeId(c.crime.0 + offset);
            c
        }));
        offset += used;
        last = offset;
    }
    causes.sort_by_key(|c| c.tick);
    let ledger = CrimeLedger { next_id: CrimeId(last + 1), paid_through: CrimeId(last), causes, held: Vec::new() };
    (bounty, ledger)
}
