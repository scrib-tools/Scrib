//! Projectiles in flight (combat-delivery.md "C8a, first slice"): the shell of [`sf_combat::projectile`].
//!
//! - **In**: [`LaunchProjectile`]; [`ClearProjectiles`] ends every flight, launches of the same tick included (the host
//!   sends it for another place or a load).
//! - **Tick**, after [`CombatSystems::Step`]: [`CombatSystems::Launch`] takes the messages, [`CombatSystems::Targets`]
//!   is the host's (what else can be hit, [`ProjectileTargets`]; it runs only while something flies or a [`crate::shot_line`] is due),
//!   [`CombatSystems::Delivery`] steps every flight against the bodies and the ground probe `G`.
//! - **Targets**: every [`ActionBody`] but the dead and those the host lists in `skip`, and the host's `extra` bodies
//!   (characters outside the action layer). An entity that is both is one target, its action body.
//! - **Out**: [`ProjectileSpawned`], then exactly one [`ProjectileEnded`] with the same token. Between them the flight is in
//!   [`Projectiles`].
//! - **Bursts** (C8c, [`sf_combat::area`]): a launch with `burst_m` that ends on a character or the world names everyone else
//!   its end reaches in [`ProjectileEnded::reached`], from the very targets of that tick (so the dead, the skipped and the
//!   dodging are spared), whoever launched it included. What reaches whom is the launcher's: it has the distances.
//! - **Fields** ([`sf_combat::field`]): a [`StrikeField`] strikes a whole shape on the tick it is read, against the same bodies and
//!   the same world; [`FieldStruck`] answers each once, also one that was cleared.
//! - **Tokens**: whoever launches takes its token from [`ProjectileTokens`], one count for all of them, so each finds its own
//!   flights in its own store by the token alone.
//! - **In a body** ([`crate::lodge`]): what a body took stays in it, if the spec says so.
//! - A target's last feet come from its body's tick poses, which a teleport resets: a body that jumps across the map is
//!   not swept over it.

use std::marker::PhantomData;

use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::prelude::*;
use bevy_ecs::message::MessageCursor;
use bevy_ecs::schedule::common_conditions::on_message;
use sf_action::{CharacterId, HitMask, TICK_HZ};
use sf_action_bevy::{ActionBody, ActionCharacter, PlayerControls};
use sf_combat::area::{self, Reach};
use sf_combat::field::{self, Looks, Strike, Struck as InField};
use sf_combat::lead::{ALLY_CLEAR_M, LOS_EVERY_TICKS};
use sf_combat::projectile::{End, Ended, Launch, MAX_LIVE, ProjectileId, ProjectileSet, Target, WorldHit};
use sf_combat::{Defence, HurtShape};
use sf_controller::{GroundHit, GroundProbe, ProbeQuery, TickPose};
use sf_coords::WorldPos;
use sf_tunables_bevy::TunablesAppExt;

use crate::lodge::Struck;
use crate::rest::{launches_awake, lines_awake};
use crate::shot_line::{self, ShotLineSettings};
use crate::{CombatData, CombatSystems, Combatant};

/// Puts a projectile in the air on this tick's [`CombatSystems::Launch`]; its token comes from [`ProjectileTokens`].
#[derive(Message, Clone, Debug, PartialEq)]
pub struct LaunchProjectile(pub Launch);

/// Ends every flight, launches still pending included ([`End::Cleared`]).
#[derive(Message, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ClearProjectiles;

/// A projectile took off (presentation; [`Projectiles`] has where it is).
#[derive(Message, Clone, Debug, PartialEq)]
pub struct ProjectileSpawned {
    pub id: ProjectileId,
    pub launch: Launch,
}

/// Someone a burst reaches.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reached {
    pub entity: Entity,
    pub id: CharacterId,
    /// From the point of impact to the nearest point of its hurt shape, m.
    pub distance: f32,
}

/// A flight ended.
#[derive(Message, Clone, Debug, PartialEq)]
pub struct ProjectileEnded {
    pub ended: Ended,
    /// The entity hit, for [`End::Character`].
    pub hit: Option<Entity>,
    /// Who else its burst reaches, by id; never `hit` (module docs, "Bursts").
    pub reached: Vec<Reached>,
}

/// Strikes everyone in a shape on this tick; its token comes from [`ProjectileTokens`].
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct StrikeField {
    pub token: u64,
    pub strike: Strike,
}

/// What a [`StrikeField`] came to.
#[derive(Message, Clone, Debug, PartialEq)]
pub struct FieldStruck {
    pub token: u64,
    pub strike: Strike,
    /// Where it went; `None`: cleared before it struck.
    pub went: Option<InField>,
    /// Who was in it, by id; `distance`: by how much the plain shape had to grow for them, m.
    pub reached: Vec<Reached>,
}

/// The strikes of this tick, between [`CombatSystems::Launch`] and [`CombatSystems::Delivery`].
#[derive(Resource, Clone, Debug, Default)]
pub(crate) struct FieldsDue(pub(crate) Vec<StrikeField>);

/// A shot struck this body, which does not fight: the game makes it a fighter ([`Combatant`]) and takes the mark off, so that the hit,
/// which waits a moment, can land. Whoever lands the shot takes it off if that does not happen.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StruckByShot;

/// Hands out the token of every launch, whoever launches (module docs, "Tokens"). Host state, not saved: no flight is either.
#[derive(Resource, Clone, Debug, Default)]
pub struct ProjectileTokens(u64);

impl ProjectileTokens {
    /// A token nobody else has.
    #[must_use]
    pub fn take(&mut self) -> u64 {
        let token = self.0;
        self.0 += 1;
        token
    }
}

/// Every projectile in the air (host state).
#[derive(Resource, Clone, Debug, Default)]
pub struct Projectiles(pub ProjectileSet);

/// The live tunables (`combat.delivery.projectile.*`, `combat.delivery.area.*`).
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct ProjectileSettings {
    /// At most this many in the air; past it the oldest expires.
    pub max_live: u32,
    /// The world shields from a burst.
    pub area_los: bool,
    pub area_los_lift_m: f32,
    pub area_max_candidates: u32,
}

impl Default for ProjectileSettings {
    fn default() -> Self {
        Self {
            max_live: MAX_LIVE.default_value(),
            area_los: area::LOS.default_value(),
            area_los_lift_m: area::LOS_LIFT_M.default_value(),
            area_max_candidates: area::MAX_CANDIDATES.default_value(),
        }
    }
}

/// A body a projectile can hit that is no [`ActionBody`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BodyTarget {
    pub entity: Entity,
    /// Breaks ties and stays the same through a flight: no id of an action character.
    pub id: CharacterId,
    pub feet: WorldPos,
    pub prev_feet: WorldPos,
    pub yaw: f32,
    pub hurt: HurtShape,
}

/// The host's word on who can be hit this tick, written in [`CombatSystems::Targets`] and emptied by the step.
#[derive(Resource, Clone, Debug, Default)]
pub struct ProjectileTargets {
    pub extra: Vec<BodyTarget>,
    /// Action bodies that are not here (another worldspace, a corpse).
    pub skip: Vec<Entity>,
}

/// Projectiles against the ground probe `G` (the one `SfActionPlugin` uses). Needs `SfCombatPlugin`.
pub struct SfProjectilePlugin<G> {
    _ground: PhantomData<fn() -> G>,
}

impl<G> Default for SfProjectilePlugin<G> {
    fn default() -> Self {
        Self { _ground: PhantomData }
    }
}

impl<G: GroundProbe + Resource> Plugin for SfProjectilePlugin<G> {
    fn build(&self, app: &mut App) {
        app.init_resource::<Projectiles>()
            .init_resource::<ProjectileTokens>()
            .init_resource::<FieldsDue>()
            .init_resource::<ProjectileSettings>()
            .init_resource::<ProjectileTargets>()
            .init_resource::<ShotLineSettings>()
            .add_message::<LaunchProjectile>()
            .add_message::<ClearProjectiles>()
            .add_message::<ProjectileSpawned>()
            .add_message::<ProjectileEnded>()
            .add_message::<StrikeField>()
            .add_message::<FieldStruck>()
            .configure_sets(FixedUpdate, (CombatSystems::Step, CombatSystems::Launch, CombatSystems::Targets, CombatSystems::Delivery, CombatSystems::Apply).chain())
            .configure_sets(FixedUpdate, CombatSystems::Targets.run_if(in_flight.or_else(shot_line::due)))
            .add_systems(FixedUpdate, launch.in_set(CombatSystems::Launch).run_if(launches_awake))
            .add_systems(FixedUpdate, take_fields.in_set(CombatSystems::Launch).run_if(on_message::<StrikeField>))
            .add_systems(FixedUpdate, step::<G>.in_set(CombatSystems::Delivery).run_if(in_flight))
            .add_systems(
                FixedUpdate,
                (shot_line::forget, shot_line::look::<G>, shot_line::drop_targets)
                    .chain()
                    .run_if(lines_awake)
                    .after(CombatSystems::Targets)
                    .before(CombatSystems::Delivery),
            );
        crate::lodge::build(app);
        let _ = app.add_tunable(&MAX_LIVE).bind_resource(|s: &mut ProjectileSettings, v| s.max_live = v);
        let _ = app.add_tunable(&LOS_EVERY_TICKS).bind_resource(|s: &mut ShotLineSettings, v| s.every_ticks = v);
        let _ = app.add_tunable(&ALLY_CLEAR_M).bind_resource(|s: &mut ShotLineSettings, v| s.ally_clear_m = v);
        let _ = app.add_tunable(&area::LOS).bind_resource(|s: &mut ProjectileSettings, v| s.area_los = v);
        let _ = app.add_tunable(&area::LOS_LIFT_M).bind_resource(|s: &mut ProjectileSettings, v| s.area_los_lift_m = v);
        let _ = app.add_tunable(&area::MAX_CANDIDATES).bind_resource(|s: &mut ProjectileSettings, v| s.area_max_candidates = v);
    }
}

#[allow(clippy::needless_pass_by_value)] // system parameters
fn in_flight(projectiles: Res<Projectiles>, fields: Res<FieldsDue>) -> bool {
    !(projectiles.0.is_empty() && fields.0.is_empty())
}

/// The tick's strikes; a clear on the same tick ends them unstruck (the place they were sent in is gone).
#[allow(clippy::needless_pass_by_value)] // system parameters
fn take_fields(mut asked: MessageReader<StrikeField>, clears: Res<Messages<ClearProjectiles>>, mut seen: Local<MessageCursor<ClearProjectiles>>, mut due: ResMut<FieldsDue>, mut out: MessageWriter<FieldStruck>) {
    if seen.read(&clears).count() > 0 {
        out.write_batch(asked.read().map(|f| FieldStruck { token: f.token, strike: f.strike, went: None, reached: Vec::new() }));
    } else {
        due.0.extend(asked.read().copied());
    }
}

/// Where a body whose feet are at `feet` stood a tick ago, from its tick poses (the drawn root's, so only their difference
/// counts).
#[must_use]
pub fn prev_feet(feet: WorldPos, (prev, curr): (TickPose, TickPose)) -> WorldPos {
    feet.offset(curr.position.delta_f32(prev.position))
}

/// The tick's messages into the set.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
pub(crate) fn launch(
    settings: Res<ProjectileSettings>,
    mut projectiles: ResMut<Projectiles>,
    mut launches: MessageReader<LaunchProjectile>,
    mut clears: MessageReader<ClearProjectiles>,
    mut spawned: MessageWriter<ProjectileSpawned>,
    mut ended: MessageWriter<ProjectileEnded>,
) {
    let clear = clears.read().count() > 0;
    if launches.is_empty() && (!clear || projectiles.0.is_empty()) {
        return;
    }
    let mut out = Vec::new();
    // A launch that is cleared at once is no reason to push out the oldest: the cap holds what stays.
    let max = if clear { usize::MAX } else { settings.max_live as usize };
    for LaunchProjectile(l) in launches.read() {
        let id = projectiles.0.launch(l.clone(), max, &mut out);
        spawned.write(ProjectileSpawned { id, launch: l.clone() });
    }
    if clear {
        projectiles.0.clear(&mut out);
    }
    ended.write_batch(out.into_iter().map(|ended| ProjectileEnded { ended, hit: None, reached: Vec::new() }));
}

/// `GroundHit::body` names a body only where it can move, `struck` every one.
fn world_hit(h: GroundHit) -> WorldHit {
    WorldHit { distance: h.distance, normal: h.normal, surface: h.surface.0, on_mover: h.body.is_some(), body: h.struck.map(|b| b.0) }
}

/// What may be struck: who it is, where, its fighter, and whether a player plays it.
type Bodies = (Entity, &'static ActionCharacter, &'static ActionBody, Option<&'static Combatant>, Has<PlayerControls>);

/// One tick of every flight.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
pub(crate) fn step<G: GroundProbe + Resource>(
    ground: Option<Res<G>>,
    settings: Res<ProjectileSettings>,
    data: Option<Res<CombatData>>,
    (mut projectiles, mut fields): (ResMut<Projectiles>, ResMut<FieldsDue>),
    mut flights: ResMut<Struck>,
    mut others: ResMut<ProjectileTargets>,
    bodies: Query<Bodies>,
    (mut ended, mut struck_fields): (MessageWriter<ProjectileEnded>, MessageWriter<FieldStruck>),
) {
    let ProjectileTargets { extra, skip } = std::mem::take(&mut *others);
    let mut who: Vec<Entity> = Vec::new();
    let mut targets: Vec<Target> = Vec::new();
    for (e, c, body, combatant, player) in &bodies {
        if skip.contains(&e) || combatant.is_some_and(|k| k.fighter.dead()) {
            continue;
        }
        // Flags are a melee row's: a projectile has none, so any open i-frame that counts lets it through.
        let t = c.output.clock.1;
        let defence = data.as_ref().zip(combatant).map_or(Defence::Open, |(d, k)| d.movesets.defence(k.fighter.moveset, c.state.mov, t, HitMask::NONE, player));
        let (feet, yaw) = combatant.map_or((body.loco.position, body.loco.motion.yaw), |k| k.place(body));
        let lies = combatant.is_some_and(|k| k.lying.is_some());
        // Down without physics: the clip has it on the ground.
        let clip = data.as_ref().zip(combatant).filter(|_| defence == Defence::Lying && !lies);
        let clip = clip.and_then(|(d, k)| Some(sf_combat::laid(&k.fighter.hurt, &sf_combat::posed_limbs(&d.movesets, &d.sockets, &k.fighter, c.state.mov, t)?)));
        who.push(e);
        targets.push(Target {
            id: c.id,
            feet,
            prev_feet: if lies { feet } else { prev_feet(feet, body.poses()) },
            yaw,
            hurt: clip.unwrap_or_else(|| combatant.map_or_else(|| HurtShape::from_capsule(body.params.radius, body.params.height), Combatant::hurt)),
            evading: defence == Defence::Evading,
        });
    }
    for t in extra {
        if bodies.contains(t.entity) {
            continue;
        }
        who.push(t.entity);
        targets.push(Target { id: t.id, feet: t.feet, prev_feet: t.prev_feet, yaw: t.yaw, hurt: t.hurt, evading: false });
    }
    #[allow(clippy::cast_precision_loss)]
    let dt = 1.0 / TICK_HZ as f32;
    let probe = ground.as_deref();
    let world = |from: WorldPos, dir, len, radius| probe?.probe_one(ProbeQuery::sphere(from, dir, len, radius)).map(world_hit);
    let named = |reached: &[Reach]| -> Vec<Reached> { reached.iter().map(|r| Reached { entity: who[r.index], id: targets[r.index].id, distance: r.distance }).collect() };
    let looks = Looks { max: settings.area_max_candidates as usize, los: settings.area_los, lift_m: settings.area_los_lift_m };
    let ray = |from: WorldPos, dir, len| probe?.probe_one(ProbeQuery::ray(from, dir, len)).map(|h| h.distance);
    struck_fields.write_batch(std::mem::take(&mut fields.0).into_iter().map(|StrikeField { token, strike }| {
        let went = field::strike(&strike, &targets, looks, ray);
        FieldStruck { token, strike, reached: named(&went.reached), went: Some(went) }
    }));
    let mut out = Vec::new();
    projectiles.0.step(dt, &targets, world, &mut out);
    ended.write_batch(out.into_iter().map(|ended| {
        let struck = match ended.end {
            End::Character(id) => Some(id),
            _ => None,
        };
        let hit = struck.and_then(|id| targets.iter().position(|t| t.id == id)).map(|i| who[i]);
        flights.keep(&ended, hit, settings.max_live as usize);
        ProjectileEnded { ended, hit, reached: named(&burst(&ended, struck, &targets, &settings, probe)) }
    }));
}

/// Who the burst of `ended` reaches besides the body it `struck`.
fn burst<G: GroundProbe>(ended: &Ended, struck: Option<CharacterId>, targets: &[Target], settings: &ProjectileSettings, probe: Option<&G>) -> Vec<Reach> {
    if ended.burst_m <= 0.0 {
        return Vec::new();
    }
    let ray = |from: WorldPos, dir, len| probe?.probe_one(ProbeQuery::ray(from, dir, len)).map(|h| h.distance);
    let sees = settings.area_los.then(|| area::lifted(ended.at, ended.normal, settings.area_los_lift_m, ray));
    area::reach(ended.at, ended.burst_m, targets, struck, settings.area_max_candidates as usize, |core| {
        sees.is_none_or(|from| area::clear(from, core, ray))
    })
}
