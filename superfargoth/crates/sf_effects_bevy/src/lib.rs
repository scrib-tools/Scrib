//! Thin Bevy shell for `sf_effects` (`docs/specs/effects.md` "Architecture", "Per-tick
//! pipeline"). The rules live in `sf_effects` (Bevy-free) and the content's tables; this crate
//! schedules them and routes their stat ops into `sf_stats_bevy`.
//!
//! A character with effects carries an [`Effects`] component: its [`ActorRef`] (net rule 7:
//! saves and messages name the owner, never the `Entity`), its [`ActiveSet`] and its
//! [`SpellBook`]. It sits beside the character's `Stats` (the content attaches both); the
//! effect step reads that sheet for casts and writes it only through `StatCommand`s. The content
//! inserts [`EffectTableRes`]; without it (or without `StatTableRes`) the systems do nothing.
//! [`SourceTableRes`] (empty) and [`EffectRulesRes`] (the modern defaults) start with defaults.
//!
//! Per fixed tick ([`EffectSystems`] in `FixedUpdate`, chained, all before
//! `StatSystems::Apply`, so the stat ops land on the sheets in the same tick):
//! 1. [`EffectSystems::Commands`]: every [`EffectCommand`] written since the last tick runs in
//!    write order through `sf_effects::apply_book` on its target (casts, item uses, script and
//!    book ops). A command for an owner without [`Effects`] is dropped with a warning. Before them, [`WornSources`]
//!    (what the character wears, kept by the content) is compared with its running constant instances ([`wear`]).
//!    Two more steps of magic.md stand around them (`magic.rs`): before, the casting clocks take this tick's
//!    [`CastCommand`]s and release into the same tick; after, the triggers answer the landings of these commands and the
//!    [`TriggerFactMessage`]s, and what they release waits for the next tick.
//! 2. [`EffectSystems::Tick`]: `sf_effects::tick` on every set with timed effects (rates,
//!    expiries; kept in a list, nobody else is asked), in owner order so the output never depends on query iteration; then the
//!    commands' and the tick's requests go out as [`EffectRequestMessage`]s.
//! 3. [`EffectSystems::Requests`]: the game's request handlers (empty here); their answers come
//!    back as [`EffectCommand`]s, run on the next tick.
//! 4. [`EffectSystems::Out`]: the step's stat ops into the same tick's `StatCommand` queue (one
//!    command per run of ops with one owner and one cause), and its events as
//!    [`EffectMessage`]s: the commands' events in command order, then the tick's by owner.
//!
//! **Clocks** (effects.md "Per-tick pipeline", Clocks): durations count fixed ticks (`Time<Fixed>`, which advances
//! only while the simulation runs; `StatTick` numbers them); power recharges read
//! [`EffectClock`], world minutes the content keeps current.
//!
//! **Saves** (effects.md "Saves"): [`Effects::to_save`] and [`Effects::restore`]; the content
//! puts the save in its character and NPC records and the counter ([`EffectIds`]) in the world.
//!
//! Presentation (VFX, sounds, HUD icons) reads [`Effects`] and [`EffectMessage`]s in `Update`.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::entity_disabling::Disabled;
use bevy_ecs::message::MessageCursor;
use bevy_ecs::prelude::*;
use bevy_log::warn;
use bevy_time::Time;
pub use sf_effects;
use sf_effects::{
    ActiveSet, ActorRef, Body, Carried, EffectCtx, EffectEnv, EffectEvent, EffectIdAlloc, EffectOp, EffectOut,
    EffectRequest, EffectRules, EffectTable, EffectsSave, GameMinutes, Limits, SourceRef, SourceTable, SpellBook,
    TRIGGER_MAX_DEPTH, TRIGGER_MAX_PER_TICK, Tag, Tagged, TriggerLimits, WORDS_ENABLED, WORDS_MAX, WORDS_MAX_THEN, WORDS_MIN_COST_SHARE,
    WORDS_REPEAT_SHARE, WornSource, count,
};
use sf_stats_bevy::sf_stats::{Cause, StatOp, StatOwner};
use sf_tunables_bevy::TunablesAppExt;
use sf_stats_bevy::{StatCommand, StatSystems, StatTableRes, StatTick, Stats};

mod magic;
#[cfg(test)]
mod counts;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_magic;
#[cfg(test)]
mod tests_rest;

pub use magic::{ActiveCasts, CastCommand, CastStepMessage, Casts, TriggerClocks, TriggerFactMessage};

/// What a sentence of words keeps to, bound from the `magic.words.*` tunables: the content builds its
/// `sf_effects::MagicTables` with these, and again when they change.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct WordLimits(pub Limits);

/// Spells made of words are offered and cast, bound from `magic.words.enabled`: the content asks before it does either.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WordsEnabled(pub bool);

/// How far triggers may go, bound from the `magic.trigger.*` tunables.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TriggerLimitsRes(pub TriggerLimits);

fn bind_limits(app: &mut App) {
    use {TriggerLimitsRes as T, WordLimits as L};
    app.init_resource::<L>().register_tunables(sf_effects::TUNABLES);
    app.init_resource::<WordsEnabled>();
    let _on = app.add_tunable(&WORDS_ENABLED).bind_resource(|w: &mut WordsEnabled, v| w.0 = v);
    let _max = app.add_tunable(&WORDS_MAX).bind_resource(|l: &mut L, v| l.0.max = count(v));
    let _then = app.add_tunable(&WORDS_MAX_THEN).bind_resource(|l: &mut L, v| l.0.max_then = count(v));
    let _repeat = app.add_tunable(&WORDS_REPEAT_SHARE).bind_resource(|l: &mut L, v| l.0.repeat_share = v);
    let _cost = app.add_tunable(&WORDS_MIN_COST_SHARE).bind_resource(|l: &mut L, v| l.0.min_cost_share = v);
    app.init_resource::<T>();
    let _depth = app.add_tunable(&TRIGGER_MAX_DEPTH).bind_resource(|t: &mut T, v| t.0 = t.0.deep(v));
    let _full = app.add_tunable(&TRIGGER_MAX_PER_TICK).bind_resource(|t: &mut T, v| t.0.max_per_tick = count(v));
}

/// The effect definitions (content data), shared.
#[derive(Resource, Clone, Debug)]
pub struct EffectTableRes(pub Arc<EffectTable>);

/// The effect sources (spells, powers, abilities, potions) the books and casts name.
#[derive(Resource, Clone, Debug, Default)]
pub struct SourceTableRes(pub Arc<SourceTable>);

/// The effect rule set in use (chosen per new game, effects.md "The rules seam").
#[derive(Resource, Clone, Debug, Default)]
pub struct EffectRulesRes(pub Arc<EffectRules>);

/// The host's instance counter (effects.md "Active state per target"): world state, saved.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EffectIds(pub EffectIdAlloc);

/// The world clock the effect step reads (power recharges), in game minutes. The content keeps
/// it current from its calendar; ROADMAP 1.17's single host clock will feed it instead.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EffectClock(pub GameMinutes);

/// One character's effects: what is active on it and what it knows.
#[derive(Component, Clone, Debug, PartialEq)]
#[require(Casts, TriggerClocks)]
pub struct Effects {
    pub owner: ActorRef,
    /// Changed by [`EffectCommand`]s or by inserting new [`Effects`]; a timed set written here from outside is not ticked.
    pub active: ActiveSet,
    pub book: SpellBook,
    /// The tags content gives the character itself (what it is made of, whose side); content sets them again after a load.
    pub tags: Vec<Tag>,
}

impl Effects {
    /// It carries `tag` or a narrower one: its own, or granted by a running effect.
    #[must_use]
    pub fn has_tag(&self, defs: &EffectTable, tag: &Tag) -> bool {
        Carried { own: &self.tags, active: &self.active, defs }.has(tag)
    }

    /// Nothing active, an empty book.
    pub fn new(owner: ActorRef) -> Self {
        Self {
            owner,
            active: ActiveSet::new(),
            book: SpellBook::new(),
            tags: Vec::new(),
        }
    }

    /// This character's save at fixed tick `tick` (effects.md "Saves"); `None` when nothing is
    /// active and the book is empty.
    pub fn to_save(&self, tick: u32) -> Option<EffectsSave> {
        let save = EffectsSave::capture(&self.active, &self.book, tick);
        (!save.is_empty()).then_some(save)
    }

    /// A loaded character's effects at fixed tick `now`, and the modifiers its active set holds
    /// ([`sf_effects::reregister`]): the content applies the owner's to its sheet while the sheet
    /// is still in building mode, before it settles (stats.md "Saves", load order), and sends the
    /// rest (an absorb's caster side) as [`StatCommand`]s ([`stat_commands`]). Drift is warned.
    pub fn restore(
        owner: ActorRef,
        save: EffectsSave,
        tables: LoadTables<'_>,
        now: u32,
        ids: &mut EffectIdAlloc,
    ) -> (Self, Vec<(StatOwner, StatOp, Cause)>) {
        let (active, book, report) = save.restore(tables.defs, tables.sources, now, ids);
        if !report.is_empty() {
            warn!(
                "effects: {owner:?}: dropped effects {:?} and book sources {:?}, unknown to this mod list",
                report.dropped_effects, report.dropped_sources
            );
        }
        let mut ops = Vec::new();
        sf_effects::reregister(tables.defs, tables.stats, &active, owner, now, &mut ops);
        (
            Self {
                owner,
                active,
                book,
                tags: Vec::new(),
            },
            ops,
        )
    }
}

/// The constant sources of what a character wears. The content keeps it equal to the worn items, on the entity with
/// [`Effects`] and before [`EffectSystems::Commands`]; the effects follow ([`wear`]). Empty: none, and running ones end.
#[derive(Component, Clone, Debug, Default, PartialEq)]
#[require(WornStarted)]
pub struct WornSources(pub Vec<WornSource>);

/// `sf_effects::worn_ops`' memory; forgotten when the character's [`Effects`] are replaced (a load, a new character).
#[derive(Component, Clone, Debug, Default, PartialEq)]
pub struct WornStarted(Vec<SourceRef>);

/// The tables a restore reads.
#[derive(Clone, Copy, Debug)]
pub struct LoadTables<'a> {
    pub defs: &'a EffectTable,
    pub sources: &'a SourceTable,
    pub stats: &'a sf_stats_bevy::sf_stats::StatTable,
}

/// Ops for one character's effects (net rule 2: the host turns validated intents into these).
/// Run on the next fixed tick in write order.
#[derive(Message, Clone, Debug, PartialEq)]
pub struct EffectCommand {
    pub target: ActorRef,
    pub ops: Vec<EffectOp>,
}

impl EffectCommand {
    pub fn new(target: ActorRef, ops: Vec<EffectOp>) -> Self {
        Self { target, ops }
    }

    /// The commands no fixed tick has run yet, in write order (it stands while a screen is open): a save keeps them.
    #[must_use]
    pub fn waiting(world: &World) -> Vec<Self> {
        let (Some(read), Some(all)) = (world.get_resource::<EffectCommandsRead>(), world.get_resource::<Messages<Self>>()) else { return Vec::new() };
        read.0.clone().read(all).cloned().collect()
    }
}

/// An effect event, published in [`EffectSystems::Out`].
#[derive(Message, Clone, Debug, PartialEq)]
pub struct EffectMessage(pub EffectEvent);

/// Work for the game's handlers (`Request` effects, touch and target deliveries), published at
/// the end of [`EffectSystems::Tick`] for [`EffectSystems::Requests`].
#[derive(Message, Clone, Debug, PartialEq)]
pub struct EffectRequestMessage(pub EffectRequest);

/// The step's output waiting for [`EffectSystems::Out`] (stat ops, events) and the end of
/// [`EffectSystems::Tick`] (requests), in production order.
#[derive(Resource, Clone, Debug, Default)]
pub struct PendingEffectOut(pub EffectOut);

/// Owner → entity of every [`Effects`] (kept by observers). Two entities with one owner: the
/// later insert wins, with a warning.
#[derive(Resource, Clone, Debug, Default)]
pub struct EffectIndex(HashMap<ActorRef, Entity>);

impl EffectIndex {
    pub fn get(&self, owner: ActorRef) -> Option<Entity> {
        self.0.get(&owner).copied()
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// Whose sets have timed effects, in owner order, so that nobody asks everybody. Every such set is in it when
/// [`tick_sets`] comes; one that is timed no longer leaves it there. Kept wherever this crate puts a set on a character.
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
struct TimedEffects(BTreeSet<(ActorRef, Entity)>);

/// How far the fixed tick has read the [`EffectCommand`]s.
#[derive(Resource, Default)]
struct EffectCommandsRead(MessageCursor<EffectCommand>);

/// The effect sets in `FixedUpdate` (see the crate docs).
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EffectSystems {
    /// Run the [`EffectCommand`]s.
    Commands,
    /// Rates and expiries; publish requests.
    Tick,
    /// The game's request handlers.
    Requests,
    /// Stat ops out, [`EffectMessage`]s out.
    Out,
}

/// The effects layer, on top of `SfStatsPlugin` (added if missing). The content inserts
/// [`EffectTableRes`] and orders [`EffectSystems::Commands`] after its cast release and strikes.
pub struct SfEffectsPlugin;

impl Plugin for SfEffectsPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<sf_stats_bevy::SfStatsPlugin>() {
            app.add_plugins(sf_stats_bevy::SfStatsPlugin);
        }
        bind_limits(app);
        app.init_resource::<SourceTableRes>()
            .init_resource::<EffectRulesRes>()
            .init_resource::<EffectIds>()
            .init_resource::<EffectClock>()
            .init_resource::<EffectIndex>()
            .init_resource::<PendingEffectOut>()
            .init_resource::<EffectCommandsRead>()
            .init_resource::<ActiveCasts>()
            .init_resource::<TimedEffects>()
            .add_message::<EffectCommand>()
            .add_message::<EffectMessage>()
            .add_message::<EffectRequestMessage>()
            .add_observer(index_insert)
            .add_observer(index_discard)
            .add_observer(forget_worn)
            .add_observer(magic::forget)
            .add_observer(note_running)
            .add_observer(drop_running)
            .add_message::<CastCommand>()
            .add_message::<CastStepMessage>()
            .add_message::<TriggerFactMessage>()
            .configure_sets(
                FixedUpdate,
                (
                    EffectSystems::Commands,
                    EffectSystems::Tick,
                    EffectSystems::Requests,
                    EffectSystems::Out,
                )
                    .chain()
                    .before(StatSystems::Apply),
            )
            // `end_failed_holds` and `publish_requests` go over an empty list at rest: a condition costs the same.
            .add_systems(
                FixedUpdate,
                (
                    wear.run_if(worn_changed),
                    magic::run_casts.run_if(magic::casts_wait),
                    run_commands.run_if(commands_wait),
                    magic::end_failed_holds,
                    magic::run_triggers.run_if(magic::triggers_wait),
                )
                    .chain()
                    .in_set(EffectSystems::Commands),
            )
            .add_systems(
                FixedUpdate,
                (tick_sets.run_if(any_timed), publish_requests)
                    .chain()
                    .in_set(EffectSystems::Tick),
            )
            .add_systems(FixedUpdate, publish.run_if(output_waits).in_set(EffectSystems::Out));
    }
}

fn index_insert(
    insert: On<Insert<Effects>>,
    effects: Query<&Effects>,
    mut index: ResMut<EffectIndex>,
) {
    let Ok(fx) = effects.get(insert.entity) else {
        return;
    };
    if let Some(old) = index.0.insert(fx.owner, insert.entity)
        && old != insert.entity
    {
        warn!(
            "effects: {:?} is on {old} and {}; the later wins",
            fx.owner, insert.entity
        );
    }
}

fn index_discard(
    replace: On<Discard<Effects>>,
    effects: Query<&Effects>,
    mut index: ResMut<EffectIndex>,
) {
    let Ok(fx) = effects.get(replace.entity) else {
        return;
    };
    if index.0.get(&fx.owner) == Some(&replace.entity) {
        index.0.remove(&fx.owner);
    }
}

/// What already runs under new [`Effects`], those of a parked character included.
fn note_running(
    insert: On<Insert<Effects>>,
    all: Query<(&Effects, Option<&Casts>), Allow<Disabled>>,
    mut timed: ResMut<TimedEffects>,
    mut casts: ResMut<ActiveCasts>,
) {
    let Ok((fx, casting)) = all.get(insert.entity) else { return };
    if fx.active.is_timed() {
        timed.0.insert((fx.owner, insert.entity));
    }
    if casting.is_some_and(|c| c.clock.is_some()) {
        casts.0.insert((fx.owner, insert.entity));
    }
}

/// Without [`Effects`] nothing runs.
fn drop_running(
    gone: On<Discard<Effects>>,
    all: Query<&Effects, Allow<Disabled>>,
    mut timed: ResMut<TimedEffects>,
    mut casts: ResMut<ActiveCasts>,
) {
    if let Ok(fx) = all.get(gone.entity) {
        timed.0.remove(&(fx.owner, gone.entity));
        casts.0.remove(&(fx.owner, gone.entity));
    }
}

fn forget_worn(insert: On<Insert<Effects>>, mut started: Query<&mut WornStarted>) {
    if let Ok(mut started) = started.get_mut(insert.entity) {
        started.0.clear();
    }
}

/// Somebody who may wear something, whose effects or worn list changed.
type WornNews = (With<WornSources>, Or<(Changed<Effects>, Changed<WornSources>)>);

/// [`wear`] would find something new: the effects or the worn list of somebody changed since it last ran. What it
/// cannot see to now is owed: without the tables, or while the wearer is parked with its place.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn worn_changed(
    defs: Option<Res<EffectTableRes>>,
    stats: Option<Res<StatTableRes>>,
    changed: Query<(), WornNews>,
    parked: Query<(), (With<WornSources>, With<Disabled>)>,
    mut owed: Local<bool>,
) -> bool {
    let parked = !parked.is_empty();
    let due = *owed || parked || !changed.is_empty();
    let runs = due && defs.is_some() && stats.is_some();
    *owed = parked || (due && !runs);
    runs
}

/// Starts and ends constant sources so they equal [`WornSources`] (`sf_effects::worn_ops`), as this tick's commands.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn wear(tables: Tables, mut worn: Query<(&Effects, &WornSources, &mut WornStarted)>, mut out: MessageWriter<EffectCommand>) {
    if tables.defs.is_none() || tables.stats.is_none() {
        return;
    }
    for (fx, worn, mut started) in &mut worn {
        let ops = sf_effects::worn_ops(&fx.active, &worn.0, &mut started.0, fx.owner, tables.tick.0);
        if !ops.is_empty() {
            out.write(EffectCommand::new(fx.owner, ops));
        }
    }
}

/// What the systems read: the tables and rules (if the content set them up), the tick, its
/// length and the world clock.
#[derive(bevy_ecs::system::SystemParam)]
pub(crate) struct Tables<'w> {
    defs: Option<Res<'w, EffectTableRes>>,
    stats: Option<Res<'w, StatTableRes>>,
    sources: Res<'w, SourceTableRes>,
    rules: Res<'w, EffectRulesRes>,
    tick: Res<'w, StatTick>,
    time: Res<'w, Time>,
    clock: Res<'w, EffectClock>,
}

fn commands_wait(commands: Res<Messages<EffectCommand>>, read: Res<EffectCommandsRead>) -> bool {
    !read.0.is_empty(&commands)
}

#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
fn run_commands(
    tables: Tables,
    index: Res<EffectIndex>,
    mut ids: ResMut<EffectIds>,
    commands: Res<Messages<EffectCommand>>,
    mut read: ResMut<EffectCommandsRead>,
    mut effects: Query<(&mut Effects, Option<&Stats>)>,
    mut pending: ResMut<PendingEffectOut>,
    mut timed: ResMut<TimedEffects>,
) {
    let (Some(defs), Some(stats)) = (&tables.defs, &tables.stats) else {
        read.0.clear(&commands);
        return;
    };
    let (tick, dt) = (tables.tick.0, tables.time.delta_secs());
    for c in read.0.read(&commands) {
        let entity = index.get(c.target);
        // The target's set and book leave the component for the step, so that the step may ask about others.
        let Some((mut active, mut book)) = entity
            .and_then(|e| effects.get_mut(e).ok())
            .map(|(mut fx, _)| (std::mem::take(&mut fx.active), std::mem::take(&mut fx.book)))
        else {
            warn!(
                "effects: command for {:?}, which has no effects; dropped",
                c.target
            );
            continue;
        };
        {
            let body = |who: ActorRef| {
                let (fx, sheet) = effects.get(index.get(who)?).ok()?;
                Some(Body { sheet: sheet.map(|s| s.view(&stats.0)), tags: &fx.tags, active: &fx.active })
            };
            let me = body(c.target);
            let env = EffectEnv {
                tags: me.map_or(&[], |b| b.tags),
                others: &body,
                ..EffectEnv::new(
                    &defs.0,
                    &stats.0,
                    &tables.sources.0,
                    &tables.rules.0,
                    me.and_then(|b| b.sheet),
                    tables.clock.0,
                )
            };
            let mut ctx = EffectCtx {
                target: c.target,
                tick,
                dt,
                ids: &mut ids.0,
            };
            sf_effects::apply_book(&env, &mut active, &mut book, &c.ops, &mut ctx, &mut pending.0);
        }
        if let Some(e) = entity
            && let Ok((mut fx, _)) = effects.get_mut(e)
        {
            if active.is_timed() {
                timed.0.insert((fx.owner, e));
            }
            (fx.active, fx.book) = (active, book);
        }
    }
}

fn any_timed(timed: Res<TimedEffects>) -> bool {
    !timed.0.is_empty()
}

/// One fixed tick on every set with timed effects, in owner order. `pub(crate)` for the
/// measurement test.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn tick_sets(
    tables: Tables,
    mut ids: ResMut<EffectIds>,
    mut effects: Query<&mut Effects>,
    mut pending: ResMut<PendingEffectOut>,
    mut timed: ResMut<TimedEffects>,
) {
    let (Some(defs), Some(stats)) = (&tables.defs, &tables.stats) else {
        return;
    };
    let (tick, dt) = (tables.tick.0, tables.time.delta_secs());
    timed.0.retain(|&(owner, e)| {
        // Parked with its place: its time stands and goes on when it is back.
        let Ok(mut fx) = effects.get_mut(e) else {
            return true;
        };
        // Read first: a set without timed effects is not marked as changed.
        if !fx.active.is_timed() {
            return false;
        }
        let ctx = EffectCtx {
            target: owner,
            tick,
            dt,
            ids: &mut ids.0,
        };
        sf_effects::tick(&defs.0, &stats.0, &mut fx.active, &ctx, &mut pending.0);
        fx.active.is_timed()
    });
}

fn publish_requests(
    mut pending: ResMut<PendingEffectOut>,
    mut out: MessageWriter<EffectRequestMessage>,
) {
    out.write_batch(pending.0.requests.drain(..).map(EffectRequestMessage));
}

fn output_waits(pending: Res<PendingEffectOut>) -> bool {
    !pending.0.stat_ops.is_empty() || !pending.0.events.is_empty()
}

fn publish(
    mut pending: ResMut<PendingEffectOut>,
    mut stat_out: MessageWriter<StatCommand>,
    mut out: MessageWriter<EffectMessage>,
) {
    stat_out.write_batch(stat_commands(pending.0.stat_ops.drain(..)));
    out.write_batch(pending.0.events.drain(..).map(EffectMessage));
}

/// The step's stat ops as `StatCommand`s, in order: one command per run of ops with the same
/// owner and cause (one effect's start, tick or end), so each lands atomically (stats.md
/// "Operations") and carries its effect's `SourceId`.
pub fn stat_commands(
    ops: impl IntoIterator<Item = (StatOwner, StatOp, Cause)>,
) -> Vec<StatCommand> {
    let mut out: Vec<StatCommand> = Vec::new();
    for (owner, op, cause) in ops {
        match out.last_mut() {
            Some(last)
                if last.owner == owner
                    && last.cause == cause.kind
                    && last.source == cause.source =>
            {
                last.ops.push(op);
            }
            _ => out.push(StatCommand {
                owner,
                cause: cause.kind,
                source: cause.source,
                ops: vec![op],
            }),
        }
    }
    out
}
