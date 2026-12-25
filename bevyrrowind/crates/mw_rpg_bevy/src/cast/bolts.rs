//! Target spells in flight (superfargoth combat-delivery.md "C8a, first slice"): the target entries of a cast leave as one
//! bolt, fly on [`sf_combat_bevy::projectile`] and land on the character it hits.
//!
//! - **Switch**: `magic.bolt.enabled`, off in the game until the owner has passed it. Off, a spell of target entries alone is
//!   not offered ([`super::readied::leaves_as`]) and what is launched all the same is logged and dropped. What is in the air
//!   when it goes off flies on and lands.
//! - **Launch** ([`Launcher::launch`], from [`super::deliver_casts`]): from [`HEIGHT_FRAC`] of the caster's height above its
//!   feet, along the view of its command. The delivery waits in [`BoltsInFlight`] under the flight's token.
//! - **How it flies**: the `sf.combat.projectile` record its source names (`SourceDef::travel`, `Shape::Bolt`), else the one named after the first entry's effect, else [`DEFAULT_BOLT`]; read at
//!   every launch, from the live records in a dev build. A record without a speed takes Morrowind's
//!   ([`mw_effects::bolt_speed_units`]).
//! - **Who can be hit** ([`offer_targets`]): every action body (the framework's), and here every living walker with stats, each only in
//!   the active worldspace.
//! - **Land** ([`land`]): every flight ends once with its token, so the entry always goes; the character hit gets every
//!   entry on the next fixed tick (`Delivery::inflict`), once.
//! - **Burst** ([`burst_radius`], [`reaching`]): where a bolt strikes a character or the world, each entry with an area lands in
//!   full on everyone else within that entry's own radius (`OpenMW` ca5e2576 `mwmechanics/spellcasting.cpp:41-141` `explodeSpell`: per
//!   entry, not again on the actor hit). Whom it reaches is the framework's (`ProjectileEnded::reached`: hurt shapes, walls,
//!   dodges). The caster is reached too, `magic.bolt.burst_hits_caster`: combat-delivery.md "Friendly fire"; `OpenMW`, as
//!   Morrowind, spares them. A bolt that runs out in the air or is cleared bursts nowhere (`OpenMW` `mwworld/projectilemanager.cpp`
//!   `cleanupMagicBolt`: only a hit or water sets one off).
//! - **Fields** ([`field_of`], [`land_fields`]): a source whose way is round the caster, a cone, a beam or a point aimed at
//!   (superfargoth magic.md "Travel shapes") strikes on the tick it leaves; everyone in it gets each entry whose own area
//!   reaches them. The same switch, start and aim as a bolt; round the caster from the middle of the body.
//! - **The world** ([`super::world`]): what a bolt strikes, body or not, is told what arrives there.
//! - **Clear** ([`clear_on_travel`]): a door, a trip or a load (all arrive as `TravelArrived`, also in the same worldspace) and
//!   another active worldspace end every flight.
//!
//! What is seen of a flight: [`super::bolt_look`]. Not yet: its sound and impact, the sound of a burst (its particles: [`super::fx`]), `OpenMW`'s refusal under water, leading a moving target.

use std::collections::BTreeMap;

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_ecs::schedule::common_conditions::on_message;
use bevy_ecs::system::SystemParam;
use bevy_log::info;
use bevy_math::Vec3;
use mw_boot_bevy::hot_reload::LiveRecords;
use mw_game_core::player::{HOST_KEY, PlayerBody};
use mw_player_bevy::vitals::CombatSheet;
use mw_walkers_bevy::physics::Dead;
use mw_walkers_bevy::walkers::ActorSpace;
use sf_action::CharacterId;
use sf_action_bevy::{ActionBody, ActionCharacter};
use sf_combat::HurtShape;
use sf_combat::field::{Field, Strike, balls};
use sf_combat::projectile::{End, Launch, ProjectileSpec};
use sf_combat_bevy::CombatSystems;
use sf_combat_bevy::projectile::{BodyTarget, ClearProjectiles, FieldStruck, LaunchProjectile, ProjectileEnded, ProjectileTargets, ProjectileTokens, Projectiles, StrikeField, prev_feet};
use sf_controller::forward;
use sf_controller_bevy::Mover;
use sf_coords::WorldPos;
use sf_effects_bevy::sf_effects::{Delivery, EffectList, Shape};
use sf_effects_bevy::{EffectCommand, EffectTableRes, SourceTableRes};
use sf_reactions_bevy::Stimulus;
use sf_records::{RecordDb, RecordId};
use sf_stats_bevy::Stats;
use sf_stats_bevy::sf_stats::StatOwner;
use sf_tunables_bevy::TunablesAppExt;
use sf_tunables_bevy::sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};
use sf_tunables_bevy::rest::when;
use sf_world::WorldspaceId;
use sf_world_bevy::{ActiveWorldspace, TravelArrived};

use crate::effects::{MwEffectGmstRes, MwEffectsRes};
use crate::stats::MwStats;
use crate::worn::Enchantments;

use super::world::strike;

/// The `sf.combat.projectile` record a bolt flies as when its first effect has none of its own (`base/records/projectiles.ron`):
/// the one name the code asks for, so the file must keep it.
pub const DEFAULT_BOLT: &str = "spell_bolt";

/// Marks the ids folded from an `ActorKey`: action characters count up from
/// small numbers (`mw_player_bevy::npc_fighters::NPC_FIGHTER_IDS`, 2^32) and never get here.
// tunables: const (id layout)
const WALKER_ID_BIT: u64 = 1 << 63;

pub const ENABLED: Def<bool> = def!(bool "magic.bolt.enabled" = false)
    .help("Target spells fly as a bolt; off: they are not offered, and a launch is dropped")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

pub const HEIGHT_FRAC: Def<f32> = def!(float "magic.bolt.height_frac" = 0.75)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Where a target spell leaves its caster: share of the body's height above the feet")
    .source(Source::Reference("OpenMW ca5e2576 components/misc/constants.hpp:46 TorsoHeight, projectilemanager.cpp:353"))
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

pub const BURST_HITS_CASTER: Def<bool> = def!(bool "magic.bolt.burst_hits_caster" = true)
    .help("A target spell's area reaches its own caster too; off: it spares them, as in Morrowind")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

pub const FIELD_BALL_M: Def<f32> = def!(float "magic.field.ball_every_m" = 1.5)
    .range(0.25, 10.0)
    .unit(Unit::Meters)
    .help("A cone or a beam is shown, and reaches things, as a row of balls this far apart")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// The bolts' tunables (the game catalog lists them).
pub const TUNABLES: &[&dyn AnyDef] = &[&ENABLED, &HEIGHT_FRAC, &BURST_HITS_CASTER, &FIELD_BALL_M];

/// The live values of [`TUNABLES`].
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct BoltSettings {
    pub enabled: bool,
    pub height_frac: f32,
    pub burst_hits_caster: bool,
    pub field_ball_m: f32,
}

impl Default for BoltSettings {
    fn default() -> Self {
        Self {
            enabled: ENABLED.default_value(),
            height_frac: HEIGHT_FRAC.default_value(),
            burst_hits_caster: BURST_HITS_CASTER.default_value(),
            field_ball_m: FIELD_BALL_M.default_value(),
        }
    }
}

/// What every bolt in the air lands, by its flight's token (host state; not saved: a load clears the flights).
#[derive(Resource, Clone, Debug, Default)]
pub struct BoltsInFlight {
    by_token: BTreeMap<u64, Delivery>,
}

impl BoltsInFlight {
    /// What the flight of `token` will land; `None` when it is no spell's.
    #[must_use]
    pub fn get(&self, token: u64) -> Option<&Delivery> {
        self.by_token.get(&token)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.by_token.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.by_token.is_empty()
    }
}

/// Registers the bolts (on the effects layer: [`super::add`] calls it). They fly where `SfProjectilePlugin` runs.
pub(super) fn add(app: &mut App) {
    app.init_resource::<BoltSettings>()
        .init_resource::<BoltsInFlight>()
        .init_resource::<ProjectileTargets>()
        .init_resource::<ProjectileTokens>()
        .register_tunables(TUNABLES)
        .add_message::<LaunchProjectile>()
        .add_message::<ClearProjectiles>()
        .add_message::<StrikeField>()
        .add_message::<FieldStruck>()
        .add_message::<ProjectileEnded>()
        .add_message::<TravelArrived>()
        .add_systems(FixedUpdate, clear_on_travel.before(CombatSystems::Launch))
        .add_systems(FixedUpdate, offer_targets.in_set(CombatSystems::Targets))
        .add_systems(FixedUpdate, land.after(CombatSystems::Delivery).run_if(when(on_message::<ProjectileEnded>)))
        .add_systems(FixedUpdate, land_fields.after(CombatSystems::Delivery).run_if(when(on_message::<FieldStruck>)));
    let _ = app.add_tunable(&ENABLED).bind_resource(|s: &mut BoltSettings, v| s.enabled = v);
    let _ = app.add_tunable(&HEIGHT_FRAC).bind_resource(|s: &mut BoltSettings, v| s.height_frac = v);
    let _ = app.add_tunable(&BURST_HITS_CASTER).bind_resource(|s: &mut BoltSettings, v| s.burst_hits_caster = v);
    let _ = app.add_tunable(&FIELD_BALL_M).bind_resource(|s: &mut BoltSettings, v| s.field_ball_m = v);
}

/// The record a bolt of `effect` flies as (module docs).
fn spec<'a>(db: &'a RecordDb, effect: &str) -> Option<&'a ProjectileSpec> {
    db.get(&RecordId::new(effect)).or_else(|| db.get(&RecordId::new(DEFAULT_BOLT)))
}

/// Whose stats an entity in the world stands for: the player's body has none of its own, and a fighter's may be on its
/// dressed character (its [`CombatSheet`] names them).
pub(super) fn owner_of(stats: Option<&Stats>, sheet: Option<&CombatSheet>, player: bool) -> Option<StatOwner> {
    if player { Some(StatOwner::Player(HOST_KEY)) } else { stats.map(|s| s.owner).or_else(|| sheet.map(|s| s.owner)) }
}

/// Where a body stands, by whose it is: a fighter's action body or a walker's mover.
type Standing = (&'static Stats, Option<&'static ActionBody>, Option<&'static Mover>);

/// Who can cast from a body, and whose stats it has.
type Caster = (&'static ActionCharacter, &'static ActionBody, Option<&'static Stats>, Option<&'static CombatSheet>, Has<PlayerBody>);

/// Sends bolts off (module docs, "Launch").
#[derive(SystemParam)]
pub struct Launcher<'w, 's> {
    settings: Res<'w, BoltSettings>,
    /// There where `SfProjectilePlugin` runs: without it nothing would ever end a flight.
    projectiles: Option<Res<'w, Projectiles>>,
    live: Option<Res<'w, LiveRecords>>,
    stats: Option<Res<'w, MwStats>>,
    sources: Option<Res<'w, SourceTableRes>>,
    enchantments: Option<Res<'w, Enchantments>>,
    fx: Option<Res<'w, MwEffectsRes>>,
    gmst: Option<Res<'w, MwEffectGmstRes>>,
    casters: Query<'w, 's, Caster>,
    standing: Query<'w, 's, Standing>,
    bolts: ResMut<'w, BoltsInFlight>,
    tokens: ResMut<'w, ProjectileTokens>,
    out: MessageWriter<'w, LaunchProjectile>,
    fields: MessageWriter<'w, StrikeField>,
}

impl Launcher<'_, '_> {
    /// The middle of `who`'s body.
    fn middle(&self, who: StatOwner) -> Option<WorldPos> {
        let fighter = self.casters.iter().find(|(_, _, stats, sheet, player)| owner_of(*stats, *sheet, *player) == Some(who)).map(|(_, b, ..)| (b.loco.position, b.params.height));
        let (feet, height) = fighter.or_else(|| {
            let (_, fighter, walker) = self.standing.iter().find(|(s, ..)| s.owner == who)?;
            fighter.map(|b| (b.loco.position, b.params.height)).or_else(|| walker.map(|m| (m.loco.position, m.params.height)))
        })?;
        Some(feet.offset(Vec3::Y * (height / 2.0)))
    }

    /// Launches `d`'s entries; the reason when they cannot fly.
    pub fn launch(&mut self, d: &Delivery) -> Result<(), &'static str> {
        if !self.settings.enabled {
            return Err("magic.bolt.enabled is off");
        }
        if self.projectiles.is_none() {
            return Err("no projectiles in this run");
        }
        let first = d.entries.first().ok_or("no target entries")?;
        let (character, body, ..) =
            self.casters.iter().find(|(_, _, stats, sheet, player)| owner_of(*stats, *sheet, *player) == Some(d.caster)).ok_or("the caster has no body to cast from")?;
        let db = self.live.as_ref().map(|l| &l.0).or_else(|| self.stats.as_ref().map(|s| &s.db)).ok_or("no records")?;
        let source = self.sources.as_ref().filter(|_| d.source.item.is_none()).and_then(|s| s.0.get(&d.source.record));
        let from = body.loco.position.offset(Vec3::Y * (body.params.height * self.settings.height_frac));
        let view = character.command.view;
        let (sin, cos) = view.pitch.sin_cos();
        // What a trigger released goes to whom it answers, not where its carrier looks.
        let way = d.aim.and_then(|who| self.middle(who)).and_then(|to| from.delta_f32(to).try_normalize()).unwrap_or(forward(view.yaw) * cos + Vec3::Y * sin);
        let shape = source.and_then(|s| s.travel.as_ref());
        if let Some(field) = shape.and_then(field_of) {
            let from = if matches!(field, Field::Around { .. }) { body.loco.position.offset(Vec3::Y * (body.params.height / 2.0)) } else { from };
            let spares_owner = !(matches!(field, Field::AtPoint { .. }) && self.settings.burst_hits_caster);
            let strike = Strike { field, from, dir: way, grow_m: burst_radius(d), owner: character.id, spares_owner };
            let token = self.tokens.take();
            self.bolts.by_token.insert(token, d.clone());
            self.fields.write(StrikeField { token, strike });
            return Ok(());
        }
        let named = shape.and_then(|s| if let Shape::Bolt(id) = s { Some(RecordId::new(id)) } else { None });
        let spec = named.map_or_else(|| spec(db, first.effect.as_str()), |id| db.get(&id)).ok_or("no record says how it flies")?.clone();
        let speed = spec.own_speed_at(1.0).or_else(|| {
            let (fx, gmst) = (self.fx.as_ref()?, self.gmst.as_ref()?);
            let id = &d.source.record;
            // An enchantment may share its id with a spell.
            let all = match d.source.item {
                Some(_) => self.enchantments.as_ref().and_then(|t| t.0.get(id)).map(|e| &e.source.effects),
                None => source.map(|s| &s.effects),
            };
            let all = all.unwrap_or(&d.entries);
            Some(mw_world::convert::meters(mw_effects::bolt_speed_units(&fx.0, all, &gmst.0)))
        });
        let speed = speed.filter(|v| *v > 0.0).ok_or("its speed is 0")?;
        let token = self.tokens.take();
        self.bolts.by_token.insert(token, d.clone());
        info!("cast: {} flies at {speed:.1} m/s", d.source.record);
        self.out.write(LaunchProjectile(Launch {
            token,
            owner: character.id,
            spec,
            from,
            vel: way * speed,
            burst_m: burst_radius(d),
        }));
        Ok(())
    }
}

/// A walker's id among the targets: its key folded to 63 bits, stable through a flight.
#[allow(clippy::cast_possible_truncation, reason = "both halves are folded in")]
fn walker_id(owner: StatOwner) -> Option<CharacterId> {
    match owner {
        StatOwner::Actor(key) => Some(CharacterId(((key.0 >> 64) as u64 ^ key.0 as u64) | WALKER_ID_BIT)),
        StatOwner::Player(_) => None,
    }
}

/// Who else can be hit this tick, and which action bodies are not here (module docs).
#[allow(clippy::needless_pass_by_value, clippy::type_complexity)] // system parameters
fn offer_targets(
    active: Option<Res<ActiveWorldspace>>,
    walkers: Query<(Entity, &Mover, &Stats, Option<&ActorSpace>), (Without<Dead>, Without<ActionBody>)>,
    bodies: Query<(Entity, Option<&ActorSpace>, Has<Dead>), With<ActionBody>>,
    mut targets: ResMut<ProjectileTargets>,
) {
    let active = active.as_ref().and_then(|a| a.0.as_ref());
    // Whoever has no worldspace of its own stands in the active one.
    let here = |space: Option<&ActorSpace>| space.is_none_or(|s| active.is_none_or(|a| s.0 == *a));
    targets.skip.extend(bodies.iter().filter(|(_, space, dead)| *dead || !here(*space)).map(|(e, ..)| e));
    targets.extra.extend(walkers.iter().filter(|(.., space)| here(*space)).filter_map(|(entity, mover, stats, _)| {
        let feet = mover.loco.position;
        Some(BodyTarget {
            entity,
            id: walker_id(stats.owner)?,
            feet,
            prev_feet: prev_feet(feet, mover.poses()),
            yaw: mover.loco.motion.yaw,
            hurt: HurtShape::from_capsule(mover.params.radius, mover.params.height),
        })
    }));
}

/// The field a source's way is; `None`: it is another way.
fn field_of(shape: &Shape) -> Option<Field> {
    Some(match *shape {
        Shape::OnSelf | Shape::Touch | Shape::Bolt(_) => return None,
        Shape::Around { radius_m } => Field::Around { radius_m },
        Shape::Cone { angle_deg, length_m } => Field::Cone { angle_deg, length_m },
        Shape::Beam { length_m, radius_m } => Field::Beam { length_m, radius_m },
        Shape::AtPoint { range_m, radius_m } => Field::AtPoint { range_m, radius_m },
    })
}

/// How far the farthest reaching entry of `d` goes, m; 0 without an area.
pub(super) fn burst_radius(d: &Delivery) -> f32 {
    d.entries.iter().map(|e| e.area).fold(0.0, f32::max)
}

/// The part of `d` that lands `distance` m from its impact; `None` when nothing does.
fn reaching(d: &Delivery, distance: f32) -> Option<Delivery> {
    let entries: EffectList = d.entries.iter().filter(|e| e.area > 0.0 && distance <= e.area).cloned().collect();
    (!entries.is_empty()).then(|| Delivery { entries, ..d.clone() })
}

/// A flight that ended lands its entries on the character it hit, if any, and those with an area on whoever its burst reaches;
/// its token goes either way.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(super) fn land(
    settings: Res<BoltSettings>,
    mut ended: MessageReader<ProjectileEnded>,
    mut bolts: ResMut<BoltsInFlight>,
    who: Query<(Option<&Stats>, Option<&CombatSheet>, Has<PlayerBody>)>,
    defs: Option<Res<EffectTableRes>>,
    mut commands: MessageWriter<EffectCommand>,
    mut world: MessageWriter<Stimulus>,
) {
    for end in ended.read() {
        // Not a spell's: whoever launched it answers for it.
        let Some(d) = bolts.by_token.remove(&end.ended.token) else { continue };
        let hit = end.hit.filter(|_| matches!(end.ended.end, End::Character(_)));
        let owner = |e| who.get(e).ok().and_then(|(stats, sheet, player)| owner_of(stats, sheet, player));
        let target = hit.and_then(owner);
        let around: Vec<(StatOwner, Delivery)> = end
            .reached
            .iter()
            .filter_map(|r| Some((owner(r.entity)?, reaching(&d, r.distance)?)))
            .filter(|(o, _)| settings.burst_hits_caster || *o != d.caster)
            .collect();
        info!("cast: {} ends: {:?}, lands on {target:?}, its area on {} more", d.source.record, end.ended.end, around.len());
        if matches!(end.ended.end, End::Character(_) | End::World) {
            world.write_batch(defs.as_ref().and_then(|defs| strike(&defs.0, &d, end.ended.at, burst_radius(&d))));
        }
        if let Some(target) = target {
            commands.write(EffectCommand::new(target, vec![d.inflict()]));
        }
        commands.write_batch(around.into_iter().map(|(who, part)| EffectCommand::new(who, vec![part.inflict()])));
    }
}

/// A field that struck lands on everyone in it the entries whose area reaches them; its token goes either way.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(super) fn land_fields(
    settings: Res<BoltSettings>,
    mut struck: MessageReader<FieldStruck>,
    mut bolts: ResMut<BoltsInFlight>,
    who: Query<(Option<&Stats>, Option<&CombatSheet>, Has<PlayerBody>)>,
    defs: Option<Res<EffectTableRes>>,
    mut commands: MessageWriter<EffectCommand>,
    mut world: MessageWriter<Stimulus>,
) {
    for f in struck.read() {
        let Some(d) = bolts.by_token.remove(&f.token) else { continue };
        let Some(went) = &f.went else { continue };
        info!("cast: {} strikes {} at once", d.source.record, f.reached.len());
        if let Some(defs) = &defs {
            world.write_batch(balls(&f.strike, went, settings.field_ball_m).into_iter().filter_map(|(at, radius)| strike(&defs.0, &d, at, radius)));
        }
        commands.write_batch(f.reached.iter().filter_map(|r| {
            let (stats, sheet, player) = who.get(r.entity).ok()?;
            let entries: EffectList = d.entries.iter().filter(|e| r.distance <= e.area).cloned().collect();
            let part = Delivery { entries, ..d.clone() };
            (!part.entries.is_empty()).then_some(EffectCommand::new(owner_of(stats, sheet, player)?, vec![part.inflict()]))
        }));
    }
}

/// Another place, or the same one loaded again: every flight ends (module docs, "Clear"). `TravelArrived` is written in
/// `Update`; messages are kept until a fixed tick has run, and the reader takes each once.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn clear_on_travel(
    mut arrived: MessageReader<TravelArrived>,
    active: Option<Res<ActiveWorldspace>>,
    mut was: Local<Option<WorldspaceId>>,
    mut out: MessageWriter<ClearProjectiles>,
) {
    let now = active.as_ref().and_then(|a| a.0.as_ref());
    let moved = was.as_ref() != now;
    if moved {
        *was = now.cloned();
    }
    if arrived.read().count() > 0 || moved {
        out.write(ClearProjectiles);
    }
}
