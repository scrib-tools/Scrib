//! What a damaged file must not do: hang the walks over it, or end the game by filling the memory or the stack.
//!
//! `tes3` parses links without judging them, and its walks over `next` chains ([`NiObjectNET::controllers`],
//! [`NiObjectNET::extra_datas`]) follow a loop for ever. [`check`] refuses such a stream before anything walks it.

use std::collections::{HashMap, HashSet};

use tes3::nif::{NiExtraData, NiKey, NiNode, NiObjectNET, NiStream, NiTimeController, NiType};

use crate::ModelError;

/// Nodes below each other.
const MAX_DEPTH: usize = 256; // tunables: const (a stack guard, far above any authored model)
/// Nodes of one converted model: a node with two parents counts twice.
const MAX_NODES: usize = 1 << 20; // tunables: const (a memory guard)
/// The header and the version before the object count.
const COUNT_AT: usize = 44; // tunables: const (file layout)
/// An object is at least its type name's length.
const MIN_OBJECT_BYTES: usize = 4; // tunables: const (file layout)

/// The object count must fit in the bytes left: the parser reserves room for all of them first.
pub(crate) fn check_size(bytes: &[u8]) -> Result<(), ModelError> {
    let Some(count) = bytes.get(COUNT_AT..COUNT_AT + 4) else { return Ok(()) }; // the parser says "cut off"
    let count = u32::from_le_bytes([count[0], count[1], count[2], count[3]]) as usize;
    if count > (bytes.len() - COUNT_AT) / MIN_OBJECT_BYTES {
        return Err(ModelError::Damaged("it promises more objects than it has bytes for"));
    }
    Ok(())
}

/// No link leads back to where it came from, and the graph stays within [`MAX_DEPTH`] and [`MAX_NODES`].
pub(crate) fn check(stream: &NiStream) -> Result<(), ModelError> {
    for (_, object) in &stream.objects {
        let Ok(net) = <&NiObjectNET>::try_from(object) else { continue };
        if loops(stream, net.controller.key, |o| <&NiTimeController>::try_from(o).ok().map(|c| c.next.key)) {
            return Err(ModelError::Damaged("its controllers form a loop"));
        }
        if loops(stream, net.extra_data.key, |o| <&NiExtraData>::try_from(o).ok().map(|e| e.next.key)) {
            return Err(ModelError::Damaged("its extra data forms a loop"));
        }
    }
    let mut below = HashMap::new();
    let mut total = 0usize;
    for root in &stream.roots {
        total = total.saturating_add(walk(stream, root.key, 0, &mut below)?.0);
    }
    if total > MAX_NODES {
        return Err(ModelError::Damaged("its nodes repeat too often"));
    }
    Ok(())
}

fn loops(stream: &NiStream, first: NiKey, next: impl Fn(&NiType) -> Option<NiKey>) -> bool {
    let mut seen = HashSet::new();
    let mut key = first;
    while let Some(after) = stream.objects.get(key).and_then(&next) {
        if !seen.insert(key) {
            return true;
        }
        key = after;
    }
    false
}

/// `(nodes, levels)` the converter makes of `key` and everything below it. `below` holds the finished ones; one still open
/// is `None`.
fn walk(stream: &NiStream, key: NiKey, depth: usize, below: &mut HashMap<NiKey, Option<(usize, usize)>>) -> Result<(usize, usize), ModelError> {
    let Some(node) = stream.objects.get(key).and_then(|o| <&NiNode>::try_from(o).ok()) else { return Ok((1, 1)) };
    let too_deep = ModelError::Damaged("its nodes are nested too deep");
    match below.get(&key) {
        Some(None) => return Err(ModelError::Damaged("a node is its own parent")),
        Some(Some((_, levels))) if depth + levels > MAX_DEPTH => return Err(too_deep),
        Some(Some(known)) => return Ok(*known),
        None if depth >= MAX_DEPTH => return Err(too_deep),
        None => {}
    }
    below.insert(key, None);
    let (mut count, mut levels) = (1usize, 1usize);
    for child in &node.children {
        let (n, l) = walk(stream, child.key, depth + 1, below)?;
        count = count.saturating_add(n);
        levels = levels.max(l + 1);
    }
    below.insert(key, Some((count, levels)));
    Ok((count, levels))
}

#[cfg(test)]
#[path = "tests_damage.rs"]
mod tests;
