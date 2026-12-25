//! BG-337: the cell a speaker's `Cell` conditions test is the Morrowind square they stand on, not the streaming cell they
//! were loaded with (another size, another axis).

use std::sync::Arc;

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use sf_character_bevy::CharacterState;
use sf_coords::WorldPos;
use sf_records::RecordDb;
use sf_world::{Partition, WorldspaceId};
use sf_world_bevy::coords::to_grid;
use sf_world_bevy::{StreamCell, WorldspaceRoot};
use tes3::esp::{Cell, CellData, CellFlags, Npc};

use super::{Character, Rpg, id, key, track_actors};

/// Where `clerk` thinks they are, loaded at `pos` of `worldspace`.
fn place(worldspace: &str, pos: WorldPos) -> String {
    let mut db = RecordDb::new();
    mw_records::register_kinds(&mut db).unwrap();
    let src = db.add_source("test", &[]);
    db.define(src, id("clerk"), Npc { id: "clerk".into(), name: "Clerk".into(), ..Npc::default() }).unwrap();
    for (grid, name) in [((3, -5), "Zz Town"), ((0, 0), "Zz Farms")] {
        let cell = Cell { name: name.into(), data: CellData { flags: CellFlags::empty(), grid }, ..Cell::default() };
        db.define(src, mw_records::keys::exterior(grid), cell).unwrap();
    }
    let mut app = App::new();
    app.insert_resource(Rpg::new(Arc::new(db)).unwrap()).add_systems(Update, track_actors);
    let ws = WorldspaceId::new(worldspace);
    let root = app.world_mut().spawn(WorldspaceRoot { id: ws.clone(), layer: 1 }).id();
    let (cell, transform) = to_grid(pos);
    let loaded = StreamCell { worldspace: ws, cell: Partition::STREAMING.cell_of(pos) };
    let holder = app.world_mut().spawn((loaded, cell, transform, ChildOf(root))).id();
    let character = Character::Record { kind: mw_actors::NPC_KIND.into(), id: id("clerk"), state: CharacterState::default() };
    let clerk = app.world_mut().spawn((character, bevy_transform::components::Transform::IDENTITY, ChildOf(holder))).id();
    app.update();
    app.world().resource::<Rpg>().content.actors[&key(clerk, None)].facts.cell.clone()
}

#[test]
fn a_speaker_outside_is_in_the_square_they_stand_on() {
    let on = |x: f32, y: f32| mw_world::convert::world_pos([x, y, 300.0]);
    assert_eq!(place(mw_world::ids::EXTERIOR, on(3.5 * 8192.0, -4.5 * 8192.0)), "Zz Town");
    assert_eq!(place(mw_world::ids::EXTERIOR, on(3.5 * 8192.0, -7.5 * 8192.0)), "", "the wilderness has no name");
    assert_eq!(place("zz guild hall", on(10.0, 10.0)), "zz guild hall", "inside: the room's own");
}
