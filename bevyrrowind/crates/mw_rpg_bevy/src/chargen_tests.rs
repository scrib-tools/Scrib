//! Character creation over the real install and the shipped flow (`base/records/chargen.ron`).

#![allow(clippy::float_cmp, reason = "exact values: chargen is logic")]

use std::sync::Arc;
use std::time::Duration;

use bevy_app::prelude::*;
use bevy_time::{Fixed, Time, TimePlugin, TimeUpdateStrategy};
use mw_game_core::player::PlayerCharacter;
use sf_effects_bevy::Effects;
use sf_records::{RecordDb, RecordFormat, apply_record_file};
use sf_stats_bevy::{StatTableRes, Stats};

use super::*;

/// The install's records with the shipped flow file, `edit` applied to its text. `None`: no install.
pub(crate) fn db(edit: impl Fn(String) -> String) -> Option<Arc<RecordDb>> {
    let mut db = mw_testkit::fresh_records()?;
    sf_rpg::chargen::register_kinds(&mut db).unwrap();
    let source = db.add_source("chargen-test", &[]);
    let text = edit(mw_base::GAME.text("records/chargen.ron"));
    let outcome = apply_record_file(&mut db, source, &text, RecordFormat::Ron).unwrap();
    assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    Some(Arc::new(db))
}

pub(crate) fn game(db: Arc<RecordDb>) -> App {
    let mut app = App::new();
    app.add_plugins(TimePlugin)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(Time::<Fixed>::from_hz(60.0));
    crate::stats::add(&mut app, Some(db));
    app.update();
    app
}

/// `(base, modified or a pool's max)` of `key` on the player's sheet.
pub(crate) fn stat(app: &mut App, key: &str) -> (f32, f32) {
    let table = app.world().resource::<StatTableRes>().0.clone();
    let idx = table.find(key).unwrap_or_else(|| panic!("no stat {key}"));
    let mut q = app.world_mut().query_filtered::<&Stats, With<PlayerCharacter>>();
    let v = q.single(app.world()).unwrap().view(&table);
    let pool = matches!(key, "health" | "magicka" | "fatigue");
    (v.base(idx), if pool { v.max(idx) } else { v.modified(idx) })
}

pub(crate) fn known(app: &mut App) -> Vec<String> {
    let mut q = app.world_mut().query_filtered::<&Effects, With<PlayerCharacter>>();
    q.single(app.world()).unwrap().book.known().iter().map(|s| s.as_str().to_ascii_lowercase()).collect()
}

#[test]
fn the_quick_start_is_a_character_that_can_fight_and_cast() {
    let Some(db) = db(|t| t) else { return };
    let mut app = game(db.clone());
    let identity = app.world().resource::<PlayerIdentity>().clone();
    println!("{}", describe(&identity));
    // The game's own load (mods, record kinds) gives the same character.
    assert_eq!(quick_start(&mw_testkit::game().unwrap().db), Some(identity.clone()));
    let skills = ["block", "restoration", "longblade", "destruction", "alteration"];
    for key in skills.into_iter().chain(["strength", "endurance", "health", "magicka", "fatigue"]) {
        println!("{key} {:?}", stat(&mut app, key));
    }
    println!("spells {:?}", known(&mut app));
    assert!(skills.into_iter().all(|k| stat(&mut app, k).0 >= 30.0), "every major skill is trained");
    assert!(stat(&mut app, "longblade").0 > 30.0 && stat(&mut app, "destruction").0 > 30.0);
    let stats = app.world().resource::<crate::stats::MwStats>().clone();
    let by_skill = stats.skill_spells(&stats.player_ops(Some(&identity)), &[]);
    assert!(!by_skill.is_empty(), "the skills give start spells");
    let spells = known(&mut app);
    assert!(by_skill.iter().all(|s| spells.contains(&s.to_ascii_lowercase())), "{spells:?}");
    let health = stat(&mut app, "health").1;
    let bare = game(mw_testkit::vanilla().unwrap().db.clone());
    let mut bare = bare;
    assert!(bare.world().get_resource::<PlayerIdentity>().is_none(), "no flow: the `player` record");
    assert!(health > stat(&mut bare, "health").1, "{health}");
}

#[test]
fn a_high_elf_mage_under_the_apprentice_has_race_class_and_sign() {
    let Some(db) = db(|t| t) else { return };
    let mut app = game(db);
    let identity = PlayerIdentity {
        name: "Made Up".into(),
        race: RecordId::new("High Elf"),
        female: true,
        class: RecordId::new("Mage"),
        birthsign: Some(RecordId::new("Elfborn")),
        head: None,
        hair: None,
        ..PlayerIdentity::default()
    };
    crate::stats::apply_identity(app.world_mut(), HOST_KEY, identity).unwrap();
    app.update();
    // OpenMW buildPlayer: 5 + race bonus, +25 major, +10 minor, +5 specialization.
    assert_eq!(stat(&mut app, "destruction").0, 45.0);
    assert_eq!(stat(&mut app, "enchant").0, 30.0);
    assert_eq!(stat(&mut app, "longblade").0, 5.0);
    // Intelligence 50 + 10 favoured; magicka x (1 + High Elf 1.5 + Apprentice 1.5).
    assert_eq!(stat(&mut app, "intelligence").0, 60.0);
    assert_eq!(stat(&mut app, "magicka").1, 240.0);
    let spells = known(&mut app);
    for wanted in ["magicka mult bonus_15", "weakness fire_50", "elfborn ability"] {
        assert!(spells.contains(&wanted.to_owned()), "{wanted}: {spells:?}");
    }
    assert!(spells.len() > 7, "skill spells beside the race's and the sign's: {spells:?}");
}

#[test]
fn the_flow_file_decides_the_character_and_a_bad_pick_falls_back() {
    let Some(warrior) = db(|t| t.replace("Some(\"Spellsword\")", "Some(\"Warrior\")")) else { return };
    let mut app = game(warrior);
    assert_eq!(app.world().resource::<PlayerIdentity>().class, RecordId::new("Warrior"));
    assert_eq!(stat(&mut app, "destruction").0, 15.0, "no longer a caster");
    assert_eq!(stat(&mut app, "heavyarmor").0, 35.0);

    // The console changes one pick on the living player.
    console(app.world_mut(), "class Spellsword").unwrap();
    assert_eq!(stat(&mut app, "destruction").0, 45.0);
    assert!(console(app.world_mut(), "class nonesuch").is_err());
    assert_eq!(stat(&mut app, "destruction").0, 45.0);

    let mut app = game(db(|t| t.replace("Some(\"Dark Elf\")", "Some(\"Nonesuch\")")).unwrap());
    assert!(app.world().get_resource::<PlayerIdentity>().is_none());
    assert_eq!(stat(&mut app, "health").1, 30.0, "the `player` record");
}

/// BG-385: the avatar's body and what the people know follow the choice, an avatar spawned later gets it too, and
/// without an identity both are the `player` record's again.
#[test]
fn the_avatar_and_the_talk_follow_the_choice() {
    let Some(db) = db(|t| t) else { return };
    let mut app = game(db);
    app.add_systems(Update, show_identity);
    let spawn = |app: &mut App| app.world_mut().spawn((PlayerAvatar, Character::record("NPC_", RecordId::new("player")))).id();
    let person = |app: &App, e| match app.world().get::<Character>(e) {
        Some(Character::Record { state, .. }) => state.person.clone(),
        _ => panic!("a record character"),
    };
    let first = spawn(&mut app);
    app.update();
    assert_eq!(person(&app, first).map(|p| p.race), Some(app.world().resource::<PlayerIdentity>().race.clone()), "the quick start");
    console(app.world_mut(), "race high elf").unwrap();
    console(app.world_mut(), "sex female").unwrap();
    let late = spawn(&mut app);
    app.update();
    for e in [first, late] {
        let p = person(&app, e).expect("a person");
        assert_eq!((p.race.as_str(), p.female), ("high elf", true));
        assert!(p.head.is_some() && p.hair.is_some(), "{p:?}");
    }
    app.world_mut().remove_resource::<PlayerIdentity>();
    app.update();
    assert_eq!(person(&app, first), None, "nobody made: the record");
}

/// As in Morrowind, a new character starts with nothing in its hand (owner 2026-12-25).
#[test]
fn a_new_character_starts_with_empty_hands() {
    let Some(db) = db(|t| t) else { return };
    let mut app = game(db.clone());
    app.insert_resource(crate::dialogue::Rpg::new(db.clone()).unwrap());
    let carried = |app: &App| app.world().resource::<crate::dialogue::Rpg>().state.pc.loadout.inventory().clone();
    let before = carried(&app);
    give_start(app.world_mut());
    assert_eq!(carried(&app), before, "New Game gives nothing");
    assert!(db.get::<ChargenFlow>(&RecordId::new(NEW_GAME_FLOW)).unwrap().grants.is_empty());
}

/// F4c: a flow whose `grants` say so (a mod's) starts a character with the weapon of its best weapon skill in hand, one per new game.
#[test]
fn a_flow_can_start_a_character_with_the_weapon_it_is_best_at() {
    let gift = |id: &str| format!(r#"[item(id: "{id}", wear: true)]"#);
    let weapons = [("longblade", "iron longsword"), ("shortblade", "iron shortsword"), ("bluntweapon", "iron club"), ("axe", "iron war axe"), ("spear", "iron spear")]
        .map(|(skill, id)| format!(r#"("{skill}", {})"#, gift(id)));
    let grants = format!("], grants: [best_of([{}])])),\n]", weapons.join(", "));
    let Some(db) = db(|t| {
        let end = t.rfind("])),").expect("the flow is the file's last record");
        format!("{}{grants}", &t[..end])
    }) else {
        return;
    };
    let mut app = game(db.clone());
    // (A High Elf has no weapon bonus; an Orc's breaks the Barbarian's tie of axe and club.)
    let picks = [
        ("high elf", "Spellsword", "iron longsword"),
        ("high elf", "Agent", "iron shortsword"),
        ("high elf", "Healer", "iron club"),
        ("orc", "Barbarian", "iron war axe"),
    ];
    for (race, class, weapon) in picks {
        console(app.world_mut(), &format!("race {race}")).unwrap();
        console(app.world_mut(), &format!("class {class}")).unwrap();
        app.insert_resource(crate::dialogue::Rpg::new(db.clone()).unwrap());
        give_start(app.world_mut());
        let loadout = &app.world().resource::<crate::dialogue::Rpg>().state.pc.loadout;
        let hand = loadout.slot(mw_rpg::MwSlot::CarriedRight.id()).and_then(|s| loadout.inventory().get(s)).map(|s| (s.item.clone(), s.count));
        assert_eq!(hand, Some((RecordId::new(weapon), 1)), "{race} {class}");
    }
    // Every weapon the file names can be held.
    let rules = mw_rpg::MwEquipRules::from_records(&db);
    let flow = db.get::<ChargenFlow>(&RecordId::new(NEW_GAME_FLOW)).unwrap();
    let sf_rpg::chargen::Grant::BestOf(entries) = &flow.grants[0] else { panic!("the weapons") };
    for (stat, grants) in entries {
        for g in item_grants(grants, &|_| None) {
            assert!(rules.kind(&RecordId::new(&g.id)).is_some(), "{stat}: {}", g.id);
        }
        assert!(app.world().resource::<StatTableRes>().0.find(stat).is_some(), "{stat}");
    }
}
