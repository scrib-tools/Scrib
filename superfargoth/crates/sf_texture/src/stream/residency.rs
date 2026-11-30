//! Which levels of a streamable texture's mip chain are on the GPU, and the plan that moves them.
//!
//! Ported from `ByroRedux` `crates/renderer/src/texture_registry/residency.rs` (MIT, commit
//! `f7da2b3d6bdee6e9ba92615e474e1bbd3f8fbec2`; design `docs/engine/texture-streaming.md` §3).
//! Pure bookkeeping, so the rules are testable without a device; the Bevy plugin executes a plan.
//! Changes against the source: the floor edge is a parameter (tunable `texture.stream.floor_px`),
//! a [`Residency`] also carries the finest level the load-time cap allows ([`Residency::finest`]),
//! and the level copies are plain `(src, dst, extent)` rows instead of `vk::ImageCopy`.

use std::ops::Range;

/// The first level of the floor of a `width × height` chain of `mip_count` levels under a floor
/// edge of `floor_px` texels, or `None` when the texture is **whole** (not streamable): a single
/// level, or a level 0 already within the floor edge. A truncated chain whose smallest level is
/// still above the edge floors at that smallest level.
pub fn floor_first_level(width: u32, height: u32, mip_count: u32, floor_px: u32) -> Option<u32> {
    if mip_count <= 1 {
        return None;
    }
    let edge = width.max(height).max(1);
    let mut level = 0;
    while level + 1 < mip_count && (edge >> level).max(1) > floor_px {
        level += 1;
    }
    (level > 0).then_some(level)
}

/// Which instances set a texture's wanted mip (`ByroRedux` TXS-WANT-002): one drawn by raster, only
/// ones seen by secondary rays (reflections, GI; `ByroRedux`'s TLAS), or none. The order is the
/// promotion priority (TXS-WANT-004).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum WantedCase {
    Drawn,
    TlasOnly,
    Neither,
}

/// The finest level a texture is wanted at this frame, why, and the distance to its nearest
/// wanting instance (the queue's last tie-break).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WantedMip {
    pub level: u32,
    pub case: WantedCase,
    pub distance: f32,
}

/// The resident range `[first_resident, mip_count)` of one streamable texture. `first_resident`
/// never rises above `floor_first` (the floor is always resident while the texture has a holder)
/// and never goes below `finest` (the load-time size cap).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Residency {
    pub mip_count: u32,
    pub floor_first: u32,
    pub first_resident: u32,
    /// Bytes the floor levels hold (never evicted, TXS-BUD-002).
    pub floor_bytes: u64,
    /// The finest level the load-time size cap allows (0: uncapped). Ours, not `ByroRedux`'s.
    pub finest: u32,
}

impl Residency {
    /// A texture that has just had its floor uploaded.
    pub fn at_floor(mip_count: u32, floor_first: u32, floor_bytes: u64) -> Self {
        Self { mip_count, floor_first, first_resident: floor_first, floor_bytes, finest: 0 }
    }

    /// The same with a load-time cap: no level finer than `finest` is ever planned.
    #[must_use]
    pub fn capped(mut self, finest: u32) -> Self {
        self.finest = finest.min(self.floor_first);
        self
    }

    /// Levels in the image, which is also what its view spans (TXS-RES-003: no view addresses a
    /// non-resident level).
    pub fn resident_levels(&self) -> u32 {
        self.mip_count - self.first_resident
    }

    /// The change that makes `target` the first resident level, clamped to
    /// `[finest, floor_first]`, or `None` when nothing would move.
    pub fn plan(&self, target: u32) -> Option<ResidencyChange> {
        let new_first = target.clamp(self.finest, self.floor_first);
        (new_first != self.first_resident).then_some(ResidencyChange {
            mip_count: self.mip_count,
            old_first: self.first_resident,
            new_first,
        })
    }

    /// The residency after `change` lands. A change planned against another state (stale by the
    /// time it flushes) is refused.
    pub fn apply(&mut self, change: ResidencyChange) -> bool {
        if change.old_first != self.first_resident || change.mip_count != self.mip_count {
            return false;
        }
        self.first_resident = change.new_first;
        true
    }
}

/// `ByroRedux` #6738: the handles that already have a residency change staged in the current flush
/// batch; the second change for a handle is stale and replans on a later frame.
#[derive(Default, Debug)]
pub struct StagedChanges(std::collections::HashSet<u32>);

impl StagedChanges {
    /// `true` for the first change claimed for `handle` in this batch.
    pub fn claim(&mut self, handle: u32) -> bool {
        self.0.insert(handle)
    }
}

/// Install-time half of the same rule: land `change` on the entry's residency, or refuse it. A
/// refusal means the freshly built image must be dropped instead of installed.
pub fn land_change(residency: Option<&mut Residency>, change: ResidencyChange) -> bool {
    residency.is_some_and(|residency| residency.apply(change))
}

/// One promotion (`new_first < old_first`) or demotion (`new_first > old_first`): a new image of
/// levels `[new_first, mip_count)` replaces the image of `[old_first, mip_count)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResidencyChange {
    pub mip_count: u32,
    pub old_first: u32,
    pub new_first: u32,
}

/// One GPU level copy of a residency change (`ByroRedux`: a `vk::ImageCopy` region).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LevelCopy {
    /// Level of the old image.
    pub src_level: u32,
    /// Level of the new image.
    pub dst_level: u32,
    pub width: u32,
    pub height: u32,
}

impl ResidencyChange {
    pub fn is_promotion(&self) -> bool {
        self.new_first < self.old_first
    }

    /// Chain levels uploaded from staging: `[new_first, old_first)` for a promotion, none for a
    /// demotion.
    pub fn upload_levels(&self) -> Range<u32> {
        if self.is_promotion() { self.new_first..self.old_first } else { self.new_first..self.new_first }
    }

    /// Chain levels both images hold, copied from the old one on the GPU.
    pub fn shared_levels(&self) -> Range<u32> {
        self.old_first.max(self.new_first)..self.mip_count
    }

    /// Copy regions for the shared levels: chain level `L` is level `L - old_first` of the old
    /// image and `L - new_first` of the new one. `width × height` is the chain's level-0 extent.
    pub fn level_copies(&self, width: u32, height: u32) -> Vec<LevelCopy> {
        self.shared_levels()
            .map(|level| LevelCopy {
                src_level: level - self.old_first,
                dst_level: level - self.new_first,
                width: (width >> level).max(1),
                height: (height >> level).max(1),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EDGE: u32 = 256;

    #[test]
    fn floor_rule_streams_only_chains_above_the_edge() {
        // 2048² full chain: levels 2048..1; the 256-px level is 3.
        assert_eq!(floor_first_level(2048, 2048, 12, EDGE), Some(3));
        // Non-square: the larger edge decides (4096×512 → 256 at level 4).
        assert_eq!(floor_first_level(4096, 512, 13, EDGE), Some(4));
        // Within the floor already, or a single level: whole.
        assert_eq!(floor_first_level(256, 256, 9, EDGE), None);
        assert_eq!(floor_first_level(2048, 2048, 1, EDGE), None);
        // A truncated chain that never reaches 256 px floors at its last level.
        assert_eq!(floor_first_level(2048, 2048, 3, EDGE), Some(2));
        // 512 px: one level above the floor.
        assert_eq!(floor_first_level(512, 512, 10, EDGE), Some(1));
    }

    #[test]
    fn plan_clamps_to_the_floor_and_skips_no_ops() {
        let r = Residency::at_floor(12, 3, 0);
        assert_eq!(r.plan(3), None, "already there");
        assert_eq!(r.plan(9), None, "never coarser than the floor");
        let promote = r.plan(0).expect("promotion");
        assert!(promote.is_promotion());
        assert_eq!(promote.upload_levels(), 0..3);
        assert_eq!(promote.shared_levels(), 3..12);
    }

    /// Ours: the load-time cap bounds the finest level a plan reaches.
    #[test]
    fn plan_never_goes_finer_than_the_load_cap() {
        let r = Residency::at_floor(12, 3, 0).capped(1);
        assert_eq!(r.plan(0).map(|c| c.new_first), Some(1));
        let at_cap = Residency { first_resident: 1, ..r };
        assert_eq!(at_cap.plan(0), None);
        assert_eq!(Residency::at_floor(12, 3, 0).capped(7).finest, 3, "a cap past the floor is the floor");
    }

    /// `ByroRedux` #6738 — one handle may stage only one change per flush batch, and an install
    /// that finds the residency moved underneath it is refused rather than applied on top.
    #[test]
    fn a_second_change_for_one_handle_is_refused_in_the_batch_and_at_install() {
        let mut staged = StagedChanges::default();
        assert!(staged.claim(7));
        assert!(!staged.claim(7), "the second change for handle 7 is stale");
        assert!(staged.claim(8), "another handle is independent");

        let mut r = Residency::at_floor(12, 3, 0);
        let promote = r.plan(1).expect("promotion planned against level 3");
        let other = r.plan(2).expect("a second change planned against level 3");
        assert!(land_change(Some(&mut r), promote));
        assert_eq!(r.first_resident, 1);
        assert!(!land_change(Some(&mut r), other), "planned against level 3, now at 1");
        assert_eq!(r.first_resident, 1);
        assert!(!land_change(None, promote), "no tracked residency");
    }

    #[test]
    fn a_stale_change_is_refused() {
        let mut r = Residency::at_floor(12, 3, 0);
        let first = r.plan(1).expect("promotion to 1");
        let second = r.plan(0).expect("promotion to 0, planned against the floor");
        assert!(r.apply(first));
        assert!(!r.apply(second), "planned against level 3, now at 1");
        assert_eq!(r.first_resident, 1);
    }

    /// TXS-RES-003 — after a promotion and after a demotion, the new image holds exactly the
    /// resident range: its uploaded levels and its copied levels tile `[0, levels)` of the new
    /// image once each, and every copy reads a level the old image has.
    #[test]
    fn slot_view_covers_only_resident_range() {
        let (w, h, mips) = (2048u32, 1024u32, 12u32);
        let mut r = Residency::at_floor(mips, 3, 0);
        for target in [0u32, 2, 3, 1] {
            let Some(change) = r.plan(target) else {
                continue;
            };
            let old_levels = mips - change.old_first;
            assert!(r.apply(change));
            let new_levels = mips - change.new_first;
            assert_eq!(new_levels, r.resident_levels(), "image levels == resident range");

            let mut covered = vec![0u32; new_levels as usize];
            for level in change.upload_levels() {
                covered[(level - change.new_first) as usize] += 1;
            }
            for copy in change.level_copies(w, h) {
                assert!(copy.src_level < old_levels, "{change:?}: src in old image");
                assert!(copy.dst_level < new_levels, "{change:?}: dst in new image");
                let chain_level = copy.dst_level + change.new_first;
                assert_eq!(copy.src_level + change.old_first, chain_level);
                assert_eq!(copy.width, (w >> chain_level).max(1));
                assert_eq!(copy.height, (h >> chain_level).max(1));
                covered[copy.dst_level as usize] += 1;
            }
            assert!(covered.iter().all(|&n| n == 1), "{change:?}: {covered:?}");
        }
        assert_eq!(r.first_resident, 1);
    }
}
