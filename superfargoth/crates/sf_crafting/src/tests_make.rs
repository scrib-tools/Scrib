use sf_effects::Tag;
use sf_records::RecordId;
use sf_rpg::{AttrValue, Attrs, EquipPlacement, EquipRules, ItemStack, Loadout, SlotId, StackId};

use crate::tests::{MASTER, THINGS, ids, read, things};
use crate::{Maker, Making, Notebook, Pot, Refusal, Staged};

struct Hand;

impl EquipRules for Hand {
    fn placement(&self, _: &ItemStack) -> Option<EquipPlacement> {
        Some(EquipPlacement { slots: std::iter::once(SlotId(0)).collect(), whole_stack: false })
    }
}

fn bag(things: &[(&str, u32)]) -> (Loadout, Vec<StackId>) {
    let mut bag = Loadout::new();
    let stacks = things.iter().map(|(item, n)| bag.add(RecordId::new(item), *n, Attrs::new()).unwrap()).collect();
    (bag, stacks)
}

fn has(bag: &Loadout) -> Vec<(&str, u32)> {
    bag.inventory().stacks().iter().map(|s| (s.item.as_str(), s.count)).collect()
}

fn staged(slots: &[StackId], count: u32) -> Staged {
    Staged { slots: slots.to_vec(), count }
}

fn make(m: &Making, way: &str, staged: &mut Staged, maker: Maker, bag: &mut Loadout, book: &mut Notebook) -> Result<(String, u32, bool), Refusal> {
    staged.make(m, &RecordId::new(way), maker, bag, book).map(|d| (d.made.item.to_string(), d.pieces, d.new))
}

#[test]
fn a_make_takes_the_pieces_and_gives_the_result_with_its_powers() {
    let (m, mut book) = (things(), Notebook::default());
    let (mut bag, s) = bag(&[("emberleaf", 5), ("slowsalt", 2), ("stick", 1)]);
    let mut mix = staged(&[s[0], s[1], s[0]], 2);
    assert_eq!(make(&m, "pot", &mut mix, MASTER, &mut bag, &mut book), Ok(("draught".to_owned(), 2, true)));
    assert_eq!(has(&bag), [("emberleaf", 1), ("stick", 1), ("draught", 2)]);
    assert_eq!(bag.inventory().stacks()[2].attrs, Attrs::new().with("warms", AttrValue::Float(9.0)));
    assert_eq!(mix, staged(&[s[0]], 1), "what is left stays in its place");
    assert!(book.page(&RecordId::new("pot"), &ids(&["slowsalt", "emberleaf", "emberleaf"])).unwrap().tried);
}

#[test]
fn like_results_stack_and_unlike_ones_do_not() {
    let (m, mut book) = (things(), Notebook::default());
    let (mut bag, s) = bag(&[("rootle", 9)]);
    for maker in [MASTER, MASTER, Maker::default()] {
        make(&m, "pot", &mut staged(&s, 1), maker, &mut bag, &mut book).unwrap();
    }
    assert_eq!(has(&bag), [("rootle", 6), ("meal", 2), ("meal", 1)]);
}

#[test]
fn a_make_that_cannot_be_loses_nothing() {
    let (m, mut book) = (things(), Notebook::default());
    let (mut bag, s) = bag(&[("stick", 3), ("barb", 1)]);
    let full = bag.add(RecordId::new("mush"), u32::MAX, Attrs::new()).unwrap();
    let before = bag.clone();
    let mut refused = |way: &str, mix: Staged| {
        let (mut bag, mut now) = (before.clone(), mix.clone());
        let why = make(&m, way, &mut now, MASTER, &mut bag, &mut book).unwrap_err();
        assert!(bag == before && now == mix, "{why:?} changed something");
        why
    };
    assert_eq!(refused("pot", staged(&[], 1)), Refusal::TooFew);
    assert_eq!(refused("bench", staged(&[s[0], s[1]], 2)), Refusal::Gone, "one barb is not two");
    assert_eq!(refused("bench", staged(&[s[0], StackId(99)], 1)), Refusal::Gone);
    assert_eq!(refused("bench", staged(&s, 0)), Refusal::Gone);
    assert_eq!(refused("pot", staged(&[s[0]], 1)), Refusal::NoRoom, "no more mush");
    assert_eq!(refused("oven", staged(&s, 1)), Refusal::NoWay);
    assert_eq!(book, Notebook::default());
    assert_eq!(bag.take(full, 1).unwrap().count, 1);
}

#[test]
fn a_page_fills_the_places() {
    let m = things();
    let pot = m.way(&RecordId::new("pot")).unwrap();
    let (mut bag, s) = bag(&[("rootle", 1), ("fishling", 4), ("emberleaf", 2)]);
    let worse = bag.add(RecordId::new("fishling"), 9, Attrs::new().with("old", AttrValue::Int(1))).unwrap();
    bag.equip(s[2], &Hand).unwrap();
    let fits = |item: &RecordId| m.fits(pot, item);
    let mut mix = staged(&[s[1]], 3);
    assert_eq!(mix.fill(pot, &bag, &ids(&["fishling", "rootle", "rootle"]), fits), Err(Refusal::Gone));
    assert_eq!(mix, staged(&[s[1]], 3), "as it was");
    mix.fill(pot, &bag, &ids(&["fishling", "fishling", "rootle"]), fits).unwrap();
    assert_eq!(mix, staged(&[s[1], s[1], s[0]], 1), "the plain ones");
    mix.fill(pot, &bag, &ids(&["fishling"; 5]), fits).unwrap();
    assert_eq!(mix.slots, [s[1], s[1], s[1], s[1], worse]);
    mix.fill(pot, &bag, &ids(&["emberleaf"]), fits).unwrap();
    assert_eq!(mix.slots, [s[2]], "not the one in the hand");
    mix.fill(pot, &bag, &ids(&["emberleaf", "emberleaf"]), fits).unwrap();
    assert_eq!(mix.slots.len(), 2, "but that one too when it takes both");
}

#[test]
fn a_taste_costs_a_piece_tells_a_trait_and_the_places_follow() {
    let (m, mut book) = (things(), Notebook::default());
    let (mut bag, s) = bag(&[("rootle", 4), ("slowsalt", 1)]);
    let mut mix = staged(&[s[0], s[0], s[1]], 2);
    let taste = |mix: &mut Staged, way: &str, stack, bag: &mut Loadout, book: &mut Notebook| mix.taste(&m, &RecordId::new(way), stack, bag, book).map(|(item, tag)| (item.to_string(), tag));
    let told = |item: &str, tag: &str| Ok((item.to_owned(), Tag::new(tag)));
    assert_eq!(taste(&mut mix, "pot", s[0], &mut bag, &mut book), told("rootle", "healing"));
    assert_eq!((has(&bag), &mix), (vec![("rootle", 3), ("slowsalt", 1)], &staged(&[s[0], s[0], s[1]], 1)), "three are enough for one time");
    assert_eq!(taste(&mut mix, "pot", s[0], &mut bag, &mut book), told("rootle", "food"));
    assert_eq!(taste(&mut mix, "pot", s[0], &mut bag, &mut book), told("rootle", "taste.sweet"));
    assert_eq!((has(&bag), &mix), (vec![("rootle", 1), ("slowsalt", 1)], &staged(&[s[0], s[1]], 1)));

    // The last piece stays: there is nothing more to learn. Nor is one lost where nothing is tried, or of what is not there.
    let before = (bag.clone(), mix.clone(), book.clone());
    for (way, stack, why) in [("pot", s[0], Refusal::Known), ("bench", s[1], Refusal::NoWay), ("oven", s[1], Refusal::NoWay), ("pot", StackId(99), Refusal::Gone)] {
        assert_eq!(taste(&mut mix, way, stack, &mut bag, &mut book), Err(why));
        assert_eq!((&bag, &mix, &book), (&before.0, &before.1, &before.2), "{why:?} changed something");
    }
    let nameless = bag.add(RecordId::new("old boot"), 1, Attrs::new()).unwrap();
    assert_eq!(taste(&mut mix, "pot", nameless, &mut bag, &mut book), Err(Refusal::Known), "no record says what it is");
    assert_eq!(taste(&mut mix, "pot", s[1], &mut bag, &mut book), told("slowsalt", "lasting"), "two as strong: the first");
    assert_eq!((has(&bag), &mix), (vec![("rootle", 1), ("old boot", 1)], &staged(&[s[0]], 1)), "a last piece leaves its place");
}

#[test]
fn a_pot_takes_what_is_thrown_in_and_gives_what_comes_of_it() {
    let (m, mut book, mut pot) = (things(), Notebook::default(), Pot::default());
    let (mut bag, s) = bag(&[("emberleaf", 3), ("slowsalt", 1), ("stick", 1)]);
    let way = RecordId::new("pot");
    assert_eq!(pot.make(&m, &way, MASTER, &mut bag, &mut book), Err(Refusal::TooFew));
    assert_eq!(pot.throw_in(&m, &RecordId::new("none"), s[0], &mut bag), Err(Refusal::NoWay));
    for stack in [s[0], s[1], s[0]] {
        pot.throw_in(&m, &way, stack, &mut bag).unwrap();
    }
    assert_eq!(pot.throw_in(&m, &way, s[1], &mut bag), Err(Refusal::Gone));
    assert_eq!((pot.things(), has(&bag)), (&*ids(&["emberleaf", "slowsalt", "emberleaf"]), vec![("emberleaf", 1), ("stick", 1)]));
    // What a table gives.
    let done = pot.make(&m, &way, MASTER, &mut bag, &mut book).unwrap();
    assert_eq!((done.made.item.as_str(), done.pieces, done.new, pot.things().len()), ("draught", 1, true, 0));
    assert_eq!(has(&bag), [("emberleaf", 1), ("stick", 1), ("draught", 1)]);
}

#[test]
fn a_pot_gathers_what_it_takes_in_order_and_the_rest_stays() {
    let small = r#"[define(kind: "sf.craft.way", id: "small", value: (label: "s", places: 2, twins: false, accepts: ["herb", "spice"], otherwise: Some("mush")))]"#; // content: code (test fixture)
    let (m, mut pot) = (read(&[THINGS, small]).0, Pot::default());
    let gather = |pot: &mut Pot, way: &str, items: &[&str]| pot.gather(&m, &RecordId::new(way), ids(items).into_iter().enumerate());
    assert_eq!(gather(&mut pot, "none", &["emberleaf"]), [0; 0], "no such way");
    assert_eq!(gather(&mut pot, "small", &["barb"]), [0; 0]);
    assert_eq!(pot, Pot::default());
    assert_eq!(gather(&mut pot, "small", &["emberleaf", "barb", "emberleaf", "slowsalt", "frostcap"]), [0, 3], "unfit, twin and one too many");
    assert_eq!(pot.things(), &*ids(&["emberleaf", "slowsalt"]));
    let full = pot.clone();
    assert_eq!((gather(&mut pot, "small", &["frostcap"]), pot), (vec![], full));
}

#[test]
fn a_full_pot_and_a_full_bag_lose_nothing() {
    let (m, mut book, mut pot) = (things(), Notebook::default(), Pot::default());
    let (mut bag, s) = bag(&[("rootle", 40)]);
    let way = RecordId::new("pot");
    while pot.throw_in(&m, &way, s[0], &mut bag).is_ok() {}
    let places = m.way(&way).unwrap().places;
    assert_eq!((pot.things().len(), pot.throw_in(&m, &way, s[0], &mut bag)), (usize::from(places), Err(Refusal::Full)));
    assert_eq!(has(&bag), [("rootle", 40 - u32::from(places))]);
    let made = m.mix(&way, pot.things(), MASTER).unwrap();
    bag.add(made.item.clone(), u32::MAX, made.attrs()).unwrap();
    let before = (pot.clone(), bag.clone(), book.clone());
    assert_eq!(pot.make(&m, &way, MASTER, &mut bag, &mut book), Err(Refusal::NoRoom));
    assert_eq!((pot, bag, book), before);
}
