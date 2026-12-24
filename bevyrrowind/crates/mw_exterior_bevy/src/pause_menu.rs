//! The pause (escape) menu (superfargoth `ui.md` "Stock screens"): the stock `sf_ui_screens`
//! pause menu and, on top of it, the stock options screen.
//!
//! - **Open**: the rebindable UI "open menu" action (`sf_ui_bevy::UiAction::OpenMenu`: Esc,
//!   gamepad Start) in player mode. UI actions reach only the stack's input target, so the
//!   game keeps a HUD-layer screen ("hud") open as the target of play: with no menu open, Esc
//!   is that screen's open-menu action; with a menu (dialogue, journal, inventory, keybinds)
//!   open, Esc is the menu's Back and closes it first. The console blocks the keys while open.
//!   `mw_player_bevy::hud` spawns the `HudScreen` root on the same record and draws the HUD.
//! - **Pause**: the "pause" and "options" records declare `pause = "WhileOpen"`; while
//!   `ScreenStack::pauses_game` holds, Bevy's virtual clock is paused (`Time<Virtual>`, the
//!   engine's pause), so the fixed-step physics, animation, the sky clock and NPCs stop. The
//!   player's controls pause through `dialogue.rs`'s menu seam (`PlayerMode::paused`, any
//!   Menu-layer screen).
//! - **Choices**: Resume (or Back) closes the menu (the screen does); Quit, after its yes/no,
//!   exits (`AppExit::Success`); a release run saves first, for both (`leave.rs`); Main menu, after its yes/no, closes
//!   the Menu layer and enters `AppPhase::Frontend` (menus.md §1: leaving the world tears it
//!   down, `teardown.rs`; the main menu opens there, `main_menu.rs`). Only a run with a front end
//!   (the release start, which registers the main menu screen) lists it; dev runs (`view`,
//!   `scene`) have none. Options opens the options screen on top (its Back returns
//!   here); Save and Load open the save/load screen on top (`mw_saves_bevy::menu`, which lists
//!   the save folder and carries the choices out; its Back returns here). HUD layout opens the HUD's edit mode on top
//!   (`sf_ui_screens` `HudEditScreen`); `mw_player_bevy::hud` keeps the HUD in view under it.
//! - **Options**: the settings store (`UiSettingsStore`, every `ui.setting` record, values from
//!   the player's profile `profiles/<name>.toml` `[settings.<mod>]`, only non-defaults) is
//!   inserted here at startup; strings come from the builtin mod's Fluent file (`controls.rs`),
//!   as do the pause menu's Main menu strings (`pause-main-menu`, `pause-confirm-main-menu`).
//!   A change is written to the store at once and applies live where a consumer reads the store
//!   (the framework's audio page: `sf_audio_bevy` `SettingsAudioPlugin` in `mw_audio_bevy`);
//!   other settings are stored only (logged). The profile file is written when the player
//!   leaves the menus, or on exit (`sf_ui_bevy` `sync_profile`, console/PC convention: not
//!   once per slider step). "Key bindings" opens the keybinds screen on top (`controls.rs`);
//!   its Back returns to the options.
//! - **Order of the pages**: the loaded mods' `ui.option_page` records (the framework's:
//!   `framework/records/option_pages.ron`), again after a saved record file.
//! - **Display page** (`display_page.rs`): the framework's window mode, resolution and vsync rows, `Machine` settings too.
//! - **Graphics page** (`graphics_page.rs`, tunables T5d): the preset rows are `ui.setting`
//!   records added to the registry here; a pick applies live through the preset drivers, the rows
//!   follow the drivers (`graphics_page::sync_rows`), and the picks are `Machine` settings, saved
//!   to `<user data>/machine.toml` (`sf_ui_bevy::load_machine_settings` here, written when the
//!   menus close).
//! - **Advanced page** (`advanced_page.rs`, MF-6): one row per player feature switch, generated at
//!   `Plugin::cleanup`; a pick sets the switch at `User` (`advanced_page::pick`), the rows follow
//!   the switches (`advanced_page::sync_rows`), saved with the graphics levels.

use bevy::prelude::*;
use mw_boot_bevy::hot_reload::LiveRecords;
use sf_app_bevy::AppPhase;
use sf_app_bevy::bevy_state::prelude::NextState;
use sf_console_bevy::ConsoleOpen;
use sf_records::RecordDb;
use sf_tunables_bevy::{FeatureSwitches, Presets, Tunables};
use sf_ui::{Layer, SettingValue, SettingsStore, UiRegistry};
use mw_controls_bevy::Control;
use sf_ui_bevy::{Device, InputMode, ScreenStackRes, UiAction, UiActionEvent, UiKeymap, UiLocalizer, UiRegistryRes, UiScreenRoot, UiSettingsStore, UiSystems};
use sf_ui_screens::{
    HudEditScreen, OptionsChange, OptionsEvent, OptionsModel, OptionsScreen, PauseChoice, PauseMenuEvent, PauseMenuModel, PauseMenuScreen, SaveLoadMode,
    ScreenSystems,
};

use mw_player_bevy::PlayerMode;
use mw_saves_bevy::OpenSaveLoad;

/// The HUD screen: the input target of play (carries the open-menu action).
pub const HUD: &str = mw_player_bevy::hud::HUD_SCREEN;
/// The pause menu's screen id.
pub const PAUSE: &str = "pause";
/// The options screen's id.
pub const OPTIONS: &str = "options";
/// The options' action that opens the HUD's edit mode.
pub const HUD_LAYOUT: &str = "ui.hud.arrange";
/// The options' action that frees a stuck player.
pub const STUCK: &str = "player.stuck";

/// After `dialogue::add` (the UI plugins and the game's screen registry). `db`: the loaded mods' records, for their
/// screens and the order of the option pages.
pub fn add(app: &mut App, db: Option<&RecordDb>) {
    mw_boot_bevy::ui_screens::add(app);
    mw_boot_bevy::ui_screens::follow(app, db);
    let world = app.world_mut();
    let Some(mut registry) = world.get_resource_mut::<UiRegistryRes>() else { return };
    registry.0.extend_settings(&crate::graphics_page::registry());
    if let Some(db) = db {
        registry.0.set_option_pages(db);
    }
    if !world.contains_resource::<UiSettingsStore>() {
        let profile = mw_boot_bevy::mods::bindings_profile();
        let store = settings_store(&world.resource::<UiRegistryRes>().0, profile.as_ref().map(|(_, p)| p));
        world.insert_resource(store);
        if let Some(path) = crate::graphics_page::machine_file() {
            match sf_ui_bevy::load_machine_settings(world, path) {
                Ok(issues) => issues.iter().for_each(|i| warn!("machine settings: {i:?}")),
                Err(e) => warn!("machine settings: {e}"),
            }
        }
    }
    app.add_systems(
        Update,
        (
            (keep_hud, open_pause_menu).chain().run_if(menu_may_open).after(UiSystems::Dispatch).before(ScreenSystems::Spawn),
            (host_pause_menu, host_death_main_menu, host_options, host_actions, crate::graphics_page::sync_rows, crate::advanced_page::sync_rows)
                .chain()
                .run_if(menu_has_work)
                .before(pause_time)
                .after(ScreenSystems::Input),
            pause_time.after(ScreenSystems::Input),
            follow_device
                .run_if(any_with_component::<PauseMenuScreen>)
                .run_if(keys_changed)
                .before(ScreenSystems::Spawn),
        ),
    );
    app.add_systems(Update, live_option_pages.run_if(resource_exists_and_changed::<LiveRecords>));
    // The save/load screen's request (`mw_saves_bevy::menu` hosts it and registers it too).
    app.add_message::<OpenSaveLoad>();
    app.add_message::<sf_save_bevy::LeaveRequest>();
    // The rest screen's request (`mw_rpg_bevy::rest` hosts it and registers it too).
    app.add_message::<mw_rpg_bevy::rest::RestOpen>();
    // The level-up screen's request (`mw_rpg_bevy::level_up` hosts it and registers it too).
    app.add_message::<mw_rpg_bevy::level_up::LevelUpAsk>();
    // The character window's (`mw_rpg_bevy::character_sheet`).
    app.add_message::<mw_rpg_bevy::character_sheet::CharacterOpen>();
    // The magic window's (`mw_rpg_bevy::magic_window`).
    app.add_message::<mw_rpg_bevy::magic_window::MagicOpen>();
    // The way out for a stuck player (`mw_player_bevy::unstuck`).
    app.add_message::<mw_player_bevy::unstuck::FreePlayer>();
    // The journal's (`mw_rpg_bevy::dialogue::journal_open`).
    app.add_message::<mw_rpg_bevy::dialogue::journal_open::JournalOpen>();
}

/// The option pages' order again after a saved record file (dev builds); an open options screen shows it when next opened.
#[allow(clippy::needless_pass_by_value)] // system parameters
/// [`keep_hud`] or [`open_pause_menu`] has something to do: the HUD is closed, an action came, or the console changed
/// (its Esc must be seen in its own frame, or it would swallow the next one).
fn menu_may_open(stack: Res<ScreenStackRes>, actions: Res<Messages<UiActionEvent>>, console: Option<Res<ConsoleOpen>>) -> bool {
    !actions.is_empty() || !stack.0.is_open(HUD) || console.is_some_and(|c| c.is_changed())
}

/// A menu answered or an options screen is open. The buffers, not a reader: a message stays in them until the systems
/// behind this condition had a frame to read it.
fn menu_has_work(
    pause: Res<Messages<PauseMenuEvent>>,
    death: Res<Messages<sf_ui_screens::DeathScreenEvent>>,
    options: Res<Messages<OptionsEvent>>,
    screens: Query<(), With<OptionsScreen>>,
) -> bool {
    !pause.is_empty() || !death.is_empty() || !options.is_empty() || !screens.is_empty()
}

fn live_option_pages(live: Res<LiveRecords>, mut registry: ResMut<UiRegistryRes>) {
    registry.0.set_option_pages(&live.0);
}

/// The windows of the game this menu can lead to, in order, each with its play control. One without a control has no key at all.
const WINDOWS: [(PauseChoice, Option<Control>); 4] = [
    (PauseChoice::Character, Some(Control::Character)),
    (PauseChoice::Magic, None),
    (PauseChoice::Journal, Some(Control::Journal)),
    (PauseChoice::Rest, None),
];

/// The pause menu's model: what one does with a paused game (Main menu only with a front end to return to). Aside: Level up
/// while one is ready and the offer rule lists it (`mw_rpg_bevy::level_up`, `level.offer.menu`), and the [`WINDOWS`] the
/// player's device has no key or button for; one that is bound leaves the menu by itself.
fn model(front_end: bool, level_up: bool, keys: Option<(&UiKeymap, Device)>) -> PauseMenuModel {
    let mut model = PauseMenuModel::default();
    if !front_end {
        model.entries.retain(|e| e.choice != PauseChoice::MainMenu);
    }
    let bound = |control: Control| keys.is_some_and(|(keymap, device)| !keymap.0.bound(&control.id(), device).is_empty());
    let windows = WINDOWS.into_iter().filter(|(_, control)| !control.is_some_and(bound)).map(|(choice, _)| choice);
    model.aside = level_up.then_some(PauseChoice::LevelUp).into_iter().chain(windows).map(sf_ui_screens::PauseEntry::new).collect();
    model
}

fn keys_changed(keymap: Option<Res<UiKeymap>>, device: Option<Res<InputMode>>) -> bool {
    keymap.zip(device).is_some_and(|(k, d)| k.is_changed() || d.is_changed())
}

/// The other device taken up while the menu is open: it lists that one's windows.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn follow_device(
    mut menus: Query<&mut PauseMenuScreen>,
    level_up: Option<Res<mw_rpg_bevy::level_up::LevelUpState>>,
    front_end: Option<Res<crate::main_menu::FrontEnd>>,
    (keymap, device): (Res<UiKeymap>, Res<InputMode>),
) {
    let level_up = level_up.is_some_and(|l| l.menu_entry);
    for mut menu in &mut menus {
        let next = model(front_end.is_some(), level_up, Some((&keymap, device.0)));
        if menu.model != next {
            menu.model = next;
        }
    }
}

/// Keeps the HUD screen open (a load clears only the Menu and Modal layers).
#[allow(clippy::needless_pass_by_value)] // system parameters
fn keep_hud(mut stack: ResMut<ScreenStackRes>, registry: Res<UiRegistryRes>) {
    if !stack.0.is_open(HUD)
        && let Err(e) = stack.0.push(&registry.0, HUD)
    {
        warn!("pause menu: {e:?}");
    }
}

/// The open-menu action on the HUD opens the pause menu in player mode, never behind a loading screen (BG-536).
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments, clippy::type_complexity)] // system parameters
fn open_pause_menu(
    mut commands: Commands,
    mut actions: MessageReader<UiActionEvent>,
    mut stack: ResMut<ScreenStackRes>,
    registry: Res<UiRegistryRes>,
    mode: Option<Res<PlayerMode>>,
    console: Option<Res<ConsoleOpen>>,
    (level_up, front_end): (Option<Res<mw_rpg_bevy::level_up::LevelUpState>>, Option<Res<crate::main_menu::FrontEnd>>),
    loading: Query<(), With<sf_ui_screens::LoadingScreen>>,
    (keymap, device): (Option<Res<UiKeymap>>, Option<Res<InputMode>>),
) {
    let pressed = actions.read().any(|a| a.action == UiAction::OpenMenu && a.screen.as_str() == HUD);
    if !pressed || !mode.is_some_and(|m| m.on) || stack.0.top(Layer::Menu).is_some() || !loading.is_empty() {
        return;
    }
    // Esc that just closed the console isn't a menu press.
    if console.is_some_and(|c| c.0 || c.is_changed()) {
        return;
    }
    let keys = keymap.as_deref().zip(device.as_deref().map(|d| d.0));
    commands.spawn((UiScreenRoot(PAUSE.into()), PauseMenuScreen::new(model(front_end.is_some(), level_up.is_some_and(|l| l.menu_entry), keys))));
    if let Err(e) = stack.0.push(&registry.0, PAUSE) {
        warn!("pause menu: {e:?}");
    }
}

/// The menu's choices. Resume has already closed the screen.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
fn host_pause_menu(
    mut commands: Commands,
    mut choices: MessageReader<PauseMenuEvent>,
    mut stack: ResMut<ScreenStackRes>,
    registry: Res<UiRegistryRes>,
    store: Option<Res<UiSettingsStore>>,
    localizer: Option<Res<UiLocalizer>>,
    mut out: crate::leave::WayOut,
    mut open_saves: MessageWriter<OpenSaveLoad>,
    mut open_rest: MessageWriter<mw_rpg_bevy::rest::RestOpen>,
    (mut open_level_up, mut open_character, mut open_magic, mut open_journal): (
        MessageWriter<mw_rpg_bevy::level_up::LevelUpAsk>,
        MessageWriter<mw_rpg_bevy::character_sheet::CharacterOpen>,
        MessageWriter<mw_rpg_bevy::magic_window::MagicOpen>,
        MessageWriter<mw_rpg_bevy::dialogue::journal_open::JournalOpen>,
    ),
    mut phase: Option<ResMut<NextState<AppPhase>>>,
) {
    for event in choices.read() {
        match event.choice {
            PauseChoice::Quit => {
                info!("pause menu: quit");
                out.quit();
            }
            // Leaving the world tears it down; the front end opens the main menu.
            PauseChoice::MainMenu => {
                info!("pause menu: main menu");
                if out.ask(sf_save_bevy::LeaveTo::FrontEnd) {
                    continue;
                }
                stack.0.clear(Layer::Menu);
                if let Some(phase) = phase.as_mut() {
                    phase.set(AppPhase::Frontend);
                } else {
                    warn!("pause menu: no app phases, no main menu to return to");
                }
            }
            PauseChoice::Options => open_options(&mut commands, &mut stack, &registry, store.as_deref(), localizer.as_deref(), sf_ui::PHASE_IN_GAME),
            // Resume: the screen has closed itself.
            PauseChoice::Resume => {}
            // Rest / Wait: the menu closes, then the rest screen opens as the bed's Sleep would (anywhere: the
            // screen offers Wait only where sleeping is not allowed).
            // Level up: the menu closes, then the level-up screen opens (the offer rule allowed the menu: listed).
            PauseChoice::LevelUp => {
                stack.0.close(PAUSE);
                open_level_up.write(mw_rpg_bevy::level_up::LevelUpAsk(mw_rpg_bevy::level_up::OfferTrigger::Menu));
            }
            PauseChoice::Character => {
                stack.0.close(PAUSE);
                open_character.write(mw_rpg_bevy::character_sheet::CharacterOpen);
            }
            PauseChoice::Magic => {
                stack.0.close(PAUSE);
                open_magic.write(mw_rpg_bevy::magic_window::MagicOpen);
            }
            PauseChoice::Journal => {
                stack.0.close(PAUSE);
                open_journal.write(mw_rpg_bevy::dialogue::journal_open::JournalOpen);
            }
            PauseChoice::Rest => {
                stack.0.close(PAUSE);
                open_rest.write(mw_rpg_bevy::rest::RestOpen { bed: false });
            }
            PauseChoice::Save => {
                open_saves.write(OpenSaveLoad(SaveLoadMode::Save));
            }
            PauseChoice::Load => {
                open_saves.write(OpenSaveLoad(SaveLoadMode::Load));
            }
        }
    }
}

/// The options' actions of play (`base/ui/options.ron`): the HUD's edit mode opens on top; the way out for a stuck
/// player closes the menus and puts the body on free ground (`mw_player_bevy::unstuck`), or says why not now.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments, clippy::type_complexity)] // system parameters
fn host_actions(
    mut commands: Commands,
    mut events: MessageReader<OptionsEvent>,
    mut stack: ResMut<ScreenStackRes>,
    registry: Res<UiRegistryRes>,
    fights: mw_rpg_bevy::fight_gate::FightGate,
    bodies: Query<(Has<mw_player_bevy::unstuck::Dead>, Option<&sf_action_bevy::ActionCharacter>), With<mw_player_bevy::PlayerBody>>,
    mut free: MessageWriter<mw_player_bevy::unstuck::FreePlayer>,
    (mut toasts, localizer): (Option<ResMut<sf_ui_bevy::Toasts>>, Option<Res<UiLocalizer>>),
) {
    for event in events.read() {
        match &event.change {
            OptionsChange::Activate(key) if key == HUD_LAYOUT => open_hud_edit(&mut commands, &mut stack, &registry),
            OptionsChange::Activate(key) if key == STUCK => {
                let held = |(dead, character): (bool, Option<&sf_action_bevy::ActionCharacter>)| dead || character.is_some_and(mw_player_bevy::unstuck::held);
                if fights.fighting() || bodies.iter().any(held) {
                    if let (Some(toasts), Some(l)) = (toasts.as_mut(), localizer.as_ref()) {
                        toasts.push(l.0.format("stuck-not-now", None).into_owned());
                    }
                    continue;
                }
                stack.0.close(OPTIONS);
                stack.0.close(PAUSE);
                free.write(mw_player_bevy::unstuck::FreePlayer);
            }
            _ => {}
        }
    }
}

/// Opens the HUD's edit mode on top, unless it is open; the menu under it is back when it closes.
fn open_hud_edit(commands: &mut Commands, stack: &mut ScreenStackRes, registry: &UiRegistryRes) {
    const HUD_EDIT: &str = mw_player_bevy::hud::HUD_EDIT_SCREEN;
    if stack.0.is_open(HUD_EDIT) {
        return;
    }
    commands.spawn((UiScreenRoot(HUD_EDIT.into()), HudEditScreen::default()));
    if let Err(e) = stack.0.push(&registry.0, HUD_EDIT) {
        warn!("HUD layout: {e:?}");
    }
}

/// The death screen's Main menu: as the pause menu's (the saves crate hosts the other entries).
#[allow(clippy::needless_pass_by_value)] // system parameters
fn host_death_main_menu(
    mut choices: MessageReader<sf_ui_screens::DeathScreenEvent>,
    mut stack: ResMut<ScreenStackRes>,
    mut phase: Option<ResMut<NextState<AppPhase>>>,
) {
    for event in choices.read() {
        if event.choice == sf_ui_screens::DeathChoice::MainMenu {
            info!("death screen: main menu");
            stack.0.clear(Layer::Menu);
            if let Some(phase) = phase.as_mut() {
                phase.set(AppPhase::Frontend);
            } else {
                warn!("death screen: no app phases, no main menu to return to");
            }
        }
    }
}

/// Opens the options screen on top (its Back returns to the menu under it), unless it is open.
/// The pause menu and the main menu (`main_menu.rs`) both open it here; `phase` says which, for the rows' conditions.
pub(crate) fn open_options(
    commands: &mut Commands,
    stack: &mut ScreenStackRes,
    registry: &UiRegistryRes,
    store: Option<&UiSettingsStore>,
    localizer: Option<&UiLocalizer>,
    phase: &str,
) {
    if stack.0.is_open(OPTIONS) {
        return;
    }
    let mut model = OptionsModel::from_settings(&registry.0, store.map(|s| &s.0), localizer.map(|l| &l.0));
    model.set_condition_context(Some(phase), None);
    commands.spawn((UiScreenRoot(OPTIONS.into()), OptionsScreen::new(model)));
    if let Err(e) = stack.0.push(&registry.0, OPTIONS) {
        warn!("options: {e:?}");
    }
}

/// The settings store of every `ui.setting` in `registry`, with the values `profile` saved.
pub(crate) fn settings_store(registry: &UiRegistry, profile: Option<&sf_mods::Profile>) -> UiSettingsStore {
    let mut store = SettingsStore::new(registry);
    for issue in profile.map(|p| store.load_from(p)).unwrap_or_default() {
        warn!("settings: {issue:?}");
    }
    crate::prepare_again::not_offered(&mut store);
    UiSettingsStore(store)
}

/// Settings with a live consumer of the store (the audio mixer reads the volume page, `mw_rpg_bevy` `player_options.rs` the
/// game's own interface rows, `sf_ui_bevy` `display.rs` the Display page).
fn applies_live(key: &str) -> bool {
    key.starts_with("sf.audio_") || key.starts_with("ui.") || key.starts_with("camera.") || sf_ui::display::is_display_key(key)
}

/// Option changes go to the store (saved into the profile when the menus close, consumers
/// apply them); a Graphics page pick also requests its preset level (`graphics_page::pick`, live).
/// An Advanced page pick sets its feature switch at `User` (`advanced_page::pick`, live).
/// Reset page resets its keys in the store (a graphics row also requests its default level, an
/// Advanced row clears its `User` value).
/// Key bindings opens the keybinds screen on top. Back has closed the screen.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn host_options(
    mut commands: Commands,
    mut events: MessageReader<OptionsEvent>,
    mut store: Option<ResMut<UiSettingsStore>>,
    mut stack: ResMut<ScreenStackRes>,
    registry: Res<UiRegistryRes>,
    mut tunables: Option<ResMut<Tunables>>,
    (presets, switches): (Option<Res<Presets>>, Option<Res<FeatureSwitches>>),
) {
    let advanced = |key: &str, tunables: Option<&Tunables>| {
        switches.as_deref().zip(tunables).is_some_and(|(s, t)| crate::advanced_page::is_player_switch(s, t, key))
    };
    for event in events.read() {
        match &event.change {
            // Each action has a reader of its own (`prepare_again.rs`).
            OptionsChange::Back | OptionsChange::Activate(_) => {}
            OptionsChange::Set(key, value) => {
                let Some(store) = store.as_mut() else {
                    warn!("options: no settings store, {key} not kept");
                    continue;
                };
                if let SettingValue::Text(level) = value
                    && crate::graphics_page::is_row(key)
                {
                    let live = presets.as_deref().map(|p| &p.0).zip(tunables.as_deref_mut());
                    if let Err(e) = crate::graphics_page::pick(&mut store.0, live, key, level) {
                        warn!("options: {key}: {e}");
                    }
                    continue;
                }
                if let SettingValue::Text(option) = value
                    && advanced(key, tunables.as_deref())
                {
                    let live = switches.as_deref().map(|s| &**s).zip(tunables.as_deref_mut());
                    if let Err(e) = crate::advanced_page::pick(&mut store.0, live, key, option) {
                        warn!("options: {key}: {e}");
                    }
                    continue;
                }
                match store.0.set(key, value.clone()) {
                    Ok(value) if applies_live(key) => info!("options: {key} = {value:?}"),
                    Ok(value) => info!("options: {key} = {value:?} (stored; nothing applies it live yet)"),
                    Err(e) => warn!("options: {key}: {e:?}"),
                }
            }
            OptionsChange::Reset(keys) => {
                let Some(store) = store.as_mut() else {
                    warn!("options: no settings store, reset not kept");
                    continue;
                };
                for key in keys {
                    if !store.0.reset(key) {
                        warn!("options: reset of unknown setting {key}");
                        continue;
                    }
                    // A graphics row's default is a level: request it as a pick does.
                    if let Some(SettingValue::Text(level)) = store.0.get(key).cloned()
                        && crate::graphics_page::is_row(key)
                    {
                        let live = presets.as_deref().map(|p| &p.0).zip(tunables.as_deref_mut());
                        if let Err(e) = crate::graphics_page::pick(&mut store.0, live, key, &level) {
                            warn!("options: {key}: {e}");
                        }
                    }
                    // An Advanced row's default is `custom`: the preset decides again.
                    if advanced(key, tunables.as_deref()) {
                        let live = switches.as_deref().map(|s| &**s).zip(tunables.as_deref_mut());
                        if let Err(e) = crate::advanced_page::pick(&mut store.0, live, key, sf_ui::CUSTOM_LEVEL) {
                            warn!("options: {key}: {e}");
                        }
                    }
                }
                info!("options: reset {}", keys.join(", "));
            }
            OptionsChange::OpenKeybinds => mw_controls_bevy::open_keybinds(&mut commands, &mut stack, &registry),
        }
    }
}

/// The virtual clock pauses while a pausing screen is open, and while the loading screen covers the world (BG-298: voices,
/// scripts and walkers ran unseen behind it; streaming, the reveal gate and the fade run on real time). Only on the edges, so
/// a pause set elsewhere isn't overridden every frame.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn pause_time(
    stack: Res<ScreenStackRes>,
    loading: Query<(), With<sf_ui_screens::LoadingScreen>>,
    mut time: ResMut<Time<Virtual>>,
    mut was: Local<bool>,
) {
    let pauses = stack.0.pauses_game() || !loading.is_empty();
    if pauses == *was {
        return;
    }
    *was = pauses;
    if pauses {
        time.pause();
    } else {
        time.unpause();
    }
}

#[cfg(test)]
pub(crate) mod tests {
    //! Headless: UI layout and text without a window (a camera with a fixed target), Esc and
    //! the arrows through `ButtonInput`, as `sf_ui_screens`'s screen tests drive them.
    use bevy::camera::{ComputedCameraValues, RenderTargetInfo, Viewport};
    use bevy::input::InputPlugin;
    use bevy::picking::{InteractionPlugin, PickingPlugin};
    use bevy::text::TextPlugin;
    use bevy::ui::UiPlugin;
    use bevy_enhanced_input::prelude::EnhancedInputPlugin;
    use sf_ui_bevy::{SfUiPlugin, UiTextPlugin};
    use sf_ui_screens::{SaveLoadChoice, SaveLoadEvent, SaveLoadModel, SaveLoadScreen, SfScreensPlugin};

    use super::*;

    /// The builtin mod's records.
    static RECORDS: std::sync::LazyLock<RecordDb> = std::sync::LazyLock::new(mw_mods::base_record_db);

    fn app() -> App {
        app_with(|_| {})
    }

    /// The test app, `extra` added before it finishes.
    pub(crate) fn app_with(extra: impl FnOnce(&mut App)) -> App {
        app_with_first(|_| {}, extra)
    }

    /// [`app_with`], with `first` before every plugin (asset sources).
    pub(crate) fn app_with_first(first: impl FnOnce(&mut App), extra: impl FnOnce(&mut App)) -> App {
        let mut app = App::new();
        first(&mut app);
        app.add_plugins((
            MinimalPlugins,
            TransformPlugin,
            AssetPlugin::default(),
            ImagePlugin::default(),
            bevy::image::TextureAtlasPlugin,
            TextPlugin,
            UiPlugin,
            InputPlugin,
            PickingPlugin,
            InteractionPlugin,
            EnhancedInputPlugin,
            SfUiPlugin,
            UiTextPlugin,
            SfScreensPlugin,
        ))
        .insert_resource(PlayerMode { on: true, paused: false, body: None, last_ground: None })
        // A built registry, as `dialogue.rs` inserts (the framework's built-in settings).
        .insert_resource(UiRegistryRes(UiRegistry::build(&RecordDb::new()).0));
        add(&mut app, Some(&RECORDS));
        // The keybinds screen (Key bindings) and the builtin strings, as `player.rs` adds them.
        mw_controls_bevy::add(&mut app);
        extra(&mut app);
        let target = UVec2::new(1600, 1000);
        app.world_mut().spawn((
            Camera2d,
            Camera {
                computed: ComputedCameraValues {
                    target_info: Some(RenderTargetInfo { physical_size: target, scale_factor: 1.0 }),
                    ..default()
                },
                viewport: Some(Viewport { physical_size: target, ..default() }),
                ..default()
            },
        ));
        app.finish();
        frames(&mut app, 3);
        app
    }

    pub(crate) fn frames(app: &mut App, n: usize) {
        for _ in 0..n {
            app.update();
        }
    }

    pub(crate) fn tap(app: &mut App, key: KeyCode) {
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(key);
        app.update();
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().release(key);
        frames(app, 3);
    }

    /// In a menu that just opened (the first entry has the focus): down to `choice`, wherever the menu lists it, and Enter.
    pub(crate) fn pick_entry(app: &mut App, choice: PauseChoice) {
        let place = app.world_mut().query::<&PauseMenuScreen>().single(app.world()).expect("the open menu").model.choices().iter().position(|c| *c == choice);
        for _ in 0..place.unwrap_or_else(|| panic!("the menu has no {choice:?}")) {
            tap(app, KeyCode::ArrowDown);
        }
        tap(app, KeyCode::Enter);
    }

    pub(crate) fn open(app: &App, id: &str) -> bool {
        app.world().resource::<ScreenStackRes>().0.is_open(id)
    }

    pub(crate) fn paused(app: &App) -> bool {
        app.world().resource::<Time<Virtual>>().is_paused()
    }

    pub(crate) fn roots(app: &mut App, id: &str) -> usize {
        let mut q = app.world_mut().query::<&UiScreenRoot>();
        q.iter(app.world()).filter(|r| r.0.as_str() == id).count()
    }

    /// BG-298: no voice, script or walker runs behind the loading screen; the world starts when it goes.
    #[test]
    fn the_world_waits_behind_the_loading_screen() {
        let mut app = app();
        assert!(!paused(&app));
        let screen = app
            .world_mut()
            .spawn(sf_ui_screens::LoadingScreen::new(sf_ui_screens::LoadingModel { image: None, progress: None, hint: String::new() }))
            .id();
        frames(&mut app, 2);
        assert!(paused(&app), "the clock waits with the player");
        tap(&mut app, KeyCode::Escape);
        assert!(!open(&app, PAUSE), "no menu opens unseen behind it (BG-536)");
        app.world_mut().entity_mut(screen).despawn();
        frames(&mut app, 2);
        assert!(!paused(&app), "the world starts when it is seen");
    }

    #[test]
    fn esc_opens_the_pause_menu_and_resume_closes_it() {
        let mut app = app();
        assert!(open(&app, HUD) && !open(&app, PAUSE) && !paused(&app));

        tap(&mut app, KeyCode::Escape);
        assert!(open(&app, PAUSE), "Esc in player mode opens the pause menu");
        assert_eq!(roots(&mut app, PAUSE), 1);
        assert!(paused(&app), "the game pauses while it is open");
        let mut q = app.world_mut().query::<&PauseMenuScreen>();
        let screen = q.single(app.world()).unwrap();
        let dev = [
            PauseChoice::Resume,
            PauseChoice::Save,
            PauseChoice::Load,
            PauseChoice::Options,
            PauseChoice::Quit,
            PauseChoice::Character,
            PauseChoice::Magic,
            PauseChoice::Rest,
        ];
        assert_eq!(screen.model.choices(), dev, "no Main menu without a front end, no Journal: it has a key");
        assert!(dev.iter().all(|c| screen.model.is_enabled(*c)), "every entry, Save and Load too");

        // Esc again is the menu's Back: resume.
        tap(&mut app, KeyCode::Escape);
        assert!(!open(&app, PAUSE), "Back resumes");
        assert_eq!(roots(&mut app, PAUSE), 0);
        assert!(!paused(&app), "the game runs again");
        assert!(open(&app, HUD));
    }

    /// Rest / Wait is the pause menu's second entry (no key): the menu closes and the rest screen opens, there
    /// as anywhere: no bed, no sleep rule fed, so the screen is the one the bed opens.
    /// BG-340, the level-up end to end on the player's real sheet (the game's content): no entry before the tally is
    /// full; filled, the HUD shows the quiet mark and the pause menu lists Level up first among those aside; it opens the level-up
    /// screen; Strength, Endurance and Luck picked by keys and confirmed raise them by `OpenMW`'s multipliers (tally 5
    /// = x3, 10 = x5, Luck x1), health by a tenth of the new Endurance, the level by one; the tally resets and the
    /// entry and the mark go.
    #[test]
    #[allow(clippy::float_cmp, reason = "exact OpenMW numbers on whole stats")]
    fn the_pause_menu_level_up_entry_opens_the_screen_and_three_picks_apply() {
        use mw_rpg_bevy::level_up::{LEVEL_UP, LevelUpState};
        use sf_stats_bevy::sf_stats::{CauseKind, StatOp, StatOwner};
        let Some(content) = mw_testkit::game() else { return };
        let db = content.db.clone();
        let mut app = app_with(move |app| {
            app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(std::time::Duration::from_secs_f64(1.0 / 60.0)));
            mw_rpg_bevy::stats::add(app, Some(db));
            mw_rpg_bevy::rest::add(app);
            mw_rpg_bevy::level_up::add(app);
        });
        frames(&mut app, 3);
        let stats = app.world().resource::<mw_rpg_bevy::stats::MwStats>().clone();
        let i = stats.table.idx.clone();
        let base = |app: &mut App, stat| {
            let mut q = app.world_mut().query_filtered::<&sf_stats_bevy::Stats, With<mw_game_core::player::PlayerCharacter>>();
            q.single(app.world()).unwrap().sheet.view(&stats.table.table).base(stat)
        };
        let listed = |app: &mut App| {
            let mut q = app.world_mut().query::<&PauseMenuScreen>();
            q.single(app.world()).unwrap().model.choices()
        };
        tap(&mut app, KeyCode::Escape);
        assert!(!listed(&mut app).contains(&PauseChoice::LevelUp), "no entry before the tally is full");
        tap(&mut app, KeyCode::Escape);
        assert!(!open(&app, PAUSE));

        let (str_, end, luck) = (i.attributes[mw_stats::attr::STRENGTH], i.attributes[mw_stats::attr::ENDURANCE], i.attributes[mw_stats::attr::LUCK]);
        let fill = vec![
            StatOp::CounterSet { stat: i.level_progress, value: stats.gmst.level_up_total },
            StatOp::CounterSet { stat: i.levelup_attr[mw_stats::attr::STRENGTH], value: 5.0 },
            StatOp::CounterSet { stat: i.levelup_attr[mw_stats::attr::ENDURANCE], value: 10.0 },
        ];
        app.world_mut().write_message(sf_stats_bevy::StatCommand::new(StatOwner::Player(mw_game_core::player::HOST_KEY), CauseKind::Debug, fill));
        frames(&mut app, 3);
        assert!(app.world().resource::<LevelUpState>().menu_entry);
        assert!(app.world().resource::<sf_ui_screens::HudMarks>().0.contains_key(LEVEL_UP), "the quiet mark");
        let before = [str_, end, luck, i.health, i.level].map(|s| base(&mut app, s));

        tap(&mut app, KeyCode::Escape);
        assert!(listed(&mut app).contains(&PauseChoice::LevelUp));
        pick_entry(&mut app, PauseChoice::LevelUp);
        assert!(!open(&app, PAUSE), "the menu closes");
        assert!(open(&app, LEVEL_UP), "the level-up screen opens");
        assert_eq!(roots(&mut app, LEVEL_UP), 1);
        // Rows: the eight attributes in order (all below 100 at the start); focus on Strength.
        tap(&mut app, KeyCode::Enter);
        for _ in 0..5 {
            tap(&mut app, KeyCode::ArrowDown);
        }
        tap(&mut app, KeyCode::Enter);
        for _ in 0..2 {
            tap(&mut app, KeyCode::ArrowDown);
        }
        tap(&mut app, KeyCode::Enter);
        tap(&mut app, KeyCode::ArrowDown);
        tap(&mut app, KeyCode::Enter);
        assert!(!open(&app, LEVEL_UP), "Confirm closes the screen");
        frames(&mut app, 4);
        assert_eq!(base(&mut app, str_), before[0] + 3.0);
        assert_eq!(base(&mut app, end), before[1] + 5.0);
        assert_eq!(base(&mut app, luck), before[2] + 1.0);
        assert_eq!(base(&mut app, i.health), before[3] + (before[1] + 5.0) * stats.gmst.level_up_health_end_mult);
        assert_eq!(base(&mut app, i.level), before[4] + 1.0);
        assert_eq!(base(&mut app, i.level_progress), 0.0);
        assert!(!app.world().resource::<LevelUpState>().ready);
        assert!(!app.world().resource::<sf_ui_screens::HudMarks>().0.contains_key(LEVEL_UP), "the mark goes");
    }

    /// Hundred frames of play with every menu closed start none of the menus' seven systems but the clock's.
    #[test]
    fn the_menus_systems_rest_in_play() {
        let mut app = app();
        let works = |app: &mut App| {
            let world = app.world_mut();
            (world.run_system_cached(menu_may_open).unwrap(), world.run_system_cached(menu_has_work).unwrap())
        };
        frames(&mut app, 5);
        let started = (0..100).filter(|_| { app.update(); works(&mut app) != (false, false) }).count();
        assert_eq!(started, 0);
        tap(&mut app, KeyCode::Escape);
        assert!(open(&app, PAUSE), "an action wakes the way in");
        pick_entry(&mut app, PauseChoice::Options);
        assert!(open(&app, OPTIONS), "a choice wakes the hosts");
        frames(&mut app, 10);
        assert!(works(&mut app).1, "the rows follow while the options are open");
    }

    /// The Esc after a console that closed long ago is a menu press, though the system slept in between.
    #[test]
    fn a_console_closed_long_ago_does_not_swallow_esc() {
        let mut app = app_with(|app| {
            app.insert_resource(ConsoleOpen(false));
        });
        for is_open in [true, false] {
            app.world_mut().resource_mut::<ConsoleOpen>().0 = is_open;
            frames(&mut app, 10);
        }
        tap(&mut app, KeyCode::Escape);
        assert!(open(&app, PAUSE));
    }

    /// U-P7: the pad's way in. The menu closes, the character window opens on made-up records and holds the clock; Back
    /// gives the world back.
    #[test]
    fn the_pause_menu_character_entry_opens_the_character_window() {
        use mw_rpg_bevy::character_sheet::CHARACTER;
        let mut app = app_with(|app| {
            mw_rpg_bevy::stats::add(app, Some(mw_rpg_bevy::effects::test_records::spell_db(&[])));
            mw_rpg_bevy::character_sheet::add(app);
        });
        tap(&mut app, KeyCode::Escape);
        pick_entry(&mut app, PauseChoice::Character);
        assert!(!open(&app, PAUSE) && open(&app, CHARACTER));
        assert_eq!(roots(&mut app, CHARACTER), 1);
        assert!(paused(&app));
        tap(&mut app, KeyCode::Escape);
        assert!(!open(&app, CHARACTER) && !paused(&app));
    }

    /// U-P6: the same way in for the magic window. The made-up player's one power is listed and marked as the readied one.
    #[test]
    fn the_pause_menu_magic_entry_opens_the_magic_window() {
        use mw_rpg_bevy::magic_window::MAGIC;
        let mut app = app_with(|app| {
            mw_rpg_bevy::stats::add(app, Some(mw_rpg_bevy::effects::test_records::magic_db([])));
            mw_rpg_bevy::magic_window::add(app);
        });
        tap(&mut app, KeyCode::Escape);
        pick_entry(&mut app, PauseChoice::Magic);
        assert!(!open(&app, PAUSE) && open(&app, MAGIC));
        assert_eq!(roots(&mut app, MAGIC), 1);
        assert!(paused(&app));
        let model = app.world_mut().query::<&sf_ui_screens::SheetScreen>().single(app.world()).unwrap().model.clone();
        let rows: Vec<_> = model.columns.iter().flatten().flat_map(|s| &s.rows).collect();
        assert_eq!(rows.iter().map(|r| (r.key.as_str(), r.chosen)).collect::<Vec<_>>(), [(mw_rpg_bevy::effects::test_records::RACE_POWER, true)]);
        tap(&mut app, KeyCode::Escape);
        assert!(!open(&app, MAGIC) && !paused(&app));
    }

    /// CHAIN-6: with only a pad, Start, d-pad down to Journal, A: the menu closes and the journal opens on a made-up
    /// content; East closes it and the world goes on.
    #[test]
    fn the_start_menu_opens_the_journal() {
        use bevy::input::gamepad::{Gamepad, GamepadButton};
        use mw_rpg_bevy::dialogue::{Rpg, journal_open};
        let mut app = app_with(|app| {
            app.insert_resource(UiRegistryRes(mw_boot_bevy::ui_screens::screens()));
            app.insert_resource(Rpg::new(std::sync::Arc::new(RecordDb::new())).expect("made-up content"));
            app.add_plugins(sf_ui_screens::JournalUiPlugin::<Rpg>::default());
            journal_open::add(app);
        });
        let pad = app.world_mut().spawn(Gamepad::default()).id();
        let press = |app: &mut App, button: GamepadButton| {
            let set = |app: &mut App, down: bool| {
                let mut pad = app.world_mut().get_mut::<Gamepad>(pad).unwrap();
                if down { pad.digital_mut().press(button) } else { pad.digital_mut().release(button) }
                pad.analog_mut().set(button, if down { 1.0 } else { 0.0 });
            };
            set(app, true);
            app.update();
            set(app, false);
            frames(app, 3);
        };
        press(&mut app, GamepadButton::Start);
        assert!(open(&app, PAUSE));
        let place = app.world_mut().query::<&PauseMenuScreen>().single(app.world()).unwrap().model.choices().iter().position(|c| *c == PauseChoice::Journal);
        for _ in 0..place.expect("the menu lists the journal") {
            press(&mut app, GamepadButton::DPadDown);
        }
        press(&mut app, GamepadButton::South);
        assert!(!open(&app, PAUSE) && open(&app, journal_open::JOURNAL));
        assert_eq!(roots(&mut app, journal_open::JOURNAL), 1);
        assert!(paused(&app), "the open journal holds the clock");
        press(&mut app, GamepadButton::East);
        assert!(!open(&app, journal_open::JOURNAL) && !paused(&app));
    }

    #[test]
    fn the_pause_menu_rest_entry_opens_the_rest_screen() {
        let mut app = app_with(mw_rpg_bevy::rest::add);
        tap(&mut app, KeyCode::Escape);
        assert!(open(&app, PAUSE));
        pick_entry(&mut app, PauseChoice::Rest);
        assert!(!open(&app, PAUSE), "the menu closes");
        assert_eq!(roots(&mut app, PAUSE), 0);
        assert!(open(&app, mw_rpg_bevy::rest::REST), "the rest screen opens");
        assert_eq!(roots(&mut app, mw_rpg_bevy::rest::REST), 1);
    }

    #[test]
    fn not_in_free_camera() {
        let mut app = app();
        app.world_mut().resource_mut::<PlayerMode>().on = false;
        tap(&mut app, KeyCode::Escape);
        assert!(!open(&app, PAUSE) && !paused(&app));
    }

    #[test]
    fn options_opens_on_top_and_quit_exits_after_yes() {
        let mut app = app();
        tap(&mut app, KeyCode::Escape);
        pick_entry(&mut app, PauseChoice::Options);
        assert!(open(&app, OPTIONS) && open(&app, PAUSE), "options on top of the menu");
        assert_eq!(roots(&mut app, OPTIONS), 1);
        assert!(paused(&app));
        // Esc: options Back, back to the menu, still paused.
        tap(&mut app, KeyCode::Escape);
        assert!(!open(&app, OPTIONS) && open(&app, PAUSE));
        assert_eq!(roots(&mut app, OPTIONS), 0);
        assert!(paused(&app));
        assert!(app.should_exit().is_none());

        // Options -> Quit; it asks (No focused); left to Yes; confirm.
        tap(&mut app, KeyCode::ArrowDown);
        tap(&mut app, KeyCode::Enter);
        assert!(app.should_exit().is_none(), "Quit asks first");
        tap(&mut app, KeyCode::ArrowLeft);
        tap(&mut app, KeyCode::Enter);
        assert_eq!(app.should_exit(), Some(AppExit::Success));
    }

    /// A release start's phases over a world `setup` builds and the real teardown.
    fn phases(app: &mut App) {
        if !app.world().contains_resource::<Assets<Mesh>>() {
            app.init_asset::<Mesh>();
        }
        if !app.world().contains_resource::<Assets<StandardMaterial>>() {
            app.init_asset::<StandardMaterial>();
        }
        // The world resources `WorldStreamingPlugin` adds and the player's (as `teardown.rs`'s test).
        app.insert_resource(sf_world_bevy::Streaming::new(sf_world_bevy::StreamingConfig::default()))
            .init_resource::<sf_world_bevy::WorldspaceRegistry>()
            .init_resource::<sf_world_bevy::WorldOverlay>()
            .init_resource::<sf_world_bevy::FadeTransition>()
            .insert_resource(sf_world_bevy::ActiveWorldspace(None))
            .init_resource::<mw_player_bevy::PlayerStart>()
            .init_resource::<mw_player_bevy::RestoreBody>()
            .init_resource::<mw_player_bevy::ArrivalSpot>()
            .init_resource::<mw_player_bevy::Focus>();
        crate::phase::add(app, true);
        crate::exterior::test_world_setup(app);
        crate::main_menu::add(app, true);
        crate::teardown::add(app);
    }

    /// F2c: a release start in game; pause menu -> Main menu asks (No focused), Yes closes the
    /// menus, tears the world down and opens the main menu in the front end.
    #[test]
    fn main_menu_from_the_pause_menu_returns_to_the_front_end() {
        use mw_game_core::exterior::ExteriorCamera;
        use sf_app_bevy::bevy_state::prelude::State;

        let mut app = app_with(|app| {
            phases(app);
        });
        let phase = |app: &App| *app.world().resource::<State<AppPhase>>().get();
        let cameras = |app: &mut App| app.world_mut().query_filtered::<Entity, With<ExteriorCamera>>().iter(app.world()).count();
        let main_menu = crate::main_menu::MAIN_MENU;
        assert_eq!(phase(&app), AppPhase::Frontend);
        assert!(open(&app, main_menu));

        // New game (focused: Continue is disabled), then the world is in.
        tap(&mut app, KeyCode::Enter);
        assert_eq!(phase(&app), AppPhase::Loading);
        app.world_mut().resource_mut::<NextState<AppPhase>>().set(AppPhase::InGame);
        frames(&mut app, 3);
        assert_eq!(phase(&app), AppPhase::InGame);
        assert_eq!(cameras(&mut app), 1, "the world's camera");

        // Esc: the pause menu lists Main menu, before Quit.
        tap(&mut app, KeyCode::Escape);
        assert!(open(&app, PAUSE) && paused(&app));
        let screen = |app: &mut App| app.world_mut().query::<&PauseMenuScreen>().single(app.world()).expect("pause menu").clone();
        let mut every = PauseChoice::ALL.to_vec();
        every.extend([PauseChoice::Character, PauseChoice::Magic, PauseChoice::Rest]);
        assert_eq!(screen(&mut app).model.choices(), every);

        // Main menu asks, No focused; No stays in game.
        pick_entry(&mut app, PauseChoice::MainMenu);
        assert_eq!(screen(&mut app).asking(), Some(PauseChoice::MainMenu));
        tap(&mut app, KeyCode::Enter);
        assert_eq!(screen(&mut app).asking(), None);
        assert_eq!(screen(&mut app).focus(), sf_ui_screens::PauseMenuFocus::Entry(PauseChoice::MainMenu));
        assert_eq!(phase(&app), AppPhase::InGame);
        assert!(open(&app, PAUSE));

        // Again, left to Yes, confirm: the front end, no world, the main menu over it.
        tap(&mut app, KeyCode::Enter);
        tap(&mut app, KeyCode::ArrowLeft);
        tap(&mut app, KeyCode::Enter);
        assert_eq!(phase(&app), AppPhase::Frontend);
        assert_eq!(cameras(&mut app), 0, "the world is torn down");
        assert!(!open(&app, PAUSE));
        assert_eq!(roots(&mut app, PAUSE), 0);
        assert!(open(&app, main_menu));
        assert_eq!(roots(&mut app, main_menu), 1);
        assert!(app.should_exit().is_none());
    }

    /// The game's own option rows are there, as in the game.
    fn app_with_rows() -> App {
        let mut app = app_with(|app| {
            app.add_plugins((sf_tunables_bevy::TunablesPlugin, mw_rpg_bevy::player_options::PlayerOptionsPlugin));
        });
        app.cleanup();
        app.update();
        app
    }

    /// The open options screen's focus is put on `key`'s row by keys alone, and confirmed.
    pub(crate) fn activate_row(app: &mut App, key: &str) {
        activate_row_by(app, key, &|app, action| {
            tap(app, match action {
                "next page" => KeyCode::KeyE,
                "confirm" => KeyCode::Enter,
                _ => KeyCode::ArrowDown,
            });
        });
    }

    /// [`activate_row`] with `press` for "next page", "down" and "confirm".
    pub(crate) fn activate_row_by(app: &mut App, key: &str, press: &dyn Fn(&mut App, &str)) {
        use sf_ui_screens::OptionsFocus;
        let place = |app: &mut App| {
            let screen = app.world_mut().query::<&OptionsScreen>().single(app.world()).expect("the open options");
            let page = screen.model.pages.iter().position(|p| p.rows.iter().any(|r| r.key == key));
            let page = page.unwrap_or_else(|| panic!("no page lists {key}"));
            (screen.page(), page, screen.focus().clone())
        };
        while place(app).0 != place(app).1 {
            press(app, "next page");
        }
        for _ in 0..60 {
            if place(app).2 == OptionsFocus::Row(key.to_owned()) {
                return press(app, "confirm");
            }
            press(app, "down");
        }
        panic!("{key} is not reached by keys: {:?}", place(app));
    }

    /// BG-421: by keys alone from Esc through Options to "I am stuck", which closes the menus and asks for the body to be
    /// freed, once. Dead or seated, nothing moves and the options stay.
    #[test]
    fn a_stuck_player_reaches_the_way_out_and_a_dead_one_does_not() {
        use mw_player_bevy::unstuck::FreePlayer;
        use sf_action::{ActionState, CharacterId, CharacterParams, RuleKey, SeatState, TargetId};
        let mut app = app_with_rows();
        let asked = |app: &mut App| app.world_mut().resource_mut::<Messages<FreePlayer>>().drain().count();
        let ask = |app: &mut App| {
            tap(app, KeyCode::Escape);
            pick_entry(app, PauseChoice::Options);
            activate_row(app, STUCK);
        };
        ask(&mut app);
        assert!(!open(&app, OPTIONS) && !open(&app, PAUSE) && !paused(&app));
        assert_eq!(asked(&mut app), 1);

        let body = app.world_mut().spawn((mw_player_bevy::PlayerBody, sf_death_bevy::Dead)).id();
        ask(&mut app);
        assert!(open(&app, OPTIONS) && asked(&mut app) == 0, "dead");
        tap(&mut app, KeyCode::Escape);
        tap(&mut app, KeyCode::Escape);

        // Seated: one stands up first.
        let mut who = sf_action_bevy::ActionCharacter::new(CharacterId(1), ActionState::new(RuleKey::of("loco")), CharacterParams::default());
        let (target, pose) = (TargetId(1), default());
        who.state.seat = Some(SeatState { target, slot: 0, back: pose, yaw: 0.0, entered: true, stand: pose, blend_s: 0.0 });
        app.world_mut().entity_mut(body).remove::<sf_death_bevy::Dead>().insert(who.clone());
        ask(&mut app);
        assert!(open(&app, OPTIONS) && asked(&mut app) == 0, "seated");
        tap(&mut app, KeyCode::Escape);
        tap(&mut app, KeyCode::Escape);
        who.state.seat = None;
        app.world_mut().entity_mut(body).insert(who);
        ask(&mut app);
        assert_eq!(asked(&mut app), 1);
    }

    /// What has a key is not in the menu: the journal is listed for a pad, which has no button for it, and goes when the
    /// player binds one; a key for the character window takes that one off the keyboard's menu.
    #[test]
    fn a_window_with_a_key_or_a_button_leaves_the_menu() {
        let aside = |keymap: &UiKeymap, device| model(true, false, Some((keymap, device))).aside.iter().map(|e| e.choice).collect::<Vec<_>>();
        let mut app = app();
        let mut keymap = app.world_mut().resource_mut::<UiKeymap>();
        let all = [PauseChoice::Character, PauseChoice::Magic, PauseChoice::Journal, PauseChoice::Rest];
        assert_eq!(aside(&keymap, Device::Gamepad), all);
        let bind = |keymap: &mut UiKeymap, control: Control, device, input: &str| {
            keymap.0.set(&control.id(), device, &[input]).expect("a free input");
        };
        bind(&mut keymap, Control::Journal, Device::Gamepad, "pad:Select");
        assert_eq!(aside(&keymap, Device::Gamepad), [PauseChoice::Character, PauseChoice::Magic, PauseChoice::Rest]);
        bind(&mut keymap, Control::Character, Device::Kbm, "key:KeyK");
        assert_eq!(aside(&keymap, Device::Kbm), [PauseChoice::Magic, PauseChoice::Rest]);
    }

    /// Save on quit: Main menu tears the world down only after the exit save, Continue's save is that one; Quit
    /// writes one exit save, then exits; so does the window's close button. A dev run writes none.
    #[test]
    fn leaving_a_release_game_saves_first() {
        use sf_app_bevy::bevy_state::prelude::State;
        use sf_save_bevy::sf_save::SaveReason;
        use sf_save_bevy::{SaveConfig, SaveGate, SaveRequest, SaveSession, SaveStorage, SfSavePlugin};
        for (n, release) in [true, true, true, false].into_iter().enumerate() {
            let root = std::env::temp_dir().join(format!("bw-leave-{n}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            let config = SaveConfig { root: root.clone(), background: false, ..default() };
            let mut app = app_with(|app| {
                app.add_plugins((SfSavePlugin { config }, sf_app_bevy::AppPhasePlugin { after_boot: AppPhase::InGame }))
                    .insert_resource(sf_world_bevy::WorldOverlay::default())
                    .insert_resource(sf_sky_bevy::GameClock::default());
                mw_saves_bevy::register(app);
                crate::leave::add(app, release);
            });
            let phase = |app: &App| *app.world().resource::<State<AppPhase>>().get();
            app.world_mut().write_message(SaveRequest::slot(SaveReason::Manual));
            tap(&mut app, KeyCode::Escape);
            assert_eq!(app.world().resource::<sf_ui_screens::ScreenLabels>().confirm_quit.contains("saved first"), release);
            let manual = app.world().resource::<SaveSession>().last_path.clone().expect("saved");
            if !release {
                // A test level never saves by itself, so it never becomes Continue's save.
                app.world_mut().write_message(sf_save_bevy::AutosaveTrigger::Travel);
                app.world_mut().write_message(SaveRequest::slot(SaveReason::Auto));
                frames(&mut app, 3);
                assert_eq!(app.world().resource::<SaveSession>().last_path.as_ref(), Some(&manual));
            }
            app.world_mut().resource_mut::<SaveGate>().block("held");
            let screen = app.world_mut().query_filtered::<Entity, With<PauseMenuScreen>>().single(app.world()).unwrap();
            match n {
                2 => drop(app.world_mut().write_message(bevy::window::WindowCloseRequested { window: screen })),
                _ => drop(app.world_mut().write_message(PauseMenuEvent { screen, choice: if n == 0 { PauseChoice::MainMenu } else { PauseChoice::Quit } })),
            }
            frames(&mut app, 3);
            assert_eq!(app.should_exit().is_some(), !release, "a release run waits for its save");
            assert_eq!(phase(&app), AppPhase::InGame);
            app.world_mut().resource_mut::<SaveGate>().unblock("held");
            frames(&mut app, 3);
            let last = app.world().resource::<SaveSession>().last_path.clone().expect("saved");
            assert_eq!(last != manual, release);
            assert_eq!(last.to_string_lossy().ends_with("-exit.sfsave"), release);
            let (storage, config) = (app.world().resource::<SaveStorage>(), app.world().resource::<SaveConfig>());
            assert_eq!(newest_file(storage, config), Some(last), "Continue's save");
            assert_eq!(app.world().resource::<SaveSession>().sequence, 1 + u64::from(release), "one save");
            assert_eq!(phase(&app) == AppPhase::Frontend, n == 0);
            assert_eq!(app.should_exit().is_some(), n != 0);
            let _ = std::fs::remove_dir_all(&root);
        }
    }

    /// To the main menu while a door fade holds the gate. Switch off: the autosave queued behind it is not written over the
    /// emptied world, so Continue keeps the player's own save. Switch on: the promised save runs out of time, and it says so.
    #[test]
    fn the_main_menu_during_a_door_fade_writes_no_empty_world() {
        use sf_app_bevy::bevy_state::prelude::State;
        use sf_save_bevy::sf_save::SaveReason;
        use sf_save_bevy::{AutosaveTrigger, LeaveRequest, LeaveTo, SaveConfig, SaveGate, SaveOnExit, SaveRequest, SaveSession, SaveStorage, SfSavePlugin};
        use sf_ui_bevy::Toasts;

        for on in [false, true] {
            let root = std::env::temp_dir().join(format!("bw-leave-fade-{on}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            let config = SaveConfig { root: root.clone(), background: false, ..default() };
            let mut app = app_with(|app| {
                app.add_plugins(SfSavePlugin { config }).insert_resource(sf_sky_bevy::GameClock::default()).init_resource::<Toasts>();
                phases(app);
                mw_saves_bevy::register(app);
                crate::leave::add(app, true);
                // The fade goes with the world, as `mw_saves_bevy`'s gate sees it.
                app.add_systems(Update, |phase: Res<State<AppPhase>>, mut gate: ResMut<SaveGate>| {
                    if *phase.get() == AppPhase::Frontend {
                        gate.unblock("a door fade");
                    }
                });
            });
            for phase in [AppPhase::Loading, AppPhase::InGame] {
                app.world_mut().resource_mut::<NextState<AppPhase>>().set(phase);
                frames(&mut app, 2);
            }
            app.world_mut().write_message(SaveRequest::slot(SaveReason::Manual));
            frames(&mut app, 1);
            let manual = app.world().resource::<SaveSession>().last_path.clone().expect("saved");
            *app.world_mut().resource_mut::<SaveOnExit>() = SaveOnExit { on, max_wait: std::time::Duration::ZERO };
            app.world_mut().resource_mut::<SaveGate>().block("a door fade");
            app.world_mut().write_message(AutosaveTrigger::Travel);
            frames(&mut app, 2);
            app.world_mut().write_message(LeaveRequest(LeaveTo::FrontEnd));
            frames(&mut app, 6);
            assert_eq!(*app.world().resource::<State<AppPhase>>().get(), AppPhase::Frontend);
            assert!(!app.world().resource::<SaveGate>().is_blocked());
            assert_eq!(std::fs::read_dir(manual.parent().unwrap()).unwrap().count(), 1, "no new file");
            let (storage, config) = (app.world().resource::<SaveStorage>(), app.world().resource::<SaveConfig>());
            assert_eq!(newest_file(storage, config), Some(manual), "Continue's save");
            let told = app.world().resource::<UiLocalizer>().0.format("leave-went-unsaved", None).into_owned();
            assert_eq!(format!("{:?}", app.world().resource::<Toasts>().queue()).contains(&told), on);
            let _ = std::fs::remove_dir_all(&root);
        }
    }

    /// A record file saved while a dev build runs: the options screen opened next has its order.
    #[test]
    fn a_saved_record_file_moves_an_option_page() {
        let mut app = app();
        let mut db = mw_mods::base_record_db();
        let user = db.add_source("someones_mod", &[]);
        let patch = r#"[patch(kind: "ui.option_page", id: "audio", set: { "order": 1 })]"#;
        let outcome = sf_records::apply_record_file(&mut db, user, patch, sf_records::RecordFormat::Ron).expect("parses");
        assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
        app.insert_resource(LiveRecords(std::sync::Arc::new(db)));
        frames(&mut app, 1);
        tap(&mut app, KeyCode::Escape);
        pick_entry(&mut app, PauseChoice::Options);
        let options = app.world_mut().query::<&OptionsScreen>().single(app.world()).expect("options screen");
        let ids: Vec<&str> = options.model.pages.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, ["audio", "graphics", "interface"]);
    }

    /// A screen is a record: a mod's patch, saved while a dev build runs, decides whether the world waits (BG-401).
    #[test]
    fn a_saved_record_file_lets_the_world_run_behind_the_pause_menu() {
        let mut app = app();
        let mut db = mw_mods::base_record_db();
        let user = db.add_source("someones_mod", &[]);
        let patch = r#"[patch(kind: "ui.screen", id: "pause", set: { "pause": Never })]"#;
        let outcome = sf_records::apply_record_file(&mut db, user, patch, sf_records::RecordFormat::Ron).expect("parses");
        assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
        tap(&mut app, KeyCode::Escape);
        assert!(open(&app, PAUSE) && paused(&app), "as shipped");
        tap(&mut app, KeyCode::Escape);
        app.insert_resource(LiveRecords(std::sync::Arc::new(db)));
        frames(&mut app, 1);
        tap(&mut app, KeyCode::Escape);
        assert!(open(&app, PAUSE) && !paused(&app), "as the mod says");
    }

    fn master_volume(app: &App) -> Option<f64> {
        app.world().resource::<UiSettingsStore>().0.get_f64(&sf_ui::audio_volume_key("master"))
    }

    /// Options -> step the master volume: the store changes at once, the profile file gets it
    /// once the menus close, and a fresh store from that file has it (a restart). Key bindings
    /// opens the keybinds screen on top; its Back returns to the options.
    #[test]
    fn options_change_the_store_and_persist_in_the_profile() {
        let dir = std::env::temp_dir().join(format!("bw-options-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp profiles dir");
        let mut app = app();
        app.insert_resource(sf_ui_bevy::UiProfile {
            profile: sf_mods::Profile::new("test", []),
            dir: Some(dir.clone()),
            dirty: false,
            last_error: None,
        });
        assert_eq!(master_volume(&app), Some(1.0), "the default");

        tap(&mut app, KeyCode::Escape);
        pick_entry(&mut app, PauseChoice::Options);
        assert!(open(&app, OPTIONS));
        let mut q = app.world_mut().query::<(Entity, &OptionsScreen)>();
        let (screen, options) = q.single(app.world()).expect("options screen");
        let labels: Vec<&str> = options.model.pages.iter().map(|p| p.label.as_str()).collect();
        assert_eq!(labels, ["Graphics", "Audio", "Interface"], "in the records' order, labels from the builtin strings");
        let master = sf_ui::audio_volume_key("master");
        assert_eq!(options.model.row(&master).expect("master row").label, "Master Volume");

        // The next page's first row is the master volume: left steps it down.
        tap(&mut app, KeyCode::KeyE);
        tap(&mut app, KeyCode::ArrowLeft);
        let stepped = master_volume(&app).expect("master volume");
        assert!((stepped - (1.0 - sf_ui::AUDIO_VOLUME_STEP)).abs() < 1e-9, "store follows the slider: {stepped}");
        let file = sf_mods::Profile::path_in(&dir, "test");
        assert!(!file.exists(), "not written while the menus are open");

        // Key bindings on top of the options; its Back returns to them.
        app.world_mut().write_message(OptionsEvent { screen, change: OptionsChange::OpenKeybinds });
        frames(&mut app, 3);
        let keybinds = mw_controls_bevy::KEYBINDS_SCREEN;
        assert!(open(&app, keybinds) && open(&app, OPTIONS), "keybinds on top of the options");
        assert_eq!(roots(&mut app, keybinds), 1);
        tap(&mut app, KeyCode::Escape);
        assert!(!open(&app, keybinds) && open(&app, OPTIONS), "Back returns to the options");
        assert_eq!(roots(&mut app, keybinds), 0);

        // Leave the menus: the profile is saved, with only the changed value.
        tap(&mut app, KeyCode::Escape);
        tap(&mut app, KeyCode::Escape);
        assert!(!open(&app, OPTIONS) && !open(&app, PAUSE));
        let text = std::fs::read_to_string(&file).expect("profile written");
        assert!(text.contains("audio_master_volume") && !text.contains("audio_music_volume"), "{text}");

        // A restart: a fresh store from the saved file has the value.
        let saved = mw_controls_bevy::reload(&dir, "test");
        let store = settings_store(&app.world().resource::<UiRegistryRes>().0, Some(&saved));
        assert_eq!(store.0.get_f64(&master), Some(stepped));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Player death, "reach": the player's death (what the sparring kit's "Next hit on me is lethal" ends in, proved in
    /// `mw_player_bevy` `the_armed_lethal_blow_kills_the_player_and_is_not_refilled`) brings up the death screen over the
    /// game's real host; with a save it offers Load most recent save, which loads the newest one that is not damaged; no save: the entry is absent.
    #[test]
    fn a_dead_player_reaches_the_death_screen_and_loads_the_most_recent_save() {
        use bevy::ecs::message::Messages;
        use sf_combat::{Defense, Fighter, HurtShape, Offense, PoiseSpec, Pool, Tier, Vitals, WeaponShape};
        use sf_death_bevy::{DeathCycle, DeathPhase, DeathTiming, PlayerDeath, SfDeathPlugin};
        use sf_save_bevy::{LoadDone, SaveConfig, SaveRequest, SfSavePlugin};
        use sf_ui_screens::{DeathChoice, DeathScreen, DeathScreenEvent};

        let root = std::env::temp_dir().join(format!("bw-death-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let config = SaveConfig { root: root.clone(), background: false, ..default() };
        let mut app = app_with(|app| {
            app.add_plugins((SfSavePlugin { config }, SfDeathPlugin))
                .insert_resource(sf_world_bevy::WorldOverlay::default())
                .insert_resource(sf_sky_bevy::GameClock::default())
                .insert_resource(sf_world_bevy::ActiveWorldspace(Some(sf_world::WorldspaceId::new("Seyda Neen, Census and Excise Office"))));
            mw_saves_bevy::register(app);
            mw_saves_bevy::menu::add(app);
            app.add_plugins(sf_tunables_bevy::TunablesPlugin);
        });
        app.world_mut().write_message(sf_tunables_bevy::SetTunable::new("death.beat_s", "0", sf_tunables_bevy::SetBy::Console));
        app.world_mut().write_message(sf_tunables_bevy::SetTunable::new("death.fade_s", "0", sf_tunables_bevy::SetBy::Console));
        frames(&mut app, 2);
        assert_eq!(*app.world().resource::<DeathTiming>(), DeathTiming { beat_s: 0.0, fade_s: 0.0 }, "the tunables are the knob");
        app.world_mut().write_message(SaveRequest::slot(sf_save_bevy::sf_save::SaveReason::Manual));
        frames(&mut app, 3);
        let good = app.world().resource::<sf_save_bevy::SaveSession>().last_path.clone().expect("saved");
        // A newer one, damaged behind a header that still reads.
        app.world_mut().write_message(SaveRequest::quick());
        frames(&mut app, 3);
        let damaged = app.world().resource::<sf_save_bevy::SaveSession>().last_path.clone().expect("saved");
        let mut bytes = std::fs::read(&damaged).unwrap();
        *bytes.last_mut().unwrap() ^= 1;
        std::fs::write(&damaged, bytes).unwrap();
        let fighter = Fighter {
            id: sf_action::CharacterId(1),
            moveset: sf_action::MovesetKey::of("test"),
            vitals: Vitals { health: Pool { cur: 0.0, max: 100.0 }, stamina: Pool::full(100.0), poise: None },
            weapon: WeaponShape { a: Vec3::ZERO, b: Vec3::Z, radius: 0.05 },
            hurt: HurtShape::from_capsule(0.3, 1.8),
            offense: Offense { attack: 10.0 },
            defense: Defense { absorb: 0.0, guard_absorb: 0.0, guard_stability: 0.0 },
            hostile: false,
            min_tier: Tier::Small,
            poise: PoiseSpec::default(),
        };
        let body = app.world_mut().spawn((sf_combat_bevy::Combatant::new(fighter), DeathCycle)).id();
        assert!(!open(&app, "death"));
        app.world_mut().write_message(sf_combat_bevy::CombatantDied { who: body, killer: None });
        frames(&mut app, 4);
        assert_eq!(app.world().resource::<PlayerDeath>().phase(), DeathPhase::Screen);
        assert!(open(&app, "death"), "the screen is up");
        assert!(!paused(&app), "and does not pause the world");
        let mut q = app.world_mut().query::<(Entity, &DeathScreen)>();
        let (screen, model) = q.single(app.world()).map(|(e, s)| (e, s.model.clone())).expect("the death screen");
        assert_eq!(model.choices(), [DeathChoice::LoadRecent, DeathChoice::ChooseSave, DeathChoice::MainMenu], "{model:?}");
        assert!(model.recent.as_deref().is_some_and(|r| r.starts_with("seyda neen")), "{:?}", model.recent);
        app.world_mut().write_message(DeathScreenEvent { screen, choice: DeathChoice::LoadRecent });
        app.update();
        app.update();
        let loaded: Vec<_> = app.world_mut().resource_mut::<Messages<LoadDone>>().drain().collect();
        let report = loaded.iter().find_map(|d| d.0.as_ref().ok()).unwrap_or_else(|| panic!("the most recent save that loads: {loaded:?}"));
        assert_eq!((&report.path, &report.passed_over[0].path), (&good, &damaged));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The newest save of any world: Continue's first pick.
    fn newest_file(storage: &sf_save_bevy::SaveStorage, config: &sf_save_bevy::SaveConfig) -> Option<std::path::PathBuf> {
        use sf_save_bevy::sf_save::{list_worlds, newest_first};
        let fs = &*storage.0;
        newest_first(fs, list_worlds(fs, &config.root, config.mode).into_iter().map(|(_, d)| d)).into_iter().next().map(|e| e.path)
    }

    /// The open save/load screen.
    fn saveload(app: &mut App) -> (Entity, SaveLoadModel) {
        let mut q = app.world_mut().query::<(Entity, &SaveLoadScreen)>();
        let (e, screen) = q.single(app.world()).expect("save/load screen");
        (e, screen.model.clone())
    }

    fn choose(app: &mut App, choice: SaveLoadChoice) {
        let (screen, _) = saveload(app);
        app.world_mut().write_message(SaveLoadEvent { screen, choice });
    }

    /// Pause menu -> Save -> New: a manual save in the world's folder, listed; Back, Load lists it;
    /// Load -> that entry loads it and closes the menus; Delete removes the file and the row.
    #[test]
    fn save_new_load_and_delete_from_the_pause_menu() {
        use bevy::ecs::message::Messages;
        use mw_saves_bevy::SAVELOAD;
        use sf_save_bevy::{LoadDone, SaveConfig, SfSavePlugin};

        let root = std::env::temp_dir().join(format!("bw-saveload-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let config = SaveConfig { root: root.clone(), background: false, ..default() };
        // The game's calendar, as `exterior.rs` inserts it (the save menu's in-game date).
        let mut db = RecordDb::new();
        sf_calendar::register_kinds(&mut db).unwrap();
        let src = db.add_source("mw", &[]);
        let ron = &mw_base::GAME.text("records/calendar.ron");
        sf_records::apply_record_file(&mut db, src, ron, sf_records::RecordFormat::Ron).unwrap();
        let calendar = sf_calendar::CalendarView::new(&sf_calendar::main_calendar(&db)).unwrap();
        let mut app = app_with(|app| {
            app.add_plugins(SfSavePlugin { config })
                .insert_resource(calendar)
                .insert_resource(sf_world_bevy::WorldOverlay::default())
                .insert_resource(sf_sky_bevy::GameClock::default())
                .insert_resource(sf_world_bevy::ActiveWorldspace(Some(sf_world::WorldspaceId::new("Seyda Neen, Census and Excise Office"))));
            mw_saves_bevy::register(app);
            mw_saves_bevy::menu::add(app);
        });
        app.world_mut().resource_mut::<sf_sky_bevy::GameClock>().now = sf_sky_bevy::GameInstant(2 * 86_400_000 + 64_800_000); // day 2.75

        // Esc -> Save: the screen on top of the menu, nothing saved yet.
        tap(&mut app, KeyCode::Escape);
        pick_entry(&mut app, PauseChoice::Save);
        assert!(open(&app, SAVELOAD) && open(&app, PAUSE) && paused(&app));
        let (_, model) = saveload(&mut app);
        assert_eq!(model.mode, SaveLoadMode::Save);
        assert!(model.entries.is_empty());
        assert_eq!(model.new_name, "Day 3 - 18 Last Seed 6 p.m.", "OpenMW's default name");

        // New: one manual save, listed again with its place and in-game date.
        choose(&mut app, SaveLoadChoice::New(model.new_name.clone()));
        frames(&mut app, 3);
        let (_, model) = saveload(&mut app);
        assert_eq!(model.entries.len(), 1, "{:?}", model.entries);
        let entry = &model.entries[0];
        assert_eq!(entry.id, "000001-manual.sfsave");
        assert_eq!(entry.title, "seyda neen, census and excise office", "the place (the worldspace id without records)");
        assert!(entry.subtitle.starts_with("Day 3 - 18 Last Seed 6 p.m. · "), "{}", entry.subtitle);
        assert!(entry.reason_label.is_empty() && !entry.damaged);
        let world_id = app.world().resource::<sf_save_bevy::SaveSession>().world_id;
        let file = sf_save_bevy::sf_save::SlotDir::world(&root, sf_save_bevy::sf_save::SaveMode::Single, world_id).dir().join("000001-manual.sfsave");
        assert!(file.is_file(), "{}", file.display());

        // Back to the menu; Load lists the save.
        tap(&mut app, KeyCode::Escape);
        assert!(!open(&app, SAVELOAD) && open(&app, PAUSE));
        assert_eq!(roots(&mut app, SAVELOAD), 0);
        tap(&mut app, KeyCode::ArrowDown);
        tap(&mut app, KeyCode::Enter);
        let (_, model) = saveload(&mut app);
        assert_eq!(model.mode, SaveLoadMode::Load);
        assert_eq!(model.entries.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), ["000001-manual.sfsave"]);

        // Load it: done, the menus close and the game runs.
        choose(&mut app, SaveLoadChoice::Load("000001-manual.sfsave".into()));
        frames(&mut app, 2); // checked, then loaded
        let loaded: Vec<_> = app.world_mut().resource_mut::<Messages<LoadDone>>().drain().collect();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].0.as_ref().expect("loaded").path, file);
        frames(&mut app, 3);
        assert!(!open(&app, SAVELOAD) && !open(&app, PAUSE) && !paused(&app));
        assert_eq!(roots(&mut app, SAVELOAD), 0);

        // Esc -> Load -> Delete: the file is gone and the list is empty.
        tap(&mut app, KeyCode::Escape);
        pick_entry(&mut app, PauseChoice::Load);
        assert_eq!(saveload(&mut app).1.entries.len(), 1);
        choose(&mut app, SaveLoadChoice::Delete("000001-manual.sfsave".into()));
        frames(&mut app, 2);
        assert!(!file.exists());
        assert!(saveload(&mut app).1.entries.is_empty(), "listed again");
        let _ = std::fs::remove_dir_all(&root);
    }
}
