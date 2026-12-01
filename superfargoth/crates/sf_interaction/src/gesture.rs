//! Interact gestures on the fixed tick (interaction-actions.md "The model" rules 4-7, slice
//! `IN47b`): a tap of interact runs the primary on release, a hold past `interact.focus.hold_s`
//! opens the verb list (release confirms the highlighted row, release on none or `back` cancels),
//! the secondary key runs the secondary, held `interact.focus.commit_hold_s` when it must be
//! committed. Per-action modes: the list as a toggle (press opens with the primary highlighted,
//! press confirms), the commit as one press. Pure; the shell runs one machine per player.
//!
//! Input is latched by the host per frame into [`Button`] edges, so a press and release inside
//! one tick is still a tap (net rule 2: input as commands).
//!
//! While the list is open a pointer (the mouse, a stick) moves a cursor over it (`IN47h`, BG-105;
//! Star Citizen's interaction mode reaches secondary options "with the cursor or mouse wheel",
//! research `interaction-prompts-2026-11-29.md` section 1): row `i` spans `[i, i + 1)` rows of
//! cursor travel and "none" the row above row 0, the cursor clamped to that span; the row under it
//! is highlighted. A list key or wheel notch moves the highlight and re-centres the cursor on it.

use crate::params::InteractParams;
use crate::prompt::PromptSlots;

/// Pointer travel units per list row ([`GestureInput::point`]): fixed point, so the input stays
/// exact and comparable.
// tunables: const (a fixed-point format, not a feel value: the feel is interact.focus.point_*)
pub const POINT_PER_ROW: i32 = 1000;

/// One key since the last tick: held now, and its edges since then.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Button {
    pub down: bool,
    pub pressed: bool,
    pub released: bool,
}

impl Button {
    /// Up, no edges.
    pub const IDLE: Self = Self { down: false, pressed: false, released: false };
    /// Pressed this tick and still down.
    pub const PRESS: Self = Self { down: true, pressed: true, released: false };
    /// Held, no edges.
    pub const HELD: Self = Self { down: true, pressed: false, released: false };
    /// Released this tick.
    pub const RELEASE: Self = Self { down: false, pressed: false, released: true };
    /// Pressed and released inside one tick.
    pub const TAP: Self = Self { down: false, pressed: true, released: true };
}

/// How the interact key reaches the list (the player's setting, `PressMode` of the Use action).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ListMode {
    /// Tap = primary, hold = list, release confirms.
    #[default]
    Hold,
    /// A press opens the list (with two or more verbs) highlighting the primary; a press confirms.
    Toggle,
}

/// How the secondary key commits a verb that must be committed (the player's setting).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CommitMode {
    /// Held `interact.focus.commit_hold_s`; an early release cancels.
    #[default]
    Hold,
    /// One press commits (the single-press alternative to a hold).
    Press,
}

/// The player's per-action modes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GestureModes {
    pub list: ListMode,
    pub commit: CommitMode,
}

/// One tick of the player's interact input.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GestureInput {
    pub use_btn: Button,
    pub secondary_btn: Button,
    /// List rows moved since the last tick (next positive, previous negative).
    pub scroll: i8,
    /// Pointer travel over the open list since the last tick, in [`POINT_PER_ROW`]ths of a row
    /// (down / next positive).
    pub point: i32,
    /// Back pressed (or the player paused): closes the list, cancels a commit hold.
    pub back: bool,
    pub modes: GestureModes,
}

/// What one tick's input asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gesture {
    /// The prompt's primary verb.
    Primary,
    /// The prompt's secondary verb.
    Secondary,
    /// The list row at this index (rank order).
    List(usize),
    /// The list was closed without a choice.
    Cancelled,
}

/// One player's gesture state between ticks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GestureMachine {
    /// Ticks interact has been down in this press (Hold list mode), `None` when no press runs.
    use_ticks: Option<u64>,
    open: bool,
    highlight: Option<usize>,
    /// Ticks the secondary has been held toward a commit, `None` when no commit hold runs.
    commit_ticks: Option<u64>,
    /// The pointer's place over the open list ([`POINT_PER_ROW`] per row, "none" below 0); `None`
    /// until the pointer moves, then from the highlighted row's centre.
    cursor: Option<i32>,
}

impl GestureMachine {
    /// Whether the verb list is open.
    #[must_use]
    pub const fn open(&self) -> bool {
        self.open
    }

    /// The highlighted list row (`None`: nothing, release cancels).
    #[must_use]
    pub const fn highlight(&self) -> Option<usize> {
        self.highlight
    }

    /// How far a commit hold has filled (0-1), `None` when none runs.
    #[must_use]
    #[allow(clippy::cast_precision_loss)] // tick counts far below 2^23
    pub fn commit_progress(&self, params: &InteractParams) -> Option<f32> {
        let need = params.focus_commit_hold_ticks();
        self.commit_ticks.map(|t| (t as f32 / need as f32).min(1.0))
    }

    /// Drops any press, list and commit hold (the target changed, the player stopped interacting).
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// One tick: `input` against this target's `slots` with `rows` offered verbs. Returns at most
    /// one gesture; interact wins over the secondary in the same tick.
    pub fn step(&mut self, input: &GestureInput, slots: &PromptSlots, rows: usize, params: &InteractParams) -> Option<Gesture> {
        if input.back && (self.open || self.commit_ticks.is_some() || self.use_ticks.is_some()) {
            let was_open = self.open;
            self.reset();
            return was_open.then_some(Gesture::Cancelled);
        }
        let used = match input.modes.list {
            ListMode::Hold => self.use_hold(input.use_btn, slots, params),
            ListMode::Toggle => self.use_toggle(input.use_btn, slots),
        };
        if self.open {
            self.scroll(input.scroll, rows);
            self.point(input.point, rows);
            self.commit_ticks = None;
            return used;
        }
        let second = self.secondary(input.secondary_btn, input.modes.commit, slots, params);
        used.or(second)
    }

    fn use_hold(&mut self, b: Button, slots: &PromptSlots, params: &InteractParams) -> Option<Gesture> {
        if b.pressed && !self.open {
            self.use_ticks = Some(0);
        }
        if let Some(t) = self.use_ticks.as_mut()
            && (b.down || b.pressed)
        {
            *t += 1;
            if *t >= params.focus_hold_ticks() && slots.list && !self.open && b.down {
                self.open = true;
                self.highlight = None;
                self.cursor = None;
            }
        }
        if !b.released {
            return None;
        }
        let pressing = self.use_ticks.take().is_some();
        if self.open {
            let choice = self.highlight;
            self.open = false;
            self.highlight = None;
            self.cursor = None;
            return Some(choice.map_or(Gesture::Cancelled, Gesture::List));
        }
        (pressing && slots.primary.is_some()).then_some(Gesture::Primary)
    }

    fn use_toggle(&mut self, b: Button, slots: &PromptSlots) -> Option<Gesture> {
        if !b.pressed {
            return None;
        }
        if self.open {
            let choice = self.highlight;
            self.open = false;
            self.highlight = None;
            self.cursor = None;
            return Some(choice.map_or(Gesture::Cancelled, Gesture::List));
        }
        if slots.list {
            self.open = true;
            self.highlight = slots.primary;
            self.cursor = None;
            return None;
        }
        slots.primary.map(|_| Gesture::Primary)
    }

    /// Moves the highlight through none, row 0 .. row `rows - 1`, wrapping.
    fn scroll(&mut self, by: i8, rows: usize) {
        if by == 0 || rows == 0 {
            return;
        }
        let n = i64::try_from(rows).unwrap_or(i64::MAX - 1) + 1;
        let at = self.highlight.map_or(0, |i| i64::try_from(i).unwrap_or(0) + 1);
        let next = (at + i64::from(by)).rem_euclid(n);
        self.highlight = usize::try_from(next - 1).ok();
        self.cursor = None;
    }

    /// Moves the cursor `by` ([`POINT_PER_ROW`]ths of a row) and highlights the row under it
    /// (module docs): clamped from "none" to the last row, no wrap.
    fn point(&mut self, by: i32, rows: usize) {
        if by == 0 || rows == 0 {
            return;
        }
        let half = POINT_PER_ROW / 2;
        let from = self.cursor.unwrap_or_else(|| self.highlight.map_or(-half, |i| row_start(i).saturating_add(half)));
        let end = row_start(rows).saturating_sub(1);
        let at = from.saturating_add(by).clamp(-POINT_PER_ROW, end);
        self.cursor = Some(at);
        self.highlight = usize::try_from(at.div_euclid(POINT_PER_ROW)).ok();
    }

    fn secondary(&mut self, b: Button, mode: CommitMode, slots: &PromptSlots, params: &InteractParams) -> Option<Gesture> {
        slots.secondary?;
        if !slots.secondary_commit || mode == CommitMode::Press {
            self.commit_ticks = None;
            return b.pressed.then_some(Gesture::Secondary);
        }
        if b.pressed {
            self.commit_ticks = Some(0);
        }
        if !b.down {
            self.commit_ticks = None;
            return None;
        }
        let t = self.commit_ticks.as_mut()?;
        *t += 1;
        if *t >= params.focus_commit_hold_ticks() {
            self.commit_ticks = None;
            return Some(Gesture::Secondary);
        }
        None
    }
}

/// Where row `i` starts in cursor units.
fn row_start(i: usize) -> i32 {
    i32::try_from(i).unwrap_or(i32::MAX / POINT_PER_ROW).saturating_mul(POINT_PER_ROW)
}
