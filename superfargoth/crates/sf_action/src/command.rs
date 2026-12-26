//! Commands: the only input to the action layer (action.md "Commands"), the frame-rate sampler
//! that turns device edges into one command per tick, and the per-player feed the host reads
//! remote commands from (net.md "Prediction").

use std::collections::VecDeque;

use glam::Vec2;
use serde::{Deserialize, Serialize};
use sf_coords::WorldPos;
use sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};

use crate::ids::{PlayerId, TICK_HZ, Tick};

/// Number of action classes.
pub const CLASSES: usize = 14;

/// One vocabulary for buttons, buffers and windows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[repr(u8)]
pub enum ActionClass {
    Light,
    Heavy,
    Offhand,
    Dodge,
    Jump,
    Up,
    Down,
    Guard,
    Interact,
    Item,
    /// The stick: active while it is outside the dead zone. Never latched.
    Move,
    /// Held: free-run (action.md "Mode profiles"). Never latched.
    Sprint,
    /// Held: sneak. Hold or toggle is the player's input setting, applied before the command
    /// (`sf_ui::PressMode`), so the action layer only sees the state. Never latched.
    Sneak,
    /// Uses the ability the host readied (a spell, a skill): what it is, and which move plays, is host state
    /// ([`crate::Sense::variant`]).
    Cast,
}

impl ActionClass {
    pub const ALL: [Self; CLASSES] = [
        Self::Light,
        Self::Heavy,
        Self::Offhand,
        Self::Dodge,
        Self::Jump,
        Self::Up,
        Self::Down,
        Self::Guard,
        Self::Interact,
        Self::Item,
        Self::Move,
        Self::Sprint,
        Self::Sneak,
        Self::Cast,
    ];

    pub const fn index(self) -> usize {
        self as usize
    }

    /// Fires from the buffer only while still held (Guard: action.md "The chooser" 3).
    pub const fn needs_hold(self) -> bool {
        matches!(self, Self::Guard)
    }
}

/// A set of action classes (a bit per class).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ClassSet(pub u16);

impl ClassSet {
    pub const EMPTY: Self = Self(0);
    pub const ALL: Self = Self((1 << CLASSES) - 1);
    /// Classes the buffer latches: everything but the state classes (stick, sprint, sneak).
    pub const LATCHABLE: Self =
        Self(Self::ALL.0 & !(1 << ActionClass::Move as u16 | 1 << ActionClass::Sprint as u16 | 1 << ActionClass::Sneak as u16));
    /// Hold classes ([`ActionClass::needs_hold`]): a move they start lasts while one is held
    /// ([`crate::CompiledRule::holds`]), and a held one latches like a fresh press.
    pub const HOLD: Self = Self::of(&[ActionClass::Guard]);
    /// What a traversal `tail` window opens (action.md "Windows").
    pub const TAIL: Self = Self::of(&[ActionClass::Move, ActionClass::Jump, ActionClass::Dodge, ActionClass::Down]);

    pub const fn of(classes: &[ActionClass]) -> Self {
        let mut bits = 0u16;
        let mut i = 0;
        while i < classes.len() {
            bits |= 1 << classes[i] as u16;
            i += 1;
        }
        Self(bits)
    }

    pub const fn contains(self, c: ActionClass) -> bool {
        self.0 & (1 << c as u16) != 0
    }

    pub fn insert(&mut self, c: ActionClass) {
        self.0 |= 1 << c as u16;
    }

    pub fn remove(&mut self, c: ActionClass) {
        self.0 &= !(1 << c as u16);
    }

    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    #[must_use]
    pub const fn intersection(self, other: Self) -> Self {
        Self(self.0 & other.0)
    }

    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub fn iter(self) -> impl Iterator<Item = ActionClass> {
        ActionClass::ALL.into_iter().filter(move |c| self.contains(*c))
    }
}

/// Button state this tick, per action class.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ButtonEdges {
    /// Went down since the last tick (also set when it went down and up again in between).
    pub pressed: ClassSet,
    /// Down at the sample.
    pub held: ClassSet,
    /// Went up since the last tick. One the player lost with the controls ([`InputSampler::lose`]) leaves `held` without it.
    pub released: ClassSet,
}

/// Look direction, radians (yaw about +Y, 0 faces +Z; pitch up positive). Aim input, never the
/// camera's final pose (camera.md "Rules").
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ViewDir {
    pub yaw: f32,
    pub pitch: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LockSide {
    #[default]
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LockRequest {
    #[default]
    None,
    Toggle,
    Next(LockSide),
}

/// One character's input for one fixed tick. Players, AI, scripts and the network all write it.
#[allow(clippy::struct_excessive_bools)] // independent input bits, not a state
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Command {
    pub tick: Tick,
    /// Set for people (local or remote); `None` for AI and scripts.
    pub player: Option<PlayerId>,
    /// Move input in world XZ (x, z), length up to 1: camera-relative already resolved.
    pub stick: Vec2,
    pub view: ViewDir,
    pub buttons: ButtonEdges,
    /// Ticks each class has been held, counting this one (0 when up).
    pub hold_ticks: [u16; CLASSES],
    pub lock_request: LockRequest,
    /// The body faces the view while it attacks (first person: the input shell sets it from the
    /// player's view choice). Attacks square up to `view` and their `Turn` windows aim along it
    /// (or at the soft-aim target) instead of the stick; there is no hard lock-on (camera.md
    /// "First person"). Input, so a remote player's view choice reaches the host the same way.
    pub face_view: bool,
    /// The body faces the view while it moves and stands too (first-person-eye.md "Body faces the
    /// view"): the stick strafes, a sprint inside a forward cone faces its run, and standing still
    /// the feet stay planted until the view is past a limit. Input, as [`Self::face_view`].
    pub turn_with_view: bool,
    /// A change of direction goes straight from the old line to the new one, no curve between ([`sf_controller::SpringParams::straight`]):
    /// a view that looks along its own way sees every curve nobody asked for. Input, as [`Self::face_view`].
    #[serde(default)]
    pub straight: bool,
    /// The point the player aims at (a lock's target, else what the camera's centre looks at): where a shot or a throw goes.
    /// `None`: along `view`. Input, as [`Self::face_view`].
    #[serde(default)]
    pub aim: Option<WorldPos>,
    /// The player aims by the view (a drawn bow, the aim button held): the body faces it at once, standing still and sprinting
    /// too, whatever [`Self::turn_with_view`] leaves to the feet, and a held lock no longer turns it (the lock itself stays).
    /// Input, as [`Self::face_view`].
    #[serde(default)]
    pub aim_view: bool,
    /// How far up or down the blow goes, radians, up positive: a melee swing follows it as it goes (first person: the look's
    /// pitch). `None`: the swing finds its own way to its target. Input, as [`Self::face_view`].
    #[serde(default)]
    pub swing_pitch: Option<f32>,
}

impl Command {
    /// No input at `tick`.
    pub fn empty(tick: Tick) -> Self {
        Self { tick, ..Self::default() }
    }

    pub fn pressed(&self, c: ActionClass) -> bool {
        self.buttons.pressed.contains(c)
    }

    pub fn held(&self, c: ActionClass) -> bool {
        self.buttons.held.contains(c)
    }

    pub fn released(&self, c: ActionClass) -> bool {
        self.buttons.released.contains(c)
    }
}

/// `move.input.tap_hold_s`: the shared Dodge/Sprint button's tap/hold threshold ([`TapHold::DODGE_SPRINT`]).
pub const TAP_HOLD_S: Def<f32> = def!(float "move.input.tap_hold_s" = 0.30)
    .range(0.1, 0.6)
    .unit(Unit::Seconds)
    .help("Shared Dodge/Sprint button from free movement: released sooner it rolls (on release), held this long it sprints; mid-move presses roll on press")
    .source(Source::Reference("Elden Ring: dodge/sprint button, 10 frames at 30 fps"))
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// `move.input.sprint_on_press`: whether a body already moving sprints from the press ([`TapHold::early`]).
pub const SPRINT_ON_PRESS: Def<bool> = def!(bool "move.input.sprint_on_press" = true)
    .help("Shared Dodge/Sprint button while already moving: the sprint starts on the press, and a release within move.input.tap_hold_s still rolls (off: the sprint waits that long, as Elden Ring)")
    .source(Source::Owner("2026-12-17"))
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// The shared button's tunables, for the host to register and give every sampler
/// ([`InputSampler::set_tap_hold`], [`TapHold::tuned`]).
pub const INPUT_TUNABLES: &[&dyn AnyDef] = &[&TAP_HOLD_S, &SPRINT_ON_PRESS];

/// One physical button bound to two classes (action.md "The chooser" 3): released before `ticks`
/// samples of holding, it is a `tap` press edge on the release tick; held for `ticks` samples, `hold`
/// goes down on that sample and stays down until release, with no `tap`. Mid-move, while the move
/// buffers `tap` ([`InputSampler::set_buffering`]: its hold can't start there), the press itself is
/// the `tap` edge, on the first tick that samples it; held on, `hold` still goes down at `ticks`.
///
/// With `early`, a body already moving holds from the press: pressed with the stick out and no move
/// in the way ([`InputSampler::set_free`]), `hold` goes down on that sample; released before `ticks`
/// it goes up on the release tick, which is the same `tap` as without. "Already moving" is read once,
/// at the press: pressed standing still, or in a move that doesn't buffer `tap`, the button waits for
/// `ticks` even if the stick or the move's end comes meanwhile.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TapHold {
    pub tap: ActionClass,
    pub hold: ActionClass,
    pub ticks: u16,
    /// `hold` starts on the press of a body already moving.
    #[serde(default)]
    pub early: bool,
}

impl TapHold {
    /// Dodge on tap, Sprint from [`TAP_HOLD_S`] held (0.3 s = 18 ticks at 60 Hz), or from the press
    /// when already moving ([`SPRINT_ON_PRESS`]).
    pub const DODGE_SPRINT: Self = Self::tuned(TAP_HOLD_S.default_value(), SPRINT_ON_PRESS.default_value());

    /// Dodge and Sprint on one button at these [`INPUT_TUNABLES`] values.
    pub const fn tuned(tap_hold_s: f32, sprint_on_press: bool) -> Self {
        Self { tap: ActionClass::Dodge, hold: ActionClass::Sprint, ticks: Self::ticks_of(tap_hold_s), early: sprint_on_press }
    }

    /// `secs` of holding in fixed ticks, rounded, at least one.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss, reason = "a fraction of a second at the tick rate")]
    pub const fn ticks_of(secs: f32) -> u16 {
        let t = (secs.max(0.0) * TICK_HZ as f32 + 0.5) as u16;
        if t == 0 { 1 } else { t }
    }
}

/// A bound [`TapHold`] button's live state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SharedButton {
    bound: TapHold,
    down: bool,
    released: bool,
    ticks: u16,
    press: Press,
}

/// What a shared button's press was on its first sample.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Press {
    /// Undecided: the threshold tells.
    #[default]
    Waits,
    /// It fired its tap (mid-move): its release fires none.
    Tapped,
    /// It holds since then ([`TapHold::early`]).
    Holds,
}

impl SharedButton {
    /// Down long enough to hold, or held from the press.
    fn holds(&self) -> bool {
        self.press == Press::Holds || self.ticks >= self.bound.ticks
    }
}

/// The input shell's Bevy-free half: device events arrive at frame rate, and [`Self::sample`]
/// turns everything since the last tick into one [`Command`] (presses between ticks are
/// consumed on the first tick that samples them). The Bevy shell feeds it from
/// `bevy_enhanced_input` actions; nothing here knows about devices or bindings.
#[derive(Clone, Debug, Default)]
#[allow(clippy::struct_excessive_bools)] // independent input bits
pub struct InputSampler {
    stick: Vec2,
    view: ViewDir,
    pressed: ClassSet,
    held: ClassSet,
    released: ClassSet,
    /// Held as the controls went away and not seen up since ([`Self::lose`]).
    lost: ClassSet,
    hold_ticks: [u16; CLASSES],
    lock: LockRequest,
    face_view: bool,
    turn_with_view: bool,
    straight: bool,
    aim: Option<WorldPos>,
    aim_view: bool,
    swing_by_view: bool,
    shared: Vec<SharedButton>,
    /// What the current move buffers ([`crate::ActionOutput::buffering`]).
    buffering: ClassSet,
    /// A move the stick doesn't steer has the body (default: none does).
    busy: bool,
    /// Stick length up to which it asks for no movement ([`crate::CharacterParams::deadzone`]).
    deadzone: f32,
}

impl InputSampler {
    pub fn new() -> Self {
        Self::default()
    }

    /// Binds a shared tap/hold button; returns its index for [`Self::press_shared`].
    pub fn bind_tap_hold(&mut self, tap: ActionClass, hold: ActionClass, threshold_ticks: u16) -> usize {
        self.bind(TapHold { tap, hold, ticks: threshold_ticks, early: false })
    }

    /// Binds a shared tap/hold button; returns its index for [`Self::press_shared`].
    pub fn bind(&mut self, b: TapHold) -> usize {
        self.shared.push(SharedButton { bound: at_least_a_tick(b), down: false, released: false, ticks: 0, press: Press::Waits });
        self.shared.len() - 1
    }

    /// Rebinds shared button `button` live (its tunables). A press under way keeps what it began.
    pub fn set_tap_hold(&mut self, button: usize, b: TapHold) {
        self.shared[button].bound = at_least_a_tick(b);
    }

    pub fn press(&mut self, c: ActionClass) {
        if !self.held.contains(c) && !self.lost.contains(c) {
            self.pressed.insert(c);
        }
        self.lost.remove(c);
        self.held.insert(c);
    }

    /// The controls are gone (a menu, a conversation) and `c` with them: a button that was down is held no more and was not
    /// let go either, so what waits for a release (a drawn bow) is dropped. Still down when the controls are back, it
    /// is held again without a new press.
    pub fn lose(&mut self, c: ActionClass) {
        if self.held.contains(c) {
            self.held.remove(c);
            self.pressed.remove(c);
            self.lost.insert(c);
        }
    }

    /// Releases `c`, unless a shared button still down holds it (the host releases every idle
    /// separate button each frame, e.g. an unbound Sprint beside the shared Dodge/Sprint: CB-1).
    pub fn release(&mut self, c: ActionClass) {
        if self.shared.iter().any(|b| b.down && b.bound.hold == c && b.holds()) {
            return;
        }
        self.lost.remove(c);
        if self.held.contains(c) {
            self.released.insert(c);
            self.held.remove(c);
        }
    }

    pub fn press_shared(&mut self, button: usize) {
        let b = &mut self.shared[button];
        if !b.down {
            b.down = true;
            b.ticks = 0;
        }
    }

    pub fn release_shared(&mut self, button: usize) {
        let b = &mut self.shared[button];
        if b.down {
            b.down = false;
            b.released = true;
        }
    }

    pub fn set_stick(&mut self, stick: Vec2) {
        self.stick = stick.clamp_length_max(1.0);
    }

    pub fn set_view(&mut self, view: ViewDir) {
        self.view = view;
    }

    pub fn request_lock(&mut self, request: LockRequest) {
        self.lock = request;
    }

    /// What the character's current move buffers (its open `Accept` windows, the last step's
    /// [`crate::ActionOutput::buffering`]): a shared button pressed while its tap class is in it
    /// resolves as the tap on press, without waiting for the release or the threshold.
    pub fn set_buffering(&mut self, accept: ClassSet) {
        self.buffering = accept;
    }

    /// Whether the stick steers the body (no attack, roll, climb or other clip has it; the last step's
    /// [`crate::ActionOutput::steers`]) and its deadzone: what an early hold needs to call the body
    /// moving ([`TapHold::early`]). Never told, it steers with no deadzone.
    pub fn set_free(&mut self, steers: bool, deadzone: f32) {
        self.busy = !steers;
        self.deadzone = deadzone;
    }

    /// [`Command::face_view`] from now on (the view choice: first person faces the view).
    pub fn set_face_view(&mut self, face_view: bool) {
        self.face_view = face_view;
    }

    /// [`Command::swing_pitch`] is the view's from now on, or nobody's.
    pub fn set_swing_by_view(&mut self, swing_by_view: bool) {
        self.swing_by_view = swing_by_view;
    }

    /// [`Command::turn_with_view`] from now on.
    pub fn set_turn_with_view(&mut self, turn_with_view: bool) {
        self.turn_with_view = turn_with_view;
    }

    /// [`Command::straight`] from now on.
    pub fn set_straight(&mut self, straight: bool) {
        self.straight = straight;
    }

    /// [`Command::aim`] from now on.
    pub fn set_aim(&mut self, aim: Option<WorldPos>) {
        self.aim = aim;
    }

    /// [`Command::aim_view`] from now on.
    pub fn set_aim_view(&mut self, aim_view: bool) {
        self.aim_view = aim_view;
    }

    /// The button of `c` is down now (frame rate, before the tick that samples it).
    #[must_use]
    pub fn holds(&self, c: ActionClass) -> bool {
        self.held.contains(c)
    }

    /// A tap edge: `c` goes down and up within this tick.
    fn tap(&mut self, c: ActionClass) {
        self.pressed.insert(c);
        self.released.insert(c);
    }

    /// The command for `tick`; clears the edges.
    pub fn sample(&mut self, tick: Tick, player: Option<PlayerId>) -> Command {
        let moving = !self.busy && self.stick.length() > self.deadzone;
        for i in 0..self.shared.len() {
            let b = self.shared[i];
            let TapHold { tap, hold, ticks: threshold, early } = b.bound;
            if b.released {
                // Over before the edges: a press since then is a new one.
                self.shared[i] = SharedButton { released: false, ticks: 0, press: Press::Waits, ..b };
                if b.holds() {
                    self.release(hold);
                }
                if b.ticks < threshold && b.press != Press::Tapped {
                    // A tap: the tap class goes down and up within this tick.
                    self.tap(tap);
                }
            } else if b.down {
                let pressed = b.ticks == 0;
                self.shared[i].ticks = b.ticks.saturating_add(1);
                if pressed && self.buffering.contains(tap) {
                    // Mid-move: the press is the tap (the move latches it; no sprint can start here).
                    self.tap(tap);
                    self.shared[i].press = Press::Tapped;
                } else if pressed && early && moving {
                    self.shared[i].press = Press::Holds;
                }
                if self.shared[i].holds() {
                    self.press(hold);
                }
            }
        }
        for c in ActionClass::ALL {
            let t = &mut self.hold_ticks[c.index()];
            *t = if self.held.contains(c) { t.saturating_add(1) } else { 0 };
        }
        let cmd = Command {
            tick,
            player,
            stick: self.stick,
            view: self.view,
            buttons: ButtonEdges { pressed: self.pressed, held: self.held, released: self.released },
            hold_ticks: self.hold_ticks,
            lock_request: self.lock,
            face_view: self.face_view,
            turn_with_view: self.turn_with_view,
            straight: self.straight,
            aim: self.aim,
            aim_view: self.aim_view,
            swing_pitch: self.swing_by_view.then_some(self.view.pitch),
        };
        self.pressed = ClassSet::EMPTY;
        self.released = ClassSet::EMPTY;
        self.lock = LockRequest::None;
        cmd
    }
}

/// `b` with a threshold of at least one tick.
fn at_least_a_tick(b: TapHold) -> TapHold {
    TapHold { ticks: b.ticks.max(1), ..b }
}

/// Ticks a missing command repeats the last stick, view and held buttons before going empty
/// (net.md "Prediction": no stuck attacks).
pub const REPEAT_MISSING_TICKS: u8 = 6;

/// One player's incoming commands on the host, keyed by tick. Commands arrive redundantly and
/// out of order; [`Self::take`] yields exactly one per tick.
#[derive(Clone, Debug, Default)]
pub struct CommandFeed {
    pending: VecDeque<Command>,
    last: Option<Command>,
    missing: u8,
    next: Option<Tick>,
}

impl CommandFeed {
    pub fn new() -> Self {
        Self::default()
    }

    /// Queues a received command; duplicates and ticks already taken are ignored.
    pub fn insert(&mut self, cmd: Command) {
        if self.next.is_some_and(|n| cmd.tick < n) {
            return;
        }
        match self.pending.binary_search_by_key(&cmd.tick, |c| c.tick) {
            Ok(_) => {}
            Err(i) => self.pending.insert(i, cmd),
        }
    }

    /// The command for `tick`: the received one, else a repeat of the last one without new
    /// presses for up to [`REPEAT_MISSING_TICKS`], else empty.
    pub fn take(&mut self, tick: Tick) -> Command {
        while self.pending.front().is_some_and(|c| c.tick < tick) {
            self.pending.pop_front();
        }
        self.next = Some(tick.next());
        if self.pending.front().is_some_and(|c| c.tick == tick) {
            let cmd = self.pending.pop_front().unwrap_or_default();
            self.last = Some(cmd);
            self.missing = 0;
            return cmd;
        }
        self.missing = self.missing.saturating_add(1);
        match self.last {
            Some(last) if self.missing <= REPEAT_MISSING_TICKS => {
                let mut cmd = Command { tick, buttons: ButtonEdges { held: last.buttons.held, ..ButtonEdges::default() }, ..last };
                for c in ActionClass::ALL {
                    let t = &mut cmd.hold_ticks[c.index()];
                    *t = if cmd.buttons.held.contains(c) { t.saturating_add(u16::from(self.missing)) } else { 0 };
                }
                cmd.lock_request = LockRequest::None;
                cmd
            }
            last => Command { player: last.and_then(|c| c.player), ..Command::empty(tick) },
        }
    }
}
