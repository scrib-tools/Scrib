//! The pause menu's host (ui.md "Stock screens"): when `sf_ui_screens`' pause menu opens, what it lists, and what every game's
//! entries do.
//!
//! - **Open**: the rebindable UI "open menu" action (`UiAction::OpenMenu`: Esc, gamepad Start). UI actions reach only the
//!   stack's input target, so the game's HUD-layer screen is that target in play ([`PauseMenu::hud`]): with a menu open, Esc is
//!   that menu's Back. Never behind a loading screen (BG-536), and only when the game's own condition says yes.
//! - **Entries**: the `ui.menu_entry` records of the menu [`PAUSE`], in their order; one more needs a line in a mod's file. What
//!   an entry can do is a [`PauseChoice`]; a record with another word is left out, with an error in the log. A game leaves one
//!   out or greys it as the menu opens: a system in [`PauseMenuSystems::Offer`] that changes the model of an
//!   `Added<PauseMenuScreen>`.
//! - **Choices**: Quit and Main menu (through the exit save, [`crate::leave`]), Options, HUD layout; the death screen's Main menu.
//!   Resume has closed the menu itself. The rest is the game's, from [`PauseMenuEvent`] in [`PauseMenuSystems::Answer`].

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use bevy_log::{error, info, warn};
use sf_save_bevy::{LeaveRequest, LeaveTo};
use sf_ui::{Layer, UiRegistry};
use sf_ui_bevy::{ScreenStackRes, UiAction, UiActionEvent, UiCommands, UiRegistryRes, UiScreenRoot, UiSystems};
use sf_ui_screens::open_options::open_options;
use sf_ui_screens::{
    DeathChoice, DeathScreenEvent, HudEditScreen, LoadingScreen, PauseChoice, PauseEntry, PauseMenuEvent, PauseMenuModel, PauseMenuScreen, ScreenSystems,
};

use crate::leave::{ToFrontEnd, WayOut};

/// The pause menu's screen record, and the `menu` of its entries.
pub const PAUSE: &str = "pause"; // content: code (the screen this module fills)

/// What the host has to know of the game's screens.
#[derive(Resource, Clone, Copy, Debug)]
pub struct PauseMenu {
    /// The play screen's record: the input target of play, which carries the open-menu action.
    pub hud: &'static str,
    /// It is opened again whenever it is not open; else the game opens and closes it.
    pub keep_hud: bool,
    /// The record of the HUD's edit mode, in a game that has one.
    pub hud_layout: Option<&'static str>,
}

/// Where a game's own systems go, in `Update`. They run only when there is something to do.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PauseMenuSystems {
    /// The menu opens.
    Open,
    /// The game changes what a just opened menu lists.
    Offer,
    /// Choices are carried out.
    Answer,
}

/// Hosts the pause menu; needs the engine's screens (`SfScreensPlugin`). `may_open`: the game's condition, asked with whether the
/// key was pressed; its answer decides. `wakes`: when to ask it without a key too (one that watches for changes must see them in
/// their own frame).
pub fn add<A, B>(app: &mut App, menu: PauseMenu, may_open: impl IntoSystem<In<bool>, bool, A> + 'static, wakes: impl SystemCondition<B>) {
    app.add_message::<LeaveRequest>().insert_resource(menu);
    app.configure_sets(
        Update,
        (
            (PauseMenuSystems::Open, PauseMenuSystems::Offer).chain().run_if(menu_may_open.or_else(wakes)).after(UiSystems::Dispatch).before(ScreenSystems::Spawn),
            PauseMenuSystems::Answer.run_if(answered).after(ScreenSystems::Input),
        ),
    )
    .add_systems(
        Update,
        (
            (keep_hud, pressed.pipe(may_open).pipe(open_pause_menu)).chain().in_set(PauseMenuSystems::Open),
            (host_pause_menu, host_death_main_menu).chain().in_set(PauseMenuSystems::Answer),
        ),
    );
}

/// [`keep_hud`] or [`open_pause_menu`] has something to do: the HUD is closed, or an action came.
pub fn menu_may_open(menu: Res<PauseMenu>, stack: Res<ScreenStackRes>, actions: Res<Messages<UiActionEvent>>) -> bool {
    !actions.is_empty() || menu.keep_hud && !stack.0.is_open(menu.hud)
}

/// The buffers, not a reader: a message stays in them until the systems behind this condition had a frame to read it.
fn answered(pause: Res<Messages<PauseMenuEvent>>, death: Res<Messages<DeathScreenEvent>>) -> bool {
    !pause.is_empty() || !death.is_empty()
}

/// Keeps the HUD screen open (a load clears only the Menu and Modal layers).
fn keep_hud(menu: Res<PauseMenu>, mut stack: ResMut<ScreenStackRes>, registry: Res<UiRegistryRes>) {
    if menu.keep_hud
        && !stack.0.is_open(menu.hud)
        && let Err(e) = stack.0.push(&registry.0, menu.hud)
    {
        warn!("pause menu: {e:?}");
    }
}

/// The open-menu action on the HUD, with no menu open and no loading screen over the world.
fn pressed(mut actions: MessageReader<UiActionEvent>, menu: Res<PauseMenu>, stack: Res<ScreenStackRes>, loading: Query<(), With<LoadingScreen>>) -> bool {
    let pressed = actions.read().any(|a| a.action == UiAction::OpenMenu && a.screen.as_str() == menu.hud);
    pressed && stack.0.top(Layer::Menu).is_none() && loading.is_empty()
}

fn open_pause_menu(In(yes): In<bool>, mut commands: Commands, mut stack: ResMut<ScreenStackRes>, registry: Res<UiRegistryRes>) {
    if !yes {
        return;
    }
    match stack.0.push(&registry.0, PAUSE) {
        Ok(_) => _ = commands.spawn((UiScreenRoot(PAUSE.into()), PauseMenuScreen::new(model(&registry.0)))),
        Err(e) => warn!("pause menu: {e:?}"),
    }
}

/// What the records list.
fn model(registry: &UiRegistry) -> PauseMenuModel {
    let entries = registry.menu_entries(PAUSE).iter().filter_map(|record| {
        let choice = PauseChoice::named(&record.def.entry);
        if choice.is_none() {
            error!("{} ({}): the pause menu knows no entry `{}`", record.id, record.owner, record.def.entry);
        }
        choice.map(PauseEntry::new)
    });
    PauseMenuModel { entries: entries.collect() }
}

/// The choices every game has.
fn host_pause_menu(mut commands: Commands, mut choices: MessageReader<PauseMenuEvent>, menu: Res<PauseMenu>, mut out: WayOut, mut front: ToFrontEnd) {
    for event in choices.read() {
        match event.choice {
            PauseChoice::Quit => {
                info!("pause menu: quit");
                out.quit();
            }
            PauseChoice::MainMenu => {
                info!("pause menu: main menu");
                if !out.ask(LeaveTo::FrontEnd) {
                    front.go();
                }
            }
            PauseChoice::Options => commands.run_system_cached_with(open_options, sf_ui::PHASE_IN_GAME),
            PauseChoice::HudLayout => {
                if let Some(id) = menu.hud_layout {
                    commands.run_system_cached_with(open_hud_edit, id);
                } else {
                    warn!("pause menu: this game has no HUD layout");
                }
            }
            _ => {}
        }
    }
}

/// Opens the HUD's edit mode on top, unless it is open; the menu under it is back when it closes.
fn open_hud_edit(In(id): In<&'static str>, mut commands: Commands, mut screens: UiCommands) {
    if screens.stack().is_open(id) {
        return;
    }
    match screens.push(id) {
        Ok(_) => _ = commands.spawn((UiScreenRoot(id.into()), HudEditScreen::default())),
        Err(e) => warn!("HUD layout: {e:?}"),
    }
}

/// The death screen's Main menu: there is no living game to save.
fn host_death_main_menu(mut choices: MessageReader<DeathScreenEvent>, mut front: ToFrontEnd) {
    for _ in choices.read().filter(|e| e.choice == DeathChoice::MainMenu) {
        info!("death screen: main menu");
        front.go();
    }
}
