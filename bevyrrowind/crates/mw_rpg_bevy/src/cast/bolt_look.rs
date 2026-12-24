//! What a flying spell looks like (superfargoth combat-delivery.md "C8a, first slice"): a model and a light that follow each
//! bolt of [`super::bolts`]. Where it is drawn, how long and how it is turned: [`sf_shots_bevy::look`].
//!
//! - **Model**: the bolt static of the first entry's magic effect (`MGEF` `BVFX`), its model as a runtime import. No static, a
//!   static without a model or a model that does not load: a glowing ball in the effect's colour, of the radius the flight hits
//!   with (`sf.combat.projectile` `radius`), as bright as `magic.bolt.ball.glow`.
//! - **Light**: `magic.bolt.light.radius_m` in the effect's colour (white without one), calibrated as a placed lamp
//!   ([`LightCalibration`]), without shadows. Both tunables are read when the bolt is first seen.

use bevy_app::prelude::*;
use bevy_color::LinearRgba;
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_pbr::StandardMaterial;
use mw_assets::LightCalibration;
use mw_boot_bevy::hot_reload::LiveRecords;
use mw_effects::{MwEffectInfo, MwEffects};
use mw_world::{LightAnimation, LightInfo};
use sf_effects_bevy::sf_effects::EffectKey;
use sf_records::{RecordDb, RecordId};
use sf_shots_bevy::look::{Drawing, NewLooks, StandIn, Warned};
use sf_tunables_bevy::TunablesAppExt;
use sf_tunables_bevy::sf_tunables::{AnyDef, Def, Group, Lifetime, Net, Scope, Source, Unit, def};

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

/// A [`FlightLook`](sf_shots_bevy::look::FlightLook) that is a spell's: it carries the light.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BoltLook;

/// Registers the look ([`super::add`] calls it).
pub(super) fn add(app: &mut App) {
    sf_shots_bevy::look::add(app);
    app.init_resource::<BoltLookSettings>().register_tunables(TUNABLES).add_systems(FixedUpdate, draw_bolts.in_set(NewLooks));
    let _ = app.add_tunable(&LIGHT_RADIUS).bind_resource(|s: &mut BoltLookSettings, v| s.light_radius_m = v);
    let _ = app.add_tunable(&BALL_GLOW).bind_resource(|s: &mut BoltLookSettings, v| s.ball_glow = v);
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

/// One look for each spell in the air (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
fn draw_bolts(
    mut drawing: Drawing,
    bolts: Res<BoltsInFlight>,
    settings: Res<BoltLookSettings>,
    calibration: Option<Res<LightCalibration>>,
    mut content: Content,
) {
    for new in drawing.unseen() {
        // Not a spell's: whoever launched it draws it.
        let Some(effect) = bolts.get(new.flight.token).and_then(|d| d.entries.first()).map(|e| &e.effect) else { continue };
        let (model, color) = content.of(effect);
        let ball = ball(new.flight.spec.radius, glow(color, settings.ball_glow));
        let light = LightInfo { color, radius: settings.light_radius_m, animation: LightAnimation::Steady, fire: false };
        let lamp = drawing.place().filter(|_| light.radius > 0.0).map(|place| {
            let calibration = calibration.as_ref().map(|c| **c).unwrap_or_default();
            (calibration.point_light(&light), place.layers().light())
        });
        let look = drawing.spawn(&new, format!("bolt {effect}"), model, ball, BoltLook);
        if let Some((look, lamp)) = look.zip(lamp) {
            drawing.commands.entity(look).insert(lamp);
        }
    }
}

/// What a bolt of `radius` without a model flies as, calibrated as every glowing surface of the game.
fn ball(radius: f32, light: LinearRgba) -> StandIn {
    let mut material = StandardMaterial::default();
    mw_assets::set_emissive(&mut material, light);
    StandIn::Glow { radius, emissive: material.emissive, exposure_weight: material.emissive_exposure_weight }
}

/// `color` (sRGB) as the light a ball gives off, `times` as bright as a lit surface.
fn glow([r, g, b]: [f32; 3], times: f32) -> LinearRgba {
    let lit = LinearRgba::from(bevy_color::Srgba::rgb(r, g, b));
    LinearRgba::rgb(lit.red * times, lit.green * times, lit.blue * times)
}
