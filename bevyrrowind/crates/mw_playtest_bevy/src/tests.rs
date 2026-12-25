//! The milestones' files against what the game has: verbs, arguments, keys and words. Nothing of the real game runs here.

use bevy_app::App;
use sf_playtest::{Playthrough, Skill, Start, State};
use sf_playtest_bevy::{Playtest, begin};
use sf_ui_bevy::UiKeymap;
use sf_vfs::{DirSource, Vfs, VfsPath};

use crate::PlaytestGamePlugin;

const BASE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../base");
const FILES: [&str; 4] = ["m1", "m3", "bench-fight", "bench-village"];

/// [`FILES`] and every quest.
fn files(vfs: &Vfs) -> Vec<String> {
    let quests = Playthrough::names(vfs, "quests");
    assert!(!quests.is_empty());
    FILES.map(str::to_owned).into_iter().chain(quests).collect()
}

fn base() -> Vfs {
    Vfs::builder().mount(DirSource::scan("base", BASE).expect("the base folder")).build()
}

/// A small app with every verb and the game's own keys.
fn app() -> App {
    let mut app = App::new();
    app.add_plugins(PlaytestGamePlugin).insert_resource(UiKeymap(mw_controls_bevy::keymap()));
    app
}

#[test]
fn every_step_of_the_milestones_has_its_verb_arguments_and_keys() {
    let vfs = base();
    for name in files(&vfs) {
        sf_playtest::plain_name(&name).expect("a folder can be made of it");
        let play = Playthrough::read(&vfs, &name).unwrap_or_else(|e| panic!("{e}"));
        let skill = Skill::read(&vfs, &play.skill).unwrap_or_else(|e| panic!("{e}"));
        if let Start::Level(level) = &play.start {
            assert!(vfs.contains(&VfsPath::new(&format!("levels/{level}.ron")).expect("a path")), "{name}: no level {level}");
        }
        let mut app = app();
        begin(app.world_mut(), &play, &skill).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(*app.world().resource::<Playtest>().state(), State::Running);
        // The key the hands press for Use is one of the keymap.
        let mut wrong = play.clone();
        wrong.steps[0] = sf_playtest::Step::new("press", "Key(\"gameplay.uze\")").expect("RON");
        assert!(begin(app.world_mut(), &wrong, &skill).unwrap_err().contains("gameplay.uze"));
        wrong.steps[0] = sf_playtest::Step::new("press", "Key(\"gameplay.use\")").expect("RON");
        begin(app.world_mut(), &wrong, &skill).expect("the key for Use");
    }
}

/// A word written like a key (`main-menu-new`) is one: a typo would only be looked for on the screen in vain.
#[test]
fn every_key_of_a_text_is_in_the_games_language_file() {
    let l10n = std::fs::read_to_string(format!("{BASE}/l10n/en/bevyrrowind.ftl")).expect("the language file");
    // The benches name no text.
    for name in files(&base()).iter().filter(|n| !n.starts_with("bench-")) {
        let text = std::fs::read_to_string(format!("{BASE}/playtests/{name}.ron")).expect("the file");
        let quoted = text.lines().filter(|l| !l.trim_start().starts_with("//")).flat_map(|l| l.split('"').skip(1).step_by(2));
        let keys: Vec<_> = quoted.filter(|w| w.contains('-') && w.chars().all(|c| c.is_ascii_lowercase() || c == '-')).filter(|w| *w != "eydis fire-eye").collect();
        assert!(!keys.is_empty());
        for key in keys {
            assert!(l10n.lines().any(|l| l.starts_with(&format!("{key} ="))), "{name}: no text {key}");
        }
    }
}

#[test]
fn a_verb_of_the_game_names_its_wrong_argument() {
    let skill = Skill::read(&base(), "careful").expect("the skill");
    let refused = |step: &str| {
        let text = format!(r#"(description: "d", start: MainMenu, seed: 1, skill: "s", steps: [{step}])"#);
        begin(app().world_mut(), &Playthrough::parse("p", &text).expect("it reads"), &skill)
    };
    assert_eq!(refused(r#"(do: "rest", with: (menu: "pause-rest", hours: 2, choose: "rest-wait"), limit: 60)"#), Ok(()));
    assert!(refused(r#"(do: "buy", with: (at: "Travel", wat: "x"), limit: 60)"#).unwrap_err().contains("wat"));
    assert!(refused(r#"(do: "ask", with: (to: "x", near: 1.0, says: ["Talk"], about: ["y"], hears: ["z"], bye: "Goodbye"), limit: 60)"#).is_ok());
    assert!(refused(r#"(do: "ask", with: (to: "x", near: 1.0, says: ["Talk"], about: ["y"]), limit: 60)"#).unwrap_err().contains("bye"));
    // An empty prompt would talk to anybody.
    assert!(refused(r#"(do: "talk", with: (to: "x", near: 1.0, says: []), limit: 60)"#).unwrap_err().contains("says"));
}

/// Made-up people and a door in two places, none of them loaded: the travel asked for is the one a door asks for.
#[test]
fn a_jump_finds_who_is_not_loaded_and_asks_for_the_travel_of_a_door() {
    use std::sync::Arc;

    use bevy_ecs::message::Messages;
    use glam::{DVec3, Vec3};
    use sf_action_bevy::{ActionBody, PlayerControls};
    use sf_coords::{WorldPos, WorldTransform};
    use sf_playtest_bevy::Jumps;
    use sf_world::{DoorLink, IndexParams, LinkEnd, Location, MemoryIndex, Placement, PlacementClass, PlacementFlags, RecordRef, Worldspace, WorldspaceId};
    use sf_world_bevy::{ActiveWorldspace, DoorLinks, FadeTransition, StartTravel, WorldIndexSource, WorldOverlay, WorldspaceRecords};

    let (yard, barn) = (WorldspaceId::new("zz yard"), WorldspaceId::new("zz barn"));
    let pose = |x: f64| WorldTransform::from_pos(WorldPos::from_f64(DVec3::new(x, 0.0, 0.0)));
    let person = |i: u32, who: &str, x: f64| Placement {
        id: mw_world::ids::placement_id("zz.esp", i),
        base: RecordRef::new("NPC_", who),
        model: None,
        transform: pose(x),
        class: PlacementClass::Actor,
        flags: PlacementFlags::empty(),
    };
    let mut index = MemoryIndex::new();
    for (ws, people) in [(&yard, vec![person(1, "zz miller", 5.0)]), (&barn, vec![person(2, "zz smith", 7.0), person(3, "zz smith", 9.0)])] {
        let (pages, _) = sf_world::build_pages(&IndexParams::default(), people, &|_: &VfsPath| None);
        let directory = sf_world::build_directory(ws.clone(), &IndexParams::default(), &pages);
        index.insert(&sf_world::WorldIndex { directory, pages, stats: sf_world::IndexStats::default() });
    }
    let end = |ws: &WorldspaceId, x: f64| LinkEnd { worldspace: ws.clone(), frame: pose(x), arrival: pose(x + 1.0), door: None, extent: glam::Vec2::ZERO };
    let mut app = app();
    app.add_message::<StartTravel>()
        .insert_resource(WorldIndexSource(Arc::new(index)))
        .insert_resource(WorldspaceRecords([(yard.clone(), Worldspace::new("Zz Yard")), (barn.clone(), Worldspace::new("Zz Barn"))].into_iter().collect()))
        .insert_resource(DoorLinks(vec![DoorLink { a: end(&yard, 20.0), b: end(&barn, 30.0), two_way: true }]))
        .insert_resource(ActiveWorldspace(Some(yard.clone())))
        .init_resource::<WorldOverlay>();
    let camera = app.world_mut().spawn(mw_game_core::doors::DoorUser).id();
    let body = ActionBody::new(sf_controller::Locomotion::new(WorldPos::ORIGIN, 0.0), sf_controller::MoverParams::default(), WorldPos::ORIGIN);
    app.world_mut().spawn((PlayerControls, body));
    let jumps = *app.world().resource::<Jumps>();
    let at = |app: &App, name: &str| (jumps.find)(app.world(), name).map(|s| (s.space, s.at.x));

    assert_eq!(at(&app, "zz miller"), Some(("zz yard".to_owned(), 5.0)));
    // Two of them, both elsewhere: one of the two, and always that one.
    let smith = at(&app, "zz smith").expect("in a place that is not loaded");
    assert!(smith.0 == "zz barn" && [7.0, 9.0].contains(&smith.1) && at(&app, "zz smith") == Some(smith));
    assert_eq!(at(&app, "ref:zz.esp#3"), Some(("zz barn".to_owned(), 9.0)));
    assert_eq!(at(&app, "zz nobody"), None);
    // They moved, as a save has it.
    app.world().resource::<WorldOverlay>().0.write().unwrap().move_to(&person(1, "zz miller", 5.0), &Location::new(barn.clone(), pose(11.0).pos), glam::Quat::IDENTITY);
    assert_eq!(at(&app, "zz miller"), Some(("zz barn".to_owned(), 11.0)));

    // Behind the door, with whoever follows, by the camera that travels.
    let door = (jumps.find)(app.world(), "door:zz barn").expect("the door");
    assert_eq!((door.space.as_str(), door.at.x), ("zz barn", 31.0));
    // Before it, to open it by hand: here, or where the only door to that place is.
    // It stands where one comes out of it, on the side it is opened from, and faces it.
    let front = (jumps.find)(app.world(), "front:zz barn").expect("the door's near side");
    assert_eq!((front.space.as_str(), front.at.x), ("zz yard", 21.0));
    let yaw = front.yaw.expect("a way to look");
    assert!(Vec3::new(yaw.sin(), 0.0, yaw.cos()).dot(Vec3::NEG_X) > 0.999, "to the door: {yaw}");
    assert_eq!(at(&app, "front:zz yard"), Some(("zz barn".to_owned(), 31.0)));
    assert_eq!(crate::place(app.world(), "front:zz barn").map(|at| at.x), Some(21.0), "who walks goes there too");
    // Nobody comes out of a door without a way back: next to it is what is left.
    app.world_mut().resource_mut::<DoorLinks>().0[0].two_way = false;
    let one_way = (jumps.find)(app.world(), "front:zz barn").expect("the door");
    assert_eq!((one_way.at.x, one_way.yaw), (20.0, None));
    app.world_mut().resource_mut::<DoorLinks>().0[0].two_way = true;
    assert_eq!(at(&app, "front:zz nowhere"), None);
    // A nearer door to the same place that is locked: the other one, until there is only that.
    let shut = mw_world::ids::placement_id("zz.esp", 9);
    let back = LinkEnd { door: Some(shut), ..end(&yard, 3.0) };
    app.world_mut().resource_mut::<DoorLinks>().0.push(DoorLink { a: back, b: end(&barn, 40.0), two_way: true });
    let law = |on: bool| sf_crime::ObjectLaw { lock: Some(sf_crime::LockState { level: 50, locked: on, ..Default::default() }), ..Default::default() };
    app.init_resource::<sf_crime_bevy::ObjectLaws>();
    let walks = |app: &App| crate::door_to(app.world(), "door:zz barn").map(|at| at.x);
    for (on, front, walk) in [(true, 21.0, 20.0), (false, 4.0, 3.0)] {
        app.world_mut().resource_mut::<sf_crime_bevy::ObjectLaws>().insert_base(shut, law(on));
        assert_eq!((at(&app, "front:zz barn"), walks(&app)), (Some(("zz yard".to_owned(), front)), Some(walk)), "locked: {on}");
    }
    app.world_mut().resource_mut::<sf_crime_bevy::ObjectLaws>().insert_base(shut, law(true));
    app.world_mut().resource_mut::<DoorLinks>().0.swap_remove(0);
    assert_eq!(walks(&app), Some(3.0), "no other door");
    app.world_mut().resource_mut::<DoorLinks>().0 = vec![DoorLink { a: end(&yard, 20.0), b: end(&barn, 30.0), two_way: true }];
    let metres = |what: &str| (app.world().resource::<sf_playtest_bevy::Tally>().count)(app.world(), what).expect("it is measured");
    assert_eq!((metres("metres:door:zz barn"), metres("metres:door:zz yard"), metres("metres:zz smith")), (20, i64::MAX, i64::MAX));
    (jumps.go)(app.world_mut(), &door);
    let sent: Vec<_> = app.world_mut().resource_mut::<Messages<StartTravel>>().drain().collect();
    let [travel] = &sent[..] else { panic!("{sent:?}") };
    assert!(travel.party && !travel.reload && travel.traveler == camera && travel.to.worldspace == barn);
    let look = travel.rotation * Vec3::NEG_Z;
    assert!(look.dot(Vec3::NEG_Z) > 0.999, "the marker's heading: {look}");
    assert_eq!((jumps.waits)(app.world()), None);
    app.insert_resource(FadeTransition::begun());
    assert_eq!((jumps.waits)(app.world()).as_deref(), Some("the fade"));
}

/// Made-up people in the flesh: one who walks is killed as the console does it, a fighter as one whose health ran out, the dead not again, and nobody
/// in another place. A count has a kind the game knows.
#[test]
fn a_death_by_rule_takes_the_nearest_who_lives() {
    use bevy_ecs::message::Messages;
    use bevy_ecs::prelude::*;
    use bevy_transform::components::{GlobalTransform, Transform};
    use mw_walkers_bevy::physics::{Dead, Kill};
    use sf_action_bevy::{ActionBody, PlayerControls};
    use sf_combat_bevy::CombatantDied;
    use sf_coords::WorldPos;
    use sf_playtest_bevy::{Rule, Tally};
    use sf_world::WorldspaceId;
    use sf_world_bevy::{ActiveWorldspace, WorldspaceRegistry};

    let yard = WorldspaceId::new("zz yard");
    let mut app = app();
    app.add_message::<Kill>().add_message::<CombatantDied>().insert_resource(ActiveWorldspace(Some(yard.clone())));
    app.init_resource::<WorldspaceRegistry>();
    let root = WorldspaceRegistry::ensure_in(app.world_mut(), &yard).root;
    let at = |x: f32| GlobalTransform::from(Transform::from_xyz(x, 0.0, 0.0));
    let body = || ActionBody::new(sf_controller::Locomotion::new(WorldPos::ORIGIN, 0.0), sf_controller::MoverParams::default(), WorldPos::ORIGIN);
    let player = app.world_mut().spawn((PlayerControls, body(), at(0.0))).id();
    let rat = |app: &mut App, x: f32| app.world_mut().spawn((Name::new("zz rat"), at(x), ChildOf(root))).id();
    let (dead, near, far) = (rat(&mut app, 1.0), rat(&mut app, 2.0), rat(&mut app, 3.0));
    app.world_mut().entity_mut(dead).insert(Dead);
    app.world_mut().spawn((Name::new("zz rat"), at(0.5)));
    let (rule, tally) = (*app.world().resource::<Rule>(), *app.world().resource::<Tally>());
    let dies = |app: &mut App| {
        (rule.kill)(app.world_mut(), "zz rat");
        let killed: Vec<_> = app.world_mut().resource_mut::<Messages<Kill>>().drain().map(|k| k.root).collect();
        let fought: Vec<_> = app.world_mut().resource_mut::<Messages<CombatantDied>>().drain().map(|d| (d.who, d.killer)).collect();
        (killed, fought)
    };
    assert_eq!(dies(&mut app), (vec![near], vec![]));
    app.world_mut().entity_mut(near).insert(Dead);
    app.world_mut().entity_mut(far).insert(body());
    assert_eq!(dies(&mut app), (vec![], vec![(far, Some(player))]));
    app.world_mut().entity_mut(far).insert(Dead);
    assert_eq!(dies(&mut app), (vec![], vec![]), "all dead");

    let count = |what: &str| (tally.count)(app.world(), what);
    assert_eq!(count("bag:zz coin"), Ok(0), "no game yet");
    assert!(count("purse:zz coin").unwrap_err().contains("journal:") && count("zz coin").is_err());
}

/// The door's own save, or one that failed, is not the save the player asked for.
#[test]
fn only_a_written_save_by_hand_is_counted_as_one() {
    use std::collections::BTreeMap;
    use std::time::Duration;

    use sf_save_bevy::sf_save::SaveReason;
    use sf_save_bevy::{SaveDone, SaveError, SaveReport};

    let written = |reason| {
        SaveDone(Ok(SaveReport {
            path: "a".into(),
            reason,
            sequence: 1,
            save_id: 1,
            bytes: 1,
            per_owner: BTreeMap::default(),
            sections: 1,
            snapshot: Duration::ZERO,
            snapshot_by_family: BTreeMap::default(),
            encode: Duration::ZERO,
            write: Duration::ZERO,
            rotated: Vec::new(),
            durable: true,
        }))
    };
    let mut app = App::new();
    app.add_message::<SaveDone>().init_resource::<crate::rule::SavesByHand>().add_systems(bevy_app::PreUpdate, crate::rule::count_saves);
    let counted = |app: &mut App, done: SaveDone| {
        app.world_mut().write_message(done);
        app.update();
        (crate::rule::TALLY.count)(app.world(), "saves:by_hand")
    };
    assert_eq!(counted(&mut app, written(SaveReason::Auto)), Ok(0));
    assert_eq!(counted(&mut app, SaveDone(Err(SaveError::Cancelled("a test")))), Ok(0));
    assert_eq!(counted(&mut app, written(SaveReason::Manual)), Ok(1));
    app.update();
    assert_eq!((crate::rule::TALLY.count)(app.world(), "saves:by_hand"), Ok(1));
}
