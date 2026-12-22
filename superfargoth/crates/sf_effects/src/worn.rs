//! Worn sources (effects.md "Worn items"): what a character wears against its running `ItemConstant` instances, as the ops
//! that make them equal. One comparison, so no path that loses an item (taken off, sold, dropped, broken, scripted away)
//! has to know about effects, and a loaded character is put right by the same step.

use sf_records::RecordId;

use crate::active::{ActiveSet, ActorRef, InstanceFlags, ItemKey, SourceClass, SourceRef};
use crate::op::{EffectList, EffectOp, EndReason, RollSeed};

/// Salt of a worn landing's seed, so it rolls apart from other landings of the tick.
const WORN_SEED_SALT: u64 = 1 << 30; // tunables: const (seed layout)

/// One worn item's constant source.
#[derive(Clone, Debug, PartialEq)]
pub struct WornSource {
    /// The item instance: two items of one record are two sources.
    pub item: ItemKey,
    pub source: RecordId,
    pub entries: EffectList,
}

impl WornSource {
    fn is(&self, source: &SourceRef) -> bool {
        source.item == Some(self.item) && source.record == self.source
    }
}

/// The ops that make `set`'s [`SourceClass::ItemConstant`] instances equal to `worn`: an instance whose item is no longer
/// worn ends ([`EndReason::Unequipped`]), a worn source without one lands with `owner` as its caster. A running instance
/// is left alone, so its rolls stay.
///
/// `started` is the caller's memory of what already landed for the items still worn: a source that landed nothing (every
/// effect unknown or resisted) or ended by itself is not tried again until its item was off. Empty for a new or loaded
/// set.
pub fn worn_ops(set: &ActiveSet, worn: &[WornSource], started: &mut Vec<SourceRef>, owner: ActorRef, tick: u32) -> Vec<EffectOp> {
    let running = || set.sources().iter().filter(|s| s.class == SourceClass::ItemConstant);
    let mut ops: Vec<EffectOp> = running()
        .filter(|s| !worn.iter().any(|w| w.is(&s.source)))
        .map(|s| EffectOp::End { instance: s.id, reason: EndReason::Unequipped })
        .collect();
    started.retain(|s| worn.iter().any(|w| w.is(s)));
    for w in worn {
        if started.iter().any(|s| w.is(s)) {
            continue;
        }
        let source = SourceRef { record: w.source.clone(), item: Some(w.item) };
        started.push(source.clone());
        if running().any(|s| s.source == source) {
            continue;
        }
        ops.push(EffectOp::Inflict {
            source,
            class: SourceClass::ItemConstant,
            caster: Some(owner),
            entries: w.entries.clone(),
            flags: InstanceFlags::default(),
            rolls: RollSeed((u64::from(tick) << 32) | WORN_SEED_SALT | (w.item.0 & (WORN_SEED_SALT - 1))),
        });
    }
    ops
}
