//! The combat step (combat.md "The per-tick pipeline", items 4-8): after `sf_action::step` and the
//! mover, per fixed tick: vitals (start and hit-window costs, regen), weapon sweeps, contact
//! order, outcomes, reactions and hit-stop. The gate (item 1) is [`gate`], read into
//! `Sense::refused` before the action step.

use std::collections::HashMap;

use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};
use sf_action::{ActionOutput, ActionState, CharacterId, ClassSet, ClockTime, Forced, Mode, Push, RATE_ONE, SlotKey, TICK_HZ, TagId, Tick};
use sf_anim::SocketTrack;
use smallvec::SmallVec;

use crate::difficulty::{DifficultyRow, damage_scale};
use crate::fighter::{FightState, Fighter, SwingState};
use crate::hitstop::{HitStop, ticks};
use crate::packet::{DamageType, Dealt, StatusId};
use crate::poise::{PoiseResult, escalate};
use crate::react::{Side, Tier};
use crate::rules::{CombatRules, Contact, DefenderState, RegenState, Swing};
use crate::shape::{HurtShape, SWEEP_STEPS, WeaponShape, refine_min, sweep_steps};
use crate::sheet::{HitRow, MoveSpec, Movesets};

/// Baked socket tracks by slot (`sf_anim::sample_socket_track` at load).
pub trait SocketSource {
    fn socket(&self, slot: SlotKey) -> Option<&SocketTrack>;

    /// The socket's furthest horizontal distance from the root over the slot's clip, m: the sweep's
    /// reach prefilter. `None` (the default) tests every defender.
    fn reach(&self, _slot: SlotKey) -> Option<f32> {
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
}

impl SocketTracks {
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

/// A hurt shape's horizontal extent around its root, plus the root's travel this tick (m).
fn hurt_bound(hurt: &HurtShape, body: &Body) -> f32 {
    let flat = |v: Vec3| Vec3::new(v.x, 0.0, v.z).length();
    (flat(hurt.bottom).max(flat(hurt.top)) + hurt.radius).max(flat(hurt.head) + hurt.head_radius) + body.pos.distance(body.prev_pos)
}

/// Shared, read-only inputs.
#[derive(Clone, Copy)]
pub struct CombatCtx<'a> {
    pub tick: Tick,
    pub movesets: &'a Movesets,
    pub sockets: &'a dyn SocketSource,
    /// The active difficulty row (C28): its damage scales apply to landed hits between a player
    /// character and a non-player. `None`: no scaling.
    pub difficulty: Option<&'a DifficultyRow>,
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
    pub body: Body,
    /// A player character (the difficulty's damage scales, C28).
    pub player: bool,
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
}

#[derive(Clone, Debug, Default)]
pub struct CombatOutput {
    pub events: Vec<CombatEvent>,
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
    s
}

struct Pending {
    attacker: usize,
    defender: usize,
    hit: u8,
    row: HitRow,
    point: Vec3,
}

/// Pipeline items 4-8 for every unit. Deterministic: units in slice order, contacts in
/// (attacker, hit row, sub-step, defender) order.
pub fn step<R: CombatRules + ?Sized>(ctx: &CombatCtx<'_>, units: &mut [Unit<'_>], rules: &R, out: &mut CombatOutput) {
    out.events.clear();
    let near: Vec<bool> = (0..units.len()).map(|i| hostile_near(units, i)).collect();
    for (u, near) in units.iter_mut().zip(near) {
        vitals(ctx, u, rules, near);
        crate::item_use::track(ctx, u, out);
    }
    let pending = sweep(ctx, units);
    let mut stops: Vec<Option<HitStop>> = vec![None; units.len()];
    for p in pending {
        resolve(ctx, units, rules, &p, &mut stops, out);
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
        u.action.clock.rate = u.fight.hit_stop.map_or(RATE_ONE, HitStop::rate);
    }
}

/// Item 4: a combat move start begins its swing and charges its start cost; an opening hit window
/// charges its row's stamina; a jump (a launch start) and sprinting cost the sheet's `costs` while
/// a hostile is `near`; regen while open (not in a combat move, or past its first `Cancel(Move)`;
/// never on a draining sprint tick), at the guarding rate throughout a guard move (C2b).
fn vitals<R: CombatRules + ?Sized>(ctx: &CombatCtx<'_>, u: &mut Unit<'_>, rules: &R, near: bool) {
    if u.fighter.dead() {
        u.fight.regen_open = false;
        return;
    }
    let spec = ctx.movesets.spec(u.fighter.moveset, u.action.mov);
    let (t0, t1) = u.output.clock;
    if u.output.started {
        u.fight.swing = None;
        if let Some(spec) = spec.filter(|s| !s.classes.is_empty()) {
            let plan = rules.begin_swing(&Swing { attacker: u.fighter.id, move_key: u.action.mov, strength: 1.0, candidates: &[] });
            if spec.cost > 0.0 {
                let d = rules.cost(u.fighter, spec.cost, plan.strength);
                u.fighter.vitals.apply(d);
            }
            if !spec.hits.is_empty() {
                u.fight.swing = Some(SwingState { mov: u.action.mov, start: ctx.tick, plan, landed: SmallVec::default(), charged: 0, aim: None });
            }
        }
    }
    if let (Some(sw), Some(spec)) = (&mut u.fight.swing, spec)
        && sw.mov == u.action.mov
    {
        for (i, row) in spec.hits.iter().enumerate() {
            let bit = 1u32 << i;
            if sw.charged & bit == 0 && t1 >= row.start {
                sw.charged |= bit;
                if row.stamina > 0.0 {
                    let d = rules.cost(u.fighter, row.stamina, sw.plan.strength);
                    u.fighter.vitals.apply(d);
                }
            }
        }
    } else {
        u.fight.swing = None;
    }
    // Jump and sprint cost stamina only while a hostile is near (calm-world movement is free, ER);
    // a sprinting tick drains instead of regenerating.
    let costs = ctx.movesets.sheets.get(&u.fighter.moveset).map(|s| s.costs).unwrap_or_default();
    if near && u.output.started && u.output.launch.is_some() && costs.jump > 0.0 {
        let d = rules.cost(u.fighter, costs.jump, 1.0);
        u.fighter.vitals.apply(d);
    }
    let sprinting = spec.is_none() && u.action.mode.mode == Mode::FreeRun && u.output.intent.desired_velocity != Vec3::ZERO;
    let draining = near && sprinting && costs.sprint_per_s > 0.0;
    if draining {
        #[allow(clippy::cast_precision_loss)]
        let d = rules.cost(u.fighter, costs.sprint_per_s / TICK_HZ as f32, 1.0);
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

/// Item 5: each open hit row in `(t0, t1]`, the blade at [`SWEEP_STEPS`] sub-steps or more
/// ([`sweep_steps`] of its ends' path over the tick) on the interpolated root poses, against every
/// other living unit's hurt shape, then refined around each defender's closest sub-step
/// ([`crate::shape::refine_min`]). The first touch of a `(row, defender)` pair not yet landed is a contact.
fn sweep(ctx: &CombatCtx<'_>, units: &[Unit<'_>]) -> Vec<Pending> {
    let mut pending = Vec::new();
    for (ai, a) in units.iter().enumerate() {
        let Some(sw) = a.fight.swing.as_ref().filter(|s| s.plan.connects && s.mov == a.action.mov) else { continue };
        let Some(spec) = ctx.movesets.spec(a.fighter.moveset, sw.mov) else { continue };
        let (t0, t1) = a.output.clock;
        if t1 <= t0 || a.fighter.dead() {
            continue;
        }
        let w = a.fighter.weapon;
        // Reach prefilter: defenders whose hurt shape can't meet the blade this tick are skipped.
        let reach = reach_bound(ctx.sockets, spec, w, &a.body);
        let in_reach: Vec<bool> = units
            .iter()
            .map(|d| {
                reach.is_none_or(|r| {
                    let gap = Vec3::new(d.body.pos.x - a.body.pos.x, 0.0, d.body.pos.z - a.body.pos.z).length();
                    gap <= r + hurt_bound(&d.fighter.hurt, &d.body)
                })
            })
            .collect();
        if !in_reach.iter().enumerate().any(|(di, &ok)| ok && di != ai) {
            continue;
        }
        for (n, row) in spec.hits.iter().enumerate() {
            let (lo, hi) = (t0.0.max(row.start.0), t1.0.min(row.end.0));
            if t1 < row.start || t0 >= row.end || lo > hi {
                continue;
            }
            let hit = u8::try_from(n).unwrap_or(u8::MAX);
            // The blade in world space at sub-step `s` (0..=1 over `lo..=hi`) and its tick fraction.
            let blade = |s: f32| -> Option<(Vec3, Vec3, f32)> {
                #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let t = ClockTime(lo + ((hi - lo) as f32 * s).round() as u32);
                #[allow(clippy::cast_precision_loss)]
                let f = (t.0 - t0.0) as f32 / (t1.0 - t0.0) as f32;
                let (slot, clip_t) = spec.slot_at(t)?;
                let track = ctx.sockets.socket(slot)?;
                let (pos, yaw) = a.body.lerp(f);
                let rot = Quat::from_rotation_y(yaw);
                Some((pos + rot * track.point(clip_t, w.a), pos + rot * track.point(clip_t, w.b), f))
            };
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
            let open = |di: usize, d: &Unit<'_>| di != ai && in_reach[di] && !d.fighter.dead() && !sw.landed.iter().any(|&(h, id)| h == hit && id == d.fighter.id);
            let mut found: Vec<usize> = Vec::new();
            // Per defender, the sub-step where the blade came closest without touching: (gap m, k).
            let mut closest: Vec<(f32, usize)> = vec![(f32::INFINITY, 0); units.len()];
            #[allow(clippy::cast_precision_loss)]
            let spacing = 1.0 / (steps - 1) as f32;
            for k in 0..steps {
                #[allow(clippy::cast_precision_loss)]
                let Some((p, q, f)) = blade(k as f32 * spacing) else { continue };
                for (di, d) in units.iter().enumerate() {
                    if !open(di, d) || found.contains(&di) {
                        continue;
                    }
                    let (dpos, dyaw) = d.body.lerp(f);
                    if let Some(point) = d.fighter.hurt.touch(dpos, dyaw, p, q, w.radius) {
                        found.push(di);
                        pending.push(Pending { attacker: ai, defender: di, hit, row: *row, point });
                    } else {
                        let g = d.fighter.hurt.gap(dpos, dyaw, p, q, w.radius);
                        if g < closest[di].0 {
                            closest[di] = (g, k);
                        }
                    }
                }
            }
            // A graze between two sub-steps (BG-124: the blade's tip at full extension dips a few mm
            // into a body and back out between two samples): the gap's minimum around the closest
            // sub-step, by ternary search over its two neighbouring intervals.
            for (di, d) in units.iter().enumerate() {
                let (g, k) = closest[di];
                if !g.is_finite() || !open(di, d) || found.contains(&di) {
                    continue;
                }
                let gap_at = |s: f32| {
                    blade(s).map_or(f32::INFINITY, |(p, q, f)| {
                        let (dpos, dyaw) = d.body.lerp(f);
                        d.fighter.hurt.gap(dpos, dyaw, p, q, w.radius)
                    })
                };
                #[allow(clippy::cast_precision_loss)]
                let s = refine_min(gap_at, ((k as f32) - 1.0).max(0.0) * spacing, ((k as f32 + 1.0) * spacing).min(1.0));
                let Some((p, q, f)) = blade(s) else { continue };
                let (dpos, dyaw) = d.body.lerp(f);
                if let Some(point) = d.fighter.hurt.touch(dpos, dyaw, p, q, w.radius) {
                    found.push(di);
                    pending.push(Pending { attacker: ai, defender: di, hit, row: *row, point });
                }
            }
        }
    }
    pending
}

/// The difficulty's damage scale (C28) on a contact's health damage and its packet: after the
/// rules, so every rules set (classic included) gets it; between a player and a non-player only.
fn scale_by_difficulty(outcome: &mut crate::rules::Outcome, row: Option<&DifficultyRow>, attacker_player: bool, defender_player: bool) {
    let Some(row) = row else { return };
    let scale = damage_scale(row, attacker_player, defender_player);
    outcome.defender.health *= scale;
    for (_, v) in &mut outcome.damage {
        *v *= scale;
    }
}

/// Items 6-8 for one contact: dead -> skip; open i-frames -> no landing, pair unspent; a raised
/// guard with the attacker in its arc -> `guarded` (C2b: the guard move's `raise` time before this
/// tick, the arc around the defender's facing toward the attacker's position); then the rules,
/// pools, tier and side, death, the forced reaction and hit-stop on both sides. A guarded hit
/// ([`Outcome::guarded`]) plays the guard reaction: held, tier `Additive` and the sheet's
/// `guard_hit` move if any (the guard stays up otherwise); broken, the sheet's `guard_break` move
/// (else the `Large` reaction), tier `Large`. The defender's `min_tier` clamps unguarded hits only.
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
    let dspec = ctx.movesets.spec(d.fighter.moveset, d.action.mov);
    if dspec.is_some_and(|s| s.iframes_at(d.output.clock.1).covers(p.row.flags)) {
        out.events.push(CombatEvent::Evaded { attacker: aid, defender: did, hit: p.hit });
        return;
    }
    let Some(sw) = a.fight.swing.as_ref() else { return };
    let toward = Vec3::new(d.body.pos.x - a.body.pos.x, 0.0, d.body.pos.z - a.body.pos.z).normalize_or_zero();
    let side = Side::of(d.body.yaw, -toward);
    let in_reaction = dspec.is_some_and(|s| s.category == sf_action::Category::Forced);
    let facing = Vec3::new(d.body.yaw.sin(), 0.0, d.body.yaw.cos());
    let guarded = dspec.and_then(|s| s.guard).is_some_and(|g| g.covers(d.output.clock.0, facing.dot(-toward)));
    let armor = dspec.map_or(1.0, |s| s.armor_at(d.output.clock.1));
    let poise_broken = d.fight.poise_broken(ctx.tick);
    let contact = Contact {
        attacker: aid,
        defender: did,
        move_key: sw.mov,
        hit: p.hit,
        strength: sw.plan.strength,
        kind: p.row.kind,
        mv: p.row.mv,
        damage: p.row.damage,
        poise: p.row.poise.unwrap_or(p.row.mv * ctx.movesets.poise.per_mv),
        armor,
        flags: p.row.flags,
        guard_damage: p.row.guard_damage,
        point: p.point,
        direction: toward,
        side,
        defender_state: DefenderState { guarded, in_reaction, poise_broken, ..DefenderState::default() },
    };
    let mut outcome = rules.resolve_contact(&contact, a.fighter, d.fighter);
    scale_by_difficulty(&mut outcome, ctx.difficulty, a.player, d.player);
    if let Some(sw) = units[p.attacker].fight.swing.as_mut() {
        sw.landed.push((p.hit, did));
    }
    units[p.attacker].fighter.vitals.apply(outcome.attacker);
    if !outcome.landed {
        out.events.push(CombatEvent::Missed { attacker: aid, defender: did, hit: p.hit });
        return;
    }
    let victim = &mut units[p.defender];
    let poise_before = victim.fighter.vitals.poise;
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
    let poise = escalate(poise_before, poise_damage, p.row.tier, victim.fighter.min_tier, &victim.fighter.poise, &ctx.movesets.poise);
    if guard == GuardResult::Unguarded
        && matches!(poise, PoiseResult::Broken(_))
        && let Some(pool) = &mut victim.fighter.vitals.poise
    {
        pool.cur = pool.max;
        victim.fight.poise_broken_until = Some(Tick(ctx.tick.0.wrapping_add(u32::from(ticks(ctx.movesets.poise.broken_s)))));
    }
    let mut tier = match guard {
        GuardResult::Unguarded => outcome.tier_hint.map_or_else(|| poise.tier(), |h| h.max(victim.fighter.min_tier)),
        GuardResult::Held => outcome.tier_hint.unwrap_or(Tier::Additive),
        GuardResult::Broken => outcome.tier_hint.unwrap_or(Tier::Large),
    };
    let killed = victim.fighter.dead();
    if killed {
        tier = Tier::Death;
    }
    let reactions = ctx.movesets.sheets.get(&victim.fighter.moveset).map(|s| &s.reactions);
    let rule = reactions.and_then(|r| match guard {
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
    let sheet = ctx.movesets.sheets.get(&units[p.attacker].fighter.moveset);
    let feel = outcome.feel.or(sheet.map(|s| s.feel)).unwrap_or(crate::feel::MEDIUM);
    let hold = ctx.movesets.feel.hit_stop(p.row.stop, feel, tier, guard != GuardResult::Unguarded);
    let stop = HitStop::new(hold, sheet.map_or(0.0, |s| s.hit_stop.ease));
    if !stop.is_empty() {
        stops[p.attacker] = Some(stop);
        stops[p.defender] = Some(stop);
    }
    let credit = Some(aid);
    let (damage, buildup) = (Dealt::from_packet(&outcome.damage), Dealt::from_packet(&outcome.buildup));
    out.events.push(CombatEvent::HitLanded { attacker: aid, defender: did, hit: p.hit, point: p.point, kind: p.row.kind, tier, side, guard, feel, credit, damage, buildup });
    if killed {
        out.events.push(CombatEvent::Died { who: did, killer: credit });
    }
}
