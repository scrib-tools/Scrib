//! Casts that take time and triggers (magic.md "Casting", "Triggers") on the fixed tick; the rules are `sf_effects`'.
//!
//! The host writes what happens to a caster ([`CastCommand`]) and in combat ([`TriggerFactMessage`]), before
//! [`crate::EffectSystems::Commands`] for the same tick, and shows what [`CastStepMessage`] says.

use std::collections::{BTreeMap, BTreeSet};

use bevy_ecs::entity_disabling::Disabled;
use bevy_ecs::prelude::*;
use bevy_log::warn;
use sf_effects::{
    ActorRef, Body, CastClock, CastEnv, CastInput, CastStep, EffectEnv, EffectEvent, Released, SILENCED, Tag,
    RecordId, TriggerClock, TriggerEnv, TriggerFact, cast_failed, cast_input, cast_time, every, fire, refusal, release_op,
};
use sf_stats_bevy::Stats;

use crate::{EffectCommand, EffectIndex, Effects, PendingEffectOut, Tables, TriggerLimitsRes};

/// Something that happens to a caster, for its casting clock.
#[derive(Message, Clone, Debug, PartialEq)]
pub struct CastCommand {
    pub caster: ActorRef,
    pub input: CastInput,
    /// With a press that starts a cast: [`Casts::contact`] from then on.
    pub target: Option<ActorRef>,
}

/// What a cast did this tick, for the body and the screen. A refusal is an [`crate::EffectMessage`] `CastFailed` too.
#[derive(Message, Clone, Debug, PartialEq)]
pub struct CastStepMessage {
    pub caster: ActorRef,
    pub source: RecordId,
    pub step: CastStep,
    pub tick: u32,
}

/// Something that happened to a character, for its triggers. Landings of effects are not written: the step knows them.
#[derive(Message, Clone, Debug, PartialEq)]
pub struct TriggerFactMessage(pub TriggerFact);

/// The cast a character has under way. Not saved.
#[derive(Component, Clone, Debug, Default, PartialEq)]
pub struct Casts {
    /// Only [`run_casts`] starts it: a clock set to `Some` from outside is not in [`ActiveCasts`], so nobody runs it.
    pub clock: Option<CastClock>,
    /// Whom the touch entries of the next release strike. The press sets it; a host that aims anew keeps it current.
    pub contact: Option<ActorRef>,
}

/// Whose casting clocks run, by caster, so that nobody asks everybody. Every running clock is in it from the end of
/// [`run_casts`] on; one that something else has stopped since is still in it until the next: ask [`Casts::clock`].
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub struct ActiveCasts(pub(crate) BTreeSet<(ActorRef, Entity)>);

impl ActiveCasts {
    pub fn iter(&self) -> impl Iterator<Item = (ActorRef, Entity)> + '_ {
        self.0.iter().copied()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// When the triggers of a character may fire again. Not saved.
#[derive(Component, Clone, Debug, Default, PartialEq)]
pub struct TriggerClocks(pub TriggerClock);

/// New [`Effects`] (a load, another character) cast nothing and have waited for everything.
pub(crate) fn forget(insert: On<Insert<Effects>>, mut all: Query<(&mut Casts, &mut TriggerClocks)>) {
    if let Ok((mut casts, mut clocks)) = all.get_mut(insert.entity) {
        *casts = Casts::default();
        clocks.0 = TriggerClock::default();
    }
}

/// A clock found running under new [`Effects`], those of a parked character included.
pub(crate) fn note_cast(insert: On<Insert<Effects>>, all: Query<(&Effects, &Casts), Allow<Disabled>>, mut active: ResMut<ActiveCasts>) {
    if let Ok((fx, casts)) = all.get(insert.entity)
        && casts.clock.is_some()
    {
        active.0.insert((fx.owner, insert.entity));
    }
}

/// Without [`Effects`] no clock runs.
pub(crate) fn drop_cast(gone: On<Discard<Effects>>, all: Query<&Effects, Allow<Disabled>>, mut active: ResMut<ActiveCasts>) {
    if let Ok(fx) = all.get(gone.entity)
        && !active.is_empty()
    {
        active.0.remove(&(fx.owner, gone.entity));
    }
}

/// [`run_casts`] has a command or a running clock. It reads the commands first, always: one it left unread would count again later.
pub(crate) fn casts_wait(mut commands: MessageReader<CastCommand>, active: Res<ActiveCasts>) -> bool {
    let commanded = commands.read().count() > 0;
    commanded || !active.is_empty()
}

/// One tick of every casting clock, in caster order; releases join this tick's commands.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
pub(crate) fn run_casts(
    tables: Tables,
    index: Res<EffectIndex>,
    mut commands: MessageReader<CastCommand>,
    effects: Query<(&Effects, Option<&Stats>)>,
    mut casts: Query<&mut Casts>,
    mut active: ResMut<ActiveCasts>,
    mut pending: ResMut<PendingEffectOut>,
    mut release: MessageWriter<EffectCommand>,
    mut steps: MessageWriter<CastStepMessage>,
) {
    let (Some(defs), Some(stats)) = (&tables.defs, &tables.stats) else {
        commands.clear();
        return;
    };
    let mut input: BTreeMap<ActorRef, Vec<&CastCommand>> = BTreeMap::new();
    // Whoever cannot be asked now is parked with its place: its clock stands and goes on when it is back.
    active.0.retain(|&(_, e)| casts.get(e).map_or(true, |c| c.clock.is_some()));
    for (_, e) in active.iter() {
        if casts.contains(e)
            && let Ok((fx, _)) = effects.get(e)
        {
            input.entry(fx.owner).or_default();
        }
    }
    for c in commands.read() {
        input.entry(c.caster).or_default().push(c);
    }
    let body = |who: ActorRef| {
        let (fx, sheet) = effects.get(index.get(who)?).ok()?;
        Some(Body { sheet: sheet.map(|s| s.view(&stats.0)), tags: &fx.tags, active: &fx.active })
    };
    let (tick, dt) = (tables.tick.0, tables.time.delta_secs());
    let silenced = Tag::new(SILENCED);
    for (caster, commands) in input {
        let found = index.get(caster).and_then(|e| Some((e, effects.get(e).ok()?, casts.get_mut(e).ok()?)));
        let Some((e, (fx, sheet), mut casting)) = found else {
            warn!("effects: cast command for {caster:?}, which has no effects; dropped");
            continue;
        };
        let sheet = sheet.map(|s| s.view(&stats.0));
        let env = EffectEnv {
            tags: &fx.tags,
            others: &body,
            ..EffectEnv::new(&defs.0, &stats.0, &tables.sources.0, &tables.rules.0, sheet, tables.clock.0)
        };
        let refusal = |source: &RecordId, pulse| refusal(&env, &fx.active, &fx.book, source, pulse, tick);
        let env = CastEnv { sources: &tables.sources.0, refusal: &refusal, silenced: fx.has_tag(&defs.0, &silenced), tick, dt };
        let mut done: Vec<(RecordId, CastStep, Option<ActorRef>)> = Vec::new();
        let dead = body(caster).is_some_and(|b| b.is_dead());
        for command in commands.into_iter().filter(|c| !dead || !matches!(c.input, CastInput::Press(_))) {
            // The press that starts a cast brings its target; one during a cast does nothing.
            if matches!(command.input, CastInput::Press(_)) && casting.clock.is_none() {
                casting.contact = command.target;
            }
            let answers = cast_input(&mut casting.clock, &command.input, &env);
            done.extend(answers.into_iter().map(|(source, step)| (source, step, casting.contact)));
        }
        let answers = cast_time(&mut casting.clock, &env);
        done.extend(answers.into_iter().map(|(source, step)| (source, step, casting.contact)));
        if casting.clock.is_some() {
            active.0.insert((caster, e));
        } else {
            active.0.remove(&(caster, e));
        }
        for (source, step, contact) in done {
            match step {
                CastStep::Release { pulse } => {
                    let op = release_op(caster, source.clone(), pulse, contact, tick);
                    release.write(EffectCommand::new(caster, vec![op]));
                }
                CastStep::Refused(reason) => {
                    pending.0.events.push(EffectEvent::CastFailed { caster, source: source.clone(), reason, tick });
                }
                CastStep::Started | CastStep::Done | CastStep::Broke(_) => {}
            }
            steps.write(CastStepMessage { caster, source, step, tick });
        }
    }
}

/// A release that did not go off after all (a fizzle, or the resource went elsewhere on this tick) ends its hold.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn end_failed_holds(
    index: Res<EffectIndex>,
    pending: Res<PendingEffectOut>,
    mut casts: Query<&mut Casts>,
    mut steps: MessageWriter<CastStepMessage>,
) {
    for event in &pending.0.events {
        let EffectEvent::CastFailed { caster, source, reason, tick } = event else { continue };
        let Some(mut casting) = index.get(*caster).and_then(|e| casts.get_mut(e).ok()) else { continue };
        if casting.clock.is_some()
            && let Some((source, step)) = cast_failed(&mut casting.clock, source, *reason)
        {
            steps.write(CastStepMessage { caster: *caster, source, step, tick: *tick });
        }
    }
}

/// The triggers that this tick's facts and time release, as the next tick's commands: the host's facts in the order they
/// were written, the landings in theirs, then the clockwork by carrier.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
pub(crate) fn run_triggers(
    tables: Tables,
    index: Res<EffectIndex>,
    limits: Res<TriggerLimitsRes>,
    mut written: MessageReader<TriggerFactMessage>,
    mut pending: ResMut<PendingEffectOut>,
    effects: Query<(&Effects, Option<&Stats>)>,
    mut clocks: Query<&mut TriggerClocks>,
    mut release: MessageWriter<EffectCommand>,
) {
    let mut facts: Vec<TriggerFact> = written.read().map(|m| m.0.clone()).collect();
    facts.append(&mut pending.0.facts);
    let (Some(defs), Some(stats)) = (&tables.defs, &tables.stats) else { return };
    let sources = &*tables.sources.0;
    if facts.is_empty() && !sources.has_every() {
        return;
    }
    let body = |who: ActorRef| {
        let (fx, sheet) = effects.get(index.get(who)?).ok()?;
        Some(Body { sheet: sheet.map(|s| s.view(&stats.0)), tags: &fx.tags, active: &fx.active })
    };
    let (tick, dt) = (tables.tick.0, tables.time.delta_secs());
    let env = TriggerEnv { defs: &defs.0, sources, bodies: &body, limits: limits.0, tick, dt };
    let mut out = Released::default();
    for fact in &facts {
        if let Some(mut clock) = index.get(fact.carrier).and_then(|e| clocks.get_mut(e).ok()) {
            fire(&env, fact, &mut clock.bypass_change_detection().0, &mut out);
        }
    }
    if sources.has_every() {
        let mut carriers: Vec<ActorRef> = effects.iter().filter(|(fx, _)| !fx.active.is_empty()).map(|(fx, _)| fx.owner).collect();
        // Query order is not an owner order.
        carriers.sort_unstable();
        for carrier in carriers {
            if let Some(mut clock) = index.get(carrier).and_then(|e| clocks.get_mut(e).ok()) {
                every(&env, carrier, &mut clock.bypass_change_detection().0, &mut out);
            }
        }
    }
    if out.dropped > 0 {
        warn!("effects: tick {tick}: {} releases of triggers dropped, over magic.trigger.max_per_tick", out.dropped);
    }
    release.write_batch(out.ops.into_iter().map(|(carrier, op)| EffectCommand::new(carrier, vec![op])));
}
