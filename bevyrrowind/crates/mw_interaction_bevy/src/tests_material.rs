//! `IN41a2` headless tests of the materials wiring: the eight defs in the shell, their noise kinds
//! after the built-in three, a furniture def tagged from its base id (and a fire candidate once
//! resident), a breakable keeping its class material, a tunable change rewriting its def.

#![allow(clippy::float_cmp)] // exact by construction: tunable defaults and the values written

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use bevy_app::App;
use glam::{DVec3, Quat};
use mw_interaction::material::{Material, WOOD};
use mw_interaction::tunables::MATERIAL_WOOD_IGNITE;
use mw_interaction::Breakable;
use sf_ai::NoiseKindId;
use sf_interaction::InteractableDef;
use sf_interaction_bevy::{Destructibles, FireCandidates, InteractionDefs, InteractionMaterials};
use sf_records::RecordId;
use sf_tunables_bevy::{SetBy, Tunables};
use sf_world::{PlacementClass, PlacementId};
use sf_world_bevy::{ActivateCx, PlacementSpawner, WorldOverlay};

use crate::index::FurnitureHook;
use crate::noise::KIND_BASE;
use crate::tests::{Nothing, app, cell, placement, tick};
use crate::tests_door::ws;
use crate::{BreakablesTable, FurnitureDefs, InteractionNoiseKinds, material};

/// A class of the shipped records.
fn class(name: &str) -> Arc<mw_interaction::BreakClass> {
    let (classes, issues) = mw_interaction::BreakClasses::from_files(&[&mw_base::GAME.text("records/breakables.ron")]);
    assert!(issues.is_empty(), "{issues:?}");
    classes.get(name).cloned().expect("a shipped class")
}

const CHAIR: PlacementId = PlacementId(7);
const POT: PlacementId = PlacementId(90);
const POT_BASE: &str = "misc_com_redware_pot_01";

/// The test app with a breakable pot that also has a (material-less) furniture def, then the
/// materials added and one frame run.
fn material_app() -> App {
    let mut app = app();
    app.init_resource::<WorldOverlay>();
    let pot = RecordId::new(POT_BASE);
    let table = BTreeMap::from([(pot.clone(), Breakable { class: class("pottery"), spills: false })]);
    app.insert_resource(BreakablesTable(Arc::new(table)));
    let mut pot_def = InteractableDef::clone(&app.world().resource::<FurnitureDefs>().0[&RecordId::new("furn_chair_01")]);
    pot_def.id = pot.clone();
    app.world_mut().resource_mut::<FurnitureDefs>().0.insert(pot, Arc::new(pot_def));
    material::add(&mut app);
    app.update();
    app
}

fn enter(app: &mut App, p: &sf_world::IndexedPlacement) {
    let hook = FurnitureHook(Arc::new(Nothing));
    let world = app.world_mut();
    let cell_entity = world.spawn_empty().id();
    let worldspace = ws();
    let cx = ActivateCx { worldspace: &worldspace, cell: cell(), cell_entity, discard: false };
    hook.activate(world, &cx, p);
}

#[test]
fn the_eight_material_defs_reach_the_shell_with_their_noise_kinds_after_the_built_in_three() {
    let app = material_app();
    let materials = app.world().resource::<InteractionMaterials>();
    let kinds = app.world().resource::<InteractionNoiseKinds>();
    let mut ids = BTreeSet::new();
    for (i, m) in Material::ALL.into_iter().enumerate() {
        let def = materials.get(m.tag()).unwrap_or_else(|| panic!("{} in the shell", m.name()));
        assert_eq!(def.noise, m.noise());
        assert_eq!(def.flammable.is_some(), m.flammable(), "{}", m.name());
        let id = kinds.id(def.noise);
        assert_eq!(id, NoiseKindId(KIND_BASE + 3 + u16::try_from(i).expect("8 materials")), "{}", m.name());
        ids.insert(id);
    }
    assert_eq!(ids.len(), 8, "8 distinct kinds");
}

#[test]
fn a_chair_def_is_wood_and_burns_once_resident_and_a_breakable_keeps_its_class_material() {
    let mut app = material_app();
    let defs = app.world().resource::<FurnitureDefs>();
    assert_eq!(defs.get(&RecordId::new("furn_chair_01")).and_then(|d| d.material), Some(WOOD));
    // Untouched before activation: the pot's id says wood, its breakable class says clay.
    assert_eq!(defs.get(&RecordId::new(POT_BASE)).and_then(|d| d.material), Some(WOOD));

    enter(&mut app, &placement(CHAIR, "furn_chair_01", DVec3::ZERO, Quat::IDENTITY));
    let mut pot = placement(POT, POT_BASE, DVec3::new(1.0, 1.0, 0.0), Quat::IDENTITY);
    pot.placement.class = PlacementClass::Dynamic;
    enter(&mut app, &pot);
    tick(&mut app, 1);

    let candidates = app.world().resource::<FireCandidates>();
    assert_eq!(candidates.get(CHAIR).map(|c| c.material), Some(WOOD), "a wooden chair is fuel");
    assert!(candidates.get(POT).is_none(), "a clay pot is not");
    let clay = class("pottery").material;
    assert_eq!(app.world().resource::<InteractionDefs>().get(POT).and_then(|d| d.material), Some(clay));
    assert_eq!(app.world().resource::<Destructibles>().get(POT).map(|d| d.def.material), Some(Some(clay)));
}

#[test]
fn a_material_tunable_change_rewrites_its_def_only() {
    let mut app = material_app();
    let before = app.world().resource::<InteractionMaterials>().clone();
    let id = app.world().resource::<Tunables>().id_of(&MATERIAL_WOOD_IGNITE).expect("registered");
    app.world_mut().resource_mut::<Tunables>().write(id, 5.0, SetBy::Console).expect("a float");
    app.update();
    let after = app.world().resource::<InteractionMaterials>();
    let wood = after.get(WOOD).and_then(|d| d.flammable).expect("wood burns");
    assert_eq!(wood.ignite_heat, 5.0);
    assert_eq!(wood.fuel_s, before.get(WOOD).and_then(|d| d.flammable).expect("wood burns").fuel_s, "fuel kept");
    for m in Material::ALL.into_iter().filter(|m| *m != Material::Wood) {
        assert_eq!(after.get(m.tag()), before.get(m.tag()), "{} unchanged", m.name());
    }
}
