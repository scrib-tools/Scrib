//! `IN47e` reachability over a real install (skips without one): the owner check's room, "Seyda
//! Neen, Arrille's Tradehouse", holds carryable lit lights whose prompt offers Take and Snuff on the
//! two keys (an owned one taps Snuff and holds Take on Q, as the game's owner table says), whose Q
//! snuffs it and then offers Relight, and whose held E lists both rows. The lights, their facts, the
//! owners and the prompt's name and verb are the real records' (`LightFactsTable::build`,
//! `owner::insert_records`, `mw_player_bevy::activatable`), run through the game's light hook, focus
//! and input.

use std::sync::Arc;

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use glam::{DVec3, Quat};
use mw_game_core::player::{ButtonEdges, InteractButtons};
use mw_install::MorrowindInstall;
use mw_player_bevy::{Focus, FocusHit, FocusRay, FocusTarget, PromptExtras, activatable};
use sf_interaction_bevy::{ChangeOwners, FocusState, Lights};
use sf_records::RecordDb;
use sf_script_bevy::Placed;
use sf_script_bevy::ScriptPlacements;
use sf_script_bevy::sf_script::Handle;
use sf_world::{PlacementClass, PlacementId};
use sf_world_bevy::WorldOverlay;
use tes3::esp::Cell;

use crate::light::{LightFactsTable, LightHook};
use crate::tests::{Nothing, placement, tick};
use crate::tests_light::{residency, spawn};

const ROOM: &str = "Seyda Neen, Arrille's Tradehouse";

const IDLE: ButtonEdges = ButtonEdges { down: false, pressed: false, released: false };
const TAP: ButtonEdges = ButtonEdges { down: false, pressed: true, released: true };
const PRESS: ButtonEdges = ButtonEdges { down: true, pressed: true, released: false };
const HELD: ButtonEdges = ButtonEdges { down: true, pressed: false, released: false };
const RELEASE: ButtonEdges = ButtonEdges { down: false, pressed: false, released: true };

/// The real install's merged records, or `None` (skip) without one.
fn install_db() -> Option<Arc<RecordDb>> {
    let Ok((install, _)) = MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return None;
    };
    let vfs = mw_vfs::mount_install(&install, sf_vfs::Vfs::builder()).expect("the install mounts").vfs;
    Some(Arc::new(mw_records::load(&vfs, &install.game_files()).expect("the records load").db))
}

/// The room's carryable lights with a def (snuff and relight), as (placement, base id).
fn carryable_lights(db: &RecordDb, facts: &LightFactsTable) -> Vec<(PlacementId, String)> {
    let cell = db.get::<Cell>(&sf_records::RecordId::new(ROOM)).expect("the tradehouse");
    let mut refs: Vec<_> = cell.references.iter().collect();
    refs.sort_unstable_by_key(|(key, _)| **key);
    refs.into_iter()
        .filter(|(_, r)| {
            facts.get(&sf_records::RecordId::new(&r.id)).is_some_and(|f| f.carryable && mw_interaction::light_def(f).is_some())
        })
        .map(|(&(source, refr), r)| {
            let file = &db.source(sf_records::SourceId(source)).name;
            (mw_world::ids::placement_id(file, refr), r.id.clone())
        })
        .collect()
}

/// One frame whose controls saw `buttons`, then `ticks` fixed ticks, then a frame for the prompt
/// whose controls saw no new edge (only `down` carries over, as the controls publish it).
fn frame(app: &mut App, buttons: InteractButtons, ticks: usize) {
    *app.world_mut().resource_mut::<InteractButtons>() = buttons;
    app.update();
    tick(app, ticks);
    let still = |b: ButtonEdges| ButtonEdges { down: b.down, ..IDLE };
    *app.world_mut().resource_mut::<InteractButtons>() =
        InteractButtons { use_btn: still(buttons.use_btn), secondary: still(buttons.secondary), ..InteractButtons::default() };
    app.update();
}

fn key(use_btn: ButtonEdges, secondary: ButtonEdges) -> InteractButtons {
    InteractButtons { use_btn, secondary, ..InteractButtons::default() }
}

/// The test app with the real light facts and owners, the light `id` (base `base`) resident and
/// aimed at with the ray's prompt for its record.
fn aimed(db: &Arc<RecordDb>, facts: &LightFactsTable, id: PlacementId, base: &str) -> App {
    let mut app = crate::tests::app();
    app.init_resource::<WorldOverlay>().init_resource::<bevy_asset::Assets<bevy_pbr::StandardMaterial>>();
    app.insert_resource(facts.clone());
    crate::owner::insert_records(&mut app, db);
    let mut p = placement(id, base, DVec3::ZERO, Quat::IDENTITY);
    p.placement.class = PlacementClass::Light;
    let hook = LightHook(Arc::new(Nothing));
    spawn(&mut app, &hook, &p);
    residency(&mut app, &hook, &p, true);
    let placed = Placed { record: base.into(), worldspace: "test".into(), position: [0.0; 3], radius: 0.5 };
    app.world_mut().resource_mut::<ScriptPlacements>().loaded.insert(Handle(id.0), placed);
    tick(&mut app, 1);
    let (name, verb) = activatable(db, base).expect("a carryable light is activatable");
    let target = FocusTarget { handle: Handle(id.0), record: base.into(), name, verb: verb.map(Into::into), distance: 1.0, extras: PromptExtras::default() };
    app.insert_resource(Ray(target)).add_systems(Update, ray.in_set(FocusRay));
    frame(&mut app, key(IDLE, IDLE), 1);
    app
}

/// The ray's prompt for the aimed light, as `mw_player_bevy`'s focus ray writes it every frame.
#[derive(Resource)]
struct Ray(FocusTarget);

/// Stands in for the focus ray (`FocusRay`): the hit and the record's prompt, rewritten each frame.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn ray(ray: Res<Ray>, mut focus: ResMut<Focus>) {
    focus.hit = Some(FocusHit { handle: ray.0.handle, distance: ray.0.distance });
    focus.target = Some(ray.0.clone());
}

#[track_caller]
fn shown(app: &App) -> FocusTarget {
    if let Some(t) = app.world().resource::<Focus>().target.clone() {
        return t;
    }
    let s = app.world().resource::<sf_interaction_bevy::PlayerFocus>().get(crate::input::PLAYER_USER);
    let verbs = s.map(|s| s.verbs().iter().map(|c| crate::input::verb_prompt(c.verb)).collect::<Vec<_>>());
    panic!("no prompt; focus verbs {verbs:?}, slots {:?}", s.map(FocusState::slots))
}

/// An expected [`keys`] value.
fn strings((e, q, commit): (Option<&str>, Option<&str>, bool)) -> (Option<String>, Option<String>, bool) {
    (e.map(Into::into), q.map(Into::into), commit)
}

/// The prompt's (E verb, Q verb, Q held to commit).
#[track_caller]
fn keys(app: &App) -> (Option<String>, Option<String>, bool) {
    let t = shown(app);
    (t.verb.map(Into::into), t.extras.secondary.map(Into::into), t.extras.commit)
}

#[test]
fn the_tradehouse_lights_offer_take_and_snuff_then_relight_and_list_both() {
    let Some(db) = install_db() else { return };
    let facts = LightFactsTable::build(&db);
    let lights = carryable_lights(&db, &facts);
    assert!(!lights.is_empty(), "{ROOM} has a carryable light with snuff");
    let owners = crate::owner::table(&db).owners;
    let owned = lights.iter().filter(|(id, _)| owners.contains_key(id)).count();
    eprintln!("{ROOM}: {} carryable lights ({owned} owned): {:?}", lights.len(), lights.iter().map(|l| l.1.as_str()).collect::<Vec<_>>());

    for (id, base) in &lights {
        let (id, base) = (*id, base.as_str());
        let mut app = aimed(&db, &facts, id, base);
        let is_owned = app.world().resource::<ChangeOwners>().get(id).owner.is_some();
        // E and Q: an unowned light taps Take and Snuff; an owned one taps Snuff, holds Take on Q.
        let want = if is_owned { (Some("Snuff"), Some("Take"), true) } else { (Some("Take"), Some("Snuff"), false) };
        assert_eq!(keys(&app), strings(want), "{base}");
        assert!(shown(&app).extras.state.contains(&"lit"), "{base} starts lit");

        // Held E: the list, both rows in order, highlight none; Back closes it with nothing run.
        let hold = usize::try_from(app.world().resource::<sf_interaction_bevy::InteractionClaims>().0.params().focus_hold_ticks()).expect("ticks fit");
        frame(&mut app, key(PRESS, IDLE), 1);
        frame(&mut app, key(HELD, IDLE), hold);
        let t = shown(&app);
        assert_eq!((t.extras.rows.as_slice(), t.extras.highlight), (&["Take".into(), "Snuff".into()][..], None), "{base}");
        frame(&mut app, InteractButtons { use_btn: HELD, back: true, ..InteractButtons::default() }, 1);
        assert!(shown(&app).extras.rows.is_empty(), "{base}: Back closed the list");
        frame(&mut app, key(RELEASE, IDLE), 1);
        let seen = &app.world().resource::<crate::tests::Seen>().commands;
        assert!(seen.is_empty(), "{base}: the list ran nothing: {seen:?}");

        // Snuff (Q, or E on an owned light): out, then Relight on the same key.
        let snuff = if is_owned { key(TAP, IDLE) } else { key(IDLE, TAP) };
        frame(&mut app, snuff, 2);
        frame(&mut app, key(IDLE, IDLE), 1);
        let seen = &app.world().resource::<crate::tests::Seen>().commands;
        let snuffed = app.world().resource::<Lights>().get(id).is_some_and(|l| !l.state.lit);
        assert!(snuffed && seen.len() == 1, "{base}: one snuff, out: {seen:?}");
        let want = if is_owned { (Some("Relight"), Some("Take"), true) } else { (Some("Take"), Some("Relight"), false) };
        assert_eq!(keys(&app), strings(want), "{base} after snuff");
    }
}

// IN47i (BG-97): an owned book's Read takes it, so it is held to commit like an owned Take.

/// Shops searched in order for an owned book (the owner check's two rooms, then a bookseller).
const BOOK_SHOPS: [&str; 3] = [ROOM, "Balmora, Eight Plates", "Balmora, Dorisa Darvel: Bookseller"];

/// The first of [`BOOK_SHOPS`] holding an owned book, with those books as (placement, base id).
fn owned_books(db: &RecordDb) -> Option<(&'static str, Vec<(PlacementId, String)>)> {
    let owners = crate::owner::table(db).owners;
    BOOK_SHOPS.iter().find_map(|room| {
        let cell = db.get::<Cell>(&sf_records::RecordId::new(room))?;
        let mut refs: Vec<_> = cell.references.iter().collect();
        refs.sort_unstable_by_key(|(key, _)| **key);
        let books: Vec<_> = refs
            .into_iter()
            .filter(|(_, r)| db.get::<tes3::esp::Book>(&sf_records::RecordId::new(&r.id)).is_some())
            .map(|(&(source, refr), r)| (mw_world::ids::placement_id(&db.source(sf_records::SourceId(source)).name, refr), r.id.clone()))
            .filter(|(id, _)| owners.contains_key(id))
            .collect();
        (!books.is_empty()).then_some((*room, books))
    })
}

#[test]
fn an_owned_book_in_a_shop_holds_its_read_to_commit() {
    let Some(db) = install_db() else { return };
    let (room, books) = owned_books(&db).expect("a shop holds an owned book");
    eprintln!("{room}: {} owned books: {:?}", books.len(), books.iter().map(|b| b.1.as_str()).collect::<Vec<_>>());
    let (id, base) = (books[0].0, books[0].1.as_str());

    let mut app = crate::tests::app();
    crate::owner::insert_records(&mut app, &db);
    let placed = Placed { record: base.into(), worldspace: "test".into(), position: [0.0; 3], radius: 0.5 };
    app.world_mut().resource_mut::<ScriptPlacements>().loaded.insert(Handle(id.0), placed);
    let (name, verb) = activatable(&db, base).expect("a book is activatable");
    assert_eq!(verb, Some("Read"), "{base}: the record's prompt");
    let target = FocusTarget { handle: Handle(id.0), record: base.into(), name, verb: verb.map(Into::into), distance: 1.0, extras: PromptExtras::default() };
    app.insert_resource(Ray(target)).add_systems(Update, ray.in_set(FocusRay));
    frame(&mut app, key(IDLE, IDLE), 1);

    // E carries (the verb id without loaded data); Q holds Read, ring shown.
    assert_eq!(keys(&app), strings((Some("carry"), Some("Read"), true)), "{base}");
    assert!(shown(&app).extras.state.contains(&"owned"), "{base}");

    // A tap of Q and a half hold take nothing; the ring fills while Q is down; a full hold takes it once.
    let commit = usize::try_from(app.world().resource::<sf_interaction_bevy::InteractionClaims>().0.params().focus_commit_hold_ticks())
        .expect("ticks fit");
    frame(&mut app, key(IDLE, TAP), 1);
    frame(&mut app, key(IDLE, PRESS), 1);
    frame(&mut app, key(IDLE, HELD), commit / 2);
    let progress = shown(&app).extras.commit_progress;
    assert!(progress.is_some_and(|p| p > 0.0 && p < 1.0), "{base}: the ring fills: {progress:?}");
    frame(&mut app, key(IDLE, RELEASE), 1);
    assert!(app.world().resource::<crate::tests::Seen>().commands.is_empty(), "{base}: a tap or early release took it");
    frame(&mut app, key(IDLE, PRESS), 1);
    frame(&mut app, key(IDLE, HELD), commit + 1);
    let seen = &app.world().resource::<crate::tests::Seen>().commands;
    assert_eq!(seen.iter().map(|c| c.target).collect::<Vec<_>>(), [id], "{base}: the held Q takes it once");
}

// IN48e: the pack's example mod (`mw_mods/data/examples/interact_example.ron`) over the real records.

/// The example mod file shipped beside the builtin data (not in `bevyrrowind/base/records/`).
const EXAMPLE: &str = include_str!("../../mw_mods/data/examples/interact_example.ron");
/// The builtin mod's interaction verbs (`bevyrrowind/base/records/`).
static BASE: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| mw_base::GAME.text("records/interaction.ron"));

#[test]
fn the_example_mod_validates_over_the_real_records_and_reaches_its_objects() {
    use sf_interaction::TagId;
    use sf_interaction::data::{ObjectFacts, register_kinds};
    use sf_interaction_bevy::{InteractionData, Resolved};
    use sf_records::{RecordFormat, RecordId, apply_record_file};

    let Ok((install, _)) = MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return;
    };
    let vfs = mw_vfs::mount_install(&install, sf_vfs::Vfs::builder()).expect("the install mounts").vfs;
    let mut db = mw_records::load(&vfs, &install.game_files()).expect("the records load").db;
    register_kinds(&mut db).expect("interaction kinds");
    for (name, text) in [("mw", BASE.as_str()), ("example", EXAMPLE)] {
        let source = db.add_source(name, &[]);
        let outcome = apply_record_file(&mut db, source, text, RecordFormat::Ron).expect("parses");
        assert!(outcome.errors.is_empty(), "{name}: {:?}", outcome.errors);
    }
    let mut data = InteractionData::default();
    data.rebuild(&db, &mw_interaction::data::vocabulary());
    assert!(data.issues().is_empty(), "zero issues: {:?}", data.issues());

    // The binding's prefix reaches the four Dunmer signposts, each offered "read_sign".
    let read_sign = TagId::of("read_sign");
    let signs: Vec<&RecordId> =
        db.iter::<tes3::esp::Static>().map(|(id, _)| id).filter(|id| id.as_str().starts_with("furn_de_signpost_")).collect();
    eprintln!("signposts: {signs:?}");
    assert_eq!(signs.len(), 4, "furn_de_signpost_01 .. _04");
    for id in signs {
        let facts = ObjectFacts { record: id.clone(), model: None, class: TagId::of("stat") };
        let Resolved::Data(r) = data.resolve(&facts, None) else { panic!("{id}: the example layer applies") };
        assert!(r.def.verbs.iter().any(|v| v.verb == read_sign), "{id}: {:?}", r.def.verbs);
    }
    assert_eq!(data.vocabulary().label(read_sign), Some("Read"));

    // The candle is a real carryable light: its code def offers take, the layer removes only that.
    let candle = RecordId::new("light_com_candle_01_64");
    let lights = LightFactsTable::build(&db);
    let f = lights.get(&candle).expect("light_com_candle_01_64 is a LIGH");
    let code = mw_interaction::light_interactable(&candle, f, glam::Vec3::ZERO, true).expect("a carryable light def");
    let take = TagId::of("take");
    assert!(code.verbs.iter().any(|v| v.verb == take), "the code def offers take: {:?}", code.verbs);
    let facts = ObjectFacts { record: candle.clone(), model: None, class: TagId::of("ligh") };
    let Resolved::Data(r) = data.resolve(&facts, Some(&code)) else { panic!("the candle layer applies") };
    assert!(!r.def.verbs.iter().any(|v| v.verb == take), "take removed: {:?}", r.def.verbs);
    assert_eq!(r.def.slots.len(), code.slots.len(), "snuff and the rest kept");
}

// IN48f: a mod file reaches a real object with no def today, through a dev reload.

/// Morrowind.esm + the builtin interaction verbs + every record file in `mod_dir/records` (the mod's
/// current files, read from disk as a reload does), or `None` without an install.
fn db_with_mod(mod_dir: &std::path::Path) -> Option<RecordDb> {
    use sf_records::{RecordFormat, apply_record_file};
    let Ok((install, _)) = MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return None;
    };
    let vfs = mw_vfs::mount_install(&install, sf_vfs::Vfs::builder()).expect("the install mounts").vfs;
    let mut db = mw_records::load(&vfs, &install.game_files()).expect("the records load").db;
    sf_interaction::data::register_kinds(&mut db).expect("interaction kinds");
    let base = db.add_source("mw", &[]);
    let outcome = apply_record_file(&mut db, base, &BASE, RecordFormat::Ron).expect("base parses");
    assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    let source = db.add_source("in48f_mod", &[base]);
    let mut files: Vec<_> = std::fs::read_dir(mod_dir.join("records")).expect("the mod dir").flatten().map(|e| e.path()).collect();
    files.sort();
    for path in files {
        let text = std::fs::read_to_string(&path).expect("the record file reads");
        let outcome = apply_record_file(&mut db, source, &text, RecordFormat::Ron).expect("the mod file parses");
        assert!(outcome.errors.is_empty(), "{}: {:?}", path.display(), outcome.errors);
    }
    Some(db)
}

/// The prompt's verb word with the player aiming at `id`.
fn prompt_verb(app: &mut App, id: PlacementId, record: &str) -> Option<String> {
    let placed = Placed { record: record.into(), worldspace: "test".into(), position: [0.0; 3], radius: 0.5 };
    app.world_mut().resource_mut::<ScriptPlacements>().loaded.insert(Handle(id.0), placed);
    crate::tests::aim(app, id);
    tick(app, 1);
    app.update();
    app.world().resource::<Focus>().target.as_ref().and_then(|t| t.verb.as_deref().map(str::to_owned))
}

/// Whether the hook indexed `id` (its last index change is an `Insert`).
fn indexed(app: &App, id: PlacementId) -> bool {
    let seen = &app.world().resource::<crate::tests::Seen>().index;
    matches!(seen.iter().rev().find(|c| c.placement() == id), Some(sf_interaction_bevy::IndexChange::Insert { .. }))
}

#[test]
fn a_mod_file_gives_a_real_static_with_no_def_a_labelled_verb_and_its_removal_takes_it_back() {
    let dir = std::env::temp_dir().join(format!("scrib-in48f-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("records")).expect("temp mod dir");
    let Some(db) = db_with_mod(&dir) else {
        let _ = std::fs::remove_dir_all(&dir);
        return;
    };
    let mut app = crate::tests::app();
    crate::data::rebuild(app.world_mut(), &db);
    app.update();

    // The room's first STAT that is no census furniture and that the hook leaves unindexed today.
    let cell = db.get::<Cell>(&sf_records::RecordId::new(ROOM)).expect("the tradehouse");
    let mut refs: Vec<_> = cell.references.iter().collect();
    refs.sort_unstable_by_key(|(key, _)| **key);
    let mut chosen = None;
    for (&(source, refr), r) in refs {
        let record = sf_records::RecordId::new(&r.id);
        let Some(stat) = db.get::<tes3::esp::Static>(&record) else { continue };
        if mw_interaction::classify(record.as_str(), Some(&stat.mesh)).is_some() {
            continue;
        }
        let id = mw_world::ids::placement_id(&db.source(sf_records::SourceId(source)).name, refr);
        let p = placement(id, record.as_str(), DVec3::ZERO, Quat::IDENTITY);
        crate::tests::residency(&mut app, &p, true);
        tick(&mut app, 1);
        if indexed(&app, id) {
            crate::tests::residency(&mut app, &p, false);
            tick(&mut app, 1);
            continue;
        }
        chosen = Some((id, record));
        break;
    }
    let (id, record) = chosen.expect("the tradehouse has a STAT with no def");
    eprintln!("{ROOM}: first STAT with no def: {record}");
    assert_ne!(prompt_verb(&mut app, id, record.as_str()).as_deref(), Some("Read"), "nothing offered before the mod");

    // The mod's one record file: a `read_sign` verb labelled "Read" on that record.
    let file = dir.join("records").join("interact.ron");
    let text = format!(
        r#"[
  define(kind: "sf.interact.verb", id: "read_sign", value: (label: "Read", priority: 1)),
  define(kind: "sf.interact.def", id: "{record}", value: (verbs: {{ "read_sign": () }})),
]"#
    );
    std::fs::write(&file, text).expect("the mod file writes");
    let db = db_with_mod(&dir).expect("the install");
    assert!(crate::data::rebuild(app.world_mut(), &db), "the layer changes the data");
    app.update();
    tick(&mut app, 1);
    assert!(indexed(&app, id), "{record}: indexed once its layer exists");
    assert_eq!(prompt_verb(&mut app, id, record.as_str()).as_deref(), Some("Read"), "{record}: the mod's verb, its label");

    // The file deleted, the dev reload rebuilds: no longer offered.
    std::fs::remove_file(&file).expect("the mod file deletes");
    let db = db_with_mod(&dir).expect("the install");
    assert!(crate::data::rebuild(app.world_mut(), &db), "the layer is gone");
    app.update();
    tick(&mut app, 1);
    assert!(!indexed(&app, id), "{record}: removed from the index");
    assert_ne!(prompt_verb(&mut app, id, record.as_str()).as_deref(), Some("Read"), "{record}: not offered after removal");
    let _ = std::fs::remove_dir_all(&dir);
}
