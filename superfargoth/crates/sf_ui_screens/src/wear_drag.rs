//! Drag and drop in the Wear view, with the mouse only and always an extra (inventory.md "Two views"): an item of the list goes
//! on the body or on a slot, a worn piece comes off from its slot or from the body itself.
//!
//! A press is a [`Grab`]; it becomes a drag once the pointer is `drag_start` pixels away, and until it is let go nothing else
//! answers: no click, no hover, no key but Back. What is under the pointer is read from the laid-out nodes. Which worn piece
//! is under it on the body only the host knows: it answers a [`BodyAsk`] with [`InventoryScreen::answer_body`]. The answer
//! comes after the move that asked, and the pointer may rest by then: whether it is on the body is worked out when somebody
//! wants to know, never kept.

use bevy_asset::AssetServer;
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_math::{Rect, Vec2};
use bevy_picking::Pickable;
use bevy_picking::events::{PointerDrag, PointerDragEnd, PointerPress};
use bevy_picking::pointer::{PointerAction, PointerButton, PointerInput};
use bevy_ui::prelude::*;
use bevy_ui::{ComputedNode, UiGlobalTransform, UiScale};
use sf_rpg::{RecordId, StackId};
use sf_ui_bevy::RichImages;
use sf_ui_inventory::ItemRow;

use crate::inventory::{InventoryCell, InventoryEvent, InventoryGridStyle, InventoryIntent, InventoryLayout, InventoryScreen, PictureRank, set_picture};
use crate::screen_of;
use crate::wear::{WearParts, WearSlotCell, WearStage};
use crate::widgets::part;

/// The mouse went down on the body's stage, or a drag began: the host answers with [`InventoryScreen::answer_body`].
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct BodyAsk {
    pub screen: Entity,
    /// Where on the stage's node the mouse went down, 0 to 1 from its top left corner: which worn piece is drawn there?
    /// `None`: only where the body is.
    pub at: Option<Vec2>,
}

/// Where a press began.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum From {
    List,
    Slot(usize),
    Body,
}

/// What is under the pointer.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum Over {
    Slot(usize),
    /// Between the slots: too near them to mean anything else.
    Column,
    /// On the body or beside it: [`InventoryScreen::on_body`].
    Stage(StagePoint),
    List,
    #[default]
    Elsewhere,
}

/// A place on the stage's node, pixels from its top left corner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct StagePoint {
    at: Vec2,
    size: Vec2,
    /// How near the body is on it, pixels.
    slack: f32,
}

/// Where the body is on the stage's node.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) enum BodyPlaces {
    /// The host has not said: the whole stage is the body.
    #[default]
    Whole,
    /// The host will say: nothing on the stage is the body yet, nor beside it.
    Unknown,
    /// In parts of the node from its top left corner.
    At(Vec<Rect>),
}

/// A press in the Wear view, until the next one or until its drag ends.
#[derive(Clone, Debug)]
pub(crate) struct Grab {
    from: From,
    /// `None`: an empty slot, or the host has not said yet what is there.
    stack: Option<StackId>,
    /// The pointer left the press's place: no click comes of it.
    moved: bool,
    cancelled: bool,
    /// The pointer, in logical pixels of the UI.
    at: Vec2,
    over: Over,
    ghost: Option<Entity>,
}

impl InventoryScreen {
    /// The stack the mouse drags in the Wear view.
    pub fn dragged(&self) -> Option<StackId> {
        self.wear.grab.as_ref().filter(|g| g.moved && !g.cancelled)?.stack
    }

    /// The press that is going on is no click: it was dragged, also when that came to nothing.
    pub(crate) fn drag_spent(&self) -> bool {
        self.wear.grab.as_ref().is_some_and(|g| g.moved)
    }

    /// The dragged stack and the slot under it.
    pub(crate) fn drag_seen(&self) -> Option<(StackId, Option<usize>)> {
        let over = match self.wear.grab.as_ref()?.over {
            Over::Slot(i) => Some(i),
            _ => None,
        };
        Some((self.dragged()?, over))
    }

    /// The dragged item is over the character's side, and dropped there it would be worn.
    pub fn body_takes(&self) -> bool {
        self.wear.grab.as_ref().is_some_and(|g| g.from == From::List && matches!(g.over, Over::Stage(_))) && self.drop_intent().is_some()
    }

    /// Whether `over` is on the body, by what the host has said up to now; `None` while it can't say.
    fn on_body(&self, over: Over) -> Option<bool> {
        let Over::Stage(point) = over else { return Some(false) };
        match &self.wear.body {
            BodyPlaces::Whole => Some(true),
            BodyPlaces::Unknown => None,
            BodyPlaces::At(area) => {
                Some(area.iter().any(|part| point.at.distance(point.at.clamp(part.min * point.size, part.max * point.size)) <= point.slack))
            }
        }
    }

    /// The host's answer to a [`BodyAsk`]: the outermost worn piece drawn at the asked place, and the places the body
    /// covers ([`Self::place_body`]).
    pub fn answer_body(&mut self, piece: Option<StackId>, area: Option<Vec<Rect>>) {
        self.place_body(area);
        if let Some(grab) = self.wear.grab.as_mut().filter(|g| g.from == From::Body) {
            grab.stack = piece;
        }
    }

    /// The places the body covers on the stage's node, in parts of it from its top left corner: a worn piece let go there,
    /// or `body_slack` beside it, stays on; further away it comes off. `None` while the host cannot say: the whole stage is
    /// the body.
    pub fn place_body(&mut self, area: Option<Vec<Rect>>) {
        self.wear.body = area.map_or(BodyPlaces::Whole, BodyPlaces::At);
    }

    /// The host can't answer a [`BodyAsk`] yet, and will: until then a worn piece let go on the stage stays on. Places it told
    /// before stay.
    pub fn body_not_ready(&mut self) {
        if self.wear.body == BodyPlaces::Whole {
            self.wear.body = BodyPlaces::Unknown;
        }
    }

    /// Nothing is dragged any more; the rest of the press is no click.
    pub(crate) fn cancel_drag(&mut self) -> bool {
        let dragging = self.dragged().is_some();
        if let Some(grab) = self.wear.grab.as_mut().filter(|_| dragging) {
            grab.cancelled = true;
        }
        dragging
    }

    /// Whether the slot number `index` takes `row`.
    pub(crate) fn slot_fits(&self, index: usize, row: &ItemRow) -> bool {
        self.data.slots.get(index).is_some_and(|(id, l)| !l.all && row.info.fits.contains(id))
    }

    /// What letting go here does.
    fn drop_intent(&self) -> Option<InventoryIntent> {
        let (stack, grab) = (self.dragged()?, self.wear.grab.as_ref()?);
        let row = self.view.row(stack)?;
        let slot: RecordId = match (grab.from, grab.over) {
            // Where it is worn already there is nothing to do (the same request would take it off).
            (_, Over::Slot(i)) => self.data.slots.get(i).filter(|(id, _)| self.slot_fits(i, row) && !row.slots.contains(id))?.0.clone(),
            // Beside the body counts too: the whole side is the character's (owner 2026-12-16).
            (From::List, Over::Stage(_)) if !row.is_equipped() => self.target_slot(stack)?,
            (From::List, _) | (_, Over::Column) => return None,
            (from, over) => match (from, self.on_body(over)?) {
                (From::Slot(i), false) => self.data.slots.get(i)?.0.clone(),
                (From::Body, false) => row.slots.first()?.clone(),
                _ => return None,
            },
        };
        Some(InventoryIntent::Wear { stack, slot })
    }
}

/// The laid-out nodes a drag goes over.
#[derive(SystemParam)]
pub(crate) struct Ground<'w, 's> {
    nodes: Query<'w, 's, (&'static ComputedNode, &'static UiGlobalTransform)>,
    ui_scale: Option<Res<'w, UiScale>>,
}

impl Ground<'_, '_> {
    /// A pointer's place in logical pixels of the UI.
    fn point(&self, pointer: Vec2) -> Vec2 {
        pointer / self.ui_scale.as_ref().map_or(1.0, |s| s.0)
    }

    fn rect(&self, node: Entity) -> Option<Rect> {
        let (node, at) = self.nodes.get(node).ok()?;
        let scale = node.inverse_scale_factor();
        Some(Rect::from_center_size(at.translation * scale, node.size() * scale))
    }

    /// `slack`: how near the body is on it, pixels.
    fn over(&self, parts: &WearParts, at: Vec2, slack: f32) -> Over {
        let on = |node: Entity| self.rect(node).is_some_and(|r| r.contains(at));
        if let Some(i) = (0..).map_while(|i| parts.slot(i)).position(on) {
            return Over::Slot(i);
        }
        if on(parts.column()) {
            return Over::Column;
        }
        if on(parts.list_side()) {
            return Over::List;
        }
        let stage = self.rect(parts.stage()).filter(|r| r.contains(at));
        stage.map_or(Over::Elsewhere, |r| Over::Stage(StagePoint { at: at - r.min, size: r.size(), slack }))
    }
}

/// The things a press can take hold of.
#[derive(SystemParam)]
pub(crate) struct Holds<'w, 's> {
    cells: Query<'w, 's, &'static InventoryCell>,
    slots: Query<'w, 's, &'static WearSlotCell>,
    parents: Query<'w, 's, &'static ChildOf>,
}

type Open = (&'static mut InventoryScreen, &'static WearParts, &'static WearStage);

impl Holds<'_, '_> {
    /// The open Wear view `entity` is a handle of.
    fn root(&self, entity: Entity, screens: &Query<Open>) -> Option<Entity> {
        let root = screen_of(entity, &self.parents, |e| screens.contains(e))?;
        let (screen, parts, _) = screens.get(root).ok()?;
        let handle = self.cells.contains(entity) || self.slots.contains(entity) || entity == parts.stage();
        (handle && screen.layout == InventoryLayout::Wear).then_some(root)
    }
}

pub(crate) fn on_wear_press(press: On<PointerPress>, holds: Holds, ground: Ground, mut screens: Query<Open>, mut ask: MessageWriter<BodyAsk>) {
    if press.button != PointerButton::Primary {
        return;
    }
    let Some(root) = holds.root(press.entity, &screens) else { return };
    let Ok((mut screen, parts, _)) = screens.get_mut(root) else { return };
    if screen.count_dialog().is_some() {
        return;
    }
    let at = ground.point(press.pointer.position);
    let (from, stack) = if let Ok(cell) = holds.cells.get(press.entity) {
        (From::List, cell.0)
    } else if let Ok(slot) = holds.slots.get(press.entity) {
        (From::Slot(slot.0), screen.worn_at(slot.0))
    } else {
        if let Some(stage) = ground.rect(parts.stage()) {
            ask.write(BodyAsk { screen: root, at: Some((at - stage.min) / stage.size().max(Vec2::ONE)) });
        }
        (From::Body, None)
    };
    let ghost = screen.wear.grab.take().and_then(|g| g.ghost);
    screen.wear.grab = Some(Grab { from, stack, moved: false, cancelled: false, at, over: Over::default(), ghost });
}

pub(crate) fn on_wear_drag(
    drag: On<PointerDrag>,
    holds: Holds,
    ground: Ground,
    style: Res<InventoryGridStyle>,
    mut screens: Query<Open>,
    mut ask: MessageWriter<BodyAsk>,
) {
    if drag.button != PointerButton::Primary {
        return;
    }
    let Some(root) = holds.root(drag.entity, &screens) else { return };
    let Ok((mut screen, parts, _)) = screens.get_mut(root) else { return };
    let at = ground.point(drag.pointer.position);
    let over = ground.over(parts, at, style.body_slack);
    let Some(grab) = &mut screen.wear.grab else { return };
    if !grab.moved && drag.distance.length() >= style.drag_start {
        grab.moved = true;
        if grab.from != From::Body {
            ask.write(BodyAsk { screen: root, at: None });
        }
    }
    (grab.at, grab.over) = (at, over);
}

pub(crate) fn on_wear_drag_end(
    end: On<PointerDragEnd>,
    holds: Holds,
    mut screens: Query<Open>,
    mut out: MessageWriter<InventoryEvent>,
) {
    if end.button != PointerButton::Primary {
        return;
    }
    let Some(root) = holds.root(end.entity, &screens) else { return };
    let Ok((mut screen, _, _)) = screens.get_mut(root) else { return };
    if let Some(intent) = screen.drop_intent() {
        out.write(InventoryEvent { screen: root, intent });
    }
    screen.end_grab();
}

/// Run condition: a button of a pointer went down or up (a moving pointer is the observers' work).
pub(crate) fn button_moved(mut inputs: MessageReader<PointerInput>) -> bool {
    inputs.read().filter(|i| matches!(i.action, PointerAction::Press(_) | PointerAction::Release(_))).count() > 0
}

/// A right press cancels a drag wherever the pointer is; a release that reached no handle (its cell is gone) ends it too.
pub(crate) fn watch_drag(mut inputs: MessageReader<PointerInput>, mut screens: Query<&mut InventoryScreen>) {
    for input in inputs.read() {
        for mut screen in &mut screens {
            match input.action {
                PointerAction::Press(PointerButton::Secondary) => {
                    screen.cancel_drag();
                }
                PointerAction::Release(PointerButton::Primary) if screen.drag_spent() => screen.end_grab(),
                _ => {}
            }
        }
    }
}

/// The dragged item's picture under the pointer.
#[allow(clippy::too_many_arguments)] // system parameters
pub(crate) fn sync_wear_ghost(
    mut commands: Commands,
    style: Res<InventoryGridStyle>,
    server: Option<Res<AssetServer>>,
    mut images: Option<ResMut<RichImages>>,
    mut screens: Query<(&mut InventoryScreen, &ComputedNode)>,
    mut nodes: Query<&mut Node>,
) {
    for (mut screen, root) in &mut screens {
        let left_over = screen.wear.grab.as_ref().is_some_and(|g| g.ghost.is_some()) && screen.dragged().is_none();
        if left_over || !screen.wear.ghosts.is_empty() {
            let last = if left_over { screen.wear.grab.as_mut().and_then(|g| g.ghost.take()) } else { None };
            for ghost in screen.wear.ghosts.drain(..).chain(last) {
                commands.entity(ghost).try_despawn();
            }
        }
        let Some(stack) = screen.dragged() else { continue };
        let side = style.quiet(root.size().y * root.inverse_scale_factor()).cell.y;
        let Some((at, ghost)) = screen.wear.grab.as_ref().map(|g| (g.at - side / 2.0, g.ghost)) else { continue };
        if let Some(ghost) = ghost {
            if let Ok(mut node) = nodes.get_mut(ghost) {
                (node.left, node.top) = (Val::Px(at.x), Val::Px(at.y));
            }
            continue;
        }
        let Some(info) = screen.view.row(stack).map(|r| r.info.clone()) else { continue };
        let node = Node { position_type: PositionType::Absolute, left: Val::Px(at.x), top: Val::Px(at.y), width: Val::Px(side), height: Val::Px(side), ..Node::default() };
        let ghost = commands.spawn((part("sf-wear-drag"), node, GlobalZIndex(sf_ui_bevy::MESSAGE_BOX_Z - 1), Pickable::IGNORE)).id();
        let icon = info.icon.as_ref().and_then(|icon| images.as_deref_mut()?.resolve(icon, server.as_deref()));
        set_picture(&mut commands, ghost, &mut None, Some(&info), icon, (PictureRank::FocusedCell, bevy_color::Color::WHITE));
        if let Some(grab) = &mut screen.wear.grab {
            grab.ghost = Some(ghost);
        }
    }
}

/// The picture under the pointer is a window-level node: it goes with its screen.
pub(crate) fn on_wear_screen_gone(removed: On<Remove<InventoryScreen>>, screens: Query<&InventoryScreen>, mut commands: Commands) {
    let Ok(screen) = screens.get(removed.entity) else { return };
    for ghost in screen.wear.ghosts.iter().copied().chain(screen.wear.grab.as_ref().and_then(|g| g.ghost)) {
        commands.entity(ghost).try_despawn();
    }
}

impl InventoryScreen {
    /// The press is over: its picture goes at the next frame.
    pub(crate) fn end_grab(&mut self) {
        if let Some(grab) = self.wear.grab.take() {
            self.wear.ghosts.extend(grab.ghost);
            if grab.moved {
                self.wear.hover = None;
            }
        }
    }
}
