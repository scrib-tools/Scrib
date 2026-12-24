//! Reading headless (`reading.rs`): a made-up book opens from the world and from the bag with its macros expanded, Take
//! asks for it once and only from the world, a text with a skill teaches it once per character, and the install's first
//! note names the player.

#![allow(clippy::float_cmp, reason = "exact values: whole skill levels")]

use std::sync::Arc;
use std::time::Duration;

use bevy_app::App;
use bevy_ecs::prelude::*;
use bevy_time::{Fixed, Time, TimePlugin, TimeUpdateStrategy, Virtual};
use sf_records::{RecordDb, RecordId};
use sf_script_bevy::sf_script::Handle;
use sf_script_bevy::{PLAYER, Placed, ScriptPlacements};
use sf_interaction_bevy::UseApproved;
use sf_ui::{PageView, UiRegistry};
use sf_ui_bevy::{ReaderAction, ReaderEvent, ReaderLabels, ReaderLayout, RichReader, ScreenStackRes, UiRegistryRes};
use sf_world::PlacementId;
use sf_stats_bevy::sf_stats::{CauseKind, IncreaseSource, StatEvent, StatIdx, StatOp, StatOwner};
use sf_stats_bevy::{StatCommand, StatMessage};
use tes3::esp::{Book, BookData, BookType, Class, FileType, Header, Plugin, SkillId, TES3Object};

use crate::dialogue::Rpg;
use crate::inventory::{ItemRecords, TakeRequest};
use crate::level_up_tests::base;
use crate::reading::{BooksUsed, READING, ReadFrom, ReadOpen, image_url};
use crate::stats::MwStats;

const TOME: PlacementId = PlacementId(7);

fn made_up() -> Arc<RecordDb> {
    let book = |id: &str, book_type| Book { id: id.into(), text: "Dear %PCName,<BR>come at once. %Name<BR>".into(), data: BookData { book_type, ..BookData::default() }, ..Book::default() };
    let objects: Vec<TES3Object> = vec![
        Header { file_type: FileType::Esm, ..Header::default() }.into(),
        book("zorp tome", BookType::Book).into(),
        book("zorp note", BookType::Scroll).into(),
    ];
    let bytes = Plugin { objects }.save_bytes().unwrap();
    let vfs = sf_vfs::Vfs::builder().mount(sf_vfs::MemSource::new("data").with("Master.esm", bytes)).build();
    Arc::new(mw_records::load(&vfs, &["Master.esm".to_owned()]).unwrap().db)
}

fn app(db: Arc<RecordDb>) -> App {
    let mut app = App::new();
    add_reading(&mut app, db);
    app
}

fn add_reading(app: &mut App, db: Arc<RecordDb>) {
    app.insert_resource(UiRegistryRes(UiRegistry::default()))
        .init_resource::<ScreenStackRes>()
        .init_resource::<ReaderLabels>()
        .init_resource::<ScriptPlacements>()
        // What a page in the hands asks for (`HeldPages`).
        .init_resource::<bevy::asset::Assets<bevy::image::Image>>()
        .init_resource::<sf_ui_bevy::page::PageSettings>()
        .init_resource::<Time<bevy_time::Real>>()
        .insert_resource(Rpg::new(db.clone()).unwrap())
        .insert_resource(ItemRecords(db))
        .add_message::<TakeRequest>();
    crate::reading::add(app);
}

/// The reader over a player with a real sheet: two texts of the same skill, a scroll with one, a book with none. An open
/// page pauses the clock, as in the game.
fn pupil() -> App {
    let mut db = crate::effects::test_records::spell_db(&[]);
    let records = Arc::get_mut(&mut db).expect("not shared yet");
    let src = records.add_source("books", &[]);
    for (id, book_type, skill) in [
        ("zorp tome", BookType::Book, SkillId::LongBlade),
        ("zorp sequel", BookType::Book, SkillId::LongBlade),
        ("zorp note", BookType::Scroll, SkillId::Block),
        ("zorp novel", BookType::Book, SkillId::None),
    ] {
        let data = BookData { book_type, skill, ..BookData::default() };
        records.define(src, RecordId::new(id), Book { id: id.into(), text: "Zorp.<BR>".into(), data, ..Book::default() }).unwrap();
    }
    records.define(src, RecordId::new("zorpist"), Class { id: "zorpist".into(), ..Class::default() }).unwrap();
    let mut app = App::new();
    app.add_plugins(TimePlugin)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(Time::<Fixed>::from_hz(60.0));
    crate::stats::add(&mut app, Some(db.clone()));
    add_reading(&mut app, db);
    app.init_resource::<Raises>()
        .add_systems(bevy_app::PostUpdate, |stack: Res<ScreenStackRes>, mut time: ResMut<Time<Virtual>>| if stack.0.pauses_game() { time.pause() } else { time.unpause() })
        .add_systems(bevy_app::FixedUpdate, |mut events: MessageReader<StatMessage>, mut raises: ResMut<Raises>| {
            raises.0.extend(events.read().filter_map(|StatMessage(e)| match e {
                StatEvent::SkillRaised { skill, source, .. } => Some((*skill, *source)),
                _ => None,
            }));
        });
    (0..3).for_each(|_| app.update());
    app
}

/// Every raise the game's message would tell of.
#[derive(Resource, Default)]
struct Raises(Vec<(StatIdx, IncreaseSource)>);

fn skill(app: &App, skill: SkillId) -> StatIdx {
    app.world().resource::<MwStats>().table.idx.skills[skill as usize]
}

fn level(app: &mut App, of: SkillId) -> f32 {
    let stat = skill(app, of);
    base(app, stat)
}

/// Uses the copy lying in the world, as an approved press does.
fn use_in_the_world(app: &mut App, record: &str) {
    let placed = Placed { record: record.into(), worldspace: "test".into(), position: [0.0; 3], radius: 0.5 };
    app.world_mut().resource_mut::<ScriptPlacements>().loaded.insert(Handle(TOME.0), placed);
    let activation = sf_script_bevy::Activated { target: Handle(TOME.0), actor: PLAYER, verb: None };
    app.world_mut().write_message(UseApproved { activation, verb: None, slot: None });
    // Longer than a message lives unread, all of it paused.
    (0..5).for_each(|_| app.update());
    assert!(open(app), "{record} opens");
}

fn close(app: &mut App) {
    act(app, ReaderAction::Close);
    (0..4).for_each(|_| app.update());
}

fn read_from_the_bag(app: &mut App, record: &str) {
    app.world_mut().write_message(ReadOpen { item: RecordId::new(record), from: ReadFrom::Bag });
    (0..5).for_each(|_| app.update());
    assert!(open(app), "{record} opens");
    close(app);
}

/// From the press on the book to the skill on the sheet, over the pause of the open page.
#[test]
fn a_skill_book_teaches_once() {
    let mut app = pupil();
    let start = level(&mut app, SkillId::LongBlade);
    use_in_the_world(&mut app, "zorp tome");
    // The world stands still: a save made now holds neither the mark nor the raise.
    assert_eq!((level(&mut app, SkillId::LongBlade), app.world().resource::<BooksUsed>().0.len()), (start, 0));
    close(&mut app);
    assert_eq!((level(&mut app, SkillId::LongBlade), app.world().resource::<BooksUsed>().0.len()), (start + 1.0, 1));
    use_in_the_world(&mut app, "zorp tome");
    close(&mut app);
    // Another copy, written with other capitals.
    read_from_the_bag(&mut app, "Zorp Tome");
    assert_eq!(level(&mut app, SkillId::LongBlade), start + 1.0);
    let long_blade = skill(&app, SkillId::LongBlade);
    assert_eq!(app.world().resource::<Raises>().0, [(long_blade, IncreaseSource::Book)], "one message");
}

#[test]
fn another_book_of_the_same_skill_teaches_again() {
    let mut app = pupil();
    let start = level(&mut app, SkillId::LongBlade);
    read_from_the_bag(&mut app, "zorp tome");
    read_from_the_bag(&mut app, "zorp sequel");
    assert_eq!(level(&mut app, SkillId::LongBlade), start + 2.0);
}

#[test]
fn a_scroll_with_a_skill_teaches() {
    let mut app = pupil();
    let start = level(&mut app, SkillId::Block);
    read_from_the_bag(&mut app, "zorp note");
    assert_eq!(level(&mut app, SkillId::Block), start + 1.0);
}

#[test]
fn a_plain_book_teaches_nothing() {
    let mut app = pupil();
    read_from_the_bag(&mut app, "zorp novel");
    assert!(app.world().resource::<Raises>().0.is_empty() && app.world().resource::<BooksUsed>().0.is_empty());
}

#[test]
fn at_the_top_it_is_used_and_nothing_rises() {
    let mut app = pupil();
    let start = level(&mut app, SkillId::LongBlade);
    let long_blade = skill(&app, SkillId::LongBlade);
    let ops = vec![StatOp::ModBase { stat: long_blade, delta: 100.0 - start }];
    app.world_mut().write_message(StatCommand::new(StatOwner::Player(mw_game_core::player::HOST_KEY), CauseKind::Debug, ops));
    (0..3).for_each(|_| app.update());
    read_from_the_bag(&mut app, "zorp tome");
    assert_eq!(level(&mut app, SkillId::LongBlade), 100.0);
    assert!(app.world().resource::<Raises>().0.is_empty());
    assert!(app.world().resource::<BooksUsed>().0.contains(&RecordId::new("zorp tome")));
}

/// A new character has read nothing, and the page the old one still had open is not theirs.
#[test]
fn a_new_character_can_learn_it_again() {
    use crate::effects::test_records::{RACE, SIGN};
    let mut app = pupil();
    read_from_the_bag(&mut app, "zorp tome");
    use_in_the_world(&mut app, "zorp sequel");
    let who = crate::chargen::PlayerIdentity { name: "Made Up".into(), race: RecordId::new(RACE), class: RecordId::new("zorpist"), birthsign: Some(RecordId::new(SIGN)), ..Default::default() };
    crate::stats::apply_identity(app.world_mut(), mw_game_core::player::HOST_KEY, who).unwrap();
    close(&mut app);
    let start = level(&mut app, SkillId::LongBlade);
    assert!(app.world().resource::<BooksUsed>().0.is_empty());
    read_from_the_bag(&mut app, "zorp tome");
    assert_eq!(level(&mut app, SkillId::LongBlade), start + 1.0);
}

fn open(app: &App) -> bool {
    app.world().resource::<ScreenStackRes>().0.is_open(READING)
}

/// The open reader; its screen's root is despawned (the stack's cleanup is the UI plugin's) by [`act`].
fn reader(app: &mut App) -> (Entity, RichReader) {
    let mut q = app.world_mut().query::<(Entity, &RichReader)>();
    let (e, r) = q.single(app.world()).expect("one reader");
    (e, r.clone())
}

/// Presses a button of the reader; the takes it asked for.
fn act(app: &mut App, action: ReaderAction) -> Vec<PlacementId> {
    let (reader, _) = reader(app);
    app.world_mut().write_message(ReaderEvent { reader, action });
    app.update();
    if !open(app) {
        let roots: Vec<Entity> = app.world_mut().query_filtered::<Entity, With<crate::reading::OpenText>>().iter(app.world()).collect();
        for e in roots {
            app.world_mut().despawn(e);
        }
    }
    app.world_mut().resource_mut::<Messages<TakeRequest>>().drain().map(|t| t.target).collect()
}

#[test]
fn a_book_in_the_world_opens_on_its_use_and_take_picks_it_up() {
    let mut app = app(made_up());
    let placed = Placed { record: "zorp tome".into(), worldspace: "test".into(), position: [0.0; 3], radius: 0.5 };
    app.world_mut().resource_mut::<ScriptPlacements>().loaded.insert(Handle(TOME.0), placed);
    let activation = sf_script_bevy::Activated { target: Handle(TOME.0), actor: PLAYER, verb: None };
    app.world_mut().write_message(UseApproved { activation, verb: None, slot: None });
    (0..2).for_each(|_| app.update());
    assert!(open(&app));
    let (_, page) = reader(&mut app);
    assert_eq!((page.layout, page.takeable), (ReaderLayout::Book, true));
    assert!(act(&mut app, ReaderAction::Next).is_empty() && open(&app), "a page turn closes nothing");
    assert_eq!(act(&mut app, ReaderAction::Take), [TOME]);
    assert!(!open(&app));
}

#[test]
fn a_carried_note_is_one_sheet_that_only_closes() {
    let mut app = app(made_up());
    app.world_mut().write_message(ReadOpen { item: RecordId::new("zorp note"), from: ReadFrom::Bag });
    app.update();
    let (_, page) = reader(&mut app);
    assert_eq!((page.layout, page.view, page.takeable), (ReaderLayout::Book, Some(PageView::Single), false));
    let text = format!("{:?}", page.doc);
    assert!(text.contains("come at once") && !text.contains('%'), "{text}");
    assert!(act(&mut app, ReaderAction::Close).is_empty() && !open(&app));
}

#[test]
fn a_book_image_is_the_first_file_there_is() {
    let has = |p: &str| p == "bookart/zorp.dds";
    assert_eq!(image_url("bookart/zorp.tga", has), "sf_ui_content://bookart/zorp.dds");
    assert_eq!(image_url("other://zorp.png", has), "other://zorp.png");
}

/// Nobody speaks in a book: its `%Name` and `%Race` are the reader's, a rank is nobody's.
#[test]
fn a_book_calls_its_reader_by_name() {
    let text = page_of("Know, %Name, last of the %Race: %Rank%Faction-");
    assert!(text.contains("Know, Ilbe, last of the Marshfolk: -"), "{text}");
}

#[test]
fn a_book_names_the_players_key() {
    let text = page_of("Press %ActionJump, or ^ActionCrouch.");
    assert!(text.contains("Press P, or O."), "{text}");
}

/// The page of a made-up book saying `text`, read by Ilbe of the Marshfolk, who jumps with P and sneaks with O.
fn page_of(text: &str) -> String {
    use mw_controls_bevy::Control;
    let mut db = RecordDb::new();
    mw_records::register_kinds(&mut db).unwrap();
    let src = db.add_source("test", &[]);
    let book = Book { id: "zorp tract".into(), text: format!("{text}<BR>"), ..Book::default() };
    db.define(src, RecordId::new("zorp tract"), book).unwrap();
    let folk = tes3::esp::Race { id: "zorpfolk".into(), name: "Marshfolk".into(), ..Default::default() };
    db.define(src, RecordId::new("zorpfolk"), folk).unwrap();
    let mut app = app(Arc::new(db));
    let reader_is = crate::chargen::PlayerIdentity { name: "Ilbe".into(), race: RecordId::new("zorpfolk"), ..Default::default() };
    app.world_mut().resource_mut::<Rpg>().set_player_identity(Some(&reader_is));
    let mut keymap = mw_controls_bevy::keymap();
    for (control, key) in [(Control::Jump, "key:KeyP"), (Control::Sneak, "key:KeyO")] {
        keymap.set(&control.id(), sf_ui::Device::Kbm, &[key]).unwrap();
    }
    app.insert_resource(sf_ui_bevy::UiKeymap(keymap));
    app.world_mut().write_message(ReadOpen { item: RecordId::new("zorp tract"), from: ReadFrom::Bag });
    app.update();
    format!("{:?}", reader(&mut app).1.doc)
}

/// The first quest's directions, as the player finds them in the bag at the start.
#[test]
fn real_install_the_first_directions_name_the_player() {
    let Some(game) = mw_testkit::game() else { return };
    let mut app = app(game.db.clone());
    app.world_mut().write_message(ReadOpen { item: RecordId::new("bk_a1_1_directionscaiuscosades"), from: ReadFrom::Bag });
    app.update();
    let (_, page) = reader(&mut app);
    let text = format!("{:?}", page.doc);
    println!("{text}");
    assert!(text.contains("Balmora") && !text.contains('%'), "{text}");
}
