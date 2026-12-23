//! Triggers (magic.md "Triggers"): when this happens, then that. One type for spells and items.

use std::collections::{BTreeMap, VecDeque};

use serde::{Deserialize, Serialize};
use sf_records::RecordId;
use smallvec::SmallVec;

use crate::active::{ActiveSource, ActorRef, Phase, SourceRef};
use crate::book::{SourceDef, SourceTable};
use crate::data::{MagicIssue, SPELL_RECORD};
use crate::def::{EffectKey, EffectTable};
use crate::facts::{Body, Conditions, MagicFacts, Party};
use crate::op::EffectOp;
use crate::rules::{roll, seed};
use crate::settings::TriggerLimits;
use crate::step::ticks_for;

/// Salt of a release's seed, so it rolls apart from the casts of the tick.
const TRIGGER_SEED_SALT: u64 = 1 << 62; // tunables: const (seed layout)
/// The roll of a trigger's chance, apart from those of what it releases.
const CHANCE_ROLL: u8 = 4; // tunables: const (seed layout)

/// What a trigger waits for. `Cast`, `Lands` and `Ends` are the source's own; the rest happens to who carries it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum When {
    Cast,
    Lands,
    Ends,
    Strikes,
    Struck,
    Kills,
    Dies,
    Worn,
    TakenOff,
    Used,
    /// Seconds.
    Every(f32),
}

/// Whom the released source is for: the body its touch entries strike.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Toward {
    Me,
    Other,
}

/// One "when this happens, then that" of a source.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Trigger {
    pub on: When,
    /// The carrier's events count only while this effect of the source runs; `None`: while any of it does. The source's
    /// own events (`Cast`, `Lands`, `Ends`) do not ask.
    pub while_running: Option<EffectKey>,
    pub when: Conditions,
    /// 0 to 1.
    pub chance: f32,
    /// Fixed ticks.
    pub cooldown: u32,
    pub to: Toward,
    /// The source of the table it releases.
    pub then: RecordId,
}

impl When {
    /// Whether a content file may wait for it.
    ///
    /// # Errors
    /// Why not, with the field.
    pub(crate) fn check(self) -> Result<(), String> {
        match self {
            Self::Lands | Self::Strikes | Self::Struck => Ok(()),
            Self::Every(seconds) if seconds > 0.0 && seconds.is_finite() => Ok(()),
            Self::Every(_) => Err("on: `Every` needs more than 0 seconds".to_owned()),
            other => Err(format!("on: `{other:?}` is not built yet")),
        }
    }
}

/// Something that happened, for the triggers that wait for it. Landings are the step's own ([`crate::EffectOut::facts`]);
/// the rest is written by whoever knows.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TriggerFact {
    /// Never `Every`, which is a matter of time ([`every`]).
    pub on: When,
    /// Whom it happened to; the caster of what was cast, landed or ended.
    pub carrier: ActorRef,
    /// Who struck or was struck, or the body landed on.
    pub other: Option<ActorRef>,
    /// What was cast, landed or ended: only its own triggers answer. `None`: those of all the carrier runs.
    pub source: Option<SourceRef>,
    /// `event.amount`: the harm of a blow, the summed magnitudes of a landing.
    pub amount: Option<f32>,
    /// `event.distance_m`.
    pub distance_m: Option<f32>,
    /// How many releases led here; 0: none.
    pub depth: u8,
}

/// When each trigger of one carrier may fire again, by source and index. Not saved.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TriggerClock(BTreeMap<(RecordId, usize), u32>);

impl TriggerClock {
    fn ready(&self, key: &(RecordId, usize), tick: u32) -> bool {
        self.0.get(key).is_none_or(|ready| tick >= *ready)
    }

    fn start(&mut self, key: (RecordId, usize), tick: u32, cooldown: u32) {
        self.0.retain(|_, ready| *ready > tick);
        if cooldown > 0 {
            self.0.insert(key, tick.saturating_add(cooldown));
        }
    }
}

/// What the triggers read.
#[derive(Clone, Copy)]
pub struct TriggerEnv<'a> {
    pub defs: &'a EffectTable,
    pub sources: &'a SourceTable,
    /// Everybody; a carrier who is not there answers nothing.
    pub bodies: &'a dyn Fn(ActorRef) -> Option<Body<'a>>,
    pub limits: TriggerLimits,
    pub tick: u32,
    pub dt: f32,
}

impl std::fmt::Debug for TriggerEnv<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TriggerEnv").field("limits", &self.limits).field("tick", &self.tick).finish_non_exhaustive()
    }
}

/// What the triggers of one tick released, for the whole world.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Released {
    /// [`EffectOp::Release`]s on their carriers, for the next tick.
    pub ops: Vec<(ActorRef, EffectOp)>,
    /// Not released, because the tick was full ([`TriggerLimits::max_per_tick`]).
    pub dropped: usize,
    /// How many rolled; the salt of the next.
    rolled: u64,
}

fn runs(source: &ActiveSource, trigger: &Trigger) -> bool {
    let of = |key: &EffectKey| trigger.while_running.as_ref().is_none_or(|k| k == key);
    source.effects.iter().any(|e| e.phase == Phase::Running && of(&e.effect))
}

/// The triggers that wait for `fact`; each fires once, however often its source runs on the carrier. `clock`: the carrier's.
/// What a dead carrier still runs answers its death ([`When::Dies`]) and nothing else; what it cast before lands as ever.
pub fn fire(env: &TriggerEnv<'_>, fact: &TriggerFact, clock: &mut TriggerClock, out: &mut Released) {
    let Some(me) = (env.bodies)(fact.carrier) else { return };
    if let Some(source) = &fact.source {
        let triggers = env.sources.get(&source.record).map_or(&[][..], |d| &d.triggers);
        for (i, trigger) in triggers.iter().enumerate().filter(|(_, t)| t.on == fact.on) {
            release(env, fact, &me, (source, Some(fact.carrier), i), trigger, clock, out);
        }
        return;
    }
    if me.is_dead() && fact.on != When::Dies {
        return;
    }
    let mut done: SmallVec<[(&RecordId, usize); 4]> = SmallVec::new();
    for source in me.active.sources() {
        let Some(def) = env.sources.get(&source.source.record) else { continue };
        for (i, trigger) in def.triggers.iter().enumerate().filter(|(_, t)| t.on == fact.on && runs(source, t)) {
            if !done.contains(&(&def.id, i)) {
                done.push((&def.id, i));
                release(env, fact, &me, (&source.source, source.caster, i), trigger, clock, out);
            }
        }
    }
}

/// The `Every` triggers of `carrier`, unless it is dead, that are due, counted from the landing of their source.
pub fn every(env: &TriggerEnv<'_>, carrier: ActorRef, clock: &mut TriggerClock, out: &mut Released) {
    let Some(me) = (env.bodies)(carrier).filter(|me| !me.is_dead()) else { return };
    for source in me.active.sources() {
        let Some(def) = env.sources.get(&source.source.record) else { continue };
        for (i, trigger) in def.triggers.iter().enumerate() {
            let When::Every(seconds) = trigger.on else { continue };
            let age = source.age(env.tick);
            if age > 0 && age.is_multiple_of(ticks_for(seconds, env.dt).max(1)) && runs(source, trigger) {
                let fact = TriggerFact { on: trigger.on, carrier, other: None, source: None, amount: None, distance_m: None, depth: 0 };
                release(env, &fact, &me, (&source.source, source.caster, i), trigger, clock, out);
            }
        }
    }
}

/// `trigger`, the `index`th of `source`, fires unless its target, its conditions, its chance or a limit forbids it.
fn release(
    env: &TriggerEnv<'_>,
    fact: &TriggerFact,
    me: &Body<'_>,
    (source, caster, index): (&SourceRef, Option<ActorRef>, usize),
    trigger: &Trigger,
    clock: &mut TriggerClock,
    out: &mut Released,
) {
    let target = match trigger.to {
        Toward::Me => Some(fact.carrier),
        Toward::Other => fact.other,
    };
    let (key, depth) = ((source.record.clone(), index), fact.depth.saturating_add(1));
    let there = target.is_some() && env.sources.get(&trigger.then).is_some();
    if !there || depth > env.limits.max_depth || !clock.ready(&key, env.tick) || !holds(env, fact, me, caster, &trigger.when) {
        return;
    }
    let rolls = seed(env.tick, fact.carrier, TRIGGER_SEED_SALT | out.rolled);
    out.rolled += 1;
    if roll(rolls, 0, CHANCE_ROLL) >= trigger.chance {
        return;
    }
    if out.ops.len() >= env.limits.max_per_tick {
        out.dropped += 1;
        return;
    }
    clock.start(key, env.tick, trigger.cooldown);
    out.ops.push((fact.carrier, EffectOp::Release { source: trigger.then.clone(), item: source.item, target, rolls, depth }));
}

fn holds(env: &TriggerEnv<'_>, fact: &TriggerFact, me: &Body<'_>, caster: Option<ActorRef>, when: &Conditions) -> bool {
    if when.is_always() {
        return true;
    }
    let bodies = [caster, fact.other].map(|who| who.and_then(|who| (env.bodies)(who)));
    let tags = bodies.map(|b| b.map(|b| b.carried(env.defs)));
    let party = |i: usize| Some(Party { sheet: bodies[i]?.sheet, tags: tags[i].as_ref()? });
    let mine = me.carried(env.defs);
    let me = Party { sheet: me.sheet, tags: &mine };
    when.hold(&MagicFacts { caster: party(0), target: party(1), me: Some(me), amount: fact.amount, distance_m: fact.distance_m })
}

/// Takes out of `sources` whatever releases itself, straight or through others, with no trigger that has a cooldown on the
/// way, and names each. For the whole list a host makes its [`SourceTable`] of.
pub fn refuse_rings(sources: &mut Vec<SourceDef>) -> Vec<MagicIssue> {
    let index: BTreeMap<&RecordId, usize> = sources.iter().enumerate().map(|(i, s)| (&s.id, i)).collect();
    let next: Vec<Vec<usize>> = sources
        .iter()
        .map(|s| s.triggers.iter().filter(|t| t.cooldown == 0).filter_map(|t| index.get(&t.then).copied()).collect())
        .collect();
    let mut issues = Vec::new();
    for start in 0..sources.len() {
        let Some(ring) = way_back(start, &next) else { continue };
        let through: Vec<String> = ring.iter().map(|&i| format!("`{}`", sources[i].id)).collect();
        let message = if through.is_empty() {
            "releases itself; its trigger needs a cooldown_s".to_owned()
        } else {
            format!("releases itself through {}; one of them needs a cooldown_s", through.join(", "))
        };
        issues.push(MagicIssue { kind: SPELL_RECORD, id: sources[start].id.clone(), message, by: String::new() });
    }
    sources.retain(|s| !issues.iter().any(|i| i.id == s.id));
    issues
}

/// What lies on the shortest way from `start` back to it.
fn way_back(start: usize, next: &[Vec<usize>]) -> Option<Vec<usize>> {
    let mut from: BTreeMap<usize, usize> = BTreeMap::new();
    let mut open = VecDeque::from([start]);
    while let Some(at) = open.pop_front() {
        for &to in &next[at] {
            if to == start {
                let mut way: Vec<usize> = std::iter::successors(Some(at), |i| from.get(i).copied()).take_while(|i| *i != start).collect();
                way.reverse();
                return Some(way);
            }
            if let std::collections::btree_map::Entry::Vacant(e) = from.entry(to) {
                e.insert(at);
                open.push_back(to);
            }
        }
    }
    None
}
