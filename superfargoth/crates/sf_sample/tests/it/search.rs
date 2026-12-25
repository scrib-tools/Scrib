//! Searching: a chest and a dead creature give what their lists draw, once, the same after a load; one more by text alone.

use std::collections::BTreeMap;

use sf_combat_bevy::Combatant;
use sf_crafting::Notebook;
use sf_records::{RecordFormat, apply_record_file};
use sf_rpg::{Attrs, CharacterRpg};
use sf_sample::{Belongings, Laid, Searched};
use sf_save::{SectionKey, decode, encode};
use sf_save_bevy::SaveSections;
use sf_world::PlacementId;

use super::save::yard;
use super::*;

const POST: Vec3 = Vec3::new(-2.5, 0.0, -1.0);

/// The level with the chest at the start's feet, `records` on top, and this game's number.
fn chest(records: &str, seed: u64, folder: Option<&std::path::Path>) -> Run {
    let mut content = yard(&[("\"sample/chest\", at: (3.0, 0.0, 11.5)", "\"sample/chest\", at: (0.0, 0.0, 6.8)"), ("\"sample/stone\", at: (0.0, 0.0, 7.2)", "\"sample/stone\", at: (-1.5, 0.0, 8.0)")]);
    let source = content.records.add_source("test", &[]);
    let read = apply_record_file(&mut content.records, source, records, RecordFormat::Ron).expect("the records parse");
    assert!(read.errors.is_empty(), "{:?}", read.errors);
    let mut run = Run::saving_seeded(content, folder, seed);
    run.frames(60);
    run
}

impl Run {
    fn saving_seeded(content: Content, folder: Option<&std::path::Path>, seed: u64) -> Self {
        let mut run = Self::built(content, folder, false, |app| app.world_mut().resource_mut::<Searched>().seed = seed);
        if folder.is_some() {
            run.app.world_mut().resource_mut::<sf_save_bevy::SaveConfig>().background = false;
        }
        run
    }

    pub(super) fn kill(&mut self, who: Entity) {
        self.app.world_mut().get_mut::<Combatant>(who).expect("it fights").fighter.vitals.health.cur = 0.0;
        self.frames(30);
    }
}

fn count(run: &Run, item: &str) -> u32 {
    run.has().iter().filter(|(i, _)| i == item).map(|(_, n)| n).sum()
}

#[test]
fn a_chest_is_searched_once_and_its_loot_is_the_player_s() {
    let mut run = chest("[]", 5, None);
    assert_eq!(run.prompt(), Some(("E", "Search Chest")), "at {}", run.feet());
    let told = run.told(KeyCode::KeyE);
    println!("{told}");
    let pearls = count(&run, "sample/pearl");
    assert!((2..=5).contains(&pearls) && told.starts_with("You found: ") && told.contains(&format!("Pearl ({pearls})")), "{told}: {:?}", run.has());
    assert_eq!(count(&run, "sample/stone") + count(&run, "sample/plank"), 1, "one oddment");
    let has = run.has();
    assert_eq!(run.prompt(), None, "searched, it offers nothing");
    run.tap(KeyCode::KeyE);
    assert_eq!(run.has(), has);
    let from = run.feet();
    run.until(&[KeyCode::KeyW], 60, |_| false);
    assert!(run.feet().z > 6.8 + 0.3, "one walks through it, from {from} to {}", run.feet());
}

/// Another game finds something else; the same game, loaded before the search, the same.
#[test]
fn a_load_does_not_draw_again_and_does_not_fill_it_again() {
    let found = |seed| {
        let mut run = chest("[]", seed, None);
        run.tap(KeyCode::KeyE);
        run.has()
    };
    let games: Vec<_> = (0..8).map(found).collect();
    assert!(games.iter().any(|g| *g != games[0]), "{games:?}");

    let folder = tempfile::tempdir().expect("a folder");
    let mut run = chest("[]", 5, Some(folder.path()));
    assert_eq!(run.told(KeyCode::F5), "Saved");
    run.tap(KeyCode::KeyE);
    let first = run.has();
    assert!(!first.is_empty());
    // A run with a number of its own takes the save's.
    let mut next = chest("[]", 6, Some(folder.path()));
    assert_eq!(next.told(KeyCode::F9), "Loaded");
    assert_eq!((next.has(), next.prompt()), (vec![], Some(("E", "Search Chest"))));
    next.tap(KeyCode::KeyE);
    assert_eq!(next.has(), first);
    assert_eq!(next.told(KeyCode::F5), "Saved");
    assert_eq!(next.told(KeyCode::F9), "Loaded");
    assert_eq!((next.has(), next.prompt()), (first, None), "it stays empty");
}

/// Alive it offers nothing; dead it is searched where it lies, also after a load gave it a new body.
#[test]
fn a_dead_creature_is_searched() {
    let folder = tempfile::tempdir().expect("a folder");
    let mut run = Run::saving_seeded(Content::load("start").expect("it loads"), Some(folder.path()), 5);
    run.frames(60);
    let post = run.creature(POST);
    assert!(run.until(&[KeyCode::KeyW, KeyCode::CapsLock], 900, |r| r.feet().z <= POST.z + 0.6));
    assert!(run.until(&[KeyCode::KeyA, KeyCode::CapsLock], 400, |r| r.feet().distance(POST) < 1.0));
    assert_eq!(run.prompt(), None);
    run.kill(post);
    assert_eq!(run.prompt(), Some(("E", "Search Broken post")), "at {}", run.feet());
    assert_eq!(run.told(KeyCode::F5), "Saved");
    assert_eq!(run.told(KeyCode::F9), "Loaded");
    run.frames(30);
    assert_eq!(run.prompt(), Some(("E", "Search Broken post")), "after a load");
    assert_eq!(run.told(KeyCode::KeyE), "You found: Plank");
    assert_eq!((run.has(), run.prompt()), (vec![("sample/plank".to_owned(), 1)], None));
}

/// A mod changes one entry of the sample's list, and its condition is asked when the chest is opened.
#[test]
fn a_list_is_text_a_mod_changes() {
    let more = r#"[patch(kind: "sf.rpg.loot", id: "sample/chest", merge: {"entries": {
        "medal": (item: "sample/medal", when: ["world.dead.sample/post >= 1"]),
    }}, set: {"entries.pearls.weight": 0})]"#;
    for beaten in [false, true] {
        let mut run = chest(more, 5, None);
        if beaten {
            let post = run.creature(POST);
            run.kill(post);
        }
        run.tap(KeyCode::KeyE);
        assert_eq!((count(&run, "sample/pearl"), count(&run, "sample/medal")), (0, u32::from(beaten)), "{:?}", run.has());
    }
}

/// What would only show in play stops the start by name.
#[test]
fn wrong_names_are_told_at_the_start() {
    let wrong = |record: &str| {
        let mut content = Content::load("start").expect("the sample's files load");
        let source = content.records.add_source("test", &[]);
        let read = apply_record_file(&mut content.records, source, record, RecordFormat::Ron).expect("the records parse");
        assert!(read.errors.is_empty(), "{:?}", read.errors);
        SamplePlugin::new(content).err().expect("it is refused")
    };
    for (record, says) in [
        (r#"[patch(kind: "sf.rpg.loot", id: "sample/post", set: {"entries.plank.item": "test/none"})]"#, "there is no item `test/none`"),
        (r#"[patch(kind: "sf.rpg.loot", id: "sample/post", set: {"when": ["world.place is inn"]})]"#, "loot list `sample/post`: nothing answers `world.place`"),
        (r#"[patch(kind: "sample.container", id: "sample/chest", set: {"search.loot": "test/none"})]"#, "sample/chest: `loot` names no list: `test/none`"),
        (r#"[patch(kind: "sample.creature", id: "sample/post", set: {"search.loot": "test/none"})]"#, "sample/post: `loot` names no list: `test/none`"),
        (r#"[patch(kind: "sample.container", id: "sample/chest", set: {"search.interact": "test/none"})]"#, "sample/chest: `interact` names no kind of usable object: `test/none`"),
    ] {
        let told = wrong(record);
        assert!(told.contains(says), "{told}");
    }
}

/// Version 1's player: feet, yaw, health; and its dead.
type Player1 = Option<(WorldPos, f32, f32)>;
type Dead1 = BTreeMap<PlacementId, (WorldPos, f32)>;

/// A save from before anything could be searched loads: nothing was searched in it.
#[test]
fn an_older_save_still_loads() {
    let folder = tempfile::tempdir().expect("a folder");
    let run = chest("[]", 5, Some(folder.path()));
    let has = run.app.world().resource::<Belongings>().0.clone();
    // Its fields in the order version 1 had them.
    let dead = BTreeMap::from([(PlacementId(3), (WorldPos::ORIGIN, 0.5_f32))]);
    let old = (Some((WorldPos::ORIGIN, 1.0_f32, 37.0_f32)), has, dead);
    let key = SectionKey::new("sample", "state").expect("a key");
    let (raw, moved) = run.app.world().resource::<SaveSections>().registry().migrate(&key, 1, encode(&old)).expect("a step from 1");
    let (player, has, dead, searched, laid, book): (Player1, CharacterRpg, Dead1, Searched, Laid, Notebook) = decode(&raw).expect("it reads");
    assert!(moved && (&player, &has, &dead) == (&old.0, &old.1, &old.2) && searched == Searched::default() && laid == Laid::default() && book == Notebook::default());
    // Version 2 had what was searched, too.
    let searched = Searched { seed: 9, ..Searched::default() };
    let (raw, moved) = run.app.world().resource::<SaveSections>().registry().migrate(&key, 2, encode(&(player, has, dead, &searched))).expect("a step from 2");
    let (player, has, dead, kept, laid, book): (Player1, CharacterRpg, Dead1, Searched, Laid, Notebook) = decode(&raw).expect("it reads");
    assert!(moved && kept == searched && laid == Laid::default() && book == Notebook::default());
    // Version 3 had what is written on the pieces that lie, too.
    let laid = Laid(BTreeMap::from([(PlacementId(4), Attrs::default())]));
    let (raw, moved) = run.app.world().resource::<SaveSections>().registry().migrate(&key, 3, encode(&(player, has, dead, &searched, &laid))).expect("a step from 3");
    let (.., kept, lies, book): (Player1, CharacterRpg, Dead1, Searched, Laid, Notebook) = decode(&raw).expect("it reads");
    assert!(moved && kept == searched && lies == laid && book == Notebook::default());
}

/// A list that may ask for more draws than one opening takes still works: the sample says so and starts.
#[test]
fn a_list_that_may_be_too_large_stops_nothing() {
    let large = r#"[patch(kind: "sf.rpg.loot", id: "sample/chest", set: {"rolls": (0, 5000)})]"#;
    let mut content = Content::load("start").expect("the sample's files load");
    let source = content.records.add_source("test", &[]);
    apply_record_file(&mut content.records, source, large, RecordFormat::Ron).expect("the records parse");
    let game = SamplePlugin::new(content).expect("it starts");
    assert!(matches!(game.warnings(), [one] if one.contains("`sample/chest`: may take ") && one.ends_with("(written by test)")), "{:?}", game.warnings());
    assert!(SamplePlugin::new(Content::load("start").expect("they load")).expect("it starts").warnings().is_empty());
    let mut run = chest(large, 5, None);
    assert_eq!(run.prompt(), Some(("E", "Search Chest")));
    assert!(run.told(KeyCode::KeyE).starts_with("You found: "));
}
