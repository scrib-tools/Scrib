//! Which screens are open, and which of them have something to do. The systems of a closed screen do not start, nor do those of
//! an open one that nobody touches. A screen's systems are of three kinds, one condition each:
//! - [`New`] makes its nodes: when the screen came.
//! - [`Told`] takes the input: when the screen came, or a message a screen reads did.
//! - [`Moved`] draws: when the screen's own component changed, or what every screen shows (words, colours, keys, the focus, the
//!   stack), and once more in the frame after (nodes spawned through commands can only be filled then).
//!
//! One more screen: a row in `screens!` with its `*Parts`, and its systems go `.in_set(New::<Row>)`, `Told` or `Moved`. What else
//! they read (time, layout, held keys, another resource) is a cause of its own in the row, true for as long as it is live:
//! [`laid_out`] for a system that reads computed sizes, [`key_pressed`] for key glyphs. A system that borrows its screen mutably on
//! every run keeps itself awake: write only what differs.
//! A message an input system reads belongs in [`Arrived`], or a screen that opens reads the messages of the frame before it.

use bevy_app::{App, Update};
use bevy_ecs::message::Messages;
use bevy_ecs::prelude::*;
use bevy_ecs::query::QueryFilter;
use bevy_ecs::system::SystemParam;
use bevy_input::keyboard::KeyboardInput;
use bevy_input::mouse::MouseWheel;
use bevy_input_focus::{InputFocus, InputFocusVisible};
use bevy_ui::{ComputedNode, UiGlobalTransform};
use sf_ui_bevy::{FileDragAndDrop, GamepadFamily, InputMode, ScreenStackRes, UiActionEvent, UiKeymap, UiLocalizer, UiNavEvent, UiPart, UiRebindEvent, UiSettings};

use crate::{ScreenColors, ScreenLabels, ServiceLabels};

macro_rules! screens {
    ($($row:ident: $screen:ty [$($parts:ty),+] $(, new $new:expr)? $(, told $told:expr)? $(, moved $moved:expr)?;)+) => {
        /// Every system of one screen.
        #[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub(crate) enum Open {
            $($row,)+
        }

        /// What makes the nodes of one screen.
        #[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub(crate) enum New {
            $($row,)+
        }

        /// What takes the input of one screen.
        #[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub(crate) enum Told {
            $($row,)+
        }

        /// What draws one screen.
        #[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub(crate) enum Moved {
            $($row,)+
        }

        /// Asked once a frame for each set. A row's own causes are asked only while its screen is there.
        pub(crate) fn configure(app: &mut App) {
            $(
                app.configure_sets(Update, (New::$row, Told::$row, Moved::$row).in_set(Open::$row))
                    .configure_sets(Update, New::$row.run_if(any_match_filter::<Added<$screen>>$(.or_else($new))?))
                    .configure_sets(Update, Told::$row.run_if(told::<$screen>$(.or_else(any_with_component::<$screen>.and_then($told)))?))
                    .configure_sets(
                        Update,
                        Moved::$row.run_if(moved::<$screen, Or<(Changed<$screen>, $(Added<$parts>,)+)>>$(.or_else(any_with_component::<$screen>.and_then($moved)))?),
                    );
            )+
        }
    };
}

screens! {
    Dialogue: crate::DialogueScreen [crate::dialogue::DialogueParts], told crate::dialogue::digit_pressed, moved crate::dialogue::scrolls;
    // `layout_journal` asks for itself (`JournalUiPlugin`): its source is the game's.
    Journal: crate::JournalUi [crate::journal::JournalParts];
    Inventory: crate::InventoryScreen [crate::inventory::InventoryParts, crate::wear::WearParts],
        new crate::inventory::page_missing,
        told crate::inventory::input_live.or_else(crate::wear_drag::button_moved),
        moved laid_out::<crate::InventoryScreen>.or_else(key_pressed).or_else(resource_changed::<crate::InventoryGridStyle>);
    Container: crate::ContainerScreen [crate::container::ContainerParts],
        told crate::container::glides,
        moved laid_out::<crate::ContainerScreen>.or_else(key_pressed).or_else(resource_changed::<crate::InventoryGridStyle>).or_else(crate::container::screen_resized);
    Trade: crate::TradeScreen [crate::trade::TradeParts], told crate::trade::closes;
    ServiceList: crate::ServiceListScreen [crate::service_list::ServiceListParts], told crate::service_list::closes;
    Keybinds: crate::KeybindsScreen [crate::keybinds::KeybindsParts], moved resource_changed::<sf_ui_bevy::UiRebinder>;
    SaveLoad: crate::SaveLoadScreen [crate::saveload::SaveLoadParts];
    Pause: crate::PauseMenuScreen [crate::pause_menu::PauseMenuParts];
    Death: crate::DeathScreen [crate::death_screen::DeathScreenParts];
    Rest: crate::RestScreen [crate::rest_screen::RestScreenParts];
    LevelUp: crate::LevelUpScreen [crate::level_up_screen::LevelUpScreenParts];
    Sheet: crate::SheetScreen [crate::sheet_screen::SheetScreenParts];
    List: crate::ListScreen [crate::list_screen::ListScreenParts];
    Map: crate::MapScreen [crate::map_screen::MapScreenParts],
        told crate::map_screen::pointer_moved.or_else(crate::map_screen::camera_found),
        moved laid_out::<crate::MapScreen>.or_else(key_pressed).or_else(crate::map_screen::tile_came);
    HudEdit: crate::HudEditScreen [crate::hud_edit::HudEditNodes], moved key_pressed.or_else(crate::hud_edit::hud_moved);
    Chargen: crate::ChargenScreen [crate::chargen_screen::ChargenScreenParts], told typed;
    ChargenWindows: crate::ChargenWindowsScreen [crate::chargen_windows::ChargenWindowsParts], told typed.or_else(crate::chargen_windows::asks);
    Craft: crate::CraftScreen [crate::craft_screen::CraftScreenParts], told typed;
    Compose: crate::ComposeScreen [crate::compose_screen::ComposeScreenParts], told typed;
    SweetSpot: crate::SweetSpotScreen [crate::sweet_spot_screen::SweetSpotParts], told crate::sweet_spot_screen::hands_move;
    Type: crate::TypeScreen [crate::type_screen::TypeScreenParts], told key_pressed;
    MainMenu: crate::MainMenuScreen [crate::main_menu::MainMenuParts];
    Options: crate::OptionsScreen [crate::options::OptionsParts], moved crate::options::store_moves;
    Loading: crate::LoadingScreen [crate::loading::LoadingParts], moved laid_out::<crate::LoadingScreen>.or_else(crate::loading::picture_or_sweep);
    Setup: crate::SetupScreen [crate::SetupScreenParts], moved resource_changed::<crate::SetupLabels>;
    Start: crate::StartPage [crate::StartPageParts], moved resource_changed::<crate::StartLabels>.or_else(resource_changed::<crate::SetupLabels>);
}

/// The messages the screens' input systems read. A closed screen's readers must see them too, or it would answer, once
/// opened, to the press that opened it.
#[derive(SystemParam)]
pub(crate) struct Arrived<'w, 's> {
    navs: Res<'w, Messages<UiNavEvent>>,
    actions: Res<'w, Messages<UiActionEvent>>,
    rebinds: Res<'w, Messages<UiRebindEvent>>,
    wheel: Res<'w, Messages<MouseWheel>>,
    drops: Res<'w, Messages<FileDragAndDrop>>,
    seen: Local<'s, [usize; 5]>,
}

/// How many messages were ever written.
fn written<M: Message>(messages: &Messages<M>) -> usize {
    messages.oldest_message_count() + messages.len()
}

impl Arrived<'_, '_> {
    fn any(&mut self) -> bool {
        let now = [written(&self.navs), written(&self.actions), written(&self.rebinds), written(&self.wheel), written(&self.drops)];
        std::mem::replace(&mut *self.seen, now) != now
    }
}

/// Run condition of [`Told`]: a message came (`S` may be closed: its readers have it to skip), or the screen did.
fn told<S: Component>(added: Query<(), Added<S>>, mut arrived: Arrived) -> bool {
    arrived.any() || !added.is_empty()
}

/// What every screen shows or follows.
#[derive(SystemParam)]
pub(crate) struct Shared<'w, 's> {
    stack: Res<'w, ScreenStackRes>,
    focus: Res<'w, InputFocus>,
    colors: Res<'w, ScreenColors>,
    labels: Res<'w, ScreenLabels>,
    service: Res<'w, ServiceLabels>,
    words: Option<Res<'w, UiLocalizer>>,
    settings: Option<Res<'w, UiSettings>>,
    keymap: Option<Res<'w, UiKeymap>>,
    mode: Option<Res<'w, InputMode>>,
    family: Option<Res<'w, GamepadFamily>>,
    version: Local<'s, u64>,
}

impl Shared<'_, '_> {
    fn moved(&mut self) -> bool {
        let version = self.stack.0.version();
        // The version is always taken: no `||` before it.
        (std::mem::replace(&mut *self.version, version) != version)
            || self.focus.is_changed()
            || self.colors.is_changed()
            || self.labels.is_changed()
            || self.service.is_changed()
            || self.words.as_ref().is_some_and(DetectChanges::is_changed)
            || self.settings.as_ref().is_some_and(DetectChanges::is_changed)
            || self.keymap.as_ref().is_some_and(DetectChanges::is_changed)
            || self.mode.as_ref().is_some_and(DetectChanges::is_changed)
            || self.family.as_ref().is_some_and(DetectChanges::is_changed)
    }
}

/// Run condition of [`Moved`]: the screen `S` is there and `F` (it changed, its parts came) or what all screens show moved, now
/// or in the frame before.
pub(crate) fn moved<S: Component, F: QueryFilter + 'static>(screens: Query<(), With<S>>, own: Query<(), F>, mut shared: Shared, mut before: Local<bool>) -> bool {
    if screens.is_empty() {
        *before = false;
        return false;
    }
    let now = shared.moved() || !own.is_empty();
    std::mem::replace(&mut *before, now) || now
}

/// The layout wrote a node.
type LaidOut = Or<(Changed<ComputedNode>, Changed<UiGlobalTransform>)>;

/// Run condition: a node of the screen `S` got its size or place, last frame (the layout runs in `PostUpdate`).
pub(crate) fn laid_out<S: Component>(
    nodes: Query<Entity, LaidOut>,
    parents: Query<&ChildOf>,
    screens: Query<(), With<S>>,
) -> bool {
    nodes.iter().any(|node| crate::screen_of(node, &parents, |e| screens.contains(e)).is_some())
}

/// Run condition: something was typed into a field.
pub(crate) fn typed(fields: Query<(), Changed<bevy_text::EditableText>>) -> bool {
    !fields.is_empty()
}

/// What the focused part is worth asking for: whether it is one of ours, and its size.
type FocusedPart = (Option<Ref<'static, UiPart>>, Option<Ref<'static, ComputedNode>>);

/// Run condition: the focus moved, shows differently, or its part got its size.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn focus_moved(focus: Res<InputFocus>, visible: Option<Res<InputFocusVisible>>, colors: Res<ScreenColors>, parts: Query<FocusedPart>) -> bool {
    focus.is_changed()
        || visible.is_some_and(|v| v.is_changed())
        || colors.is_changed()
        || focus
            .get()
            .and_then(|f| parts.get(f).ok())
            .is_some_and(|(part, node)| part.is_some_and(|p| p.is_changed()) || node.is_some_and(|n| n.is_changed()))
}

/// Run condition: a key was pressed; it may have told its name (`sf_ui_bevy::device`), which changes the glyphs without
/// marking the keymap.
pub(crate) fn key_pressed(mut keys: MessageReader<KeyboardInput>) -> bool {
    keys.read().count() > 0
}
