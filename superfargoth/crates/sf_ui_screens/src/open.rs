//! Which screens are open. The systems of a closed screen do not start, and with every screen closed one condition answers
//! for all of them.
//!
//! One more screen: a row in `screens!`, and its systems go `.in_set(Open::<Row>)`. What a screen reads per frame beside its
//! own component belongs in [`Arrived`], or a screen that opens reads the messages of the frame before it.

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_input::keyboard::KeyboardInput;
use bevy_input::mouse::MouseWheel;
use bevy_input_focus::InputFocus;
use sf_ui_bevy::{FileDragAndDrop, UiActionEvent, UiNavEvent, UiRebindEvent};

/// `Or` of a list of any length (Bevy's takes fifteen).
macro_rules! any_of {
    ($last:ty) => { With<$last> };
    ($first:ty, $($rest:ty),+) => { Or<(With<$first>, any_of!($($rest),+))> };
}

macro_rules! screens {
    ($($row:ident: $screen:ty,)+) => {
        /// The systems of one screen: they run while it is there.
        #[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub(crate) enum Open {
            $($row,)+
        }

        type AnyScreen = any_of!($($screen),+);

        /// Asked once a frame for each set, and only for [`AnyOpen`] while nothing is open.
        pub(crate) fn configure(app: &mut App) {
            app.configure_sets(Update, AnyOpen.run_if(open::<AnyScreen>));
            $(app.configure_sets(Update, Open::$row.run_if(open::<With<$screen>>).in_set(AnyOpen));)+
        }
    };
}

screens! {
    Dialogue: crate::DialogueScreen,
    Journal: crate::JournalUi,
    Inventory: crate::InventoryScreen,
    Container: crate::ContainerScreen,
    Trade: crate::TradeScreen,
    ServiceList: crate::ServiceListScreen,
    Keybinds: crate::KeybindsScreen,
    SaveLoad: crate::SaveLoadScreen,
    Pause: crate::PauseMenuScreen,
    Death: crate::DeathScreen,
    Rest: crate::RestScreen,
    LevelUp: crate::LevelUpScreen,
    Sheet: crate::SheetScreen,
    Map: crate::MapScreen,
    HudEdit: crate::HudEditScreen,
    Chargen: crate::ChargenScreen,
    Craft: crate::CraftScreen,
    Compose: crate::ComposeScreen,
    SweetSpot: crate::SweetSpotScreen,
    MainMenu: crate::MainMenuScreen,
    Options: crate::OptionsScreen,
    Loading: crate::LoadingScreen,
    Setup: crate::SetupScreen,
}

/// Every set of [`Open`].
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct AnyOpen;

/// The messages the screens' input systems read. A closed screen's readers must see them too, or it would answer, once
/// opened, to the press that opened it.
#[derive(SystemParam)]
pub(crate) struct Arrived<'w, 's> {
    navs: MessageReader<'w, 's, UiNavEvent>,
    actions: MessageReader<'w, 's, UiActionEvent>,
    rebinds: MessageReader<'w, 's, UiRebindEvent>,
    wheel: MessageReader<'w, 's, MouseWheel>,
    drops: MessageReader<'w, 's, FileDragAndDrop>,
}

impl Arrived<'_, '_> {
    fn any(&mut self) -> bool {
        // All of them are read: no `||`.
        let counts = [
            self.navs.read().count(),
            self.actions.read().count(),
            self.rebinds.read().count(),
            self.wheel.read().count(),
            self.drops.read().count(),
        ];
        counts.iter().any(|n| *n > 0)
    }
}

/// Run condition: a screen of `F` is there, or its readers have something to skip.
fn open<F: bevy_ecs::query::QueryFilter + 'static>(screens: Query<(), F>, mut arrived: Arrived) -> bool {
    let arrived = arrived.any();
    arrived || !screens.is_empty()
}

/// Run condition: something has the focus, or it just went.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn focus_in_use(focus: Res<InputFocus>) -> bool {
    focus.get().is_some() || focus.is_changed()
}

/// Run condition: a key was pressed; it may have told its name (`sf_ui_bevy::device`), which changes the glyphs without
/// marking the keymap.
pub(crate) fn key_pressed(mut keys: MessageReader<KeyboardInput>) -> bool {
    keys.read().count() > 0
}
