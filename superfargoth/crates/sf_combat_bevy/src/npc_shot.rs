//! How a fighter shoots (combat-delivery.md "Ranged fighters (C8e)"), a part of [`crate::npc`]'s tick: from the press of a draw to
//! the tick its shot leaves. The brain holds the button through the draw, lets it go at full strength plus
//! `combat.delivery.ranged.settle_s`, and writes [`Command::aim`] on every tick of the draw and the loose, for the shot
//! reads the command of the tick it leaves on.

use bevy_ecs::prelude::*;
use bevy_math::Vec3;
use sf_action::{ActionClass, ActionState, Category, ClockTime, Command, RuleKey, Tick, ViewDir};
use sf_combat::lead::{Ballistics, angles};
use sf_combat::{HitSource, MoveSpec};
use sf_coords::WorldPos;

/// What a fighter shoots with. The host writes it while the fighter holds a launcher it has something to shoot from, as that
/// shot flies, and takes it off again; without it no fighter starts a draw, and one it has begun is dropped.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct Launcher {
    /// Its shot at full strength: the only one a fighter lets go.
    pub flight: Ballistics,
    /// Where the shot leaves: this far over the shooter's feet, m.
    pub muzzle_m: f32,
    /// How thick the shot is, m.
    pub radius: f32,
}

/// The host's word that this fighter starts no draw now, whatever it sees; one it has begun goes on, and so does everything else.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HoldsFire;

impl Launcher {
    pub(crate) fn muzzle(&self, feet: WorldPos) -> WorldPos {
        feet.offset(Vec3::Y * self.muzzle_m)
    }
}

/// Where a shot is aimed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ShotAim {
    pub dir: Vec3,
    pub point: WorldPos,
}

impl ShotAim {
    /// The body faces it, and the shot flies there.
    pub fn write(&self, cmd: &mut Command) {
        let (yaw, pitch) = angles(self.dir);
        cmd.view = ViewDir { yaw, pitch };
        cmd.aim = Some(self.point);
        (cmd.face_view, cmd.turn_with_view, cmd.aim_view) = (true, true, true);
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Stage {
    /// Its draw was pressed in this move (and the tick that began on), and has not begun.
    Asked((RuleKey, Tick)),
    /// Its draw began then; let go, `loose` plays.
    Drawn { since: Tick, loose: RuleKey },
}

/// A shot in the making.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShotRun {
    class: ActionClass,
    stage: Stage,
    /// Ticks the button is down.
    held: u16,
    pub(crate) aim: Option<ShotAim>,
    /// Something is in its way since then.
    blocked: Option<Tick>,
}

/// When `spec`'s first shot leaves.
pub(crate) fn shot_at(spec: &MoveSpec) -> Option<ClockTime> {
    spec.hits.iter().filter(|h| h.source == HitSource::Shot).map(|h| h.start).min()
}

impl ShotRun {
    /// The draw of `class` is pressed now, in `state`'s move.
    pub(crate) fn ask(class: ActionClass, state: &ActionState, cmd: &mut Command) -> Self {
        cmd.buttons.pressed.insert(class);
        let mut run = Self { class, stage: Stage::Asked((state.mov, state.started)), held: 0, aim: None, blocked: None };
        run.hold(cmd);
        run
    }

    /// `run` as `state`'s move (`spec`) has it now; `None`: there is no shot in the making (any more).
    pub(crate) fn follow(run: Option<Self>, state: &ActionState, spec: Option<&MoveSpec>) -> Option<Self> {
        let spec = spec?;
        if let Some(draw) = spec.draw {
            let class = spec.classes.iter().next()?;
            let drawn = Stage::Drawn { since: state.started, loose: draw.loose };
            return Some(Self { stage: drawn, ..run.unwrap_or(Self { class, stage: drawn, held: 0, aim: None, blocked: None }) });
        }
        run.filter(|r| match r.stage {
            // Only a running attack keeps a press for later.
            Stage::Asked(within) => within == (state.mov, state.started) && spec.category == Category::Attack,
            Stage::Drawn { loose, .. } => state.mov == loose && shot_at(spec).is_some_and(|at| played(state) < at),
        })
    }

    /// Notes whether something is in its way `now`; for how long, in ticks.
    pub(crate) fn watch(&mut self, blocked: bool, now: Tick) -> u32 {
        self.blocked = blocked.then(|| self.blocked.unwrap_or(now));
        self.blocked.map_or(0, |since| now.0.saturating_sub(since.0))
    }

    /// The tick its draw began on: what its aim error is rolled by.
    pub(crate) fn since(&self) -> Option<Tick> {
        if let Stage::Drawn { since, .. } = self.stage { Some(since) } else { None }
    }

    /// Let go: `mov` is its loose.
    pub(crate) fn loosing(&self, mov: RuleKey) -> bool {
        matches!(self.stage, Stage::Drawn { loose, .. } if loose == mov)
    }

    /// The button down for one more tick.
    pub(crate) fn hold(&mut self, cmd: &mut Command) {
        self.held = self.held.saturating_add(1);
        cmd.buttons.held.insert(self.class);
        cmd.hold_ticks[self.class as usize] = self.held;
    }

    pub(crate) fn let_go(&self, cmd: &mut Command) {
        cmd.buttons.released.insert(self.class);
    }
}

/// How far `state`'s move has played by the end of the last tick (its clock stands at that tick's start).
pub(crate) fn played(state: &ActionState) -> ClockTime {
    ClockTime(state.clock.elapsed.0.saturating_add(u32::from(state.clock.rate)))
}

/// The tick about to run plays `state`'s move to `at`, or an earlier one did.
pub(crate) fn passes_now(state: &ActionState, at: ClockTime) -> bool {
    played(state).0.saturating_add(u32::from(state.clock.rate)) >= at.0
}
