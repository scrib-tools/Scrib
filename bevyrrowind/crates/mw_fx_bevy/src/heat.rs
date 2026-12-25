//! Heat haze in the game (superfargoth `docs/specs/heat-haze.md`): [`HeatPlugin`] with its library filled from the loaded records
//! (`sf.heat.source`), again after a records reload, so saving `records/heat.ron` shows on what is hot. Off until `heat.enabled` is on.
//!
//! The fires of the world: who places a light that is a fire marks it with [`FireLight`], and the light's row of `mw.light.heat`
//! makes it a [`HeatSource`], on the mark and again on a reload. Nothing runs per frame for it. A fire that is put out is a hidden
//! light, and what is hidden has no haze.

use std::collections::HashMap;
use std::sync::Arc;

use bevy_app::{App, Plugin, PreUpdate};
use bevy_ecs::prelude::*;
use mw_boot_bevy::hot_reload::{LiveRecords, RecordsChanged};
use mw_world::light_heat::LightHeat;
use sf_heat_bevy::sf_heat::Library;
use sf_heat_bevy::{HeatLibrary, HeatPlugin, HeatSource};
use sf_records::{RecordDb, RecordId};

#[cfg(test)]
#[path = "heat_tests.rs"]
mod tests;

/// On the light of a placed fire: hot air rises there if the light has a row of `mw.light.heat`.
#[derive(Component, Clone, Debug, PartialEq)]
#[component(immutable)]
pub struct FireLight {
    /// The light's record id.
    pub light: RecordId,
    /// The scale it is placed at.
    pub scale: f32,
}

/// The rows of `mw.light.heat`, by the light's id.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
struct LightHeats(HashMap<RecordId, LightHeat>);

impl LightHeats {
    fn of(db: &RecordDb) -> Self {
        Self(db.iter::<LightHeat>().map(|(id, heat)| (id.clone(), heat.clone())).collect())
    }

    fn source(&self, fire: &FireLight) -> Option<HeatSource> {
        let heat = self.0.get(&fire.light)?;
        Some(HeatSource { size: heat.size * fire.scale, ..HeatSource::new(heat.source.clone()) })
    }
}

/// Draws the hot air of these records (`None`: the builtin mod's). After the renderer's plugins.
pub struct GameHeatPlugin(pub Option<Arc<RecordDb>>);

impl Plugin for GameHeatPlugin {
    fn build(&self, app: &mut App) {
        let of = |db: &RecordDb| (HeatLibrary(Library::of(db)), LightHeats::of(db));
        let (library, lights) = match &self.0 {
            Some(db) => of(db),
            None => of(&mw_mods::base_record_db()),
        };
        app.insert_resource(library)
            .insert_resource(lights)
            .add_plugins(HeatPlugin)
            .add_message::<RecordsChanged>()
            .add_observer(on_fire)
            .add_systems(PreUpdate, reload.run_if(on_message::<RecordsChanged>));
    }
}

#[allow(clippy::needless_pass_by_value)] // an observer
fn on_fire(lit: On<Insert<FireLight>>, fires: Query<&FireLight>, lights: Res<LightHeats>, mut commands: Commands) {
    if let Some(source) = fires.get(lit.entity).ok().and_then(|f| lights.source(f)) {
        commands.entity(lit.entity).try_insert(source);
    }
}

/// After a records reload; one with errors (a file that does not parse) keeps everything as it was.
#[allow(clippy::needless_pass_by_value)]
fn reload(
    mut commands: Commands,
    mut changed: MessageReader<RecordsChanged>,
    live: Option<Res<LiveRecords>>,
    mut library: ResMut<HeatLibrary>,
    mut lights: ResMut<LightHeats>,
    fires: Query<(Entity, &FireLight)>,
) {
    let Some(last) = changed.read().last() else { return };
    let Some(live) = live.filter(|_| last.errors.is_empty()) else { return };
    library.set_if_neq(HeatLibrary(Library::of(&live.0)));
    if !lights.set_if_neq(LightHeats::of(&live.0)) {
        return;
    }
    for (entity, fire) in &fires {
        match lights.source(fire) {
            Some(source) => commands.entity(entity).try_insert(source),
            None => commands.entity(entity).try_remove::<HeatSource>(),
        };
    }
}
