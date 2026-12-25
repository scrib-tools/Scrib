//! Errands over a held prop (`AI31`, `ai.md` "Errands, operators and links"): the
//! host of the [`sf_ai::errand::Errand`] stages. Fetch, carry, deliver: walk to the prop, `Pick` through the
//! one link ([`HoldProp`], `npc_hold`), carry it at the walk speed times its carry class's `speed_mul`, `Place` it on
//! the spot `pick_spot` chose (IN46) or `Give` it to another holder.
//!
//! - **Ask.** [`StartErrand`] `{ holder, prop, to }` (a script, a test, later `AI32`'s `Errand` directive): one errand
//!   per walker, refused while it runs one, runs an activity, holds anything or its hand is still on
//!   its way back from a put-down. Ends with [`ErrandDone`] `{ result }`.
//! - **Walks** go through the walker's [`NavCorridor`] to the navmesh point nearest the target; the errand has the body's
//!   pose meanwhile ([`Part::Errand`]), so the wander pauses. The target is the stand pose of the use that follows (
//!   `interaction-object-use.md` "Reach and place": where this body reaches the resting prop, or the prop set on its
//!   spot, with the elbow bent, the use's carrying hand on its grip; `npc_hold::stand_feet`) when the body's graph gives its arm and the target is in its
//!   reach, else the prop or the spot itself (a floor-level prop: no crouch yet). In reach (`ai.errand.reach_m`,
//!   horizontal, feet to target) the walk stops and the link aligns the rest of the way. While the link picks the prop
//!   up (aligns, plays the pick-up) the walker stays and the errand waits for the carry use. Carrying, the corridor's speed is the walk speed
//!   times the held prop's `speed_mul` (interaction-carry.md "Mass and class gates"; restored when the errand ends).
//! - **Spot.** Chosen once when the carry starts: `pick_spot` around the anchor within `ai.errand.spot_radius_m`
//!   (the errand's `spot` filter over the indexed `Surface` slots, minus claims, moving props and slots a resting item
//!   covers), else the nearest navmesh floor on the spiral, else the anchor. A refused `Give` or a spot with no path
//!   places it around the carrier's feet instead. `Place` = [`LetGo`] `{ at }`: set upright on the spot, left to settle.
//! - **Pre-emption** (a reaction drives the actor): the errand pauses. A fight ([`Fights`], row 1) interrupts the carry use, whose
//!   own `on_interrupt` decides whether the prop drops (data, `sf.interact.use`); a search or a curious look keeps it
//!   (ai.md "Held prop under pre-emption"). Back in the routine, a dropped prop is fetched again.
//! - **Give** asks the one link's hand-over ([`GiveProp`], `IN45`) when the recipient (a walker or the player, any
//!   body in the same worldspace) is in reach with free hands; it waits `ai.errand.give_wait_s` at most.
//!
//! Tier 0 does not run errands yet (the body is gone; `AI32` steps the stages as events): demotion ends the errand
//! (`Missing` is not right either, so it ends with no result message). Not saved (ai.md: the link is not).

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_log::prelude::*;
use bevy_math::{EulerRot, Quat, Vec3};
use sf_ai::errand::{Errand, ErrandGoal, ErrandInput, ErrandResult, ErrandStage, ErrandTo, PropState, Recipient};
use sf_ai_bevy::{AiErrandSettings, AiLogicalBody, clear_corridor_goal};
use sf_controller::ProbeQuery;
use sf_controller_bevy::{Dormant, Mover};
use sf_coords::{WorldPos, WorldTransform};
use sf_ids::GameClock;
use sf_interaction_bevy::sf_interaction::performer::{Ask, Channels};
use sf_interaction_bevy::sf_interaction::{InteractParams, Spot, SpotAnchor, SpotBlockers, SpotQuery, TagFilter, TagId, UserKey, pick_spot};
use sf_interaction_bevy::{
    ActiveUse, CARRY_USE, HeldProp, Homes, InteractionClaims, InteractionData, InteractionIndex, InteractionSettings, InterruptCause, InterruptUse, ObjectUseData,
    ObjectUser, PICK_UP_USE, PUT_DOWN_USE,
};
use sf_nav::DEFAULT_EXTENT;
use sf_nav_bevy::{NavCorridor, NavMeshes, NavQueries};
use sf_physics_bevy::sf_physics::{BodyId, Layer};
use sf_physics_bevy::body_block::BodySpace;
use sf_physics_bevy::{GROUND_LAYERS, Holder, ItemBase, ItemPivot, Physics, PhysicsStreaming};
use sf_world::{Location, PlacementId};

use crate::held_host::{RestArms, held_prop};
use crate::npc_hold::{GiveProp, HoldProp, HoldRefused, LetGo, can_carry, destination, playable, walk_stand};
use crate::performer::{HostSystems, Part, WalkerBody, displace};
use crate::slot_use::{NoOrder, Routine, npc_tags};
use crate::{HandLimits, Person};

/// What says that a person is in a fight: its prop is dropped or kept as its use says (module docs, "Pre-emption").
pub trait Fights: Component {
    fn fights(&self) -> bool;
}

/// A game without fights.
impl Fights for NoOrder {
    fn fights(&self) -> bool {
        match *self {}
    }
}

/// Errands on the fixed tick, in [`HostSystems::Errand`]: the asks, the `ai.errand.*` tunables and the stages. `W`: the
/// person's [`Routine`], `F`: what says it fights. [`crate::npc_hold::add`] carries out what they ask.
pub fn add<W: Routine, F: Fights>(app: &mut App) {
    sf_ai_bevy::add_errand_tunables(app);
    // The asks the stages write (registered again by the hands' host and the interaction shell: idempotent).
    app.add_message::<StartErrand>()
        .add_message::<ErrandDone>()
        .add_message::<HoldProp>()
        .add_message::<LetGo>()
        .add_message::<GiveProp>()
        .add_message::<InterruptUse>()
        .add_systems(
            FixedUpdate,
            (
                start_errands.run_if(on_message::<StartErrand>),
                drive_errands::<W, F>.in_set(sf_ai_bevy::AiThinkSystems).run_if(any_with_component::<WalkerErrand>),
            )
                .chain()
                .in_set(HostSystems::Errand),
        );
}

/// Where an errand takes its prop.
#[derive(Clone, Debug, PartialEq)]
pub enum ErrandTarget {
    /// Put it down near `at`: on a put-down slot whose tags pass `spot` (only `placement`'s, when set), else the floor.
    Place { at: WorldPos, placement: Option<PlacementId>, spot: TagFilter },
    /// Hand it to this holder (a walker or the player).
    Give(Entity),
}

/// A walker fetches `prop` (an item pivot) and takes it `to` (module docs).
#[derive(Message, Clone, Debug, PartialEq)]
pub struct StartErrand {
    pub holder: Entity,
    pub prop: Entity,
    pub to: ErrandTarget,
}

/// An errand ended.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ErrandDone {
    pub holder: Entity,
    pub prop: Entity,
    pub result: ErrandResult,
}

/// A running errand (module docs).
#[derive(Component, Clone, Debug)]
#[allow(clippy::struct_excessive_bools, reason = "one latch per ask sent, each cleared on its own edge")]
pub struct WalkerErrand {
    run: Errand<Entity>,
    prop: Entity,
    place: Option<(WorldPos, Option<PlacementId>, TagFilter)>,
    /// The chosen put-down pose (spot frame, upright).
    spot: Option<WorldTransform>,
    /// Where it stands for its target, chosen once while the target stays where it is: whether that is a put-down's
    /// spot, the target, the feet.
    stand: Option<(bool, Vec3, Vec3)>,
    /// How often it looked for such a place.
    stands: u32,
    /// Where the current walk goes (re-targeted when the target moved past reach).
    walk: Option<Vec3>,
    /// `HoldProp` sent for this fetch.
    asked: bool,
    /// `LetGo` (or the hand-over) sent for this delivery.
    released: bool,
    /// The spot was chosen around the carrier's feet (a refused `Give`, no path to the anchor's spot).
    spot_here: bool,
    /// The fight's interrupt sent for this pre-emption.
    interrupted: bool,
    /// How fast its body walked before this errand slowed it: what one without a [`Routine::walk_speed`] goes back to.
    walk_mps: Option<f32>,
}

impl WalkerErrand {
    #[must_use]
    pub fn errand(&self) -> &Errand<Entity> {
        &self.run
    }

    #[must_use]
    pub fn prop(&self) -> Entity {
        self.prop
    }

    /// How often it looked for where to stand.
    #[must_use]
    pub fn stands(&self) -> u32 {
        self.stands
    }

    /// The feet for `target` (`placing`: a put-down's spot), from `choose` when the target is new or moved past `within`;
    /// not kept while the body is not `drawn` (its clips say where it stands).
    fn feet_for(&mut self, placing: bool, target: Vec3, within: f32, drawn: bool, choose: impl FnOnce() -> Option<Vec3>) -> Vec3 {
        if let Some((_, _, feet)) = self.stand.filter(|(p, t, _)| *p == placing && t.distance(target) <= within) {
            return feet;
        }
        self.stands += 1;
        let feet = choose().unwrap_or(target);
        self.stand = drawn.then_some((placing, target, feet));
        feet
    }

    /// The put-down pose, once chosen.
    #[must_use]
    pub fn spot(&self) -> Option<WorldTransform> {
        self.spot
    }
}

/// Asks in: one errand per walker, none while its hands are kept (module docs, "Ask").
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn start_errands(
    mut commands: Commands,
    mut asks: MessageReader<StartErrand>,
    mut walkers: Query<&mut WalkerBody, With<Person>>,
    mut done: MessageWriter<ErrandDone>,
) {
    for ask in asks.read() {
        let Some(mut body) = walkers.get_mut(ask.holder).ok().filter(|b| b.takes_errand()) else {
            warn!("errand: {:?} is no walker, or its hands are not free (an errand, an activity, something held or just put down)", ask.holder);
            done.write(ErrandDone { holder: ask.holder, prop: ask.prop, result: ErrandResult::Blocked });
            continue;
        };
        body.set(Part::Errand, Some(errand_ask(false)));
        let (to, place) = match &ask.to {
            ErrandTarget::Place { at, placement, spot } => (ErrandTo::Place, Some((*at, *placement, spot.clone()))),
            ErrandTarget::Give(r) => (ErrandTo::Give(*r), None),
        };
        commands.entity(ask.holder).remove::<HoldRefused>().insert(WalkerErrand {
            run: Errand::new(to),
            prop: ask.prop,
            place,
            spot: None,
            stand: None,
            stands: 0,
            walk: None,
            asked: false,
            released: false,
            spot_here: false,
            interrupted: false,
            walk_mps: None,
        });
    }
}

/// The world the errand reads: props, holders, bodies.
#[derive(bevy_ecs::system::SystemParam)]
pub struct ErrandWorld<'w, 's> {
    pub physics: Option<Res<'w, Physics>>,
    streaming: Option<Res<'w, PhysicsStreaming>>,
    pub pivots: Query<'w, 's, (Entity, &'static ItemPivot)>,
    pub holders: Query<'w, 's, (Entity, &'static Holder)>,
    bodies: Query<'w, 's, (&'static Mover, Option<&'static BodySpace>, Option<&'static HandLimits>)>,
    held: Query<'w, 's, &'static HeldProp>,
    pub index: Option<Res<'w, InteractionIndex>>,
    pub claims: Option<Res<'w, InteractionClaims>>,
    pub interact: Option<Res<'w, InteractionSettings>>,
    meshes: Option<Res<'w, NavMeshes>>,
    pub animators: Query<'w, 's, &'static sf_anim_bevy::Animator>,
    pub uses: Option<Res<'w, ObjectUseData>>,
    /// The item's binding to its class (a pick-up's use) and the walker's handedness (its carrying hand).
    items: (Query<'w, 's, &'static ItemBase>, Option<Res<'w, InteractionData>>, Query<'w, 's, &'static ObjectUser>),
    /// Where the pieces and props belong.
    pub homes: Homes<'w>,
    lights: Option<Res<'w, sf_interaction_bevy::Lights>>,
    /// The skeletons' rest-pose arms, once per animation asset (`held_host::RestArms`).
    rest: Local<'s, RestArms>,
}

impl ErrandWorld<'_, '_> {
    /// The prop's body and world pose, when it is an item with a body in the active world.
    pub fn prop_pose(&self, prop: Entity) -> Option<(BodyId, WorldTransform)> {
        let (_, pivot) = self.pivots.get(prop).ok()?;
        let ph = self.physics.as_deref()?;
        let ws = ph.worlds.active()?;
        let body = self.streaming.as_deref()?.body(ws, pivot.id)?;
        Some((body, ph.worlds.get(ws)?.pose(body)?))
    }

    /// Where the item `prop` belongs.
    pub fn home(&self, prop: Entity) -> Option<WorldTransform> {
        let (_, pivot) = self.pivots.get(prop).ok()?;
        self.homes.item(&pivot.worldspace, pivot.id)
    }

    /// The item `prop` belongs where it lies on `spot` from now on.
    fn move_home(&self, prop: Entity, spot: &WorldTransform) {
        let (Ok((_, pivot)), Some((body, _))) = (self.pivots.get(prop), self.prop_pose(prop)) else { return };
        if let Some(at) = self.physics.as_deref().and_then(|ph| destination(ph.worlds.active_world()?, body, spot)) {
            self.homes.set(pivot.id, &at);
        }
    }

    /// Whether `body` can be set down at `at`: no other prop is there, and a surface is under it.
    pub fn can_lie(&self, body: BodyId, at: &WorldTransform) -> bool {
        let Some(w) = self.physics.as_deref().and_then(|ph| ph.worlds.active_world()) else { return false };
        let Some((min, max)) = w.local_bounds(body) else { return false };
        let centre = at.pos.offset(at.rotation * ((min + max) / 2.0));
        // As far down as the body may reach, whichever way it lies.
        let down = (max - min).length() / 2.0 + self.homes.near_m();
        let on = w.probe(GROUND_LAYERS).excluding(body).cast(&ProbeQuery::ray(centre, Vec3::NEG_Y, down)).is_some();
        on && !w.body_overlaps_at(body, *at, Layer::PROP.union(Layer::DEBRIS))
    }

    /// The landmarks that are `is` (a lit `fire`: its flame), by the records of the objects.
    pub fn landmarks(&self, is: &str) -> impl Iterator<Item = (PlacementId, Vec3)> {
        let of = self.uses.as_deref().map(ObjectUseData::mannerisms);
        let lit = self.lights.as_deref().into_iter().flat_map(sf_interaction_bevy::Lights::iter).filter(|(_, l)| l.state.lit);
        lit.filter(move |(_, l)| of.is_some_and(|t| t.landmark(&l.def.id) == Some(is))).map(|(id, l)| (id, l.at))
    }

    /// Whether no wall or floor is between `from` and `short_m` before `to`.
    pub fn clear(&self, from: Vec3, to: Vec3, short_m: f32) -> bool {
        let Some(w) = self.physics.as_deref().and_then(|ph| ph.worlds.active_world()) else { return true };
        let len = from.distance(to) - short_m;
        (to - from).try_normalize().is_none_or(|dir| len <= 0.0 || w.probe(GROUND_LAYERS).cast(&ProbeQuery::ray(world_pos(from), dir, len)).is_none())
    }

    /// The class of the item `prop`, by the data layers' bindings.
    pub fn class(&self, prop: Entity) -> Option<sf_records::RecordId> {
        held_prop(prop, self.items.0.get(prop).ok(), self.items.1.as_deref(), self.uses.as_deref()?.table()).class
    }

    pub fn prop_state(&self, holder: Entity, body: Option<BodyId>) -> PropState {
        let Some(body) = body else { return PropState::Gone };
        match self.holders.iter().find(|(_, h)| h.carrier.held() == Some(body)) {
            Some((e, _)) if e == holder => PropState::Held,
            Some(_) => PropState::HeldByOther,
            None => PropState::Loose,
        }
    }

    /// Where `walker` (its `mover`, the link `held` it has) stands (feet, yaw) to reach `prop`'s `body` at pose `at` (resting, or
    /// set on a spot: [`destination`]) for the held use the link runs there: the class's use `name` (the pick-up, the
    /// put-down) when the body has its clip, else its carry (module docs, "Walks"). `npc_hold::stand_feet` aims the
    /// use's carrying hand at its grip, as the link's check does, so the walker arrives where that check accepts it.
    /// `any_way`: a put-down may turn the prop (a spot, not the place it was taken from). `None`: walk to the target
    /// itself.
    #[allow(clippy::too_many_arguments)] // the walker, the prop, the pose and the use
    pub fn stand(&mut self, walker: Entity, mover: &Mover, held: Option<&HeldProp>, prop: Entity, body: BodyId, at: &WorldTransform, name: &str, any_way: bool) -> Option<(Vec3, f32)> {
        let animator = self.animators.get(mover.animator?).ok()?;
        let table = self.uses.as_deref()?.table();
        let (bases, defs, users) = &self.items;
        let class = match held.filter(|h| h.prop == prop) {
            Some(h) => h.class.clone(),
            None => held_prop(prop, bases.get(prop).ok(), defs.as_deref(), table).class,
        }?;
        let id = playable(table, &class, name, animator).or_else(|| table.use_of(&class, CARRY_USE).map(|u| u.id.clone()))?;
        let used = table.get(&id)?;
        let right_handed = users.get(walker).map_or(true, |u| u.right_handed);
        let w = self.physics.as_deref()?.worlds.active_world()?;
        walk_stand(w, body, at, table, used, (mover, animator, right_handed), &mut self.rest, &self.interact.as_deref()?.0, any_way)
    }

    /// Where `walker` stands to put its held `body` down on `spot` (module docs, "Walks").
    fn stand_to_place(&mut self, walker: Entity, mover: &Mover, held: Option<&HeldProp>, body: BodyId, spot: &WorldTransform) -> Option<Vec3> {
        let w = self.physics.as_deref()?.worlds.active_world()?;
        let at = destination(w, body, spot)?;
        let prop = held?.prop;
        self.stand(walker, mover, held, prop, body, &at, PUT_DOWN_USE, true).map(|(feet, _)| feet)
    }

    /// Whether the walker's link carries its prop: the class's carry use runs (before that it picks it up: aligns,
    /// plays the pick-up; module docs, "Walks").
    pub fn carrying(&self, held: Option<&HeldProp>, active: Option<&ActiveUse>) -> bool {
        let Some(uses) = self.uses.as_deref() else { return true };
        held.and_then(|h| crate::held_host::carry_use(uses.table(), h)).is_some_and(|carry| active.is_some_and(|a| a.use_id == carry))
    }

    /// The navmesh point nearest `p` (the floor beside a prop on a table).
    pub fn floor(&self, nav: &NavCorridor, space: &BodySpace, p: Vec3) -> Option<Vec3> {
        let at = Location::new(space.0.clone(), world_pos(p));
        let n = self.meshes.as_deref()?.0.nearest(&at, nav.class, DEFAULT_EXTENT, &nav.filter)?;
        Some(n.loc.pos.to_f64().as_vec3())
    }

    /// Whether the navmesh goes on in a straight line from `from` to `to`: steps the body can take.
    pub fn straight(&self, nav: &NavCorridor, space: &BodySpace, from: Vec3, to: Vec3) -> bool {
        let Some(meshes) = self.meshes.as_deref() else { return false };
        let at = |p: Vec3| Location::new(space.0.clone(), world_pos(p));
        let start = meshes.0.nearest(&at(from), nav.class, DEFAULT_EXTENT, &nav.filter);
        let end = meshes.0.nearest(&at(to), nav.class, DEFAULT_EXTENT, &nav.filter);
        // (The ray is flat: it must end on the floor of `to`, not under it.)
        start.zip(end).is_some_and(|(s, e)| meshes.0.raycast(&s, &e.loc, &nav.filter).is_ok_and(|r| !r.hit && r.polys.last() == Some(&e.poly)))
    }

    /// The put-down pose around `anchor` (module docs, "Spot").
    #[allow(clippy::too_many_arguments)]
    fn choose_spot(&self, nav: &NavCorridor, space: &BodySpace, key: UserKey, anchor: (Vec3, Option<PlacementId>), filter: &TagFilter, radius_m: f32, prop: Entity) -> WorldTransform {
        let (Some(index), Some(claims), Some(interact)) = (self.index.as_deref(), self.claims.as_deref(), self.interact.as_deref()) else {
            return WorldTransform { pos: world_pos(anchor.0), ..WorldTransform::IDENTITY };
        };
        let ws = self.physics.as_deref().and_then(|ph| ph.worlds.active().cloned());
        let resting: Vec<Vec3> = self
            .pivots
            .iter()
            .filter(|(e, p)| *e != prop && ws.as_ref() == Some(&p.worldspace))
            .filter_map(|(e, _)| self.prop_pose(e))
            .map(|(_, t)| t.pos.to_f64().as_vec3())
            .filter(|p| p.distance(anchor.0) <= radius_m + 1.0)
            .collect();
        let moving: Vec<PlacementId> = self.held.iter().filter_map(|h| self.pivots.get(h.prop).ok()).map(|(_, p)| p.id).collect();
        let tags: Vec<TagId> = npc_tags().collect();
        let q = SpotQuery {
            anchor: SpotAnchor { at: anchor.0, placement: anchor.1 },
            filter,
            user: key,
            tags: &tags,
            radius_m,
        };
        let occ = SpotBlockers { claims: &claims.0, props: &resting, moving: &moving };
        match pick_spot(&index.0, &q, &occ, &interact.0, |p| self.floor(nav, space, p)) {
            Spot::Slot { frame, .. } => {
                // Upright: the slot's yaw only (a prop stands on a surface).
                let (yaw, _, _) = frame.rotation.to_euler(EulerRot::YXZ);
                WorldTransform { pos: world_pos(frame.translation), rotation: Quat::from_rotation_y(yaw), ..WorldTransform::IDENTITY }
            }
            Spot::Floor(p) => WorldTransform { pos: world_pos(p), ..WorldTransform::IDENTITY },
        }
    }

    /// Where the recipient stands, and whether it can take the prop (hands free, a carry for its limits).
    fn recipient(&self, holder_space: &BodySpace, who: Entity, feet: Vec3, reach_m: f32, body: Option<BodyId>) -> (Recipient, Option<Vec3>) {
        let Ok((mover, space, hands)) = self.bodies.get(who) else { return (Recipient::Gone, None) };
        if space.is_some_and(|s| s.0 != holder_space.0) {
            return (Recipient::Gone, None);
        }
        let at = mover.loco.position.to_f64().as_vec3();
        if (at - feet).with_y(0.0).length() > reach_m {
            return (Recipient::Away, Some(at));
        }
        let holder = self.holders.get(who).ok().map(|(_, h)| h);
        let limits = holder.map_or_else(|| hands.copied().unwrap_or_default().0, |h| h.carrier.limits);
        let mass = body.zip(self.physics.as_deref().and_then(|ph| ph.worlds.active_world())).and_then(|(b, w)| w.mode_mass(b));
        let busy = holder.is_some_and(|h| h.carrier.held().is_some()) || mass.is_none_or(|m| !can_carry(&limits, m));
        (if busy { Recipient::Busy } else { Recipient::Ready }, Some(at))
    }
}

fn world_pos(p: Vec3) -> WorldPos {
    WorldPos::from_f64(p.as_dvec3())
}

fn game_s(clock: Option<&GameClock>) -> f64 {
    clock.map_or(0.0, |c| {
        #[allow(clippy::cast_precision_loss, reason = "game milliseconds: exact below 2^53")]
        let s = c.now.0 as f64 / 1000.0;
        s
    })
}

/// Walk toward `goal` (`walking`: where the walk under way goes; re-targeted past `reach_m`), at `speed`.
pub fn walk(nav: &mut NavCorridor, queries: Option<&mut NavQueries>, space: &BodySpace, walking: &mut Option<Vec3>, goal: Vec3, speed: f32, reach_m: f32) {
    if walking.is_none_or(|w| w.distance(goal) > reach_m) || nav.goal.is_none() {
        clear_corridor_goal(nav, queries);
        nav.set_goal(Location::new(space.0.clone(), world_pos(goal)));
        *walking = Some(goal);
    }
    nav.follower.speed = speed;
}

/// An errand keeps the hands for its whole length, and has the pose while it `drives` the body.
fn errand_ask(drives: bool) -> Ask {
    displace(Channels::HANDS.and(Channels::POSE.when(drives)), Channels::HANDS)
}

type ErrandBody<'a, W, F> = (
    (Entity, &'a BodySpace, &'a Mover, &'a mut WalkerErrand, &'a mut WalkerBody),
    (Option<&'a mut NavCorridor>, Option<&'a mut W>, Option<&'a F>, Option<&'a HoldRefused>, Option<&'a HeldProp>),
    (Option<&'a sf_ai_bevy::AiActor>, Has<AiLogicalBody>, Has<Dormant>, Option<&'a ActiveUse>),
);

/// `FixedUpdate`: steps each errand and carries out its goal (module docs).
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments, clippy::too_many_lines)] // system parameters
pub fn drive_errands<W: Routine, F: Fights>(
    mut commands: Commands,
    clock: Option<Res<GameClock>>,
    settings: Option<Res<AiErrandSettings>>,
    mut world: ErrandWorld,
    mut queries: Option<ResMut<NavQueries>>,
    mut actors: Query<ErrandBody<W, F>>,
    mut hold: MessageWriter<HoldProp>,
    mut let_go: MessageWriter<LetGo>,
    mut interrupt: MessageWriter<InterruptUse>,
    mut done: MessageWriter<ErrandDone>,
    mut give: MessageWriter<GiveProp>,
) {
    let now_s = game_s(clock.as_deref());
    let s = settings.map_or_else(AiErrandSettings::default, |s| *s);
    let within = world.interact.as_deref().map_or_else(InteractParams::default, |i| i.0).use_stand_within_m;
    for ((entity, space, mover, mut e, mut body), (mut nav, mut walker, fight, refused, held), (actor, logical, dormant, active)) in &mut actors {
        if logical {
            commands.entity(entity).remove::<WalkerErrand>();
            body.set(Part::Errand, None);
            continue;
        }
        if dormant {
            continue;
        }
        let feet = mover.loco.position.to_f64().as_vec3();
        let near = |p: Vec3| (p - feet).with_y(0.0).length() <= s.reach_m;
        let prop = world.prop_pose(e.prop);
        let state = world.prop_state(entity, prop.map(|(b, _)| b));
        let paused = body.aborts(Part::Errand);
        if paused {
            // The reaction walks the actor: a resumed walk sets its goal again, from where it then is.
            e.walk = None;
            e.stand = None;
        } else {
            e.interrupted = false;
        }
        if fight.is_some_and(Fights::fights) && state == PropState::Held && !e.interrupted {
            // Row 1: the carry use's own `on_interrupt` decides (module docs, "Pre-emption").
            interrupt.write(InterruptUse { holder: entity, cause: InterruptCause::Preempted });
            e.interrupted = true;
        }
        if state != PropState::Held {
            e.released = false;
        }
        if state != PropState::Loose {
            e.asked = false;
        }
        if state == PropState::Held && e.run.stage() == ErrandStage::Fetch && !paused && !world.carrying(held, active) {
            // The link picks it up (aligns onto the stand pose, plays the pick-up): the walker stays and the errand
            // waits for the carry (module docs, "Walks").
            if let Some(n) = nav.as_deref_mut()
                && e.walk.take().is_some()
            {
                clear_corridor_goal(n, queries.as_deref_mut());
            }
            body.set(Part::Errand, Some(errand_ask(true)));
            continue;
        }
        // Walk targets: the stand pose of the use that follows (the pick-up, the put-down) when the body has one,
        // else the prop or the spot itself (module docs, "Walks").
        let target = |e: &mut WalkerErrand, world: &mut ErrandWorld| match state {
            PropState::Loose => {
                let ((body, at), id) = (prop?, e.prop);
                Some(e.feet_for(false, at.pos.to_f64().as_vec3(), within, mover.animator.is_some(), || world.stand(entity, mover, held, id, body, &at, PICK_UP_USE, false).map(|s| s.0)))
            }
            PropState::Held => {
                let (body, spot) = (prop?.0, e.spot?);
                Some(e.feet_for(true, spot.pos.to_f64().as_vec3(), within, mover.animator.is_some(), || world.stand_to_place(entity, mover, held, body, &spot)))
            }
            _ => None,
        };
        // A paused errand reads no target (and the reaction moves the body it would be chosen from).
        let there = !paused && target(&mut e, &mut world).is_some_and(near);
        let key = actor.map_or(UserKey::Actor(sf_ids::ActorKey(0)), |a| UserKey::Actor(a.0));
        let (recipient, recipient_at) = match e.run.to() {
            ErrandTo::Give(r) => world.recipient(space, r, feet, s.reach_m, prop.map(|(b, _)| b)),
            ErrandTo::Place => (Recipient::Gone, None),
        };
        let input = ErrandInput {
            now_s,
            paused,
            prop: state,
            at_prop: state == PropState::Loose && there,
            at_place: state == PropState::Held && there,
            recipient,
            walk_failed: nav.as_deref().is_some_and(|n| n.failed.is_some()),
            pick_refused: refused.is_some_and(|r| r.prop == e.prop),
        };
        let goal = e.run.step(&input, f64::from(s.give_wait_s));
        // The spot: chosen when the carry starts, again around the feet once placing here (module docs, "Spot").
        let here = e.run.placing_here();
        if matches!(goal, ErrandGoal::WalkToPlace | ErrandGoal::Place)
            && (e.spot.is_none() || (here && !e.spot_here))
            && let Some(nav) = nav.as_deref()
        {
            let (anchor, filter) = match (&e.place, here) {
                (Some((at, placement, filter)), false) => ((at.to_f64().as_vec3(), *placement), filter.clone()),
                _ => ((feet, None), TagFilter::default()),
            };
            e.spot = Some(world.choose_spot(nav, space, key, anchor, &filter, s.spot_radius_m, e.prop));
            e.spot_here = here;
        }
        let own_mps = *e.walk_mps.get_or_insert_with(|| nav.as_deref().map_or(1.0, |n| n.follower.speed));
        let walk_speed = walker.as_deref().and_then(Routine::walk_speed).unwrap_or(own_mps);
        let carry_speed = walk_speed * held.map_or(1.0, |h| h.gates.speed_mul);
        let mut owns = !paused;
        match goal {
            ErrandGoal::WalkToProp | ErrandGoal::WalkToPlace | ErrandGoal::WalkToRecipient(_) => {
                let (target, speed) = match goal {
                    ErrandGoal::WalkToProp => (target(&mut e, &mut world), walk_speed),
                    ErrandGoal::WalkToPlace => (target(&mut e, &mut world), carry_speed),
                    _ => (recipient_at, carry_speed),
                };
                match (nav.as_deref_mut(), target) {
                    (Some(n), Some(t)) => {
                        let goal = world.floor(n, space, t).unwrap_or(t);
                        walk(n, queries.as_deref_mut(), space, &mut e.walk, goal, speed, s.reach_m);
                        if let Some(w) = walker.as_deref_mut() {
                            w.release();
                        }
                    }
                    _ => owns = false,
                }
            }
            ErrandGoal::Pick | ErrandGoal::Place | ErrandGoal::Give(_) | ErrandGoal::Wait | ErrandGoal::None => {
                if let Some(n) = nav.as_deref_mut()
                    && e.walk.take().is_some()
                {
                    clear_corridor_goal(n, queries.as_deref_mut());
                    n.follower.speed = walk_speed;
                }
                match goal {
                    ErrandGoal::Pick if !e.asked => {
                        hold.write(HoldProp { holder: entity, prop: e.prop });
                        e.asked = true;
                    }
                    ErrandGoal::Place if !e.released => {
                        let at = e.spot.unwrap_or(WorldTransform { pos: world_pos(feet), ..WorldTransform::IDENTITY });
                        let_go.write(LetGo { holder: entity, at: Some(at) });
                        if !here {
                            // It was sent there: there it belongs.
                            world.move_home(e.prop(), &at);
                        }
                        e.released = true;
                    }
                    ErrandGoal::Give(to) if !e.released => {
                        give.write(GiveProp { giver: entity, receiver: to });
                        e.released = true;
                    }
                    _ => {}
                }
            }
        }
        if matches!(goal, ErrandGoal::Wait | ErrandGoal::WalkToRecipient(_)) {
            // A hand-over that did not take is asked again once the recipient is ready again.
            e.released = false;
        }
        body.set(Part::Errand, Some(errand_ask(owns)));
        if let ErrandStage::Done(result) = e.run.stage() {
            info!("errand: {entity:?} {:?} -> {result:?}", e.prop);
            done.write(ErrandDone { holder: entity, prop: e.prop, result });
            commands.entity(entity).remove::<WalkerErrand>();
            body.set(Part::Errand, None);
            if let Some(n) = nav.as_deref_mut() {
                clear_corridor_goal(n, queries.as_deref_mut());
                n.follower.speed = walk_speed;
            }
        }
    }
}

#[cfg(test)]
#[path = "errand_tests.rs"]
pub(crate) mod tests;
