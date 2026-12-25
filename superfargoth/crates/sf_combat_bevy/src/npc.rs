//! NPC fighters' Bevy glue (combat-npc.md "Duelist (C6e)", "The C6 ↔ AI15 boundary"): the caller of the Bevy-free
//! fight brain (`sf_combat::npc` picker, `npc_react` reactions, `tokens` pools).
//!
//! Whoever decides *whether* and *whom* to fight (the AI's combat drive, a test level's duelist) puts an [`NpcEngage`]
//! on an action character with a [`Combatant`]; optionally an [`NpcSteer`] says where it wants to stand. Per fixed
//! tick, in `ActionSystems::Command`, [`fight`] builds what the fighter sees of its target (a delayed [`TargetTrace`]
//! by skill), answers an incoming swing by skill ([`react`]), else picks a move or a place ([`pick`]), and writes
//! the whole `Command`: buttons and view from the brain, the stick from [`NpcSteer`] (or, as a named scaffold, from
//! [`DuelistSteer`]). Token requests and releases go to [`TokenLedger`]; [`CombatSystems::Tokens`] steps the book
//! once per tick before the gate (a grant is seen by the next tick's pick). [`FighterIntent`] shows the tick's
//! intent to the AI and the debug trace; [`TokenNote`] carries the pools' events.
//!
//! Shooting (C8e): a row whose move is a draw is played only by a fighter with a [`Launcher`], drawn, aimed and let go by
//! [`crate::npc_shot`]; its token is held from the press to the tick the shot leaves. Where lines are looked for
//! ([`crate::shot_line`]) no draw starts without a clear one: the fighter comes closer. Blocked during the draw it holds on for
//! `combat.delivery.ranged.lost_hold_s`; then it shoots past the world where it last aimed with a clear line, and never past an ally:
//! it dodges out of the draw.
//!
//! Tables: [`TacticsBook`] by sheet id (content RON; [`load_tactics`] parses and logs the telegraph lint, C6d).
//! Tunables: [`NpcTuning`], rebuilt from the store by `tuning.rs` (`combat.npc.*`, declared in `sf_combat`).

use std::collections::HashMap;

use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::prelude::*;
use bevy_log::{debug, warn};
use bevy_math::{Quat, Vec2, Vec3};
use sf_action::{ActionClass, ActionState, Category, CharacterId, ClockTime, Command, MovesetKey, RuleKey, Tick, ViewDir};
use sf_action_bevy::{ActionBody, ActionCharacter, ActionSystems, ActionTick, Operated};
use sf_combat::lead::{LeadTuning, turned};
use sf_combat::lint::{TelegraphFloors, telegraph};
use sf_combat::npc::{Answer, NpcIntent, NpcState, PickInput, PickTuning, Running, Standing, Tactics, TargetPhase, TargetView, blade_heights, blade_reach, pick, shooting_m, standing};
use sf_combat::npc_react::{DodgeSide, ParryTiming, ReactInput, ReactTuning, Reaction, Seen, Swing, TargetTrace, delay_ticks, effective_skill, react, shot_error};
use sf_combat::tokens::{ReleaseReason, TokenBook, TokenEvent, TokenRelease, TokenRequest, TokenTuning, step as token_step};
use sf_combat::{CompiledSheet, DrawSpec, HitSource, HurtShape, MoveSpec, SocketSource, Tier, WeaponShape};
use sf_controller::MoverMode;
use sf_coords::WorldPos;

use crate::rest::{FightStage, fights_awake};
use crate::npc_shot::{HoldsFire, Launcher, ShotAim, ShotRun, passes_now, played, shot_at};
use crate::shot_line::{ShotLine, ShotLineSettings};
use crate::{CombatData, CombatSystems, Combatant, HitLanded};

/// Fight `target` (the AI's combat drive or a test level sets it; `None`: engaged with nobody, the fighter only
/// steers).
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[require(NpcBrain, FighterIntent)]
pub struct NpcEngage {
    pub target: Option<CharacterId>,
}

/// Where the fighter wants to stand (the AI's steer: ring slot, flight, rally). It moves any fighter with an
/// [`NpcEngage`], engaged or not; `gait` is the stick length (0..1, walk below the run threshold).
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct NpcSteer {
    pub to: WorldPos,
    pub gait: f32,
}

/// What a fighter looks at instead of its target: engaged with nobody, the place something was noticed (it turns on the spot
/// to it); closing in, the way it goes round to its target. Near enough to wait, guard or strike it faces the target.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct NpcLook(pub WorldPos);

/// Steering scaffold (combat-npc.md "Duelist (C6e)"; removed when AI15/AI36 steer every fighter): without an
/// [`NpcSteer`], the stick closes to `Close.to_m` and holds the ring at `Wait.ring_m`, sidestepping by
/// `combat.npc.duelist.strafe`.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct DuelistSteer;

/// The tick's intent (`None`: no target or nothing decided yet), for the AI and the debug trace.
#[derive(Component, Clone, Debug, Default, PartialEq)]
pub struct FighterIntent(pub Option<NpcIntent>);

/// A fighter's own brain state (host state, not saved: rebuilt like an AI plan).
#[derive(Component, Clone, Debug, Default)]
pub struct NpcBrain {
    pub state: NpcState,
    pub trace: TargetTrace,
    /// The target of the last tick (a new one drops the old holds).
    pub target: Option<CharacterId>,
    /// The swing (attacker, start) the guard is raised against.
    pub guarding: Option<(CharacterId, Tick)>,
    /// Ticks the guard has been held.
    pub guard_ticks: u16,
    /// The running move and its start tick, as last seen.
    pub seen: Option<(RuleKey, Tick)>,
    /// The running move landed a hit.
    pub landed: bool,
    /// The running attack's recovery release was sent.
    pub recovered: bool,
    /// The shot it is making.
    pub shot: Option<ShotRun>,
    /// The tick its last shot left on.
    pub shot_left: Option<Tick>,
    /// Its death was told to the book.
    pub dead: bool,
    /// How far its blade really reaches.
    pub sweeps: BladeSweeps,
    /// What it hits its target with from where it stands ([`standing`]); none until it had one.
    pub standing: Vec<Standing>,
}

/// A move, its hit windows' span, its reach and how high and how low it goes at half of that, m.
type RowReach = (RuleKey, Option<(ClockTime, ClockTime)>, Option<(f32, (f32, f32))>);

/// How far, how high and how low a fighter's moves reach with the blade in its hand ([`blade_reach`]: centre to centre,
/// [`blade_heights`]: feet to feet, m), each measured once and
/// again when the weapon, the target's body or the move's hit windows change.
#[derive(Clone, Debug, Default)]
pub struct BladeSweeps {
    /// The blade, and the target's hurt shape and rig, they were measured with.
    with: Option<(WeaponShape, HurtShape, MovesetKey)>,
    rows: Vec<RowReach>,
}

impl BladeSweeps {
    /// Measures `mov` of `sheet` for that blade and target, unless it is known.
    pub(crate) fn refresh(&mut self, data: &CombatData, sheet: &CompiledSheet, mov: RuleKey, with: (WeaponShape, HurtShape, MovesetKey)) {
        if self.with != Some(with) {
            self.rows.clear();
            self.with = Some(with);
        }
        let spec = sheet.moves.moves.get(&mov);
        let span = spec.and_then(|s| Some((s.hits.iter().map(|h| h.start).min()?, s.hits.iter().map(|h| h.end).max()?)));
        let row = self.rows.iter().position(|r| r.0 == mov);
        if row.is_some_and(|i| self.rows[i].1 == span) {
            return;
        }
        let (weapon, hurt, rig) = with;
        let measured = spec.and_then(|s| {
            let limbs = data.sockets.limbs(rig);
            let reach = blade_reach(s, &data.sockets, &weapon, &hurt, limbs)?;
            // tunables: const (where it is measured: the middle of its reach, where a fighter that closes in ends up)
            let heights = blade_heights(s, &data.sockets, &weapon, &hurt, limbs, reach / 2.0).unwrap_or_default();
            Some((reach, heights))
        });
        let new = (mov, span, measured);
        match row {
            Some(i) => self.rows[i] = new,
            None => self.rows.push(new),
        }
    }

    /// The measured reach of `mov`.
    pub(crate) fn of(&self, mov: RuleKey) -> Option<f32> {
        self.measured(mov).map(|(reach, _)| reach)
    }

    /// How far over and how far below the fighter's feet a target's may be for `mov` to touch it.
    pub(crate) fn heights(&self, mov: RuleKey) -> Option<(f32, f32)> {
        self.measured(mov).map(|(_, heights)| heights)
    }

    fn measured(&self, mov: RuleKey) -> Option<(f32, (f32, f32))> {
        self.rows.iter().find(|r| r.0 == mov)?.2
    }
}

/// The pools' events of one tick (AI15 and the debug trace).
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct TokenNote(pub TokenEvent);

/// The token book (host state) and this tick's requests and releases.
#[derive(Resource, Clone, Debug, Default)]
pub struct TokenLedger {
    pub book: TokenBook,
    pub requests: Vec<TokenRequest>,
    pub releases: Vec<TokenRelease>,
}

impl TokenLedger {
    /// Nobody holds, asks for or gives back a token.
    pub(crate) fn idle(&self) -> bool {
        self.requests.is_empty() && self.releases.is_empty() && self.book.pools.values().all(|p| p.holders.is_empty())
    }
}

/// The NPC fight tunables (`combat.npc.*`, declared in `sf_combat`; live by `tuning.rs`).
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct NpcTuning {
    pub pick: PickTuning,
    pub react: ReactTuning,
    pub tokens: TokenTuning,
    pub floors: TelegraphFloors,
    pub lead: LeadTuning,
    /// [`DuelistSteer`]'s sidestep share.
    pub strafe: f32,
    /// How far off its facing a standing fighter lets its target drift, degrees.
    pub turn_limit_deg: f32,
    /// The world's seed (rolls are keyed on it, the fighter and the tick).
    pub seed: u64,
}

impl Default for NpcTuning {
    fn default() -> Self {
        Self::from_values(sf_combat::sf_tunables::Def::default_value, sf_combat::sf_tunables::Def::default_value)
    }
}

impl NpcTuning {
    /// From tunable values (`read` for `f32`, `count` for `u32`).
    #[must_use]
    pub fn from_values(read: impl Fn(&sf_combat::sf_tunables::Def<f32>) -> f32, count: impl Fn(&sf_combat::sf_tunables::Def<u32>) -> u32) -> Self {
        Self {
            pick: PickTuning::from_values(&read, &count),
            react: ReactTuning::from_values(&read),
            tokens: TokenTuning::from_values(&read, &count),
            floors: TelegraphFloors { light_s: read(&sf_combat::lint::LIGHT_S), heavy_s: read(&sf_combat::lint::HEAVY_S) },
            lead: LeadTuning::from_values(&read, &count),
            strafe: read(&sf_combat::npc::DUELIST_STRAFE),
            turn_limit_deg: read(&sf_combat::npc::TURN_LIMIT_DEG),
            seed: 0,
        }
    }
}

/// One table with its rows' rule keys on its sheet.
#[derive(Clone, Debug)]
pub struct NpcTable {
    pub tactics: Tactics,
    keys: Vec<RuleKey>,
    /// What each row's draw lets loose.
    looses: Vec<Option<RuleKey>>,
}

impl NpcTable {
    /// The row move running as `key`.
    fn row_of(&self, key: RuleKey) -> Option<&str> {
        self.keys.iter().position(|k| *k == key).map(|i| self.tactics.rows[i].mov.as_str())
    }

    /// The row a running `key` belongs to: its move, or what its draw let loose.
    fn row_playing(&self, key: RuleKey) -> Option<&str> {
        let loose = || self.looses.iter().position(|k| *k == Some(key)).map(|i| self.tactics.rows[i].mov.as_str());
        self.row_of(key).or_else(loose)
    }
}

/// The tactics tables by sheet (moveset) key.
#[derive(Resource, Clone, Debug, Default)]
pub struct TacticsBook {
    pub tables: HashMap<MovesetKey, NpcTable>,
}

impl TacticsBook {
    /// Adds `sheet`'s table (a second one replaces the first: a mod's file wins).
    pub fn insert(&mut self, sheet: &CompiledSheet, mut tactics: Tactics) {
        let keys: Vec<RuleKey> = tactics.rows.iter().map(|r| sheet.rule_key(&r.mov)).collect();
        let looses: Vec<Option<RuleKey>> = keys.iter().map(|k| sheet.moves.moves.get(k)?.draw.map(|d| d.loose)).collect();
        for (row, loose) in tactics.rows.iter_mut().zip(&looses) {
            row.shoots = loose.is_some();
        }
        self.tables.insert(sheet.key, NpcTable { tactics, keys, looses });
    }
}

/// Parses a tactics file for `sheet` and logs its telegraph lint (C6d: a move under the floor warns and still
/// loads). `None`: it doesn't parse (logged).
#[must_use]
pub fn load_tactics(path: &str, text: &str, sheet: &CompiledSheet, floors: &TelegraphFloors) -> Option<Tactics> {
    let tactics = Tactics::from_ron(text).inspect_err(|e| warn!("tactics {path}: {e}")).ok()?;
    for w in telegraph(path, &tactics, sheet, floors) {
        warn!("tactics lint: {w}");
    }
    Some(tactics)
}

/// What presses the fighters' buttons, in `ActionSystems::Command`: a host that pauses it empties their commands.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NpcFightSystems;

/// The NPC fight glue (module docs). Needs `SfCombatPlugin`.
pub struct NpcFightPlugin;

impl Plugin for NpcFightPlugin {
    fn build(&self, app: &mut App) {
        crate::tuning::add(app);
        app.init_resource::<NpcTuning>()
            .init_resource::<TacticsBook>()
            .init_resource::<TokenLedger>()
            .add_message::<TokenNote>()
            .configure_sets(FixedUpdate, CombatSystems::Tokens.after(ActionSystems::Command).before(CombatSystems::Gate))
            .configure_sets(FixedUpdate, FightStage.run_if(fights_awake))
            .add_systems(FixedUpdate, (let_go, fight).chain().in_set(NpcFightSystems).in_set(ActionSystems::Command).in_set(FightStage))
            .add_systems(FixedUpdate, step_tokens.in_set(CombatSystems::Tokens).in_set(FightStage));
    }
}

/// One fixed tick of the token book (combat-npc.md "Tokens"), with the difficulty row's caps.
pub(crate) fn step_tokens(tick: Res<ActionTick>, tuning: Res<NpcTuning>, data: Res<CombatData>, mut ledger: ResMut<TokenLedger>, mut notes: MessageWriter<TokenNote>) {
    if ledger.idle() {
        return;
    }
    let tokens = data.difficulty.as_ref().map_or(tuning.tokens, |row| sf_combat::difficulty::token_caps(row, &tuning.tokens));
    let TokenLedger { book, requests, releases } = &mut *ledger;
    let events = token_step(book, &tokens, requests, releases, tick.0);
    requests.clear();
    releases.clear();
    for e in events {
        debug!("tokens: {e:?}");
        notes.write(TokenNote(e));
    }
}

/// What one character shows the fighters this tick.
#[derive(Clone, Copy, Debug)]
struct Shown {
    id: CharacterId,
    pos: WorldPos,
    /// How far over the ground it keeps its feet (a flyer's hover).
    hover: f32,
    yaw: f32,
    speed: f32,
    /// The middle of its body, and how that moves over the ground.
    middle: WorldPos,
    vel: Vec3,
    radius: f32,
    hurt: HurtShape,
    /// The moveset whose rig its limbs are.
    rig: MovesetKey,
    phase: TargetPhase,
    /// A running attack: (move, start tick, predicted first hit tick, moveset).
    attack: Option<(RuleKey, Tick, Tick, Option<MovesetKey>)>,
    guard_up: bool,
    poise_broken: bool,
    dead: bool,
}

/// A running move's phase as an opponent reads it, and the tick its first hit lands (startup only). Only a blade is a swing to
/// guard or dodge: a draw, and its loose until the shot leaves, reads as a cast, and after that as recovery.
pub fn phase_of(state: &ActionState, spec: Option<&MoveSpec>, tick: Tick) -> (TargetPhase, Option<Tick>) {
    let Some(spec) = spec else { return (TargetPhase::Idle, None) };
    let t = state.clock.elapsed;
    let ticks = |c: ClockTime| c.0 / ClockTime::TICK.0;
    match spec.category {
        Category::Attack if spec.draw.is_some() || shot_at(spec).is_some_and(|at| played(state) < at) => (TargetPhase::Casting, None),
        Category::Attack => {
            let swings = || spec.hits.iter().filter(|h| h.source != HitSource::Shot);
            let first = swings().map(|h| h.start).min();
            let last = swings().map(|h| h.end).max();
            match (first, last) {
                (Some(a), _) if t < a => {
                    let to = ticks(ClockTime(a.0 - t.0));
                    (TargetPhase::Startup { ticks_to_hit: to }, Some(Tick(tick.0.saturating_add(to))))
                }
                (Some(_), Some(b)) if t < b => (TargetPhase::Active, None),
                _ => (TargetPhase::Recovery { ticks_left: ticks(ClockTime(spec.length.0.saturating_sub(t.0))) }, None),
            }
        }
        Category::Guard => (TargetPhase::Guarding, None),
        Category::Dodge => (TargetPhase::Dodging, None),
        Category::Forced => (TargetPhase::Reacting(Tier::Small), None),
        _ => (TargetPhase::Idle, None),
    }
}

/// Signed angle from `from` to `to` (horizontal, degrees, positive to the left: counter-clockwise about +Y).
fn signed_deg(from: Vec2, to: Vec2) -> f32 {
    (from.y * to.x - from.x * to.y).atan2(from.dot(to)).to_degrees()
}

/// A yaw's forward on the ground (x, z).
fn forward(yaw: f32) -> Vec2 {
    let (s, c) = yaw.sin_cos();
    Vec2::new(s, c)
}

type FighterItem<'a> = (
    Entity,
    &'a mut ActionCharacter,
    &'a mut Combatant,
    &'a NpcEngage,
    &'a mut NpcBrain,
    &'a mut FighterIntent,
    Option<&'a NpcSteer>,
    Option<&'a NpcLook>,
    Has<DuelistSteer>,
    (Option<&'a Launcher>, Has<HoldsFire>),
    Option<&'a ShotLine>,
);

/// A fighter another owner begins to move (a crossing over a link) attacks nobody meanwhile: its tokens go to the
/// others, and it decides anew when it has its body back.
pub(crate) fn let_go(mut ledger: ResMut<TokenLedger>, mut taken: Query<(&ActionCharacter, &mut NpcBrain, &mut FighterIntent), Added<Operated>>) {
    for (ch, mut brain, mut intent) in &mut taken {
        ledger.releases.push(TokenRelease::Fighter { who: ch.id, reason: ReleaseReason::Takeover });
        brain.guarding = None;
        brain.guard_ticks = 0;
        intent.0 = None;
    }
}

/// Fixed tick, `ActionSystems::Command`: every [`NpcEngage`] fighter's command (module docs).
#[allow(clippy::needless_pass_by_value, clippy::too_many_lines, clippy::too_many_arguments, clippy::type_complexity)] // system parameters; one tick's flow
pub(crate) fn fight(
    tick: Res<ActionTick>,
    tuning: Res<NpcTuning>,
    tables: Res<TacticsBook>,
    (data, lines): (Res<CombatData>, Option<Res<ShotLineSettings>>),
    mut ledger: ResMut<TokenLedger>,
    mut hits: MessageReader<HitLanded>,
    mut set: ParamSet<(Query<(Entity, &ActionCharacter, &ActionBody, &Combatant)>, Query<FighterItem<'_>, Without<Operated>>)>,
) {
    let now = tick.0;
    let mut shown: HashMap<Entity, Shown> = HashMap::new();
    let mut by_id: HashMap<CharacterId, Entity> = HashMap::new();
    for (e, ch, body, c) in &set.p0() {
        let moveset = ch.state.mode.moveset;
        let spec = moveset.and_then(|m| data.movesets.spec(m, ch.state.mov));
        let (phase, hit_at) = phase_of(&ch.state, spec, now);
        let dead = c.fighter.dead();
        let attack = hit_at.map(|h| (ch.state.mov, ch.state.started, h, moveset)).or_else(|| {
            (phase == TargetPhase::Active).then_some((ch.state.mov, ch.state.started, now, moveset))
        });
        let v = body.loco.motion.velocity;
        shown.insert(e, Shown {
            id: ch.id,
            pos: body.loco.position,
            hover: hover_m(body),
            yaw: body.loco.motion.yaw,
            speed: Vec2::new(v.x, v.z).length(),
            middle: body.loco.position.offset(Quat::from_rotation_y(body.loco.motion.yaw) * c.fighter.hurt.bottom.midpoint(c.fighter.hurt.top)),
            vel: Vec3::new(v.x, 0.0, v.z),
            radius: ch.params.radius,
            hurt: c.fighter.hurt,
            rig: c.fighter.moveset,
            phase: if dead { TargetPhase::Down } else { phase },
            attack: if dead { None } else { attack },
            guard_up: phase == TargetPhase::Guarding,
            poise_broken: c.fight.poise_broken(now),
            dead,
        });
        by_id.insert(ch.id, e);
    }
    // Hits since the last tick: who landed one, who took a Medium+ reaction.
    let mut landed: Vec<Entity> = Vec::new();
    let mut shaken: Vec<Entity> = Vec::new();
    for h in hits.read() {
        landed.push(h.attacker);
        if h.tier >= Tier::Medium {
            shaken.push(h.defender);
        }
    }
    let skill_scale = data.difficulty.as_ref().map_or(1.0, |d| d.skill_scale);
    let TokenLedger { book, requests, releases } = &mut *ledger;
    for (entity, mut ch, mut combatant, engage, mut brain, mut intent, steer, look, duelist, (launcher, holds_fire), shot_line) in &mut set.p1() {
        let Some(me) = shown.get(&entity).copied() else { continue };
        // Engaged with someone = hostile (others near it pay stamina to sprint). Whoever engaged it clears it when the fight is over: a
        // moment without a target is no end.
        if engage.target.is_some() && !combatant.fighter.hostile {
            combatant.fighter.hostile = true;
        }
        let brain: &mut NpcBrain = &mut brain;
        let mut cmd = Command::empty(now);
        let moveset = ch.state.mode.moveset;
        let sheet = moveset.and_then(|m| data.movesets.sheets.get(&m));
        let table = moveset.and_then(|m| tables.tables.get(&m));
        // Releases: death, a new target, a Medium+ reaction.
        if me.dead {
            if !brain.dead {
                releases.push(TokenRelease::Fighter { who: me.id, reason: ReleaseReason::Death });
                brain.dead = true;
            }
            brain.shot = None;
            intent.0 = None;
            ch.command = cmd;
            continue;
        }
        brain.dead = false;
        if brain.target.is_some() && brain.target != engage.target {
            releases.push(TokenRelease::Fighter { who: me.id, reason: ReleaseReason::TargetLost });
            brain.trace = TargetTrace::default();
            brain.guarding = None;
        }
        brain.target = engage.target;
        if shaken.contains(&entity) {
            releases.push(TokenRelease::Fighter { who: me.id, reason: ReleaseReason::Reaction });
        }
        // The running move: a new one is committed under its token; a landed hit is remembered.
        let started = (ch.state.mov, ch.state.started);
        if brain.seen != Some(started) {
            brain.seen = Some(started);
            brain.landed = false;
            brain.recovered = false;
            if let (Some(t), Some(target)) = (table, engage.target)
                && let Some(kind) = t.row_of(ch.state.mov).and_then(|m| t.tactics.row(m)).and_then(|r| r.token)
            {
                book.commit(me.id, target, kind);
            }
        }
        if landed.contains(&entity) {
            brain.landed = true;
        }
        // The shot in the making. One that was broken off (a blow, no launcher, nobody left to shoot) gives its token back; let go,
        // it flies where it was aimed, whatever becomes of its target.
        let own = moveset.and_then(|m| data.movesets.spec(m, ch.state.mov));
        let making = std::mem::take(&mut brain.shot);
        brain.shot = ShotRun::follow(making, &ch.state, own);
        if brain.shot.is_none() && making.is_some_and(|s| !s.loosing(ch.state.mov)) {
            releases.push(TokenRelease::Fighter { who: me.id, reason: ReleaseReason::Recovery });
        }
        if let Some(aim) = brain.shot.filter(|s| s.loosing(ch.state.mov)).and_then(|s| s.aim) {
            aim.write(&mut cmd);
        }
        let target = engage.target.and_then(|t| by_id.get(&t)).and_then(|e| shown.get(e)).copied();
        let (Some(tgt), Some(sheet), Some(table)) = (target, sheet, table) else {
            // No living target (or no table): only the steer moves it.
            if let Some(t) = engage.target.filter(|_| target.is_some_and(|t| t.dead)) {
                releases.push(TokenRelease::Target { target: t });
            }
            if let Some(s) = steer {
                cmd.stick = steer_stick(me.pos, s);
            }
            if let Some(view) = look.and_then(|l| toward(me.pos, l)) {
                cmd.view = view;
                cmd.turn_with_view = true;
                ch.params.view_turn_limit = tuning.turn_limit_deg.to_radians();
            }
            intent.0 = None;
            ch.command = cmd;
            continue;
        };
        if tgt.dead {
            releases.push(TokenRelease::Target { target: tgt.id });
            intent.0 = None;
            ch.command = cmd;
            continue;
        }
        let tactics = &table.tactics;
        // What it sees now, then through its reaction delay.
        let to = me.pos.delta_f32(tgt.pos);
        let flat = Vec2::new(to.x, to.z);
        let dist = flat.length();
        let swing = tgt.attack.map(|(mov, start, hit_at, ms)| {
            let spec = ms.and_then(|m| data.movesets.spec(m, mov));
            let geometry = ms
                .and_then(|m| tables.tables.get(&m))
                .and_then(|t| t.row_of(mov).zip(spec).map(|(row, spec)| t.tactics.reach_of(row, spec, None)))
                .or_else(|| spec.map(|s| sf_combat::npc::MoveReach::of(s, tactics.geometry.travel_m, tactics.geometry.sweep_m, tactics.geometry.arc_deg)))
                .unwrap_or_default();
            Swing {
                attacker: tgt.id,
                start,
                hit_at,
                reach_m: geometry.reach_max(me.radius),
                arc_deg: geometry.arc_deg,
                bearing_deg: signed_deg(forward(tgt.yaw), -flat),
                unblockable: false,
                no_parry: false,
            }
        });
        let view = TargetView {
            dist_m: dist,
            bearing_deg: signed_deg(forward(me.yaw), flat),
            // From ground to ground: who hovers over the place its target stands on is not above it.
            height_m: to.y + me.hover - tgt.hover,
            speed_mps: tgt.speed,
            phase: tgt.phase,
            poise_broken: tgt.poise_broken,
            behind: forward(tgt.yaw).dot(-flat) < 0.0,
            guard_up: tgt.guard_up,
        };
        let current = Seen { tick: now, view, swing, middle: tgt.middle, vel: tgt.vel };
        brain.trace.push(current);
        let skill = effective_skill(tactics.skill, skill_scale, &tuning.react);
        let seen = brain.trace.at(now, delay_ticks(skill, &tuning.react)).copied().unwrap_or(current);
        // Where a shot at it would go, before the aim error.
        let lead = launcher.filter(|_| tactics.rows.iter().any(|r| r.shoots)).map(|l| {
            let muzzle = l.muzzle(me.pos);
            (muzzle, tuning.lead.aim(&l.flight, muzzle, &seen, now, skill))
        });
        let way = shot_line.filter(|l| lines.is_some() && l.to == tgt.id);
        let blocked = way.is_some_and(ShotLine::blocked);
        if flat.length_squared() > 1e-8 {
            cmd.view = ViewDir { yaw: flat.x.atan2(flat.y), pitch: 0.0 };
            cmd.face_view = true;
        }
        let spec = own;
        let category = spec.map(|s| s.category);
        // A held guard lasts while the swing it answers is in its startup or hits.
        if let Some(g) = brain.guarding {
            let live = tgt.attack.is_some_and(|(_, start, ..)| (tgt.id, start) == g);
            if live && matches!(tgt.phase, TargetPhase::Startup { .. } | TargetPhase::Active) {
                brain.guard_ticks = brain.guard_ticks.saturating_add(1);
                cmd.buttons.held.insert(ActionClass::Guard);
                cmd.hold_ticks[ActionClass::Guard as usize] = brain.guard_ticks;
                if brain.guard_ticks == 1 {
                    cmd.buttons.pressed.insert(ActionClass::Guard);
                }
                intent.0 = Some(NpcIntent::React(Reaction::Guard));
                ch.command = cmd;
                continue;
            }
            brain.guarding = None;
            brain.guard_ticks = 0;
        }
        if category == Some(Category::Forced) {
            intent.0 = Some(NpcIntent::Hold);
            ch.command = cmd;
            continue;
        }
        let has = |cat: Category| sheet.moves.moves.values().any(|m| m.category == cat);
        let free = !matches!(category, Some(Category::Attack | Category::Dodge));
        let can = |a: Answer| match a {
            Answer::Guard => free && has(Category::Guard),
            Answer::Dodge => free && has(Category::Dodge),
            // No parry in the rules yet (combat.md C2d): its share falls through.
            Answer::Parry => false,
        };
        let reaction = react(
            &ReactInput { who: me.id, tick: now, seed: tuning.seed, skill, trace: &brain.trace, can: &can, parry: ParryTiming::default() },
            &tactics.react,
            &mut brain.state,
            &tuning.react,
        );
        if let Some(r) = reaction {
            match r {
                Reaction::Guard => {
                    brain.guarding = tgt.attack.map(|(_, start, ..)| (tgt.id, start));
                    brain.guard_ticks = 1;
                    cmd.buttons.pressed.insert(ActionClass::Guard);
                    cmd.buttons.held.insert(ActionClass::Guard);
                    cmd.hold_ticks[ActionClass::Guard as usize] = 1;
                }
                Reaction::Dodge(side) => {
                    let f = forward(tgt.yaw);
                    let left = Vec2::new(f.y, -f.x);
                    cmd.stick = match side {
                        DodgeSide::Left => left,
                        DodgeSide::Right => -left,
                        DodgeSide::Back => f,
                    };
                    cmd.buttons.pressed.insert(ActionClass::Dodge);
                }
                Reaction::Parry { .. } => {}
            }
            intent.0 = Some(NpcIntent::React(r));
            ch.command = cmd;
            continue;
        }
        // The shot: hold the draw, let go at full strength once settled, aim to the tick it leaves. Out of reach by then, the
        // button is only gone, and the draw lapses with its shot unspent.
        if let Some(run) = &mut brain.shot {
            let aim = lead.zip(run.since()).and_then(|((muzzle, lead), since)| {
                let (dir, far) = lead?;
                let (yaw, pitch) = shot_error(skill, seen.view.speed_mps, tuning.seed, me.id, since, &tuning.react);
                let dir = turned(dir, yaw, pitch);
                Some(ShotAim { dir, point: muzzle.offset(dir * far.max(tuning.lead.min_point_m)) })
            });
            let lost = run.watch(blocked, now) >= ClockTime::from_secs(tuning.lead.lost_hold_s).0 / ClockTime::TICK.0;
            let (world, ally) = way.map_or((false, false), |l| (l.world, l.ally));
            // Behind the world it no longer sees where to aim.
            run.aim = if world { run.aim.or(aim) } else { aim.or(run.aim) };
            if let Some(aim) = run.aim {
                aim.write(&mut cmd);
            }
            match spec.and_then(|s| s.draw) {
                Some(d) if launcher.is_some() => {
                    let settled = played(&ch.state) >= ClockTime(d.full.0.saturating_add(ClockTime::from_secs(tuning.lead.settle_s).0));
                    if ally && lost {
                        // Out of the draw, to one side; without the breath for it the draw lapses, for the button is up.
                        let side = if (me.id.0 + u64::from(now.0)).is_multiple_of(2) { 1.0 } else { -1.0 };
                        cmd.stick = Vec2::new(flat.y, -flat.x).normalize_or_zero() * side;
                        cmd.buttons.pressed.insert(ActionClass::Dodge);
                    } else if !settled || (blocked && !lost) {
                        run.hold(&mut cmd);
                    } else if aim.is_some() || (world && run.aim.is_some()) {
                        run.let_go(&mut cmd);
                    }
                }
                None if launcher.is_some() && !run.loosing(ch.state.mov) => run.hold(&mut cmd),
                _ => {}
            }
            // On the tick the shot leaves its token goes back and a continuation may be pressed: the picker's.
            if run.loosing(ch.state.mov) && spec.and_then(shot_at).is_some_and(|at| passes_now(&ch.state, at)) {
                brain.shot_left = Some(now);
            } else {
                intent.0 = Some(NpcIntent::Hold);
                ch.command = cmd;
                continue;
            }
        }
        // The picker.
        let running = match category {
            Some(Category::Attack) => {
                let last = spec.and_then(|s| s.hits.iter().map(|h| h.end).max()).unwrap_or(ClockTime::ZERO);
                let accept_open = match spec.and_then(shot_at) {
                    Some(at) => passes_now(&ch.state, at),
                    None => ch.state.clock.elapsed >= last,
                };
                Some(Running { mov: table.row_playing(ch.state.mov).unwrap_or(""), accept_open, landed: brain.landed })
            }
            _ => None,
        };
        let withheld = combatant.withheld;
        // A draw also needs its launcher loaded (also by the end of the loose it would continue) and a target its shot gets to.
        let reloading = |c: ActionClass| combatant.fight.reloads.iter().any(|r| r.moveset == sheet.key && r.classes.contains(c));
        let in_range = lead.is_some_and(|(_, lead)| lead.is_some());
        let playing = ch.state.mov;
        let clear = lines.is_none() || way.is_some_and(|l| !l.blocked());
        let loaded = |d: &DrawSpec| !holds_fire && in_range && clear && !(d.loose == playing && d.reload > ClockTime::ZERO);
        let can_start = |m: &str| {
            sheet.moves.moves.get(&sheet.rule_key(m)).is_some_and(|s| {
                s.classes.iter().next().is_some_and(|c| !withheld.contains(c) && !reloading(c)) && s.draw.as_ref().is_none_or(loaded)
            })
        };
        let sweeps = &mut brain.sweeps;
        for k in &table.keys {
            sweeps.refresh(&data, sheet, *k, (combatant.fighter.weapon, tgt.hurt, tgt.rig));
        }
        let inset = tuning.pick.reach_inset_m;
        let reach = |m: &str| {
            let s = sheet.moves.moves.get(&sheet.rule_key(m)).filter(|s| s.draw.is_none() || launcher.is_some())?;
            let mut r = tactics.reach_of(m, s, sweeps.of(sheet.rule_key(m)).map(|reach| reach - tgt.radius - inset));
            // A strike without a measured blade (a claw, a bite) goes as high as the body it belongs to, and as low as its feet: to a
            // head that comes up to them.
            (r.rise_m, r.drop_m) = sweeps.heights(sheet.rule_key(m)).unwrap_or((combatant.fighter.hurt.top.y, tgt.hurt.top.y));
            if let Some(d) = s.draw {
                // From the press to the shot; a draw hits nobody itself.
                let loose = sheet.moves.moves.get(&d.loose).and_then(shot_at).unwrap_or(ClockTime::ZERO);
                r.startup_ticks = (d.full.0 + ClockTime::from_secs(tuning.lead.settle_s).0 + loose.0) / ClockTime::TICK.0;
            }
            Some(r)
        };
        brain.standing.clear();
        brain.standing.extend(standing(tactics, &reach, tgt.radius));
        // A fighter turns on the spot for its attacks, not for a camera: its own limit, inside its narrowest arc.
        ch.params.view_turn_limit = sf_combat::npc::turn_limit(tuning.turn_limit_deg, tactics, &reach);
        let health = combatant.fighter.vitals.health;
        let input = PickInput {
            who: me.id,
            target: tgt.id,
            tick: now,
            seed: tuning.seed,
            view: seen.view,
            target_radius_m: tgt.radius,
            health_frac: if health.max > 0.0 { health.cur / health.max } else { 0.0 },
            running,
            can_start: &can_start,
            reach: &reach,
            book,
        };
        let (mut chosen, request) = pick(&input, tactics, &mut brain.state, &tuning.pick, &tuning.tokens);
        requests.extend(request);
        // Out of its shot's reach, or with something in the way, it comes closer, as near as it shoots from at all.
        if lead.is_some() && (!in_range || blocked) && matches!(chosen, NpcIntent::Wait { .. }) {
            let nearest = tactics.rows.iter().filter_map(|r| shooting_m(r, 0.0, tuning.pick.band_margin_m)).fold(f32::INFINITY, f32::min);
            chosen = NpcIntent::Close { to_m: nearest.min(seen.view.dist_m) };
        }
        // An attack's recovery start ends its hold unless a continuation is pressed now.
        if let Some(run) = running.filter(|r| r.accept_open && !brain.recovered) {
            brain.recovered = true;
            let chained = matches!(chosen, NpcIntent::Attack { .. });
            if let Some(kind) = tactics.row(run.mov).and_then(|r| r.token) {
                releases.extend(book.at_recovery(me.id, tgt.id, kind, chained, &tuning.tokens));
            }
        }
        match &chosen {
            NpcIntent::Attack { mov } => {
                if let Some((s, c)) = sheet.moves.moves.get(&sheet.rule_key(mov)).and_then(|s| Some((s, s.classes.iter().next()?))) {
                    if s.draw.is_some() {
                        brain.shot = Some(ShotRun::ask(c, &ch.state, &mut cmd));
                    } else {
                        cmd.buttons.pressed.insert(c);
                    }
                }
            }
            NpcIntent::Close { to_m } => {
                cmd.turn_with_view = true;
                if let Some(view) = look.and_then(|l| toward(me.pos, l)) {
                    cmd.view = view;
                }
                cmd.stick = steer.map_or_else(|| if duelist { ring_stick(flat, *to_m, 0.0) } else { Vec2::ZERO }, |s| steer_stick(me.pos, s));
            }
            NpcIntent::Wait { ring_m } => {
                cmd.turn_with_view = true;
                cmd.stick = steer.map_or_else(|| if duelist { ring_stick(flat, *ring_m, tuning.strafe) } else { Vec2::ZERO }, |s| steer_stick(me.pos, s));
            }
            NpcIntent::Hold | NpcIntent::React(_) => {}
        }
        intent.0 = Some(chosen);
        ch.command = cmd;
    }
}

/// How far over the ground a body keeps its feet, m: who hovers over a place counts as standing on it.
#[must_use]
pub fn hover_m(body: &ActionBody) -> f32 {
    if let MoverMode::Fly { hover: Some(h) } = body.loco.mode { h } else { 0.0 }
}

/// The view toward an [`NpcLook`] point, `None` standing on it.
fn toward(from: WorldPos, NpcLook(at): &NpcLook) -> Option<ViewDir> {
    let to = from.delta_f32(*at);
    (Vec2::new(to.x, to.z).length_squared() > 1e-8).then(|| ViewDir { yaw: to.x.atan2(to.z), pitch: 0.0 })
}

/// The stick toward an [`NpcSteer`] point (world x, z), at its gait.
fn steer_stick(from: WorldPos, steer: &NpcSteer) -> Vec2 {
    let d: Vec3 = from.delta_f32(steer.to);
    Vec2::new(d.x, d.z).normalize_or_zero() * steer.gait.clamp(0.0, 1.0)
}

/// [`DuelistSteer`]: toward or away from the target to stand `goal_m` off it, plus a `strafe` sidestep.
fn ring_stick(to_target: Vec2, goal_m: f32, strafe: f32) -> Vec2 {
    let dir = to_target.normalize_or_zero();
    // tunables: const (unit gain: a metre off the goal is a full stick; the scaffold's only shape)
    let radial = (to_target.length() - goal_m).clamp(-1.0, 1.0);
    (dir * radial + Vec2::new(dir.y, -dir.x) * strafe).clamp_length_max(1.0)
}

