//! Owner, lock, key and trap data on CELL references (crime-adapter.md "Data on references (A0)").
//!
//! - **Owner** (`ANAM`, an NPC id): the NPC's placement is its [`ActorKey`] (the game's NPC key, as
//!   `mw_interaction::owner`), the first placement of that base in load order. `player` is the
//!   player's own (no owner). An owner NPC never placed has no actor to name: the faction stands in,
//!   else the object is unowned (counted in [`RefLawCounts::unplaced_owner`]).
//! - **Faction** (`CNAM`) with its rank (`INDX`): members at `rank >= INDX` may take it (`OpenMW`
//!   "member rank `< INDX`" is owned); no `INDX` lets any member. An NPC owner wins over a faction
//!   (it owns the object whatever the taker's rank).
//! - **Global** (`BNAM`): a global whose nonzero value frees the object ([`Ownership::lifted_by`]).
//! - **Lock** (`FLTV`, `KNAM`): from a content file `locked = key != empty || level > 0`; `ZeroLock`
//!   (`i32::MAX`, `OpenMW`'s "locked at level 0") is level 0, locked; a negated level (an unlocked
//!   lock, as saves hold it) is its absolute value. Force hp from the [`LockRules`].
//! - **Trap** (`TNAM`): the trap spell id.
//!
//! Only refs with something to say are kept (owned, locked or keyed, trapped): a sparse table.
//!
//! The Security use kind of a successful attempt ([`security_use_kind`]): `Security_DisarmTrap` 0,
//! `Security_PickLock` 1 (`OpenMW` `ca5e2576` `components/esm3/loadskil.hpp:69-70`, used at
//! `mwmechanics/security.cpp:68,119`).

use std::collections::{BTreeMap, HashMap};

use sf_crime::{AttemptKind, LockRules, LockState, ObjectLaw, Owner, Ownership, TrapState};
use sf_ids::ActorKey;
use sf_records::{RecordDb, RecordId, SourceId};
use sf_world::PlacementId;
use tes3::esp::{Cell, Npc};

/// The owner id that means the player's own (Morrowind's `player` ref id).
pub const PLAYER_ID: &str = "player";

/// `OpenMW`'s `ZeroLock`: a lock at level 0 that is still locked (`cellref.cpp` 13).
pub const ZERO_LOCK: i32 = i32::MAX;

/// A record id as CELL subrecords hold it: trimmed, `\0` padding stripped, lowercase; empty = none.
#[must_use]
pub fn clean(id: &str) -> String {
    id.trim_matches(|c: char| c == '\0' || c.is_whitespace()).to_ascii_lowercase()
}

fn named(id: Option<&str>) -> Option<String> {
    id.map(clean).filter(|s| !s.is_empty())
}

/// The level a script `Lock` with no level gives an object whose lock level is 0 (never set):
/// `OpenMW` `OpLock` (`apps/openmw/mwscript/miscextensions.cpp` 332-357; crime-adapter.md "Locks").
/// Also the default of a scheduled lock with no level (a shop's night lock, crime-locks.md).
// tunables: const (Morrowind content rule ported from OpenMW: the script Lock default)
pub const SCRIPT_LOCK_LEVEL: i32 = 100;

/// The lock of a content ref: `None` with no level and no key.
#[must_use]
pub fn lock_from_content(level: Option<i32>, key: Option<&str>, rules: &dyn LockRules) -> Option<LockState> {
    let raw = level.unwrap_or(0);
    let key = named(key).map(|k| RecordId::new(&k));
    if raw == 0 && key.is_none() {
        return None;
    }
    let level = if raw == ZERO_LOCK { 0 } else { raw.saturating_abs() };
    let locked = key.is_some() || raw > 0;
    Some(LockState { level, locked, key, hp: rules.max_hp(level), broken: false, impossible: false })
}

/// The trap of a content ref.
#[must_use]
pub fn trap_from_content(trap: Option<&str>) -> TrapState {
    TrapState { source: named(trap).map(|t| RecordId::new(&t)) }
}

/// A content ref's ownership (module docs). `npc_placement` maps a clean NPC id to its placement.
#[must_use]
pub fn ownership(
    owner: Option<&str>,
    global: Option<&str>,
    faction: Option<&str>,
    rank: Option<i32>,
    npc_placement: impl Fn(&str) -> Option<PlacementId>,
) -> Ownership {
    let actor = named(owner).filter(|o| o != PLAYER_ID).and_then(|o| npc_placement(&o));
    let owner = match (actor, named(faction)) {
        (Some(p), _) => Owner::Actor(ActorKey(p.0)),
        (None, Some(f)) => Owner::Faction { id: RecordId::new(&f), min_rank: rank.unwrap_or(0) },
        (None, None) => Owner::None,
    };
    let lifted_by = if owner == Owner::None { None } else { named(global).map(|g| RecordId::new(&g)) };
    Ownership { owner, lifted_by }
}

/// One merged CELL ref as the loader reads it (absent subrecords are `None`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RefLawRow<'a> {
    pub placement: Option<PlacementId>,
    pub base: &'a str,
    pub is_npc: bool,
    pub owner: Option<&'a str>,
    pub owner_global: Option<&'a str>,
    pub owner_faction: Option<&'a str>,
    pub faction_rank: Option<i32>,
    pub lock_level: Option<i32>,
    pub key: Option<&'a str>,
    pub trap: Option<&'a str>,
}

/// What [`RefLaw::build`] found (the shell's log line, the real-install test).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RefLawCounts {
    pub refs: usize,
    pub owned_actor: usize,
    pub owned_faction: usize,
    /// Owned refs with a freeing global.
    pub lifted_by_global: usize,
    /// Refs whose owner NPC is never placed (the faction stands in, else unowned).
    pub unplaced_owner: usize,
    pub locks: usize,
    pub locked: usize,
    pub keyed: usize,
    pub trapped: usize,
}

/// Every merged CELL ref's crime data, sparse, by placement.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RefLaw {
    pub objects: BTreeMap<PlacementId, ObjectLaw>,
    pub counts: RefLawCounts,
}

impl RefLaw {
    /// Builds the table from rows in load order (plugin order, then each file's ref order). A
    /// placement listed again (a later plugin's edit, a moved ref) keeps its last version; an NPC
    /// base's placement is its first.
    #[must_use]
    pub fn build<'a>(rows: impl IntoIterator<Item = RefLawRow<'a>>, rules: &dyn LockRules) -> Self {
        let mut merged: Vec<(PlacementId, RefLawRow<'a>)> = Vec::new();
        let mut at: HashMap<PlacementId, usize> = HashMap::new();
        for r in rows {
            let Some(p) = r.placement else { continue };
            if let Some(&i) = at.get(&p) {
                merged[i].1 = r;
            } else {
                at.insert(p, merged.len());
                merged.push((p, r));
            }
        }
        let mut npcs: HashMap<String, PlacementId> = HashMap::new();
        for (p, r) in merged.iter().filter(|(_, r)| r.is_npc) {
            npcs.entry(clean(r.base)).or_insert(*p);
        }
        let mut counts = RefLawCounts { refs: merged.len(), ..RefLawCounts::default() };
        let mut objects = BTreeMap::new();
        for (p, r) in &merged {
            if named(r.owner).is_some_and(|o| o != PLAYER_ID && !npcs.contains_key(&o)) {
                counts.unplaced_owner += 1;
            }
            let law = ObjectLaw {
                ownership: ownership(r.owner, r.owner_global, r.owner_faction, r.faction_rank, |id| {
                    npcs.get(id).copied()
                }),
                lock: lock_from_content(r.lock_level, r.key, rules),
                trap: trap_from_content(r.trap),
            };
            match law.ownership.owner {
                Owner::Actor(_) => counts.owned_actor += 1,
                Owner::Faction { .. } => counts.owned_faction += 1,
                Owner::None => {}
            }
            counts.lifted_by_global += usize::from(law.ownership.lifted_by.is_some());
            if let Some(lock) = &law.lock {
                counts.locks += 1;
                counts.locked += usize::from(lock.locked);
                counts.keyed += usize::from(lock.key.is_some());
            }
            counts.trapped += usize::from(law.trap.source.is_some());
            if law != ObjectLaw::default() {
                objects.insert(*p, law);
            }
        }
        Self { objects, counts }
    }

    /// The table of every merged CELL ref of `db` (the last plugin's version of each ref), walked in
    /// `(source, refr_index)` order.
    #[must_use]
    pub fn from_records(db: &RecordDb, rules: &dyn LockRules) -> Self {
        let mut rows: Vec<((u32, u32), RefLawRow<'_>)> = Vec::new();
        for (_, cell) in db.iter::<Cell>() {
            for (&(source, refr_index), r) in &cell.references {
                let file = &db.source(SourceId(source)).name;
                rows.push((
                    (source, refr_index),
                    RefLawRow {
                        placement: Some(mw_world::ids::placement_id(file, refr_index)),
                        base: &r.id,
                        is_npc: db.get::<Npc>(&RecordId::new(&r.id)).is_some(),
                        owner: r.owner.as_deref(),
                        owner_global: r.owner_global.as_deref(),
                        owner_faction: r.owner_faction.as_deref(),
                        faction_rank: r.owner_faction_rank,
                        lock_level: r.lock_level,
                        key: r.key.as_deref(),
                        trap: r.trap.as_deref(),
                    },
                ));
            }
        }
        rows.sort_by_key(|r| r.0);
        Self::build(rows.into_iter().map(|r| r.1), rules)
    }
}

/// The SKIL use kind of the Security skill a successful attempt raises (module docs).
#[must_use]
pub fn security_use_kind(attempt: AttemptKind) -> u8 {
    match attempt {
        AttemptKind::Probe => 0,
        AttemptKind::Pick => 1,
    }
}
