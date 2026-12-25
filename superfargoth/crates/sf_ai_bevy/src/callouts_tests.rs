//! Headless tests for the call-outs: a hunt told by one who is hostile, silence of who is not, when off, and about the dead.

use bevy_app::App;
use bevy_ecs::prelude::*;
use glam::Vec3;
use sf_ai::{AwarenessBand, CallOn, CalloutDef, HostileReason, LastSeen, PerceptTarget};
use sf_combat_bevy::CombatantDied;
use sf_ids::ActorKey;
use sf_records::RecordId;
use sf_rpg::barks::{BarkCue, BarkUrgency};

use super::{AiCallouts, ENABLED};
use crate::sight_tests::{PLAYER, Walls, app as sight_app, every_tick, observer, step, target, wpos};
use crate::{AiAwareness, AiCombatConfig, AiConcernPlugin, AiFightsOnSight, AiHostilities, AiPerceptClock};

const HZ: f64 = 60.0;

fn record(on: CallOn, say: &str) -> (RecordId, CalloutDef) {
    let def = CalloutDef { on, say: RecordId::new(say), urgency: BarkUrgency::Reaction, after_s: 0.0, again_s: 0.0, chance: 1.0, below: None, within_m: 10.0 };
    (RecordId::new(say), def)
}

fn app() -> App {
    let mut app = sight_app(HZ);
    app.add_plugins(AiConcernPlugin::<Walls>::default());
    every_tick(&mut app, HZ);
    let mut callouts = app.world_mut().resource_mut::<AiCallouts>();
    callouts.enabled = true;
    let refused = callouts.set([
        record(CallOn::Loses, "zorp.lost"),
        record(CallOn::Finds, "zorp.found"),
        record(CallOn::GivesUp, "zorp.gone"),
        record(CallOn::FriendDown, "zorp.friend"),
        record(CallOn::FoeDown, "zorp.foe"),
    ]);
    assert!(refused.is_empty());
    app
}

/// Sets how sure `who` is of the player, or makes it forget.
fn sure(app: &mut App, who: Entity, band: Option<AwarenessBand>) {
    let now = app.world().resource::<AiPerceptClock>().clock();
    let mut meter = app.world_mut().get_mut::<AiAwareness>(who).unwrap();
    let _ = meter.0.forget(PLAYER);
    if let Some(band) = band {
        let seen = LastSeen { pos: wpos(Vec3::Z), velocity: Vec3::ZERO, tick: now.tick, confidence: 1.0 };
        let _ = meter.0.raise_to_floor(&sf_ai::AwarenessConfig::default(), PLAYER, band, seen, now);
    }
}

fn hostile(app: &mut App, key: u128, to: PerceptTarget) {
    let (now, cfg) = (app.world().resource::<AiPerceptClock>().clock(), app.world().resource::<AiCombatConfig>().0);
    let _ = app.world_mut().resource_mut::<AiHostilities>().entry(ActorKey(key)).add(to, HostileReason::Script, now, &cfg);
}

/// What was said in this step, the first shout of a fight aside.
fn said(app: &mut App) -> Vec<(u128, String)> {
    step(app);
    let all = app.world_mut().resource_mut::<Messages<BarkCue>>().drain().collect::<Vec<_>>();
    all.into_iter().filter(|c| c.concept.as_str().starts_with("zorp")).map(|c| (c.speaker.0, c.concept.to_string())).collect()
}

fn hunt(app: &mut App, who: Entity) -> Vec<String> {
    use AwarenessBand::{Alerted, Searching};
    let mut lines = Vec::new();
    for band in [Some(Alerted), Some(Searching), Some(Alerted), Some(Searching), None] {
        for _ in 0..3 {
            sure(app, who, band);
            lines.extend(said(app).into_iter().map(|l| l.1));
        }
    }
    lines
}

#[test]
fn a_hunter_tells_the_hunt_once_each_and_a_bystander_nothing() {
    let mut app = app();
    let [hunter, bystander] = [1, 2].map(|k| observer(&mut app, k, Vec3::ZERO));
    app.world_mut().entity_mut(hunter).insert(AiFightsOnSight(PLAYER));
    step(&mut app);
    assert_eq!(hunt(&mut app, hunter), ["zorp.lost", "zorp.found", "zorp.lost", "zorp.gone"]);
    assert_eq!(hunt(&mut app, bystander), [""; 0]);
}

#[test]
fn a_record_waits_and_does_not_repeat_too_soon() {
    let mut app = app();
    let hunter = observer(&mut app, 1, Vec3::ZERO);
    app.world_mut().entity_mut(hunter).insert(AiFightsOnSight(PLAYER));
    let (id, mut lost) = record(CallOn::Loses, "zorp.lost");
    lost.again_s = 60.0;
    let _ = app.world_mut().resource_mut::<AiCallouts>().set([(id.clone(), lost.clone())]);
    step(&mut app);
    assert_eq!(hunt(&mut app, hunter), ["zorp.lost"], "the second loss comes too soon");
    (lost.after_s, lost.again_s) = (1.0, 0.0);
    let _ = app.world_mut().resource_mut::<AiCallouts>().set([(id, lost)]);
    assert_eq!(hunt(&mut app, hunter), [""; 0], "found again before a second was over");
}

#[test]
fn off_nobody_says_anything_and_the_switch_reaches_it() {
    let mut app = app();
    let hunter = observer(&mut app, 1, Vec3::ZERO);
    app.world_mut().entity_mut(hunter).insert(AiFightsOnSight(PLAYER));
    app.world_mut().resource_mut::<AiCallouts>().enabled = false;
    step(&mut app);
    assert_eq!(hunt(&mut app, hunter), [""; 0]);
    assert!(!ENABLED.default_value(), "off in a game until its look");
    let mut tunables = app.world_mut().resource_mut::<sf_tunables_bevy::Tunables>();
    let id = tunables.id("ai.callouts.enabled").expect("declared by the plugin");
    tunables.set_text(id, "true").unwrap();
    app.update();
    assert!(app.world().resource::<AiCallouts>().enabled);
}

#[test]
fn a_death_is_told_by_the_killer_and_by_the_nearest_who_fights_it() {
    let mut app = app();
    let bodies = [(1, 0.0), (2, 4.0), (3, 2.0), (4, 1.0)].map(|(k, x)| observer(&mut app, k, Vec3::new(x, 0.0, 0.0)));
    let player = target(&mut app, Vec3::new(0.0, 0.0, -50.0));
    // 4 is nobody's friend; 1 falls by the player's hand.
    for key in [1, 2, 3] {
        hostile(&mut app, key, PLAYER);
    }
    step(&mut app);
    app.world_mut().write_message(CombatantDied { who: bodies[0], killer: Some(player) });
    assert_eq!(said(&mut app), [(3, "zorp.friend".to_owned())]);
    app.world_mut().write_message(CombatantDied { who: player, killer: Some(bodies[1]) });
    assert_eq!(said(&mut app), [(2, "zorp.foe".to_owned())]);
}
