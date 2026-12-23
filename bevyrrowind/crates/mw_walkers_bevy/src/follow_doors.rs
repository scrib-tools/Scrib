//! Who follows the player comes through a load door, and on a paid trip, with them (`docs/specs/ai-adapter.md` "Doors and followers";
//! `followers.md` "Through doors as built"): one body, on the other side before the fade lifts, still following.
//!
//! While the fade goes out for a travel that takes the party ([`StartTravel::party`]), [`note_party`] keeps who
//! follows the player near them. The frame the player arrives, [`cross_with_leader`] takes each out of the place they
//! left and puts them down at the player's landing, before the arrival's autosave is written; it then waits, the screen
//! still black ([`FadeTransition::hold`]), for their body there and stands it on a clear spot beside the player.
//!
//! - **Who** (`OpenMW` `actors.cpp` @ 4e718b50 `getActorsFollowing`, `actionteleport.cpp` 24-83): the living whose stack
//!   holds a Follow of the player, or of someone who follows them, under nothing but wandering and reactions
//!   ([`leader_of`]; an escort leads, it does not follow), at most `mw.ai.follow.door_m` from the player.
//!   A follower near a drawn weapon is a fighter (its body an `ActionBody`): it comes along the same, out as the one body it
//!   is, in as a walker.
//! - **Who stays**: one whose script says `stayoutside`, when going inside from the exterior ([`StaysOutside`]); one
//!   who fights the player, who then gives the fight up; one who is running away ([`AiFlight`]), from anybody, until safe;
//!   one a script hid ([`crate::hidden`]). Hidden on the way, they are put down at the landing without a body, and nobody
//!   waits for them.
//! - **On a trip**: the same, with its [`StartTravel::party`]; [`travel_company`] tells the counter beforehand whom to
//!   charge for (`travelwindow.cpp` @ 4e718b50, 75-80).
//! - **Out**: `Streaming::despawn_from`, as an actor's own door crossing ([`crate::link_cross`]), but never stored as
//!   tier 0: a stored actor gets a body only while nobody looks. A cell with work in flight refuses, and the next frame
//!   tries again; one that left Active has no list to take it from, and the body goes by hand. The overlay holds the
//!   actor at the landing from the arrival frame on, so no cell load and no save finds a second one.
//! - **In**: a cell still to load spawns the body from the overlay; one already Active gets it by `Streaming::spawn_into`
//!   (which refuses twins). [`clear_spots`] picks the spot on the navmesh, behind and beside the player first. No navmesh
//!   once the fade lifts: the landing itself, as `OpenMW`.
//! - **Left behind**: the player went on before the body came. The next door takes them along; any other way they are
//!   kept at the landing as tier 0, like every actor of a place nobody is in.

use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI};
use std::sync::{Arc, PoisonError};

use bevy_app::App;
use bevy_ecs::message::{MessageCursor, Messages};
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_log::info;
use bevy_math::Vec3;
use mw_game_core::doors::ARRIVAL_EYE_M;
use mw_game_core::player::{HOST_KEY, PlayerBody};
use sf_action_bevy::ActionBody;
use sf_ai::{DirectiveKind, DirectiveStack, FaceTarget, PerceptTarget};
use sf_ai_bevy::body::{AiBody, loco};
use sf_ai_bevy::{AiActor, AiDirectives, AiFlight, AiHostilities, AiLogical};
use sf_character_bevy::{CharacterPlacement, Characters};
use sf_controller_bevy::{Dormant, Mover};
use sf_coords::WorldPos;
use sf_ids::{ActorKey, GameInstant};
use sf_nav::{AgentClassId, DEFAULT_EXTENT, NavBackend, QueryFilter};
use sf_nav_bevy::{NavCorridor, NavMeshes};
use sf_sky_bevy::GameClock;
use sf_tunables_bevy::TunablesAppExt;
use sf_tunables_bevy::sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};
use sf_world::{IndexedPlacement, Level, Location, Placement, PlacementId, WorldspaceId};
use sf_world_bevy::{ActiveWorldspace, FadeTransition, PlacementSpawners, StartTravel, Streaming, TravelArrived, WorldOverlay};

use crate::crossing::BodyCell;
use crate::hidden::is_hidden;
use crate::physics::Dead;
use crate::poses::{ResidentActors, content_turn, held_placement, placement_rotation};
use crate::script_ai::{AiPackageKind, package_kind};
use crate::walkers::{ActorSpace, Walker};

/// `mw.ai.follow.door_m`: [`FollowDoorSettings::door_m`].
pub const FOLLOW_DOOR_M: Def<f32> = def!(float "mw.ai.follow.door_m" = 11.43)
    .range(0.0, 200.0)
    .unit(Unit::Meters)
    .help("Followers at most this far from the player come through a load door and on a paid trip with them")
    .source(Source::Reference("OpenMW actionteleport.cpp getFollowers 800 units"))
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `mw.ai.follow.door_step_m`: [`FollowDoorSettings::step_m`].
pub const FOLLOW_DOOR_STEP_M: Def<f32> = def!(float "mw.ai.follow.door_step_m" = 1.2)
    .range(0.0, 10.0)
    .unit(Unit::Meters)
    .help("How far from the player's landing the followers stand behind a load door (a second ring at twice this)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// This module's tunables, for the game catalog.
pub const TUNABLES: &[&dyn AnyDef] = &[&FOLLOW_DOOR_M, &FOLLOW_DOOR_STEP_M];

/// The live values of [`TUNABLES`].
#[derive(Resource, Clone, Copy, Debug)]
pub(crate) struct FollowDoorSettings {
    /// How near the player a follower must be to come along.
    door_m: f32,
    /// The distance of the first ring of spots from the landing.
    step_m: f32,
}

impl Default for FollowDoorSettings {
    fn default() -> Self {
        Self { door_m: FOLLOW_DOOR_M.default_value(), step_m: FOLLOW_DOOR_STEP_M.default_value() }
    }
}

type Stays = Arc<dyn Fn(&World, ActorKey) -> bool + Send + Sync>;

/// Whether an actor's script keeps it from following inside from the exterior (its local `stayoutside`), installed by
/// whoever runs the scripts. Without it nobody is kept.
#[derive(Resource, Clone)]
pub struct StaysOutside(pub Stays);

/// Who comes through the door with the player.
#[derive(Resource, Debug, Default)]
pub(crate) struct DoorParty {
    noted: Option<Noted>,
    coming: Vec<Coming>,
}

/// The followers near the player as the screen goes black.
#[derive(Debug)]
struct Noted {
    traveler: Entity,
    from: WorldspaceId,
    to: Location,
    who: Vec<(ActorKey, PlacementId)>,
}

/// A follower on the way to the player's landing.
#[derive(Debug)]
struct Coming {
    key: ActorKey,
    id: PlacementId,
    /// Where it stood in the lists, moved to the landing once it is `out`.
    kept: Placement,
    /// The player's landing, at the feet, and the way they face there.
    to: Location,
    yaw: f32,
    /// Its place among those who came along.
    nth: usize,
    /// It left the place the player left.
    out: bool,
}

/// Who follows the player near enough to come along.
#[derive(SystemParam)]
pub struct Company<'w, 's> {
    settings: Option<Res<'w, FollowDoorSettings>>,
    active: Option<Res<'w, ActiveWorldspace>>,
    stacks: Option<Res<'w, AiDirectives>>,
    players: Query<'w, 's, &'static ActionBody, With<PlayerBody>>,
    #[allow(clippy::type_complexity)]
    bodies: Query<'w, 's, (&'static AiActor, &'static CharacterPlacement, AiBody, &'static ActorSpace, Option<&'static AiFlight>), Without<Dead>>,
}

impl Company<'_, '_> {
    /// The place the player is in and who would come along from near them there; `None` without a player in a world.
    fn near(&self) -> Option<(WorldspaceId, Vec<(ActorKey, PlacementId)>)> {
        let from = self.active.as_ref()?.0.clone()?;
        let at = self.players.iter().next()?.loco.position;
        let stacks = self.stacks.as_deref()?;
        let door_m = self.settings.as_deref().copied().unwrap_or_default().door_m;
        let led: Vec<(ActorKey, ActorKey)> =
            self.bodies.iter().filter_map(|(a, ..)| Some((a.0, leader_of(stacks.get(a.0)?)?))).collect();
        let who = party_of(ActorKey::player(HOST_KEY), &led)
            .into_iter()
            .filter_map(|key| {
                let (_, id, body, space, flight) = self.bodies.iter().find(|(a, ..)| a.0 == key)?;
                if flight.is_some_and(|f| !f.over) {
                    return None;
                }
                let near = space.0 == from && at.delta_f32(loco(body).position).length() <= door_m;
                near.then_some((key, id.0))
            })
            .collect();
        Some((from, who))
    }
}

/// Who would come along if the player travelled now.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TravelCompany {
    /// To a place outside.
    pub outside: Vec<ActorKey>,
    /// To a place inside: not who stays outside.
    pub inside: Vec<ActorKey>,
}

/// Whom a paid trip takes along, as [`set_out`] decides it on arrival (a system: pipe it to the counter).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn travel_company(world: &World, company: Company<'_, '_>) -> TravelCompany {
    let Some((from, near)) = company.near() else { return TravelCompany::default() };
    let foe = |key| world.get_resource::<AiHostilities>().is_some_and(|h| h.hostile(key, PerceptTarget::Player(HOST_KEY)));
    let outside: Vec<ActorKey> = near.into_iter().map(|(key, _)| key).filter(|key| !foe(*key)).collect();
    let stays = world.get_resource::<StaysOutside>().filter(|_| from == mw_world::ids::exterior());
    let inside = outside.iter().copied().filter(|key| !stays.is_some_and(|s| (s.0)(world, *key))).collect();
    TravelCompany { outside, inside }
}

/// Registers the door party on the walkers' schedule.
pub fn add(app: &mut App) {
    app.init_resource::<DoorParty>().init_resource::<FollowDoorSettings>();
    let _door = app.add_tunable(&FOLLOW_DOOR_M).bind_resource(|s: &mut FollowDoorSettings, v| s.door_m = v);
    let _step = app.add_tunable(&FOLLOW_DOOR_STEP_M).bind_resource(|s: &mut FollowDoorSettings, v| s.step_m = v);
    app.add_systems(
        bevy_app::Update,
        (
            note_party.before(sf_world_bevy::StreamingSystems::Transition).run_if(resource_exists::<FadeTransition>),
            cross_with_leader.after(sf_world_bevy::StreamingSystems::Transition).after(crate::crossing::rehome_crossers),
        ),
    );
}

/// Whom the actor of `stack` follows (module docs, "Who").
fn leader_of(stack: &DirectiveStack) -> Option<ActorKey> {
    followed(stack.iter().map(|d| &d.spec.kind))
}

/// [`leader_of`] over what a stack holds, top first.
fn followed<'a>(kinds: impl IntoIterator<Item = &'a DirectiveKind>) -> Option<ActorKey> {
    for kind in kinds {
        match (kind, package_kind(kind)) {
            (DirectiveKind::Follow(who), _) => return Some(*who),
            (_, Some(AiPackageKind::Wander) | None) => {}
            _ => return None,
        }
    }
    None
}

/// Of `led` (actor, leader), everyone who follows `leader`, or someone who does.
fn party_of(leader: ActorKey, led: &[(ActorKey, ActorKey)]) -> Vec<ActorKey> {
    let mut party = vec![leader];
    let mut next = 0;
    while next < party.len() {
        let of = party[next];
        next += 1;
        for (who, by) in led {
            if *by == of && !party.contains(who) {
                party.push(*who);
            }
        }
    }
    party.remove(0);
    party
}

/// `Update`, before the fade moves the player: who is with them, kept fresh until they arrive; and the black screen
/// held while somebody is still on the way.
fn note_party(mut fade: ResMut<FadeTransition>, mut party: ResMut<DoorParty>, company: Company<'_, '_>) {
    if !party.coming.is_empty() {
        fade.hold();
    }
    let noted = fade.departing().filter(|t| t.party).and_then(|StartTravel { traveler, to, .. }| {
        let (from, who) = company.near()?;
        Some(Noted { traveler: *traveler, from, to: to.clone(), who })
    });
    if noted.is_some() || party.noted.is_some() {
        party.noted = noted;
    }
}

/// `Update`, exclusive, after the fade moved the player: takes the noted followers along and brings them in (module
/// docs).
fn cross_with_leader(world: &mut World, mut cursor: Local<MessageCursor<TravelArrived>>) {
    let arrived: Vec<TravelArrived> =
        world.get_resource::<Messages<TravelArrived>>().map(|m| cursor.read(m).cloned().collect()).unwrap_or_default();
    let Some(mut party) = world.get_resource_mut::<DoorParty>() else { return };
    if arrived.is_empty() && party.coming.is_empty() {
        return;
    }
    let mut coming = std::mem::take(&mut party.coming);
    let noted = if arrived.is_empty() { None } else { party.noted.take() };
    for travel in &arrived {
        if travel.reload {
            // The world they were in is gone; the loaded one holds them where the save did.
            coming.clear();
        } else if let Some(noted) = noted.as_ref().filter(|n| n.traveler == travel.traveler && n.to == travel.to) {
            set_out(world, noted, travel, &mut coming);
        }
    }
    let Some(spawners) = world.get_resource::<PlacementSpawners>().cloned() else { return };
    if !coming.is_empty() && world.contains_resource::<Streaming>() {
        world.resource_scope(|world, mut streaming: Mut<Streaming>| {
            coming.retain_mut(|c| {
                if !c.out {
                    take_out(world, &mut streaming, &spawners, c);
                }
                if c.out && is_hidden(world, c.id) {
                    return false;
                }
                !(c.out && bring_in(world, &mut streaming, &spawners, c))
            });
        });
    }
    if let Some(mut party) = world.get_resource_mut::<DoorParty>() {
        party.coming = coming;
    }
}

/// The player came through a door: who of `noted` comes too joins `coming`, and so does who was still on the way to
/// where the player left from.
fn set_out(world: &mut World, noted: &Noted, travel: &TravelArrived, coming: &mut Vec<Coming>) {
    let to = Location::new(travel.to.worldspace.clone(), travel.to.pos.offset(Vec3::NEG_Y * ARRIVAL_EYE_M));
    // The camera looks along -Z, a body along +Z.
    let look = travel.rotation * Vec3::NEG_Z;
    let yaw = look.x.atan2(look.z);
    let exterior = mw_world::ids::exterior();
    let inside = noted.from == exterior && to.worldspace != exterior;
    let stays = world.get_resource::<StaysOutside>().cloned().filter(|_| inside);
    let player = PerceptTarget::Player(HOST_KEY);

    coming.retain(|c| !noted.who.iter().any(|(key, _)| *key == c.key));
    let late: Vec<PlacementId> = coming.iter().map(|c| c.id).filter(|id| body_of(world, *id).is_none()).collect();
    for c in coming.iter_mut().filter(|c| late.contains(&c.id) && c.to.worldspace == noted.from) {
        (c.to, c.yaw) = (to.clone(), yaw);
        put_down(world, c);
    }
    let mut left = 0;
    for &(key, id) in &noted.who {
        if is_hidden(world, id) {
            continue;
        }
        if stays.as_ref().is_some_and(|s| (s.0)(world, key)) {
            left += 1;
            continue;
        }
        if world.get_resource::<AiHostilities>().is_some_and(|h| h.hostile(key, player)) {
            world.resource_mut::<AiHostilities>().entry(key).drop_target(player);
            left += 1;
            continue;
        }
        let kept = world.get_resource::<ResidentActors>().zip(world.get_resource::<WorldOverlay>()).and_then(|(r, o)| {
            held_placement(r, o, id)
        });
        // Nothing lists this body (it is not streamed): nowhere to take it from or to keep it.
        let Some(kept) = kept else { continue };
        let nth = coming.iter().map(|c| c.nth + 1).max().unwrap_or(0);
        coming.push(Coming { key, id, kept, to: to.clone(), yaw, nth, out: false });
    }
    if left + coming.len() > 0 {
        info!("followers: {} come along to {}, {left} stay", coming.len(), to.worldspace.as_str());
    }
}

/// The body of placement `id`, with its worldspace.
fn body_of(world: &mut World, id: PlacementId) -> Option<(Entity, Option<WorldspaceId>)> {
    let mut bodies = world.query::<(Entity, &CharacterPlacement, Option<&ActorSpace>)>();
    bodies.iter(world).find(|(_, p, _)| p.0 == id).map(|(e, _, space)| (e, space.map(|s| s.0.clone())))
}

/// Writes `c` at its landing: the overlay lists it there and nowhere else, tier 0 does not hold it, no Active list or
/// kept map answers for it.
fn put_down(world: &mut World, c: &mut Coming) {
    c.kept.transform.pos = c.to.pos;
    c.kept.transform.rotation = placement_rotation(c.yaw, content_turn(world.get_resource::<Characters>()));
    if let Some(overlay) = world.get_resource::<WorldOverlay>() {
        overlay.0.write().unwrap_or_else(PoisonError::into_inner).move_to(&c.kept, &c.to, c.kept.transform.rotation);
    }
    if let Some(mut resident) = world.get_resource_mut::<ResidentActors>() {
        resident.away_mut().remove(&c.id);
        resident.forget(c.id);
    }
    if let Some(mut store) = world.get_resource_mut::<AiLogical>() {
        store.remove(c.key);
    }
}

/// Takes `c`'s body out of the place the player left. A cell with work in flight keeps it a frame longer; the overlay
/// has it at the landing meanwhile.
fn take_out(world: &mut World, streaming: &mut Streaming, spawners: &PlacementSpawners, c: &mut Coming) {
    if let Some((entity, _)) = body_of(world, c.id) {
        let cell = world.get::<BodyCell>(entity).cloned();
        let taken = cell.as_ref().is_some_and(|b| {
            streaming.despawn_from(world, spawners, &b.worldspace, b.cell, c.id, entity).is_some()
        });
        if !taken {
            if cell.is_some_and(|b| streaming.in_flight(&b.worldspace, b.cell)) {
                put_down(world, c);
                return;
            }
            world.entity_mut(entity).despawn();
        }
    }
    put_down(world, c);
    c.out = true;
}

/// Brings `c` in at its landing; true once it needs nothing more: its body stands there, or it was left behind.
fn bring_in(world: &mut World, streaming: &mut Streaming, spawners: &PlacementSpawners, c: &mut Coming) -> bool {
    let holding = world.get_resource::<FadeTransition>().is_some_and(FadeTransition::is_holding);
    let Some((entity, space)) = body_of(world, c.id) else {
        let cell = streaming.partition(&c.to.worldspace).cell_of(c.to.pos);
        let level = streaming.scheduler().level(&c.to.worldspace, cell);
        if level == Level::Active && !streaming.in_flight(&c.to.worldspace, cell) {
            let placement = IndexedPlacement { placement: c.kept.clone(), radius: 0.0 };
            let _ = streaming.spawn_into(world, spawners, &c.to.worldspace, cell, placement);
        }
        let gone = level == Level::Unloaded && !holding && !streaming.in_flight(&c.to.worldspace, cell);
        let elsewhere = world.get_resource::<ActiveWorldspace>().is_none_or(|a| a.0.as_ref() != Some(&c.to.worldspace));
        if gone && elsewhere {
            leave_behind(world, c);
        }
        return gone && elsewhere;
    };
    if space.is_some_and(|s| s != c.to.worldspace) {
        // The place they left loaded its copy of the list before they were out of it.
        c.out = false;
        return false;
    }
    let there = world.entity(entity);
    if !there.contains::<Mover>() && !there.contains::<ActionBody>() {
        return false;
    }
    let step_m = world.get_resource::<FollowDoorSettings>().copied().unwrap_or_default().step_m;
    let spots = world.get_resource::<NavMeshes>().and_then(|meshes| {
        let default = || QueryFilter::for_class(&mw_bake::nav::areas(), mw_bake::nav::HUMANOID);
        let (class, filter) =
            world.get::<NavCorridor>(entity).map_or_else(|| (mw_bake::nav::HUMANOID, default()), |n| (n.class, n.filter.clone()));
        clear_spots(&*meshes.0, class, &filter, &c.to, c.yaw, step_m)
    });
    let spot = match spots {
        Some(spots) => spots.get(c.nth).or(spots.last()).copied(),
        // The navmesh may still come while the screen is black.
        None if holding => return false,
        None => None,
    };
    stand(world, entity, spot.unwrap_or(c.to.pos), c.yaw);
    if let Some(mut store) = world.get_resource_mut::<AiLogical>() {
        store.remove(c.key);
    }
    // Asleep until the ground is in: the next frames put it back should tier 0 have moved it.
    !(holding && world.entity(entity).contains::<Dormant>())
}

/// Stands `entity` at `at` facing `yaw`, without drawing the way there.
fn stand(world: &mut World, entity: Entity, at: WorldPos, yaw: f32) {
    if let Some(mut mover) = world.get_mut::<Mover>(entity) {
        mover.loco.position = at;
        mover.loco.motion.velocity = Vec3::ZERO;
        mover.loco.motion.acceleration = Vec3::ZERO;
        mover.loco.motion.yaw = yaw;
        mover.measured = Vec3::ZERO;
        mover.snap();
    }
    // Near a drawn weapon the body may be a fighter's already.
    if let Some(mut body) = world.get_mut::<ActionBody>(entity) {
        body.teleport(at, yaw);
    }
    if let Some(mut walker) = world.get_mut::<Walker>(entity) {
        walker.release_held_intent();
        walker.driver.face(FaceTarget::Yaw(yaw), 0.0);
    }
}

/// Keeps `c` at its landing without a body, as [`crate::link_cross`] keeps an actor that went through a door.
fn leave_behind(world: &mut World, c: &Coming) {
    if let Some(mut resident) = world.get_resource_mut::<ResidentActors>() {
        resident.away_mut().insert(c.id, (c.to.worldspace.clone(), c.kept.clone()));
    }
    let now = world.get_resource::<GameClock>().map_or(GameInstant::ZERO, |clock| clock.now);
    if let Some(mut store) = world.get_resource_mut::<AiLogical>() {
        store.demote(c.key, c.to.clone(), now);
    }
}

/// The ways around the landing, from the player's back to their front.
const AROUND: [f32; 8] =
    [PI, FRAC_PI_2, -FRAC_PI_2, 3.0 * FRAC_PI_4, -3.0 * FRAC_PI_4, FRAC_PI_4, -FRAC_PI_4, 0.0];

/// The spots a step and two around `landing` (facing `yaw`) that a straight walk from it reaches, behind and beside
/// first. `None`: no navmesh there.
fn clear_spots(
    nav: &dyn NavBackend,
    class: AgentClassId,
    filter: &QueryFilter,
    landing: &Location,
    yaw: f32,
    step_m: f32,
) -> Option<Vec<WorldPos>> {
    let from = nav.nearest(landing, class, DEFAULT_EXTENT, filter)?;
    let ring = |step: f32| {
        AROUND.iter().map(move |turn| {
            let (x, z) = (yaw + turn).sin_cos();
            landing.pos.offset(Vec3::new(x, 0.0, z) * step)
        })
    };
    let clear = ring(step_m).chain(ring(2.0 * step_m)).filter_map(|to| {
        let ray = nav.raycast(&from, &Location::new(landing.worldspace.clone(), to), filter).ok()?;
        (!ray.hit).then_some(ray.end.pos)
    });
    Some(clear.collect())
}

#[cfg(test)]
#[path = "follow_doors_tests.rs"]
mod tests;
