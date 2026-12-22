//! What a flying spell looks like (superfargoth combat-delivery.md "C8a, first slice"): a model and a light that follow each
//! bolt of [`super::bolts`]. Presentation only: it reads the flights and writes nothing they read.
//!
//! - **Model**: the bolt static of the first entry's magic effect (`MGEF` `BVFX`), its model as a runtime import. No static, a
//!   static without a model or a model that does not load: a glowing ball in the effect's colour, of the radius the flight hits
//!   with (`sf.combat.projectile` `radius`), as bright as `magic.bolt.ball.glow`.
//! - **Light**: `magic.bolt.light.radius_m` in the effect's colour (white without one), calibrated as a placed lamp
//!   ([`LightCalibration`]), without shadows. Both are read when the bolt is first seen.
//! - **Place**: under the active worldspace's root, between the flight's last two ticks as every body is drawn, in grid
//!   coordinates; the model's front along the flight.
//! - **Life**: one [`BoltLook`] for each flight in [`Projectiles`] after the tick's step, gone on the tick its flight is. A
//!   flight launched and ended in one tick never has any.
//! - Where nothing is drawn (no assets, no worldspace) nothing runs ([`drawable`]).

use std::collections::{BTreeMap, BTreeSet};

use bevy_app::prelude::*;
use bevy_asset::{AssetServer, Assets, Handle};
use bevy_camera::visibility::Visibility;
use bevy_color::LinearRgba;
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_light::NotShadowCaster;
use bevy_log::warn;
use bevy_math::Vec3;
use bevy_mesh::{Mesh, Mesh3d};
use bevy_pbr::{MeshMaterial3d, StandardMaterial};
use bevy_shape::Sphere;
use bevy_time::{Fixed, Time};
use bevy_transform::components::Transform;
use bevy_world_serialization::{WorldAsset, WorldAssetRoot};
use big_space::prelude::CellCoord;
use mw_assets::LightCalibration;
use mw_boot_bevy::hot_reload::LiveRecords;
use mw_effects::{MwEffectInfo, MwEffects};
use mw_world::{LightAnimation, LightInfo};
use sf_combat_bevy::CombatSystems;
use sf_combat_bevy::projectile::{ProjectileSpawned, Projectiles};
use sf_coords::WorldPos;
use sf_effects_bevy::sf_effects::EffectKey;
use sf_records::{RecordDb, RecordId};
use sf_tunables_bevy::TunablesAppExt;
use sf_tunables_bevy::sf_tunables::{AnyDef, Def, Group, Lifetime, Net, Scope, Source, Unit, def};
use sf_world_bevy::{ActiveWorldspace, SubtreeLayers, WorldspaceRegistry, to_grid};

use super::bolts::BoltsInFlight;
use crate::effects::MwEffectsRes;
use crate::stats::MwStats;

/// The light of an effect without a colour, sRGB.
// tunables: const (neutral: a multiplier of nothing)
pub(super) const NO_COLOUR: [f32; 3] = [1.0; 3];

pub const LIGHT_RADIUS: Def<f32> = def!(float "magic.bolt.light.radius_m" = 0.94)
    .range(0.0, 20.0)
    .unit(Unit::Meters)
    .help("Radius of a flying spell's light, as a lamp's (from the next bolt on; 0: no light)")
    .source(Source::Reference("OpenMW ca5e2576 apps/openmw/mwworld/projectilemanager.cpp:321, 66 units"))
    .group(Group::Effects)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

pub const BALL_GLOW: Def<f32> = def!(float "magic.bolt.ball.glow" = 4.0)
    .range(0.0, 100.0)
    .unit(Unit::Ratio)
    .help("Brightness of the ball a spell without a model flies as; 1 = a fully lit surface (from the next bolt on)")
    .source(Source::Guess)
    .group(Group::Effects)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// The look's tunables (the game catalog lists them).
pub const TUNABLES: &[&dyn AnyDef] = &[&LIGHT_RADIUS, &BALL_GLOW];

/// The live values of [`TUNABLES`].
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct BoltLookSettings {
    pub light_radius_m: f32,
    pub ball_glow: f32,
}

impl Default for BoltLookSettings {
    fn default() -> Self {
        Self { light_radius_m: LIGHT_RADIUS.default_value(), ball_glow: BALL_GLOW.default_value() }
    }
}

/// The drawn side of the flight of `token`: it carries the light, its one child of ours the [`BoltBody`].
#[derive(Component, Clone, Debug, PartialEq)]
pub struct BoltLook {
    pub token: u64,
    /// Where the flight was at the last two ticks.
    prev: WorldPos,
    curr: WorldPos,
    /// The ball it is, or becomes when its model does not load: colour (sRGB) and radius, m.
    color: [f32; 3],
    radius: f32,
}

/// What is seen of a bolt besides its light: the effect's model, or the ball.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoltBody {
    Model,
    Ball,
}

/// Gives every new bolt its look, in `FixedUpdate`.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct BoltLooks;

/// What was already warned about: each fault once in a run.
#[derive(Resource, Clone, Debug, Default)]
pub(super) struct Warned(pub(super) BTreeSet<String>);

impl Warned {
    fn once(&mut self, fault: String) {
        if !self.0.contains(&fault) {
            warn!("cast: {fault}");
            self.0.insert(fault);
        }
    }
}

/// Registers the look ([`super::add`] calls it).
pub(super) fn add(app: &mut App) {
    app.init_resource::<BoltLookSettings>()
        .init_resource::<Warned>()
        .register_tunables(TUNABLES)
        .add_message::<ProjectileSpawned>()
        .add_systems(FixedUpdate, follow_flights.in_set(BoltLooks).after(CombatSystems::Delivery).run_if(drawable))
        .add_systems(RunFixedMainLoop, place.in_set(RunFixedMainLoopSystems::AfterFixedMainLoop))
        .add_systems(Update, replace_failed.run_if(drawable));
    let _ = app.add_tunable(&LIGHT_RADIUS).bind_resource(|s: &mut BoltLookSettings, v| s.light_radius_m = v);
    let _ = app.add_tunable(&BALL_GLOW).bind_resource(|s: &mut BoltLookSettings, v| s.ball_glow = v);
}

/// Whether this app has what a look is made of.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn drawable(
    flights: Option<Res<Projectiles>>,
    places: Option<Res<WorldspaceRegistry>>,
    server: Option<Res<AssetServer>>,
    models: Option<Res<Assets<WorldAsset>>>,
    meshes: Option<Res<Assets<Mesh>>>,
    materials: Option<Res<Assets<StandardMaterial>>>,
) -> bool {
    flights.is_some() && places.is_some() && server.is_some() && models.is_some() && meshes.is_some() && materials.is_some()
}

/// The model of `effect`'s bolt, or what is missing.
fn model(db: Option<&RecordDb>, fx: Option<&MwEffects>, effect: &EffectKey) -> Result<String, String> {
    let of = bolt_static(fx, effect).ok_or_else(|| format!("{effect} has no bolt static, it flies as a ball"))?;
    db.and_then(|db| crate::item_pictures::model(db, &RecordId::new(of))).ok_or_else(|| format!("the bolt static {of} of {effect} has no model, it flies as a ball"))
}

fn bolt_static<'a>(fx: Option<&'a MwEffects>, effect: &EffectKey) -> Option<&'a str> {
    info(fx, effect).map(|i| i.presentation.bolt_static.as_str()).filter(|s| !s.is_empty())
}

fn info<'a>(fx: Option<&'a MwEffects>, effect: &EffectKey) -> Option<&'a MwEffectInfo> {
    fx.and_then(|fx| fx.info_by_key(effect))
}

/// `effect`'s light colour, sRGB 0..=1, or what is missing. Black lights nothing: as good as none.
pub(super) fn colour(fx: Option<&MwEffects>, effect: &EffectKey) -> Result<[f32; 3], String> {
    let (r, g, b) = info(fx, effect).map(|i| i.presentation.colour).unwrap_or_default();
    let c = [r, g, b].map(|v| v.clamp(0, 255));
    if c == [0; 3] {
        return Err(format!("{effect} has no light colour, its bolt is white"));
    }
    #[allow(clippy::cast_precision_loss, reason = "0..=255")]
    Ok(c.map(|v| v as f32 / 255.0))
}

/// Where a look's model and colour come from.
#[derive(SystemParam)]
struct Content<'w> {
    live: Option<Res<'w, LiveRecords>>,
    stats: Option<Res<'w, MwStats>>,
    fx: Option<Res<'w, MwEffectsRes>>,
    warned: ResMut<'w, Warned>,
}

impl Content<'_> {
    /// The model (`None`: the ball) and colour of `effect`'s bolt.
    fn of(&mut self, effect: &EffectKey) -> (Option<String>, [f32; 3]) {
        let db = self.live.as_ref().map(|l| &*l.0).or_else(|| self.stats.as_ref().map(|s| &*s.db));
        let fx = self.fx.as_ref().map(|f| &*f.0);
        let (model, colour) = (model(db, fx, effect), colour(fx, effect));
        (model.map_err(|e| self.warned.once(e)).ok(), colour.map_err(|e| self.warned.once(e)).unwrap_or(NO_COLOUR))
    }
}

/// Makes the balls.
#[derive(SystemParam)]
struct Balls<'w> {
    settings: Res<'w, BoltLookSettings>,
    meshes: ResMut<'w, Assets<Mesh>>,
    materials: ResMut<'w, Assets<StandardMaterial>>,
}

impl Balls<'_> {
    /// A ball that glows and shades nothing: it is a light.
    fn ball(&mut self, [r, g, b]: [f32; 3], radius: f32) -> impl Bundle + use<> {
        let mut material = StandardMaterial { base_color: LinearRgba::BLACK.into(), ..StandardMaterial::default() };
        let lit = LinearRgba::from(bevy_color::Srgba::rgb(r, g, b));
        let glow = self.settings.ball_glow;
        mw_assets::set_emissive(&mut material, LinearRgba::rgb(lit.red * glow, lit.green * glow, lit.blue * glow));
        (BoltBody::Ball, Mesh3d(self.meshes.add(Sphere::new(radius))), MeshMaterial3d(self.materials.add(material)), NotShadowCaster)
    }
}

/// One look for each flight in the air (module docs, "Life").
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
fn follow_flights(
    mut commands: Commands,
    flights: Res<Projectiles>,
    bolts: Res<BoltsInFlight>,
    mut spawned: MessageReader<ProjectileSpawned>,
    mut looks: Query<(Entity, &mut BoltLook, &mut Transform)>,
    active: Option<Res<ActiveWorldspace>>,
    places: Res<WorldspaceRegistry>,
    calibration: Option<Res<LightCalibration>>,
    server: Res<AssetServer>,
    mut content: Content,
    mut balls: Balls,
) {
    let left_from: BTreeMap<u64, WorldPos> = spawned.read().map(|s| (s.launch.token, s.launch.from)).collect();
    let mut unseen: BTreeMap<u64, _> = flights.0.iter().map(|(_, p)| (p.token, p)).collect();
    for (entity, mut look, mut transform) in &mut looks {
        if let Some(flight) = unseen.remove(&look.token) {
            (look.prev, look.curr) = (look.curr, flight.pos);
            face(&mut transform, flight.vel);
        } else {
            commands.entity(entity).try_despawn();
        }
    }
    let Some(place) = active.as_ref().and_then(|a| a.0.as_ref()).and_then(|id| places.get(id)) else { return };
    for (token, flight) in unseen {
        // Not a spell's: whoever launched it draws it.
        let Some(effect) = bolts.get(token).and_then(|d| d.entries.first()).map(|e| &e.effect) else { continue };
        let (model, color) = content.of(effect);
        let radius = flight.spec.radius;
        let light = LightInfo { color, radius: balls.settings.light_radius_m, animation: LightAnimation::Steady, fire: false };
        let prev = left_from.get(&token).copied().unwrap_or(flight.pos);
        let (cell, mut transform) = to_grid(prev);
        face(&mut transform, flight.vel);
        let look = BoltLook { token, prev, curr: flight.pos, color, radius };
        let look = commands
            .spawn((Name::new(format!("bolt {effect}")), look, cell, transform, Visibility::Inherited, ChildOf(place.root)))
            .id();
        if light.radius > 0.0 {
            let calibration = calibration.as_ref().map(|c| **c).unwrap_or_default();
            commands.entity(look).insert((calibration.point_light(&light), place.layers().light()));
        }
        let mut body = commands.spawn((Transform::IDENTITY, Visibility::Inherited, SubtreeLayers(place.layers().content()), ChildOf(look)));
        match model {
            Some(path) => body.insert((BoltBody::Model, WorldAssetRoot(server.load(path)))),
            None => body.insert(balls.ball(color, radius)),
        };
    }
}

/// Turns a model's front (Morrowind's north, the engine's -Z) along `vel`.
fn face(transform: &mut Transform, vel: Vec3) {
    if vel.length_squared() > 0.0 {
        transform.look_to(vel, Vec3::Y);
    }
}

/// Between the last two ticks (`sf_action_bevy`'s bodies are drawn the same way).
#[allow(clippy::needless_pass_by_value)] // system parameters
fn place(fixed: Option<Res<Time<Fixed>>>, mut looks: Query<(&BoltLook, &mut CellCoord, &mut Transform)>) {
    let alpha = fixed.map_or(1.0, |f| f.overstep_fraction().clamp(0.0, 1.0));
    for (look, mut cell, mut transform) in &mut looks {
        let (to, at) = to_grid(look.prev.offset(look.prev.delta_f32(look.curr) * alpha));
        cell.set_if_neq(to);
        transform.translation = at.translation;
    }
}

/// A model that does not load: its bolts become the ball.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn replace_failed(
    mut commands: Commands,
    bodies: Query<(Entity, &WorldAssetRoot, &SubtreeLayers, &ChildOf), With<BoltBody>>,
    looks: Query<&BoltLook>,
    server: Res<AssetServer>,
    mut warned: ResMut<Warned>,
    mut balls: Balls,
) {
    for (body, model, layers, parent) in &bodies {
        let handle: &Handle<WorldAsset> = &model.0;
        if !server.get_load_state(handle.id()).is_some_and(|s| s.is_failed()) {
            continue;
        }
        let Ok(look) = looks.get(parent.parent()) else { continue };
        warned.once(format!("the bolt model {:?} does not load, it flies as a ball", handle.path()));
        commands.entity(body).try_despawn();
        let ball = balls.ball(look.color, look.radius);
        commands.spawn((Transform::IDENTITY, Visibility::Inherited, layers.clone(), ChildOf(parent.parent()), ball));
    }
}
