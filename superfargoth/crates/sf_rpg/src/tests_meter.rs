//! Meters of made-up items.

use std::collections::BTreeMap;

use sf_records::RecordId;

use crate::meter::{AtZero, MeterChange, MeterData, Span, change, number};
use crate::{AttrValue, Attrs, EquipPlacement, EquipRules, InventoryError, ItemStack, Loadout, SlotId, StackId};

const HAND: SlotId = SlotId(0);

struct Hand;

impl EquipRules for Hand {
    fn placement(&self, _: &ItemStack) -> Option<EquipPlacement> {
        Some(EquipPlacement { slots: std::iter::once(HAND).collect(), whole_stack: false })
    }
}

fn fuel(at_zero: AtZero) -> MeterData {
    MeterData {
        title: "Fuel".into(),
        unit: String::new(),
        max: 10.0,
        starts: None,
        warn_below: Some(3.0),
        at_zero,
        gives: BTreeMap::from([("light".to_owned(), Span(0.0, 2.0))]),
    }
}

/// So many lanterns, and their stack.
fn lanterns(count: u32) -> (Loadout, StackId) {
    let mut has = Loadout::new();
    let stack = has.add(RecordId::new("lantern"), count, Attrs::new()).expect("room");
    (has, stack)
}

fn counts(has: &Loadout) -> Vec<(u32, bool)> {
    has.inventory().stacks().iter().map(|s| (s.count, s.attrs.is_empty())).collect()
}

#[test]
fn one_piece_leaves_its_stack_and_comes_back_when_it_is_full_again() {
    let (mut has, stack) = lanterns(3);
    let m = fuel(AtZero::Stay);
    let done = change(&mut has, stack, "fuel", &m, -4.0).expect("it is there").expect("it moved");
    assert_eq!(counts(&has), [(2, true), (1, false)]);
    let piece = done.stack.expect("it is there still");
    assert_ne!(piece, stack);
    assert_eq!(done, MeterChange { stack: Some(piece), before: 10.0, after: 6.0, warned: false, emptied: false });
    assert_eq!(change(&mut has, stack, "fuel", &m, 5.0), Ok(None), "a full one takes no more, and none leaves the stack");
    let done = change(&mut has, piece, "fuel", &m, 50.0).expect("it is there").expect("it moved");
    assert_eq!((done.stack, done.after, counts(&has)), (Some(stack), 10.0, vec![(3, true)]));
    assert_eq!(change(&mut has, piece, "fuel", &m, -1.0), Err(InventoryError::NoStack(piece)));
}

#[test]
fn the_holder_is_warned_once_and_told_once_that_it_is_empty() {
    let (mut has, stack) = lanterns(1);
    let m = fuel(AtZero::Stay);
    let mut step = |by: f32| change(&mut has, stack, "fuel", &m, by).expect("it is there").map(|c| (c.after, c.warned, c.emptied));
    assert_eq!(step(-7.0), Some((3.0, false, false)));
    assert_eq!(step(-1.0), Some((2.0, true, false)));
    assert_eq!(step(-1.0), Some((1.0, false, false)));
    assert_eq!(step(-5.0), Some((0.0, false, true)));
    assert_eq!((step(-5.0), step(f32::NAN)), (None, None));
    assert_eq!(step(4.0), Some((4.0, false, false)));
    assert_eq!(step(-9.0), Some((0.0, false, true)), "past the warning at once: only that it is empty");
}

#[test]
fn an_empty_one_stays_is_taken_off_or_is_gone() {
    for (at_zero, held, left) in [(AtZero::Stay, true, 2), (AtZero::TakeOff, false, 2), (AtZero::UseUp, false, 1)] {
        let (mut has, stack) = lanterns(2);
        let piece = has.equip(stack, &Hand).expect("it is held").equipped;
        let done = change(&mut has, piece, "fuel", &fuel(at_zero), -10.0).expect("it is there").expect("it moved");
        assert!(done.emptied);
        assert_eq!((has.slot(HAND).is_some(), has.count(&RecordId::new("lantern"))), (held, left), "{at_zero:?}");
        assert_eq!(done.stack.is_some(), at_zero != AtZero::UseUp);
        // Held or not, the others did not burn.
        assert_eq!(has.inventory().get(stack).map(|s| (s.count, s.attrs.is_empty())), Some((1, true)));
    }
}

/// A second empty one, taken off, joins the first; the change names the stack that holds it.
#[test]
fn an_empty_one_goes_to_other_empty_ones() {
    let (mut has, stack) = lanterns(2);
    let m = fuel(AtZero::TakeOff);
    let mut burn = || {
        let piece = has.equip(stack, &Hand).expect("it is held").equipped;
        change(&mut has, piece, "fuel", &m, -10.0).expect("it is there").expect("it moved").stack
    };
    let (first, second) = (burn(), burn());
    let joined = second.and_then(|s| has.inventory().get(s)).map(|s| s.count);
    assert_eq!((joined, counts(&has)), (Some(2), vec![(2, false)]), "{first:?} {second:?}");
}

#[test]
fn a_number_follows_every_meter_that_gives_it() {
    let edge = MeterData { gives: BTreeMap::from([("damage".into(), Span(1.0, 1.5)), ("light".into(), Span(0.5, 0.5))]), ..fuel(AtZero::Stay) };
    let growth = MeterData { starts: Some(0.0), gives: BTreeMap::from([("damage".into(), Span(1.0, 3.0))]), ..fuel(AtZero::Stay) };
    let meters = BTreeMap::from([("edge".to_owned(), edge), ("growth".to_owned(), growth)]);
    let near = |a: Option<f32>, b: f32| assert!(a.is_some_and(|a| (a - b).abs() < 1e-5), "{a:?}, not {b}");
    near(number(&meters, &Attrs::new(), "damage"), 1.5);
    let used = Attrs::new().with("edge", AttrValue::Float(0.0)).with("growth", AttrValue::Int(5));
    near(number(&meters, &used, "damage"), 2.0);
    near(number(&meters, &used, "light"), 0.5);
    assert_eq!(number(&meters, &used, "weight"), None);
    let broken = Attrs::new().with("edge", AttrValue::Float(f32::NAN)).with("growth", AttrValue::Float(99.0));
    near(number(&meters, &broken, "damage"), 4.5);
}

#[test]
fn what_makes_no_sense_is_named() {
    assert_eq!(fuel(AtZero::Stay).check(), Ok(()));
    let wrong = |spoil: &dyn Fn(&mut MeterData)| {
        let mut m = fuel(AtZero::Stay);
        spoil(&mut m);
        m.check().expect_err("it makes no sense")
    };
    assert!(wrong(&|m| m.max = 0.0).starts_with("max: "));
    assert!(wrong(&|m| m.max = f32::INFINITY).starts_with("max: "));
    assert!(wrong(&|m| m.starts = Some(11.0)).starts_with("starts: "));
    assert!(wrong(&|m| m.warn_below = Some(f32::NAN)).starts_with("warn_below: "));
    assert!(wrong(&|m| _ = m.gives.insert("light".into(), Span(0.0, f32::NAN))).starts_with("gives.light: "));
}
