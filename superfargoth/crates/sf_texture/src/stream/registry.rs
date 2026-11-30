//! The streaming registry: per streamed texture its source and resident range, the wanted pass,
//! the promotion queue, the budget pass and its eviction order, reads in flight and queued
//! residency changes.
//!
//! Ported from the streaming half of `ByroRedux`'s `TextureRegistry`
//! (`crates/renderer/src/texture_registry/{mod,upload,release}.rs`, MIT, commit
//! `f7da2b3d6bdee6e9ba92615e474e1bbd3f8fbec2`; design `docs/engine/texture-streaming.md` §5-§7,
//! §9). Names and order of the source are kept: `apply_wanted`, `spend_budget`, `BudgetRow`,
//! `eviction_order`, `EvictionCursor`, `FundingPool`, `take_promotion_requests`,
//! `queue_promotion_bytes`, `note_promotion_read_failed`, `queue_demotion`,
//! `promotion_take_count`, `note_change_landed`. The device side (image creation, copies,
//! descriptor writes) is the host's: it takes changes with [`StreamRegistry::take_changes`],
//! lands each with [`StreamRegistry::land`] and builds the new image.
//!
//! Differences: textures live in a dense `Vec` by handle (theirs: `stream_sources` map beside the
//! bindless entries), so every pass walks in handle order; queued changes carry the uploaded
//! levels as one buffer per level instead of a DDS file; **whole** textures are a byte total the
//! host sets ([`StreamRegistry::set_whole_bytes`]); the budget's floor warning is returned in
//! [`WantedStats::floor_warning`] for the host to log.

use std::collections::HashMap;
use std::hash::BuildHasher;

use super::budget::TextureBudget;
use super::residency::{Residency, ResidencyChange, WantedCase, WantedMip};

/// A streamed texture's handle, assigned by [`StreamRegistry::insert`].
pub type TextureHandle = u32;

/// The frame counts the registry's rules read (tunables `texture.stream.demote_after_frames`,
/// `texture.stream.read_retry_frames`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StreamPolicy {
    /// `ByroRedux` `DEMOTE_AFTER_FRAMES` (TXS-WANT-005).
    pub demote_after_frames: u64,
    /// `ByroRedux` `READ_FAILURE_RETRY_FRAMES` (#7129).
    pub read_failure_retry_frames: u64,
}

impl Default for StreamPolicy {
    fn default() -> Self {
        super::default_policy()
    }
}

/// Where a streamed texture's levels come from, and its streaming state (`ByroRedux`
/// `StreamSource`; the locator itself is the host's, keyed by handle).
#[derive(Debug, Clone, PartialEq)]
pub struct StreamSource {
    /// Level 0's extent of the full chain; `width.max(height)` is the texel count the wanted-mip
    /// estimate divides by (`ByroRedux` §5.2).
    pub width: u32,
    pub height: u32,
    /// Payload bytes of each level of the full chain: the budget's unit of account
    /// (`level_bytes[l..]` is what a first resident level `l` holds).
    pub level_bytes: Vec<u64>,
    /// The wanted level and case the last `apply_wanted` set.
    pub wanted: Option<(u32, WantedCase)>,
    /// Last frame an instance wanted it (drawn or TLAS-only): the eviction order of TXS-BUD-003.
    pub last_wanted_frame: u64,
    /// Last frame a promotion of it landed (TXS-WANT-005 hysteresis).
    pub last_promoted_frame: Option<u64>,
    /// Last frame a demotion of it landed: a promotion landing within `demote_after_frames` of it
    /// is churn (TXS-TEL-002).
    pub last_demoted_frame: Option<u64>,
    /// First frame of the current run in which it was wanted coarser than it is resident.
    pub coarser_since: Option<u64>,
    /// The promotion target the budget last declined, so a decline is counted once per episode.
    pub declined_target: Option<u32>,
    /// No promotion is requested before this frame (read-failure backoff).
    pub retry_after_frame: u64,
}

impl StreamSource {
    pub fn new(width: u32, height: u32, level_bytes: Vec<u64>) -> Self {
        Self {
            width,
            height,
            level_bytes,
            wanted: None,
            last_wanted_frame: 0,
            last_promoted_frame: None,
            last_demoted_frame: None,
            coarser_since: None,
            declined_target: None,
            retry_after_frame: 0,
        }
    }

    /// Bytes resident when the first resident level is `first`.
    pub fn bytes_from(&self, first: u32) -> u64 {
        self.level_bytes.iter().skip(first as usize).sum()
    }

    /// Level 0's larger edge.
    pub fn edge(&self) -> u32 {
        self.width.max(self.height)
    }
}

#[derive(Debug, Clone)]
struct Entry {
    source: StreamSource,
    residency: Residency,
}

/// Session counts of landed residency changes (`ByroRedux` `StreamCounters`, TXS-TEL-002). Churn
/// is a promotion and a demotion of one texture landing within `demote_after_frames` of each
/// other, in either order.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct StreamCounters {
    pub promotions: u64,
    pub demotions: u64,
    pub churn: u64,
    /// Demotions the budget ordered (one per texture per pass).
    pub evictions: u64,
    /// Promotions refused because eviction could not make room.
    pub declines: u64,
    /// Bytes of new levels handed to the host for upload.
    pub uploaded_bytes: u64,
}

/// The budget could not be met by floors and whole textures alone (TXS-BUD-002), once per episode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FloorWarning {
    pub budget_bytes: u64,
    pub floor_bytes: u64,
    pub whole_bytes: u64,
    /// Queued changes and reads in flight above it.
    pub other_bytes: u64,
}

/// What one `apply_wanted` pass found.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WantedStats {
    /// Streamed textures resident coarser than they are wanted.
    pub deficits: u32,
    /// Promotion requests queued for the host, in priority order.
    pub requests: u32,
    /// Demotions queued this pass (hysteresis and budget).
    pub demotions: u32,
    /// Of those, demotions the budget ordered (TXS-BUD-003).
    pub evictions: u32,
    /// Promotions the budget declined this pass (TXS-BUD-004).
    pub declines: u32,
    /// Set on the first pass of an over-budget episode the floors alone can't meet.
    pub floor_warning: Option<FloorWarning>,
}

/// A promotion whose levels the host must read: chain levels from `target` down to the end of the
/// chain, handed back to [`StreamRegistry::queue_promotion_bytes`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PromotionRequest {
    pub handle: TextureHandle,
    pub target: u32,
}

/// What [`StreamRegistry::queue_promotion_bytes`] did with a read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromotionLanding {
    /// The promotion is queued for upload.
    Queued,
    /// Nothing is left to do: the handle was released, or it already holds the target.
    NothingToDo,
    /// The bytes cannot supply the levels the promotion uploads. The texture backs off like a
    /// failed read.
    Unusable,
}

/// One chain level's bytes for upload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LevelUpload {
    /// Chain level (0 = the full chain's level 0).
    pub level: u32,
    pub bytes: Vec<u8>,
}

/// A queued residency change (`ByroRedux` `PendingDdsUpload` with a `change`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingChange {
    pub handle: TextureHandle,
    pub change: ResidencyChange,
    /// The uploaded levels `[new_first, old_first)`, finest first; empty for a demotion.
    pub upload: Vec<LevelUpload>,
    /// Bytes this change stages (the per-frame cap's unit).
    pub staged_bytes: u64,
}

/// One streamed texture as the budget pass sees it (`spend_budget`).
#[derive(Debug, Clone, Copy)]
struct BudgetRow {
    handle: TextureHandle,
    /// First resident level once every queued change has landed.
    cur: u32,
    floor_first: u32,
    /// The level the wanted pass wants (the floor when nothing wants it).
    wanted: u32,
    last_wanted: u64,
    /// A change is already queued: its bytes count, but it cannot be moved.
    locked: bool,
    /// Promoted within the hysteresis window: evicted only after every texture outside the window.
    recent: bool,
    /// The pass lowered `cur` (a demotion to queue).
    demoted: bool,
}

impl BudgetRow {
    /// Rows equal on this give up levels together, one each in turn; a smaller key gives up all it
    /// can first (TXS-BUD-003).
    fn eviction_key(&self) -> (bool, u64) {
        (self.recent, self.last_wanted)
    }
}

/// The rows `eligible` admits, in TXS-BUD-003's order: outside the hysteresis window first, then
/// oldest last-wanted frame, then handle (rows are in handle order).
fn eviction_order(rows: &[BudgetRow], eligible: impl Fn(&BudgetRow) -> bool) -> Vec<usize> {
    let mut order: Vec<usize> = (0..rows.len()).filter(|&i| eligible(&rows[i])).collect();
    order.sort_unstable_by_key(|&i| (rows[i].eviction_key(), i));
    order
}

/// Hands out evictions over an [`eviction_order`] one level at a time. It drains one tie set
/// (equal [`BudgetRow::eviction_key`]) before the next: its levels finer than wanted first, then
/// wanted ones, and in each of those two stages every member gives up a level before any gives
/// up a second. It keeps its place between calls.
struct EvictionCursor {
    order: Vec<usize>,
    /// The tie set being drained is `order[start..end]`.
    start: usize,
    end: usize,
    /// `false` while the set gives up surplus, `true` for wanted levels.
    wanted_stage: bool,
    /// The next member of the current round.
    at: usize,
    /// The current round has taken a level, so another round follows it.
    took: bool,
}

impl EvictionCursor {
    fn new(order: Vec<usize>) -> Self {
        Self { order, start: 0, end: 0, wanted_stage: false, at: 0, took: false }
    }

    /// The row that gives up its finest level next, `None` once every row in the order is at its
    /// floor. The caller must lower that row's `cur`.
    fn next(&mut self, rows: &[BudgetRow]) -> Option<usize> {
        loop {
            while self.at < self.end {
                let i = self.order[self.at];
                self.at += 1;
                let limit = if self.wanted_stage { rows[i].floor_first } else { rows[i].wanted };
                if rows[i].cur < limit {
                    self.took = true;
                    return Some(i);
                }
            }
            if self.took {
                self.took = false;
            } else if !self.wanted_stage && self.start < self.end {
                self.wanted_stage = true;
            } else {
                let key = rows[*self.order.get(self.end)?].eviction_key();
                self.start = self.end;
                self.end += self.order[self.start..].iter().take_while(|&&i| rows[i].eviction_key() == key).count();
                self.wanted_stage = false;
            }
            self.at = self.start;
        }
    }
}

/// The rows a promotion may take from: [`eviction_order`] over the unlocked textures outside the
/// window, from which each promotion may use the prefix last wanted strictly before it
/// (TXS-BUD-004).
struct FundingPool {
    /// `above_floor[n]`: the bytes the first `n` rows held above their floors.
    above_floor: Vec<u64>,
    cursor: EvictionCursor,
    /// Bytes funding has taken so far, all from the front of the order.
    taken: u64,
}

impl FundingPool {
    fn new(rows: &[BudgetRow], bytes_from: impl Fn(&BudgetRow, u32) -> u64) -> Self {
        let order = eviction_order(rows, |row| !row.locked && !row.recent && row.cur < row.floor_first);
        let mut total = 0;
        let above_floor = std::iter::once(0)
            .chain(order.iter().map(|&i| {
                total += bytes_from(&rows[i], rows[i].cur) - bytes_from(&rows[i], rows[i].floor_first);
                total
            }))
            .collect();
        Self { above_floor, cursor: EvictionCursor::new(order), taken: 0 }
    }

    /// Bytes still to be had from textures last wanted before `last_wanted`.
    fn available_before(&self, rows: &[BudgetRow], last_wanted: u64) -> u64 {
        let older = self.cursor.order.partition_point(|&i| rows[i].last_wanted < last_wanted);
        self.above_floor[older].saturating_sub(self.taken)
    }
}

/// A promotion candidate: case, deficit, distance, handle, target.
type Candidate = (WantedCase, u32, f32, TextureHandle, u32);

/// Every streamed texture and its streaming state.
#[derive(Debug, Default)]
pub struct StreamRegistry {
    /// By handle. Handles are never reused, so a late read can't land on another texture.
    entries: Vec<Option<Entry>>,
    /// Bytes of **whole** (unstreamed) textures, counted against the budget.
    whole_bytes: u64,
    /// Queued promotions and demotions, in queue order.
    pending: Vec<PendingChange>,
    /// Promotions waiting for the host to read their levels, priority order.
    promotion_requests: Vec<(TextureHandle, u32)>,
    /// Promotions the host is reading, and their targets (TXS-BUD-008).
    reads_in_flight: HashMap<TextureHandle, u32>,
    counters: StreamCounters,
    current_frame: u64,
    budget: Option<TextureBudget>,
    budget_scratch: Vec<BudgetRow>,
    budget_floor_warned: bool,
    policy: StreamPolicy,
    peak_resident_bytes: u64,
}

impl StreamRegistry {
    pub fn new(policy: StreamPolicy) -> Self {
        Self { policy, ..Self::default() }
    }

    pub fn policy(&self) -> StreamPolicy {
        self.policy
    }

    pub fn set_policy(&mut self, policy: StreamPolicy) {
        self.policy = policy;
    }

    /// The frame id the hysteresis and backoff count in; the host advances it once per frame.
    pub fn set_frame(&mut self, frame: u64) {
        self.current_frame = frame;
    }

    pub fn frame(&self) -> u64 {
        self.current_frame
    }

    /// Track a streamed texture whose floor (`residency`) is resident; returns its handle.
    pub fn insert(&mut self, mut source: StreamSource, residency: Residency) -> TextureHandle {
        source.last_wanted_frame = self.current_frame;
        self.entries.push(Some(Entry { source, residency }));
        u32::try_from(self.entries.len() - 1).unwrap_or(u32::MAX)
    }

    /// The last holder released `handle` (`ByroRedux` `release_ref` + `forget_stream_source`): its
    /// queued changes, its request and the budget a read in flight holds are dropped; a late
    /// read lands as [`PromotionLanding::NothingToDo`].
    pub fn release(&mut self, handle: TextureHandle) -> bool {
        let Some(slot) = self.entries.get_mut(handle as usize) else {
            return false;
        };
        if slot.take().is_none() {
            return false;
        }
        self.pending.retain(|change| change.handle != handle);
        self.promotion_requests.retain(|&(h, _)| h != handle);
        self.reads_in_flight.remove(&handle);
        true
    }

    /// Bytes of the **whole** (unstreamed) textures the host holds.
    pub fn set_whole_bytes(&mut self, bytes: u64) {
        self.whole_bytes = bytes;
    }

    pub fn residency(&self, handle: TextureHandle) -> Option<Residency> {
        self.entry(handle).map(|e| e.residency)
    }

    pub fn source(&self, handle: TextureHandle) -> Option<&StreamSource> {
        self.entry(handle).map(|e| &e.source)
    }

    pub fn source_mut(&mut self, handle: TextureHandle) -> Option<&mut StreamSource> {
        self.entries.get_mut(handle as usize).and_then(Option::as_mut).map(|e| &mut e.source)
    }

    /// Set a residency directly (tests, and a host that rebuilt the image itself).
    pub fn set_residency(&mut self, handle: TextureHandle, residency: Residency) {
        if let Some(e) = self.entries.get_mut(handle as usize).and_then(Option::as_mut) {
            e.residency = residency;
        }
    }

    fn entry(&self, handle: TextureHandle) -> Option<&Entry> {
        self.entries.get(handle as usize).and_then(Option::as_ref)
    }

    /// Level 0's larger edge of a streamed texture, `None` for one that is not streamed (the
    /// wanted pass skips it).
    pub fn stream_width(&self, handle: TextureHandle) -> Option<u32> {
        self.entry(handle).map(|e| e.source.edge())
    }

    /// Streamed textures tracked.
    pub fn len(&self) -> usize {
        self.entries.iter().flatten().count()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn counters(&self) -> StreamCounters {
        self.counters
    }

    /// Set the texture pool budget the wanted pass spends (`None`: no budget, nothing evicted).
    pub fn set_texture_budget(&mut self, budget: Option<TextureBudget>) {
        self.budget = budget;
    }

    pub fn texture_budget(&self) -> Option<TextureBudget> {
        self.budget
    }

    /// Queued promotions and demotions.
    pub fn pending_change_count(&self) -> usize {
        self.pending.len()
    }

    /// Bytes the queued changes will stage.
    pub fn pending_upload_bytes(&self) -> u64 {
        self.pending.iter().map(|c| c.staged_bytes).sum()
    }

    /// Promotions requested and not yet taken by the host.
    pub fn promotion_request_count(&self) -> usize {
        self.promotion_requests.len()
    }

    pub fn reads_in_flight(&self) -> usize {
        self.reads_in_flight.len()
    }

    /// No promotion requested, queued or being read (queued demotions don't count): the settle
    /// clock's "idle".
    pub fn promotions_idle(&self) -> bool {
        self.promotion_requests.is_empty()
            && self.reads_in_flight.is_empty()
            && !self.pending.iter().any(|c| c.change.is_promotion())
    }

    /// Resident bytes of the streamed textures (payload), plus the whole ones.
    pub fn resident_bytes(&self) -> u64 {
        self.whole_bytes
            + self.entries.iter().flatten().map(|e| e.source.bytes_from(e.residency.first_resident)).sum::<u64>()
    }

    /// Bytes of the streamed textures' floors.
    pub fn floor_bytes(&self) -> u64 {
        self.entries.iter().flatten().map(|e| e.source.bytes_from(e.residency.floor_first)).sum()
    }

    pub fn whole_bytes(&self) -> u64 {
        self.whole_bytes
    }

    /// Session peak of [`Self::resident_bytes`], updated by [`Self::land`].
    pub fn peak_resident_bytes(&self) -> u64 {
        self.peak_resident_bytes
    }

    /// Up to `max` promotions waiting for the host to read their levels, priority first. Each one
    /// returned counts against the budget from here (TXS-BUD-008) until the host reports it back,
    /// through [`Self::queue_promotion_bytes`] or [`Self::note_promotion_read_failed`], or the
    /// texture is released.
    pub fn take_promotion_requests(&mut self, max: usize) -> Vec<PromotionRequest> {
        let take = max.min(self.promotion_requests.len());
        let taken: Vec<(TextureHandle, u32)> = self.promotion_requests.drain(..take).collect();
        taken
            .into_iter()
            .filter_map(|(handle, target)| {
                self.entry(handle)?;
                self.reads_in_flight.insert(handle, target);
                Some(PromotionRequest { handle, target })
            })
            .collect()
    }

    /// Apply this frame's wanted mips (`ByroRedux` §5-§7). Every streamed texture absent from
    /// `wanted` is wanted at its floor (TXS-WANT-003). A texture wanted finer than it is resident
    /// becomes a promotion request, ordered drawn before TLAS-only before neither, then larger
    /// deficit, then nearer (TXS-WANT-004); the list replaces last frame's. One wanted coarser for
    /// `demote_after_frames` frames, and as long after its last promotion, is demoted
    /// (TXS-WANT-005). A texture with a change already queued, or a promotion the host is still
    /// reading, waits.
    ///
    /// With a texture budget set the same pass spends it: over budget it demotes one level at a
    /// time in TXS-BUD-003's order, and a promotion that does not fit takes only from textures
    /// wanted strictly before it and is declined, evicting nothing, when they cannot make room
    /// (TXS-BUD-004).
    // The source's if-chain is kept as written (port fidelity).
    #[allow(clippy::comparison_chain)]
    pub fn apply_wanted<S: BuildHasher>(&mut self, wanted: &HashMap<TextureHandle, WantedMip, S>) -> WantedStats {
        let frame = self.current_frame;
        let window = self.policy.demote_after_frames;
        // The level each texture with a change on the way will be left at: queued for upload, or
        // still being read by the host (TXS-BUD-008).
        let changing: HashMap<TextureHandle, u32> = self
            .pending
            .iter()
            .map(|c| (c.handle, c.change.new_first))
            .chain(self.reads_in_flight.iter().map(|(&handle, &target)| (handle, target)))
            .collect();
        let mut stats = WantedStats::default();
        let mut candidates: Vec<Candidate> = Vec::new();
        let mut demotions = Vec::new();
        for (index, slot) in self.entries.iter_mut().enumerate() {
            let Some(Entry { source, residency: r }) = slot else {
                continue;
            };
            let handle = u32::try_from(index).unwrap_or(u32::MAX);
            let w = wanted.get(&handle).copied().unwrap_or(WantedMip {
                level: r.floor_first,
                case: WantedCase::Neither,
                distance: f32::INFINITY,
            });
            let target = w.level.clamp(r.finest, r.floor_first);
            source.wanted = Some((target, w.case));
            if w.case != WantedCase::Neither {
                source.last_wanted_frame = frame;
            }
            if target < r.first_resident {
                stats.deficits += 1;
                source.coarser_since = None;
                if !changing.contains_key(&handle) && frame >= source.retry_after_frame {
                    candidates.push((w.case, r.first_resident - target, w.distance, handle, target));
                }
            } else if target > r.first_resident {
                source.declined_target = None;
                let since = *source.coarser_since.get_or_insert(frame);
                let settled = frame.wrapping_sub(since) >= window
                    && source.last_promoted_frame.is_none_or(|promoted| frame.wrapping_sub(promoted) >= window);
                if settled && !changing.contains_key(&handle) {
                    demotions.push((handle, target));
                    source.coarser_since = None;
                }
            } else {
                source.declined_target = None;
                source.coarser_since = None;
            }
        }
        candidates.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)).then(a.2.total_cmp(&b.2)));
        let mut budget_demotions = Vec::new();
        if let Some(budget) = self.budget {
            self.spend_budget(budget.bytes, &changing, &mut candidates, &mut budget_demotions, &mut stats);
        }
        stats.requests = u32::try_from(candidates.len()).unwrap_or(u32::MAX);
        self.promotion_requests = candidates.into_iter().map(|(_, _, _, handle, target)| (handle, target)).collect();
        demotions.retain(|(handle, _)| !budget_demotions.iter().any(|(b, _)| b == handle));
        for (handle, target) in budget_demotions {
            if self.queue_demotion(handle, target) {
                stats.demotions += 1;
                stats.evictions += 1;
                self.counters.evictions += 1;
            }
        }
        for (handle, target) in demotions {
            if self.queue_demotion(handle, target) {
                stats.demotions += 1;
            }
        }
        stats
    }

    /// TXS-BUD-002…004 — spend the texture budget on this frame's plan. `changing` maps a handle
    /// with a change queued, or a promotion being read, to the first level that change leaves
    /// resident; those rows count their bytes but cannot be reordered.
    ///
    /// Both passes take one level at a time in TXS-BUD-003's order ([`EvictionCursor`]).
    /// 1. Over budget: take levels until the plan fits or every unlocked texture is at its floor.
    /// 2. Each promotion candidate, in queue order: kept if it fits; else made to fit by taking
    ///    from textures outside the window that were last wanted strictly before it; else dropped
    ///    from the queue, evicting nothing, and counted as declined once per episode.
    // One function as in the source, so the port stays line-for-line comparable.
    #[allow(clippy::too_many_lines)]
    fn spend_budget(
        &mut self,
        budget: u64,
        changing: &HashMap<TextureHandle, u32>,
        candidates: &mut Vec<Candidate>,
        demotions: &mut Vec<(TextureHandle, u32)>,
        stats: &mut WantedStats,
    ) {
        let frame = self.current_frame;
        let window = self.policy.demote_after_frames;
        let mut rows = std::mem::take(&mut self.budget_scratch);
        rows.clear();
        let whole_bytes = self.whole_bytes;
        for (index, entry) in self.entries.iter().enumerate() {
            let Some(Entry { source, residency: r }) = entry else {
                continue;
            };
            let handle = u32::try_from(index).unwrap_or(u32::MAX);
            rows.push(BudgetRow {
                handle,
                cur: changing.get(&handle).copied().unwrap_or(r.first_resident),
                floor_first: r.floor_first,
                wanted: source.wanted.map_or(r.floor_first, |(level, _)| level.min(r.floor_first)),
                last_wanted: source.last_wanted_frame,
                locked: changing.contains_key(&handle),
                recent: source.last_promoted_frame.is_some_and(|promoted| frame.wrapping_sub(promoted) < window),
                demoted: false,
            });
        }
        // Rows are built in handle order already (dense entries).
        let entries = &self.entries;
        let source_of = |row: &BudgetRow| entries[row.handle as usize].as_ref().map(|e| &e.source);
        let level_bytes =
            |row: &BudgetRow| -> u64 { source_of(row).and_then(|s| s.level_bytes.get(row.cur as usize)).copied().unwrap_or(0) };
        let bytes_from = |row: &BudgetRow, first: u32| -> u64 { source_of(row).map_or(0, |s| s.bytes_from(first)) };
        let mut projected: u64 = whole_bytes + rows.iter().map(|row| bytes_from(row, row.cur)).sum::<u64>();
        // Take `row`'s finest planned level out of `projected`.
        let drop_level = |row: &mut BudgetRow, projected: &mut u64| {
            *projected = projected.saturating_sub(level_bytes(row));
            row.cur += 1;
            row.demoted = true;
        };

        if projected > budget {
            let mut cursor = EvictionCursor::new(eviction_order(&rows, |row| !row.locked && row.cur < row.floor_first));
            while projected > budget {
                let Some(i) = cursor.next(&rows) else {
                    break;
                };
                drop_level(&mut rows[i], &mut projected);
            }
            if projected > budget {
                if !self.budget_floor_warned {
                    self.budget_floor_warned = true;
                    let floors: u64 = rows.iter().map(|row| bytes_from(row, row.floor_first)).sum();
                    stats.floor_warning = Some(FloorWarning {
                        budget_bytes: budget,
                        floor_bytes: floors,
                        whole_bytes,
                        other_bytes: projected.saturating_sub(floors + whole_bytes),
                    });
                }
            } else {
                self.budget_floor_warned = false;
            }
        } else {
            self.budget_floor_warned = false;
        }

        // Promotions, in queue order.
        let mut declined: Vec<(TextureHandle, u32)> = Vec::new();
        let mut pool: Option<FundingPool> = None;
        let mut kept = Vec::with_capacity(candidates.len());
        for candidate in candidates.drain(..) {
            let (_, _, _, handle, target) = candidate;
            let Ok(i) = rows.binary_search_by_key(&handle, |row| row.handle) else {
                continue;
            };
            if rows[i].demoted || rows[i].locked || target >= rows[i].cur {
                continue;
            }
            let delta = bytes_from(&rows[i], target) - bytes_from(&rows[i], rows[i].cur);
            if projected + delta > budget {
                let pool = pool.get_or_insert_with(|| FundingPool::new(&rows, bytes_from));
                let need = projected + delta - budget;
                if pool.available_before(&rows, rows[i].last_wanted) < need {
                    declined.push((handle, target));
                    continue;
                }
                let goal = budget.saturating_sub(delta);
                while projected > goal {
                    let Some(j) = pool.cursor.next(&rows) else {
                        break;
                    };
                    let before = projected;
                    drop_level(&mut rows[j], &mut projected);
                    pool.taken += before - projected;
                }
            }
            projected += delta;
            rows[i].cur = target;
            kept.push(candidate);
        }
        *candidates = kept;

        for (handle, target) in declined {
            if let Some(source) = self.source_mut(handle)
                && source.declined_target != Some(target)
            {
                source.declined_target = Some(target);
                stats.declines += 1;
                self.counters.declines += 1;
            }
        }
        demotions.extend(rows.iter().filter(|row| row.demoted).map(|row| (row.handle, row.cur)));
        self.budget_scratch = rows;
    }

    /// Queue a demotion of a streamed texture to first resident level `target` (never coarser than
    /// its floor). A demotion uploads nothing. `false` when the handle is not streamed or nothing
    /// would move.
    pub fn queue_demotion(&mut self, handle: TextureHandle, target: u32) -> bool {
        let Some(entry) = self.entry(handle) else {
            return false;
        };
        if target <= entry.residency.first_resident {
            return false;
        }
        self.queue_residency_change(handle, target, Vec::new()).is_some()
    }

    /// Queue the change to `target` planned against the entry's current residency, carrying the
    /// uploaded levels. `None` when nothing moves or `levels` can't supply the upload (each level
    /// of `[new_first, old_first)` must be present at its exact byte length).
    fn queue_residency_change(
        &mut self,
        handle: TextureHandle,
        target: u32,
        mut levels: Vec<LevelUpload>,
    ) -> Option<ResidencyChange> {
        let entry = self.entry(handle)?;
        let change = entry.residency.plan(target)?;
        let need = change.upload_levels();
        levels.retain(|l| need.contains(&l.level));
        levels.sort_by_key(|l| l.level);
        let complete = levels.len() == need.len()
            && levels.iter().zip(need.clone()).all(|(l, level)| {
                l.level == level
                    && entry.source.level_bytes.get(level as usize).is_some_and(|&n| n == l.bytes.len() as u64)
            });
        if !complete {
            return None;
        }
        let staged_bytes = levels.iter().map(|l| l.bytes.len() as u64).sum();
        self.pending.push(PendingChange { handle, change, upload: levels, staged_bytes });
        Some(change)
    }

    /// Queue the change a [`PromotionRequest`] asked for, from the levels the host read (chain
    /// levels from the request's target down; any extra coarser levels are ignored).
    /// [`PromotionLanding::NothingToDo`] when the handle was released or already holds the target;
    /// [`PromotionLanding::Unusable`] when the bytes do not cover it, which backs the texture off
    /// like a failed read. Whatever the outcome, the read is no longer in flight.
    pub fn queue_promotion_bytes(
        &mut self,
        handle: TextureHandle,
        target: u32,
        levels: Vec<LevelUpload>,
    ) -> PromotionLanding {
        self.reads_in_flight.remove(&handle);
        let moves = self.entry(handle).is_some_and(|e| e.residency.plan(target).is_some_and(|c| c.is_promotion()));
        if !moves {
            return PromotionLanding::NothingToDo;
        }
        if self.queue_residency_change(handle, target, levels).is_some() {
            PromotionLanding::Queued
        } else {
            self.note_promotion_read_failed(handle);
            PromotionLanding::Unusable
        }
    }

    /// The host's read for a promotion of `handle` failed: it is not requested again for
    /// `read_failure_retry_frames` frames, instead of being re-read every frame it stays wanted.
    pub fn note_promotion_read_failed(&mut self, handle: TextureHandle) {
        self.reads_in_flight.remove(&handle);
        let retry = self.current_frame.wrapping_add(self.policy.read_failure_retry_frames);
        if let Some(source) = self.source_mut(handle) {
            source.retry_after_frame = retry;
        }
    }

    /// Take queued changes in queue order, staging at most `max_bytes` and at most `max_changes`
    /// changes (at least one: an oversized upload cannot be split) (`ByroRedux`
    /// `flush_pending_promotions`, TXS-BUD-006). The host lands each with [`Self::land`] before it
    /// installs the new image.
    pub fn take_changes(&mut self, max_bytes: u64, max_changes: usize) -> Vec<PendingChange> {
        let take = promotion_take_count(&self.pending, max_bytes, max_changes);
        self.pending.drain(..take).collect()
    }

    /// Land `change` on `handle`'s residency (`ByroRedux` `land_change` + `note_change_landed`):
    /// `false` (stale, or released) means the host must not install the image.
    pub fn land(&mut self, handle: TextureHandle, change: ResidencyChange) -> bool {
        let landed = super::residency::land_change(
            self.entries.get_mut(handle as usize).and_then(Option::as_mut).map(|e| &mut e.residency),
            change,
        );
        if landed {
            self.note_change_landed(handle, change);
            self.peak_resident_bytes = self.peak_resident_bytes.max(self.resident_bytes());
        }
        landed
    }

    /// Record a residency change that just landed: the hysteresis frames `apply_wanted` reads
    /// (TXS-WANT-005) and the session counters (TXS-TEL-002).
    pub fn note_change_landed(&mut self, handle: TextureHandle, change: ResidencyChange) {
        let frame = self.current_frame;
        let window = self.policy.demote_after_frames;
        let within = |other: Option<u64>| other.is_some_and(|other| frame.wrapping_sub(other) < window);
        let counters = &mut self.counters;
        let source = self.entries.get_mut(handle as usize).and_then(Option::as_mut).map(|e| &mut e.source);
        if change.is_promotion() {
            counters.promotions += 1;
            if let Some(source) = source {
                counters.churn += u64::from(within(source.last_demoted_frame));
                counters.uploaded_bytes += change.upload_levels().map(|l| source.level_bytes[l as usize]).sum::<u64>();
                source.last_promoted_frame = Some(frame);
            }
        } else {
            counters.demotions += 1;
            if let Some(source) = source {
                counters.churn += u64::from(within(source.last_promoted_frame));
                source.last_demoted_frame = Some(frame);
            }
        }
    }

    /// Bytes the plan accounts for once everything queued has landed: each streamed texture at its
    /// queued level, else its resident one (`ByroRedux` test helper `planned_bytes`).
    pub fn planned_bytes(&self) -> u64 {
        let queued: HashMap<TextureHandle, u32> = self.pending.iter().map(|c| (c.handle, c.change.new_first)).collect();
        self.entries
            .iter()
            .enumerate()
            .filter_map(|(i, e)| {
                let e = e.as_ref()?;
                let handle = u32::try_from(i).ok()?;
                Some(e.source.bytes_from(queued.get(&handle).copied().unwrap_or(e.residency.first_resident)))
            })
            .sum()
    }

    /// `(handle, new_first)` of every queued change, queue order.
    pub fn queued_targets(&self) -> Vec<(TextureHandle, u32)> {
        self.pending.iter().map(|c| (c.handle, c.change.new_first)).collect()
    }

    /// The promotion requests not yet taken, priority order.
    pub fn promotion_requests(&self) -> &[(TextureHandle, u32)] {
        &self.promotion_requests
    }

    /// Whether the floors-alone warning is latched for the current episode.
    pub fn budget_floor_warned(&self) -> bool {
        self.budget_floor_warned
    }
}

/// How many queued changes one flush takes: in order while their staged bytes fit `max_bytes` and
/// their count `max_changes`, and always at least one (`ByroRedux` `promotion_take_count`).
pub fn promotion_take_count(pending: &[PendingChange], max_bytes: u64, max_changes: usize) -> usize {
    let mut bytes: u64 = 0;
    let mut take = 0;
    for change in pending {
        if take > 0 && (take >= max_changes || bytes.saturating_add(change.staged_bytes) > max_bytes) {
            break;
        }
        bytes = bytes.saturating_add(change.staged_bytes);
        take += 1;
    }
    take
}

#[cfg(test)]
mod tests;
