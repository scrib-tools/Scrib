//! Placed items for the lamp shadows (local-shadows §3.1): an item rests where it was placed (its
//! body goes in asleep), so its pivot is world geometry, the lamps' static layer. It turns movable
//! while its body is awake or carried and static again when the body sleeps: the physics' own
//! sleep state, never a timer (UE virtual shadow maps: a resting primitive keeps its cached pages,
//! a moving one is redrawn). Without this every placed item was a dynamic caster: the Census
//! office's 124 items wanted a Live Atlas tile on nearly every lamp face (SH-46 FAIL 2026-11-30).

use std::collections::HashSet;

use bevy::prelude::*;
use sf_physics_bevy::sf_physics::{BodyId, PhysicsEvent};
use sf_physics_bevy::{HeldPoses, ItemPivot, Physics, PhysicsEvents, PhysicsStreaming, PhysicsSystems};
use sf_sky_bevy::lamp_cache::LampShadowMobility;

pub(crate) fn plugin(app: &mut App) {
    app.add_observer(pivot_rests).add_systems(FixedUpdate, follow_sleep.after(PhysicsSystems::Step));
}

/// A new item pivot rests: its body goes in asleep (`ItemBody`), or held until grabbed.
fn pivot_rests(add: On<Add<ItemPivot>>, mut commands: Commands) {
    commands.entity(add.entity).try_insert(LampShadowMobility::Static);
}

/// The mark of an item whose body woke, slept or is carried this step.
#[allow(clippy::needless_pass_by_value)]
fn follow_sleep(
    physics: Option<Res<Physics>>,
    events: Option<Res<PhysicsEvents>>,
    held: Option<Res<HeldPoses>>,
    streaming: Option<Res<PhysicsStreaming>>,
    mut pivots: Query<(&ItemPivot, &mut LampShadowMobility)>,
    mut was_held: Local<HashSet<BodyId>>,
) {
    let (Some(physics), Some(streaming)) = (physics, streaming) else { return };
    let Some(ws) = physics.worlds.active() else { return };
    let held: HashSet<BodyId> = held.map(|h| h.0.keys().copied().collect()).unwrap_or_default();
    let mut moving: HashSet<BodyId> = held.clone();
    let mut resting: HashSet<BodyId> = HashSet::new();
    for e in events.iter().flat_map(|e| e.0.iter()) {
        match e {
            PhysicsEvent::Woke(id) => {
                moving.insert(*id);
            }
            PhysicsEvent::Slept(id) if !held.contains(id) => {
                resting.insert(*id);
            }
            _ => {}
        }
    }
    let changed = !moving.is_empty() || !resting.is_empty() || held != *was_held;
    // Let go this step: awake (falling) until it sleeps.
    moving.extend(was_held.difference(&held).copied());
    *was_held = held;
    if !changed {
        return;
    }
    for (pivot, mut mark) in &mut pivots {
        if pivot.worldspace != *ws {
            continue;
        }
        let Some(id) = streaming.body(ws, pivot.id) else { continue };
        let want = if moving.contains(&id) {
            LampShadowMobility::Movable
        } else if resting.contains(&id) {
            LampShadowMobility::Static
        } else {
            continue;
        };
        if *mark != want {
            *mark = want;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use bevy::time::{TimePlugin, TimeUpdateStrategy};
    use sf_coords::{WorldPos, WorldTransform};
    use sf_physics_bevy::sf_physics::{BodyDesc, Layer, ShapeRef};
    use sf_physics_bevy::{PhysicsFocus, PhysicsPlugin};
    use sf_world::PlacementId;
    use sf_world_bevy::ActiveWorldspace;

    use super::*;

    const HZ: f64 = 60.0;

    fn mark(app: &App, e: Entity) -> LampShadowMobility {
        *app.world().get::<LampShadowMobility>(e).expect("a mark")
    }

    /// A placed box rests (static), is knocked awake (movable while it falls), lands and sleeps
    /// (static again).
    #[test]
    fn an_item_is_static_at_rest_and_movable_while_its_body_moves() {
        let ws = mw_world::ids::exterior();
        let mut app = App::new();
        app.add_plugins((TimePlugin, PhysicsPlugin::default()))
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / HZ)))
            .insert_resource(ActiveWorldspace(Some(ws.clone())))
            .insert_resource(PhysicsFocus(Some(WorldPos::ORIGIN)));
        plugin(&mut app);
        let floor = WorldTransform::from_pos(WorldPos::ORIGIN.offset(Vec3::Y * -0.5));
        app.world_mut().resource_mut::<Physics>().insert(&ws, &BodyDesc::fixed(floor, ShapeRef::Box(Vec3::new(50.0, 0.5, 50.0)), Layer::STATIC));
        app.update();

        let pose = WorldTransform::from_pos(WorldPos::ORIGIN.offset(Vec3::Y * 1.0));
        let desc = BodyDesc::item(pose, ShapeRef::Box(Vec3::splat(0.1)), Layer::PROP, Some(1.0));
        let id = app.world_mut().resource_mut::<Physics>().insert(&ws, &desc);
        app.world_mut().resource_mut::<PhysicsStreaming>().insert_placed(&ws, PlacementId(1), id);
        let pivot = app.world_mut().spawn(ItemPivot { worldspace: ws.clone(), id: PlacementId(1), origin: WorldPos::ORIGIN }).id();
        for _ in 0..10 {
            app.update();
        }
        assert_eq!(mark(&app, pivot), LampShadowMobility::Static, "inserted asleep 1 m up: it rests");

        app.world_mut().resource_mut::<Physics>().world_mut(&ws).unwrap().wake(id);
        for _ in 0..5 {
            app.update();
        }
        assert_eq!(mark(&app, pivot), LampShadowMobility::Movable, "falling");

        let mut frames = 0;
        while mark(&app, pivot) != LampShadowMobility::Static {
            app.update();
            frames += 1;
            assert!(frames < 20 * 60, "it never came to rest");
        }
        assert_eq!(app.world().resource::<Physics>().world(&ws).unwrap().is_sleeping(id), Some(true));
    }
}
