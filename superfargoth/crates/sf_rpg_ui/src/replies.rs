//! The quick-reply panel's view-model (quick-replies.md "Presentation", DQ-39b): one row per
//! option (`<key> <label>`) under the bark subtitle and one shrinking bar over the offer's window.
//! A press sends the host a [`ReplyCommand`] and highlights its row for [`CONFIRM_S`] before the
//! panel closes (the visible confirmation every action needs); an ignored offer fades over the same
//! time; a cancelled one closes at once. The player keeps control: the panel never takes the cursor,
//! the camera or the clock. Bevy-free: the widget (`sf_ui_screens`) only reads it.

use sf_rpg::replies::{MAX_OPTIONS, ReplyCommand, ReplyEnd, ReplyOffer, ReplyResolved};
use sf_rpg::rules::{DialogueTick, LineRef};
use sf_rpg::{ActorKey, PlayerId, RecordId};
use sf_tunables::{Def, Lifetime, Net, Scope, Source, Unit, def};

/// The keymap actions of the rows, in order (rebindable; quick-replies.md "Presentation").
pub const REPLY_ACTIONS: [&str; MAX_OPTIONS] = ["reply_1", "reply_2", "reply_3", "reply_4"];

pub const CONFIRM_S: Def<f32> = def!(float "ui.replies.confirm_s" = 0.4)
    .range(0.1, 1.5)
    .unit(Unit::Seconds)
    .help("How long a picked quick reply stays highlighted (and an ignored one takes to fade) before the panel closes")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// One option as shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReplyRow {
    /// The value the host expects for this option.
    pub value: i32,
    /// Its slot (`ReplyEnd::Picked` names it).
    pub slot: RecordId,
    /// The keymap action that picks it (`reply_1` ..).
    pub action: &'static str,
    /// Its current binding's glyph or name, from the input layer.
    pub key: String,
    pub label: String,
    /// Highlighted: this row was picked.
    pub picked: bool,
    /// The host would refuse it now (`ReplyOption::too_far`): shown muted.
    pub too_far: bool,
}

/// Where the panel is in its short life.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ReplyPanelState {
    /// Waiting for a pick; the bar runs.
    Open,
    /// A row was picked: highlighted for the seconds left, then closed.
    Confirming { left_s: f32 },
    /// Ignored: fading over the seconds left, then closed.
    Fading { left_s: f32 },
    Closed,
}

/// The panel for one offer. Build a new one when another offer replaces it.
#[derive(Clone, Debug, PartialEq)]
pub struct ReplyPanel {
    offer: u32,
    player: PlayerId,
    speaker: ActorKey,
    set: RecordId,
    rows: Vec<ReplyRow>,
    opened: DialogueTick,
    at_tick: DialogueTick,
    confirm_s: f32,
    state: ReplyPanelState,
}

impl ReplyPanel {
    /// `label` is the adapter's text hook (`None`: the slot id is shown), `key` the input layer's
    /// name for an action's binding; `confirm_s` is [`CONFIRM_S`].
    pub fn new(
        offer: &ReplyOffer,
        label: &dyn Fn(&LineRef) -> Option<String>,
        key: &dyn Fn(&str) -> String,
        confirm_s: f32,
    ) -> Self {
        let rows = offer
            .options
            .iter()
            .zip(REPLY_ACTIONS)
            .map(|(o, action)| ReplyRow {
                value: o.value,
                slot: o.slot.clone(),
                action,
                key: key(action),
                label: o.label.as_ref().and_then(label).unwrap_or_else(|| o.slot.as_str().to_owned()),
                picked: false,
                too_far: o.too_far,
            })
            .collect();
        Self {
            offer: offer.id,
            player: offer.player,
            speaker: offer.speaker,
            set: offer.set.clone(),
            rows,
            opened: offer.opened,
            at_tick: offer.deadline.at_tick,
            confirm_s: confirm_s.max(0.0),
            state: ReplyPanelState::Open,
        }
    }

    pub fn offer(&self) -> u32 {
        self.offer
    }

    pub fn speaker(&self) -> ActorKey {
        self.speaker
    }

    pub fn rows(&self) -> &[ReplyRow] {
        &self.rows
    }

    /// Takes over which options are out of reach now; true when a row changed.
    pub fn refresh(&mut self, offer: &ReplyOffer) -> bool {
        let mut changed = false;
        if offer.id == self.offer {
            for (row, option) in self.rows.iter_mut().zip(&offer.options) {
                changed |= row.too_far != option.too_far;
                row.too_far = option.too_far;
            }
        }
        changed
    }

    pub fn state(&self) -> ReplyPanelState {
        self.state
    }

    pub fn is_closed(&self) -> bool {
        self.state == ReplyPanelState::Closed
    }

    /// The bar's fill at host tick `now`, 1 at the offer's start down to 0 on its deadline;
    /// `None` once a pick or an end hides it.
    pub fn bar(&self, now: DialogueTick) -> Option<f32> {
        if self.state != ReplyPanelState::Open {
            return None;
        }
        let full = self.at_tick.0.saturating_sub(self.opened.0);
        if full == 0 {
            return Some(0.0);
        }
        #[expect(clippy::cast_precision_loss, reason = "a window of a few hundred ticks")]
        let f = self.at_tick.0.saturating_sub(now.0) as f32 / full as f32;
        Some(f.clamp(0.0, 1.0))
    }

    /// The panel's opacity: 1 while open or confirming, falling to 0 while fading.
    pub fn alpha(&self) -> f32 {
        match self.state {
            ReplyPanelState::Open | ReplyPanelState::Confirming { .. } => 1.0,
            ReplyPanelState::Fading { left_s } if self.confirm_s > 0.0 => (left_s / self.confirm_s).clamp(0.0, 1.0),
            ReplyPanelState::Fading { .. } | ReplyPanelState::Closed => 0.0,
        }
    }

    /// The player pressed the row at `index` (the action `REPLY_ACTIONS[index]`): highlights it
    /// and returns the command for the host. Only while open and in reach; one pick per offer.
    pub fn press(&mut self, index: usize) -> Option<ReplyCommand> {
        if self.state != ReplyPanelState::Open {
            return None;
        }
        let row = self.rows.get_mut(index).filter(|row| !row.too_far)?;
        row.picked = true;
        let value = row.value;
        self.state = ReplyPanelState::Confirming { left_s: self.confirm_s };
        Some(ReplyCommand::Pick { player: self.player, offer: self.offer, value })
    }

    /// The host ended this offer: a pick made elsewhere (a replayed or host-side pick) is
    /// highlighted too, an ignore fades, a cancel closes at once. Another offer's end is ignored.
    pub fn resolved(&mut self, r: &ReplyResolved) {
        if r.speaker != self.speaker || r.player != self.player || r.set != self.set || self.is_closed() {
            return;
        }
        match &r.end {
            ReplyEnd::Picked(slot) => {
                if self.state == ReplyPanelState::Open {
                    for row in &mut self.rows {
                        row.picked = row.slot == *slot;
                    }
                    self.state = ReplyPanelState::Confirming { left_s: self.confirm_s };
                }
            }
            ReplyEnd::Ignored => {
                if self.state == ReplyPanelState::Open {
                    self.state = ReplyPanelState::Fading { left_s: self.confirm_s };
                }
            }
            ReplyEnd::Cancelled => self.state = ReplyPanelState::Closed,
        }
    }

    /// Advances the confirmation or the fade by `dt_s` local seconds.
    pub fn update(&mut self, dt_s: f32) {
        self.state = match self.state {
            ReplyPanelState::Confirming { left_s } if left_s - dt_s > 0.0 => ReplyPanelState::Confirming { left_s: left_s - dt_s },
            ReplyPanelState::Fading { left_s } if left_s - dt_s > 0.0 => ReplyPanelState::Fading { left_s: left_s - dt_s },
            ReplyPanelState::Confirming { .. } | ReplyPanelState::Fading { .. } => ReplyPanelState::Closed,
            s => s,
        };
    }
}
