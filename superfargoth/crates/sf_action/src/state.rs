//! A character's gameplay action state: saved, replicated, plain serde (action.md "Character
//! action state"). With `sf_controller::Locomotion` it is the whole gameplay body.

use serde::{Deserialize, Serialize};
use sf_controller::{ArrivalParams, Gait, GaitSpeeds, SpringParams};
use sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};

use crate::command::ClassSet;
use crate::ids::{ClockTime, MovesetKey, RuleKey, TargetId, Tick};
use crate::rule::Mode;

/// Clock rate 1, in thousandths.
pub const RATE_ONE: u16 = 1000;

/// Time since the current move started, scaled by hit-stop.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionClock {
    pub elapsed: ClockTime,
    /// Thousandths: 1000 plays at speed, 0 freezes (hit-stop).
    pub rate: u16,
}

impl Default for ActionClock {
    fn default() -> Self {
        Self { elapsed: ClockTime::ZERO, rate: RATE_ONE }
    }
}

impl ActionClock {
    pub fn advance(&mut self) {
        self.elapsed.0 = self.elapsed.0.saturating_add(u32::from(self.rate));
    }
}

/// Movement mode and stance.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModeState {
    pub mode: Mode,
    /// Weapon drawn (set by the shell from equipment; combat rules arrive with E1).
    pub combat: bool,
    /// The equipped moveset (combat sheet): rules with `entry.moveset` need it. Set by the shell
    /// from equipment.
    pub moveset: Option<MovesetKey>,
}

/// Latched requests (two-stage, Sekiro model): no timer; starting any move clears them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct InputBuffer {
    pub latched: ClassSet,
    /// The early buffer (C28b2, combat-difficulty.md `early_buffer`): the tick each class was last
    /// pressed while its `accept` was shut, indexed by `ActionClass as usize`; a press up to
    /// [`CharacterParams::accept_early_ticks`] old latches when `accept` opens. Kept only while
    /// that is above 0; starting any move clears it. Not serialized: a few ticks of input, so a
    /// load drops it and the save format is unchanged.
    #[serde(skip)]
    pub early: [Option<Tick>; 16],
}

/// Tick timers (R1 adopt 3), stored as ticks so the windows are exact.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Timers {
    /// First airborne tick of a fall that didn't start with a launch: coyote time runs from it.
    pub left_ground: Option<Tick>,
    /// A Jump pressed in the air (jump buffer): fires on a landing within the buffer.
    pub jump_pressed: Option<Tick>,
    /// Rules on a redo cooldown, with the first tick they may start again.
    pub redo: Vec<(RuleKey, Tick)>,
}

/// What the layer remembers about the body between ticks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct BodyMemory {
    pub grounded: bool,
    /// The last airborne vertical speed: the impact speed on the landing tick.
    pub air_vspeed: f32,
    /// This airtime began with a launch (no coyote jump).
    pub launched: bool,
    /// The body swam last tick ([`crate::Sense::swim`]): entering water is a touchdown edge.
    /// Not serialized, as [`ActionState::seat`]: the save format is not self-describing, so a new
    /// field would break every frozen `sf.character` shape; a save mid-swim loads with `false` and
    /// the first tick sees one entered-water edge again (no landing band plays on it).
    #[serde(skip)]
    pub swimming: bool,
    /// The downward distance (m) the body has fallen this airtime: each airborne tick adds its
    /// descent, `max(0, -vertical_speed) / TICK_HZ`; leaving the ground or swimming resets it. On
    /// the landing tick it holds the whole fall (a game's fall damage reads it there; a rise never
    /// counts, so a jump on flat ground falls its own height). Not serialized, as [`Self::swimming`]:
    /// a save mid-fall loads with the fall so far forgotten.
    #[serde(skip)]
    pub fall_height: f32,
}

impl BodyMemory {
    /// The body was put somewhere else by hand: the fall it was in is over, so its next touch of the ground is not that
    /// fall's landing (no hard landing, no damage).
    pub fn forget_fall(&mut self) {
        self.fall_height = 0.0;
        self.air_vspeed = 0.0;
    }
}

/// One character's action state. Contains no Bevy types and no singleton: every character,
/// local, remote or AI, owns one.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ActionState {
    /// The current move rule.
    pub mov: RuleKey,
    /// The tick it started.
    pub started: Tick,
    pub clock: ActionClock,
    pub mode: ModeState,
    pub buffer: InputBuffer,
    pub timers: Timers,
    pub body: BodyMemory,
    /// The Warp owner's plan while a Warp move plays (B2a); `None` otherwise. Not serialized yet:
    /// the save section's postcard shape is versioned (`sf_save_bevy` `CHARACTER_VERSION`), and a
    /// save mid-mantle (under a second) loads with no plan, so the shell treats the move as Sim
    /// until it ends. Serialize it with a version bump when co-op (F) replicates moves.
    #[serde(skip)]
    pub warp: Option<WarpState>,
    /// A reaction the combat layer (or physics) forces: the next step starts it before anything
    /// else, whatever the windows say, then clears it.
    pub forced: Option<Forced>,
    /// The blow that comes with [`Self::forced`] (C2c): when the forced move is an
    /// [`crate::Owner::Physics`] one, its start tick hands it to the shell in
    /// [`crate::ActionOutput::takeover`]; the step clears it either way. Not serialized: it lives
    /// from the combat step to the next action step.
    #[serde(skip)]
    pub push: Option<Push>,
    /// The lock-on target (stable id); the shell senses its position ([`crate::Sense::lock_target`]).
    pub lock: Option<TargetId>,
    /// The interaction slot this character is entering, seated in or leaving (`IN2a`): set when a
    /// [`crate::WarpTarget::Slot`] move starts, cleared when a move outside the seat chain starts.
    /// Not serialized yet, as [`ActionState::warp`]: a save while seated loads with none, and the
    /// seated move then stands up as baked with no exit event (the shell re-claims nothing).
    #[serde(skip)]
    pub seat: Option<SeatState>,
    /// The slot [`crate::Sense::seat`] sensed last tick (target, slot index; `IN2b1`): a sense that
    /// differs is a new offer ([`crate::Entry::offered`]), answered once. Not serialized: a load
    /// sees the held claim as a new offer and answers it again.
    #[serde(skip)]
    pub seat_sensed: Option<(TargetId, u8)>,
    /// The slot an [`crate::Owner::Approach`] move walks to (`IN2c4`), set when it starts, cleared
    /// when any other move starts. Not serialized, as [`ActionState::seat`]: a save mid-approach
    /// loads with none and the approach ends at once as lost (the shell re-offers the claim).
    #[serde(skip)]
    pub approach: Option<crate::approach::ApproachState>,
    /// Classes whose button the player let go since its last press ([`crate::MoveRule::commit`] reads it: a click over
    /// before its move may exit). Not serialized: a load drops a draw, let go or not.
    #[serde(skip)]
    pub let_go: ClassSet,
    /// Built-up speed and the running drive (parkour.md). Not serialized, as [`Self::warp`]: a save mid-slide loads
    /// with none, and the move ends on its first tick.
    #[serde(skip)]
    pub freerun: crate::FreerunState,
}

/// The slot a character sits in ([`ActionState::seat`]).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SeatState {
    pub target: TargetId,
    /// The slot index on the target (`sf_interaction::SlotRef::slot`).
    pub slot: u8,
    /// The pose the user entered from, relative to the seated feet (world axes, world yaw): the
    /// exit lands here when the slot sense is gone ([`crate::WarpTarget::SlotExit`]).
    pub back: sf_anim::RootPose,
    /// The seated yaw (the enter pose's), radians: the [`crate::Owner::Seated`] hold faces it.
    pub yaw: f32,
    /// The enter warp landed ([`crate::EventKind::SeatEntered`] sent): leaving sends
    /// [`crate::EventKind::SeatExited`].
    pub entered: bool,
    /// The stand pose in the slot frame ([`crate::stand_in_slot`]) and the procedural blend
    /// seconds, from the sense at the enter: a procedural exit still knows them once the sense is gone.
    #[serde(default)]
    pub stand: sf_anim::RootPose,
    #[serde(default)]
    pub blend_s: f32,
}

/// A forced move request ([`ActionState::forced`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Forced {
    pub rule: RuleKey,
    /// The side it came from (content-defined index, e.g. front, back, left, right).
    pub side: u8,
}

/// The blow behind a physics takeover ([`ActionState::push`], [`crate::ActionOutput::takeover`]).
/// The default is no blow (a takeover with nothing pushing, at the feet).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Push {
    /// Where it landed, relative to the feet (world axes), m.
    pub point: glam::Vec3,
    /// Its direction, unit (world axes; zero: none).
    pub direction: glam::Vec3,
    /// How hard, in the sender's unit (combat: the hit's motion value): the shell's physics layer
    /// turns it into an impulse.
    pub strength: f32,
    /// A death: the physics layer keeps the body (never hands it back).
    pub terminal: bool,
}

/// A Warp move's plan, fixed at start. Positions are relative to the feet on the start tick (the
/// shell keeps that world anchor), axes are world axes.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct WarpState {
    pub plan: sf_anim::WarpPlan,
    /// Hands on the lip (B2b): `None` when the slot clip has no hand contacts.
    pub grip: Option<crate::LedgeGrip>,
}

impl ActionState {
    /// Starting in move `start` (usually the locomotion rule), grounded.
    pub fn new(start: RuleKey) -> Self {
        Self {
            mov: start,
            started: Tick::default(),
            clock: ActionClock::default(),
            mode: ModeState::default(),
            buffer: InputBuffer::default(),
            timers: Timers::default(),
            body: BodyMemory { grounded: true, ..BodyMemory::default() },
            warp: None,
            forced: None,
            push: None,
            lock: None,
            seat: None,
            seat_sensed: None,
            approach: None,
            let_go: ClassSet::EMPTY,
            freerun: crate::FreerunState::default(),
        }
    }
}

/// What the body's load lets it do this tick (inventory.md "Weight", INV7): the game's adapter grades it
/// from its own rule, the step applies it. [`Default`] is no limit.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MoveLimit {
    /// Times the steered velocity, every gait (0-1).
    pub speed_scale: f32,
    /// False: a held Sprint runs instead (as if the gate refused it).
    pub sprint: bool,
    /// Times the stamina that moving costs (sprint, jump): the combat step reads it from the output.
    pub stamina_scale: f32,
}

impl Default for MoveLimit {
    fn default() -> Self {
        // tunables: const (identity: 1.0 is "no limit", the values come from the game's rule)
        Self { speed_scale: 1.0, sprint: true, stamina_scale: 1.0 }
    }
}

/// Per-mode multipliers (action.md "Mode profiles"); defaults are neutral, packs tune them.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ModeProfile {
    pub speed_scale: f32,
    pub jump_scale: f32,
}

impl Default for ModeProfile {
    fn default() -> Self {
        Self { speed_scale: 1.0, jump_scale: 1.0 }
    }
}

/// Top speeds per gait (adapter data).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct GaitTable {
    pub walk: GaitSpeeds,
    pub run: GaitSpeeds,
    pub sprint: GaitSpeeds,
    pub sneak: GaitSpeeds,
}

impl GaitTable {
    pub fn get(&self, gait: Gait) -> &GaitSpeeds {
        match gait {
            Gait::Walk => &self.walk,
            Gait::Run => &self.run,
            Gait::Sprint => &self.sprint,
            Gait::Sneak => &self.sneak,
        }
    }
}

impl Default for GaitTable {
    /// Generic human-scale placeholders; content packs supply their own.
    fn default() -> Self {
        let g = |forward, side, back| GaitSpeeds { forward, side, back };
        Self { walk: g(1.6, 1.4, 1.2), run: g(4.5, 3.8, 3.0), sprint: g(7.0, 5.0, 4.0), sneak: g(1.2, 1.0, 0.9) }
    }
}

/// The default [`CharacterParams::swim_vertical_ratio`] (swimming.md SW-5): Jump held rises and
/// Sneak held dives at this share of the run gait's forward speed (before the mover's swim scale).
pub const SWIM_VERTICAL_RATIO: Def<f32> = def!(float "move.swim.vertical_ratio" = 0.6)
    .range(0.0, 1.5)
    .unit(Unit::Ratio)
    .help("Rise (Jump held) and dive (Sneak held) speed of a swimmer, as a share of the run forward speed")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// The default [`CharacterParams::swim_pitch_below`] (swimming.md SW-5): a swimmer's feet this far
/// under the swim top, the view pitch steers the stroke (at the top it stays flat).
pub const SWIM_PITCH_BELOW_M: Def<f32> = def!(float "move.swim.pitch_below_m" = 0.3)
    .range(0.0, 3.0)
    .unit(Unit::Meters)
    .help("Depth under the swim top from which looking down or up while stroking forward dives or rises")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// The default [`CharacterParams::view_sprint_cone`] (first-person-eye.md FE2).
pub const VIEW_SPRINT_CONE_DEG: Def<f32> = def!(float "move.view.sprint_cone_deg" = 60.0)
    .range(0.0, 180.0)
    .unit(Unit::Degrees)
    .help("First person: a sprint this close to the view turns the body into its run; further off it runs sideways or backwards facing the view")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// The default [`CharacterParams::view_turn_limit`] (first-person-eye.md FE2).
pub const VIEW_TURN_LIMIT_DEG: Def<f32> = def!(float "move.view.turn_limit_deg" = 60.0)
    .range(0.0, 180.0)
    .unit(Unit::Degrees)
    .help("First person, standing still: the feet stay planted until the view is this far off the body, then the body turns to the view")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// The tunables of a body that faces its view ([`crate::Command::turn_with_view`]), for the host
/// to register and write into [`CharacterParams`].
pub const VIEW_FACING_TUNABLES: &[&dyn AnyDef] = &[&VIEW_SPRINT_CONE_DEG, &VIEW_TURN_LIMIT_DEG];

/// A character's action tuning. Stat bands are applied before the step (jump height,
/// speeds); windows, buffers and latency are never scaled (action.md "Stat bands").
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CharacterParams {
    pub gravity: f32,
    /// Normal-mode jump height, m.
    pub jump_height: f32,
    /// A Jump on any of the first this-many airborne ticks after walking off an edge is a
    /// ground jump.
    pub coyote_ticks: u8,
    /// A Jump pressed in the air up to this many ticks before the landing tick fires on it.
    pub jump_buffer_ticks: u8,
    /// A press up to this many ticks before its `accept` window opens latches when it opens
    /// (C28b2, the early-buffer assist: `sf_combat::difficulty::buffer_early_ticks`). 0 = the
    /// two-stage model as is: a press before `accept` is dropped.
    pub accept_early_ticks: u8,
    /// Stick length below which there is no move input.
    pub deadzone: f32,
    /// Stick length from which the gait is Run (below: Walk, scaled).
    pub run_threshold: f32,
    /// Capsule height, m: probe height bands are in character heights.
    pub height: f32,
    /// Capsule radius, m: a ledge-top warp target stays this far inside the far edge.
    pub radius: f32,
    pub gaits: GaitTable,
    pub normal: ModeProfile,
    pub sneak: ModeProfile,
    pub free_run: ModeProfile,
    /// The body mover's braking into a stop (`sf_controller::MoverParams::arrival`): an
    /// [`crate::Owner::Approach`] walk brakes onto its target with it.
    pub arrival: ArrivalParams,
    /// The body mover's velocity half-life (`MoverParams::springs.halflife_velocity`), s: the
    /// approach predicts how far the body still coasts with it.
    pub halflife_velocity: f32,
    /// Swim rise/dive speed as a share of the run forward speed ([`SWIM_VERTICAL_RATIO`]).
    pub swim_vertical_ratio: f32,
    /// Depth under the swim top from which the view pitch steers the stroke, m ([`SWIM_PITCH_BELOW_M`]).
    pub swim_pitch_below: f32,
    /// With [`crate::Command::turn_with_view`]: a sprint whose stick is within this of the view
    /// faces its run, radians ([`VIEW_SPRINT_CONE_DEG`]).
    pub view_sprint_cone: f32,
    /// With [`crate::Command::turn_with_view`], standing: the view this far off the body turns the
    /// body, radians ([`VIEW_TURN_LIMIT_DEG`]).
    pub view_turn_limit: f32,
    /// Built-up sprint speed and the moves with a drive (parkour.md); the host fills it from
    /// [`crate::FREERUN_TUNABLES`]. Off by default, not part of a saved body.
    #[serde(skip)]
    pub freerun: crate::FreerunParams,
}

/// How far and high a character's own running jump goes ([`CharacterParams::running_jump`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RunningJump {
    /// The highest the feet rise, m.
    pub rise: f32,
    /// The way run from take-off to landing on the same height, m.
    pub reach: f32,
}

impl CharacterParams {
    /// The jump of a body that runs, under `gravity` (its mover's).
    #[must_use]
    pub fn running_jump(&self, gravity: f32) -> RunningJump {
        let rise = self.jump_height * self.normal.jump_scale;
        // Up and down again: v = sqrt(2 g h), t = 2 v / g.
        let airborne = 2.0 * (2.0 * rise / gravity).sqrt();
        RunningJump { rise, reach: self.gaits.run.forward * self.normal.speed_scale * airborne }
    }
}

impl Default for CharacterParams {
    fn default() -> Self {
        Self {
            gravity: 9.81,
            jump_height: 1.0,
            coyote_ticks: 6,
            jump_buffer_ticks: 6,
            // tunables: const (off: the value is bound from combat.assist.buffer_early_s by the C28c settings bridge)
            accept_early_ticks: 0,
            deadzone: 0.15,
            run_threshold: 0.6,
            height: 1.8,
            radius: 0.3,
            gaits: GaitTable::default(),
            normal: ModeProfile::default(),
            sneak: ModeProfile::default(),
            free_run: ModeProfile::default(),
            arrival: ArrivalParams::default(),
            halflife_velocity: SpringParams::default().halflife_velocity,
            swim_vertical_ratio: SWIM_VERTICAL_RATIO.default_value(),
            swim_pitch_below: SWIM_PITCH_BELOW_M.default_value(),
            view_sprint_cone: VIEW_SPRINT_CONE_DEG.default_value().to_radians(),
            view_turn_limit: VIEW_TURN_LIMIT_DEG.default_value().to_radians(),
            freerun: crate::FreerunParams::default(),
        }
    }
}

impl CharacterParams {
    pub fn profile(&self, mode: Mode) -> &ModeProfile {
        match mode {
            Mode::Normal => &self.normal,
            Mode::Sneak => &self.sneak,
            Mode::FreeRun => &self.free_run,
        }
    }
}
