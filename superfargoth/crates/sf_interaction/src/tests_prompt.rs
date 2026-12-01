//! `IN47a` prompt slots (interaction-actions.md "The model" rules 1-3): primary, secondary,
//! list; commit rules per verb.

use sf_records::RecordId;
use sf_world::PlacementId;
use smallvec::{SmallVec, smallvec};

use crate::*;

fn tag(s: &str) -> TagId {
    TagId::of(s)
}

const CANDLE: PlacementId = PlacementId(7);

/// A carryable candle as a pack builds it: take above the light verbs, snuff when lit, relight
/// when not (one priority: one list row whatever the state).
fn candle() -> InteractableDef {
    let lit = || TagFilter { any: smallvec![tag("lit")], ..TagFilter::default() };
    let unlit = || TagFilter { none: smallvec![tag("lit")], ..TagFilter::default() };
    let verbs: SmallVec<[VerbDef; 2]> = smallvec![
        VerbDef { verb: tag("take"), priority: 2, requires: TagFilter::default() },
        VerbDef { verb: tag("snuff"), priority: 1, requires: lit() },
        VerbDef { verb: tag("relight"), priority: 1, requires: unlit() },
    ];
    InteractableDef {
        id: RecordId::new("candle"),
        slots: Vec::new(),
        verbs,
        material: None,
        destructible: None,
        carry: None,
        adverts: Vec::new(),
    }
}

fn offered(def: &InteractableDef, tags: &[TagId]) -> SmallVec<[VerbChoice; 4]> {
    rank_verbs(def, CANDLE, tags, |_| true)
}

fn names(verbs: &[VerbChoice], slots: PromptSlots) -> (Option<TagId>, Option<TagId>) {
    (slots.primary.map(|i| verbs[i].verb), slots.secondary.map(|i| verbs[i].verb))
}

fn rules() -> CommitRules {
    let mut r = CommitRules::default();
    r.set(tag("take"), Commit::IfOwned);
    r
}

#[test]
fn a_lit_candle_takes_on_interact_and_snuffs_on_secondary() {
    let verbs = offered(&candle(), &[tag("lit")]);
    let slots = prompt_slots(&verbs, |v| rules().required(v, false));
    assert_eq!(names(&verbs, slots), (Some(tag("take")), Some(tag("snuff"))));
    assert!(!slots.secondary_commit);
    assert!(slots.list);
    assert_eq!(verbs.iter().map(|c| c.verb).collect::<Vec<_>>(), [tag("take"), tag("snuff")]);
}

#[test]
fn an_unlit_candle_puts_relight_on_the_row_snuff_had() {
    let lit = offered(&candle(), &[tag("lit")]);
    let unlit = offered(&candle(), &[]);
    let slots = prompt_slots(&unlit, |v| rules().required(v, false));
    assert_eq!(names(&unlit, slots), (Some(tag("take")), Some(tag("relight"))));
    assert_eq!(lit.iter().position(|c| c.verb == tag("snuff")), Some(1));
    assert_eq!(unlit.iter().position(|c| c.verb == tag("relight")), Some(1));
}

#[test]
fn an_owned_candle_snuffs_on_interact_and_holds_take_on_secondary() {
    let verbs = offered(&candle(), &[tag("lit")]);
    let slots = prompt_slots(&verbs, |v| rules().required(v, true));
    assert_eq!(names(&verbs, slots), (Some(tag("snuff")), Some(tag("take"))));
    assert!(slots.secondary_commit);
    assert!(slots.list);
}

#[test]
fn an_owned_item_with_only_take_has_no_primary() {
    let mut def = candle();
    def.verbs.truncate(1);
    let verbs = offered(&def, &[]);
    let slots = prompt_slots(&verbs, |v| rules().required(v, true));
    assert_eq!(names(&verbs, slots), (None, Some(tag("take"))));
    assert!(slots.secondary_commit);
    assert!(!slots.list, "one verb never opens a list");
}

#[test]
fn one_verb_has_no_secondary_and_no_list() {
    let mut def = candle();
    def.verbs.truncate(1);
    let verbs = offered(&def, &[]);
    let slots = prompt_slots(&verbs, |v| rules().required(v, false));
    assert_eq!(slots, PromptSlots { primary: Some(0), secondary: None, secondary_commit: false, list: false });
    assert_eq!(prompt_slots(&[], |_| false), PromptSlots::default());
}

#[test]
fn commit_rules_default_to_a_tap() {
    let mut r = rules();
    assert_eq!(r.get(tag("snuff")), Commit::Never);
    assert!(!r.required(tag("take"), false));
    assert!(r.required(tag("take"), true));
    r.set(tag("bash"), Commit::Always);
    assert!(r.required(tag("bash"), false));
}

#[test]
fn list_rows_count_use_slots_and_verbs_and_lint_past_the_cap() {
    let mut def = candle();
    assert_eq!(list_rows(&def), 3);
    let p = InteractParams { focus_list_warn_rows: 3, ..InteractParams::default() };
    assert!(!list_too_long(&def, &p));
    def.verbs.push(VerbDef { verb: tag("read"), priority: 0, requires: TagFilter::default() });
    assert!(list_too_long(&def, &p));
    assert_eq!(InteractParams::default().focus_list_warn_rows, 6);
    assert_eq!(InteractParams::default().focus_commit_hold_ticks(), 60, "1 s at 60 Hz");
}

/// BG-103 (IN47f): a bench's two seats both offer Sit, its back Lean: Sit on interact, Lean (the
/// next other verb) on the secondary, never Sit twice; with only the seats, no secondary.
#[test]
fn the_secondary_is_the_next_other_verb_never_the_primary_again() {
    let choice = |verb: &str, verb_index: u8| VerbChoice {
        verb: tag(verb),
        priority: 0,
        target: VerbTarget::Slotless { placement: CANDLE, verb: verb_index },
    };
    let bench = [choice("sit", 0), choice("sit", 1), choice("lean", 2)];
    let slots = prompt_slots(&bench, |_| false);
    assert_eq!(names(&bench, slots), (Some(tag("sit")), Some(tag("lean"))));
    assert_eq!(slots.secondary, Some(2));
    assert!(slots.list, "both seats stay in the list");
    let seats = [choice("sit", 0), choice("sit", 1)];
    let slots = prompt_slots(&seats, |_| false);
    assert_eq!(names(&seats, slots), (Some(tag("sit")), None));
    assert!(slots.list);
}

/// BG-104 (IN47g): the list names actions: a bench's Sit, Sit, Lean is one Sit (the first seat
/// offered) and one Lean, in rank order.
#[test]
fn distinct_verbs_keep_the_first_choice_of_each_verb() {
    let choice = |verb: &str, verb_index: u8| VerbChoice {
        verb: tag(verb),
        priority: 0,
        target: VerbTarget::Slotless { placement: CANDLE, verb: verb_index },
    };
    let bench = [choice("sit", 3), choice("lean", 2), choice("sit", 1)];
    let distinct = distinct_verbs(&bench);
    assert_eq!(distinct.as_slice(), [choice("sit", 3), choice("lean", 2)]);
    assert!(distinct_verbs(&[]).is_empty());
}
