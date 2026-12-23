//! What a script's `AddItem` and `RemoveItem` move, over made-up records.

use std::sync::Arc;

use sf_records::RecordDb;
use sf_rpg::ActorKey;
use sf_rpg_ui::EntryKind;
use tes3::esp::{
    Cell, CellFlags, Container, Dialogue, DialogueInfo, DialogueType2, FixedString, LeveledItem, LeveledItemFlags, MiscItem, Npc, Reference,
};

use super::{NoSheets, Rpg, id};

const GIVER: ActorKey = ActorKey(1);
const CHEST: u32 = 7;

/// `zq_lots`: a pearl or a bead, each piece rolled. `zq_never`: rolls nothing. `zq_purse`: a gold pile.
fn host() -> Rpg {
    let mut db = RecordDb::new();
    mw_records::register_kinds(&mut db).unwrap();
    let src = db.add_source("test", &[]);
    for (item, name) in [("zq_pearl", "Pearl"), ("zq_bead", "Bead"), ("gold_001", "Coin"), ("gold_100", "Heap")] {
        db.define(src, id(item), MiscItem { id: item.into(), name: name.into(), ..Default::default() }).unwrap();
    }
    let each = LeveledItemFlags::CALCULATE_FOR_EACH_ITEM;
    for (list, chance_none, items) in
        [("zq_lots", 0, vec!["zq_pearl", "zq_bead"]), ("zq_never", 100, vec!["zq_pearl"]), ("zq_purse", 0, vec!["gold_100"])]
    {
        let items = items.into_iter().map(|i| (i.to_owned(), 1)).collect();
        db.define(src, id(list), LeveledItem { id: list.into(), leveled_item_flags: each, chance_none, items, ..Default::default() }).unwrap();
    }
    db.define(src, id("zq_giver"), Npc { id: "zq_giver".into(), name: "Ulmo".into(), ..Default::default() }).unwrap();
    let mut info = DialogueInfo { id: "zq_hello".into(), text: "Yes?".into(), speaker_id: "zq_giver".into(), ..Default::default() };
    (info.data.speaker_rank, info.data.player_rank) = (-1, -1);
    let dial = Dialogue { id: "Greeting 0".into(), dialogue_type: DialogueType2::Greeting, ..Default::default() };
    db.define(src, mw_records::keys::info(&dial, &info), info).unwrap();
    db.define(src, id("Greeting 0"), dial).unwrap();
    let inventory = vec![(2, FixedString("zq_bead".into())), (40, FixedString("gold_100".into()))];
    db.define(src, id("zq_chest"), Container { id: "zq_chest".into(), inventory, ..Default::default() }).unwrap();
    let mut room = Cell { name: "Low Dock".into(), ..Default::default() };
    room.data.flags = CellFlags::IS_INTERIOR;
    room.references.insert((0, CHEST), Reference { refr_index: CHEST, id: "zq_chest".into(), ..Default::default() });
    db.define(src, id("Low Dock"), room).unwrap();
    let mut rpg = Rpg::new(Arc::new(db)).unwrap();
    assert!(rpg.add_actor(GIVER, &id("zq_giver"), "Low Dock"));
    rpg
}

/// One script line, run for the player or for `on`.
fn run(rpg: &mut Rpg, on: Option<ActorKey>, line: &str) {
    rpg.run_console(line, on, &NoSheets).unwrap();
}

/// Pearls, beads, lists and coins in a bag.
fn held(bag: &sf_rpg::Loadout) -> [u64; 4] {
    [
        bag.count(&id("zq_pearl")),
        bag.count(&id("zq_bead")),
        bag.count(&id("zq_lots")) + bag.count(&id("zq_never")) + bag.count(&id("zq_purse")),
        bag.count(&id("gold_001")),
    ]
}

#[test]
fn a_script_gives_what_a_levelled_list_rolls_never_the_list() {
    let mut rpg = host();
    run(&mut rpg, None, "player->AddItem \"zq_lots\" 40");
    let [pearls, beads, lists, _] = held(&rpg.state.pc.loadout);
    assert_eq!((pearls + beads, lists), (40, 0));
    assert!(pearls > 0 && beads > 0, "every piece rolls: {pearls} {beads}");
}

#[test]
fn a_list_that_rolls_nothing_gives_nothing() {
    let mut rpg = host();
    run(&mut rpg, None, "player->AddItem \"zq_never\" 5");
    assert_eq!(rpg.state.pc.loadout.inventory().stacks().len(), 0);
}

#[test]
fn two_rewards_in_one_minute_roll_apart() {
    let mut rpg = host();
    let before = rpg.game_time();
    let pearls = |rpg: &Rpg| rpg.state.pc.loadout.count(&id("zq_pearl"));
    let got: Vec<u64> = (0..12)
        .map(|_| {
            let had = pearls(&rpg);
            run(&mut rpg, None, "player->AddItem \"zq_lots\" 1");
            pearls(&rpg) - had
        })
        .collect();
    assert_eq!(rpg.game_time(), before);
    assert!(got.contains(&0) && got.contains(&1), "{got:?}");
}

#[test]
fn a_list_added_to_a_chest_and_to_an_npc_is_rolled() {
    let mut rpg = host();
    let chest = mw_world::ids::placement_id("test", CHEST).0;
    let ctx = sf_rpg::ConversationCtx { player: sf_rpg::PlayerId::HOST, speaker: GIVER, speaker_base: id("zq_giver"), choice: None };
    let give = mw_rpg::ResultEffect::AddItem { target: mw_rpg::Target::Ref(chest), item: id("zq_lots"), count: 6 };
    rpg.apply(None, &ctx, give, &NoSheets);
    let [pearls, beads, lists, coins] = held(&rpg.state.inventories[&ActorKey(chest)].loadout);
    assert_eq!((pearls + beads, lists, coins), (8, 0, 40), "its own two beads and its gold stay, six pieces come on top");
    run(&mut rpg, Some(GIVER), "AddItem \"zq_lots\" 6");
    let [pearls, beads, lists, _] = held(&rpg.state.inventories[&GIVER].loadout);
    assert_eq!((pearls + beads, lists), (6, 0));
}

#[test]
fn a_gold_pile_from_a_script_is_coins() {
    let mut rpg = host();
    // One coin a piece, whatever the pile is worth; the run sees its own coins.
    run(&mut rpg, None, "player->AddItem \"gold_100\" 5\nif ( player->GetItemCount \"gold_001\" == 5 )\nplayer->AddItem \"gold_025\" 2\nendif");
    assert_eq!(held(&rpg.state.pc.loadout)[3], 7);
    assert_eq!(rpg.state.pc.loadout.inventory().stacks().len(), 1, "one stack");
    run(&mut rpg, None, "if ( player->GetItemCount \"gold_100\" == 7 )\nplayer->RemoveItem \"gold_005\" 3\nendif");
    assert_eq!(held(&rpg.state.pc.loadout)[3], 4);
    run(&mut rpg, None, "player->AddItem \"zq_purse\" 2");
    assert_eq!(held(&rpg.state.pc.loadout)[3], 6, "a list's gold too");
}

#[test]
fn the_talk_names_what_a_list_rolled() {
    let mut rpg = host();
    rpg.show_quest_notices = true;
    let (_, mut view) = rpg.open(GIVER, &NoSheets).unwrap();
    let ctx = sf_rpg::ConversationCtx { player: sf_rpg::PlayerId::HOST, speaker: GIVER, speaker_base: id("zq_giver"), choice: None };
    let mut events = Vec::new();
    for (item, count) in [("zq_lots", 1), ("zq_never", 1), ("gold_100", 1)] {
        let give = mw_rpg::ResultEffect::AddItem { target: mw_rpg::Target::Player, item: id(item), count };
        events.extend(rpg.apply(None, &ctx, give, &NoSheets));
    }
    rpg.tell(&mut view, sf_rpg::PlayerId::HOST, &events);
    let told: Vec<&str> = view.entries().filter_map(|e| if let EntryKind::Notice { text } = &e.kind { Some(text.as_str()) } else { None }).collect();
    let rolled = if held(&rpg.state.pc.loadout)[0] == 1 { "Pearl" } else { "Bead" };
    assert_eq!(told.len(), 2, "{told:?}");
    assert!(told[0].contains(rolled) && told[1].contains("Coin"), "{told:?}");
}
