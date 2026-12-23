//! Nothing runs while nothing happens, and what does run finds the same as asking everybody would.

use bevy_ecs::entity_disabling::Disabled;
use bevy_ecs::schedule::InternedSystemSet;
use sf_effects::{BrokenBy, CastInput, CastStep, EffectOp, EffectsSave, SourceClass};
use sf_stats_bevy::sf_stats::{ActorKey, CauseKind, StatIdx};

use crate::counts::{of, runs};
use crate::tests::{HERO, RAT, entry, inflict, spawn};
use crate::tests_magic::{app, send};
use crate::*;

const HEALTH: StatIdx = StatIdx(1);

fn person(n: u64) -> StatOwner {
    StatOwner::Actor(ActorKey(100 + u128::from(n)))
}

/// 500 characters who know a spell and carry something for good.
fn crowd() -> App {
    let mut app = app();
    for n in 0..500 {
        spawn(&mut app, person(n));
        let born_with = inflict("gift", SourceClass::Innate, [entry("ward", None, 0.0, 1.0)].into_iter().collect());
        app.world_mut().write_message(EffectCommand::new(person(n), vec![EffectOp::Learn { source: "slow".into() }, born_with]));
    }
    app.update();
    app.update();
    app
}

fn count(app: &mut App, system: InternedSystemSet, updates: u32) -> u32 {
    runs(app, &[system], updates, |_, _| {})[0]
}

#[test]
fn the_casting_clocks_run_only_for_a_command_or_a_cast_under_way() {
    let mut app = crowd();
    let casts = of(magic::run_casts);
    assert_eq!(count(&mut app, casts, 100), 0, "nobody casts");
    // Half a second of winding up, 30 ticks: the press's and that of the release.
    send(&mut app, CastInput::Press("slow".into()), Some(RAT));
    assert_eq!(count(&mut app, casts, 100), 31);
    // Nothing to break: its own tick only.
    send(&mut app, CastInput::Gone, None);
    assert_eq!(count(&mut app, casts, 100), 1);
    // The body goes in the middle of it.
    send(&mut app, CastInput::Press("slow".into()), Some(RAT));
    assert_eq!(count(&mut app, casts, 5), 5);
    let hero = app.world().resource::<EffectIndex>().get(HERO).unwrap();
    app.world_mut().despawn(hero);
    assert_eq!(count(&mut app, casts, 100), 0);
    assert!(app.world().resource::<ActiveCasts>().is_empty());
}

/// What happens to one character before a tick of the comparison.
#[derive(Clone, Debug)]
enum Act {
    Spawn,
    Despawn,
    /// Effects and book as saved, over the running ones.
    Load,
    /// Another character on the same body.
    Fresh,
    LoseEffects,
    /// Its place is parked, or comes back.
    Park(bool),
    Health(f32),
    Input(CastInput),
    /// `effect` for that many seconds.
    Land(&'static str, f32),
    EndAll,
    Tables(bool),
}

type State<'a> = (ActorRef, Option<&'a Effects>, Option<&'a Casts>, Option<&'a TriggerClocks>, u32);

/// One of the two worlds that are compared.
struct Side {
    app: App,
    bodies: Vec<(ActorRef, Entity)>,
    tables: Option<EffectTableRes>,
    steps: Vec<CastStepMessage>,
    events: Vec<EffectEvent>,
}

impl Side {
    fn new(mut app: App) -> Self {
        for who in [HERO, RAT] {
            let e = app.world().resource::<EffectIndex>().get(who).unwrap();
            app.world_mut().despawn(e);
        }
        Self { app, bodies: Vec::new(), tables: None, steps: Vec::new(), events: Vec::new() }
    }

    fn act(&mut self, who: ActorRef, act: &Act) {
        let world = self.app.world_mut();
        // The one that has been there longest, of two with one name.
        let at = self.bodies.iter().position(|(o, _)| *o == who);
        let body = at.map(|i| self.bodies[i].1);
        match act {
            Act::Spawn => {
                self.bodies.push((who, spawn(&mut self.app, who)));
                let learn = ["stream", "slow"].map(|s| EffectOp::Learn { source: s.into() });
                self.app.world_mut().write_message(EffectCommand::new(who, learn.to_vec()));
            }
            Act::Despawn => {
                if let Some(i) = at {
                    world.despawn(self.bodies.remove(i).1);
                }
            }
            Act::Load => {
                let Some(old) = body.and_then(|e| world.get::<Effects>(e)) else { return };
                let now = world.resource::<StatTick>().0;
                let save = EffectsSave::capture(&old.active, &old.book, now);
                let (Some(defs), stats) = (world.get_resource::<EffectTableRes>().cloned(), world.resource::<StatTableRes>().clone()) else { return };
                let sources = world.resource::<SourceTableRes>().clone();
                let tables = LoadTables { defs: &defs.0, sources: &sources.0, stats: &stats.0 };
                let (new, ops) = Effects::restore(who, save, tables, now, &mut world.resource_mut::<EffectIds>().0);
                world.entity_mut(body.unwrap()).insert(new);
                world.write_message_batch(stat_commands(ops));
            }
            Act::Fresh => {
                if let Some(e) = body {
                    world.entity_mut(e).insert(Effects::new(who));
                    let learn = EffectOp::Learn { source: "stream".into() };
                    world.write_message(EffectCommand::new(who, vec![learn]));
                }
            }
            Act::LoseEffects => {
                if let Some(e) = body {
                    world.entity_mut(e).remove::<Effects>();
                }
            }
            Act::Park(away) => {
                if let Some(e) = body {
                    let mut e = world.entity_mut(e);
                    if *away { e.insert(Disabled) } else { e.remove::<Disabled>() };
                }
            }
            Act::Health(value) => {
                world.write_message(StatCommand::new(who, CauseKind::Debug, vec![StatOp::PoolSetCurrent { pool: HEALTH, value: *value }]));
            }
            Act::Input(input) => {
                world.write_message(CastCommand { caster: who, input: input.clone(), target: Some(HERO) });
            }
            Act::Land(effect, seconds) => {
                let op = inflict(effect, SourceClass::Cast, [entry(effect, None, *seconds, 0.5)].into_iter().collect());
                world.write_message(EffectCommand::new(who, vec![op]));
            }
            Act::EndAll => {
                let ends = ["quiet", "ward", "sting"].map(|r| EffectOp::EndBySource { record: r.into() });
                world.write_message(EffectCommand::new(who, ends.to_vec()));
            }
            Act::Tables(there) => match (there, self.tables.take()) {
                (true, Some(tables)) => world.insert_resource(tables),
                (false, None) => self.tables = world.remove_resource::<EffectTableRes>(),
                (_, kept) => self.tables = kept,
            },
        }
    }

    fn tick(&mut self) {
        self.app.update();
        let world = self.app.world_mut();
        self.steps = world.resource_mut::<Messages<CastStepMessage>>().drain().collect();
        self.events = world.resource_mut::<Messages<EffectMessage>>().drain().map(|m| m.0).collect();
    }

    fn state(&self) -> Vec<State<'_>> {
        let world = self.app.world();
        let table = &world.resource::<StatTableRes>().0;
        let health = |e| world.get::<Stats>(e).unwrap().view(table).current(HEALTH).to_bits();
        self.bodies.iter().map(|&(o, e)| (o, world.get(e), world.get(e), world.get(e), health(e))).collect()
    }
}

/// Splitmix64.
struct Dice(u64);

impl Dice {
    fn below(&mut self, n: u64) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        (z ^ (z >> 31)) % n
    }

    fn act(&mut self) -> Act {
        #[allow(clippy::cast_precision_loss)] // small numbers
        let seconds = self.below(40) as f32 / 60.0;
        match self.below(100) {
            0..12 => Act::Spawn,
            12..18 => Act::Despawn,
            18..22 => Act::Load,
            22..24 => Act::Fresh,
            24..26 => Act::LoseEffects,
            26..30 => Act::Park(true),
            30..38 => Act::Park(false),
            38..40 => Act::Health(0.0),
            40..46 => Act::Health(100.0),
            46..58 => Act::Input(CastInput::Press("slow".into())),
            58..66 => Act::Input(CastInput::Press("stream".into())),
            66..69 => Act::Input(CastInput::LetGo),
            69..71 => Act::Input(CastInput::Harmed { staggered: true, guarded: false }),
            71..73 => Act::Input(CastInput::Gone),
            73..76 => Act::Land("quiet", seconds),
            76..84 => Act::Land("ward", seconds),
            84..92 => Act::Land("sting", seconds),
            92..94 => Act::EndAll,
            94..95 => Act::Tables(false),
            _ => Act::Tables(true),
        }
    }
}

/// `ticks` of random lives on two worlds, equal after each of them; how many cast steps there were of each kind.
fn compare(ours: App, everybody: App, start: u64, ticks: u32) -> [usize; 5] {
    let mut dice = Dice(start);
    let (mut a, mut b) = (Side::new(ours), Side::new(everybody));
    let mut seen = [0; 5];
    for tick in 0..ticks {
        for _ in 0..dice.below(4) {
            let (who, act) = (person(dice.below(6)), dice.act());
            // Two with one name are rare.
            if matches!(act, Act::Spawn) && a.bodies.iter().any(|(o, _)| *o == who) && dice.below(20) > 0 {
                continue;
            }
            a.act(who, &act);
            b.act(who, &act);
        }
        a.tick();
        b.tick();
        assert_eq!(a.steps, b.steps, "seed {start}, tick {tick}");
        assert_eq!(a.events, b.events, "seed {start}, tick {tick}");
        assert_eq!(a.state(), b.state(), "seed {start}, tick {tick}");
        assert_eq!(a.app.world().resource::<EffectIds>(), b.app.world().resource::<EffectIds>());
        for step in &a.steps {
            let kind = match step.step {
                CastStep::Release { .. } => 0,
                CastStep::Broke(BrokenBy::Silence) => 1,
                CastStep::Broke(_) => 2,
                CastStep::Refused(_) => 3,
                _ => 4,
            };
            seen[kind] += 1;
        }
    }
    seen
}

/// The rule before there was a list: every clock that runs, found by going over everybody.
fn ask_everybody_casts(all: Query<(Entity, &Effects, &Casts)>, mut active: ResMut<ActiveCasts>) {
    active.0 = all.iter().filter(|(_, _, c)| c.clock.is_some()).map(|(e, fx, _)| (fx.owner, e)).collect();
}

#[test]
fn the_list_of_casts_finds_whom_asking_everybody_finds() {
    let mut everybody = app();
    everybody.add_systems(FixedUpdate, ask_everybody_casts.before(magic::run_casts));
    let seen = compare(app(), everybody, 7, 8_000);
    println!("releases, silenced, broken, refused, others: {seen:?}");
    assert!(seen.iter().all(|n| *n > 20), "{seen:?}");
}

#[test]
fn the_tick_runs_only_while_somebody_has_a_timed_effect() {
    let mut app = crowd();
    let tick = of(tick_sets);
    assert_eq!(count(&mut app, tick, 100), 0, "what they carry for good has no time");
    let potion = |seconds| inflict("potion", SourceClass::Consumable, [entry("ward", None, seconds, 1.0)].into_iter().collect());
    app.world_mut().write_message(EffectCommand::new(person(3), vec![potion(0.5)]));
    assert_eq!(count(&mut app, tick, 100), 30);
    app.world_mut().write_message(EffectCommand::new(person(3), vec![potion(0.0)]));
    assert_eq!(count(&mut app, tick, 100), 0, "one more for good");
    // A load brings half a potion back, on a body that had none.
    app.world_mut().write_message(EffectCommand::new(person(3), vec![potion(0.5)]));
    assert_eq!(count(&mut app, tick, 10), 10);
    let (from, to) = {
        let index = app.world().resource::<EffectIndex>();
        (index.get(person(3)).unwrap(), index.get(person(4)).unwrap())
    };
    let mut loaded = app.world().get::<Effects>(from).unwrap().clone();
    app.world_mut().despawn(from);
    assert_eq!(count(&mut app, tick, 10), 0, "gone with its body");
    loaded.owner = person(4);
    app.world_mut().entity_mut(to).insert(loaded);
    let left = count(&mut app, tick, 100);
    assert!((1..=20).contains(&left), "{left}");
    assert_eq!(count(&mut app, tick, 100), 0);
}

/// The rule before there was a list: every timed set, found by going over everybody.
fn ask_everybody_timed(all: Query<(Entity, &Effects)>, mut timed: ResMut<TimedEffects>) {
    timed.0 = all.iter().filter(|(_, fx)| fx.active.is_timed()).map(|(e, fx)| (fx.owner, e)).collect();
}

#[test]
fn the_list_of_timed_sets_finds_whom_asking_everybody_finds() {
    let mut everybody = app();
    everybody.add_systems(FixedUpdate, ask_everybody_timed.after(EffectSystems::Commands).before(tick_sets));
    compare(app(), everybody, 11, 8_000);
}
