//! Call-outs of a fight and a search (call-outs.md): feeds [`sf_ai::callout`] from awareness, hostility, blows and deaths, and sends
//! a [`BarkCue`] for each that is due. Which there are is the host's list of `sf.ai.callout` records ([`AiCallouts`]).
//!
//! Off (`ai.callouts.enabled`), or with no record, nothing runs. Nobody speaks who is dead, asleep, dormant or running away; about a target only who is
//! hostile to it or would be on sight ([`AiFightsOnSight`]). Presentation: nothing reads it back, nothing is saved.

use std::collections::{BTreeMap, BTreeSet};

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use sf_ai::{CallOn, CalloutDef, PerceptTarget, Watch};
use sf_combat_bevy::{Combatant, CombatantDied};
use sf_controller_bevy::Dormant;
use sf_ids::ActorKey;
use sf_records::{RecordDb, RecordId};
use sf_rpg::rules::DialogueTick;
use sf_tunables::{AnyDef, Category, Def, FeatureSwitch, Lifetime, Net, Scope, Source, def};
use sf_tunables_bevy::TunablesAppExt;

use crate::barks::{BarkCue, cue};
use crate::body::{AiBody, loco};
use crate::combat::{AiHostilities, decide_combat};
use crate::damage::source_target;
use crate::perception::{AiAwareness, Perceivable};
use crate::sight::AiPerceptClock;
use crate::{AiActor, AiDamaged, AiFightsOnSight, AiFlight};

pub const ENABLED: Def<bool> = def!(bool "ai.callouts.enabled" = false)
    .help("People and foes say what they know: lost you, found you, gave up, hurt, a friend down. Off: only the first shout of a fight and of a flight")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);
pub const CALLOUT_TUNABLES: &[&dyn AnyDef] = &[&ENABLED];

/// The feature switch on [`ENABLED`].
// spec: superfargoth/docs/specs/call-outs.md
pub const CALLOUTS: FeatureSwitch = FeatureSwitch::new(&ENABLED).label("Shouts in fights and searches").category(Category::Characters).at(file!(), line!());

/// The call-outs the host's records say, and the switch.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct AiCallouts {
    pub enabled: bool,
    defs: Vec<(RecordId, CalloutDef)>,
}

impl AiCallouts {
    /// Replaces the list with the loaded records. Returns what was left out and why, one line each.
    pub fn read(&mut self, records: &RecordDb) -> Vec<String> {
        self.set(records.iter::<CalloutDef>().map(|(id, def)| (id.clone(), def.clone())))
    }

    /// [`Self::read`] from a list.
    pub fn set(&mut self, defs: impl IntoIterator<Item = (RecordId, CalloutDef)>) -> Vec<String> {
        let (mut kept, mut refused) = (Vec::new(), Vec::new());
        for (id, def) in defs {
            match def.check() {
                Ok(()) => kept.push((id, def)),
                Err(why) => refused.push(format!("{id}: {why}")),
            }
        }
        kept.sort_by(|a, b| a.0.cmp(&b.0));
        self.defs = kept;
        refused
    }
}

fn wanted(callouts: Option<Res<AiCallouts>>) -> bool {
    callouts.is_some_and(|c| c.enabled && !c.defs.is_empty())
}

/// Adds the step and the switch (called by [`crate::AiConcernPlugin`]).
pub(crate) fn add(app: &mut App) {
    app.init_resource::<AiCallouts>()
        .add_message::<CombatantDied>()
        .add_systems(FixedUpdate, call_out.after(decide_combat).in_set(crate::AiCombatSystems).run_if(wanted));
    let _ = app.add_tunable(&ENABLED).bind_resource(|c: &mut AiCallouts, v| c.enabled = v);
    app.add_feature_switch(&CALLOUTS);
}

/// What the step remembers of who may speak.
#[derive(Default)]
pub struct Heard {
    /// The target watched, and the records already weighed in its present state.
    watches: BTreeMap<ActorKey, (Watch, BTreeSet<usize>)>,
    /// When one last said which.
    last: BTreeMap<(ActorKey, usize), u64>,
}

/// One tick's writer: again, chance, then the cue.
struct Mouth<'a, 'w> {
    last: &'a mut BTreeMap<(ActorKey, usize), u64>,
    cues: MessageWriter<'w, BarkCue>,
    now: u64,
    tick_s: f32,
    said_on: DialogueTick,
}

impl Mouth<'_, '_> {
    #[allow(clippy::cast_precision_loss)] // ticks of a few seconds
    fn since(&self, tick: u64) -> f32 {
        self.now.saturating_sub(tick) as f32 * self.tick_s
    }

    fn say(&mut self, who: ActorKey, index: usize, def: &CalloutDef) {
        let too_soon = self.last.get(&(who, index)).is_some_and(|&t| self.since(t) < def.again_s);
        if !too_soon && def.rolls(who, index, self.now) {
            self.last.insert((who, index), self.now);
            self.cues.write(cue(who, def.say.clone(), def.urgency, None, self.said_on));
        }
    }
}

type Speakers<'w, 's> =
    Query<'w, 's, (&'static AiActor, &'static AiAwareness, AiBody, Option<&'static Combatant>, Option<&'static AiFightsOnSight>, Option<&'static AiFlight>), Without<Dormant>>;

/// The step (module docs).
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
pub fn call_out(
    callouts: Res<AiCallouts>,
    clock: Res<AiPerceptClock>,
    tick: Option<Res<DialogueTick>>,
    book: Res<AiHostilities>,
    speakers: Speakers,
    names: Query<(Option<&Perceivable>, Option<&AiActor>)>,
    came: Query<&AiActor, Added<AiActor>>,
    mut hurts: MessageReader<AiDamaged>,
    mut deaths: MessageReader<CombatantDied>,
    cues: MessageWriter<BarkCue>,
    mut heard: Local<Heard>,
) {
    let clock = clock.clock();
    let Heard { watches, last } = &mut *heard;
    let mut mouth = Mouth { last, cues, now: clock.tick, tick_s: clock.tick_s, said_on: tick.as_deref().copied().unwrap_or_default() };
    let on = |what: CallOn| callouts.defs.iter().enumerate().filter(move |(_, (_, d))| d.on == what).map(|(i, (_, d))| (i, d));
    let health = |c: Option<&Combatant>| c.map(|c| c.fighter.vitals.health).filter(|h| h.max > 0.0).map(|h| h.cur / h.max);
    let speaks = |c: Option<&Combatant>, meter: &AiAwareness, flight: Option<&AiFlight>| {
        health(c).is_none_or(|h| h > 0.0) && !meter.0.asleep() && flight.is_none_or(|f| f.over)
    };
    // Another body of the same one, as after a load, gave up nothing.
    for actor in &came {
        watches.remove(&actor.0);
    }
    let who_is = |e: Entity| names.get(e).ok().and_then(|(p, a)| source_target(p, a));

    for death in deaths.read() {
        let Some(dead) = who_is(death.who) else { continue };
        // Nobody gives up on the dead.
        watches.retain(|_, (w, _)| w.target != dead);
        let Some(killer) = death.killer.and_then(who_is) else { continue };
        if let PerceptTarget::Actor(key) = killer
            && book.hostile(key, dead)
        {
            on(CallOn::FoeDown).for_each(|(i, d)| mouth.say(key, i, d));
        }
        let (PerceptTarget::Actor(friend), Ok((.., body, _, _, _))) = (dead, speakers.get(death.who)) else { continue };
        if !book.hostile(friend, killer) {
            continue;
        }
        let at = loco(body).position;
        let nearest = speakers
            .iter()
            .filter(|(a, meter, _, c, _, flight)| a.0 != friend && book.hostile(a.0, killer) && speaks(*c, meter, *flight))
            .map(|(a, _, body, ..)| (loco(body).position.delta_f32(at).length(), a.0))
            .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        if let Some((far, who)) = nearest {
            on(CallOn::FriendDown).filter(|(_, d)| far <= d.within_m).for_each(|(i, d)| mouth.say(who, i, d));
        }
    }
    for hurt in hurts.read() {
        let Ok((actor, meter, _, combatant, _, flight)) = speakers.get(hurt.victim) else { continue };
        let Some(after) = health(combatant).filter(|_| speaks(combatant, meter, flight)) else { continue };
        on(CallOn::Hurt).filter(|(_, d)| d.hurts((after + hurt.harm).min(1.0), after)).for_each(|(i, d)| mouth.say(actor.0, i, d));
    }

    let mut present = BTreeSet::new();
    for (actor, meter, _, combatant, on_sight, flight) in &speakers {
        let key = actor.0;
        let foe = on_sight.map(|s| s.0).into_iter().chain(book.get(key).into_iter().flat_map(|h| h.iter().map(|h| h.target)));
        // Whom it knows best, else whom it was on about already.
        let best = foe.map(|t| (meter.0.band(t), t)).max_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1))).filter(|(band, _)| *band != sf_ai::AwarenessBand::Unaware);
        let target = best.map(|b| b.1).or_else(|| watches.get(&key).map(|w| w.0.target));
        let Some(target) = target.filter(|_| speaks(combatant, meter, flight)) else { continue };
        present.insert(key);
        let (watch, weighed) = watches.entry(key).or_insert_with(|| (Watch::new(target, clock.tick), BTreeSet::new()));
        if watch.target != target {
            (*watch, *weighed) = (Watch::new(target, clock.tick), BTreeSet::new());
        }
        if watch.step(meter.0.band(target), clock.tick) {
            weighed.clear();
        }
        let Some((what, since)) = watch.call() else { continue };
        for (i, d) in on(what).filter(|(_, d)| mouth.since(since) >= d.after_s).collect::<Vec<_>>() {
            if weighed.insert(i) {
                mouth.say(key, i, d);
            }
        }
    }
    watches.retain(|key, _| present.contains(key));
    if mouth.last.len() > watches.len() * callouts.defs.len() {
        let longest = callouts.defs.iter().map(|(_, d)| d.again_s).fold(0.0, f32::max);
        #[allow(clippy::cast_precision_loss)] // as `Mouth::since`
        mouth.last.retain(|_, t| clock.tick.saturating_sub(*t) as f32 * clock.tick_s < longest);
    }
}

#[cfg(test)]
#[path = "callouts_tests.rs"]
mod tests;
