//! What a use does, as data, shell (`docs/specs/interaction-outcomes.md`, `IN49a`): the `sf.interact.outcome` that
//! answers a use ([`crate::InteractionData::outcome`]) refuses it, or changes the object's states, makes its noise and
//! hands the rest to the host.
//!
//! - **Gate** ([`OutcomeSystems::Gate`], in `ActivationSystems::Gates`): the first need the object's state tags and
//!   the user's tags fail refuses the use; `UseRefused::reason` is then a tag whose text key
//!   [`crate::InteractionData::reason_text`] gives back. A gate that must speak first orders itself before this set.
//! - **Apply** ([`OutcomeSystems::Apply`], `Update`, after `ActivationSystems::Default` and before the shell's own
//!   defaults of a verb, so `requires` reads the states the use was approved on; those defaults still run). The verb's
//!   `requires` and the needs are read again: the second of two uses of one frame, or a script's use of a verb that is
//!   not offered now, changes nothing and writes nothing (as a second snuff). States go through
//!   [`InteractionObjectStates`] at the last fixed tick and are mirrored into [`InteractionStateTags`]; expiry
//!   (`rules`), the save blob and the unload (`states`) then treat them as a rule's, and a re-insert keeps them.
//!   The noise waits in [`NoiseInbox`] for the next fixed tick. One [`OutcomeRequested`] carries the names.
//! - **A use that goes on** (`held`): its states are added unsaved and the use stays in [`HeldUses`] ([`crate::held`]).
//! - **A use that names no verb** (a script's `Activate`) counts as the verb its default runs ([`meant_verb`]).
//! - **User tags**: the [`ActivateCommand`]'s; for a script's use those of the [`InteractionUser`] with its actor.

use std::collections::BTreeMap;
use std::sync::Arc;

use bevy_app::{App, FixedUpdate, Update};
use bevy_ecs::prelude::*;
use bevy_time::{Fixed, Time};
use sf_interaction::{
    DOOR_OPEN, HostEffects, InteractableDef, LIT, Noise, NoiseCase, SlotKind, TagId, Tick, UserKey, VERB_CLOSE, VERB_OPEN,
    VERB_RELIGHT, VERB_SNUFF, rank_verbs,
};
use sf_records::RecordId;
use sf_script_bevy::sf_script::Handle;
use sf_world::PlacementId;
use smallvec::SmallVec;

use crate::held::end_where;
use crate::{
    ActivateCommand, ActivationSystems, DoorSystems, HeldEnd, HeldUse, HeldUseEnded, HeldUses, HoldId, InteractionData, InteractionDefs, InteractionFrames, InteractionObjectStates,
    InteractionSettings, InteractionStateTags, InteractionSystems, InteractionTick, InteractionUser, LightSystems, NoiseInbox,
    PendingUses, RestSystems, SeatSystems, UseApproved, effective_params, source_key,
};

/// An outcome ran: its states and noise are done, the host carries out [`Self::effects`] (a name it does not know is
/// a logged data issue).
#[derive(Message, Clone, Debug, PartialEq)]
pub struct OutcomeRequested {
    /// [`InteractionTick`] when it was written.
    pub tick: Tick,
    /// `None`: a script's use by no known user.
    pub user: Option<UserKey>,
    pub actor: Handle,
    /// The actor used this object itself ([`ActivateCommand`]); not a script or a link that passed the use on.
    pub by_hand: bool,
    pub target: PlacementId,
    pub verb: TagId,
    /// The `sf.interact.outcome` record.
    pub outcome: RecordId,
    pub effects: Arc<HostEffects>,
    /// The use goes on for as long as [`HeldUses`] has this.
    pub held: Option<HoldId>,
}

/// Where outcomes run, in `Update` (module docs).
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OutcomeSystems {
    Gate,
    Apply,
}

type UserTags = SmallVec<[TagId; 4]>;

/// Who used what since the last frame, with their tags, by (actor, target).
#[derive(Resource, Clone, Debug, Default)]
pub(crate) struct UsedBy(BTreeMap<(Handle, Handle), (UserKey, UserTags)>);

/// The approved uses of this frame that counted (offered under the states of their moment, no need unmet), in order:
/// what [`crate::link`] passes on.
#[derive(Resource, Clone, Debug, Default)]
pub(crate) struct UsesTaken(pub Vec<UseApproved>);

pub(crate) fn build(app: &mut App) {
    app.init_resource::<UsedBy>()
        .init_resource::<UsesTaken>()
        .add_message::<OutcomeRequested>()
        .configure_sets(Update, OutcomeSystems::Gate.in_set(ActivationSystems::Gates))
        .configure_sets(
            Update,
            OutcomeSystems::Apply
                .after(ActivationSystems::Default)
                .before(SeatSystems::Request)
                .before(DoorSystems::Default)
                .before(RestSystems)
                .before(LightSystems),
        )
        .add_systems(FixedUpdate, remember.in_set(InteractionSystems::Activate))
        .add_systems(Update, gate.in_set(OutcomeSystems::Gate))
        .add_systems(Update, apply.in_set(OutcomeSystems::Apply));
}

/// Keeps each command's user and tags for this frame's gate (`PendingUse` has neither).
fn remember(mut commands: MessageReader<ActivateCommand>, mut recent: ResMut<UsedBy>) {
    for c in commands.read() {
        recent.0.insert((c.actor, Handle(c.target.0)), (c.user, c.tags.clone()));
    }
}

/// The user of `actor`'s use of `target`, and the target's state tags with the user's.
fn tags_of(
    (actor, target): (Handle, Handle),
    recent: &UsedBy,
    users: &Query<&InteractionUser>,
    state: &InteractionStateTags,
) -> (Option<UserKey>, SmallVec<[TagId; 8]>) {
    let user = recent.0.get(&(actor, target)).map(|(u, t)| (*u, t.as_slice()));
    let user = user.or_else(|| users.iter().find(|u| u.actor == actor).map(|u| (u.user, u.tags.as_slice())));
    let own = user.map_or(&[][..], |(_, t)| t);
    (user.map(|(u, _)| u), state.tags(PlacementId(target.0)).iter().chain(own).copied().collect())
}

/// The verb a use of `def` means: its own, or without one what the default does under `tags` (the object's states and the
/// user's): a door opens or closes, a light goes out or on, anything else runs its best verb offered.
#[must_use]
pub fn meant_verb(verb: Option<TagId>, def: &InteractableDef, tags: &[TagId]) -> Option<TagId> {
    let light = || def.slots.iter().any(|s| matches!(s.kind, SlotKind::Light(_)));
    verb.or_else(|| {
        if def.door().is_some() {
            Some(if tags.contains(&DOOR_OPEN) { VERB_CLOSE } else { VERB_OPEN })
        } else if light() {
            Some(if tags.contains(&LIT) { VERB_SNUFF } else { VERB_RELIGHT })
        } else {
            rank_verbs(def, PlacementId(0), tags, |_| true).first().map(|v| v.verb)
        }
    })
}

/// Refuses each pending use whose outcome has an unmet need (module docs, "Gate").
#[allow(clippy::needless_pass_by_value)]
fn gate(
    data: Res<InteractionData>,
    defs: Res<InteractionDefs>,
    state: Res<InteractionStateTags>,
    recent: Res<UsedBy>,
    users: Query<&InteractionUser>,
    mut pending: ResMut<PendingUses>,
) {
    for u in pending.uses_mut() {
        let Some(def) = defs.get(PlacementId(u.activation.target.0)) else { continue };
        let (_, tags) = tags_of((u.activation.actor, u.activation.target), &recent, &users, &state);
        let Some(outcome) = meant_verb(u.verb, def, &tags).and_then(|verb| data.outcome(def, verb)) else { continue };
        if let Some(need) = outcome.refusal(&tags) {
            u.refuse(need.reason);
        }
    }
}

/// Whether `def` offers `verb` under `tags`, through `slot` when the use has one.
pub(crate) fn offered(def: &InteractableDef, verb: TagId, slot: Option<u8>, tags: &[TagId]) -> bool {
    let slots = def.slots.iter().enumerate().filter(|(i, _)| slot.is_none_or(|s| usize::from(s) == *i));
    let slotless = def.verbs.iter().filter(|_| slot.is_none());
    slots.map(|(_, s)| &s.verb).chain(slotless).any(|v| v.verb == verb && v.requires.matches(tags))
}

/// Runs the outcome of each approved use (module docs, "Apply").
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)]
fn apply(
    mut approved: MessageReader<UseApproved>,
    (data, defs, frames): (Res<InteractionData>, Res<InteractionDefs>, Res<InteractionFrames>),
    (settings, fixed, tick): (Res<InteractionSettings>, Option<Res<Time<Fixed>>>, Res<InteractionTick>),
    users: Query<&InteractionUser>,
    (mut recent, mut taken): (ResMut<UsedBy>, ResMut<UsesTaken>),
    mut states: ResMut<InteractionObjectStates>,
    mut mirror: ResMut<InteractionStateTags>,
    mut noises: ResMut<NoiseInbox>,
    mut holds: ResMut<HeldUses>,
    (mut out, mut ended): (MessageWriter<OutcomeRequested>, MessageWriter<HeldUseEnded>),
) {
    let recent = std::mem::take(&mut recent.0);
    let recent = UsedBy(recent);
    taken.0.clear();
    for a in approved.read() {
        let target = PlacementId(a.activation.target.0);
        let Some(def) = defs.get(target) else { continue };
        let (user, tags) = tags_of((a.activation.actor, a.activation.target), &recent, &users, &mirror);
        let Some(verb) = meant_verb(a.verb, def, &tags) else { continue };
        let outcome = data.outcome(def, verb);
        if !offered(def, verb, a.slot, &tags) || outcome.is_some_and(|o| o.refusal(&tags).is_some()) {
            continue;
        }
        taken.0.push(UseApproved { verb: Some(verb), ..*a });
        let Some(outcome) = outcome else { continue };
        let actor = a.activation.actor;
        if outcome.held.is_some() {
            let old = |u: &HeldUse| (u.actor == actor || u.target == target).then_some(HeldEnd::Replaced);
            end_where(&mut holds, &mut states, &mut mirror, &mut ended, old);
        }
        for &t in &outcome.removes {
            if states.0.remove(target, t) {
                mirror.remove(target, t);
            }
        }
        let params = effective_params(&settings, fixed.as_deref());
        for &(t, ttl) in &outcome.adds {
            if outcome.held.is_some() {
                states.0.add_unsaved(target, t, ttl, tick.0, &params);
            } else {
                states.0.add(target, t, ttl, tick.0, &params);
            }
            mirror.insert(target, t);
        }
        let held = outcome.held.as_ref().map(|h| {
            let mut u = HeldUse::new(user, actor, (target, verb), outcome.id.clone());
            u.states = outcome.adds.iter().map(|(t, _)| *t).collect();
            u.until.clone_from(&h.until);
            holds.start(u)
        });
        if let (Some(n), Some(frame)) = (outcome.noise, frames.current(target)) {
            noises.push(Noise {
                source: source_key(target),
                at: frame.translation,
                kind: n.kind,
                loudness_m: n.reach_m,
                maker: user,
                reveals_maker: n.reveals_maker,
                case: NoiseCase::Use,
            });
        }
        out.write(OutcomeRequested {
            tick: tick.0,
            user,
            actor,
            by_hand: recent.0.contains_key(&(actor, a.activation.target)),
            target,
            verb,
            outcome: outcome.id.clone(),
            effects: Arc::clone(&outcome.host),
            held,
        });
    }
}
