//! The damage packet (combat.md "Damage packet", C12): a hit row splits its motion value across
//! up to [`DAMAGE_TYPES`] content damage types ([`DamageSplit`], on the row and the `Contact`),
//! and the rules answer with the damage dealt per type and the status buildup
//! ([`DamagePacket`], [`BuildupPacket`] on the `Outcome`). Ids only: the content's rules own the
//! resistances, the effects system owns the status meters.
//!
//! The capacities are Elden Ring's split (physical + up to two elements; two status buildups per
//! weapon), research `gameplay-2026-11-25/combat.md` 1.3: a packet that would hold more keeps
//! the largest entries.

use serde::{Deserialize, Serialize};
pub use sf_ids::{DamageType, StatusId};
use smallvec::{Array, SmallVec};

/// Most damage types one hit carries.
// tunables: const (capacity of the Copy split array on HitRow and Contact and of the Outcome packet)
pub const DAMAGE_TYPES: usize = 3;
/// Most status buildups one hit carries.
// tunables: const (capacity of the Outcome buildup packet's inline array)
pub const BUILDUPS: usize = 2;

/// Damage dealt per type, after the rules' armour and resistances (`Outcome::damage`).
pub type DamagePacket = SmallVec<[(DamageType, f32); DAMAGE_TYPES]>;
/// Status buildup per status (`Outcome::buildup`), for the effects system.
pub type BuildupPacket = SmallVec<[(StatusId, f32); BUILDUPS]>;

/// Adds `amount` of `key` to a capped packet: merges into an existing entry, else appends; at
/// capacity a new entry replaces the smallest one when it is larger (the largest are kept).
/// Non-positive or non-finite amounts are ignored.
pub fn add_capped<K: PartialEq + Copy, A: Array<Item = (K, f32)>>(packet: &mut SmallVec<A>, key: K, amount: f32) {
    if !(amount.is_finite() && amount > 0.0) {
        return;
    }
    if let Some(e) = packet.iter_mut().find(|e| e.0 == key) {
        e.1 += amount;
        return;
    }
    if packet.len() < A::size() {
        packet.push((key, amount));
        return;
    }
    let smallest = packet.iter_mut().min_by(|a, b| a.1.total_cmp(&b.1));
    if let Some(e) = smallest.filter(|e| e.1 < amount) {
        *e = (key, amount);
    }
}

/// The packet's total.
pub fn packet_sum<K>(packet: &[(K, f32)]) -> f32 {
    packet.iter().map(|e| e.1).sum()
}

/// Entries a [`Dealt`] holds: the larger of the two packet capacities.
// tunables: const (capacity: the larger packet's inline array)
pub const DEALT_CAP: usize = if DAMAGE_TYPES > BUILDUPS { DAMAGE_TYPES } else { BUILDUPS };

/// A packet as a `Copy` value for the hit event (C15): the damage dealt or the buildup, up to
/// [`DEALT_CAP`] (key, amount) entries in the packet's order.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Dealt<K> {
    parts: [(K, f32); DEALT_CAP],
    len: u8,
}

impl<K: Copy + Default> Default for Dealt<K> {
    fn default() -> Self {
        Self { parts: [(K::default(), 0.0); DEALT_CAP], len: 0 }
    }
}

impl<K: Copy + Default> Dealt<K> {
    /// The first [`DEALT_CAP`] entries of `packet` (packets are capped at or below it).
    pub fn from_packet(packet: &[(K, f32)]) -> Self {
        let mut d = Self::default();
        for (slot, &e) in d.parts.iter_mut().zip(packet) {
            *slot = e;
        }
        #[allow(clippy::cast_possible_truncation)] // at most DEALT_CAP
        let len = packet.len().min(DEALT_CAP) as u8;
        d.len = len;
        d
    }

    /// The (key, amount) entries.
    pub fn parts(&self) -> &[(K, f32)] {
        &self.parts[..usize::from(self.len)]
    }

    /// The amounts' sum.
    pub fn total(&self) -> f32 {
        packet_sum(self.parts())
    }
}

/// A hit row's damage split: up to [`DAMAGE_TYPES`] (type, ratio) parts summing to 1. `Copy`,
/// so hit rows and contacts stay plain values.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DamageSplit {
    parts: [(DamageType, f32); DAMAGE_TYPES],
    len: u8,
}

/// What [`DamageSplit::from_ratios`] changed in the authored parts (load warnings).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SplitFixes {
    /// More than [`DAMAGE_TYPES`] types: the smallest were dropped.
    pub trimmed: bool,
    /// The kept ratios did not sum to 1 (within 0.001): they were scaled to.
    pub normalized: bool,
}

impl DamageSplit {
    /// All of the hit's damage as one type.
    pub fn single(ty: DamageType) -> Self {
        let mut parts = [(ty, 0.0); DAMAGE_TYPES];
        parts[0].1 = 1.0;
        Self { parts, len: 1 }
    }

    /// From authored (type, ratio) parts: duplicates merge, the [`DAMAGE_TYPES`] largest are
    /// kept, ratios are scaled to sum to 1. `Err` on a negative or non-finite ratio, or when
    /// nothing positive is left.
    pub fn from_ratios(authored: &[(DamageType, f32)]) -> Result<(Self, SplitFixes), String> {
        let mut merged: Vec<(DamageType, f32)> = Vec::with_capacity(authored.len());
        for &(ty, r) in authored {
            if !r.is_finite() || r < 0.0 {
                return Err(format!("damage ratio {r} is negative or not a number"));
            }
            match merged.iter_mut().find(|e| e.0 == ty) {
                Some(e) => e.1 += r,
                None => merged.push((ty, r)),
            }
        }
        merged.retain(|e| e.1 > 0.0);
        if merged.is_empty() {
            return Err("damage split has no positive ratio".into());
        }
        // Largest first; ties keep authoring order (stable sort).
        merged.sort_by(|a, b| b.1.total_cmp(&a.1));
        let trimmed = merged.len() > DAMAGE_TYPES;
        merged.truncate(DAMAGE_TYPES);
        let sum: f32 = merged.iter().map(|e| e.1).sum();
        let normalized = (sum - 1.0).abs() > 1e-3;
        let mut parts = [(DamageType::default(), 0.0); DAMAGE_TYPES];
        for (slot, &(ty, r)) in parts.iter_mut().zip(&merged) {
            *slot = (ty, if normalized { r / sum } else { r });
        }
        #[allow(clippy::cast_possible_truncation)]
        let len = merged.len() as u8;
        Ok((Self { parts, len }, SplitFixes { trimmed, normalized }))
    }

    /// The (type, ratio) parts.
    pub fn parts(&self) -> &[(DamageType, f32)] {
        &self.parts[..usize::from(self.len)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dealt_copies_a_packet_in_order() {
        let (fire, cut) = (DamageType::of("fire"), DamageType::of("physical"));
        let mut p = DamagePacket::new();
        add_capped(&mut p, cut, 4.0);
        add_capped(&mut p, fire, 2.5);
        let d = Dealt::from_packet(&p);
        assert_eq!(d.parts(), [(cut, 4.0), (fire, 2.5)]);
        assert!((d.total() - 6.5).abs() < 1e-6);
        assert!(Dealt::<StatusId>::from_packet(&BuildupPacket::new()).parts().is_empty());
    }

    const PHYS: DamageType = DamageType::of("physical");
    const FIRE: DamageType = DamageType::of("fire");
    const FROST: DamageType = DamageType::of("frost");
    const SHOCK: DamageType = DamageType::of("shock");

    #[test]
    fn single_is_whole() {
        assert_eq!(DamageSplit::single(FIRE).parts(), &[(FIRE, 1.0)]);
    }

    #[test]
    fn split_merges_trims_and_normalises() {
        let (s, f) = DamageSplit::from_ratios(&[(PHYS, 0.75), (FIRE, 0.25)]).unwrap();
        assert_eq!(s.parts(), &[(PHYS, 0.75), (FIRE, 0.25)]);
        assert_eq!(f, SplitFixes::default());
        // Duplicates merge; order is largest first, ties in authoring order.
        let (s, f) = DamageSplit::from_ratios(&[(FIRE, 0.25), (PHYS, 0.5), (FIRE, 0.25)]).unwrap();
        assert_eq!(s.parts(), &[(FIRE, 0.5), (PHYS, 0.5)]);
        let (s, _) = DamageSplit::from_ratios(&[(FIRE, 0.125), (PHYS, 0.625), (FIRE, 0.25)]).unwrap();
        assert_eq!(s.parts(), &[(PHYS, 0.625), (FIRE, 0.375)]);
        assert_eq!(f, SplitFixes::default());
        // Four types: the smallest goes, the rest scale to 1.
        let (s, f) = DamageSplit::from_ratios(&[(PHYS, 0.5), (FIRE, 0.25), (FROST, 0.125), (SHOCK, 0.125)]).unwrap();
        assert_eq!(s.parts(), &[(PHYS, 0.5 / 0.875), (FIRE, 0.25 / 0.875), (FROST, 0.125 / 0.875)]);
        assert_eq!(f, SplitFixes { trimmed: true, normalized: true });
        // Unscaled ratios scale.
        let (s, f) = DamageSplit::from_ratios(&[(PHYS, 3.0), (FIRE, 1.0)]).unwrap();
        assert_eq!(s.parts(), &[(PHYS, 0.75), (FIRE, 0.25)]);
        assert!(f.normalized && !f.trimmed);
        assert!(DamageSplit::from_ratios(&[(PHYS, -1.0)]).is_err());
        assert!(DamageSplit::from_ratios(&[(PHYS, 0.0)]).is_err());
        assert!(DamageSplit::from_ratios(&[]).is_err());
        assert!(DamageSplit::from_ratios(&[(PHYS, f32::NAN)]).is_err());
    }

    #[test]
    fn capped_packet_keeps_the_largest() {
        let (bleed, poison, frost) = (StatusId::of("bleed"), StatusId::of("poison"), StatusId::of("frostbite"));
        let mut b = BuildupPacket::new();
        add_capped(&mut b, bleed, 10.0);
        add_capped(&mut b, poison, 4.0);
        add_capped(&mut b, bleed, 5.0);
        assert_eq!(b.as_slice(), &[(bleed, 15.0), (poison, 4.0)]);
        // Full: a smaller newcomer is dropped, a larger one replaces the smallest.
        add_capped(&mut b, frost, 3.0);
        assert_eq!(b.as_slice(), &[(bleed, 15.0), (poison, 4.0)]);
        add_capped(&mut b, frost, 6.0);
        assert_eq!(b.as_slice(), &[(bleed, 15.0), (frost, 6.0)]);
        // Nothing for zero, negative or NaN.
        add_capped(&mut b, poison, 0.0);
        add_capped(&mut b, poison, -2.0);
        add_capped(&mut b, poison, f32::NAN);
        assert_eq!(b.len(), 2);
        let mut d = DamagePacket::new();
        add_capped(&mut d, PHYS, 7.5);
        add_capped(&mut d, FIRE, 2.5);
        assert_eq!(packet_sum(&d).to_bits(), 10.0_f32.to_bits());
    }
}
