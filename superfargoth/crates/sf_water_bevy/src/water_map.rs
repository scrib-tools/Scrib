//! Which water lies under a window that follows the camera (water-river-flow.md RF-4 "Water under the grid"), for every GPU grid on
//! the water: the foam field, ripples round the player. The host says what water there is ([`WaterCoverInput`]); each tier's map
//! (`sf_water::CoverMap`: level, depth, current, agitation, sea) is made on a thread of its own and uploaded once when it is
//! done; until then the last one stays. A frame without a new map costs a comparison.

use std::thread::JoinHandle;

use bevy_asset::{AssetId, Assets, Handle, RenderAssetUsages};
use bevy_ecs::prelude::*;
use bevy_image::Image;
use bevy_math::{DVec2, DVec3};
use bevy_render::render_resource::{Extent3d, TextureDimension, TextureFormat, TextureUsages};
use bevy_transform::components::GlobalTransform;
use sf_tunables::{def, Def, Group, Source, Unit};
use sf_water::{Cover, Window};

use crate::foam_field::{origin_of, FoamFieldSettings, FIELD_PX};
use crate::{WaterCamera, WaterFrame};

/// Texels along a side of a map.
pub const MAP_PX: u32 = 320; // tunables: const (format: half the grids' grain over 1.25 times their side)
/// A map's texel over its grid's.
pub const MAP_GRAIN: f64 = 2.0; // tunables: const (maths: see `MAP_PX`)

/// `water.map.refresh_s`: how soon a changed water is mapped again.
pub const WATER_MAP_REFRESH_S: Def<f32> = def!(float "water.map.refresh_s" = 2.0)
    .range(0.0, 30.0)
    .unit(Unit::Seconds)
    .help("The water's map for foam and ripples: least time between two maps while the ground streams in")
    .source(Source::Guess)
    .group(Group::Water);

/// What water there is where the camera is. The host sets it when the water or the place changes.
#[derive(Resource, Clone, Default)]
pub struct WaterCoverInput {
    /// Another number: another place (nothing of the old one is kept).
    pub place: u64,
    /// Another number: the water or the ground under it changed (`sf_water::WorldspaceWater::revision`).
    pub revision: u64,
    /// `None`: no water here.
    pub cover: Option<Cover>,
}

/// A grid in the world and the Y its levels count from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Laid {
    pub window: Window,
    /// World Y.
    pub base: f64,
}

type Made = (Laid, Vec<u8>, f64);
/// Place, revision, [`FoamFieldSettings::contact_slope`] (its bits).
type Of = (u64, u64, u32);

/// One map that follows a point.
#[derive(Default)]
struct Follower {
    shown: Option<(Laid, Handle<Image>)>,
    /// What `shown` was made of.
    of: Of,
    job: Option<(JoinHandle<Made>, Of)>,
    started: Option<f64>,
}

impl Follower {
    /// Takes a finished map (returned once, with its image data); starts the next one when the grid of side `grid` round `at`
    /// comes near the map's edge, or the water changed.
    fn update(&mut self, input: &WaterCoverInput, at: DVec2, (grid, texel): (f64, f64), steep: f32, now: f64, refresh_s: f64) -> Option<(Laid, Vec<u8>)> {
        let key = (input.place, input.revision, steep.to_bits());
        if self.shown.is_some() && (self.of.0 != input.place || input.cover.is_none()) {
            self.shown = None;
        }
        let mut made = None;
        if self.job.as_ref().is_some_and(|(j, _)| j.is_finished())
            && let Some((job, of)) = self.job.take()
        {
            match job.join() {
                Ok((laid, data, seconds)) if of.0 == input.place && input.cover.is_some() => {
                    log::debug!("water map: {} texels of {} m in {:.0} ms", laid.window.size, laid.window.texel, seconds * 1e3);
                    self.of = of;
                    made = Some((laid, data));
                }
                Ok(_) => {}
                Err(_) => log::error!("water map: the thread that makes it failed"),
            }
        }
        let cover = input.cover.as_ref()?;
        // A quarter of the room between the grid and its map is kept for the time the next one takes.
        let side = f64::from(MAP_PX) * texel;
        let reach = 0.5 * grid + 0.125 * (side - grid);
        let laid = made.as_ref().map(|(l, _)| *l).or(self.shown.as_ref().map(|(l, _)| *l));
        let left = laid.is_none_or(|l| (l.window.texel - texel).abs() > 1e-6 || !l.window.holds(at, reach));
        let changed = self.of != key && self.started.is_none_or(|s| now - s >= refresh_s || now < s);
        if self.job.is_none() && (left || changed) {
            let (cover, window) = (cover.clone(), Window::around(at, texel, MAP_PX));
            let work = move || {
                let t = std::time::Instant::now();
                let map = cover.map(window, steep);
                let data = map.layers.iter().flatten().flat_map(|v| crate::f16_bits(*v).to_le_bytes()).collect();
                (Laid { window, base: map.base }, data, t.elapsed().as_secs_f64())
            };
            match std::thread::Builder::new().name("water-map".into()).spawn(work) {
                Ok(job) => (self.job, self.started) = (Some((job, key)), Some(now)),
                Err(e) => log::error!("water map: {e}"),
            }
        }
        made
    }
}

/// The maps of the water under the near and the far grid.
#[derive(Resource, Default)]
pub struct WaterMaps {
    tiers: [Follower; 2],
    /// [`WaterCoverInput::place`] they are of.
    pub place: u64,
}

impl WaterMaps {
    /// Where map `k` (0 = near) lies and its texture: two layers, as `sf_water::CoverMap::layers`.
    #[must_use]
    pub fn tier(&self, k: usize) -> Option<(Laid, AssetId<Image>)> {
        self.tiers.get(k)?.shown.as_ref().map(|(l, h)| (*l, h.id()))
    }
}

/// Keeps the maps under the camera.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn follow(
    (input, settings, frame): (Res<WaterCoverInput>, Res<FoamFieldSettings>, Res<WaterFrame>),
    reactive: Res<crate::reactive::WaterReactiveSettings>,
    cameras: Query<&GlobalTransform, With<WaterCamera>>,
    mut maps: ResMut<WaterMaps>,
    mut images: ResMut<Assets<Image>>,
) {
    // Only the carried foam and the reacting window read them.
    if !settings.on && !reactive.on {
        return;
    }
    let Some(camera) = cameras.iter().next() else { return };
    let eye: DVec3 = camera.translation().as_dvec3() + origin_of(&frame);
    maps.place = input.place;
    for (k, tier) in maps.tiers.iter_mut().enumerate() {
        let grain = f64::from(settings.texel_m[k].max(0.05));
        let made = tier.update(&input, DVec2::new(eye.x, eye.z), (grain * f64::from(FIELD_PX), grain * MAP_GRAIN), settings.contact_slope, frame.time, f64::from(settings.map_refresh_s));
        if let Some((laid, data)) = made {
            let size = Extent3d { width: MAP_PX, height: MAP_PX, depth_or_array_layers: 2 };
            let mut image = crate::image(size, TextureDimension::D2, TextureFormat::Rgba16Float, TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST, Some(data));
            image.asset_usage = RenderAssetUsages::RENDER_WORLD;
            tier.shown = Some((laid, images.add(image)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_map_is_made_when_the_grid_nears_its_edge_or_the_water_changes() {
        let mut f = Follower::default();
        let mut input = WaterCoverInput { place: 1, revision: 1, cover: Some(Cover::default()) };
        let mut step = |input: &WaterCoverInput, x: f64, now: f64| {
            let mut made = f.update(input, DVec2::new(x, 0.0), (128.0, 0.5), 1.0, now, 2.0);
            let began = f.job.is_some();
            if began {
                while f.job.as_ref().is_some_and(|(j, _)| !j.is_finished()) {
                    std::thread::yield_now();
                }
                made = f.update(input, DVec2::new(x, 0.0), (128.0, 0.5), 1.0, now, 2.0);
            }
            if let Some((laid, data)) = &made {
                assert_eq!(data.len(), 320 * 320 * 2 * 8);
                f.shown = Some((*laid, Handle::default()));
            }
            (began, f.shown.as_ref().map(|(l, _)| *l))
        };
        assert!(step(&input, 0.0, 0.0).0, "the first map at once");
        assert!(!step(&input, 11.0, 0.1).0, "the grid still has room on its map");
        let (began, laid) = step(&input, 13.0, 0.2);
        assert!(began && laid.unwrap().window.holds(DVec2::new(13.0, 0.0), 79.0), "near the edge: a new one round the camera");
        input.revision = 2;
        assert!(!step(&input, 13.0, 1.0).0, "changes wait for the period");
        assert!(step(&input, 13.0, 2.5).0 && !step(&input, 13.0, 9.0).0, "then are mapped once");
        input.place = 2;
        assert!(step(&input, 13.0, 9.1).0, "another place: at once");
        input.cover = None;
        assert_eq!(step(&input, 13.0, 9.2), (false, None), "no water: no map");
    }

    /// With the carried foam and the rings off nobody reads a map: none is made, until one of them is back.
    #[test]
    fn no_map_is_made_for_nobody() {
        use bevy_ecs::system::RunSystemOnce;
        let mut world = World::new();
        world.insert_resource(WaterCoverInput { place: 1, revision: 1, cover: Some(Cover::default()) });
        world.insert_resource(FoamFieldSettings { on: false, ..FoamFieldSettings::default() });
        world.insert_resource(crate::reactive::WaterReactiveSettings { on: false, ..Default::default() });
        world.init_resource::<WaterFrame>();
        world.init_resource::<WaterMaps>();
        world.init_resource::<Assets<Image>>();
        world.spawn((WaterCamera, GlobalTransform::default()));
        let mut busy = |foam: bool, rings: bool| {
            world.resource_mut::<FoamFieldSettings>().on = foam;
            world.resource_mut::<crate::reactive::WaterReactiveSettings>().on = rings;
            world.run_system_once(follow).expect("ran");
            world.resource::<WaterMaps>().tiers.iter().any(|t| t.job.is_some())
        };
        assert!(!busy(false, false) && busy(false, true));
    }
}
