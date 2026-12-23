//! Things used from the bag and what their scripts do, over made-up records: the use goes through the host's own request,
//! the scripts run in the game's own tick.

#![allow(clippy::float_cmp)] // whole counts

use std::sync::Arc;
use std::time::Duration;

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use bevy_time::{Fixed, Time, TimePlugin, TimeUpdateStrategy};
use mw_rpg::MwSlot;
use sf_records::{RecordDb, RecordId};
use sf_rpg::{Attrs, PlayerId, StackId};
use tes3::esp::{
    Book, Clothing, ClothingType, Dialogue, DialogueInfo, DialogueType2, GlobalValue, GlobalVariable, MiscItem, Script, Weapon,
    WeaponType,
};

use super::item_flags::Heard;
use super::{GlobalScripts, Rpg, global_scripts, id};
use crate::inventory::ItemRecords;
use crate::item_use::{self, UseItemRequest};
use crate::reading::ReadOpen;
use crate::wear::Piece;

/// A note's: it asks for `PCSkipEquip`, as a book's use sets that one.
const NOTE: &str = "Begin zq_note_s
short PCSkipEquip
short OnPCEquip
if ( OnPCEquip == 1 )
\tset zq_equips to ( zq_equips + 1 )
\tset OnPCEquip to 0
endif
if ( PCSkipEquip == 1 )
\tJournal \"zq_job\" 10
\tset zq_reads to ( zq_reads + 1 )
\tset PCSkipEquip to 0
endif
End
";
/// Counts what it hears and answers it.
const COAT: &str = "Begin zq_coat_s
short OnPCEquip
if ( OnPCEquip == 1 )
\tset zq_equips to ( zq_equips + 1 )
\tset OnPCEquip to 0
endif
End
";
/// Shows its flag and never clears it.
const HOOD: &str = "Begin zq_hood_s
short OnPCEquip
set zq_flag to OnPCEquip
End
";
/// Keeps the first use for itself.
const BOX: &str = "Begin zq_box_s
short PCSkipEquip
short OnPCEquip
short done
if ( done == 0 )
\tset PCSkipEquip to 1
\tset done to 1
endif
if ( OnPCEquip == 1 )
\tset zq_equips to ( zq_equips + 1 )
\tset OnPCEquip to 0
\tset PCSkipEquip to 0
endif
End
";
/// Hears nothing: it declares neither.
const DEAF: &str = "Begin zq_deaf_s
short told
set told to 1
End
";

fn records() -> RecordDb {
    let mut db = RecordDb::new();
    mw_records::register_kinds(&mut db).unwrap();
    let src = db.add_source("test", &[]);
    for global in ["zq_equips", "zq_reads", "zq_flag"] {
        db.define(src, id(global), GlobalVariable { id: global.into(), value: GlobalValue::Short(0), ..Default::default() }).unwrap();
    }
    for (script, text) in [("zq_note_s", NOTE), ("zq_coat_s", COAT), ("zq_hood_s", HOOD), ("zq_box_s", BOX), ("zq_deaf_s", DEAF)] {
        db.define(src, id(script), Script { id: script.into(), text: text.into(), ..Default::default() }).unwrap();
    }
    for (book, script) in [("zq_note", "zq_note_s"), ("zq_leaflet", "zq_deaf_s"), ("zq_page", "")] {
        db.define(src, id(book), Book { id: book.into(), script: script.into(), text: "Come.".into(), ..Default::default() }).unwrap();
    }
    for (thing, script) in [("zq_whistle", "zq_coat_s"), ("zq_stone", "")] {
        db.define(src, id(thing), MiscItem { id: thing.into(), script: script.into(), ..Default::default() }).unwrap();
    }
    for (coat, script) in [("zq_coat", "zq_coat_s"), ("zq_hood", "zq_hood_s"), ("zq_plain", "zq_deaf_s"), ("zq_boxed", "zq_box_s")] {
        let mut robe = Clothing { id: coat.into(), script: script.into(), ..Default::default() };
        robe.data.clothing_type = ClothingType::Robe;
        db.define(src, id(coat), robe).unwrap();
    }
    let mut blade = Weapon { id: "zq_blade".into(), script: "zq_hood_s".into(), ..Default::default() };
    (blade.data.weapon_type, blade.data.health) = (WeaponType::LongBladeOneHand, 10);
    db.define(src, id("zq_blade"), blade).unwrap();
    let dial = Dialogue { id: "zq_job".into(), dialogue_type: DialogueType2::Journal, ..Default::default() };
    let mut info = DialogueInfo { id: "zq_job10".into(), text: "The note asks me to come.".into(), ..Default::default() };
    info.data.disposition = 10;
    db.define(src, mw_records::keys::info(&dial, &info), info).unwrap();
    db.define(src, id("zq_job"), dial).unwrap();
    db
}

/// The texts opened.
#[derive(Resource, Default)]
struct Opened(Vec<RecordId>);

fn collect(mut asks: MessageReader<ReadOpen>, mut out: ResMut<Opened>) {
    out.0.extend(asks.read().map(|a| a.item.clone()));
}

fn app() -> App {
    let db = Arc::new(records());
    let mut rpg = Rpg::new(db.clone()).unwrap();
    let mut app = App::new();
    app.add_plugins(TimePlugin)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(Time::<Fixed>::from_hz(60.0));
    global_scripts::add(&mut app, &mut rpg);
    app.insert_resource(rpg).insert_resource(ItemRecords(db)).init_resource::<Opened>();
    item_use::add(&mut app);
    app.add_systems(Update, collect.after(item_use::apply_item_use));
    run(&mut app);
    app
}

fn run(app: &mut App) {
    (0..4).for_each(|_| app.update());
}

fn give(app: &mut App, item: &str) -> StackId {
    app.world_mut().resource_mut::<Rpg>().state.pc.loadout.add(id(item), 1, Attrs::new()).unwrap()
}

fn use_it(app: &mut App, stack: StackId) {
    app.world_mut().write_message(UseItemRequest { player: PlayerId::HOST, stack, slot: None });
    run(app);
}

fn count(app: &App, global: &str) -> f32 {
    app.world().resource::<Rpg>().state.globals.get(&id(global)).copied().unwrap_or(0.0)
}

fn worn(app: &App) -> Vec<StackId> {
    app.world().resource::<Rpg>().worn_stacks()
}

fn journal(app: &App) -> usize {
    app.world().resource::<Rpg>().state.world.journal.entries().len()
}

#[test]
fn a_note_read_from_the_bag_runs_its_script() {
    let mut app = app();
    let note = give(&mut app, "zq_note");
    run(&mut app);
    assert_eq!((journal(&app), count(&app, "zq_reads")), (0, 0.0), "carrying it is not reading it");
    use_it(&mut app, note);
    assert_eq!((journal(&app), count(&app, "zq_reads")), (1, 1.0));
    assert_eq!(app.world().resource::<Opened>().0, [id("zq_note")]);
    assert_eq!(count(&app, "zq_equips"), 0.0, "a book sets PCSkipEquip, not OnPCEquip");
    use_it(&mut app, note);
    assert_eq!((journal(&app), count(&app, "zq_reads")), (1, 2.0), "every reading is heard");
    assert_eq!(app.world().resource::<Opened>().0.len(), 2);
}

#[test]
fn a_note_opens_again_while_the_clock_stands() {
    let mut app = app();
    let (note, boxed) = (give(&mut app, "zq_note"), give(&mut app, "zq_boxed"));
    run(&mut app);
    // The bag is open: no script runs between the two readings.
    let mut rpg = app.world_mut().resource_mut::<Rpg>();
    assert_eq!([rpg.item_hears_use(note), rpg.item_hears_use(note)], [Heard::Used; 2], "the game's own flag keeps nothing shut");
    assert_eq!(rpg.item_hears_use(boxed), Heard::Kept, "the script's does");
    run(&mut app);
    assert_eq!((journal(&app), count(&app, "zq_reads")), (1, 1.0));
    let mut rpg = app.world_mut().resource_mut::<Rpg>();
    assert!(rpg.script_locals.read_flags.is_empty(), "cleared by its script");
    assert_eq!(rpg.item_hears_use(note), Heard::Used);
}

#[test]
fn a_note_read_before_its_scripts_first_tick_is_heard_and_saved() {
    let mut app = app();
    let note = give(&mut app, "zq_note");
    // The bag stands still: read, then saved, before any script ran.
    app.world_mut().resource_mut::<Rpg>().item_hears_use(note);
    let save = app.world().resource::<GlobalScripts>().snapshot(app.world().resource::<Rpg>());
    let flags: Vec<(&str, f64)> = save.locals.locals.iter().flat_map(|s| &s.locals).map(|l| (l.name.as_str(), l.value)).collect();
    assert!(flags.iter().any(|(n, v)| n.eq_ignore_ascii_case("PCSkipEquip") && *v == 1.0), "{flags:?}");
    run(&mut app);
    assert_eq!(journal(&app), 1);
}

#[test]
fn a_thing_put_on_runs_its_script_once() {
    let mut app = app();
    let coat = give(&mut app, "zq_coat");
    use_it(&mut app, coat);
    assert_eq!((worn(&app), count(&app, "zq_equips")), (vec![coat], 1.0));
    run(&mut app);
    assert_eq!(count(&app, "zq_equips"), 1.0, "worn on, it hears nothing more");
    use_it(&mut app, coat);
    assert_eq!((worn(&app), count(&app, "zq_equips")), (vec![], 1.0), "taken off is no use");
    use_it(&mut app, coat);
    assert_eq!(count(&app, "zq_equips"), 2.0);
}

#[test]
fn a_thing_taken_off_or_replaced_clears_its_flag() {
    let mut app = app();
    let hood = give(&mut app, "zq_hood");
    use_it(&mut app, hood);
    assert_eq!(count(&app, "zq_flag"), 1.0);
    use_it(&mut app, hood);
    assert_eq!(count(&app, "zq_flag"), 0.0, "taken off");
    use_it(&mut app, hood);
    assert_eq!(count(&app, "zq_flag"), 1.0);
    let coat = give(&mut app, "zq_coat");
    use_it(&mut app, coat);
    assert_eq!((worn(&app), count(&app, "zq_flag"), count(&app, "zq_equips")), (vec![coat], 0.0, 1.0), "it made room");
}

/// The last point of a weapon in a fight or on a door (`wear.rs`): it comes off by itself.
#[test]
fn a_thing_that_breaks_clears_its_flag() {
    let mut app = app();
    let blade = give(&mut app, "zq_blade");
    use_it(&mut app, blade);
    assert_eq!((worn(&app), count(&app, "zq_flag")), (vec![blade], 1.0));
    let db = app.world().resource::<ItemRecords>().0.clone();
    let mut rpg = app.world_mut().resource_mut::<Rpg>();
    let piece = Piece::at(&rpg.state.pc, &db, MwSlot::CarriedRight).expect("in the hand");
    assert!(piece.wear(&mut rpg, 10).is_some(), "it broke");
    run(&mut app);
    assert_eq!((worn(&app), count(&app, "zq_flag")), (vec![], 0.0));
}

#[test]
fn a_script_can_keep_a_use_for_itself() {
    let mut app = app();
    let boxed = give(&mut app, "zq_boxed");
    run(&mut app);
    use_it(&mut app, boxed);
    assert_eq!((worn(&app), count(&app, "zq_equips")), (vec![], 1.0), "heard, not put on");
    use_it(&mut app, boxed);
    assert_eq!((worn(&app), count(&app, "zq_equips")), (vec![boxed], 2.0), "it let go");
}

#[test]
fn a_plain_thing_used_is_heard_by_its_script() {
    let mut app = app();
    let whistle = give(&mut app, "zq_whistle");
    use_it(&mut app, whistle);
    assert_eq!((worn(&app), count(&app, "zq_equips")), (vec![], 1.0));
}

#[test]
fn nothing_fires_without_a_script_that_asks() {
    let mut app = app();
    for item in ["zq_page", "zq_leaflet", "zq_stone", "zq_plain"] {
        let stack = give(&mut app, item);
        assert_eq!(app.world_mut().resource_mut::<Rpg>().item_hears_use(stack), super::item_flags::Heard::Nothing, "{item}");
        use_it(&mut app, stack);
    }
    assert_eq!(app.world().resource::<Opened>().0, [id("zq_page"), id("zq_leaflet")], "they open as before");
    assert_eq!(worn(&app).len(), 1, "and are worn as before");
    assert_eq!((journal(&app), count(&app, "zq_equips"), count(&app, "zq_reads")), (0, 0.0, 0.0));
}
