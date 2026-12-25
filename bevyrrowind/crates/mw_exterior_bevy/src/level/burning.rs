//! A level's `standing` effects (superfargoth test-levels.md "Effects"): what burns on in its places.
//!
//! - One of the loaded effects is a [`StandingFx`] of that name.
//! - `as_model`: an emitter of the file beside the level (`levels/<name>.emitters.ron`, a map from name to effect), made into a model's
//!   own ([`mw_assets::gpu_particles::as_model`]) and played as those of the game's models are: on the processor, or with
//!   `mw.particles.gpu` on the graphics card. So the two ways can be compared without any model.
//! - `lamp_m`: a lamp in it, through the game's own path.
//! - **Kit value** `burning-load`: what stands ([`StandingStats`]).

use std::collections::HashMap;

use bevy::asset::embedded_asset;
use bevy::camera::visibility::RenderLayers;
use bevy::prelude::*;
use mw_assets::{NifAnimation, ParticleEmitter};
use sf_coords::WorldPos;
use sf_fx_bevy::sf_fx::{Blend, EffectDef, FxSource, StandingFx};
use sf_fx_bevy::StandingStats;
use sf_level::{Level, StandingEffect};
use sf_records::RecordId;
use sf_scenekit_bevy::KitAppExt;
use sf_scenekit_bevy::sf_scenekit::KitValue;
use sf_world::WorldspaceId;
use sf_world_bevy::{WorldspaceRegistry, to_grid};

/// The picture on the made-up models' cards.
const CARD: &str = "embedded://mw_exterior_bevy/level/soft_card.png";

/// What the level has standing, until it stands.
#[derive(Resource)]
struct Waiting {
    standing: Vec<StandingEffect>,
    models: HashMap<String, EffectDef>,
    worldspace: WorldspaceId,
}

/// Something of the level that burns, or its lamp.
#[derive(Component)]
struct Burning;

/// The emitters kept beside the level `name`.
fn models(name: &str) -> Result<HashMap<String, EffectDef>, String> {
    let file = format!("{name}.emitters.ron");
    let Some((path, text)) = super::file_text(&file) else { return Ok(HashMap::new()) };
    let path = path.display();
    let models: HashMap<String, EffectDef> = ron::from_str(&text).map_err(|e| format!("{path}: {e}"))?;
    for (id, effect) in &models {
        effect.check().map_err(|e| format!("{path}: {id}: {e}"))?;
    }
    Ok(models)
}

/// Adds the standing effects to a run of `level`; nothing for a level without.
pub fn add(app: &mut App, level: &Level, worldspace: &WorldspaceId) {
    if level.standing.is_empty() {
        return;
    }
    let models = models(&level.name).unwrap_or_else(|e| {
        error!("level: {e}");
        HashMap::new()
    });
    embedded_asset!(app, "soft_card.png");
    app.insert_resource(Waiting { standing: level.standing.clone(), models, worldspace: worldspace.clone() })
        .add_systems(Update, light_up.run_if(resource_exists::<Waiting>))
        .kit_value("burning-load", |w| w.get_resource::<StandingStats>().map(|s| KitValue::Text(load(s))));
}

fn load(s: &StandingStats) -> String {
    format!("{} emitters, {} burning on {} instances, {} in view", s.emitters, s.burning, s.instances, s.simulated)
}

/// `effect` as a model with an emitter for each of its own.
fn model(effect: &EffectDef, server: &AssetServer, materials: &mut Assets<StandardMaterial>) -> Result<NifAnimation, &'static str> {
    let mut made = NifAnimation { controllers: Vec::new(), particles: Vec::new(), materials: Vec::new() };
    for emitter in &effect.emitters {
        let mut system = mw_assets::gpu_particles::as_model(emitter)?;
        system.material = made.materials.len();
        made.particles.push(system);
        made.materials.push(materials.add(StandardMaterial {
            base_color_texture: Some(server.load(CARD)),
            alpha_mode: if emitter.blend == Blend::Add { AlphaMode::Add } else { AlphaMode::Blend },
            double_sided: true,
            cull_mode: None,
            ..StandardMaterial::default()
        }));
    }
    Ok(made)
}

/// Once the level's root is there, everything stands.
fn light_up(
    mut commands: Commands,
    registry: Res<WorldspaceRegistry>,
    waiting: Res<Waiting>,
    server: Res<AssetServer>,
    calibration: Option<Res<mw_assets::LightCalibration>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut animations: ResMut<Assets<NifAnimation>>,
) {
    let Some(entry) = registry.get(&waiting.worldspace) else { return };
    let mut made: HashMap<&str, (Handle<NifAnimation>, u32)> = HashMap::new();
    for (id, effect) in &waiting.models {
        match model(effect, &server, &mut materials) {
            Ok(model) => {
                let systems = u32::try_from(model.particles.len()).unwrap_or(u32::MAX);
                made.insert(id, (animations.add(model), systems));
            }
            Err(why) => error!("level: the emitter {id}: {why}"),
        }
    }
    let mut count = 0u32;
    for of in &waiting.standing {
        for at in of.places() {
            count += 1;
            let (cell, transform) = to_grid(WorldPos::from_f64(at.as_dvec3()));
            if let Some(calibration) = calibration.as_deref().filter(|_| of.lamp_m > 0.0) {
                let info = mw_world::LightInfo { color: [1.0, 0.62, 0.3], radius: of.lamp_m, animation: mw_world::LightAnimation::Steady, fire: true };
                let lamp = mw_assets::lights::spawn_light(&mut commands, calibration, &info, None, transform, count);
                commands.entity(lamp).try_insert((Burning, cell, transform, entry.layers().light(), ChildOf(entry.root)));
            }
            let stands = (Burning, Name::new(format!("standing {}", of.effect)), cell, transform.with_scale(Vec3::splat(of.size)), Visibility::Inherited, RenderLayers::layer(entry.layer), ChildOf(entry.root));
            if !of.as_model {
                commands.spawn((stands, StandingFx { effect: FxSource::Record(RecordId::new(&of.effect)), offset: Vec3::ZERO, turn: Quat::IDENTITY, size: 1.0 }));
            } else if let Some((animation, systems)) = made.get(of.effect.as_str()) {
                commands.spawn((stands, ParticleEmitter { animation: animation.clone(), systems: (0..*systems).collect() }));
            } else {
                error!("level: no emitter {:?} beside the level", of.effect);
            }
        }
    }
    info!("level: {count} effects stand");
    commands.remove_resource::<Waiting>();
}

#[cfg(test)]
#[path = "burning_tests.rs"]
mod tests;
