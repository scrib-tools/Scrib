//! The runtime overlay: gameplay changes to placements (removed, moved,
//! per-system state) and objects spawned at runtime. A cell load applies it
//! after reading the index, so streaming never reverts gameplay. Saves
//! serialize it.
//!
//! **Reset deltas** (`IN15a`; `docs/specs/world-reactions.md` "Reset and persistence"): a change
//! the world may undo by itself is stamped with a [`ResetClass`] and the game instant it was made
//! ([`PlacementOverlay::mark`], [`Delta`]); an unstamped change never resets (the old behaviour,
//! and the "pinned" class). [`PlacementOverlay::reconcile`] runs lazily on a cell load, before
//! [`PlacementOverlay::apply`]: each stamped delta of the cell whose window (the host's rules,
//! `ttl`) has passed is dropped whole ([`PlacementOverlay::reset`]: a removal undone, a moved
//! placement back to its authored one, a spawned one forgotten, its state blobs cleared), so
//! the cell loads as authored. Nothing is simulated for the absent time. Times are the host's
//! game milliseconds (`sf_ids::GameInstant`'s), kept as a plain `u64` here.
//!
//! **Hidden placements** (DQ-7): a script may take a placement out of the world and bring it back later
//! ([`PlacementOverlay::set_disabled`]). Not a removal: its place, state and stamp stay, moving it does not show it, and
//! no reset does (who is hidden is the story's, not wear). A cell load leaves it out ([`PlacementOverlay::apply`]) and
//! can say whom ([`PlacementOverlay::hidden_in`]).
//!
//! Format: v2 adds the deltas, v3 the hidden ones; an older overlay (older saves) loads with none.

use std::collections::{BTreeMap, BTreeSet};

use glam::{IVec3, Quat};
use serde::{Deserialize, Serialize};

use crate::codec::{CodecError, Header, OVERLAY_MAGIC, OVERLAY_VERSION, PlacementRepr, Strings};
use crate::index::IndexedPlacement;
use crate::{Location, Partition, Placement, PlacementId, WorldspaceId};

const SPAWN_NAMESPACE: &str = "sf.spawned";

/// How the world undoes a change by itself (world-reactions.md "Reset and persistence", the
/// table's classes; cosmetic debris is never saved, so it has none). The host's rules give each
/// class (and place kind) its window; [`ResetClass::Pinned`] never resets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[repr(u8)]
pub enum ResetClass {
    /// Never: player-stored, quest items, named bodies, player homes.
    Pinned = 0,
    /// Junk dropped or spilled in the world.
    Ephemeral = 1,
    /// A body that is not named.
    Body = 2,
    /// A spawn record's respawn.
    Respawn = 3,
    /// A broken or moved object.
    Broken = 4,
    /// A charred object or a burnt vegetation swap.
    Burnt = 5,
    /// A door, lever or light left in another state than authored.
    State = 6,
    /// An owner's stock.
    Stock = 7,
}

impl ResetClass {
    /// Every class, in id order.
    pub const ALL: [Self; 8] =
        [Self::Pinned, Self::Ephemeral, Self::Body, Self::Respawn, Self::Broken, Self::Burnt, Self::State, Self::Stock];

    /// The class of a saved id; an unknown id (a newer build's) is pinned: kept, never reset.
    #[must_use]
    pub fn from_id(id: u8) -> Self {
        Self::ALL.get(usize::from(id)).copied().unwrap_or(Self::Pinned)
    }

    #[must_use]
    pub fn id(self) -> u8 {
        self as u8
    }
}

/// A placement's reset stamp: its class and the game instant of its latest change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Delta {
    pub class: ResetClass,
    /// Game milliseconds since the world's epoch at the change.
    pub born_ms: u64,
}

impl Delta {
    /// Whether the delta's window `ttl_ms` has passed at `now_ms` (a change stamped after `now`,
    /// a clock set back, has not).
    #[must_use]
    pub fn expired(self, now_ms: u64, ttl_ms: u64) -> bool {
        now_ms >= self.born_ms && now_ms - self.born_ms >= ttl_ms
    }
}

/// Changes to the world since it was baked. Ordered maps throughout, so
/// iteration and serialization are deterministic.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlacementOverlay {
    removed: BTreeSet<PlacementId>,
    /// Moved and spawned placements, at their current location.
    placed: BTreeMap<PlacementId, (WorldspaceId, Placement)>,
    /// (worldspace, 256 m grid cell) → ids in `placed`.
    buckets: BTreeMap<(WorldspaceId, [i32; 3]), BTreeSet<PlacementId>>,
    /// Per-placement state blobs, keyed by owning system.
    state: BTreeMap<PlacementId, BTreeMap<String, Vec<u8>>>,
    spawned: BTreeSet<PlacementId>,
    next_spawn: u64,
    /// Reset stamps (module docs); a placement without one never resets.
    deltas: BTreeMap<PlacementId, Delta>,
    /// Hidden placements (module docs).
    disabled: BTreeSet<PlacementId>,
}

impl PlacementOverlay {
    pub fn new() -> Self {
        Self::default()
    }

    /// Removes a placement from the world (picked up, destroyed). A spawned
    /// object is forgotten entirely, state included. An authored one that is hidden stays marked
    /// so, for when it is put back, and loses its reset stamp: that was of an earlier change, and
    /// would bring back what was taken. A removal the world may undo (a break) is stamped after it.
    pub fn remove(&mut self, id: PlacementId) {
        self.unplace(id);
        self.deltas.remove(&id);
        if self.spawned.remove(&id) {
            self.state.remove(&id);
            self.disabled.remove(&id);
        } else {
            self.removed.insert(id);
        }
    }

    pub fn is_removed(&self, id: PlacementId) -> bool {
        self.removed.contains(&id)
    }

    /// Every removed placement of the built world, in id order (a spawned one is forgotten instead).
    pub fn removed(&self) -> impl Iterator<Item = PlacementId> + Clone + '_ {
        self.removed.iter().copied()
    }

    /// Hides a placement, or shows it again (module docs). Returns whether that changed anything. A
    /// live entity of it is the caller's: this is what the next cell load and the save read.
    pub fn set_disabled(&mut self, id: PlacementId, disabled: bool) -> bool {
        if disabled { self.disabled.insert(id) } else { self.disabled.remove(&id) }
    }

    /// Whether the placement is hidden (it may be removed as well: then it is gone either way).
    pub fn is_disabled(&self, id: PlacementId) -> bool {
        self.disabled.contains(&id)
    }

    /// Every hidden placement, in id order.
    pub fn disabled(&self) -> impl Iterator<Item = PlacementId> + '_ {
        self.disabled.iter().copied()
    }

    /// Records `placement` (with its new transform) as living in
    /// `worldspace` from now on, wherever the index put it. Also undoes a
    /// removal, but never shows a hidden one.
    pub fn place(&mut self, worldspace: WorldspaceId, placement: Placement) {
        let id = placement.id;
        self.unplace(id);
        self.removed.remove(&id);
        self.buckets.entry((worldspace.clone(), placement.transform.pos.cell.to_array())).or_default().insert(id);
        self.placed.insert(id, (worldspace, placement));
    }

    /// Moves a placement to `to` with `rotation`, keeping its scale.
    pub fn move_to(&mut self, placement: &Placement, to: &Location, rotation: Quat) {
        let mut moved = placement.clone();
        moved.transform.pos = to.pos;
        moved.transform.rotation = rotation;
        self.place(to.worldspace.clone(), moved);
    }

    /// Adds a new object; its `id` is replaced by a fresh one, returned.
    pub fn spawn(&mut self, worldspace: WorldspaceId, mut placement: Placement) -> PlacementId {
        let id = PlacementId::from_key(SPAWN_NAMESPACE, &self.next_spawn.to_le_bytes());
        self.next_spawn += 1;
        placement.id = id;
        self.spawned.insert(id);
        self.place(worldspace, placement);
        id
    }

    pub fn is_spawned(&self, id: PlacementId) -> bool {
        self.spawned.contains(&id)
    }

    /// The current location of a moved or spawned placement.
    pub fn placed(&self, id: PlacementId) -> Option<(&WorldspaceId, &Placement)> {
        self.placed.get(&id).map(|(ws, p)| (ws, p))
    }

    /// Stores `owner`'s state blob for a placement (replacing the old one).
    pub fn set_state(&mut self, id: PlacementId, owner: &str, bytes: Vec<u8>) {
        self.state.entry(id).or_default().insert(owner.to_owned(), bytes);
    }

    /// Drops `owner`'s state blob of a placement.
    pub fn clear_state(&mut self, id: PlacementId, owner: &str) {
        if let Some(blobs) = self.state.get_mut(&id) {
            blobs.remove(owner);
            if blobs.is_empty() {
                self.state.remove(&id);
            }
        }
    }

    pub fn state(&self, id: PlacementId, owner: &str) -> Option<&[u8]> {
        self.state.get(&id)?.get(owner).map(Vec::as_slice)
    }

    /// Every placement holding a state blob of `owner`, with it (a saver that rewrites its own
    /// blobs, `IN15c2`).
    pub fn states_of<'a>(&'a self, owner: &'a str) -> impl Iterator<Item = (PlacementId, &'a [u8])> + 'a {
        self.state.iter().filter_map(move |(id, blobs)| blobs.get(owner).map(|b| (*id, b.as_slice())))
    }

    /// Every state blob of a placement, by owner.
    pub fn states(&self, id: PlacementId) -> impl Iterator<Item = (&str, &[u8])> {
        self.state.get(&id).into_iter().flatten().map(|(k, v)| (k.as_str(), v.as_slice()))
    }

    /// Stamps `id`'s change with `class` at `born_ms` (module docs). A later change restamps it:
    /// the window restarts. [`ResetClass::Pinned`] clears the stamp (never resets).
    pub fn mark(&mut self, id: PlacementId, class: ResetClass, born_ms: u64) {
        if class == ResetClass::Pinned {
            self.deltas.remove(&id);
        } else {
            self.deltas.insert(id, Delta { class, born_ms });
        }
    }

    /// [`Self::mark`] for a change made by play: a spawned placement with no stamp (a player put
    /// it there) keeps none, as a reset would forget it whole, unless `class` is
    /// [`ResetClass::Ephemeral`] (a spill takes its first stamp that way). Returns whether it marked.
    pub fn mark_change(&mut self, id: PlacementId, class: ResetClass, born_ms: u64) -> bool {
        if class != ResetClass::Ephemeral && self.is_spawned(id) && !self.deltas.contains_key(&id) {
            return false;
        }
        self.mark(id, class, born_ms);
        true
    }

    /// `id`'s reset stamp, if any.
    pub fn delta(&self, id: PlacementId) -> Option<Delta> {
        self.deltas.get(&id).copied()
    }

    /// Every reset stamp, by placement.
    pub fn deltas(&self) -> impl Iterator<Item = (PlacementId, Delta)> + '_ {
        self.deltas.iter().map(|(id, d)| (*id, *d))
    }

    /// Drops `id`'s whole delta: a removal undone, a moved placement back to its authored one, a
    /// spawned one forgotten, its state blobs and stamp cleared. An authored one that is hidden
    /// stays hidden.
    pub fn reset(&mut self, id: PlacementId) {
        self.unplace(id);
        self.removed.remove(&id);
        if self.spawned.remove(&id) {
            self.disabled.remove(&id);
        }
        self.state.remove(&id);
        self.deltas.remove(&id);
    }

    /// Lazy reconcile of one streaming cell before [`Self::apply`] (module docs): every stamped
    /// delta of the cell (its `indexed` placements not living elsewhere, and the moved or
    /// spawned ones living in it) whose window has passed at `now_ms` is [`Self::reset`].
    /// `ttl(id, delta)` is the host's window in game milliseconds, `None` for never. Returns
    /// the reset ids, sorted.
    pub fn reconcile(
        &mut self,
        worldspace: &WorldspaceId,
        partition: Partition,
        cell: IVec3,
        indexed: &[IndexedPlacement],
        now_ms: u64,
        ttl: impl Fn(PlacementId, Delta) -> Option<u64>,
    ) -> Vec<PlacementId> {
        let mut ids = self.stamped_in(worldspace, partition, cell, indexed);
        ids.retain(|id| self.deltas.get(id).is_some_and(|d| ttl(*id, *d).is_some_and(|t| d.expired(now_ms, t))));
        for id in &ids {
            self.reset(*id);
        }
        ids
    }

    /// The per-cell cap (world-reactions.md "Reset and persistence", `IN15c1`), after [`Self::reconcile`] on
    /// the same cell load: while the cell holds more than `cap` deltas that may reset
    /// (`resets(id, delta)`: the host's window is not "never"), the excess is [`Self::reset`],
    /// ephemeral ones first, then the oldest (then by id). Pinned and unstamped changes are never
    /// evicted and not counted. Returns the reset ids, sorted.
    pub fn trim(
        &mut self,
        worldspace: &WorldspaceId,
        partition: Partition,
        cell: IVec3,
        indexed: &[IndexedPlacement],
        cap: usize,
        resets: impl Fn(PlacementId, Delta) -> bool,
    ) -> Vec<PlacementId> {
        let mut ids: Vec<(bool, u64, PlacementId)> = self
            .stamped_in(worldspace, partition, cell, indexed)
            .into_iter()
            .filter_map(|id| self.deltas.get(&id).filter(|d| resets(id, **d)).map(|d| (d.class != ResetClass::Ephemeral, d.born_ms, id)))
            .collect();
        if ids.len() <= cap {
            return Vec::new();
        }
        ids.sort_unstable();
        let mut out: Vec<PlacementId> = ids[..ids.len() - cap].iter().map(|(.., id)| *id).collect();
        for id in &out {
            self.reset(*id);
        }
        out.sort_unstable();
        out
    }

    /// The stamped placements of one cell: its `indexed` ones not living elsewhere and the moved
    /// or spawned ones living in it, sorted.
    fn stamped_in(&self, worldspace: &WorldspaceId, partition: Partition, cell: IVec3, indexed: &[IndexedPlacement]) -> Vec<PlacementId> {
        if self.deltas.is_empty() {
            return Vec::new();
        }
        let home = indexed.iter().map(|p| p.placement.id).filter(|id| !self.placed.contains_key(id));
        let mut ids: Vec<PlacementId> = home.chain(self.placed_in(worldspace, partition, cell)).filter(|id| self.deltas.contains_key(id)).collect();
        ids.sort_unstable();
        ids.dedup();
        ids
    }

    /// The effective content of one streaming cell: the index's placements
    /// minus removed and moved ones, then moved and spawned placements that
    /// now live in the cell (sorted by id), all without the hidden ones.
    /// Overlay additions get radius 0, so they are near-ring content.
    pub fn apply(
        &self,
        worldspace: &WorldspaceId,
        partition: Partition,
        cell: IVec3,
        indexed: &[IndexedPlacement],
    ) -> Vec<IndexedPlacement> {
        self.content(worldspace, partition, cell, indexed, false)
    }

    /// What [`Self::apply`] leaves out of the cell only because it is hidden, in the same form and
    /// order: what showing it again would bring.
    pub fn hidden_in(
        &self,
        worldspace: &WorldspaceId,
        partition: Partition,
        cell: IVec3,
        indexed: &[IndexedPlacement],
    ) -> Vec<IndexedPlacement> {
        if self.disabled.is_empty() {
            return Vec::new();
        }
        self.content(worldspace, partition, cell, indexed, true)
    }

    /// The cell's hidden placements, or the others.
    fn content(
        &self,
        worldspace: &WorldspaceId,
        partition: Partition,
        cell: IVec3,
        indexed: &[IndexedPlacement],
        disabled: bool,
    ) -> Vec<IndexedPlacement> {
        let wanted = |id: &PlacementId| self.disabled.contains(id) == disabled;
        let mut out: Vec<IndexedPlacement> = indexed
            .iter()
            .filter(|p| {
                let id = &p.placement.id;
                !self.removed.contains(id) && !self.placed.contains_key(id) && wanted(id)
            })
            .cloned()
            .collect();
        let mut added: Vec<&Placement> =
            self.placed_in(worldspace, partition, cell).filter(wanted).map(|id| &self.placed[&id].1).collect();
        added.sort_by_key(|p| p.id);
        out.extend(added.into_iter().map(|p| IndexedPlacement { placement: p.clone(), radius: 0.0 }));
        out
    }

    /// The moved and spawned placements living in one streaming cell, in bucket order.
    fn placed_in(&self, worldspace: &WorldspaceId, partition: Partition, cell: IVec3) -> impl Iterator<Item = PlacementId> + '_ {
        let mut out: Vec<PlacementId> = Vec::new();
        let mut take = |bucket: &BTreeSet<PlacementId>| {
            for id in bucket {
                let (_, p) = &self.placed[id];
                if partition.cell_of(p.transform.pos) == cell {
                    out.push(*id);
                }
            }
        };
        match partition {
            Partition::Single => {
                let range = (worldspace.clone(), [i32::MIN; 3])..=(worldspace.clone(), [i32::MAX; 3]);
                self.buckets.range(range).for_each(|(_, b)| take(b));
            }
            Partition::Grid { shift } if shift <= 0 => {
                let bits = shift.unsigned_abs();
                let grid = [cell.x >> bits, cell.y >> bits, cell.z >> bits];
                if let Some(b) = self.buckets.get(&(worldspace.clone(), grid)) {
                    take(b);
                }
            }
            Partition::Grid { shift } => {
                let span = 1i32 << shift;
                let base = cell * span;
                for x in base.x..base.x + span {
                    for z in base.z..base.z + span {
                        // A range over y for this column.
                        let range = (worldspace.clone(), [x, base.y, z])..=(worldspace.clone(), [x, base.y + span - 1, z]);
                        for ((_, k), b) in self.buckets.range(range) {
                            if k[0] == x && k[2] == z {
                                take(b);
                            }
                        }
                    }
                }
            }
        }
        out.into_iter()
    }

    fn unplace(&mut self, id: PlacementId) {
        if let Some((ws, p)) = self.placed.remove(&id) {
            let key = (ws, p.transform.pos.cell.to_array());
            if let Some(bucket) = self.buckets.get_mut(&key) {
                bucket.remove(&id);
                if bucket.is_empty() {
                    self.buckets.remove(&key);
                }
            }
        }
    }

    /// Binary form for saves.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut strings = Strings::default();
        let placed = self
            .placed
            .values()
            .map(|(ws, p)| (strings.intern(ws.as_str()), PlacementRepr::encode(p, &mut strings)))
            .collect();
        let repr = OverlayRepr {
            header: Header::with_version(OVERLAY_MAGIC, OVERLAY_VERSION),
            removed: self.removed.iter().map(|id| id.0).collect(),
            spawned: self.spawned.iter().map(|id| id.0).collect(),
            next_spawn: self.next_spawn,
            state: self
                .state
                .iter()
                .map(|(id, owners)| (id.0, owners.iter().map(|(k, v)| (k.clone(), v.clone())).collect()))
                .collect(),
            placed,
            strings: strings.list,
            deltas: self.deltas.iter().map(|(id, d)| (id.0, d.class.id(), d.born_ms)).collect(),
            disabled: self.disabled.iter().map(|id| id.0).collect(),
        };
        postcard::to_stdvec(&repr).expect("overlays always serialize")
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, CodecError> {
        let version = Header::read(bytes, OVERLAY_MAGIC, "placement overlay", &[1, 2, OVERLAY_VERSION])?;
        let repr: OverlayRepr = match version {
            1 => OverlayReprV2::from(postcard::from_bytes::<OverlayReprV1>(bytes)?).into(),
            2 => postcard::from_bytes::<OverlayReprV2>(bytes)?.into(),
            _ => postcard::from_bytes(bytes)?,
        };
        let mut out = Self {
            removed: repr.removed.into_iter().map(PlacementId).collect(),
            spawned: repr.spawned.into_iter().map(PlacementId).collect(),
            next_spawn: repr.next_spawn,
            state: repr
                .state
                .into_iter()
                .map(|(id, owners)| (PlacementId(id), owners.into_iter().collect()))
                .collect(),
            deltas: repr
                .deltas
                .iter()
                .map(|&(id, class, born_ms)| (PlacementId(id), Delta { class: ResetClass::from_id(class), born_ms }))
                .collect(),
            disabled: repr.disabled.into_iter().map(PlacementId).collect(),
            ..Self::default()
        };
        for (ws, p) in &repr.placed {
            let ws = repr.strings.get(*ws as usize).ok_or(CodecError::StringIndex(*ws))?;
            let p = p.decode(&repr.strings)?;
            let id = p.id;
            out.buckets.entry((WorldspaceId::new(ws), p.transform.pos.cell.to_array())).or_default().insert(id);
            out.placed.insert(id, (WorldspaceId::new(ws), p));
        }
        // Older builds kept the stamp of a change made before the removal, which would bring back what was taken. A
        // removal is no `State` (the class of an object that is there), so such a stamp is always one of those.
        let removed = &out.removed;
        out.deltas.retain(|id, d| d.class != ResetClass::State || !removed.contains(id));
        Ok(out)
    }
}

#[derive(Serialize, Deserialize)]
struct OverlayRepr {
    header: Header,
    removed: Vec<u128>,
    spawned: Vec<u128>,
    next_spawn: u64,
    state: Vec<(u128, OwnerStates)>,
    strings: Vec<String>,
    placed: Vec<(u32, PlacementRepr)>,
    /// v2: (placement, class id, born game ms).
    deltas: Vec<(u128, u8, u64)>,
    /// v3: the hidden placements.
    disabled: Vec<u128>,
}

/// The v2 form (before the hidden placements), frozen: older saves load with none hidden.
#[derive(Deserialize)]
struct OverlayReprV2 {
    header: Header,
    removed: Vec<u128>,
    spawned: Vec<u128>,
    next_spawn: u64,
    state: Vec<(u128, OwnerStates)>,
    strings: Vec<String>,
    placed: Vec<(u32, PlacementRepr)>,
    deltas: Vec<(u128, u8, u64)>,
}

impl From<OverlayReprV2> for OverlayRepr {
    fn from(v: OverlayReprV2) -> Self {
        Self {
            header: v.header,
            removed: v.removed,
            spawned: v.spawned,
            next_spawn: v.next_spawn,
            state: v.state,
            strings: v.strings,
            placed: v.placed,
            deltas: v.deltas,
            disabled: Vec::new(),
        }
    }
}

/// The v1 form (before the reset deltas), frozen: older saves load with no deltas.
#[derive(Deserialize)]
struct OverlayReprV1 {
    header: Header,
    removed: Vec<u128>,
    spawned: Vec<u128>,
    next_spawn: u64,
    state: Vec<(u128, OwnerStates)>,
    strings: Vec<String>,
    placed: Vec<(u32, PlacementRepr)>,
}

impl From<OverlayReprV1> for OverlayReprV2 {
    fn from(v: OverlayReprV1) -> Self {
        Self {
            header: v.header,
            removed: v.removed,
            spawned: v.spawned,
            next_spawn: v.next_spawn,
            state: v.state,
            strings: v.strings,
            placed: v.placed,
            deltas: Vec::new(),
        }
    }
}

/// A placement's state blobs by owner.
type OwnerStates = Vec<(String, Vec<u8>)>;
