//! Which meshes may cast ground shelter (surface weather; shelter audit 2026-11-17).
//!
//! The shelter maps (`sf_surface_bevy::shelter`) are captures of the *static* world: a top-down
//! depth map redrawn when the camera moved or casters streamed in, never per frame. The framework
//! keeps skinned meshes out, but a body is more than its skin: heads, hair, helmets, pauldrons,
//! weapons and shields are plain rigid meshes parented to the skeleton, and each one stamped a
//! sheltered (snow-free, sunken) spot where it stood on the frame of a redraw, left behind as the
//! character walked on. The standard is the one cached shadow maps and baked occlusion follow
//! (UE's static/movable split, RDR2's static-dynamic shadow split): a capture that is not redrawn
//! per frame holds static geometry only.
//!
//! The rain's map (`sf_precip_bevy::NoPrecipOcclusion`) is such a capture too: drops and the splashes born from it would
//! stand on somebody who has walked on. So every mesh under an animated body (an entity with an [`Animator`]: player, NPCs,
//! creatures) is kept out of both, whichever appears first, the mesh or the animator. What physics moves (a placed item, a
//! piece of a broken thing) is kept out of the rain's map only: under a thing that lies still no snow falls.
//!
//! Left in both, and there until the next redraw: a door or a lid that swings, an arrow in flight.
//!
//! [`Animator`]: sf_anim_bevy::Animator

use bevy::prelude::*;
use sf_surface_bevy::NoSurfaceShelter;
use sf_surface_bevy::SurfaceSystems;
use sf_weather_bevy::sf_precip_bevy::NoPrecipOcclusion;

/// The rain's map is redrawn in `PreUpdate`, the shelter maps in [`SurfaceSystems`]: new meshes are marked before either.
pub(crate) fn plugin(app: &mut App) {
    keep_out::<NoSurfaceShelter, sf_anim_bevy::Animator>(app);
    keep_out::<NoPrecipOcclusion, sf_anim_bevy::Animator>(app);
    keep_out::<NoPrecipOcclusion, sf_physics_bevy::ItemPivot>(app);
    keep_out::<NoPrecipOcclusion, sf_interaction_bevy::DebrisPiece>(app);
}

/// Every mesh on or under an `R` gets the marker `M`.
fn keep_out<M: Component + Default, R: Component>(app: &mut App) {
    app.add_systems(PostUpdate, mark_under::<M, R>.before(SurfaceSystems));
}

/// Marks a new mesh on or under an `R`, and every mesh on or below a new `R`. It looks at `M` alone: a mesh that has another
/// map's marker still gets this one.
#[allow(clippy::type_complexity)]
fn mark_under<M: Component + Default, R: Component>(
    mut commands: Commands,
    new_meshes: Query<Entity, (Added<Mesh3d>, Without<M>)>,
    new_roots: Query<Entity, Added<R>>,
    roots: Query<(), With<R>>,
    parents: Query<&ChildOf>,
    children: Query<&Children>,
    meshes: Query<(), (With<Mesh3d>, Without<M>)>,
) {
    for mesh in &new_meshes {
        if roots.contains(mesh) || parents.iter_ancestors(mesh).any(|a| roots.contains(a)) {
            commands.entity(mesh).try_insert(M::default());
        }
    }
    for root in &new_roots {
        for e in std::iter::once(root).chain(children.iter_descendants(root)) {
            if meshes.contains(e) {
                commands.entity(e).try_insert(M::default());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Component)]
    struct Body;
    #[derive(Component)]
    struct Loose;

    /// As [`plugin`] has it, with roots that need no body and no physics.
    fn app() -> App {
        let mut app = App::new();
        keep_out::<NoSurfaceShelter, Body>(&mut app);
        keep_out::<NoPrecipOcclusion, Body>(&mut app);
        keep_out::<NoPrecipOcclusion, Loose>(&mut app);
        app
    }

    /// Out of the shelter maps, out of the rain's map.
    fn out(app: &App, e: Entity) -> (bool, bool) {
        (app.world().get::<NoSurfaceShelter>(e).is_some(), app.world().get::<NoPrecipOcclusion>(e).is_some())
    }

    fn mesh() -> Mesh3d {
        Mesh3d(Handle::default())
    }

    #[test]
    fn rigid_parts_of_a_body_never_cast_shelter_statics_still_do() {
        let mut app = app();
        let w = app.world_mut();
        // A body whose parts exist before the frame runs: a joint, a held prop under it, and the
        // body's own mesh.
        let body = w.spawn((Body, mesh())).id();
        let joint = w.spawn(ChildOf(body)).id();
        let prop = w.spawn((mesh(), ChildOf(joint))).id();
        // A static (a roof) and a mesh under a plain parent (a cell root).
        let roof = w.spawn(mesh()).id();
        let cell = w.spawn_empty().id();
        let tree = w.spawn((mesh(), ChildOf(cell))).id();
        app.update();
        let tagged = |app: &App, e: Entity| {
            let (shelter, rain) = out(app, e);
            assert_eq!(shelter, rain, "a body is out of both or of none");
            shelter
        };
        assert!(tagged(&app, body) && tagged(&app, prop), "the body and its held prop are out");
        assert!(!tagged(&app, roof) && !tagged(&app, tree), "statics still cast");

        // A helmet equipped later: a new mesh under the old body.
        let helmet = app.world_mut().spawn((mesh(), ChildOf(joint))).id();
        // A scene spawned first and animated later: the meshes come before the root's marker.
        let late = app.world_mut().spawn_empty().id();
        let late_part = app.world_mut().spawn((mesh(), ChildOf(late))).id();
        app.update();
        assert!(tagged(&app, helmet), "a part added to a live body is out");
        assert!(!tagged(&app, late_part), "not animated yet: still a caster");
        app.world_mut().entity_mut(late).insert(Body);
        app.update();
        assert!(tagged(&app, late_part), "meshes under a root that becomes animated are out");
        assert!(!tagged(&app, roof) && !tagged(&app, tree));
    }

    #[test]
    fn a_mesh_with_one_marker_still_gets_the_other() {
        let mut app = app();
        let w = app.world_mut();
        let body = w.spawn(Body).id();
        let no_shelter = w.spawn((mesh(), NoSurfaceShelter, ChildOf(body))).id();
        let no_rain = w.spawn((mesh(), NoPrecipOcclusion, ChildOf(body))).id();
        let later = w.spawn((mesh(), NoSurfaceShelter)).id();
        app.update();
        assert_eq!((out(&app, no_shelter), out(&app, no_rain)), ((true, true), (true, true)));
        assert_eq!(out(&app, later), (true, false), "no body yet");
        app.world_mut().entity_mut(later).insert(Body);
        app.update();
        assert_eq!(out(&app, later), (true, true));
    }

    #[test]
    fn a_loose_thing_is_out_of_the_rains_map_only() {
        let mut app = app();
        let pivot = app.world_mut().spawn(Loose).id();
        let part = app.world_mut().spawn((mesh(), ChildOf(pivot))).id();
        app.update();
        assert_eq!(out(&app, part), (false, true));
    }
}
