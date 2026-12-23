//! `IN38b1` headless tests of the breakables wiring: the records table (scripted and script-named
//! records refused, decorative statics counted apart), a breakable placement registered by the
//! shell with the rules filled (and kept indexed with sitting off), its state through the overlay
//! and back on reactivation, and the dev key breaking the focused placement. `IN15b`: the saved
//! stage stamped at the game clock, its reset window from the tunables.

#![allow(clippy::float_cmp)] // exact by construction: tunable defaults and their sums

use std::collections::BTreeMap;
use std::sync::{Arc, PoisonError};

use bevy_app::{App, Update};
use bevy_input::ButtonInput;
use bevy_input::keyboard::KeyCode;
use glam::{DVec3, Quat};
use mw_interaction::breakable::{kind, material};
use mw_interaction::{Breakable, Refusal};
use mw_player_bevy::{Focus, FocusHit};
use sf_interaction::{DESTRUCT_STATE_OWNER, DestructState, InvalidReason};
use sf_interaction_bevy::{Destructibles, DestructionRules, IndexChange, PropDamage};
use sf_records::{RecordDb, RecordId};
use sf_script_bevy::sf_script::Handle;
use sf_tunables_bevy::{SetBy, Tunables};
use sf_ids::{GameClock, GameInstant};
use sf_world::{Delta, IndexedPlacement, Partition, PlaceKind, PlacementClass, PlacementId, ResetClass};
use sf_world_bevy::{ActivateCx, OverlayReset, PlacementSpawner, WorldOverlay};
use tes3::esp::{Cell, Container, ContainerFlags, DialogueInfo, Filter, FilterType, MiscItem, Reference, Script, Static};

use crate::breakable::{BreakCounts, BreakablesTable, DEV_BREAK_KEY, NamedByContent, dev_break, is_named, named_tokens};
use crate::index::FurnitureHook;
use crate::tests::{Nothing, app, cell, placement, tick};
use crate::tests_door::ws;
use crate::{ResidentFurniture, SitSwitch};

/// A class of the shipped records.
fn class(name: &str) -> Arc<mw_interaction::BreakClass> {
    let (classes, issues) = mw_interaction::BreakClasses::from_files(&[&mw_base::GAME.text("records/breakables.ron")]);
    assert!(issues.is_empty(), "{issues:?}");
    classes.get(name).cloned().expect("a shipped class")
}

const CRATE: PlacementId = PlacementId(80);
const POT: PlacementId = PlacementId(81);
const CRATE_BASE: &str = "contain_crate_01";
const POT_BASE: &str = "misc_com_redware_pot_01";

fn id(s: &str) -> RecordId {
    RecordId::new(s)
}

#[test]
fn table_lists_breakables_and_refuses_scripted_ones() {
    let mut db = RecordDb::new();
    db.register::<Container>("CONT").unwrap();
    db.register::<MiscItem>("MISC").unwrap();
    db.register::<Static>("STAT").unwrap();
    db.register::<Script>("SCPT").unwrap();
    db.register::<Cell>("CELL").unwrap();
    db.register::<DialogueInfo>("INFO").unwrap();
    let src = db.add_source("test", &[]);
    // Ids as the game names them: the class comes from the model (BG-42).
    let crate_ = |name: &str, mesh: &str, script: &str, flags| Container {
        id: name.into(),
        mesh: mesh.into(),
        script: script.into(),
        container_flags: flags,
        ..Default::default()
    };
    let none = ContainerFlags::empty();
    db.define(src, id("CharGen_crate_01"), crate_("CharGen_crate_01", r"o\Contain_crate_01.NIF", "", none)).unwrap();
    db.define(src, id("crate_quest"), crate_("crate_quest", r"o\Contain_crate_01.NIF", "crate_trap", none)).unwrap();
    db.define(src, id("crate_tidy_01"), crate_("crate_tidy_01", r"o\Contain_crate_02.NIF", "crate_tidy", none)).unwrap();
    db.define(src, id("crate_named"), crate_("crate_named", r"o\Contain_crate_01.NIF", "", none)).unwrap();
    db.define(src, id("crate_hidden"), crate_("crate_hidden", r"o\Contain_crate_01.NIF", "", none)).unwrap();
    db.define(src, id("sack_plant"), crate_("sack_plant", r"o\Contain_Com_Sack_01.NIF", "", ContainerFlags::ORGANIC)).unwrap();
    db.define(src, id("com_chest_01"), crate_("com_chest_01", r"o\contain_chest10.nif", "", none)).unwrap();
    db.define(src, id("dwrv_barrel00"), crate_("dwrv_barrel00", r"o\contain_dwrv_barrel00.nif", "", none)).unwrap();
    db.define(src, id("barrel_01"), crate_("barrel_01", r"o\Contain_barrel_01.NIF", "", none)).unwrap();
    db.define(src, id(POT_BASE), MiscItem { id: POT_BASE.into(), ..Default::default() }).unwrap();
    db.define(src, id("misc_silverware_cup"), MiscItem { id: "misc_silverware_cup".into(), ..Default::default() }).unwrap();
    db.define(src, id("furn_urn_01"), Static { id: "furn_urn_01".into(), ..Default::default() }).unwrap();
    let script = |name: &str, text: &str| Script { id: name.into(), text: text.into(), ..Default::default() };
    db.define(src, id("crate_trap"), script("crate_trap", "begin crate_trap\nif ( OnActivate == 1 )\nActivate\nendif\nend")).unwrap();
    // A script without an activation block keeps its record breakable.
    db.define(src, id("crate_tidy"), script("crate_tidy", "begin crate_tidy\nshort done\nend")).unwrap();
    db.define(src, id("quest"), script("quest", "begin quest\n\"crate_named\"->Enable\n\"crate_hidden\" -> disable\nend")).unwrap();

    mw_interaction::break_class::register_kinds(&mut db).unwrap();
    let shipped = mw_base::GAME.text("records/breakables.ron");
    sf_records::apply_record_file(&mut db, src, &shipped, sf_records::RecordFormat::Ron).unwrap();
    // What a broken box never destroys: named by a script, or asked for by a dialogue line.
    let filters = vec![Filter { filter_type: FilterType::Item, id: "Lost_Letter".into(), ..Default::default() }];
    db.define(src, id("asks"), DialogueInfo { id: "asks".into(), filters, ..Default::default() }).unwrap();
    // Or the key of some lock.
    let mut vault = Cell::default();
    vault.references.insert((0, 1), Reference { key: Some("Vault_Key".into()), ..Default::default() });
    db.define(src, id("vault"), vault).unwrap();
    let mut named = bevy_ecs::prelude::World::new();
    named.insert_resource(NamedByContent::of(&db, named_tokens(&db)));
    assert_eq!(["lost_letter", "crate_named", "vault_key", "crate_tidy_01"].map(|i| is_named(&named, &id(i))), [true, true, true, false]);
    assert!(!is_named(&bevy_ecs::prelude::World::new(), &id("lost_letter")));
    let (table, counts) = BreakablesTable::build(&db, &named_tokens(&db));
    let listed: BTreeMap<&str, Breakable> = table.0.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
    assert_eq!(
        listed,
        BTreeMap::from([
            ("barrel_01", Breakable { class: class("barrel"), spills: true }),
            ("chargen_crate_01", Breakable { class: class("crate"), spills: true }),
            // Only hidden by a script (BG-42): still breaks.
            ("crate_hidden", Breakable { class: class("crate"), spills: true }),
            ("crate_tidy_01", Breakable { class: class("crate"), spills: true }),
            (POT_BASE, Breakable { class: class("pottery"), spills: false }),
            ("furn_urn_01", Breakable { class: class("urn"), spills: false }),
        ])
    );
    assert_eq!(table.static_ids(&db), std::collections::HashSet::from(["furn_urn_01".to_owned()]));
    assert_eq!(
        counts,
        BreakCounts {
            breakable: BTreeMap::from([(id("crate"), 3), (id("barrel"), 1), (id("pottery"), 1)]),
            refused: BTreeMap::from([(Refusal::Organic, 1), (Refusal::ActivateScript, 1), (Refusal::NamedByScript, 1)]),
            statics: 1,
        }
    );
}

/// An app with an empty overlay and two breakables: a crate (no furniture def) and a pot.
fn break_app() -> App {
    let mut app = app();
    app.init_resource::<WorldOverlay>();
    let table = BTreeMap::from([
        (id(CRATE_BASE), Breakable { class: class("crate"), spills: true }),
        (id(POT_BASE), Breakable { class: class("pottery"), spills: false }),
    ]);
    app.insert_resource(BreakablesTable(Arc::new(table)));
    app
}

fn crate_placement() -> IndexedPlacement {
    let mut p = placement(CRATE, CRATE_BASE, DVec3::new(2.0, 0.0, 3.0), Quat::IDENTITY);
    p.placement.class = mw_world::source::CONTAINER;
    p
}

fn residency(app: &mut App, p: &IndexedPlacement, on: bool) {
    let hook = FurnitureHook(Arc::new(Nothing));
    let world = app.world_mut();
    let cell_entity = world.spawn_empty().id();
    let worldspace = ws();
    let cx = ActivateCx { worldspace: &worldspace, cell: cell(), cell_entity, discard: false };
    if on {
        hook.activate(world, &cx, p);
    } else {
        hook.deactivate(world, &cx, p);
    }
}

fn health(app: &App, p: PlacementId) -> Option<f32> {
    app.world().resource::<Destructibles>().get(p).map(|d| d.state.health)
}

fn hit(app: &mut App, placement: PlacementId, amount: f32) {
    let point = glam::Vec3::ZERO;
    app.world_mut().write_message(PropDamage { placement, amount, kind: kind::BLUNT, point, dir: glam::Vec3::NEG_Y, culprit: None });
}

#[test]
fn breakables_register_with_rules_and_stay_indexed_with_sitting_off() {
    let mut app = break_app();
    residency(&mut app, &crate_placement(), true);
    let mut pot = placement(POT, POT_BASE, DVec3::new(1.0, 1.0, 0.0), Quat::IDENTITY);
    pot.placement.class = PlacementClass::Dynamic;
    residency(&mut app, &pot, true);
    // A placement with neither a def nor a breakable record registers nothing.
    residency(&mut app, &placement(PlacementId(82), "rock_01", DVec3::ZERO, Quat::IDENTITY), true);
    tick(&mut app, 1);
    let registry = app.world().resource::<Destructibles>();
    assert_eq!(registry.len(), 2);
    let crate_ = registry.get(CRATE).expect("the crate registers");
    assert_eq!(crate_.def.material, Some(material::WOOD));
    // No furniture: a slotless def; a container's class verb and `bash` (IN37c2).
    let verbs: Vec<_> = crate_.def.verbs.iter().map(|v| v.verb).collect();
    assert!(crate_.def.slots.is_empty(), "no furniture: a slotless def");
    assert_eq!(verbs, [sf_interaction::TagId::of("open"), sf_interaction::TagId::of("bash")]);
    assert_eq!(health(&app, CRATE), Some(15.0));
    assert_eq!(health(&app, POT), Some(2.0));
    let rules = app.world().resource::<DestructionRules>();
    assert_eq!(rules.factor(kind::BLADE, Some(material::WOOD)), 0.5);
    assert_eq!(rules.factor(kind::FIRE, Some(material::WOOD)), 1.5);
    assert_eq!(rules.factor(kind::FIRE, Some(material::CLAY)), 1.0, "absent row: 1");

    // Sitting off removes furniture, never a breakable.
    let sit = app.world().resource::<SitSwitch>().0;
    app.world_mut().resource_mut::<Tunables>().write(sit, false, SetBy::Console).expect("bool");
    app.update();
    tick(&mut app, 1);
    let messages = app.world().resource::<bevy_ecs::message::Messages<IndexChange>>();
    let removed = messages.get_cursor().read(messages).any(|c| matches!(c, IndexChange::Remove { reason: InvalidReason::SlotDisabled, .. }));
    assert!(!removed, "no breakable left the index");
    assert!(app.world().resource::<ResidentFurniture>().indexed(CRATE));
    assert_eq!(app.world().resource::<Destructibles>().len(), 2);

    // The switch off (Classic): a newly resident breakable gets no def.
    let off = app.world().resource::<Tunables>().id_of(&mw_interaction::tunables::BREAK).expect("registered");
    app.world_mut().resource_mut::<Tunables>().write(off, false, SetBy::Console).expect("bool");
    app.update();
    residency(&mut app, &crate_placement(), false);
    tick(&mut app, 1);
    residency(&mut app, &crate_placement(), true);
    tick(&mut app, 1);
    assert!(health(&app, CRATE).is_none(), "Classic: the crate does not register");
    assert_eq!(app.world().resource::<DestructionRules>(), &DestructionRules::default(), "Classic: no rows");
}

fn saved(app: &App, p: PlacementId) -> Option<Vec<u8>> {
    let overlay = app.world().resource::<WorldOverlay>();
    let overlay = overlay.0.read().unwrap_or_else(PoisonError::into_inner);
    overlay.state(p, DESTRUCT_STATE_OWNER).map(<[u8]>::to_vec)
}

#[test]
fn damage_is_saved_to_the_overlay_and_restored_on_reactivation() {
    let mut app = break_app();
    residency(&mut app, &crate_placement(), true);
    tick(&mut app, 1);
    hit(&mut app, CRATE, 6.0);
    tick(&mut app, 1);
    assert_eq!(health(&app, CRATE), Some(9.0));
    assert_eq!(saved(&app, CRATE), Some(DestructState { health: 9.0, stage: 0 }.rest_bytes().to_vec()));
    // The cell unloads and loads again: the shell starts from the saved state, not intact.
    residency(&mut app, &crate_placement(), false);
    tick(&mut app, 1);
    assert!(health(&app, CRATE).is_none());
    residency(&mut app, &crate_placement(), true);
    tick(&mut app, 1);
    assert_eq!(health(&app, CRATE), Some(9.0));
    // The breaking hit (a removing stage) writes no bytes: the last standing state stays.
    hit(&mut app, CRATE, 20.0);
    tick(&mut app, 1);
    assert!(app.world().resource::<Destructibles>().get(CRATE).is_some_and(|d| d.gone));
    assert_eq!(saved(&app, CRATE), Some(DestructState { health: 9.0, stage: 0 }.rest_bytes().to_vec()));
}

/// `IN15b`: a damaged breakable's saved stage is stamped `Broken` at the game clock's instant, and
/// the reset windows follow the `world.reset.*` tunables: an override shortens the wild window, so
/// the cell's next reconcile an hour later restores the crate intact (its state blob dropped).
#[test]
fn damage_is_stamped_at_the_game_clock_and_an_override_shortens_its_reset() {
    const HOUR: u64 = 3_600_000;
    let mut app = break_app();
    app.insert_resource(GameClock::new(GameInstant(5 * HOUR), 30.0));
    app.update();
    residency(&mut app, &crate_placement(), true);
    tick(&mut app, 1);
    hit(&mut app, CRATE, 6.0);
    tick(&mut app, 1);
    let delta = app.world().resource::<WorldOverlay>().0.read().unwrap().delta(CRATE);
    assert_eq!(delta, Some(Delta { class: ResetClass::Broken, born_ms: 5 * HOUR }));

    // Default: ten days in the wild, an hour later nothing resets.
    let reconcile = |app: &App, now_ms: u64| {
        let reset = app.world().resource::<OverlayReset>().for_cell(&ws(), cell());
        let mut overlay = app.world().resource::<WorldOverlay>().0.write().unwrap();
        overlay.reconcile(&ws(), Partition::Single, cell(), &[crate_placement()], now_ms, |_, d| reset.window(d))
    };
    assert!(reconcile(&app, 6 * HOUR).is_empty());
    assert_eq!(app.world().resource::<OverlayReset>().rules.window(ResetClass::Broken, PlaceKind::Wild), Some(240 * HOUR));

    let id = app.world().resource::<Tunables>().id_of(&sf_world::reset::BROKEN_WILD_H).expect("registered");
    app.world_mut().resource_mut::<Tunables>().write(id, 1.0, SetBy::Console).expect("a float");
    app.update();
    assert_eq!(app.world().resource::<OverlayReset>().rules.window(ResetClass::Broken, PlaceKind::Wild), Some(HOUR));
    assert_eq!(reconcile(&app, 6 * HOUR), vec![CRATE]);
    assert_eq!(saved(&app, CRATE), None, "back intact");

    // `IN15c1`: the per-cell cap follows its tunable too.
    assert_eq!(app.world().resource::<OverlayReset>().rules.cell_cap, 256);
    let cap = app.world().resource::<Tunables>().id_of(&sf_world::reset::CELL_CAP).expect("registered");
    app.world_mut().resource_mut::<Tunables>().write(cap, 16, SetBy::Console).expect("a count");
    app.update();
    assert_eq!(app.world().resource::<OverlayReset>().rules.cell_cap, 16);
}

#[test]
fn dev_key_breaks_the_focused_placement() {
    let mut app = break_app();
    app.init_resource::<ButtonInput<KeyCode>>().add_systems(Update, dev_break);
    residency(&mut app, &crate_placement(), true);
    app.world_mut().resource_mut::<Focus>().hit = Some(FocusHit { handle: Handle(CRATE.0), distance: 1.0 });
    tick(&mut app, 3);
    let focused = app.world().resource::<sf_interaction_bevy::PlayerFocus>().get(crate::input::PLAYER_USER).and_then(sf_interaction_bevy::FocusState::target);
    assert_eq!(focused, Some(CRATE));
    // No press: nothing.
    app.world_mut().run_schedule(Update);
    tick(&mut app, 1);
    assert_eq!(health(&app, CRATE), Some(15.0));
    app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(DEV_BREAK_KEY);
    app.world_mut().run_schedule(Update);
    tick(&mut app, 1);
    let crate_ = app.world().resource::<Destructibles>().get(CRATE).expect("still registered until released");
    assert_eq!(crate_.state, DestructState { health: 0.0, stage: 1 }, "one press runs every stage");
    assert!(crate_.gone);
}

/// A record file saved while the game runs: one more object breaks, and what stands of it is indexed again.
#[test]
fn a_saved_record_makes_a_standing_object_breakable() {
    let records = |more: &str| {
        let mut db = RecordDb::new();
        mw_records::register_kinds(&mut db).unwrap();
        mw_interaction::break_class::register_kinds(&mut db).unwrap();
        let src = db.add_source("test", &[]);
        db.define(src, id("quux"), MiscItem { id: "quux".into(), ..Default::default() }).unwrap();
        for text in [mw_base::GAME.text("records/breakables.ron").as_str(), more] {
            assert!(sf_records::apply_record_file(&mut db, src, text, sf_records::RecordFormat::Ron).unwrap().errors.is_empty());
        }
        db
    };
    let mut app = break_app();
    let _ = crate::breakable::insert_records(&mut app, &records("[]"));
    assert_eq!(crate::breakable::attach(app.world(), &id("quux"), None), None);
    assert!(crate::breakable::rebuild(app.world_mut(), &records("[]")).is_none(), "nothing changed");
    let more = records(r#"[define(kind: "mw.break.object", id: "quux", value: (class: "crate"))]"#);
    assert!(crate::breakable::rebuild(app.world_mut(), &more).is_some());
    let def = crate::breakable::attach(app.world(), &id("quux"), None).expect("it breaks now");
    assert_eq!(def.material, Some(class("crate").material));
}
