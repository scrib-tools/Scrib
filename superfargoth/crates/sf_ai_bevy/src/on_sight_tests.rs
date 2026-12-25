//! Headless tests for hostility on sight: of made-up actors who all notice the target, the one that would fight it turns
//! hostile, once; one that would not, one in flight from it and one hostile already are left as they are.

use bevy_app::App;
use bevy_ecs::entity::Entity;
use glam::Vec3;
use sf_ai::{AwarenessBand, HostileReason};
use sf_ids::ActorKey;

use crate::sight_tests::{PLAYER, Walls, app as sight_app, every_tick, observer, step, target, wpos};
use crate::{AiAwareness, AiCombatConfig, AiConcernPlugin, AiFightsOnSight, AiFlight, AiFlightConfig, AiHostilities, AiPerceptClock};

const HZ: f64 = 60.0;

fn app() -> App {
    let mut app = sight_app(HZ);
    app.add_plugins(AiConcernPlugin::<Walls>::default());
    every_tick(&mut app, HZ);
    app.world_mut().resource_mut::<AiFlightConfig>().enabled = true;
    app
}

fn alerted(app: &App, e: Entity) -> bool {
    app.world().get::<AiAwareness>(e).unwrap().0.band(PLAYER) == AwarenessBand::Alerted
}

fn why(app: &App, key: u128) -> Option<(HostileReason, u64)> {
    app.world().resource::<AiHostilities>().get(ActorKey(key)).and_then(|h| h.get(PLAYER)).map(|h| (h.reason, h.since_tick))
}

#[test]
fn whoever_would_fight_turns_hostile_once_on_noticing() {
    let mut app = app();
    let [fierce, calm, timid, told] = [1, 2, 3, 4].map(|key| observer(&mut app, key, Vec3::ZERO));
    for e in [fierce, timid, told] {
        app.world_mut().entity_mut(e).insert(AiFightsOnSight(PLAYER));
    }
    step(&mut app);
    let (now, cfg) = (app.world().resource::<AiPerceptClock>().clock(), app.world().resource::<AiCombatConfig>().0);
    let _ = app.world_mut().resource_mut::<AiHostilities>().entry(ActorKey(4)).add(PLAYER, HostileReason::Script, now, &cfg);
    assert_eq!(why(&app, 1), None, "nobody to notice yet");

    target(&mut app, Vec3::new(0.0, 0.0, 4.0));
    let mut since = None;
    let mut ran_alerted = false;
    for _ in 0..600 {
        // Its flight begins anew each tick, so it never ends here.
        app.world_mut().entity_mut(timid).insert(AiFlight::begin(PLAYER, wpos(Vec3::Z), (wpos(Vec3::ZERO), 0.0), 0));
        step(&mut app);
        let tick = app.world().resource::<AiPerceptClock>().tick;
        if since.is_none() && alerted(&app, fierce) {
            since = Some(tick);
        }
        ran_alerted |= alerted(&app, timid);
        assert_eq!(why(&app, 1), since.map(|t| (HostileReason::Rating, t)), "hostile from the tick it noticed on, and entered once");
        assert_eq!(why(&app, 4).map(|w| w.0), Some(HostileReason::Script), "its first reason stays");
        assert_eq!((why(&app, 2), why(&app, 3)), (None, None), "one would not, one runs");
    }
    assert!(since.is_some() && alerted(&app, calm) && ran_alerted, "all of them noticed");

    // It would no longer, and forgave: noticing alone brings nothing back.
    app.world_mut().entity_mut(fierce).remove::<AiFightsOnSight>();
    let _ = app.world_mut().resource_mut::<AiHostilities>().remove(ActorKey(1));
    step(&mut app);
    assert_eq!((alerted(&app, fierce), why(&app, 1)), (true, None));
}
