//! What the floaters' two watchers cost, counted: nothing while nothing woke and nobody fell.

use glam::Vec3;
use sf_buoyancy_bevy::Floater;

use super::tests::{app, corpse_app, cooked_box, exterior, item, wake};
use super::{CorpseFloat, CorpseFloater, attach, attach_corpses};
use crate::counts::runs;
use sf_physics_bevy::Ragdoll;

/// Fifty crates that lie asleep: a hundred ticks, no run. One wakes: it floats, and with it asleep to the watcher again none.
#[test]
fn nothing_is_attached_while_nothing_wakes() {
    let mut app = app(&exterior());
    let hull = cooked_box(0.6);
    #[allow(clippy::cast_precision_loss)]
    let crates: Vec<_> = (0..50_u16).map(|i| item(&mut app, u128::from(i), "test_crate", &hull, Vec3::new(f32::from(i) - 25.0, 0.6, 0.0))).collect();
    app.update();
    assert_eq!(runs(&mut app, attach, 100, |_, _| {}), 0, "all asleep");
    assert_eq!(runs(&mut app, attach_corpses, 100, |_, _| {}), 0, "nobody fell");
    let (e, id) = crates[7];
    let ran = runs(&mut app, attach, 100, |app, i| if i == 0 { wake(app, id) });
    assert_eq!(ran, 1, "the tick it woke");
    assert!(app.world().get::<Floater>(e).is_some());
    assert_eq!(crates.iter().filter(|(e, _)| app.world().get::<Floater>(*e).is_some()).count(), 1);
}

/// While a corpse lies there its floater is watched (the density is live); a tick after it is gone nothing runs. A density set in between
/// counts for the next one.
#[test]
fn corpses_are_watched_only_while_there_is_one() {
    let (mut app, body) = corpse_app(0.5);
    app.update();
    assert_eq!(runs(&mut app, attach_corpses, 100, |_, _| {}), 100);
    let density = |app: &bevy_app::App| app.world().get::<Floater>(body).expect("it floats").bodies[0].density;
    app.world_mut().resource_mut::<CorpseFloat>().density = 950.0;
    app.update();
    assert_eq!(density(&app), Some(950.0), "live");
    let ragdoll = app.world_mut().entity_mut(body).take::<Ragdoll>().expect("a ragdoll");
    assert_eq!(runs(&mut app, attach_corpses, 100, |_, _| {}), 1, "the floater goes");
    assert!(app.world().get::<Floater>(body).is_none() && app.world().get::<CorpseFloater>(body).is_none());
    app.world_mut().resource_mut::<CorpseFloat>().density = 1000.0;
    app.update();
    app.world_mut().entity_mut(body).insert(ragdoll);
    assert_eq!(runs(&mut app, attach_corpses, 100, |_, _| {}), 100, "it falls again");
    assert_eq!(density(&app), Some(1000.0));
}
