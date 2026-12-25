//! The HUD's edit mode (ui.md "HUD layout"): a full screen over the HUD itself, which the app keeps in view. A box stands
//! round every part (`ui.hud_part` record), named, as large as the part is drawn, or as its `sample` while it shows nothing,
//! so a hidden or an empty part is found as well. A panel in the middle of the edge away from the picked part has a row per thing
//! to change; it makes room while a part is moved.
//!
//! The HUD shows the draft at once ([`HudLayout::set_player`]); only Keep writes it. However else the screen goes (Back, a
//! load that clears the menus), the arrangement is again as the player found it ([`on_hud_edit_gone`]).
//!
//! Keys and pad, existing actions only: up and down walk the rows, left and right change one, the tab actions pick the part,
//! confirm on the part's row takes hold of it and lets go, the directions then move it. Context 2 resets the part, the
//! view switch shows the grid, Back puts a held part back, else leaves and asks when something changed.
//!
//! Mouse: a press picks the part under the pointer (the smallest one), a drag moves it and lines it up with the safe edges, the
//! middle, the other parts and the grid while it shows ([`snapped`]), the wheel changes its size, a press beside the parts lets
//! go of a held one.

use std::collections::BTreeMap;

use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_color::Alpha;
use bevy_input::mouse::MouseScrollUnit;
use bevy_input_focus::{FocusCause, InputFocus};
use bevy_math::{CompassOctant, Rect, Vec2};
use bevy_picking::Pickable;
use bevy_picking::events::{PointerDrag, PointerDragEnd, PointerDragStart, PointerPress, PointerScroll};
use bevy_picking::pointer::PointerButton;
use bevy_ui::prelude::*;
use bevy_ui_widgets::Activate;
use sf_tunables_bevy::TunablesAppExt;
use sf_ui::hud_edit::{HUD_GRID, HUD_OPACITY_MIN, HUD_OPACITY_STEP, HUD_SCALE_MAX, HUD_SCALE_MIN, HUD_SCALE_STEP, HUD_SNAP, HUD_STEP, HUD_STEP_FAST, SnapAxis, snapped, stepped};
use sf_ui::hud_layout::{HUD_UNITS, HudPlace, HudShown};
use sf_ui::{HudEdit, HudLayoutDef, HudPartDef, Localizer};
use sf_ui_bevy::{
    GamepadFamily, HudBoxes, HudLayout, InputMode, ScreenStackRes, UiAction, UiActionEvent, UiHandlesBack, UiKeymap, UiLocalizer, UiNavEvent, UiOwnsFocus,
    UiProfile, UiScreenRoot, WHEEL_LINE,
};

use crate::inventory::InventoryGridStyle;
use crate::labels::ScreenLabels;
use crate::theme::name;
use crate::widgets::{Question, ScreenColors, classes, label, part, relabel, set_disabled, set_label, show, spawn_button, spawn_framed_button};
use crate::{on_target, screen_of};

/// The widths of a row's name and value.
const NAME_WIDTH: f32 = 180.0; // tunables: const (UI layout width, px)
const VALUE_WIDTH: f32 = 280.0; // tunables: const (UI layout width, px)

/// The screen's tunables, as the store has them.
#[derive(Resource, Clone, Debug, PartialEq)]
pub(crate) struct HudEditTuning {
    step: f32,
    step_fast: f32,
    scale: [f32; 3],
    opacity: [f32; 2],
    grid: f32,
    snap: f32,
}

impl Default for HudEditTuning {
    fn default() -> Self {
        Self {
            step: HUD_STEP.default_value(),
            step_fast: HUD_STEP_FAST.default_value(),
            scale: [HUD_SCALE_MIN.default_value(), HUD_SCALE_MAX.default_value(), HUD_SCALE_STEP.default_value()],
            opacity: [HUD_OPACITY_MIN.default_value(), HUD_OPACITY_STEP.default_value()],
            grid: HUD_GRID.default_value(),
            snap: HUD_SNAP.default_value(),
        }
    }
}

pub(crate) fn add_tuning(app: &mut bevy_app::App) {
    app.init_resource::<HudEditTuning>();
    let _ = app.add_tunable(&HUD_STEP).bind_resource(|t: &mut HudEditTuning, v| t.step = v);
    let _ = app.add_tunable(&HUD_STEP_FAST).bind_resource(|t: &mut HudEditTuning, v| t.step_fast = v);
    let _ = app.add_tunable(&HUD_SCALE_MIN).bind_resource(|t: &mut HudEditTuning, v| t.scale[0] = v);
    let _ = app.add_tunable(&HUD_SCALE_MAX).bind_resource(|t: &mut HudEditTuning, v| t.scale[1] = v);
    let _ = app.add_tunable(&HUD_SCALE_STEP).bind_resource(|t: &mut HudEditTuning, v| t.scale[2] = v);
    let _ = app.add_tunable(&HUD_OPACITY_MIN).bind_resource(|t: &mut HudEditTuning, v| t.opacity[0] = v);
    let _ = app.add_tunable(&HUD_OPACITY_STEP).bind_resource(|t: &mut HudEditTuning, v| t.opacity[1] = v);
    let _ = app.add_tunable(&HUD_GRID).bind_resource(|t: &mut HudEditTuning, v| t.grid = v);
    let _ = app.add_tunable(&HUD_SNAP).bind_resource(|t: &mut HudEditTuning, v| t.snap = v);
}

/// Where the focus can be.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HudEditStop {
    /// Which part; confirm takes hold of it.
    #[default]
    Part,
    Size,
    Opacity,
    Shown,
    ResetPart,
    ResetAll,
    Undo,
    Keep,
    Back,
    /// The answers of the question that is up.
    Yes,
    No,
}

/// The rows with a value, then the buttons, top to bottom.
const ROWS: [(HudEditStop, &str); 4] =
    [(HudEditStop::Part, "hud-edit-part"), (HudEditStop::Size, "hud-edit-size"), (HudEditStop::Opacity, "hud-edit-opacity"), (HudEditStop::Shown, "hud-edit-shown")];
const BUTTONS: [(HudEditStop, &str); 5] = [
    (HudEditStop::ResetPart, "hud-edit-reset"),
    (HudEditStop::ResetAll, "hud-edit-reset-all"),
    (HudEditStop::Undo, "hud-edit-undo"),
    (HudEditStop::Keep, "hud-edit-keep"),
    (HudEditStop::Back, "hud-edit-back"),
];

impl HudEditStop {
    fn has_value(self) -> bool {
        ROWS.iter().any(|(stop, _)| *stop == self)
    }
}

/// A question the screen asks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ask {
    ResetAll,
    Leave,
}

/// A box under the pressed pointer.
#[derive(Clone, Copy, Debug)]
struct Drag {
    /// The part's top left corner when it was pressed, in physical pixels.
    corner: Vec2,
    /// It went far enough to be a drag, not a press.
    moving: bool,
}

/// On a screen root: the edit mode.
#[derive(Component, Debug, Default)]
#[require(Node, UiOwnsFocus, UiHandlesBack)]
pub struct HudEditScreen {
    edit: HudEdit,
    /// The picked part's id.
    picked: String,
    focus: HudEditStop,
    /// The part follows the directions; the draft from before.
    held: Option<HudLayoutDef>,
    drag: Option<Drag>,
    /// Turned wheel notches that are no whole step yet.
    wheel: f32,
    asking: Option<Ask>,
    grid: bool,
    /// Keep could not write the file; said until the player does something else.
    not_written: bool,
    /// The arrangement stays as it is when the screen goes.
    kept: bool,
    /// Every part's box in UI pixels, and whether it shows something.
    boxes: BTreeMap<String, (Rect, bool)>,
}

impl HudEditScreen {
    /// The picked part's id.
    #[must_use]
    pub fn picked(&self) -> &str {
        &self.picked
    }

    #[must_use]
    pub fn focus(&self) -> HudEditStop {
        self.focus
    }

    /// The directions move the picked part.
    #[must_use]
    pub fn holds(&self) -> bool {
        self.held.is_some()
    }

    /// A question is up.
    #[must_use]
    pub fn asks(&self) -> bool {
        self.asking.is_some()
    }

    /// The box of the part `id`, in UI pixels.
    #[must_use]
    pub fn box_of(&self, id: &str) -> Option<Rect> {
        self.boxes.get(id).map(|b| b.0)
    }

    /// The stops in order, those that do something now.
    fn stops(&self, part: Option<&HudPartDef>) -> Vec<HudEditStop> {
        if self.asking.is_some() {
            return vec![HudEditStop::Yes, HudEditStop::No];
        }
        let does = |stop: &HudEditStop| match stop {
            HudEditStop::Size => part.is_some_and(|p| p.can_resize),
            HudEditStop::ResetPart => self.edit.draft().parts.contains_key(&self.picked),
            HudEditStop::ResetAll => !self.edit.draft().parts.is_empty(),
            HudEditStop::Undo => self.edit.can_undo(),
            _ => true,
        };
        ROWS.iter().chain(&BUTTONS).map(|(stop, _)| *stop).filter(does).collect()
    }

    fn ask(&mut self, ask: Ask) {
        self.asking = Some(ask);
        self.focus = HudEditStop::No;
    }
}

/// What a clickable part of the screen does.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum HudEditPart {
    Stop(HudEditStop),
    /// The arrows of a row.
    Less(HudEditStop),
    More(HudEditStop),
}

/// What acts on the screen's model and the HUD together.
#[derive(SystemParam)]
pub(crate) struct Editor<'w, 's> {
    layout: ResMut<'w, HudLayout>,
    boxes: HudBoxes<'w, 's>,
    tuning: Res<'w, HudEditTuning>,
    stack: ResMut<'w, ScreenStackRes>,
    profile: Option<Res<'w, UiProfile>>,
    ui_scale: Option<Res<'w, UiScale>>,
    targets: Query<'w, 's, &'static ComputedUiRenderTargetInfo>,
}

impl Editor<'_, '_> {
    fn part(&self, screen: &HudEditScreen) -> Option<&HudPartDef> {
        self.layout.parts().get(&screen.picked)
    }

    /// The draft on the HUD.
    fn show(&mut self, screen: &HudEditScreen) {
        if self.layout.player() != screen.edit.draft() {
            self.layout.set_player(screen.edit.draft().clone());
        }
    }

    fn change(&mut self, screen: &mut HudEditScreen, change: impl FnOnce(&mut HudPlace)) {
        let under = self.layout.place_without_player(&screen.picked);
        screen.edit.change(&screen.picked, &under, change);
        self.show(screen);
    }

    fn pick(&mut self, screen: &mut HudEditScreen, id: &str) {
        self.let_go(screen);
        if self.layout.parts().contains_key(id) {
            id.clone_into(&mut screen.picked);
        }
    }

    /// The part before or after the picked one, round the end.
    fn pick_next(&mut self, screen: &mut HudEditScreen, forward: bool) {
        let ids: Vec<&String> = self.layout.parts().keys().collect();
        let Some(at) = ids.iter().position(|id| **id == screen.picked) else { return };
        let next = ids[(at + if forward { 1 } else { ids.len() - 1 }) % ids.len()].clone();
        self.pick(screen, &next);
    }

    fn take_hold(&mut self, screen: &mut HudEditScreen) {
        if self.part(screen).is_some_and(|p| p.can_move) {
            screen.edit.mark();
            screen.held = Some(screen.edit.draft().clone());
        }
    }

    #[expect(clippy::unused_self, reason = "beside its pair")]
    fn let_go(&self, screen: &mut HudEditScreen) {
        (screen.held, screen.drag) = (None, None);
    }

    fn put_back(&mut self, screen: &mut HudEditScreen) {
        screen.drag = None;
        if let Some(before) = screen.held.take() {
            // More than one mark back when the wheel was turned meanwhile.
            while before != *screen.edit.draft() && screen.edit.undo() {}
            self.show(screen);
        }
    }

    /// The box of the picked part on the screen of `root`, in physical pixels.
    fn rect(&self, root: Entity, screen: &HudEditScreen) -> Option<Rect> {
        self.boxes.arranged(&screen.picked, &self.layout, self.targets.get(root).ok()?).map(|b| b.0)
    }

    /// The picked part with its top left corner at `corner` (physical pixels), kept on the screen: hung on the nearest anchor, so
    /// it stays by that edge on another screen.
    fn move_to(&mut self, root: Entity, screen: &mut HudEditScreen, corner: Vec2, size: Vec2) {
        let Ok(target) = self.targets.get(root) else { return };
        let on = self.layout.screen(target);
        if on.width <= 0.0 || on.height <= 0.0 {
            return;
        }
        let corner = corner.clamp(Vec2::ZERO, (Vec2::new(on.width, on.height) - size).max(Vec2::ZERO));
        let (anchor, (x, y)) = on.nearest_anchor(corner.into(), size.into());
        self.change(screen, |place| (place.anchor, place.offset) = (Some(anchor), Some((tenth(x), tenth(y)))));
    }

    /// The part the pointer took hold of, `distance` (window pixels) from where it was pressed.
    fn drag_to(&mut self, root: Entity, screen: &mut HudEditScreen, distance: Vec2, from: f32) {
        let (Some(drag), Some(rect), Ok(target)) = (screen.drag, self.rect(root, screen), self.targets.get(root).copied()) else { return };
        if !drag.moving {
            if distance.length() < from {
                return;
            }
            self.take_hold(screen);
            screen.drag = Some(Drag { moving: true, ..drag });
        }
        // The interface's own scale is in the target's, and not in the pointer's.
        let pixels = target.scale_factor() / self.ui_scale.as_ref().map_or(1.0, |s| s.0).max(f32::EPSILON);
        let corner = self.snap(screen, &target, drag.corner + distance * pixels, rect.size());
        self.move_to(root, screen, corner, rect.size());
    }

    /// `corner` of the picked part, `size` large, lined up with what is near.
    fn snap(&self, screen: &HudEditScreen, target: &ComputedUiRenderTargetInfo, corner: Vec2, size: Vec2) -> Vec2 {
        let on = self.layout.screen(target);
        let (within, grid) = (self.tuning.snap * on.unit(), screen.grid.then(|| self.tuning.grid.max(1.0) * on.unit()));
        let pixels = target.scale_factor();
        let others = screen.boxes.iter().filter(|(id, _)| **id != screen.picked).map(|(_, (rect, _))| (rect.min * pixels, rect.max * pixels));
        let (across, down): (Vec<_>, Vec<_>) = others.map(|(min, max)| ((min.x, max.x), (min.y, max.y))).unzip();
        Vec2::new(
            snapped(corner.x, size.x, within, &SnapAxis { length: on.width, safe: on.safe, others: &across, grid }),
            snapped(corner.y, size.y, within, &SnapAxis { length: on.height, safe: on.safe, others: &down, grid }),
        )
    }

    /// The held part one step on.
    fn step(&mut self, root: Entity, screen: &mut HudEditScreen, direction: CompassOctant, repeated: bool) {
        let (Some(rect), Ok(target)) = (self.rect(root, screen), self.targets.get(root)) else { return };
        let step = if repeated { self.tuning.step_fast } else { self.tuning.step };
        // At least a pixel, or a small screen would round the step away.
        let step = (step * self.layout.screen(target).unit()).max(1.0);
        self.move_to(root, screen, rect.min + towards(direction) * step, rect.size());
    }

    /// The value of a row a step up or down. A held direction is one change to undo.
    fn step_value(&mut self, screen: &mut HudEditScreen, row: HudEditStop, up: bool, repeated: bool) {
        if row == HudEditStop::Part {
            return self.pick_next(screen, up);
        }
        if !screen.stops(self.part(screen)).contains(&row) {
            return;
        }
        let place = self.layout.place(&screen.picked);
        let ([scale_min, scale_max, scale_step], [opacity_min, opacity_step]) = (self.tuning.scale, self.tuning.opacity);
        if !repeated {
            screen.edit.mark();
        }
        match row {
            HudEditStop::Size => {
                let percent = stepped(place.drawn_scale() * 100.0, up, scale_step, scale_min, scale_max);
                self.change(screen, |place| place.scale = Some(percent / 100.0));
            }
            HudEditStop::Opacity => {
                let percent = stepped(opacity(&place) * 100.0, up, opacity_step, opacity_min, 100.0);
                self.change(screen, |place| place.opacity = Some(percent / 100.0));
            }
            HudEditStop::Shown => {
                let shown = if hidden(&place) { HudShown::Auto } else { HudShown::Never };
                self.change(screen, |place| place.shown = Some(shown));
            }
            _ => {}
        }
    }

    /// A confirm or a click on `stop`.
    fn act(&mut self, id: &UiScreenRoot, screen: &mut HudEditScreen, stop: HudEditStop) {
        if !screen.stops(self.part(screen)).contains(&stop) {
            return;
        }
        if screen.focus != stop {
            screen.focus = stop;
        }
        match stop {
            HudEditStop::Part if screen.holds() => self.let_go(screen),
            HudEditStop::Part => self.take_hold(screen),
            HudEditStop::Shown => self.step_value(screen, stop, true, false),
            HudEditStop::Size | HudEditStop::Opacity => {}
            HudEditStop::ResetPart => self.reset(screen),
            HudEditStop::ResetAll => screen.ask(Ask::ResetAll),
            HudEditStop::Undo => {
                let _ = screen.edit.undo();
                self.show(screen);
            }
            HudEditStop::Keep => self.keep(id, screen),
            HudEditStop::Back => self.leave(id, screen),
            HudEditStop::Yes | HudEditStop::No => self.answer(id, screen, stop == HudEditStop::Yes),
        }
    }

    fn reset(&mut self, screen: &mut HudEditScreen) {
        self.let_go(screen);
        let id = screen.picked.clone();
        screen.edit.reset(&id);
        self.show(screen);
    }

    fn keep(&mut self, id: &UiScreenRoot, screen: &mut HudEditScreen) {
        let written = !screen.edit.changed() || self.layout.keep(screen.edit.draft().clone(), self.profile.as_deref()).is_ok();
        screen.not_written = !written;
        if written {
            screen.kept = true;
            self.stack.0.close(id.0.as_str());
        }
    }

    fn leave(&mut self, id: &UiScreenRoot, screen: &mut HudEditScreen) {
        if screen.edit.changed() {
            screen.ask(Ask::Leave);
        } else {
            self.stack.0.close(id.0.as_str());
        }
    }

    fn answer(&mut self, id: &UiScreenRoot, screen: &mut HudEditScreen, yes: bool) {
        match screen.asking.take() {
            // As it goes, the arrangement is put back.
            Some(Ask::Leave) if yes => _ = self.stack.0.close(id.0.as_str()),
            Some(Ask::Leave) => screen.focus = HudEditStop::Back,
            Some(Ask::ResetAll) => {
                screen.focus = HudEditStop::ResetAll;
                if yes {
                    screen.edit.reset_all();
                    self.show(screen);
                }
            }
            None => {}
        }
    }
}

/// An offset as the file has it: finer than a pixel on any screen, and still read easily.
fn tenth(offset: f32) -> f32 {
    (offset * 10.0).round() / 10.0
}

fn hidden(place: &HudPlace) -> bool {
    place.shown == Some(HudShown::Never)
}

/// How clear a part is while it shows.
fn opacity(place: &HudPlace) -> f32 {
    HudPlace { shown: None, ..*place }.drawn_opacity()
}

fn towards(direction: CompassOctant) -> Vec2 {
    match direction {
        CompassOctant::North => -Vec2::Y,
        CompassOctant::NorthEast => Vec2::new(1.0, -1.0),
        CompassOctant::East => Vec2::X,
        CompassOctant::SouthEast => Vec2::ONE,
        CompassOctant::South => Vec2::Y,
        CompassOctant::SouthWest => Vec2::new(-1.0, 1.0),
        CompassOctant::West => -Vec2::X,
        CompassOctant::NorthWest => -Vec2::ONE,
    }
}

pub(crate) fn hud_edit_input(
    mut navs: MessageReader<UiNavEvent>,
    mut actions: MessageReader<UiActionEvent>,
    mut editor: Editor,
    mut screens: Query<(Entity, &UiScreenRoot, &mut HudEditScreen)>,
) {
    if screens.is_empty() {
        navs.clear();
        actions.clear();
        return;
    }
    let navs: Vec<UiNavEvent> = navs.read().cloned().collect();
    let actions: Vec<UiActionEvent> = actions.read().cloned().collect();
    for (entity, root, mut screen) in &mut screens {
        let screen = &mut *screen;
        for nav in navs.iter().filter(|n| n.screen == root.0) {
            screen.not_written = false;
            if screen.holds() {
                editor.step(entity, screen, nav.direction, nav.repeated);
                continue;
            }
            let (sideways, on) = match nav.direction {
                CompassOctant::East => (true, true),
                CompassOctant::West => (true, false),
                CompassOctant::South => (false, true),
                CompassOctant::North => (false, false),
                _ => continue,
            };
            if sideways && screen.focus.has_value() {
                editor.step_value(screen, screen.focus, on, nav.repeated);
                continue;
            }
            // The buttons stand side by side, so left and right walk them too, but not into the rows.
            let stops = screen.stops(editor.part(screen));
            let at = stops.iter().position(|s| *s == screen.focus).unwrap_or(0);
            let next = stops[if on { (at + 1).min(stops.len() - 1) } else { at.saturating_sub(1) }];
            if !(sideways && next.has_value()) {
                screen.focus = next;
            }
        }
        for action in actions.iter().filter(|a| a.screen == root.0) {
            // Confirm may have been the Keep that failed, this same frame.
            screen.not_written &= action.action == UiAction::Confirm;
            match action.action {
                UiAction::Back if screen.asking.is_some() => editor.answer(root, screen, false),
                _ if screen.asking.is_some() => {}
                UiAction::Back if screen.holds() => editor.put_back(screen),
                UiAction::Back => editor.leave(root, screen),
                UiAction::TabPrev | UiAction::TabNext => editor.pick_next(screen, action.action == UiAction::TabNext),
                UiAction::Context2 => editor.reset(screen),
                UiAction::SwitchView => screen.grid = !screen.grid,
                _ => {}
            }
        }
    }
}

/// A part activated (confirm, click).
pub(crate) fn on_hud_edit_part(
    activate: On<Activate>,
    kinds: Query<&HudEditPart>,
    parents: Query<&ChildOf>,
    roots: Query<&UiScreenRoot>,
    mut editor: Editor,
    mut screens: Query<(&UiScreenRoot, &mut HudEditScreen)>,
) {
    let Ok(kind) = kinds.get(activate.entity) else { return };
    if !on_target(activate.entity, &parents, &roots, &editor.stack) {
        return;
    }
    let Some(Ok((root, mut screen))) = screen_of(activate.entity, &parents, |e| screens.contains(e)).map(|e| screens.get_mut(e)) else { return };
    let screen = &mut *screen;
    match *kind {
        HudEditPart::Stop(stop) => editor.act(root, screen, stop),
        HudEditPart::Less(row) | HudEditPart::More(row) if screen.asking.is_none() => {
            screen.focus = row;
            editor.step_value(screen, row, matches!(kind, HudEditPart::More(_)), false);
        }
        _ => {}
    }
}

/// The part whose box `entity` is, and its open screen; none while a question is up.
#[derive(SystemParam)]
pub(crate) struct Boxed<'w, 's> {
    boxes: Query<'w, 's, &'static HudEditBox>,
    parents: Query<'w, 's, &'static ChildOf>,
    roots: Query<'w, 's, &'static UiScreenRoot>,
}

impl Boxed<'_, '_> {
    fn of(&self, entity: Entity, editor: &Editor, screens: &Query<&mut HudEditScreen>) -> Option<(Entity, &str)> {
        let id = self.boxes.get(entity).ok()?;
        let root = screen_of(entity, &self.parents, |e| screens.contains(e))?;
        let open = on_target(entity, &self.parents, &self.roots, &editor.stack) && screens.get(root).is_ok_and(|s| s.asking.is_none());
        open.then_some((root, id.0.as_str()))
    }
}

/// A press on a part picks it, one beside the parts lets go of a held one.
pub(crate) fn on_hud_edit_press(
    mut press: On<PointerPress>,
    boxed: Boxed,
    nodes: Query<&HudEditNodes>,
    mut editor: Editor,
    mut screens: Query<&mut HudEditScreen>,
) {
    if press.button != PointerButton::Primary {
        return;
    }
    if let Some((root, id)) = boxed.of(press.entity, &editor, &screens) {
        press.propagate(false);
        let Ok(mut screen) = screens.get_mut(root) else { return };
        editor.pick(&mut screen, id);
        screen.not_written = false;
        // So that confirm takes hold of what was pressed.
        screen.focus = HudEditStop::Part;
    } else if let Ok(root) = boxed.parents.get(press.entity).map(ChildOf::parent)
        && nodes.get(root).is_ok_and(|n| n.stage == press.entity)
        && let Ok(mut screen) = screens.get_mut(root)
        && screen.holds()
    {
        editor.let_go(&mut screen);
    }
}

pub(crate) fn on_hud_edit_drag_start(start: On<PointerDragStart>, boxed: Boxed, editor: Editor, mut screens: Query<&mut HudEditScreen>) {
    let Some((root, id)) = boxed.of(start.entity, &editor, &screens).filter(|_| start.button == PointerButton::Primary) else { return };
    let Ok(mut screen) = screens.get_mut(root) else { return };
    if screen.picked == id && editor.part(&screen).is_some_and(|p| p.can_move) {
        screen.drag = editor.rect(root, &screen).map(|rect| Drag { corner: rect.min, moving: false });
    }
}

pub(crate) fn on_hud_edit_drag(drag: On<PointerDrag>, boxed: Boxed, style: Res<InventoryGridStyle>, mut editor: Editor, mut screens: Query<&mut HudEditScreen>) {
    let Some((root, id)) = boxed.of(drag.entity, &editor, &screens).filter(|_| drag.button == PointerButton::Primary) else { return };
    if let Ok(mut screen) = screens.get_mut(root)
        && screen.picked == id
    {
        editor.drag_to(root, &mut screen, drag.distance, style.drag_start);
    }
}

pub(crate) fn on_hud_edit_drag_end(end: On<PointerDragEnd>, boxed: Boxed, editor: Editor, mut screens: Query<&mut HudEditScreen>) {
    let Some((root, _)) = boxed.of(end.entity, &editor, &screens).filter(|_| end.button == PointerButton::Primary) else { return };
    if let Ok(mut screen) = screens.get_mut(root)
        && screen.drag.take().is_some_and(|d| d.moving)
    {
        editor.let_go(&mut screen);
    }
}

/// The wheel over a part: larger and smaller.
pub(crate) fn on_hud_edit_scroll(mut scroll: On<PointerScroll>, boxed: Boxed, mut editor: Editor, mut screens: Query<&mut HudEditScreen>) {
    let Some((root, id)) = boxed.of(scroll.entity, &editor, &screens) else { return };
    scroll.propagate(false);
    let Ok(mut screen) = screens.get_mut(root) else { return };
    // Under a drag the pointer's part is the picked one, and stays held.
    if screen.picked != id {
        editor.pick(&mut screen, id);
        screen.wheel = 0.0;
    }
    screen.wheel += match scroll.unit {
        MouseScrollUnit::Line => scroll.y,
        MouseScrollUnit::Pixel => scroll.y / WHEEL_LINE,
    };
    while screen.wheel.abs() >= 1.0 {
        let up = screen.wheel > 0.0;
        screen.wheel -= if up { 1.0 } else { -1.0 };
        editor.step_value(&mut screen, HudEditStop::Size, up, false);
    }
}

/// The screen went without Keep: the arrangement is as the player found it.
pub(crate) fn on_hud_edit_gone(gone: On<Remove<HudEditScreen>>, screens: Query<(&HudEditScreen, Has<HudEditNodes>)>, layout: Option<ResMut<HudLayout>>) {
    if let Ok((screen, true)) = screens.get(gone.entity)
        && !screen.kept
        && let Some(mut layout) = layout
        && layout.player() != screen.edit.start()
    {
        layout.set_player(screen.edit.start().clone());
    }
}

/// A row's nodes: the button with the name, the arrows, the value.
#[derive(Debug)]
struct RowNodes {
    button: Entity,
    arrows: [Entity; 2],
    value: Entity,
}

/// The screen's nodes.
#[derive(Component)]
pub struct HudEditNodes {
    /// Under everything else: the grid's lines, then the parts' boxes.
    lines: Entity,
    stage: Entity,
    /// Across the screen, at the top or the bottom: what holds the panel in the middle.
    edge: Entity,
    panel: Entity,
    /// The panel's rows and buttons, away while a part is moved.
    controls: Entity,
    rows: Vec<RowNodes>,
    buttons: Vec<Entity>,
    hint: Entity,
    question: Question,
    /// Each part's box and its name.
    boxes: BTreeMap<String, (Entity, Entity)>,
    /// The texts as they were last written, and whether each was live.
    said: BTreeMap<Entity, (String, bool)>,
    /// The size and spacing the grid's lines were made for.
    grid: Option<(Vec2, f32)>,
}

impl HudEditNodes {
    /// The box round the part `id`.
    #[must_use]
    pub fn box_of(&self, id: &str) -> Option<Entity> {
        self.boxes.get(id).map(|b| b.0)
    }

    /// The panel with the rows.
    #[must_use]
    pub fn panel(&self) -> Entity {
        self.panel
    }

    /// `text` differs from what `entity` says.
    fn says(&mut self, entity: Entity, text: &str, live: bool) -> bool {
        let said = self.said.get(&entity).is_none_or(|(t, l)| t != text || *l != live);
        if said {
            self.said.insert(entity, (text.to_owned(), live));
        }
        said
    }
}

fn whole() -> Node {
    Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), height: Val::Percent(100.0), ..Node::default() }
}

/// On a box: the id of its part.
#[derive(Component, Clone, Debug)]
pub struct HudEditBox(pub String);

pub(crate) fn spawn_hud_edit(
    mut commands: Commands,
    colors: Res<ScreenColors>,
    labels: Res<ScreenLabels>,
    layout: Res<HudLayout>,
    mut roots: Query<(Entity, &mut HudEditScreen), Added<HudEditScreen>>,
) {
    for (root, mut screen) in &mut roots {
        screen.edit = HudEdit::new(layout.player().clone());
        if let Some(first) = layout.parts().keys().next() {
            screen.picked.clone_from(first);
        }
        commands.entity(root).insert((part("sf-hud-edit"), whole()));
        let stage = commands.spawn((part("sf-hud-edit-stage"), whole(), ChildOf(root))).id();
        let lines = commands.spawn((part("sf-hud-edit-grid"), whole(), Pickable::IGNORE, ChildOf(stage))).id();
        // Only as wide as what it says: the parts in the corners stay in view and under the pointer.
        let edge = Node {
            position_type: PositionType::Absolute,
            left: Val::Px(0.0),
            right: Val::Px(0.0),
            bottom: Val::Px(0.0),
            justify_content: JustifyContent::Center,
            ..Node::default()
        };
        let edge = commands.spawn((part("sf-hud-edit-edge"), edge, Pickable::IGNORE, ChildOf(root))).id();
        let panel = Node {
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            row_gap: Val::Px(6.0),
            padding: UiRect::all(Val::Px(8.0)),
            ..Node::default()
        };
        let panel = commands.spawn((part("sf-hud-edit-panel"), panel, BackgroundColor(colors.panel), ChildOf(edge))).id();
        let controls = Node { flex_direction: FlexDirection::Column, align_items: AlignItems::Center, row_gap: Val::Px(6.0), ..Node::default() };
        let controls = commands.spawn((part("sf-hud-edit-controls"), controls, ChildOf(panel))).id();
        let rows = ROWS.map(|(stop, _)| spawn_row(&mut commands, controls, stop, &labels, &colors)).into();
        let line = commands.spawn((part("sf-hud-edit-buttons"), Node { row_gap: Val::Px(6.0), flex_wrap: FlexWrap::Wrap, justify_content: JustifyContent::Center, ..Node::default() }, ChildOf(controls))).id();
        let buttons = BUTTONS.map(|(stop, _)| {
            let (button, _) = spawn_framed_button(&mut commands, Some(line), "sf-hud-edit-button", "", &colors);
            commands.entity(button).insert(HudEditPart::Stop(stop));
            // Not a `column_gap` of the line: the layout adds gaps in another order for the line's width than for its break, and by that
            // rounding error the last button of a line as wide as its buttons took a second one.
            commands.entity(button).entry::<Node>().and_modify(|mut node| node.margin = UiRect::horizontal(Val::Px(4.0)));
            button
        });
        let hint = commands.spawn((label("sf-hud-edit-hint", "", &colors), Pickable::IGNORE, ChildOf(panel))).id();
        let answers = [
            ("sf-hud-edit-yes", labels.yes.clone(), HudEditPart::Stop(HudEditStop::Yes)),
            ("sf-hud-edit-no", labels.no.clone(), HudEditPart::Stop(HudEditStop::No)),
        ];
        let question = Question::spawn(&mut commands, root, ["sf-hud-edit-confirm", "sf-hud-edit-confirm-text", "sf-hud-edit-confirm-choices"], answers, &colors);
        commands.entity(root).insert(HudEditNodes {
            lines,
            stage,
            edge,
            panel,
            controls,
            rows,
            buttons: buttons.into(),
            hint,
            question,
            boxes: BTreeMap::new(),
            said: BTreeMap::new(),
            grid: None,
        });
    }
}

fn spawn_row(commands: &mut Commands, controls: Entity, stop: HudEditStop, labels: &ScreenLabels, colors: &ScreenColors) -> RowNodes {
    let line = Node { align_items: AlignItems::Center, column_gap: Val::Px(8.0), ..Node::default() };
    let line = commands.spawn((part("sf-hud-edit-line"), line, ChildOf(controls))).id();
    let (button, _) = spawn_button(commands, Some(line), "sf-hud-edit-row", "", colors);
    let wide = Node { width: Val::Px(NAME_WIDTH), padding: UiRect::axes(Val::Px(8.0), Val::Px(4.0)), flex_shrink: 0.0, ..Node::default() };
    commands.entity(button).insert((HudEditPart::Stop(stop), wide));
    let (less, _) = spawn_button(commands, Some(line), "sf-hud-edit-less", &labels.prev, colors);
    commands.entity(less).insert(HudEditPart::Less(stop));
    let value = Node { width: Val::Px(VALUE_WIDTH), justify_content: JustifyContent::Center, flex_shrink: 0.0, ..Node::default() };
    let value = commands.spawn((part("sf-hud-edit-value-box"), value, Pickable::IGNORE, ChildOf(line))).id();
    let value = commands.spawn((label("sf-hud-edit-value", "", colors), Pickable::IGNORE, ChildOf(value))).id();
    let (more, _) = spawn_button(commands, Some(line), "sf-hud-edit-more", &labels.next, colors);
    commands.entity(more).insert(HudEditPart::More(stop));
    RowNodes { button, arrows: [less, more], value }
}

/// What a box on the HUD is made from: any node, as the parts stand anywhere on it.
type BoxesMoved = Or<(Changed<ComputedNode>, Changed<UiGlobalTransform>, Changed<Node>, Changed<ComputedUiRenderTargetInfo>)>;

/// Run condition: the layout, the grid, the size of the screen or a node of the HUD changed.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn hud_moved(layout: Res<HudLayout>, tuning: Res<HudEditTuning>, nodes: Query<(), BoxesMoved>) -> bool {
    layout.is_changed() || tuning.is_changed() || !nodes.is_empty()
}

/// The boxes of the parts as the draft has them. A part that says nowhere where it stands gets one in the middle of the upper
/// half, below the one before.
pub(crate) fn measure_hud_edit(editor: Editor, mut screens: Query<(Entity, &mut HudEditScreen)>) {
    for (root, mut screen) in &mut screens {
        let Ok(target) = editor.targets.get(root) else { continue };
        let (pixels, size) = (target.scale_factor(), target.physical_size().as_vec2());
        if pixels <= 0.0 || size.min_element() <= 0.0 {
            continue;
        }
        let mut homeless = 0.0;
        let boxes = editor.layout.parts().iter().map(|(id, part)| {
            let (rect, shows) = editor.boxes.arranged(id, &editor.layout, target).unwrap_or_else(|| {
                homeless += 1.0;
                (Rect::from_center_size(size * Vec2::new(0.5, 0.25 + 0.05 * homeless), Vec2::from(part.sample) * pixels), false)
            });
            (id.clone(), (Rect::from_corners(rect.min / pixels, rect.max / pixels), shows))
        });
        let boxes = boxes.collect();
        if screen.boxes != boxes {
            screen.boxes = boxes;
        }
        // The records were loaded again without it.
        if !screen.boxes.contains_key(&screen.picked) && (!screen.boxes.is_empty() || !screen.picked.is_empty()) {
            screen.held = None;
            screen.picked = screen.boxes.keys().next().cloned().unwrap_or_default();
        }
    }
}

type Keys<'w> = (Option<Res<'w, UiKeymap>>, Option<Res<'w, InputMode>>, Option<Res<'w, GamepadFamily>>);

/// The model → the nodes, only what differs.
#[allow(clippy::too_many_arguments, reason = "system parameters")]
pub(crate) fn sync_hud_edit(
    mut commands: Commands,
    colors: Res<ScreenColors>,
    layout: Res<HudLayout>,
    tuning: Res<HudEditTuning>,
    words: Option<Res<UiLocalizer>>,
    (keymap, mode, family): Keys,
    mut focus: ResMut<InputFocus>,
    targets: Query<&ComputedUiRenderTargetInfo>,
    mut nodes: Query<&mut Node>,
    mut screens: Query<(Entity, &mut HudEditScreen, &mut HudEditNodes)>,
) {
    let words = words.as_ref().map(|w| &w.0);
    let glyph = crate::carry::glyphs(keymap.as_deref(), mode.as_deref(), family.as_deref());
    for (root, mut screen, mut parts) in &mut screens {
        let parts = &mut *parts;
        let picked = layout.parts().get(&screen.picked);
        let stops = screen.stops(picked);
        if !stops.contains(&screen.focus) {
            screen.focus = stops[0];
        }
        let place = layout.place(&screen.picked);
        for (i, (stop, key)) in ROWS.iter().enumerate() {
            let (RowNodes { button, arrows, value }, live) = (&parts.rows[i], stops.contains(stop));
            let (button, arrows, value) = (*button, *arrows, *value);
            let text = match stop {
                HudEditStop::Part => part_name(&screen.picked, picked, words),
                HudEditStop::Size => percent(place.drawn_scale()),
                HudEditStop::Opacity => percent(opacity(&place)),
                _ => name(if hidden(&place) { "hud-edit-hidden" } else { "hud-edit-visible" }, words),
            };
            let colour = if live { colors.text } else { colors.muted };
            if parts.says(value, &text, live) {
                set_label(&mut commands, value, text, colour);
                for entity in [button].into_iter().chain(arrows) {
                    set_disabled(&mut commands, entity, !live);
                }
            }
            let text = name(key, words);
            if parts.says(button, &text, live) {
                relabel(&mut commands, button, text, colour);
            }
        }
        for (i, (stop, key)) in BUTTONS.iter().enumerate() {
            let (button, live, text) = (parts.buttons[i], stops.contains(stop), name(key, words));
            if parts.says(button, &text, live) {
                relabel(&mut commands, button, text, if live { colors.text } else { colors.muted });
                set_disabled(&mut commands, button, !live);
            }
        }
        let hint = hint(&screen, picked, &glyph, words);
        if parts.says(parts.hint, &hint, screen.not_written) {
            set_label(&mut commands, parts.hint, hint, if screen.not_written { colors.text } else { colors.muted });
        }
        let question = match screen.asking {
            Some(Ask::ResetAll) => name("hud-edit-confirm-reset", words),
            Some(Ask::Leave) => name("hud-edit-confirm-leave", words),
            None => String::new(),
        };
        parts.question.set(&mut commands, &mut nodes, question, &colors);
        if let Ok(mut node) = nodes.get_mut(parts.controls) {
            show(&mut node, !screen.holds());
        }
        let Ok(target) = targets.get(root).map(|t| t.physical_size().as_vec2() / t.scale_factor().max(f32::EPSILON)) else { continue };
        // Never over the picked part.
        let low = screen.box_of(&screen.picked).is_some_and(|b| b.center().y > target.y / 2.0);
        let edges = if low { (Val::Px(0.0), Val::Auto) } else { (Val::Auto, Val::Px(0.0)) };
        if let Ok(mut node) = nodes.get_mut(parts.edge)
            && (node.top, node.bottom) != edges
        {
            (node.top, node.bottom) = edges;
        }
        let grid = screen.grid.then_some((target, tuning.grid.max(1.0) * target.y / HUD_UNITS));
        if parts.grid != grid {
            parts.grid = grid;
            commands.entity(parts.lines).despawn_children();
            if let Some((size, spacing)) = grid {
                spawn_lines(&mut commands, parts.lines, size, spacing, &colors);
            }
        }
        sync_boxes(&mut commands, &screen, parts, &layout, words, &colors, &mut nodes);
        let stop = |stop: HudEditStop| match stop {
            HudEditStop::Yes => parts.question.buttons[0],
            HudEditStop::No => parts.question.buttons[1],
            _ => ROWS.iter().position(|r| r.0 == stop).map_or_else(|| parts.buttons[BUTTONS.iter().position(|b| b.0 == stop).unwrap_or(0)], |i| parts.rows[i].button),
        };
        let want = stop(screen.focus);
        if focus.get() != Some(want) {
            focus.set(want, FocusCause::Navigated);
        }
    }
}

/// A part's name for the player.
fn part_name(id: &str, part: Option<&HudPartDef>, words: Option<&Localizer>) -> String {
    name(part.map(|p| p.label.as_str()).filter(|l| !l.is_empty()).unwrap_or(id), words)
}

fn percent(share: f32) -> String {
    format!("{} %", (share * 100.0).round())
}

/// One line: what the keys do now.
fn hint(screen: &HudEditScreen, part: Option<&HudPartDef>, glyph: &impl Fn(UiAction) -> String, words: Option<&Localizer>) -> String {
    if screen.not_written {
        return name("hud-edit-not-written", words);
    }
    let one = |action: UiAction, key: &str| format!("{} {}", glyph(action), name(key, words));
    let mut hints = Vec::new();
    if screen.holds() {
        hints.extend([name("hud-edit-hint-move", words), one(UiAction::Confirm, "hud-edit-hint-let-go"), one(UiAction::Back, "hud-edit-hint-put-back")]);
    } else {
        if screen.focus == HudEditStop::Part {
            let moves = part.is_some_and(|p| p.can_move);
            hints.push(if moves { one(UiAction::Confirm, "hud-edit-hint-hold") } else { name("hud-edit-fixed", words) });
        }
        hints.push(format!("{} {}", glyph(UiAction::TabPrev), one(UiAction::TabNext, "hud-edit-hint-part")));
        hints.push(one(UiAction::Context2, "hud-edit-reset"));
    }
    hints.push(one(UiAction::SwitchView, "hud-edit-hint-grid"));
    hints.join("     ")
}

/// Lines `spacing` apart from the middle of the screen, in UI pixels.
fn spawn_lines(commands: &mut Commands, lines: Entity, size: Vec2, spacing: f32, colors: &ScreenColors) {
    let mut line = |node: Node, middle: bool| {
        let colour = colors.text.with_alpha(if middle { 0.4 } else { 0.12 });
        commands.spawn((part("sf-hud-edit-grid-line"), Node { position_type: PositionType::Absolute, ..node }, BackgroundColor(colour), Pickable::IGNORE, ChildOf(lines)));
    };
    for (length, across) in [(size.x, true), (size.y, false)] {
        let mut from = 0.0;
        while from <= length / 2.0 {
            for at in if from == 0.0 { vec![length / 2.0] } else { vec![length / 2.0 - from, length / 2.0 + from] } {
                let (at, whole, thin) = (Val::Px(at), Val::Percent(100.0), Val::Px(1.0));
                line(if across { Node { left: at, width: thin, height: whole, ..Node::default() } } else { Node { top: at, width: whole, height: thin, ..Node::default() } }, from == 0.0);
            }
            from += spacing;
        }
    }
}

fn sync_boxes(
    commands: &mut Commands,
    screen: &HudEditScreen,
    parts: &mut HudEditNodes,
    layout: &HudLayout,
    words: Option<&Localizer>,
    colors: &ScreenColors,
    nodes: &mut Query<&mut Node>,
) {
    parts.boxes.retain(|id, (node, text)| {
        let there = screen.boxes.contains_key(id);
        if !there {
            commands.entity(*node).despawn();
            parts.said.retain(|entity, _| entity != text && entity != node);
        }
        there
    });
    // A small box over a large one, so each can be pressed.
    let mut by_size: Vec<_> = screen.boxes.iter().map(|(id, (rect, shows))| (id, *rect, *shows)).collect();
    by_size.sort_by(|a, b| (b.1.width() * b.1.height()).total_cmp(&(a.1.width() * a.1.height())));
    for (z, (id, rect, shows)) in (1..).zip(by_size) {
        let part = layout.parts().get(id);
        let stands = |node: &mut Node| {
            (node.left, node.top, node.width, node.height) = (Val::Px(rect.min.x), Val::Px(rect.min.y), Val::Px(rect.width()), Val::Px(rect.height()));
        };
        let (node, text) = *parts.boxes.entry(id.clone()).or_insert_with(|| {
            // Centred, a name higher than the box of a small part stands out of it evenly instead of being squeezed.
            let mut spot = Node { position_type: PositionType::Absolute, border: UiRect::all(Val::Px(2.0)), align_items: AlignItems::Center, ..Node::default() };
            stands(&mut spot);
            let node = commands.spawn((spot, self::part("sf-hud-edit-box"), HudEditBox(id.clone()), ChildOf(parts.stage))).id();
            let text = commands.spawn((label("sf-hud-edit-name", "", colors), bevy_text::TextLayout::no_wrap(), Pickable::IGNORE, ChildOf(node))).id();
            (node, text)
        });
        if let Ok(mut old) = nodes.get_mut(node) {
            let mut new = old.clone();
            stands(&mut new);
            old.set_if_neq(new);
        }
        let place = layout.place(id);
        let picked = *id == screen.picked;
        let states = [("picked", picked), ("held", picked && screen.holds()), ("fixed", !part.is_some_and(|p| p.can_move)), ("hidden", hidden(&place)), ("empty", !shows)];
        // The class says all that its look depends on, so it is also what tells a change.
        let class = classes("sf-hud-edit-box", &states);
        if parts.says(node, &format!("{} {z}", class.0), true) {
            let quiet = states[2].1 || states[3].1;
            let edge = if picked { colors.accent } else if quiet { colors.muted } else { colors.text };
            let fill = if picked { colors.highlight } else { colors.plate };
            commands.entity(node).insert((class, ZIndex(z), BorderColor::all(edge), BackgroundColor(fill)));
        }
        // Over a part that shows, its name would cover it; the panel names the picked one.
        let mut text_now = if shows && !hidden(&place) { String::new() } else { part_name(id, part, words) };
        if hidden(&place) {
            text_now = format!("{text_now} ({})", name("hud-edit-hidden", words));
        }
        if parts.says(text, &text_now, picked) {
            set_label(commands, text, text_now, if picked { colors.accent } else { colors.text });
        }
    }
}
