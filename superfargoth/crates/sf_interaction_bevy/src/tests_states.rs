//! `IN39d2` headless tests: the state save shell. A Wet placement writes one blob (a refresh writes
//! none, the expiry one empty blob); its unload writes its last blob and drops states and tags, and
//! that blob restored on a fresh app at another tick keeps the remaining TTL and mirrors the tag
//! without an echo; no blob, an empty or an unreadable one leaves the placement fresh.

use glam::{Quat, Vec3};
use sf_interaction::{ObjectStates, Tick, Ttl, WET};

use super::tests_noise::{base, insert, jar, now};
use super::*;

const JAR: PlacementId = PlacementId(40);

#[derive(Resource, Default)]
struct Written(Vec<ObjectStatesChanged>);

fn see(mut read: MessageReader<ObjectStatesChanged>, mut seen: ResMut<Written>) {
    seen.0.extend(read.read().cloned());
}

fn app() -> App {
    let mut app = base();
    app.init_resource::<Written>().add_systems(FixedUpdate, see.after(ObjectStateSystems));
    insert(&mut app, JAR, jar(None, 10.0), Frame { translation: Vec3::new(1.0, 0.5, -1.0), rotation: Quat::IDENTITY });
    app
}

fn ticks(app: &mut App, n: usize) -> Vec<ObjectStatesChanged> {
    for _ in 0..n {
        app.world_mut().run_schedule(FixedUpdate);
    }
    std::mem::take(&mut app.world_mut().resource_mut::<Written>().0)
}

/// Adds `Wet` for `secs` at the current tick, mirrored like the fire step does.
fn wet(app: &mut App, secs: f32) {
    let t = now(app);
    let params = app.world().resource::<InteractionSettings>().0;
    app.world_mut().resource_mut::<InteractionObjectStates>().0.add(JAR, WET, Ttl::Secs(secs), t, &params);
    app.world_mut().resource_mut::<InteractionStateTags>().insert(JAR, WET);
}

fn expires(app: &App) -> Option<Tick> {
    app.world().resource::<InteractionObjectStates>().0.states(JAR).first().and_then(|e| e.expires)
}

fn tags(app: &App) -> Vec<sf_interaction::TagId> {
    app.world().resource::<InteractionStateTags>().tags(JAR).to_vec()
}

#[test]
fn a_wet_placement_writes_one_blob_a_refresh_none_and_its_expiry_one_empty_blob() {
    let mut app = app();
    let _ = ticks(&mut app, 1);
    wet(&mut app, 0.5);
    let w = ticks(&mut app, 3);
    assert_eq!(w.len(), 1, "{w:?}");
    assert_eq!(w[0].placement, JAR);
    assert_eq!(w[0].bytes[0], OBJECT_STATES_BLOB_VERSION);
    let mut decoded = ObjectStates::new();
    let mut fire = sf_interaction::Fire::new();
    assert!(restore_blob(JAR, &w[0].bytes, &mut decoded, &mut fire, Tick(0)));
    assert!(decoded.has(JAR, WET));

    // A refresh (a longer TTL, same tags) writes nothing.
    wet(&mut app, 1.0);
    assert!(ticks(&mut app, 2).is_empty());

    // The expiry: one empty blob, then nothing.
    let mut w = Vec::new();
    for _ in 0..200 {
        w.extend(ticks(&mut app, 1));
        if expires(&app).is_none() {
            break;
        }
    }
    w.extend(ticks(&mut app, 3));
    assert_eq!(w, vec![ObjectStatesChanged { placement: JAR, bytes: Vec::new(), unload: false }]);
}

#[test]
fn an_unload_writes_the_last_blob_and_a_rest_on_a_fresh_app_keeps_the_remaining_ttl_and_the_tag() {
    let mut a = app();
    wet(&mut a, 10.0);
    let first = ticks(&mut a, 5);
    assert_eq!(first.len(), 1);
    let due = expires(&a).expect("timed");
    a.world_mut().write_message(IndexChange::unload(JAR));
    let last = ticks(&mut a, 1);
    let unloaded = now(&a);
    let remaining = due.0 - unloaded.0;
    assert_eq!(last.len(), 1, "{last:?}");
    assert_ne!(last[0].bytes, first[0].bytes, "the last write carries the TTL left at the unload");
    assert!(a.world().resource::<InteractionObjectStates>().0.is_empty());
    assert!(tags(&a).is_empty());
    assert!(ticks(&mut a, 2).is_empty(), "nothing left to write");

    let mut b = app();
    let _ = ticks(&mut b, 37);
    b.world_mut().write_message(ObjectStatesRest { placement: JAR, bytes: last[0].bytes.clone() });
    let echo = ticks(&mut b, 1);
    let loaded = now(&b);
    assert_ne!(loaded, unloaded);
    assert_eq!(expires(&b), Some(Tick(loaded.0 + remaining)));
    assert_eq!(tags(&b), vec![WET]);
    assert!(echo.is_empty(), "a rest is not echoed: {echo:?}");
    assert!(ticks(&mut b, 2).is_empty());
}

#[test]
fn no_blob_an_empty_or_an_unreadable_one_leaves_the_placement_fresh() {
    let mut app = app();
    assert!(ticks(&mut app, 4).is_empty());
    assert!(app.world().resource::<InteractionObjectStates>().0.is_empty());
    assert!(tags(&app).is_empty());

    app.world_mut().write_message(ObjectStatesRest { placement: JAR, bytes: vec![9, 1, 2, 3] });
    assert!(ticks(&mut app, 2).is_empty());
    assert!(app.world().resource::<InteractionObjectStates>().0.is_empty());

    // An empty blob on a Wet placement clears it and its tag, with no write.
    wet(&mut app, 10.0);
    assert_eq!(ticks(&mut app, 1).len(), 1);
    app.world_mut().write_message(ObjectStatesRest { placement: JAR, bytes: Vec::new() });
    assert!(ticks(&mut app, 2).is_empty());
    assert!(app.world().resource::<InteractionObjectStates>().0.is_empty());
    assert!(tags(&app).is_empty());
}
