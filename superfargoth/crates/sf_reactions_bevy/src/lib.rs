//! The world reacts to magic (`superfargoth/docs/specs/reacting-world.md`): the Bevy side of
//! [`sf_effects::WorldRules`]. Which state meets which is content; here is only who is reached.
//!
//! - **Carriers** ([`Reacts`]): a thing, a character's body, a place on the ground. The host says what each is made of.
//! - **[`Stimulus`]**: tags arrive at a place (a spell strikes). They meet every carrier within the radius, from outline to
//!   outline (upright cylinders). A strike that meets no thing and no patch, with ground under it that would take a state, makes a
//!   **patch**: a carrier that is ground and goes when it carries nothing. At most `magic.world.patches_max`, the oldest goes.
//! - **Growth** ([`Turf`], [`turf`]): where grass grows, what arrives makes **cells** of it: fire goes over a meadow.
//! - **Time**: only carriers in [`Awake`] are ticked: whose states end, give off or pulse. What a state gives off meets the
//!   others near its carrier, never the carrier itself, and makes no patch but cells.
//! - **Characters** ([`Reacts::owner`]): a pulse is an [`EffectCommand`] on the owner, and the tags of the states that run
//!   are in its [`Effects::tags`], so conditions can ask for them.
//! - **Grip** ([`hold`]): a body on the ground within a slippery patch gets its [`MoverParams::grip`], and 1 again after.
//! - **Pace** ([`hold`]): a body moves as fast as the states it carries let it ([`MoverParams::pace`]).
//! - **Rain** ([`Rain`]): every `magic.world.rain_every_s`, `weather.rain` meets the carriers it would change, if nothing is over them.
//! - **Water** ([`Bathed`]): whoever stands or swims in it is met by `place.water`, while that would change something.
//! - **Seen**: a state's `fx` is a [`StandingFx`] on a child of the carrier.
//! - **One alone** ([`Told`]): a host's verb or lamp; what changed on whom, and whom a state wears down, is told back
//!   ([`StatesChanged`], [`Worn`]). `sf_burning_things_bevy` ties both to usable objects.
//! - **Off** (`magic.world.enabled`), new rules or [`StartOver`]: every carrier is as at the start, patches are gone. States are
//!   not saved.
//!
//! Only what is in the active worldspace meets anything. Nothing runs while nothing is awake, arrives or rains.
//!
//! [`MoverParams::grip`]: sf_controller::MoverParams::grip
//! [`MoverParams::pace`]: sf_controller::MoverParams::pace

use std::collections::{BTreeSet, VecDeque};
use std::marker::PhantomData;

use bevy_app::prelude::*;
use bevy_camera::visibility::Visibility;
use bevy_ecs::entity::EntityIndexSet;
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_math::{Quat, Vec3};
use bevy_time::Time;
use bevy_transform::components::Transform;
use sf_action_bevy::ActionBody;
use sf_controller::{GroundProbe, Locomotion, ProbeQuery, ground_at};
use sf_controller_bevy::Mover;
use sf_coords::WorldPos;
use sf_effects::{ActorRef, GROUND, StateData, Tag, WorldRules, WorldStates, pulse_op};
use sf_effects_bevy::{EffectCommand, EffectIndex, Effects};
use sf_fx::{FxSource, StandingFx};
use sf_records::RecordId;
use sf_stats_bevy::StatTick;
use sf_tunables_bevy::TunablesAppExt;
use sf_world_bevy::{ActiveWorldspace, WorldPosOf, WorldspaceId, WorldspaceRegistry, to_grid};

mod settings;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_turf;
mod turf;

pub use settings::{ENABLED, PATCHES_MAX, RAIN_EVERY_S, ReactionSettings, SKY_M, TOUCH_M, TUNABLES, TURF_CELL_M, TURF_CELLS_MAX};
pub use turf::{CellKey, Growth, Turf, TurfCell};

/// The tag that arrives with rain; like [`GROUND`] a word between the code and the records.
pub const RAIN: &str = "weather.rain";
/// The tag that arrives at whoever is in the water.
pub const WATER: &str = "place.water";

/// How high over the ground a patch still counts, meters.
// tunables: const (error handling: feet hover a little over the ground they stand on)
const PATCH_HEIGHT_M: f32 = 0.25;
/// Over a carrier's top, where the look at the sky starts, meters.
// tunables: const (numeric: clear of its own surface)
const CLEAR_M: f32 = 0.05;

/// Something states can run on: an upright cylinder.
#[derive(Component, Clone, Debug, PartialEq)]
#[require(Carrying)]
pub struct Reacts {
    /// What it is; the tag of a state makes that its rest state.
    pub own: Vec<Tag>,
    pub radius: f32,
    pub height: f32,
    /// The middle of its foot in the space of its entity; a body's stands where its mover does.
    pub foot: Vec3,
    /// Whose effects a pulse lands on.
    pub owner: Option<ActorRef>,
}

impl Reacts {
    fn is_ground(&self) -> bool {
        self.own.iter().any(|t| t.as_str() == GROUND)
    }
}

/// What runs on a [`Reacts`].
#[derive(Component, Clone, Debug, Default)]
pub struct Carrying {
    states: WorldStates,
    /// What is shown of them, by state.
    shown: Vec<(usize, Entity)>,
    /// The tags its owner has from here.
    told: Vec<Tag>,
}

impl Carrying {
    #[must_use]
    pub fn states(&self) -> &WorldStates {
        &self.states
    }
}

/// A piece of ground that carries a state, and is gone without one.
#[derive(Component, Clone, Copy, Debug)]
pub struct Patch;

/// `tags` arrive at `at`.
#[derive(Message, Clone, Debug, PartialEq)]
pub struct Stimulus {
    pub tags: Vec<Tag>,
    pub at: WorldPos,
    /// Meters; less than `magic.world.touch_m` counts as that.
    pub radius: f32,
}

/// One carrier alone is told what it meets, or that a state runs on it or not.
#[derive(Message, Clone, Debug, PartialEq)]
pub struct Told {
    pub who: Entity,
    pub what: Tell,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Tell {
    /// These tags arrive.
    Meets(Vec<Tag>),
    /// The state at this place in the rules starts (true) or ends.
    Set(usize, bool),
}

/// Another set of states runs on `who` than before.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct StatesChanged {
    pub who: Entity,
    /// Everything started over, was switched on or off: nothing happened to it.
    pub anew: bool,
}

/// The state at `state` in the rules wears `who` down now (`harms` of its record).
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Worn {
    pub who: Entity,
    pub state: usize,
}

/// Everything is as at the start.
#[derive(Message, Clone, Copy, Debug, Default)]
pub struct StartOver;

/// How hard it rains, 0: not at all. The host's.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct Rain(pub f32);

/// The carriers that are in the world's water, however deep. The host's: written only when it changes, that wakes the step.
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub struct Bathed(pub EntityIndexSet);

/// The states and reactions of the content. The host's.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct WorldRulesRes(pub WorldRules);

/// A slippery patch: where, how wide, how slippery.
type Slippery = (WorldPos, f32, f32);

/// What has something to do.
#[derive(Resource, Clone, Debug, Default)]
pub struct Awake {
    /// Carriers with a state that time does something to.
    carriers: BTreeSet<Entity>,
    /// Oldest first.
    patches: VecDeque<Entity>,
    cells: turf::Cells,
    slippery: Vec<Slippery>,
    /// Ground changed, came or went: `slippery` is to be read again.
    ground: bool,
    /// Some body has less than full grip or pace from here, or is about to.
    slips: bool,
    /// Until rain is looked at again, seconds.
    rain_in_s: f32,
}

impl Awake {
    /// How many carriers are ticked.
    #[must_use]
    pub fn carriers(&self) -> usize {
        self.carriers.len()
    }

    #[must_use]
    pub fn patches(&self) -> usize {
        self.patches.len()
    }

    /// How many cells of growing ground carry a state.
    #[must_use]
    pub fn cells(&self) -> usize {
        self.cells.len()
    }
}

/// Runs in `FixedUpdate`; the host orders it behind what writes [`Stimulus`].
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ReactionSystems;

/// The reactions against the ground probe `G`, on top of `SfEffectsPlugin`.
pub struct SfReactionsPlugin<G> {
    _ground: PhantomData<fn() -> G>,
}

impl<G> Default for SfReactionsPlugin<G> {
    fn default() -> Self {
        Self { _ground: PhantomData }
    }
}

impl<G: GroundProbe + Resource> Plugin for SfReactionsPlugin<G> {
    fn build(&self, app: &mut App) {
        app.init_resource::<ReactionSettings>()
            .init_resource::<WorldRulesRes>()
            .init_resource::<WorldspaceRegistry>()
            .init_resource::<ActiveWorldspace>()
            .init_resource::<Awake>()
            .init_resource::<Rain>()
            .init_resource::<Bathed>()
            .add_message::<Stimulus>()
            .add_message::<StartOver>()
            .add_message::<Told>()
            .add_message::<StatesChanged>()
            .add_message::<Worn>()
            .add_message::<EffectCommand>()
            .add_observer(come)
            .add_observer(leave)
            .add_systems(FixedUpdate, (step::<G>.run_if(anything_to_do), hold.run_if(anyone_slips)).chain().in_set(ReactionSystems));
        let _ = app.add_tunable(&ENABLED).bind_resource(|s: &mut ReactionSettings, v| s.enabled = v);
        let _ = app.add_tunable(&TOUCH_M).bind_resource(|s: &mut ReactionSettings, v| s.touch_m = v);
        let _ = app.add_tunable(&PATCHES_MAX).bind_resource(|s: &mut ReactionSettings, v| s.patches_max = v);
        let _ = app.add_tunable(&TURF_CELL_M).bind_resource(|s: &mut ReactionSettings, v| s.turf_cell_m = v);
        let _ = app.add_tunable(&TURF_CELLS_MAX).bind_resource(|s: &mut ReactionSettings, v| s.turf_cells_max = v);
        let _ = app.add_tunable(&RAIN_EVERY_S).bind_resource(|s: &mut ReactionSettings, v| s.rain_every_s = v);
        let _ = app.add_tunable(&SKY_M).bind_resource(|s: &mut ReactionSettings, v| s.sky_m = v);
    }
}

/// What was written to the reactions.
type Asked<'w> = (Res<'w, Messages<Stimulus>>, Res<'w, Messages<StartOver>>, Res<'w, Messages<Told>>);

#[allow(clippy::needless_pass_by_value)] // system parameters
fn anything_to_do(
    (settings, rules, active): (Res<ReactionSettings>, Res<WorldRulesRes>, Res<ActiveWorldspace>),
    awake: Res<Awake>,
    (rain, bathed): (Res<Rain>, Res<Bathed>),
    (stimuli, over, told_one): Asked,
) -> bool {
    let told = settings.is_changed() || rules.is_changed() || !over.is_empty();
    let world = active.is_changed() || !awake.carriers.is_empty() || awake.ground || bathed.is_changed() || rain.0 > 0.0;
    told || settings.enabled && (world || !stimuli.is_empty() || !told_one.is_empty())
}

#[allow(clippy::needless_pass_by_value)] // system parameters
fn anyone_slips(awake: Res<Awake>) -> bool {
    awake.slips || !awake.slippery.is_empty()
}

/// A carrier came: it is at rest. A patch brings its states along.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn come(
    insert: On<Insert<Reacts>>,
    settings: Res<ReactionSettings>,
    rules: Res<WorldRulesRes>,
    mut carriers: Query<(&Reacts, &mut Carrying, Has<Patch>)>,
    mut awake: ResMut<Awake>,
) {
    let Ok((reacts, mut carrying, patch)) = carriers.get_mut(insert.entity) else { return };
    if !patch {
        carrying.states = rules.0.carrier(&reacts.own);
    }
    if settings.enabled && rules.0.is_busy(&carrying.states) {
        awake.carriers.insert(insert.entity);
    }
    awake.ground |= reacts.is_ground();
}

#[allow(clippy::needless_pass_by_value)] // system parameters
fn leave(remove: On<Remove<Reacts>>, carriers: Query<(&Reacts, Option<&TurfCell>)>, mut awake: ResMut<Awake>) {
    awake.carriers.remove(&remove.entity);
    awake.patches.retain(|p| *p != remove.entity);
    let Ok((reacts, cell)) = carriers.get(remove.entity) else { return };
    awake.ground |= reacts.is_ground();
    if let Some(TurfCell(key)) = cell {
        awake.cells.remove(*key, remove.entity);
    }
}

/// Tags on their way to whoever is near.
struct Arrives {
    tags: Vec<Tag>,
    at: WorldPos,
    radius: f32,
    height: f32,
    reach: f32,
    /// Whose state gave them off; `None`: a strike.
    from: Option<Entity>,
}

/// A carrier in the active worldspace.
struct Near {
    entity: Entity,
    at: WorldPos,
    radius: f32,
    height: f32,
    body: bool,
}

impl Near {
    /// From outline to outline, meters.
    fn gap(&self, a: &Arrives) -> f32 {
        let d = a.at.delta_f32(self.at);
        let flat = (d.x.hypot(d.z) - a.radius - self.radius).max(0.0);
        let up = (d.y - a.height).max(-d.y - self.height).max(0.0);
        flat.hypot(up)
    }
}

type Bodies = (Option<&'static Mover>, Option<&'static ActionBody>);

/// Where the carriers are.
#[derive(SystemParam)]
struct Places<'w, 's> {
    active: Res<'w, ActiveWorldspace>,
    at: WorldPosOf<'w, 's>,
    bodies: Query<'w, 's, Bodies>,
}

impl Places<'_, '_> {
    /// Whether it is where the player is; whoever has no worldspace of its own is.
    fn here(&self, entity: Entity) -> bool {
        self.active.0.as_ref().is_none_or(|a| self.at.worldspace(entity).is_none_or(|w| w == *a))
    }

    fn near(&self, entity: Entity, reacts: &Reacts) -> Option<Near> {
        if !self.here(entity) {
            return None;
        }
        let body = self.bodies.get(entity).ok().and_then(|(m, a)| a.map(|a| a.loco.position).or_else(|| m.map(|m| m.loco.position)));
        // A thing may be turned; its foot is in its own space.
        let at = body.or_else(|| self.at.get(entity).map(|at| at.offset(reacts.foot)))?;
        Some(Near { entity, at, radius: reacts.radius, height: reacts.height, body: body.is_some() })
    }
}

/// What a step reads besides the carriers.
#[derive(SystemParam)]
struct Says<'w, 's> {
    settings: Res<'w, ReactionSettings>,
    rules: Res<'w, WorldRulesRes>,
    rain: Res<'w, Rain>,
    bathed: Res<'w, Bathed>,
    time: Res<'w, Time>,
    tick: Option<Res<'w, StatTick>>,
    stimuli: MessageReader<'w, 's, Stimulus>,
    over: MessageReader<'w, 's, StartOver>,
    told: MessageReader<'w, 's, Told>,
    changed: MessageWriter<'w, StatesChanged>,
    worn: MessageWriter<'w, Worn>,
}

/// One tick: time, rain, what arrives, then what changed is told and shown.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments, clippy::too_many_lines)] // system parameters; one tick in its order
fn step<G: GroundProbe + Resource>(
    mut commands: Commands,
    mut says: Says,
    (ground, turf): (Option<Res<G>>, Option<Res<Turf>>),
    places: Places,
    mut registry: ResMut<WorldspaceRegistry>,
    mut awake: ResMut<Awake>,
    mut carriers: Query<(Entity, &Reacts, &mut Carrying, Has<Patch>)>,
    (index, mut effects): (Option<Res<EffectIndex>>, Query<&mut Effects>),
    mut out: MessageWriter<EffectCommand>,
) {
    let (settings, rules) = (*says.settings, &says.rules.0);
    let awake = &mut *awake;
    let mut changed: BTreeSet<Entity> = BTreeSet::new();
    let anew = says.over.read().count() > 0 || says.rules.is_changed() || (says.settings.is_changed() && (!settings.enabled || awake.carriers.is_empty()));
    if anew {
        awake.carriers.clear();
        awake.cells.clear();
        for (entity, reacts, mut carrying, patch) in &mut carriers {
            // What is shown is named by the old rules' states.
            for (_, look) in carrying.shown.drain(..) {
                commands.entity(look).try_despawn();
            }
            if patch {
                commands.entity(entity).try_despawn();
                carrying.states = WorldStates::default();
                continue;
            }
            carrying.states = rules.carrier(&reacts.own);
            changed.insert(entity);
            if rules.is_busy(&carrying.states) {
                awake.carriers.insert(entity);
            }
        }
        awake.ground = true;
    }
    says.changed.write_batch(changed.iter().map(|who| StatesChanged { who: *who, anew: true }));
    if !settings.enabled {
        says.stimuli.clear();
        says.told.clear();
        awake.carriers.clear();
        awake.slippery.clear();
        awake.ground = false;
        // Nothing runs and nothing is shown.
        for entity in changed {
            if let Ok((_, reacts, mut carrying, _)) = carriers.get_mut(entity) {
                carrying.states.reset();
                tell(&mut carrying, reacts.owner, Vec::new(), index.as_deref(), &mut effects);
            }
        }
        return;
    }

    // What was only put back is told already.
    let anew = std::mem::take(&mut changed);
    for Told { who, what } in says.told.read() {
        let Ok((entity, _, mut carrying, _)) = carriers.get_mut(*who) else { continue };
        let other = match what {
            Tell::Meets(tags) => rules.meet(&mut carrying.states, tags),
            Tell::Set(state, on) => rules.set(&mut carrying.states, *state, *on),
        };
        if other {
            changed.insert(entity);
        }
        if rules.is_busy(&carrying.states) {
            awake.carriers.insert(entity);
        }
    }
    let dt = says.time.delta_secs();
    let mut arrives: Vec<Arrives> =
        says.stimuli.read().map(|s| Arrives { tags: s.tags.clone(), at: s.at, radius: 0.0, height: 0.0, reach: s.radius.max(settings.touch_m), from: None }).collect();
    for entity in std::mem::take(&mut awake.carriers) {
        let Ok((_, reacts, mut carrying, _)) = carriers.get_mut(entity) else { continue };
        let ticked = rules.tick(&mut carrying.states, dt);
        if ticked.changed {
            changed.insert(entity);
        }
        if rules.is_busy(&carrying.states) {
            awake.carriers.insert(entity);
        }
        says.worn.write_batch(ticked.harms.iter().map(|state| Worn { who: entity, state: *state }));
        if let Some(owner) = reacts.owner {
            let spells = ticked.pulses.iter().filter_map(|s| rules.state(*s).pulse.as_ref());
            let tick = says.tick.as_ref().map_or(0, |t| t.0);
            out.write_batch(spells.map(|p| EffectCommand::new(owner, vec![pulse_op(owner, &p.spell, tick)])));
        }
        let off: Vec<_> = ticked.gives_off.iter().filter_map(|s| rules.state(*s).gives_off.as_ref()).collect();
        if let Some(near) = (!off.is_empty()).then(|| places.near(entity, reacts)).flatten() {
            arrives.extend(off.into_iter().map(|g| Arrives {
                tags: g.tags.clone(),
                at: near.at,
                radius: near.radius,
                height: near.height,
                reach: g.reach_m,
                from: Some(entity),
            }));
        }
    }

    let probe = ground.as_deref();
    let mut rains = false;
    if says.rain.0 > 0.0 {
        awake.rain_in_s -= dt;
        rains = awake.rain_in_s <= 0.0;
        if rains {
            awake.rain_in_s = settings.rain_every_s;
        }
    }
    if rains || !arrives.is_empty() {
        let near: Vec<Near> = carriers.iter().filter_map(|(entity, reacts, ..)| places.near(entity, reacts)).collect();
        let mut met: Vec<(usize, &[Tag])> = Vec::new();
        let rain = [Tag::new(RAIN)];
        if rains {
            // Only who would change asks for a look at the sky.
            let open = |n: &Near| {
                let top = n.at.offset(Vec3::Y * (n.height + CLEAR_M));
                probe.is_none_or(|p| p.probe_one(ProbeQuery::ray(top, Vec3::Y, settings.sky_m)).is_none())
            };
            let would = |n: &Near| carriers.get(n.entity).is_ok_and(|(_, _, c, _)| rules.would_change(&c.states, &rain));
            met.extend(near.iter().enumerate().filter(|(_, n)| would(n) && open(n)).map(|(i, _)| (i, &rain[..])));
        }
        for a in &arrives {
            let reached = near.iter().enumerate().filter(|(_, n)| a.from != Some(n.entity) && n.gap(a) <= a.reach).map(|(i, _)| i);
            let before = met.len();
            met.extend(reached.map(|i| (i, &a.tags[..])));
            // What grows catches under things and bodies too.
            let room = usize::try_from(settings.turf_cells_max).unwrap_or(0).saturating_sub(awake.cells.len());
            let caught = turf.as_ref().zip(places.active.0.as_ref()).map(|(turf, ws)| {
                (ws, awake.cells.caught(turf, rules, &a.tags, (a.at, a.radius + a.reach), settings.turf_cell_m, room))
            });
            let grows = caught.as_ref().is_some_and(|(_, cells)| !cells.is_empty());
            for (ws, new) in caught.into_iter().flat_map(|(ws, cells)| cells.into_iter().map(move |c| (ws, c))) {
                let reacts = Reacts { own: new.own, radius: settings.turf_cell_m / 2.0, height: PATCH_HEIGHT_M, foot: Vec3::ZERO, owner: None };
                let cell = lay(&mut commands, &mut registry, (ws, new.at), reacts, new.states, rules);
                commands.entity(cell).insert(TurfCell(new.key));
                awake.cells.insert(new.key, cell);
            }
            // Bodies do not cover the ground, things and patches do.
            let bare = !grows && a.from.is_none() && met[before..].iter().all(|(i, _)| near[*i].body);
            let on = bare.then(|| probe.and_then(|p| ground_at(p, a.at))).flatten();
            let Some((at, ws)) = on.zip(places.active.0.as_ref()) else { continue };
            let own = vec![Tag::new(GROUND)];
            let mut states = rules.carrier(&own);
            rules.meet(&mut states, &a.tags);
            let radius = states.running().map(|s| rules.state(s).patch_m).fold(0.0, f32::max);
            if radius > 0.0 {
                let reacts = Reacts { own, radius, height: PATCH_HEIGHT_M, foot: Vec3::ZERO, owner: None };
                awake.patches.push_back(lay(&mut commands, &mut registry, (ws, at), reacts, states, rules));
            }
        }
        for (i, tags) in met {
            let Ok((entity, _, mut carrying, _)) = carriers.get_mut(near[i].entity) else { continue };
            if rules.meet(&mut carrying.states, tags) {
                changed.insert(entity);
            }
            if rules.is_busy(&carrying.states) {
                awake.carriers.insert(entity);
            }
        }
    }
    // After what arrives, so nobody is alight in the water. One of whom nothing changes is not awake for it.
    let water = [Tag::new(WATER)];
    for bather in &says.bathed.0 {
        let Ok((entity, _, mut carrying, _)) = carriers.get_mut(*bather) else { continue };
        if places.here(entity) && rules.would_change(&carrying.states, &water) {
            rules.meet(&mut carrying.states, &water);
            changed.insert(entity);
            if rules.is_busy(&carrying.states) {
                awake.carriers.insert(entity);
            }
        }
    }
    while awake.patches.len() > usize::try_from(settings.patches_max).unwrap_or(0) {
        let Some(oldest) = awake.patches.pop_front() else { break };
        commands.entity(oldest).try_despawn();
    }

    says.changed.write_batch(changed.iter().map(|who| StatesChanged { who: *who, anew: false }));
    changed.extend(anew);
    for entity in changed {
        let Ok((_, reacts, mut carrying, patch)) = carriers.get_mut(entity) else { continue };
        awake.ground |= reacts.is_ground();
        awake.slips |= rules.pace(&carrying.states) < 1.0;
        if patch && carrying.states.is_bare() {
            commands.entity(entity).try_despawn();
            continue;
        }
        let shown = std::mem::take(&mut carrying.shown);
        carrying.shown = show(&mut commands, entity, reacts, &carrying.states, rules, shown);
        let tags = carrying.states.running().map(|s| rules.state(s).tag.clone()).collect();
        tell(&mut carrying, reacts.owner, tags, index.as_deref(), &mut effects);
    }
    if awake.ground || places.active.is_changed() {
        awake.ground = false;
        let ground = carriers.iter().filter(|(_, reacts, ..)| reacts.is_ground());
        let slippery = ground.map(|(e, reacts, c, _)| (e, reacts, rules.grip(&c.states))).filter(|(.., grip)| *grip < 1.0);
        awake.slippery = slippery.filter_map(|(e, reacts, grip)| places.near(e, reacts).map(|n| (n.at, n.radius, grip))).collect();
    }
}

/// A piece of ground at `at` that carries `states`.
fn lay(commands: &mut Commands, registry: &mut WorldspaceRegistry, (ws, at): (&WorldspaceId, WorldPos), reacts: Reacts, states: WorldStates, rules: &WorldRules) -> Entity {
    let (cell, transform) = to_grid(at);
    let root = registry.ensure(commands, ws).root;
    let patch = commands.spawn((Patch, cell, transform, Visibility::Inherited, ChildOf(root))).id();
    let shown = show(commands, patch, &reacts, &states, rules, Vec::new());
    commands.entity(patch).insert((Carrying { states, shown, told: Vec::new() }, reacts));
    patch
}

/// The effects of the states that run on `carrier`, each a child of it; `shown`: those that are there.
fn show(commands: &mut Commands, carrier: Entity, reacts: &Reacts, states: &WorldStates, rules: &WorldRules, shown: Vec<(usize, Entity)>) -> Vec<(usize, Entity)> {
    let (mut now, gone): (Vec<_>, Vec<_>) = shown.into_iter().partition(|(state, _)| states.running().any(|s| s == *state));
    for (_, look) in gone {
        commands.entity(look).try_despawn();
    }
    for state in states.running() {
        let StateData { fx: Some(fx), fx_m, fx_up, .. } = rules.state(state) else { continue };
        if now.iter().any(|(s, _)| *s == state) {
            continue;
        }
        let size = if *fx_m > 0.0 { 2.0 * reacts.radius / fx_m } else { 1.0 };
        let look = StandingFx { effect: FxSource::Record(RecordId::new(fx)), offset: reacts.foot + Vec3::Y * (reacts.height * fx_up), turn: Quat::IDENTITY, size };
        now.push((state, commands.spawn((look, Transform::IDENTITY, Visibility::Inherited, ChildOf(carrier))).id()));
    }
    now
}

/// `tags` in place of those the owner had from here.
fn tell(carrying: &mut Carrying, owner: Option<ActorRef>, tags: Vec<Tag>, index: Option<&EffectIndex>, effects: &mut Query<&mut Effects>) {
    if carrying.told == tags {
        return;
    }
    let entity = owner.zip(index).and_then(|(owner, index)| index.get(owner));
    if let Some(mut fx) = entity.and_then(|e| effects.get_mut(e).ok()) {
        for old in &carrying.told {
            if let Some(at) = fx.tags.iter().position(|t| t == old) {
                fx.tags.remove(at);
            }
        }
        fx.tags.extend(tags.iter().cloned());
    }
    carrying.told = tags;
}

/// A body as [`hold`] takes it.
type Held = (Entity, Option<&'static Carrying>, Option<&'static mut Mover>, Option<&'static mut ActionBody>);

/// Grip and pace of a body nothing holds back.
// tunables: const (identity: no change)
const FREE: (f32, f32) = (1.0, 1.0);

/// Bodies on slippery ground get its grip, slowed ones their pace; the others move as ever.
#[allow(clippy::needless_pass_by_value, clippy::type_complexity)] // system parameters
fn hold(active: Res<ActiveWorldspace>, at: WorldPosOf, rules: Res<WorldRulesRes>, mut awake: ResMut<Awake>, mut bodies: Query<Held, Or<(With<Mover>, With<ActionBody>)>>) {
    let mut slips = false;
    for (entity, carrying, mover, action) in &mut bodies {
        let here = active.0.as_ref().is_none_or(|a| at.worldspace(entity).is_none_or(|w| w == *a));
        let pace = carrying.map_or(1.0, |c| rules.0.pace(&c.states));
        let grip = |loco: &Locomotion| {
            let on = |(at, radius, _): &&Slippery| {
                let d = at.delta_f32(loco.position);
                d.x.hypot(d.z) <= *radius && d.y.abs() <= PATCH_HEIGHT_M
            };
            if here && loco.grounded.is_some() { awake.slippery.iter().filter(on).map(|p| p.2).fold(1.0, f32::min) } else { 1.0 }
        };
        // Written only when it changes.
        if let Some(mut body) = mover {
            let to = (grip(&body.loco), pace);
            slips |= to != FREE;
            if (body.params.grip, body.params.pace) != to {
                (body.params.grip, body.params.pace) = to;
            }
        }
        if let Some(mut body) = action {
            let to = (grip(&body.loco), pace);
            slips |= to != FREE;
            if (body.params.grip, body.params.pace) != to {
                (body.params.grip, body.params.pace) = to;
            }
        }
    }
    awake.slips = slips;
}
