//! A class of the player's own, through a real save file.

use mw_game_core::player::HOST_KEY;
use mw_rpg_bevy::chargen_made::{DRAFT, become_new};
use mw_rpg_bevy::effects::test_records::{CASTER_CLASS, CASTER_RACE, people_db};
use mw_rpg_bevy::stats::{MwStats, apply_identity, player_sheet_save, restore_player_sheet};
use sf_stats_bevy::sf_stats::SheetSave;
use tes3::esp::{AttributeId, Class, ClassData, ClassFlags, SkillId, Specialization};

use super::commands::{game_over, ticks};
use super::*;

fn game_in(root: PathBuf) -> App {
    game_over(root, people_db())
}

fn game(name: &str) -> (App, PathBuf) {
    let root = temp_root(name);
    (game_in(root.clone()), root)
}

fn class(name: &str) -> Class {
    let data = ClassData {
        attribute1: AttributeId::Luck,
        attribute2: AttributeId::Endurance,
        specialization: Specialization::Stealth,
        major1: SkillId::HandToHand,
        major2: SkillId::Marksman,
        major3: SkillId::Block,
        major4: SkillId::Alchemy,
        major5: SkillId::Speechcraft,
        minor1: SkillId::Armorer,
        minor2: SkillId::Enchant,
        minor3: SkillId::Axe,
        minor4: SkillId::Sneak,
        minor5: SkillId::Mysticism,
        flags: ClassFlags::PLAYABLE,
        ..ClassData::default()
    };
    Class { name: name.into(), description: "Made up.".into(), data, ..Class::default() }
}

fn who(class: &str) -> PlayerIdentity {
    PlayerIdentity { name: "Made Up".into(), race: RecordId::new(CASTER_RACE), class: RecordId::new(class), ..PlayerIdentity::default() }
}

/// The player becomes a character with a class of their own; its record's id.
fn become_a(app: &mut App, name: &str) -> RecordId {
    become_new(app.world_mut(), HOST_KEY, who(DRAFT), Some(&class(name))).unwrap();
    ticks(app);
    let id = app.world().resource::<PlayerIdentity>().class.clone();
    assert_ne!(id, RecordId::new(DRAFT), "never in a save");
    id
}

/// The class `id` as those who read it have it: the talk, the bag, the player's numbers.
fn read(app: &App, id: &RecordId) -> Option<Class> {
    let w = app.world();
    let all = [
        w.resource::<Rpg>().records().get::<Class>(id).cloned(),
        w.resource::<mw_rpg_bevy::inventory::ItemRecords>().0.get::<Class>(id).cloned(),
        w.resource::<MwStats>().db.get::<Class>(id).cloned(),
    ];
    assert!(all.iter().all(|c| *c == all[0]), "{all:?}");
    all[0].clone().map(|c| Class { id: String::new(), ..c })
}

fn sheet(app: &App) -> SheetSave {
    player_sheet_save(app.world(), HOST_KEY).expect("a player")
}

#[test]
fn a_class_of_ones_own_is_the_same_after_save_and_load() {
    const { assert!(sections::order::RECORDS < sections::order::CHARACTERS, "the class is there before the player who has it") };
    let (mut app, root) = game("made-class");
    apply_identity(app.world_mut(), HOST_KEY, who(CASTER_CLASS)).unwrap();
    let other = sheet(&app);
    let id = become_a(&mut app, "Pebble Counter");
    let (made, numbers) = (read(&app, &id), sheet(&app));
    assert_eq!(made, Some(class("Pebble Counter")), "every skill and attribute as picked");
    assert_ne!(numbers, other, "it has numbers of its own");
    let mut file = save_file(&mut app);
    // Twice: what a load brings is saved again.
    for _ in 0..2 {
        let mut app = game_in(root.clone());
        assert_eq!(read(&app, &id), None);
        load_file(&mut app, file);
        ticks(&mut app);
        assert_eq!(app.world().get_resource::<PlayerIdentity>(), Some(&who(id.as_str())));
        assert_eq!((read(&app, &id), sheet(&app)), (made.clone(), numbers.clone()));
        file = save_file(&mut app);
        // What a save lacks is built from the class: not the `player` record's.
        restore_player_sheet(app.world_mut(), HOST_KEY, None, None);
        assert_eq!(sheet(&app), numbers);
    }
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_save_or_a_new_game_without_one_leaves_none() {
    let (mut app, root) = game("made-class-none");
    apply_identity(app.world_mut(), HOST_KEY, who(CASTER_CLASS)).unwrap();
    ticks(&mut app);
    sf_save_bevy::capture_baseline(app.world_mut());
    let plain = save_file(&mut app);
    let numbers = sheet(&app);
    let gone = |app: &App, id: &RecordId| {
        assert_eq!(read(app, id), None);
        assert_eq!(*app.world().resource::<CreatedRecords>().overlay(), sections::RecordOverlay::default());
        assert_eq!(app.world().get_resource::<PlayerIdentity>(), Some(&who(CASTER_CLASS)));
        assert_eq!(sheet(app), numbers);
    };
    let id = become_a(&mut app, "Pebble Counter");
    let own = save_file(&mut app);
    load_file(&mut app, plain);
    gone(&app, &id);
    load_file(&mut app, own);
    assert_eq!(read(&app, &id), Some(class("Pebble Counter")));
    sf_save_bevy::apply_baseline(app.world_mut()).unwrap();
    gone(&app, &id);
    // The next new game's own class is the only one.
    let next = become_a(&mut app, "Reed Counter");
    assert_eq!(read(&app, &next), Some(class("Reed Counter")));
    assert_eq!(app.world().resource::<CreatedRecords>().overlay().created.len(), 1);
    let _ = std::fs::remove_dir_all(&root);
}

/// A save from before there were made records and identities, loaded over a game with a class of one's own.
#[test]
fn an_old_save_loads_over_a_class_of_ones_own() {
    let root = temp_root("made-class-old");
    let mut old = App::new();
    old.add_plugins(SfSavePlugin { config: SaveConfig { root: root.clone(), background: false, ..Default::default() } });
    old.add_save_section(sections::characters(host_character_v2, restore_characters));
    let db = people_db();
    old.insert_resource(Rpg::new(db).unwrap()).insert_resource(WorldOverlay::default()).insert_resource(GameClock::default());
    let file = save_file(&mut old);
    let mut app = game_in(root.clone());
    let id = become_a(&mut app, "Pebble Counter");
    load_file(&mut app, file);
    ticks(&mut app);
    assert_eq!((read(&app, &id), app.world().get_resource::<PlayerIdentity>()), (None, None));
    sheet(&app);
    let _ = std::fs::remove_dir_all(&root);
}
