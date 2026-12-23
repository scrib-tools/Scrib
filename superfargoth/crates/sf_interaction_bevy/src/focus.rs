//! Per-player focus (`docs/specs/interaction.md` "Point index and focus", activation step 1). Slice
//! `IN31b2`. The host's ray or cone query writes one [`FocusCandidates`] per player per fixed tick
//! (`.before(InteractionSystems::Focus)`); [`InteractionSystems::Focus`] (after `Apply`, so this
//! tick's claims count; before `Activate`) keeps each player's [`FocusState`] in [`PlayerFocus`]:
//!
//! - **Target**: a [`FocusStabilizer`] per player (live `interact.focus.switch_margin` and
//!   `switch_s`): the best candidate is focused at once; a challenger takes focus only after
//!   leading by the margin for the dwell. An empty candidate list clears the focus; a player
//!   with no message this tick keeps its state untouched (several messages: the last counts).
//! - **Verbs**: the target's offered verbs for this player, best first (the same check
//!   validation uses, so the prompt never offers what activation refuses), one per verb
//!   ([`sf_interaction::distinct_verbs`]: a bench's seats are one Sit, its first free seat). A target without a
//!   def offers none: the pack prompts its own class verb (talk, open) until IN32 gives it a def.
//! - **Hold**: while interact is held or the verb list is open, the target **and its verb list**
//!   are frozen (no list reshuffling under the player's finger: another user taking the seat
//!   changes nothing until release).
//! - **Gestures** (`IN47b`, interaction-actions.md "The model"): the host's [`InteractInput`]
//!   (latched key edges, list scroll, back, the player's modes) runs one
//!   [`sf_interaction::GestureMachine`] per player against the target's [`PromptSlots`]
//!   (primary, secondary, list; a verb whose [`InteractionCommits`] rule holds for this target,
//!   owned or not by [`FocusState::owned`], is held to commit). [`FocusState::gesture`] is this tick's
//!   ask, [`FocusState::gesture_command`] its command. A def-less target prompts the host's class
//!   verb (`InteractInput::class_verb`), its command the primary use, as before; a second class
//!   verb (`InteractInput::class_second`, a loose item's `carry`) goes on the secondary key, or on
//!   the primary while the first must be held to commit ([`class_slots`]). No input message this
//!   tick = idle keys.
//!
//! **Owned** ([`FocusState::owned`]): whether taking the target would be an offence for this player. A crime system answers
//! it in [`TakeOffences`], written in [`FocusOwnedSystems`] (inside `Focus`, before the focus step) for this tick's
//! candidates, so a target is judged on the tick it is first focused; with no such resource it is whether
//! [`ChangeOwners`] names an owner.
//!
//! The host's input turns a state into the [`ActivateCommand`] it writes with
//! [`FocusState::gesture_command`] (or [`FocusState::command`]: best verb, or a list choice), so
//! it never re-derives the verb or slot. This crate writes no commands: input is the host's. A host system ordered
//! `.after(InteractionSystems::Focus).before(InteractionSystems::Activate)` gets it validated in
//! the same tick.

use std::collections::{BTreeMap, BTreeSet};

use bevy_ecs::prelude::*;
use sf_interaction::{
    CommitRules, FocusStabilizer, Gesture, GestureInput, GestureMachine, PromptSlots, TagId, UserKey, VerbChoice, VerbTarget,
    distinct_verbs, prompt_slots,
};
use sf_script_bevy::sf_script::Handle;
use sf_world::PlacementId;
use smallvec::SmallVec;

use crate::activate::offered_verbs;
use crate::{ActivateCommand, ChangeOwners, InteractionClaims, InteractionDefs, InteractionIndex, InteractionStateTags, InteractionUser};
use sf_action_bevy::{ActionCharacter, ActionRules};

/// One player's focus query result for this fixed tick (the host's ray or cone).
#[derive(Message, Clone, Debug, PartialEq)]
pub struct FocusCandidates {
    pub player: UserKey,
    /// Targets in reach with their scores (higher is better; order free). Empty clears the focus.
    pub candidates: Vec<(PlacementId, f32)>,
    /// Whether interact is down this tick.
    pub held: bool,
    /// The player's claim priority (`InteractParams::priority_player`), for the offered verbs.
    pub priority: u8,
    /// The player's tags, for the slots' `users` filters.
    pub tags: SmallVec<[TagId; 4]>,
}

/// One player's interact keys this fixed tick (the host latches edges per frame; several messages
/// for one player in a tick: the last counts).
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct InteractInput {
    pub player: UserKey,
    pub input: GestureInput,
    /// A def-less target's primary-use verb as the host knows it (its record class's: `take` for
    /// an item), for the commit rule and the prompt; `None` for a def'd or an unknown target.
    pub class_verb: Option<TagId>,
    /// A def-less target's second verb as the host knows it (`carry` for a loose item, which the
    /// host runs itself: no activation), never committed; `None` for none.
    pub class_second: Option<TagId>,
}

/// The placements whose taking would be an offence, by player: the crime rule's own answer for this tick's
/// [`FocusCandidates`] and the current targets (module docs). Absent: nobody judges, an owner alone counts.
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub struct TakeOffences(pub BTreeSet<(UserKey, PlacementId)>);

/// Where [`TakeOffences`] is written: inside [`crate::InteractionSystems::Focus`], before the focus step.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FocusOwnedSystems;

/// The pack's commit rule per verb (interaction-actions.md: take `IfOwned`).
#[derive(Resource, Clone, Debug, Default)]
pub struct InteractionCommits(pub CommitRules);

/// One player's focus, as the prompt and the host's input read it.
#[derive(Clone, Debug, PartialEq)]
pub struct FocusState {
    stabilizer: FocusStabilizer<PlacementId>,
    target: Option<PlacementId>,
    verbs: SmallVec<[VerbChoice; 4]>,
    list_open: bool,
    priority: u8,
    tags: SmallVec<[TagId; 4]>,
    machine: GestureMachine,
    slots: PromptSlots,
    gesture: Option<Gesture>,
    commit_progress: Option<f32>,
    /// A def-less target's second class verb ([`InteractInput::class_second`]), frozen with the verbs.
    class_second: Option<TagId>,
    /// Taking the target would be an offence (module docs), frozen with the verbs.
    owned: bool,
}

impl Default for FocusState {
    fn default() -> Self {
        Self {
            stabilizer: FocusStabilizer::new(),
            target: None,
            verbs: SmallVec::new(),
            list_open: false,
            // tunables: const (empty state; set every tick from FocusInput.priority = interact.claim.priority_player)
            priority: 0,
            tags: SmallVec::new(),
            machine: GestureMachine::default(),
            slots: PromptSlots::default(),
            gesture: None,
            commit_progress: None,
            class_second: None,
            owned: false,
        }
    }
}

impl FocusState {
    /// The focused target.
    #[must_use]
    pub const fn target(&self) -> Option<PlacementId> {
        self.target
    }

    /// Taking the target would be an offence for this player (module docs).
    #[must_use]
    pub const fn owned(&self) -> bool {
        self.owned
    }

    /// The target's offered verbs, best first (frozen while interact is held; empty for a
    /// def-less target).
    #[must_use]
    pub fn verbs(&self) -> &[VerbChoice] {
        &self.verbs
    }

    /// The verb list is open (interact held past `interact.focus.hold_s`, or toggled open): the
    /// prompt lists every verb.
    #[must_use]
    pub const fn list_open(&self) -> bool {
        self.list_open
    }

    /// Which verbs sit on the primary and secondary keys, and whether a list exists.
    #[must_use]
    pub const fn slots(&self) -> PromptSlots {
        self.slots
    }

    /// The highlighted list row (`None`: none, a release cancels).
    #[must_use]
    pub const fn highlight(&self) -> Option<usize> {
        self.machine.highlight()
    }

    /// How far the secondary's commit hold has filled (0-1), `None` when none runs.
    #[must_use]
    pub const fn commit_progress(&self) -> Option<f32> {
        self.commit_progress
    }

    /// What this tick's input asked for.
    #[must_use]
    pub const fn gesture(&self) -> Option<Gesture> {
        self.gesture
    }

    /// The command for this tick's gesture: the primary's, the secondary's or the listed row's
    /// verb; a def-less target's primary use for its class verb (index 0) or its second class verb
    /// (index 1, [`Self::class_second`]); `None` for no gesture, a cancel, or an empty slot.
    #[must_use]
    pub fn gesture_command(&self, player: UserKey, actor: Handle) -> Option<ActivateCommand> {
        let index = match self.gesture? {
            Gesture::Primary => self.slots.primary?,
            Gesture::Secondary => self.slots.secondary?,
            Gesture::List(i) => i,
            Gesture::Cancelled => return None,
        };
        if self.verbs.is_empty() && index == 1 {
            let mut cmd = self.command(player, actor, None)?;
            cmd.verb = Some(self.class_second?);
            return Some(cmd);
        }
        let choice = (!self.verbs.is_empty()).then_some(index);
        self.command(player, actor, choice)
    }

    /// A def-less target's second class verb (on [`PromptSlots`] index 1), `None` for a def'd one.
    #[must_use]
    pub fn class_second(&self) -> Option<TagId> {
        self.class_second.filter(|_| self.verbs.is_empty())
    }

    /// The command activating the focused target as `actor` (its script handle): the verb at
    /// `choice` in [`Self::verbs`] (the hold list), or the best one without a choice, with its
    /// slot; a def-less target's primary use (`verb: None`) without a choice. `None` without a
    /// target, with no verb offered, or with a choice out of range.
    #[must_use]
    pub fn command(&self, player: UserKey, actor: Handle, choice: Option<usize>) -> Option<ActivateCommand> {
        let target = self.target?;
        let (verb, slot) = if self.verbs.is_empty() && choice.is_none() {
            (None, None)
        } else {
            let c = self.verbs.get(choice.unwrap_or(0))?;
            let slot = match c.target {
                VerbTarget::Slot(r) => Some(r.slot),
                VerbTarget::Slotless { .. } => None,
            };
            (Some(c.verb), slot)
        };
        Some(ActivateCommand { user: player, actor, target, verb, slot, priority: self.priority, tags: self.tags.clone() })
    }
}

/// Every player's focus (co-op: one per player), by player.
#[derive(Resource, Clone, Debug, Default)]
pub struct PlayerFocus(BTreeMap<UserKey, FocusState>);

impl PlayerFocus {
    /// The player's focus, once a [`FocusCandidates`] named it.
    #[must_use]
    pub fn get(&self, player: UserKey) -> Option<&FocusState> {
        self.0.get(&player)
    }

    /// Every player's focus, by player.
    pub fn iter(&self) -> impl Iterator<Item = (UserKey, &FocusState)> {
        self.0.iter().map(|(k, v)| (*k, v))
    }

    /// Forgets the player (it left the session).
    pub fn remove(&mut self, player: UserKey) {
        self.0.remove(&player);
    }
}

/// One fixed tick of every player's focus (module docs), by player.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
pub(crate) fn focus(
    mut focus: ResMut<PlayerFocus>,
    mut candidates_in: MessageReader<FocusCandidates>,
    mut input_in: MessageReader<InteractInput>,
    defs: Res<InteractionDefs>,
    state: Res<InteractionStateTags>,
    claims: Res<InteractionClaims>,
    index: Res<InteractionIndex>,
    clips: Option<Res<crate::SeatClipSets>>,
    commits: Res<InteractionCommits>,
    (owners, offences): (Option<Res<ChangeOwners>>, Option<Res<TakeOffences>>),
    (users, rules): (Query<(&InteractionUser, &ActionCharacter)>, Option<Res<ActionRules>>),
) {
    // A player whose body is down (a knockdown or a death under physics: `ActionRules::down`) can do nothing: it is
    // offered nothing, as with no candidates (no target, verbs or gesture).
    let down = |player: UserKey| rules.as_deref().is_some_and(|r| users.iter().any(|(u, c)| u.user == player && r.down(c)));
    // The last message per player counts; the map keeps them sorted by player.
    let mut latest: BTreeMap<UserKey, &FocusCandidates> = BTreeMap::new();
    for m in candidates_in.read() {
        latest.insert(m.player, m);
    }
    let inputs: BTreeMap<UserKey, InteractInput> = input_in.read().map(|i| (i.player, *i)).collect();
    let params = *claims.0.params();
    for (player, m) in latest {
        let f = focus.0.entry(player).or_default();
        let before = f.target;
        let candidates: &[(PlacementId, f32)] = if down(player) { &[] } else { &m.candidates };
        if candidates.is_empty() {
            f.stabilizer.clear();
        }
        let hold = m.held || f.machine.open();
        let target = f.stabilizer.update(candidates, hold, &params);
        let frozen = hold && target.is_some() && target == before;
        let input = inputs.get(&player);
        if !frozen {
            f.verbs = target
                .and_then(|t| offered_verbs(player, &m.tags, m.priority, t, &defs, &state, &claims, &index, clips.as_deref()))
                .map(|v| distinct_verbs(&v))
                .unwrap_or_default();
            f.priority = m.priority;
            f.tags.clone_from(&m.tags);
            let owned = target.is_some_and(|t| match &offences {
                Some(o) => o.0.contains(&(player, t)),
                None => owners.as_ref().is_some_and(|o| o.get(t).owner.is_some()),
            });
            f.owned = owned;
            f.class_second = input.and_then(|i| i.class_second);
            f.slots = match (target, input.and_then(|i| i.class_verb)) {
                (None, _) => PromptSlots::default(),
                (Some(_), class) if f.verbs.is_empty() => {
                    class_slots(class.is_some_and(|c| commits.0.required(c, owned)), f.class_second.is_some())
                }
                (Some(_), _) => prompt_slots(&f.verbs, |v| commits.0.required(v, owned)),
            };
        }
        if target != before {
            f.machine.reset();
        }
        f.target = target;
        f.gesture = if target.is_some() {
            f.machine.step(&input.map(|i| i.input).unwrap_or_default(), &f.slots, f.verbs.len(), &params)
        } else {
            f.machine.reset();
            None
        };
        f.list_open = f.machine.open();
        f.commit_progress = f.machine.commit_progress(&params);
    }
}

/// A def-less target's class verb (index 0): on the primary key, or held on the secondary when it
/// must be committed (an owned item's take). Its `second` class verb (index 1, a loose item's
/// carry) takes the key the first leaves: the secondary, or the primary when the first commits.
const fn class_slots(commit: bool, second: bool) -> PromptSlots {
    let other = if second { Some(1) } else { None };
    if commit {
        PromptSlots { primary: other, secondary: Some(0), secondary_commit: true, list: false }
    } else {
        PromptSlots { primary: Some(0), secondary: other, secondary_commit: false, list: false }
    }
}
