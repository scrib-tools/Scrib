//! Drag and drop in the Wear view (`wear_drag.rs`), through the pointer events picking sends, in their order.

use super::all_tests::{opened, screen, sent};
use super::*;
use crate::wear_drag::BodyAsk;
use bevy::picking::events::{PointerDrag, PointerDragEnd, PointerPress, PointerRelease};
use bevy::picking::pointer::{PointerAction, PointerButton, PointerInput};
use bevy_ecs::message::Messages;
use sf_rpg::{RecordId, StackId};

const PRIMARY: PointerButton = PointerButton::Primary;

fn middle(ui: &Ui, entity: Entity) -> Vec2 {
    let (lo, hi) = rect_of(ui, entity);
    lo.midpoint(hi)
}

fn press(ui: &mut Ui, entity: Entity, at: Vec2) {
    let (mut pointer, hit) = pointer_hit(ui);
    pointer.position = at;
    ui.world_mut().trigger(PointerPress { entity, pointer, hit, button: PRIMARY, count: 1 });
    ui.frames(1);
}

fn drag(ui: &mut Ui, entity: Entity, from: Vec2, to: Vec2) {
    let (mut pointer, _) = pointer_hit(ui);
    pointer.position = to;
    ui.world_mut().trigger(PointerDrag { entity, pointer, button: PRIMARY, distance: to - from, delta: to - from });
    ui.frames(2);
}

/// Let go over `entity` itself when `click`: picking sends the click too, also after a drag.
fn release(ui: &mut Ui, entity: Entity, at: Vec2, from: Vec2, click: bool) {
    let (mut pointer, hit) = pointer_hit(ui);
    pointer.position = at;
    // What the button widget (not in this rig) makes of picking's click, which comes after a drag too.
    if click {
        assert!(ui.world().get::<bevy_ui_widgets::ActivateOnPress>(entity).is_none(), "it answers the release");
        ui.world_mut().trigger(Activate { entity });
    }
    ui.world_mut().trigger(PointerRelease { entity, pointer: pointer.clone(), hit, button: PRIMARY });
    if at != from {
        ui.world_mut().trigger(PointerDragEnd { entity, pointer, button: PRIMARY, distance: at - from });
    }
    // One frame: the asked intents are still there.
    ui.frames(1);
}

/// A whole drag of `entity` to `to`; what it asked for.
fn carry(ui: &mut Ui, entity: Entity, to: Vec2) -> Vec<InventoryIntent> {
    let from = middle(ui, entity);
    press(ui, entity, from);
    drag(ui, entity, from, to);
    release(ui, entity, to, from, false);
    wears(ui)
}

fn wears(ui: &mut Ui) -> Vec<InventoryIntent> {
    sent(ui).into_iter().filter(|i| !matches!(i, InventoryIntent::Focused(_))).collect()
}

struct Places {
    body: Vec2,
    list: Vec2,
    slots: Vec<Entity>,
}

fn places(ui: &Ui, root: Entity) -> Places {
    let parts = ui.world().get::<WearParts>(root).unwrap();
    let (lo, hi) = rect_of(ui, parts.stage());
    let (top, bottom) = rect_of(ui, parts.list_side());
    Places {
        body: Vec2::new(lo.x + (hi.x - lo.x) * 0.3, lo.midpoint(hi).y),
        list: Vec2::new(top.x.midpoint(bottom.x), bottom.y - 10.0),
        slots: (0..4).map(|i| parts.slot(i).unwrap()).collect(),
    }
}

/// A piece of the "All" list that is (not) worn and fits `slot`.
fn piece(ui: &Ui, root: Entity, slot: &str, worn: bool) -> (StackId, Entity) {
    let s = screen(ui, root);
    let fits = |r: &sf_ui_inventory::ItemRow| r.is_equipped() == worn && r.info.fits.contains(&RecordId::new(slot));
    let stack = s.fitting().iter().copied().find(|x| fits(s.view.row(*x).unwrap())).expect("the demo has one");
    (stack, ui.world().get::<WearParts>(root).unwrap().cell_of(stack).unwrap())
}

#[test]
fn a_piece_dropped_on_the_body_or_on_a_slot_it_fits_is_worn_and_elsewhere_nothing_happens() {
    let (mut ui, root) = opened(12);
    let at = places(&ui, root);
    let (stack, cell) = piece(&ui, root, "hand", false);
    sent(&mut ui);
    let wear = vec![InventoryIntent::Wear { stack, slot: RecordId::new("hand") }];
    assert_eq!(carry(&mut ui, cell, at.body), wear, "on the body: the slot the rules give");
    let slots: Vec<Vec2> = at.slots.iter().map(|s| middle(&ui, *s)).collect();
    assert_eq!(carry(&mut ui, cell, slots[2]), wear, "on its slot");
    for (to, name) in [(slots[0], "All"), (slots[1], "a slot it does not fit"), (at.list, "the list")] {
        assert_eq!(carry(&mut ui, cell, to), vec![], "on {name}");
    }
    // Beside the body too, wherever the host says the body is: the whole side is the character's.
    let node = ui.world().get::<WearParts>(root).unwrap().stage();
    let width = { let n = ui.world().get::<ComputedNode>(node).unwrap(); n.size().x * n.inverse_scale_factor() };
    let margin = ui.world().resource::<InventoryGridStyle>().body_slack;
    // `at.body` is at 0.3 of the node's width; the body begins `gap` pixels to its right.
    for (gap, want) in [(margin + 2.0, wear.clone()), (margin - 2.0, wear)] {
        let body = Rect::new(0.3 + gap / width, 0.0, 1.0, 1.0);
        ui.world_mut().get_mut::<InventoryScreen>(root).unwrap().answer_body(None, Some(vec![body]));
        assert_eq!(carry(&mut ui, cell, at.body), want, "{gap} px beside the body");
    }
}

#[test]
fn during_a_drag_the_picture_follows_the_slots_answer_and_nothing_moves() {
    let (mut ui, root) = opened(12);
    let at = places(&ui, root);
    let (stack, cell) = piece(&ui, root, "hand", false);
    let (from, hand) = (middle(&ui, cell), middle(&ui, at.slots[2]));
    let before = (screen(&ui, root).fitting().to_vec(), screen(&ui, root).focused());
    press(&mut ui, cell, from);
    drag(&mut ui, cell, from, hand);
    assert_eq!(screen(&ui, root).dragged(), Some(stack));
    let class = |ui: &Ui, i: usize| ui.class_of(at.slots[i]);
    assert!(class(&ui, 2).contains("takes") && class(&ui, 2).contains("over"), "{}", class(&ui, 2));
    assert!([0, 1, 3].iter().all(|i| class(&ui, *i).contains("aside")), "the others step back");
    let ghosts = |ui: &mut Ui| {
        let all: Vec<(Entity, String)> = ui.world_mut().query::<(Entity, &Node)>().iter(ui.world()).map(|(e, _)| (e, ui.class_of(e))).collect();
        all.into_iter().filter(|(_, c)| c == "sf-wear-drag").map(|(e, _)| e).collect::<Vec<_>>()
    };
    let ghost = ghosts(&mut ui);
    assert_eq!(ghost.len(), 1);
    assert!(middle(&ui, ghost[0]).distance(hand) < 2.0, "the picture is under the pointer");
    // The mouse rests on a slot and on another cell: no camera, no list, no focus.
    hover(&mut ui, at.slots[1]);
    let (_, other) = piece(&ui, root, "head", true);
    hover(&mut ui, other);
    ui.frames(60);
    let s = screen(&ui, root);
    assert!(s.on_all() && !s.wear_aimed(), "the camera stays");
    assert_eq!((s.fitting().to_vec(), s.focused()), before, "the list stays");
    drag(&mut ui, cell, from, at.body);
    assert!(screen(&ui, root).body_takes(), "the body shows that it takes it");
    release(&mut ui, cell, at.body, from, false);
    ui.frames(2);
    assert!(ghosts(&mut ui).is_empty() && !screen(&ui, root).body_takes());
    assert!((0..4).all(|i| !class(&ui, i).contains("aside")), "the slots are as before");
}

#[test]
fn a_worn_piece_comes_off_from_its_slot_and_from_the_body() {
    let (mut ui, root) = opened(12);
    let at = places(&ui, root);
    let (stack, worn_cell) = piece(&ui, root, "head", true);
    sent(&mut ui);
    let off = vec![InventoryIntent::Wear { stack, slot: RecordId::new("head") }];
    let head = at.slots[1];
    assert_eq!(carry(&mut ui, head, at.list), off, "from the slot to the list");
    assert_eq!(carry(&mut ui, head, at.body), vec![], "back on the body: it stays on");
    let itself = middle(&ui, head) + Vec2::new(8.0, 0.0);
    assert_eq!(carry(&mut ui, head, itself), vec![], "back on its slot");
    assert_eq!(carry(&mut ui, worn_cell, at.body), vec![], "worn already: the drop does not take it off");
    assert_eq!(carry(&mut ui, at.slots[3], at.list), vec![], "an empty slot has nothing to drag");

    // From the body: the host says what is there.
    let stage = ui.world().get::<WearParts>(root).unwrap().stage();
    for (said, want) in [(Some(stack), off.clone()), (None, vec![])] {
        ui.world_mut().resource_mut::<Messages<BodyAsk>>().clear();
        press(&mut ui, stage, at.body);
        let asks: Vec<BodyAsk> = ui.world_mut().resource_mut::<Messages<BodyAsk>>().drain().collect();
        assert!(asks.len() == 1 && asks[0].at.is_some_and(|p| (p - Vec2::new(0.3, 0.5)).length() < 0.01), "{asks:?}");
        ui.world_mut().get_mut::<InventoryScreen>(root).unwrap().answer_body(said, None);
        drag(&mut ui, stage, at.body, at.list);
        assert_eq!(screen(&ui, root).dragged(), said);
        release(&mut ui, stage, at.list, at.body, false);
        assert_eq!(wears(&mut ui), want, "host said {said:?}");
    }
}

#[test]
fn a_small_move_is_a_click_a_drag_never_is_and_right_click_or_back_cancels() {
    let (mut ui, root) = opened(12);
    let at = places(&ui, root);
    let (stack, cell) = piece(&ui, root, "hand", false);
    let from = middle(&ui, cell);
    let wear = vec![InventoryIntent::Wear { stack, slot: RecordId::new("hand") }];
    sent(&mut ui);
    let near = from + Vec2::new(3.0, 0.0);
    press(&mut ui, cell, from);
    assert_eq!(wears(&mut ui), vec![], "nothing on the press: it may become a drag");
    drag(&mut ui, cell, from, near);
    assert_eq!(screen(&ui, root).dragged(), None);
    release(&mut ui, cell, near, from, true);
    assert_eq!(wears(&mut ui), wear, "under the threshold: a click");
    // Out and back on its own cell: picking still sends a click.
    press(&mut ui, cell, from);
    drag(&mut ui, cell, from, at.body);
    drag(&mut ui, cell, from, near);
    release(&mut ui, cell, near, from, true);
    assert_eq!(wears(&mut ui), vec![], "a drag is no click");
    // Over the body the right button, then Back, cancels; letting go there does nothing.
    for right in [true, false] {
        press(&mut ui, cell, from);
        drag(&mut ui, cell, from, at.body);
        assert!(screen(&ui, root).body_takes());
        if right {
            let (pointer, _) = pointer_hit(&mut ui);
            let input = PointerInput::new(pointer.id, pointer.location().clone(), PointerAction::Press(PointerButton::Secondary));
            ui.world_mut().write_message(input);
            ui.frames(2);
        } else {
            ui.tap(GamepadButton::East);
        }
        assert_eq!(screen(&ui, root).dragged(), None, "cancelled");
        release(&mut ui, cell, at.body, from, false);
        assert_eq!(wears(&mut ui), vec![]);
    }
    assert!(ui.world().get::<InventoryScreen>(root).is_some_and(|s| s.layout == InventoryLayout::Wear), "Back did not close the screen");
}

/// The host's answer comes after the move that asked, and the pointer rests: it counts for a worn piece's drop. Until a host
/// that will answer has, the stage is neither the body nor beside it, and the piece stays on. An item of the list needs no
/// answer: anywhere on the stage it is worn.
#[test]
fn an_answer_after_the_last_move_counts_for_a_worn_pieces_drop() {
    let (mut ui, root) = opened(12);
    let at = places(&ui, root);
    let (stack, cell) = piece(&ui, root, "hand", false);
    let (from, head) = (middle(&ui, cell), middle(&ui, at.slots[1]));
    let (whole, away) = (Rect::new(0.0, 0.0, 1.0, 1.0), Rect::new(0.9, 0.0, 1.0, 0.1));
    let wear = vec![InventoryIntent::Wear { stack, slot: RecordId::new("hand") }];
    let (worn, _) = piece(&ui, root, "head", true);
    let off = vec![InventoryIntent::Wear { stack: worn, slot: RecordId::new("head") }];
    let host = |ui: &mut Ui, area: Option<Rect>| {
        let mut screen = ui.world_mut().get_mut::<InventoryScreen>(root).unwrap();
        match area {
            Some(area) => screen.answer_body(None, Some(vec![area])),
            None => screen.body_not_ready(),
        }
    };
    sent(&mut ui);
    for (area, from_list, from_slot) in [(None, wear.clone(), vec![]), (Some(away), wear.clone(), off), (Some(whole), wear, vec![])] {
        press(&mut ui, cell, from);
        drag(&mut ui, cell, from, at.body);
        host(&mut ui, area);
        assert_eq!(screen(&ui, root).body_takes(), !from_list.is_empty(), "{area:?}");
        release(&mut ui, cell, at.body, from, false);
        assert_eq!(wears(&mut ui), from_list, "from the list, {area:?}");
        press(&mut ui, at.slots[1], head);
        drag(&mut ui, at.slots[1], head, at.body);
        release(&mut ui, at.slots[1], at.body, head, false);
        assert_eq!(wears(&mut ui), from_slot, "from the slot, {area:?}");
    }
    // Places told before stay while the host prepares again.
    host(&mut ui, None);
    press(&mut ui, cell, from);
    drag(&mut ui, cell, from, at.body);
    assert!(screen(&ui, root).body_takes());
}

#[test]
fn the_overrides_of_the_slack_beside_the_body_and_the_drag_start_change_what_a_drop_and_a_press_do() {
    let (mut ui, root) = opened(12);
    let at = places(&ui, root);
    let (_, cell) = piece(&ui, root, "hand", false);
    let (worn, _) = piece(&ui, root, "head", true);
    let off = vec![InventoryIntent::Wear { stack: worn, slot: RecordId::new("head") }];
    sent(&mut ui);
    let node = ui.world().get::<WearParts>(root).unwrap().stage();
    let width = { let n = ui.world().get::<ComputedNode>(node).unwrap(); n.size().x * n.inverse_scale_factor() };
    // The body begins 100 px to the right of the drop.
    let body = Rect::new(0.3 + 100.0 / width, 0.0, 1.0, 1.0);
    for (slack, want) in [(24.0, off), (400.0, vec![])] {
        ui.world_mut().resource_mut::<InventoryGridStyle>().body_slack = slack;
        ui.world_mut().get_mut::<InventoryScreen>(root).unwrap().answer_body(None, Some(vec![body]));
        assert_eq!(carry(&mut ui, at.slots[1], at.body), want, "slack {slack}");
    }
    // A move of 20 px is a drag at 6 and a click at 40.
    let from = middle(&ui, cell);
    for (start, dragged) in [(6.0, true), (40.0, false)] {
        ui.world_mut().resource_mut::<InventoryGridStyle>().drag_start = start;
        press(&mut ui, cell, from);
        drag(&mut ui, cell, from, from + Vec2::new(20.0, 0.0));
        assert_eq!(screen(&ui, root).dragged().is_some(), dragged, "start {start}");
        release(&mut ui, cell, from + Vec2::new(20.0, 0.0), from, false);
        sent(&mut ui);
    }
}
