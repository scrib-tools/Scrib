//! Whose row a record gets, and that a changed file changes it (made-up records).

use sf_records::{RecordFormat, SourceId, apply_record_file};

use super::*;

fn db(rows: &str) -> RecordDb {
    let mut db = RecordDb::new();
    db.register::<Npc>(mw_actors::NPC_KIND).unwrap();
    db.register::<Creature>(mw_actors::CREATURE_KIND).unwrap();
    sf_ai::register_move_kinds(&mut db).unwrap();
    let src: SourceId = db.add_source("test", &[]);
    for (id, class) in [("t_bo", "Roofer"), ("t_al", "Roofer"), ("t_cy", "Clerk")] {
        db.define(src, RecordId::new(id), Npc { id: id.into(), class: class.into(), ..Npc::default() }).unwrap();
    }
    for (id, creature_flags) in [("t_rat", CreatureFlags::WALKS), ("t_ogre", CreatureFlags::BIPED)] {
        db.define(src, RecordId::new(id), Creature { id: id.into(), creature_flags, ..Creature::default() }).unwrap();
    }
    let out = apply_record_file(&mut db, src, rows, RecordFormat::Ron).unwrap();
    assert!(out.errors.is_empty(), "{:?}", out.errors);
    db
}

fn drops(db: &RecordDb) -> String {
    let (moves, _) = MovesOf::from_db(db);
    let all = ["t_bo", "t_al", "t_cy", "t_rat", "t_ogre"].map(|id| of_record(&moves, db, &RecordId::new(id)).drop_m);
    format!("{all:?}")
}

#[test]
fn an_individual_wins_over_its_class_and_a_changed_file_changes_it() {
    let rows = r#"[
        define(kind: "sf.ai.moves_of", id: "npc:t_bo", value: (drop_m: 1.0)),
        define(kind: "sf.ai.moves_of", id: "class:roofer", value: (drop_m: 2.0)),
        define(kind: "sf.ai.moves_of", id: "npc", value: (drop_m: 3.0)),
        define(kind: "sf.ai.moves_of", id: "flag:biped", value: (drop_m: 4.0)),
        define(kind: "sf.ai.moves_of", id: "creature", value: ()),
    ]"#;
    assert_eq!(drops(&db(rows)), "[1.0, 2.0, 3.0, 0.0, 4.0]");
    let one_more = rows.replace("npc:t_bo", "creature:t_rat");
    assert_eq!(drops(&db(&one_more)), "[2.0, 2.0, 3.0, 1.0, 4.0]");
}

#[test]
fn the_shipped_rows_let_a_person_climb_and_a_rat_not() {
    let db = db(&mw_base::GAME.text("records/moves.ron"));
    let (moves, errors) = MovesOf::from_db(&db);
    assert!(errors.is_empty(), "{errors:?}");
    let of = |id| of_record(&moves, &db, &RecordId::new(id));
    assert!(of("t_cy").mantle_m > 2.25 && of("t_cy").vault);
    assert_eq!(of("t_rat"), LinkLimits::NONE);
    // No clips known: no mantle, no vault, the rest stays.
    let bare = playable(of("t_cy"), None, None);
    assert_eq!((bare.mantle_m, bare.vault, bare.drop_m), (0.0, false, of("t_cy").drop_m));
}
