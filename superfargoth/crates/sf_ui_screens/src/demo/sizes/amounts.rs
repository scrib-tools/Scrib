//! The screens that show a list, with nothing in it, one thing and fifty: for pictures. Not in the tables of the clip tests, which open each screen
//! once per size already; a screen whose own row has these amounts (`list`, `service list`) is not repeated here.

use bevy_ecs::prelude::*;
use sf_rpg::RecordId;
use sf_rpg::service::{Currency, MerchantMoney, SessionId, TradeConfig};
use sf_rpg_ui::{TradePane, TradeView};

use super::super::{DemoContainer, DemoInventory, id, open_dialogue, topic_name, world};
use super::{SizeCase, container, full_view, journal, open, options, saveload, trade};
use crate::{DialogueScreen, InventoryLayout, InventoryScreen, OptionsScreen, SaveEntryView, SaveLoadMode, SaveLoadScreen, TradeScreen};

/// Named `<screen> <amount>`, so that a part of the name finds a screen with its amounts.
pub const AMOUNTS: &[SizeCase] = &[
    SizeCase { name: "dialogue empty", open: |w, _| talk_of(w, 0) },
    SizeCase { name: "dialogue fifty", open: |w, _| talk_of(w, 50) },
    SizeCase { name: "journal empty", open: |w, _| journal_of(w, 0) },
    SizeCase { name: "journal one", open: |w, _| journal_of(w, 1) },
    SizeCase { name: "journal fifty", open: |w, _| journal_of(w, 50) },
    SizeCase { name: "carry empty", open: |w, _| bag_of(w, InventoryLayout::Carry, 0) },
    SizeCase { name: "carry one", open: |w, _| bag_of(w, InventoryLayout::Carry, 1) },
    SizeCase { name: "carry fifty", open: |w, _| bag_of(w, InventoryLayout::Carry, 50) },
    SizeCase { name: "wear empty", open: |w, _| bag_of(w, InventoryLayout::Wear, 0) },
    SizeCase { name: "wear fifty", open: |w, _| bag_of(w, InventoryLayout::Wear, 50) },
    SizeCase { name: "container empty", open: |w, _| chest_of(w, 0) },
    SizeCase { name: "container one", open: |w, _| chest_of(w, 1) },
    SizeCase { name: "container fifty", open: |w, _| chest_of(w, 50) },
    SizeCase { name: "trade empty", open: |w, _| trade_of(w, 0) },
    SizeCase { name: "trade one", open: |w, _| trade_of(w, 1) },
    SizeCase { name: "trade fifty", open: |w, _| trade_of(w, 50) },
    SizeCase { name: "save empty", open: |w, _| saves_of(w, SaveLoadMode::Save, 0) },
    SizeCase { name: "load empty", open: |w, _| saves_of(w, SaveLoadMode::Load, 0) },
    SizeCase { name: "load one", open: |w, _| saves_of(w, SaveLoadMode::Load, 1) },
    SizeCase { name: "load fifty", open: |w, _| saves_of(w, SaveLoadMode::Load, 50) },
    SizeCase { name: "options one", open: |w, _| options_of(w, 1) },
    SizeCase { name: "options fifty", open: |w, _| options_of(w, 50) },
];

/// A talk after the greeting, with `count` topics to ask about.
fn talk_of(w: &mut World, count: usize) -> Entity {
    let mut demo = world(0, 0);
    let (talk, mut view) = open_dialogue(&mut demo.world);
    let topics: Vec<RecordId> = (0..count).map(|i| id(&topic_name(i))).collect();
    let mut db = sf_rpg::DialogueDb::new();
    for t in &topics {
        db.insert_topic(t.clone(), sf_rpg::TopicEntry { kind: sf_rpg::TopicKind::Conversation, name: t.as_str().into(), responses: Vec::new() });
    }
    view.refresh(&db, &sf_rpg::SessionState::Talking, &topics, &demo.world.topics);
    w.insert_resource(demo);
    w.insert_resource(talk);
    open(w, "dialogue", DialogueScreen::new(view))
}

fn journal_of(w: &mut World, count: usize) -> Entity {
    let root = journal(w, false);
    w.insert_resource(world(count, count));
    root
}

/// The player's bag with `count` stacks.
fn stacks(count: usize) -> DemoInventory {
    let mut bag = DemoInventory::new(count);
    bag.catalog.icons = true;
    bag
}

fn chest(count: usize) -> DemoContainer {
    let loadout = stacks(count).loadout;
    let mut chest = DemoContainer { loadout: sf_rpg::Loadout::new() };
    for stack in loadout.inventory().stacks() {
        chest.loadout.add(stack.item.clone(), stack.count, stack.attrs.clone()).expect("a stack of the demo adds");
    }
    chest
}

fn bag_of(w: &mut World, layout: InventoryLayout, count: usize) -> Entity {
    let root = full_view(w, false, layout);
    let bag = stacks(count);
    let mut screen = w.get_mut::<InventoryScreen>(root).expect("the bag's screen");
    let tabs = screen.data.tabs.clone();
    screen.view = bag.view();
    screen.view.set_tabs(tabs);
    w.insert_resource(bag);
    root
}

fn chest_of(w: &mut World, count: usize) -> Entity {
    let root = container(w, false);
    let (bag, chest) = (stacks(12), chest(count));
    w.get_mut::<crate::ContainerScreen>(root).expect("the chest's screen").container = chest.view(&bag);
    w.insert_resource(chest);
    root
}

/// A trader and a player with `count` stacks each.
fn trade_of(w: &mut World, count: usize) -> Entity {
    let root = trade(w, false);
    let (bag, chest) = (stacks(count), chest(count));
    let config = TradeConfig { currency: Currency { item: id("gold") }, haggle: true };
    let mut view = TradeView::new(SessionId(4), chest.view(&bag), bag.view(), &config, MerchantMoney::Pool(500));
    for (pane, price) in [(TradePane::Provider, 10), (TradePane::Player, 5)] {
        let stacks: Vec<_> = view.pane(pane).rows().iter().map(|(k, _)| *k).collect();
        view.set_prices(pane, stacks.into_iter().map(|s| (s, Some(price))));
    }
    w.entity_mut(root).insert(super::compared(TradeScreen::new(view).with_title("Trader"), &chest, &bag));
    w.insert_resource(bag);
    root
}

fn saves_of(w: &mut World, mode: SaveLoadMode, count: usize) -> Entity {
    let root = saveload(w, false, mode, false);
    let mut model = w.get::<SaveLoadScreen>(root).expect("the saves' screen").model.clone();
    let first = model.entries[0].clone();
    model.entries = (0..count).map(|i| SaveEntryView { id: format!("{i:06}-manual"), order: i as u64, ..first.clone() }).collect();
    w.entity_mut(root).insert(SaveLoadScreen::new(model));
    root
}

/// The options with `count` rows on every page, the page's own over and over.
fn options_of(w: &mut World, count: usize) -> Entity {
    let root = options(w, false);
    let mut model = w.get::<OptionsScreen>(root).expect("the options' screen").model.clone();
    for page in &mut model.pages {
        // A key each: rows of one key are one row to the screen.
        let rows = page.rows.iter().cycle().take(count).cloned().enumerate();
        page.rows = rows.map(|(i, row)| crate::OptionRow { key: format!("{}.{i}", row.key), ..row }).collect();
    }
    w.entity_mut(root).insert(OptionsScreen::new(model));
    root
}
