//! Off-mesh links the bake finds by itself (nav.md "Links", NV9b): what a class's moves can cross
//! ([`TraverseEnvelope`]), the generator's settings ([`LinkRules`]), what a baked link is
//! ([`BakedLink`]) and why a place got none ([`LinkRefusal`], [`LinkReport`]).

use glam::Vec3;
use serde::{Deserialize, Serialize};

use crate::{AreaId, NavLinkId, TraverseKind};

/// What one mover class can cross, meters. All zero ([`TraverseEnvelope::NONE`]): no links.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TraverseEnvelope {
    /// Rise of a ledge it climbs onto: lowest, highest. A ledge below the band has no move.
    pub mantle: (f32, f32),
    /// Rise of a thin obstacle it vaults: lowest, highest.
    pub vault: (f32, f32),
    /// Deepest obstacle vaulted, and the clear run-out needed past its lip.
    pub vault_depth: f32,
    pub vault_room: f32,
    /// Deepest fall taken on purpose.
    pub max_drop: f32,
    /// Widest gap jumped, lip to lip, onto ground within a step of the same height.
    pub max_jump_gap: f32,
    /// Headroom a jump needs over standing height.
    pub jump_rise: f32,
}

impl TraverseEnvelope {
    pub const NONE: Self = Self {
        mantle: (0.0, 0.0),
        vault: (0.0, 0.0),
        vault_depth: 0.0,
        vault_room: 0.0,
        max_drop: 0.0,
        max_jump_gap: 0.0,
        jump_rise: 0.0,
    };

    pub fn is_none(&self) -> bool {
        self.mantle.1 <= 0.0
            && self.vault.1 <= 0.0
            && self.max_drop <= 0.0
            && self.max_jump_gap <= 0.0
    }
}

/// How the bake looks for a class's links. Part of the class, so of every tile's input hash.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct LinkRules {
    pub envelope: TraverseEnvelope,
    /// Distance between samples along a mesh edge.
    pub spacing_m: f32,
    /// Two links of one kind whose ends are both this close are one.
    pub dedupe_m: f32,
    pub max_per_tile: u32,
    /// The links' area: their cost per meter in a class's filter.
    pub area: AreaId,
}

impl LinkRules {
    /// No links.
    pub const NONE: Self = Self {
        envelope: TraverseEnvelope::NONE,
        spacing_m: 1.0,
        dedupe_m: 0.0,
        max_per_tile: 0,
        area: AreaId::NULL,
    };

    pub fn is_none(&self) -> bool {
        self.max_per_tile == 0 || self.envelope.is_none()
    }
}

impl Default for LinkRules {
    fn default() -> Self {
        Self::NONE
    }
}

/// One generated link, one way from `a` to `b`, region-local meters. The way back is its own link.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct BakedLink {
    pub id: NavLinkId,
    pub kind: TraverseKind,
    pub a: Vec3,
    pub b: Vec3,
}

impl BakedLink {
    /// The id is a hash of the kind and both ends (1 mm), so a re-bake keeps it.
    pub fn new(kind: TraverseKind, a: Vec3, b: Vec3) -> Self {
        let mut h = blake3::Hasher::new();
        h.update(&[kind.code()]);
        for c in a.to_array().into_iter().chain(b.to_array()) {
            #[allow(clippy::cast_possible_truncation, reason = "region-local mm fit i32")]
            h.update(&((c * 1000.0).round() as i32).to_le_bytes());
        }
        let b8 = h.finalize().as_bytes()[..8]
            .try_into()
            .expect("8 of 32 bytes");
        Self {
            id: NavLinkId(u64::from_le_bytes(b8)),
            kind,
            a,
            b,
        }
    }
}

/// Why a ledge, wall or gap beside the mesh got no link.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum LinkRefusal {
    /// The rise is above every move's band.
    TooHigh,
    /// The rise is above a step but below every move's band.
    TooLow,
    /// The fall is deeper than the class takes.
    TooDeep,
    /// Nothing to land on, too steep, or too narrow for the body.
    NoLanding,
    /// Something is in the body's way: a ceiling, a wall behind a vault.
    Blocked,
    /// Another link of that kind has the same ends.
    Duplicate,
    /// The tile already has its most links.
    TileFull,
}

/// What the generator did in one tile, for debug draw and counts. Never stored.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LinkReport {
    pub links: Vec<BakedLink>,
    /// Where it looked and why there is no link (region-local start point).
    pub refused: Vec<(Vec3, LinkRefusal)>,
}

impl LinkReport {
    pub fn count(&self, why: LinkRefusal) -> usize {
        self.refused.iter().filter(|r| r.1 == why).count()
    }
}
