//! The stages of an errand over a held prop (`AI31`, `docs/specs/ai.md` "Errands, operators and links"):
//! fetch (walk to the prop, `Pick`), carry (walk to the place or the recipient, slower: the prop's carry class),
//! deliver (`Place` on a spot, or `Give` to the recipient). Bevy-free and exact; the host (the walker,
//! `mw_walkers_bevy::errand`) feeds one [`ErrandInput`] per step and carries out the [`ErrandGoal`]: the walks,
//! the hold and let-go of the one physics link, the spot search (`sf_interaction::pick_spot`), the hand-over.
//!
//! **Canonical technique:** a smart-object errand as a fixed operator chain (UE5 Smart Objects' find, claim,
//! move, use; The Sims' "carry the plate to the sink"), each operator checking its precondition every step
//! (HTN monitoring): a stage that loses its precondition steps back, never forward.
//!
//! - **Fetch**: the prop must be loose in the world ([`PropState::Loose`]); out of reach the goal is
//!   [`ErrandGoal::WalkToProp`], in reach [`ErrandGoal::Pick`] (the host asks its link once). Held: **Carry**.
//!   Gone or held by someone else: [`ErrandResult::Missing`]. The pick refused (no carry use: an NPC holds only
//!   for a use) or no path: [`ErrandResult::Blocked`].
//! - **Carry**: [`ErrandGoal::WalkToPlace`] (the host's spot) or [`ErrandGoal::WalkToRecipient`]; in reach,
//!   **Deliver**. The prop no longer in the hands (dropped by a pre-emption, a stagger): back to Fetch if it lies
//!   loose, else `Missing`.
//! - **Deliver**: [`ErrandGoal::Place`] until the prop is loose again (placed: `Delivered`), or
//!   [`ErrandGoal::Give`] until another holder has it (`Delivered`).
//! - **Give waits** at most `give_wait_s` (`ai.errand.give_wait_s`, game s) from the first step it goes for the
//!   recipient (walking to it, waiting while it is gone or busy holding something, a hand-over that does not take):
//!   past it the errand is refused and the prop is placed where the giver stands ([`Errand::placing_here`]), then
//!   ends [`ErrandResult::Refused`].
//! - **Paused** (a reaction drives the actor: rows 1-4): [`ErrandGoal::None`]; the host lets the carry use's own
//!   `on_interrupt` decide whether a fight drops the prop (ai.md "Held prop under pre-emption"). On resume the
//!   stage checks again (dropped: Fetch).
//!
//! Not saved (the link is not: a held prop rests where it was on load, ai.md); `AI32`'s directive keeps the stage.

/// Where the errand takes the prop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrandTo<A> {
    /// Put it down on a spot near the host's anchor.
    Place,
    /// Hand it to this recipient.
    Give(A),
}

/// The errand's prop, as the host sees it this step.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PropState {
    /// Not in the loaded world (gone, taken into an inventory, another worldspace).
    #[default]
    Gone,
    /// In the world, held by nobody.
    Loose,
    /// In this carrier's hands.
    Held,
    /// In someone else's hands.
    HeldByOther,
}

/// Where the recipient of a `Give` is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Recipient {
    /// Not in this carrier's world.
    #[default]
    Gone,
    /// In the world, out of reach (the carrier walks to it).
    Away,
    /// Within reach, its hands free: the hand-over can happen.
    Ready,
    /// Within reach but holding something (one holder at a time) or unable to carry the prop: the giver waits.
    Busy,
}

/// The stage (ai.md: the errand's `Fetch | Carry | Deliver`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrandStage {
    Fetch,
    Carry,
    Deliver,
    Done(ErrandResult),
}

/// How an errand ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrandResult {
    /// Placed on its spot or handed over.
    Delivered,
    /// The prop is gone or someone else holds it.
    Missing,
    /// The recipient stayed away or busy past `give_wait_s`; the prop was placed where the giver stood.
    Refused,
    /// No path (to the prop; or to the spot: the prop was placed where the carrier stood), or the prop can't be
    /// held for a use (no carry use, too heavy).
    Blocked,
}

/// One step's inputs.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[allow(clippy::struct_excessive_bools, reason = "independent observations the host makes each step")]
pub struct ErrandInput {
    /// Game seconds.
    pub now_s: f64,
    /// A reaction drives the actor (rows 1-4).
    pub paused: bool,
    pub prop: PropState,
    /// The carrier is within reach of the prop.
    pub at_prop: bool,
    /// The carrier is within reach of its place spot (Place, or placing after a refusal).
    pub at_place: bool,
    /// The `Give` recipient (ignored for `Place`).
    pub recipient: Recipient,
    /// The current walk found no path.
    pub walk_failed: bool,
    /// The carrier's pick was refused (the link let go at once: no carry use, too heavy).
    pub pick_refused: bool,
}

/// What the body does this step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrandGoal<A> {
    /// Nothing (paused, or done).
    None,
    WalkToProp,
    /// Pick it up (the host asks its link once).
    Pick,
    /// Walk to the place spot, carrying (the class's `speed_mul`).
    WalkToPlace,
    /// Put it down on the spot.
    Place,
    WalkToRecipient(A),
    /// Hand it over (the host's one-link hand-over).
    Give(A),
    /// Stand and wait for the recipient (holding).
    Wait,
}

/// One errand (module docs).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Errand<A> {
    to: ErrandTo<A>,
    stage: ErrandStage,
    /// When a `Give` first went for its recipient (game s).
    waiting_since: Option<f64>,
    /// The prop is being placed where the carrier stands, ending with this result (a refused `Give`, a
    /// place spot with no path to it).
    here: Option<ErrandResult>,
}

impl<A: Copy> Errand<A> {
    #[must_use]
    pub fn new(to: ErrandTo<A>) -> Self {
        Self { to, stage: ErrandStage::Fetch, waiting_since: None, here: None }
    }

    #[must_use]
    pub fn stage(&self) -> ErrandStage {
        self.stage
    }

    #[must_use]
    pub fn to(&self) -> ErrandTo<A> {
        self.to
    }

    #[must_use]
    pub fn is_done(&self) -> bool {
        matches!(self.stage, ErrandStage::Done(_))
    }

    /// The place spot is around the carrier's feet, not the errand's anchor (a refused `Give`, no path to the
    /// spot).
    #[must_use]
    pub fn placing_here(&self) -> bool {
        self.here.is_some()
    }

    /// Whether the errand places the prop (a `Place`, or a refused `Give`).
    #[must_use]
    pub fn places(&self) -> bool {
        self.here.is_some() || matches!(self.to, ErrandTo::Place)
    }

    fn end(&mut self, r: ErrandResult) -> ErrandGoal<A> {
        self.stage = ErrandStage::Done(r);
        ErrandGoal::None
    }

    /// One step (module docs). `give_wait_s`: `ai.errand.give_wait_s`.
    pub fn step(&mut self, input: &ErrandInput, give_wait_s: f64) -> ErrandGoal<A> {
        if self.is_done() || input.paused {
            return ErrandGoal::None;
        }
        // The prop left the hands after the fetch: step back, or it is gone.
        if matches!(self.stage, ErrandStage::Carry | ErrandStage::Deliver) && input.prop != PropState::Held {
            let delivered = self.stage == ErrandStage::Deliver;
            match (input.prop, delivered) {
                (PropState::Loose, true) if self.places() => {
                    return self.end(self.here.unwrap_or(ErrandResult::Delivered));
                }
                (PropState::HeldByOther, true) if !self.places() => return self.end(ErrandResult::Delivered),
                (PropState::Loose, _) => self.stage = ErrandStage::Fetch,
                _ => return self.end(ErrandResult::Missing),
            }
        }
        match self.stage {
            ErrandStage::Fetch => match input.prop {
                PropState::Gone | PropState::HeldByOther => self.end(ErrandResult::Missing),
                PropState::Held => {
                    self.stage = ErrandStage::Carry;
                    self.carry(input, give_wait_s)
                }
                PropState::Loose if input.pick_refused => self.end(ErrandResult::Blocked),
                PropState::Loose if input.at_prop => ErrandGoal::Pick,
                PropState::Loose if input.walk_failed => self.end(ErrandResult::Blocked),
                PropState::Loose => ErrandGoal::WalkToProp,
            },
            ErrandStage::Carry => self.carry(input, give_wait_s),
            ErrandStage::Deliver => self.deliver(input, give_wait_s),
            ErrandStage::Done(_) => ErrandGoal::None,
        }
    }

    fn carry(&mut self, input: &ErrandInput, give_wait_s: f64) -> ErrandGoal<A> {
        if self.places() {
            if input.at_place {
                self.stage = ErrandStage::Deliver;
                return ErrandGoal::Place;
            }
            if input.walk_failed {
                // No way to the spot: place it here instead (the carrier never stands holding forever).
                self.here.get_or_insert(ErrandResult::Blocked);
                self.stage = ErrandStage::Deliver;
                return ErrandGoal::Place;
            }
            return ErrandGoal::WalkToPlace;
        }
        self.deliver(input, give_wait_s)
    }

    fn deliver(&mut self, input: &ErrandInput, give_wait_s: f64) -> ErrandGoal<A> {
        if self.places() {
            self.stage = ErrandStage::Deliver;
            return ErrandGoal::Place;
        }
        let ErrandTo::Give(to) = self.to else { return ErrandGoal::Place };
        let since = *self.waiting_since.get_or_insert(input.now_s);
        if input.now_s - since <= give_wait_s && input.recipient == Recipient::Ready {
            self.stage = ErrandStage::Deliver;
            return ErrandGoal::Give(to);
        }
        let waits = matches!(input.recipient, Recipient::Busy | Recipient::Gone) || input.walk_failed;
        if input.now_s - since > give_wait_s {
            // Refused: place it where the giver stands (ai.md "Recipient away past give_wait_s").
            self.here = Some(ErrandResult::Refused);
            self.stage = ErrandStage::Carry;
            return self.carry(&ErrandInput { at_place: true, ..*input }, give_wait_s);
        }
        self.stage = ErrandStage::Carry;
        if waits { ErrandGoal::Wait } else { ErrandGoal::WalkToRecipient(to) }
    }
}
