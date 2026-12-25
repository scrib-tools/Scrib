use sf_effects::Tag;
use sf_records::{RecordDb, RecordFormat, RecordId, apply_record_file};
use sf_rpg::{Attrs, Inventory, Loadout, StackId};

use crate::{Expected, Made, Maker, Making, Notebook, Refusal, Staged, register_kinds};

/// Made-up things: two ways, and results of four kinds, by records alone.
pub(crate) const THINGS: &str = r#"[
  define(kind: "sf.craft.traits", id: "rootle", value: {"food": 1, "taste.sweet": 1, "healing": 2}),
  define(kind: "sf.craft.traits", id: "fishling", value: {"food": 1, "food.fish": 1, "healing": 1}),
  define(kind: "sf.craft.traits", id: "emberleaf", value: {"herb": 1, "temper.warm": 3}),
  define(kind: "sf.craft.traits", id: "frostcap", value: {"herb": 1, "temper.cold": 2}),
  define(kind: "sf.craft.traits", id: "slowsalt", value: {"spice": 1, "lasting": 1}),
  define(kind: "sf.craft.traits", id: "stick", value: {"shaft": 1, "wood": 1}),
  define(kind: "sf.craft.traits", id: "barb", value: {"point": 1, "sharp": 4}),
  define(kind: "sf.craft.traits", id: "fizzpowder", value: {"explosive": 5}),
  define(kind: "sf.craft.traits", id: "lampfat", value: {"oily": 2, "flammable": 1}),

  define(kind: "sf.craft.way", id: "pot", value: (label: "way-pot", places: 5, quality: (0.5, 1.0), otherwise: Some("mush"), taste: Some("taste"))),
  define(kind: "sf.craft.way", id: "bench", value: (label: "way-bench", places: 3, otherwise: Some("bundle"))),

  define(kind: "sf.craft.outcome", id: "mush", value: (item: "mush", is: ["food"])),
  define(kind: "sf.craft.outcome", id: "meal", value: (ways: ["pot"], needs: [(any: [Trait("food")])], without: ["explosive", "wood"], item: "meal", is: ["food"])),
  define(kind: "sf.craft.outcome", id: "chowder", value: (ways: ["pot"], needs: [(any: [Item("rootle")]), (any: [Item("fishling")])], without: ["explosive"], item: "chowder", is: ["food"])),
  define(kind: "sf.craft.outcome", id: "draught", value: (ways: ["pot"], needs: [(any: [Trait("herb")], count: 2)], without: ["food", "explosive", "wood"], item: "draught", is: ["drink"])),
  define(kind: "sf.craft.outcome", id: "bundle", value: (item: "bundle")),
  define(kind: "sf.craft.outcome", id: "arrow", value: (ways: ["bench"], needs: [(any: [Trait("shaft")]), (any: [Trait("point"), Trait("explosive")])], item: "arrow", is: ["arrow"], amount: 2, more: Some((tag: "shaft", times: 3)))),
  define(kind: "sf.craft.outcome", id: "bomb", value: (ways: ["bench"], total: {"explosive": 8}, without: ["shaft"], item: "bomb", is: ["bomb"])),

  define(kind: "sf.craft.power", id: "heals", value: (label: "power-heals", on: ["food", "drink"], from: [(tag: "healing", times: 2)])),
  define(kind: "sf.craft.power", id: "warms", value: (label: "power-warms", on: ["food", "drink"], from: [(tag: "temper.warm")], boost: [(tag: "lasting", times: 0.5)], clash: Some("temper"), most: Some(10))),
  define(kind: "sf.craft.power", id: "cools", value: (label: "power-cools", on: ["food", "drink"], from: [(tag: "temper.cold")], clash: Some("temper"))),
  define(kind: "sf.craft.power", id: "pierces", value: (label: "power-pierces", on: ["arrow"], from: [(tag: "sharp")], combine: Most)),
  define(kind: "sf.craft.power", id: "bursts", value: (label: "power-bursts", on: ["arrow", "bomb"], from: [(tag: "explosive")], fixed: true)),

  define(kind: "sf.craft.page", id: "grandmas_soup", value: (way: "pot", items: ["fishling", "rootle"])),
]"#; // content: code (test fixture)

pub(crate) fn read(files: &[&str]) -> (Making, Vec<String>) {
    let mut db = RecordDb::new();
    register_kinds(&mut db).unwrap();
    for (n, file) in files.iter().enumerate() {
        let source = db.add_source(format!("mod {n}"), &[]);
        let applied = apply_record_file(&mut db, source, file, RecordFormat::Ron).unwrap();
        assert!(applied.errors.is_empty(), "{applied:?}");
    }
    let (making, issues) = Making::build(&db);
    (making, issues.iter().map(ToString::to_string).collect())
}

pub(crate) fn things() -> Making {
    let (making, issues) = read(&[THINGS]);
    assert_eq!(issues, Vec::<String>::new());
    making
}

pub(crate) fn ids(items: &[&str]) -> Vec<RecordId> {
    items.iter().map(|i| RecordId::new(i)).collect()
}

pub(crate) const MASTER: Maker = Maker { skill: 1.0, table: 1.0 };

fn made(making: &Making, way: &str, items: &[&str], maker: Maker) -> Made {
    making.mix(&RecordId::new(way), &ids(items), maker).unwrap()
}

/// The item, how many, and the powers, short.
fn short(made: &Made) -> (&str, u32, Vec<(&str, f32)>) {
    (made.item.as_str(), made.amount, made.powers.iter().map(|(id, s)| (id.as_str(), *s)).collect())
}

fn best(making: &Making, way: &str, items: &[&str]) -> (String, u32, Vec<(String, f32)>) {
    let made = made(making, way, items, MASTER);
    let (item, amount, powers) = short(&made);
    (item.to_owned(), amount, powers.into_iter().map(|(p, s)| (p.to_owned(), s)).collect())
}

fn is(item: &str, amount: u32, powers: &[(&str, f32)]) -> (String, u32, Vec<(String, f32)>) {
    (item.to_owned(), amount, powers.iter().map(|(p, s)| ((*p).to_owned(), *s)).collect())
}

#[test]
fn four_kinds_come_out_of_two_ways() {
    let m = things();
    assert_eq!(best(&m, "pot", &["rootle"]), is("meal", 1, &[("heals", 4.0)]), "food");
    assert_eq!(best(&m, "pot", &["emberleaf", "emberleaf"]), is("draught", 1, &[("warms", 6.0)]), "a potion");
    assert_eq!(best(&m, "bench", &["stick", "barb"]), is("arrow", 5, &[("pierces", 4.0)]), "arrows");
    assert_eq!(best(&m, "bench", &["stick", "fizzpowder"]), is("arrow", 5, &[("bursts", 5.0)]), "arrows of another tip");
    assert_eq!(best(&m, "bench", &["fizzpowder", "fizzpowder", "lampfat"]), is("bomb", 1, &[("bursts", 10.0)]), "a bomb");
}

#[test]
fn something_always_comes_out() {
    let m = things();
    let all = ["rootle", "fishling", "emberleaf", "frostcap", "slowsalt", "stick", "barb", "fizzpowder", "lampfat", "an old boot"];
    for way in ["pot", "bench"] {
        for a in all {
            assert!(made(&m, way, &[a], Maker::default()).amount > 0, "{way}: {a}");
            for b in all {
                assert!(made(&m, way, &[a, b], Maker::default()).amount > 0, "{way}: {a}, {b}");
            }
        }
    }
    assert_eq!(best(&m, "pot", &["an old boot", "stick"]), is("mush", 1, &[]), "a thing no record speaks of");
    assert_eq!(best(&m, "pot", &["rootle", "stick"]), is("mush", 1, &[("heals", 4.0)]), "a spoiled meal still fills");
    let pot = RecordId::new("pot");
    assert_eq!(m.mix(&pot, &[], MASTER), None, "nothing in");
    assert_eq!(m.mix(&pot, &ids(&["rootle"; 6]), MASTER), None, "more than the pot holds");
}

#[test]
fn a_combination_that_names_its_things_wins_in_any_order() {
    let m = things();
    let soup = is("chowder", 1, &[("heals", 6.0)]);
    assert_eq!(best(&m, "pot", &["rootle", "fishling"]), soup);
    assert_eq!(best(&m, "pot", &["fishling", "rootle"]), soup);
    assert_eq!(best(&m, "pot", &["rootle", "rootle"]).0, "meal", "one of the two is not enough");
}

#[test]
fn a_thing_that_answers_two_needs_goes_where_it_is_wanted() {
    let more = r#"[
      define(kind: "sf.craft.traits", id: "spearwood", value: {"shaft": 1, "point": 1, "sharp": 1}),
    ]"#; // content: code (test fixture)
    let (m, _) = read(&[THINGS, more]);
    assert_eq!(best(&m, "bench", &["spearwood", "stick"]).0, "arrow", "the first thing is the point, though it is a shaft too");
    assert_eq!(best(&m, "bench", &["stick", "spearwood"]).0, "arrow");
    assert_eq!(best(&m, "bench", &["spearwood"]).0, "bundle", "one thing is not both");
}

#[test]
fn opposites_weaken_each_other_and_a_spice_adds() {
    let m = things();
    assert_eq!(best(&m, "pot", &["emberleaf", "frostcap"]), is("draught", 1, &[("warms", 1.0)]));
    assert_eq!(best(&m, "pot", &["emberleaf", "emberleaf", "frostcap", "frostcap", "frostcap"]), is("draught", 1, &[]), "as much of each");
    assert_eq!(best(&m, "pot", &["emberleaf", "emberleaf", "slowsalt", "slowsalt"]), is("draught", 1, &[("warms", 10.0)]), "12, at most 10");
    assert_eq!(best(&m, "pot", &["slowsalt", "slowsalt"]), is("mush", 1, &[]), "a spice alone is nothing");
}

#[test]
fn a_beginner_makes_a_weaker_thing_and_a_good_table_a_better_one() {
    let m = things();
    let strength = |skill, table| made(&m, "pot", &["rootle"], Maker { skill, table }).powers[0].1;
    assert_eq!((strength(0.0, 1.0), strength(0.5, 1.0), strength(1.0, 1.0), strength(1.0, 1.5)), (2.0, 3.0, 4.0, 6.0));
    let powder = made(&m, "bench", &["fizzpowder", "fizzpowder"], Maker { skill: 0.0, table: 2.0 });
    assert_eq!(short(&powder).2, [("bursts", 10.0)], "`fixed`: the maker changes nothing");
}

#[test]
fn a_fifth_kind_is_a_file() {
    let coating = r#"[
      define(kind: "sf.craft.outcome", id: "coating", value: (ways: ["bench"], needs: [(any: [Trait("oily")]), (any: [Trait("herb")])], item: "coating", is: ["coating"], amount: 3)),
      define(kind: "sf.craft.power", id: "burns", value: (label: "power-burns", on: ["coating"], from: [(tag: "flammable"), (tag: "temper.warm", times: 2)])),
      patch(kind: "sf.craft.way", id: "bench", set: {"places": 4}),
    ]"#; // content: code (test fixture)
    let (m, issues) = read(&[THINGS, coating]);
    assert!(issues.is_empty(), "{issues:?}");
    assert_eq!(best(&m, "bench", &["lampfat", "emberleaf"]), is("coating", 3, &[("burns", 7.0)]));
    assert_eq!(best(&m, "bench", &["lampfat"; 4]).0, "bundle", "four places now");
}

#[test]
fn a_wrong_record_is_left_out_and_named() {
    let wrong = r#"[
      define(kind: "sf.craft.way", id: "a", value: (label: "a", places: 2, otherwise: Some("nowhere"))),
      define(kind: "sf.craft.way", id: "b", value: (label: "b", places: 2, otherwise: Some("arrow"))),
      define(kind: "sf.craft.way", id: "c", value: (label: "c", places: 1, least: 2)),
      define(kind: "sf.craft.way", id: "own", value: (label: "own", places: 4)),
      define(kind: "sf.craft.traits", id: "void", value: {"food": 0}),
      define(kind: "sf.craft.power", id: "p", value: (label: "p", from: [])),
      define(kind: "sf.craft.outcome", id: "o", value: (item: "")),
      define(kind: "sf.craft.page", id: "torn", value: (way: "own", items: ["x"])),
    ]"#; // content: code (test fixture)
    let (m, issues) = read(&[THINGS, wrong]);
    for named in ["way `a`: `otherwise` names no", "way `b`: `otherwise` names `arrow`, which asks", "way `c`: `least`", "traits `void`", "power `p`", "outcome `o`", "page `torn`"] {
        assert!(issues.iter().any(|i| i.contains(named)), "{named}: {issues:#?}");
    }
    assert_eq!(issues.len(), 7);
    assert!(m.way(&RecordId::new("own")).is_some(), "a way of the game's own rules is fine");
    assert_eq!(m.mix(&RecordId::new("own"), &ids(&["rootle"]), MASTER), None);
}

#[test]
fn the_notebook_learns_by_tasting_mixing_and_pages() {
    let m = things();
    let (pot, mut book) = (RecordId::new("pot"), Notebook::default());
    let rootle = RecordId::new("rootle");
    assert_eq!(book.taste(&m, &rootle), Some(Tag::new("healing")), "the strongest first");
    assert_eq!(book.taste(&m, &rootle), Some(Tag::new("food")));
    assert_eq!(book.taste(&m, &rootle), Some(Tag::new("taste.sweet")));
    assert_eq!(book.taste(&m, &rootle), None, "nothing more to learn");

    let mix = ids(&["emberleaf", "emberleaf", "slowsalt"]);
    let made = m.mix(&pot, &mix, MASTER).unwrap();
    assert_eq!(book.expect(&m, &pot, &mix, &made), Expected { outcome: None, powers: vec![None] }, "never tried");
    assert!(book.write(&m, &pot, &mix, &made));
    assert!(!book.write(&m, &pot, &mix, &made), "on a page already");
    let other = ids(&["slowsalt", "emberleaf", "emberleaf"]);
    assert_eq!(book.expect(&m, &pot, &other, &made).outcome, Some(RecordId::new("draught")), "in any order");
    assert_eq!(book.known(&RecordId::new("emberleaf")).collect::<Vec<_>>(), [&Tag::new("temper.warm")]);
    assert_eq!(book.known(&RecordId::new("slowsalt")).collect::<Vec<_>>(), [&Tag::new("lasting")]);
    // Another mix with a leaf that is known now.
    let mix = ids(&["emberleaf", "frostcap"]);
    let made = m.mix(&pot, &mix, MASTER).unwrap();
    assert_eq!(book.expect(&m, &pot, &mix, &made).powers, [Some((RecordId::new("warms"), 1.0))]);

    let soup = ids(&["rootle", "fishling"]);
    assert!(book.find(&m, &RecordId::new("grandmas_soup")));
    assert!(!book.find(&m, &RecordId::new("grandmas_soup")), "read before");
    assert!(!book.page(&pot, &soup).unwrap().tried);
    assert_eq!(book.known(&RecordId::new("fishling")).count(), 0, "reading is not trying");
    let made = m.mix(&pot, &soup, MASTER).unwrap();
    assert!(book.write(&m, &pot, &soup, &made), "found, now tried");
    assert_eq!(book.pages().count(), 2);

    let saved = postcard::to_stdvec(&book).unwrap();
    assert_eq!(postcard::from_bytes::<Notebook>(&saved).unwrap(), book);
}

#[test]
fn staging_moves_nothing_and_follows_the_stacks() {
    let text = r#"[
      define(kind: "sf.craft.way", id: "small", value: (label: "s", places: 3, least: 2, accepts: ["food", "herb"], otherwise: Some("mush"), taste: Some("taste"))),
      define(kind: "sf.craft.way", id: "strict", value: (label: "s", places: 3, twins: false, otherwise: Some("mush"))),
    ]"#; // content: code (test fixture)
    let (m, _) = read(&[THINGS, text]);
    let mut bag = Inventory::default();
    let mut put = |item: &str, count| bag.add(RecordId::new(item), count, Attrs::new()).unwrap();
    let (rootle, leaf, boot) = (put("rootle", 5), put("emberleaf", 1), put("old boot", 1));
    let mut loadout = Loadout::new();
    let odd = loadout.add(RecordId::new("barb"), 1, Attrs::new()).unwrap();
    let tried = Staged::default().taste(&m, &RecordId::new("small"), odd, &mut loadout, &mut Notebook::default());
    assert_eq!((tried, loadout.inventory().stacks().len()), (Err(Refusal::Unfit), 1), "only what goes in can be tried");
    let (small, strict) = (m.way(&RecordId::new("small")).unwrap(), m.way(&RecordId::new("strict")).unwrap());
    let fits = |item: &RecordId| m.fits(small, item);

    let mut staged = Staged::default();
    assert_eq!(staged.add(small, &bag, boot, fits), Err(Refusal::Unfit));
    assert_eq!(staged.add(small, &bag, StackId(99), fits), Err(Refusal::Gone));
    staged.add(small, &bag, leaf, fits).unwrap();
    assert_eq!(staged.add(small, &bag, leaf, fits), Err(Refusal::Gone), "there is one leaf");
    assert_eq!(staged.ready(small, &bag), Err(Refusal::TooFew));
    staged.remove(0);
    staged.remove(7);
    staged.add(small, &bag, rootle, fits).unwrap();
    staged.add(small, &bag, rootle, fits).unwrap();
    assert_eq!((staged.ready(small, &bag), staged.most(&bag)), (Ok(()), 2), "five roots, two at a time");
    assert_eq!(staged.costs(2), [(rootle, 4)]);
    staged.add(small, &bag, leaf, fits).unwrap();
    assert_eq!(staged.add(small, &bag, rootle, fits), Err(Refusal::Full));
    assert_eq!(staged.items(&bag), ids(&["rootle", "rootle", "emberleaf"]));

    staged.count = 9;
    staged.settle(&bag);
    assert_eq!(staged.count, 1);
    bag.take(rootle, 4).unwrap();
    bag.take(leaf, 1).unwrap();
    staged.settle(&bag);
    assert_eq!(staged.slots, [rootle], "one root is left, and no leaf");

    let mut one = Staged::default();
    one.add(strict, &bag, rootle, |_| true).unwrap();
    assert_eq!(one.add(strict, &bag, rootle, |_| true), Err(Refusal::Twin));
}
