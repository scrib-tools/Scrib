//! Option rows that are tunables: a `ui.setting` record whose id is a tunable's name sets that tunable. The player's value is
//! kept in the profile by the settings store and written to the tunable at `User`, live. One more such option is one more
//! row and its words.

use bevy_app::{App, Plugin, PreUpdate};
use bevy_ecs::prelude::*;
use log::warn;
use sf_tunables_bevy::{SetBy, Tunables, Value};
use sf_ui::{SettingValue, SettingsStore, UiRegistry};

use crate::{UiRegistryRes, UiSettingsStore};

/// What the player's rows are and were set to last.
#[derive(Resource, Default)]
struct Rows(Vec<(String, Option<SettingValue>)>);

/// Present: the values kept in the profile stay off at start, and only a change made in the menu applies. Benchmarks and
/// screenshots insert it, as they skip the kept graphics levels, so no player's choice skews them.
#[derive(Resource, Debug)]
pub struct IgnoreKeptOptions;

/// Adds the rows to the options screen and keeps their tunables at the player's values. Needs [`UiRegistryRes`] once every
/// plugin is built.
pub struct TunableRowsPlugin {
    /// The game's rows, read once every plugin is built.
    pub rows: fn() -> UiRegistry,
}

impl Plugin for TunableRowsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Rows>().add_systems(PreUpdate, apply);
    }

    /// Once every plugin is built: the registry and the store are there.
    fn cleanup(&self, app: &mut App) {
        let page = (self.rows)();
        let world = app.world_mut();
        let Some(mut ui) = world.get_resource_mut::<UiRegistryRes>() else { return };
        ui.0.extend_settings(&page);
        if let Some(mut store) = world.get_resource_mut::<UiSettingsStore>() {
            for issue in store.0.add_settings(&page) {
                warn!("option rows: {issue:?}");
            }
        }
        // A value as it was last leaves the tunable to its other layers until the player changes it: the default, or the
        // kept value where those are ignored.
        let ignore = world.contains_resource::<IgnoreKeptOptions>();
        let defaults = SettingsStore::new(&page);
        let last = world.get_resource::<UiSettingsStore>().filter(|_| ignore).map_or(&defaults, |store| &store.0);
        let rows = page.settings().filter(|d| d.source.is_some()).map(|d| d.id.as_str().to_owned());
        let rows = rows.map(|key| (key.clone(), last.get(&key).cloned())).collect();
        world.resource_mut::<Rows>().0 = rows;
    }
}

/// The store changed: each row's new value goes to its tunable.
fn apply(store: Option<Res<UiSettingsStore>>, tunables: Option<ResMut<Tunables>>, mut rows: ResMut<Rows>) {
    let (Some(store), Some(mut tunables)) = (store, tunables) else { return };
    if !store.is_changed() {
        return;
    }
    for (key, last) in &mut rows.0 {
        let now = store.0.get(key).cloned();
        if now == *last {
            continue;
        }
        last.clone_from(&now);
        let Some(id) = tunables.id(key) else {
            warn!("option rows: {key} is no tunable");
            continue;
        };
        let value = match now {
            Some(SettingValue::Int(v)) => Value::Int(v),
            Some(SettingValue::Float(v)) => Value::Float(v),
            Some(SettingValue::Bool(v)) => Value::Bool(v),
            Some(SettingValue::Text(v)) => Value::Str(v),
            None => continue,
        };
        if let Err(e) = tunables.set_noted(id, value, SetBy::User, Some("options menu".to_owned())) {
            warn!("option rows: {key}: {e}");
        }
    }
}
