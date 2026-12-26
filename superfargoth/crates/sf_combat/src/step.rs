//! The combat step (combat.md "The per-tick pipeline", items 4-8): after `sf_action::step` and the
//! mover, per fixed tick: vitals (start and hit-window costs, regen), weapon sweeps, contact
//! order, outcomes, reactions and hit-stop. The gate (item 1) is [`gate`], read into
//! `Sense::refused` before the action step.

use std::collections::HashMap;

use glam::{Quat, Vec2, Vec3};
use serde::{Deserialize, Serialize};
use sf_action::{ActionOutput, ActionState, CharacterId, ClassSet, ClockTime, Forced, Mode, MovesetKey, Push, RATE_ONE, RuleKey, SlotKey, TICK_HZ, TagId, Tick};
use sf_anim::{JointTracks, SocketTrack};
use smallvec::SmallVec;

use crate::down::Defence;
use crate::difficulty::{AssistTuning, Assists, DifficultyRow, damage_scale, startup_rate};
use crate::fighter::{FightState, Fighter, Probe, Reload, SwingState};
use crate::hitstop::{HitStop, ticks};
use crate::packet::{DamageType, Dealt, StatusId};
use crate::poise::{PoiseResult, escalate};
use crate::react::{Side, Tier};
use crate::rules::{CombatRules, Contact, DefenderState, Paid, PoolDelta, RegenState, Swing};
use crate::shot::{ShotContact, planar};
use crate::shape::{HurtPose, HurtSet, HurtShape, PosedLimbs, SWEEP_STEPS, WeaponShape, closest_points, refine_min, sweep_steps};
use crate::sheet::{HitRow, HitSource, MoveSpec, Movesets};

/// Baked socket tracks by slot (`sf_anim::sample_socket_track` at load).
pub trait SocketSource {
    fn socket(&self, slot: SlotKey) -> Option<&SocketTrack>;

    /// The socket's furthest horizontal distance from the root over the slot's clip, m: the sweep's
    /// reach prefilter. `None` (the default) tests every defender.
    fn reach(&self, _slot: SlotKey) -> Option<f32> {
        None
    }

    /// The slot's baked hurt joint tracks, one per [`HurtSet::joints`] of the moveset's rig
    /// (character-shapes.md "Posing"). `None` (the default): the rig's rest pose.
    fn hurt(&self, _slot: SlotKey) -> Option<&JointTracks> {
        None
    }

    /// The per-limb hurt shapes of a moveset's rig (character-shapes.md S1). `None` (the default):
    /// the fighter's capsule ([`HurtShape`]).
    fn limbs(&self, _moveset: MovesetKey) -> Option<&HurtSet> {
        None
    }
}

impl<S: std::hash::BuildHasher> SocketSource for HashMap<SlotKey, SocketTrack, S> {
    fn socket(&self, slot: SlotKey) -> Option<&SocketTrack> {
        self.get(&slot)
    }
}

/// Socket tracks with their reach bound, computed once when a track is added (at load).
#[derive(Clone, Debug, Default)]
pub struct SocketTracks {
    tracks: HashMap<SlotKey, (SocketTrack, f32)>,
    hurt: HashMap<SlotKey, JointTracks>,
    limbs: HashMap<MovesetKey, HurtSet>,
}

impl SocketTracks {
    /// A slot's hurt joint tracks (insert them before [`Self::set_limbs`], which bounds them).
    pub fn insert_hurt(&mut self, slot: SlotKey, tracks: JointTracks) {
        self.hurt.insert(slot, tracks);
    }

    /// A moveset rig's limbs; their bound grows to hold every hurt track of the same joint count.
    pub fn set_limbs(&mut self, moveset: MovesetKey, mut set: HurtSet) {
        for t in self.hurt.values() {
            set.grow_bound(t);
        }
        self.limbs.insert(moveset, set);
    }

    /// One more rig's limbs with its own slots' tracks: only those widen its bound.
    pub fn insert_rig(&mut self, moveset: MovesetKey, mut set: HurtSet, tracks: impl IntoIterator<Item = (SlotKey, JointTracks)>) {
        for (slot, track) in tracks {
            set.grow_bound(&track);
            self.hurt.insert(slot, track);
        }
        self.limbs.insert(moveset, set);
    }

    pub fn insert(&mut self, slot: SlotKey, track: SocketTrack) {
        let reach = track.frames.iter().map(|f| Vec3::new(f.translation.x, 0.0, f.translation.z).length()).fold(0.0, f32::max);
        self.tracks.insert(slot, (track, reach));
    }

    pub fn len(&self) -> usize {
        self.tracks.len()
    }

    pub fn is_empty(&self) -> bool {
        self.tracks.is_empty()
    }
}

impl SocketSource for SocketTracks {
    fn socket(&self, slot: SlotKey) -> Option<&SocketTrack> {
        self.tracks.get(&slot).map(|(t, _)| t)
    }

    fn reach(&self, slot: SlotKey) -> Option<f32> {
        self.tracks.get(&slot).map(|&(_, r)| r)
    }

    fn hurt(&self, slot: SlotKey) -> Option<&JointTracks> {
        self.hurt.get(&slot)
    }

    fn limbs(&self, moveset: MovesetKey) -> Option<&HurtSet> {
        self.limbs.get(&moveset)
    }
}

/// A fighter's hurt joints in root space at its move's clock `t` (character-shapes.md "Posing"):
/// the playing slot's baked track, else the rig's rest pose. `None`: its moveset's rig has no
/// limbs. Gameplay (the sweep) and the debug drawing both pose through it.
pub fn hurt_pose<'s>(movesets: &Movesets, sockets: &'s dyn SocketSource, moveset: MovesetKey, mov: RuleKey, t: ClockTime, out: &mut HurtPose) -> Option<&'s HurtSet> {
    let set = sockets.limbs(moveset)?;
    out.clear();
    out.extend_from_slice(&set.rest);
    if let Some((slot, clip_t)) = movesets.spec(moveset, mov).and_then(|s| s.slot_at(t))
        && let Some(track) = sockets.hurt(slot).filter(|k| k.joints == set.joints.len())
    {
        track.sample_into(clip_t, out);
    }
    Some(set)
}

/// How far a move's blade can reach from the attacker's root this tick (horizontal, m): the
/// furthest socket over the move's slots, the blade's length and radius, and the root's travel
/// this tick. `None` when a slot has no bound.
fn reach_bound(sockets: &dyn SocketSource, spec: &MoveSpec, w: WeaponShape, body: &Body) -> Option<f32> {
    let mut socket = 0.0f32;
    for s in &spec.slots {
        socket = socket.max(sockets.reach(s.key)?);
    }
    Some(socket + w.a.length().max(w.b.length()) + w.radius + body.pos.distance(body.prev_pos))
}

/// Unit `u`'s blade point after its lean ([`crate::lean`]; root space).
fn bent(ctx: &CombatCtx<'_>, u: &Unit<'_>, point: Vec3, lean: f32) -> Vec3 {
    let hurt = &u.fighter.hurt;
    ctx.movesets.sheets.get(&u.fighter.moveset).and_then(|s| s.lean).map_or(point, |l| l.bend(point, lean, hurt.top.y + hurt.radius))
}

/// Item 4b: every fighter's lean ([`crate::lean`]) where its command points the swing, else toward its lock-on target, else
/// the swing's soft-aim one.
fn lean(ctx: &CombatCtx<'_>, units: &mut [Unit<'_>]) {
    #[allow(clippy::cast_precision_loss)]
    let step = ctx.lean.rate / TICK_HZ as f32;
    if step <= 0.0 || !(ctx.lean.to_target || ctx.lean.by_view) {
        for u in units.iter_mut() {
            u.fight.lean = crate::Lean::default();
        }
        return;
    }
    let wants: SmallVec<[f32; 16]> = (0..units.len()).map(|i| lean_want(ctx, units, i)).collect();
    for (u, want) in units.iter_mut().zip(wants) {
        u.fight.lean.want = want;
        u.fight.lean.advance(step);
    }
}

/// The lean unit `ai`'s swing goes to: where its command points it, each tick; else solved each tick until the first window
/// opens, then held to the end of the last.
fn lean_want(ctx: &CombatCtx<'_>, units: &[Unit<'_>], ai: usize) -> f32 {
    let u = &units[ai];
    let t1 = u.output.clock.1;
    let Some(sw) = u.fight.swing.as_ref().filter(|s| s.mov == u.action.mov && !u.fighter.dead()) else { return 0.0 };
    let Some(def) = ctx.movesets.sheets.get(&u.fighter.moveset).and_then(|s| s.lean) else { return 0.0 };
    let Some(spec) = ctx.movesets.spec(u.fighter.moveset, u.action.mov) else { return 0.0 };
    if spec.hits.iter().all(|h| t1 > h.end) {
        return 0.0;
    }
    if let Some(pitch) = u.swing_pitch.filter(|_| ctx.lean.by_view) {
        return def.pointed(pitch);
    }
    if !ctx.lean.to_target {
        return 0.0;
    }
    // Committed: held through the windows.
    if spec.hits.iter().any(|h| t1 >= h.start) {
        return u.fight.lean.want;
    }
    let chosen = u.action.lock.or(sw.aim).and_then(|t| units.iter().find(|d| d.fighter.id.0 == t.0));
    chosen.or_else(|| ahead(units, ai, def)).map_or(0.0, |d| solve_lean(ctx, u, spec, def, d))
}

/// The nearest living body ahead of unit `ai`, within its lean's `seek` and `cone`; one that fights before a bystander,
/// however near that one is.
fn ahead<'a, 'u>(units: &'a [Unit<'u>], ai: usize, def: crate::LeanDef) -> Option<&'a Unit<'u>> {
    let u = &units[ai];
    let facing = Quat::from_rotation_y(u.body.yaw) * Vec3::Z;
    let to = |d: &Unit<'_>| (d.body.pos - u.body.pos).with_y(0.0);
    units
        .iter()
        .enumerate()
        .filter(|&(i, d)| i != ai && !d.fighter.dead() && to(d).length() <= def.seek && to(d).dot(facing) >= to(d).length() * def.cone.to_radians().cos())
        .map(|(_, d)| d)
        .min_by(|a, b| b.fighter.hostile.cmp(&a.fighter.hostile).then(to(a).length_squared().total_cmp(&to(b).length_squared())))
}

/// The smallest lean with which `u`'s move `spec` meets the body of `d`: the blade over the hit windows, turned about
/// the trunk's pivot, against `d`'s hurt shape in the pose it has now, each blade pose where `d` will be by then if it goes on
/// as it goes now, no nearer than the two bodies let it ([`led`]). First with the lunge taken as done (`d` no further away than
/// the blade reaches): upright there is upright. A lean there is solved again for how far apart the two really will be, `u`'s
/// own way counted (a lunge that runs on through the window, or none at all), and that one is taken if it strikes. Nothing
/// strikes: the lean that comes closest with the lunge done.
fn solve_lean(ctx: &CombatCtx<'_>, u: &Unit<'_>, spec: &MoveSpec, def: crate::LeanDef, d: &Unit<'_>) -> f32 {
    let w = u.fighter.weapon;
    // The blade's two ends, and how long from now, s.
    let mut blades: SmallVec<[(Vec3, Vec3, f32); 32]> = SmallVec::new();
    for row in &spec.hits {
        for k in 0..LEAN_SAMPLES {
            let t = ClockTime(row.start.0 + (row.end.0.saturating_sub(row.start.0)) * k / (LEAN_SAMPLES - 1));
            if let Some((slot, clip_t)) = spec.slot_at(t)
                && let Some(track) = ctx.sockets.socket(slot)
            {
                let ahead = ClockTime(t.0.saturating_sub(u.output.clock.1.0)).secs();
                blades.push((track.point(clip_t, w.a), track.point(clip_t, w.b), ahead));
            }
        }
    }
    let flat = |v: Vec3| Vec3::new(v.x, 0.0, v.z).length();
    let reach = blades.iter().map(|(p, q, _)| flat(*p).max(flat(*q))).fold(0.0, f32::max);
    #[allow(clippy::cast_precision_loss)]
    let velocity = |b: &Body| Some((b.pos - b.prev_pos) * TICK_HZ as f32).filter(|v| v.length() < TELEPORT_MPS).unwrap_or_default();
    // A lunge goes along the ground; a stair under one's own feet is no jump.
    let (own, other) = (velocity(&u.body).with_y(0.0), velocity(&d.body));
    // Bodies meet at their movers' width, not at the slimmer hurt shapes'.
    let touch = (u.fighter.hurt.radius + d.fighter.hurt.radius) / HurtShape::RADIUS_SCALE;
    let facing = Quat::from_rotation_y(-u.body.yaw);
    // `d` in `u`'s root space, `ahead` seconds from now: with the lunge done, and as the two really go.
    let lunged = |ahead: f32| {
        let to = led(d.body.pos - u.body.pos, other * ahead, touch);
        (facing * to.with_y(0.0) * (reach / flat(to).max(1e-3)).min(1.0)).with_y(to.y)
    };
    let going = |ahead: f32| facing * led(d.body.pos - u.body.pos, (other - own) * ahead, touch);
    let yaw = d.body.yaw - u.body.yaw;
    // The limbs around `d`'s own feet: the blade comes to them.
    let posed = d.lying.map(PosedLimbs::from_slice).or_else(|| crate::posed_limbs(ctx.movesets, ctx.sockets, d.fighter, d.action.mov, d.output.clock.1));
    let limbs = posed.map(|mut limbs| {
        for (a, b, _) in &mut limbs {
            (*a, *b) = (crate::down::turned(yaw, *a), crate::down::turned(yaw, *b));
        }
        limbs
    });
    let gap = |p: Vec3, q: Vec3| match &limbs {
        Some(l) => HurtSet::nearest(l, p, q, w.radius).map_or(f32::INFINITY, |n| n.0),
        None => d.fighter.hurt.gap(Vec3::ZERO, yaw, p, q, w.radius),
    };
    let height = u.fighter.hurt.top.y + u.fighter.hurt.radius;
    let nearest = |at: &dyn Fn(f32) -> Vec3, lean: f32| {
        blades.iter().map(|&(p, q, ahead)| (p, q, at(ahead))).map(|(p, q, at)| gap(def.bend(p, lean, height) - at, def.bend(q, lean, height) - at)).fold(f32::INFINITY, f32::min)
    };
    let solve = |at: &dyn Fn(f32) -> Vec3| def.least(w.radius * LEAN_DEPTH, |lean| nearest(at, lean));
    let guess = solve(&lunged);
    if guess == 0.0 {
        return 0.0;
    }
    let real = solve(&going);
    if nearest(&going, real) <= 0.0 { real } else { guess }
}

/// Where a body at `from` (seen from another at the origin) is after it went on by `way`: at `touch` m between the two it is
/// stopped, and only the part of the way that leads past the other goes on. One that is nearer already comes no nearer.
fn led(from: Vec3, way: Vec3, touch: f32) -> Vec3 {
    let (p, v) = (Vec2::new(from.x, from.z), Vec2::new(way.x, way.z));
    let (dot, speed2) = (p.dot(v), v.length_squared());
    if dot >= 0.0 || speed2 <= 1e-12 {
        return from + way;
    }
    // The share of the way at which the distance is down to `touch`.
    let over = p.length_squared() - touch * touch;
    let root = dot * dot - speed2 * over;
    let share = if over <= 0.0 { 0.0 } else if root < 0.0 { 1.0 } else { ((-dot - root.sqrt()) / speed2).min(1.0) };
    let met = from + way * share;
    let out = Vec3::new(met.x, 0.0, met.z).normalize_or_zero();
    let left = (way * (1.0 - share)).with_y(0.0);
    met + left - out * left.dot(out).min(0.0)
}

/// A body that moved faster than this over the last tick was put there: its next place is not told from it, m/s.
// tunables: const (tells a teleport from a run, above any body's speed)
const TELEPORT_MPS: f32 = 30.0;
/// Blade poses tried per hit window by [`solve_lean`].
// tunables: const (sampling of a solver, not a feel value)
const LEAN_SAMPLES: u32 = 9;
/// How deep a blade has to go into the body, upright or leaned, a share of its radius: the target may still move a little.
// tunables: const (safety margin of a solver)
const LEAN_DEPTH: f32 = 1.0;

/// A hurt volume's horizontal extent around its root (the limbs' bound when the rig has them),
/// plus the root's travel this tick (m).
fn hurt_bound(hurt: &HurtShape, limbs: Option<&HurtSet>, lying: Option<&[(Vec3, Vec3, f32)]>, body: &Body) -> f32 {
    let flat = |v: Vec3| Vec3::new(v.x, 0.0, v.z).length();
    if let Some(l) = lying {
        return l.iter().map(|&(a, b, r)| flat(a).max(flat(b)) + r).fold(0.0, f32::max);
    }
    let extent = limbs.map_or_else(|| (flat(hurt.bottom).max(flat(hurt.top)) + hurt.radius).max(flat(hurt.head) + hurt.head_radius), |s| s.bound.2 * hurt.rig_scale);
    extent + body.pos.distance(body.prev_pos)
}

/// Shared, read-only inputs.
#[derive(Clone, Copy)]
pub struct CombatCtx<'a> {
    pub tick: Tick,
    pub movesets: &'a Movesets,
    pub sockets: &'a dyn SocketSource,
    /// The active difficulty row (C28): its damage scales apply to landed hits between a player
    /// character and a non-player, its `startup_rate` to a non-player's swings. `None`: neither.
    pub difficulty: Option<&'a DifficultyRow>,
    /// How strong the players' assists ([`Unit::assists`]) are.
    pub assist: AssistTuning,
    /// What struck someone in flight since the last step, in the bodies' frame.
    pub shots: &'a [ShotContact],
    /// Whether and how fast fighters lean into their swings ([`crate::lean`]); the default: never.
    pub lean: crate::LeanRules,
    /// Record each open hit row's blade sub-steps into [`CombatOutput::trails`] (debug drawing).
    pub trace: bool,
}

/// A body's pose after this tick's mover step and before it, in one local frame the shell picks
/// (positions relative to an anchor: `WorldPos` deltas, never `Entity`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Body {
    pub pos: Vec3,
    pub yaw: f32,
    pub prev_pos: Vec3,
    pub prev_yaw: f32,
}

impl Body {
    pub fn at(pos: Vec3, yaw: f32) -> Self {
        Self { pos, yaw, prev_pos: pos, prev_yaw: yaw }
    }

    /// The pose a share `f` of the way through the tick.
    pub fn lerp(&self, f: f32) -> (Vec3, f32) {
        let dyaw = (self.yaw - self.prev_yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
        (self.prev_pos.lerp(self.pos, f), self.prev_yaw + dyaw * f)
    }
}

/// One combatant this tick.
pub struct Unit<'a> {
    pub fighter: &'a mut Fighter,
    pub fight: &'a mut FightState,
    pub action: &'a mut ActionState,
    /// This tick's `sf_action::step` output.
    pub output: &'a ActionOutput,
    /// Where it is; one that [`Self::lying`] places: where it lies.
    pub body: Body,
    /// Its limbs around `body` while physics holds it ([`crate::Lying::limbs`]); `None`: its clip poses it.
    pub lying: Option<&'a [(Vec3, Vec3, f32)]>,
    /// This tick's [`sf_action::Command::swing_pitch`].
    pub swing_pitch: Option<f32>,
    /// A player character (the difficulty's damage scales, C28).
    pub player: bool,
    /// What a player character asked to be helped with; nothing for everybody else.
    pub assists: Assists,
    /// Whom its AI fights: the target its attacks were granted for. `None`: a player, or nobody.
    pub foe: Option<CharacterId>,
}

/// Whether a landed hit met a guard (C2b).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GuardResult {
    #[default]
    Unguarded,
    /// Guarded: the guard held (an `Additive` flinch, or the sheet's `guard_hit` reaction).
    Held,
    /// Guarded, and the guard broke (the forced guard-break reaction).
    Broken,
}

/// Presentation and gameplay messages, in contact order; a killing hit's `HitLanded` comes
/// right before its `Died` (C15).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum CombatEvent {
    /// `feel`: the hit feel weight class (C29), for the presentation lookup. `credit`: who gets
    /// the blame (crime, quests, AI): the attacker for a weapon hit (an environment contact names
    /// its pusher, C10). `damage` / `buildup`: the rules' `Outcome` packets (C12), for sound, VFX
    /// and the effects system.
    HitLanded {
        attacker: CharacterId,
        defender: CharacterId,
        hit: u8,
        point: Vec3,
        kind: TagId,
        tier: Tier,
        side: Side,
        guard: GuardResult,
        feel: TagId,
        credit: Option<CharacterId>,
        damage: Dealt<DamageType>,
        buildup: Dealt<StatusId>,
        /// The hurt region the blade met (`Contact::region`).
        region: Option<u8>,
        /// The rules' push on the defender's body, N·s (`Outcome::push`).
        #[serde(default)]
        push: f32,
        /// A shot's own note ([`crate::Shot::note`]); a blade has none.
        #[serde(default)]
        note: Option<TagId>,
        /// The launch a shot came from ([`crate::Shot::token`]); a blade has none.
        #[serde(default)]
        token: Option<u64>,
        /// `Outcome::raw`: the blow before the defender's guard, armour and resistances.
        #[serde(default)]
        raw: f32,
        /// `Outcome::absorbed`: what the armour alone took off.
        #[serde(default)]
        absorbed: f32,
    },
    /// A sweep touched a defender inside its i-frames: no landing, the pair stays unspent.
    Evaded { attacker: CharacterId, defender: CharacterId, hit: u8 },
    /// The rules said the contact doesn't land (the pair is spent).
    Missed { attacker: CharacterId, defender: CharacterId, hit: u8 },
    /// Health reached 0; `killer`: the killing hit's credit.
    Died { who: CharacterId, killer: Option<CharacterId> },
    /// An item-use move (C32): the host takes one piece of the item it offered (`spend`) and applies
    /// it to `who` (`apply`). By default one event at the sip with both; `combat.use.spend_on_start`
    /// splits it (spend on the start tick, apply at the sip).
    ItemUse { who: CharacterId, spend: bool, apply: bool },
    /// The item-use move ended before its sip (a forced reaction, death): nothing applies (C32).
    ItemUseCancelled { who: CharacterId },
    /// A casting move started: the host latches what it casts.
    CastStart { who: CharacterId },
    /// The casting move reached its release: the host casts it now.
    CastRelease { who: CharacterId },
    /// The casting move ended before its release (a forced reaction, death): nothing is cast.
    CastCancelled { who: CharacterId },
    /// A [`HitSource::Shot`] row's moment came: the host launches what leaves the hand. `mov`, `hit`: the row
    /// ([`crate::Shot::of`]); `strength`: how far it was drawn, 0..=1 (1 without a draw).
    ShotReleased { who: CharacterId, mov: RuleKey, hit: u8, strength: f32 },
    /// A swing ended with a hit row whose window opened and landed on no one, while a living
    /// fighter was near (diagnostics: the shell logs it; no gameplay reads it). `defender`: the
    /// one the blade came nearest. `blade`: where it was then ([`crate::Probe::blade`]).
    Whiff { attacker: CharacterId, defender: CharacterId, move_key: RuleKey, hit: u8, reason: WhiffReason, blade: Vec3 },
}

/// Why a hit row landed on no one ([`CombatEvent::Whiff`]).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum WhiffReason {
    /// The defender stood beyond the blade's reach in the window: feet-to-feet distance and the
    /// blade's reach from the attacker's feet plus the defender's hurt extent, m.
    OutOfReach { dist: f32, reach: f32 },
    /// The blade met the body only outside the hit window; `gap`: its closest surface gap inside
    /// the window, m.
    OutsideWindow { gap: f32 },
    /// The blade passed `gap` m from the nearest hurt shape (`shape`: its index in the defender's
    /// limb set, `None` the body capsule or head).
    Gap { gap: f32, shape: Option<u16> },
}

/// One open hit row's blade over one tick as the sweep tested it ([`CombatCtx::trace`]): the
/// sub-step segments in the step's frame, and the blade's radius.
#[derive(Clone, Debug, PartialEq)]
pub struct Trail {
    pub attacker: CharacterId,
    pub hit: u8,
    pub radius: f32,
    pub segments: Vec<(Vec3, Vec3)>,
}

#[derive(Clone, Debug, Default)]
pub struct CombatOutput {
    pub events: Vec<CombatEvent>,
    /// With [`CombatCtx::trace`]: this tick's swept blades.
    pub trails: Vec<Trail>,
}

/// The start gate (pipeline item 1): classes `who` may not start now, for `Sense::refused`. A
/// winded fighter (`FightState::winded`) may not sprint either.
pub fn gate<R: CombatRules + ?Sized>(rules: &R, who: &Fighter, fight: &FightState) -> ClassSet {
    if who.dead() {
        return ClassSet::LATCHABLE;
    }
    let mut s = ClassSet::EMPTY;
    for c in ClassSet::LATCHABLE.iter().filter(|&c| !rules.can_start(who, c)) {
        s.insert(c);
    }
    if fight.winded {
        s.insert(sf_action::ActionClass::Sprint);
    }
    // A launcher being loaded again: nothing of its draw's classes until it is done.
    fight.reloads.iter().filter(|r| r.moveset == who.moveset).fold(s, |s, r| s.union(r.classes))
}

struct Pending {
    attacker: usize,
    defender: usize,
    hit: u8,
    row: HitRow,
    point: Vec3,
    /// The defender's limb the blade met (`None`: its capsule).
    limb: Option<u16>,
}

/// Pipeline items 4-8 for every unit. Deterministic: units in slice order, contacts in
/// (attacker, hit row, sub-step, defender) order.
pub fn step<R: CombatRules + ?Sized>(ctx: &CombatCtx<'_>, units: &mut [Unit<'_>], rules: &R, out: &mut CombatOutput) {
    out.events.clear();
    out.trails.clear();
    let near: Vec<bool> = (0..units.len()).map(|i| hostile_near(units, i)).collect();
    for (u, near) in units.iter_mut().zip(near) {
        vitals(ctx, u, rules, near, out);
        crate::item_use::track(ctx, u, out);
    }
    lean(ctx, units);
    let (pending, probes) = sweep(ctx, units, &mut out.trails);
    for (ai, p) in probes {
        if let Some(sw) = units[ai].fight.swing.as_mut() {
            note_probe(sw, p);
        }
    }
    let mut stops: Vec<Option<HitStop>> = vec![None; units.len()];
    for p in pending {
        resolve(ctx, units, rules, &p, &mut stops, out);
    }
    for c in ctx.shots {
        if let Some(defender) = units.iter().position(|u| u.fighter.id == c.defender) {
            let attacker = units.iter().position(|u| u.fighter.id == c.shot.by.id);
            land(ctx, units, rules, &Blow::of_shot(c, attacker, defender), &mut stops, out);
        }
    }
    for (u, stop) in units.iter_mut().zip(stops) {
        match (stop, &mut u.fight.hit_stop) {
            (Some(s), h) => *h = Some(s),
            (None, Some(s)) => s.t = s.t.saturating_add(1),
            (None, None) => {}
        }
        if u.fight.hit_stop.is_some_and(HitStop::done) {
            u.fight.hit_stop = None;
        }
    }
    for i in 0..units.len() {
        let slowed = windup_rate(ctx, units, i);
        let u = &mut units[i];
        u.action.clock.rate = u.fight.hit_stop.map_or(RATE_ONE, HitStop::rate).min(slowed);
    }
}

/// The clock rate of unit `i`'s move by the difficulty and its target's assists ([`startup_rate`]): below one only for who is no player,
/// from the start of a swing to its first hit row. Its target is [`Unit::foe`].
fn windup_rate(ctx: &CombatCtx<'_>, units: &[Unit<'_>], i: usize) -> u16 {
    let u = &units[i];
    let Some(row) = ctx.difficulty.filter(|_| !u.player && !u.fighter.dead()) else { return RATE_ONE };
    if u.fight.swing.as_ref().is_none_or(|s| s.mov != u.action.mov) {
        return RATE_ONE;
    }
    let first = ctx.movesets.spec(u.fighter.moveset, u.action.mov).and_then(|m| m.hits.iter().map(|h| h.start).min());
    if first.is_none_or(|start| u.output.clock.1 >= start) {
        return RATE_ONE;
    }
    let target = u.foe.and_then(|t| units.iter().find(|d| d.player && d.fighter.id == t));
    startup_rate(row, target.map(|d| d.assists), &ctx.assist)
}

/// The strength of the draw that let go into `u`'s move; `None`: no draw's. `drawn`: the draw move played last tick and
/// how long.
fn let_loose(ctx: &CombatCtx<'_>, u: &Unit<'_>, drawn: Option<(RuleKey, ClockTime)>) -> Option<f32> {
    let of = |mov: &RuleKey| ctx.movesets.spec(u.fighter.moveset, *mov).and_then(|m| m.draw).filter(|d| d.loose == u.action.mov);
    if let Some((d, held)) = drawn.and_then(|(mov, held)| Some((of(&mov)?, held))) {
        return Some(d.strength(held));
    }
    let moves = &ctx.movesets.sheets.get(&u.fighter.moveset)?.moves.moves;
    let least = moves.values().filter_map(|m| m.draw).filter(|d| d.loose == u.action.mov).map(|d| d.strength(d.min));
    least.min_by(f32::total_cmp)
}

/// A shot left `u`'s move: the draws that let it loose are refused for their `reload`.
fn reload(ctx: &CombatCtx<'_>, u: &mut Unit<'_>) {
    let moveset = u.fighter.moveset;
    let Some(sheet) = ctx.movesets.sheets.get(&moveset) else { return };
    for (m, d) in sheet.moves.moves.values().filter_map(|m| Some((m, m.draw?))) {
        if d.loose == u.action.mov && d.reload > ClockTime::ZERO {
            u.fight.start_reload(Reload { moveset, classes: m.classes, left: d.reload, len: d.reload });
        }
    }
}

/// Item 4: a combat move start begins its swing and charges its start cost; an opening hit window
/// charges its row's stamina; a jump (a launch start) and sprinting cost the sheet's `costs` while
/// a hostile is `near`; regen while open (not in a combat move, or past its first `Cancel(Move)`;
/// never on a draining sprint tick), at the guarding rate throughout a guard move (C2b).
fn vitals<R: CombatRules + ?Sized>(ctx: &CombatCtx<'_>, u: &mut Unit<'_>, rules: &R, near: bool, out: &mut CombatOutput) {
    if u.fighter.dead() {
        end_swing(ctx, u, out);
        u.fight.draw = None;
        u.fight.regen_open = false;
        return;
    }
    let spec = ctx.movesets.spec(u.fighter.moveset, u.action.mov);
    let (t0, t1) = u.output.clock;
    // The draw this tick's move lets loose, held to the end of its last tick; one that nobody timed is the least draw.
    let drawn = u.fight.draw.take();
    let loosed = if u.output.started { let_loose(ctx, u, drawn) } else { None };
    let strength = loosed.unwrap_or(1.0);
    if spec.is_some_and(|s| s.draw.is_some()) {
        u.fight.draw = Some((u.action.mov, t1));
    }
    if u.output.started {
        end_swing(ctx, u, out);
        if let Some(spec) = spec.filter(|s| !s.classes.is_empty() || !s.hits.is_empty()) {
            let plan = rules.begin_swing(&Swing { attacker: u.fighter.id, move_key: u.action.mov, strength, candidates: &[] });
            let d = rules.cost(u.fighter, Paid::Start(spec.classes), spec.cost.max(0.0), plan.strength);
            pay(u.fighter, d);
            if !spec.hits.is_empty() {
                u.fight.swing = Some(SwingState { mov: u.action.mov, start: ctx.tick, plan, drawn: loosed.or(spec.drawn), landed: SmallVec::default(), charged: 0, aim: None, probes: SmallVec::default() });
            }
        }
    }
    let mut shot = false;
    if let (Some(sw), Some(spec)) = (&mut u.fight.swing, spec)
        && sw.mov == u.action.mov
    {
        for (i, row) in spec.hits.iter().enumerate() {
            let bit = 1u32 << i;
            if sw.charged & bit == 0 && t1 >= row.start {
                sw.charged |= bit;
                let paid = Paid::Swing { drawn: sw.drawn, luck: crate::rules::swing_luck(u.fighter.id, u.action.started) };
                let d = rules.cost(u.fighter, paid, row.stamina.max(0.0), sw.plan.strength);
                pay(u.fighter, d);
                if row.source == HitSource::Shot && sw.plan.connects {
                    let hit = u8::try_from(i).unwrap_or(u8::MAX);
                    out.events.push(CombatEvent::ShotReleased { who: u.fighter.id, mov: sw.mov, hit, strength: sw.plan.strength });
                    shot = true;
                }
            }
        }
    } else {
        end_swing(ctx, u, out);
    }
    if shot {
        reload(ctx, u);
    }
    u.fight.advance_reloads();
    // Jump and sprint cost stamina only while a hostile is near (calm-world movement is free, ER);
    // a sprinting tick drains instead of regenerating.
    let mut costs = ctx.movesets.sheets.get(&u.fighter.moveset).map(|s| s.costs).unwrap_or_default();
    // A heavy load makes moving cost more (inventory.md "Weight", INV7: the adapter's `MoveLimit`).
    let load = u.output.limit.stamina_scale.max(0.0);
    costs.jump *= load;
    costs.sprint_per_s *= load;
    if near && u.output.started && u.output.launch.is_some() && costs.jump > 0.0 {
        let d = rules.cost(u.fighter, Paid::Jump, costs.jump, 1.0);
        u.fighter.vitals.apply(d);
    }
    let sprinting = spec.is_none() && u.action.mode.mode == Mode::FreeRun && u.output.intent.desired_velocity != Vec3::ZERO;
    let draining = near && sprinting && costs.sprint_per_s > 0.0;
    if draining {
        #[allow(clippy::cast_precision_loss)]
        let d = rules.cost(u.fighter, Paid::Sprint, costs.sprint_per_s / TICK_HZ as f32, 1.0);
        u.fighter.vitals.apply(d);
    }
    let guarding = spec.is_some_and(|s| s.guard.is_some());
    let open = !draining && (guarding || spec.is_none_or(|s| t0 >= s.regen_from));
    u.fight.regen_open = open;
    if open {
        let d = rules.regen(u.fighter, if guarding { RegenState::Guarding } else { RegenState::Open });
        u.fighter.vitals.apply(d);
    }
    u.fight.update_winded(u.fighter.vitals.stamina);
    // Poise (C3a): regenerates `regen_delay` after the last poise damage, whatever the move.
    if let Some(p) = u.fighter.vitals.poise
        && p.cur < p.max
    {
        let delay = u32::from(ticks(u.fighter.poise.regen_delay));
        if u.fight.poise_hit.is_none_or(|t| ctx.tick.0.wrapping_sub(t.0) >= delay) {
            let d = rules.regen(u.fighter, RegenState::Poise);
            u.fighter.vitals.apply(d);
        }
    }
    if u.fight.poise_broken_until.is_some() && !u.fight.poise_broken(ctx.tick) {
        u.fight.poise_broken_until = None;
    }
}

/// Takes a cost; none touches nothing.
fn pay(who: &mut Fighter, d: PoolDelta) {
    if d != PoolDelta::ZERO {
        who.vitals.apply(d);
    }
}

/// Within this range of a living hostile fighter, sprinting and jumping cost stamina (m).
pub const HOSTILE_RANGE: f32 = 20.0;

/// Is a living hostile fighter other than unit `i` within [`HOSTILE_RANGE`]?
fn hostile_near(units: &[Unit<'_>], i: usize) -> bool {
    let at = units[i].body.pos;
    units
        .iter()
        .enumerate()
        .any(|(j, o)| j != i && o.fighter.hostile && !o.fighter.dead() && o.body.pos.distance_squared(at) <= HOSTILE_RANGE * HOSTILE_RANGE)
}

/// Defenders this far beyond the blade's reach still get a whiff probe (diagnostics only: the
/// whiff log names a fighter standing just out of reach, not one across the field).
// tunables: const (diagnostic log filter: decides which miss a log line names, never a hit)
const WHIFF_NEAR: f32 = 1.5;

/// The defender's hurt volume against the blade `p`-`q` (radius `r`) a share `f` of the way
/// through the tick (two phases with limbs, character-shapes.md "Design requirements" 1: the
/// bounding capsule, then each limb posed from its slot's baked track at the defender's own clock):
/// the surface gap (m, <= 0 touches), the limb it is nearest (`None`: the capsule, head or bound)
/// and, touching, the contact point.
fn hurt_test(ctx: &CombatCtx<'_>, d: &Unit<'_>, f: f32, p: Vec3, q: Vec3, r: f32) -> (f32, Option<u16>, Option<Vec3>) {
    let (pos, yaw) = d.body.lerp(f);
    if let Some(limbs) = d.lying {
        let within = |v: Vec3| crate::down::turned(-yaw, v - pos);
        return HurtSet::nearest(limbs, within(p), within(q), r).map_or((f32::INFINITY, None, None), |(g, i, at)| (g, Some(i), (g <= 0.0).then(|| pos + crate::down::turned(yaw, at))));
    }
    let Some(set) = ctx.sockets.limbs(d.fighter.moveset) else {
        let g = d.fighter.hurt.gap(pos, yaw, p, q, r);
        return (g, None, if g <= 0.0 { d.fighter.hurt.touch(pos, yaw, p, q, r) } else { None });
    };
    // A body larger or smaller than its rig: the blade is brought into the rig's size around the feet, the answer back out.
    let scale = d.fighter.hurt.rig_scale.max(1e-3);
    let (p, q, r) = ((p - pos) / scale, (q - pos) / scale, r / scale);
    let broad = set.bound_gap(Vec3::ZERO, p, q, r) * scale;
    if broad > 0.0 {
        return (broad, None, None);
    }
    let (t0, t1) = d.output.clock;
    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let t = ClockTime(t0.0 + (t1.0.saturating_sub(t0.0) as f32 * f).round() as u32);
    let mut pose = HurtPose::new();
    hurt_pose(ctx.movesets, ctx.sockets, d.fighter.moveset, d.action.mov, t, &mut pose);
    let mut limbs = PosedLimbs::new();
    set.pose(&pose, Vec3::ZERO, yaw, &mut limbs);
    HurtSet::nearest(&limbs, p, q, r).map_or((broad, None, None), |(g, i, point)| (g * scale, Some(i), (g <= 0.0).then_some(pos + point * scale)))
}

/// Farther than any gap inside one body's bound, m.
// tunables: const (maths: ranks a sample outside the bound behind every limb gap)
const OUTSIDE_BOUND: f32 = 1e3;

/// Whether approach `a` (gap m, limb) came nearer than `b`. A limb's gap is the body's own; the bound's (`None` on a body
/// with limbs) only says that the blade was still outside the space around it, so any limb gap beats it, however small it is.
/// A touch beats both.
fn nearer(a: (f32, Option<u16>), b: (f32, Option<u16>)) -> bool {
    let rank = |(g, shape): (f32, Option<u16>)| if g <= 0.0 { 0 } else if shape.is_some() { 1 } else { 2 };
    (rank(a), a.0) < (rank(b), b.0)
}

fn hurt_gap(ctx: &CombatCtx<'_>, d: &Unit<'_>, f: f32, p: Vec3, q: Vec3, r: f32) -> (f32, Option<u16>) {
    let (g, limb, _) = hurt_test(ctx, d, f, p, q, r);
    (g, limb)
}

/// Item 5: each open hit row in `(t0, t1]`, the blade at [`SWEEP_STEPS`] sub-steps or more
/// ([`sweep_steps`] of its ends' path over the tick) on the interpolated root poses, against every
/// other living unit's hurt shape, then refined around each defender's closest sub-step
/// ([`crate::shape::refine_min`]). The first touch of a `(row, defender)` pair not yet landed is a
/// contact. Beside the contacts: the closest approach to every defender near the blade (whiff
/// probes; outside the windows the blade at the tick's end) and, with [`CombatCtx::trace`], the
/// tested sub-steps.
fn sweep(ctx: &CombatCtx<'_>, units: &[Unit<'_>], trails: &mut Vec<Trail>) -> (Vec<Pending>, Vec<(usize, Probe)>) {
    let mut out = Swept { pending: Vec::new(), probes: Vec::new(), trails };
    for (ai, a) in units.iter().enumerate() {
        let Some(sw) = a.fight.swing.as_ref().filter(|s| s.plan.connects && s.mov == a.action.mov) else { continue };
        let Some(spec) = ctx.movesets.spec(a.fighter.moveset, sw.mov) else { continue };
        let (t0, t1) = a.output.clock;
        if t1 <= t0 || a.fighter.dead() || spec.hits.iter().all(|r| r.source == HitSource::Shot) {
            continue;
        }
        let w = a.fighter.weapon;
        // Reach prefilter: defenders whose hurt shape can't meet the blade this tick are skipped.
        // Bent forward, what the blade held high comes out ahead: at most the body's height times the lean's sine.
        let bend = a.fight.lean.now.abs().max(a.fight.lean.prev.abs()).sin() * (a.fighter.hurt.top.y + a.fighter.hurt.radius);
        let reach = reach_bound(ctx.sockets, spec, w, &a.body).map(|r| r + bend);
        // Per unit: (planar distance, reach + its hurt extent) for the living others near the blade.
        let near: Vec<Option<(f32, f32)>> = units
            .iter()
            .enumerate()
            .map(|(di, d)| {
                if di == ai || d.fighter.dead() {
                    return None;
                }
                let dist = Vec3::new(d.body.pos.x - a.body.pos.x, 0.0, d.body.pos.z - a.body.pos.z).length();
                let bound = reach.map_or(f32::INFINITY, |r| r + hurt_bound(&d.fighter.hurt, ctx.sockets.limbs(d.fighter.moveset), d.lying, &d.body));
                (dist <= bound + WHIFF_NEAR).then_some((dist, bound))
            })
            .collect();
        let in_reach = near.iter().map(|n| n.is_some_and(|(dist, bound)| dist <= bound)).collect();
        let attack = Attack { ctx, units, ai, spec, sw, w, near, in_reach, t0, t1 };
        if spec.hits.iter().all(|row| t1 < row.start || t0 >= row.end) {
            attack.outside(&mut out);
            continue;
        }
        for (n, row) in spec.hits.iter().enumerate().filter(|(_, r)| r.source == HitSource::Blade) {
            attack.row(n, row, &mut out);
        }
    }
    (out.pending, out.probes)
}

/// What the sweep found this tick.
struct Swept<'t> {
    pending: Vec<Pending>,
    probes: Vec<(usize, Probe)>,
    trails: &'t mut Vec<Trail>,
}

/// One attacker's swing this tick, against every unit.
struct Attack<'s, 'c, 'u> {
    ctx: &'s CombatCtx<'c>,
    units: &'s [Unit<'u>],
    ai: usize,
    spec: &'s MoveSpec,
    sw: &'s SwingState,
    w: WeaponShape,
    near: Vec<Option<(f32, f32)>>,
    in_reach: Vec<bool>,
    t0: ClockTime,
    t1: ClockTime,
}

impl Attack<'_, '_, '_> {
    fn probe(&self, hit: u8, di: usize, gap: f32, shape: Option<u16>, blade: Option<(Vec3, Vec3, f32)>) -> (usize, Probe) {
        let (dist, reach) = self.near[di].unwrap_or((f32::INFINITY, f32::INFINITY));
        let blade = blade.map_or(Vec3::ZERO, |b| self.blade_from(di, b));
        (self.ai, Probe { hit, defender: self.units[di].fighter.id, gap, shape, dist, reach, blade })
    }

    /// [`Probe::blade`] of the blade `p`-`q` a share `f` through the tick: its point nearest the defender's upright axis.
    fn blade_from(&self, di: usize, (p, q, f): (Vec3, Vec3, f32)) -> Vec3 {
        let (a, d) = (&self.units[self.ai], &self.units[di]);
        let (feet, yaw) = d.body.lerp(f);
        let rot = Quat::from_rotation_y(yaw);
        let (on, _) = closest_points(p, q, feet + rot * d.fighter.hurt.bottom, feet + rot * d.fighter.hurt.top);
        let to = feet - a.body.lerp(f).0;
        Quat::from_rotation_y(-to.x.atan2(to.z)) * (on - feet)
    }

    /// Outside the windows: the blade at the tick's end, for the "met the body only outside the
    /// window" whiff reason.
    fn outside(&self, out: &mut Swept<'_>) {
        let a = &self.units[self.ai];
        let Some((slot, clip_t)) = self.spec.slot_at(self.t1) else { return };
        let Some(track) = self.ctx.sockets.socket(slot) else { return };
        let rot = Quat::from_rotation_y(a.body.yaw);
        let at = |on: Vec3| a.body.pos + rot * bent(self.ctx, a, track.point(clip_t, on), a.fight.lean.now);
        let (p, q) = (at(self.w.a), at(self.w.b));
        for (di, d) in self.units.iter().enumerate().filter(|&(di, _)| self.in_reach[di]) {
            let (g, shape) = hurt_gap(self.ctx, d, 1.0, p, q, self.w.radius);
            out.probes.push(self.probe(Probe::OUTSIDE, di, g, shape, Some((p, q, 1.0))));
        }
    }

    /// The blade in world space at sub-step `s` (0..=1 over `lo..=hi`) and its tick fraction.
    fn blade(&self, (lo, hi): (u32, u32), s: f32) -> Option<(Vec3, Vec3, f32)> {
        let a = &self.units[self.ai];
        #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let t = ClockTime(lo + ((hi - lo) as f32 * s).round() as u32);
        #[allow(clippy::cast_precision_loss)]
        let f = (t.0 - self.t0.0) as f32 / (self.t1.0 - self.t0.0) as f32;
        let (slot, clip_t) = self.spec.slot_at(t)?;
        let track = self.ctx.sockets.socket(slot)?;
        let (pos, yaw) = a.body.lerp(f);
        let rot = Quat::from_rotation_y(yaw);
        let at = |on: Vec3| pos + rot * bent(self.ctx, a, track.point(clip_t, on), a.fight.lean.at(f));
        Some((at(self.w.a), at(self.w.b), f))
    }

    /// Hit row `n` if its window overlaps the tick: sub-steps, then a refinement per defender
    /// none of them touched.
    fn row(&self, n: usize, row: &HitRow, out: &mut Swept<'_>) {
        let (t0, t1, w, units) = (self.t0, self.t1, self.w, self.units);
        let span = (t0.0.max(row.start.0), t1.0.min(row.end.0));
        if t1 < row.start || t0 >= row.end || span.0 > span.1 {
            return;
        }
        let hit = u8::try_from(n).unwrap_or(u8::MAX);
        let open = |di: usize, d: &Unit<'_>| self.in_reach[di] && !self.sw.landed.iter().any(|&(h, id)| h == hit && id == d.fighter.id);
        // Out of reach this tick: a probe each, no sweep.
        for di in (0..units.len()).filter(|&di| self.near[di].is_some() && !self.in_reach[di]) {
            out.probes.push(self.probe(hit, di, f32::INFINITY, None, None));
        }
        if !units.iter().enumerate().any(|(di, d)| open(di, d)) {
            return;
        }
        let blade = |s: f32| self.blade(span, s);
        // Sub-steps: the blade ends' path over the floor's sub-steps sets how many (BG-124: a fast
        // blade moved more than its radius between five and grazed past a body).
        let mut path = (0.0f32, 0.0f32);
        let mut last: Option<(Vec3, Vec3)> = None;
        for k in 0..SWEEP_STEPS {
            #[allow(clippy::cast_precision_loss)]
            let Some((p, q, _)) = blade(k as f32 / (SWEEP_STEPS - 1) as f32) else { continue };
            if let Some((lp, lq)) = last {
                path = (path.0 + p.distance(lp), path.1 + q.distance(lq));
            }
            last = Some((p, q));
        }
        let steps = sweep_steps(path.0.max(path.1), w.radius);
        let mut found: Vec<usize> = Vec::new();
        // Per defender, the sub-step where the blade came closest without touching: (gap m, k, shape).
        let mut closest: Vec<(f32, usize, Option<u16>)> = vec![(f32::INFINITY, 0, None); units.len()];
        let mut trail = self.ctx.trace.then(|| Trail { attacker: units[self.ai].fighter.id, hit, radius: w.radius, segments: Vec::with_capacity(steps) });
        #[allow(clippy::cast_precision_loss)]
        let spacing = 1.0 / (steps - 1) as f32;
        for k in 0..steps {
            #[allow(clippy::cast_precision_loss)]
            let Some((p, q, f)) = blade(k as f32 * spacing) else { continue };
            if let Some(t) = &mut trail {
                t.segments.push((p, q));
            }
            for (di, d) in units.iter().enumerate() {
                if !open(di, d) || found.contains(&di) {
                    continue;
                }
                match hurt_test(self.ctx, d, f, p, q, w.radius) {
                    (_, limb, Some(point)) => {
                        found.push(di);
                        out.pending.push(Pending { attacker: self.ai, defender: di, hit, row: *row, point, limb });
                    }
                    (g, shape, None) if nearer((g, shape), (closest[di].0, closest[di].2)) => closest[di] = (g, k, shape),
                    _ => {}
                }
            }
        }
        out.trails.extend(trail);
        // A graze between two sub-steps (BG-124: the blade's tip at full extension dips a few mm
        // into a body and back out between two samples): the gap's minimum around the closest
        // sub-step, by ternary search over its two neighbouring intervals.
        for (di, d) in units.iter().enumerate() {
            if found.contains(&di) {
                out.probes.push(self.probe(hit, di, 0.0, None, None));
                continue;
            }
            let (g, k, shape) = closest[di];
            if !g.is_finite() || !open(di, d) {
                continue;
            }
            // Near a limb, a sample outside the bound is no approach: farther than any limb's gap.
            let gap_at = |s: f32| {
                blade(s).map_or(f32::INFINITY, |(p, q, f)| match hurt_gap(self.ctx, d, f, p, q, w.radius) {
                    (g, None) if g > 0.0 && shape.is_some() => g + OUTSIDE_BOUND,
                    (g, _) => g,
                })
            };
            #[allow(clippy::cast_precision_loss)]
            let s = refine_min(gap_at, ((k as f32) - 1.0).max(0.0) * spacing, ((k as f32 + 1.0) * spacing).min(1.0));
            let Some((p, q, f)) = blade(s) else { continue };
            match hurt_test(self.ctx, d, f, p, q, w.radius) {
                (_, limb, Some(point)) => {
                    out.pending.push(Pending { attacker: self.ai, defender: di, hit, row: *row, point, limb });
                    out.probes.push(self.probe(hit, di, 0.0, None, None));
                }
                (rg, rshape, None) => {
                    let (g, shape) = if nearer((rg, rshape), (g, shape)) { (rg, rshape) } else { (g, shape) };
                    out.probes.push(self.probe(hit, di, g, shape, Some((p, q, f))));
                }
            }
        }
    }
}

/// Keeps a swing's closest approach per `(hit row, defender)`.
fn note_probe(sw: &mut SwingState, p: Probe) {
    let Some(old) = sw.probes.iter_mut().find(|o| o.hit == p.hit && o.defender == p.defender) else {
        sw.probes.push(p);
        return;
    };
    if nearer((p.gap, p.shape), (old.gap, old.shape)) || (!old.gap.is_finite() && !p.gap.is_finite() && p.dist - p.reach < old.dist - old.reach) {
        *old = p;
    }
}

/// The swing ends (a new move, a forced reaction, death): every hit row whose window opened and
/// landed on no one, with a fighter near, is a [`CombatEvent::Whiff`] naming the nearest one and
/// why. A row whose blade touched someone without landing (i-frames) is no whiff.
fn end_swing(ctx: &CombatCtx<'_>, u: &mut Unit<'_>, out: &mut CombatOutput) {
    let Some(sw) = u.fight.swing.take() else { return };
    let Some(spec) = ctx.movesets.spec(u.fighter.moveset, sw.mov) else { return };
    if !sw.plan.connects {
        return;
    }
    // Finite gaps first (nearest), then the out-of-reach ones by how far beyond reach.
    let key = |p: &Probe| if p.gap.is_finite() { p.gap } else { 1e3 + p.dist - p.reach };
    for n in 0..spec.hits.len().min(32) {
        let hit = u8::try_from(n).unwrap_or(u8::MAX);
        if sw.charged & (1 << n) == 0 || sw.landed.iter().any(|&(h, _)| h == hit) {
            continue;
        }
        // Nobody within `WHIFF_NEAR` of the blade (or of its reach): a swing at the air.
        let Some(best) = sw.probes.iter().filter(|p| p.hit == hit && (p.gap <= WHIFF_NEAR || !p.gap.is_finite())).min_by(|a, b| key(a).total_cmp(&key(b))) else { continue };
        if best.gap <= 0.0 {
            continue;
        }
        let outside = sw.probes.iter().find(|p| p.hit == Probe::OUTSIDE && p.defender == best.defender).map_or(f32::INFINITY, |p| p.gap);
        let reason = if !best.gap.is_finite() {
            WhiffReason::OutOfReach { dist: best.dist, reach: best.reach }
        } else if outside <= 0.0 {
            WhiffReason::OutsideWindow { gap: best.gap }
        } else {
            WhiffReason::Gap { gap: best.gap, shape: best.shape }
        };
        out.events.push(CombatEvent::Whiff { attacker: u.fighter.id, defender: best.defender, move_key: sw.mov, hit, reason, blade: best.blade });
    }
}

/// The hurt region of a defender's limb (`None`: no limb, its capsule).
fn region_of(ctx: &CombatCtx<'_>, moveset: MovesetKey, limb: Option<u16>) -> Option<u8> {
    ctx.sockets.limbs(moveset)?.limbs.get(usize::from(limb?)).map(|l| l.region)
}

/// The difficulty's damage scale (C28) on a contact's health damage and its packet: after the
/// rules, so every rules set (classic included) gets it; between a player and a non-player only. `raw` and `absorbed`
/// stay the rules' own: gear does not wear faster on a harder setting.
fn scale_by_difficulty(outcome: &mut crate::rules::Outcome, row: Option<&DifficultyRow>, attacker_player: bool, defender_player: bool) {
    let Some(row) = row else { return };
    let scale = damage_scale(row, attacker_player, defender_player);
    outcome.defender.health *= scale;
    for (_, v) in &mut outcome.damage {
        *v *= scale;
    }
}

/// What one contact lands with, a blade's or a shot's.
struct Blow {
    /// The attacker as it struck (a shot: as it let go).
    by: Fighter,
    /// The attacker's unit, while it is still here.
    attacker: Option<usize>,
    defender: usize,
    player: bool,
    credit: Option<CharacterId>,
    move_key: RuleKey,
    hit: u8,
    strength: f32,
    /// [`Contact::luck`]: the swing's; 0 for a shot, whose numbers are fixed already.
    luck: f32,
    drawn: Option<f32>,
    shot: Option<crate::ShotPower>,
    row: HitRow,
    point: Vec3,
    limb: Option<u16>,
    /// Planar unit direction the blow travels in.
    direction: Vec3,
    /// The sheet's hit feel class and hit-stop ease.
    feel: TagId,
    ease: f32,
    note: Option<TagId>,
    token: Option<u64>,
    /// A blade: the attacker freezes with its victim and spends the `(row, defender)` pair.
    blade: bool,
}

impl Blow {
    fn of_shot(c: &ShotContact, attacker: Option<usize>, defender: usize) -> Self {
        let s = &c.shot;
        Self {
            by: s.by.clone(),
            attacker,
            defender,
            player: s.player,
            credit: s.credit,
            move_key: s.mov,
            hit: s.hit,
            strength: s.strength,
            luck: 0.0,
            drawn: Some(s.strength),
            shot: Some(s.power),
            row: s.row,
            point: c.point,
            limb: None,
            direction: planar(c.direction),
            feel: s.feel,
            ease: s.ease,
            note: s.note,
            token: s.token,
            blade: false,
        }
    }
}

/// A blade's contact: dead -> skip; open i-frames -> no landing, pair unspent; else it lands ([`land`]). A shot
/// passed the defender's i-frames in flight.
fn resolve<R: CombatRules + ?Sized>(
    ctx: &CombatCtx<'_>,
    units: &mut [Unit<'_>],
    rules: &R,
    p: &Pending,
    stops: &mut [Option<HitStop>],
    out: &mut CombatOutput,
) {
    let (a, d) = (&units[p.attacker], &units[p.defender]);
    let (aid, did) = (a.fighter.id, d.fighter.id);
    if d.fighter.dead() || a.fighter.dead() {
        return;
    }
    if ctx.movesets.defence(d.fighter.moveset, d.action.mov, d.output.clock.1, p.row.flags, d.player) == Defence::Evading {
        out.events.push(CombatEvent::Evaded { attacker: aid, defender: did, hit: p.hit });
        return;
    }
    let Some(sw) = a.fight.swing.as_ref() else { return };
    let sheet = ctx.movesets.sheets.get(&a.fighter.moveset);
    let blow = Blow {
        by: a.fighter.clone(),
        attacker: Some(p.attacker),
        defender: p.defender,
        player: a.player,
        credit: Some(aid),
        move_key: sw.mov,
        hit: p.hit,
        strength: sw.plan.strength,
        luck: crate::rules::swing_luck(aid, a.action.started),
        drawn: sw.drawn,
        shot: None,
        row: p.row,
        point: p.point,
        limb: p.limb,
        direction: planar(d.body.pos - a.body.pos),
        feel: sheet.map_or(crate::feel::MEDIUM, |s| s.feel),
        ease: sheet.map_or(0.0, |s| s.hit_stop.ease),
        note: None,
        token: None,
        blade: true,
    };
    land(ctx, units, rules, &blow, stops, out);
}

/// Items 6-8 for one contact that reached a body: a raised guard with the blow in its arc -> `guarded` (C2b: the
/// guard move's `raise` time before this tick, the arc around the defender's facing against the blow's direction); then
/// the rules, pools, tier and side, death, the forced reaction and hit-stop, on both sides for a blade and on the victim
/// alone for a shot. A guarded hit ([`crate::Outcome::guarded`]) plays the guard reaction: held, tier `Additive` and the
/// sheet's `guard_hit` move if any (the guard stays up otherwise); broken, the sheet's `guard_break` move (else the
/// `Large` reaction), tier `Large`. The defender's `min_tier` clamps unguarded hits only. One that lies ([`Defence::Lying`]) loses
/// health and may die of it; nothing else happens to it: no reaction, no poise.
#[allow(clippy::too_many_lines)]
fn land<R: CombatRules + ?Sized>(
    ctx: &CombatCtx<'_>,
    units: &mut [Unit<'_>],
    rules: &R,
    p: &Blow,
    stops: &mut [Option<HitStop>],
    out: &mut CombatOutput,
) {
    let d = &units[p.defender];
    let (aid, did) = (p.by.id, d.fighter.id);
    if d.fighter.dead() {
        return;
    }
    let dspec = ctx.movesets.spec(d.fighter.moveset, d.action.mov);
    let lying = ctx.movesets.defence(d.fighter.moveset, d.action.mov, d.output.clock.1, p.row.flags, d.player) == Defence::Lying;
    let toward = p.direction;
    let side = Side::of(d.body.yaw, -toward);
    let in_reaction = dspec.is_some_and(|s| s.category == sf_action::Category::Forced);
    let facing = Vec3::new(d.body.yaw.sin(), 0.0, d.body.yaw.cos());
    let guarded = dspec.and_then(|s| s.guard).is_some_and(|g| g.covers(d.output.clock.0, facing.dot(-toward)));
    let armor = dspec.map_or(1.0, |s| s.armor_at(d.output.clock.1));
    let will = d.output.intent.desired_velocity;
    let moving = Vec2::new(will.dot(Vec3::new(-facing.z, 0.0, facing.x)), will.dot(facing));
    let swinging = d.fight.swing.as_ref().is_some_and(|s| s.mov == d.action.mov);
    let down = dspec.is_some_and(|s| s.down);
    let contact = Contact {
        attacker: aid,
        defender: did,
        move_key: p.move_key,
        hit: p.hit,
        strength: p.strength,
        kind: p.row.kind,
        mv: p.row.mv,
        damage: p.row.damage,
        poise: p.row.poise.unwrap_or(p.row.mv * ctx.movesets.poise.per_mv),
        armor,
        flags: p.row.flags,
        guard_damage: p.row.guard_damage,
        point: p.point,
        region: region_of(ctx, d.fighter.moveset, p.limb),
        direction: toward,
        side,
        defender_state: DefenderState { guarded, in_reaction, poise_broken: d.fight.poise_broken(ctx.tick), down, swinging, moving, ..DefenderState::default() },
        luck: p.luck,
        drawn: p.drawn,
        facing,
        shot: p.shot,
    };
    let mut outcome = rules.resolve_contact(&contact, &p.by, d.fighter);
    scale_by_difficulty(&mut outcome, ctx.difficulty.filter(|_| !rules.own_difficulty()), p.player, d.player);
    if let Some(a) = p.attacker.map(|i| &mut units[i]) {
        if let Some(sw) = a.fight.swing.as_mut().filter(|_| p.blade) {
            sw.landed.push((p.hit, did));
        }
        if !a.fighter.dead() {
            if a.fight.keeps_health {
                outcome.attacker.health = outcome.attacker.health.max(0.0);
            }
            a.fighter.vitals.apply(outcome.attacker);
        }
    }
    if !outcome.landed {
        out.events.push(CombatEvent::Missed { attacker: aid, defender: did, hit: p.hit });
        return;
    }
    if lying {
        outcome.defender.poise = 0.0;
    }
    let victim = &mut units[p.defender];
    let poise_before = victim.fighter.vitals.poise;
    if victim.fight.keeps_health {
        outcome.defender.health = outcome.defender.health.max(0.0);
    }
    victim.fighter.vitals.apply(outcome.defender);
    let guard = match (outcome.guarded, outcome.guard_break) {
        (false, _) => GuardResult::Unguarded,
        (true, false) => GuardResult::Held,
        (true, true) => GuardResult::Broken,
    };
    // Poise (C3a): an unguarded hit flinches while the pool holds and escalates when it breaks
    // (the pool refills, the fighter stays poise-broken); no pool: the row's tier.
    let poise_damage = (-outcome.defender.poise).max(0.0);
    if poise_damage > 0.0 {
        victim.fight.poise_hit = Some(ctx.tick);
    }
    let poise = if lying { PoiseResult::Held } else { escalate(poise_before, poise_damage, p.row.tier, victim.fighter.min_tier, &victim.fighter.poise, &ctx.movesets.poise) };
    if guard == GuardResult::Unguarded
        && matches!(poise, PoiseResult::Broken(_))
        && let Some(pool) = &mut victim.fighter.vitals.poise
    {
        pool.cur = pool.max;
        victim.fight.poise_broken_until = Some(Tick(ctx.tick.0.wrapping_add(u32::from(ticks(ctx.movesets.poise.broken_s)))));
    }
    let mut tier = match guard {
        _ if lying => Tier::Additive,
        GuardResult::Unguarded => outcome.tier_hint.map_or_else(|| poise.tier(), |h| h.max(victim.fighter.min_tier)),
        GuardResult::Held => outcome.tier_hint.unwrap_or(Tier::Additive),
        GuardResult::Broken => outcome.tier_hint.unwrap_or(Tier::Large),
    };
    let killed = victim.fighter.dead();
    if killed {
        tier = Tier::Death;
    }
    let reactions = ctx.movesets.sheets.get(&victim.fighter.moveset).map(|s| &s.reactions);
    let rule = reactions.filter(|_| killed || !lying).and_then(|r| match guard {
        GuardResult::Held if !killed => r.guard_hit,
        GuardResult::Broken if !killed => r.guard_break.or_else(|| r.lookup(tier, side)),
        _ => r.lookup(tier, side),
    });
    if let Some(rule) = rule {
        victim.action.forced = Some(Forced { rule, side: side.index() });
        // A knockdown or death reaction under physics (C2c) takes the blow along.
        victim.action.push = Some(Push { point: p.point - victim.body.pos, direction: toward, strength: p.row.mv, terminal: killed });
    }
    // Hit feel (C29): the hold by the attacker's weight class and the tier, never the material.
    let feel = outcome.feel.unwrap_or(p.feel);
    let hold = ctx.movesets.feel.hit_stop(p.row.stop, feel, tier, guard != GuardResult::Unguarded);
    let stop = HitStop::new(hold, p.ease);
    if !stop.is_empty() {
        if let Some(a) = p.attacker.filter(|_| p.blade) {
            stops[a] = Some(stop);
        }
        stops[p.defender] = Some(stop);
    }
    let credit = p.credit;
    let (damage, buildup) = (Dealt::from_packet(&outcome.damage), Dealt::from_packet(&outcome.buildup));
    out.events.push(CombatEvent::HitLanded { attacker: aid, defender: did, hit: p.hit, point: p.point, kind: p.row.kind, tier, side, guard, feel, credit, damage, buildup, region: contact.region, push: outcome.push, raw: outcome.raw, absorbed: outcome.absorbed, note: p.note, token: p.token });
    if killed {
        out.events.push(CombatEvent::Died { who: did, killer: credit });
    }
}
