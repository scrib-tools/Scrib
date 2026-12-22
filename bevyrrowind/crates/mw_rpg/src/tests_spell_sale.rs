//! Buying spells (A5), exact: which spells are listed, their order and prices, the purchase's effects and a stale row.
//! Made-up spells, vanilla GMSTs (`fSpellValueMult` 10), and even terms (the buying offer is the base price).

use mw_stats::MwGmst;
use sf_records::{RecordDb, RecordId};
use sf_rpg::service::{EntryDetail, EntryId, EntryRefusal, EntryState, LabelRef, ServiceEffect};
use tes3::esp::{Npc, Race, Spell, SpellType};

use crate::{BarterTerms, PartyTerms, SpellSale, spell_effects_label, spell_entries, spell_purchase};

fn id(s: &str) -> RecordId {
    RecordId::new(s)
}

fn even() -> BarterTerms {
    let side = PartyTerms { mercantile: 30.0, luck: 40.0, personality: 40.0, fatigue_term: 1.25 };
    BarterTerms { merchant_is_creature: false, disposition: 50, pc: side, npc: side }
}

/// The seller's race lists `gift`, a plain spell.
fn db() -> RecordDb {
    let mut db = RecordDb::new();
    mw_records::register_kinds(&mut db).unwrap();
    let src = db.add_source("test", &[]);
    for (key, name, kind) in [
        ("spark", "moss Spark", SpellType::Spell),
        ("mist", "Bog Mist", SpellType::Spell),
        ("gift", "Birth Gift", SpellType::Spell),
        ("roar", "Roar", SpellType::Power),
        ("hide", "Hide", SpellType::Ability),
        ("rot", "Rot", SpellType::Disease),
    ] {
        let mut spell = Spell { id: key.into(), name: name.into(), ..Default::default() };
        spell.data.spell_type = kind;
        db.define(src, id(key), spell).unwrap();
    }
    db.define(src, id("mossfolk"), Race { id: "mossfolk".into(), spells: vec!["Gift".into()], ..Default::default() }).unwrap();
    db.define(src, id("sage"), Npc { id: "sage".into(), race: "Mossfolk".into(), ..Default::default() }).unwrap();
    db
}

fn sale(stock: &[(&str, i32)], known: &[&str]) -> SpellSale {
    SpellSale { stock: stock.iter().map(|(s, cost)| (id(s), *cost)).collect(), known: known.iter().map(|s| id(s)).collect(), idle: Vec::new() }
}

fn listed(sale: &SpellSale) -> Vec<(String, i64)> {
    let rows = spell_entries(&db(), &id("sage"), sale, Some(even()), &MwGmst::vanilla());
    rows.iter().map(|e| (e.id.0.as_str().to_owned(), e.price)).collect()
}

#[test]
fn known_spells_powers_and_race_powers_are_hidden() {
    let stock = [("spark", 5), ("mist", 5), ("gift", 5), ("roar", 0), ("hide", 0), ("rot", 0), ("no_such_record", 5)];
    let ids = |known: &[&str]| listed(&sale(&stock, known)).into_iter().map(|(s, _)| s).collect::<Vec<_>>();
    assert_eq!(ids(&[]), ["mist", "spark"]);
    assert_eq!(ids(&["mist"]), ["spark"]);
    assert!(ids(&["mist", "spark"]).is_empty());
}

#[test]
fn rows_are_sorted_by_name() {
    // "Bog Mist" before "moss Spark"; a spell twice in the stock is one row.
    let rows = listed(&sale(&[("spark", 5), ("mist", 5), ("spark", 5)], &[]));
    assert_eq!(rows.iter().map(|(s, _)| s.as_str()).collect::<Vec<_>>(), ["mist", "spark"]);
    let rows = spell_entries(&db(), &id("sage"), &sale(&[("spark", 5)], &[]), None, &MwGmst::vanilla());
    assert_eq!((&rows[0].label.0, &rows[0].detail), (&id("spark"), &EntryDetail::Text(spell_effects_label(&id("spark")))));
}

#[test]
fn the_price_is_openmws() {
    // max(1, cost x 10), then the buying offer; even terms leave it.
    assert_eq!(listed(&sale(&[("mist", 0), ("spark", 5)], &[])), [("mist".to_owned(), 1), ("spark".to_owned(), 50)]);
}

#[test]
fn a_spell_no_longer_sold_is_refused() {
    let (db, g, spark) = (db(), MwGmst::vanilla(), EntryId(id("spark")));
    let buy = |sale: &SpellSale| spell_purchase(&db, &id("sage"), sale, Some(even()), &g, &spark);
    assert_eq!(buy(&sale(&[("spark", 5)], &[])), Ok(vec![ServiceEffect::Pay { amount: 50 }, ServiceEffect::Grant { what: id("spark") }]));
    assert_eq!(buy(&sale(&[("mist", 5)], &[])), Err(EntryRefusal::Unknown), "no longer the seller's");
    assert_eq!(buy(&sale(&[("spark", 5)], &["spark"])), Err(EntryRefusal::Unknown), "known by now");
}

/// BG-450: no gold for a spell that does nothing; the row stays and says why.
#[test]
fn a_spell_that_does_nothing_is_shown_but_not_sold() {
    let (db, g, why) = (db(), MwGmst::vanilla(), LabelRef(id("nothing-yet")));
    let sale = SpellSale { idle: vec![(id("spark"), why.clone())], ..sale(&[("spark", 5), ("mist", 5)], &[]) };
    let states: Vec<_> = spell_entries(&db, &id("sage"), &sale, Some(even()), &g).into_iter().map(|e| e.state).collect();
    assert_eq!(states, [EntryState::Available, EntryState::Refused(why.clone())]);
    let buy = |spell: &str| spell_purchase(&db, &id("sage"), &sale, Some(even()), &g, &EntryId(id(spell)));
    assert_eq!(buy("spark"), Err(EntryRefusal::Refused(why)));
    assert!(buy("mist").is_ok());
}
