//! A schedule starts activities (LF-3, ai-schedules.md "Doing something at a place"): the brain's part of a `Do` window in
//! the game. What there is to do and choosing among it is the framework's ([`sf_ai::step_do`], [`sf_ai::place`]); what the
//! body does is the activity host's ([`crate::activity`], which performs the served directive's `doing`). This module
//! joins them.
//!
//! - **[`LifePlaces`]**: the kinds of place (records), the areas the game named and gave a kind, the group switches (no save
//!   section holds them yet). Filled by the game at load and on a records reload.
//! - **[`decide`]**, `FixedUpdate` after the schedule edges and before the directives serve: every actor with a dressed body
//!   whose served `Do` has something to decide ([`wants`]), in key order. Out of view (tier 0) nothing is decided. Who is at
//!   which offer ([`Crowd`]) is read off the stacks each time somebody decides: a load, an end or a despawn needs no
//!   bookkeeping.
//! - **Playable**: the offer table, one per animation asset, built when the first body of it decides and again when the
//!   records reload or `perform.stand_ins` changes.
//! - **Fillable**: the [`Stock`] of an area, counted when somebody asks: its slots this body can play (free: it could claim
//!   one, its own included), its things at rest that nobody holds and nobody else's activity has, and the landmarks in it
//!   (its lit fires). The things of the worldspace are gathered at most every `interact.activity.find_every_s`. A thing whose quantities already meet the activity's goal (an empty
//!   tankard) is not there for it ([`used_up`]).
//! - **Facts** of an offer's `when`: the hour ([`HOUR_FACT`]), and what the game knows of the actor ([`PersonFacts`]).
//! - **Reports**: [`ActivityInPlace`]: how long it stays is counted from then, not from the choice; one that wants nothing of
//!   the body is in place at once. [`ActivityOver`]: its goal reached, or it failed or did not start. Cut short
//!   or withdrawn is no report.
//!
//! Log, one info line each: `life: <hh:mm> <who> picks <offer> ...`, `... is at <offer> until ...`, `... is done with <offer> ...` (and why), and once per
//! window `... finds nothing to do ...` with the reason of every offer for its occasion. The activity's own lines
//! (`activity: ... starts with`, `is over`) come from its host.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Weak};

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_ecs::system::{StaticSystemParam, SystemParam};
use bevy_log::info;
use bevy_math::Vec3;
use bevy_time::prelude::*;
use sf_ai::place::{Area, Areas, Crowd, GroupSwitches, Here, No, OfferWorld, PlaceKinds, Want, survey};
use sf_ai::{DirectiveId, DirectiveKind, DirectiveStack, DoReport, DoSays, Doing, doing_of, step_do};
use sf_ai_bevy::{AiActor, AiDirectives, AiLogicalBody, AiScheduleSystems, AiSchedules, AiSlotSettings};
use sf_anim_bevy::{AnimAsset, Animator};
use sf_controller_bevy::{Dormant, Mover};
use sf_ids::clock::MS_PER_HOUR;
use sf_ids::{ActorKey, GameClock, GameInstant};
use sf_interaction_bevy::sf_interaction::life::{
    Activity, BaseAt, ClipAsk, FactKey, FactValue, Find, LifeTable, OfferTable, Props, SLOT_CLIPS, Playable, Stock, Thing, fillable, playable,
};
use sf_interaction_bevy::sf_interaction::object_use::{ObjectUseTable, UseLayer};
use sf_interaction_bevy::sf_interaction::{SlotUser, TagFilter, TagId, UserKey};
use sf_interaction_bevy::{InteractionClaims, InteractionDefs, InteractionFrames, InteractionSettings, PICK_UP_USE, PUT_DOWN_USE};
use sf_physics_bevy::body_block::BodySpace;
use sf_records::RecordId;
use sf_world_bevy::WorldOverlay;

use crate::activity::{ActivityInPlace, ActivityOver, Filled, LifeProps, Loose, Outcome, WalkerActivity, loose_props, same_choice};
use crate::errand::{ErrandWorld, WalkerErrand};
use crate::held_host::use_clip;
use crate::performer::HostSystems;
use crate::slot_use::{BodySeats, SeatLists, Shell, npc_tags, priority_of};
use crate::stand_in::StandInSettings;

/// The places of the world and what they offer (module docs).
#[derive(Resource, Clone, Debug, Default)]
pub struct LifePlaces {
    pub kinds: PlaceKinds,
    pub areas: Areas,
    pub switches: GroupSwitches,
}

/// The hour of the day, the one fact of an offer's `when` the engine knows itself.
// content: code (a fact name of the condition language)
pub const HOUR_FACT: &str = "world.hour";

/// What an offer's `when` may read of the one who asks (a game's class, rank, trade), from the game's own records.
/// `()`: nothing is known of anybody.
pub trait PersonFacts: SystemParam + 'static {
    /// What is known of one person while it decides.
    type Known;
    fn of(param: &Self::Item<'_, '_>, body: Entity) -> Self::Known;
    /// The fact `key`; one nobody knows is [`FactValue::Missing`].
    fn fact(known: &Self::Known, key: &str) -> FactValue;
    /// What the log calls it, beside its entity.
    fn name(_: &Self::Item<'_, '_>, _: Entity) -> Option<String> {
        None
    }
}

impl PersonFacts for () {
    type Known = ();

    fn of((): &(), _: Entity) {}

    fn fact((): &(), _: &str) -> FactValue {
        FactValue::Missing
    }
}

/// What each person of a `Do` window is at ([`decide`]); a game that serves directives orders its own drive after it.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DecideSystems;

/// `Do` windows on the fixed tick, in [`DecideSystems`]. `F`: the game's facts. What is chosen is performed by
/// [`crate::activity::add`].
pub fn add<F: PersonFacts>(app: &mut App) {
    app.init_resource::<LifePlaces>()
        .init_resource::<LifeProps>()
        .add_message::<ActivityOver>()
        .add_message::<ActivityInPlace>()
        .configure_sets(FixedUpdate, DecideSystems.after(AiScheduleSystems::Edges).before(HostSystems::Activity))
        .add_systems(
            FixedUpdate,
            decide::<F>
                .in_set(sf_ai_bevy::AiThinkSystems)
                .run_if(resource_exists::<InteractionClaims>)
                .run_if(resource_exists::<AiDirectives>)
                .run_if(resource_exists::<GameClock>)
                .in_set(DecideSystems),
        );
}

/// Whether `thing` (of `class`) already is as `activity`'s goal wants the thing of one of its roles (an empty tankard):
/// nothing to do with it. A thing without quantities is fresh.
pub fn used_up(lib: &LifeTable, activity: &Activity, props: &Props, (thing, class): (Thing, &RecordId)) -> bool {
    let Some(goal) = activity.goal.as_ref().filter(|_| props.of(thing).next().is_some()) else { return false };
    activity.roles.iter().filter(|r| r.classes.contains(class)).any(|role| {
        goal.holds(&mut |key| match lib.prop_keys.get(&key) {
            Some((r, q)) if *r == role.name => props.get(thing, q).map_or(FactValue::Missing, FactValue::Float),
            _ => FactValue::Missing,
        })
    })
}

/// Whether the body drawn by `animator` has the clip `ask` asks for, as the activity host plays it: a move by its use's
/// clip, over a slot base only an upper-body one; a slot base's loop by any clip of its family; a loop at a spot and what is
/// played over it by its name.
fn has_clip(uses: &ObjectUseTable, animator: &Animator, ask: ClipAsk<'_>) -> bool {
    let in_slot = ask.base.is_some_and(|b| b.at == BaseAt::Slot);
    match (ask.mv, ask.base) {
        (Some(m), _) => {
            uses.get(&m.id).is_some_and(|u| use_clip(animator, &u.clips.0).is_some() && (!in_slot || matches!(u.layer, UseLayer::Upper)))
        }
        (None, Some(base)) if in_slot => {
            let family = ask.clip.replace(SLOT_CLIPS, base.id.as_str());
            let of = |name: &str| name.strip_prefix(family.as_str()).is_some_and(|rest| rest.is_empty() || rest.starts_with('.'));
            animator.asset.graph.slot_clips.iter().any(|(name, _)| of(name.as_str()))
        }
        // Standing at a spot: the base's loop, or a clip played over it.
        (None, Some(base)) if base.at == BaseAt::Spot => crate::standing::has(animator, ask.clip),
        _ => false,
    }
}

/// How the body drawn by `animator` plays `activity` (a row of the offer table).
#[must_use]
pub fn plays(uses: &ObjectUseTable, lib: &LifeTable, activity: &Activity, stand_ins: bool, animator: &Animator) -> Playable {
    playable(lib, activity, &[PICK_UP_USE, PUT_DOWN_USE], stand_ins, &mut |ask| has_clip(uses, animator, ask))
}

/// The name of an offer table's one body.
const BODY: &str = "body";

/// The offer tables of the bodies seen (module docs, "Playable").
#[derive(Default)]
struct Offers {
    of: Vec<(Weak<AnimAsset>, Arc<OfferTable>)>,
    /// What they were built from: the records and `perform.stand_ins`.
    from: Option<(Arc<LifeTable>, bool)>,
}

impl Offers {
    fn get(&mut self, lib: &Arc<LifeTable>, stand_ins: bool, uses: &ObjectUseTable, animator: &Animator) -> Arc<OfferTable> {
        if !self.from.as_ref().is_some_and(|(l, s)| Arc::ptr_eq(l, lib) && *s == stand_ins) {
            self.of.clear();
            self.from = Some((lib.clone(), stand_ins));
        }
        self.of.retain(|(w, _)| w.strong_count() > 0);
        if let Some((_, t)) = self.of.iter().find(|(w, _)| std::ptr::eq(w.as_ptr(), Arc::as_ptr(&animator.asset))) {
            return t.clone();
        }
        let table = OfferTable::build(lib, &[BODY], &[PICK_UP_USE, PUT_DOWN_USE], stand_ins, &mut |_, ask| has_clip(uses, animator, ask));
        let (playable, all) = (table.iter().filter(|(_, _, row)| row.playable).count(), table.iter().count());
        let held: Vec<&str> = table.iter().filter(|(_, _, row)| row.playable && !row.missing.is_empty()).map(|(_, id, _)| id.as_str()).collect();
        info!("life: a body of {} bones can play {playable} of {all} activities, with stand-ins in {held:?}", animator.asset.skeleton.len());
        let table = Arc::new(table);
        self.of.push((Arc::downgrade(&animator.asset), table.clone()));
        table
    }
}

/// What [`decide`] keeps between its ticks.
#[derive(Default)]
pub struct Kept {
    offers: Offers,
    seats: SeatLists,
    /// The things of a worldspace at rest, and when they were gathered (seconds of play).
    things: Option<(f32, BodySpace, Vec<Loose>)>,
    /// The `Do`s whose "nothing to do" was said.
    said: BTreeSet<(ActorKey, DirectiveId)>,
}

/// What one actor's choice asks ([`OfferWorld`]).
struct Asker<'a, 'w, 's, F: PersonFacts> {
    facts: &'a F::Known,
    hour: f32,
    kinds: &'a PlaceKinds,
    lib: &'a LifeTable,
    table: &'a OfferTable,
    world: &'a ErrandWorld<'w, 's>,
    defs: &'a InteractionDefs,
    frames: &'a InteractionFrames,
    seats: &'a BodySeats,
    key: UserKey,
    priority: u8,
    stand_ins: bool,
    things: &'a [Loose],
    props: &'a Props,
    reserved: &'a [Filled],
    /// The longest way to something, game milliseconds.
    way_ms: u64,
    /// The slots of the areas asked about.
    slots: BTreeMap<RecordId, Stock>,
}

/// An area's middle.
pub fn middle(area: &Area) -> Vec3 {
    area.at.pos.to_f64().as_vec3()
}

impl<F: PersonFacts> Asker<'_, '_, '_, F> {
    /// The slots of `area` for this body.
    fn slots_of(&self, area: &Area) -> Stock {
        let mut out = Stock::default();
        let (Some(index), Some(claims)) = (self.world.index.as_deref(), self.world.claims.as_deref()) else { return out };
        let shell = Shell { claims, index, defs: self.defs, frames: self.frames, meshes: None, life: Some(self.lib) };
        let tags: Vec<TagId> = npc_tags().collect();
        let user = SlotUser { tags: &tags, need: None };
        for (slot, _) in index.0.find_slots(middle(area), area.reach_m, &TagFilter::default(), user, |_| 1.0) {
            let Some(entry) = index.0.get(slot) else { continue };
            if !shell.def_slot(slot).is_some_and(|def| shell.performs(self.seats, def, self.stand_ins)) {
                continue;
            }
            // In a slot it leaves that one first: what others have is taken, its own is free.
            let free = if claims.0.hold(self.key).is_some() {
                claims.0.claim_on(slot).is_none_or(|c| c.user == self.key)
            } else {
                shell.terms(slot).is_some_and(|t| claims.0.would_claim(slot, &t, self.key, &tags, self.priority).is_ok())
            };
            let free = free && !self.reserved.contains(&Filled::Slot(slot));
            out.add_slot(&entry.tags, free);
        }
        out
    }
}

impl<F: PersonFacts> OfferWorld for Asker<'_, '_, '_, F> {
    fn fact(&mut self, _: &Area, key: FactKey) -> FactValue {
        match self.kinds.facts.text(key) {
            HOUR_FACT => FactValue::Float(self.hour),
            key => F::fact(self.facts, key),
        }
    }

    fn can(&mut self, area: &Area, activity: &RecordId) -> Result<(), No> {
        let (Some(record), Some(row)) = (self.lib.activities.get(activity), self.table.get(BODY, activity)) else { return Err(No::NotPlayable) };
        if !row.playable {
            return Err(No::NotPlayable);
        }
        if !self.slots.contains_key(&area.id) {
            let slots = self.slots_of(area);
            self.slots.insert(area.id.clone(), slots);
        }
        let mut stock = self.slots.get(&area.id).cloned().unwrap_or_default();
        for t in self.things.iter().filter(|t| t.at.distance(middle(area)) <= area.reach_m) {
            let free = !self.reserved.contains(&Filled::Prop(t.entity)) && !used_up(self.lib, record, self.props, (t.thing, &t.class));
            stock.add_thing(&t.class, free);
        }
        for role in &record.roles {
            if let Find::Landmark { is, .. } = &role.find
                && self.world.landmarks(is).any(|(_, at)| at.distance(middle(area)) <= area.reach_m)
            {
                stock.landmarks.insert(is.clone());
            }
        }
        fillable(record, row, &stock, &Stock::default()).map_err(|_| No::NotFillable)
    }

    fn way_ms(&mut self, _: &RecordId, activity: &RecordId) -> u64 {
        if self.lib.activities.get(activity).is_some_and(|a| wants_the_body(a)) { self.way_ms } else { 0 }
    }
}

/// Whether `activity` is performed by the activity host; one with neither bases nor roles is the body's routine.
pub fn wants_the_body(activity: &Activity) -> bool {
    !activity.bases.is_empty() || !activity.roles.is_empty()
}

/// Whether the actor of `stack` has something to decide at `now`.
fn wants(stack: &DirectiveStack, now: GameInstant) -> bool {
    stack.serving().is_some_and(|d| match &d.spec.kind {
        DirectiveKind::Do(d) => d.doing.as_ref().map_or(now >= d.look_at, |x| x.until.is_some_and(|u| u <= now)),
        _ => false,
    })
}

/// What the body says about the activity it was at (module docs, "Reports").
fn report(over: &ActivityOver) -> Option<(DoReport, Doing)> {
    let choice = over.choice.clone()?;
    let says = match &over.result {
        Ok(Outcome::Done) => DoSays::Done,
        Ok(Outcome::Failed(_)) | Err(_) => DoSays::Failed,
        Ok(Outcome::Ended | Outcome::Preempted) => return None,
    };
    Some((DoReport { directive: over.directive, activity: over.activity.clone(), says }, choice))
}

/// `hh:mm` of `t`.
fn hh_mm(t: GameInstant, day_ms: u64) -> String {
    // tunables: const (maths: minutes per hour)
    const MIN: u64 = 60;
    let min = (t.0 % day_ms) / (MS_PER_HOUR / MIN);
    format!("{:02}:{:02}", min / MIN, min % MIN)
}

type Deciding<'a> = (Entity, &'a AiActor, &'a BodySpace, &'a Mover, Has<AiLogicalBody>, Has<Dormant>);

/// `FixedUpdate`, after the schedule edges and before the directives serve: what each actor of a `Do` window is at (module
/// docs).
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments, clippy::too_many_lines)] // system parameters
pub fn decide<F: PersonFacts>(
    (time, clock, schedules): (Res<Time>, Res<GameClock>, Option<Res<AiSchedules>>),
    places: Res<LifePlaces>,
    mut store: ResMut<AiDirectives>,
    (slots, interact, stand_ins): (Option<Res<AiSlotSettings>>, Res<InteractionSettings>, Option<Res<StandInSettings>>),
    (defs, frames, known): (Res<InteractionDefs>, Res<InteractionFrames>, StaticSystemParam<F>),
    (mut life, overlay): (ResMut<LifeProps>, Option<Res<WorldOverlay>>),
    world: ErrandWorld,
    (errands, running): (Query<&WalkerErrand>, Query<(Entity, &WalkerActivity)>),
    actors: Query<Deciding>,
    (mut arrived, mut over): (MessageReader<ActivityInPlace>, MessageReader<ActivityOver>),
    mut kept: Local<Kept>,
) {
    let in_place = arrived.read().map(|p| {
        let report = DoReport { directive: p.directive, activity: p.choice.activity.clone(), says: DoSays::InPlace { at: p.at } };
        (p.actor, (report, p.choice.clone()))
    });
    // (Its end comes after it.)
    let mut reports: BTreeMap<Entity, (DoReport, Doing)> = in_place.chain(over.read().filter_map(|o| Some((o.actor, report(o)?)))).collect();
    let (Some(schedules), Some(uses)) = (schedules, world.uses.as_deref()) else { return };
    let (now, cal, lib) = (clock.now, schedules.calendar(), uses.life().clone());
    let changed = places.is_changed();
    // Who decides: a body in view that is drawn (it is asked what it can play).
    let mut who: Vec<_> = actors
        .iter()
        .filter(|(_, _, _, _, logical, dormant)| !logical && !dormant)
        .filter(|(e, actor, ..)| store.get(actor.0).is_some_and(|s| reports.contains_key(e) || wants(s, now) || (changed && doing_of(s).is_some())))
        .filter_map(|(e, actor, space, mover, ..)| Some((e, actor.0, space, world.animators.get(mover.animator?).ok()?)))
        .collect();
    if who.is_empty() {
        return;
    }
    who.sort_by_key(|w| w.1);
    let stand_ins = stand_ins.as_deref().map_or_else(|| StandInSettings::default().on, |s| s.on);
    let repick_s = slots.as_deref().map_or_else(|| AiSlotSettings::default().repick_s, |s| s.repick_s);
    // What it did before may take a step's patience, the way its longest; on the game's clock.
    let longest = (interact.0.activity_step_timeout_s + interact.0.activity_way_max_s) * clock.time_scale.max(0.0);
    let way_ms = u64::try_from(std::time::Duration::from_secs_f32(longest).as_millis()).unwrap_or(u64::MAX);
    let on_errands: Vec<Filled> = errands.iter().map(|e| Filled::Prop(e.prop())).collect();
    let mut crowd = Crowd::of_stacks(store.iter());
    let here = Here { kinds: &places.kinds, areas: &places.areas, switches: &places.switches, cal };
    #[expect(clippy::cast_precision_loss, reason = "the milliseconds of a day")]
    let hour = (now.0 % cal.day_ms()) as f32 / MS_PER_HOUR as f32;
    let Kept { offers, seats, things, said } = &mut *kept;
    said.retain(|(actor, id)| store.get(*actor).is_some_and(|s| s.get(*id).is_some()));
    for (entity, key, space, animator) in who {
        let Some(stack) = store.get_mut(key) else { continue };
        // Of a choice that was changed meanwhile there is nothing to report.
        let mine = reports.remove(&entity).filter(|(_, choice)| same_choice(doing_of(stack), Some(choice))).map(|r| r.0);
        let source = stack.serving().map(|d| d.spec.source);
        if things.as_ref().is_none_or(|(when, at, _)| at.0 != space.0 || time.elapsed_secs() - when > interact.0.activity_find_every_s) {
            let list = loose_props(&world, space, &[]);
            for t in &list {
                if let Ok((_, p)) = world.pivots.get(t.entity) {
                    life.load(overlay.as_deref(), t.thing, p.id);
                }
            }
            *things = Some((time.elapsed_secs(), space.clone(), list));
        }
        // What the others' activities have (its own it may go on with).
        let others = running.iter().filter(|(e, _)| *e != entity).flat_map(|(_, w)| w.filled().iter().copied());
        let reserved: Vec<Filled> = on_errands.iter().copied().chain(others).collect();
        let table = offers.get(&lib, stand_ins, uses.table(), animator);
        let body_seats = seats.of(animator);
        let facts = F::of(&known, entity);
        let mut asker = Asker::<F> {
            facts: &facts,
            hour,
            kinds: &places.kinds,
            lib: &lib,
            table: &table,
            world: &world,
            defs: &defs,
            frames: &frames,
            seats: &body_seats,
            key: UserKey::Actor(key),
            priority: source.map_or(0, |s| priority_of(s, &interact)),
            stand_ins,
            things: things.as_ref().map_or(&[][..], |t| &t.2),
            props: &life.props,
            reserved: &reserved,
            way_ms,
            slots: BTreeMap::new(),
        };
        let step = step_do(stack, here, &mut crowd, &mut asker, now, repick_s, mine.as_ref());
        let who = F::name(&known, entity).map_or_else(|| entity.to_string(), |name| format!("{entity} {name}"));
        let who = format!("{} {who}", hh_mm(now, cal.day_ms()));
        if let Some((d, why)) = &step.ended {
            info!("life: {who} is done with {:?} ({}) at {}: {why:?}", d.offer, d.activity.as_str(), d.area.as_str());
        }
        let Some((id, d)) = stack.serving().and_then(|d| if let DirectiveKind::Do(x) = &d.spec.kind { Some((d.id, x)) } else { None }) else {
            continue;
        };
        if let Some(b) = &step.began {
            said.remove(&(key, id));
            let until = b.until.map_or_else(String::new, |u| format!(" until {} at the latest", hh_mm(u, cal.day_ms())));
            info!("life: {who} picks {:?} ({}) at {}{until}, for {:?}", b.offer, b.activity.as_str(), b.area.as_str(), d.occasion);
        } else if let Some(x) = d.doing.as_ref().filter(|_| mine.as_ref().is_some_and(|r| matches!(r.says, DoSays::InPlace { .. }))) {
            let until = x.until.map_or_else(|| "it is done".to_owned(), |u| hh_mm(u, cal.day_ms()));
            info!("life: {who} is at {:?} ({}), chosen {}, until {until}", x.offer, x.activity.as_str(), hh_mm(x.since, cal.day_ms()));
        } else if d.doing.is_none() && said.insert((key, id)) {
            let want = Want { actor: key, place: &d.place, radius_m: d.radius, occasion: &d.occasion, what: d.what.as_deref(), now, resting: &d.resting };
            let shut: Vec<String> = survey(here, &crowd, &want, &mut asker)
                .iter()
                .filter_map(|s| s.open.err().filter(|no| *no != No::Occasion).map(|no| format!("{}/{}: {no:?}", s.area.id.as_str(), s.name)))
                .collect();
            let why = if shut.is_empty() { "no place here offers any".to_owned() } else { shut.join(", ") };
            info!("life: {who} finds nothing to do for {:?} and stays: {why}", d.occasion);
        }
    }
}
