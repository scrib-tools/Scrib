//! The steps of an NPC's slot use (`AI14b`, `docs/specs/ai-slots.md` section 3): claim, approach,
//! enter, use, exit, under a [`DirectiveKind::UseNear`](crate::DirectiveKind::UseNear). Bevy-free
//! and exact; the host (the walker, `AI14d`) feeds one [`SlotInput`] per step and carries out the
//! [`SlotOutputs`]: at most one claim request and the body's goal.
//!
//! **Canonical technique:** UE5 Smart Objects' order (find, claim, move, mark occupied, use,
//! release; a lost claim ends the use) over our claim table (`sf_interaction::Claims`). `S` is the
//! host's slot handle (`sf_interaction::SlotRef` in the game); `sf_ai` names no interaction type.
//!
//! - **Seeking** (the start): the host's `pick` is asked when `retry_at` is due; a pick asks
//!   `Claim` or `Enqueue` and waits for the answer (**Claiming**: the claim table answers on a
//!   later tick). Nothing to pick: [`SlotFail::NoSlot`], retry after `repick_s`.
//! - **Claiming**: `Claimed` -> **Approaching**; `Queued` -> **Queued** until promoted (a later
//!   `Claimed`) or `repick_s` passes (`Release`, [`SlotFail::QueueTimeout`], seek again); `Refused`
//!   re-picks once at once, a second refusal seeks again after `repick_s`.
//! - **Approaching**: path progress asks `Renew`; no entrance asks `Release`
//!   ([`SlotFail::NoEntrance`], seek after `repick_s`); arrival asks `Occupy` -> **Entering** ->
//!   (entered) **Using**, held until the directive stops or the claim is lost.
//! - **Exiting**: when the body has left, `Release`; then seek again (the claim was lost while the
//!   directive still serves) or **Done** (it stopped).
//! - **Stop** ([`SlotStop`]): the directive's `until`, a schedule edge or a push above it. Before
//!   the body is in the slot: `Release` (when anything may be held) and **Done**; in it:
//!   **Exiting**, `urgent` for a pre-emption (a reaction, a fight, a script push: out at once).
//!   The directive resumes later with a fresh use that re-picks.
//! - Until a use reaches **Approaching** the body runs the `StayNear` routine
//!   ([`SlotGoal::Routine`]): a missing chair never freezes anyone.

/// Why a pick or a use did not work out (for logs and tests; the use seeks again).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlotFail {
    /// No slot to pick.
    NoSlot,
    /// The claim was refused twice in a row.
    Refused,
    /// A queue ticket waited `repick_s` without its turn.
    QueueTimeout,
    /// The slot has no entrance the body can reach.
    NoEntrance,
    /// The claim or ticket ended under us (a preemption, a lease, an invalidation).
    ClaimLost,
}

/// What a pick asks the claim table for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PickKind {
    Claim,
    Enqueue,
}

/// The host's pick (`sf_interaction::npc::pick_slot` in the game).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SlotPick<S> {
    pub slot: S,
    pub kind: PickKind,
}

/// The claim table's answer to this user's last request, when it came this step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClaimAnswer {
    Claimed,
    Queued,
    Refused,
}

/// One claim request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClaimAsk<S> {
    Claim(S),
    Enqueue(S),
    Occupy(S),
    Renew,
    Release,
}

/// What the body does this step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlotGoal<S> {
    /// The `StayNear` routine (no slot in use).
    Routine,
    /// Walk to the slot's entrance.
    Approach(S),
    /// Turn to the entrance's facing and take the slot frame.
    Enter(S),
    /// Hold the slot's pose.
    Hold(S),
    /// Leave the slot; `urgent`: at once (a pre-emption).
    Exit { slot: S, urgent: bool },
    /// Nothing: the use is done.
    None,
}

/// Why the directive stopped serving.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlotStop {
    /// Its `until`, a schedule edge, its end.
    Ended,
    /// A reaction, a fight or a push above it.
    Preempted,
}

/// What the body reports this step (each read only in its phase).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BodyEvent {
    #[default]
    None,
    /// Approaching: it moved along its path.
    Progressed,
    /// Approaching: the slot has no entrance it can use.
    NoEntrance,
    /// Approaching: it is at the entrance's approach point, facing it.
    Arrived,
    /// Entering: it is on the slot frame.
    Entered,
    /// Exiting: it is off the slot, at its exit point.
    Exited,
}

/// One step's inputs.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SlotInput {
    /// Game seconds (the logical clock).
    pub now_s: f64,
    /// `Some`: the directive no longer serves.
    pub stop: Option<SlotStop>,
    /// The claim table's answer to the last request, if it came this step.
    pub answer: Option<ClaimAnswer>,
    /// The claim table still holds this user's claim or ticket.
    pub held: bool,
    pub body: BodyEvent,
}

/// One step's outputs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SlotOutputs<S> {
    pub ask: Option<ClaimAsk<S>>,
    pub goal: SlotGoal<S>,
    pub failed: Option<SlotFail>,
}

/// Where a use is (module docs).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SlotPhase<S> {
    /// Runs the routine; picks when `retry_at` (game s) is due.
    Seeking { retry_at: f64 },
    /// Waits for the answer to its `Claim` or `Enqueue`.
    Claiming { slot: S, repicked: bool },
    /// Holds a ticket until `until` (game s).
    Queued { slot: S, until: f64 },
    Approaching(S),
    Entering(S),
    Using(S),
    /// `seek`: seek again once out (the claim was lost), else done.
    Exiting { slot: S, urgent: bool, seek: bool },
    Done,
}

/// One slot use (module docs). Not saved: claims are not, and the directive re-picks on load.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SlotUse<S> {
    phase: SlotPhase<S>,
}

impl<S: Copy> SlotUse<S> {
    /// A use that picks on its first step.
    #[must_use]
    pub fn new(now_s: f64) -> Self {
        Self { phase: SlotPhase::Seeking { retry_at: now_s } }
    }

    #[must_use]
    pub fn phase(&self) -> SlotPhase<S> {
        self.phase
    }

    #[must_use]
    pub fn is_done(&self) -> bool {
        matches!(self.phase, SlotPhase::Done)
    }

    /// One step (module docs). `pick` is called only when the use picks (at most twice: a pick and
    /// a re-pick after a refusal).
    pub fn step(&mut self, input: &SlotInput, repick_s: f64, mut pick: impl FnMut() -> Option<SlotPick<S>>) -> SlotOutputs<S> {
        let now = input.now_s;
        let later = now + repick_s;
        if let Some(stop) = input.stop {
            return self.stop(stop, input);
        }
        let out = |ask, goal, failed| SlotOutputs { ask, goal, failed };
        match self.phase {
            SlotPhase::Seeking { retry_at } if now >= retry_at => {
                if let Some(p) = pick() {
                    self.phase = SlotPhase::Claiming { slot: p.slot, repicked: false };
                    out(Some(ask_for(p)), SlotGoal::Routine, None)
                } else {
                    self.phase = SlotPhase::Seeking { retry_at: later };
                    out(None, SlotGoal::Routine, Some(SlotFail::NoSlot))
                }
            }
            SlotPhase::Seeking { .. } => out(None, SlotGoal::Routine, None),
            SlotPhase::Claiming { slot, repicked } => match input.answer {
                Some(ClaimAnswer::Claimed) => {
                    self.phase = SlotPhase::Approaching(slot);
                    out(None, SlotGoal::Approach(slot), None)
                }
                Some(ClaimAnswer::Queued) => {
                    self.phase = SlotPhase::Queued { slot, until: later };
                    out(None, SlotGoal::Routine, None)
                }
                Some(ClaimAnswer::Refused) => {
                    if let Some(p) = (!repicked).then(&mut pick).flatten() {
                        self.phase = SlotPhase::Claiming { slot: p.slot, repicked: true };
                        out(Some(ask_for(p)), SlotGoal::Routine, None)
                    } else {
                        self.phase = SlotPhase::Seeking { retry_at: later };
                        out(None, SlotGoal::Routine, Some(SlotFail::Refused))
                    }
                }
                None => out(None, SlotGoal::Routine, None),
            },
            SlotPhase::Queued { slot, until } => {
                if input.answer == Some(ClaimAnswer::Claimed) {
                    self.phase = SlotPhase::Approaching(slot);
                    out(None, SlotGoal::Approach(slot), None)
                } else if !input.held {
                    self.phase = SlotPhase::Seeking { retry_at: now };
                    out(None, SlotGoal::Routine, Some(SlotFail::ClaimLost))
                } else if now >= until {
                    self.phase = SlotPhase::Seeking { retry_at: now };
                    out(Some(ClaimAsk::Release), SlotGoal::Routine, Some(SlotFail::QueueTimeout))
                } else {
                    out(None, SlotGoal::Routine, None)
                }
            }
            SlotPhase::Approaching(slot) => {
                if !input.held {
                    self.phase = SlotPhase::Seeking { retry_at: now };
                    out(None, SlotGoal::Routine, Some(SlotFail::ClaimLost))
                } else if input.body == BodyEvent::NoEntrance {
                    self.phase = SlotPhase::Seeking { retry_at: later };
                    out(Some(ClaimAsk::Release), SlotGoal::Routine, Some(SlotFail::NoEntrance))
                } else if input.body == BodyEvent::Arrived {
                    self.phase = SlotPhase::Entering(slot);
                    out(Some(ClaimAsk::Occupy(slot)), SlotGoal::Enter(slot), None)
                } else {
                    let renew = (input.body == BodyEvent::Progressed).then_some(ClaimAsk::Renew);
                    out(renew, SlotGoal::Approach(slot), None)
                }
            }
            SlotPhase::Entering(slot) | SlotPhase::Using(slot) if !input.held => {
                self.phase = SlotPhase::Exiting { slot, urgent: false, seek: true };
                out(None, SlotGoal::Exit { slot, urgent: false }, Some(SlotFail::ClaimLost))
            }
            SlotPhase::Entering(slot) if input.body == BodyEvent::Entered => {
                self.phase = SlotPhase::Using(slot);
                out(None, SlotGoal::Hold(slot), None)
            }
            SlotPhase::Entering(slot) => out(None, SlotGoal::Enter(slot), None),
            SlotPhase::Using(slot) => out(None, SlotGoal::Hold(slot), None),
            SlotPhase::Exiting { slot, urgent, seek } => self.exiting(input, slot, urgent, seek),
            SlotPhase::Done => out(None, SlotGoal::None, None),
        }
    }

    fn stop(&mut self, stop: SlotStop, input: &SlotInput) -> SlotOutputs<S> {
        let urgent_now = stop == SlotStop::Preempted;
        let (ask, goal) = match self.phase {
            SlotPhase::Seeking { .. } | SlotPhase::Done => (None, SlotGoal::None),
            SlotPhase::Claiming { .. } | SlotPhase::Queued { .. } | SlotPhase::Approaching(_) => {
                (Some(ClaimAsk::Release), SlotGoal::None)
            }
            SlotPhase::Entering(slot) | SlotPhase::Using(slot) => {
                self.phase = SlotPhase::Exiting { slot, urgent: urgent_now, seek: false };
                return SlotOutputs { ask: None, goal: SlotGoal::Exit { slot, urgent: urgent_now }, failed: None };
            }
            SlotPhase::Exiting { slot, urgent, .. } => {
                // The stop holds every step until the use is done: the body's exit still ends it.
                let urgent = urgent || urgent_now;
                self.phase = SlotPhase::Exiting { slot, urgent, seek: false };
                return self.exiting(input, slot, urgent, false);
            }
        };
        self.phase = SlotPhase::Done;
        SlotOutputs { ask, goal, failed: None }
    }

    fn exiting(&mut self, input: &SlotInput, slot: S, urgent: bool, seek: bool) -> SlotOutputs<S> {
        if input.body != BodyEvent::Exited {
            return SlotOutputs { ask: None, goal: SlotGoal::Exit { slot, urgent }, failed: None };
        }
        self.phase = if seek { SlotPhase::Seeking { retry_at: input.now_s } } else { SlotPhase::Done };
        let goal = if seek { SlotGoal::Routine } else { SlotGoal::None };
        SlotOutputs { ask: Some(ClaimAsk::Release), goal, failed: None }
    }
}

fn ask_for<S>(p: SlotPick<S>) -> ClaimAsk<S> {
    match p.kind {
        PickKind::Claim => ClaimAsk::Claim(p.slot),
        PickKind::Enqueue => ClaimAsk::Enqueue(p.slot),
    }
}
