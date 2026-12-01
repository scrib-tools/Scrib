//! The concern board (`AI19a`; world-reactions.md "Pipeline" 3): the bounded list of things in the
//! world an NPC may notice and react to (a snuffed lamp, an open owned door, a fire, a drawn
//! weapon), so NPCs check concerns, never the object population (UE-style bounded stimulus sources).
//!
//! - **A concern** ([`Concern`]): kind ([`ConcernKindId`], from the host's data table), the object it is
//!   about ([`ConcernObject`]: a placement, an actor, or none), the room it is in (an opaque host key,
//!   for room merges), where, the culprit if anyone knows it, severity 0..1, first and last tick,
//!   ttl, how many changes it merged, and who claimed it (an investigator).
//! - **Cells**: concerns are indexed by worldspace and partition cell of their position
//!   (`WorldPos::partition`, [`ConcernConfig::cell_shift`]); each cell holds at most
//!   [`ConcernConfig::cap_per_cell`].
//! - **Merge** ([`ConcernBoard::raise`]): a new concern of the same kind about the same object, or in the
//!   same room when its kind merges by room ([`ConcernIn::merge_by_room`], a blaze into one `Fire`), joins
//!   the existing one: `count + 1`, severity the max, position and last tick the new ones, ttl the
//!   longer remaining, a known culprit replaces an unknown one (the latest known wins), the first
//!   owner (actor and group) stays. Otherwise it is
//!   new; a full cell evicts its lowest severity (oldest last tick, then lowest id, on ties) unless the
//!   newcomer is lower still, which is refused.
//! - **Resolve** ([`ConcernBoard::resolve`]): the state that raised it ended (a lamp relit, a door shut):
//!   `count - 1`, removed at 0.
//! - **Expiry** ([`ConcernBoard::expire`]): a concern unrefreshed for its ttl is dropped.
//! - **Query** ([`ConcernBoard::near`]): the concerns within `r` meters of a point in its worldspace,
//!   nearest first (id on ties), through the cells the radius touches.
//!
//! Not saved (world-reactions.md: rebuilt on load from overlay deltas and facts). Bevy-free; the host
//! board, its data table and the tunables are `sf_ai_bevy` (`AI19c`).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sf_coords::{WorldPos, partition_extent};
use sf_ids::ActorKey;
use sf_world::{PlacementId, WorldspaceId};

use crate::ids::ConcernKindId;
use crate::perception::{PerceptClock, PerceptTarget};

/// What a concern is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ConcernObject {
    /// A placed object (a lamp, a door, a crate).
    Placement(PlacementId),
    /// An actor's state (a drawn weapon, sneaking, loitering).
    Actor(PerceptTarget),
}

/// A concern's stable id on its board (issued in raise order).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ConcernId(pub u32);

/// One concern on the board (module docs).
#[derive(Clone, Debug, PartialEq)]
pub struct Concern {
    pub id: ConcernId,
    pub kind: ConcernKindId,
    pub object: Option<ConcernObject>,
    /// The host's room or region key (merges for kinds that merge by room).
    pub room: Option<u64>,
    /// The actor who owns the object (`AI21`: the default relation hook reads it).
    pub owner: Option<ActorKey>,
    /// The group that owns the object (`AI21c`: a faction, a guild, a household), an opaque host key
    /// only the host's [`crate::RelationOf`] reads.
    pub owner_group: Option<u64>,
    pub space: WorldspaceId,
    pub at: WorldPos,
    /// `None`: unknown (no witness named the culprit).
    pub culprit: Option<PerceptTarget>,
    /// Who saw [`Self::culprit`] do it (event-time witnesses, `AI19b`), sorted, at most
    /// [`ConcernConfig::known_cap`]; to anyone else the culprit is unknown.
    pub known_by: Vec<ActorKey>,
    /// 0..1.
    pub severity: f32,
    /// Tick it was first raised.
    pub born: u64,
    /// Tick of the last raise merged into it.
    pub last: u64,
    /// Seconds after `last` it expires.
    pub ttl_s: f32,
    /// Changes merged into it (1 when new).
    pub count: u32,
    pub claimed_by: Option<ActorKey>,
}

impl Concern {
    /// Whether it has outlived its ttl at `now`.
    #[allow(clippy::cast_precision_loss)] // tick deltas are small; f32 seconds suffice
    pub fn expired(&self, now: PerceptClock) -> bool {
        now.tick.saturating_sub(self.last) as f32 * now.tick_s >= self.ttl_s
    }

    #[allow(clippy::cast_precision_loss)] // tick deltas are small; f32 seconds suffice
    fn remaining_s(&self, now: PerceptClock) -> f32 {
        self.ttl_s - now.tick.saturating_sub(self.last) as f32 * now.tick_s
    }

    /// Whether `actor` knows who did it.
    pub fn knows_culprit(&self, actor: ActorKey) -> bool {
        self.culprit.is_some() && self.known_by.binary_search(&actor).is_ok()
    }
}

/// `who` sorted, deduplicated, the first `cap` kept.
fn capped(who: &[ActorKey], cap: usize) -> Vec<ActorKey> {
    let mut v = who.to_vec();
    v.sort_unstable();
    v.dedup();
    v.truncate(cap);
    v
}

/// A change to raise (module docs).
#[derive(Clone, Debug, PartialEq)]
pub struct ConcernIn {
    pub kind: ConcernKindId,
    pub object: Option<ConcernObject>,
    pub room: Option<u64>,
    /// The object's owning actor, if one owns it.
    pub owner: Option<ActorKey>,
    /// The object's owning group (opaque host key), if one owns it.
    pub owner_group: Option<u64>,
    pub space: WorldspaceId,
    pub at: WorldPos,
    pub culprit: Option<PerceptTarget>,
    /// Who saw the culprit (ignored without one).
    pub known_by: Vec<ActorKey>,
    /// 0..1.
    pub severity: f32,
    pub ttl_s: f32,
    /// The kind merges concerns in one room into one (from the host's kind table).
    pub merge_by_room: bool,
}

/// What [`ConcernBoard::raise`] did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RaiseOutcome {
    /// A new concern; `evicted` the one a full cell dropped for it.
    New { id: ConcernId, evicted: Option<ConcernId> },
    /// Merged into this one.
    Merged(ConcernId),
    /// The cell was full of more severe concerns.
    Refused,
    /// NaN, out-of-range severity or a negative ttl: nothing changed.
    Invalid,
}

/// Board tunables (`ai.concern.*`, bound in `sf_ai_bevy`, `AI19c`).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ConcernConfig {
    /// Concerns per cell at most.
    pub cap_per_cell: u16,
    /// The cell's partition shift (edge `GRID_CELL · 2^shift`, -1 = 128 m).
    pub cell_shift: i32,
    /// Witnesses a concern remembers as knowing the culprit at most (lowest `ActorKey`s kept).
    pub known_cap: u16,
}

impl Default for ConcernConfig {
    fn default() -> Self {
        Self {
            // tunables: const (bound from ai.concern.cap_per_cell in sf_ai_bevy, AI19c)
            cap_per_cell: 16,
            // tunables: const (bound from ai.concern.cell_shift in sf_ai_bevy, AI19c)
            cell_shift: -1,
            // tunables: const (bound from ai.concern.known_cap in sf_ai_bevy, AI19c)
            known_cap: 32,
        }
    }
}

/// A cell: worldspace and partition index (x, y, z).
type CellKey = (WorldspaceId, (i32, i32, i32));

/// The concerns of every loaded cell (module docs).
#[derive(Clone, Debug, Default)]
pub struct ConcernBoard {
    cfg: ConcernConfig,
    cells: BTreeMap<CellKey, Vec<Concern>>,
    next: u32,
}

impl ConcernBoard {
    pub fn new(cfg: ConcernConfig) -> Self {
        Self { cfg, cells: BTreeMap::new(), next: 0 }
    }

    pub fn config(&self) -> ConcernConfig {
        self.cfg
    }

    /// Changes the tunables (a lowered cap applies to the next raise in each cell).
    pub fn set_config(&mut self, cfg: ConcernConfig) {
        if cfg.cell_shift != self.cfg.cell_shift {
            let all: Vec<Concern> = std::mem::take(&mut self.cells).into_values().flatten().collect();
            self.cfg = cfg;
            for c in all {
                self.cells.entry(self.key(&c.space, c.at)).or_default().push(c);
            }
        }
        self.cfg = cfg;
    }

    fn key(&self, space: &WorldspaceId, at: WorldPos) -> CellKey {
        let p = at.partition(self.cfg.cell_shift);
        (space.clone(), (p.x, p.y, p.z))
    }

    /// Every concern, in cell order then raise order.
    pub fn iter(&self) -> impl Iterator<Item = &Concern> {
        self.cells.values().flatten()
    }

    pub fn len(&self) -> usize {
        self.cells.values().map(Vec::len).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }

    pub fn get(&self, id: ConcernId) -> Option<&Concern> {
        self.iter().find(|c| c.id == id)
    }

    fn get_mut(&mut self, id: ConcernId) -> Option<&mut Concern> {
        self.cells.values_mut().flatten().find(|c| c.id == id)
    }

    /// Raises `c` at `now` (module docs: merge, cap, eviction).
    pub fn raise(&mut self, c: &ConcernIn, now: PerceptClock) -> RaiseOutcome {
        if !(0.0..=1.0).contains(&c.severity) || c.ttl_s.is_nan() || c.ttl_s < 0.0 || !c.at.local.is_finite() {
            return RaiseOutcome::Invalid;
        }
        let same = |e: &Concern| {
            e.kind == c.kind
                && e.space == c.space
                && (c.object.is_some() && e.object == c.object || c.merge_by_room && c.room.is_some() && e.room == c.room)
        };
        let cap_known = usize::from(self.cfg.known_cap);
        let merged = self.cells.values_mut().flatten().find(|e| same(e)).map(|e| {
            let ttl_s = e.remaining_s(now).max(c.ttl_s);
            e.count = e.count.saturating_add(1);
            e.severity = e.severity.max(c.severity);
            e.last = now.tick;
            e.ttl_s = ttl_s;
            if e.owner.is_none() {
                e.owner = c.owner;
            }
            if e.owner_group.is_none() {
                e.owner_group = c.owner_group;
            }
            if c.culprit.is_some() {
                if e.culprit == c.culprit {
                    e.known_by.extend_from_slice(&c.known_by);
                } else {
                    e.known_by.clone_from(&c.known_by);
                }
                e.culprit = c.culprit;
                e.known_by = capped(&e.known_by, cap_known);
            }
            (e.id, e.at)
        });
        if let Some((id, old_at)) = merged {
            if old_at != c.at {
                let old = self.key(&c.space, old_at);
                let new = self.key(&c.space, c.at);
                self.move_to(id, old, new, c.at);
            }
            return RaiseOutcome::Merged(id);
        }
        let key = self.key(&c.space, c.at);
        let cap = usize::from(self.cfg.cap_per_cell);
        let cell = self.cells.entry(key.clone()).or_default();
        let mut evicted = None;
        if cell.len() >= cap {
            let weakest = cell
                .iter()
                .enumerate()
                .min_by(|(_, a), (_, b)| {
                    a.severity.total_cmp(&b.severity).then(a.last.cmp(&b.last)).then(a.id.cmp(&b.id))
                })
                .map(|(i, w)| (i, w.severity));
            match weakest {
                Some((i, s)) if s <= c.severity => evicted = Some(cell.remove(i).id),
                _ => {
                    if cell.is_empty() {
                        self.cells.remove(&key);
                    }
                    return RaiseOutcome::Refused;
                }
            }
        }
        let id = ConcernId(self.next);
        self.next = self.next.wrapping_add(1);
        cell.push(Concern {
            id,
            kind: c.kind,
            object: c.object,
            room: c.room,
            owner: c.owner,
            owner_group: c.owner_group,
            space: c.space.clone(),
            at: c.at,
            culprit: c.culprit,
            known_by: if c.culprit.is_some() { capped(&c.known_by, cap_known) } else { Vec::new() },
            severity: c.severity,
            born: now.tick,
            last: now.tick,
            ttl_s: c.ttl_s,
            count: 1,
            claimed_by: None,
        });
        RaiseOutcome::New { id, evicted }
    }

    /// Moves concern `id` to `at` (and its cell when it changed).
    fn move_to(&mut self, id: ConcernId, old: CellKey, new: CellKey, at: WorldPos) {
        if old == new {
            if let Some(e) = self.get_mut(id) {
                e.at = at;
            }
            return;
        }
        let Some(cell) = self.cells.get_mut(&old) else { return };
        let Some(i) = cell.iter().position(|e| e.id == id) else { return };
        let mut e = cell.remove(i);
        if cell.is_empty() {
            self.cells.remove(&old);
        }
        e.at = at;
        // A merge never evicts: the moved concern may sit one over its new cell's cap until expiry.
        self.cells.entry(new).or_default().push(e);
    }

    /// The concern of `kind` about `object`, if the board holds one.
    #[must_use]
    pub fn find(&self, kind: ConcernKindId, object: ConcernObject) -> Option<ConcernId> {
        self.iter().find(|e| e.kind == kind && e.object == Some(object)).map(|e| e.id)
    }

    /// A lasting state still holds (`AI28b`: an actor's drawn weapon): the concern of `kind` about `object`
    /// moves to `at` and is refreshed (last tick `now`), its count, severity and witnesses unchanged. Returns
    /// its id, `None` when the board holds none.
    pub fn follow(&mut self, kind: ConcernKindId, object: ConcernObject, at: WorldPos, now: PerceptClock) -> Option<ConcernId> {
        let id = self.find(kind, object)?;
        let e = self.get_mut(id)?;
        e.last = now.tick;
        let (space, old_at) = (e.space.clone(), e.at);
        if old_at != at {
            let (old, new) = (self.key(&space, old_at), self.key(&space, at));
            self.move_to(id, old, new, at);
        }
        Some(id)
    }

    /// The state behind a concern of `kind` about `object` ended: `count - 1`, removed at 0.
    /// Returns the concern's id and whether it was removed.
    pub fn resolve(&mut self, kind: ConcernKindId, object: ConcernObject) -> Option<(ConcernId, bool)> {
        let (key, i) = self.cells.iter().find_map(|(k, cell)| {
            cell.iter().position(|e| e.kind == kind && e.object == Some(object)).map(|i| (k.clone(), i))
        })?;
        let cell = self.cells.get_mut(&key)?;
        let e = &mut cell[i];
        let id = e.id;
        e.count = e.count.saturating_sub(1);
        let gone = e.count == 0;
        if gone {
            cell.remove(i);
            if cell.is_empty() {
                self.cells.remove(&key);
            }
        }
        Some((id, gone))
    }

    /// Removes a concern (tidied, investigated away). Returns it.
    pub fn remove(&mut self, id: ConcernId) -> Option<Concern> {
        let (key, i) = self
            .cells
            .iter()
            .find_map(|(k, cell)| cell.iter().position(|e| e.id == id).map(|i| (k.clone(), i)))?;
        let cell = self.cells.get_mut(&key)?;
        let c = cell.remove(i);
        if cell.is_empty() {
            self.cells.remove(&key);
        }
        Some(c)
    }

    /// Drops every concern past its ttl at `now`; returns their ids in cell, then raise order.
    pub fn expire(&mut self, now: PerceptClock) -> Vec<ConcernId> {
        let mut gone = Vec::new();
        self.cells.retain(|_, cell| {
            cell.retain(|e| {
                let keep = !e.expired(now);
                if !keep {
                    gone.push(e.id);
                }
                keep
            });
            !cell.is_empty()
        });
        gone
    }

    /// Claims concern `id` for `actor` (an investigator); false if another holds it or it is gone.
    pub fn claim(&mut self, id: ConcernId, actor: ActorKey) -> bool {
        match self.get_mut(id) {
            Some(e) if e.claimed_by.is_none_or(|a| a == actor) => {
                e.claimed_by = Some(actor);
                true
            }
            _ => false,
        }
    }

    /// Releases `actor`'s claim on concern `id`.
    pub fn release(&mut self, id: ConcernId, actor: ActorKey) {
        if let Some(e) = self.get_mut(id)
            && e.claimed_by == Some(actor)
        {
            e.claimed_by = None;
        }
    }

    /// The concerns within `r_m` meters of `at` in `space`, nearest first (id on ties).
    #[allow(clippy::cast_possible_truncation)] // a reach over a few cells
    pub fn near(&self, space: &WorldspaceId, at: WorldPos, r_m: f32) -> Vec<&Concern> {
        if r_m.is_nan() || r_m < 0.0 {
            return Vec::new();
        }
        let center = at.partition(self.cfg.cell_shift);
        let span = (r_m / partition_extent(self.cfg.cell_shift)).ceil() as i32;
        let mut out: Vec<(f32, &Concern)> = Vec::new();
        for x in -span..=span {
            for y in -span..=span {
                for z in -span..=span {
                    let key = (space.clone(), (center.x + x, center.y + y, center.z + z));
                    let Some(cell) = self.cells.get(&key) else { continue };
                    for c in cell {
                        let d = at.delta_f32(c.at).length();
                        if d <= r_m {
                            out.push((d, c));
                        }
                    }
                }
            }
        }
        out.sort_by(|(da, a), (db, b)| da.total_cmp(db).then(a.id.cmp(&b.id)));
        out.into_iter().map(|(_, c)| c).collect()
    }
}
