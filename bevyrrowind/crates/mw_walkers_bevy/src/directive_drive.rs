//! What Morrowind fills in for the engine's drive of an actor's directives ([`sf_people_bevy::directive_drive`];
//! `docs/specs/ai-adapter.md` "Packages -> directives", slice `MA2d2`): its stack rules, the wander, the packages' extras,
//! who opens which lock, the player's body, the follow ends of scripts and what the scripts read ([`crate::script_ai`]).
//!
//! What the engine's rules are here, in `OpenMW`:
//! - `AI_W` is a `StayNear`: its home is where the actor first serves it (`aiwander.cpp` @ 5f3aafb, 293-297; `OpenMW` saves
//!   it, ours is taken again), distance 0 is a post (`WanderPlanner::keeps_post`), its duration the directive's `Limit`.
//! - `AI_T` is a `GoTo`: range and end condition of `aitravel.cpp` @ 5f3aafb, 23-29 and 101-123 (the `ai.travel.*` defaults).
//! - `AI_F`, `AI_E`: [`sf_people_bevy::follow`], `aiescort.cpp` @ 4e718b50, 82-133.
//! - An empty stack runs nothing (`aisequence.cpp` @ 5f3aafb, 264-268).
//! - Who opens doors: [`record_opens_doors`]; [`crate::link_cross`] moves a body that crossed one. The lamp round
//!   ([`crate::lamp_round`]) hosts a free-time `Use`, the far tier ([`crate::logical`]) who has no body.

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use bevy_ecs::system::{SystemParam, SystemParamItem};
use bevy_math::Vec3;
use mw_ai::packages::PackageExtra;
use mw_ai::{MorrowindPolicy, Wander};
use mw_game_core::player::{HOST_KEY, PlayerBody};
use sf_action_bevy::ActionBody;
use sf_ai::{DirectiveDone, DirectiveId, DirectiveStack, GameTime, MoveOperatorIds};
use sf_ai_bevy::AiActor;
use sf_character_bevy::Character;
use sf_controller_bevy::{Avoider, ControllerSystems};
use sf_coords::WorldPos;
use sf_ids::ActorKey;
use sf_nav::DoorState;
use sf_people_bevy::activity::{DirectiveEnds, End, end_directive};
use sf_people_bevy::directive_drive::{DirectiveSystems, Extras, Reacts, Routines, Stay};
use sf_people_bevy::slot_use::Routine;
use sf_world::{LinkId, Location, WorldspaceId};

pub use sf_people_bevy::directive_drive::{DirectiveDrive, DirectiveDriveStats, TravelSettings, follow_renewals};

use crate::directives::{AiPackageExtras, Renewing};
use crate::door_openers::{DoorOpeners, Opener};
use crate::follow_ends::FollowEnds;
use crate::reaction::{Reaction, ReactionSystems};
use crate::script_ai::{AiRuns, Served, record_runs};
use crate::walkers::{Walker, WalkerContent, WanderVocab, apply_held_intent, drive, new_walker, record_opens_doors, record_walk_speed};

/// The drive between the reactions and the wander, and the followers' turn to their leader.
pub(crate) fn add(app: &mut App) {
    sf_people_bevy::directive_drive::add::<MwRoutines>(app);
    app.configure_sets(FixedUpdate, DirectiveSystems.after(ReactionSystems::React).before(drive)).add_systems(
        FixedUpdate,
        sf_people_bevy::follow::face_leaders.in_set(sf_ai_bevy::AiThinkSystems).in_set(ControllerSystems::Drive).after(apply_held_intent).before(ReactionSystems::Apply),
    );
}

/// Morrowind's people under their directives (module docs).
pub struct MwRoutines;

/// What [`MwRoutines`] reads and writes.
#[derive(SystemParam)]
pub struct MwWorld<'w, 's> {
    vocab: Option<Res<'w, WanderVocab>>,
    content: Option<Res<'w, WalkerContent>>,
    /// `MA8g1`: the locked links their owners and key holders pass.
    openers: Option<Res<'w, DoorOpeners>>,
    ends: Option<Res<'w, FollowEnds>>,
    runs: Option<ResMut<'w, AiRuns>>,
    characters: Query<'w, 's, &'static Character>,
    players: Query<'w, 's, &'static ActionBody, With<PlayerBody>>,
}

impl MwWorld<'_, '_> {
    fn record(&self, body: Entity) -> Option<(&WalkerContent, &Character)> {
        self.content.as_deref().zip(self.characters.get(body).ok())
    }
}

/// The wander of the package behind directive `id`.
fn package(extras: Option<&AiPackageExtras>, id: DirectiveId) -> Option<Wander> {
    match extras.and_then(|e| e.get(id)) {
        Some(PackageExtra::Wander(wander) | PackageExtra::Post(wander)) => Some(*wander),
        _ => None,
    }
}

impl Routines for MwRoutines {
    type Policy = MorrowindPolicy;
    type Walker = Walker;
    type Reaction = Reaction;
    type Extras = AiPackageExtras;
    type Served = Served;
    type Opener = Opener;
    type World = MwWorld<'static, 'static>;

    fn outside() -> Option<WorldspaceId> {
        Some(mw_world::ids::exterior())
    }

    fn operators(world: &MwWorld<'_, '_>) -> MoveOperatorIds {
        world.vocab.as_ref().map_or_else(|| mw_ai::wander_library().operators, |v| v.0.operators)
    }

    fn player(world: &MwWorld<'_, '_>, who: ActorKey) -> Option<(WorldPos, Vec3)> {
        let body = world.players.iter().next().filter(|_| who == ActorKey::player(HOST_KEY))?;
        Some((body.loco.position, body.loco.motion.velocity))
    }

    fn follow_end<'a>(world: &'a SystemParamItem<'_, '_, Self::World>, follower: ActorKey, id: DirectiveId) -> Option<&'a Location> {
        world.ends.as_deref()?.get(follower, id)
    }

    fn opens_doors(world: &MwWorld<'_, '_>, body: Entity) -> bool {
        world.record(body).is_none_or(|(content, character)| record_opens_doors(content, character))
    }

    fn opener(world: &MwWorld<'_, '_>, body: Entity) -> Option<Opener> {
        world.record(body).and_then(|(content, character)| Opener::of(&content.db, character))
    }

    /// `MA8g1`: a lock the actor opens reads `Closed` ([`DoorOpeners::state_for`]).
    fn door<'o>(world: &MwWorld<'_, '_>, link: LinkId, state: DoorState, opener: &dyn Fn() -> Option<&'o Opener>) -> DoorState
    where
        Opener: 'o,
    {
        world.openers.as_ref().map_or(state, |o| o.state_for(link, state, opener()))
    }

    fn walk_speed(world: &MwWorld<'_, '_>, body: Entity) -> Option<f32> {
        world.record(body).and_then(|(content, character)| record_walk_speed(content, character))
    }

    fn walker(
        world: &MwWorld<'_, '_>,
        body: Entity,
        stay: &Stay,
        extras: Option<&AiPackageExtras>,
        space: &WorldspaceId,
        speed: f32,
    ) -> Option<(Walker, Avoider)> {
        // The stack's `Limit` counts the duration; the walker keeps none.
        let wander = package(extras, stay.id).unwrap_or(Wander {
            distance: stay.radius,
            duration_hours: 0.0,
            game_hour: 0,
            idle_chances: [0; 8],
            repeat: false,
        });
        let at = Location::new(space.clone(), stay.home);
        let idle_mult = world.content.as_ref().map(|c| c.idle_mult);
        Some(new_walker(body, Wander { distance: stay.radius, ..wander }, (&at, stay.facing), speed, idle_mult, world.vocab.as_deref()))
    }

    /// The wander's home, radius and idle table (when the directive has one); a change ends the paused step and the wander
    /// re-chooses.
    fn retarget(walker: &mut Walker, stay: &Stay, extras: Option<&AiPackageExtras>, yaw: f32) -> bool {
        let planner = &mut walker.driver.planner;
        let idles = package(extras, stay.id).map_or(planner.wander.idle_chances, |p| p.idle_chances);
        #[allow(clippy::float_cmp)] // the same package's value: equal unless it is another directive
        let same = planner.home == stay.home && planner.wander.distance == stay.radius && planner.wander.idle_chances == idles
            // A body that came in on its post, turned: only there does the yaw matter.
            && (!planner.keeps_post() || planner.facing == Some(stay.facing));
        if same {
            return false;
        }
        planner.home = stay.home;
        planner.facing = Some(stay.facing);
        planner.wander.distance = stay.radius;
        planner.wander.idle_chances = idles;
        walker.face(yaw);
        true
    }

    fn served(stack: &DirectiveStack) -> Served {
        Served::of(stack)
    }

    fn ran(world: &mut MwWorld<'_, '_>, ran: &[(ActorKey, Served)], events: &[DirectiveDone]) {
        if let Some(runs) = world.runs.as_mut() {
            record_runs(runs, ran, events);
        }
    }
}

impl Reacts for Reaction {
    fn walk_speed(&self) -> Option<f32> {
        self.walk_speed
    }
}

impl Extras for AiPackageExtras {
    fn follow(&mut self, renewed: &[(DirectiveId, DirectiveId)]) {
        Self::follow(self, renewed);
    }

    fn posted(&self, id: DirectiveId) -> bool {
        matches!(self.get(id), Some(PackageExtra::Post(_)))
    }

    fn follow_until(&self, id: DirectiveId) -> Option<&Location> {
        match self.get(id) {
            Some(PackageExtra::FollowUntil(end)) => Some(end),
            _ => None,
        }
    }
}

/// What Morrowind keeps beside a stack, when an activity ends its directive ([`DirectiveEnds`]): its packages repeat, their
/// extras and the drive's homes follow, and the scripts read what ran.
#[derive(SystemParam)]
pub struct PackageEnds<'w, 's> {
    actors: Query<'w, 's, (&'static AiActor, Option<&'static mut DirectiveDrive>, Option<&'static mut AiPackageExtras>)>,
    runs: Option<ResMut<'w, AiRuns>>,
}

impl DirectiveEnds for PackageEnds<'static, 'static> {
    fn end(param: &mut PackageEnds<'_, '_>, body: Entity, stack: &mut DirectiveStack, how: (DirectiveId, End), now: GameTime) {
        let Ok((actor, mut drive, mut extras)) = param.actors.get_mut(body) else { return };
        let (policy, mut events) = (Renewing::default(), Vec::new());
        let served = Served::of(stack);
        end_directive(stack, how, now, &policy, &mut events);
        follow_renewals(&policy, drive.as_deref_mut(), extras.as_mut(), stack);
        if let Some(runs) = param.runs.as_mut().filter(|_| !events.is_empty()) {
            record_runs(runs, &[(actor.0, served)], &events);
        }
    }
}
