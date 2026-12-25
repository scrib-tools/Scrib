//! Making at a table: opened by the use key, a mix goes in and comes out with its powers, the notebook, the save, one more kind by files.

use bevy::ecs::schedule::{Schedules, SystemSet};
use sf_crafting::Pot;
use sf_interaction_bevy::UseApproved;
use sf_interaction_bevy::sf_interaction::TagId;
use sf_records::{RecordFormat, RecordId, apply_record_file};
use sf_rpg::{AttrValue, Attrs};
use sf_sample::{Belongings, Book, Feel, Lying, MakingSystems};
use sf_save_bevy::sf_save::decode;
use sf_script_bevy::sf_script::Handle;
use sf_script_bevy::{Activated, PLAYER};
use sf_tunables::SetBy;
use sf_tunables_bevy::SetTunable;
use sf_ui_screens::{CraftIntent, CraftScreen, CraftScreenEvent, CraftScreenModel};
use sf_world::PlacementId;
use sf_world_bevy::WorldOverlay;

use super::*;

/// In the level `making` with the crate's things in the bag.
fn supplied(folder: Option<&std::path::Path>) -> Run {
    let content = Content::load("making").expect("the sample's files load");
    let mut run = folder.map_or_else(|| Run::new(Content::load("making").expect("they load")), |f| Run::at_home(f, content));
    run.frames(60);
    assert_eq!(run.prompt(), Some(("E", "Search Crate")));
    run.tap(KeyCode::KeyE);
    run
}

impl Run {
    fn making(&mut self) -> Option<(Entity, CraftScreenModel)> {
        let world = self.app.world_mut();
        world.query::<(Entity, &CraftScreen)>().iter(world).next().map(|(e, s)| (e, s.model.clone()))
    }

    fn model(&mut self) -> CraftScreenModel {
        self.making().expect("the screen is open").1
    }

    fn wish(&mut self, intent: CraftIntent) -> CraftScreenModel {
        let screen = self.making().expect("the screen is open").0;
        self.app.world_mut().write_message(CraftScreenEvent { screen, intent });
        self.frames(2);
        self.model()
    }

    /// One of each named thing into the places.
    fn put(&mut self, names: &[&str]) -> CraftScreenModel {
        for name in names {
            let items = self.model().items;
            let item = items.iter().find(|i| i.name.starts_with(name)).unwrap_or_else(|| panic!("no {name}: {items:?}"));
            self.wish(CraftIntent::Add(item.key));
        }
        self.model()
    }

    fn use_at(&mut self, key: KeyCode, prompt: &str) {
        self.walk_to(key, prompt);
        self.tap(KeyCode::KeyE);
    }

    fn pieces(&self, item: &str) -> Vec<(u32, Attrs)> {
        let stacks = self.app.world().resource::<Belongings>().0.loadout.inventory().stacks();
        stacks.iter().filter(|s| s.item.as_str() == item).map(|s| (s.count, s.attrs.clone())).collect()
    }

    fn hold(&mut self, item: &str) {
        let stack = self.app.world().resource::<Belongings>().0.loadout.inventory().stacks().iter().find(|s| s.item.as_str() == item).expect("one has it").id;
        self.app.world_mut().resource_mut::<Belongings>().hold(stack);
        self.frames(5);
    }

    /// Turned by a step with `key`, one of `item` is put down there.
    fn lay_down(&mut self, item: &str, key: KeyCode, named: &str) {
        self.hold(item);
        self.until(&[key, KeyCode::CapsLock], 12, |_| false);
        assert_eq!(self.prompt(), Some(("E", format!("Put down {named}").as_str())), "at {}", self.feet());
        self.tap(KeyCode::KeyE);
    }

    /// What lies in the world.
    fn lies(&mut self) -> Vec<String> {
        let world = self.app.world_mut();
        let mut all: Vec<_> = world.query::<&Lying>().iter(world).map(|l| l.0.base.id.to_string()).collect();
        all.sort();
        all
    }
}

fn power(id: &str, strength: f32) -> Attrs {
    Attrs::new().with(id, AttrValue::Float(strength))
}

#[test]
fn a_mix_goes_in_and_comes_out_with_its_powers_and_the_page_tells_it() {
    let folder = tempfile::tempdir().expect("a folder");
    let mut run = supplied(Some(folder.path()));
    run.use_at(KeyCode::KeyA, "Make things at Pot");
    let first = run.model();
    assert!(first.items.len() == 4 && !first.ready && first.pages.is_empty() && first.name_label.is_empty(), "{first:?}");
    assert_eq!((first.items[0].name.as_str(), first.items[0].value.as_str(), first.items[0].detail.notes[0].as_str(), first.note.as_str()), ("Emberleaf", "6", "?, ?", "Put something in"));
    assert!(run.app.world().resource::<Time<Virtual>>().is_paused());

    let mixed = run.put(&["Rootle", "Emberleaf", "Slow salt"]);
    assert_eq!((mixed.result.notes, mixed.note, mixed.ready), (vec!["?".to_owned()], String::new(), true), "two pieces and two powers are not given away");
    run.wish(CraftIntent::More);
    let made = run.wish(CraftIntent::Make);
    assert_eq!(made.note, "You made: Glazed emberroot (4)");
    // Skill 0.5 at the pot is 0.75: of 4, and of 3 x 1.5.
    let powers = power("sample/heals", 3.0).with("sample/warms", AttrValue::Float(3.0));
    assert_eq!((run.pieces("sample/emberroot"), run.pieces("sample/rootle")), (vec![(4, powers.clone())], vec![(4, Attrs::new())]));
    assert_eq!(made.result.notes, ["Glazed emberroot (2)", "Heals 3", "Warms 3"]);
    assert_eq!((made.pages[0].name.as_str(), made.pages[0].text.as_str()), ("Glazed emberroot", "Emberleaf, Rootle, Slow salt"));
    assert!(made.items[0].detail.notes[0].contains("warms"), "{:?}", made.items[0]);

    // Closed, the places are forgotten and nothing is lost; the page fills them again.
    let has = run.has();
    run.tap(KeyCode::Escape);
    assert!(run.making().is_none() && run.has() == has);
    run.tap(KeyCode::KeyE);
    let page = run.model().pages[0].clone();
    assert!(page.ready && run.model().slots.iter().all(|s| !s.filled));
    assert_eq!(run.wish(CraftIntent::Page(page.key)).slots.iter().filter(|s| s.filled).count(), 3);

    // Saved with the screen open; another run has the notebook and the powers.
    assert_eq!(run.told(KeyCode::F5), "Saved");
    let book = run.app.world().resource::<Book>().clone();
    let mut next = Run::at_home(folder.path(), Content::load("making").expect("it loads"));
    assert_eq!(next.app.world().resource::<Book>(), &Book::default());
    assert_eq!(next.told(KeyCode::F9), "Loaded");
    assert!(next.app.world().resource::<Book>() == &book && next.making().is_none());
    assert_eq!(next.pieces("sample/emberroot"), [(4, powers)]);
}

#[test]
fn an_odd_mix_gives_the_fallback_and_the_skill_is_the_tunable_s() {
    let mut run = supplied(None);
    run.app.world_mut().write_message(SetTunable::new("sample.making.skill", "1", SetBy::Console));
    run.frames(2);
    assert!((run.app.world().resource::<Feel>().skill - 1.0).abs() < 1e-6);
    run.use_at(KeyCode::KeyA, "Make things at Pot");
    run.put(&["Rootle"]);
    run.wish(CraftIntent::Make);
    assert_eq!(run.pieces("sample/meal"), [(1, power("sample/heals", 4.0))], "a master's");
    run.wish(CraftIntent::Remove(0));
    run.put(&["Slow salt"]);
    assert_eq!(run.wish(CraftIntent::Make).note, "You made: Mush");
    run.tap(KeyCode::Escape);
    run.use_at(KeyCode::KeyD, "Make things at Bench");
    run.put(&["Reed", "Barb"]);
    run.wish(CraftIntent::Make);
    assert_eq!(run.pieces("sample/arrow"), [(5, power("sample/pierces", 6.0))], "the bench's factor");
    run.wish(CraftIntent::Remove(0));
    run.wish(CraftIntent::Remove(0));
    run.put(&["Fizz", "Fizz"]);
    run.wish(CraftIntent::Make);
    assert_eq!(run.pieces("sample/bomb"), [(1, power("sample/bursts", 8.0))]);
    // Put down and picked up, it is what it was.
    run.tap(KeyCode::Escape);
    let bomb = run.app.world().resource::<Belongings>().0.loadout.inventory().stacks().last().expect("the bomb").id;
    run.app.world_mut().resource_mut::<Belongings>().hold(bomb);
    run.until(&[KeyCode::KeyS], 40, |_| false);
    assert_eq!(run.prompt(), Some(("E", "Put down Fizz bomb")));
    run.tap(KeyCode::KeyE);
    assert_eq!(run.pieces("sample/bomb"), []);
    run.tap(KeyCode::KeyE);
    assert_eq!(run.pieces("sample/bomb"), [(1, power("sample/bursts", 8.0))]);
}

#[test]
fn a_taste_costs_a_piece_and_tells_what_the_thing_is() {
    let mut run = supplied(None);
    run.use_at(KeyCode::KeyA, "Make things at Pot");
    let first = run.model();
    assert!(first.taste_label == "Taste" && first.items.iter().all(|i| i.taste), "{first:?}");
    run.put(&["Emberleaf"]);
    (0..5).for_each(|_| _ = run.wish(CraftIntent::More));
    let leaf = first.items[0].key;
    let tasted = run.wish(CraftIntent::Taste(leaf));
    assert_eq!((tasted.note.as_str(), run.pieces("sample/emberleaf")), ("Emberleaf: warms", vec![(5, Attrs::new())]));
    assert_eq!((tasted.amount.as_str(), tasted.slots[0].text.as_str()), ("Times: 5 of 5", "Emberleaf"), "the places follow");
    assert_eq!(tasted.items.iter().find(|i| i.key == leaf).map(|i| (i.detail.notes[0].as_str(), i.taste)), Some(("?, warms", true)));
    let known = run.wish(CraftIntent::Taste(leaf));
    assert_eq!((known.note.as_str(), known.items.iter().any(|i| i.key == leaf && i.taste)), ("Emberleaf: herb", false));
    assert_eq!(run.wish(CraftIntent::Taste(leaf)).note, "There is nothing more to learn of it");
    assert_eq!(run.pieces("sample/emberleaf"), [(4, Attrs::new())], "and no piece is lost for nothing");

    // At the bench a barb is tried out, which the pot does not take. With the keys alone.
    run.tap(KeyCode::Escape);
    run.use_at(KeyCode::KeyD, "Make things at Bench");
    let bench = run.model();
    assert!(bench.taste_label == "Try out" && bench.items[0].name == "Barb (6)", "{bench:?}");
    run.tap(KeyCode::ArrowRight);
    run.tap(KeyCode::Enter);
    let tried = run.model();
    assert_eq!((tried.note.as_str(), tried.items[0].name.as_str(), tried.items[0].taste), ("Barb: sharp", "Barb (5)", false));
}

/// When each making system last ran.
fn ran(run: &Run) -> Vec<bevy::ecs::change_detection::Tick> {
    let schedule = run.app.world().resource::<Schedules>().get(Update).expect("a frame");
    let keys = schedule.graph().systems_in_set(MakingSystems.intern()).expect("they are there");
    schedule.systems().expect("it ran").filter(|(key, _)| keys.contains(key)).map(|(_, s)| s.get_last_run()).collect()
}

#[test]
fn a_closed_screen_costs_nothing() {
    let mut run = supplied(None);
    run.walk_to(KeyCode::KeyA, "Make things at Pot");
    let before = ran(&run);
    run.frames(10);
    assert_eq!((before.len(), ran(&run)), (3, before.clone()));
    run.tap(KeyCode::KeyE);
    assert!(ran(&run).iter().zip(&before).all(|(now, before)| now != before));
}

#[test]
fn wrong_records_are_told_at_the_start() {
    for (record, says) in [
        (r#"[patch(kind: "sample.table", id: "sample/pot", set: {"way": "test/none"})]"#, "sample/pot: `way` names no way of making: `test/none`"),
        (r#"[patch(kind: "sf.craft.way", id: "sample/joining", set: {"otherwise": None})]"#, "sample/bench: the way `sample/joining` has no `otherwise`"),
        (r#"[patch(kind: "sf.craft.outcome", id: "sample/meal", set: {"item": "test/none"})]"#, "`sample/meal`: there is no item `test/none`"),
        (r#"[patch(kind: "sf.craft.power", id: "sample/heals", set: {"step": 0})]"#, "sf.craft.power `sample/heals`: `step`"),
        (r#"[patch(kind: "sample.table", id: "sample/pot", set: {"interact": "test/none"})]"#, "sample/pot: `interact` names no kind"),
        (r#"[patch(kind: "sample.table", id: "sample/pot", set: {"near": -1})]"#, "sample/pot: `near` is 0 or more"),
    ] {
        let mut content = Content::load("making").expect("the sample's files load");
        let source = content.records.add_source("test", &[]);
        let read = apply_record_file(&mut content.records, source, record, RecordFormat::Ron).expect("the records parse");
        assert!(read.errors.is_empty(), "{:?}", read.errors);
        let told = SamplePlugin::new(content).err().expect("it is refused");
        assert!(told.contains(says), "{told}");
    }
    let mut content = Content::load("making").expect("the sample's files load");
    content.items.0.get_mut(&RecordId::new("sample/warmpage")).expect("the page").page = Some("test/none".into());
    let told = SamplePlugin::new(content).err().expect("it is refused");
    assert_eq!(told, "sample/warmpage: `page` names no page: `test/none`");
}

/// A way, a table, things, what they are, what comes out and what it does, and a level: files of a mod, no code.
#[test]
fn a_fifth_kind_is_files_alone() {
    let folder = tempfile::tempdir().expect("a folder");
    let item = |id: &str| format!(r#"define(kind: "sample.item", id: "{id}", value: (name: "{id}", interact: "sample/item", shape: Box(size: (0.1, 0.1, 0.1)), hold: (0.4, 0.8, 0.2))),"#);
    let records = format!(r#"[{}{}{}
        define(kind: "sample.table", id: "dye/vat", value: (shape: Box(size: (0.6, 0.6, 0.6)), name: "vat", interact: "sample/table", way: "dye/dyeing", factor: 2)),
        define(kind: "sf.craft.way", id: "dye/dyeing", value: (label: "Dye", places: 2, accepts: ["colour"], otherwise: Some("dye/murk"))),
        define(kind: "sf.craft.traits", id: "dye/petal", value: {{"colour.red": 2}}),
        define(kind: "sf.craft.outcome", id: "dye/murk", value: (item: "dye/murk")),
        define(kind: "sf.craft.outcome", id: "dye/ink", value: (ways: ["dye/dyeing"], needs: [(any: [Trait("colour.red")])], item: "dye/ink", is: ["dye"])),
        define(kind: "sf.craft.power", id: "dye/stains", value: (label: "power-stains", on: ["dye"], from: [(tag: "colour")])),
    ]"#, item("dye/petal"), item("dye/murk"), item("dye/ink")); // content: code (test fixture)
    let level = r#"(name: "dye", cameras: [(name: "overview", eye: (5.0, 5.0, 5.0), target: (0.0, 0.0, 0.0))], spawns: [(name: "start", at: (0.0, 0.2, 4.0))],
        placed: [(id: "dye/petal", at: (0.0, 0.0, 3.2)), (id: "dye/vat", at: (0.0, 0.0, 1.0))],
        objects: [(name: "ground", shape: Ground(size: (20.0, 20.0)), at: (0.0, 0.0, 0.0))])"#; // content: code (test fixture)
    let toml = "id = \"dye\"\nname = \"Dye\"\nversion = \"0.1.0\"\n[dependencies]\nsample = \"0.1\"\n[content]\nassets = [\"assets\"]\nrecords = [\"records/\"]\n";
    for (path, text) in [("mod.toml", toml), ("assets/records/dye.ron", &records), ("assets/levels/dye.ron", level), ("assets/l10n/en/dye.ftl", "power-stains = Stains { $amount }\n")] {
        let path = folder.path().join(path);
        std::fs::create_dir_all(path.parent().expect("in the folder")).expect("a folder");
        std::fs::write(path, text).expect("it is written");
    }
    let mut run = Run::new(Content::load_mod(folder.path(), "dye").expect("it loads"));
    run.frames(60);
    run.tap(KeyCode::KeyE);
    run.use_at(KeyCode::KeyW, "Make things at vat");
    // With the keys alone: the only thing in, which leaves the focus on Make.
    for key in [KeyCode::Enter, KeyCode::Enter] {
        run.tap(key);
    }
    assert_eq!(run.model().note, "You made: dye/ink");
    assert_eq!(run.pieces("dye/ink"), [(1, power("dye/stains", 4.0))]);
    assert_eq!(run.app.world().resource::<Book>().0.pages().next().map(|(way, ..)| way.clone()), Some(RecordId::new("dye/dyeing")));
}

/// Pages of a mod, one lying in the level and one in a chest: files, no code.
#[test]
fn a_page_found_is_read_once_and_stays_in_the_notebook() {
    let folder = tempfile::tempdir().expect("a folder");
    let item = |id: &str, page: &str| format!(r#"define(kind: "sample.item", id: "{id}", value: (name: "{id}", interact: "sample/item", shape: Box(size: (0.2, 0.1, 0.2)), hold: (0.4, 0.8, 0.2), page: Some("{page}"))),"#);
    let records = format!(r#"[{}{}
        define(kind: "sf.craft.page", id: "leaf/one", value: (way: "sample/cooking", items: ["sample/slowsalt", "sample/rootle", "sample/emberleaf"])),
        define(kind: "sf.craft.page", id: "leaf/two", value: (way: "sample/joining", items: ["sample/reed", "sample/barb"])),
        patch(kind: "sf.rpg.loot", id: "sample/chest", set: {{"entries": {{"page": (item: "leaf/second")}}}}),
    ]"#, item("leaf/first", "leaf/one"), item("leaf/second", "leaf/two")); // content: code (test fixture)
    let level = r#"(name: "leaf", cameras: [(name: "overview", eye: (5.0, 5.0, 5.0), target: (0.0, 0.0, 0.0))], spawns: [(name: "start", at: (0.0, 0.2, 4.0))],
        placed: [(id: "leaf/first", at: (0.0, 0.0, 3.2)), (id: "sample/chest", at: (0.0, 0.0, 0.5))],
        objects: [(name: "ground", shape: Ground(size: (20.0, 20.0)), at: (0.0, 0.0, 0.0))])"#; // content: code (test fixture)
    let toml = "id = \"leaf\"\nname = \"Leaf\"\nversion = \"0.1.0\"\n[dependencies]\nsample = \"0.1\"\n[content]\nassets = [\"assets\"]\nrecords = [\"records/\"]\n";
    for (path, text) in [("mod.toml", toml), ("assets/records/leaf.ron", &records), ("assets/levels/leaf.ron", level)] {
        let path = folder.path().join(path);
        std::fs::create_dir_all(path.parent().expect("in the folder")).expect("a folder");
        std::fs::write(path, text).expect("it is written");
    }
    let saves = tempfile::tempdir().expect("a folder");
    let load = || Run::at_home(saves.path(), Content::load_mod(folder.path(), "leaf").expect("it loads"));
    let pages = |run: &Run| run.app.world().resource::<Book>().0.pages().map(|(way, _, page)| (way.to_string(), page.tried)).collect::<Vec<_>>();
    let mut run = load();
    run.frames(60);
    run.tap(KeyCode::KeyE);
    assert!(run.pieces("leaf/first").len() == 1 && pages(&run).is_empty(), "picked up is not read yet");
    run.tap(KeyCode::KeyI);
    assert_eq!(run.told(KeyCode::Enter), "In your notebook now: Glazed emberroot");
    assert_eq!(pages(&run), [("sample/cooking".to_owned(), false)]);
    run.tap(KeyCode::Enter); // Put away.
    assert_eq!(run.told(KeyCode::Enter), "That is in your notebook already: Glazed emberroot");
    assert_eq!(run.pieces("leaf/first").len(), 1, "it is not used up");
    run.tap(KeyCode::KeyI);

    // The one in the chest.
    run.use_at(KeyCode::KeyW, "Search Chest");
    let second = run.app.world().resource::<Belongings>().0.loadout.inventory().stacks().iter().position(|s| s.item.as_str() == "leaf/second").expect("it was in there");
    run.tap(KeyCode::KeyI);
    for _ in 0..second {
        run.tap(KeyCode::ArrowDown);
    }
    assert!(run.told(KeyCode::Enter).starts_with("In your notebook now: "));
    run.tap(KeyCode::KeyI);
    assert_eq!(pages(&run).len(), 2);

    assert_eq!(run.told(KeyCode::F5), "Saved");
    let mut next = load();
    assert_eq!((next.told(KeyCode::F9), pages(&next)), ("Loaded".to_owned(), pages(&run)));
}

#[test]
fn what_is_in_the_hand_is_thrown_in_and_made_without_the_window() {
    let folder = tempfile::tempdir().expect("a folder");
    let mut run = supplied(Some(folder.path()));
    run.walk_to(KeyCode::KeyA, "Make things at Pot");
    run.hold("sample/barb");
    assert_eq!(run.prompt(), Some(("E", "Make things at Pot")), "it takes no barb, so the window opens as ever");
    run.hold("sample/rootle");
    assert_eq!(run.prompt(), Some(("E", "Throw in at Pot")));
    assert_eq!(run.told(KeyCode::KeyE), "In there: Rootle");
    assert_eq!(run.prompt(), Some(("E", "Mix what is in at Pot")));
    run.hold("sample/emberleaf");
    assert_eq!(run.told(KeyCode::KeyE), "In there: Rootle, Emberleaf");
    let left = |run: &Run, item: &str| run.pieces(item).iter().map(|(n, _)| n).sum::<u32>();
    assert_eq!((left(&run, "sample/rootle"), left(&run, "sample/emberleaf")), (5, 5));

    // What is in is in the save too.
    assert_eq!(run.told(KeyCode::F5), "Saved");
    run.hold("sample/slowsalt");
    run.tap(KeyCode::KeyE);
    assert_eq!(run.told(KeyCode::F9), "Loaded");
    run.frames(30);
    assert_eq!(run.prompt(), Some(("E", "Mix what is in at Pot")));
    run.hold("sample/slowsalt");
    assert_eq!(run.told(KeyCode::KeyE), "In there: Rootle, Emberleaf, Slow salt");
    assert_eq!(run.told(KeyCode::KeyE), "You made: Glazed emberroot (2)");
    assert_eq!(left(&run, "sample/emberroot"), 2);
    assert_eq!(run.app.world().resource::<Book>().0.pages().count(), 1);
    assert_eq!(run.prompt(), Some(("E", "Make things at Pot")), "it is empty again");
}

#[test]
fn what_lies_near_the_pot_goes_in_with_one_press() {
    let folder = tempfile::tempdir().expect("a folder");
    let mut run = supplied(Some(folder.path()));
    run.walk_to(KeyCode::KeyA, "Make things at Pot");
    run.lay_down("sample/barb", KeyCode::KeyS, "Barb");
    run.lay_down("sample/emberleaf", KeyCode::KeyW, "Emberleaf");
    // Out of the pot's `near`.
    run.lay_down("sample/slowsalt", KeyCode::KeyD, "Slow salt");
    // Round the barb to the pot's south side.
    assert!(run.until(&[KeyCode::KeyS, KeyCode::CapsLock], 240, |r| r.feet().z > 5.6) && run.until(&[KeyCode::KeyA, KeyCode::CapsLock], 240, |r| r.feet().x < -2.1), "at {}", run.feet());
    run.walk_to(KeyCode::KeyW, "Throw in what lies by Pot");
    run.lay_down("sample/rootle", KeyCode::KeyA, "Rootle");
    run.walk_to(KeyCode::KeyW, "Throw in what lies by Pot");
    let all = ["sample/barb", "sample/emberleaf", "sample/rootle", "sample/slowsalt", "sample/warmpage"];
    let rest = ["sample/barb", "sample/slowsalt", "sample/warmpage"];
    assert_eq!(run.lies(), all);
    run.hold("sample/frostcap");
    assert_eq!(run.prompt(), Some(("E", "Throw in at Pot")), "the hand comes first");
    let frostcap = run.app.world().resource::<Belongings>().held().expect("it is held").id;
    run.app.world_mut().resource_mut::<Belongings>().hold(frostcap); // Put away.

    // A load brings back what went in since.
    assert_eq!(run.told(KeyCode::F5), "Saved");
    let has = run.has();
    assert_eq!(run.told(KeyCode::KeyE), "In there: Rootle, Emberleaf", "the nearest first, not the first put down");
    assert_eq!((run.lies(), run.has() == has, run.prompt()), (rest.map(str::to_owned).to_vec(), true, Some(("E", "Mix what is in at Pot"))));
    assert_eq!(run.told(KeyCode::F9), "Loaded");
    run.frames(30);
    assert_eq!((run.lies(), run.prompt()), (all.map(str::to_owned).to_vec(), Some(("E", "Throw in what lies by Pot"))));

    // Another run has what is in and what is gone; then it is mixed.
    assert_eq!(run.told(KeyCode::KeyE), "In there: Rootle, Emberleaf");
    assert_eq!(run.told(KeyCode::F5), "Saved");
    let mut next = Run::at_home(folder.path(), Content::load("making").expect("it loads"));
    assert_eq!(next.told(KeyCode::F9), "Loaded");
    next.frames(30);
    assert_eq!((next.lies(), next.prompt()), (rest.map(str::to_owned).to_vec(), Some(("E", "Mix what is in at Pot"))));
    assert_eq!(next.told(KeyCode::KeyE), "You made: Meal");
    assert_eq!((next.lies(), next.prompt()), (rest.map(str::to_owned).to_vec(), Some(("E", "Make things at Pot"))));
}

/// The bench takes anything; what was made there keeps its powers and stays out of the next mix.
#[test]
fn a_made_thing_with_powers_that_lies_near_is_not_thrown_in() {
    let mut run = supplied(None);
    run.use_at(KeyCode::KeyD, "Make things at Bench");
    run.put(&["Reed", "Barb"]);
    run.wish(CraftIntent::Make);
    run.tap(KeyCode::Escape);
    run.lay_down("sample/arrow", KeyCode::KeyW, "Arrow");
    run.walk_to(KeyCode::KeyD, "Make things at Bench");
    run.lay_down("sample/barb", KeyCode::KeyS, "Barb");
    run.walk_to(KeyCode::KeyD, "Throw in what lies by Bench");
    assert_eq!(run.told(KeyCode::KeyE), "In there: Barb");
    assert_eq!(run.lies(), ["sample/arrow", "sample/warmpage"]);
}

/// Two uses in one frame, before the world follows: a piece is in one place only.
#[test]
fn what_was_thrown_in_or_picked_up_is_not_there_a_second_time() {
    for verbs in [["gather", "gather"], ["take", "take"], ["gather", "take"]] {
        let mut run = supplied(None);
        run.walk_to(KeyCode::KeyA, "Make things at Pot");
        run.lay_down("sample/emberleaf", KeyCode::KeyW, "Emberleaf");
        let world = run.app.world_mut();
        let leaf = world.query::<&Lying>().iter(world).find(|l| l.0.base.id.as_str() == "sample/emberleaf").expect("it lies there").0.id;
        let pot = PlacementId::from_key("level", b"making/placed/sample/pot/1");
        world.write_message_batch(verbs.map(|verb| {
            let (target, verb) = (if verb == "take" { leaf } else { pot }, TagId::of(verb));
            UseApproved { activation: Activated { target: Handle(target.0), actor: PLAYER, verb: Some(verb.0) }, verb: Some(verb), slot: None }
        }));
        run.frames(3);
        let bag: u32 = run.pieces("sample/emberleaf").iter().map(|(n, _)| n).sum();
        let inside = run.app.world().resource::<WorldOverlay>().0.read().expect("free").state(pot, "sample/in").map(|b| decode::<Pot>(b).expect("a pot").things().len());
        assert_eq!((bag as usize + inside.unwrap_or(0), run.lies().len()), (6, 1), "{verbs:?}: {bag} in the bag, {inside:?} in the pot");
    }
}

#[test]
fn two_stacks_of_one_thing_tell_what_each_can_do() {
    let mut run = supplied(None);
    run.use_at(KeyCode::KeyA, "Make things at Pot");
    run.put(&["Rootle"]);
    run.wish(CraftIntent::Make);
    run.app.world_mut().write_message(SetTunable::new("sample.making.skill", "1", SetBy::Console));
    run.frames(2);
    run.wish(CraftIntent::Make);
    run.tap(KeyCode::Escape);
    run.tap(KeyCode::KeyI);
    let rows: Vec<_> = run.list().expect("it is open").into_iter().map(|(name, ..)| name).collect();
    assert_eq!(rows[rows.len() - 2..], ["Meal: Heals 3", "Meal: Heals 4"]);
    assert!(rows.contains(&"Rootle".to_owned()), "{rows:?}");
    run.tap(KeyCode::KeyI);
    // The bench takes anything, so its own list has both.
    run.use_at(KeyCode::KeyD, "Make things at Bench");
    let items = run.model().items;
    let of = |name: &str| items.iter().filter(|i| i.name == name).map(|i| i.detail.notes[0].as_str()).collect::<Vec<_>>();
    assert_eq!((of("Meal"), of("Rootle")), (vec!["Heals 3", "Heals 4"], vec!["?, heals"]), "{items:?}");
}
