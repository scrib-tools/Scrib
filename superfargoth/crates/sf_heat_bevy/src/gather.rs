//! What is hot in each camera's picture, every frame that `heat.enabled` is on.

use std::collections::HashSet;

use bevy_camera::visibility::{InheritedVisibility, RenderLayers};
use bevy_camera::{Camera, Camera3d};
use bevy_ecs::entity::EntityHashMap;
use bevy_ecs::prelude::*;
use bevy_log::warn;
use bevy_math::{Quat, Vec2, Vec3};
use bevy_render::render_resource::TextureUsages;
use bevy_render::view::Msaa;
use bevy_time::{Real, Time};
use bevy_transform::components::GlobalTransform;
use sf_heat::{Candidate, HeatDef, Held, View};
use sf_records::RecordId;
use sf_view_bevy::GameView;

use crate::{HeatLibrary, HeatPicture, HeatSettings, HeatSource, HotGround};

/// How many cells of the noise rise past in a second at `heat.speed` 1.
const RISE: f32 = 1.4; // tunables: const (format: the ported pattern's pace, scaled by heat.speed)
/// The noise repeats after so many cells (`haze.wesl` `NOISE_PERIOD`): the clock wraps there and nothing jumps.
const PERIOD: f32 = 4096.0; // tunables: const (maths: the noise's period)
/// The endless layer's half side: past any horizon.
const ENDLESS: f32 = 1e6; // tunables: const (maths: farther than any look)

/// How far the noise has risen, cells.
#[derive(Resource, Default)]
pub(crate) struct HeatClock(f32);

/// Who has a place in each camera's list. Only of the cameras the haze was drawn through last.
#[derive(Resource, Default)]
pub(crate) struct Lists(pub(crate) EntityHashMap<Held>);

/// What the last gathering saw, over all cameras.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HeatStats {
    /// Sources with a record, shown or not.
    pub hot: usize,
    /// Sources drawn.
    pub drawn: usize,
}

type Sources<'w, 's> = Query<'w, 's, (Entity, &'static HeatSource, &'static GlobalTransform, Option<&'static InheritedVisibility>, Option<&'static RenderLayers>)>;
type Cameras<'w, 's> = Query<'w, 's, (Entity, &'static Camera, &'static mut Camera3d, &'static GlobalTransform, Option<&'static Msaa>, Option<&'static RenderLayers>, Has<HeatPicture>), GameView>;

/// The view the haze can be drawn through, if this camera is one.
fn view_of(camera: &Camera, at: &GlobalTransform, msaa: Option<&Msaa>) -> Option<View> {
    let clip_from_view = camera.clip_from_view();
    if !camera.is_active || camera.viewport.is_some() || msaa.is_some_and(|m| m.samples() > 1) || !View::is_perspective(&clip_from_view) {
        return None;
    }
    #[allow(clippy::cast_precision_loss)] // a screen's pixels
    let height_px = camera.physical_target_size()?.y as f32;
    Some(View { right: at.right().into(), up: at.up().into(), forward: at.forward().into(), clip_from_view, height_px })
}

#[allow(clippy::too_many_arguments, clippy::cast_possible_truncation)]
pub(crate) fn gather(
    mut commands: Commands,
    settings: Res<HeatSettings>,
    library: Res<HeatLibrary>,
    ground: Option<Res<HotGround>>,
    time: Res<Time>,
    real: Res<Time<Real>>,
    mut clock: ResMut<HeatClock>,
    mut lists: ResMut<Lists>,
    mut stats: ResMut<HeatStats>,
    sources: Sources,
    mut cameras: Cameras,
    mut unknown: Local<HashSet<RecordId>>,
) {
    clock.0 = (clock.0 + time.delta_secs() * settings.speed * RISE).rem_euclid(PERIOD);
    let mut def_of = |id: &RecordId| {
        let def = library.0.get(id).copied();
        if def.is_none() && !library.0.is_empty() && unknown.insert(id.clone()) {
            warn!("heat haze: there is no {} \"{}\"", sf_heat::KIND, id.as_str());
        }
        def
    };
    let mut hot: Vec<(Vec3, Option<&RenderLayers>, Candidate)> = sources
        .iter()
        .filter(|(_, _, _, shown, _)| shown.is_none_or(|v| v.get()))
        .filter_map(|(entity, source, at, _, layers)| {
            let def = def_of(&source.source)?;
            Some((at.translation(), layers, Candidate { def, at: Vec3::ZERO, turn: at.rotation(), size: source.size, half: source.area, amount: 1.0, seed: entity.to_bits() as u32 }))
        })
        .collect();
    let ground = ground.and_then(|g| {
        let def = def_of(&g.source).filter(|d| matches!(d, HeatDef::Layer { .. }))?;
        Some((g.height_m, Candidate { def, at: Vec3::ZERO, turn: Quat::IDENTITY, size: 1.0, half: Vec2::splat(ENDLESS), amount: g.amount, seed: u32::MAX }))
    });
    *stats = HeatStats { hot: hot.len() + usize::from(ground.is_some()), drawn: 0 };
    let everywhere = RenderLayers::default();
    let mut before = std::mem::take(&mut lists.0);
    for (entity, camera, mut camera_3d, at, msaa, layers, had) in &mut cameras {
        let picture = view_of(camera, at, msaa).and_then(|view| {
            let (eye, sees) = (at.translation(), layers.unwrap_or(&everywhere));
            for (place, _, candidate) in &mut hot {
                candidate.at = *place - eye;
            }
            let here = hot.iter().filter(|(_, layers, _)| sees.intersects(layers.unwrap_or(&everywhere))).map(|(_, _, c)| *c);
            let ground = ground.map(|(height, c)| Candidate { at: Vec3::Y * (height - eye.y), ..c });
            // In real time: a camera also moves while the game is paused.
            let list = lists.0.entry(entity).insert(before.remove(&entity).unwrap_or_default()).into_mut();
            let drawn = list.choose(here.chain(ground), &view, &settings.choice, settings.steady, real.delta_secs());
            stats.drawn += drawn.len();
            (!drawn.is_empty()).then(|| HeatPicture::new(&view, &drawn, clock.0))
        });
        match picture {
            Some(picture) => {
                // The pass reads the main pass's depth.
                let bit = TextureUsages::TEXTURE_BINDING.bits();
                if camera_3d.depth_texture_usages.0 & bit == 0 {
                    camera_3d.depth_texture_usages.0 |= bit;
                }
                commands.entity(entity).insert(picture);
            }
            None if had => {
                commands.entity(entity).remove::<HeatPicture>();
            }
            None => {}
        }
    }
}

/// Switched off while it ran: what it left goes, and [`gather`] runs no more.
pub(crate) fn clear(mut commands: Commands, mut stats: ResMut<HeatStats>, mut lists: ResMut<Lists>, cameras: Query<Entity, With<HeatPicture>>) {
    *stats = HeatStats::default();
    lists.0.clear();
    for camera in &cameras {
        commands.entity(camera).remove::<HeatPicture>();
    }
}
