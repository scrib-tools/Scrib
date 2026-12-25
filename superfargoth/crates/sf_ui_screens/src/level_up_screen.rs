//! The level-up screen (`superfargoth/docs/specs/stats.md` "Level-up offer"), full screen and quiet
//! (`superfargoth/docs/specs/ui-style.md`): the title and beside it what is left to pick (app-worded from
//! [`LevelUpScreen::picked`]); at the left a row per stat the rule set lists, with Confirm under them; at the right a picture and what
//! the focused stat does. The screen knows no rules and no words: the app fills [`LevelUpScreenModel`] and carries out the
//! [`LevelUpScreenEvent`].
//!
//! - **Pick**: confirm or a click on a pickable row toggles it; with every pick taken a new one replaces the last
//!   (`OpenMW` `levelupdialog.cpp:271-281`). Picked rows get the class `selected` and a mark at their start, rows that cannot be picked
//!   `disabled`.
//! - **Confirm** sends the picked rows once exactly [`LevelUpScreenModel::picks`] are taken (the rule set refuses
//!   any other count); before that it is disabled. It stays in sight while the rows scroll.
//! - **Focus** starts on the first pickable row; up and down move it over the rows and Confirm (clamped), the mouse takes it along. On
//!   Confirm the right side still tells of the last row.
//! - Back closes the screen like any stack screen: nothing is applied, the level stays ready.

use bevy_asset::{AssetServer, Assets, Handle, LoadState};
use bevy_camera::visibility::Visibility;
use bevy_ecs::prelude::*;
use bevy_image::Image;
use bevy_input_focus::{FocusCause, InputFocus};
use bevy_math::{CompassOctant, UVec2, Vec2};
use bevy_picking::Pickable;
use bevy_picking::events::PointerOver;
use bevy_picking::pointer::{PointerId, PointerLocation};
use bevy_ui::prelude::*;
use bevy_ui::widget::NodeImageMode;
use bevy_ui_widgets::Activate;
use sf_ui_bevy::{RichImages, ScreenStackRes, UiNavEvent, UiOwnsFocus, UiScreenRoot};

use crate::kit::{self, GAP, Row};
use crate::list_screen::{ListDetail, Painter, SHARES, write_detail};
use crate::widgets::{ScreenColors, classes, part, role, set_disabled, set_label, spawn_framed_button, text_px};
use crate::{is_target, on_target, screen_of};

/// How much larger than its own pixels the picture is drawn at most, as in the character creation, which shows the same ones.
const PICTURE_MOST: f32 = 2.0; // tunables: const (layout proportion)

/// One stat row, worded by the app.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LevelUpRow {
    pub name: String,
    /// The value now and after.
    pub value: String,
    /// What stands at the right while the row has the focus.
    pub detail: ListDetail,
    /// The rule set lets the player pick it.
    pub pickable: bool,
}

/// What the app shows (module docs); every string is the app's.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LevelUpScreenModel {
    pub heading: String,
    /// What is left to pick, reworded by the app as picks change.
    pub note: String,
    pub rows: Vec<LevelUpRow>,
    /// How many rows the player picks.
    pub picks: u8,
    /// A picture's path in the VFS, drawn at twice its own size at most. `None`, or one that is not there: no room taken.
    pub picture: Option<String>,
    pub confirm_label: String,
}

/// A focusable entry: a row (by index) or Confirm.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LevelUpPart {
    Row(usize),
    Confirm,
}

/// The confirmed picks (row indices, in pick order). The screen stays open until the app closes it.
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct LevelUpScreenEvent {
    pub screen: Entity,
    pub picks: Vec<usize>,
}

/// On a screen root: the level-up screen. The app writes `model` when it changes.
#[derive(Component, Clone, Debug, Default)]
#[require(Node, UiOwnsFocus)]
pub struct LevelUpScreen {
    pub model: LevelUpScreenModel,
    picked: Vec<usize>,
    focus: Option<LevelUpPart>,
    /// Where the mouse stood when a key or the pad last moved the focus: rows that scroll under it there don't take it.
    still: Option<Vec2>,
}

impl LevelUpScreen {
    /// A screen with nothing picked, focus on the first pickable row.
    #[must_use]
    pub fn new(model: LevelUpScreenModel) -> Self {
        let focus = model.rows.iter().position(|r| r.pickable).map_or(Some(LevelUpPart::Confirm), |i| Some(LevelUpPart::Row(i)));
        Self { model, focus, ..Self::default() }
    }

    /// The picked rows, in pick order.
    #[must_use]
    pub fn picked(&self) -> &[usize] {
        &self.picked
    }

    /// The focused entry.
    #[must_use]
    pub fn focus(&self) -> Option<LevelUpPart> {
        self.focus
    }

    /// Every pick is taken: Confirm is live.
    #[must_use]
    pub fn complete(&self) -> bool {
        self.picked.len() == usize::from(self.model.picks)
    }

    /// Toggles a pickable row; past the last pick a new one replaces the last (module docs).
    pub fn toggle(&mut self, row: usize) {
        if !self.model.rows.get(row).is_some_and(|r| r.pickable) {
            return;
        }
        if let Some(at) = self.picked.iter().position(|&p| p == row) {
            self.picked.remove(at);
        } else if self.model.picks > 0 {
            if self.complete() {
                self.picked.pop();
            }
            self.picked.push(row);
        }
    }

    fn order(&self) -> Vec<LevelUpPart> {
        (0..self.model.rows.len()).map(LevelUpPart::Row).chain([LevelUpPart::Confirm]).collect()
    }

    /// One navigation step: north and south move the focus (clamped).
    pub fn navigate(&mut self, direction: CompassOctant) {
        let order = self.order();
        let at = self.focus.and_then(|c| order.iter().position(|o| *o == c));
        match direction {
            CompassOctant::South => self.focus = at.map_or(order.first(), |i| order.get(i + 1).or(order.get(i))).copied(),
            CompassOctant::North => self.focus = at.map_or(order.first(), |i| order.get(i.saturating_sub(1))).copied(),
            _ => {}
        }
    }

    /// Activating an entry: a row toggles; Confirm returns the picks when complete.
    pub fn activate(&mut self, part: LevelUpPart) -> Option<Vec<usize>> {
        self.focus = Some(part);
        match part {
            LevelUpPart::Row(i) => {
                self.toggle(i);
                None
            }
            LevelUpPart::Confirm => self.complete().then(|| self.picked.clone()),
        }
    }
}

struct RowParts {
    row: Row,
    mark: Entity,
}

/// The screen's parts.
#[derive(Component)]
pub struct LevelUpScreenParts {
    title: Entity,
    note: Entity,
    list: Entity,
    rows: Vec<RowParts>,
    confirm: Entity,
    confirm_label: Entity,
    side: Entity,
    picture: Entity,
    detail: Entity,
    seen: Option<(LevelUpScreenModel, Vec<usize>)>,
    /// The row the right side tells of, and what it says.
    about: usize,
    seen_about: Option<(String, ListDetail)>,
    seen_size: Option<(UVec2, f32)>,
}

impl LevelUpScreenParts {
    /// The entity of an entry.
    #[must_use]
    pub fn entry(&self, part: LevelUpPart) -> Option<Entity> {
        match part {
            LevelUpPart::Row(i) => self.rows.get(i).map(|r| r.row.button),
            LevelUpPart::Confirm => Some(self.confirm),
        }
    }

    /// The mark at the start of a row, visible on a picked one.
    #[must_use]
    pub fn mark(&self, row: usize) -> Option<Entity> {
        self.rows.get(row).map(|r| r.mark)
    }

    /// The node of the picture; `display: none` without one.
    #[must_use]
    pub fn picture(&self) -> Entity {
        self.picture
    }

    /// What stands at the right about a row.
    #[must_use]
    pub fn detail(&self) -> Entity {
        self.detail
    }
}

/// The node of a picture of `pixels` where one px of the interface is `scale` of the window's: at most [`PICTURE_MOST`] times its own pixels, in its
/// own shape. `None`: no room taken.
fn picture_node(size: Option<(UVec2, f32)>) -> Node {
    let whole = Node { flex_shrink: 0.0, margin: UiRect::bottom(text_px(GAP[2])), ..Node::default() };
    let Some((pixels, scale)) = size.filter(|(p, _)| p.x > 0 && p.y > 0) else { return Node { display: Display::None, ..whole } };
    let pixels = pixels.as_vec2();
    Node { width: Val::Percent(100.0), max_width: Val::Px(pixels.x * PICTURE_MOST / scale), aspect_ratio: Some(pixels.x / pixels.y), ..whole }
}

pub(crate) fn spawn_level_up_screen(mut commands: Commands, colors: Res<ScreenColors>, roots: Query<Entity, Added<LevelUpScreen>>) {
    for root in &roots {
        let c = &mut commands;
        let frame = kit::full_screen(c, root, "sf-level-up", "", &colors);
        let note = c.spawn((kit::small_text("sf-level-up-note", "", &colors), ChildOf(frame.head))).insert(kit::reading_width()).id();
        let column = Node {
            flex_direction: FlexDirection::Column,
            flex_grow: SHARES[0],
            flex_basis: Val::Px(0.0),
            min_width: Val::Px(0.0),
            min_height: Val::Px(0.0),
            row_gap: text_px(GAP[2]),
            ..Node::default()
        };
        let column = c.spawn((part("sf-level-up-entries"), column, ChildOf(frame.body))).id();
        // As high as its rows while there is room, so Confirm stands under the last one; then it scrolls and Confirm stays.
        let list = kit::list(c, column, "sf-level-up-rows", 0.0);
        c.entity(list).entry::<Node>().and_modify(|mut node| node.flex_basis = Val::Auto);
        let (confirm, confirm_label) = spawn_framed_button(c, Some(column), "sf-level-up-confirm", "", &colors);
        c.entity(confirm).insert(LevelUpPart::Confirm).entry::<Node>().and_modify(|mut node| {
            node.flex_shrink = 0.0;
            node.align_self = AlignSelf::Start;
            node.max_width = Val::Percent(100.0);
        });
        let side = kit::list(c, frame.body, "sf-level-up-side", SHARES[1]);
        let image = ImageNode { image_mode: NodeImageMode::Stretch, ..ImageNode::default() };
        let picture = c.spawn((part("sf-level-up-picture"), image, picture_node(None), Pickable::IGNORE, ChildOf(side))).id();
        let detail = Node { flex_direction: FlexDirection::Column, flex_shrink: 0.0, ..Node::default() };
        let detail = c.spawn((part("sf-level-up-detail"), detail, ChildOf(side))).id();
        c.entity(root).insert(LevelUpScreenParts {
            title: frame.title,
            note,
            list,
            rows: Vec::new(),
            confirm,
            confirm_label,
            side,
            picture,
            detail,
            seen: None,
            about: 0,
            seen_about: None,
            seen_size: None,
        });
    }
}

fn build_rows(c: &mut Commands, list: Entity, count: usize, colors: &ScreenColors) -> Vec<RowParts> {
    c.entity(list).despawn_children();
    (0..count)
        .map(|i| {
            let row = kit::row(c, list, "sf-level-up-row", "", "", colors);
            c.entity(row.button).insert(LevelUpPart::Row(i));
            // In the row's padding, right of the bar the focus draws at the edge.
            let (gap, side) = (text_px(GAP[0]), text_px(GAP[1]));
            let mark = Node { position_type: PositionType::Absolute, left: side, top: Val::Percent(50.0), margin: UiRect::top(text_px(-GAP[0] / 2.0)), width: gap, height: gap, ..Node::default() };
            let mark = c.spawn((part("sf-level-up-mark"), mark, BackgroundColor(colors.text), Visibility::Hidden, Pickable::IGNORE, ChildOf(row.button))).id();
            RowParts { row, mark }
        })
        .collect()
}

/// Model, picks and focus → texts, rows, the right side and focus. Writes only what changed.
#[allow(clippy::type_complexity, reason = "system parameters")]
pub(crate) fn sync_level_up_screen(
    mut commands: Commands,
    (stack, colors): (Res<ScreenStackRes>, Res<ScreenColors>),
    (mut images, server, pixels): (Option<ResMut<RichImages>>, Option<Res<AssetServer>>, Option<Res<Assets<Image>>>),
    mut screens: Query<(&UiScreenRoot, &mut LevelUpScreen, &mut LevelUpScreenParts)>,
    laid: Query<&ComputedNode>,
    mut focus: ResMut<InputFocus>,
) {
    for (root, mut screen, mut parts) in &mut screens {
        let (parts, c) = (&mut *parts, &mut commands);
        if parts.seen.as_ref().is_none_or(|(model, picked)| *model != screen.model || *picked != screen.picked) {
            let model = screen.model.clone();
            if parts.rows.len() != model.rows.len() {
                parts.rows = build_rows(c, parts.list, model.rows.len(), &colors);
            }
            set_label(c, parts.title, model.heading.clone(), colors.text);
            set_label(c, parts.note, model.note.clone(), colors.muted);
            for (i, (view, at)) in model.rows.iter().zip(&parts.rows).enumerate() {
                let picked = screen.picked.contains(&i);
                let color = if view.pickable { colors.text } else { colors.unavailable };
                set_label(c, at.row.label, view.name.clone(), color);
                set_label(c, at.row.value, view.value.clone(), colors.muted);
                set_disabled(c, at.row.button, !view.pickable);
                c.entity(at.row.button).insert(classes("sf-level-up-row", &[(role::ROW, true), ("selected", picked), ("disabled", !view.pickable)]));
                c.entity(at.mark).insert(if picked { Visibility::Inherited } else { Visibility::Hidden });
            }
            let live = screen.complete();
            set_label(c, parts.confirm_label, model.confirm_label.clone(), if live { colors.text } else { colors.unavailable });
            set_disabled(c, parts.confirm, !live);
            c.entity(parts.confirm).insert(classes("sf-level-up-confirm", &[(role::FRAMED, true), ("disabled", !live)]));
            parts.seen = Some((model, screen.picked.clone()));
        }
        if screen.focus.and_then(|f| parts.entry(f)).is_none() {
            screen.focus = screen.order().first().copied();
        }
        if let Some(LevelUpPart::Row(i)) = screen.focus {
            parts.about = i;
        }
        let about = screen.model.rows.get(parts.about).map(|r| (r.name.clone(), r.detail.clone()));
        if about != parts.seen_about {
            let mut painter = Painter { images: images.as_deref_mut(), server: server.as_deref() };
            let (name, detail) = about.clone().unwrap_or_default();
            write_detail(c, parts.detail, (&name, None), &detail, &mut painter, &colors);
            parts.seen_about = about;
        }
        let image: Option<Handle<Image>> = screen.model.picture.as_ref().and_then(|path| images.as_deref_mut()?.resolve(path, server.as_deref()));
        let scale = laid.get(parts.side).map_or(1.0, ComputedNode::inverse_scale_factor).recip();
        let size = image.as_ref().and_then(|i| pixels.as_ref()?.get(i)).map(|i| (i.size(), scale));
        if let Some(image) = &image
            && size.is_none()
            && server.as_ref().is_some_and(|s| matches!(s.load_state(image), LoadState::Loading))
        {
            // Nothing else wakes this system when the picture is there (`open.rs`). A failed one lets it sleep.
            screen.set_changed();
        }
        if let Some(image) = image.filter(|_| size.is_some() && size != parts.seen_size) {
            c.entity(parts.picture).insert((picture_node(size), ImageNode { image, image_mode: NodeImageMode::Stretch, ..ImageNode::default() }));
            parts.seen_size = size;
        }
        if is_target(&stack, root)
            && let Some(target) = screen.focus.and_then(|f| parts.entry(f))
            && focus.get() != Some(target)
        {
            focus.set(target, FocusCause::Navigated);
        }
    }
}

/// Navigation on the target level-up screen ([`LevelUpScreen::navigate`]).
pub(crate) fn level_up_screen_input(
    mut navs: MessageReader<UiNavEvent>,
    mut screens: Query<(&UiScreenRoot, &mut LevelUpScreen)>,
    pointers: Query<(&PointerId, &PointerLocation)>,
) {
    for nav in navs.read() {
        for (_, mut screen) in screens.iter_mut().filter(|(root, _)| nav.screen == root.0) {
            screen.navigate(nav.direction);
            screen.still = pointers.iter().find(|(id, _)| id.is_mouse()).and_then(|(_, at)| at.location()).map(|l| l.position);
        }
    }
}

/// The mouse focuses the entry it comes over (not a row that scrolls under a mouse at rest).
pub(crate) fn on_level_up_row_over(
    over: On<PointerOver>,
    kinds: Query<&LevelUpPart>,
    parents: Query<&ChildOf>,
    roots: Query<&UiScreenRoot>,
    mut screens: Query<&mut LevelUpScreen>,
    stack: Res<ScreenStackRes>,
) {
    let Ok(at) = kinds.get(over.entity).copied() else { return };
    if on_target(over.entity, &parents, &roots, &stack)
        && let Some(mut screen) = screen_of(over.entity, &parents, |e| screens.contains(e)).and_then(|e| screens.get_mut(e).ok())
        && screen.focus != Some(at)
        && screen.still != Some(over.pointer.position)
    {
        screen.focus = Some(at);
        screen.still = None;
    }
}

/// An entry activated (confirm, click) → toggle a row, or the picks on a complete Confirm.
pub(crate) fn on_level_up_screen_part(
    activate: On<Activate>,
    kinds: Query<&LevelUpPart>,
    parents: Query<&ChildOf>,
    roots: Query<&UiScreenRoot>,
    mut screens: Query<&mut LevelUpScreen>,
    stack: Res<ScreenStackRes>,
    mut out: MessageWriter<LevelUpScreenEvent>,
) {
    let Ok(part) = kinds.get(activate.entity).copied() else {
        return;
    };
    if !on_target(activate.entity, &parents, &roots, &stack) {
        return;
    }
    let Some(entity) = screen_of(activate.entity, &parents, |e| screens.contains(e)) else {
        return;
    };
    let Ok(mut screen) = screens.get_mut(entity) else {
        return;
    };
    if let Some(picks) = screen.activate(part) {
        out.write(LevelUpScreenEvent { screen: entity, picks });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model(rows: &[bool], picks: u8) -> LevelUpScreenModel {
        let rows = rows.iter().map(|&pickable| LevelUpRow { pickable, ..LevelUpRow::default() }).collect();
        LevelUpScreenModel { rows, picks, ..LevelUpScreenModel::default() }
    }

    #[test]
    fn level_up_screen_picks_toggle_replace_the_last_and_confirm_only_complete() {
        let mut s = LevelUpScreen::new(model(&[false, true, true, true, true], 3));
        assert_eq!(s.focus(), Some(LevelUpPart::Row(1)), "first pickable row");
        assert_eq!(s.activate(LevelUpPart::Row(0)), None);
        assert!(s.picked().is_empty(), "a row that can't be picked");
        for r in [1, 2, 3] {
            s.activate(LevelUpPart::Row(r));
        }
        assert_eq!(s.activate(LevelUpPart::Row(4)), None);
        assert_eq!(s.picked(), [1, 2, 4], "a fourth pick replaces the last");
        s.activate(LevelUpPart::Row(2));
        assert_eq!(s.picked(), [1, 4]);
        assert_eq!(s.activate(LevelUpPart::Confirm), None, "two of three");
        s.activate(LevelUpPart::Row(3));
        assert_eq!(s.activate(LevelUpPart::Confirm), Some(vec![1, 4, 3]));
    }

    #[test]
    fn level_up_screen_focus_moves_over_rows_and_confirm() {
        let mut s = LevelUpScreen::new(model(&[true, true], 1));
        s.navigate(CompassOctant::South);
        s.navigate(CompassOctant::South);
        s.navigate(CompassOctant::South);
        assert_eq!(s.focus(), Some(LevelUpPart::Confirm));
        s.navigate(CompassOctant::North);
        assert_eq!(s.focus(), Some(LevelUpPart::Row(1)));
        let none = LevelUpScreen::new(model(&[false], 0));
        assert_eq!(none.focus(), Some(LevelUpPart::Confirm), "nothing to pick: Confirm");
        assert!(none.complete());
    }
}
