//! Reading books and scrolls: the text of a `BOOK` record on `sf_ui_bevy`'s reader (`RichReader`), over the menu the
//! player came from.
//!
//! - **Ask** ([`ReadOpen`]): an approved use of a book in the world on its primary use or `read` ([`request_reads`];
//!   `take` still picks it up, `inventory.rs`), or Use on one in the bag (`item_use.rs`).
//! - **Text**: the record's, with the text macros expanded for the reader (`%PCName`; nobody speaks, so `%Name` is the
//!   reader too) and the key names (`%ActionJournal`) as bound, then `mw_ui::book::parse`. The record's scroll flag picks one sheet, else two facing pages.
//! - **Place**: an open book or a sheet on a dark ground over the whole screen, a share of the screen's height, so it is as large on every screen.
//! - **Images**: the first path of `image_candidates` the VFS has, from the UI content source.
//! - **Take** (a book in the world only): the same [`TakeRequest`] as a plain take, so theft and quest hooks see it.
//! - **In the hands** (`reading.hand.enabled`, off; `superfargoth/docs/specs/journal-in-hand.md` point 11): a text of the world
//!   opens on a page the player holds ([`READING_PAGE`] on the page record [`BOOK_PAGE`] or [`NOTE_PAGE`]) and time runs on. A
//!   note is one sheet, turned like a book's when it is long. The copy it is read from is not drawn meanwhile ([`Lifted`]): it
//!   stays where it lies, for scripts, saves and everybody else. From the bag, over another menu, and without free hands it is
//!   the window.
//! - **Teach** (`teach`): the first time a character opens a text whose record names a skill, that skill rises by one
//!   ([`BooksUsed`]: per record, not per copy, and saved). A text that could raise nothing (the skill is at its top) is used up
//!   all the same. The page pauses the world, so the raise and its message may wait for it to close.
//!
//! Behaviour from `OpenMW` `4e718b5` `apps/openmw/mwworld/actionread.cpp` (every book opens, enchanted scrolls too) and
//! `mwgui/bookwindow.cpp`, `scrollwindow.cpp` (Take only from the world); the teaching from `actionread.cpp` and
//! `mwmechanics/npcstats.cpp` (`hasBeenUsed`, `flagAsUsed`). Not here: the refusal in a fight, page sounds, reading inside a
//! container.

use std::collections::BTreeSet;

use bevy_app::prelude::*;
use bevy_camera::visibility::Visibility;
use bevy_ecs::prelude::*;
use bevy_log::{info, warn};
use bevy_ui::prelude::*;
use mw_game_core::player::{HOST_KEY, PlayerCharacter};
use mw_interaction::{DefaultAction, runs_default};
use mw_ui::book;
use sf_interaction_bevy::sf_interaction::UserKey;
use sf_interaction_bevy::{ActivationSystems, PlayerFocus, UseApproved};
use sf_records::RecordId;
use sf_rpg::PlayerId;
use sf_script_bevy::{PLAYER, ScriptPlacements, ScriptSlot};
use sf_stats_bevy::sf_stats::{CauseKind, IncreaseSource, StatOp, StatOwner};
use sf_stats_bevy::{StatCommand, StatSystems, Stats};
use sf_rpg_ui::READING_IN_HAND;
use sf_tunables_bevy::TunablesAppExt;
use sf_ui::{ImageRef, PageView};
use sf_ui_bevy::{ReaderAction, ReaderEvent, ReaderLabels, RichImages, RichReader, ScreenStackRes, UiLocalizer, UiRegistryRes, UiScreenRoot};
use sf_ui_screens::ScreenSystems;
use sf_ui_screens::widgets::{ScreenColors, part};
use sf_vfs::VfsPath;
use sf_world::PlacementId;
use tes3::esp::{Book, BookType};

use crate::dialogue::key_words::KeyWords;
use crate::dialogue::{DialogueSheets, Rpg, menu_open};
use crate::inventory::{ItemRecords, TakeKind, TakeRequest};
use crate::player_hands::PlayerHands;
use crate::stats::MwStats;
use crate::window_work::{WindowWork, came};

/// The reading screen's id.
pub const READING: &str = "reading";
/// The reading screen's id on a page in the hands.
pub const READING_PAGE: &str = "reading_page";
/// The page records (`sf.interact.page`) of a book and of a note or scroll.
pub const BOOK_PAGE: &str = "book";
pub const NOTE_PAGE: &str = "note";

// The paper over the whole screen, in shares of the screen's height: an open book as the journal's, a sheet.
const BOOK_WIDTH: Val = Val::Vh(122.0); // tunables: const (layout)
const SHEET_WIDTH: Val = Val::Vh(74.0); // tunables: const (layout)
/// The lower edge is the room of the line of buttons.
const EDGES: UiRect = UiRect { top: Val::Vh(4.0), bottom: Val::Px(64.0), ..UiRect::ZERO }; // tunables: const (layout)

/// `reading.hand.enabled`.
#[derive(Resource, Default)]
struct InHand(bool);

/// On the screen of a text that is held: the copy it was lifted from, not drawn until the screen is gone, whatever ends it.
#[derive(Component)]
struct Lifted {
    copy: Entity,
    was: Visibility,
}

/// `screen` reads the copy `at`: no longer drawn where it lies.
fn lift(world: &mut World, screen: Entity, at: PlacementId) {
    let Some(copy) = crate::hidden::item(world, at) else { return };
    if world.get_entity(screen).is_err() {
        return;
    }
    let Some(mut drawn) = world.get_mut::<Visibility>(copy) else { return };
    let was = std::mem::replace(&mut *drawn, Visibility::Hidden);
    world.entity_mut(screen).insert(Lifted { copy, was });
}

/// The copy is drawn again, if it is still there (taken, or its cell unloaded: it is not).
#[allow(clippy::needless_pass_by_value)] // system parameters
fn lay_back(gone: On<Remove<Lifted>>, lifted: Query<&Lifted>, mut drawn: Query<&mut Visibility>) {
    if let Ok(l) = lifted.get(gone.entity)
        && let Ok(mut drawn) = drawn.get_mut(l.copy)
    {
        *drawn = l.was;
    }
}

/// Where the text being read is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadFrom {
    /// Lying in the world: it can be taken from the page.
    World(PlacementId),
    /// Already carried.
    Bag,
}

/// The host player opens a book or scroll.
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct ReadOpen {
    pub item: RecordId,
    pub from: ReadFrom,
}

/// The host player's page opened (a [`ReadOpen`] that showed nothing sends none).
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct BookOpened(pub RecordId);

/// The texts that already taught the host player, by record: the character's, saved with them (`mw_saves_bevy`).
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub struct BooksUsed(pub BTreeSet<RecordId>);

/// `used` for a character that replaces the living one (a load, a new game). A page the old one opened teaches the new
/// one nothing.
pub fn set_books_used(world: &mut World, used: BTreeSet<RecordId>) {
    world.insert_resource(BooksUsed(used));
    if let Some(mut opened) = world.get_resource_mut::<Messages<BookOpened>>() {
        opened.clear();
    }
}

/// On the reading screen's root: what is open.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct OpenText(pub ReadOpen);

/// After the UI registry and `inventory::add` (`inventory_ui::add`).
pub fn add(app: &mut App) {
    mw_boot_bevy::ui_screens::add(app);
    if let (Some(vfs), Some(mut images)) =
        (app.world().get_resource::<mw_assets::SharedVfs>().map(|v| v.0.clone()), app.world_mut().get_resource_mut::<RichImages>())
    {
        images.resolver = Some(Box::new(move |source, assets| assets.load(image_url(source, |p| VfsPath::new(p).is_ok_and(|p| vfs.contains(&p))))));
    }
    app.init_resource::<BooksUsed>().add_message::<BookOpened>().init_resource::<InHand>().add_observer(lay_back);
    let _ = app.add_tunable(&READING_IN_HAND).bind_resource(|s: &mut InHand, v| s.0 = v);
    app.add_systems(FixedUpdate, teach.before(StatSystems::Apply).in_set(WindowWork::Teaching).run_if(to_teach));
    app.add_message::<ReadOpen>().add_message::<ReaderEvent>().add_message::<UseApproved>().add_systems(
        Update,
        (
            (
                request_reads.after(ScriptSlot::Update).after(ActivationSystems::Default).before(open_text),
                open_text.before(ScreenSystems::Spawn),
            )
                .in_set(WindowWork::ReadAsk)
                .run_if(asked),
            host_reading.after(ScreenSystems::Input).before(ScreenSystems::Sync).in_set(WindowWork::Reading).run_if(answered),
        ),
    );
}

/// Whether something was used or a text asked for ([`crate::window_work`]). Without the screens' registry both wait unread.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn asked(registry: Option<Res<UiRegistryRes>>, mut approved: MessageReader<UseApproved>, mut asks: MessageReader<ReadOpen>) -> bool {
    registry.is_some() && (came(&mut approved) | came(&mut asks))
}

/// Whether the page answered; an open one that says nothing needs nothing.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn answered(registry: Option<Res<UiRegistryRes>>, mut events: MessageReader<ReaderEvent>) -> bool {
    registry.is_some() && came(&mut events)
}

/// Whether an opened text is still told of. The buffer, not a reader: what was opened waits there while no player stands.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn to_teach(stats: Option<Res<MwStats>>, opened: Res<Messages<BookOpened>>) -> bool {
    stats.is_some() && !opened.is_empty()
}

/// The asset path of a book image: a path with a source is as written, else the first candidate `exists` knows (the
/// parser's own path when none does: the loader then names it).
pub(crate) fn image_url(source: &str, exists: impl Fn(&str) -> bool) -> String {
    if source.contains("://") {
        return source.to_owned();
    }
    let path = book::image_candidates(&ImageRef::new(source)).into_iter().find(|p| exists(p)).unwrap_or_else(|| source.to_owned());
    format!("sf_ui_content://{path}")
}

/// Approved player uses of books become [`ReadOpen`]s (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
fn request_reads(mut approved: MessageReader<UseApproved>, placements: Option<Res<ScriptPlacements>>, records: Res<ItemRecords>, mut out: MessageWriter<ReadOpen>) {
    for a in approved.read().filter(|a| a.activation.actor == PLAYER && runs_default(DefaultAction::Read, a.verb)) {
        let Some(placed) = placements.as_ref().and_then(|p| p.get(a.activation.target)) else { continue };
        let item = RecordId::new(&placed.record);
        if records.0.get::<Book>(&item).is_some() {
            out.write(ReadOpen { item, from: ReadFrom::World(PlacementId(a.activation.target.0)) });
        }
    }
}

/// The reader for `record`'s text, read by the host player.
fn reader(record: &Book, text: &str, from: ReadFrom) -> RichReader {
    let view = if record.data.book_type == BookType::Scroll { PageView::Single } else { PageView::Spread };
    RichReader::book(book::parse(text).0).with_view(view).filling().takeable(matches!(from, ReadFrom::World(_)))
}

/// A [`ReadOpen`] → the reading screen, over whatever is open.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
fn open_text(
    mut commands: Commands,
    mut asks: MessageReader<ReadOpen>,
    mut stack: ResMut<ScreenStackRes>,
    registry: Res<UiRegistryRes>,
    records: Res<ItemRecords>,
    rpg: Res<Rpg>,
    sheets: DialogueSheets,
    keys: KeyWords,
    localizer: Option<Res<UiLocalizer>>,
    focus: Option<Res<PlayerFocus>>,
    mut labels: ResMut<ReaderLabels>,
    mut opened: MessageWriter<BookOpened>,
    in_hand: Res<InHand>,
    mut hands: PlayerHands,
    colors: Option<Res<ScreenColors>>,
) {
    let Some(ask) = asks.read().last().cloned() else { return };
    if stack.0.is_open(READING) || stack.0.is_open(READING_PAGE) {
        return;
    }
    let Some(record) = records.0.get::<Book>(&ask.item) else { return };
    if let Some(l) = localizer.as_deref().map(|l| &l.0) {
        let word = |key: &str, or: &str| if l.has(key) { l.format(key, None).into_owned() } else { or.to_owned() };
        // The book in focus is the one it opened from: the prompt's own answer.
        let stealing = matches!(ask.from, ReadFrom::World(at)
            if focus.as_deref().and_then(|f| f.get(UserKey::Player(HOST_KEY))).is_some_and(|s| s.target() == Some(at) && s.owned()));
        *labels = ReaderLabels {
            prev: word("reading-prev", "Previous"),
            next: word("reading-next", "Next"),
            take: if stealing { word("reading-take-owned", "Steal") } else { word("reading-take", "Take") },
            close: word("reading-close", "Close"),
        };
    }
    let text = keys.expand(&rpg.text_for(PlayerId::HOST, &record.text, &sheets));
    let reader = reader(record, &text, ask.from);
    let scroll = record.data.book_type == BookType::Scroll;
    if let ReadFrom::World(at) = ask.from
        && in_hand.0
        && !menu_open(&stack)
        && let Some(page) = hands.take(if scroll { NOTE_PAGE } else { BOOK_PAGE }, READING_PAGE)
    {
        info!("read: {} ({} letters, in the hands)", ask.item, text.len());
        opened.write(BookOpened(ask.item.clone()));
        let fill = Node { width: Val::Percent(100.0), height: Val::Percent(100.0), ..Node::default() };
        let root = (UiScreenRoot(READING_PAGE.into()), UiTargetCamera(page.camera), OpenText(ask), part("sf-reading-page"), fill, children![reader]);
        let screen = commands.spawn(root).id();
        commands.queue(move |world: &mut World| lift(world, screen, at));
        push(&mut stack, &registry, READING_PAGE);
        return;
    }
    let colors = colors.as_deref().cloned().unwrap_or_default();
    let (paper, width) = if scroll { ("sf-reading-scroll", SHEET_WIDTH) } else { ("sf-reading-book", BOOK_WIDTH) };
    info!("read: {} ({} letters, {})", ask.item, text.len(), if reader.takeable { "in the world" } else { "carried" });
    let fill = Node { width: Val::Percent(100.0), height: Val::Percent(100.0), position_type: PositionType::Absolute, padding: EDGES, align_items: AlignItems::Center, justify_content: JustifyContent::Center, ..Node::default() };
    opened.write(BookOpened(ask.item.clone()));
    commands.spawn((
        UiScreenRoot(READING.into()),
        OpenText(ask),
        part("sf-reading"),
        fill,
        BackgroundColor(colors.scrim),
        children![(part(paper), Node { width, max_width: Val::Vw(96.0), height: Val::Percent(100.0), ..Node::default() }, BackgroundColor(colors.map_cover), children![reader])],
    ));
    push(&mut stack, &registry, READING);
}

fn push(stack: &mut ScreenStackRes, registry: &UiRegistryRes, id: &str) {
    if let Err(e) = stack.0.push(&registry.0, id) {
        warn!("reading screen: {e:?}");
    }
}

/// An opened text with a skill, new to the player → one raise. The mark and the raise's command go in the same tick, so no
/// save holds one without the other. Without a sheet to raise, neither.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn teach(
    mut opened: MessageReader<BookOpened>,
    records: Res<ItemRecords>,
    stats: Res<MwStats>,
    players: Query<&PlayerCharacter, With<Stats>>,
    mut used: ResMut<BooksUsed>,
    mut raises: MessageWriter<StatCommand>,
) {
    if !players.iter().any(|p| p.key == HOST_KEY) {
        return;
    }
    for BookOpened(item) in opened.read() {
        let Some(book) = records.0.get::<Book>(item) else { continue };
        // `None` is -1.
        let Some(&skill) = usize::try_from(book.data.skill as i32).ok().and_then(|n| stats.table.idx.skills.get(n)) else { continue };
        if used.0.insert(item.clone()) {
            info!("read: {item} teaches {}", stats.table.table.def(skill).key.as_str());
            let raise = StatOp::RaiseSkill { skill, source: IncreaseSource::Book };
            raises.write(StatCommand::new(StatOwner::Player(HOST_KEY), CauseKind::Rules, vec![raise]));
        }
    }
}

/// Take asks the host for the item and closes; Close closes.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn host_reading(mut events: MessageReader<ReaderEvent>, open: Query<(&OpenText, &UiScreenRoot)>, mut stack: ResMut<ScreenStackRes>, mut takes: MessageWriter<TakeRequest>) {
    for event in events.read() {
        let Some((OpenText(text), screen)) = open.iter().next() else { continue };
        match (event.action, text.from) {
            (ReaderAction::Take, ReadFrom::World(target)) => {
                takes.write(TakeRequest { player: PlayerId::HOST, target, record: text.item.clone(), kind: TakeKind::Item });
            }
            (ReaderAction::Close, _) => {}
            _ => continue,
        }
        stack.0.close(screen.0.as_str());
    }
}
