//! The camera of a conversation (`docs/specs/dialogue-presentation.md` "Shot solver", its first shot): it looks at the
//! person talked to, who stands in the middle of the picture, for a talk screen that keeps its middle clear.
//!
//! - **Third person:** [`TalkParams::distance`] before their eyes, on the line to the player's. Where the player would stand
//!   in between it swings round the person until their back is [`TalkParams::beside`] out of the way, to the side with more
//!   room. Somebody who cannot turn to the player (seated, at work) is shown from where their face is: at most
//!   [`TalkParams::face`] off the way they face. A wall holds it closer; closer than [`TalkParams::nearest`] on both sides it
//!   looks out of the player's own eyes.
//! - **First person** it stays in the player's eyes: the shell eases the look onto [`look_point`] instead.
//!
//! One shot for the whole talk: it holds its side, and takes another only once a wall was in the way for
//! [`TalkParams::grace_s`]. Presentation only; the player's look in third person is untouched.

use glam::{Quat, Vec3};
use sf_controller::GroundProbe;
use sf_controller::sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};
use sf_coords::WorldPos;

use crate::eye::knob;
use crate::{ArmCollision, CollisionParams, Look, smoothstep};

/// Whether a conversation turns the camera at all.
pub const ON: Def<bool> = def!(bool "camera.talk.on" = true)
    .help("While talking the camera shows the person talked to; off, it stays where it was")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);
knob!(/// Third person: from their eyes to the camera.
    DISTANCE_M, "camera.talk.distance_m" = 1.7, 0.6..5.0, Meters, "Talking, third person: how far the camera is from the other person's face");
knob!(/// Third person: how far the player's own middle stays from the line of sight.
    BESIDE_M, "camera.talk.beside_m" = 0.55, 0.0..1.5, Meters, "Talking, third person: how far the player stands beside the line of sight");
knob!(/// A wall may hold the camera this close, no closer.
    NEAREST_M, "camera.talk.nearest_m" = 1.0, 0.3..5.0, Meters, "Talking, third person: closest a wall may push the camera before the player's own eyes are used");
knob!(/// Under their eyes: the middle of the picture.
    BELOW_M, "camera.talk.below_m" = 0.25, -0.5..1.0, Meters, "Talking: how far under the other person's eyes the middle of the picture is");
knob!(/// Somebody who cannot turn: how far from straight before their face it may stand.
    FACE_DEG, "camera.talk.face_deg" = 50.0, 0.0..90.0, Degrees, "Talking, third person: how far beside the face of someone who cannot turn to you the camera may stand");
knob!(/// Someone further away is not framed (a voice across a hall).
    RANGE_M, "camera.talk.range_m" = 8.0, 1.0..50.0, Meters, "Talking: further away than this the camera stays where it was");
knob!(/// The ease in.
    IN_S, "camera.talk.in_s" = 0.6, 0.0..3.0, Seconds, "Time the camera takes to the other person when a talk begins");
knob!(/// And back.
    OUT_S, "camera.talk.out_s" = 0.45, 0.0..3.0, Seconds, "Time the camera takes back when a talk ends");
knob!(/// How long a wall may be in the way before another side is looked for.
    GRACE_S, "camera.talk.grace_s" = 0.5, 0.0..5.0, Seconds, "Talking: how long the camera may be blocked before it changes sides");
knob!(/// First person: the look onto them.
    LOOK_HALFLIFE_S, "camera.talk.look_halflife_s" = 0.12, 0.0..1.0, Seconds, "Talking, first person: half-life of the look's way onto the other person");

/// The talk camera's tunables, for the host to register.
pub const TUNABLES: &[&dyn AnyDef] = &[&ON, &DISTANCE_M, &BESIDE_M, &NEAREST_M, &BELOW_M, &FACE_DEG, &RANGE_M, &IN_S, &OUT_S, &GRACE_S, &LOOK_HALFLIFE_S];

/// Tuning for [`TalkRig`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TalkParams {
    pub on: bool,
    pub distance: f32,
    pub beside: f32,
    pub nearest: f32,
    pub below: f32,
    /// Radians.
    pub face: f32,
    pub range: f32,
    /// The ease in and out, seconds.
    pub ease_s: [f32; 2],
    pub grace_s: f32,
    pub look_halflife: f32,
}

impl Default for TalkParams {
    fn default() -> Self {
        Self::from_values(ON.default_value(), Def::default_value)
    }
}

impl TalkParams {
    /// The params with every number read through `read`.
    pub fn from_values(on: bool, read: impl Fn(&Def<f32>) -> f32) -> Self {
        Self {
            on,
            distance: read(&DISTANCE_M),
            beside: read(&BESIDE_M),
            nearest: read(&NEAREST_M),
            below: read(&BELOW_M),
            face: read(&FACE_DEG).to_radians(),
            range: read(&RANGE_M),
            ease_s: [read(&IN_S), read(&OUT_S)],
            grace_s: read(&GRACE_S),
            look_halflife: read(&LOOK_HALFLIFE_S),
        }
    }

    /// Whether two pairs of eyes are near enough for a shot.
    #[must_use]
    pub fn frames(&self, mine: WorldPos, theirs: WorldPos) -> bool {
        self.on && mine.delta_f32(theirs).length() <= self.range
    }
}

/// What the picture's middle is on.
#[must_use]
pub fn look_point(theirs: WorldPos, p: &TalkParams) -> WorldPos {
    theirs.offset(Vec3::NEG_Y * p.below)
}

/// The furthest it swings round the person: past it they would be seen from the side.
// tunables: const (geometry: the sine stays below 1 for a player closer than `beside`)
const MAX_SWING: f32 = 0.9;

/// Two sides whose room differs by less are the same: rounding does not choose.
// tunables: const (rounding of the sweep, not a look)
const SAME_ROOM_M: f32 = 1e-3;

/// Where the camera stands.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Stand {
    /// Before them, swung to this side of the player (1 or -1).
    Before(f32),
    /// Before the face they cannot turn, to this side of it.
    Face(f32),
    /// In the player's own eyes.
    Eyes,
}

/// The two pairs of eyes, seen from the other person's.
#[derive(Clone, Copy, Debug)]
struct Pair {
    /// To the player, level, and how far.
    to: Vec3,
    apart: f32,
    /// From the way they face to the player, radians about +Y; for somebody who cannot turn.
    off: Option<f32>,
}

impl Pair {
    /// `None`: the player stands on the very spot.
    fn new(mine: Vec3, facing: Option<Vec3>) -> Option<Self> {
        let flat = Vec3::new(mine.x, 0.0, mine.z);
        let to = flat.try_normalize()?;
        let off = facing.and_then(|f| Vec3::new(f.x, 0.0, f.z).try_normalize()).map(|f| f.cross(to).y.atan2(f.dot(to)));
        Some(Self { to, apart: flat.length(), off })
    }

    /// How far the camera turns round them, off the line to the player, to have the player out of the way.
    fn swing(&self, p: &TalkParams) -> f32 {
        // Nobody in between once the camera is this far before the player's face.
        let between = smoothstep((p.distance + p.beside - self.apart) / p.beside.max(1e-3));
        (p.beside / self.apart).min(MAX_SWING).asin() * between
    }

    /// From their eyes to the camera, before any wall.
    fn arm(&self, stand: Stand, p: &TalkParams) -> Option<Vec3> {
        let turn = match (stand, self.off) {
            (Stand::Before(side), _) => self.swing(p) * side,
            (Stand::Face(side), Some(off)) => {
                // The player on this side of the face: the camera stays between them and it.
                let room = if off * side > 0.0 { off.abs() - self.swing(p) } else { p.face };
                p.face.min(room) * side - off
            }
            (Stand::Face(_), None) | (Stand::Eyes, _) => return None,
        };
        Some(Quat::from_rotation_y(turn) * self.to * p.distance)
    }

    /// Whether the player is where the face cannot be seen from.
    fn behind(&self, p: &TalkParams) -> bool {
        self.off.is_some_and(|off| off.abs() > p.face)
    }

    /// The two places to stand, the better one first where both have the same room.
    fn stands(&self, p: &TalkParams) -> [Stand; 2] {
        match self.off {
            Some(off) if self.behind(p) => [Stand::Face(1.0_f32.copysign(off)), Stand::Face(-(1.0_f32.copysign(off)))],
            _ => [Stand::Before(1.0), Stand::Before(-1.0)],
        }
    }
}

/// One frame of the shot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TalkPose {
    pub eye: WorldPos,
    pub rotation: Quat,
    /// The camera is in the player's own eyes: their body must not be in the picture.
    pub own_eyes: bool,
}

/// The shot's frame-rate state (presentation); a talk begins with a new one.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TalkRig {
    stand: Option<Stand>,
    /// The way they face, as the shot has it.
    facing: Option<Vec3>,
    wall: ArmCollision,
    blocked_s: f32,
}

impl TalkRig {
    /// One frame of `dt` seconds in third person: `mine` and `theirs` are the two pairs of eyes (steady points over the feet,
    /// not the animated heads, or the picture would nod with them), `facing` the way they face if they cannot turn to the player.
    #[allow(clippy::too_many_arguments)] // The shot's inputs, each its own thing.
    pub fn update(
        &mut self,
        probe: &impl GroundProbe,
        mine: WorldPos,
        theirs: WorldPos,
        facing: Option<Vec3>,
        p: &TalkParams,
        wall: &CollisionParams,
        dt: f32,
    ) -> TalkPose {
        // Somebody who could not turn and now does: the shot stays where it is until the next choice.
        let turns = facing.is_none() && matches!(self.stand, Some(Stand::Face(_)));
        let shown = if turns && self.blocked_s <= p.grace_s { self.facing } else { facing };
        self.facing = shown;
        let pair = Pair::new(theirs.delta_f32(mine), shown);
        let arm = |stand: Stand| pair.and_then(|pair| pair.arm(stand, p));
        let room = |stand: Stand| arm(stand).map_or(0.0, |a| ArmCollision::new().update(probe, theirs, a, wall, 0.0).free);
        let [first, second] = pair.map_or([Stand::Eyes; 2], |pair| pair.stands(p));
        let nearest = p.nearest.min(p.distance);
        let held = match self.stand {
            _ if turns => false,
            Some(Stand::Before(_)) if pair.is_some_and(|pair| pair.behind(p)) => false,
            Some(stand @ (Stand::Before(_) | Stand::Face(_))) => room(stand) >= nearest,
            // From the own eyes back out only when there is room again.
            Some(Stand::Eyes) => room(first).max(room(second)) < nearest,
            None => false,
        };
        self.blocked_s = if held { 0.0 } else { self.blocked_s + dt };
        // While `turns`, a frame later: the choice wants the pair as it is now.
        if self.stand.is_none() || (self.blocked_s > p.grace_s && shown == facing) {
            let (a, b) = (room(first), room(second));
            self.stand = Some(if a.max(b) < nearest {
                Stand::Eyes
            } else if b > a + SAME_ROOM_M {
                second
            } else {
                first
            });
            self.wall.reset();
            self.blocked_s = 0.0;
        }
        let (eye, own_eyes) = self.stand.and_then(arm).map_or((mine, true), |a| (self.wall.update(probe, theirs, a, wall, dt).eye, false));
        let at = eye.delta_f32(look_point(theirs, p));
        TalkPose { eye, rotation: Look::from_dir(at.try_normalize().unwrap_or(Vec3::NEG_Z)).rotation(), own_eyes }
    }
}
