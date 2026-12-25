//! Scripts put the player and people elsewhere, on made-up cells.

use std::sync::Arc;

use bevy_ecs::message::Messages;
use mw_rpg::NoSheets;
use tes3::esp::{CellData, CellFlags, Npc, Reference};

use super::super::id;
use super::*;

const HUT: &str = "Reed Hut";

fn game() -> (Rpg, sf_rpg::ActorKey) {
    let mut db = RecordDb::new();
    mw_records::register_kinds(&mut db).unwrap();
    let src = db.add_source("reeds.esm", &[]);
    db.define(src, id("potter"), Npc { id: "potter".into(), name: "Potter".into(), ..Npc::default() }).unwrap();
    let mut hut = Cell { name: HUT.into(), ..Cell::default() };
    hut.data = CellData { flags: CellFlags::IS_INTERIOR, ..CellData::default() };
    hut.references.insert((0, 1), Reference { id: "potter".into(), refr_index: 1, scale: Some(1.5), ..Reference::default() });
    let shore = Cell { name: "Shore".into(), ..Cell::default() };
    for cell in [hut, shore] {
        db.define(src, mw_records::keys::cell(&cell), cell).unwrap();
    }
    let mut rpg = Rpg::new(Arc::new(db)).unwrap();
    let mut app = App::new();
    super::super::global_scripts::add(&mut app, &mut rpg);
    (rpg, sf_rpg::ActorKey(placement_id("reeds.esm", 1).0))
}

fn run(rpg: &mut Rpg, line: &str) {
    rpg.run_console(line, None, &NoSheets).unwrap_or_else(|e| panic!("{line}: {e}"));
}

#[test]
fn a_person_never_loaded_goes_where_the_script_says() {
    let (mut rpg, potter) = game();
    run(&mut rpg, "\"potter\"->Position 64 0 0 0");
    run(&mut rpg, "\"potter\"->PositionCell 0 128 0 5400 \"shore\"");
    run(&mut rpg, "\"potter\"->PositionCell 0 0 0 0 \"no such place\"");
    let spaces: Vec<_> = rpg.placed.iter().map(|(ws, p)| (ws.clone(), p.id.0)).collect();
    assert_eq!(spaces, [(interior(HUT), potter.0), (exterior(), potter.0)], "within their space, then by name; nowhere else");
    let (_, last) = &rpg.placed[1];
    assert!(last.transform.pos.to_f64().distance(bevy_math::DVec3::new(0.0, 0.0, -1.8288)) < 1e-4);
    assert!((last.transform.scale.x - 1.5).abs() < 1e-6, "their size stays");
}

#[test]
fn the_player_goes_by_the_door_fade_once() {
    let (mut rpg, _) = game();
    run(&mut rpg, "Player->PositionCell 0 0 64 90 \"reed hut\"");
    let mut app = App::new();
    add(&mut app);
    app.insert_resource(rpg);
    let traveler = app.world_mut().spawn(DoorUser).id();
    app.update();
    // The script says it again before the fade took it up.
    run(&mut app.world_mut().resource_mut::<Rpg>(), "Player->PositionCell 0 0 64 90 \"reed hut\"");
    app.update();
    let sent: Vec<StartTravel> = app.world_mut().resource_mut::<Messages<StartTravel>>().drain().collect();
    let [one] = sent.as_slice() else { panic!("{} travels", sent.len()) };
    assert_eq!((one.traveler, &one.to.worldspace, one.reload, one.party), (traveler, &interior(HUT), false, false));
    assert!((one.rotation * Vec3::NEG_Z).distance(Vec3::X) < 1e-5, "90 degrees is east");

    // An unknown cell means the exterior for the player.
    run(&mut app.world_mut().resource_mut::<Rpg>(), "Player->PositionCell 0 0 64 0 \"no such place\"");
    app.update();
    let sent: Vec<StartTravel> = app.world_mut().resource_mut::<Messages<StartTravel>>().drain().collect();
    assert_eq!(sent.iter().map(|t| t.to.worldspace.clone()).collect::<Vec<_>>(), [exterior()]);
}
