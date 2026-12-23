//! `IN14c2` headless test of the owner fill: the CELL refs' owners go into `ChangeOwners` at load, so
//! an owned door's toggle is a change owned by its NPC (the NPC's placement key), a faction crate's
//! break by the faction's tag, an unowned light's snuff by nobody, and a break released after its
//! placement left (its cell unloaded) still by its NPC. An owner NPC never placed (no faction) owns
//! nothing. The light change and the late release are written directly (their producers are
//! `tests_light` and the shell's break queue).

use std::collections::BTreeMap;
use std::sync::Arc;

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use glam::{DVec3, Quat, Vec3};
use mw_interaction::owner::{OwnerCounts, change_owner};
use mw_interaction::breakable::kind;
use mw_interaction::Breakable;
use sf_interaction::{CHANGE_DESTROYED, CHANGE_OPENED, CHANGE_SNUFFED, ChangeOwner, TagId, VERB_OPEN};
use sf_interaction_bevy::{
    ChangeOwners, Destroyed, InteractionTick, LightChanged, PropDamage, UseApproved, WorldChangeSystems, WorldChanged,
};
use sf_physics_bevy::KinematicPlacements;
use sf_records::{RecordDb, RecordId};
use sf_script_bevy::sf_script::Handle;
use sf_script_bevy::{Activated, PLAYER};
use sf_world::{IndexedPlacement, PlacementId};
use sf_world_bevy::{ActivateCx, PlacementSpawner, WorldOverlay};
use tes3::esp::{Cell, Npc, Reference};

use crate::door::DoorHook;
use crate::index::FurnitureHook;
use crate::owner::insert_records;
use crate::tests::{Nothing, app, cell, placement, tick};
use crate::tests_door::{door, residency as door_residency, ws};
use crate::BreakablesTable;

/// A class of the shipped records.
fn class(name: &str) -> Arc<mw_interaction::BreakClass> {
    let (classes, issues) = mw_interaction::BreakClasses::from_files(&[&mw_base::GAME.text("records/breakables.ron")]);
    assert!(issues.is_empty(), "{issues:?}");
    classes.get(name).cloned().expect("a shipped class")
}

const FILE: &str = "test";
const NPC: u32 = 1;
const DOOR: u32 = 2;
const CRATE: u32 = 3;
const LIGHT: u32 = 4;
const POT: u32 = 5;
const GHOST_CRATE: u32 = 6;
const CRATE_BASE: &str = "contain_crate_01";

fn p(refr_index: u32) -> PlacementId {
    mw_world::ids::placement_id(FILE, refr_index)
}

fn reference(refr_index: u32, base: &str, owner: &str, faction: &str) -> Reference {
    let named = |s: &str| (!s.is_empty()).then(|| s.to_owned());
    Reference {
        mast_index: 0,
        refr_index,
        id: base.into(),
        owner: named(owner),
        owner_faction: named(faction),
        ..Reference::default()
    }
}

/// One exterior cell: the clerk NPC placed, a door and a pot it owns (ids in other cases, `\0`
/// padded), a Hlaalu crate, an unowned candle, a crate owned by an NPC never placed.
fn records() -> RecordDb {
    let mut db = RecordDb::new();
    db.register::<Cell>("CELL").unwrap();
    db.register::<Npc>("NPC_").unwrap();
    let src = db.add_source(FILE, &[]);
    assert_eq!(src.0, 0, "the refs' source index");
    db.define(src, RecordId::new("hlaalu_clerk"), Npc { id: "hlaalu_clerk".into(), ..Npc::default() }).unwrap();
    let mut cell = Cell::default();
    for r in [
        reference(NPC, "Hlaalu_Clerk", "", ""),
        reference(DOOR, "in_door_01", "HLAALU_CLERK\0", ""),
        reference(CRATE, CRATE_BASE, "", "Hlaalu"),
        reference(LIGHT, "light_candle", "", ""),
        reference(POT, "misc_com_redware_pot_01", "hlaalu_clerk", ""),
        reference(GHOST_CRATE, CRATE_BASE, "ghost_npc", ""),
    ] {
        cell.references.insert((r.mast_index, r.refr_index), r);
    }
    db.define(src, RecordId::new("0, 0"), cell).unwrap();
    db
}

#[derive(Resource, Default)]
struct Seen(Vec<(PlacementId, TagId, Option<ChangeOwner>)>);

fn see(mut changes: MessageReader<WorldChanged>, mut seen: ResMut<Seen>) {
    seen.0.extend(changes.read().map(|c| (c.0.object, c.0.kind, c.0.owner)));
}

fn furniture_residency(app: &mut App, placement: &IndexedPlacement) {
    let hook = FurnitureHook(Arc::new(Nothing));
    let world = app.world_mut();
    let cell_entity = world.spawn_empty().id();
    let worldspace = ws();
    let cx = ActivateCx { worldspace: &worldspace, cell: cell(), cell_entity, discard: false };
    hook.activate(world, &cx, placement);
}

#[test]
fn owned_refs_own_their_changes_also_after_their_cell_unloaded() {
    let mut app = app();
    app.init_resource::<KinematicPlacements>().init_resource::<WorldOverlay>().init_resource::<Seen>();
    let table = BTreeMap::from([(RecordId::new(CRATE_BASE), Breakable { class: class("crate"), spills: true })]);
    app.insert_resource(BreakablesTable(Arc::new(table)));
    app.add_systems(FixedUpdate, see.after(WorldChangeSystems));

    let counts = insert_records(&mut app, &records());
    assert_eq!(counts, OwnerCounts { actor: 2, faction: 1, unplaced: 1, duplicate_npc_bases: 0 });
    let clerk = change_owner("hlaalu_clerk", "", |_| Some(p(NPC))).expect("an NPC owner");
    assert!(matches!(clerk, ChangeOwner::Actor(k) if k.0 == p(NPC).0), "the NPC's key is its placement");
    let hlaalu = ChangeOwner::Group(TagId::of("hlaalu"));
    let owners = app.world().resource::<ChangeOwners>();
    assert_eq!(owners.get(p(GHOST_CRATE)).owner, None, "an unplaced owner with no faction owns nothing");
    assert_eq!(owners.get(p(NPC)).owner, None);

    // The clerk's door, resident and opened by the player.
    let mut door = door();
    door.placement.id = p(DOOR);
    door_residency(&mut app, &DoorHook(Arc::new(Nothing)), &door, true);
    // The Hlaalu crate, resident.
    let mut crate_ = placement(p(CRATE), CRATE_BASE, DVec3::new(2.0, 0.0, 3.0), Quat::IDENTITY);
    crate_.placement.class = mw_world::source::CONTAINER;
    furniture_residency(&mut app, &crate_);
    tick(&mut app, 1);
    let activation = Activated { target: Handle(p(DOOR).0), actor: PLAYER, verb: Some(VERB_OPEN.0) };
    app.world_mut().write_message(UseApproved { activation, verb: Some(VERB_OPEN), slot: None });
    app.update();
    tick(&mut app, 1);

    // The crate broken, the candle snuffed, the pot's break released after it left R0.
    let point = Vec3::new(2.0, 0.5, 3.0);
    app.world_mut().write_message(PropDamage { placement: p(CRATE), amount: 1000.0, kind: kind::BLUNT, point, dir: Vec3::NEG_Y, culprit: None });
    let t = app.world().resource::<InteractionTick>().0;
    let snuff = sf_interaction::LightChanged { tick: t, placement: p(LIGHT), lit: false, at: Vec3::ONE, culprit: None };
    app.world_mut().write_message(LightChanged(snuff, None));
    app.world_mut().write_message(Destroyed(sf_interaction::Destroyed {
        tick: t,
        placement: p(POT),
        stage: 0,
        point,
        dir: Vec3::NEG_Y,
        seed: 1,
        culprit: None,
        overkill: 0.0,
        removes: true,
        kind: kind::BLUNT,
    }));
    tick(&mut app, 1);

    let mut seen = std::mem::take(&mut app.world_mut().resource_mut::<Seen>().0);
    seen.sort_by_key(|c| c.0);
    let mut want = vec![
        (p(DOOR), CHANGE_OPENED, Some(clerk)),
        (p(CRATE), CHANGE_DESTROYED, Some(hlaalu)),
        (p(LIGHT), CHANGE_SNUFFED, None),
        (p(POT), CHANGE_DESTROYED, Some(clerk)),
    ];
    want.sort_by_key(|c| c.0);
    assert_eq!(seen, want);
}
