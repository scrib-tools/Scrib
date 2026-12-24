//! Bevy plugin for the test scene kit (`sf_scenekit`). Spec: `superfargoth/docs/specs/test-scene-kit.md`.
//!
//! - **[`ActiveKit`]**: the running scene's controls (the game inserts it from the scene's
//!   `.kit.ron`); its rows bind tunables by name or actions the scene's code registers
//!   ([`KitAppExt::kit_action`], [`KitAppExt::kit_value`]).
//! - **The panel** ([`panel`]): right-docked, one tab per section plus Checks and any
//!   [`ExternalTabs`] (a game's Features tab), built from the rows when opened and despawned when
//!   closed. Rows read the live value every frame and write only on change; a drag is never pulled
//!   back.
//! - **Open / close** ([`set_open`]): the `scenekit.open_key` chord (Ctrl+Backspace), the pad's
//!   L3+R3, Esc to close. Open, the player's controls pause through the game's [`ControlsPause`]
//!   seam and the cursor is freed; the world keeps running (owner 2026-12-01) unless the kit asks
//!   `pause_world`. Closed, both come back as they were.
//! - **One way to act** ([`press`]): a panel click, a quick key (`Alt+1..9`, panel closed) and the
//!   BRP method `sf.scenekit/press` all go through it; each change posts the toast
//!   (`<label>: <old> -> <new>`, or the action's own message) for `scenekit.toast_s` and logs
//!   `[kit] ...`.
//! - **The scene line** (top-left, one line): title, the open chord, the quick keys, the last
//!   confirmation ([`sf_scenekit::scene_line`]).

mod checks;
mod input;
mod panel;
#[cfg(feature = "remote")]
mod remote;

#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::sync::Arc;

use bevy_app::prelude::*;
use bevy_color::{Alpha, Color, Srgba};
use bevy_ecs::prelude::*;
use bevy_log::info;
use bevy_text::{TextColor, TextFont, TextLayout};
use bevy_time::{Real, Time, Virtual};
use bevy_ui::prelude::*;
use bevy_window::{CursorGrabMode, CursorOptions, PrimaryWindow, Window};
use sf_scenekit::{Bind, Kit, KitValue, Row, format_change, scene_line};
use sf_tunables_bevy::{SetBy, Tunables, TunablesAppExt};

pub use checks::{KitNoteText, VerdictFile, answer, save_note};
pub use panel::{KitOptionsLine, KitButton, KitPanelRoot, KitRowNode, KitSlider, KitValueText};
pub use input::{chord, key_code};
pub use sf_scenekit;

/// The running scene's controls and name.
#[derive(Resource, Clone, Debug)]
pub struct ActiveKit {
    /// The scene's name (`scene-verdicts.toml` rows).
    pub scene: String,
    pub kit: Kit,
}

/// A scene action: what a row's change does and the confirmation it answers.
pub type ApplyFn = Arc<dyn Fn(&mut World, Option<KitValue>) -> String + Send + Sync>;
/// What a row bound to an action shows now.
pub type ReadFn = Arc<dyn Fn(&World) -> Option<KitValue> + Send + Sync>;
/// The options a choice row takes from the scene at run time (`options_from`).
pub type OptionsFn = Arc<dyn Fn(&World) -> Vec<String> + Send + Sync>;

/// The actions the scene's code registered, by id.
#[derive(Resource, Default, Clone)]
pub struct KitActions {
    apply: HashMap<String, ApplyFn>,
    read: HashMap<String, ReadFn>,
    options: HashMap<String, OptionsFn>,
}

impl KitActions {
    /// An action or a value of this id exists.
    pub fn has(&self, id: &str) -> bool {
        self.apply.contains_key(id) || self.read.contains_key(id)
    }

    /// An option provider of this id exists.
    pub fn has_options(&self, id: &str) -> bool {
        self.options.contains_key(id)
    }
}

/// Registering a scene's actions.
pub trait KitAppExt {
    /// `apply(world, value)` runs when the row bound to `id` changes (`value`: the toggle's new
    /// state, the choice's index, the slider's number; `None` for a button, or for a switch
    /// without a [`KitAppExt::kit_value`]) and returns the confirmation.
    fn kit_action(&mut self, id: &str, apply: impl Fn(&mut World, Option<KitValue>) -> String + Send + Sync + 'static) -> &mut Self;
    /// What the rows bound to `id` show (a readout's text, a switch's state).
    fn kit_value(&mut self, id: &str, read: impl Fn(&World) -> Option<KitValue> + Send + Sync + 'static) -> &mut Self;
    /// The options of the choice rows whose `options_from` is `id`, read while the panel is open (a list that changes
    /// rebuilds it); a press carries the index into this list.
    fn kit_options(&mut self, id: &str, options: impl Fn(&World) -> Vec<String> + Send + Sync + 'static) -> &mut Self;
}

impl KitAppExt for App {
    fn kit_action(&mut self, id: &str, apply: impl Fn(&mut World, Option<KitValue>) -> String + Send + Sync + 'static) -> &mut Self {
        self.world_mut().get_resource_or_init::<KitActions>().apply.insert(id.to_owned(), Arc::new(apply));
        self
    }

    fn kit_value(&mut self, id: &str, read: impl Fn(&World) -> Option<KitValue> + Send + Sync + 'static) -> &mut Self {
        self.world_mut().get_resource_or_init::<KitActions>().read.insert(id.to_owned(), Arc::new(read));
        self
    }

    fn kit_options(&mut self, id: &str, options: impl Fn(&World) -> Vec<String> + Send + Sync + 'static) -> &mut Self {
        self.world_mut().get_resource_or_init::<KitActions>().options.insert(id.to_owned(), Arc::new(options));
        self
    }
}

/// The game's player-controls pause (a game's `PlayerMode::paused`): read and set, so an open
/// panel suspends play and a close restores what was there.
#[derive(Resource, Clone, Copy)]
pub struct ControlsPause {
    pub get: fn(&World) -> Option<bool>,
    pub set: fn(&mut World, bool),
    /// Whether a menu of the game has the controls paused now. It can end under an open panel.
    pub menu: fn(&World) -> bool,
}

/// Whether the controls stay paused once a panel closes that found them `was` paused, with a menu open then (`menu_then`) or
/// now (`menu_now`): a menu's pause ends with the menu, any other pause that was there stays.
pub fn paused_after(was: bool, menu_then: bool, menu_now: bool) -> bool {
    menu_now || (was && !menu_then)
}

/// Tabs another plugin fills (a game's Features tab): the panel spawns a [`KitTabBody`] for the
/// selected one and the owner of the tab spawns its rows under it.
#[derive(Resource, Default, Clone, Debug)]
pub struct ExternalTabs(pub Vec<String>);

/// The body node of an external tab while it is shown.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct KitTabBody(pub String);

/// The panel's state.
#[derive(Resource, Default, Debug)]
pub struct KitPanel {
    pub open: bool,
    /// The selected tab (index into [`tabs`]).
    pub tab: usize,
    /// Bumped to rebuild the open panel (a tab click, a reset).
    pub generation: u64,
    saved_paused: Option<bool>,
    /// A menu was open when the panel opened.
    menu_then: bool,
    saved_cursor: Option<(bool, CursorGrabMode)>,
    paused_world: bool,
}

/// One panel tab.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Tab {
    Section(usize),
    Checks,
    External(String),
}

impl Tab {
    pub fn name(&self, kit: Option<&Kit>) -> String {
        match self {
            Self::Section(i) => kit.and_then(|k| k.sections.get(*i)).map_or_else(String::new, |s| s.name.clone()),
            Self::Checks => "Checks".to_owned(),
            Self::External(name) => name.clone(),
        }
    }
}

/// The open panel's tabs: the kit's sections, Checks (when it has checks), then external tabs.
pub fn tabs(world: &World) -> Vec<Tab> {
    let kit = world.get_resource::<ActiveKit>().map(|k| &k.kit);
    let mut tabs: Vec<Tab> = (0..kit.map_or(0, |k| k.sections.len())).map(Tab::Section).collect();
    if kit.is_some_and(|k| !k.checks.is_empty()) {
        tabs.push(Tab::Checks);
    }
    if let Some(ext) = world.get_resource::<ExternalTabs>() {
        tabs.extend(ext.0.iter().cloned().map(Tab::External));
    }
    tabs
}

/// The last confirmation and when it was posted.
#[derive(Resource, Default, Debug, Clone)]
pub struct KitToast {
    pub text: String,
    pub at: Option<f32>,
}

impl KitToast {
    pub fn show(&mut self, text: String, now: f32) {
        info!("[kit] {text}");
        self.text = text;
        self.at = Some(now);
    }
}

/// The kit's look, read from its tunables when the panel is built.
#[derive(Clone, Copy, Debug)]
pub struct Look {
    pub font: f32,
    pub width: f32,
    pub bg: Color,
    pub text: Color,
    pub dim: Color,
    pub accent: Color,
    pub button: Color,
}

impl Look {
    pub fn read(world: &World) -> Self {
        Self::from_tunables(world.get_resource::<Tunables>())
    }

    #[allow(clippy::many_single_char_names)]
    pub fn from_tunables(t: Option<&Tunables>) -> Self {
        let f = |d: &sf_tunables_bevy::Def<f32>| t.and_then(|t| t.id_of(d).ok().map(|id| t.read(id))).unwrap_or(d.default_value());
        let c = |d: &sf_tunables_bevy::Def<[f32; 3]>| {
            let [r, g, b] = t.and_then(|t| t.id_of(d).ok().map(|id| t.read(id))).unwrap_or(d.default_value());
            Color::Srgba(Srgba::new(r, g, b, 1.0))
        };
        Self {
            font: f(&sf_scenekit::FONT_PX),
            width: f(&sf_scenekit::PANEL_WIDTH_PX),
            bg: c(&sf_scenekit::BG).with_alpha(f(&sf_scenekit::BG_ALPHA)),
            text: c(&sf_scenekit::TEXT),
            dim: c(&sf_scenekit::DIM),
            accent: c(&sf_scenekit::ACCENT),
            button: c(&sf_scenekit::BUTTON),
        }
    }
}

/// The scene line's text node.
#[derive(Component)]
pub struct KitLineText;

/// The toast's text node.
#[derive(Component)]
pub struct KitToastText;

/// The kit: panel, chord, toast, scene line, BRP. Add it in interactive runs; a scene inserts its
/// [`ActiveKit`].
pub struct ScenekitPlugin;

impl Plugin for ScenekitPlugin {
    fn build(&self, app: &mut App) {
        app.register_tunables(sf_scenekit::TUNABLES);
        if !app.is_plugin_added::<bevy_ui_widgets::SliderPlugin>() {
            app.add_plugins(bevy_ui_widgets::SliderPlugin);
        }
        if !app.is_plugin_added::<bevy_ui_widgets::ButtonPlugin>() {
            app.add_plugins(bevy_ui_widgets::ButtonPlugin);
        }
        app.add_message::<bevy_input::keyboard::KeyboardInput>()
            .init_resource::<KitPanel>()
            .init_resource::<KitActions>()
            .init_resource::<KitToast>()
            .init_resource::<ExternalTabs>()
            .init_resource::<VerdictFile>()
            .add_systems(PreUpdate, input::keys.after(bevy_input::InputSystems))
            .add_systems(Update, (checks::type_note, panel::rebuild, panel::sync, checks::sync_checks, line_and_toast).chain().in_set(KitSystems))
            .add_systems(PostStartup, report_bindings)
            .add_observer(panel::on_activate)
            .add_observer(panel::on_slider);
    }

    fn finish(&self, app: &mut App) {
        #[cfg(feature = "remote")]
        remote::register(app);
        #[cfg(not(feature = "remote"))]
        let _ = app;
    }
}

/// The kit's per-frame systems (panel, line, toast), for ordering.
#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub struct KitSystems;

/// The panel is open (scene systems that read the mouse or keys may skip on it).
pub fn panel_open(panel: Option<Res<KitPanel>>) -> bool {
    panel.is_some_and(|p| p.open)
}

/// A bound tunable or action that does not exist is reported once the plugins are in (a typo
/// would otherwise show a dead row): the kit's rows stay, the line names the error.
fn report_bindings(world: &mut World) {
    let Some(kit) = world.get_resource::<ActiveKit>() else { return };
    let tunables = world.get_resource::<Tunables>();
    let actions = world.get_resource::<KitActions>();
    let checked = kit.kit.check_bindings(|n| tunables.is_some_and(|t| t.id(n).is_some()), |a| actions.is_some_and(|x| x.has(a))).and_then(|()| kit.kit.check_options(|o| actions.is_some_and(|x| x.has_options(o))));
    if let Err(e) = checked {
        let now = world.resource::<Time<Real>>().elapsed_secs();
        world.resource_mut::<KitToast>().show(format!("kit error: {e}"), now);
    }
}

/// The row with a choice's provided options filled in (`options_from`); any other row as it is.
pub fn resolved(world: &World, row: &Row) -> Row {
    if let Row::Choice { options_from: Some(from), .. } = row
        && let Some(provide) = world.get_resource::<KitActions>().and_then(|a| a.options.get(from).cloned())
    {
        let mut row = row.clone();
        if let Row::Choice { options, .. } = &mut row {
            *options = provide(world);
        }
        return row;
    }
    row.clone()
}

/// The value a row shows now: its tunable's (as the row's kind reads it) or its action's.
#[allow(clippy::cast_precision_loss)] // a slider on an int tunable
pub fn current(world: &World, row: &Row) -> Option<KitValue> {
    let row = &resolved(world, row);
    match row.bind().ok()? {
        Bind::Tunable(name) => {
            let t = world.get_resource::<Tunables>()?;
            let id = t.id(name)?;
            let value = t.get(id);
            match row {
                Row::Slider { .. } => value.as_float().or_else(|| value.as_int().map(|i| i as f64)).map(KitValue::Float),
                Row::Toggle { .. } => value.as_bool().map(KitValue::Bool),
                Row::Choice { options, .. } => value.as_str().map(|s| options.iter().position(|o| o == s).map_or_else(|| KitValue::Text(s.to_owned()), KitValue::Index)),
                Row::Ab { a, b, .. } => {
                    let kind = t.var(id).kind();
                    [a, b].iter().position(|arm| kind.parse(&arm.value).is_ok_and(|v| v == *value)).map(KitValue::Index).or_else(|| Some(KitValue::Text(value.to_string())))
                }
                Row::Readout { .. } | Row::Button { .. } => Some(KitValue::Text(value.to_string())),
            }
        }
        Bind::Action(id) => world.get_resource::<KitActions>()?.read.get(id).cloned().and_then(|read| read(world)),
    }
}

/// The value a press without one gives: a switch flips, a choice and an A/B row step to the next.
fn next_value(row: &Row, now: Option<&KitValue>) -> Option<KitValue> {
    match (row, now) {
        (Row::Toggle { .. }, Some(KitValue::Bool(b))) => Some(KitValue::Bool(!b)),
        (Row::Choice { options, .. }, Some(KitValue::Index(i))) => Some(KitValue::Index((i + 1) % options.len())),
        (Row::Ab { .. }, Some(KitValue::Index(i))) => Some(KitValue::Index(1 - (i % 2))),
        (Row::Choice { .. }, Some(KitValue::Text(_))) | (Row::Ab { .. }, _) => Some(KitValue::Index(0)),
        _ => None,
    }
}

/// Changes a row: the panel's clicks and drags, the quick keys and BRP all come here. A tunable
/// row writes the `Console` layer (never saved); an action row runs its action. Posts the toast
/// and returns the confirmation.
pub fn press(world: &mut World, row_id: &str, value: Option<KitValue>) -> Result<String, String> {
    let row = world.get_resource::<ActiveKit>().ok_or("no scene kit")?.kit.row(row_id).cloned().ok_or_else(|| format!("no row {row_id:?}"))?;
    let row = resolved(world, &row);
    let old = current(world, &row);
    let value = value.or_else(|| next_value(&row, old.as_ref()));
    let message = match row.bind().map_err(|e| e.to_string())? {
        Bind::Tunable(name) => {
            let text = match (&row, &value) {
                (Row::Slider { .. }, Some(KitValue::Float(v))) => format!("{v}"),
                (Row::Toggle { .. }, Some(KitValue::Bool(b))) => b.to_string(),
                (Row::Choice { options, .. }, Some(KitValue::Index(i))) => options.get(*i).cloned().ok_or("no such option")?,
                (Row::Ab { a, b, .. }, Some(KitValue::Index(i))) => (if *i == 0 { a } else { b }).value.clone(),
                (_, Some(KitValue::Text(t))) => t.clone(),
                _ => return Err(format!("row {row_id:?} takes no {value:?}")),
            };
            let mut t = world.get_resource_mut::<Tunables>().ok_or("no tunables")?;
            let id = t.id(name).ok_or_else(|| format!("no tunable {name}"))?;
            t.set_text_by(id, &text, SetBy::Console)?;
            let new = current(world, &row);
            let show = |v: Option<&KitValue>| v.map_or_else(|| "-".to_owned(), |v| row.show(v));
            format_change(row.label(), &show(old.as_ref()), &show(new.as_ref()))
        }
        Bind::Action(id) => {
            let apply = world.get_resource::<KitActions>().and_then(|a| a.apply.get(id).cloned()).ok_or_else(|| format!("no action {id:?}"))?;
            let message = apply(world, value);
            if message.is_empty() {
                let new = current(world, &row);
                let show = |v: Option<&KitValue>| v.map_or_else(|| "-".to_owned(), |v| row.show(v));
                format_change(row.label(), &show(old.as_ref()), &show(new.as_ref()))
            } else {
                message
            }
        }
    };
    let now = world.get_resource::<Time<Real>>().map_or(0.0, Time::elapsed_secs);
    world.resource_mut::<KitToast>().show(message.clone(), now);
    Ok(message)
}

/// A BRP or console value for `row`: `null` / absent = the press without a value, a bool, a
/// number (an option or arm index on a choice or A/B row), a text.
pub fn value_from_json(world: &World, row: &str, value: Option<&serde_json::Value>) -> Result<Option<KitValue>, String> {
    use serde_json::Value as J;
    let indexed = world.get_resource::<ActiveKit>().and_then(|k| k.kit.row(row)).is_some_and(|r| matches!(r, Row::Choice { .. } | Row::Ab { .. }));
    Ok(match value {
        None | Some(J::Null) => None,
        Some(J::Bool(b)) => Some(KitValue::Bool(*b)),
        Some(J::Number(n)) if indexed => Some(KitValue::Index(n.as_u64().ok_or("an index must be a whole number")?.try_into().map_err(|_| "index too large")?)),
        Some(J::Number(n)) => Some(KitValue::Float(n.as_f64().ok_or("not a number")?)),
        Some(J::String(s)) => Some(KitValue::Text(s.clone())),
        Some(_) => return Err("\"value\" must be a bool, number, text or null".to_owned()),
    })
}

/// Peels the `Console` layer of a section's tunables (back to the preset and mod values).
pub fn reset_section(world: &mut World, section: usize) -> String {
    let Some(kit) = world.get_resource::<ActiveKit>() else { return String::new() };
    let Some(s) = kit.kit.sections.get(section) else { return String::new() };
    let names: Vec<String> = s.rows.iter().filter_map(|r| match r.bind() {
        Ok(Bind::Tunable(t)) => Some(t.to_owned()),
        _ => None,
    }).collect();
    let message = format!("{}: reset", s.name);
    if let Some(mut t) = world.get_resource_mut::<Tunables>() {
        for name in &names {
            if let Some(id) = t.id(name) {
                t.clear(id, SetBy::Console);
            }
        }
    }
    let now = world.get_resource::<Time<Real>>().map_or(0.0, Time::elapsed_secs);
    world.resource_mut::<KitToast>().show(message.clone(), now);
    message
}

/// Opens or closes the panel. Opening pauses the player's controls ([`ControlsPause`]), frees the
/// cursor and, for a `pause_world` kit, stops virtual time; closing restores each as it was.
/// A run without the panel (`--screenshot`, benchmarks) ignores the call.
pub fn set_open(world: &mut World, open: bool) {
    if world.get_resource::<KitPanel>().is_none_or(|p| p.open == open) {
        return;
    }
    let hook = world.get_resource::<ControlsPause>().copied();
    let kit_pauses = world.get_resource::<ActiveKit>().is_some_and(|k| k.kit.pause_world);
    let mut cursor = world.query_filtered::<&mut CursorOptions, With<PrimaryWindow>>();
    if open {
        let saved_paused = hook.and_then(|h| (h.get)(world));
        let menu_then = hook.is_some_and(|h| (h.menu)(world));
        if let Some(h) = hook {
            (h.set)(world, true);
        }
        let saved_cursor = cursor.single_mut(world).ok().map(|mut c| {
            let saved = (c.visible, c.grab_mode);
            c.visible = true;
            c.grab_mode = CursorGrabMode::None;
            saved
        });
        let paused_world = kit_pauses
            && world.get_resource_mut::<Time<Virtual>>().is_some_and(|mut t| {
                let was = t.is_paused();
                t.pause();
                !was
            });
        let mut panel = world.resource_mut::<KitPanel>();
        panel.open = true;
        panel.saved_paused = saved_paused;
        panel.menu_then = menu_then;
        panel.saved_cursor = saved_cursor;
        panel.paused_world = paused_world;
        info!("[kit] panel open");
    } else {
        let (saved_paused, menu_then, saved_cursor, paused_world) = {
            let mut panel = world.resource_mut::<KitPanel>();
            panel.open = false;
            (panel.saved_paused.take(), panel.menu_then, panel.saved_cursor.take(), std::mem::take(&mut panel.paused_world))
        };
        if let (Some(h), Some(p)) = (hook, saved_paused) {
            let menu_now = (h.menu)(world);
            (h.set)(world, paused_after(p, menu_then, menu_now));
        }
        if let (Some((visible, grab)), Ok(mut c)) = (saved_cursor, cursor.single_mut(world)) {
            c.visible = visible;
            c.grab_mode = grab;
        }
        if paused_world && let Some(mut t) = world.get_resource_mut::<Time<Virtual>>() {
            t.unpause();
        }
        info!("[kit] panel closed");
    }
}

/// Opens the panel on the tab named `name` (a game's Ctrl+F3 opens it on Features).
pub fn open_on(world: &mut World, name: &str) {
    let tabs = tabs(world);
    let kit = world.get_resource::<ActiveKit>().map(|k| k.kit.clone());
    if let Some(i) = tabs.iter().position(|t| t.name(kit.as_ref()) == name) {
        let mut panel = world.resource_mut::<KitPanel>();
        panel.tab = i;
        panel.generation += 1;
    }
    set_open(world, true);
}

/// A quick key's label on the scene line: an A/B row names its live arm (`Sky light: on`), so the one line says which
/// side is showing without a press; every other row keeps its label.
fn live_label(row: &Row, tunables: Option<&Tunables>) -> String {
    if let (Row::Ab { label, tunable, a, b, .. }, Some(t)) = (row, tunables)
        && let Some(id) = t.id(tunable)
    {
        let (value, kind) = (t.get(id), t.var(id).kind());
        if let Some(arm) = [a, b].into_iter().find(|arm| kind.parse(&arm.value).is_ok_and(|v| v == *value)) {
            return format!("{label}: {}", arm.label);
        }
    }
    row.label().to_owned()
}

/// Spawns the scene line and the toast once a kit is there; rewrites them on change; the toast
/// clears after `scenekit.toast_s`.
#[allow(clippy::needless_pass_by_value, clippy::type_complexity, clippy::too_many_arguments)] // system parameters
fn line_and_toast(
    mut commands: Commands,
    kit: Option<Res<ActiveKit>>,
    toast: Res<KitToast>,
    real: Res<Time<Real>>,
    tunables: Option<Res<Tunables>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut line: Query<&mut Text, (With<KitLineText>, Without<KitToastText>)>,
    mut toast_text: Query<(&mut Text, &mut Node), (With<KitToastText>, Without<KitLineText>)>,
    mut spawned: Local<bool>,
) {
    let Some(kit) = kit else { return };
    let tunable = |d: &sf_tunables_bevy::Def<f32>| tunables.as_ref().and_then(|t| t.id_of(d).ok().map(|id| t.read(id))).unwrap_or(d.default_value());
    let (font, toast_s, glyph) = (tunable(&sf_scenekit::FONT_PX), tunable(&sf_scenekit::TOAST_S), tunable(&sf_scenekit::GLYPH_RATIO));
    if !*spawned {
        *spawned = true;
        let bg = tunables.as_ref().map_or(Color::srgba(0.0, 0.0, 0.0, 0.72), |t| {
            let [r, g, b] = t.id_of(&sf_scenekit::BG).map_or(sf_scenekit::BG.default_value(), |id| t.read(id));
            Color::srgba(r, g, b, tunable(&sf_scenekit::BG_ALPHA))
        });
        let text = Color::srgb(0.95, 0.95, 0.85);
        commands.spawn((
            KitLineText,
            Text::new(""),
            TextFont::from_font_size(font),
            TextColor(text),
            TextLayout { linebreak: bevy_text::LineBreak::NoWrap, ..TextLayout::default() },
            BackgroundColor(bg),
            Node { position_type: PositionType::Absolute, top: Val::Px(6.0), left: Val::Px(6.0), padding: UiRect::all(Val::Px(4.0)), ..Node::default() },
        ));
        commands
            .spawn(Node { position_type: PositionType::Absolute, bottom: Val::Px(48.0), left: Val::Px(0.0), right: Val::Px(0.0), justify_content: JustifyContent::Center, ..Node::default() })
            .with_child((
                KitToastText,
                Text::new(""),
                TextFont::from_font_size(font * 1.15),
                TextColor(text),
                BackgroundColor(bg),
                Node { padding: UiRect::axes(Val::Px(10.0), Val::Px(4.0)), display: Display::None, ..Node::default() },
            ));
        return;
    }
    let showing = toast.at.is_some_and(|at| real.elapsed_secs() - at < toast_s);
    let width = windows.single().map_or(2560.0, Window::width);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let max_chars = (width / (font * glyph).max(1.0)) as usize;
    let quick: Vec<(sf_scenekit::QuickKey, String)> = kit.kit.quick_keys().into_iter().map(|(k, r)| (k, live_label(r, tunables.as_deref()))).collect();
    let quick: Vec<(sf_scenekit::QuickKey, &str)> = quick.iter().map(|(k, l)| (*k, l.as_str())).collect();
    let open = tunables.as_ref().and_then(|t| t.id_of(&sf_scenekit::OPEN_KEY).ok().map(|id| t.read(id).to_owned())).unwrap_or_else(|| sf_scenekit::OPEN_KEY.default_value().to_owned());
    let open = sf_scenekit::Chord::parse(&open).map_or(open, |c| c.label());
    let s = scene_line(&kit.kit.title, &open, &quick, showing.then_some(toast.text.as_str()), max_chars);
    for mut t in &mut line {
        if t.0 != s {
            t.0.clone_from(&s);
        }
    }
    for (mut t, mut node) in &mut toast_text {
        let (text, display) = if showing { (toast.text.as_str(), Display::Flex) } else { ("", Display::None) };
        if t.0 != text {
            text.clone_into(&mut t.0);
        }
        if node.display != display {
            node.display = display;
        }
    }
}
