//! A level's `effects` (superfargoth test-levels.md "Effects"): a stand with its name for every particle effect that is loaded,
//! each played again and again. The effects are the library's ([`FxLibrary`]), so a new file is a new stand, in a dev build at once.
//!
//! - **Stands** ([`arrange`]): laid out by id once the level's root is there, and anew whenever the library changes.
//! - **Rounds** ([`play`]): every `every_s` each effect follows a new carrier over its stand, and the old carriers go. So a round
//!   that still waits for its shaders ends with the next one instead of piling up over the budget (`fx.max_instances`), while
//!   what was born lives on. An effect that never ends by itself loses its carrier half way, to show how it ends.
//! - What needs a way to go (`PerMetre`) is carried round a circle ([`carry`]).
//! - A round asked for while effects are off is dropped: switched on, they show with the next one.
//! - Nothing here waits longer than a round, so the log's "still cannot be simulated" never comes for an effect of this level.
//! - **Kit value** `fx-load`: what runs now ([`FxStats`]).

use bevy::prelude::*;
use sf_coords::WorldPos;
use sf_fx_bevy::sf_fx::{EffectDef, Facing, Spawn};
use sf_fx_bevy::{FxLibrary, FxPlace, FxRequest, FxStats, PlayFx};
use sf_level::{EffectStands, Level, Material, Shape};
use sf_records::RecordId;
use sf_scenekit_bevy::KitAppExt;
use sf_scenekit_bevy::sf_scenekit::KitValue;
use sf_world::WorldspaceId;
use sf_world_bevy::big_space::prelude::CellCoord;
use sf_world_bevy::{WorldspaceRegistry, to_grid};

/// How high the letters of a name are, how far under the stand's top and how far before its face: clear of the particles.
const NAME_M: f32 = 0.16; // tunables: const (layout: label in a test level)
const NAME_UNDER_TOP_M: f32 = 0.25; // tunables: const (layout: label in a test level)
const NAME_BEFORE_FACE_M: f32 = 0.15; // tunables: const (layout: label in a test level)

/// The level's stands, and the seconds left of this round.
#[derive(Resource)]
struct Rounds {
    stands: EffectStands,
    worldspace: WorldspaceId,
    left_s: f32,
}

/// A stand: its effect, its number and its size.
#[derive(Component, Clone, Debug)]
struct EffectStand {
    effect: RecordId,
    index: usize,
    size: Vec3,
}

/// What an effect follows for a round.
#[derive(Component, Clone, Copy, Debug)]
struct Carrier {
    index: usize,
    age_s: f32,
    /// Its effect is born by the metre.
    moves: bool,
    /// Its effect ends by itself.
    ends: bool,
}

/// Adds the stands to a run of `level`; nothing for a level without `effects`.
pub fn add(app: &mut App, level: &Level, worldspace: &WorldspaceId) {
    let Some(stands) = level.effects.clone() else { return };
    app.insert_resource(Rounds { stands, worldspace: worldspace.clone(), left_s: 0.0 })
        .add_message::<FxRequest>()
        .add_systems(Update, (arrange, play, carry).chain().run_if(resource_exists::<FxLibrary>))
        .add_systems(PostUpdate, draw_names.after(TransformSystems::Propagate).run_if(resource_exists::<GizmoConfigStore>))
        .kit_value("fx-load", |w| w.get_resource::<FxStats>().map(|s| KitValue::Text(load(s))));
}

fn load(stats: &FxStats) -> String {
    format!("{} emitters, {} waiting, {} particles", stats.running, stats.idle, stats.particles)
}

/// A stand per effect, by id; a round starts with them.
#[allow(clippy::too_many_arguments)] // system parameters
fn arrange(
    mut commands: Commands,
    registry: Res<WorldspaceRegistry>,
    library: Res<FxLibrary>,
    mut rounds: ResMut<Rounds>,
    old: Query<Entity, With<EffectStand>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    let Some(entry) = registry.get(&rounds.worldspace) else { return };
    if !library.is_changed() && (library.0.is_empty() || !old.is_empty()) {
        return;
    }
    for stand in &old {
        commands.entity(stand).despawn();
    }
    let mut effects: Vec<RecordId> = library.0.iter().filter(|(_, e)| has_stand(e)).map(|(id, _)| id.clone()).collect();
    effects.sort_unstable();
    info!("level: {} particle effects on stands", effects.len());
    let [r, g, b] = Material::Grey.srgb();
    let material = materials.add(StandardMaterial {
        base_color: Color::srgb(r, g, b),
        base_color_texture: Some(images.add(super::grid_image())),
        perceptual_roughness: 0.85,
        ..StandardMaterial::default()
    });
    for (index, effect) in effects.into_iter().enumerate() {
        let (foot, size) = rounds.stands.stand(index);
        commands.spawn((
            Name::new(format!("effect stand {}", effect.as_str())),
            EffectStand { effect, index, size },
            Mesh3d(meshes.add(super::render_mesh(&Shape::Box { size }.mesh()))),
            MeshMaterial3d(material.clone()),
            to_grid(WorldPos::from_f64(foot.as_dvec3())),
            bevy::camera::visibility::RenderLayers::layer(entry.layer),
            ChildOf(entry.root),
        ));
    }
    rounds.left_s = 0.0;
}

fn moves(effect: &EffectDef) -> bool {
    effect.emitters.iter().any(|e| matches!(e.spawn, Spawn::PerMetre(_)))
}

/// Starts a round when the last one is over: new carriers, and every effect asked for on its own.
#[allow(clippy::too_many_arguments)] // system parameters
fn play(
    mut commands: Commands,
    time: Res<Time>,
    registry: Res<WorldspaceRegistry>,
    library: Res<FxLibrary>,
    mut rounds: ResMut<Rounds>,
    stands: Query<&EffectStand>,
    carriers: Query<(Entity, &Carrier)>,
    mut ask: MessageWriter<FxRequest>,
) {
    rounds.left_s -= time.delta_secs();
    let over = rounds.left_s <= 0.0;
    let half = rounds.left_s <= 0.5 * rounds.stands.every_s;
    for (carrier, c) in &carriers {
        if over || (half && !c.ends) {
            commands.entity(carrier).despawn();
        }
    }
    let Some(entry) = registry.get(&rounds.worldspace).filter(|_| over) else { return };
    rounds.left_s = rounds.stands.every_s;
    for stand in &stands {
        let Some(effect) = library.0.get(&stand.effect) else { continue };
        let index = stand.index;
        let at = to_grid(WorldPos::from_f64(rounds.stands.place(index).as_dvec3()));
        let carrier = commands.spawn((Carrier { index, age_s: 0.0, moves: moves(effect), ends: effect.ends() }, at, ChildOf(entry.root)));
        ask.write(PlayFx::new(stand.effect.clone(), FxPlace::Follow { entity: carrier.id(), offset: Vec3::ZERO }).into());
    }
}

/// Not here but on `fire-lab`: what is born where the rain lands (it never rains here), and flames that stand on something
/// (`Upright`), which a stand would put out and light again every round. What lives in water alone is on `source-sea`.
fn has_stand(effect: &EffectDef) -> bool {
    effect.emitters.iter().any(|e| !e.shape.lands()) && !effect.emitters.iter().any(|e| e.facing == Facing::Upright) && !effect.below()
}

/// Moves what is born by the metre along its circle.
fn carry(time: Res<Time>, rounds: Res<Rounds>, mut carriers: Query<(&mut Carrier, &mut CellCoord, &mut Transform)>) {
    for (mut carrier, mut cell, mut transform) in carriers.iter_mut().filter(|(c, ..)| c.moves) {
        carrier.age_s += time.delta_secs();
        let at = rounds.stands.place(carrier.index) + rounds.stands.way(carrier.age_s);
        let (c, t) = to_grid(WorldPos::from_f64(at.as_dvec3()));
        cell.set_if_neq(c);
        transform.translation = t.translation;
    }
}

/// Each effect's name on its stand, facing the camera.
fn draw_names(mut gizmos: Gizmos, cameras: Query<(&Camera, &GlobalTransform), Without<sf_view_bevy::Offscreen>>, stands: Query<(&EffectStand, &GlobalTransform)>) {
    let Some((_, camera)) = cameras.iter().find(|(c, _)| c.is_active) else { return };
    for (stand, foot) in &stands {
        let at = foot.translation() + Vec3::new(0.0, stand.size.y - NAME_UNDER_TOP_M, 0.5 * stand.size.z + NAME_BEFORE_FACE_M);
        gizmos.text(Isometry3d::new(at, camera.rotation()), stand.effect.as_str(), NAME_M, Vec2::ZERO, Color::WHITE);
    }
}

#[cfg(test)]
#[path = "effects_tests.rs"]
pub(super) mod tests;
