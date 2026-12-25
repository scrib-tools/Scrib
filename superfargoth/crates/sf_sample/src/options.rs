//! The options and the keys: the engine's screens (`sf_ui_screens`) over rows that are tunables (`sf_ui_bevy::TunableRowsPlugin`,
//! `records/options.ron`) and over the keymap. What the player changed is kept beside the saves, per game, as they are.

use bevy::prelude::*;
use sf_mods::Profile;
use sf_save_bevy::SaveConfig;
use sf_tunables_bevy::Tunables;
use sf_ui::{SettingsStore, UiRegistry};
use sf_ui_bevy::{TunableRowsPlugin, UiKeymap, UiProfile, UiRegistryRes, UiSettingsStore, keep_tunable_rows};
use sf_ui_screens::open_options::open_keybinds;
use sf_ui_screens::{OptionsChange, OptionsEvent, ScreenSystems};

use crate::controls::CONTEXT;

/// The file beside the saves, without its ending.
const FILE: &str = "options"; // content: code (a file this module writes)

/// The rows and what the player chose. Call it when the saves' folder, the screens and the keymap are there.
pub(crate) fn add(app: &mut App) {
    let folder = app.world().get_resource::<SaveConfig>().map(|c| c.root.clone());
    let kept = folder.as_deref().map(|dir| Profile::path_in(dir, FILE)).filter(|path| path.exists());
    let profile = kept.map(Profile::load).transpose().unwrap_or_else(|e| {
        warn!("the options are the game's own, the kept ones cannot be read: {e}");
        None
    });
    let profile = profile.unwrap_or_else(|| Profile::new(FILE, []));
    for issue in app.world_mut().resource_mut::<UiKeymap>().0.load_from(&profile) {
        warn!("{FILE}: {issue}");
    }
    // The rows take their values from it when they come (`TunableRowsPlugin`).
    let mut store = SettingsStore::new(&UiRegistry::default());
    for issue in store.load_from(&profile) {
        warn!("{FILE}: {issue:?}");
    }
    app.insert_resource(UiSettingsStore(store)).add_plugins(TunableRowsPlugin { rows });
    if folder.is_some() {
        app.insert_resource(UiProfile { profile, dir: folder, dirty: false, last_error: None });
    }
}

/// Needs the engine's screens.
pub(crate) fn add_screens(app: &mut App) {
    app.add_systems(Update, change.before(ScreenSystems::Spawn));
}

/// Only what does something here: the engine's rows for sound and start videos do not.
fn rows(world: &mut World) -> UiRegistry {
    world.resource_scope(|world, mut ui: Mut<UiRegistryRes>| {
        keep_tunable_rows(&mut ui.0, world.resource::<Tunables>());
        ui.0.clone()
    })
}

/// A row's value goes to the store, and from there to its tunable and the file.
fn change(mut events: MessageReader<OptionsEvent>, mut store: ResMut<UiSettingsStore>, mut commands: Commands) {
    for event in events.read() {
        match &event.change {
            OptionsChange::Set(key, value) => {
                if let Err(e) = store.0.set(key, value.clone()) {
                    warn!("options: {e:?}");
                }
            }
            OptionsChange::Reset(keys) => {
                for key in keys {
                    store.0.reset(key);
                }
            }
            OptionsChange::OpenKeybinds => commands.run_system_cached_with(open_keybinds, Some(CONTEXT)),
            // No row here is a button; back has closed the screen.
            OptionsChange::Activate(_) | OptionsChange::Back => {}
        }
    }
}
