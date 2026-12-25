use sf_character::Person;
use sf_records::{RecordFormat, apply_record_file};
use tes3::esp::{Clothing, ClothingData, ClothingType, Race};

use super::*;

/// Made-up feet: worn shoes before the race, the race of who one became before the record's, the creature before its kin.
#[test]
fn the_nearest_rule_counts() {
    let mut db = RecordDb::new();
    db.register::<Npc>("NPC_").unwrap();
    db.register::<Creature>("CREA").unwrap();
    db.register::<Race>("RACE").unwrap();
    db.register::<Clothing>("CLOT").unwrap();
    mw_world::foot_prints::register_kinds(&mut db).unwrap();
    let src = db.add_source("test", &[]);
    let text = r#"[
        define(kind: "mw.foot.print", id: "item", value: (shape: "sole")),
        define(kind: "mw.foot.print", id: "item.stilts", value: (shape: "")),
        define(kind: "mw.foot.print", id: "race", value: (shape: "foot")),
        define(kind: "mw.foot.print", id: "race.zorp", value: (shape: "flipper", size: 2.0)),
        define(kind: "mw.foot.print", id: "mesh.quux", value: (shape: "stump")),
        define(kind: "mw.foot.print", id: "creature.quux_king", value: (shape: "crown")),
    ]"#;
    assert_eq!(apply_record_file(&mut db, src, text, RecordFormat::Ron).unwrap().errors, []);
    for (id, race) in [("ann", "Zorp"), ("bob", "Blip")] {
        db.define(src, RecordId::new(id), Npc { id: id.into(), race: race.into(), ..Npc::default() }).unwrap();
    }
    for id in ["slippers", "stilts"] {
        let data = ClothingData { clothing_type: ClothingType::Shoes, ..ClothingData::default() };
        db.define(src, RecordId::new(id), Clothing { id: id.into(), data, ..Clothing::default() }).unwrap();
    }
    for (id, mesh) in [("quux_king", "r\\Quux.NIF"), ("quux_calf", "r\\Quux.NIF"), ("fish", "r\\fish.nif")] {
        db.define(src, RecordId::new(id), Creature { id: id.into(), mesh: mesh.into(), ..Creature::default() }).unwrap();
    }
    let rules = EquipRules::from_db(&db);
    let of = |kind: &str, id: &str, state: &CharacterState| rule_of(&db, &rules, kind, &RecordId::new(id), state).map(|r| (r.shape.as_str(), r.size));
    let bare = CharacterState::default();
    let wears = |item: &str| CharacterState { worn: Some(vec![RecordId::new(item)]), ..CharacterState::default() };
    assert_eq!(of("NPC_", "ann", &bare), Some(("flipper", 2.0)));
    assert_eq!(of("NPC_", "bob", &bare), Some(("foot", 1.0)));
    assert_eq!(of("NPC_", "ann", &wears("slippers#7")), Some(("sole", 1.0)));
    assert_eq!(of("NPC_", "ann", &wears("stilts")), Some(("", 1.0)));
    let person = Person { race: RecordId::new("zorp"), female: false, head: None, hair: None, shape: sf_character::ShapeWeights::default() };
    assert_eq!(of("NPC_", "bob", &CharacterState { person: Some(person), ..CharacterState::default() }), Some(("flipper", 2.0)));
    assert_eq!(of("CREA", "quux_king", &bare), Some(("crown", 1.0)));
    assert_eq!(of("CREA", "quux_calf", &bare), Some(("stump", 1.0)));
    assert_eq!(of("CREA", "fish", &bare), None);
}
