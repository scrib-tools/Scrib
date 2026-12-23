//! Reading headless (`reading.rs`): a made-up book opens from the world and from the bag with its macros expanded, Take
//! asks for it once and only from the world, and the install's first note names the player.

use std::sync::Arc;

use bevy_app::App;
use bevy_ecs::prelude::*;
use sf_records::{RecordDb, RecordId};
use sf_script_bevy::sf_script::Handle;
use sf_script_bevy::{PLAYER, Placed, ScriptPlacements};
use sf_interaction_bevy::UseApproved;
use sf_ui::UiRegistry;
use sf_ui_bevy::{ReaderAction, ReaderEvent, ReaderLabels, ReaderLayout, RichReader, ScreenStackRes, UiRegistryRes};
use sf_world::PlacementId;
use tes3::esp::{Book, BookData, BookType, FileType, Header, Plugin, TES3Object};

use crate::dialogue::Rpg;
use crate::inventory::{ItemRecords, TakeRequest};
use crate::reading::{READING, ReadFrom, ReadOpen, image_url};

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
    app.insert_resource(UiRegistryRes(UiRegistry::default()))
        .init_resource::<ScreenStackRes>()
        .init_resource::<ReaderLabels>()
        .init_resource::<ScriptPlacements>()
        .insert_resource(Rpg::new(db.clone()).unwrap())
        .insert_resource(ItemRecords(db))
        .add_message::<TakeRequest>();
    crate::reading::add(&mut app);
    app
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
fn a_carried_note_is_a_scroll_that_only_closes() {
    let mut app = app(made_up());
    app.world_mut().write_message(ReadOpen { item: RecordId::new("zorp note"), from: ReadFrom::Bag });
    app.update();
    let (_, page) = reader(&mut app);
    assert_eq!((page.layout, page.takeable), (ReaderLayout::Scroll, false));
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
