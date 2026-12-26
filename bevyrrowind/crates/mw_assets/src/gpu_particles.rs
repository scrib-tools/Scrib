//! A model's particle emitters on the GPU system (`superfargoth/docs/specs/particles.md`, "Standing"): [`convert`] says one as an
//! effect of [`sf_fx`], [`StandingFx`] burns it at the particle node. `mw.particles.gpu` picks the path, live; what the effects
//! cannot say ([`Refusal`]) stays on the CPU ([`crate::particles`]) either way. With `mw.particles.stand_ins` an effect of the records
//! burns in place of those that a record knows by their picture ([`Modern`]).

use std::collections::HashMap;
use std::sync::Arc;

use bevy::ecs::system::SystemParam;
use bevy::math::Affine3A;
use bevy::prelude::*;
use mw_nif::anim::{Curve, Timing};
use mw_nif::particles::{EmitFrom, Modifier, ParticleSystem};
use sf_emitters::Terms;
use sf_fx::{Blend, EffectDef, EmitterDef, Facing, FxSource, Library, Light, Shape, Spawn, StandIn, StandIns, StandingFx, StandingFxRuns};
use sf_tunables_bevy::TunablesAppExt;
use sf_tunables_bevy::sf_tunables::{Def, Group, Source, Unit, def};

use crate::animation::{NifAnimation, animated_materials};
use crate::particles::{Flame, ParticleInstance, ParticlesStarted};

/// `mw.particles.gpu`: the models' own emitters (torch flames, chimney smoke, steam) on the GPU particles.
pub const GPU: Def<bool> = def!(bool "mw.particles.gpu" = false)
    .help("Particles of the models (flames, smoke, steam) simulated on the graphics card; off: on the processor, as before")
    .source(Source::Guess)
    .group(Group::Effects);

/// `mw.particles.gpu_distance_m`: an emitter farther from the eye than this is not drawn on that path.
pub const GPU_DISTANCE: Def<f32> = def!(float "mw.particles.gpu_distance_m" = 200.0)
    .range(10.0, 2000.0)
    .unit(Unit::Meters)
    .help("mw.particles.gpu: how far a placed model's particles are seen")
    .source(Source::Guess)
    .group(Group::Effects);

/// `mw.particles.stand_ins`: new flames and smoke (`sf.fx.stand_in` records) in place of the models' own, on the GPU path.
pub const STAND_INS: Def<bool> = def!(bool "mw.particles.stand_ins" = false)
    .help("mw.particles.gpu: new flames and smoke in place of those in the models, where a record names one (records/fx_stand_ins.ron)")
    .source(Source::Guess)
    .group(Group::Effects);

/// Which effect burns in place of which emitter, and the effects themselves; the game sets it from its records, again after a reload.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct Modern {
    pub stand_ins: StandIns,
    pub effects: Library,
}

/// [`GPU`], [`GPU_DISTANCE`] and [`STAND_INS`], live.
#[derive(Resource, Clone, Copy, Debug)]
pub(crate) struct GpuPath {
    pub(crate) on: bool,
    distance_m: f32,
    stand_ins: bool,
}

impl Default for GpuPath {
    fn default() -> Self {
        Self { on: GPU.default_value(), distance_m: GPU_DISTANCE.default_value(), stand_ins: STAND_INS.default_value() }
    }
}

pub(crate) fn add_tunables(app: &mut App) {
    app.init_resource::<GpuPath>().init_resource::<Effects>().init_resource::<Modern>();
    let _ = app.add_tunable(&GPU).bind_resource(|p: &mut GpuPath, v| p.on = v);
    let _ = app.add_tunable(&GPU_DISTANCE).bind_resource(|p: &mut GpuPath, v| p.distance_m = v);
    let _ = app.add_tunable(&STAND_INS).bind_resource(|p: &mut GpuPath, v| p.stand_ins = v);
}

/// Why an emitter stays on the CPU.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Refusal {
    #[error("it emits in a part of its cycle only")]
    Window,
    #[error("it is born along the model's nodes")]
    Nodes,
    #[error("its emitter moves inside the model")]
    Moves,
    #[error("a point pulls at it")]
    Spherical,
    #[error("its material is animated")]
    Animated,
    #[error("its picture has no path")]
    Picture,
    #[error("it neither blends nor adds")]
    Mode,
    #[error("its emitter is mirrored or stretched")]
    Mirrored,
    #[error("the effect is refused: {0}")]
    Effect(String),
}

/// `system`, drawn with `material` and `picture` (an asset server path), as a standing effect of the entity at its particle node.
/// `terms`: those of its emitter class, if one takes it.
///
/// # Errors
/// What the effect format has no word for.
#[allow(clippy::too_many_lines)] // a line for each word of the format
pub fn convert(system: &ParticleSystem, material: &StandardMaterial, picture: Option<String>, terms: Option<Terms>, max_distance_m: f32) -> Result<StandingFx, Refusal> {
    if !system.emits_throughout() {
        return Err(Refusal::Window);
    }
    if system.emit_from != EmitFrom::Box {
        return Err(Refusal::Nodes);
    }
    if system.animated_emitter {
        return Err(Refusal::Moves);
    }
    let texture = Some(picture.ok_or(Refusal::Picture)?);
    let blend = match material.alpha_mode {
        AlphaMode::Add => Blend::Add,
        // As `particles::particle_base`: whatever does not add blends.
        AlphaMode::Blend | AlphaMode::Opaque | AlphaMode::Mask(_) => Blend::Blend,
        _ => return Err(Refusal::Mode),
    };
    let (scale, turn, offset) = Affine3A::from_cols_array(&system.emitter_transform.to_cols_array()).to_scale_rotation_translation();
    if scale.min_element() <= 0.0 || scale.max_element() - scale.min_element() > 1e-3 * scale.max_element() {
        return Err(Refusal::Mirrored);
    }

    let light = if material.unlit {
        Light::Glow { nits: 0.0, on_screen: 1.0 }
    } else if let Some(t) = terms {
        // `scale × mix(1, exposure, weight)` of the CPU path's shader.
        Light::Glow { nits: t.scale * t.weight, on_screen: t.scale * (1.0 - t.weight) }
    } else if Flame::of(material, None).is_some() {
        // Without a class it is lit up to its plain picture (`saturated_light`), and it sits in its own lamp's light.
        Light::Glow { nits: 0.0, on_screen: 1.0 }
    } else {
        Light::Lit
    };
    let base = material.base_color.to_linear().to_f32_array();
    let hue = |c: mw_nif::glam::Vec4| std::array::from_fn(|i| c.to_array()[i] * base[i]);
    let (mut pull, mut color) = (Vec3::ZERO, vec![(0.0, hue(system.initial_color))]);
    let (mut grow_fade, mut start_deg, mut spin_deg_s) = (None, (0.0, 0.0), 0.0);
    for modifier in &system.modifiers {
        match modifier {
            // Steady in the particle node's space.
            Modifier::PlanarGravity { acceleration } => pull += turn.inverse() * Vec3::from_array(acceleration.to_array()),
            Modifier::SphericalGravity { .. } => return Err(Refusal::Spherical),
            Modifier::GrowFade { grow, fade } => {
                if grow_fade.replace((grow.max(0.0), fade.max(0.0))).is_some() {
                    return Err(Refusal::Effect("it grows twice".to_owned()));
                }
            }
            Modifier::Color(curve) => {
                let keys: Vec<_> = curve.keys().map(|(t, v, ..)| (t, hue(v))).collect();
                if !keys.is_empty() {
                    color = keys;
                }
            }
            Modifier::Rotation { speed } => {
                start_deg = (0.0, 360.0);
                spin_deg_s += speed.to_degrees();
            }
        }
    }
    let (grow_s, fade_s) = grow_fade.unwrap_or_default();
    let spread = |middle: f32, by: f32| (middle - by.abs(), middle + by.abs());
    let degrees = |(from, to): (f32, f32)| (from.to_degrees(), to.to_degrees());
    let other = system.lifespan + system.lifespan_variation;
    let emitter = EmitterDef {
        spawn: Spawn::Rate(system.birth_rate),
        shape: Shape::Aimed {
            half: (Vec3::from_array(system.emitter_box.to_array()) * scale * 0.5).to_array(),
            tilt_deg: degrees(spread(system.declination, system.declination_variation)),
            turn_deg: degrees(spread(system.planar_angle, system.planar_angle_variation)),
        },
        speed: spread(system.speed, system.speed_variation),
        life_s: (system.lifespan.min(other), system.lifespan.max(other)),
        gravity: 0.0,
        pull: pull.to_array(),
        drag: 0.0,
        wind: 0.0,
        size_m: vec![(0.0, 2.0 * system.initial_size)],
        grow_s,
        fade_s,
        color,
        start_deg,
        spin_deg_s,
        clings: system.local_space,
        blend,
        light,
        facing: Facing::Camera,
        stretch_s: 0.0,
        tall: 1.0,
        lean: 0.0,
        sway: None,
        lies_s: (0.0, 0.0),
        in_water: false,
        erode: None,
        flipbook: None,
        volume: None,
        coronet: None,
        core: None,
        cover: None,
        soft_m: 0.0,
        texture,
        capacity: u32::try_from(system.max_particles).unwrap_or(u32::MAX),
        inherit_tint: false,
        inherit_size: true,
    };
    let effect = EffectDef { max_distance_m, emitters: vec![emitter] };
    effect.check().map_err(Refusal::Effect)?;
    Ok(StandingFx { effect: FxSource::Made(Arc::new(effect)), offset, turn, size: 1.0 })
}

/// How high `system` reaches over its place, metres in its model: the way of a middling particle and the upper half of its card.
#[must_use]
pub fn height_m(system: &ParticleSystem) -> f32 {
    system.speed.abs() * (system.lifespan + 0.5 * system.lifespan_variation) + system.initial_size
}

/// What is to be seen of an emitter with the new effects on.
enum Seen {
    /// The model's own.
    Own,
    Nothing,
    New(StandingFx),
}

/// What burns in place of `system` with this `picture` (its path alone).
fn stand_in(modern: &Modern, system: &ParticleSystem, picture: &str, max_distance_m: f32) -> Seen {
    // An effect has one place: births all over a model or from a node that moves are the model's own.
    if system.emit_from != EmitFrom::Box || system.animated_emitter {
        return Seen::Own;
    }
    let (id, size) = match modern.stand_ins.pick(picture, height_m(system)) {
        StandIn::Own => return Seen::Own,
        StandIn::Nothing => return Seen::Nothing,
        StandIn::Effect(id, size) => (id, size),
    };
    let Some(effect) = modern.effects.get(id) else {
        warn!("particles: no effect {} to stand in for {picture}: the model's own stays", id.as_str());
        return Seen::Own;
    };
    let effect = if effect.max_distance_m <= max_distance_m { effect.clone() } else { Arc::new(EffectDef { max_distance_m, ..(**effect).clone() }) };
    let (_, turn, offset) = Affine3A::from_cols_array(&system.emitter_transform.to_cols_array()).to_scale_rotation_translation();
    let turn = if turn.is_finite() { turn.normalize() } else { Quat::IDENTITY };
    Seen::New(StandingFx { effect: FxSource::Made(effect), offset, turn, size })
}

/// The way back: `emitter` as a system of a model, for a test level's made-up models. Drawn with material 0.
///
/// # Errors
/// What a model's emitter cannot do.
pub fn as_model(emitter: &EmitterDef) -> Result<ParticleSystem, &'static str> {
    let Spawn::Rate(birth_rate) = emitter.spawn else { return Err("a model's emitter is a stream: spawn Rate") };
    let Shape::Aimed { half, tilt_deg, turn_deg } = emitter.shape else { return Err("a model's emitter is Aimed") };
    if emitter.gravity != 0.0 || emitter.drag != 0.0 || emitter.wind != 0.0 {
        return Err("a model's emitter knows pull, not gravity, drag or wind");
    }
    let [(_, wide)] = emitter.size_m[..] else { return Err("a model's cards grow by grow_s and fade_s: one size") };
    let middle = |(from, to): (f32, f32)| (f32::midpoint(from, to), 0.5 * (to - from));
    let radians = |range: (f32, f32)| middle((range.0.to_radians(), range.1.to_radians()));
    let (speed, speed_variation) = middle(emitter.speed);
    let ((declination, declination_variation), (planar_angle, planar_angle_variation)) = (radians(tilt_deg), radians(turn_deg));
    let hue = |c: [f32; 4]| mw_nif::glam::Vec4::from_array(c);
    let mut modifiers = vec![
        Modifier::PlanarGravity { acceleration: mw_nif::glam::Vec3::from_array(emitter.pull) },
        Modifier::Color(Curve::linear(emitter.color.iter().map(|&(t, c)| (t, hue(c))))),
    ];
    if emitter.grow_s > 0.0 || emitter.fade_s > 0.0 {
        modifiers.push(Modifier::GrowFade { grow: emitter.grow_s, fade: emitter.fade_s });
    }
    if emitter.spin_deg_s != 0.0 {
        modifiers.push(Modifier::Rotation { speed: emitter.spin_deg_s.to_radians() });
    }
    Ok(ParticleSystem {
        timing: Timing { stop: 1.0, ..Timing::default() },
        auto_play: true,
        random_start: true,
        local_space: emitter.clings,
        max_particles: emitter.capacity as usize,
        birth_rate,
        lifespan: emitter.life_s.0,
        lifespan_variation: emitter.life_s.1 - emitter.life_s.0,
        speed,
        speed_variation,
        declination,
        declination_variation,
        planar_angle,
        planar_angle_variation,
        emitter_box: mw_nif::glam::Vec3::from_array(half) * 2.0,
        initial_color: emitter.color.first().map_or(mw_nif::glam::Vec4::ONE, |k| hue(k.1)),
        initial_size: 0.5 * wide,
        modifiers,
        ..ParticleSystem::default()
    })
}

/// A child of a particle node that burns one of its systems on the GPU, beside the CPU path's [`ParticleInstance`].
#[derive(Component)]
pub(crate) struct GpuEmitter {
    pub(crate) animation: Handle<NifAnimation>,
    pub(crate) system: u32,
    pub(crate) range: Option<f32>,
}

/// A model's animation, one of its systems, its range (bits).
type Key = (AssetId<NifAnimation>, u32, Option<u32>);

/// What was made of each system, shared by all copies of a model. `None`: it is not seen.
#[derive(Resource, Default)]
pub(crate) struct Effects(HashMap<Key, Result<Option<StandingFx>, Refusal>>);

/// What [`crate::particles::start_particles`] asks for the GPU path.
#[derive(SystemParam)]
pub(crate) struct Gpu<'w> {
    path: Res<'w, GpuPath>,
    runs: Option<Res<'w, StandingFxRuns>>,
    effects: ResMut<'w, Effects>,
    modern: Res<'w, Modern>,
    server: Res<'w, AssetServer>,
}

impl Gpu<'_> {
    /// `system` of `animation` as a child of its particle node, if the switch is on and the effects can say it; without an effect
    /// nothing is to be seen. Its material is loaded.
    pub(crate) fn emitter(
        &mut self,
        (handle, animation): (&Handle<NifAnimation>, &NifAnimation),
        system: u32,
        range: Option<f32>,
        materials: &Assets<StandardMaterial>,
    ) -> Option<(GpuEmitter, Option<StandingFx>)> {
        if !self.path.on || self.runs.is_none() {
            return None;
        }
        let key = (handle.id(), system, range.map(f32::to_bits));
        let distance_m = range.unwrap_or(self.path.distance_m);
        let made = self.effects.0.entry(key).or_insert_with(|| {
            let modern = self.path.stand_ins.then_some(&*self.modern);
            let made = make(animation, system, materials, &self.server, distance_m, modern);
            if let Err(why) = &made {
                debug!("particles: system {system} of {:?} stays on the CPU: {why}", handle.path());
            }
            made
        });
        let fx = made.clone().ok()?;
        Some((GpuEmitter { animation: handle.clone(), system, range }, fx))
    }
}

fn make(
    animation: &NifAnimation,
    index: u32,
    materials: &Assets<StandardMaterial>,
    server: &AssetServer,
    distance_m: f32,
    modern: Option<&Modern>,
) -> Result<Option<StandingFx>, Refusal> {
    let missing = || Refusal::Effect("no such system".to_owned());
    let system = animation.particles.get(index as usize).ok_or_else(missing)?;
    let material = animation.materials.get(system.material).and_then(|m| materials.get(m)).ok_or_else(missing)?;
    let path = material.base_color_texture.as_ref().and_then(|t| server.get_path(t.id()));
    let named = path.as_ref().map(|p| p.path().to_string_lossy().into_owned());
    match modern.zip(named.as_deref()).map_or(Seen::Own, |(m, picture)| stand_in(m, system, picture, distance_m)) {
        Seen::Own => {}
        Seen::Nothing => return Ok(None),
        Seen::New(fx) => return Ok(Some(fx)),
    }
    if animated_materials(&animation.controllers, animation.materials.len()).get(system.material) == Some(&true) {
        return Err(Refusal::Animated);
    }
    let terms = Flame::of(material, named).and_then(|f| crate::emitters::class_terms(crate::emitters::SOURCE_FLAME, f.texture.as_deref()));
    convert(system, material, path.map(|p| p.to_string()), terms, distance_m).map(Some)
}

/// What a particle node has as children, on either path.
pub(crate) type EitherPath = Or<(With<ParticleInstance>, With<GpuEmitter>)>;

/// A switch was flipped, or other effects stand in now: every emitter starts anew.
pub(crate) fn switch(
    mut commands: Commands,
    (path, modern, mut effects): (Res<GpuPath>, Res<Modern>, ResMut<Effects>),
    runs: Option<Res<StandingFxRuns>>,
    started: Query<(Entity, Option<&Children>), With<ParticlesStarted>>,
    ours: Query<(), EitherPath>,
    mut was: Local<(bool, bool)>,
) {
    let on = path.on && runs.is_some();
    let now = (on, on && path.stand_ins);
    if std::mem::replace(&mut *was, now) == now && !(now.1 && modern.is_changed()) {
        return;
    }
    effects.0.clear();
    for (node, children) in &started {
        for &child in children.into_iter().flatten().filter(|c| ours.contains(**c)) {
            commands.entity(child).try_despawn();
        }
        commands.entity(node).try_remove::<ParticlesStarted>();
    }
}

/// The emitter classes' terms or the distance changed: what burns takes the new ones.
pub(crate) fn refresh(
    mut gpu: Gpu,
    animations: Res<Assets<NifAnimation>>,
    materials: Res<Assets<StandardMaterial>>,
    mut burning: Query<(&GpuEmitter, &mut StandingFx)>,
    mut seen: Local<Option<(u64, u32)>>,
) {
    let now = (crate::emitters::generation(), gpu.path.distance_m.to_bits());
    if seen.replace(now) == Some(now) {
        return;
    }
    gpu.effects.0.clear();
    for (emitter, mut fx) in &mut burning {
        let Some(animation) = animations.get(&emitter.animation) else { continue };
        if let Some((_, Some(new))) = gpu.emitter((&emitter.animation, animation), emitter.system, emitter.range, &materials) {
            fx.set_if_neq(new);
        }
    }
}

#[cfg(test)]
#[path = "gpu_particles_tests.rs"]
mod tests;
