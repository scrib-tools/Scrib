//! Texture pool budget: one number of bytes bounds what streamed textures may keep resident.
//!
//! Ported from `ByroRedux` `crates/renderer/src/texture_registry/budget.rs` (MIT, commit
//! `f7da2b3d6bdee6e9ba92615e474e1bbd3f8fbec2`; design `docs/engine/texture-streaming.md` §7.1).
//! The arithmetic only. Changes: the fraction and the minimum are a [`BudgetPolicy`] (tunables
//! `texture.stream.budget_fraction_permille`, `texture.stream.min_budget_mib`) instead of consts;
//! their static-BLAS headroom term is a generic `headroom_bytes`; the capacity is the declared
//! device size (`texture.stream.device_mib`) because wgpu 30 has no live memory-budget query
//! ([`BudgetSource::Declared`]; theirs reads `VK_EXT_memory_budget`).

/// Where the budget came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BudgetSource {
    /// `texture.stream.budget_mib` was non-zero.
    Override,
    /// A live device budget (a backend that reports one).
    LiveBudget,
    /// The declared device size (`texture.stream.device_mib`).
    Declared,
}

impl BudgetSource {
    pub fn label(self) -> &'static str {
        match self {
            Self::Override => "override",
            Self::LiveBudget => "live device budget",
            Self::Declared => "declared device size",
        }
    }
}

/// The policy constants of the derivation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BudgetPolicy {
    /// Share of the capacity textures may use, parts per thousand (`ByroRedux` 800).
    pub fraction_permille: u64,
    /// Smallest derived budget (`ByroRedux` 128 MiB); an override is not clamped.
    pub min_bytes: u64,
}

impl Default for BudgetPolicy {
    fn default() -> Self {
        Self {
            fraction_permille: u64::from(super::BUDGET_FRACTION_PERMILLE.default_value()),
            min_bytes: u64::from(super::MIN_BUDGET_MIB.default_value()) << 20,
        }
    }
}

/// What the derivation reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BudgetInputs {
    /// The device-local capacity the fraction applies to.
    pub capacity_bytes: u64,
    /// `true` when `capacity_bytes` is a live budget.
    pub capacity_is_live: bool,
    /// Device bytes this process holds now, textures included.
    pub in_use_bytes: u64,
    /// Of those, the bytes held by texture images.
    pub texture_bytes: u64,
    /// Growth something else may still take that is not in `in_use_bytes` (`ByroRedux`: the static
    /// BLAS up to its own budget).
    pub headroom_bytes: u64,
    /// The override in bytes; 0 means derive.
    pub override_bytes: u64,
}

/// The derived budget and the terms it came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextureBudget {
    pub bytes: u64,
    pub source: BudgetSource,
    pub capacity_bytes: u64,
    /// `in_use − textures + headroom`: what the budget leaves to everything that is not a texture.
    pub reserve_bytes: u64,
}

/// `budget = F × capacity − reserve` (`ByroRedux` design §7.1), or the override.
pub fn derive_budget(input: &BudgetInputs, policy: &BudgetPolicy) -> TextureBudget {
    let reserve_bytes = input.in_use_bytes.saturating_sub(input.texture_bytes).saturating_add(input.headroom_bytes);
    if input.override_bytes > 0 {
        return TextureBudget {
            bytes: input.override_bytes,
            source: BudgetSource::Override,
            capacity_bytes: input.capacity_bytes,
            reserve_bytes,
        };
    }
    let fraction = u64::try_from(u128::from(input.capacity_bytes) * u128::from(policy.fraction_permille) / 1000)
        .unwrap_or(u64::MAX);
    TextureBudget {
        bytes: fraction.saturating_sub(reserve_bytes).max(policy.min_bytes),
        source: if input.capacity_is_live { BudgetSource::LiveBudget } else { BudgetSource::Declared },
        capacity_bytes: input.capacity_bytes,
        reserve_bytes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GIB: u64 = 1 << 30;

    fn inputs() -> BudgetInputs {
        BudgetInputs {
            capacity_bytes: 12 * GIB,
            capacity_is_live: true,
            in_use_bytes: 4 * GIB,
            texture_bytes: GIB,
            headroom_bytes: GIB / 2,
            override_bytes: 0,
        }
    }

    fn policy() -> BudgetPolicy {
        BudgetPolicy { fraction_permille: 800, min_bytes: 128 << 20 }
    }

    /// Q4 — a fraction of the live budget, less what is not a texture.
    #[test]
    fn budget_is_a_fraction_of_capacity_less_the_non_texture_reserve() {
        let b = derive_budget(&inputs(), &policy());
        // reserve = (4 − 1) + 0.5 GiB; fraction = 0.8 × 12 = 9.6 GiB.
        assert_eq!(b.reserve_bytes, 3 * GIB + GIB / 2);
        assert_eq!(b.bytes, 12 * GIB * 8 / 10 - b.reserve_bytes);
        assert_eq!(b.source, BudgetSource::LiveBudget);
    }

    /// The reserve excludes the textures' own bytes: spending the budget on textures must not
    /// shrink it.
    #[test]
    fn textures_growing_do_not_shrink_their_own_budget() {
        let mut grown = inputs();
        grown.in_use_bytes += 2 * GIB;
        grown.texture_bytes += 2 * GIB;
        assert_eq!(derive_budget(&grown, &policy()), derive_budget(&inputs(), &policy()));
    }

    /// Without a live budget the declared capacity is used (theirs: the smallest heap).
    #[test]
    fn without_a_live_budget_the_declared_size_is_the_capacity() {
        let mut i = inputs();
        i.capacity_is_live = false;
        i.capacity_bytes = 6 * GIB;
        assert_eq!(derive_budget(&i, &policy()).source, BudgetSource::Declared);
    }

    /// A card with nothing left over holds at the floor instead of zero.
    #[test]
    fn a_crowded_card_holds_at_the_minimum_budget() {
        let mut i = inputs();
        i.in_use_bytes = 11 * GIB;
        i.texture_bytes = 0;
        assert_eq!(derive_budget(&i, &policy()).bytes, 128 << 20);
    }

    /// TXS-BUD-005 — the override replaces the whole expression, unclamped, so the minimum card
    /// can be emulated on the dev card.
    #[test]
    fn the_override_replaces_the_derivation() {
        let mut i = inputs();
        i.override_bytes = 64 << 20;
        let b = derive_budget(&i, &policy());
        assert_eq!((b.bytes, b.source), (64 << 20, BudgetSource::Override));
    }

    /// The policy defaults are the tunables' (`ByroRedux`'s values).
    #[test]
    fn the_default_policy_is_byroredux_s() {
        assert_eq!(BudgetPolicy::default(), policy());
    }
}
