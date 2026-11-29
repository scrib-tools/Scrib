//! Cloud noise v2 (slice CL-1, `weather/clouds.md` "Port source: cloudscape"): the cloudscape
//! shape, detail and curl textures ([`sf_atmos::noise2`]), generated off-thread when first wanted
//! and bound in place of the v1 shape and detail while [`NOISE_V2`] is on. Today's density
//! shader reads the same channels (shape R/G, detail R), so the swap is live; the curl waits for
//! CL-2's binding. A changed kind regenerates (cloudscape's `noiseDirty`), the v1 textures stay
//! bound until the new ones are ready.

use std::sync::{Arc, Mutex};

use bevy_app::App;
use bevy_asset::{Assets, Handle};
use bevy_ecs::prelude::*;
use bevy_image::Image;
use bevy_render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use sf_atmos::noise2::{mip_levels, with_mips};
use sf_atmos::{DetailKind, NoiseVolumes2, ShapeKind, CURL_SIZE, DETAIL2_SIZE, SHAPE2_SIZE, WEATHER2_SIZE};
use sf_tunables::{def, Def, Group, Source};
use sf_tunables_bevy::TunablesAppExt;

use crate::{noise_image, CloudImages};

/// `sky.clouds.noise.v2`: the cloudscape noise textures (CL-1). Off until the CL-2 look check.
pub const NOISE_V2: Def<bool> = def!(bool "sky.clouds.noise.v2" = false)
    .help("Cloud noise v2 (cloudscape port): Perlin-Worley or Perlin-Alligator shape and Alligator detail textures in place of the value-noise ones")
    .source(Source::Industry("cloudscape 3bd765e1 (HZD 2015 Perlin-Worley, Nubis 2017 Alligator)"))
    .group(Group::Sky);

/// `sky.clouds.noise.shape_kind`: the shape volume's cell noise.
pub const NOISE_SHAPE_KIND: Def<&'static str> = def!(choice "sky.clouds.noise.shape_kind" = "perlin_worley")
    .choices(&["perlin_worley", "perlin_alligator"])
    .help("Cloud shape noise: perlin_worley (HZD billows) or perlin_alligator (Nubis round puffs); regenerates the texture")
    .source(Source::Industry("cloudscape 3bd765e1 default"))
    .group(Group::Sky);

/// `sky.clouds.noise.detail_kind`: the detail volume's cell noise.
pub const NOISE_DETAIL_KIND: Def<&'static str> = def!(choice "sky.clouds.noise.detail_kind" = "alligator")
    .choices(&["alligator", "worley", "billow"])
    .help("Cloud detail noise: alligator (puffs with soft creases), worley (HZD erosion) or billow (|Perlin|); regenerates the texture")
    .source(Source::Industry("cloudscape 3bd765e1 default"))
    .group(Group::Sky);

/// What the tunables ask for.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct CloudNoise2 {
    pub enabled: bool,
    pub shape: ShapeKind,
    pub detail: DetailKind,
}

impl Default for CloudNoise2 {
    fn default() -> Self {
        Self {
            enabled: NOISE_V2.default_value(),
            shape: ShapeKind::parse(NOISE_SHAPE_KIND.default_value()).unwrap_or_default(),
            detail: DetailKind::parse(NOISE_DETAIL_KIND.default_value()).unwrap_or_default(),
        }
    }
}

type Kinds = (ShapeKind, DetailKind);

/// The v2 images once generated.
#[derive(Clone, Debug)]
pub struct Noise2Images {
    pub shape: Handle<Image>,
    pub detail: Handle<Image>,
    /// CL-2 binds it (curl offsets of the detail).
    pub curl: Handle<Image>,
    /// The v2 weather field (cloudscape `FS_WEATHER`): where clouds form.
    pub field: Handle<Image>,
}

/// The v2 generation job and images (`update_noise2`); read by [`crate::v2_bound`].
#[derive(Resource, Default)]
pub struct Noise2State {
    job: Option<(Kinds, Arc<Mutex<Option<NoiseVolumes2>>>)>,
    built: Option<(Kinds, Noise2Images)>,
    v1: Option<(Handle<Image>, Handle<Image>)>,
}

impl Noise2State {
    /// The v2 images, once generated.
    pub fn images(&self) -> Option<&Noise2Images> {
        self.built.as_ref().map(|(_, i)| i)
    }
}

pub(crate) fn build(app: &mut App) {
    app.init_resource::<CloudNoise2>().init_resource::<Noise2State>();
    let _bound = app.add_tunable(&NOISE_V2).bind_resource(|c: &mut CloudNoise2, on| c.enabled = on);
    let _bound = app.add_tunable(&NOISE_SHAPE_KIND).bind_resource(|c: &mut CloudNoise2, v| {
        if let Some(k) = ShapeKind::parse(v) {
            c.shape = k;
        }
    });
    let _bound = app.add_tunable(&NOISE_DETAIL_KIND).bind_resource(|c: &mut CloudNoise2, v| {
        if let Some(k) = DetailKind::parse(v) {
            c.detail = k;
        }
    });
}

/// A `size³` RGBA8 cube whose `data` already carries its mip chain ([`sf_atmos::noise2::with_mips`], CL-3).
fn mipped_cube(size: u32, data: Vec<u8>) -> Image {
    let cube = Extent3d { width: size, height: size, depth_or_array_layers: size };
    let mut image = Image::new_uninit(cube, TextureDimension::D3, TextureFormat::Rgba8Unorm, bevy_asset::RenderAssetUsages::RENDER_WORLD);
    image.texture_descriptor.mip_level_count = mip_levels(size);
    image.data = Some(data);
    image
}

fn upload(volumes: NoiseVolumes2, images: &mut Assets<Image>) -> Noise2Images {
    Noise2Images {
        shape: images.add(mipped_cube(SHAPE2_SIZE, volumes.shape)),
        detail: images.add(mipped_cube(DETAIL2_SIZE, volumes.detail)),
        curl: images.add(noise_image(
            Extent3d { width: CURL_SIZE, height: CURL_SIZE, depth_or_array_layers: 1 },
            TextureDimension::D2,
            volumes.curl,
            TextureFormat::Rgba8Snorm,
        )),
        field: images.add(noise_image(
            Extent3d { width: WEATHER2_SIZE, height: WEATHER2_SIZE, depth_or_array_layers: 1 },
            TextureDimension::D2,
            volumes.weather,
            TextureFormat::Rgba8Unorm,
        )),
    }
}

fn spawn_job(kinds: Kinds) -> Arc<Mutex<Option<NoiseVolumes2>>> {
    let slot = Arc::new(Mutex::new(None));
    let out = slot.clone();
    let spawned = std::thread::Builder::new().name("cloud noise v2".into()).spawn(move || {
        let started = std::time::Instant::now();
        let mut volumes = NoiseVolumes2::generate(kinds.0, kinds.1);
        // The footprint LOD's mips (CL-3), off the main thread with the rest.
        volumes.shape = with_mips(std::mem::take(&mut volumes.shape), SHAPE2_SIZE);
        volumes.detail = with_mips(std::mem::take(&mut volumes.detail), DETAIL2_SIZE);
        log::info!("cloud noise v2 ({:?}, {:?}) generated in {:.0} ms", kinds.0, kinds.1, started.elapsed().as_secs_f64() * 1000.0);
        if let Ok(mut s) = out.lock() {
            *s = Some(volumes);
        }
    });
    if let Err(e) = spawned {
        log::error!("cloud noise v2: no thread ({e}); the v1 noise stays bound");
    }
    slot
}

/// Collects a finished generation, starts one when the wanted kinds aren't built, and binds v2 or
/// v1 into [`CloudImages::noise`] (written only on a change, so the render world sees no churn).
pub(crate) fn update_noise2(want: Res<CloudNoise2>, mut state: ResMut<Noise2State>, mut images: ResMut<Assets<Image>>, mut cloud_images: ResMut<CloudImages>) {
    let Some(noise) = cloud_images.noise.as_ref() else { return };
    let v1 = state.v1.get_or_insert_with(|| (noise.shape.clone(), noise.detail.clone())).clone();
    let kinds = (want.shape, want.detail);

    let done = state.job.as_ref().and_then(|(k, slot)| slot.lock().ok().and_then(|mut s| s.take()).map(|v| (*k, v)));
    if let Some((k, volumes)) = done {
        state.job = None;
        let fresh = upload(volumes, &mut images);
        if let Some((_, old)) = state.built.replace((k, fresh)) {
            for h in [old.shape, old.detail, old.curl, old.field] {
                images.remove(&h);
            }
        }
    }
    let outdated = state.built.as_ref().is_none_or(|(k, _)| *k != kinds);
    if want.enabled && outdated && state.job.is_none() {
        state.job = Some((kinds, spawn_job(kinds)));
    }

    let (shape, detail) = match (want.enabled, state.images()) {
        (true, Some(v2)) => (v2.shape.clone(), v2.detail.clone()),
        _ => v1,
    };
    if (noise.shape != shape || noise.detail != detail)
        && let Some(n) = cloud_images.noise.as_mut()
    {
        n.shape = shape;
        n.detail = detail;
    }
}

#[cfg(test)]
#[path = "noise2_tests.rs"]
mod tests;
