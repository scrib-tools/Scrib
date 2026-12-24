//! The options (settings) screen (ui.md "Screens": settings + keybinds + mod settings) over the
//! registry's `ui.setting` records: [`OptionsModel::from_settings`] groups them into pages (the
//! record's `page`, else the owning mod's id; in the order of the `ui.option_page` records, then
//! those without one in first-definition order), each row a toggle, a choice or a slider (int or float) at the
//! store's current value, or an action: a row without a value, whose activation goes out as [`OptionsChange::Activate`].
//! Text settings have no editor here and are left out.
//!
//! A row that acts at once is not applied here: a change updates the row it shows and goes out as an
//! [`OptionsEvent`] ([`OptionsChange::Set`]); the app writes the store (`UiSettingsStore`),
//! saves the profile and applies the value. A "Key bindings" row asks the app to open the
//! keybinds screen ([`OptionsChange::OpenKeybinds`]); Back (or the mouse's way back) sends
//! [`OptionsChange::Back`] and closes the screen.
//!
//! A full screen ([`kit::full_screen`], ui-style.md): in the head the title, the pages as tabs and the mouse's way back at the
//! right end; in the body the rows at the left, their acts below them, the description at the right.
//!
//! Acts below the rows, at a fixed height: Reset page asks first (the screen's own yes/no question over the
//! screen, No focused; No or Back answers no), then puts the current page's enabled rows whose
//! record has `reset` (not language, bindings) back to their defaults and sends their keys as
//! [`OptionsChange::Reset`] (the app resets each in the store). It is disabled (greyed, skipped
//! by navigation) while no such row differs from its default.
//!
//! A row whose record says `apply = Confirm` is staged instead: Apply and Revert appear
//! after Reset page, and the screen itself puts the values in the store ([`apply`]). Apply is also one press away from any row
//! (`UiAction::Context1`; its key stands on the button). Reset page stages such rows at their defaults.
//!
//! Input: up and down move between the page's enabled rows, then Reset page
//! (while enabled), Apply and Revert (while a row is staged), no wrap; left and right change the focused row (a toggle flips, a choice cycles, a slider
//! steps, clamped to its range; a preset driver's `custom` option, [`sf_ui::CUSTOM_LEVEL`], is
//! derived, so it is shown but stepped over); confirm or a click flips a toggle and cycles a
//! choice forward, and activates an action; the arrow buttons step; tab prev / next (Q / E, the triggers) switch pages, wrapping. A
//! disabled row (its record's `enabled_if` fails, or the app sets `enabled = false`) is shown
//! greyed and skipped.
//!
//! Record fields (menus.md §4 "Settings v2"): a row whose `visible_if` fails is left out (a page
//! left empty goes with it); one whose `enabled_if` fails is disabled, its `disabled_reason` in
//! the pane. Conditions read the rows' current values (re-applied the frame the model changes:
//! [`OptionsModel::refresh`], run by the screen's sync), other settings as the store held them
//! when the model was built, the platform traits the app told the store
//! ([`SettingsStore::set_trait`]) and the phase of [`OptionsModel::set_condition_context`]; a
//! `phase` or `trait` nobody reported holds. Rows sort within their page by group (in order of
//! the page record's list ([`sf_ui::records::OptionPageDef::groups`], which may also take a row from another page; then first
//! appearance), then `order` (none counts as 0), then load order. `format`: `percent`
//! (0..1 as 0..100 %), `ms` (" ms"), `x` ("1.5x"); `raw` (the default) keeps the plain number,
//! a 0..1 float slider still reading as a percentage.
//!
//! Widgets (`bevy_ui_widgets`): a slider row's bar is a [`Slider`](bevy_ui_widgets::Slider) (drag the thumb or the
//! track, click the track to jump; the value snaps to the row's step grid and goes out as a
//! `Set` like a step), a toggle row's box a [`Checkbox`]; both follow the model (a step moves
//! the thumb, a flip checks the box) and carry `InteractionDisabled` on a disabled row.
//!
//! Description pane (right of the rows): the row under the pointer, else the focused row
//! ([`OptionsScreen::described`]; hover never moves the focus): its label, the record's
//! `description`, its `disabled_reason` while disabled, an "Applies after restart" badge for
//! `apply = Restart`, and the default value; an empty line takes no room.
//!
//! Strings: a row's label is its record's Fluent `label`, a choice option's is
//! `<label>-<option>`, a page's `set-page-<page>`; a missing string reads as the id made
//! readable (`move_speed` reads "Move speed"), except a description or a disabled reason,
//! which reads as none.

mod apply;

use std::collections::{BTreeMap, HashMap};

use bevy_ecs::prelude::*;
use bevy_input_focus::{FocusCause, InputFocus};
use bevy_math::CompassOctant;
use bevy_picking::Pickable;
use bevy_picking::events::{PointerEnter, PointerLeave};
use bevy_text::{TextColor, TextLayout};
use bevy_ui::prelude::*;
use bevy_ui::{Checked, ScrollPosition};
use bevy_ui_widgets::{
    Activate, Checkbox, SliderRange, SliderStep, SliderValue, ValueChange,
};
use sf_ui::records::{SettingApply, SettingDef, SettingKind, ValueFormat};
use sf_ui::{Condition, Localizer, SettingValue, SettingsStore, UiRegistry};
use sf_ui_bevy::{
    GamepadFamily, InputMode, ScreenStackRes, UiAction, UiActionEvent, UiHandlesBack, UiKeymap, UiNavEvent, UiOwnsFocus,
    UiScreenRoot, UiSettingsStore,
};

use self::apply::{Ask, Leaving, provided};
use crate::keyed::KeyedChildren;
use crate::labels::ScreenLabels;
use crate::legend::{LegendLabels, Words, words};
use crate::kit::{self, GAP};
use crate::widgets::{
    Question, ScreenColors, StatBar, breaks_words, classes, part, relabel, role, set_disabled, show, spawn_button,
    spawn_framed_button, spawn_slider, text_px, thumb_left,
};
use crate::{is_target, on_target, screen_of};

/// Steps of a float slider whose record gives no step.
pub const DEFAULT_FLOAT_STEPS: f64 = 20.0;

/// The shares of the body: the rows, the description.
const SHARES: [f32; 2] = [3.0, 2.0]; // tunables: const (layout grid)

/// The controls of every row, whatever its kind, so they stand in one column (px); a choice longer than its room is cut, on one
/// line, so a new value never resizes its row.
const CONTROLS_WIDTH: f32 = 360.0; // tunables: const (UI layout width, px)

/// The room of a slider's number and of "On" and "Off" (px).
const NUMBER_WIDTH: f32 = 72.0; // tunables: const (UI layout width, px)

/// The room a row's label asks for beside the controls (px); with less left, the controls go on a line below it.
const LABEL_WIDTH: f32 = 160.0; // tunables: const (UI layout width, px)

/// An arrow's width and a toggle's box (px).
const ARROW_WIDTH: f32 = 32.0; // tunables: const (UI layout width, px)
/// See [`ARROW_WIDTH`].
const BOX_SIDE: f32 = 18.0; // tunables: const (UI layout width, px)

/// How a row edits its value.
#[derive(Clone, Debug, PartialEq)]
pub enum OptionKind {
    Toggle,
    /// Option ids and their labels, in order.
    Choice(Vec<(String, String)>),
    Int {
        min: i64,
        max: i64,
        step: i64,
    },
    Float {
        min: f64,
        max: f64,
        step: f64,
    },
    /// No value: activating the row is all it does.
    Action,
}

/// One setting as the screen shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct OptionRow {
    /// The setting key (the `ui.setting` record id).
    pub key: String,
    pub label: String,
    pub kind: OptionKind,
    pub value: SettingValue,
    /// `apply = Confirm`: the value in force while `value` is only what the player picked
    /// ([`OptionRow::staged`]). `None`: a change acts at once.
    pub in_force: Option<SettingValue>,
    /// Disabled rows are shown (class `disabled`), skipped by navigation and not changed.
    pub enabled: bool,
    /// The record's localized `description`; `None` without one or without its string.
    pub description: Option<String>,
    /// The record's localized `disabled_reason`, shown while the row is disabled.
    pub disabled_reason: Option<String>,
    /// `apply = Restart`: the value is read at the next start.
    pub restart: bool,
    /// The record's default value.
    pub default: SettingValue,
    /// How the value reads (the record's `format`).
    pub format: ValueFormat,
    /// The record's `reset`: Reset page puts it back to its default (`false`: language,
    /// bindings).
    pub reset: bool,
}

impl OptionRow {
    /// The value one step in `direction` (negative: left), or `None` when it would not change
    /// (a slider at its bound). A toggle flips either way; a choice cycles, wrapping.
    pub fn stepped(&self, direction: i32) -> Option<SettingValue> {
        let next = match (&self.kind, &self.value) {
            (OptionKind::Toggle, SettingValue::Bool(on)) => SettingValue::Bool(!on),
            (OptionKind::Choice(options), value) => {
                if options.is_empty() {
                    return None;
                }
                let current = match value {
                    SettingValue::Text(id) => options.iter().position(|(o, _)| o == id),
                    _ => None,
                };
                // A preset driver's `custom` (sf_ui::CUSTOM_LEVEL) is derived, never picked:
                // shown, stepped over.
                let pickable = |i: usize| options[i].0 != sf_ui::CUSTOM_LEVEL;
                if !(0..options.len()).any(pickable) {
                    return None;
                }
                let len = options.len();
                // An unknown value goes to the first option (either way), as before.
                let (mut at, direction) = current.map_or((len - 1, 1), |at| (at, direction));
                loop {
                    at = if direction < 0 {
                        (at + len - 1) % len
                    } else {
                        (at + 1) % len
                    };
                    if pickable(at) {
                        break;
                    }
                }
                SettingValue::Text(options[at].0.clone())
            }
            (OptionKind::Int { min, max, step }, SettingValue::Int(v)) => SettingValue::Int(
                v.saturating_add(step.saturating_mul(i64::from(direction)))
                    .clamp(*min, *max),
            ),
            (OptionKind::Float { min, max, step }, SettingValue::Float(v)) => {
                // On the step grid from `min`, so repeated steps don't drift.
                let n = ((v - min) / step).round() + f64::from(direction);
                let next = (min + n * step).clamp(*min, *max);
                SettingValue::Float((next * 1e9).round() / 1e9)
            }
            _ => return None,
        };
        (next != self.value).then_some(next)
    }

    /// A slider's value nearest `value` on its step grid from `min`, clamped to its range (a
    /// drag or a track click lands here); `None` for toggles and choices.
    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
    pub fn snapped(&self, value: f64) -> Option<SettingValue> {
        match &self.kind {
            OptionKind::Int { min, max, step } => {
                let n = ((value - *min as f64) / *step as f64).round() as i64;
                Some(SettingValue::Int(
                    min.saturating_add(n.saturating_mul(*step))
                        .clamp(*min, *max),
                ))
            }
            OptionKind::Float { min, max, step } => {
                let n = ((value - min) / step).round();
                let next = (min + n * step).clamp(*min, *max);
                Some(SettingValue::Float((next * 1e9).round() / 1e9))
            }
            OptionKind::Toggle | OptionKind::Choice(_) | OptionKind::Action => None,
        }
    }

    /// A slider's widget state: range, step and value, in f32 (the widget's unit).
    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
    fn slider(&self) -> Option<(SliderRange, SliderStep, SliderValue)> {
        match (&self.kind, &self.value) {
            (OptionKind::Int { min, max, step }, SettingValue::Int(v)) => Some((
                SliderRange::new(*min as f32, *max as f32),
                SliderStep(*step as f32),
                SliderValue(*v as f32),
            )),
            (OptionKind::Float { min, max, step }, SettingValue::Float(v)) => Some((
                SliderRange::new(*min as f32, *max as f32),
                SliderStep(*step as f32),
                SliderValue(*v as f32),
            )),
            _ => None,
        }
    }

    /// A toggle's state; `None` for the other kinds.
    fn checked(&self) -> Option<bool> {
        match (&self.kind, &self.value) {
            (OptionKind::Toggle, SettingValue::Bool(on)) => Some(*on),
            _ => None,
        }
    }

    /// The value as shown: on / off, the option's label, the number (a 0..1 slider as a
    /// percentage).
    pub fn value_text(&self, labels: &ScreenLabels) -> String {
        self.format(&self.value, labels)
    }

    /// The default value as shown (as [`OptionRow::value_text`]).
    pub fn default_text(&self, labels: &ScreenLabels) -> String {
        self.format(&self.default, labels)
    }

    fn format(&self, value: &SettingValue, labels: &ScreenLabels) -> String {
        match (&self.kind, value) {
            (OptionKind::Action, _) => String::new(),
            (OptionKind::Toggle, SettingValue::Bool(on)) => {
                if *on {
                    labels.on.clone()
                } else {
                    labels.off.clone()
                }
            }
            (OptionKind::Choice(options), SettingValue::Text(id)) => options
                .iter()
                .find(|(o, _)| o == id)
                .map_or_else(|| id.clone(), |(_, l)| l.clone()),
            (OptionKind::Float { min, max, step }, SettingValue::Float(v)) => {
                let unit_range = min.abs() < f64::EPSILON && (max - 1.0).abs() < f64::EPSILON;
                match self.format {
                    ValueFormat::Percent => format!("{}%", (v * 100.0).round()),
                    ValueFormat::Raw if unit_range => format!("{}%", (v * 100.0).round()),
                    format => {
                        // As many decimals as the step has (0.25: two), at most three.
                        let decimals = [1.0, 10.0, 100.0]
                            .iter()
                            .position(|scale| {
                                let scaled = step * scale;
                                (scaled - scaled.round()).abs() < 1e-6
                            })
                            .unwrap_or(3);
                        suffixed(format!("{v:.decimals$}"), format)
                    }
                }
            }
            (_, SettingValue::Int(v)) => suffixed(v.to_string(), self.format),
            (_, SettingValue::Float(v)) => suffixed(v.to_string(), self.format),
            (_, SettingValue::Bool(v)) => v.to_string(),
            (_, SettingValue::Text(v)) => v.clone(),
        }
    }

    /// A slider's position, `(value - min, max - min)`; `None` for toggles and choices.
    /// For the bar only, so f32 precision is plenty.
    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
    fn fraction(&self) -> Option<(f32, f32)> {
        match (&self.kind, &self.value) {
            (OptionKind::Int { min, max, .. }, SettingValue::Int(v)) => {
                Some(((v - min) as f32, (max - min) as f32))
            }
            (OptionKind::Float { min, max, .. }, SettingValue::Float(v)) => {
                Some(((v - min) as f32, (max - min) as f32))
            }
            _ => None,
        }
    }

    fn kind_class(&self) -> &'static str {
        match self.kind {
            OptionKind::Toggle => "toggle",
            OptionKind::Choice(_) => "choice",
            OptionKind::Int { .. } | OptionKind::Float { .. } => "slider",
            OptionKind::Action => "action",
        }
    }
}

/// A number with its `format`'s unit: `50%`, `16 ms`, `1.5x`; raw as is.
fn suffixed(number: String, format: ValueFormat) -> String {
    match format {
        ValueFormat::Raw => number,
        ValueFormat::Percent => format!("{number}%"),
        ValueFormat::Ms => format!("{number} ms"),
        ValueFormat::Times => format!("{number}x"),
    }
}

/// What a row's record says about whether and where it shows (menus.md §4).
#[derive(Clone, Debug, PartialEq)]
struct RowRule {
    /// The page the row belongs on.
    page: String,
    /// Group rank within the page (the page record's groups, then first appearance), place in the page record's group (none:
    /// after those), `order` (none: 0), load index.
    rank: (usize, usize, i32, usize),
    /// The group's id and heading.
    group: Option<(String, String)>,
    enabled_if: Vec<Condition>,
    visible_if: Vec<Condition>,
    /// A choice's `options_from` and the options its record names itself, labelled.
    options_from: Option<(String, Vec<(String, String)>)>,
}

impl RowRule {
    /// The rule of the `load`th record, in `group` (id, heading) of `page` whose groups so far are `groups`; `place`: where in the
    /// group the page's record puts it.
    fn new(page: &str, groups: &mut Vec<Option<String>>, group: Option<(String, String)>, place: Option<usize>, def: &SettingDef, load: usize) -> Self {
        let id = group.as_ref().map(|(id, _)| id.clone());
        let at = groups.iter().position(|g| *g == id).unwrap_or_else(|| {
            groups.push(id);
            groups.len() - 1
        });
        Self {
            page: page.to_owned(),
            rank: (at, place.unwrap_or(usize::MAX), def.order.unwrap_or(0), load),
            group,
            enabled_if: def.enabled_if.clone(),
            visible_if: def.visible_if.clone(),
            options_from: None,
        }
    }
}

/// A page (tab) of settings.
#[derive(Clone, Debug, PartialEq)]
pub struct OptionsPage {
    /// The record's `page`, or the owning mod's id.
    pub id: String,
    pub label: String,
    pub rows: Vec<OptionRow>,
}

/// The screen's view-model: pages in order, each with its shown rows. Rows built from records
/// keep their record's conditions; [`OptionsModel::refresh`] re-applies them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OptionsModel {
    pub pages: Vec<OptionsPage>,
    /// Record rows by key: their page, sort rank and conditions.
    rules: HashMap<String, RowRule>,
    /// Rows whose `visible_if` fails, in load order.
    hidden: Vec<OptionRow>,
    /// Every record page, `(id, label)`, in first-definition order.
    page_order: Vec<(String, String)>,
    /// Store values of settings a condition reads that have no row (as at build).
    outside: Vec<(String, SettingValue)>,
    /// The menu phase conditions see; `None`: unknown, a `phase` condition holds.
    phase: Option<String>,
    /// The platform traits present; `None`: those the store knows about.
    traits: Option<Vec<String>>,
    /// The store's traits ([`SettingsStore::traits`]); one missing is unknown, its condition holds.
    store_traits: BTreeMap<String, bool>,
}

impl OptionsModel {
    /// Every `ui.setting` of `registry` (built-ins first) grouped by page, at the store's values
    /// (defaults without a store), labelled through `localizer` (readable ids without one).
    #[allow(clippy::too_many_lines)]
    pub fn from_settings(
        registry: &UiRegistry,
        store: Option<&SettingsStore>,
        localizer: Option<&Localizer>,
    ) -> Self {
        let string = |key: &str| match localizer {
            Some(l) if !key.is_empty() && l.has(key) => Some(l.format(key, None).into_owned()),
            _ => None,
        };
        let text = |key: &str, fallback: &str| string(key).unwrap_or_else(|| readable(fallback));
        // Descriptions and reasons have no readable-id fallback: a missing string reads as none.
        let optional = |key: Option<&str>| key.and_then(string);
        let mut pages: Vec<OptionsPage> = Vec::new();
        let mut rules: HashMap<String, RowRule> = HashMap::new();
        // Per page, its groups in order of first appearance.
        let mut groups: HashMap<String, Vec<Option<String>>> = HashMap::new();
        for (load, def) in registry.settings().enumerate() {
            let key = def.id.as_str();
            // Another setting says the same, or the page is not for players: no row, the value stays.
            let place = registry.option_place(key);
            let page_id = place.map(|(page, ..)| page.to_owned()).or_else(|| def.def.page.clone()).unwrap_or_else(|| def.owner.to_string());
            let page = registry.option_page(&page_id).map(|p| &p.def);
            if def.def.replaced_by.is_some() || page.is_some_and(|p| p.hidden) {
                continue;
            }
            let mut options_from = None;
            let (kind, default) = match &def.def.kind {
                SettingKind::Bool { default } => (OptionKind::Toggle, SettingValue::Bool(*default)),
                SettingKind::Int {
                    default,
                    min,
                    max,
                    step,
                } => (
                    OptionKind::Int {
                        min: *min,
                        max: *max,
                        step: (*step).max(1),
                    },
                    SettingValue::Int(*default),
                ),
                SettingKind::Float {
                    default,
                    min,
                    max,
                    step,
                    ..
                } => {
                    let step = step
                        .filter(|s| *s > 0.0)
                        .unwrap_or((max - min) / DEFAULT_FLOAT_STEPS);
                    if step <= 0.0 {
                        continue;
                    }
                    (
                        OptionKind::Float {
                            min: *min,
                            max: *max,
                            step,
                        },
                        SettingValue::Float(*default),
                    )
                }
                SettingKind::Choice {
                    default,
                    options,
                    options_from: from,
                } => {
                    let mut options: Vec<_> = options
                        .iter()
                        .map(|o| (o.clone(), text(&format!("{}-{o}", def.def.label), o)))
                        .collect();
                    if let Some(from) = from {
                        options_from = Some((from.clone(), options.clone()));
                        let list = store.and_then(|s| s.offered(from));
                        options.extend(provided(list.unwrap_or_default()));
                    }
                    (
                        OptionKind::Choice(options),
                        SettingValue::Text(default.clone()),
                    )
                }
                SettingKind::Action => (OptionKind::Action, SettingValue::Bool(false)),
                SettingKind::Text { .. } => continue,
            };
            let local = key.strip_prefix(&format!("{}.", def.owner)).unwrap_or(key);
            let value = store.and_then(|s| s.get(key)).unwrap_or(&default).clone();
            let confirm = matches!(def.def.apply, SettingApply::Confirm { .. });
            let row = OptionRow {
                key: key.to_owned(),
                label: text(&def.def.label, local),
                kind,
                in_force: confirm.then(|| value.clone()),
                value,
                enabled: true,
                description: optional(def.def.description.as_deref()),
                disabled_reason: optional(def.def.disabled_reason.as_deref()),
                restart: def.def.apply == SettingApply::Restart,
                default,
                format: def.def.format,
                reset: def.def.reset,
            };
            let page_groups = groups
                .entry(page_id.clone())
                .or_insert_with(|| page.map(|p| p.groups.iter().map(|g| Some(g.id.clone())).collect()).unwrap_or_default());
            let group = place.map(|(_, group, _)| group.to_owned()).or_else(|| def.def.group.clone());
            let group = group.map(|id| (id.clone(), text(&format!("set-group-{id}"), &id)));
            let rule = RowRule {
                options_from,
                ..RowRule::new(&page_id, page_groups, group, place.map(|(.., at)| at), &def.def, load)
            };
            rules.insert(key.to_owned(), rule);
            match pages.iter_mut().find(|p| p.id == page_id) {
                Some(page) => page.rows.push(row),
                None => pages.push(OptionsPage {
                    label: text(&format!("set-page-{page_id}"), &page_id),
                    id: page_id,
                    rows: vec![row],
                }),
            }
        }
        // Stable: pages without a record come last, in first-definition order.
        pages.sort_by_key(|p| registry.option_page(&p.id).map_or((true, 0), |page| (false, page.def.order)));
        Self::with_rules(pages, rules, store)
    }

    /// The built pages with their records' rules: rows sorted, conditions applied.
    fn with_rules(
        mut pages: Vec<OptionsPage>,
        rules: HashMap<String, RowRule>,
        store: Option<&SettingsStore>,
    ) -> Self {
        for page in &mut pages {
            page.rows.sort_by_key(|r| rules.get(&r.key).map(|rule| rule.rank));
        }
        // Settings a condition reads that have no row (text settings): their stored
        // value, as at build.
        let mut outside: Vec<(String, SettingValue)> = Vec::new();
        for rule in rules.values() {
            for cond in rule.enabled_if.iter().chain(&rule.visible_if) {
                if let Condition::Setting { setting, .. } = cond
                    && !rules.contains_key(setting)
                    && !outside.iter().any(|(k, _)| k == setting)
                    && let Some(value) = store.and_then(|s| s.get(setting))
                {
                    outside.push((setting.clone(), value.clone()));
                }
            }
        }
        let mut model = Self {
            page_order: pages.iter().map(|p| (p.id.clone(), p.label.clone())).collect(),
            pages,
            rules,
            outside,
            store_traits: store.map(|s| s.traits().clone()).unwrap_or_default(),
            ..Self::default()
        };
        model.refresh();
        model
    }

    /// Sets the menu phase ([`sf_ui::PHASE_FRONTEND`], [`sf_ui::PHASE_IN_GAME`]) and the
    /// platform traits (`dlss`, `rt`, ...) the conditions read, and re-applies them. `None`
    /// leaves the phase unknown (its conditions hold) and the traits to the store.
    pub fn set_condition_context(&mut self, phase: Option<&str>, traits: Option<&[&str]>) {
        self.phase = phase.map(str::to_owned);
        self.traits = traits.map(|t| t.iter().map(|s| (*s).to_owned()).collect());
        self.refresh();
    }

    /// Re-applies the record rows' `visible_if` (a failing row leaves its page, a passing one
    /// comes back in its sorted place) and `enabled_if` (rows without one keep their
    /// `enabled`) against the rows' current values; whether anything changed. Cheap, and a
    /// no-op once applied: the screen runs it whenever its model changed.
    pub fn refresh(&mut self) -> bool {
        if self
            .rules
            .values()
            .all(|r| r.enabled_if.is_empty() && r.visible_if.is_empty())
        {
            return false;
        }
        let verdicts = self.verdicts();
        let shown = |key: &str| verdicts.get(key).is_none_or(|(visible, _)| *visible);
        let mut changed = false;
        let apply = |row: &mut OptionRow, changed: &mut bool| {
            if let Some((_, Some(enabled))) = verdicts.get(&row.key)
                && row.enabled != *enabled
            {
                row.enabled = *enabled;
                *changed = true;
            }
        };
        for page in &mut self.pages {
            let mut kept = Vec::with_capacity(page.rows.len());
            for mut row in page.rows.drain(..) {
                if shown(&row.key) {
                    apply(&mut row, &mut changed);
                    kept.push(row);
                } else {
                    self.hidden.push(row);
                    changed = true;
                }
            }
            page.rows = kept;
        }
        let mut back = Vec::new();
        for mut row in std::mem::take(&mut self.hidden) {
            apply(&mut row, &mut changed);
            if shown(&row.key) {
                back.push(row);
            } else {
                self.hidden.push(row);
            }
        }
        let rules = &self.rules;
        self.hidden
            .sort_by_key(|r| rules.get(&r.key).map(|rule| rule.rank));
        for row in back {
            changed = true;
            self.reveal(row);
        }
        // A record page left with no row goes (it comes back with its first row).
        let before = self.pages.len();
        let order = &self.page_order;
        self.pages
            .retain(|p| !p.rows.is_empty() || !order.iter().any(|(id, _)| *id == p.id));
        changed || self.pages.len() != before
    }

    /// Per record row with conditions: (visible, enabled when it has an `enabled_if`). Values
    /// are the rows' (the screen's own changes land there before the store), then the settings
    /// with no row; an unknown phase or trait holds.
    fn verdicts(&self) -> HashMap<String, (bool, Option<bool>)> {
        let mut values: HashMap<&str, &SettingValue> =
            self.outside.iter().map(|(k, v)| (k.as_str(), v)).collect();
        for row in self.pages.iter().flat_map(|p| &p.rows).chain(&self.hidden) {
            values.insert(&row.key, &row.value);
        }
        let value = |key: &str| values.get(key).map(|v| (*v).clone());
        let traits = |t: &str| {
            match &self.traits {
                Some(have) => have.iter().any(|h| h == t),
                None => self.store_traits.get(t).copied().unwrap_or(true),
            }
        };
        let phase = self.phase.as_deref();
        let holds = |conds: &[Condition]| {
            conds.iter().all(|c| match c {
                Condition::Phase { .. } if phase.is_none() => true,
                c => c.holds(&value, &traits, phase.unwrap_or_default()),
            })
        };
        self.rules
            .iter()
            .filter(|(_, r)| !(r.enabled_if.is_empty() && r.visible_if.is_empty()))
            .map(|(key, rule)| {
                let enabled = (!rule.enabled_if.is_empty()).then(|| holds(&rule.enabled_if));
                (key.clone(), (holds(&rule.visible_if), enabled))
            })
            .collect()
    }

    /// Puts a hidden row back on its page in its sorted place (the page too, if it went).
    fn reveal(&mut self, row: OptionRow) {
        let Some(rule) = self.rules.get(&row.key) else {
            return;
        };
        let page_rank = |id: &str| {
            self.page_order
                .iter()
                .position(|(p, _)| p == id)
                .unwrap_or(usize::MAX)
        };
        let at = if let Some(at) = self.pages.iter().position(|p| p.id == rule.page) {
            at
        } else {
            let want = page_rank(&rule.page);
            let at = self
                .pages
                .iter()
                .position(|p| page_rank(&p.id) > want)
                .unwrap_or(self.pages.len());
            let label = self
                .page_order
                .iter()
                .find(|(p, _)| *p == rule.page)
                .map_or_else(|| rule.page.clone(), |(_, l)| l.clone());
            self.pages.insert(
                at,
                OptionsPage {
                    id: rule.page.clone(),
                    label,
                    rows: Vec::new(),
                },
            );
            at
        };
        let rank = rule.rank;
        let rules = &self.rules;
        let rows = &mut self.pages[at].rows;
        let slot = rows
            .iter()
            .position(|r| rules.get(&r.key).is_some_and(|other| other.rank > rank))
            .unwrap_or(rows.len());
        rows.insert(slot, row);
    }

    /// The row of a setting, on any page.
    pub fn row(&self, key: &str) -> Option<&OptionRow> {
        self.pages
            .iter()
            .flat_map(|p| &p.rows)
            .find(|r| r.key == key)
    }

    /// The heading above a row: its group's, on a page of several groups, where the row is the first of its group.
    pub fn heading(&self, key: &str) -> Option<&str> {
        let page = self.pages.iter().find(|p| p.rows.iter().any(|r| r.key == key))?;
        let group = |at: usize| self.rules.get(&page.rows[at].key).and_then(|r| r.group.as_ref());
        let at = page.rows.iter().position(|r| r.key == key)?;
        let several = (1..page.rows.len()).any(|i| group(i) != group(0));
        let first = at == 0 || group(at) != group(at - 1);
        group(at).filter(|_| several && first).map(|(_, heading)| heading.as_str())
    }

    fn row_mut(&mut self, key: &str) -> Option<&mut OptionRow> {
        self.pages
            .iter_mut()
            .flat_map(|p| &mut p.rows)
            .find(|r| r.key == key)
    }

    /// Enables or disables a setting's row.
    pub fn set_enabled(&mut self, key: &str, enabled: bool) -> &mut Self {
        if let Some(row) = self.row_mut(key) {
            row.enabled = enabled;
        }
        self
    }
}

/// `move_speed` / `move-speed` / `ui.move_speed` as "Move speed".
pub(crate) fn readable(id: &str) -> String {
    let id = id.rsplit('.').next().unwrap_or(id);
    let spaced = id.replace(['_', '-'], " ");
    let mut chars = spaced.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

/// What the player did.
#[derive(Clone, Debug, PartialEq)]
pub enum OptionsChange {
    /// A setting's new value (the screen already shows it). Never a staged row's: those the
    /// screen puts in the store itself, on Apply.
    Set(String, SettingValue),
    /// Reset page: these settings of the current page go back to their defaults (the screen
    /// already shows them); the app resets each in the store. Staged rows are not among them.
    Reset(Vec<String>),
    /// An action's row was activated, by setting key; the app does what it stands for.
    Activate(String),
    /// Open the keybinds screen.
    OpenKeybinds,
    /// The screen has closed.
    Back,
}

/// A change, for the app to apply.
#[derive(Message, Clone, Debug, PartialEq)]
pub struct OptionsEvent {
    pub screen: Entity,
    pub change: OptionsChange,
}

/// Where the screen's focus is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum OptionsFocus {
    #[default]
    Start,
    /// A row of the current page, by setting key.
    Row(String),
    /// Reset page, below the rows.
    ResetPage,
    /// Apply and Revert, while a row is staged.
    Apply,
    Revert,
    /// An answer of the question that is up: yes (or Keep), no (or Revert).
    Confirm(usize),
}

/// On a screen root: the options screen. The app may replace `model` at any time (rows are
/// keyed by setting key; the page is kept by index).
#[derive(Component, Clone, Debug, Default)]
#[require(Node, UiOwnsFocus, UiHandlesBack)]
pub struct OptionsScreen {
    pub model: OptionsModel,
    page: usize,
    focus: OptionsFocus,
    /// The row under the pointer, by setting key.
    hovered: Option<String>,
    /// The question that is up.
    asking: Option<Ask>,
    /// The row that had the focus when Reset page asked (a click takes no focus), by setting key.
    before_reset: Option<String>,
    /// Where the focus goes back to after the keep question.
    before_trial: Option<OptionsFocus>,
}

impl OptionsScreen {
    pub fn new(model: OptionsModel) -> Self {
        Self {
            model,
            ..Self::default()
        }
    }

    /// The current page's index.
    pub fn page(&self) -> usize {
        self.page
    }

    pub fn focus(&self) -> &OptionsFocus {
        &self.focus
    }

    /// Shows page `page` (clamped), focus on its first enabled row.
    pub fn set_page(&mut self, page: usize) {
        self.page = page.min(self.model.pages.len().saturating_sub(1));
        self.focus = self.home();
        self.hovered = None;
    }

    /// The row under the pointer (the screen's pointer observers set it), by setting key.
    pub fn hovered(&self) -> Option<&str> {
        self.hovered.as_deref()
    }

    /// Sets the row under the pointer (`None`: none). It never moves the focus.
    pub fn set_hovered(&mut self, key: Option<String>) {
        self.hovered = key;
    }

    /// The row the description pane shows: the hovered row of the current page (a disabled
    /// one included, so its reason can be read), else the focused row; `None` on the acts below the rows.
    pub fn described(&self) -> Option<&OptionRow> {
        let hovered = self
            .hovered
            .as_deref()
            .and_then(|key| self.rows().iter().find(|r| r.key == key));
        hovered.or_else(|| match &self.focus {
            OptionsFocus::Row(key) => self.rows().iter().find(|r| r.key == *key),
            _ => None,
        })
    }

    fn rows(&self) -> &[OptionRow] {
        self.model
            .pages
            .get(self.page)
            .map_or(&[], |p| p.rows.as_slice())
    }

    /// The Reset page question is up.
    pub fn asking_reset(&self) -> bool {
        self.asking == Some(Ask::Reset)
    }

    /// The rows Reset page would put back: the current page's enabled rows with `reset` whose
    /// value is not their default.
    fn resettable(&self) -> impl Iterator<Item = &OptionRow> {
        self.rows()
            .iter()
            .filter(|r| r.reset && r.enabled && r.value != r.default)
    }

    /// Reset page has something to do (its button is enabled).
    pub fn can_reset(&self) -> bool {
        self.resettable().next().is_some()
    }

    /// Reset page asks first, No focused (a stray confirm never resets).
    pub(crate) fn ask_reset(&mut self) {
        if self.can_reset() {
            self.asking = Some(Ask::Reset);
            self.before_reset = if let OptionsFocus::Row(key) = &self.focus { Some(key.clone()) } else { None };
            self.focus = OptionsFocus::Confirm(1);
        }
    }

    /// Closes the Reset page question: focus back on Reset page, or once there is nothing left
    /// on Apply when the reset staged rows, else on the row it came from, or the last one.
    fn close_reset(&mut self) {
        self.asking = None;
        self.focus = if self.can_reset() {
            OptionsFocus::ResetPage
        } else if self.can_apply() {
            OptionsFocus::Apply
        } else {
            let came = self.before_reset.take().map(OptionsFocus::Row);
            let stops = self.stops();
            came.filter(|row| stops.contains(row)).or_else(|| stops.last().cloned()).unwrap_or_default()
        };
    }

    /// Puts the resettable rows back to their defaults, `Confirm` rows only staged there; the
    /// change, when any row that acts at once changed.
    fn reset_page(&mut self) -> Option<OptionsChange> {
        let mut keys: Vec<String> = self.resettable().map(|r| r.key.clone()).collect();
        let page = self.model.pages.get_mut(self.page)?;
        for row in page.rows.iter_mut().filter(|r| keys.contains(&r.key)) {
            row.value = row.default.clone();
        }
        keys.retain(|k| page.rows.iter().any(|r| r.key == *k && r.in_force.is_none()));
        (!keys.is_empty()).then_some(OptionsChange::Reset(keys))
    }

    /// The focus stops in order: enabled rows, then Reset page (while it has something to reset), Apply and Revert (while a row
    /// is staged); while a question is up, its answers. A page may have none.
    fn stops(&self) -> Vec<OptionsFocus> {
        if self.asking.is_some() {
            return vec![OptionsFocus::Confirm(0), OptionsFocus::Confirm(1)];
        }
        let reset = self.can_reset().then_some(OptionsFocus::ResetPage);
        let staged = [OptionsFocus::Apply, OptionsFocus::Revert];
        let staged = staged.into_iter().filter(|_| self.can_apply());
        self.rows()
            .iter()
            .filter(|r| r.enabled)
            .map(|r| OptionsFocus::Row(r.key.clone()))
            .chain(reset)
            .chain(staged)
            .collect()
    }

    fn home(&self) -> OptionsFocus {
        self.stops().into_iter().next().unwrap_or_default()
    }

    fn step(&self, south: bool) -> OptionsFocus {
        let stops = self.stops();
        let Some(at) = stops.iter().position(|s| *s == self.focus) else {
            return self.home();
        };
        let next = if south {
            (at + 1).min(stops.len() - 1)
        } else {
            at.saturating_sub(1)
        };
        stops[next].clone()
    }

    /// Steps an enabled row of the current page; the change, when it changed and acts at once.
    fn change(&mut self, key: &str, direction: i32) -> Option<OptionsChange> {
        let row = self.rows().iter().find(|r| r.key == key && r.enabled)?;
        let value = row.stepped(direction)?;
        self.set(key, value)
    }

    /// Sets an enabled row of the current page (a widget's value); the change, when it changed
    /// and acts at once (a `Confirm` row is staged). Nothing while a question is up.
    fn set(&mut self, key: &str, value: SettingValue) -> Option<OptionsChange> {
        if self.asking.is_some() {
            return None;
        }
        let page = self.model.pages.get_mut(self.page)?;
        let row = page.rows.iter_mut().find(|r| r.key == key && r.enabled)?;
        if row.value == value {
            return None;
        }
        row.value = value.clone();
        let live = row.in_force.is_none();
        live.then(|| OptionsChange::Set(key.to_owned(), value))
    }
}

/// On a slider row's [`Slider`](bevy_ui_widgets::Slider): the setting it edits.
#[derive(Component, Clone, Debug)]
pub(crate) struct OptionsSlider(String);

/// On a toggle row's [`Checkbox`]: the setting it edits.
#[derive(Component, Clone, Debug)]
pub(crate) struct OptionsCheckbox(String);

/// A clickable part of the options screen.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub enum OptionsPart {
    Tab(usize),
    Row(String),
    /// A row's left / right arrow.
    Less(String),
    More(String),
    ResetPage,
    Apply,
    Revert,
    Back,
    /// The answers of the question that is up (Keep and Revert are the keep question's yes and
    /// no).
    Yes,
    No,
}

/// The parts of a row whose content changes.
#[derive(Debug, Default, Clone, Copy)]
struct RowParts {
    /// None for an action.
    value: Option<Entity>,
    /// Left, right (sliders and choices; a toggle has its checkbox instead).
    arrows: Option<[Entity; 2]>,
    /// A slider row's [`Slider`](bevy_ui_widgets::Slider) (also its [`StatBar`]) and thumb.
    slider: Option<(Entity, Entity)>,
    /// A toggle row's [`Checkbox`].
    checkbox: Option<Entity>,
}

/// The description pane's text parts (right of the rows). An empty one is hidden.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OptionsPane {
    /// The pane itself.
    pub root: Entity,
    pub label: Entity,
    pub description: Entity,
    /// The disabled reason, while the row is disabled.
    pub reason: Entity,
    /// "Applies after restart" (`apply = Restart`).
    pub restart: Entity,
    /// "Default: <value>".
    pub default: Entity,
}

/// What the pane shows, in [`OptionsPane`] order.
type PaneText = [String; 5];

impl OptionsPane {
    fn texts(&self) -> [Entity; 5] {
        [
            self.label,
            self.description,
            self.reason,
            self.restart,
            self.default,
        ]
    }
}

/// The pane's text for `row` (all empty without one).
fn pane_text(row: Option<&OptionRow>, labels: &ScreenLabels) -> PaneText {
    let Some(row) = row else {
        return PaneText::default();
    };
    [
        row.label.clone(),
        row.description.clone().unwrap_or_default(),
        row.disabled_reason
            .clone()
            .filter(|_| !row.enabled)
            .unwrap_or_default(),
        if row.restart {
            labels.restart.clone()
        } else {
            String::new()
        },
        if row.kind == OptionKind::Action {
            String::new()
        } else {
            format!("{}: {}", labels.default, row.default_text(labels))
        },
    ]
}

/// A line of the list, by setting key.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Line {
    /// The heading over that row, and its words.
    Heading(String, String),
    Row(String),
}

/// The screen's parts and what they show.
#[derive(Component, Debug)]
pub struct OptionsParts {
    tabs: KeyedChildren<usize>,
    rows: KeyedChildren<Line>,
    row_parts: HashMap<String, RowParts>,
    /// Per row: the value text, enabled and staged state on screen.
    shown: HashMap<String, (String, [bool; 2])>,
    /// The tab shown active.
    active_tab: Option<usize>,
    reset: Entity,
    /// Apply and Revert (hidden while nothing is staged).
    staged: [Entity; 2],
    /// The key of Apply, on its button.
    apply_key: Entity,
    back: Entity,
    /// The key of Apply on screen.
    key_shown: String,
    /// Reset page's enabled state on screen.
    reset_shown: Option<bool>,
    /// The yes/no question (reset, leave).
    question: Question,
    /// The keep-or-revert question.
    keep: Question,
    pane: OptionsPane,
    /// The pane's text on screen.
    pane_shown: Option<PaneText>,
    seen: Option<(usize, OptionsModel)>,
}

impl OptionsParts {
    /// The description pane.
    pub fn pane(&self) -> OptionsPane {
        self.pane
    }

    /// The tab of page `page`.
    pub fn tab(&self, page: usize) -> Option<Entity> {
        self.tabs.get(&page)
    }

    /// A row of the current page.
    pub fn row(&self, key: &str) -> Option<Entity> {
        self.rows.get(&Line::Row(key.to_owned()))
    }

    /// The words of the headings shown, in order.
    pub fn headings(&self) -> Vec<String> {
        self.rows.iter().filter_map(|(line, _)| if let Line::Heading(_, words) = line { Some(words.clone()) } else { None }).collect()
    }

    /// A row's value text (`None` for an action).
    pub fn value(&self, key: &str) -> Option<Entity> {
        self.row_parts.get(key).and_then(|p| p.value)
    }

    /// A row's left and right arrows (sliders and choices; `None` for a toggle).
    pub fn arrows(&self, key: &str) -> Option<[Entity; 2]> {
        self.row_parts.get(key).and_then(|p| p.arrows)
    }

    /// A slider row's [`Slider`](bevy_ui_widgets::Slider) (`bevy_ui_widgets`).
    pub fn slider(&self, key: &str) -> Option<Entity> {
        self.row_parts.get(key).and_then(|p| p.slider).map(|(s, _)| s)
    }

    /// A slider row's thumb ([`SliderThumb`](bevy_ui_widgets::SliderThumb)).
    pub fn thumb(&self, key: &str) -> Option<Entity> {
        self.row_parts.get(key).and_then(|p| p.slider).map(|(_, t)| t)
    }

    /// A toggle row's [`Checkbox`] (`bevy_ui_widgets`).
    pub fn checkbox(&self, key: &str) -> Option<Entity> {
        self.row_parts.get(key).and_then(|p| p.checkbox)
    }

    /// The setting keys of the rows shown, in order.
    pub fn row_keys(&self) -> Vec<String> {
        self.rows.iter().filter_map(|(line, _)| if let Line::Row(key) = line { Some(key.clone()) } else { None }).collect()
    }

    /// The Reset page button.
    pub fn reset_page(&self) -> Entity {
        self.reset
    }

    /// The mouse's way back, at the right end of the head; no focus stop, keys and pad have Back itself.
    pub fn back(&self) -> Entity {
        self.back
    }

    /// The Reset page question's overlay.
    pub fn overlay(&self) -> Entity {
        self.question.overlay
    }

    /// The question's Yes, No.
    pub fn confirm_buttons(&self) -> [Entity; 2] {
        self.question.buttons
    }

    /// The keep question's overlay (hidden, `Display::None`, while no value is on trial).
    pub fn keep_overlay(&self) -> Entity {
        self.keep.overlay
    }

    /// The keep question's text, with the countdown.
    pub fn keep_text(&self) -> Entity {
        self.keep.text
    }

    /// The keep question's buttons: Keep, Revert.
    pub fn keep_buttons(&self) -> [Entity; 2] {
        self.keep.buttons
    }

    /// The Apply and Revert buttons.
    pub fn staged_buttons(&self) -> [Entity; 2] {
        self.staged
    }

    fn target(&self, screen: &OptionsScreen) -> Option<Entity> {
        let question = if screen.asking_keep() {
            &self.keep
        } else {
            &self.question
        };
        let focus = screen.focus();
        match focus {
            OptionsFocus::Start => None,
            OptionsFocus::Row(key) => self.row(key),
            OptionsFocus::ResetPage => Some(self.reset),
            OptionsFocus::Apply => Some(self.staged[0]),
            OptionsFocus::Revert => Some(self.staged[1]),
            OptionsFocus::Confirm(i) => question.buttons.get(*i).copied(),
        }
    }
}

pub(crate) fn spawn_options(
    mut commands: Commands,
    colors: Res<ScreenColors>,
    labels: Res<ScreenLabels>,
    roots: Query<Entity, Added<OptionsScreen>>,
) {
    for root in &roots {
        let c = &mut commands;
        let screen = kit::full_screen(c, root, "sf-options", labels.options.clone(), &colors);
        let tabs = kit::tabs(c, screen.head, "sf-options-tabs");
        // They take the head's middle and wrap there, so Back stays at the right end of the first line.
        c.entity(tabs).entry::<Node>().and_modify(|mut n| (n.flex_grow, n.flex_basis) = (1.0, Val::Px(0.0)));
        let back = kit::tab(c, screen.head, "sf-options-back", labels.back.clone(), false, &colors);
        c.entity(back).insert(OptionsPart::Back);

        let side = Node {
            flex_direction: FlexDirection::Column,
            flex_grow: SHARES[0],
            flex_basis: Val::Px(0.0),
            min_width: Val::Px(0.0),
            min_height: Val::Px(0.0),
            row_gap: text_px(GAP[1]),
            ..Node::default()
        };
        let side = c.spawn((part("sf-options-side"), side, ChildOf(screen.body))).id();
        // It scrolls; `scroll_to_focus` keeps the focused row in view.
        let rows = kit::list(c, side, "sf-options-rows", 1.0);
        let pane = spawn_pane(c, screen.body, &colors);
        let ([reset, apply, revert], apply_key) = spawn_acts(c, side, &labels, &colors);
        let [question, keep] = spawn_questions(c, root, &labels, &colors);
        commands.entity(root).insert(OptionsParts {
            tabs: KeyedChildren::new(tabs),
            rows: KeyedChildren::new(rows),
            row_parts: HashMap::new(),
            shown: HashMap::new(),
            active_tab: None,
            reset,
            staged: [apply, revert],
            apply_key,
            back,
            key_shown: String::new(),
            reset_shown: None,
            question,
            keep,
            pane,
            pane_shown: None,
            seen: None,
        });
    }
}

/// The acts under the rows: Reset page, Apply, Revert, and the text of Apply's key. Apply and Revert are hidden until something is
/// staged; they stand after the one that is always there, so nothing moves when they come and go.
fn spawn_acts(commands: &mut Commands, side: Entity, labels: &ScreenLabels, colors: &ScreenColors) -> ([Entity; 3], Entity) {
    let foot = Node { flex_shrink: 0.0, column_gap: text_px(GAP[1]), ..Node::default() };
    let foot = commands.spawn((part("sf-options-acts"), foot, ChildOf(side))).id();
    let acts = [
        ("sf-options-reset", &labels.reset_page, OptionsPart::ResetPage, Display::Flex),
        ("sf-options-apply", &labels.apply, OptionsPart::Apply, Display::None),
        ("sf-options-revert", &labels.revert, OptionsPart::Revert, Display::None),
    ]
    .map(|(name, text, part, display)| {
        let (button, _) = spawn_framed_button(commands, Some(foot), name, text.clone(), colors);
        let padding = UiRect::axes(text_px(GAP[1] * 2.0), text_px(GAP[0]));
        commands.entity(button).insert((
            part,
            Node { display, padding, column_gap: text_px(GAP[1]), align_items: AlignItems::Center, flex_shrink: 0.0, ..Node::default() },
        ));
        button
    });
    let key = commands.spawn((kit::small_text("sf-options-key", "", colors), Pickable::IGNORE, ChildOf(acts[1]))).id();
    (acts, key)
}

/// The questions over the screen `root`: yes / no, and Keep / Revert.
fn spawn_questions(commands: &mut Commands, root: Entity, labels: &ScreenLabels, colors: &ScreenColors) -> [Question; 2] {
    let ask = [
        ("sf-options-yes", labels.yes.clone(), OptionsPart::Yes),
        ("sf-options-no", labels.no.clone(), OptionsPart::No),
    ];
    let keep = [
        ("sf-options-keep-yes", labels.keep.clone(), OptionsPart::Yes),
        ("sf-options-keep-no", labels.revert.clone(), OptionsPart::No),
    ];
    [
        Question::spawn(commands, root, ["sf-options-confirm", "sf-options-confirm-text", "sf-options-confirm-choices"], ask, colors),
        Question::spawn(commands, root, ["sf-options-keep", "sf-options-keep-text", "sf-options-keep-choices"], keep, colors),
    ]
}

/// The description pane under `body`: label, description, disabled reason, restart badge,
/// default value. A column of its own that scrolls: what it shows never resizes it.
fn spawn_pane(commands: &mut Commands, body: Entity, colors: &ScreenColors) -> OptionsPane {
    let root = kit::list(commands, body, "sf-options-pane", SHARES[1]);
    commands.entity(root).entry::<Node>().and_modify(|mut n| n.row_gap = text_px(GAP[1]));
    let node = || Node { display: Display::None, flex_shrink: 0.0, ..kit::reading_width() };
    let label = commands.spawn((kit::title_text("sf-options-pane-label", "", colors), ChildOf(root))).insert(node()).id();
    let mut body = |name: &'static str, color| {
        let text = (part(name), Text::default(), colors.font(1.0), TextColor(color), breaks_words());
        commands.spawn((text, node(), ChildOf(root))).id()
    };
    let description = body("sf-options-pane-description", colors.text);
    let reason = body("sf-options-pane-reason", colors.unavailable);
    let mut small = |name| commands.spawn((kit::small_text(name, "", colors), ChildOf(root))).insert(node()).id();
    OptionsPane { root, label, description, reason, restart: small("sf-options-pane-restart"), default: small("sf-options-pane-default") }
}

/// A row of the kit: the label at the left, which wraps, and the controls at the right, as wide in every row. A toggle has its word
/// and its box, a choice its value between two arrows, a slider the same with the number beside the bar, an action nothing.
fn spawn_row(
    commands: &mut Commands,
    parent: Entity,
    row: &OptionRow,
    labels: &ScreenLabels,
    colors: &ScreenColors,
) -> (Entity, RowParts) {
    let made = kit::row(commands, parent, "sf-options-row", row.label.clone(), "", colors);
    commands.entity(made.button).insert(OptionsPart::Row(row.key.clone()));
    commands.entity(made.button).entry::<Node>().and_modify(|mut n| {
        (n.column_gap, n.row_gap, n.flex_wrap) = (text_px(GAP[2]), text_px(GAP[0]), FlexWrap::Wrap);
    });
    commands.entity(made.label).insert(Node { flex_basis: text_px(LABEL_WIDTH), flex_grow: 1.0, min_width: Val::Px(0.0), ..Node::default() });
    if row.kind == OptionKind::Action {
        return (made.button, RowParts::default());
    }
    let controls = Node {
        width: text_px(CONTROLS_WIDTH),
        // On a line of their own they keep to the right edge; one that is still too short makes them give way.
        margin: UiRect::left(Val::Auto),
        min_width: Val::Px(0.0),
        column_gap: text_px(GAP[1]),
        align_items: AlignItems::Center,
        justify_content: JustifyContent::End,
        ..Node::default()
    };
    let controls = commands.spawn((part("sf-options-controls"), controls, ChildOf(made.button))).id();
    let arrow = |commands: &mut Commands, name: &'static str, text: &String, part: OptionsPart| {
        let (arrow, _) = spawn_button(commands, Some(controls), name, text, colors);
        let node = Node { width: text_px(ARROW_WIDTH), flex_shrink: 0.0, justify_content: JustifyContent::Center, padding: UiRect::vertical(text_px(GAP[0])), ..Node::default() };
        commands.entity(arrow).insert((node, part));
        arrow
    };
    let toggle = row.checked().is_some();
    let less = (!toggle).then(|| arrow(commands, "sf-options-less", &labels.prev, OptionsPart::Less(row.key.clone())));
    let slider = row.fraction().zip(row.slider()).map(|((current, max), widget)| {
        let bar = StatBar { current, max, kind: "setting".into() };
        let made = spawn_slider(commands, controls, ["sf-options-slider", "sf-options-thumb"], bar, widget, colors);
        commands.entity(made.0).insert(OptionsSlider(row.key.clone()));
        commands.entity(made.0).entry::<Node>().and_modify(|mut n| {
            (n.width, n.flex_grow, n.flex_basis, n.min_width) = (Val::Auto, 1.0, Val::Px(0.0), Val::Px(0.0));
        });
        made
    });
    // The value's room; a text longer than it starts at its left edge.
    let room = if matches!(row.kind, OptionKind::Choice(_)) {
        Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), min_width: Val::Px(0.0), overflow: Overflow::clip(), ..Node::default() }
    } else {
        Node { width: text_px(NUMBER_WIDTH), flex_shrink: 0.0, overflow: Overflow::clip(), ..Node::default() }
    };
    let right = if matches!(row.kind, OptionKind::Choice(_)) { Val::Auto } else { Val::Px(0.0) };
    let room = commands.spawn((part("sf-options-value-room"), room, Pickable::IGNORE, ChildOf(controls))).id();
    let node = Node { flex_shrink: 0.0, margin: UiRect { left: Val::Auto, right, ..UiRect::ZERO }, ..Node::default() };
    commands.entity(made.value).insert((node, TextLayout::no_wrap(), ChildOf(room)));
    let arrows = less.map(|less| [less, arrow(commands, "sf-options-more", &labels.next, OptionsPart::More(row.key.clone()))]);
    let checkbox = toggle.then(|| {
        let side = text_px(BOX_SIDE);
        // As far from the edge as an arrow's sign.
        let node = Node { width: side, height: side, border: UiRect::all(Val::Px(2.0)), flex_shrink: 0.0, margin: UiRect::right(text_px(GAP[1])), ..Node::default() };
        let look = (BorderColor::all(colors.text), BackgroundColor(colors.bar_track));
        commands.spawn((part("sf-options-check"), Checkbox, OptionsCheckbox(row.key.clone()), node, look, ChildOf(controls))).id()
    });
    (made.button, RowParts { value: Some(made.value), arrows, slider, checkbox })
}

/// The row widgets `sync_options` writes: bars, slider values, thumbs, checkbox states.
type RowWidgets<'w, 's> = (
    Query<'w, 's, &'static mut StatBar>,
    Query<'w, 's, &'static SliderValue>,
    // Slider thumbs and the question's overlay.
    Query<'w, 's, &'static mut Node>,
    Query<'w, 's, Has<Checked>, With<Checkbox>>,
);

/// What the name of an action's key is found by.
type KeyNames<'w> = (Option<Res<'w, UiKeymap>>, Option<Res<'w, InputMode>>, Option<Res<'w, GamepadFamily>>);

/// Run condition: a setting changed, or one is on trial (its seconds show).
pub(crate) fn store_moves(store: Option<Res<UiSettingsStore>>) -> bool {
    store.is_some_and(|s| s.is_changed() || s.0.trial_left().is_some())
}

/// Model and page → tabs, rows (keyed by setting key), values, and focus. Writes only what
/// changed.
#[allow(clippy::too_many_lines, clippy::too_many_arguments)]
pub(crate) fn sync_options(
    mut commands: Commands,
    stack: Res<ScreenStackRes>,
    colors: Res<ScreenColors>,
    labels: Res<ScreenLabels>,
    store: Option<Res<UiSettingsStore>>,
    mut screens: Query<(&UiScreenRoot, &mut OptionsScreen, &mut OptionsParts)>,
    (mut bars, sliders, mut nodes, checks): RowWidgets,
    mut focus: ResMut<InputFocus>,
    (keymap, device, family): KeyNames,
) {
    for (root, mut screen, mut parts) in &mut screens {
        let parts = &mut *parts;
        let colors = &*colors;
        let labels = &*labels;
        // The rows the store decides about, before the screen is compared with what it drew.
        if let Some(store) = store.as_ref()
            && (store.is_changed() || parts.seen.is_none())
            && screen.bypass_change_detection().model.follow(&store.0)
        {
            screen.set_changed();
        }
        let stale = parts
            .seen
            .as_ref()
            .is_none_or(|(page, model)| *page != screen.page || *model != screen.model);
        if stale {
            // A changed value may flip a row's conditions: re-apply them, keeping the page shown
            // (by id: a page before it may come or go). Change detection only when they did.
            let shown = screen.model.pages.get(screen.page).map(|p| p.id.clone());
            if screen.bypass_change_detection().model.refresh() {
                if let Some(at) =
                    shown.and_then(|id| screen.model.pages.iter().position(|p| p.id == id))
                {
                    screen.bypass_change_detection().page = at;
                }
                screen.set_changed();
            }
            if screen.page >= screen.model.pages.len() && !screen.model.pages.is_empty() {
                screen.page = screen.model.pages.len() - 1;
            }
            let model = &screen.model;
            let page = screen.page;
            let pages_changed = parts.seen.as_ref().is_none_or(|(_, m)| {
                m.pages.len() != model.pages.len()
                    || m.pages
                        .iter()
                        .zip(&model.pages)
                        .any(|(a, b)| a.label != b.label)
            });
            if pages_changed {
                parts.tabs.clear(&mut commands);
                parts.active_tab = None;
            }
            let line = parts.tabs.parent();
            parts
                .tabs
                .sync(&mut commands, 0..model.pages.len(), |commands, i| {
                    let tab = kit::tab(commands, line, "sf-options-tab", model.pages[*i].label.clone(), false, colors);
                    commands.entity(tab).insert(OptionsPart::Tab(*i));
                    tab
                });
            if parts.active_tab != Some(page) {
                for (i, tab) in parts.tabs.iter() {
                    commands.entity(tab).insert(kit::tab_class("sf-options-tab", *i == page));
                }
                parts.active_tab = Some(page);
            }

            let rows = model.pages.get(page).map_or(&[][..], |p| &p.rows[..]);
            let row_parts = &mut parts.row_parts;
            let list = parts.rows.parent();
            parts.rows.sync(
                &mut commands,
                rows.iter().flat_map(|r| {
                    let heading = model.heading(&r.key).map(|words| Line::Heading(r.key.clone(), words.to_owned()));
                    heading.into_iter().chain([Line::Row(r.key.clone())])
                }),
                |commands, line| {
                    let key = match line {
                        Line::Row(key) => key,
                        Line::Heading(key, words) => {
                            let heading = kit::group(commands, list, "sf-options-group", words.clone(), colors);
                            if rows.first().is_some_and(|r| r.key == *key) {
                                // The first line of the list stands as high as the description beside it.
                                commands.entity(heading).entry::<Node>().and_modify(|mut n| n.margin.top = Val::Px(0.0));
                            }
                            return heading;
                        }
                    };
                    let row = rows.iter().find(|r| r.key == *key).expect("synced key");
                    let (entity, made) = spawn_row(commands, list, row, labels, colors);
                    row_parts.insert(key.clone(), made);
                    entity
                },
            );
            parts
                .row_parts
                .retain(|k, _| rows.iter().any(|r| r.key == *k));
            parts.shown.retain(|k, _| rows.iter().any(|r| r.key == *k));
            for row in rows {
                let (Some(entity), Some(made)) = (
                    parts.rows.get(&Line::Row(row.key.clone())),
                    parts.row_parts.get(&row.key).copied(),
                ) else {
                    continue;
                };
                let text = row.value_text(labels);
                let flags = [row.enabled, row.staged()];
                let was = parts.shown.get(&row.key).cloned();
                if let Some(value) = made.value
                    && was.as_ref().map(|(t, _)| t) != Some(&text)
                {
                    commands.entity(value).insert(Text::new(text.clone()));
                }
                // The widgets follow the model (a step, a flip, an app's new model).
                if let (Some((slider, thumb)), Some((current, max)), Some((range, _, value))) =
                    (made.slider, row.fraction(), row.slider())
                {
                    if let Ok(mut b) = bars.get_mut(slider)
                        && (b.current, b.max) != (current, max)
                    {
                        b.current = current;
                        b.max = max;
                    }
                    if sliders.get(slider).ok() != Some(&value) {
                        commands.entity(slider).insert(value);
                    }
                    let left = thumb_left(range, value);
                    if let Ok(mut node) = nodes.get_mut(thumb)
                        && node.left != left
                    {
                        node.left = left;
                    }
                }
                if let (Some(checkbox), Some(on)) = (made.checkbox, row.checked())
                    && checks.get(checkbox).ok() != Some(on)
                {
                    if on {
                        commands.entity(checkbox).insert(Checked);
                    } else {
                        commands.entity(checkbox).remove::<Checked>();
                    }
                    commands.entity(checkbox).insert((
                        classes("sf-options-check", &[("checked", on)]),
                        BackgroundColor(if on { colors.text } else { colors.bar_track }),
                    ));
                }
                if was.as_ref().map(|(_, s)| *s) != Some(flags) {
                    set_disabled(&mut commands, entity, !row.enabled);
                    for widget in made.slider.map(|(s, _)| s).into_iter().chain(made.checkbox) {
                        set_disabled(&mut commands, widget, !row.enabled);
                    }
                    commands.entity(entity).insert(classes(
                        "sf-options-row",
                        &[
                            (role::ROW, true),
                            (row.kind_class(), true),
                            ("disabled", !row.enabled),
                            ("staged", row.staged()),
                        ],
                    ));
                    let color = if row.enabled {
                        colors.text
                    } else {
                        colors.muted
                    };
                    relabel(&mut commands, entity, row.label.clone(), color);
                    let staged = row.enabled && row.staged();
                    let color = if staged { colors.new } else { color };
                    if let Some(value) = made.value {
                        commands.entity(value).insert(TextColor(color));
                    }
                }
                parts.shown.insert(row.key.clone(), (text, flags));
            }
            parts.seen = Some((screen.page, screen.model.clone()));
        }

        let left = store.as_ref().and_then(|s| s.0.trial_left());
        if (left.is_some() || screen.asking.is_some()) && screen.bypass_change_detection().follow_trial(left) {
            screen.set_changed();
        }
        // Focus: a stop of the current page, else its home.
        if !screen.stops().contains(&screen.focus) {
            let home = screen.home();
            if screen.focus != home {
                screen.focus = home;
            }
        }
        let can_reset = screen.can_reset();
        if parts.reset_shown != Some(can_reset) {
            set_disabled(&mut commands, parts.reset, !can_reset);
            commands
                .entity(parts.reset)
                .insert(classes("sf-options-reset", &[(role::FRAMED, true), ("disabled", !can_reset)]));
            let color = if can_reset { colors.text } else { colors.muted };
            relabel(&mut commands, parts.reset, labels.reset_page.clone(), color);
            parts.reset_shown = Some(can_reset);
        }
        let staged = screen.can_apply();
        for button in parts.staged {
            if let Ok(mut node) = nodes.get_mut(button) {
                show(&mut node, staged);
            }
        }
        if staged {
            let key = crate::carry::glyphs(keymap.as_deref(), device.as_deref(), family.as_deref())(UiAction::Context1);
            if parts.key_shown != key {
                commands.entity(parts.apply_key).insert(Text::new(key.clone()));
                parts.key_shown = key;
            }
        }
        let [question, keep] = screen.questions(left, labels);
        parts
            .question
            .set(&mut commands, &mut nodes, question, colors);
        parts.keep.set(&mut commands, &mut nodes, keep, colors);
        // The pane: the hovered row, else the focused one.
        let pane = pane_text(screen.described(), labels);
        if parts.pane_shown.as_ref() != Some(&pane) {
            // Spawned empty and hidden, so "nothing shown yet" compares as all empty.
            let was = parts.pane_shown.take().unwrap_or_default();
            for ((entity, text), old) in parts.pane.texts().into_iter().zip(&pane).zip(&was) {
                if text == old {
                    continue;
                }
                if let Ok(mut node) = nodes.get_mut(entity) {
                    show(&mut node, !text.is_empty());
                }
                commands.entity(entity).insert(Text::new(text.clone()));
            }
            parts.pane_shown = Some(pane);
        }
        if !is_target(&stack, root) {
            continue;
        }
        if let Some(target) = parts.target(&screen)
            && focus.get() != Some(target)
        {
            focus.set(target, FocusCause::Navigated);
            // The heading over the first row takes no focus: it comes back with that row.
            let first = screen.rows().iter().find(|r| r.enabled);
            if first.is_some_and(|r| parts.row(&r.key) == Some(target)) {
                commands.entity(parts.rows.parent()).insert(ScrollPosition::default());
            }
        }
    }
}

impl OptionsScreen {
    /// What the buttons do now (`legend.rs`; checked against [`options_input`] and [`on_options_part`]).
    pub(crate) fn legend(&self, labels: &ScreenLabels, own: &LegendLabels) -> Words {
        let asking = self.asking.is_some();
        // A slider steps with left and right only.
        let picks = match &self.focus {
            OptionsFocus::Row(key) => self.rows().iter().any(|r| {
                r.key == *key && r.enabled && !matches!(r.kind, OptionKind::Int { .. } | OptionKind::Float { .. }) && r.stepped(1).is_some()
            }),
            OptionsFocus::Start => false,
            _ => true,
        };
        let pages = !asking && self.model.pages.len() > 1;
        let back = if self.asking_keep() {
            &labels.revert
        } else if asking {
            &labels.no
        } else {
            &labels.back
        };
        words([
            (picks, UiAction::Confirm, &own.select),
            (pages, UiAction::TabPrev, &own.previous),
            (pages, UiAction::TabNext, &own.next),
            (!asking && self.can_apply(), UiAction::Context1, &labels.apply),
            (true, UiAction::Back, back),
        ])
    }
}

/// Directions move the focus and change values; tabs switch pages; Back closes.
pub(crate) fn options_input(
    mut navs: MessageReader<UiNavEvent>,
    mut actions: MessageReader<UiActionEvent>,
    mut stack: ResMut<ScreenStackRes>,
    mut store: Option<ResMut<UiSettingsStore>>,
    mut screens: Query<(Entity, &UiScreenRoot, &mut OptionsScreen)>,
    mut out: MessageWriter<OptionsEvent>,
) {
    let navs: Vec<UiNavEvent> = navs.read().cloned().collect();
    let actions: Vec<UiActionEvent> = actions.read().cloned().collect();
    for (entity, root, mut screen) in &mut screens {
        for nav in navs.iter().filter(|n| n.screen == root.0) {
            // The question is modal: left and right pick an answer.
            if screen.asking.is_some() {
                let answer = match nav.direction {
                    CompassOctant::West => OptionsFocus::Confirm(0),
                    CompassOctant::East => OptionsFocus::Confirm(1),
                    _ => continue,
                };
                if screen.focus != answer {
                    screen.focus = answer;
                }
                continue;
            }
            match nav.direction {
                CompassOctant::North | CompassOctant::South => {
                    let next = screen.step(nav.direction == CompassOctant::South);
                    if next != screen.focus {
                        screen.focus = next;
                    }
                }
                CompassOctant::West | CompassOctant::East => {
                    let OptionsFocus::Row(key) = screen.focus.clone() else {
                        continue;
                    };
                    let direction = if nav.direction == CompassOctant::East {
                        1
                    } else {
                        -1
                    };
                    if let Some(change) = screen.change(&key, direction) {
                        out.write(OptionsEvent {
                            screen: entity,
                            change,
                        });
                    }
                }
                _ => {}
            }
        }
        for action in actions.iter().filter(|a| a.screen == root.0) {
            let pages = screen.model.pages.len();
            let change = match action.action {
                // Back answers no; nothing else reaches the screen under the question.
                UiAction::Back if screen.asking.is_some() => {
                    screen.answered(false, store.as_mut().map(|s| &mut s.0))
                }
                _ if screen.asking.is_some() => None,
                UiAction::TabNext | UiAction::TabPrev if pages > 1 => {
                    let delta = if action.action == UiAction::TabNext {
                        1
                    } else {
                        pages - 1
                    };
                    let page = (screen.page + delta) % pages;
                    screen.leave(Leaving::Page(page))
                }
                UiAction::Context1 => {
                    screen.apply(store.as_mut().map(|s| &mut s.0));
                    None
                }
                UiAction::Back => screen.leave(Leaving::Screen),
                _ => None,
            };
            send(change, (entity, root), &mut stack, &mut out);
        }
    }
}

/// Sends `change` of the screen `entity`; [`OptionsChange::Back`] also closes it.
fn send(
    change: Option<OptionsChange>,
    (entity, root): (Entity, &UiScreenRoot),
    stack: &mut ScreenStackRes,
    out: &mut MessageWriter<OptionsEvent>,
) {
    let Some(change) = change else { return };
    if change == OptionsChange::Back {
        stack.0.close(root.0.as_str());
    }
    out.write(OptionsEvent {
        screen: entity,
        change,
    });
}

/// Focus on a row of the current page, if it is enabled.
fn focus_row(screen: &mut OptionsScreen, key: &str) {
    let stop = OptionsFocus::Row(key.to_owned());
    if screen.stops().contains(&stop) {
        screen.focus = stop;
    }
}

/// A part activated (confirm, click): switch page, flip or cycle a row, step it or go back.
#[allow(clippy::too_many_arguments)]
pub(crate) fn on_options_part(
    activate: On<Activate>,
    kinds: Query<&OptionsPart>,
    parents: Query<&ChildOf>,
    roots: Query<&UiScreenRoot>,
    mut screens: Query<(&UiScreenRoot, &mut OptionsScreen)>,
    mut stack: ResMut<ScreenStackRes>,
    mut store: Option<ResMut<UiSettingsStore>>,
    mut out: MessageWriter<OptionsEvent>,
) {
    let Ok(kind) = kinds.get(activate.entity) else {
        return;
    };
    if !on_target(activate.entity, &parents, &roots, &stack) {
        return;
    }
    let Some(entity) = screen_of(activate.entity, &parents, |e| screens.contains(e)) else {
        return;
    };
    let Ok((root, mut screen)) = screens.get_mut(entity) else {
        return;
    };
    let change = match kind {
        OptionsPart::Yes | OptionsPart::No => {
            let yes = *kind == OptionsPart::Yes;
            screen.answered(yes, store.as_mut().map(|s| &mut s.0))
        }
        // The question is modal.
        _ if screen.asking.is_some() => None,
        OptionsPart::Apply => {
            screen.apply(store.as_mut().map(|s| &mut s.0));
            None
        }
        OptionsPart::Revert => {
            screen.revert();
            None
        }
        OptionsPart::ResetPage => {
            screen.ask_reset();
            None
        }
        OptionsPart::Tab(page) => {
            if *page == screen.page {
                None
            } else {
                screen.leave(Leaving::Page(*page))
            }
        }
        OptionsPart::Row(key) => {
            focus_row(&mut screen, key);
            // Confirm flips a toggle and cycles a choice; a slider steps with the arrows.
            let row = screen.rows().iter().find(|r| r.key == *key && r.enabled);
            match row.map(|r| &r.kind) {
                Some(OptionKind::Action) if key == sf_ui::KEYBINDS_KEY => Some(OptionsChange::OpenKeybinds),
                Some(OptionKind::Action) => Some(OptionsChange::Activate(key.clone())),
                Some(OptionKind::Toggle | OptionKind::Choice(_)) => screen.change(key, 1),
                _ => None,
            }
        }
        OptionsPart::Less(key) => {
            focus_row(&mut screen, key);
            screen.change(key, -1)
        }
        OptionsPart::More(key) => {
            focus_row(&mut screen, key);
            screen.change(key, 1)
        }
        OptionsPart::Back => screen.leave(Leaving::Screen),
    };
    send(change, (entity, root), &mut stack, &mut out);
}

/// The pointer entered a row (or a part of it, from outside the row): the pane shows that row,
/// the focus stays.
pub(crate) fn on_options_enter(
    enter: On<PointerEnter>,
    kinds: Query<&OptionsPart>,
    parents: Query<&ChildOf>,
    roots: Query<&UiScreenRoot>,
    stack: Res<ScreenStackRes>,
    mut screens: Query<&mut OptionsScreen>,
) {
    let Ok(OptionsPart::Row(key)) = kinds.get(enter.entity) else {
        return;
    };
    if !on_target(enter.entity, &parents, &roots, &stack) {
        return;
    }
    let Some(root) = screen_of(enter.entity, &parents, |e| screens.contains(e)) else {
        return;
    };
    if let Ok(mut screen) = screens.get_mut(root)
        && screen.hovered() != Some(key.as_str())
    {
        screen.set_hovered(Some(key.clone()));
    }
}

/// The pointer left a row and its parts: the pane falls back to the focused row.
pub(crate) fn on_options_leave(
    leave: On<PointerLeave>,
    kinds: Query<&OptionsPart>,
    parents: Query<&ChildOf>,
    mut screens: Query<&mut OptionsScreen>,
) {
    let Ok(OptionsPart::Row(key)) = kinds.get(leave.entity) else {
        return;
    };
    let Some(root) = screen_of(leave.entity, &parents, |e| screens.contains(e)) else {
        return;
    };
    if let Ok(mut screen) = screens.get_mut(root)
        && screen.hovered() == Some(key.as_str())
    {
        screen.set_hovered(None);
    }
}

/// A slider dragged or its track clicked: snap to the row's step grid, show it and send it
/// (a disabled row ignores it; `InteractionDisabled` already stops the widget's own input).
#[allow(clippy::too_many_arguments)]
pub(crate) fn on_options_slider(
    change: On<ValueChange<f32>>,
    sliders: Query<&OptionsSlider>,
    parents: Query<&ChildOf>,
    roots: Query<&UiScreenRoot>,
    stack: Res<ScreenStackRes>,
    mut screens: Query<&mut OptionsScreen>,
    mut commands: Commands,
    mut out: MessageWriter<OptionsEvent>,
) {
    let Ok(OptionsSlider(key)) = sliders.get(change.source) else {
        return;
    };
    if !on_target(change.source, &parents, &roots, &stack) {
        return;
    }
    let Some(entity) = screen_of(change.source, &parents, |e| screens.contains(e)) else {
        return;
    };
    let Ok(mut screen) = screens.get_mut(entity) else {
        return;
    };
    let Some(row) = screen.rows().iter().find(|r| r.key == *key && r.enabled) else {
        return;
    };
    let Some(value) = row.snapped(f64::from(change.value)) else {
        return;
    };
    focus_row(&mut screen, key);
    let set = screen.set(key, value);
    // At once, not at the next sync: a drag starts from the widget's value.
    if let Some((_, _, value)) = screen.model.row(key).and_then(OptionRow::slider) {
        commands.entity(change.source).insert(value);
    }
    if let Some(change) = set {
        out.write(OptionsEvent {
            screen: entity,
            change,
        });
    }
}

/// A checkbox clicked: flip the row and send it (the sync checks the box).
pub(crate) fn on_options_checkbox(
    change: On<ValueChange<bool>>,
    checkboxes: Query<&OptionsCheckbox>,
    parents: Query<&ChildOf>,
    roots: Query<&UiScreenRoot>,
    stack: Res<ScreenStackRes>,
    mut screens: Query<&mut OptionsScreen>,
    mut out: MessageWriter<OptionsEvent>,
) {
    let Ok(OptionsCheckbox(key)) = checkboxes.get(change.source) else {
        return;
    };
    if !on_target(change.source, &parents, &roots, &stack) {
        return;
    }
    let Some(entity) = screen_of(change.source, &parents, |e| screens.contains(e)) else {
        return;
    };
    let Ok(mut screen) = screens.get_mut(entity) else {
        return;
    };
    focus_row(&mut screen, key);
    if let Some(change) = screen.set(key, SettingValue::Bool(change.value)) {
        out.write(OptionsEvent {
            screen: entity,
            change,
        });
    }
}
