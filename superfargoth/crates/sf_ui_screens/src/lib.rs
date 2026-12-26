//! Stock game screens (ui.md "Screens", ROADMAP 2.2 U3-U5): the Bevy side of the Bevy-free
//! view-models, built from a small widget kit with CSS class names on every part.
//!
//! - [`widgets`]: parts (`Name` + [`sf_ui_bevy::UiPart`] + [`sf_ui_css::UiClass`]), buttons,
//!   panels, value bars, fallback colours ([`ScreenColors`]); fixed strings in
//!   [`ScreenLabels`].
//! - [`keyed`]: [`KeyedChildren`], keyed reconciliation of a view-model's rows into child
//!   entities: add, remove and reorder without rebuilding the rest.
//! - [`dialogue`]: the dialogue window over `sf_rpg_ui::DialogueView`: scrollback with
//!   clickable topic links (span picking, plus the gamepad link cursor), topic list, choices,
//!   goodbye. Requests go out as [`DialogueRequestEvent`]s for the host.
//! - [`journal`]: the journal over `sf_rpg_ui::JournalScreen`: the book (pages measured on
//!   Bevy's own text layout, drawn like `sf_ui_bevy`'s book reader), quest and topic indexes.
//! - [`inventory`]: the inventory over `sf_ui_inventory`: virtual icon grid, drag and drop,
//!   the split dialog and tooltips with compare-with-equipped. Intents go out as
//!   [`InventoryEvent`]s.
//! - [`container`]: the container (loot) window: the container's and the player's views side
//!   by side on the inventory's grid parts; move a stack (whole, or how many), take all.
//!   Intents go out as [`ContainerEvent`]s.
//! - [`trade`]: the trade (barter) screen over `sf_rpg_ui::TradeView`: provider and player
//!   panes as lists with a price column, the deal bar between them (staged lines, totals,
//!   purses, the balance with the haggle stepper, Accept, Cancel), count dialog, drag.
//!   Requests go out as [`ServiceScreenEvent`]s.
//! - [`service_list`]: the service list over `sf_rpg_ui::ServiceListView` (training,
//!   travel, spells, repair): priced rows, disabled rows with their reason, "are you sure?"
//!   for lasting purchases, a host-driven progress bar. Requests go out as
//!   [`ServiceScreenEvent`]s too; strings and label keys come from [`ServiceLabels`].
//! - [`keybinds`]: the keybinds screen over `sf_ui_bevy::UiKeymap`: capture flow, conflict
//!   question, glyphs for the last-used pad.
//! - [`saveload`]: the save/load screen over an app-filled [`SaveLoadModel`]: saves newest
//!   first, new save, overwrite and delete with a confirmation. Choices go out as
//!   [`SaveLoadEvent`]s.
//! - [`pause_menu`]: the pause (escape) menu over an app-filled [`PauseMenuModel`]: resume,
//!   save, load, options, quit (asks first). Choices go out as [`PauseMenuEvent`]s.
//! - [`death_screen`]: the death screen over an app-filled [`DeathScreenModel`]: a backdrop the
//!   app fades in, then load most recent save, choose a save, main menu; no Back, no timeout.
//!   Choices go out as [`DeathScreenEvent`]s.
//! - [`rest_screen`]: the rest and wait screen over an app-filled [`RestScreenModel`] (hours, Rest, Wait);
//!   choices go out as [`RestScreenEvent`]s.
//! - [`level_up_screen`]: the level-up screen over an app-filled [`LevelUpScreenModel`] (rows to pick, Confirm, what each does);
//!   the picks go out as a [`LevelUpScreenEvent`].
//! - [`map_screen`]: a full-screen map over `sf_map`'s view: baked tiles, the player's arrow, one target, names.
//! - [`sheet_screen`]: the window of rows (character, magic) over an app-filled [`SheetScreenModel`] (columns of sections of rows).
//! - [`list_screen`]: a list and what is chosen in it (magic, repairing) over an app-filled [`ListScreenModel`].
//! - [`chargen_screen`]: character creation, a tab per step over an app-filled [`ChargenScreenModel`].
//! - [`chargen_windows`]: the same as one window after another, over an app-filled [`ChargenWindowsModel`].
//! - [`sweet_spot_screen`]: the lockpicking face (pick, cylinder, notches) over an app-filled [`SweetSpotModel`]; the
//!   player's moves go out as [`SweetSpotEvent`]s.
//! - [`main_menu`]: the main (title) menu over an app-filled [`MainMenuModel`]: app-defined
//!   entries (id, label, enabled), title image and background slots, an optional quit entry
//!   that asks first. Choices go out as [`MainMenuEvent`]s; the screen never closes itself.
//! - [`options`]: the options screen over the registry's `ui.setting` records
//!   ([`OptionsModel::from_settings`]): pages as tabs, toggles, choices and sliders, a row
//!   that opens the keybinds. Changes go out as [`OptionsEvent`]s; the app applies them.
//! - [`open_options`]: opens the options and the keys over any menu.
//! - [`talk_host`]: the life of the dialogue window (open, answer, end) and the dialogue settings.
//! - [`hud`]: value bars, the compass slot, crosshair and the "press to use" prompt.
//!
//! A game spawns a screen as a `UiScreenRoot` entity carrying the screen's component (for
//! example `DialogueScreen::new(view)`) and pushes its id on the screen stack; the router
//! gives it input while it is on top, so gameplay sees none of the inputs it binds. Screens
//! whose view-model owns focus (dialogue, inventory, trade, service list, keybinds, save/load, pause, main menu, options) carry `UiOwnsFocus` and move
//! it themselves; the journal uses Bevy's directional navigation.
//!
//! Nothing here names a game: content packs bring names, icons, themes and the host logic.

mod carry;
pub mod chargen_screen;
pub mod chargen_figure;
pub mod chargen_rows;
pub mod chargen_windows;
pub mod compose_screen;
pub mod container;
pub mod craft_screen;
pub mod dialogue;
mod feel;
pub mod hud;
pub mod hud_edit;
mod hud_layouts;
mod hud_shown;
pub mod inventory;
pub mod journal;
pub mod keybinds;
pub mod keyed;
pub mod kit;
pub mod labels;
mod legend;
pub mod list_screen;
pub mod loading;
pub mod main_menu;
pub mod name_tags;
mod open;
pub mod open_options;
pub mod options;
pub mod pause_menu;
pub mod quest_line;
pub mod death_screen;
pub mod rest_screen;
pub mod level_up_screen;
pub mod reading;
pub mod replies;
pub mod saveload;
pub mod service_list;
pub mod map_screen;
pub mod scroll_mark;
mod setup_labels;
mod setup_run;
pub mod setup_screen;
mod start_labels;
mod start_mod_host;
mod start_mods;
pub mod start_page;
mod start_page_view;
mod start_run;
pub mod sheet_screen;
pub mod slide;
pub mod stealth_eye;
mod stock_words;
mod stick_scroll;
pub mod sweet_spot_screen;
pub mod talk_host;
pub mod talk_layout;
pub mod type_screen;
pub mod theme;
pub mod trade;
pub mod wear;
mod wear_drag;
pub mod widgets;

pub mod demo;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_hud_edit;
#[cfg(test)]
mod tests_hud_layout;
#[cfg(test)]
mod tests_services;
#[cfg(test)]
mod tests_quests;
#[cfg(test)]
mod tests_journal_book;
#[cfg(test)]
mod tests_replies;
#[cfg(test)]
mod tests_sizes;

use bevy_app::{App, Last, Plugin, PreUpdate, Update};
use bevy_ecs::prelude::*;
use bevy_ecs::schedule::{ScheduleConfigs, SystemCondition};
use bevy_ecs::system::ScheduleSystem;
use open::{Moved, New, Open, Told};
use sf_ui_bevy::{GamepadFamily, InputMode, InterfaceLimits, ScreenStackRes, UiKeymap, UiScreenRoot, UiSettings, UiSystems, UiTextSystems};
use sf_tunables_bevy::TunablesAppExt;

pub use carry::CarryView;
pub use chargen_screen::{
    ChargenBody, ChargenIntent, ChargenOptionView, ChargenPart, ChargenScreen, ChargenScreenEvent, ChargenScreenModel, ChargenScreenParts, ChargenTab,
};
pub use chargen_figure::ChargenTurnPace;
pub use chargen_rows::{ChargenRow, ChargenRowKind};
pub use chargen_windows::{
    ChargenFigure, ChargenLink, ChargenWindowPart, ChargenWindowsEvent, ChargenWindowsIntent, ChargenWindowsModel, ChargenWindowsPart, ChargenWindowsParts, ChargenWindowsScreen,
};
pub use compose_screen::{
    ComposeIntent, ComposeOption, ComposePart, ComposeQuestion, ComposeRow, ComposeScreen, ComposeScreenEvent, ComposeScreenModel, ComposeScreenParts,
    ComposeTotal, ComposeValue,
};
pub use container::{
    ContainerButton, ContainerEvent, ContainerIntent, ContainerPane, ContainerParts,
    ContainerScreen, ContainerSide,
};
pub use craft_screen::{CraftIntent, CraftItemView, CraftPageView, CraftPart, CraftScreen, CraftScreenEvent, CraftScreenModel, CraftScreenParts, CraftSlotView};
pub use dialogue::{DialogueRequestEvent, DialogueScreen};
pub use feel::ScreenBody;
pub use hud::{HudBar, HudMarks, HudReticle, HudScreen, HudSlot, HudView, PromptLabels, SecondaryPrompt, UsePrompt};
pub use hud_edit::{HudEditBox, HudEditNodes, HudEditPart, HudEditScreen, HudEditStop};
pub use inventory::{CountFor, InventoryEvent, InventoryGridStyle, InventoryIntent, InventoryLayout, InventoryOutcome, InventoryScreen, ItemPicture, PictureRank};
pub use journal::{JournalLayout, JournalSeenChanged, JournalSource, JournalUi, JournalUiPlugin, TrackAsked};
pub use keybinds::{KEYBINDS_PAGE, KeybindsFocus, KeybindsScreen};
pub use keyed::{KeyedChildren, KeyedSync};
pub use labels::ScreenLabels;
pub use legend::{Legend, LegendKey, LegendLabels, LegendShown};
pub use loading::{LoadingModel, LoadingParts, LoadingScreen, loading_z};
pub use main_menu::{
    MainMenuEntry, MainMenuEntryArt, MainMenuEvent, MainMenuFocus, MainMenuImages, MainMenuModel,
    MainMenuPart, MainMenuParts, MainMenuScreen,
};
pub use name_tags::{NameTag, NameTagNode, NameTagSettings, NameTagsPlugin};
pub use options::{
    OptionKind, OptionRow, OptionsChange, OptionsEvent, OptionsFocus, OptionsModel, OptionsPage,
    OptionsPart, OptionsParts, OptionsScreen,
};
pub use quest_line::{QuestLine, QuestLineParts, QuestLinePlugin, QuestLineSettings, QuestLineStyle, QuestLineView};
pub use replies::{ReplyPanelParts, ReplyPanelView};
pub use death_screen::{DeathChoice, DeathScreen, DeathScreenEvent, DeathScreenModel, DeathScreenPart, DeathScreenParts};
pub use level_up_screen::{LevelUpPart, LevelUpRow, LevelUpScreen, LevelUpScreenEvent, LevelUpScreenModel, LevelUpScreenParts};
pub use map_screen::{MapIntent, MapLabel, MapScreen, MapScreenEvent, MapScreenParts, MapTiles};
pub use setup_labels::SetupLabels;
pub use setup_run::{SetupDriver, SetupEvent, SetupPlugin, SetupRules};
pub use setup_screen::{
    SetupAct, SetupFolder, SetupFolderPage, SetupIntent, SetupPage, SetupPart, SetupScreen, SetupScreenEvent, SetupScreenModel, SetupScreenParts,
};
pub use list_screen::{DetailBlock, DetailLine, ListDetail, ListGroup, ListPart, ListPicture, ListRow, ListRowChosen, ListScreen, ListScreenModel, ListScreenParts};
pub use start_labels::StartLabels;
pub use start_mod_host::{InstalledMods, MODS_SETTLE_S, START_TUNABLES, StartModHost};
pub use start_mods::{StartMod, StartMods};
pub use start_page::{PartId, StartAct, StartIntent, StartPage, StartPageEvent, StartPageModel, StartRow, StartRun, StartView};
pub use start_page_view::StartPageParts;
pub use start_run::{StartDriver, StartEnd, StartRunPlugin};
pub use sheet_screen::{
    SheetField, SheetFieldPart, SheetPart, SheetRow, SheetRowChosen, SheetScreen, SheetScreenModel, SheetScreenParts, SheetSectionView, SheetTone, SheetTyped,
};
pub use rest_screen::{RestChoice, RestScreen, RestScreenEvent, RestScreenModel, RestScreenPart, RestScreenParts};
pub use pause_menu::{
    PauseChoice, PauseEntry, PauseMenuEvent, PauseMenuFocus, PauseMenuModel, PauseMenuParts,
    PauseMenuScreen,
};
pub use saveload::{
    SaveEntryView, SaveLoadChoice, SaveLoadEvent, SaveLoadFocus, SaveLoadMode, SaveLoadModel,
    SaveLoadRow, SaveLoadScreen,
};
pub use service_list::{ListTexts, ServiceListParts, ServiceListScreen, ServicePart};
pub use trade::{
    ServiceIntent, ServiceLabels, ServiceScreenEvent, TradeBarRoot, TradeButton, TradeLinePart,
    TradePaneRoot, TradeParts, TradeRowPart, TradeScreen,
};
pub use type_screen::{TypeKeys, TypeScreen};
pub use sweet_spot_screen::{SweetSpotEvent, SweetSpotFeel, SweetSpotModel, SweetSpotParts, SweetSpotScreen};
pub use theme::ThemePlugin;
pub use slide::{ViewHeader, ViewSlide, ViewTab};
pub use wear_drag::BodyAsk;
pub use wear::{STAGE_SHARE, WearParts, WearStage, WearSlotCell, WearState};
pub use stealth_eye::{EyeState, StealthEye, StealthEyeParts, StealthEyePlugin, StealthEyeSettings, StealthEyeView};
pub use widgets::{ScreenColors, StatBar};

/// Ordering of the screens' systems in `Update`, after the router's dispatch.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ScreenSystems {
    /// Build new screens' parts.
    Spawn,
    /// UI actions, directions and pointer intents → view-models and requests.
    Input,
    /// View-models → entity trees (keyed), focus.
    Sync,
}

/// The stock screens (not the journal, which needs the game's [`JournalSource`]: add
/// [`JournalUiPlugin`] for it). Needs `SfUiPlugin` and `UiTextPlugin`; the creation screen's text field needs Bevy's
/// `TextInputPlugin` (in `DefaultPlugins`; it needs windows).
pub struct SfScreensPlugin;

impl Plugin for SfScreensPlugin {
    #[allow(clippy::too_many_lines, reason = "one flat registration list: resources, observers, systems per screen")]
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<bevy_ui_widgets::ScrollAreaPlugin>() {
            app.add_plugins(bevy_ui_widgets::ScrollAreaPlugin);
        }
        // The options screen's sliders and checkboxes (`DefaultPlugins` has them already).
        if !app.is_plugin_added::<bevy_ui_widgets::SliderPlugin>() {
            app.add_plugins(bevy_ui_widgets::SliderPlugin);
        }
        if !app.is_plugin_added::<bevy_ui_widgets::CheckboxPlugin>() {
            app.add_plugins(bevy_ui_widgets::CheckboxPlugin);
        }
        hud_edit::add_tuning(app);
        app.init_resource::<UiSettings>().init_resource::<InterfaceLimits>();
        let _ = app.add_tunable(&sf_ui::TEXT_SIZE).bind_resource(|s: &mut UiSettings, v| s.text_scale = v);
        let _ = app.add_tunable(&sf_ui::INTERFACE_SIZE).bind_resource(|s: &mut UiSettings, v| s.interface_scale = v);
        let _ = app.add_tunable(&sf_ui::INTERFACE_MIN_WIDTH).bind_resource(|l: &mut InterfaceLimits, v| l.min_width = v);
        let _ = app.add_tunable(&sf_ui::INTERFACE_MIN_HEIGHT).bind_resource(|l: &mut InterfaceLimits, v| l.min_height = v);
        app.init_resource::<ScreenColors>()
            .init_resource::<ScreenLabels>()
            .init_resource::<LegendShown>()
            .init_resource::<LegendLabels>()
            .init_resource::<InventoryGridStyle>()
            .init_resource::<ServiceLabels>()
            .init_resource::<SetupLabels>()
            .init_resource::<StartLabels>()
            .init_resource::<sf_ui_bevy::HudLayout>()
            .init_resource::<talk_layout::TalkLayouts>()
            .register_tunables(&[&sf_rpg_ui::LAYOUT])
            .register_tunables(sf_ui::typing::TYPING_TUNABLES)
            .init_resource::<TypeKeys>()
            .init_resource::<sf_ui_bevy::UiPadTyping>()
            .add_message::<sf_ui_bevy::UiTypeText>()
            .add_observer(type_screen::on_type_key)
            .add_message::<DialogueRequestEvent>()
            .add_message::<InventoryEvent>()
            .add_message::<ContainerEvent>()
            .add_message::<SaveLoadEvent>()
            .add_message::<PauseMenuEvent>()
            .add_message::<DeathScreenEvent>()
            .add_message::<RestScreenEvent>()
            .add_message::<LevelUpScreenEvent>()
            .add_message::<MapScreenEvent>()
            .add_message::<ChargenScreenEvent>()
            .add_message::<ChargenWindowsEvent>()
            .add_message::<CraftScreenEvent>()
            .add_message::<ComposeScreenEvent>()
            .add_message::<SweetSpotEvent>()
            .add_message::<MainMenuEvent>()
            .add_message::<OptionsEvent>()
            .add_message::<ServiceScreenEvent>()
            .add_message::<SetupScreenEvent>()
            .add_message::<StartPageEvent>()
            .add_message::<sf_ui_bevy::FileDragAndDrop>()
            .add_message::<SheetRowChosen>()
            .add_message::<SheetTyped>()
            .add_message::<ListRowChosen>()
            .add_observer(class_bare_parts)
            .add_observer(dialogue::on_dialogue_button)
            .add_observer(dialogue::on_link_click)
            .add_observer(dialogue::on_dialogue_hover)
            .add_observer(dialogue::on_dialogue_unhover)
            .add_observer(keybinds::on_keybind_cell)
            .add_observer(saveload::on_saveload_part)
            .add_observer(pause_menu::on_pause_menu_part)
            .add_observer(death_screen::on_death_screen_part)
            .add_observer(rest_screen::on_rest_screen_part)
            .add_observer(rest_screen::on_rest_slider)
            .add_observer(level_up_screen::on_level_up_screen_part)
            .add_observer(level_up_screen::on_level_up_row_over)
            .add_observer(sheet_screen::on_sheet_part)
            .add_observer(sheet_screen::on_sheet_field)
            .add_observer(sheet_screen::on_sheet_press)
            .add_observer(sheet_screen::on_sheet_row_over)
            .add_observer(list_screen::on_list_part)
            .add_observer(list_screen::on_list_row_over)
            .add_observer(map_screen::on_map_drag)
            .add_observer(hud_edit::on_hud_edit_part)
            .add_observer(hud_edit::on_hud_edit_press)
            .add_observer(hud_edit::on_hud_edit_drag_start)
            .add_observer(hud_edit::on_hud_edit_drag)
            .add_observer(hud_edit::on_hud_edit_drag_end)
            .add_observer(hud_edit::on_hud_edit_scroll)
            .add_observer(hud_edit::on_hud_edit_gone)
            .add_observer(map_screen::on_map_right_press)
            .add_observer(chargen_screen::on_chargen_screen_part)
            .add_observer(chargen_rows::on_row_arrow)
            .add_observer(chargen_rows::on_row_slider)
            .add_observer(chargen_windows::on_chargen_windows_part)
            .add_observer(chargen_windows::on_chargen_windows_press)
            .add_observer(chargen_figure::on_chargen_slider)
            .add_observer(chargen_figure::on_chargen_wheel)
            .init_resource::<ChargenTurnPace>()
            .add_observer(craft_screen::on_craft_part)
            .add_observer(craft_screen::on_craft_press)
            .add_observer(craft_screen::on_craft_over)
            .add_observer(compose_screen::on_compose_part)
            .add_observer(compose_screen::on_compose_slider)
            .add_observer(compose_screen::on_compose_press)
            .add_observer(setup_screen::on_setup_part)
            .add_observer(setup_screen::on_setup_press)
            .add_observer(start_page_view::on_start_act)
            .add_observer(start_page_view::on_start_press)
            .add_observer(main_menu::on_main_menu_part)
            .add_observer(main_menu::on_main_menu_point)
            .add_observer(options::on_options_part)
            .add_observer(options::on_options_slider)
            .add_observer(options::on_options_checkbox)
            .add_observer(options::on_options_enter)
            .add_observer(options::on_options_leave)
            .add_observer(inventory::on_inventory_button)
            .add_observer(inventory::on_cell_over)
            .add_observer(inventory::on_cell_drag_start)
            .add_observer(inventory::on_cell_drag)
            .add_observer(inventory::on_cell_drag_end)
            .add_observer(inventory::on_cell_drop)
            .add_observer(inventory::on_inventory_removed)
            .add_observer(inventory::on_screen_closed)
            .add_observer(wear::on_slot_over)
            .add_observer(wear::on_slot_out)
            .add_observer(wear::on_slot_press)
            .add_observer(slide::on_view_tab)
            .add_observer(inventory::on_scrollbar_press)
            .add_observer(inventory::on_scrollbar_drag)
            .add_observer(inventory::on_scrollbar_drag_end)
            .add_observer(inventory::on_scrollbar_release)
            .add_observer(inventory::on_scrollbar_over)
            .add_observer(inventory::on_scrollbar_out)
            .add_observer(container::on_container_button)
            .add_observer(container::on_container_cell_over)
            .add_observer(container::on_container_drag_start)
            .add_observer(container::on_container_drag)
            .add_observer(container::on_container_drag_end)
            .add_observer(container::on_container_drop)
            .add_observer(container::on_container_removed)
            .add_observer(container::on_container_scrollbar_press)
            .add_observer(container::on_container_scrollbar_drag)
            .add_observer(wear::on_slot_right_press)
            .add_message::<BodyAsk>()
            .add_message::<bevy_picking::pointer::PointerInput>()
            .add_observer(wear_drag::on_wear_press)
            .add_observer(wear_drag::on_wear_drag)
            .add_observer(wear_drag::on_wear_drag_end)
            .add_observer(wear_drag::on_wear_screen_gone)
            .add_observer(trade::on_trade_activate)
            .add_observer(trade::on_trade_over)
            .add_observer(trade::on_trade_drag_start)
            .add_observer(trade::on_trade_drag)
            .add_observer(trade::on_trade_drop)
            .add_observer(trade::on_trade_drag_end)
            .add_observer(trade::on_trade_removed)
            .add_observer(service_list::on_service_part)
            .add_observer(service_list::on_service_row_over)
            .add_message::<sf_ui_bevy::motion::UiFeelEvent>()
            .add_systems(PreUpdate, stock_words::localize.run_if(resource_exists_and_changed::<sf_ui_bevy::UiLocalizer>))
            .configure_sets(Update, sf_ui_bevy::motion::UiMotionSystems.after(ScreenSystems::Sync))
            .configure_sets(
                Update,
                (
                    ScreenSystems::Spawn,
                    ScreenSystems::Input,
                    ScreenSystems::Sync,
                )
                    .chain()
                    .after(UiSystems::Dispatch)
                    .before(UiTextSystems::Input),
            )
            .add_systems(
                Update,
                (
                    dialogue::spawn_dialogue.in_set(New::Dialogue),
                    (hud::spawn_hud, replies::spawn_reply_panel).run_if(any_match_filter::<Added<HudScreen>>),
                    keybinds::spawn_keybinds.in_set(New::Keybinds),
                    inventory::spawn_inventory.in_set(New::Inventory),
                    container::spawn_container.in_set(New::Container),
                    trade::spawn_trade.in_set(New::Trade),
                    service_list::spawn_service_list.in_set(New::ServiceList),
                    saveload::spawn_saveload.in_set(New::SaveLoad),
                    pause_menu::spawn_pause_menu.in_set(New::Pause),
                    death_screen::spawn_death_screen.in_set(New::Death),
                    rest_screen::spawn_rest_screen.in_set(New::Rest),
                    level_up_screen::spawn_level_up_screen.in_set(New::LevelUp),
                    sheet_screen::spawn_sheet_screen.in_set(New::Sheet),
                    map_screen::spawn_map_screen.in_set(New::Map),
                    (chargen_screen::spawn_chargen_screen.in_set(New::Chargen), chargen_windows::spawn_chargen_windows.in_set(New::ChargenWindows)),
                    craft_screen::spawn_craft_screen.in_set(New::Craft),
                    compose_screen::spawn_compose_screen.in_set(New::Compose),
                    (
                        sweet_spot_screen::spawn_sweet_spot.in_set(New::SweetSpot),
                        type_screen::spawn_type_screen.in_set(New::Type),
                        list_screen::spawn_list_screen.in_set(New::List),
                        main_menu::spawn_main_menu.in_set(New::MainMenu),
                        options::spawn_options.in_set(New::Options),
                        loading::spawn_loading.in_set(New::Loading),
                        hud_edit::spawn_hud_edit.in_set(New::HudEdit),
                        setup_screen::spawn_setup_screen.in_set(New::Setup),
                        start_page_view::spawn_start_page.in_set(New::Start),
                    ),
                )
                    .in_set(ScreenSystems::Spawn),
            )
            .add_systems(
                Update,
                (
                    dialogue::dialogue_input.in_set(Told::Dialogue),
                    keybinds::keybinds_input.in_set(Told::Keybinds),
                    (wear_drag::watch_drag, inventory::inventory_input, wear::rest_on_slot, inventory::repeat_held_verb).chain().in_set(Told::Inventory),
                    container::container_input.in_set(Told::Container),
                    trade::trade_input.in_set(Told::Trade),
                    service_list::service_list_input.in_set(Told::ServiceList),
                    saveload::saveload_input.in_set(Told::SaveLoad),
                    pause_menu::pause_menu_input.in_set(Told::Pause),
                    death_screen::death_screen_input.in_set(Told::Death),
                    rest_screen::rest_screen_input.in_set(Told::Rest),
                    level_up_screen::level_up_screen_input.in_set(Told::LevelUp),
                    sheet_screen::sheet_screen_input.in_set(Told::Sheet),
                    map_screen::map_screen_input.in_set(Told::Map),
                    chargen_screen::chargen_screen_input.in_set(Told::Chargen),
                    (
                        chargen_windows::chargen_windows_input.in_set(Told::ChargenWindows),
                        chargen_figure::turn_by_stick.run_if(on_message::<sf_ui_bevy::UiScrollEvent>).in_set(Open::ChargenWindows),
                    )
                        .chain(),
                    craft_screen::craft_screen_input.in_set(Told::Craft),
                    compose_screen::compose_screen_input.in_set(Told::Compose),
                    (
                        sweet_spot_screen::sweet_spot_input.in_set(Told::SweetSpot),
                        type_screen::type_screen_input.in_set(Told::Type),
                        type_screen::open_type_screen.run_if(on_message::<sf_ui_bevy::UiTypeText>),
                        list_screen::list_screen_input.in_set(Told::List),
                        main_menu::main_menu_input.in_set(Told::MainMenu),
                        options::options_input.in_set(Told::Options),
                        hud_edit::hud_edit_input.in_set(Told::HudEdit),
                        setup_screen::setup_screen_input.in_set(Told::Setup),
                        start_page_view::start_page_input.in_set(Told::Start),
                        stick_scroll::scroll_by_stick.run_if(on_message::<sf_ui_bevy::UiScrollEvent>),
                    ),
                )
                    .in_set(ScreenSystems::Input),
            )
            .add_systems(Update, (
                    type_screen::follow_choice.run_if(resource_exists_and_changed::<sf_tunables_bevy::Tunables>),
                    type_screen::offer.after(type_screen::follow_choice).run_if(
                        resource_changed::<TypeKeys>
                            .or_else(resource_exists_and_changed::<sf_ui_bevy::UiSettingsStore>)
                            .or_else(resource_exists_and_changed::<sf_ui_bevy::UiLocalizer>),
                    ),
                    hud_layouts::offer_layouts.run_if(
                        resource_changed::<sf_ui_bevy::HudLayout>
                            .or_else(resource_exists_and_changed::<sf_ui_bevy::UiSettingsStore>)
                            .or_else(resource_exists_and_changed::<sf_ui_bevy::UiLocalizer>),
                    ),
                    talk_layout::follow_choice.run_if(resource_exists_and_changed::<sf_tunables_bevy::Tunables>),
                    talk_layout::offer.after(talk_layout::follow_choice).run_if(
                        resource_changed::<talk_layout::TalkLayouts>
                            .or_else(resource_exists_and_changed::<sf_ui_bevy::UiSettingsStore>)
                            .or_else(resource_exists_and_changed::<sf_ui_bevy::UiLocalizer>),
                    ),
                    inventory::follow_text_size.run_if(resource_changed::<UiSettings>.or_else(resource_changed::<InventoryGridStyle>)),
                )
                    .before(ScreenSystems::Spawn))
            .add_observer(legend::press_hint)
            .init_resource::<feel::Told>()
            .add_observer(feel::on_press)
            .add_observer(feel::on_click_off)
            .add_systems(
                Update,
                (feel::tell_moves.run_if(feel::moved), feel::tell_opened.run_if(any_match_filter::<Added<ScreenBody>>))
                    .after(ScreenSystems::Sync)
                    .before(sf_ui_bevy::motion::UiMotionSystems),
            )
            // The stack as it stands after every Update system. Not in PostUpdate: a node that comes after the sheet was applied and before the
            // frame ends has no computed style yet, and bevy_flair asserts that it has.
            .add_systems(Last, legend::sync_legend)
            // After the motions have moved the page coming in: the page going out is placed from it.
            .add_systems(Update, slide::advance_leaving.after(sf_ui_bevy::motion::UiMotionSystems).run_if(slide::leaves).in_set(Open::Inventory))
            .add_systems(
                Update,
                (
                    (dialogue::sync_dialogue, dialogue::scroll_dialogue).chain().in_set(Moved::Dialogue),
                    talk_layout::arrange.run_if(talk_layout::moved),
                    hud_systems(),
                    keybinds::sync_keybinds.in_set(Moved::Keybinds),
                    inventory::sync_inventory.in_set(Moved::Inventory),
                    // The bag's, a chest's and a merchant's.
                    inventory::sync_scrollbars.run_if(inventory::scrollbar_moves),
                    (carry::sync_carry, wear::sync_wear, wear_drag::sync_wear_ghost, slide::sync_header).chain().in_set(Moved::Inventory),
                    container::sync_container.in_set(Moved::Container),
                    trade::sync_trade.in_set(Moved::Trade),
                    service_list::sync_service_list.in_set(Moved::ServiceList),
                    saveload::sync_saveload.in_set(Moved::SaveLoad),
                    (
                        pause_menu::sync_pause_menu.in_set(Moved::Pause),
                        death_screen::sync_death_screen.in_set(Moved::Death),
                        rest_screen::sync_rest_screen.in_set(Moved::Rest),
                        level_up_screen::sync_level_up_screen.in_set(Moved::LevelUp),
                        sheet_screen::sync_sheet_screen.in_set(Moved::Sheet),
                        (map_screen::sync_map_screen, map_screen::sync_map_pins).chain().in_set(Moved::Map),
                        (hud_edit::measure_hud_edit, hud_edit::sync_hud_edit).chain().in_set(Moved::HudEdit),
                        (chargen_screen::sync_chargen_screen.in_set(Moved::Chargen), chargen_screen::keep_pick_whole.run_if(chargen_screen::entries_laid_out)).chain(),
                        (chargen_windows::sync_chargen_windows, chargen_figure::sync_turn).chain().in_set(Moved::ChargenWindows),
                        craft_screen::sync_craft_screen.in_set(Moved::Craft),
                        compose_screen::sync_compose_screen.in_set(Moved::Compose),
                        sweet_spot_screen::sync_sweet_spot.in_set(Moved::SweetSpot),
                        type_screen::sync_type_screen.in_set(Moved::Type),
                        list_screen::sync_list_screen.in_set(Moved::List),
                        setup_screen::sync_setup_screen.in_set(Moved::Setup),
                        start_page_view::sync_start_page.in_set(Moved::Start),
                    ),
                    main_menu::sync_main_menu.in_set(Moved::MainMenu),
                    main_menu::main_menu_entry_art.run_if(main_menu::art_moved),
                    options::sync_options.in_set(Moved::Options),
                    loading::sync_loading.in_set(Moved::Loading),
                    widgets::sync_bars.run_if(any_match_filter::<Changed<StatBar>>),
                    scroll_mark::sync.run_if(scroll_mark::moved),
                    (widgets::focus_ring, widgets::scroll_to_focus).chain().run_if(open::focus_moved),
                )
                    .chain()
                    .in_set(ScreenSystems::Sync),
            );
        open::configure(app);
    }
}

/// What the HUD draws: each part only when what it shows changed, or for a new HUD.
fn hud_systems() -> ScheduleConfigs<ScheduleSystem> {
    let glyphs = resource_changed_or_removed::<UiKeymap>
        .or_else(resource_changed_or_removed::<InputMode>)
        .or_else(resource_changed_or_removed::<GamepadFamily>)
        .or_else(open::key_pressed);
    let new = any_match_filter::<Added<hud::HudParts>>;
    let words = resource_exists_and_changed::<sf_ui_bevy::UiLocalizer>;
    (
        hud_shown::sync_shown_parts.run_if(resource_changed::<sf_ui_bevy::HudLayout>.or_else(words).or_else(new)),
        hud::sync_hud.run_if(resource_changed_or_removed::<HudView>.or_else(hud::to_fill).or_else(glyphs)),
        hud::sync_hud_marks.run_if(resource_changed_or_removed::<HudMarks>.or_else(hud::marks_to_fill)),
        hud::sync_reticle.run_if(resource_changed_or_removed::<HudReticle>.or_else(new)),
        (replies::tick_reply_panel, replies::sync_reply_panel).chain().run_if(replies::shows),
    )
        .chain()
}

/// The nearest ancestor of `entity` (or itself) that `is_screen` accepts.
pub(crate) fn screen_of(
    entity: Entity,
    parents: &Query<&ChildOf>,
    is_screen: impl Fn(Entity) -> bool,
) -> Option<Entity> {
    let mut current = entity;
    loop {
        if is_screen(current) {
            return Some(current);
        }
        current = parents.get(current).ok()?.parent();
    }
}

/// A part spawned without classes (`sf_ui_bevy`'s readers know no theme) gets its name as its class, as
/// [`widgets::part`] gives.
fn class_bare_parts(add: On<Add<sf_ui_bevy::UiPart>>, bare: Query<&sf_ui_bevy::UiPart, Without<sf_ui_css::UiClass>>, mut commands: Commands) {
    if let Ok(part) = bare.get(add.entity) {
        commands.entity(add.entity).insert(sf_ui_css::UiClass::new(part.0));
    }
}

/// The screen is the input target (top of the highest input-taking layer).
pub(crate) fn is_target(stack: &ScreenStackRes, root: &UiScreenRoot) -> bool {
    stack.0.input_target().is_some_and(|t| t.id == root.0)
}

/// `entity` (a part, or a screen root) belongs to the input target: its nearest
/// [`UiScreenRoot`] ancestor is the target. A click or hover on a screen that is not
/// (under a modal, or the HUD under a menu) is ignored (menus.md §7).
pub(crate) fn on_target(
    entity: Entity,
    parents: &Query<&ChildOf>,
    roots: &Query<&UiScreenRoot>,
    stack: &ScreenStackRes,
) -> bool {
    screen_of(entity, parents, |e| roots.contains(e))
        .and_then(|screen| roots.get(screen).ok())
        .is_some_and(|root| is_target(stack, root))
}
