//! Fire and smoke (`docs/specs/particles.md`): the effects of `records/effects.ron` are the engine's to draw (`sf_fx_bevy`), and a lamp whose
//! kind has a `sample.flame` record burns with one while it is on. One more flame is one more record.

use std::collections::BTreeMap;

use bevy::asset::AssetApp;
use bevy::asset::io::AssetSourceBuilder;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use sf_fx_bevy::{FxLibrary, FxPlugin, FxSource, StandingFx};
use sf_records::{RecordDb, RecordId};

/// The record kind of a flame.
pub const FLAME_KIND: &str = "sample.flame";

/// The engine's own files as pictures an effect can name: `engine://framework/fx/torch.png`. The game's are `sf_ui_content://<path>`.
const ENGINE_SOURCE: &str = "engine";

/// What burns where a kind of lamp has its light (`sample.flame`, its id the kind's).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Flame {
    /// The effect (`sf.fx.effect`).
    pub effect: RecordId,
    /// How far below the light the flame starts, metres.
    #[serde(default)]
    pub below_m: f32,
    /// Times the effect's own size.
    #[serde(default = "one")]
    pub size: f32,
}

fn one() -> f32 {
    1.0
}

impl Flame {
    pub(crate) fn burning(&self) -> StandingFx {
        StandingFx { effect: FxSource::Record(self.effect.clone()), offset: Vec3::NEG_Y * self.below_m, turn: Quat::IDENTITY, size: self.size }
    }
}

/// Every flame, by its kind of lamp, and the effects.
#[derive(Resource, Clone, Default)]
pub(crate) struct Flames {
    pub of: BTreeMap<RecordId, Flame>,
    library: FxLibrary,
}

impl Flames {
    /// # Errors
    /// An effect is wrong, or a flame has none, or a size that is none.
    pub(crate) fn read(records: &RecordDb) -> Result<Self, String> {
        let mut flames = Self::default();
        if let Some(why) = flames.library.0.refill(records).into_iter().next() {
            return Err(why);
        }
        for (id, flame) in records.iter::<Flame>() {
            if flames.library.0.get(&flame.effect).is_none() {
                return Err(format!("`{FLAME_KIND}` record `{id}`: no effect `{}`", flame.effect));
            }
            if !(flame.size > 0.0 && flame.size.is_finite() && flame.below_m.is_finite()) {
                return Err(format!("`{FLAME_KIND}` record `{id}`: `size` must be over 0, and `below_m` a number"));
            }
            flames.of.insert(id.clone(), flame.clone());
        }
        Ok(flames)
    }
}

/// Draws them. After the sky, whose fog they share.
pub(crate) fn add_drawn(app: &mut App) {
    let library = app.world().resource::<Flames>().library.clone();
    app.add_plugins(FxPlugin).insert_resource(library);
}

/// Lets effects name the engine's own pictures. Before Bevy's asset plugin.
pub struct EnginePictures;

impl Plugin for EnginePictures {
    fn build(&self, app: &mut App) {
        match sf_base::FRAMEWORK.dir() {
            Ok(folder) => {
                app.register_asset_source(ENGINE_SOURCE, AssetSourceBuilder::platform_default(&folder.to_string_lossy(), None));
            }
            // No log yet.
            Err(e) => eprintln!("{e}"),
        }
    }
}
