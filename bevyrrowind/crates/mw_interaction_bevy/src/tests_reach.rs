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

// IN48e: the pack's example mod (`mw_mods/data/examples/interact_example.ron`) over the real records.

/// The example mod file shipped beside the builtin data (not in `BASE_RECORDS`).
const EXAMPLE: &str = include_str!("../../mw_mods/data/examples/interact_example.ron");
/// The builtin mod's interaction verbs (`BASE_RECORDS`).
const BASE: &str = include_str!("../../mw_mods/data/records/interaction.ron");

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
    for (name, text) in [("mw", BASE), ("example", EXAMPLE)] {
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
