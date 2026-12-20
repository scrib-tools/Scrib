//! The player's place ([`PlayerPlace`]): the one answer, in the running game, to "which worldspace is the player in,
//! where, and in which streaming cell". Game rules that depend on the place (a game's cell flags: where sleeping is
//! allowed, a dialogue's cell condition, a light rule) read it and map it to their own records; the framework knows
//! no cell format.
//!
//! - **Worldspace**: [`ActiveWorldspace`] (the one that simulates; a door's travel switches it at the cut).
//! - **Position**: the entity marked [`PlayerPlaceSource`] (the game puts it on the player's body), else the
//!   gameplay [`StreamingAnchor`] (R0, which every streaming game has; a free camera drags it). Read as
//!   `big_space` `(CellCoord, Transform)`, so absolute ([`from_grid`]).
//! - **Cell**: the worldspace's [`Partition`] cell of that position (its record in [`WorldspaceRecords`]; the
//!   default 128 m grid when it has none). A single-cell interior is cell zero.
//!
//! Written in `Update` after the streaming transition (a door's arrival is seen the frame it lands), only when it
//! changed (`set_if_neq`): `resource_changed::<PlayerPlace>` is a valid run condition for followers. `None` until
//! a worldspace is active and a source exists.

use bevy_ecs::prelude::*;
use bevy_math::IVec3;
use bevy_transform::components::Transform;
use big_space::prelude::CellCoord;
use sf_world::{AnchorRole, Location, Partition};

use crate::coords::from_grid;
use crate::stream::{ActiveWorldspace, StreamingAnchor, WorldspaceRecords};

/// Marks the entity whose position is the player's place (the player's body). A `big_space` child of a
/// worldspace root, like every placed entity.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct PlayerPlaceSource;

/// Where the player is (module docs).
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct PlayerPlace {
    /// The worldspace and absolute position; `None` before a worldspace is active or with no source.
    pub location: Option<Location>,
    /// The streaming cell of `location` in its worldspace's partition.
    pub cell: Option<IVec3>,
}

/// Follows the source into [`PlayerPlace`] (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn track_player_place(
    active: Res<ActiveWorldspace>,
    records: Option<Res<WorldspaceRecords>>,
    sources: Query<(&CellCoord, &Transform), With<PlayerPlaceSource>>,
    anchors: Query<(&CellCoord, &Transform, &StreamingAnchor), Without<PlayerPlaceSource>>,
    mut place: ResMut<PlayerPlace>,
) {
    let at = sources.iter().next().or_else(|| anchors.iter().find(|(_, _, a)| a.role == AnchorRole::Gameplay).map(|(c, t, _)| (c, t)));
    let now = match (active.0.as_ref(), at) {
        (Some(ws), Some((cell, transform))) => {
            let pos = from_grid(cell, transform);
            let partition = records.as_ref().and_then(|r| r.0.get(ws)).map_or(Partition::STREAMING, |w| w.partition);
            PlayerPlace { location: Some(Location::new(ws.clone(), pos)), cell: Some(partition.cell_of(pos)) }
        }
        _ => PlayerPlace::default(),
    };
    place.set_if_neq(now);
}

#[cfg(test)]
mod tests {
    use bevy_app::{App, Update};
    use bevy_math::{DVec3, IVec3};
    use sf_coords::WorldPos;
    use sf_world::{Partition, Worldspace, WorldspaceId};

    use super::*;
    use crate::coords::to_grid;

    fn app() -> App {
        let mut app = App::new();
        let mut room = Worldspace::new("Zz Room");
        room.partition = Partition::Single;
        let records = [(WorldspaceId::new("zz-outside"), Worldspace::new("Zz Outside")), (WorldspaceId::new("zz-room"), room)];
        app.insert_resource(ActiveWorldspace(Some(WorldspaceId::new("zz-outside"))))
            .insert_resource(WorldspaceRecords(records.into_iter().collect()))
            .init_resource::<PlayerPlace>()
            .add_systems(Update, track_player_place);
        app
    }

    fn put(app: &mut App, e: Entity, pos: DVec3) {
        let (cell, transform) = to_grid(WorldPos::from_f64(pos));
        app.world_mut().entity_mut(e).insert((cell, transform));
    }

    /// The default partition's cell of `pos` (the coordinate grid's alignment, not the origin's).
    fn streaming_cell(pos: DVec3) -> IVec3 {
        Partition::STREAMING.cell_of(WorldPos::from_f64(pos))
    }

    fn place(app: &App) -> (Option<String>, Option<IVec3>) {
        let p = app.world().resource::<PlayerPlace>();
        (p.location.as_ref().map(|l| l.worldspace.as_str().to_owned()), p.cell)
    }

    #[test]
    fn the_place_follows_the_body_across_cells_and_through_a_door() {
        let mut app = app();
        // The gameplay anchor stands elsewhere: the marked body wins.
        let (c, t) = to_grid(WorldPos::from_f64(DVec3::new(-500.0, 0.0, 0.0)));
        app.world_mut().spawn((c, t, StreamingAnchor::gameplay()));
        let body = app.world_mut().spawn(PlayerPlaceSource).id();
        put(&mut app, body, DVec3::new(10.0, 1.0, 10.0));
        app.update();
        let first = streaming_cell(DVec3::new(10.0, 1.0, 10.0));
        assert_eq!(place(&app), (Some("zz-outside".into()), Some(first)));
        // 128 m east: the next cell along x.
        put(&mut app, body, DVec3::new(138.0, 1.0, 10.0));
        app.update();
        assert_eq!(place(&app).1, Some(first + IVec3::X));
        // A door: the active worldspace switches and the body lands inside (one cell).
        app.world_mut().resource_mut::<ActiveWorldspace>().0 = Some(WorldspaceId::new("zz-room"));
        put(&mut app, body, DVec3::new(4000.0, 20.0, -4000.0));
        app.update();
        assert_eq!(place(&app), (Some("zz-room".into()), Some(IVec3::ZERO)));
    }

    #[test]
    fn without_a_body_the_gameplay_anchor_is_the_place_and_nothing_without_a_worldspace() {
        let mut app = app();
        let (c, t) = to_grid(WorldPos::from_f64(DVec3::new(-500.0, 0.0, 0.0)));
        app.world_mut().spawn((c, t, StreamingAnchor::visual()));
        app.update();
        assert_eq!(place(&app), (None, None), "a visual anchor is no place");
        app.world_mut().spawn((c, t, StreamingAnchor::gameplay()));
        app.update();
        assert_eq!(place(&app), (Some("zz-outside".into()), Some(streaming_cell(DVec3::new(-500.0, 0.0, 0.0)))));
        app.world_mut().resource_mut::<ActiveWorldspace>().0 = None;
        app.update();
        assert_eq!(place(&app), (None, None));
    }
}
