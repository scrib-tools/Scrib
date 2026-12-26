//! Thin Bevy plugin over the Bevy-free `sf_ui` core (ui.md "Interfaces", "Input").
//!
//! - **Resources** wrap the core: [`UiRegistryRes`], [`ScreenStackRes`], [`UiSettingsStore`],
//!   [`UiLocalizer`], plus the live [`UiSettings`] and the last-used device [`InputMode`].
//! - **Input router** ([`router`]): one `bevy_enhanced_input` context entity per screen input
//!   context id (`UiScreenInput`), created on first use. When the stack changes, only the input
//!   target's context is active; it runs at [`UI_CONTEXT_PRIORITY`], so its bound inputs are
//!   consumed before gameplay contexts see them (Common UI's activatable-widget rule).
//! - **Actions** ([`actions`]): named UI actions with keyboard/mouse and gamepad defaults in the
//!   player's [`UiKeymap`] (`sf_ui::Keymap`); a keymap change rebuilds [`UiBindings`], which
//!   rebinds every UI context (menu open included).
//! - **Keybinds** ([`keybinds`]): [`UiRebinder`] captures an input for a keymap slot from this
//!   frame's keys, buttons and sticks; UI actions stay quiet while it runs.
//! - **A game's own keys** ([`game_keys`]): opening a list, saving quickly, beside an open window.
//! - **Navigation** ([`nav`]): Bevy's `AutoDirectionalNavigator`, kept to the input target's
//!   screen by moving the `AutoDirectionalNavigation` marker onto its [`UiFocusable`]s only
//!   (Bevy's navigation is layer-agnostic), held directions repeat; confirm triggers
//!   `bevy_ui_widgets::Activate` on the focused entity. A screen whose view-model owns focus
//!   (a virtual grid, text links) marks its root [`UiOwnsFocus`] and gets [`UiNavEvent`]s.
//! - **Typing**: a focused `EditableText` keeps the typing keys (letters, Backspace, left and right).
//! - **Draw order**: open screen roots get a global z-index from their layer and stack position
//!   ([`screen_z`]), so menus draw over the HUD and modals over menus.
//! - **Device** ([`device`]): last-used device switches [`InputMode`] the same frame, and the
//!   last pad's vendor sets [`GamepadFamily`] for glyphs (`sf_ui::glyph`).
//! - **Pages** ([`page`]): any screen on a flat rectangle in the world, with the mouse on it.
//! - **Settings** ([`settings`]): [`SettingChanged`] for every effective store change, and
//!   `Machine` settings in a per-machine file ([`load_machine_settings`]).
//! - **Tunable rows** ([`tunable_rows`]): a `ui.setting` row named after a tunable sets it.
//! - **Profile** ([`profile`]): [`insert_from_profile`] builds registry, settings, strings and
//!   bindings from an `sf_mods` profile; changes are saved back when the player leaves the menus.
//!
//! [`UiTextPlugin`] puts text on screen (ui-text.md):
//!
//! - **Measurer** ([`text_measure`]): `sf_ui::TextMeasure` on `bevy_text`'s own layout call,
//!   with fonts and sizes from [`RichTextTheme`], cached per paragraph.
//! - **Readers** ([`reader`]): [`RichReader`] draws a paginated `sf_ui::RichDoc` as a book
//!   (spread or single page) or a scroll, measured from its laid-out page nodes; actions are
//!   [`ReaderEvent`]s.
//! - **Fallback fonts** ([`font_fallback`]): a sign the text's font lacks comes from [`FallbackFonts`].
//! - **Notifications** ([`notify`]): modal [`MessageBoxes`] answered as [`MessageBoxAnswer`]
//!   messages, and timed [`Toasts`] and [`Subtitles`].

pub mod actions;
pub mod device;
pub mod display;
pub mod font_fallback;
pub mod game_keys;
pub mod hud_layout;
pub mod interface_size;
pub mod keybinds;
pub mod motion;
pub mod nav;
pub mod notify;
pub mod over_heads;
pub mod page;
pub mod profile;
pub mod reader;
mod rest;
pub mod router;
pub mod scroll;
pub mod settings;
pub mod text_measure;
pub mod text_size;
pub mod tunable_rows;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_display;
#[cfg(test)]
mod tests_hud_file;
#[cfg(test)]
mod tests_idle;
#[cfg(test)]
mod tests_over_heads;
#[cfg(test)]
mod tests_page;
#[cfg(test)]
mod tests_profile;
#[cfg(test)]
mod tests_settings;
#[cfg(test)]
mod tests_text;
#[cfg(test)]
mod tests_text_size;
#[cfg(test)]
mod tests_tunable_rows;

use bevy_app::{App, Last, Plugin, PostUpdate, PreUpdate, Update};
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_enhanced_input::prelude::{EnhancedInputSystems, InputContextAppExt};
use bevy_input_focus::InputFocus;
use bevy_input_focus::directional_navigation::{
    AutoNavigationConfig, DirectionalNavigationMap, DirectionalNavigationPlugin,
};
use sf_ui::{
    Layer, Localizer, OpenScreen, PresetId, ScreenStack, SettingsStore, StackError, ThemeId,
    UiRegistry,
};

pub use sf_ui::window_growth;
pub use actions::UiActionTag;
pub use actions::{
    HUD_SCOPE, UiAction, UiBindings, UiKeymap, bind_action, bind_inputs, is_vertical_axis, keymap_bindings, press_condition,
    ui_keymap,
};
pub use font_fallback::{FallbackFontPlugin, FallbackFonts};
pub use game_keys::{GameKeys, Spare};
pub use device::{Device, GamepadFamily, Glyph, InputMode, PadFamily, glyph};
pub use keybinds::{UiRebindEvent, UiRebinder, ui_input_open};
pub use nav::{NavRepeat, UiDefaultFocus, UiFocusable, UiNavEvent, UiOwnsFocus, held_direction};
pub use notify::{
    MESSAGE_BOX_Z, MessageBoxAnswer, MessageBoxButton, MessageBoxConfig, MessageBoxView,
    ClearOfToasts, MessageBoxes, NotifyColors, HUD_EDGE_PERCENT, ScreenOverPlay, SubtitleStack, SubtitleView, Subtitles, TOAST_Z, ToastStack, ToastView, Toasts, UnderToasts,
};
pub use display::DisplaySettingsPlugin;
pub use over_heads::{WordsOverHead, WordsOverHeadPlugin};
pub use page::{Page, PageAim, PagePoint, PagePointer, PageSettings, PageSurface, PageSystems, Pages, UiPagePlugin};
pub use scroll::{UiScrollEvent, UiScrollSpeed};
pub use settings::{
    SettingChanged, UiMachineSettings, emit_setting_changes, load_machine_settings,
    sync_machine_settings,
};
pub use profile::{
    BINDINGS_CONTEXT, UiLoadReport, UiLocales, UiProfile, binding_name, insert_from_profile,
    parse_binding, parse_inputs, validate_input,
};
pub use reader::{
    FragmentCtx, ReaderAction, ReaderBody, ReaderButton, ReaderEvent, ReaderFragment, ReaderLabels,
    ReaderLayout, ReaderState, ReaderTail, ReaderTailSystems, RichReader, UiPart, WHEEL_LINE, fragment_tails,
    spawn_page, spawn_paragraph,
};
pub use router::{
    SCREEN_Z_STEP, UI_CONTEXT_PRIORITY, UiActionEvent, UiActionPress, UiCovered, UiHandlesBack,
    UiInputContexts, UiKeepWhenClosed, UiPadTyping, UiScreenInput, UiScreenRoot, UiSeenOpen, UiStyleRoot, UiTypeText,
    screen_z,
};
/// A file or folder dropped on the window, for a screen that takes one.
pub use bevy_window::FileDragAndDrop;
pub use hud_layout::{HudBoxes, HudLayout, HudLayoutPlugin, HudPart, HudPlaceSystems, HudShaped};
pub use interface_size::InterfaceLimits;
pub use text_size::UiTextSizeSystems;
pub use tunable_rows::{IgnoreKeptOptions, TunableRowsPlugin, keep_tunable_rows};
pub use text_measure::{
    DOC_LINE_BREAK, ImageResolver, MeasureCache, MeasureScale, ParleyMeasure, RichImages,
    RichTextMeasure, RichTextTheme, SheetFont, SheetFonts, SheetProbe, image_logical_size, justify,
    spawn_sheet_probe,
};

/// The resolved UI registry of the current mod set.
#[derive(Resource, Debug, Default)]
pub struct UiRegistryRes(pub UiRegistry);

/// Open screens per layer. Push and pop through [`UiCommands`] (or this); the router reacts to
/// [`ScreenStack::version`] changes.
#[derive(Resource, Debug, Default)]
pub struct ScreenStackRes(pub ScreenStack);

/// Opening and closing screens from systems: the stack with its registry, and
/// the active layout preset enforced on open (a screen whose record lists
/// presets opens only in those).
#[derive(SystemParam)]
pub struct UiCommands<'w> {
    registry: Res<'w, UiRegistryRes>,
    stack: ResMut<'w, ScreenStackRes>,
    settings: Res<'w, UiSettings>,
}

impl UiCommands<'_> {
    /// Opens a screen on top of its layer (moves it there when already open).
    pub fn push(&mut self, id: &str) -> Result<&OpenScreen, StackError> {
        let preset = self.settings.preset.as_str();
        self.stack.0.push_in(&self.registry.0, id, preset)
    }

    /// Replaces the top screen of the screen's layer (tab switches).
    pub fn replace_top(&mut self, id: &str) -> Result<&OpenScreen, StackError> {
        let preset = self.settings.preset.as_str();
        self.stack.0.replace_top_in(&self.registry.0, id, preset)
    }

    /// Closes the top screen of a layer.
    pub fn pop(&mut self, layer: Layer) -> Option<OpenScreen> {
        self.stack.0.pop(layer)
    }

    /// Closes a screen wherever it is.
    pub fn close(&mut self, id: &str) -> bool {
        self.stack.0.close(id)
    }

    pub fn stack(&self) -> &ScreenStack {
        &self.stack.0
    }
}

/// Values of the `ui.setting` registry (saved per profile by the app).
#[derive(Resource)]
pub struct UiSettingsStore(pub SettingsStore);

/// Fluent strings for the negotiated locale chain.
#[derive(Resource)]
pub struct UiLocalizer(pub Localizer);

/// Live presentation settings: a change restyles, it never respawns screens
/// (ui.md "Interfaces"). Consumed by the stylesheet composer (U2) and widgets (U3).
#[derive(Resource, Debug, Clone, PartialEq)]
pub struct UiSettings {
    pub theme: ThemeId,
    /// The frame set in use, a `ui.frames` record id; empty without one.
    pub frames: String,
    pub preset: PresetId,
    /// The player's text size (`ui.size.text`), put on every text by [`text_size`].
    pub text_scale: f32,
    /// The player's interface size (`ui.size.interface`), put on everything by [`interface_size`].
    pub interface_scale: f32,
    pub high_contrast: bool,
    pub reduce_motion: bool,
    pub classic_windows: bool,
}

impl Default for UiSettings {
    fn default() -> Self {
        Self {
            theme: ThemeId::from("modern"),
            frames: String::new(),
            preset: PresetId::from("pc_dense"),
            text_scale: 1.0,
            interface_scale: 1.0, // tunables: const (until `ui.size.interface` is read)
            high_contrast: false,
            reduce_motion: false,
            classic_windows: false,
        }
    }
}

/// Ordering of the UI systems in `PreUpdate` (after input contexts are
/// evaluated) and `Update`.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UiSystems {
    /// Last-used device (`PreUpdate`, before action evaluation).
    Device,
    /// Keybind capture; stack change → active context; keymap → bindings → rebinding
    /// (`PreUpdate`, before action evaluation).
    Route,
    /// Forward fired actions, move focus (`Update`).
    Dispatch,
}

/// Router, actions, navigation and device tracking. Needs `EnhancedInputPlugin`
/// and an input plugin (Bevy's `InputPlugin`); `bevy_ui` layout and
/// `bevy_input_focus`'s `InputFocusPlugin` for navigation (all in `DefaultPlugins`).
pub struct SfUiPlugin;

impl Plugin for SfUiPlugin {
    #[allow(clippy::too_many_lines)] // a list of registrations
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<DirectionalNavigationPlugin>()
            && !app.world().contains_resource::<DirectionalNavigationMap>()
        {
            app.add_plugins(DirectionalNavigationPlugin);
        }
        if !app.is_plugin_added::<HudLayoutPlugin>() {
            app.add_plugins(HudLayoutPlugin);
        }
        if !app.is_plugin_added::<UiPagePlugin>() {
            app.add_plugins(UiPagePlugin);
        }
        #[cfg(windows)]
        app.add_systems(
            PreUpdate,
            device::read_key_names
                .run_if(any_match_filter::<Added<bevy_window::RawHandleWrapper>>)
                .before(UiSystems::Device),
        );
        add_upkeep(app);
        app.init_resource::<UiRegistryRes>()
            .init_resource::<ScreenStackRes>()
            .init_resource::<UiSettings>()
            .init_resource::<InputMode>()
            .init_resource::<GamepadFamily>()
            .init_resource::<UiKeymap>()
            .init_resource::<motion::UiFeel>()
            .add_message::<motion::UiFeelEvent>()
            .add_message::<motion::UiCue>()
            .add_observer(motion::rest_node)
            .init_resource::<UiBindings>()
            .init_resource::<UiRebinder>()
            .init_resource::<UiInputContexts>()
            .init_resource::<nav::NavState>()
            .init_resource::<router::FocusMemory>()
            .init_resource::<router::Typing>()
            .init_resource::<router::ActivatedThisFrame>()
            .init_resource::<InputFocus>()
            .init_resource::<AutoNavigationConfig>()
            .add_message::<UiActionEvent>()
            .add_message::<UiActionPress>()
            .init_resource::<UiPadTyping>()
            .add_message::<UiTypeText>()
            .add_message::<UiRebindEvent>()
            .add_message::<UiNavEvent>()
            .init_resource::<UiScrollSpeed>()
            .add_message::<UiScrollEvent>()
            .add_message::<SettingChanged>()
            .add_observer(router::record_activation)
            .add_input_context::<UiScreenInput>()
            .configure_sets(
                PreUpdate,
                (UiSystems::Device, UiSystems::Route)
                    .chain()
                    .after(bevy_input::InputSystems)
                    // Context (de)activation and rebinding must land before BEI's `Prepare`, which
                    // collects held inputs that `require_reset` actions keep consuming.
                    .before(EnhancedInputSystems::Prepare),
            )
            .add_systems(
                PreUpdate,
                device::track_input_mode.in_set(UiSystems::Device),
            )
            .add_systems(
                PreUpdate,
                (
                    keybinds::drive_rebind.run_if(rest::capture_live),
                    router::route_stack.run_if(rest::stack_moved),
                    actions::apply_keymap.run_if(resource_changed::<UiKeymap>),
                    actions::apply_rebinding.run_if(resource_changed::<UiBindings>),
                )
                    .chain()
                    .in_set(UiSystems::Route),
            )
            .add_systems(
                Update,
                (
                    router::sync_navigable.run_if(rest::navigable_moved),
                    (
                        router::track_typing,
                        router::dispatch_actions,
                        nav::navigate,
                        scroll::stick_scroll,
                    )
                        .chain()
                        .run_if(rest::action_live),
                    router::dispatch_presses.run_if(on_message::<UiActionPress>),
                    scroll::scroll_areas.run_if(on_message::<UiScrollEvent>),
                )
                    .chain()
                    .in_set(UiSystems::Dispatch),
            )
            // Closed roots, draw order and covered screens follow the stack as it stands after
            // every Update system (the router's Back, a screen's own Back or button, the game's
            // events), so a closed screen's root goes and the screen it uncovers shows the same
            // frame; before UI layout and visibility propagation read them.
            .add_systems(
                PostUpdate,
                (
                    router::despawn_closed_roots,
                    router::order_screen_roots,
                    router::hide_covered_roots,
                )
                    .chain()
                    .run_if(rest::roots_moved)
                    .before(bevy_ui::UiSystems::Prepare)
                    .before(bevy_camera::visibility::VisibilitySystems::VisibilityPropagate),
            );
    }
}

/// Motions, and the settings and bindings on their way to whoever applies and saves them.
fn add_upkeep(app: &mut App) {
    app.add_systems(
            Update,
            (
                motion::play_feel.run_if(on_message::<motion::UiFeelEvent>),
                motion::advance_motion.run_if(any_with_component::<motion::UiMotion>),
            )
                .chain()
                .in_set(motion::UiMotionSystems)
                .after(UiSystems::Dispatch),
        )
        .add_systems(
            Last,
            (
                router::clear_activations.run_if(rest::activated),
                profile::sync_profile.run_if(profile::profile_due),
                sync_machine_settings.run_if(settings::machine_due),
            ),
        )
        .add_systems(PreUpdate, settings::tick_setting_trial.run_if(settings::on_trial))
        .add_systems(PostUpdate, emit_setting_changes.run_if(settings::has_changes));
}

/// Ordering of the text widgets' systems in `Update` (after [`UiSystems::Dispatch`]).
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UiTextSystems {
    /// UI actions, buttons and the wheel → reader events and message box answers.
    Input,
    /// Pagination, page drawing, notification widgets.
    Draw,
}

/// Text on screen: the document measurer, book and scroll readers, message boxes and toasts.
/// Needs `bevy_text`'s `TextPlugin`, `bevy_ui`'s `UiPlugin` and an asset plugin (all in
/// `DefaultPlugins`); routes input through [`SfUiPlugin`] when it is added.
pub struct UiTextPlugin;

impl Plugin for UiTextPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<FallbackFontPlugin>() {
            app.add_plugins(FallbackFontPlugin);
        }
        app.add_plugins((interface_size::InterfaceSizePlugin, text_size::TextSizePlugin))
            .init_resource::<RichTextTheme>()
            .init_resource::<MeasureCache>()
            .init_resource::<RichImages>()
            .init_resource::<ReaderLabels>()
            .init_resource::<reader::ThemeTick>()
            .init_resource::<MessageBoxes>()
            .init_resource::<MessageBoxConfig>()
            .init_resource::<NotifyColors>()
            .init_resource::<Toasts>()
            .init_resource::<Subtitles>()
            .init_resource::<ScreenOverPlay>()
            .add_message::<ReaderEvent>()
            .add_message::<MessageBoxAnswer>()
            .add_message::<UiActionEvent>()
            .add_message::<bevy_input::mouse::MouseWheel>()
            .add_observer(reader::on_reader_button)
            .add_systems(PostUpdate, reader::hide_tails.run_if(reader::tails_inked).in_set(ReaderTailSystems))
            .add_observer(notify::on_message_box_button)
            .configure_sets(
                Update,
                (UiTextSystems::Input, UiTextSystems::Draw)
                    .chain()
                    .after(UiSystems::Dispatch),
            )
            .add_systems(
                Update,
                (
                    reader::reader_input.run_if(rest::reader_input_live),
                    reader::apply_reader_events.run_if(on_message::<ReaderEvent>),
                    notify::message_box_back.run_if(on_message::<UiActionEvent>),
                )
                    .chain()
                    .in_set(UiTextSystems::Input),
            )
            .add_systems(
                Update,
                (
                    (reader::bump_theme_tick, text_measure::invalidate_measure_cache)
                        .chain()
                        .run_if(rest::theme_or_fonts_changed),
                    (reader::spawn_reader_chrome, reader::layout_readers)
                        .chain()
                        .run_if(reader::readers_moved),
                    notify::sync_message_box.run_if(resource_changed::<MessageBoxes>),
                    (notify::place_column::<Toasts>, notify::place_column::<Subtitles>).run_if(resource_changed::<ScreenOverPlay>),
                    (notify::tick_lines::<Toasts>, notify::sync_lines::<Toasts>).chain().run_if(notify::lines_live::<Toasts>),
                    (notify::tick_lines::<Subtitles>, notify::sync_lines::<Subtitles>).chain().run_if(notify::lines_live::<Subtitles>),
                    notify::lift_lines::<Toasts>.run_if(notify::column_moved::<Toasts>),
                    notify::lift_lines::<Subtitles>.run_if(notify::column_moved::<Subtitles>),
                )
                    .chain()
                    .in_set(UiTextSystems::Draw),
            )
            .add_systems(
                Last,
                (
                    notify::fade_lines::<Toasts>.run_if(notify::lines_drawn::<Toasts>),
                    notify::fade_lines::<Subtitles>.run_if(notify::lines_drawn::<Subtitles>),
                )
                    .chain()
                    .before(hud_layout::HudFadeSystems),
            );
    }
}
