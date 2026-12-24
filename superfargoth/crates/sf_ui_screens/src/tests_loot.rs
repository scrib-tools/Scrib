//! The container screen as the player reads it: the focused item's panel between the two grids, its comparison, the footer.

use super::*;
use sf_rpg::StackId;

/// The demo chest beside a bag of `stacks`, with the bag's records and every icon there.
fn open_loot(stacks: usize, chest: demo::DemoContainer) -> (Ui, Entity) {
    let mut ui = Ui::with(|app| {
        app.init_resource::<ContainerIntents>().add_systems(Update, collect_container.after(ScreenSystems::Sync));
        let mut images = app.world_mut().get_resource_or_init::<sf_ui_bevy::RichImages>();
        for name in ["weapon", "armor", "food", "misc", "all", "gear"] {
            images.insert(format!("demo/{name}.png"), Handle::default());
        }
    });
    let mut inventory = DemoInventory::new(stacks);
    inventory.catalog.icons = true;
    let screen = chest.screen(&inventory).with_data(carry_data());
    ui.world_mut().insert_resource(inventory);
    ui.world_mut().insert_resource(chest);
    let root = ui.open("container", screen);
    ui.frames(4);
    (ui, root)
}

/// The panel's name, number and difference.
fn panel(ui: &Ui, root: Entity) -> [String; 3] {
    let [_, name, number, delta, _] = container(ui, root).1.detail();
    [name, number, delta].map(|e| ui.text_of(e))
}

/// The footer's hints that hold now, each its key and its word.
pub(super) fn footer(ui: &Ui, root: Entity) -> Vec<String> {
    let hints = container(ui, root).1.hints();
    hints.into_iter().filter(|h| *ui.world().get::<Visibility>(*h).unwrap() != Visibility::Hidden).map(|h| ui.text_of(h)).collect()
}

/// `stack`'s damage in the panel's words.
fn damage(ui: &Ui, root: Entity, side: ContainerSide, stack: StackId) -> f64 {
    container(ui, root).0.view(side).row(stack).unwrap().info.stat("damage").unwrap()
}

fn focus_on(ui: &mut Ui, root: Entity, side: ContainerSide, stack: StackId) {
    let mut screen = ui.world_mut().get_mut::<ContainerScreen>(root).unwrap();
    screen.set_active(side);
    screen.view_mut(side).set_focus(Some(stack));
    ui.frames(3);
}

/// The blade the player wears.
fn worn_blade(ui: &Ui, root: Entity) -> StackId {
    let rows = container(ui, root).0.player.rows();
    *rows.iter().find(|(_, r)| r.is_equipped() && r.info.stat("damage").is_some()).expect("a worn blade").0
}

#[test]
fn the_panel_compares_a_chests_blade_with_the_worn_one() {
    let (mut ui, root) = open_loot(12, demo::DemoContainer::default());
    let blade = stack_named(&ui, root, ContainerSide::Container, "blade 901");
    focus_on(&mut ui, root, ContainerSide::Container, blade);
    let worn = worn_blade(&ui, root);
    let (theirs, mine) = (damage(&ui, root, ContainerSide::Container, blade), damage(&ui, root, ContainerSide::Player, worn));
    let [name, number, delta] = panel(&ui, root);
    assert_eq!((name.as_str(), number), ("blade 901", format!("{theirs:.0}")));
    let wanted = if (theirs - mine).abs() < 0.05 { "=".to_owned() } else { format!("{:+.0}", theirs - mine) };
    assert_eq!(delta, wanted, "{theirs} against {mine}");

    // The worn one itself has a number and nothing to be compared with; bread has neither.
    focus_on(&mut ui, root, ContainerSide::Player, worn);
    assert_eq!(panel(&ui, root)[1..], [format!("{mine:.0}"), String::new()]);
    let bread = stack_named(&ui, root, ContainerSide::Container, "bread");
    focus_on(&mut ui, root, ContainerSide::Container, bread);
    assert_eq!(panel(&ui, root), ["bread".to_owned(), String::new(), String::new()]);
}

/// A stack id belongs to one holder: the same id on both sides is two items.
#[test]
fn equal_ids_on_both_sides_show_the_right_item() {
    // The bag's first stacks are blades: the chest's one gets the id of one of them.
    let mut loadout = sf_rpg::Loadout::new();
    loadout.add(sf_rpg::RecordId::new("blade_901"), 1, sf_rpg::Attrs::new()).unwrap();
    let (mut ui, root) = open_loot(12, demo::DemoContainer { loadout });
    let blade = stack_named(&ui, root, ContainerSide::Container, "blade 901");
    assert_eq!(blade, worn_blade(&ui, root), "the case this is about");
    let (theirs, mine) = (damage(&ui, root, ContainerSide::Container, blade), damage(&ui, root, ContainerSide::Player, blade));
    let compared = |ui: &Ui| container(ui, root).0.compare.as_ref().map(|c| c.worn);
    for _ in 0..2 {
        ui.tap(GamepadButton::RightTrigger);
        focus_on(&mut ui, root, ContainerSide::Player, blade);
        let own = container(&ui, root).0.player.row(blade).unwrap().info.name.clone();
        assert_eq!(panel(&ui, root), [own, format!("{mine:.0}"), String::new()]);
        assert_eq!(compared(&ui), Some(true), "it is what the player wears");
        ui.tap(GamepadButton::LeftTrigger);
        ui.frames(2);
        let [name, number, delta] = panel(&ui, root);
        assert_eq!((name.as_str(), number), ("blade 901", format!("{theirs:.0}")));
        assert!(!delta.is_empty(), "compared with the worn one of the same id");
        assert_eq!(compared(&ui), Some(false), "the chest's is not worn");
    }
}

/// Every part of the screen that has a place, except the frame that marks the focused cell and the panel's running text.
fn places(ui: &Ui, root: Entity) -> Vec<(Entity, Vec2, Vec2)> {
    let parts = container(ui, root).1;
    let [panel, name, _, _, line] = parts.detail();
    let mut out = Vec::new();
    let mut open = vec![root];
    while let Some(e) = open.pop() {
        if ui.world().get::<Node>(e).is_none() || ui.class_of(e).contains("sf-carry-focus") {
            continue;
        }
        // Of the footer's words only the places count, and of the panel's texts only where they start.
        let hint = parts.hints().contains(&e);
        if !hint {
            let (min, max) = rect_of(ui, e);
            out.push((e, min, max));
            if e != panel {
                open.extend(ui.world().get::<Children>(e).into_iter().flatten());
            }
        }
    }
    out.extend([name, line].map(|e| (e, rect_of(ui, e).0, Vec2::ZERO)));
    out
}

#[test]
fn hovering_moves_and_resizes_nothing() {
    let (mut ui, root) = open_loot(12, demo::DemoContainer::default());
    let cells: Vec<Entity> = ContainerSide::BOTH.into_iter().flat_map(|side| container(&ui, root).1.cells(side).collect::<Vec<_>>()).collect();
    let bound: Vec<Entity> = cells.into_iter().filter(|c| ui.world().get::<InventoryCell>(*c).is_some_and(|c| c.0.is_some())).collect();
    assert_eq!(bound.len(), 5 + 12);
    hover(&mut ui, bound[0]);
    ui.frames(3);
    let before = places(&ui, root);
    let mut names = std::collections::BTreeSet::new();
    let mut numbers = Vec::new();
    for cell in bound {
        hover(&mut ui, cell);
        ui.frames(3);
        names.insert(panel(&ui, root)[0].clone());
        let number = container(&ui, root).1.detail()[2];
        if !ui.text_of(number).is_empty() {
            numbers.push(rect_of(&ui, number).0);
        }
        let now = places(&ui, root);
        assert_eq!(now.len(), before.len());
        for ((e, min, max), (_, was_min, was_max)) in now.iter().zip(&before) {
            assert!((*min - *was_min).length() < 0.5 && (*max - *was_max).length() < 0.5, "{} moved: {was_min}..{was_max} to {min}..{max}", ui.class_of(*e));
        }
    }
    assert!(names.len() > 10, "the panel followed: {names:?}");
    assert!(numbers.len() > 2 && numbers.iter().all(|at| (*at - numbers[0]).length() < 0.5), "one place for the number: {numbers:?}");
}

/// Large text and a name of several lines: both grids still begin at one height, and what stands under an item's number keeps its
/// place for an item that has none.
#[test]
fn large_text_and_a_long_name_keep_the_grids_level_and_the_panel_still() {
    let (mut ui, root) = open_loot(12, demo::DemoContainer::default());
    ui.world_mut().resource_mut::<UiSettings>().text_scale = 1.5;
    ui.world_mut().get_mut::<ContainerScreen>(root).unwrap().title = "The weathered lantern of the seventh keeper at Harrow Bridge".into();
    ui.frames(4);
    let tops = ContainerSide::BOTH.map(|side| rect_of(&ui, container(&ui, root).1.cells(side).next().unwrap()).0.y);
    assert!((tops[0] - tops[1]).abs() < 0.5, "{tops:?}");
    let title = container(&ui, root).1.title(ContainerSide::Container);
    let (min, max) = rect_of(&ui, title);
    assert!(max.y - min.y > 70.0, "the case this is about: more than one line of large text, {min}..{max}");

    let mut lines = Vec::new();
    for name in ["blade 901", "bread"] {
        let stack = stack_named(&ui, root, ContainerSide::Container, name);
        focus_on(&mut ui, root, ContainerSide::Container, stack);
        lines.push(rect_of(&ui, container(&ui, root).1.detail()[4]).0.y);
    }
    assert!((lines[0] - lines[1]).abs() < 0.5, "{lines:?}");
}

#[test]
fn an_empty_chest_says_so() {
    let (mut ui, root) = open_loot(3, demo::DemoContainer { loadout: sf_rpg::Loadout::new() });
    let empty = |ui: &Ui, side| {
        let e = container(ui, root).1.empty(side);
        shown(ui, e).then(|| ui.text_of(e))
    };
    assert_eq!(empty(&ui, ContainerSide::Container).as_deref(), Some("Nothing here"));
    assert_eq!(empty(&ui, ContainerSide::Player), None);
    // Everything put into it: now the bag is the empty one, and says so.
    for _ in 0..3 {
        ui.tap(GamepadButton::South);
        ui.frames(2);
    }
    assert_eq!(empty(&ui, ContainerSide::Container), None);
    assert_eq!(empty(&ui, ContainerSide::Player).as_deref(), Some("Nothing here"));
}

/// The footer says what each key does now; one that does nothing is hidden, and Take all and Back are clicked too.
#[test]
fn the_footer_says_what_the_keys_do() {
    let (mut ui, root) = open_loot(12, demo::DemoContainer::default());
    let said = |ui: &Ui| -> Vec<String> {
        let hints = container(ui, root).1.hints();
        let on = hints.into_iter().filter(|h| *ui.world().get::<Visibility>(*h).unwrap() != Visibility::Hidden);
        on.map(|h| ui.text_of(with_class(ui, h, "sf-carry-verb")[0])).collect()
    };
    let bread = stack_named(&ui, root, ContainerSide::Container, "bread");
    focus_on(&mut ui, root, ContainerSide::Container, bread);
    assert_eq!(said(&ui), ["Take", "How many?", "Take all", "Other side", "Back"]);
    let blade = stack_named(&ui, root, ContainerSide::Container, "blade 901");
    focus_on(&mut ui, root, ContainerSide::Container, blade);
    assert_eq!(said(&ui), ["Take", "Take all", "Other side", "Back"], "one piece is not counted");
    ui.tap(GamepadButton::RightTrigger);
    assert_eq!(said(&ui)[0], "Put");
    // The key stands before its word.
    let take_all = container(&ui, root).1.take_all();
    let (key, word) = (with_class(&ui, take_all, "sf-carry-key")[0], with_class(&ui, take_all, "sf-carry-verb")[0]);
    assert!(rect_of(&ui, key).1.x <= rect_of(&ui, word).0.x);

    ui.world_mut().trigger(Activate { entity: take_all });
    ui.frames(3);
    assert!(matches!(take_container(&mut ui)[..], [ContainerIntent::TakeAll { .. }]));
    assert!(!said(&ui).contains(&"Take all".to_owned()) && !said(&ui).contains(&"Other side".to_owned()), "{:?}", said(&ui));
    let close = container(&ui, root).1.close();
    ui.world_mut().trigger(Activate { entity: close });
    ui.frames(2);
    assert!(!ui.world().resource::<ScreenStackRes>().0.is_open("container"));
}

/// The one part named `class` under `root`, and its words.
fn one(ui: &Ui, root: Entity, class: &str) -> (Entity, String) {
    let all = with_class(ui, root, class);
    let e = *all.iter().find(|e| ui.world().get::<sf_ui_bevy::UiPart>(**e).is_some_and(|p| p.0 == class)).unwrap_or_else(|| panic!("no {class}"));
    (e, ui.text_of(e))
}

/// Asks how many trinkets (three) to take.
fn ask(ui: &mut Ui, root: Entity) -> Entity {
    let trinket = stack_named(ui, root, ContainerSide::Container, "trinket 902");
    focus_on(ui, root, ContainerSide::Container, trinket);
    ui.tap(GamepadButton::West);
    ui.frames(2);
    container(ui, root).1.count_dialog()
}

#[test]
fn the_amount_box_names_its_item_and_what_is_asked() {
    let (mut ui, root) = open_loot(12, demo::DemoContainer::default());
    let dialog = ask(&mut ui, root);
    assert_eq!(one(&ui, dialog, "sf-inventory-split-item").1, "trinket 902");
    assert_eq!(one(&ui, dialog, "sf-inventory-split-title").1, "How many to take?");
    assert_eq!(one(&ui, dialog, "sf-inventory-split-total").1, "of 3");
    ui.tap(GamepadButton::East);
    // Of the bag: another item, another question.
    let (several, name) = {
        let rows = container(&ui, root).0.player.rows();
        rows.iter().find(|(_, r)| r.stack.count > 1).map(|(k, r)| (*k, r.info.name.clone())).unwrap()
    };
    focus_on(&mut ui, root, ContainerSide::Player, several);
    ui.tap(GamepadButton::West);
    ui.frames(2);
    assert_eq!(one(&ui, dialog, "sf-inventory-split-item").1, name);
    assert_eq!(one(&ui, dialog, "sf-inventory-split-title").1, "How many to put in?");
}

#[test]
fn a_drag_sets_the_amount_within_the_stack_and_moves_nothing() {
    let (mut ui, root) = open_loot(12, demo::DemoContainer::default());
    let dialog = ask(&mut ui, root);
    let slider = one(&ui, dialog, "sf-inventory-split-bar").0;
    let kept = ["sf-inventory-split", "sf-inventory-split-total", "sf-inventory-split-less", "sf-inventory-split-ok"];
    let places = |ui: &Ui| kept.map(|c| rect_of(ui, one(ui, dialog, c).0));
    let before = places(&ui);
    let (min, max) = before[0];
    let screen = rect_of(&ui, dialog);
    assert!(((min + max) / 2.0 - (screen.0 + screen.1) / 2.0).length() < 1.0, "in the middle of the screen");
    for (to, wanted) in [(2.2, 2), (-40.0, 1), (900.0, 3), (1.0, 1)] {
        drag_slider(&mut ui, slider, to);
        ui.frames(2);
        assert_eq!(container(&ui, root).0.count_dialog().unwrap().2.value(), wanted, "dragged to {to}");
        assert_eq!(one(&ui, dialog, "sf-inventory-split-count").1, wanted.to_string());
        assert_eq!(places(&ui), before);
    }
    // What is behind takes no click.
    let cell = container(&ui, root).1.cells(ContainerSide::Container).next().unwrap();
    ui.world_mut().trigger(Activate { entity: cell });
    ui.frames(2);
    assert!(take_container(&mut ui).is_empty() && container(&ui, root).0.count_dialog().is_some());
    ui.tap(GamepadButton::South);
    assert!(matches!(take_container(&mut ui)[..], [ContainerIntent::Move { count: 1, .. }]));
}

/// The trade window's box has the name and the drag too, though the window only spawns and syncs it.
#[test]
fn the_trades_amount_box_has_a_name_and_a_drag() {
    use sf_rpg_ui::{TradeNav, TradePane};
    let mut ui = Ui::new();
    let root = ui.open("container", tests_services::trade_screen());
    ui.frames(2);
    let name = {
        let view = &mut ui.world_mut().get_mut::<TradeScreen>(root).unwrap().into_inner().view;
        let several = view.shown(TradePane::Provider).into_iter().find(|s| view.available(TradePane::Provider, *s) > 1).unwrap();
        view.focus_row(TradePane::Provider, several);
        view.nav(TradeNav::Quantity);
        view.pane(TradePane::Provider).row(several).unwrap().info.name.clone()
    };
    ui.frames(3);
    let dialog = ui.world().get::<TradeParts>(root).unwrap().count_dialog();
    assert_eq!(one(&ui, dialog, "sf-inventory-split-item").1, name);
    let slider = one(&ui, dialog, "sf-inventory-split-bar").0;
    for (to, wanted) in [(2.0, 2), (0.0, 1)] {
        drag_slider(&mut ui, slider, to);
        ui.frames(1);
        assert_eq!(ui.world().get::<TradeScreen>(root).unwrap().view.count_dialog().unwrap().picker.value(), wanted);
    }
    let screen = rect_of(&ui, dialog);
    assert!(screen.0.length() < 1.0, "the dim ground starts at the screen's corner: {screen:?}");
}

/// Beside a cell in the lower right corner, unseen until its size is known.
#[test]
fn a_tooltip_stays_on_the_screen_and_off_its_cell() {
    let mut ui = Ui::new();
    let root = open_inventory(&mut ui, 40);
    let screen = {
        let target = ui.world().get::<ComputedUiRenderTargetInfo>(root).unwrap();
        target.physical_size().as_vec2()
    };
    {
        // The window in the corner of the screen.
        let mut node = ui.world_mut().get_mut::<Node>(root).unwrap();
        (node.position_type, node.right, node.bottom) = (PositionType::Absolute, Val::Px(0.0), Val::Px(0.0));
    }
    ui.frames(3);
    let (_, parts) = inventory(&ui, root);
    let tip = parts.tooltip().unwrap();
    let bound = parts.cells().filter(|c| ui.world().get::<InventoryCell>(*c).is_some_and(|c| c.0.is_some()));
    let low = bound.max_by(|a, b| rect_of(&ui, *a).1.element_sum().total_cmp(&rect_of(&ui, *b).1.element_sum())).unwrap();
    hover(&mut ui, low);
    let (mut unseen, mut seen) = (0, 0);
    for _ in 0..5 {
        ui.frames(1);
        let (min, max) = rect_of(&ui, tip);
        if *ui.world().get::<Visibility>(tip).unwrap() == Visibility::Hidden {
            unseen += 1;
            continue;
        }
        seen += 1;
        let (cell_min, cell_max) = rect_of(&ui, low);
        assert!(min.min_element() >= -0.5 && max.x <= screen.x + 0.5 && max.y <= screen.y + 0.5, "{min}..{max} on {screen}");
        assert!(max.x <= cell_min.x || min.x >= cell_max.x, "{min}..{max} over its cell {cell_min}..{cell_max}");
    }
    assert!(unseen <= 2 && seen >= 3, "unseen {unseen}, seen {seen}");
}
