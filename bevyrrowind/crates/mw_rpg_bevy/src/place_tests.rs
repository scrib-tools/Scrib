//! The player's cell headless (`place.rs`): a door into a no-sleep interior leaves Wait only (a bed still offers
//! sleep, as `OpenMW`'s `WaitDialog::setPtr`), the way back out offers Rest again, crossing exterior squares
//! changes the cell, and over the real install the flagged interiors reach the rest rule and the dialogue's name.

use std::sync::Arc;

use bevy_app::App;
use bevy_ecs::prelude::*;
use bevy_transform::components::GlobalTransform;
use mw_game_core::player::PlayerBody;
use sf_action_bevy::ActionBody;
use sf_controller::{GroundHit, Locomotion, MoverParams, SurfaceId};
use sf_coords::WorldPos;
use sf_records::{RecordDb, RecordId};
use sf_sky_bevy::GameClock;
use sf_ui::UiRegistry;
use sf_ui_bevy::{ScreenStackRes, UiRegistryRes};
use sf_ui_screens::{RestScreen, RestScreenEvent};
use sf_world::{Location, WorldspaceId};
use sf_world_bevy::PlayerPlace;
use tes3::esp::{Cell, CellData, CellFlags};

use crate::dialogue::Rpg;
use crate::inventory::ItemRecords;
use crate::place::PlayerCell;
use crate::rest::{REST, RestOpen, RestPlace};

fn synthetic() -> RecordDb {
    let mut db = RecordDb::new();
    mw_records::register_kinds(&mut db).expect("kinds");
    let src = db.add_source("test", &[]);
    let hall = Cell {
        name: "Zz Guild Hall".into(),
        data: CellData { flags: CellFlags::IS_INTERIOR | CellFlags::RESTING_IS_ILLEGAL, grid: (0, 0) },
        ..Cell::default()
    };
    db.define(src, RecordId::new("Zz Guild Hall"), hall).expect("hall");
    for (grid, name) in [((0, 0), "Zz Town"), ((1, 0), "Zz Farms")] {
        let cell = Cell { name: name.into(), data: CellData { flags: CellFlags::empty(), grid }, ..Cell::default() };
        db.define(src, mw_records::keys::exterior(grid), cell).expect("square");
    }
    db
}

fn app(db: Arc<RecordDb>) -> App {
    let mut app = App::new();
    app.insert_resource(UiRegistryRes(UiRegistry::default()))
        .init_resource::<ScreenStackRes>()
        .init_resource::<sf_ai_bevy::AiHostilities>()
        .insert_resource(GameClock::default())
        .insert_resource(ItemRecords(db))
        .add_message::<RestScreenEvent>();
    crate::rest::add(&mut app);
    crate::place::add(&mut app);
    app.finish();
    let mut loco = Locomotion::new(WorldPos::ORIGIN, 0.0);
    loco.grounded = Some(GroundHit::new(WorldPos::ORIGIN, bevy_math::Vec3::Y, 0.0, SurfaceId(0)));
    app.world_mut().spawn((PlayerBody, ActionBody::new(loco, MoverParams::default(), WorldPos::ORIGIN), GlobalTransform::default()));
    app
}

/// The framework's place moves (what `sf_world_bevy::place` writes), one frame runs.
fn stand(app: &mut App, worldspace: &str, mw_units: [f32; 2]) {
    let pos = mw_world::convert::world_pos([mw_units[0], mw_units[1], 0.0]);
    app.world_mut().resource_mut::<PlayerPlace>().location = Some(Location::new(WorldspaceId::new(worldspace), pos));
    app.update();
}

/// Asks for the screen; whether it offers sleep. Closes it again.
fn offers_sleep(app: &mut App, bed: bool) -> bool {
    app.world_mut().write_message(RestOpen { bed });
    app.update();
    let mut q = app.world_mut().query_filtered::<(Entity, &RestScreen), ()>();
    let (e, s) = q.iter(app.world()).next().map(|(e, s)| (e, s.clone())).expect("the screen opens");
    assert!(!s.model.refused);
    app.world_mut().despawn(e);
    app.world_mut().resource_mut::<ScreenStackRes>().0.close(REST);
    s.model.can_sleep
}

fn cell_name(app: &App) -> Option<String> {
    app.world().resource::<PlayerCell>().0.as_ref().map(|c| c.name.clone())
}

#[test]
fn a_door_into_a_no_sleep_interior_leaves_wait_only_and_a_bed_still_sleeps() {
    let mut a = app(Arc::new(synthetic()));
    stand(&mut a, mw_world::ids::EXTERIOR, [100.0, 100.0]);
    assert_eq!(cell_name(&a).as_deref(), Some("Zz Town"));
    assert!(offers_sleep(&mut a, false), "outside: Rest");
    stand(&mut a, "zz guild hall", [0.0, 0.0]);
    assert_eq!(cell_name(&a).as_deref(), Some("Zz Guild Hall"));
    assert_eq!(*a.world().resource::<RestPlace>(), RestPlace { sleep_allowed: false });
    assert!(!offers_sleep(&mut a, false), "sleeping is illegal here: Wait only");
    assert!(offers_sleep(&mut a, true), "a bed offers sleep anyway (OpenMW WaitDialog::setPtr)");
    stand(&mut a, mw_world::ids::EXTERIOR, [100.0, 100.0]);
    assert!(offers_sleep(&mut a, false), "back outside: Rest again");
}

#[test]
fn crossing_an_exterior_square_changes_the_cell() {
    let mut a = app(Arc::new(synthetic()));
    stand(&mut a, mw_world::ids::EXTERIOR, [8000.0, 100.0]);
    assert_eq!(cell_name(&a).as_deref(), Some("Zz Town"));
    stand(&mut a, mw_world::ids::EXTERIOR, [8300.0, 100.0]);
    let here = a.world().resource::<PlayerCell>().0.clone().expect("a cell");
    assert_eq!((here.name.as_str(), here.grid), ("Zz Farms", Some((1, 0))));
    // A test level's worldspace is no Morrowind cell: no cell, sleep allowed.
    stand(&mut a, "level:zz", [0.0, 0.0]);
    assert_eq!(cell_name(&a), None);
    assert_eq!(*a.world().resource::<RestPlace>(), RestPlace { sleep_allowed: true });
}

/// Reach over the real install: interiors carry the flag, standing in one forbids sleep, and the dialogue's
/// player cell (its `Cell` condition) is that cell's name.
#[test]
fn real_no_sleep_interiors_reach_the_rest_rule_and_the_dialogue() {
    let Some(v) = mw_testkit::vanilla() else { return };
    let mut flagged: Vec<&str> = v
        .db
        .iter::<Cell>()
        .filter(|(_, c)| c.is_interior() && c.data.flags.contains(CellFlags::RESTING_IS_ILLEGAL))
        .map(|(_, c)| c.name.as_str())
        .collect();
    flagged.sort_unstable();
    let total = v.db.iter::<Cell>().filter(|(_, c)| c.is_interior()).count();
    eprintln!("no-sleep interiors: {} of {total}; first: {:?}", flagged.len(), &flagged[..flagged.len().min(12)]);
    let hall = "Balmora, Guild of Mages";
    assert!(flagged.iter().any(|n| n.eq_ignore_ascii_case(hall)), "{hall} forbids sleep in the install");
    let mut a = app(Arc::clone(&v.db));
    a.insert_resource(Rpg::new(Arc::clone(&v.db)).expect("the dialogue loads"));
    stand(&mut a, hall, [0.0, 0.0]);
    assert!(!offers_sleep(&mut a, false), "Wait only in {hall}");
    assert_eq!(a.world().resource::<Rpg>().player_cell(), hall);
}
