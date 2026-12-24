//! A use that goes on until something ends it (`docs/specs/interaction-outcomes.md` "As built (held)"): an approved use
//! whose outcome is `held` stays in [`HeldUses`] with the states it added, which no save keeps.
//!
//! - **Start** ([`crate::outcome`]'s apply): one per actor and one per target; a new one ends the old one first.
//! - **End** ([`HeldUseSystems`], `FixedUpdate`, once a tick's move is chosen and before it is made): a state it added is
//!   gone (the verb that stops it removes it, or its time is up), the object or the user is gone, the user is down, or did
//!   what `until` names. Whatever the reason, the states it added go, and one [`HeldUseEnded`] says why.
//! - **The stick** ends it only once it was at rest since the start: someone who walks up and presses is still pushing it.
//!   Until then the user stands still, or they would walk away playing.
//! - A user no [`InteractionUser`] stands for cannot be watched: such a use ends on the next tick.
//!
//! What shows it (a loop, a pose) reads [`HeldUses`] by [`HoldId`], not the message: leaving the world
//! ([`crate::forget_world`]) empties the table and says nothing.

use std::collections::BTreeMap;

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use glam::Vec2;
use sf_action::ActionClass;
use sf_action_bevy::{ActionCharacter, ActionRules, ActionSystems};
use sf_interaction::{HoldEnd, TagId, UserKey};
use sf_records::RecordId;
use sf_script_bevy::sf_script::Handle;
use sf_world::PlacementId;
use smallvec::SmallVec;

use crate::ladder::forced;
use crate::{InteractionDefs, InteractionObjectStates, InteractionStateTags, InteractionSystems, InteractionUser};

/// One held use, never given twice in a run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HoldId(u64);

/// A use that goes on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeldUse {
    pub id: HoldId,
    pub user: Option<UserKey>,
    pub actor: Handle,
    pub target: PlacementId,
    pub verb: TagId,
    /// The `sf.interact.outcome` record.
    pub outcome: RecordId,
    /// The states it added.
    pub states: SmallVec<[TagId; 4]>,
    pub until: Vec<HoldEnd>,
    /// The stick was at rest since it began.
    still: bool,
}

impl HeldUse {
    /// The next one's id is [`HeldUses::start`]'s to give.
    pub(crate) fn new(user: Option<UserKey>, actor: Handle, (target, verb): (PlacementId, TagId), outcome: RecordId) -> Self {
        let (states, until) = (SmallVec::new(), Vec::new());
        Self { id: HoldId(0), user, actor, target, verb, outcome, states, until, still: false }
    }
}

/// Every use that goes on now, by actor.
#[derive(Resource, Clone, Debug, Default)]
pub struct HeldUses {
    by_actor: BTreeMap<Handle, HeldUse>,
    started: u64,
}

impl HeldUses {
    /// `None`: it is over.
    #[must_use]
    pub fn get(&self, id: HoldId) -> Option<&HeldUse> {
        self.by_actor.values().find(|u| u.id == id)
    }

    #[must_use]
    pub fn of(&self, actor: Handle) -> Option<&HeldUse> {
        self.by_actor.get(&actor)
    }

    pub fn iter(&self) -> impl Iterator<Item = &HeldUse> {
        self.by_actor.values()
    }

    pub(crate) fn start(&mut self, u: HeldUse) -> HoldId {
        self.started += 1;
        let id = HoldId(self.started);
        self.by_actor.insert(u.actor, HeldUse { id, ..u });
        id
    }
}

/// Why a held use is over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeldEnd {
    /// A state it added is gone: it was stopped, or its time was up.
    Stopped,
    /// The object is gone.
    NoTarget,
    /// The user is gone.
    NoUser,
    /// The user lies on the ground, dead or not.
    Down,
    Moved,
    Jumped,
    Hit,
    /// The user started another, or someone else started one here.
    Replaced,
}

/// A held use is over (once each; none when the world is left).
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct HeldUseEnded {
    pub held: HeldUse,
    pub why: HeldEnd,
}

/// Where held uses end (module docs).
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct HeldUseSystems;

/// Both of this module's systems: they start only while a use goes on.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct HoldsRun;

pub(crate) fn build(app: &mut App) {
    app.init_resource::<HeldUses>()
        .add_message::<HeldUseEnded>()
        .configure_sets(FixedUpdate, HeldUseSystems.after(ActionSystems::Step).before(ActionSystems::Move))
        .configure_sets(FixedUpdate, HoldsRun.run_if(|holds: Res<HeldUses>| !holds.by_actor.is_empty()))
        .add_systems(FixedUpdate, stand.in_set(ActionSystems::Command).in_set(HoldsRun).after(InteractionSystems::Apply))
        .add_systems(FixedUpdate, end.in_set(HeldUseSystems).in_set(HoldsRun));
}

/// The world is left. The ids go on, so nothing of the old world takes a new use for its own.
pub(crate) fn forget(world: &mut World) {
    if let Some(mut uses) = world.get_resource_mut::<HeldUses>() {
        uses.by_actor.clear();
    }
}

/// Ends the uses `why` gives a reason for: their states go, with their tags.
pub(crate) fn end_where(
    uses: &mut HeldUses,
    states: &mut InteractionObjectStates,
    mirror: &mut InteractionStateTags,
    out: &mut MessageWriter<HeldUseEnded>,
    mut why: impl FnMut(&HeldUse) -> Option<HeldEnd>,
) {
    let over: Vec<(Handle, HeldEnd)> = uses.by_actor.iter().filter_map(|(a, u)| Some((*a, why(u)?))).collect();
    for (actor, why) in over {
        let Some(held) = uses.by_actor.remove(&actor) else { continue };
        for &t in &held.states {
            states.0.remove(held.target, t);
            mirror.remove(held.target, t);
        }
        out.write(HeldUseEnded { held, why });
    }
}

fn pushed(c: &ActionCharacter) -> bool {
    c.command.stick.length() > c.params.deadzone
}

/// Whoever still pushes the stick from before the use stands (module docs, "The stick").
fn stand(mut holds: ResMut<HeldUses>, mut users: Query<(&InteractionUser, &mut ActionCharacter)>) {
    if holds.by_actor.values().all(|u| u.still) {
        return;
    }
    for (user, mut c) in &mut users {
        let Some(u) = holds.by_actor.get_mut(&user.actor).filter(|u| !u.still && u.until.contains(&HoldEnd::Move)) else { continue };
        if pushed(&c) {
            c.command.stick = Vec2::ZERO;
        } else {
            u.still = true;
        }
    }
}

/// Module docs, "End".
#[allow(clippy::needless_pass_by_value)] // system parameters
fn end(
    rules: Option<Res<ActionRules>>,
    defs: Res<InteractionDefs>,
    users: Query<(&InteractionUser, Option<&ActionCharacter>)>,
    mut holds: ResMut<HeldUses>,
    mut states: ResMut<InteractionObjectStates>,
    mut mirror: ResMut<InteractionStateTags>,
    mut out: MessageWriter<HeldUseEnded>,
) {
    if holds.by_actor.is_empty() {
        return;
    }
    let over: BTreeMap<Handle, HeldEnd> = holds.iter().filter_map(|u| Some((u.actor, reason(u, rules.as_deref(), &defs, &users, &states)?))).collect();
    if !over.is_empty() {
        end_where(&mut holds, &mut states, &mut mirror, &mut out, |u| over.get(&u.actor).copied());
    }
}

fn reason(
    u: &HeldUse,
    rules: Option<&ActionRules>,
    defs: &InteractionDefs,
    users: &Query<(&InteractionUser, Option<&ActionCharacter>)>,
    states: &InteractionObjectStates,
) -> Option<HeldEnd> {
    if defs.get(u.target).is_none() {
        return Some(HeldEnd::NoTarget);
    }
    if u.states.iter().any(|t| !states.0.has(u.target, *t)) {
        return Some(HeldEnd::Stopped);
    }
    let Some((_, character)) = users.iter().find(|(i, _)| i.actor == u.actor) else { return Some(HeldEnd::NoUser) };
    let c = character?;
    let on = |e: HoldEnd| u.until.contains(&e);
    if on(HoldEnd::Hit) && forced(rules, c) {
        Some(HeldEnd::Hit)
    } else if rules.is_some_and(|r| r.down(c)) {
        Some(HeldEnd::Down)
    } else if on(HoldEnd::Jump) && c.command.pressed(ActionClass::Jump) {
        Some(HeldEnd::Jumped)
    } else if on(HoldEnd::Move) && u.still && pushed(c) {
        Some(HeldEnd::Moved)
    } else {
        None
    }
}
