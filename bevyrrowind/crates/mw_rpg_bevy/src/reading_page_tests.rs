//! A book or note of the world read in the player's hands (`reading.hand.enabled`): the shipped pages on the journal tests'
//! made-up body, with the real camera, keys and mouse. What it looks like is the owner's to judge.

use std::sync::Arc;

use bevy::prelude::*;
use sf_held_page_bevy::{HolderStruck, PageInHands};
use sf_interaction_bevy::UseApproved;
use sf_physics_bevy::ItemPivot;
use sf_records::{RecordDb, RecordId};
use sf_script_bevy::sf_script::Handle;
use sf_script_bevy::{PLAYER, Placed, ScriptPlacements};
use sf_tunables_bevy::{SetBy, SetTunable};
use sf_ui::PageView;
use sf_ui_bevy::{ReaderAction, ReaderButton, ReaderLayout, ReaderState, RichReader, ScreenStackRes};
use sf_world::PlacementId;
use tes3::esp::{Book, BookData, BookType};

use crate::dialogue::journal_open::page_tests::Game;
use crate::inventory::{ItemRecords, TakeRequest};
use crate::reading::{BOOK_PAGE, BookOpened, NOTE_PAGE, READING, READING_PAGE, ReadFrom, ReadOpen};

const COPY: PlacementId = PlacementId(7);
/// How the copy is drawn before anybody reads it: not the default, so that giving it back shows.
const DRAWN: Visibility = Visibility::Visible;

/// Every text opened and every copy asked for, since last looked at.
#[derive(Resource, Default)]
struct Told(Vec<BookOpened>, Vec<PlacementId>);

struct Reading {
    game: Game,
    copy: Entity,
}

impl Reading {
    fn new(in_hand: bool, ui_scale: f32) -> Self {
        let mut game = Game::new(false, ui_scale);
        let mut db = RecordDb::new();
        mw_records::register_kinds(&mut db).unwrap();
        let src = db.add_source("books", &[]);
        for (id, book_type) in [("zorp tome", BookType::Book), ("zorp note", BookType::Scroll)] {
            let text = "The kettle sings before the rain comes over the hill.<BR>".repeat(120);
            let book = Book { id: id.into(), text, data: BookData { book_type, ..BookData::default() }, ..Book::default() };
            db.define(src, RecordId::new(id), book).unwrap();
        }
        let app = &mut game.app;
        app.insert_resource(ItemRecords(Arc::new(db))).init_resource::<ScriptPlacements>().add_message::<TakeRequest>();
        crate::reading::add(app);
        app.init_resource::<Told>().add_systems(Last, |mut opened: MessageReader<BookOpened>, mut takes: MessageReader<TakeRequest>, mut told: ResMut<Told>| {
            told.0.extend(opened.read().cloned());
            told.1.extend(takes.read().map(|t| t.target));
        });
        let pivot = ItemPivot { worldspace: "test".into(), id: COPY, origin: sf_coords::WorldPos::ORIGIN };
        let copy = app.world_mut().spawn((pivot, DRAWN, Transform::default())).id();
        app.world_mut().write_message(SetTunable::new("reading.hand.enabled", if in_hand { "true" } else { "false" }, SetBy::Console));
        game.frames(4);
        Self { game, copy }
    }

    /// The approved press on the copy that lies there.
    fn use_copy(&mut self, record: &str) {
        let placed = Placed { record: record.into(), worldspace: "test".into(), position: [0.0; 3], radius: 0.5 };
        let world = self.game.app.world_mut();
        world.resource_mut::<ScriptPlacements>().loaded.insert(Handle(COPY.0), placed);
        let activation = sf_script_bevy::Activated { target: Handle(COPY.0), actor: PLAYER, verb: None };
        world.write_message(UseApproved { activation, verb: None, slot: None });
        self.game.frames(8);
    }

    fn drawn(&self) -> Visibility {
        *self.game.app.world().get::<Visibility>(self.copy).unwrap()
    }

    fn page(&mut self) -> Option<String> {
        let world = self.game.app.world_mut();
        world.query::<&PageInHands>().iter(world).next().map(|p| p.page.as_str().to_owned())
    }

    fn readers(&mut self) -> Vec<(RichReader, usize)> {
        let world = self.game.app.world_mut();
        world.query::<(&RichReader, &ReaderState)>().iter(world).map(|(r, s)| (r.clone(), s.view())).collect()
    }

    fn assert_held(&mut self, page: &str, why: &str) {
        assert_eq!(self.page().as_deref(), Some(page), "{why}");
        assert!(self.game.is_open(READING_PAGE) && !self.game.is_open(READING) && !self.game.pauses(), "{why}");
        assert_eq!((self.readers().len(), self.drawn()), (1, Visibility::Hidden), "{why}: one reader, the copy lifted");
    }

    fn assert_laid_back(&mut self, why: &str) {
        assert!(!self.game.is_open(READING_PAGE) && !self.game.is_open(READING), "{why}: still open");
        assert_eq!((self.readers().len(), self.page()), (0, None), "{why}: a reader or a sheet is left");
        assert_eq!(self.drawn(), DRAWN, "{why}: the copy is back");
    }

    fn click(&mut self, action: ReaderAction) {
        let world = self.game.app.world_mut();
        let button = world.query::<(Entity, &ReaderButton)>().iter(world).find(|(_, b)| b.action == action).expect("the button").0;
        self.game.click(button);
    }

    fn takes(&mut self) -> Vec<PlacementId> {
        std::mem::take(&mut self.game.app.world_mut().resource_mut::<Told>().1)
    }
}

#[test]
fn a_book_is_two_pages_and_a_note_one_sheet_and_both_lie_there_again() {
    let mut r = Reading::new(true, 1.0);
    for (record, page, view) in [("zorp tome", BOOK_PAGE, PageView::Spread), ("zorp note", NOTE_PAGE, PageView::Single)] {
        r.use_copy(record);
        r.assert_held(page, record);
        let (reader, _) = r.readers().remove(0);
        assert_eq!((reader.layout, reader.view, reader.takeable, reader.fills), (ReaderLayout::Book, Some(view), true, true), "{record}");
        let opened = std::mem::take(&mut r.game.app.world_mut().resource_mut::<Told>().0);
        assert_eq!(opened, [BookOpened(RecordId::new(record))], "what a text teaches hangs on this");
        r.game.key(KeyCode::Escape);
        r.assert_laid_back(record);
        assert!(r.takes().is_empty(), "read, not taken");
    }
}

/// One way to end reading.
type Close = fn(&mut Reading);

#[test]
fn every_way_out_lays_the_copy_back() {
    let ways: [(&str, Close); 4] = [
        ("Close", |r| r.click(ReaderAction::Close)),
        ("a hit", |r| {
            let holder = r.game.body;
            r.game.app.world_mut().write_message(HolderStruck { holder });
        }),
        ("a weapon", |r| r.game.character().state.mode.combat = true),
        ("the holder is gone", |r| {
            let body = r.game.body;
            r.game.app.world_mut().entity_mut(body).despawn();
        }),
    ];
    let mut r = Reading::new(true, 1.0);
    for (way, close) in ways {
        r.use_copy("zorp tome");
        r.assert_held(BOOK_PAGE, way);
        r.game.frames(60);
        close(&mut r);
        r.game.frames(6);
        r.assert_laid_back(way);
        if way == "a weapon" {
            r.game.character().state.mode.combat = false;
            r.game.frames(2);
        }
    }
}

/// The mouse on the window, through the player's camera and the page's pointer.
#[test]
fn pages_turn_and_take_picks_it_up_under_the_mouse() {
    for ui_scale in [1.0, 1.5] {
        for record in ["zorp tome", "zorp note"] {
            let mut r = Reading::new(true, ui_scale);
            r.use_copy(record);
            r.game.frames(60);
            r.click(ReaderAction::Next);
            assert_eq!(r.readers()[0].1, 1, "{record} at {ui_scale}");
            r.click(ReaderAction::Take);
            assert_eq!(r.takes(), [COPY], "{record} at {ui_scale}");
            r.assert_laid_back("taken");
        }
    }
}

/// A copy that goes while it is read (its cell unloads, a script removes it) leaves nothing to give back.
#[test]
fn a_copy_that_is_gone_is_no_fault() {
    let mut r = Reading::new(true, 1.0);
    r.use_copy("zorp tome");
    let copy = r.copy;
    r.game.app.world_mut().entity_mut(copy).despawn();
    r.game.key(KeyCode::Escape);
    assert!(r.readers().is_empty() && !r.game.is_open(READING_PAGE));
}

#[test]
fn off_busy_or_from_the_bag_it_is_the_window_which_pauses() {
    let mut r = Reading::new(false, 1.0);
    let flat = |r: &mut Reading, why: &str| {
        assert!(r.game.is_open(READING) && !r.game.is_open(READING_PAGE) && r.game.pauses(), "{why}");
        assert_eq!((r.page(), r.drawn()), (None, DRAWN), "{why}");
        assert!(!r.readers()[0].0.fills, "{why}");
        r.game.key(KeyCode::Escape);
        r.assert_laid_back(why);
    };
    r.use_copy("zorp tome");
    flat(&mut r, "off");
    r.game.app.world_mut().write_message(SetTunable::new("reading.hand.enabled", "true", SetBy::Console));
    r.game.frames(4);
    r.game.character().state.mode.combat = true;
    r.use_copy("zorp tome");
    flat(&mut r, "a weapon is drawn");
    r.game.character().state.mode.combat = false;
    r.game.frames(2);
    r.game.app.world_mut().write_message(ReadOpen { item: RecordId::new("zorp note"), from: ReadFrom::Bag });
    r.game.frames(4);
    flat(&mut r, "from the bag");
    r.use_copy("zorp tome");
    r.assert_held(BOOK_PAGE, "the hands are free");
    assert!(r.game.app.world().resource::<ScreenStackRes>().0.is_open(READING_PAGE));
}
