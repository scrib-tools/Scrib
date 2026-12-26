//! Thin Bevy shell for `sf_combat` (`docs/specs/combat.md` "C1b"). The decisions live in
//! `sf_combat` (Bevy-free); this crate schedules them beside `sf_action_bevy`.
//!
//! A combatant is an action-driven character (`ActionCharacter` + `ActionBody`) with a
//! [`Combatant`] (its `sf_combat::Fighter` and `FightState`). Per fixed tick:
//! 1. [`CombatSystems::Gate`] (before `ActionSystems::Step`): `sf_combat::gate` plus the host's
//!    [`Combatant::withheld`] classes into the character's `ActionGate` (`Sense::refused`), and its
//!    [`EquipLoad`] classified into `ActionLoad` (`Sense::load`, C27).
//! 2. `sf_action::step` and the mover run (`sf_action_bevy`; Clip moves move the body by their
//!    root track).
//! 3. [`CombatSystems::Stats`]: the content refreshes its rules' stat tables (empty here).
//! 4. [`CombatSystems::Step`]: `sf_combat::step` over every combatant (vitals, sweeps, contact
//!    order, outcomes, reactions, hit-stop), on the bodies' poses before and after the mover, in
//!    one frame anchored at the first combatant (`WorldPos` deltas, never `Entity`).
//! 5. [`CombatSystems::Apply`]: presentation messages ([`HitLanded`], [`StaminaFlash`],
//!    [`CombatantDied`]). The events other systems read (C15): [`HitLanded`] with its credit and
//!    packets, then [`CombatantDied`] with its killer, in the core's contact order (a killing
//!    hit's `HitLanded` right before its death); the content turns them into crime, quest and
//!    perception input (combat noise).
//!
//! The spec's `Vitals`, `Sweep` and `Resolve` sets are one set here ([`CombatSystems::Step`]): the
//! core runs them in one call so contact order stays deterministic across them.
//!
//! Socket tracks are built at load ([`socket_tracks`]) from the content's cooked clips and
//! skeleton, or read from a text file of timed points where there are no clips (`SocketTracks::from_ron`), into [`CombatData`]; the content also inserts its compiled sheets there and adds
//! their rules and slots to `ActionRules`. Gizmos (feature `debug`): [`CombatGizmos`].
//!
//! Lock-on ([`lock`], C1c): [`SfLockOnPlugin`] keeps each [`LockOwner`]'s `ActionState::lock`
//! before the step and mirrors it to the camera's `LockOn`; [`LockMarkerPlugin`] ([`marker`])
//! draws the screen-space dot on the locked target. Enemy bars ([`bars`], C30): [`EnemyBarsPlugin`]
//! picks the enemy whose health bar the HUD shows (lock, swing aim, last hit) and the boss bar.
//! Projectiles ([`projectile`], C8a): [`projectile::SfProjectilePlugin`] flies them after the step.
//! Swings that meet the world ([`swing_world`]), for what is drawn there: [`swing_world::SwingWorldPlugin`].

use std::collections::HashMap;
use std::marker::PhantomData;

use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::prelude::*;
use sf_action::{CharacterId, ClassSet, Refused, SlotKey, TagId};
use sf_action_bevy::{ActionBody, ActionCharacter, ActionGate, ActionLoad, ActionSystems, ActionTick, PlayerControls};
use sf_anim::{Clip, Skeleton};
use sf_combat::{
    Body, CombatCtx, CombatEvent, CombatOutput, CombatRules, DamageType, Dealt, FightState, Fighter, GuardResult, Movesets, Side, SocketTracks, StatusId,
    Tier, Unit,
};
use sf_coords::WorldPos;

pub mod bar_nodes;
pub mod bars;
pub mod feel;
pub mod flinch;
pub mod harm;
pub mod lock;
pub mod lodge;
pub mod marker;
pub mod npc;
pub mod npc_shot;
pub mod projectile;
mod rest;
pub mod settings;
pub mod shot_line;
pub mod sounds;
mod standard;
pub mod strike;
pub mod swing_path;
pub mod swing_world;
mod tuning;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_bar_nodes;
#[cfg(test)]
mod tests_bars;
#[cfg(test)]
mod tests_burst;
#[cfg(test)]
mod tests_flinch;
#[cfg(test)]
mod tests_lock;
#[cfg(test)]
mod tests_lodge;
#[cfg(test)]
mod tests_marker;
#[cfg(test)]
mod tests_npc;
#[cfg(test)]
mod tests_npc_shot;
#[cfg(test)]
mod tests_projectile;
#[cfg(test)]
mod tests_rest;
#[cfg(test)]
mod tests_shot_line;
#[cfg(test)]
mod tests_settings;
#[cfg(test)]
mod tests_tuning;

pub use bar_nodes::{BarKind, EnemyBarNode, EnemyBarStyle};
pub use bars::{BossBar, BossBarView, CombatHudSettings, EnemyBars, EnemyBarsPlugin, EnemyBarsTuning, Taken, TargetBar};
pub use flinch::{FlinchFeel, FlinchSystems, Flinching};
pub use feel::{HitFeelCue, HitFeelSettings, HitMaterial, StruckMaterial, ThudFeel};
pub use lock::{LockConfig, LockOnAction, LockOwner, SfLockOnPlugin, spawn_lock_action};
pub use sounds::{BlowSounds, SwingCue};
pub use standard::StandardCombat;
pub use marker::{LockMarker, LockMarkerPlugin, LockMarkerShown, LockMarkerStyle, LockMarkerTemplate};

/// The combat sets in `FixedUpdate` (see the crate docs).
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CombatSystems {
    /// Before `ActionSystems::Step`: the lock-on ([`lock`], with [`SfLockOnPlugin`]).
    Lock,
    /// After `ActionSystems::Command`, before [`Self::Gate`]: the NPC token book ([`npc`], with [`npc::NpcFightPlugin`]).
    Tokens,
    /// Before `ActionSystems::Step`: the start gate.
    Gate,
    /// After `ActionSystems::Move`: the content's stat refresh.
    Stats,
    /// Vitals, sweeps, contacts, outcomes, reactions and hit-stop.
    Step,
    /// After [`Self::Step`]: this tick's launches and clears ([`projectile`], with [`projectile::SfProjectilePlugin`]).
    Launch,
    /// The host's targets for the flights ([`projectile::ProjectileTargets`]); runs only while something flies or a shooter looks
    /// along its line ([`shot_line`]).
    Targets,
    /// Projectiles in flight against bodies and the world.
    Delivery,
    /// Presentation messages.
    Apply,
    /// After [`Self::Apply`]: the accepted hits of flights that stay in bodies ([`lodge::ShotTaken`]).
    Taken,
    /// After [`Self::Taken`], the host's answer between them: things go into bodies ([`lodge::LodgeProjectile`]).
    Lodge,
}

/// The combat layer with rules `R` (the content's `CombatRules` resource; one monomorphization, in
/// the game). Needs `sf_action_bevy::SfActionPlugin`.
pub struct SfCombatPlugin<R> {
    _rules: PhantomData<fn() -> R>,
}

impl<R> Default for SfCombatPlugin<R> {
    fn default() -> Self {
        Self { _rules: PhantomData }
    }
}

impl<R: CombatRules + Resource> Plugin for SfCombatPlugin<R> {
    fn build(&self, app: &mut App) {
        tuning::add(app);
        app.init_resource::<CombatData>()
            .init_resource::<CombatLoadTiers>()
            .add_message::<HitLanded>()
            .add_message::<StaminaFlash>()
            .add_message::<CombatantDied>()
            .add_message::<ItemUse>()
            .add_message::<ItemUseCancelled>()
            .add_message::<CastCue>()
            .add_message::<ShotReleased>()
            .add_message::<LandShot>()
            .init_resource::<HitFeelSettings>()
            .init_resource::<ThudFeel>()
            .init_resource::<FlinchFeel>()
            .init_resource::<BlowSounds>()
            .add_message::<SwingCue>()
            .add_message::<HitFeelCue>()
            .add_message::<bevy_input::gamepad::GamepadRumbleRequest>()
            .configure_sets(FixedUpdate, CombatSystems::Gate.after(ActionSystems::Command).before(ActionSystems::Step))
            .configure_sets(FixedUpdate, (CombatSystems::Stats, CombatSystems::Step, CombatSystems::Apply).chain().after(ActionSystems::Move))
            .add_systems(FixedUpdate, gate::<R>.in_set(CombatSystems::Gate))
            .add_systems(FixedUpdate, step::<R>.in_set(CombatSystems::Step))
            .add_systems(FixedUpdate, (feel::hit_feel.run_if(rest::struck), feel::thuds.run_if(rest::rumbles), flinch::start.run_if(rest::struck), sounds::swings.run_if(rest::swinging)).in_set(CombatSystems::Apply))
            .add_systems(bevy_app::Update, flinch::run.in_set(FlinchSystems).run_if(any_with_component::<Flinching>));
        // Only where Bevy's gizmo plugin runs (`GizmoConfigStore`): a headless app or test built
        // with `debug` (`--all-features`) has none, and `Gizmos` would fail validation.
        app.init_resource::<CombatGizmos>();
        #[cfg(feature = "debug")]
        app.add_systems(bevy_app::Update, trace_with_gizmos)
            .add_systems(bevy_app::PostUpdate, draw_gizmos.run_if(resource_exists::<bevy_gizmos::config::GizmoConfigStore>));
    }
}

/// Every loaded moveset sheet and the socket tracks of their slots (the content fills it at load).
#[derive(Resource, Default)]
pub struct CombatData {
    pub movesets: Movesets,
    pub sockets: SocketTracks,
    /// The active difficulty row (C28; set by the settings bridge, C28c). `None`: no scaling of damage or windups.
    pub difficulty: Option<sf_combat::difficulty::DifficultyRow>,
    /// How strong the assists are (`combat.assist.*`; set by the same bridge).
    pub assist: sf_combat::difficulty::AssistTuning,
    /// Whether and how fast fighters lean into their swings (`combat.lean.*`, live); without them: never.
    pub lean: sf_combat::LeanRules,
    /// The last step's events (tests, overlays); cleared each tick.
    pub events: Vec<CombatEvent>,
    /// Record the swept blades ([`CombatData::trails`]); the gizmo toggle sets it.
    pub trace: bool,
    /// With `trace`: each attacker's last swing as the sweep tested it, sub-step by sub-step.
    pub trails: Vec<TrailRecord>,
}

/// One hit row's swept blade over one tick ([`CombatData::trails`]): `trail`'s points are
/// relative to `anchor`.
#[derive(Clone, Debug, PartialEq)]
pub struct TrailRecord {
    pub attacker: Entity,
    /// The swing's start tick (a new swing replaces the attacker's records).
    pub swing: sf_action::Tick,
    pub anchor: WorldPos,
    pub trail: sf_combat::Trail,
}

/// A whiff as one log line: who swung what, who stood nearest and why the row landed on no one.
#[must_use]
pub fn whiff_line(attacker: &str, mov: &str, hit: u8, defender: &str, reason: sf_combat::WhiffReason, blade: bevy_math::Vec3) -> String {
    use sf_combat::WhiffReason;
    let why = match reason {
        WhiffReason::OutOfReach { dist, reach } => format!("out of reach ({dist:.2} m away, the blade reaches {reach:.2} m)"),
        WhiffReason::OutsideWindow { gap } => format!("window closed (the blade met the body only outside the hit window; {:.0} mm off inside it)", gap * 1000.0),
        WhiffReason::Gap { gap, shape: None } => format!("{:.0} mm beside the body", gap * 1000.0),
        WhiffReason::Gap { gap, shape: Some(s) } => format!("{:.0} mm beside limb {s}", gap * 1000.0),
    };
    let at = if matches!(reason, WhiffReason::OutOfReach { .. }) {
        String::new()
    } else {
        let (side, depth) = (if blade.x < 0.0 { "right" } else { "left" }, if blade.z < 0.0 { "short" } else { "beyond" });
        format!("; the blade {:.2} m over its feet, {:.2} m {depth}, {:.2} m to the {side}", blade.y, blade.z.abs(), blade.x.abs())
    };
    format!("combat whiff: {attacker} {mov} hit {hit} missed {defender}: {why}{at}")
}

/// A swing as it begins, for its log line: where the foe stands then, which a hit or whiff line can no longer tell.
struct Begun {
    who: CharacterId,
    mov: sf_action::RuleKey,
    foe: CharacterId,
    dist_m: f32,
    /// The foe's feet over the swinger's, m.
    up_m: f32,
    /// How far the foe stands beside the way the swinger faces, degrees (0..=180).
    off_deg: f32,
    locked: bool,
}

impl Begun {
    /// `u`'s swing toward its locked foe, else the nearest living fighter; `None`: nobody else is there.
    fn of(u: &Unit<'_>, units: &[Unit<'_>]) -> Option<Self> {
        let flat = |foe: &Unit<'_>| {
            let to = foe.body.pos - u.body.pos;
            bevy_math::Vec2::new(to.x, to.z)
        };
        let others = || units.iter().filter(|o| o.fighter.id != u.fighter.id && !o.fighter.dead());
        let lock = u.action.lock.and_then(|t| others().find(|o| o.fighter.id.0 == t.0));
        let foe = lock.or_else(|| others().min_by(|a, b| flat(a).length().total_cmp(&flat(b).length())))?;
        let to = flat(foe);
        let ahead = bevy_math::Vec2::new(u.body.yaw.sin(), u.body.yaw.cos());
        Some(Self { who: u.fighter.id, mov: u.action.mov, foe: foe.fighter.id, dist_m: to.length(), up_m: foe.body.pos.y - u.body.pos.y, off_deg: ahead.angle_to(to).to_degrees().abs(), locked: lock.is_some() })
    }

    fn line(&self, who: &str, mov: &str, foe: &str) -> String {
        format!("combat swing: {who} {mov} at {foe}, {:.2} m away, {:+.2} m up, {:.0} degrees off{}", self.dist_m, self.up_m, self.off_deg, if self.locked { ", locked on" } else { "" })
    }
}

/// One line for each swing that began.
fn log_begun(begun: &[Begun], ids: &HashMap<CharacterId, Entity>, name: &impl Fn(Entity) -> String, move_name: &impl Fn(sf_action::RuleKey) -> String) {
    for b in begun {
        if let (Some(&who), Some(&foe)) = (ids.get(&b.who), ids.get(&b.foe)) {
            bevy_log::info!("{}", b.line(&name(who), &move_name(b.mov), &name(foe)));
        }
    }
}

/// A fighting character: its fighter (vitals, shapes, numbers) and combat state beside its
/// `ActionState`. Requires an `ActionGate` and an `ActionLoad` (the gate writes both).
#[derive(Component, Clone, Debug)]
#[require(ActionGate, ActionLoad)]
pub struct Combatant {
    pub fighter: Fighter,
    pub fight: FightState,
    /// Classes the host withholds on top of the rules' gate (e.g. attacks while the weapon is
    /// sheathed); a press of one is refused like a gated one.
    pub withheld: ClassSet,
    /// Where the body lies while physics holds it: the host writes it each tick before [`CombatSystems::Lock`], `None` as soon as
    /// the body is let go.
    pub lying: Option<sf_combat::Lying>,
    /// Feet and yaw after the last combat step (the sweep's "before" pose).
    last: Option<(WorldPos, f32)>,
}

impl Combatant {
    pub fn new(fighter: Fighter) -> Self {
        Self { fighter, fight: FightState::default(), withheld: ClassSet::EMPTY, lying: None, last: None }
    }

    /// Where a blow finds it, feet and yaw: its root, or where it lies.
    #[must_use]
    pub fn place(&self, body: &ActionBody) -> (WorldPos, f32) {
        self.lying.as_ref().map_or((body.loco.position, body.loco.motion.yaw), |l| (l.feet, l.yaw))
    }

    /// Its hurt shape at [`Self::place`] as what flies tests it: laid along the limbs while physics holds it.
    #[must_use]
    pub fn hurt(&self) -> sf_combat::HurtShape {
        self.lying.as_ref().map_or(self.fighter.hurt, |l| sf_combat::laid(&self.fighter.hurt, &l.limbs))
    }
}

/// A weapon hit landed (presentation: sound, sparks, camera shake; the reaction and hit-stop
/// already run in gameplay).
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct HitLanded {
    pub attacker: Entity,
    pub defender: Entity,
    /// The hit row of the attacker's move.
    pub hit: u8,
    pub point: WorldPos,
    pub kind: TagId,
    pub tier: Tier,
    pub side: Side,
    /// Whether it met a guard (C2b): held (`Additive` tier) or broken.
    pub guard: GuardResult,
    /// The attacker's hit feel weight class (C29).
    pub feel: TagId,
    /// Who gets the blame (crime, quests, perception; C15): the attacker for a weapon hit.
    pub credit: Option<Entity>,
    /// Damage dealt per type, after the rules' armour and resistances (C12).
    pub damage: Dealt<DamageType>,
    /// Status buildup per status (C12), for the effects system.
    pub buildup: Dealt<StatusId>,
    /// The rules' push on the defender's body, N·s (`sf_combat::Outcome::push`): the impulse its physical reaction
    /// takes at `point`, along the blow. 0: none.
    pub push: f32,
    /// Health damage the blow carried before the defender's guard, armour, resistances and the difficulty
    /// (`sf_combat::Outcome::raw`).
    pub raw: f32,
    /// Health damage the armour alone took off (`sf_combat::Outcome::absorbed`).
    pub absorbed: f32,
    /// A shot's own note (`sf_combat::Shot::note`): what the host wrote on it as it left. A blade has none.
    pub note: Option<TagId>,
    /// The launch a shot came from (`sf_combat::Shot::token`), if its host wrote it there. A blade has none.
    pub token: Option<u64>,
}

/// A press was refused by the gate (the HUD flashes the stamina bar).
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct StaminaFlash {
    pub who: Entity,
}

/// A combatant's health reached 0. A hit's death comes right after that hit's [`HitLanded`]
/// (C15).
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct CombatantDied {
    pub who: Entity,
    /// The killing hit's credit; `None`: no one (a stat drain, a fall without a pusher).
    pub killer: Option<Entity>,
}

/// An item-use move reached its sip, or started under `combat.use.spend_on_start` (C32): the host
/// takes one piece of the item it offered `who` (`spend`) and applies it to `who` (`apply`).
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ItemUse {
    pub who: Entity,
    pub spend: bool,
    pub apply: bool,
}

/// An item-use move ended before its sip (a forced reaction, death): nothing applies (C32; HUD, AI).
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ItemUseCancelled {
    pub who: Entity,
}

/// A casting move's moments: the host latches what `who` casts at `Start` and casts it at `Release`.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct CastCue {
    pub who: Entity,
    pub at: CastMoment,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CastMoment {
    Start,
    Release,
    /// Ended before the release (a forced reaction, death): nothing is cast.
    Cancelled,
}

/// A shot's moment came in `who`'s move `mov`, row `hit` (`sf_combat::HitSource::Shot`): the host launches it, drawn to
/// `strength` 0..=1. What it does where it lands: [`sf_combat::Shot::of`] now, [`LandShot`] then.
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct ShotReleased {
    pub who: Entity,
    pub mov: sf_action::RuleKey,
    pub hit: u8,
    pub strength: f32,
}

/// A shot struck `defender`: the next combat step lands it (a defender without a [`Combatant`] then takes nothing).
#[derive(Message, Clone, Debug, PartialEq)]
pub struct LandShot {
    pub shot: sf_combat::Shot,
    /// Who shot it: the attacker and the blame of the hit's messages, also when it fights no more by then (its entity may be
    /// gone).
    pub by: Entity,
    pub defender: Entity,
    pub at: WorldPos,
    /// The way it flew (any length).
    pub direction: bevy_math::Vec3,
}

/// Bakes the weapon socket track of each slot clip: the socket joint `bone` in root space at
/// 60 Hz (`sf_anim::sample_socket_track`), with its reach bound. Run once at load.
pub fn socket_tracks<'a>(skeleton: &Skeleton, bone: usize, clips: impl IntoIterator<Item = (SlotKey, &'a Clip)>) -> SocketTracks {
    let mut out = SocketTracks::default();
    for (slot, clip) in clips {
        #[allow(clippy::cast_precision_loss)]
        let hz = sf_action::TICK_HZ as f32;
        out.insert(slot, sf_anim::sample_socket_track(skeleton, clip, bone, hz));
    }
    out
}

/// A fighter's equip-load ratio (combat-load.md, C27): worn weight over what it carries
/// comfortably, written by the content at its stat refresh (equip or attribute change). The gate
/// classifies it each tick into the character's `ActionLoad` by [`CombatLoadTiers`]; absent = 0
/// (Light). Gameplay state: the host computes it, presentation never writes it.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct EquipLoad(pub f32);

/// The load tiers the gate classifies [`EquipLoad`] by (`combat.load.*`; the content copies live
/// tunable values in).
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct CombatLoadTiers(pub sf_combat::LoadTiers);

#[allow(clippy::needless_pass_by_value)]
fn gate<R: CombatRules + Resource>(
    rules: Res<R>,
    tiers: Res<CombatLoadTiers>,
    mut fighters: Query<(&Combatant, Option<&EquipLoad>, &mut ActionGate, &mut ActionLoad)>,
) {
    for (c, equip, mut g, mut l) in &mut fighters {
        let refused = sf_combat::gate(&*rules, &c.fighter, &c.fight).union(c.withheld);
        g.set_if_neq(ActionGate(refused));
        l.set_if_neq(ActionLoad(tiers.0.classify(equip.map_or(0.0, |e| e.0))));
    }
}

/// One fighter of the step; the last pair slows a foe's windup: the assists of a player, whom an AI fights.
type FighterRow = (
    Entity,
    &'static mut Combatant,
    &'static mut ActionCharacter,
    &'static ActionBody,
    Has<PlayerControls>,
    (Option<&'static settings::CombatAssists>, Option<&'static npc::NpcBrain>),
);

#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments, clippy::too_many_lines)] // system parameters
fn step<R: CombatRules + Resource>(
    tick: Res<ActionTick>,
    mut data: ResMut<CombatData>,
    rules: Res<R>,
    mut fighters: Query<FighterRow>,
    names: Query<&Name>,
    mut hits: MessageWriter<HitLanded>,
    mut deaths: MessageWriter<CombatantDied>,
    mut uses: MessageWriter<ItemUse>,
    mut cancels: MessageWriter<ItemUseCancelled>,
    mut casts: MessageWriter<CastCue>,
    (mut released, mut landing, mut flashes): (MessageWriter<ShotReleased>, MessageReader<LandShot>, MessageWriter<StaminaFlash>),
) {
    let mut rows: Vec<_> = fighters.iter_mut().collect();
    // Deterministic order (co-op, replays): by character id, not by archetype iteration.
    rows.sort_by_key(|(_, _, c, ..)| c.id);
    let Some(anchor) = rows.first().map(|(_, _, _, b, ..)| b.loco.position) else { return };
    let entities: Vec<Entity> = rows.iter().map(|(e, ..)| *e).collect();
    // A gate refusal this tick flashes the stamina bar.
    flashes.write_batch(rows.iter().filter(|(_, _, c, ..)| c.output.refusals.iter().any(|r| r.reason == Refused::Gate)).map(|(who, ..)| StaminaFlash { who: *who }));
    let mut units: Vec<Unit<'_>> = rows
        .iter_mut()
        .map(|(_, combatant, character, body, player, (assists, brain))| {
            let (pos, yaw) = combatant.place(body);
            // Physics put it there: it has no way from its root to there, nor back.
            let lies = combatant.lying.is_some();
            let (prev_pos, prev_yaw) = combatant.last.filter(|_| !lies).unwrap_or((pos, yaw));
            let body = Body { pos: anchor.delta_f32(pos), yaw, prev_pos: anchor.delta_f32(prev_pos), prev_yaw };
            combatant.last = (!lies).then_some((pos, yaw));
            let (combatant, character) = (&mut **combatant, &mut **character);
            Unit { fighter: &mut combatant.fighter, fight: &mut combatant.fight, action: &mut character.state, output: &character.output, body, lying: combatant.lying.as_ref().map(|l| &*l.limbs), swing_pitch: character.command.swing_pitch, player: *player, assists: assists.map_or_else(Default::default, |a| a.0), foe: brain.and_then(|b| b.target) }
        })
        .collect();
    let mut shooters: HashMap<_, Entity> = HashMap::new();
    let shots: Vec<_> = landing
        .read()
        .filter_map(|l| {
            shooters.insert(l.shot.by.id, l.by);
            let i = entities.iter().position(|&e| e == l.defender)?;
            Some(sf_combat::ShotContact { shot: l.shot.clone(), defender: units[i].fighter.id, point: anchor.delta_f32(l.at), direction: l.direction })
        })
        .collect();
    let ctx = CombatCtx { tick: tick.0, movesets: &data.movesets, sockets: &data.sockets, difficulty: data.difficulty.as_ref(), assist: data.assist, lean: data.lean, shots: &shots, trace: data.trace };
    let mut out = CombatOutput::default();
    // What each fighter was doing as the blow came (a hit's log line): the step forces its reaction over it.
    let doing: Vec<_> = units.iter().map(|u| (u.fighter.id, (u.action.mov, u.output.clock.0, u.action.lock.is_some()))).collect();
    sf_combat::step(&ctx, &mut units, &*rules, &mut out);
    let begins = units.iter().any(|u| u.fight.swing.as_ref().is_some_and(|s| s.start == tick.0));
    if out.events.is_empty() && !begins && !data.trace && data.trails.is_empty() {
        // Nothing to tell: the data is left alone, not marked as changed.
        if !data.events.is_empty() {
            data.events.clear();
        }
        return;
    }
    let data = &mut *data;
    let mut ids = shooters;
    ids.extend(units.iter().zip(&entities).map(|(u, &e)| (u.fighter.id, e)));
    let swings: HashMap<_, _> = units.iter().filter_map(|u| u.fight.swing.as_ref().map(|s| (u.fighter.id, s.start))).collect();
    let begun: Vec<_> = units.iter().filter(|u| u.fight.swing.as_ref().is_some_and(|s| s.start == tick.0)).filter_map(|u| Begun::of(u, &units)).collect();
    drop(units);
    keep_trails(data, &mut out, &ids, &swings, anchor);
    let name = |e: Entity| names.get(e).map_or_else(|_| format!("{e}"), |n| n.as_str().to_owned());
    let movesets = &data.movesets;
    let move_name = |key: sf_action::RuleKey| movesets.sheets.values().find_map(|s| s.moves.moves.get(&key)).map_or_else(|| format!("{key:?}"), |m| m.id.clone());
    log_begun(&begun, &ids, &name, &move_name);
    for e in &out.events {
        match *e {
            CombatEvent::HitLanded { attacker, defender, hit, point, kind, tier, side, guard, feel, credit, damage, buildup, push, raw, absorbed, note, token, .. } => {
                let state = doing.iter().find(|d| d.0 == defender).map_or_else(String::new, |&(_, (mov, at, lock))| {
                    format!(", from the {side:?} during {} at {:.2} s{}", move_name(mov), at.secs(), if lock { ", locked on" } else { "" })
                });
                if let (Some(&attacker), Some(&defender)) = (ids.get(&attacker), ids.get(&defender)) {
                    let credit = credit.and_then(|c| ids.get(&c).copied());
                    let point = anchor.offset(point);
                    bevy_log::info!("combat hit: {} hit {hit} on {}: {:.1} {guard:?} {tier:?}{state}", name(attacker), name(defender), damage.total());
                    hits.write(HitLanded { attacker, defender, hit, point, kind, tier, side, guard, feel, credit, damage, buildup, push, raw, absorbed, note, token });
                }
            }
            CombatEvent::Died { who, killer } => {
                if let Some(&who) = ids.get(&who) {
                    deaths.write(CombatantDied { who, killer: killer.and_then(|k| ids.get(&k).copied()) });
                }
            }
            CombatEvent::ItemUse { who, spend, apply } => {
                if let Some(&who) = ids.get(&who) {
                    uses.write(ItemUse { who, spend, apply });
                }
            }
            CombatEvent::ItemUseCancelled { who } => {
                if let Some(&who) = ids.get(&who) {
                    cancels.write(ItemUseCancelled { who });
                }
            }
            CombatEvent::CastStart { who } | CombatEvent::CastRelease { who } | CombatEvent::CastCancelled { who } => {
                if let Some(&who) = ids.get(&who) {
                    let at = match *e {
                        CombatEvent::CastStart { .. } => CastMoment::Start,
                        CombatEvent::CastRelease { .. } => CastMoment::Release,
                        _ => CastMoment::Cancelled,
                    };
                    casts.write(CastCue { who, at });
                }
            }
            CombatEvent::ShotReleased { who, mov, hit, strength } => {
                if let Some(&who) = ids.get(&who) {
                    released.write(ShotReleased { who, mov, hit, strength });
                }
            }
            CombatEvent::Whiff { attacker, defender, move_key, hit, reason, blade } => {
                if let (Some(&a), Some(&d)) = (ids.get(&attacker), ids.get(&defender)) {
                    bevy_log::info!("{}", whiff_line(&name(a), &move_name(move_key), hit, &name(d), reason, blade));
                }
            }
            CombatEvent::Evaded { .. } | CombatEvent::Missed { .. } => {}
        }
    }
    data.events = out.events;
}

/// Keeps the blade trails of the running swings for the debug view while it asks for them (`CombatData::trace`).
fn keep_trails(data: &mut CombatData, out: &mut CombatOutput, ids: &HashMap<CharacterId, Entity>, swings: &HashMap<CharacterId, sf_action::Tick>, anchor: WorldPos) {
    if !data.trace {
        data.trails.clear();
        return;
    }
    for t in out.trails.drain(..) {
        let (Some(&attacker), Some(&swing)) = (ids.get(&t.attacker), swings.get(&t.attacker)) else { continue };
        data.trails.retain(|r| r.attacker != attacker || r.swing == swing);
        data.trails.push(TrailRecord { attacker, swing, anchor, trail: t });
    }
}

// --- Gizmos ---------------------------------------------------------------------------------

/// Combat gizmos: the weapon segment of a playing combat move (red while a hit window is open,
/// yellow otherwise), each attacker's last swing as the sweep tested it (orange: every sub-step's
/// blade, [`CombatData::trails`]) and every combatant's hurt volume (green; cyan in i-frames): its
/// limbs posed as the sweep poses them, with their bounding capsule faint, else its capsule and head. Toggle `enabled` (the content binds it to its dev overlay). Drawn only with the `debug` feature
/// and when the app has Bevy's gizmo plugin (`GizmoConfigStore`; headless apps have none); the
/// switch itself always exists, so a test level can offer it in any build.
#[derive(Resource, Clone, Debug, Default)]
pub struct CombatGizmos {
    pub enabled: bool,
}

/// The sweep records its blades ([`CombatData::trace`]) while the gizmos are on.
#[cfg(feature = "debug")]
#[allow(clippy::needless_pass_by_value)]
fn trace_with_gizmos(settings: Res<CombatGizmos>, mut data: ResMut<CombatData>) {
    if data.trace != settings.enabled {
        data.trace = settings.enabled;
    }
}

#[cfg(feature = "debug")]
#[allow(clippy::needless_pass_by_value)]
fn draw_gizmos(
    settings: Res<CombatGizmos>,
    data: Res<CombatData>,
    mut gizmos: bevy_gizmos::gizmos::Gizmos,
    fighters: Query<(&Combatant, &ActionCharacter, &bevy_transform::components::GlobalTransform)>,
    bodies: Query<&ActionBody>,
) {
    use bevy_color::Color;
    use sf_combat::SocketSource;
    if !settings.enabled {
        return;
    }
    // Each attacker's last swing as the sweep tested it: every sub-step's blade (orange), its
    // hilt and tip paths joined.
    let trail = Color::srgb(1.0, 0.5, 0.05);
    for r in &data.trails {
        let Ok(body) = bodies.get(r.attacker) else { continue };
        let at = body.frame_origin.delta_f32(r.anchor);
        let mut last: Option<(bevy_math::Vec3, bevy_math::Vec3)> = None;
        for &(p, q) in &r.trail.segments {
            let (p, q) = (at + p, at + q);
            gizmos.line(p, q, trail);
            if let Some((lp, lq)) = last {
                gizmos.line(lp, p, trail);
                gizmos.line(lq, q, trail);
            }
            last = Some((p, q));
        }
    }
    for (c, character, gt) in &fighters {
        let spec = data.movesets.spec(c.fighter.moveset, character.state.mov);
        let t = character.output.clock.1;
        let iframes = spec.is_some_and(|s| s.iframes_at(t) != sf_combat::HitMask::NONE);
        let hurt = c.fighter.hurt;
        let color = if iframes { Color::srgb(0.2, 0.9, 1.0) } else { Color::srgb(0.2, 1.0, 0.3) };
        // Per-limb hurt shapes, posed as the sweep poses them (the slot's baked track at the move's clock).
        let mut pose = sf_combat::HurtPose::new();
        if let Some(set) = sf_combat::hurt_pose(&data.movesets, &data.sockets, c.fighter.moveset, character.state.mov, t, &mut pose) {
            let mut limbs = sf_combat::PosedLimbs::new();
            set.pose(&pose, bevy_math::Vec3::ZERO, 0.0, &mut limbs);
            let scale = hurt.rig_scale;
            for (a, b, r) in limbs {
                let (a, b, r) = (gt.transform_point(a * scale), gt.transform_point(b * scale), r * scale);
                gizmos.sphere(bevy_math::Isometry3d::from_translation(a), r, color);
                gizmos.sphere(bevy_math::Isometry3d::from_translation(b), r, color);
                gizmos.line(a, b, color);
            }
            // The broad phase's bounding capsule, faint.
            let (lo, hi, r) = (set.bound.0 * scale, set.bound.1 * scale, set.bound.2 * scale);
            let faint = Color::srgba(0.2, 1.0, 0.3, 0.25);
            let (bottom, top) = (gt.transform_point(bevy_math::Vec3::Y * lo), gt.transform_point(bevy_math::Vec3::Y * hi));
            gizmos.sphere(bevy_math::Isometry3d::from_translation(bottom), r, faint);
            gizmos.sphere(bevy_math::Isometry3d::from_translation(top), r, faint);
        } else {
            let (bottom, top) = (gt.transform_point(hurt.bottom), gt.transform_point(hurt.top));
            for p in [bottom, top] {
                gizmos.sphere(bevy_math::Isometry3d::from_translation(p), hurt.radius, color);
            }
            let side = gt.right() * hurt.radius;
            gizmos.line(bottom + side, top + side, color);
            gizmos.line(bottom - side, top - side, color);
            gizmos.sphere(bevy_math::Isometry3d::from_translation(gt.transform_point(hurt.head)), hurt.head_radius, color);
        }
        let Some(spec) = spec else { continue };
        let Some((slot, clip_t)) = spec.slot_at(t) else { continue };
        let Some(track) = data.sockets.socket(slot) else { continue };
        let open = spec.hits.iter().any(|h| h.start <= t && t < h.end);
        let blade = if open { Color::srgb(1.0, 0.15, 0.1) } else { Color::srgb(1.0, 0.9, 0.2) };
        let w = c.fighter.weapon;
        let (a, b) = (gt.transform_point(track.point(clip_t, w.a)), gt.transform_point(track.point(clip_t, w.b)));
        gizmos.line(a, b, blade);
        gizmos.sphere(bevy_math::Isometry3d::from_translation(b), w.radius, blade);
    }
}
