//! UI record kinds (ui.md "Data model and moddability").
//!
//! Mods define these in native record files (RON or TOML) like any other
//! serde kind; replacing a screen is defining or patching its record in a
//! later mod. The record id is the object's id; the defining mod is its owner.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sf_records::{RecordDb, RecordError};

use crate::conditions::Condition;
use crate::ids::{InputContextId, ListId, PresetId, SlotId, TemplateId, ThemeId};
use crate::settings::SettingValue;

/// Record kind names.
pub const SCREEN_KIND: &str = "ui.screen";
pub const SLOT_KIND: &str = "ui.slot";
pub const COLUMN_KIND: &str = "ui.column";
pub const THEME_KIND: &str = "ui.theme";
pub const FRAMES_KIND: &str = "ui.frames";
pub const PRESET_KIND: &str = "ui.preset";
pub const SETTING_KIND: &str = "ui.setting";
/// Setting presets (graphics Low..Ultra); `ui.preset` is the layout preset.
pub const SETTING_PRESET_KIND: &str = "ui.setting_preset";
pub const OPTION_PAGE_KIND: &str = "ui.option_page";
pub const MENU_ENTRY_KIND: &str = "ui.menu_entry";

/// Registers only `ui.option_page`: for a game that takes the pages' order from its mods and builds its settings itself
/// ([`crate::UiRegistry::set_option_pages`]).
pub fn register_option_page_kind(db: &mut RecordDb) -> Result<(), RecordError> {
    db.register_serde::<OptionPageDef>(OPTION_PAGE_KIND)
}

/// Registers only `ui.screen` and `ui.menu_entry`: for a game that takes its screens from its mods and the rest of its UI itself
/// ([`crate::UiRegistry::extend_screens`]).
pub fn register_screen_kind(db: &mut RecordDb) -> Result<(), RecordError> {
    db.register_serde::<ScreenDef>(SCREEN_KIND)?;
    db.register_serde::<MenuEntryDef>(MENU_ENTRY_KIND)
}

/// Registers every UI kind as a serde kind. Call once before loading mods.
pub fn register_kinds(db: &mut RecordDb) -> Result<(), RecordError> {
    register_option_page_kind(db)?;
    register_screen_kind(db)?;
    db.register_serde::<SlotContribution>(SLOT_KIND)?;
    db.register_serde::<ColumnDef>(COLUMN_KIND)?;
    register_look_kinds(db)?;
    db.register_serde::<SettingDef>(SETTING_KIND)?;
    db.register_serde::<SettingPresetDef>(SETTING_PRESET_KIND)?;
    crate::hud_layout::register_hud_kinds(db)?;
    crate::setup::register_setup_kind(db)?;
    crate::talk_layout::register_talk_layout_kind(db)?;
    crate::typing::register_type_keys_kind(db)?;
    crate::backdrop::register_backdrop_kind(db)
}

/// Registers only the kinds that say how the UI looks (`ui.theme`, `ui.frames`, `ui.preset`): for a game that takes those from its mods
/// and builds its screens and settings itself ([`crate::UiRegistry::set_looks`]).
pub fn register_look_kinds(db: &mut RecordDb) -> Result<(), RecordError> {
    db.register_serde::<ThemeDef>(THEME_KIND)?;
    db.register_serde::<FramesDef>(FRAMES_KIND)?;
    db.register_serde::<PresetDef>(PRESET_KIND)
}

/// UI layers, bottom to top (Unreal Common UI). The order is fixed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Layer {
    Hud,
    Menu,
    Modal,
    Notification,
    Tooltip,
}

impl Layer {
    /// All layers, bottom to top.
    pub const ALL: [Layer; 5] = [
        Layer::Hud,
        Layer::Menu,
        Layer::Modal,
        Layer::Notification,
        Layer::Tooltip,
    ];

    /// Whether screens on this layer receive input actions. Notifications and
    /// tooltips never do; input falls through them.
    pub fn takes_input(self) -> bool {
        matches!(self, Layer::Hud | Layer::Menu | Layer::Modal)
    }

    pub fn index(self) -> usize {
        self as usize
    }
}

/// Whether an open screen pauses the game simulation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PausePolicy {
    /// The world keeps running (HUD, notifications, a quick-loot panel).
    #[default]
    Never,
    /// The world pauses while the screen is open (most menus).
    WhileOpen,
}

/// What an open screen hides beneath it (menus.md §7 "Screen flow v3", Unreal Common UI's
/// activatable stack: only the top page of a menu stack is drawn).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Covers {
    /// Hides every screen under it on its own layer (not drawn, not pickable).
    Below,
    /// Hides nothing: the screens under it stay drawn (HUD, modal dialogs, toasts).
    Nothing,
}

impl Covers {
    /// The default of a layer: `Below` for menus, `Nothing` for every other layer.
    pub fn default_for(layer: Layer) -> Self {
        if layer == Layer::Menu {
            Covers::Below
        } else {
            Covers::Nothing
        }
    }
}

/// How a screen or slot contribution is built.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScreenImpl {
    /// A `.bsn` scene through `sf_vfs` (once Bevy 0.21 ships the file format).
    Bsn(String),
    /// A Rust template registered with `sf_ui_bevy` by id.
    Template(TemplateId),
    /// A Luau entry point of the owning mod (`sf_ui_lua`, parked with Lua).
    Lua { entry: String },
}

/// `ui.screen`: a screen any mod can add or replace.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ScreenDef {
    pub layer: Layer,
    /// Input context active while this screen is the input target; `None`
    /// uses the screen id as the context id.
    #[serde(default)]
    pub input: Option<InputContextId>,
    #[serde(default)]
    pub pause: PausePolicy,
    /// What it hides beneath it; `None` takes the layer's default
    /// ([`Covers::default_for`]). Read it through [`ScreenDef::covers`].
    #[serde(default)]
    pub covers: Option<Covers>,
    /// Presets this screen supports; empty means all.
    #[serde(default)]
    pub presets: Vec<PresetId>,
    /// May open as a classic (draggable) window in presets that allow them.
    #[serde(default)]
    pub windowed: bool,
    pub implementation: ScreenImpl,
    /// Named extension slots this screen offers.
    #[serde(default)]
    pub slots: Vec<SlotId>,
    /// View-model kinds it binds (`ViewModel::KIND`), for diagnostics.
    #[serde(default)]
    pub view_models: Vec<String>,
}

impl ScreenDef {
    /// What this screen hides beneath it, the layer default when the record doesn't say.
    pub fn covers(&self) -> Covers {
        self.covers
            .unwrap_or_else(|| Covers::default_for(self.layer))
    }
}

/// `ui.slot`: one mod's contribution to a named slot.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlotContribution {
    pub slot: SlotId,
    /// Lower first; ties keep load order.
    #[serde(default)]
    pub priority: i32,
    pub content: ScreenImpl,
}

/// How a list column sorts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SortKind {
    #[default]
    None,
    Text,
    Number,
}

/// Where a column's cell value comes from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ValueSource {
    /// A view-model field of the row (`ViewModel::field`).
    Field(String),
    /// A Luau function of the owning mod (parked with Lua).
    Lua { function: String },
}

/// `ui.column`: a column of a keyed list (SkyUI-style columns as data).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ColumnDef {
    pub list: ListId,
    /// Fluent key of the header text.
    pub header: String,
    /// CSS length (`5rem`); `None` lets the layout decide.
    #[serde(default)]
    pub width: Option<String>,
    #[serde(default)]
    pub sort: SortKind,
    pub value: ValueSource,
    /// Lower first; ties keep load order.
    #[serde(default)]
    pub priority: i32,
}

/// `ui.theme`: a look, swappable live. Tokens are CSS custom properties in its stylesheet.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ThemeDef {
    /// Fluent key of the display name; without a string for it, the name itself.
    pub name: String,
    /// VFS path of the theme stylesheet (`ui/themes/<id>/theme.css`).
    pub stylesheet: String,
    /// More sheets of this theme, after [`Self::stylesheet`] and in this order: a theme may keep one file per screen. In a path [`FRAMES_IN_PATH`]
    /// stands for the frame set in use ([`FramesDef`]); without a set that sheet is left out.
    #[serde(default)]
    pub sheets: Vec<String>,
    /// The theme this one changes: its sheets apply first, then this one's, so a rule here replaces a rule there of the same
    /// weight. An unknown one is left out, a circle ends where it closes ([`crate::UiConflict::ThemeBase`]).
    #[serde(default)]
    pub based_on: Option<ThemeId>,
    /// The sheet shows which part has the focus (`:focus-visible`), so the framework's ring stays off. Not said: as the theme
    /// it is based on, else the ring shows.
    #[serde(default)]
    pub shows_focus: Option<bool>,
    /// The sheet also draws the loading screen (`.sf-loading`, `.sf-loading-backdrop`, ...), which keeps the framework's plain
    /// look without this. Not said: as the theme it is based on, else no.
    #[serde(default)]
    pub styles_loading: Option<bool>,
    /// Font family lists with fallbacks, by role (`body`, `display`, `mono`).
    #[serde(default)]
    pub fonts: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub icons: Option<String>,
    #[serde(default)]
    pub sounds: Option<String>,
    /// Presets it supports; empty means all.
    #[serde(default)]
    pub presets: Vec<PresetId>,
    /// Accessibility sub-sheets by token set (`high_contrast`, `deuteranopia`).
    #[serde(default)]
    pub variants: BTreeMap<String, String>,
}

impl ThemeDef {
    /// [`Self::sheets`] with the frame set `frames` in use, empty for none.
    pub fn sheets_with(&self, frames: &str) -> impl Iterator<Item = String> {
        self.sheets.iter().filter(move |path| !frames.is_empty() || !path.contains(FRAMES_IN_PATH)).map(move |path| path.replace(FRAMES_IN_PATH, frames))
    }
}

/// What stands for the id of the frame set in use in a path of [`ThemeDef::sheets`].
pub const FRAMES_IN_PATH: &str = "{frames}";

/// `ui.frames`: a set of pictures around windows, boxes and buttons, picked apart from the theme (ui.md "Frame sets").
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FramesDef {
    /// Fluent key of the display name; without a string for it, the name itself.
    pub name: String,
    /// VFS folder of the pieces, by the names the game gives them. The game makes the set's sheet from it.
    pub folder: String,
    /// The set with the highest is in use until the player picks one; the later of two equals.
    #[serde(default)]
    pub prefer: i32,
    /// The set also draws the focused line.
    #[serde(default)]
    pub strip: bool,
}

/// `ui.preset`: a layout preset over the shared view-models.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PresetDef {
    /// Root class (`preset-pc`).
    pub root_class: String,
    #[serde(default)]
    pub stylesheet: Option<String>,
    /// Body text size in px at the 1080p reference (XAG 101: 18 PC, 26 TV).
    pub text_px: f32,
    /// Classic draggable windows allowed.
    #[serde(default)]
    pub classic_windows: bool,
}

impl PresetDef {
    /// Built-in presets (ui.md "Data model": `pc_dense` and `controller`).
    /// A mod record with the same id replaces them.
    pub fn builtins() -> [(&'static str, PresetDef); 2] {
        [
            (
                "pc_dense",
                PresetDef {
                    root_class: "preset-pc".into(),
                    stylesheet: None,
                    text_px: 18.0,
                    classic_windows: true,
                },
            ),
            (
                "controller",
                PresetDef {
                    root_class: "preset-controller".into(),
                    stylesheet: None,
                    text_px: 26.0,
                    classic_windows: false,
                },
            ),
        ]
    }
}

/// `ui.option_page`: a page of the options screen: its place among the tabs and what stands on it. The record id is the page's id
/// ([`SettingDef::page`]); a page without settings is never shown, one without a record comes after those that have one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OptionPageDef {
    /// Lower first; ties keep the order the pages first appear in.
    pub order: i32,
    /// The page's groups from top to bottom. A setting named here stands here, whatever page and group its own record says, so
    /// moving a row is moving its line. A setting no page names keeps its own page and group, after the named rows and groups.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<OptionGroupDef>,
    /// Its rows are not shown (developers' settings). Their values are stored and count as ever.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
}

/// A group of rows on an [`OptionPageDef`]; its heading is the Fluent string `set-group-<id>`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OptionGroupDef {
    pub id: String,
    /// Setting keys, from top to bottom; one that does not exist is passed over.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rows: Vec<String>,
}

/// `ui.menu_entry`: an entry of a menu, and where it stands. The record's id is free (`pause.save`); what an entry does is the
/// menu's host's.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MenuEntryDef {
    /// The menu it is in, by its screen's id (`pause`).
    pub menu: String,
    /// The word of what it does; the menu's host says which there are.
    pub entry: String,
    /// Lower first; ties stand in load order.
    pub order: i32,
    /// It stands apart from the others, smaller: a window that is not what the menu is for.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub aside: bool,
    /// The action (`context.action`) that does the same: while the player's device has a key for it the menu leaves the entry out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<String>,
}

/// `ui.setting`: a setting the framework renders (MCM equivalent).
///
/// The record id is the setting key. Its value lives in the profile under
/// the owning mod's table (`[settings.<owner>]`), keyed by the record id
/// with a leading `<owner>.` stripped.
///
/// Every field after `kind` is optional (menus.md "Settings v2") and
/// defaults to the v1 behaviour, so older records load unchanged.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SettingDef {
    /// Fluent key of the label.
    pub label: String,
    /// Fluent key of a description/tooltip.
    #[serde(default)]
    pub description: Option<String>,
    /// Settings page; `None` puts it on the owning mod's page.
    #[serde(default)]
    pub page: Option<String>,
    #[serde(default)]
    pub group: Option<String>,
    pub kind: SettingKind,
    /// When a change takes effect.
    #[serde(default)]
    pub apply: SettingApply,
    /// Where the value is stored.
    #[serde(default)]
    pub scope: SettingScope,
    /// The row is enabled only while every condition holds (empty: always).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub enabled_if: Vec<Condition>,
    /// The row is shown only while every condition holds (empty: always).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub visible_if: Vec<Condition>,
    /// Fluent key shown on the row while it is disabled.
    #[serde(default)]
    pub disabled_reason: Option<String>,
    /// Position within the group; `None` keeps load order.
    #[serde(default)]
    pub order: Option<i32>,
    /// Fluent key of search words.
    #[serde(default)]
    pub keywords: Option<String>,
    /// Included in "Reset page" (`false` for language, bindings).
    #[serde(default = "yes")]
    pub reset: bool,
    /// How the value is displayed.
    #[serde(default)]
    pub format: ValueFormat,
    /// The setting has no row any more; another one says the same. A file from before still counts ([`ReplacedBy`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replaced_by: Option<ReplacedBy>,
}

/// What an old value of a setting without a row becomes ([`SettingDef::replaced_by`]): stored as `when`, it writes `value` into
/// `setting` at load and goes back to its own default, so nothing stays in force that no row shows. Other values stay.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReplacedBy {
    /// The setting that has the row.
    pub setting: String,
    pub when: SettingValue,
    pub value: SettingValue,
}

impl SettingDef {
    /// A setting with a label and a kind, every other field at its default.
    pub fn new(label: impl Into<String>, kind: SettingKind) -> Self {
        Self {
            label: label.into(),
            description: None,
            page: None,
            group: None,
            kind,
            apply: SettingApply::default(),
            scope: SettingScope::default(),
            enabled_if: Vec::new(),
            visible_if: Vec::new(),
            disabled_reason: None,
            order: None,
            keywords: None,
            reset: true,
            format: ValueFormat::default(),
            replaced_by: None,
        }
    }
}

/// When a setting change takes effect.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SettingApply {
    /// The consumer applies it on change.
    #[default]
    Live,
    /// Staged behind Apply/Revert; Apply starts a trial of `keep_seconds`, at whose end the old
    /// value comes back unless the player keeps the new one
    /// ([`crate::SettingsStore::begin_trial`]). 0: no trial, Apply keeps it at once.
    Confirm {
        #[serde(default = "keep_seconds")]
        keep_seconds: u32,
    },
    /// Stored now, read at the next start.
    Restart,
}

/// Where a setting's value is stored.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SettingScope {
    /// `[settings.<owner>]` in the profile.
    #[default]
    Profile,
    /// Per machine (display, graphics).
    Machine,
    /// In the save game.
    Save,
}

/// How a value is displayed (`raw`, `percent`, `ms`, `x`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ValueFormat {
    /// As stored.
    #[default]
    Raw,
    /// 0..1 shown as 0..100 %.
    Percent,
    /// Milliseconds.
    Ms,
    /// A multiplier ("1.5x").
    #[serde(rename = "x")]
    Times,
}

/// Windows' own display countdown, and the figure of menus.md §5.
fn keep_seconds() -> u32 {
    15
}

fn yes() -> bool {
    true
}

/// A `ui.setting_preset` record (menus.md "Settings v2", Presets): named
/// levels of setting values behind one Choice setting, the driver.
///
/// The driver's options are the level ids plus `"custom"`. Picking a level
/// writes its values ([`crate::apply_level`]); the driver's value is always
/// derived from the current values ([`crate::derived_level`]), never stored
/// as a separate truth.
///
/// Records naming the same driver merge, in load order, into the first one:
/// a mod adds keys to a level by defining its own record with that driver
/// (`levels = { low = { "x.key" = 1 } }`), and the last mod writing a key
/// wins. (A field-path patch can't: merge keys may not contain dots, and
/// setting keys do.)
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SettingPresetDef {
    /// Key of the Choice setting that shows the levels (`sf.graphics_preset`).
    pub driver: String,
    /// Level id to the values it writes (setting key to value). Levels are
    /// matched in level-id order (byte-wise), so of two levels holding the
    /// same current values the one whose id sorts first is shown.
    #[serde(default)]
    pub levels: BTreeMap<String, BTreeMap<String, SettingValue>>,
}

/// A setting's type, default and range.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum SettingKind {
    Bool {
        default: bool,
    },
    Int {
        default: i64,
        min: i64,
        max: i64,
        #[serde(default = "one")]
        step: i64,
    },
    Float {
        default: f64,
        min: f64,
        max: f64,
        #[serde(default)]
        step: Option<f64>,
        /// The slider moves on a logarithmic scale.
        #[serde(default)]
        log_scale: bool,
    },
    /// One of a set of option ids (labels are Fluent keys `<setting>-<option>`).
    Choice {
        default: String,
        /// The options the record names itself; with `options_from` they come first.
        #[serde(default)]
        options: Vec<String>,
        /// Id of a list the app gives while it runs (`display.monitors`, ...;
        /// [`crate::SettingsStore::offer_options`]).
        #[serde(default)]
        options_from: Option<String>,
    },
    Text {
        default: String,
        #[serde(default)]
        max_len: Option<usize>,
    },
    /// A button row with no value (opens a sub-screen, runs a calibration).
    Action,
}

fn one() -> i64 {
    1
}
