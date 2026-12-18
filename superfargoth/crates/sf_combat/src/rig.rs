//! A template sheet cut to one rig (C6f; `bevyrrowind/docs/specs/combat-adapter.md` "Creature fighters: design").
//!
//! A template names clips ("Attack1", "Hit1"); [`for_rig`] gives one rig its own copy: every slot becomes `<id>/<clip>`
//! (slot tables are keyed by name alone, so each rig needs names of its own), and a move or reaction whose clip the rig
//! lacks is dropped, with the chain links that led to it.

use crate::sheet::{ReactionDef, SheetDef};

/// The slot name a rig's clip is played under.
#[must_use]
pub fn rig_slot(id: &str, clip: &str) -> String {
    format!("{id}/{clip}")
}

/// `template` as sheet `id` for a rig that has the clips `has_clip` says, and the `(slot, clip)` pairs the host binds.
/// A move whose every slot clip exists stays; a reaction stays when its slot (and get-up) clip exists. Pairs are in
/// first-use order, without duplicates.
pub fn for_rig(template: &SheetDef, id: &str, has_clip: &dyn Fn(&str) -> bool) -> (SheetDef, Vec<(String, String)>) {
    let mut def = template.clone();
    id.clone_into(&mut def.id);
    let mut bound: Vec<(String, String)> = Vec::new();
    let mut bind = |clip: &str| {
        let slot = rig_slot(id, clip);
        if !bound.iter().any(|(s, _)| *s == slot) {
            bound.push((slot.clone(), clip.to_owned()));
        }
        slot
    };
    def.moves.retain(|_, m| m.slots.iter().all(|c| has_clip(c)));
    for m in def.moves.values_mut() {
        for s in &mut m.slots {
            *s = bind(s);
        }
    }
    let kept: Vec<String> = def.moves.keys().cloned().collect();
    for m in def.moves.values_mut() {
        m.next.retain(|_, t| kept.contains(t));
        m.locked.retain(|_, t| kept.contains(t));
    }
    let mut cut = |r: &mut ReactionDef| -> bool {
        let ok = has_clip(&r.slot) && r.get_up.as_ref().is_none_or(|g| has_clip(&g.slot));
        if ok {
            r.slot = bind(&r.slot);
            if let Some(g) = &mut r.get_up {
                g.slot = bind(&g.slot);
            }
        }
        ok
    };
    def.reactions.retain(|_, r| cut(r));
    for opt in [&mut def.guard_hit, &mut def.guard_break] {
        if opt.as_mut().is_some_and(|r| !cut(r)) {
            *opt = None;
        }
    }
    (def, bound)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEMPLATE: &str = r#"(
        id: "creature", rig: "creature",
        weapon: (socket: "strike", segment: ((0.0, 0.0, 0.0), (0.0, 0.0, 0.0)), radius: 0.3),
        moves: {
            "a1": (category: Attack, classes: [Light], slots: ["Attack1"], next: {Heavy: "a2"}),
            "a2": (category: Attack, classes: [Heavy], slots: ["Attack2"], next: {Light: "a1"}),
        },
        reactions: {
            (Small, Front): (slot: "Hit1"),
            (Knockdown, Front): (slot: "Knockdown", get_up: (slot: "Knockout@tail", roll_out: 0.5)),
        },
    )"#;

    fn template() -> SheetDef {
        SheetDef::from_ron(TEMPLATE).unwrap()
    }

    #[test]
    fn slots_are_renamed_per_rig_and_bound() {
        let (def, bound) = for_rig(&template(), "kagouti", &|_| true);
        assert_eq!(def.id, "kagouti");
        assert_eq!(def.moves["a1"].slots, ["kagouti/Attack1"]);
        assert_eq!(def.reactions.values().find_map(|r| r.get_up.as_ref()).unwrap().slot, "kagouti/Knockout@tail");
        assert!(bound.contains(&("kagouti/Hit1".to_owned(), "Hit1".to_owned())));
        assert_eq!(bound.len(), 5);
        // Another rig, same template: names never meet.
        let (_, other) = for_rig(&template(), "scrib", &|_| true);
        assert!(other.iter().all(|(s, _)| s.starts_with("scrib/")));
    }

    #[test]
    fn a_missing_clip_drops_its_move_its_links_and_its_reactions() {
        let has = |c: &str| c != "Attack2" && c != "Knockout@tail";
        let (def, bound) = for_rig(&template(), "x", &has);
        assert_eq!(def.moves.keys().collect::<Vec<_>>(), ["a1"]);
        assert!(def.moves["a1"].next.is_empty(), "the chain to the dropped move is cut");
        assert_eq!(def.reactions.len(), 1, "a knockdown without its get-up is dropped");
        assert!(bound.iter().all(|(_, c)| c != "Attack2" && c != "Knockdown"));
    }
}
