//! The options and the keys: the engine's screens (`sf_ui_screens`) over rows that are tunables (`sf_ui_bevy::TunableRowsPlugin`,
//! `records/options.ron`) and over the keymap. What the player changed is kept beside the saves, per game, as they are.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy_enhanced_input::prelude::*;
use sf_app_bevy::AppPhase;
use sf_app_bevy::bevy_state::prelude::State;
use sf_mods::Profile;
use sf_save_bevy::SaveConfig;
use sf_tunables_bevy::Tunables;
use sf_ui::{ActionDef, ActionRef, Keymap, Layer, PHASE_FRONTEND, PHASE_IN_GAME, SettingsStore, UiRegistry};
use sf_ui_bevy::{
    BINDINGS_CONTEXT, ScreenStackRes, TunableRowsPlugin, UI_CONTEXT_PRIORITY, UiCommands, UiKeymap, UiLocalizer, UiProfile, UiRebinder, UiRegistryRes, UiScreenRoot, UiSettingsStore,
    keep_tunable_rows, parse_inputs,
};
use sf_ui_screens::{KeybindsScreen, OptionsChange, OptionsEvent, OptionsModel, OptionsScreen, ScreenSystems};

use crate::controls::CONTEXT;

/// The records of the screens this module fills.
const OPTIONS: &str = "options"; // content: code (the screen this module fills)
const KEYS: &str = "keybinds"; // content: code (the screen this module fills)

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

/// Over the menu that is open: back leads there.
pub(crate) fn open(
    mut commands: Commands,
    mut screens: UiCommands,
    registry: Res<UiRegistryRes>,
    store: Res<UiSettingsStore>,
    strings: Res<UiLocalizer>,
    phase: Res<State<AppPhase>>,
) {
    let mut model = OptionsModel::from_settings(&registry.0, Some(&store.0), Some(&strings.0));
    model.set_condition_context(Some(if *phase.get() == AppPhase::InGame { PHASE_IN_GAME } else { PHASE_FRONTEND }), None);
    match screens.push(OPTIONS) {
        Ok(_) => _ = commands.spawn((UiScreenRoot(OPTIONS.into()), OptionsScreen::new(model))),
        Err(e) => error!("no options: {e}"),
    }
}

/// A row's value goes to the store, and from there to its tunable and the file.
fn change(mut events: MessageReader<OptionsEvent>, mut store: ResMut<UiSettingsStore>, mut commands: Commands, mut screens: UiCommands) {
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
            OptionsChange::OpenKeybinds => match screens.push(KEYS) {
                Ok(_) => _ = commands.spawn((UiScreenRoot(KEYS.into()), KeybindsScreen::new(Some(CONTEXT)))),
                Err(e) => error!("no keys: {e}"),
            },
            // No row here is a button; back has closed the screen.
            OptionsChange::Activate(_) | OptionsChange::Back => {}
        }
    }
}

/// Which of its keys a [`GameKeys`] context has while a window is open: the window comes first.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Spare {
    /// All but those no window can do without: choose, back, open, the arrows.
    OfItsNeeds,
    /// All but those of any window.
    OfItsKeys,
}

/// Which keys are bound now.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Bound {
    None,
    All,
    Only(Spare),
}

/// The keys of the game that are not the body's, in the context `C`. They come before an open window's own keys, so while
/// one is open they are only what is [`Spare`]; while a key is being chosen for an action there are none. Bound anew, a key
/// waits until it was let go.
#[derive(SystemParam)]
pub(crate) struct GameKeys<'w, 's, C: Component> {
    commands: Commands<'w, 's>,
    keymap: Res<'w, UiKeymap>,
    windows: Option<Res<'w, ScreenStackRes>>,
    capture: Option<Res<'w, UiRebinder>>,
    old: Query<'w, 's, Entity, With<C>>,
    /// The keymap's version, and which of its keys are bound.
    seen: Local<'s, Option<(u64, Bound)>>,
}

impl<C: Component + Default> GameKeys<'_, '_, C> {
    /// Call it every frame, after the screens. `spare` says what is left beside the open window of that name, `None`: nothing.
    /// `actions` spawns the actions of the context it is given, each with its name in `controls.toml`.
    pub(crate) fn bind<const N: usize>(&mut self, spare: impl Fn(&str) -> Option<Spare>, actions: impl FnOnce(&mut Commands, Entity) -> [(Entity, &'static str); N]) {
        let window = self.windows.as_ref().and_then(|w| w.0.input_target()).filter(|w| matches!(w.layer, Layer::Menu | Layer::Modal));
        let captures = self.capture.as_ref().is_some_and(|c| c.0.blocks_ui());
        let keys = if captures { Bound::None } else { window.map_or(Bound::All, |w| spare(w.id.as_str()).map_or(Bound::None, Bound::Only)) };
        let now = (self.keymap.0.version(), keys);
        if self.seen.replace(now) == Some(now) {
            return;
        }
        for old in &self.old {
            self.commands.entity(old).despawn();
        }
        if keys == Bound::None {
            return;
        }
        let taken = |input: &str| matches!(keys, Bound::Only(spare) if of_windows(&self.keymap.0, spare, input));
        let context = self.commands.spawn((C::default(), ContextPriority::<C>::new(UI_CONTEXT_PRIORITY + 1))).id();
        for (action, name) in actions(&mut self.commands, context) {
            self.commands.entity(action).insert(ActionSettings { require_reset: true, ..default() });
            for input in self.keymap.0.bound_all(&ActionRef::new(CONTEXT, name)).filter(|i| !taken(i)) {
                for binding in parse_inputs(input).unwrap_or_default() {
                    self.commands.spawn((BindingOf(action), binding));
                }
            }
        }
    }
}

/// Whether an open window needs or uses `input`.
fn of_windows(keymap: &Keymap, spare: Spare, input: &str) -> bool {
    let theirs = |def: &&ActionDef| def.id.context == BINDINGS_CONTEXT && (def.required || spare == Spare::OfItsKeys);
    keymap.actions().filter(theirs).any(|def| keymap.bound_all(&def.id).any(|i| i == input))
}
