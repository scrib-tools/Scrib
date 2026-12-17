//! Cloud forms (trial, `weather/cloud-forms.md`): the switch, the placement knobs and the atlas of sculpted shapes
//! ([`sf_atmos::forms`]), baked off-thread when first wanted and again when the recipes change. Until it is ready, and
//! with the switch off, the clouds keep their height profiles.

use std::sync::{Arc, Mutex};

use bevy_app::App;
use bevy_asset::{Assets, Handle};
use bevy_ecs::prelude::*;
use bevy_image::Image;
use bevy_render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use sf_atmos::forms::{FormAtlas, FormPlacement, FormRecipe, FORM_SIZE};
use sf_tunables::{def, Def, Group, Source, Unit};
use sf_tunables_bevy::TunablesAppExt;

use crate::noise_image;

/// `sky.clouds.forms.enabled`: sculpted cloud bodies for the genera that name some.
pub const FORMS: Def<bool> = def!(bool "sky.clouds.forms.enabled" = false)
    .help("Sculpted clouds: genera with forms draw shaped bodies (towers, anvils) instead of a height profile over the coverage")
    .source(Source::Guess)
    .group(Group::Sky);

/// `sky.clouds.forms.cell_m`: the width of sky one form takes.
pub const FORMS_CELL: Def<f32> = def!(float "sky.clouds.forms.cell_m" = 7_000.0)
    .range(1_500.0, 20_000.0)
    .unit(Unit::Meters)
    .help("Size of the sculpted clouds: the width of sky each takes (a whole number of them fills the weather field's tile)")
    .source(Source::Guess)
    .group(Group::Sky);

/// `sky.clouds.forms.fill`: how fast the coverage fills the sky with forms.
pub const FORMS_FILL: Def<f32> = def!(float "sky.clouds.forms.fill" = 1.6)
    .range(0.2, 4.0)
    .unit(Unit::Ratio)
    .help("How many sculpted clouds a weather's coverage makes (2: every place is taken at half coverage)")
    .source(Source::Guess)
    .group(Group::Sky);

/// The forms the sky may draw: the tunables' switch and placement, and the recipes the weather records give.
#[derive(Resource, Clone, Debug, PartialEq)]
pub struct CloudForms {
    pub enabled: bool,
    pub cell_m: f32,
    pub fill: f32,
    /// In atlas order (`sf_atmos::FormSet` counts in their variants).
    pub recipes: Arc<Vec<FormRecipe>>,
}

impl Default for CloudForms {
    fn default() -> Self {
        Self { enabled: FORMS.default_value(), cell_m: FORMS_CELL.default_value(), fill: FORMS_FILL.default_value(), recipes: Arc::default() }
    }
}

/// What the frame draws with: the atlas, its slots and the placement.
#[derive(Clone, Debug)]
pub struct DrawnForms {
    pub atlas: Handle<Image>,
    pub slots: u32,
    pub place: FormPlacement,
}

type Recipes = Arc<Vec<FormRecipe>>;

/// The bake job and the atlas it made.
#[derive(Resource, Default)]
pub struct FormsState {
    job: Option<(Recipes, Arc<Mutex<Option<FormAtlas>>>)>,
    built: Option<(Recipes, Handle<Image>, u32)>,
}

impl FormsState {
    /// The forms to draw this frame: switched on and baked for the recipes now wanted (slots of other recipes would draw
    /// the wrong clouds).
    pub fn drawn(&self, want: &CloudForms, field_tile_m: f32) -> Option<DrawnForms> {
        let (recipes, atlas, slots) = self.built.as_ref()?;
        (want.enabled && *slots > 0 && *recipes == want.recipes).then(|| DrawnForms {
            atlas: atlas.clone(),
            slots: *slots,
            place: FormPlacement::new(field_tile_m, want.cell_m, want.fill),
        })
    }
}

pub(crate) fn build(app: &mut App) {
    app.init_resource::<CloudForms>().init_resource::<FormsState>();
    let _bound = app.add_tunable(&FORMS).bind_resource(|c: &mut CloudForms, on| c.enabled = on);
    let _bound = app.add_tunable(&FORMS_CELL).bind_resource(|c: &mut CloudForms, v| c.cell_m = v);
    let _bound = app.add_tunable(&FORMS_FILL).bind_resource(|c: &mut CloudForms, v| c.fill = v);
}

fn spawn_bake(recipes: Recipes) -> Arc<Mutex<Option<FormAtlas>>> {
    let slot = Arc::new(Mutex::new(None));
    let out = slot.clone();
    let spawned = std::thread::Builder::new().name("cloud forms".into()).spawn(move || {
        let started = std::time::Instant::now();
        let atlas = FormAtlas::bake(&recipes);
        log::info!("cloud forms: {} forms of {} kinds baked in {:.0} ms", atlas.slots, recipes.len(), started.elapsed().as_secs_f64() * 1000.0);
        if let Ok(mut s) = out.lock() {
            *s = Some(atlas);
        }
    });
    if let Err(e) = spawned {
        log::error!("cloud forms: no thread ({e}); the clouds keep their height profiles");
    }
    slot
}

/// Collects a finished bake and starts one when the wanted recipes aren't baked.
pub(crate) fn update_forms(want: Res<CloudForms>, mut state: ResMut<FormsState>, mut images: ResMut<Assets<Image>>) {
    let done = state.job.as_ref().and_then(|(r, slot)| slot.lock().ok().and_then(|mut s| s.take()).map(|a| (r.clone(), a)));
    if let Some((recipes, atlas)) = done {
        state.job = None;
        let handle = if atlas.slots == 0 {
            Handle::default()
        } else {
            let [x, y, z] = FORM_SIZE.map(|n| u32::try_from(n).expect("a small texture"));
            let size = Extent3d { width: x, height: y, depth_or_array_layers: z * atlas.slots };
            images.add(noise_image(size, TextureDimension::D3, atlas.data, TextureFormat::R8Unorm))
        };
        if let Some((_, old, _)) = state.built.replace((recipes, handle, atlas.slots)) {
            images.remove(&old);
        }
    }
    let outdated = state.built.as_ref().is_none_or(|(r, _, _)| *r != want.recipes);
    if want.enabled && outdated && state.job.is_none() {
        state.job = Some((want.recipes.clone(), spawn_bake(want.recipes.clone())));
    }
}

#[cfg(test)]
#[path = "forms_tests.rs"]
mod tests;
