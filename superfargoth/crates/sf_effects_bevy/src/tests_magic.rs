//! The clock and the triggers in a headless app: presses, facts and landings in, steps and releases out.

#![allow(clippy::float_cmp)]

use std::sync::Arc;
use std::time::Duration;

use bevy_time::{Fixed, TimePlugin, TimeUpdateStrategy};
use sf_effects::{
    Archetype, BrokenBy, CastInput, CastStep, Casting, Conditions, EffectDef, EffectEntry, EffectKey, PoolMode, Range, RecordId,
    RollSeed, SourceClass, SourceDef, StatTarget, Toward, Trigger, TriggerFact, When,
};
use sf_stats_bevy::StatRules;
use sf_stats_bevy::sf_stats::StatIdx;

use crate::tests::{HERO, RAT, rules, spawn, table};
use crate::*;

const HEALTH: StatIdx = StatIdx(1);

fn source(id: &str, effect: &str, range: Range, duration: f32) -> SourceDef {
    let entry = EffectEntry { effect: EffectKey::new(effect), arg: None, range, area: 0.0, duration, magnitude: (10.0, 10.0) };
    SourceDef { cost: Some(5.0), cost_of: Some("health".into()), ..SourceDef::new(id, SourceClass::Cast, [entry].into_iter().collect()) }
}

fn trigger(on: When, then: &str, to: Toward) -> Vec<Trigger> {
    vec![Trigger { on, while_running: None, when: Conditions::default(), chance: 1.0, cooldown: 0, to, then: then.into() }]
}

/// The hero knows a held spell, a wind-up, a ward that answers blows and an echo that never ends by itself.
pub(crate) fn app() -> App {
    let hurt = Archetype::Pool { pool: StatTarget::Fixed("health".into()), mode: PoolMode::Hurt };
    let mut quiet = EffectDef::new("quiet", Archetype::Mark);
    quiet.grants.push(Tag::new(sf_effects::SILENCED));
    let defs = EffectTable::new(vec![EffectDef::new("sting", hurt), EffectDef::new("ward", Archetype::Mark), quiet]).unwrap();
    let held = Casting::Held { wind_up_s: 0.0, every_s: 0.1, longest_s: 9.0, breaks: sf_effects::Breaks::Hit };
    let slow = Casting::WindUp { seconds: 0.5, breaks: sf_effects::Breaks::Stagger };
    let sources = vec![
        SourceDef { casting: Some(held), ..source("stream", "sting", Range::Touch, 0.0) },
        SourceDef { casting: Some(slow), ..source("slow", "sting", Range::Touch, 0.0) },
        SourceDef { triggers: trigger(When::Struck, "answer", Toward::Other), ..source("thorns", "ward", Range::OnSelf, 9.0) },
        source("answer", "sting", Range::Touch, 0.0),
        SourceDef { triggers: trigger(When::Lands, "echo", Toward::Me), ..source("echo", "sting", Range::OnSelf, 0.0) },
        source("hush", "quiet", Range::OnSelf, 9.0),
    ];
    let mut app = App::new();
    app.add_plugins((TimePlugin, sf_tunables_bevy::TunablesPlugin, SfEffectsPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(Time::<Fixed>::from_hz(60.0))
        .insert_resource(StatTableRes(Arc::new(table())))
        .insert_resource(StatRules(Arc::new(rules())))
        .insert_resource(EffectTableRes(Arc::new(defs)))
        .insert_resource(SourceTableRes(Arc::new(SourceTable::new(sources).unwrap())))
        .init_resource::<Seen>()
        .add_systems(FixedUpdate, hands.in_set(EffectSystems::Requests))
        .add_systems(FixedUpdate, look.after(EffectSystems::Out));
    app.update();
    for who in [HERO, RAT] {
        spawn(&mut app, who);
    }
    let learn = ["stream", "slow", "thorns"].map(|s| EffectOp::Learn { source: s.into() });
    app.world_mut().write_message(EffectCommand::new(HERO, learn.to_vec()));
    app.update();
    app
}

#[derive(Resource, Default)]
struct Seen {
    steps: Vec<CastStep>,
    stings: Vec<ActorRef>,
}

/// The game's part: a touch lands on the next tick.
fn hands(mut requests: MessageReader<EffectRequestMessage>, mut out: MessageWriter<EffectCommand>) {
    for m in requests.read() {
        if let EffectRequest::Touch { target, delivery } = &m.0 {
            out.write(EffectCommand::new(*target, vec![delivery.inflict()]));
        }
    }
}

fn look(mut steps: MessageReader<CastStepMessage>, mut events: MessageReader<EffectMessage>, mut seen: ResMut<Seen>) {
    seen.steps.extend(steps.read().map(|s| s.step));
    seen.stings.extend(events.read().filter_map(|m| match &m.0 {
        EffectEvent::Applied { target, effect, .. } if effect.as_str() == "sting" => Some(*target),
        _ => None,
    }));
}

pub(crate) fn send(app: &mut App, input: CastInput, target: Option<ActorRef>) {
    app.world_mut().write_message(CastCommand { caster: HERO, input, target });
}

fn updates(app: &mut App, n: usize) -> Vec<CastStep> {
    (0..n).for_each(|_| app.update());
    std::mem::take(&mut app.world_mut().resource_mut::<Seen>().steps)
}

fn stings(app: &App, who: ActorRef) -> usize {
    app.world().resource::<Seen>().stings.iter().filter(|w| **w == who).count()
}

fn health(app: &App, who: ActorRef) -> f32 {
    let e = app.world().resource::<EffectIndex>().get(who).unwrap();
    app.world().get::<Stats>(e).unwrap().view(&table()).current(HEALTH)
}

fn lands(app: &mut App, id: &str) {
    let def = app.world().resource::<SourceTableRes>().0.get(&RecordId::new(id)).unwrap().clone();
    let op = EffectOp::Inflict {
        source: def.source_ref(),
        class: def.class,
        caster: Some(HERO),
        entries: def.effects,
        flags: sf_effects::InstanceFlags::default(),
        rolls: RollSeed(1),
    };
    app.world_mut().write_message(EffectCommand::new(HERO, vec![op]));
}

#[test]
fn a_press_starts_the_clock_and_a_hold_strikes_and_pays_until_it_breaks() {
    let mut app = app();
    send(&mut app, CastInput::Press("stream".into()), Some(RAT));
    let release = |pulse| CastStep::Release { pulse };
    assert_eq!(updates(&mut app, 10), [CastStep::Started, release(0), release(1)]);
    assert_eq!((stings(&app, RAT), health(&app, HERO), health(&app, RAT)), (2, 90.0, 80.0));
    send(&mut app, CastInput::Harmed { staggered: false, guarded: false }, None);
    assert_eq!(updates(&mut app, 10), [CastStep::Broke(BrokenBy::Harm)]);
    assert_eq!(health(&app, HERO), 90.0);
}

#[test]
fn a_new_body_casts_nothing_and_silence_breaks_the_cast() {
    let mut app = app();
    send(&mut app, CastInput::Press("slow".into()), Some(RAT));
    assert_eq!(updates(&mut app, 5), [CastStep::Started]);
    lands(&mut app, "hush");
    assert_eq!(updates(&mut app, 40), [CastStep::Broke(BrokenBy::Silence)]);
    assert_eq!(health(&app, HERO), 100.0);
    // A load replaces the effects in the middle of a cast.
    let e = app.world().resource::<EffectIndex>().get(HERO).unwrap();
    let mut fresh = Effects::new(HERO);
    fresh.book = app.world().get::<Effects>(e).unwrap().book.clone();
    app.world_mut().entity_mut(e).insert(fresh.clone());
    send(&mut app, CastInput::Press("slow".into()), None);
    assert_eq!(updates(&mut app, 5), [CastStep::Started]);
    app.world_mut().entity_mut(e).insert(fresh);
    assert_eq!(updates(&mut app, 60), []);
}

#[test]
fn a_ward_answers_and_its_limits_come_from_the_tunables() {
    let struck = |app: &mut App, times: usize| {
        let fact = TriggerFact { on: When::Struck, carrier: HERO, other: Some(RAT), source: None, amount: None, distance_m: None, depth: 0 };
        for _ in 0..times {
            app.world_mut().write_message(TriggerFactMessage(fact.clone()));
        }
        let before = stings(app, RAT);
        updates(app, 5);
        stings(app, RAT) - before
    };
    let set = |app: &mut App, name: &str, value: &str| {
        app.world_mut().write_message(sf_tunables_bevy::SetTunable::new(name, value, sf_tunables_bevy::SetBy::Console));
        updates(app, 2);
    };
    let echoes = |app: &mut App| {
        let before = stings(app, HERO);
        lands(app, "echo");
        updates(app, 12);
        stings(app, HERO) - before
    };
    let mut app = app();
    assert_eq!(struck(&mut app, 1), 0, "no ward yet");
    lands(&mut app, "thorns");
    updates(&mut app, 1);
    assert_eq!(struck(&mut app, 3), 3);
    assert_eq!(echoes(&mut app), 1 + 3);
    set(&mut app, "magic.trigger.max_per_tick", "2");
    assert_eq!(struck(&mut app, 3), 2);
    set(&mut app, "magic.trigger.max_depth", "1");
    assert_eq!(echoes(&mut app), 1 + 1);
    set(&mut app, "magic.trigger.max_depth", "0");
    assert_eq!((echoes(&mut app), struck(&mut app, 1)), (1, 0));
}

/// The target is that of the press that starts the cast, whatever else is pressed on the tick.
#[test]
fn a_cast_strikes_whom_its_own_press_named() {
    let release = CastStep::Release { pulse: 0 };
    // Let go of one, the next pressed on the same tick.
    let mut app = app();
    send(&mut app, CastInput::Press("stream".into()), Some(RAT));
    updates(&mut app, 3);
    let (rat, me) = (stings(&app, RAT), stings(&app, HERO));
    send(&mut app, CastInput::LetGo, None);
    send(&mut app, CastInput::Press("stream".into()), Some(HERO));
    assert_eq!(updates(&mut app, 3), [CastStep::Done, CastStep::Started, release]);
    assert_eq!((stings(&app, RAT) - rat, stings(&app, HERO) - me), (0, 1));
    // A second press without a target does nothing to the first.
    let mut app = self::app();
    send(&mut app, CastInput::Press("stream".into()), Some(RAT));
    send(&mut app, CastInput::Press("slow".into()), None);
    assert_eq!(updates(&mut app, 3), [CastStep::Started, release]);
    assert_eq!(stings(&app, RAT), 1);
}
