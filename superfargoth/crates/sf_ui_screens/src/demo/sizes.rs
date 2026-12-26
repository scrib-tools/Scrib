//! Every screen of this crate with something on it, for the check that no text is cut at any text size ([`super::clip`]): in the demo's everyday
//! words, and in long ones. Always compiled, so a game can lay the same screens out under its own sheets.

use std::collections::BTreeMap;
use std::path::PathBuf;

use bevy_app::App;
use bevy_asset::{Assets, Handle};
use bevy_ecs::prelude::*;
use bevy_image::Image;
use bevy_math::Vec2;
use bevy_ui::UiScale;
use bevy_ui::prelude::*;
use sf_map::{MapLayer, MapLayerId, MapParams, PinId, Rect2};
use sf_rpg::barks::BarkUrgency;
use sf_rpg::replies::{REPLY_IGNORE, ReplyEnd, ReplyOffer, ReplyOption, ReplyResolved};
use sf_rpg::rules::{DialogueTick, LineRef};
use sf_rpg::service::{Currency, EntryDetail, EntryId, EntryState, LabelRef, MerchantMoney, ServiceEntry, ServiceEventKind, ServiceKind, SessionId, Side, TradeConfig, TradeLine};
use sf_rpg::{Attrs, Deadline, RecordId};
use sf_rpg_ui::{ActionId, ActionOption, Alphabet, DialogueAction, DialogueFocus, Standing, JournalScreen, JournalSeen, ReplyPanel, ServiceListView, TradePane, TradeView};
use sf_ui::progress::WorkFailure;
use sf_ui::setup_parts::{PartNow, PartState, Stock};
use sf_ui::setup::{SetupNow, SetupPlace, SetupReason, SetupWhy};
use sf_ui::setup_folders::{FolderPage, FolderSpot};
use sf_ui::typing::TypeKeysDef;
use sf_ui::{Align, Block, PageView, Paragraph, RichDoc, RunStyle};
use sf_ui_bevy::{InterfaceLimits, MessageBoxConfig, MessageBoxes, RichImages, RichReader, ScreenStackRes, Subtitles, Toasts, UiKeymap, UiRegistryRes, UiScreenRoot, UiSettings};
use sf_ui_inventory::{InventoryData, QuantityPicker};

use super::clip::{ClipFault, clip_faults, shown_texts};
use super::{ActorKey, DemoContainer, DemoInventory, PlayerId, RecordDb, RecordFormat, apply_record_file, id, open_dialogue, world};
use crate::chargen_screen::{ChargenAnswer, ChargenFacts};
use crate::journal::{JournalIntent, JournalPanel};
use crate::legend::LegendLabels;
use crate::reading::{Paper, spawn_reading};
use crate::type_screen::{TYPE_SCREEN, TypeScreen};
use crate::{
    ChargenBody, ChargenFigure, ChargenLink, ChargenOptionView, ChargenRow, ChargenRowKind, ChargenScreen, ChargenScreenModel, ChargenTab, ChargenWindowPart, ChargenWindowsModel, ChargenWindowsScreen, ComposeOption, ComposeQuestion, ComposeRow,
    ComposeScreen, ComposeScreenModel, ComposeTotal, ComposeValue, CraftItemView, CraftPageView, CraftScreen, CraftScreenModel, CraftSlotView,
    DeathScreen, DeathScreenModel, DialogueScreen,
    HudEditScreen, HudMarks, HudScreen, InventoryLayout, InventoryScreen, JournalUi, KeybindsScreen, LevelUpRow, LevelUpScreen,
    LevelUpScreenModel, DetailBlock, DetailLine, ListDetail, ListGroup, ListPicture, ListRow, ListScreen, ListScreenModel, LoadingModel, LoadingScreen, MainMenuScreen, MapLabel, MapScreen, OptionKind, OptionsModel, OptionsScreen,
    PauseChoice, PauseEntry, PauseMenuModel, PauseMenuScreen, QuestLine, QuestLineView, ReplyPanelView, RestScreen, RestScreenModel, SaveEntryView, SaveLoadMode,
    SaveLoadModel, SaveLoadScreen, ScreenLabels, ServiceListScreen, SetupFolder, SetupFolderPage, SetupLabels, SetupPage, SetupScreen, SheetRow, SheetScreen, SheetScreenModel, SheetSectionView, SheetTone, StartAct, StartLabels, StartMod, StartMods, StartPage, StartPageModel, StartRun,
    SweetSpotFeel, SweetSpotModel, SweetSpotScreen, TradeScreen,
};

pub mod amounts;

/// A name of 60 letters and spaces.
pub const LONG_NAME: &str = "The weathered lantern of the seventh keeper at Harrow Bridge";
/// One word of 30 letters, which cannot wrap at a space.
pub const LONG_WORD: &str = "Unterwasserschifffahrtsgesetze";
/// Words for a button or a heading, as a wordy language has them.
pub const LONG_BUTTON: &str = "Something rather longer";

/// Screens the demo's registry does not have.
const MORE_SCREENS: &str = r#"[
  define(kind: "ui.screen", id: "hud_edit", value: (layer: Menu, pause: WhileOpen, implementation: Template("hud_edit"))),
  define(kind: "ui.screen", id: "kit", value: (layer: Menu, pause: WhileOpen, implementation: Template("kit"))),
  define(kind: "ui.screen", id: "setup", value: (layer: Menu, pause: WhileOpen, implementation: Template("setup"))),
  define(kind: "ui.screen", id: "start", value: (layer: Menu, pause: WhileOpen, implementation: Template("start"))),
  define(kind: "ui.screen", id: "reading", value: (layer: Menu, pause: WhileOpen, implementation: Template("reading"))),
  // content: code (the engine's own message box, which each game's records place: the demo is a game of its own)
  define(kind: "ui.screen", id: "sf.message_box", value: (layer: Modal, input: "modal", implementation: Template("message_box"))),
  // content: code (the engine's own keyboard, placed as the message box above)
  define(kind: "ui.screen", id: "sf.typing", value: (layer: Modal, implementation: Template("typing"))),
  define(kind: "ui.setting", id: "ui.size.text", value: (label: "Text size", page: "interface", kind: Float(default: 100, min: 75, max: 150, step: 25))),
]"#;

const PARTS: [&str; 8] = ["hud.bars", "hud.compass", "hud.prompt", "hud.marks", "hud.quest", "hud.replies", "hud.toasts", "hud.crosshair"];

const TABS: &str = r#"[
  define(kind: "inv.tab", id: "all", value: (label: "All", icon: "demo/all.png")),
  define(kind: "inv.tab", id: "gear", value: (label: "Gear", icon: "demo/gear.png", order: 1, shows: Categories(["weapon", "armor"]))),
  define(kind: "inv.tab", id: "odds", value: (label: "Odds", order: 2, shows: Categories(["misc"]))),
  define(kind: "inv.category", id: "weapon", value: (verbs: [(verb: Equip, label: "Equip")], headline: Some("damage"))),
  define(kind: "inv.category", id: "armor", value: (rank: 1, verbs: [(verb: Equip, label: "Wear")], headline: Some("armor"))),
  define(kind: "inv.category", id: "food", value: (rank: 2, verbs: [(verb: Use, label: "Eat")], more: [(verb: Drop, label: "Put down")])),
  define(kind: "inv.stat", id: "armor", value: (label: "Armour", order: 1, facts: Always)),
  define(kind: "inv.stat", id: "damage", value: (label: "Damage", order: 0, facts: Below(9))),
  define(kind: "inv.sort", id: "bag", value: (label: "Bag", keys: [])),
  define(kind: "inv.slot_layout", id: "head", value: (label: "Head", order: 0)),
  define(kind: "inv.slot_layout", id: "hand", value: (label: "Hand", order: 1)),
  define(kind: "inv.slot_layout", id: "tail", value: (label: "Tail", order: 2)),
]"#;

/// A screen of the table: opens it, in long words or the demo's, and gives its root.
pub struct SizeCase {
    pub name: &'static str,
    pub open: fn(&mut World, bool) -> Entity,
}

/// The sizes a player can set, in percent.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Sizes {
    pub text: u16,
    pub interface: u16,
}

/// The table's columns: every text size at the interface's own, then the interface's ends, the largest with the largest text.
pub const SIZES: &[Sizes] = &[
    Sizes { text: 100, interface: 100 },
    Sizes { text: 75, interface: 100 },
    Sizes { text: 125, interface: 100 },
    Sizes { text: 150, interface: 100 },
    Sizes { text: 100, interface: 75 },
    Sizes { text: 100, interface: 150 },
    Sizes { text: 150, interface: 150 },
];

impl Sizes {
    /// Sets both as the player's row does; [`InterfaceLimits`] and the app's window have the last word.
    pub fn choose(self, app: &mut App) {
        let mut settings = app.world_mut().resource_mut::<UiSettings>();
        settings.text_scale = f32::from(self.text) / 100.0;
        settings.interface_scale = f32::from(self.interface) / 100.0;
        (0..SETTLE_FRAMES).for_each(|_| app.update());
    }
}

/// Frames until a screen stands still after it opens or its size changes.
const SETTLE_FRAMES: usize = 8; // tunables: const (fixture)

/// Which words a screen is filled with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Words {
    Everyday,
    Long,
}

/// A fault still to mend: the case, the node ([`ClipFault::node`]), the smallest text size it shows at with the interface at 100 %, and the words it
/// shows in. A text size it excuses there is excused at every interface size.
pub type Known = (&'static str, &'static str, u16, Words);

/// A fault that needs another interface size than 100 % to show: the case, the node, that interface size, the smallest text size it shows at with it, and
/// the words.
pub type KnownResized = (&'static str, &'static str, u16, u16, Words);

impl SizeCase {
    /// Opens this screen in `app` and gives it time to stand still.
    pub fn show(&self, app: &mut App, long: bool) {
        (self.open)(app.world_mut(), long);
        (0..SETTLE_FRAMES).for_each(|_| app.update());
    }
}

/// `SIZES_LIST=1` prints the lists `known` and `resized` should be. Opens every screen of `cases` at every size, each in an `app` of its own whose primary window has `screen` pixels, and
/// gives what is wrong: a text one cannot read whole that no list names, and a line of a list that is no longer true.
pub fn check(cases: &[SizeCase], screen: Vec2, known: &[Known], resized: &[KnownResized], app: impl Fn() -> App) -> Vec<String> {
    let mut wrong = Vec::new();
    let mut seen = Vec::new();
    let mut seen_resized = Vec::new();
    for case in cases {
        let mut faults: BTreeMap<(String, Words, Sizes), (ClipFault, usize)> = BTreeMap::new();
        for words in [Words::Everyday, Words::Long] {
            let mut app = app();
            case.show(&mut app, words == Words::Long);
            if shown_texts(app.world_mut()).is_empty() {
                wrong.push(format!("{}: no text to check", case.name));
            }
            for size in SIZES {
                size.choose(&mut app);
                let (limits, drawn) = (*app.world().resource::<InterfaceLimits>(), app.world().resource::<UiScale>().0);
                let want = sf_ui::interface_scale(f32::from(size.interface) / 100.0, screen.into(), (limits.min_width, limits.min_height));
                if drawn.to_bits() != want.to_bits() {
                    wrong.push(format!("{}: the interface is drawn at {drawn}, not {want}: has the app a window?", case.name));
                }
                for fault in clip_faults(app.world_mut(), screen) {
                    faults.entry((fault.node.clone(), words, *size)).and_modify(|f| f.1 += 1).or_insert((fault, 1));
                }
            }
        }
        let known = |node: &str, words| known.iter().find(|k| k.0 == case.name && k.1 == node && k.3 == words).map(|k| k.2);
        let known_resized = |node: &str, words, interface| resized.iter().find(|k| k.0 == case.name && k.1 == node && k.2 == interface && k.4 == words).map(|k| k.3);
        for ((node, words, size), (f, times)) in &faults {
            let plain = faults.keys().filter(|(n, w, s)| n == node && w == words && s.interface == 100).map(|k| k.2.text).min();
            if size.interface == 100 {
                seen.push((case.name, node.clone(), *words, size.text));
            } else if plain.is_none_or(|from| size.text < from) {
                seen_resized.push((case.name, node.clone(), *words, size.interface, size.text));
            }
            let excused = known(node, *words).is_some_and(|from| size.text >= from) || known_resized(node, *words, size.interface).is_some_and(|from| size.text >= from);
            if !excused {
                let words = if *words == Words::Long { "long words" } else { "everyday words" };
                wrong.push(format!("{} at text {} %, interface {} %, {words}: {node} {:?} by {} in {}, {times} times: {:?}", case.name, size.text, size.interface, f.kind, f.over, f.inside, f.words));
            }
        }
    }
    if std::env::var_os("SIZES_LIST").is_some() {
        // The list as it would have to stand now.
        seen.sort_unstable();
        seen.dedup_by(|a, b| (&a.0, &a.1, &a.2) == (&b.0, &b.1, &b.2));
        for (case, node, words, from) in &seen {
            eprintln!("    (\"{case}\", \"{node}\", {from}, {words:?}),");
        }
        seen_resized.sort_unstable();
        seen_resized.dedup_by(|a, b| (&a.0, &a.1, &a.2, &a.3) == (&b.0, &b.1, &b.2, &b.3));
        for (case, node, words, interface, from) in &seen_resized {
            eprintln!("    (\"{case}\", \"{node}\", {interface}, {from}, {words:?}),");
        }
    }
    for (case, node, from, words) in known.iter().filter(|k| cases.iter().any(|c| c.name == k.0)) {
        if !seen.contains(&(*case, (*node).to_owned(), *words, *from)) {
            wrong.push(format!("{case}: {node} is whole at {from} % in {words:?} words, take it off the list"));
        }
    }
    for (case, node, interface, from, words) in resized.iter().filter(|k| cases.iter().any(|c| c.name == k.0)) {
        if !seen_resized.contains(&(*case, (*node).to_owned(), *words, *interface, *from)) {
            wrong.push(format!("{case}: {node} is whole at text {from} %, interface {interface} %, in {words:?} words, or excused at 100 % already, take it off the list"));
        }
    }
    wrong
}

/// The registry the table's screens open from.
pub fn registry() -> sf_ui::UiRegistry {
    let mut db = RecordDb::new();
    sf_ui::register_kinds(&mut db).expect("UI record kinds register");
    let source = db.add_source("demo", &[]);
    for (text, format) in [(super::SCREENS, RecordFormat::Toml), (super::SETTINGS, RecordFormat::Toml), (MORE_SCREENS, RecordFormat::Ron)] {
        let outcome = apply_record_file(&mut db, source, text, format).expect("the table's records parse");
        assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    }
    sf_ui::UiRegistry::build(&db).0
}

/// The windows a conversation, a bag or a book opens.
pub const WINDOWS: &[SizeCase] = &[
    SizeCase { name: "dialogue", open: dialogue },
    SizeCase { name: "dialogue persuade", open: dialogue_persuade },
    SizeCase { name: "dialogue choice", open: dialogue_choice },
    SizeCase { name: "journal", open: journal },
    SizeCase { name: "journal quests", open: |w, long| journal_list(w, long, JournalPanel::Quests) },
    SizeCase { name: "journal topics", open: |w, long| journal_list(w, long, JournalPanel::Topics) },
    SizeCase { name: "book", open: |w, long| reading(w, long, Paper::Book, 12) },
    SizeCase { name: "note", open: |w, long| reading(w, long, Paper::Sheet, 1) },
    SizeCase { name: "note long", open: |w, long| reading(w, long, Paper::Sheet, 9) },
    SizeCase { name: "inventory", open: inventory },
    SizeCase { name: "inventory count", open: inventory_count },
    SizeCase { name: "container", open: container },
    SizeCase { name: "container count", open: container_count },
    SizeCase { name: "trade", open: trade },
    SizeCase { name: "craft", open: |w, long| craft(w, long, 12) },
    SizeCase { name: "craft one", open: |w, long| craft(w, long, 1) },
    SizeCase { name: "craft fifty", open: |w, long| craft(w, long, 50) },
    SizeCase { name: "craft empty", open: |w, long| craft(w, long, 0) },
    SizeCase { name: "service list", open: |w, long| service_list(w, long, 4) },
    SizeCase { name: "service list empty", open: |w, long| service_list(w, long, 0) },
    SizeCase { name: "service list fifty", open: |w, long| service_list(w, long, 50) },
    SizeCase { name: "compose", open: |w, long| compose(w, long, false) },
    SizeCase { name: "compose question", open: |w, long| compose(w, long, true) },
];
/// The bag over the whole screen, and the map.
pub const VIEWS: &[SizeCase] = &[
    SizeCase { name: "carry", open: carry },
    SizeCase { name: "wear", open: wear },
    SizeCase { name: "map", open: map },
    SizeCase { name: "sweet spot", open: sweet_spot },
    SizeCase { name: "sheet", open: sheet },
    SizeCase { name: "list", open: |w, long| list(w, long, 12) },
    SizeCase { name: "list one", open: |w, long| list(w, long, 1) },
    SizeCase { name: "list fifty", open: |w, long| list(w, long, 50) },
    SizeCase { name: "list empty", open: |w, long| list(w, long, 0) },
];
/// The menus.
pub const MENUS: &[SizeCase] = &[
    SizeCase { name: "shared parts", open: kit_page },
    SizeCase { name: "main menu classic", open: |w, long| main_menu(w, long, sf_ui::MainMenuLook::Classic) },
    SizeCase { name: "main menu modern", open: |w, long| main_menu(w, long, sf_ui::MainMenuLook::Modern) },
    SizeCase { name: "pause", open: |w, _| pause(w, false) },
    SizeCase { name: "pause question", open: |w, _| pause(w, true) },
    SizeCase { name: "options", open: options },
    SizeCase { name: "options page", open: |w, long| options_page(w, long, false) },
    SizeCase { name: "options question", open: |w, long| options_page(w, long, true) },
    SizeCase { name: "keybinds", open: keybinds },
    SizeCase { name: "keybinds page", open: |w, long| keybinds_page(w, long, 0) },
    SizeCase { name: "keybinds press", open: |w, long| keybinds_page(w, long, 1) },
    SizeCase { name: "keybinds question", open: |w, long| keybinds_page(w, long, 2) },
    SizeCase { name: "keybinds changed", open: keybinds_changed },
    SizeCase { name: "keybinds reset all", open: |w, long| keybinds_page(w, long, 3) },
    SizeCase { name: "save", open: |w, long| saveload(w, long, SaveLoadMode::Save, false) },
    SizeCase { name: "load", open: |w, long| saveload(w, long, SaveLoadMode::Load, false) },
    SizeCase { name: "load question", open: |w, long| saveload(w, long, SaveLoadMode::Load, true) },
    SizeCase { name: "setup folder", open: |w, long| setup_folder(w, long, false) },
    SizeCase { name: "setup refused", open: |w, long| setup_folder(w, long, true) },
    SizeCase { name: "setup ready", open: setup_ready },
    SizeCase { name: "setup working", open: setup_working },
    SizeCase { name: "setup failed", open: setup_failed },
    SizeCase { name: "start home", open: |w, long| start(w, long, false, &[]) },
    SizeCase { name: "start running", open: |w, long| start(w, long, true, &[]) },
    SizeCase { name: "start details", open: |w, long| start(w, long, false, &[StartAct::Details]) },
    SizeCase { name: "start mods", open: |w, long| start(w, long, false, &[StartAct::Mods, StartAct::About("mod 1".into())]) },
];
/// The small windows, and what stands over the play.
pub const SMALL: &[SizeCase] = &[
    SizeCase { name: "death", open: death },
    SizeCase { name: "rest", open: rest },
    SizeCase { name: "level up", open: level_up },
    SizeCase { name: "creation text", open: |w, long| creation(w, long, 0) },
    SizeCase { name: "creation options", open: |w, long| creation(w, long, 1) },
    SizeCase { name: "creation review", open: |w, long| creation(w, long, 2) },
    SizeCase { name: "creation shape", open: |w, long| creation(w, long, 3) },
    SizeCase { name: "creation window text", open: creation_window_text },
    SizeCase { name: "creation window lists", open: creation_window_lists },
    SizeCase { name: "creation window portrait", open: creation_window_portrait },
    SizeCase { name: "creation window review", open: creation_window_review },
    SizeCase { name: "creation window menu", open: creation_window_menu },
    SizeCase { name: "creation window question", open: creation_window_question },
    SizeCase { name: "creation window result", open: creation_window_result },
    SizeCase { name: "creation window form", open: creation_window_form },
    SizeCase { name: "creation window chooser", open: creation_window_chooser },
    SizeCase { name: "creation window long text", open: creation_window_long_text },
    SizeCase { name: "loading", open: loading },
    SizeCase { name: "message box", open: message_box },
    SizeCase { name: "typing", open: typing },
    SizeCase { name: "hud", open: hud },
    SizeCase { name: "quick replies", open: quick_replies },
    SizeCase { name: "quick replies picked", open: quick_replies_picked },
    SizeCase { name: "hud edit", open: hud_edit },
];

/// A description of 400 letters.
fn description() -> String {
    "The road was longer than the map promised, and the rain had not stopped since the ferry left. ".repeat(5).chars().take(400).collect()
}

fn pick(long: bool, plain: &str, wordy: &str) -> String {
    (if long { wordy } else { plain }).to_owned()
}

/// The `i`th name of a list: mostly long, every third one long word.
fn name(long: bool, i: usize, plain: &str) -> String {
    pick(long, plain, if i % 3 == 2 { LONG_WORD } else { LONG_NAME })
}

/// Every word of the screens' own labels, longer.
fn wordy_labels(world: &mut World, long: bool) {
    if !long {
        return;
    }
    let mut labels = world.resource_mut::<ScreenLabels>();
    let l = &mut *labels;
    for word in [&mut l.goodbye, &mut l.journal, &mut l.quests, &mut l.topics, &mut l.active, &mut l.finished, &mut l.track, &mut l.prev, &mut l.next, &mut l.reset_all, &mut l.map_pin, &mut l.map_unpin] {
        *word = LONG_BUTTON.into();
    }
}

fn open(world: &mut World, id: &str, bundle: impl Bundle) -> Entity {
    let root = world.spawn((UiScreenRoot(id.into()), bundle)).id();
    let registry = world.remove_resource::<UiRegistryRes>().expect("the table's registry");
    world.resource_mut::<ScreenStackRes>().0.push(&registry.0, id).expect("a screen of the table's registry");
    world.insert_resource(registry);
    root
}

/// An action with a page of its own, each try with its odds, the last one not to be had.
fn persuade(long: bool) -> DialogueAction {
    let tries = [("praise", "Praise", "62 %"), ("threaten", "Threaten", "35 %"), ("mock", "Mock", "50 %"), ("gift", "Give 1000 coins", "95 %")];
    let options = tries.map(|(id, word, odds)| ActionOption::new(id, pick(long, word, LONG_NAME)).with_value(odds).enabled(id != "gift"));
    DialogueAction::new("persuade", pick(long, "Persuade", LONG_BUTTON)).with_submenu(options.into())
}

/// The talk with the page of its last action open.
fn dialogue_persuade(w: &mut World, long: bool) -> Entity {
    let root = dialogue(w, long);
    let mut screen = w.get_mut::<DialogueScreen>(root).expect("the talk just opened");
    let _ = screen.view.activate(DialogueFocus::Action(ActionId::new("persuade")));
    screen.view.set_standing(Some(Standing::new(43, 100)));
    root
}

/// The talk while an answer is due.
fn dialogue_choice(w: &mut World, long: bool) -> Entity {
    let root = dialogue(w, long);
    let mut talk = w.remove_resource::<super::DemoTalk>().expect("the talk just opened");
    let mut demo = w.remove_resource::<super::DemoWorld>().expect("its world");
    let mut screen = w.get_mut::<DialogueScreen>(root).expect("the talk just opened");
    if let Some(request) = screen.view.activate(DialogueFocus::Topic(id("ferries"))) {
        talk.apply(&mut demo.world, &mut screen.view, &request);
    }
    w.insert_resource(talk);
    w.insert_resource(demo);
    root
}

fn dialogue(w: &mut World, long: bool) -> Entity {
    wordy_labels(w, long);
    let mut demo = world(6, 12);
    let (talk, mut view) = open_dialogue(&mut demo.world);
    if long {
        let topics: Vec<RecordId> = (0..3).map(|i| id(&format!("{} {i}", name(true, i, "")))).collect();
        let mut db = sf_rpg::DialogueDb::new();
        for t in &topics {
            db.insert_topic(t.clone(), sf_rpg::TopicEntry { kind: sf_rpg::TopicKind::Conversation, name: t.as_str().into(), responses: Vec::new() });
        }
        let learned: Vec<_> = topics.iter().cloned().map(sf_rpg::DialogueOutput::Learned).collect();
        view.apply_outputs(&db, &learned);
    }
    view.set_actions(vec![DialogueAction::new("barter", pick(long, "Barter", LONG_BUTTON)), DialogueAction::new("travel", pick(long, "Travel", LONG_WORD)), persuade(long)]);
    w.insert_resource(demo);
    w.insert_resource(talk);
    open(w, "dialogue", DialogueScreen::new(view))
}

fn journal(w: &mut World, long: bool) -> Entity {
    wordy_labels(w, long);
    let mut demo = world(14, 30);
    if long {
        for (id, quest) in &mut demo.labels.quests {
            // By the id: a map has no order. "ledger" gets the long word.
            *quest = name(true, if id.as_str() == "ledger" { 2 } else { 0 }, "");
        }
    }
    w.insert_resource(demo);
    open(w, "journal", JournalUi::new(JournalScreen::new(Alphabet::default(), 2, JournalSeen::default())))
}

fn journal_list(w: &mut World, long: bool, panel: JournalPanel) -> Entity {
    let root = journal(w, long);
    w.get_mut::<JournalUi>(root).expect("the journal just opened").request(JournalIntent::Panel(panel));
    root
}

/// A text one could take, with a title and this many paragraphs.
fn reading(w: &mut World, long: bool, paper: Paper, paragraphs: usize) -> Entity {
    let mut doc = RichDoc::default();
    let mut write = |words: String, size: f32, align: Align| {
        let mut p = Paragraph::new(align);
        p.push_text(&words, &RunStyle { size, ..RunStyle::default() });
        doc.push(Block::Paragraph(p));
    };
    write(name(long, 0, "On the keeping of ferries"), 1.5, Align::Center);
    for i in 0..paragraphs {
        write(pick(long && i == 0, description().trim_end(), LONG_WORD), 1.0, Align::Start);
    }
    let view = if paper == Paper::Book { PageView::Spread } else { PageView::Single };
    let reader = RichReader::book(doc).with_view(view).takeable(true);
    let colors = w.resource::<crate::ScreenColors>().clone();
    let root = spawn_reading(&mut w.commands(), "reading", paper, reader, &colors);
    w.flush();
    let registry = w.remove_resource::<UiRegistryRes>().expect("the table's registry");
    w.resource_mut::<ScreenStackRes>().0.push(&registry.0, "reading").expect("a screen of the table's registry");
    w.insert_resource(registry);
    root
}

/// Things with an everyday or a long name, some of each kind and one stack of several.
fn bag(w: &mut World, long: bool) -> DemoInventory {
    let mut bag = DemoInventory::new(12);
    bag.catalog.icons = true;
    if long {
        for (i, kind) in ["blade", "helm", "trinket", "bread"].into_iter().enumerate() {
            let item = id(&format!("{kind}_{}", name(true, i, "").replace(' ', "_")));
            bag.loadout.add(item, 1 + u32::from(kind == "bread") * 4, Attrs::new()).expect("a long name adds");
        }
    }
    let mut images = w.resource_mut::<RichImages>();
    for name in ["weapon", "armor", "food", "misc", "all", "gear"] {
        images.insert(format!("demo/{name}.png"), Handle::default());
    }
    bag
}

fn inventory(w: &mut World, long: bool) -> Entity {
    let bag = bag(w, long);
    let view = bag.view();
    w.insert_resource(bag);
    open(w, "inventory", InventoryScreen::new(view))
}

fn inventory_count(w: &mut World, long: bool) -> Entity {
    let bag = bag(w, long);
    let mut screen = InventoryScreen::new(bag.view());
    let several = bag.loadout.inventory().stacks().iter().rfind(|s| s.count > 1).expect("a stack of several").id;
    screen.open_split(several, QuantityPicker::new(1, 5, 5).expect("one to five"));
    w.insert_resource(bag);
    open(w, "inventory", screen)
}

/// The bag's records: tabs, and which number and facts a category shows.
fn bag_data() -> InventoryData {
    let mut db = RecordDb::new();
    sf_ui_inventory::register_kinds(&mut db).expect("the bag's kinds register");
    let source = db.add_source("demo", &[]);
    let outcome = apply_record_file(&mut db, source, TABS, RecordFormat::Ron).expect("the bag's records parse");
    assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    InventoryData::from_db(&db)
}

fn full_view(w: &mut World, long: bool, layout: InventoryLayout) -> Entity {
    let data = bag_data();
    let bag = bag(w, long);
    let mut view = bag.view();
    view.set_tabs(data.tabs.clone());
    let mut screen = InventoryScreen::new(view).with_layout(layout).with_data(data, 0);
    screen.money = 1234;
    w.insert_resource(bag);
    open(w, "inventory", screen)
}

fn carry(w: &mut World, long: bool) -> Entity {
    full_view(w, long, InventoryLayout::Carry)
}

fn wear(w: &mut World, long: bool) -> Entity {
    full_view(w, long, InventoryLayout::Wear)
}

fn container(w: &mut World, long: bool) -> Entity {
    let bag = bag(w, long);
    let chest = DemoContainer::default();
    let screen = chest.screen(&bag).with_data(bag_data()).with_title(pick(long, "Old chest", LONG_NAME));
    w.insert_resource(bag);
    w.insert_resource(chest);
    open(w, "container", screen)
}

/// The amount box over the chest: three of a stack of three.
fn container_count(w: &mut World, long: bool) -> Entity {
    let root = container(w, long);
    let mut screen = w.get_mut::<crate::ContainerScreen>(root).expect("the chest's screen");
    let (stack, row) = screen.container.rows().iter().find(|(_, r)| r.stack.count > 1).expect("a stack of several");
    let (stack, all) = (*stack, row.stack.count);
    screen.count = QuantityPicker::new(1, all, all).map(|p| (crate::ContainerSide::Container, stack, p));
    root
}

fn trade(w: &mut World, long: bool) -> Entity {
    let mut bag = bag(w, long);
    let _ = bag.loadout.add(id("gold"), 100, Attrs::new());
    let config = TradeConfig { currency: Currency { item: id("gold") }, haggle: true };
    let chest = DemoContainer::default();
    let mut view = TradeView::new(SessionId(4), chest.view(&bag), bag.view(), &config, MerchantMoney::Pool(500));
    for (pane, price) in [(TradePane::Provider, 10), (TradePane::Player, 5)] {
        let stacks: Vec<_> = view.pane(pane).rows().iter().map(|(k, _)| *k).collect();
        // The last thing of each side is not traded.
        let last = stacks.last().copied();
        view.set_prices(pane, stacks.into_iter().map(|s| (s, (Some(s) != last).then_some(price))));
    }
    // One thing bought whole, one sold.
    let mut lines = Vec::new();
    for (side, price) in [(Side::Buy, 10), (Side::Sell, 5)] {
        let pane = TradePane::of_side(side);
        let Some(stack) = view.shown(pane).get(1).copied() else { continue };
        let Some(row) = view.pane(pane).row(stack) else { continue };
        let (item, count) = (row.stack.item.clone(), row.stack.count);
        lines.push(TradeLine { side, source: view.pane(pane).holder(), stack, item, attrs: Attrs::new(), count, price });
    }
    view.apply_event(&ServiceEventKind::TradeQuoted { session: SessionId(4), lines, merchant_offer: -5, balance: -5 });
    open(w, "container", compared(TradeScreen::new(view).with_title(pick(long, "Trader", LONG_NAME)), &chest, &bag))
}

/// `screen` on the first of the trader's things that can be worn, compared with what the player wears.
fn compared(mut screen: TradeScreen, chest: &DemoContainer, bag: &DemoInventory) -> TradeScreen {
    let theirs = TradePane::Provider;
    let shown = screen.view.shown(theirs);
    let [goods, mine] = [theirs, TradePane::Player].map(|pane| screen.view.pane(pane));
    let compare = shown.into_iter().find_map(|stack| goods.compare_with(stack, &chest.loadout, mine, &bag.loadout, &bag.equip, &bag.catalog));
    if let Some(compare) = compare {
        screen.view.focus_row(theirs, compare.candidate);
        screen.compare = Some((theirs, compare));
    }
    screen.with_data(bag_data())
}

/// Something to mend, to learn, a way to go, something too dear, over again up to `rows`.
fn service_list(w: &mut World, long: bool, rows: usize) -> Entity {
    let label = |i: usize, plain: &str| LabelRef(id(&name(long, i, plain)));
    let entry = |i: usize| {
        let (plain, price, detail) = match i % 4 {
            0 => ("Worn hat", 10, EntryDetail::Item { holder: sf_rpg::Holder::Player(PlayerId::HOST), stack: sf_rpg::StackId(u32::try_from(i).unwrap_or(0)), condition: 30, max: 100 }),
            1 => ("Rowing", 40, EntryDetail::Stat { stat: id("rowing"), current: 20, next: 21 }),
            2 => ("Harrow Bridge", 20, EntryDetail::Destination { place: label(i + 1, "The old landing"), hours: 2 }),
            _ => ("Bright light", 999, EntryDetail::Text(label(i, "Light for 30 s"))),
        };
        ServiceEntry { id: EntryId(id(&format!("row {i}"))), label: label(i, plain), detail, price, state: EntryState::Available }
    };
    let mut view = ServiceListView::new(ActorKey(7), ServiceKind(id("train")), label(0, "Services"), 1.0, 10.0);
    view.set_player_gold(100);
    view.set_entries((0..rows).map(entry).collect());
    let pictures = (0..rows).step_by(4).map(|i| (EntryId(id(&format!("row {i}"))), ListPicture::image("demo/hat.png"))).collect();
    open(w, "inventory", ServiceListScreen::new(view).with_pictures(pictures))
}

/// A making screen: things to add, four places, a result of some lines.
fn craft(w: &mut World, long: bool, count: usize) -> Entity {
    let button = |plain| pick(long, plain, LONG_BUTTON);
    let picture = |model: bool| {
        let item = sf_ui_inventory::PictureSubject { category: id("misc"), keywords: Vec::new(), model: model.then(|| "demo/lantern.glb".to_owned()) };
        Some(ListPicture { icon: Some("demo/all.png".into()), item: Some(item) })
    };
    let line = |i: usize| DetailLine { picture: picture(false), name: name(long, i, "Warm"), about: pick(long, "5 points, for 10 s", LONG_NAME), ..DetailLine::default() };
    let of = |n| ListDetail { blocks: vec![DetailBlock { title: button("Effects"), lines: (0..n).map(line).collect() }], ..ListDetail::default() };
    let item = |i: usize| CraftItemView { key: i as u64, picture: picture(true), name: name(long, i, "Herb"), value: (i + 1).to_string(), detail: of(4), matches: i % 5 == 1, taste: i.is_multiple_of(2) };
    let page = |i: usize| CraftPageView { key: i as u64, name: name(long, i, "Stew"), text: name(long, i + 1, "Herb, Root"), ready: i != 1 };
    let used = count.min(2);
    let slot = |i: usize| CraftSlotView {
        picture: picture(false).filter(|_| i < used),
        text: if i < used { name(long, i, "Herb") } else { button("Empty") },
        filled: i < used,
        detail: of(2),
        ..CraftSlotView::default()
    };
    let model = CraftScreenModel {
        heading: name(long, 0, "Cooking"),
        matches_title: button("Go together"),
        items_title: button("Carried"),
        items: (0..count).map(item).collect(),
        taste_label: button("Taste"),
        pages_title: button("Notebook"),
        pages: (0..count.min(6)).map(page).collect(),
        no_items: pick(long, "You carry nothing for this.", LONG_NAME),
        slots_title: button("In the pot"),
        slots: (0..4).map(slot).collect(),
        result_title: button("What comes of it"),
        result: if used < 2 { ListDetail { notes: vec![pick(long, "Two things at least.", LONG_NAME)], ..ListDetail::default() } } else { of(3) },
        name_label: button("Name"),
        name: "Stew".into(),
        amount: if used > 1 { button("1 of 3") } else { String::new() },
        less: used > 1,
        more: used > 1,
        note: pick(long, "Two things at least.", LONG_NAME),
        make_label: button("Make"),
        ready: used > 1,
        ..CraftScreenModel::default()
    };
    open(w, "lockpick", CraftScreen::new(model))
}

/// A composing screen: an entry open with a choice and two numbers, or a question in the options' place.
fn compose(w: &mut World, long: bool, asking: bool) -> Entity {
    let button = |plain| pick(long, plain, LONG_BUTTON);
    let option = |i: usize| ComposeOption { key: i as u64, name: name(long, i, "Warmth"), marked: i == 1, ..ComposeOption::default() };
    let row = |key: usize, plain: &str, text: &str, value| ComposeRow { key: key as u64, label: name(long, key, plain), text: text.into(), value };
    let number = |value, max| ComposeValue::Number { value, min: 1, max, step: 1 };
    let question = ComposeQuestion { title: name(long, 0, "Which one?"), options: (0..8).map(option).collect(), cancel_label: button("Cancel") };
    let model = ComposeScreenModel {
        heading: name(long, 0, "Composing"),
        options_title: button("What there is"),
        options: (0..12).map(option).collect(),
        question: asking.then_some(question),
        entries_title: button("In it"),
        entries: (0..3).map(|i| name(long, i, "Warmth, 5 points for 10 s")).collect(),
        open: (!asking).then_some(0),
        rows: vec![row(0, "Range", "On touch", ComposeValue::Choice { live: true }), row(1, "Strength", "100 points", number(100, 100)), row(2, "Time", "1440 s", number(1440, 1440))],
        remove_label: button("Take out"),
        done_label: button("Done"),
        totals: vec![ComposeTotal { label: button("Price"), value: "12345".into() }, ComposeTotal { label: button("Chance"), value: "85 %".into() }],
        name_label: button("Name"),
        name: "Stew".into(),
        note: pick(long, "It needs a name.", LONG_NAME),
        make_label: button("Make"),
        close_label: button("Close"),
        ready: true,
        ..ComposeScreenModel::default()
    };
    open(w, "lockpick", ComposeScreen::new(model))
}

fn map(w: &mut World, long: bool) -> Entity {
    wordy_labels(w, long);
    let bounds_m = Rect2::new(Vec2::splat(-2048.0), Vec2::splat(2048.0));
    let layer = MapLayer { id: MapLayerId::new("land"), bounds_m, reveal_cell_m: None, m_per_px: 1.0, style: id("plain") };
    let mut screen = MapScreen::new(layer, MapParams::default());
    screen.here = Some((Vec2::new(300.0, -200.0), 90.0));
    screen.pins = vec![(PinId(1), Vec2::new(500.0, -200.0))];
    screen.notice = pick(long, "No map of this place", LONG_NAME);
    let label = |i: usize, plain: &str, at| MapLabel { id: id(plain), priority: 1, text: name(long, i, plain), at };
    screen.labels = vec![label(0, "Harbour", Vec2::new(300.0, 0.0)), label(2, "Mill", Vec2::new(300.0, -400.0))];
    open(w, "lockpick", screen)
}

fn sweet_spot(w: &mut World, long: bool) -> Entity {
    let model = SweetSpotModel { title: name(long, 0, "Adept lock"), done: 1, of: 3, tool: name(long, 1, "Worn pick"), uses: "12 uses left".into(), strain01: 0.6, strain: pick(long, "Strain", LONG_BUTTON), hint: pick(long, "Feel for the spot.", &description()), auto: long, ..SweetSpotModel::default() };
    open(w, "lockpick", SweetSpotScreen { model, feel: SweetSpotFeel { mouse_deg_per_px: 0.5, stick_deg_per_s: 90.0 } })
}

/// Two columns as the character's sheet has them; the first row can be chosen and tells of numbers with a bar and of parts, values stand over and under their base.
fn sheet(w: &mut World, long: bool) -> Entity {
    let line = |i: usize, value: &str, fraction| DetailLine { name: name(long, i, "Reach"), value: value.into(), fraction, ..DetailLine::default() };
    let row = |i: usize| SheetRow {
        name: name(long, i, "Craft"),
        value: match i % 4 {
            1 => format!("{} (+5)", i * 7),
            3 => format!("{} (-5)", i * 7),
            _ => (i * 7).to_string(),
        },
        tone: match i % 4 {
            1 => SheetTone::Better,
            3 => SheetTone::Worse,
            _ => SheetTone::Plain,
        },
        over: pick(long, "Few", LONG_BUTTON),
        detail: pick(long, "About it", &description()),
        blocks: std::iter::once(DetailBlock { title: String::new(), lines: vec![line(i, "", Some(0.4)), line(i + 1, "35", None)] })
            .chain((i == 0).then(|| DetailBlock { title: pick(long, "The next one brings", LONG_NAME), lines: (0..8).map(|k| line(k, "40 → 45", None)).collect() }))
            .collect(),
        progress: Some(0.4),
        key: if i == 0 { "first".into() } else { String::new() },
        ..SheetRow::default()
    };
    let section = |i, n: usize| SheetSectionView { title: name(long, i, "Few"), rows: (0..n).map(row).collect() };
    let model = SheetScreenModel { heading: name(long, 0, "Ash"), about: name(long, 1, "Of nowhere"), columns: vec![vec![section(0, 5), section(1, 8)], vec![section(2, 27)]], ..SheetScreenModel::default() };
    open(w, "lockpick", SheetScreen::new(model))
}

/// A list of `count` rows in groups of up to five, and what is chosen in it: a picture of a model, a note, numbers with a bar, parts with pictures and side notes.
fn list(w: &mut World, long: bool, count: usize) -> Entity {
    let button = |plain| pick(long, plain, LONG_BUTTON);
    let picture = |model: bool| {
        let item = sf_ui_inventory::PictureSubject { category: id("misc"), keywords: Vec::new(), model: model.then(|| "demo/lantern.glb".to_owned()) };
        ListPicture { icon: Some("demo/all.png".into()), item: Some(item) }
    };
    let about = pick(long, "5 to 10 points, for 5 s, on touch", LONG_NAME);
    let part = |i: usize| DetailLine { picture: Some(picture(false)), name: name(long, i, "Warmth"), about: about.clone(), ..DetailLine::default() };
    let facts = vec![
        DetailLine { name: button("Cost"), value: "12".into(), ..DetailLine::default() },
        DetailLine { name: button("Condition"), value: "30 of 100".into(), fraction: Some(0.3), ..DetailLine::default() },
    ];
    let detail = |i: usize| ListDetail {
        over: name(long, i + 1, "Hearth"),
        notes: if i == 2 { vec![name(long, i, "Nothing comes of it.")] } else { Vec::new() },
        blocks: vec![DetailBlock { title: String::new(), lines: facts.clone() }, DetailBlock { title: button("What it does"), lines: (0..=i % 3).map(part).collect() }],
        aside: if i % 3 == 1 { name(long, i, "Nothing comes of it.") } else { String::new() },
    };
    let row = |i: usize| ListRow {
        key: i.to_string(),
        picture: (i % 4 != 3).then(|| picture(i.is_multiple_of(2))),
        name: name(long, i, "Lantern"),
        value: (i * 7).to_string(),
        chosen: i == 1,
        muted: i == 2,
        act: String::new(),
        detail: detail(i),
    };
    let rows: Vec<usize> = (0..count).collect();
    let group = |(i, rows): (usize, &[usize])| ListGroup { title: name(long, i, "Hearth"), value_title: button("Cost"), rows: rows.iter().map(|i| row(*i)).collect() };
    let model = ListScreenModel {
        title: name(long, 0, "Crafts"),
        about: name(long, 1, "Of nowhere"),
        groups: rows.chunks(5).enumerate().map(group).collect(),
        empty: pick(long, "You know no craft.", &description()),
        rest: ListDetail::default(),
        act: button("Make ready"),
    };
    open(w, "lockpick", ListScreen::new(model))
}

/// Every shared part of `kit.rs` on one full screen, in each of its states.
fn kit_page(w: &mut World, long: bool) -> Entity {
    use crate::kit::{full_screen, group, list, reading_width, row, small_text, tab, tabs, tip, title_text};
    use crate::widgets::{classes, label, role, set_disabled, spawn_framed_button};
    let say = |short: &str, wordy: &str| -> String { (if long { wordy } else { short }).to_owned() };
    let root = w.spawn(UiScreenRoot("kit".into())).id();
    let colors = w.resource::<crate::ScreenColors>().clone();
    let mut queue = bevy_ecs::world::CommandQueue::default();
    let mut commands = Commands::new(&mut queue, w);
    let c = &mut commands;
    let screen = full_screen(c, root, "sf-kit", say("Shared parts", LONG_NAME), &colors);
    let pages = tabs(c, screen.head, "sf-kit-tabs");
    for (i, name) in ["First", "Second", "Third"].into_iter().enumerate() {
        tab(c, pages, "sf-kit-tab", say(name, LONG_BUTTON), i == 0, &colors);
    }
    let left = list(c, screen.body, "sf-kit-list", 2.0);
    group(c, left, "sf-kit-group", say("A group", LONG_NAME), &colors);
    for (name, state) in [("A row", ""), ("The chosen row", "selected"), ("A row that is off", "disabled")] {
        let row = row(c, left, "sf-kit-row", say(name, LONG_NAME), "12", &colors);
        c.entity(row.button).insert(classes("sf-kit-row", &[(role::ROW, true), (state, !state.is_empty())]));
        set_disabled(c, row.button, state == "disabled");
    }
    let right = list(c, screen.body, "sf-kit-thing", 3.0);
    c.spawn((title_text("sf-kit-name", say("The thing itself", LONG_NAME), &colors), ChildOf(right)));
    let about = say("What one reads about it, in the size of everything one reads.", &[LONG_NAME; 6].join(". "));
    c.spawn((label("sf-kit-about", about, &colors), crate::widgets::breaks_words(), ChildOf(right))).insert(reading_width());
    c.spawn((small_text("sf-kit-note", say("A side note", LONG_NAME), &colors), ChildOf(right)));
    spawn_framed_button(c, Some(right), "sf-kit-button", say("Do it", LONG_BUTTON), &colors);
    let box_ = tip(c, root, "sf-kit-tip", &colors);
    c.spawn((small_text("sf-kit-tip-text", say("A tooltip", LONG_NAME), &colors), ChildOf(box_)));
    c.entity(box_).entry::<Node>().and_modify(|mut n| {
        n.display = Display::Flex;
        n.right = Val::Vw(6.0);
        n.bottom = Val::Vh(12.0);
    });
    queue.apply(w);
    w.resource_scope(|w, registry: Mut<UiRegistryRes>| { w.resource_mut::<ScreenStackRes>().0.push(&registry.0, "kit").expect("the page"); });
    root
}

fn main_menu(w: &mut World, long: bool, look: sf_ui::MainMenuLook) -> Entity {
    let mut model = super::main_menu();
    model.version = "Demo 1.2.3 (abc1234)".into();
    if long {
        for (i, entry) in model.entries.iter_mut().enumerate() {
            entry.label = (if i % 3 == 2 { LONG_WORD } else { LONG_BUTTON }).into();
            entry.detail = LONG_NAME.into();
        }
        model.title_text = LONG_NAME.into();
        model.version = LONG_NAME.into();
    }
    open(w, "main_menu", MainMenuScreen::new(model).with_look(look))
}

fn pause(w: &mut World, asking: bool) -> Entity {
    let mut model = PauseMenuModel::default();
    let windows = [PauseChoice::LevelUp, PauseChoice::Character, PauseChoice::Magic, PauseChoice::Journal, PauseChoice::Rest];
    model.aside = windows.map(PauseEntry::new).to_vec();
    let mut screen = PauseMenuScreen::new(model);
    if asking {
        screen.choose(PauseChoice::Quit);
    }
    open(w, "pause", screen)
}

fn options(w: &mut World, long: bool) -> Entity {
    let mut model = OptionsModel::from_settings(&w.resource::<UiRegistryRes>().0, None, None);
    wordy_options(&mut model, long);
    open(w, "options", OptionsScreen::new(model))
}

/// A page with groups and every kind of row: acting at once and waiting for Apply, on and off, after a restart.
const OPTIONS_PAGE: &str = r#"[
  define(kind: "ui.option_page", id: "picture", value: (order: 1, groups: [
    (id: "window", rows: ["d.mode", "d.size", "d.sync", "d.view"]),
    (id: "detail", rows: ["d.shadows", "d.textures", "d.grass", "d.waves", "d.distance"]),
    (id: "aid", rows: ["d.free", "d.again"]),
  ])),
  define(kind: "ui.option_page", id: "sound", value: (order: 2)),
  define(kind: "ui.option_page", id: "play", value: (order: 3)),
  define(kind: "ui.setting", id: "d.mode", value: (label: "mode", description: "mode-desc", page: "picture", apply: Confirm(keep_seconds: 15), kind: Choice(default: "full", options: ["full", "window"]))),
  define(kind: "ui.setting", id: "d.size", value: (label: "size", description: "size-desc", page: "picture", apply: Confirm(keep_seconds: 15), kind: Choice(default: "a", options: ["a", "b"]))),
  define(kind: "ui.setting", id: "d.sync", value: (label: "sync", description: "sync-desc", page: "picture", kind: Bool(default: true))),
  define(kind: "ui.setting", id: "d.view", value: (label: "view", description: "view-desc", page: "picture", kind: Int(default: 75, min: 60, max: 110, step: 5))),
  define(kind: "ui.setting", id: "d.shadows", value: (label: "shadows", description: "shadows-desc", page: "picture", kind: Choice(default: "high", options: ["low", "high"]))),
  define(kind: "ui.setting", id: "d.textures", value: (label: "textures", description: "textures-desc", page: "picture", apply: Restart, kind: Choice(default: "high", options: ["low", "high"]))),
  define(kind: "ui.setting", id: "d.grass", value: (label: "grass", description: "grass-desc", page: "picture", kind: Bool(default: true))),
  define(kind: "ui.setting", id: "d.waves", value: (label: "waves", description: "waves-desc", disabled_reason: "waves-off", page: "picture", kind: Bool(default: true))),
  define(kind: "ui.setting", id: "d.distance", value: (label: "distance", description: "distance-desc", page: "picture", kind: Float(default: 1.0, min: 0.0, max: 1.0, step: 0.05))),
  define(kind: "ui.setting", id: "d.free", value: (label: "free", description: "free-desc", page: "picture", kind: Action)),
  define(kind: "ui.setting", id: "d.again", value: (label: "again", description: "again-desc", page: "picture", kind: Action)),
  define(kind: "ui.setting", id: "d.loud", value: (label: "loud", page: "sound", kind: Int(default: 5, min: 0, max: 10))),
  define(kind: "ui.setting", id: "d.hints", value: (label: "hints", page: "play", kind: Bool(default: true))),
]"#;

const OPTIONS_WORDS: &str = "\
set-page-picture = Picture\nset-page-sound = Sound\nset-page-play = Play\n\
set-group-window = Window\nset-group-detail = Detail\nset-group-aid = Help\n\
mode = Window\nmode-full = Full screen\nmode-window = In a window\nmode-desc = How the game stands on the screen.\n\
size = Resolution\nsize-a = 1920 x 1080\nsize-b = 2560 x 1440\nsize-desc = More points are sharper and cost speed.\n\
sync = Vertical sync\nsync-desc = No torn lines. The picture waits for the screen, so the hands feel it a little later.\n\
view = Field of view\nview-desc = How much one sees at the sides.\n\
shadows = Shadows\nshadows-low = Low\nshadows-high = High\nshadows-desc = How sharp and how far.\n\
textures = Textures\ntextures-low = Low\ntextures-high = High\ntextures-desc = How fine things look up close.\n\
grass = Grass\ngrass-desc = Grass and small plants on the ground.\n\
waves = Waves\nwaves-desc = Moving water.\nwaves-off = Needs shadows on high.\n\
distance = View distance\ndistance-desc = How far the land is drawn.\n\
free = I am stuck\nfree-desc = Puts you on the nearest open ground.\n\
again = Prepare the data again\nagain-desc = Takes a few minutes. The game starts anew after it.\n\
loud = Loudness\nhints = Hints\n";

/// [`OPTIONS_PAGE`] with a value that waits for Apply, one that is not the default and one that is off; or its question.
fn options_page(w: &mut World, long: bool, asking: bool) -> Entity {
    let mut db = RecordDb::new();
    sf_ui::register_kinds(&mut db).expect("UI record kinds register");
    let source = db.add_source("demo", &[]);
    let outcome = apply_record_file(&mut db, source, OPTIONS_PAGE, RecordFormat::Ron).expect("the page's records parse");
    assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    let en: sf_ui::LanguageIdentifier = "en".parse().expect("a language");
    let words = sf_ui::L10nSource { mod_id: "demo".into(), locale: en.clone(), path: "l10n/en/demo.ftl".into(), text: OPTIONS_WORDS.into() };
    let localizer = sf_ui::Localizer::build(&[en], &[words], false).0;
    let mut model = OptionsModel::from_settings(&sf_ui::UiRegistry::build(&db).0, None, Some(&localizer));
    for row in model.pages.iter_mut().flat_map(|p| &mut p.rows) {
        match row.key.as_str() {
            "d.size" => row.value = sf_ui::SettingValue::Text("b".into()),
            "d.grass" => row.value = sf_ui::SettingValue::Bool(false),
            "d.distance" => row.value = sf_ui::SettingValue::Float(0.65),
            "d.waves" => row.enabled = false,
            _ => {}
        }
    }
    wordy_options(&mut model, long);
    let mut screen = OptionsScreen::new(model);
    if asking {
        screen.ask_reset();
    }
    open(w, "options", screen)
}

fn wordy_options(model: &mut OptionsModel, long: bool) {
    if long {
        for page in &mut model.pages {
            page.label = LONG_BUTTON.into();
            for (i, row) in page.rows.iter_mut().enumerate() {
                row.label = name(true, i, "");
                row.description = Some(description());
                if let OptionKind::Choice(options) = &mut row.kind {
                    for option in options {
                        option.1 = LONG_BUTTON.into();
                    }
                }
            }
        }
    }
}

/// The setup screen with `page`, its buttons in longer words.
fn setup(w: &mut World, long: bool, page: SetupPage) -> Entity {
    if long {
        let mut labels = w.resource_mut::<SetupLabels>();
        let l = &mut *labels;
        for word in [&mut l.prepare, &mut l.start_without, &mut l.start_anyway, &mut l.other_folder, &mut l.take, &mut l.keep, &mut l.skip, &mut l.try_again] {
            *word = LONG_BUTTON.into();
        }
        for word in [&mut l.stop, &mut l.quit, &mut l.up, &mut l.left_most_many] {
            *word = LONG_WORD.into();
        }
    }
    let mut screen = SetupScreen::default();
    screen.model.page = page;
    open(w, "setup", screen)
}

fn start_mod(long: bool, i: usize) -> StartMod {
    StartMod {
        id: format!("mod {i}"),
        name: name(long, i, "Better knots"),
        version: "1.2.0".into(),
        about: if long { description() } else { "Knots that hold.".into() },
        files: 120,
        on: i != 3,
        new: i == 2,
        missing: i == 4,
        absent: if i == 1 { vec![name(long, i, "Tar")] } else { Vec::new() },
        needs: (0..i % 3).map(|n| name(long, n, "Rope")).collect(),
        refuses: (0..i % 2).map(|n| name(long, n + 2, "Old rope")).collect(),
        loses_to: vec![name(long, i + 1, "Best knots")],
        errors: Vec::new(),
        unused: if i == 1 { vec![if long { description() } else { "Not used: songs for the pipe (3 files)".into() }] } else { Vec::new() },
        asks: false,
        parts: Vec::new(),
    }
}

/// The start page with a part in every state, `pressed` one after the other.
fn start(w: &mut World, long: bool, run: bool, pressed: &[StartAct]) -> Entity {
    if long {
        let mut labels = w.resource_mut::<StartLabels>();
        let l = &mut *labels;
        for word in [&mut l.play, &mut l.prepare, &mut l.cancel, &mut l.details, &mut l.again, &mut l.retry, &mut l.leave, &mut l.take_back, &mut l.other_folder, &mut l.missing, &mut l.failed, &mut l.mods, &mut l.add_mods, &mut l.open_folder, &mut l.reload, &mut l.undo, &mut l.save, &mut l.save_and_play, &mut l.on, &mut l.off, &mut l.up, &mut l.down, &mut l.mod_new] {
            *word = LONG_BUTTON.into();
        }
        l.quit = LONG_WORD.into();
    }
    let states = if run {
        [PartState::Ready, PartState::Running, PartState::Running, PartState::Waiting, PartState::Waiting]
    } else {
        [PartState::Ready, PartState::ToCheck, PartState::Missing, PartState::Failed, PartState::Left]
    };
    let part = |(i, state): (usize, PartState)| PartNow {
        step: "nets".into(),
        id: format!("part {i}"),
        label: name(long, i, ["Knots", "Floats", "Lamps", "Ropes", "Tar"][i]),
        without: name(long, i + 1, "the lamps on the quay"),
        can_wait: i > 1,
        can_leave: false,
        state,
        seconds: (state != PartState::Missing).then_some(4000.0 * f64::from(u8::try_from(i).unwrap_or(0))),
        stock: (state != PartState::Missing).then_some(Stock { count: 12, bytes: 700_000_000 * (i as u64 + 1) }),
        failures: (0..2).map(|n| WorkFailure { step: "ropes".into(), line: name(long, n + 1, ["the rope broke", "the knife is lost"][n]) }).collect(),
    };
    let model = StartPageModel {
        title: name(long, 0, "Harbour"),
        version: "0.4.2".into(),
        play: !run,
        run: run.then_some(StartRun { fraction: 0.4, minutes: Some(12), ..StartRun::default() }),
        mods: StartMods { rows: (0..12).map(|i| start_mod(long, i)).collect(), changed: true, prepare: true, locked: false },
        part_by_part: true,
        folders: vec![SetupFolder { step: "harbour".into(), label: name(long, 0, "The harbour"), path: folder(long), lacks: vec![name(long, 1, "the lamp"), name(long, 2, "rope.dat")] }],
        parts: states.into_iter().enumerate().map(part).collect(),
        ..StartPageModel::default()
    };
    let mut page = StartPage::new(model);
    for act in pressed {
        page.activate(act);
    }
    open(w, "start", page)
}

/// A folder's path, deep and of long words when `long`.
fn folder(long: bool) -> PathBuf {
    if long { ["/games", LONG_NAME, LONG_WORD, LONG_WORD, LONG_NAME].iter().collect() } else { "/games/Harbour".into() }
}

fn setup_folder(w: &mut World, long: bool, refused: bool) -> Entity {
    let place = |i: usize| SetupPlace { step: String::new(), path: folder(long), origin: name(long, i, "Fish shop"), given: false };
    let list = FolderPage {
        at: Some(folder(long)),
        up: Some(FolderSpot::Drives),
        folders: (0..12).map(|i| folder(long).join(name(long, i, "Quay"))).collect(),
        failed: None,
    };
    let page = SetupFolderPage {
        step: "harbour".into(),
        label: name(long, 0, "Where is the harbour?"),
        note: pick(long, "The folder the game was put in.", &description()),
        places: (0..3).map(place).collect(),
        refused: refused.then(|| (folder(long), SetupReason::Lacks(name(long, 1, "the bell")))),
        path: folder(long).display().to_string(),
        walked: false,
        list: Some(list),
        reading: false,
        skip: true,
        keep: true,
    };
    setup(w, long, SetupPage::Folder(Box::new(SetupFolderPage { keep: refused, ..page })))
}

fn setup_folders(long: bool) -> Vec<SetupFolder> {
    (0..2).map(|i| SetupFolder { step: String::new(), label: name(long, i, "Harbour"), path: folder(long), lacks: Vec::new() }).collect()
}

fn setup_ready(w: &mut World, long: bool) -> Entity {
    let mut folders = setup_folders(long);
    folders[0].lacks = (0..2).map(|i| name(long, i, "the bell")).collect();
    setup(w, long, SetupPage::Ready { why: SetupWhy::Changed, without: true, folders })
}

fn setup_working(w: &mut World, long: bool) -> Entity {
    let now = SetupNow { stage: name(long, 0, "The nets"), fraction: 0.4, minutes: Some(12), at_most: true, ..SetupNow::default() };
    setup(w, long, SetupPage::Working { now, stopping: false })
}

fn setup_failed(w: &mut World, long: bool) -> Entity {
    let reason = SetupReason::Panicked(pick(long, "the rope broke", &format!("{LONG_WORD}{LONG_WORD}{LONG_WORD} {}", description().repeat(6))));
    setup(w, long, SetupPage::Failed { step: name(long, 1, "Mend the nets"), reason, usable: true, skip: true, folders: setup_folders(long) })
}

fn keybinds(w: &mut World, long: bool) -> Entity {
    let mut keymap = w.resource_mut::<UiKeymap>();
    super::register_gameplay(&mut keymap.0);
    // The demo ships no strings, so an action shows its id made readable.
    let more = sf_ui::ActionDef::button("gameplay", &name(long, 0, "sneak"), ["key:ControlLeft", "key:ShiftRight", "pad:LeftThumb"]);
    let _ = keymap.0.register(more);
    open(w, "keybinds", KeybindsScreen::new(Some("gameplay")))
}

/// Four actions of the play, one changed.
fn play_actions(w: &mut World, long: bool) {
    let mut keymap = w.resource_mut::<UiKeymap>();
    for (i, word) in ["whistle", "wave", "sit", "sing"].into_iter().enumerate() {
        let word = if i < 2 { word.to_owned() } else { name(long, i, word) };
        let def = sf_ui::ActionDef::button("play", &word, if i == 0 { vec!["key:KeyH", "pad:LeftThumb"] } else { Vec::new() });
        let _ = keymap.0.register(def.press(sf_ui::PressMode::Hold));
    }
    let whistle = sf_ui::ActionRef::new("play", "whistle");
    let _ = keymap.0.set(&whistle, sf_ui::Device::Kbm, &["key:Ctrl+Shift+KeyH", "mouse:Middle"]);
}

/// Enough actions to scroll, in the play's and the menus' groups, one changed; `ask`: 1 waits for a key, 2 asks about one in use, 3 about "reset all".
fn keybinds_page(w: &mut World, long: bool, ask: u8) -> Entity {
    let mut keymap = w.resource_mut::<UiKeymap>();
    super::register_gameplay(&mut keymap.0);
    play_actions(w, long);
    let mut keymap = w.resource_mut::<UiKeymap>();
    let mut rebinder = sf_ui_bevy::UiRebinder::default();
    if ask == 1 || ask == 2 {
        let slot = sf_ui::SlotRef { action: sf_ui::ActionRef::new("play", "wave"), device: sf_ui::Device::Kbm, slot: 0 };
        let _ = rebinder.start(&keymap, slot);
    }
    if ask == 2 {
        let key = ["mouse:Middle".to_owned()];
        rebinder.0.update(&mut keymap.0, 0.0, sf_ui::CaptureFrame::default());
        rebinder.0.update(&mut keymap.0, 0.0, sf_ui::CaptureFrame { pressed: &key, held: &key });
    }
    w.insert_resource(rebinder);
    let screen = KeybindsScreen::new(None);
    open(w, "keybinds", if ask == 3 { screen.asking_reset() } else { screen })
}

/// What the player changed: other keys, one key for two actions, hold and toggle, empty slots.
fn keybinds_changed(w: &mut World, long: bool) -> Entity {
    play_actions(w, long);
    let mut keymap = w.resource_mut::<UiKeymap>();
    let _ = keymap.0.set(&sf_ui::ActionRef::new("play", "wave"), sf_ui::Device::Kbm, &["mouse:Middle"]);
    open(w, "keybinds", KeybindsScreen::new(Some("play")))
}

fn saveload(w: &mut World, long: bool, mode: SaveLoadMode, asking: bool) -> Entity {
    let save = |i: usize, title: &str| {
        let mut save = SaveEntryView::new(format!("00000{i}-manual"), i as u64, name(long, i, title));
        save.reason_label = pick(long, "Quicksave", LONG_BUTTON);
        save.subtitle = pick(long, "Day 3, evening", LONG_NAME);
        save.facts = [("Character", "Wanderer"), ("Level", "4"), ("Time played", "2 h 10 min")].map(|(n, v)| (pick(long, n, LONG_BUTTON), pick(long, v, LONG_NAME))).into();
        save
    };
    let mut entries: Vec<_> = (0..12).map(|i| save(i, "Tower")).collect();
    entries[1].damaged = true;
    let model = SaveLoadModel { mode, entries, can_delete: true, pictures: true, new_name: name(long, 0, "Save 8") };
    let mut screen = SaveLoadScreen::new(model);
    if asking {
        screen.offer("000002-manual", pick(long, "This save cannot be read. Load the one before it?", &description()));
    }
    open(w, "saveload", screen)
}

fn death(w: &mut World, long: bool) -> Entity {
    let model = DeathScreenModel { recent: Some(name(long, 0, "Quicksave, day 3")), fade: 1.0, ..DeathScreenModel::default() };
    open(w, "death", DeathScreen::new(model))
}

fn rest(w: &mut World, long: bool) -> Entity {
    let button = |plain| pick(long, plain, LONG_BUTTON);
    let model = RestScreenModel {
        title: name(long, 0, "Rest"),
        heading: name(long, 1, "It is 14:50"),
        note: pick(long, "You may not sleep here.", &description()),
        hours_line: pick(long, "8 hours, until 22:50", LONG_NAME),
        rest_label: button("Rest"),
        wait_label: button("Until healed"),
        ok_label: button("OK"),
        can_sleep: true,
        refused: false,
        max_hours: 24,
    };
    open(w, "lockpick", RestScreen::new(model, 8))
}

fn level_up(w: &mut World, long: bool) -> Entity {
    let path = "demo/trade.png".to_owned();
    if let Some(picture) = creation_picture(w)
        && let Some(mut images) = w.get_resource_mut::<RichImages>()
    {
        images.insert(path.clone(), picture);
    }
    let rows = (0..8).map(|i| LevelUpRow {
        name: name(long, i, "Strength"),
        value: format!("{} → {}", 40 + i, 43 + i),
        detail: ListDetail { notes: vec![pick(long, "How much one can carry, and how hard one hits.", &description())], ..ListDetail::default() },
        pickable: i != 3,
    });
    let model = LevelUpScreenModel {
        heading: name(long, 0, "Level 2"),
        note: pick(long, "3 left to choose", LONG_NAME),
        rows: rows.collect(),
        picks: 3,
        picture: Some(path),
        confirm_label: pick(long, "Done", LONG_BUTTON),
    };
    let mut screen = LevelUpScreen::new(model);
    screen.toggle(1);
    open(w, "lockpick", screen)
}

/// A picture of the shape and size of a sign's or a trade's: no art, only its place.
fn creation_picture(w: &mut World) -> Option<Handle<Image>> {
    let (width, height) = (256, 128);
    let pixels = (0..width * height).flat_map(|i| {
        let shade = if (i % width / 16 + i / width / 16) % 2 == 0 { 70 } else { 100 };
        [shade, shade, shade + 20, 255]
    });
    let mut image = Image { data: Some(pixels.collect()), ..Image::default() };
    (image.texture_descriptor.size.width, image.texture_descriptor.size.height) = (width, height);
    w.get_resource_mut::<Assets<Image>>().map(|mut images| images.add(image))
}

fn creation(w: &mut World, long: bool, tab: usize) -> Entity {
    let picture = creation_picture(w);
    let lines = |from: usize, count: usize, value: &str| (from..from + count).map(|i| (name(long, i, "Whistling"), value.to_owned())).collect();
    let facts = |title: &str, lines| ChargenFacts { title: pick(long, title, LONG_BUTTON), lines };
    let options = (0..12).map(|i| ChargenOptionView {
        name: name(long, i, "Sort"),
        text: pick(long, "About it", &description()),
        // The last one has none.
        picture: picture.clone().filter(|_| i != 11),
        facts: vec![facts("Knacks", lines(0, 5, "+5")), facts("Gives", lines(5, 2, ""))],
    });
    let options = options.collect();
    let text = ChargenBody::Text { value: name(long, 0, "Ash"), hint: name(long, 1, "Any name"), suggest: Some(pick(long, "Another", LONG_BUTTON)) };
    let rows = (0..3).map(|i| ChargenAnswer { label: pick(long, "Moniker", LONG_BUTTON), value: name(long, i, "Ash"), tab: i }).collect();
    let review = ChargenBody::Review { rows, facts: vec![facts("Body", lines(0, 3, "40")), facts("Mind", lines(3, 8, "35")), facts("Gives", lines(5, 2, ""))] };
    let slider = |at| ChargenRowKind::Slider { at, range: (0.0, 1.0), step: 0.05 };
    let row = |label: &str, i: usize, value: &str, kind| ChargenRow { label: pick(long, label, LONG_BUTTON), value: if value.is_empty() { String::new() } else { name(long, i, value) }, kind };
    let rows = vec![
        row("Start from", 0, "A tall one", ChargenRowKind::Choice),
        row("A little like", 1, "Nobody", ChargenRowKind::Choice),
        row("How much", 2, "40 %", slider(0.4)),
        row("Height", 3, "1.80 m", slider(1.0)),
        row("Shape further", 4, "", ChargenRowKind::Button),
    ];
    let page = |title: &str, i: usize, missing: bool, body| ChargenTab {
        title: pick(long, title, LONG_BUTTON),
        question: name(long, i, "Which one are you?"),
        answer: if missing { String::new() } else { name(long, i, "Ash") },
        missing,
        must_see: false,
        body,
        ways: Vec::new(),
    };
    let more = |title: &str, i: usize| page(title, i, false, ChargenBody::Text { value: name(long, i, "Ash"), hint: String::new(), suggest: None });
    let mut tabs = vec![
        page("Moniker", 0, false, text),
        page("Sort", 1, false, ChargenBody::Options { options, picked: Some(1) }),
        page("All", 2, true, review),
        page("Build", 3, false, ChargenBody::Rows { page: 0, rows }),
        more("Looks", 4),
        more("Trade", 5),
        more("Star", 6),
        more("Home", 7),
    ];
    tabs[1].ways = ["Ask me something", "Make my own"].map(|words| pick(long, words, LONG_BUTTON)).to_vec();
    tabs.rotate_left(tab);
    let model = ChargenScreenModel {
        figure: true,
        tabs,
        note: name(long, 1, "Still to choose: All"),
        next_label: pick(long, "Continue", LONG_BUTTON),
        confirm_label: pick(long, "Begin", LONG_BUTTON),
        ready: true,
    };
    open(w, "lockpick", ChargenScreen::new(model))
}

fn creation_window(w: &mut World, long: bool, parts: Vec<ChargenWindowPart>, detail: String) -> Entity {
    let model = ChargenWindowsModel {
        window: "open".into(),
        title: name(long, 1, "Which one are you?"),
        parts,
        figure: None,
        start: None,
        progress: String::new(),
        detail,
        notice: name(long, 0, "Say who you are."),
        back: Some(pick(long, "Back", LONG_BUTTON)),
        done: Some(pick(long, "Next", LONG_BUTTON)),
    };
    open(w, "lockpick", ChargenWindowsScreen::new(model))
}

fn creation_window_text(w: &mut World, long: bool) -> Entity {
    creation_window(w, long, vec![creation_field(long, false)], String::new())
}

fn creation_window_long_text(w: &mut World, long: bool) -> Entity {
    creation_window(w, long, vec![creation_field(long, true)], String::new())
}

fn creation_field(long: bool, lines: bool) -> ChargenWindowPart {
    let suggest = (!lines).then(|| pick(long, "Another", LONG_BUTTON));
    ChargenWindowPart::Text { title: pick(long, "Moniker", LONG_BUTTON), value: name(long, 0, "Ash"), suggest, long: lines }
}

fn creation_buttons(long: bool, title: &str, count: usize, under: bool) -> ChargenWindowPart {
    let labels = (0..count).map(|i| name(long, i, "Sort")).collect();
    ChargenWindowPart::Buttons { title: pick(long, title, LONG_BUTTON), labels, marked: Some(1), under }
}

/// A text and its answers, as a menu or a question has them.
fn creation_window_menu(w: &mut World, long: bool) -> Entity {
    creation_window(w, long, vec![creation_buttons(long, "Which way?", 3, false)], pick(long, "It rains. What now?", &description()))
}

/// A question whose answers are sentences: buttons of several lines.
fn creation_window_question(w: &mut World, long: bool) -> Entity {
    let labels = (0..3).map(|i| pick(long, "Wait for the ferry.", &description().repeat(1 + i % 2))).collect();
    let answers = ChargenWindowPart::Buttons { title: String::new(), labels, marked: None, under: false };
    let root = creation_window(w, long, vec![answers], pick(long, "It rains. What now?", &description()));
    if let Some(mut screen) = w.get_mut::<ChargenWindowsScreen>(root) {
        screen.model.progress = pick(long, "3 of 10", LONG_BUTTON);
    }
    root
}

/// What the answers come to: a text alone.
fn creation_window_result(w: &mut World, long: bool) -> Entity {
    let result = format!("{}\n\n{}", pick(long, "Your answers suggest:", &description()), name(long, 0, "Miller"));
    creation_window(w, long, Vec::new(), result)
}

fn creation_window_form(w: &mut World, long: bool) -> Entity {
    let column = |title, count| creation_buttons(long, title, count, false);
    let under = creation_buttons(long, "Moods", 2, true);
    creation_window(w, long, vec![creation_field(long, false), column("Trade", 1), under, column("Lead", 5), column("Back", 5)], String::new())
}

fn creation_window_chooser(w: &mut World, long: bool) -> Entity {
    creation_window(w, long, ["Wood", "Brass", "Strings"].map(|title| creation_buttons(long, title, 9, false)).to_vec(), String::new())
}

fn creation_window_lists(w: &mut World, long: bool) -> Entity {
    let list = |title: &str, count| ChargenWindowPart::List {
        title: pick(long, title, LONG_BUTTON),
        options: (0..count).map(|i| name(long, i, "Sort")).collect(),
        picked: Some(1),
    };
    creation_window(w, long, vec![list("Kin", 12), list("Nature", 2), list("Hat", 9), list("Scarf", 9)], pick(long, "Whistling +5", &description()))
}

/// A picture with its slider and steppers, a list over what the pick gives, the rest of it beside them.
fn creation_window_portrait(w: &mut World, long: bool) -> Entity {
    let options = |count| (0..count).map(|i| name(long, i, "Sort")).collect();
    let stepper = |title: &str| ChargenWindowPart::Stepper { title: pick(long, title, LONG_BUTTON), options: options(3), picked: Some(1) };
    let list = ChargenWindowPart::List { title: pick(long, "Kin", LONG_BUTTON), options: options(12), picked: Some(1) };
    let lines = |title: &str, under| ChargenWindowPart::Lines { title: pick(long, title, LONG_BUTTON), text: pick(long, "Whistling +5\nKnots +10", &description()), under };
    let parts = vec![list, stepper("Nature"), stepper("Hat"), stepper("Scarf"), lines("Gifts", true), lines("Tunes", false)];
    let root = creation_window(w, long, parts, String::new());
    let mut screen = w.get_mut::<ChargenWindowsScreen>(root).expect("just opened");
    screen.model.figure = Some(ChargenFigure { title: pick(long, "Looks", LONG_BUTTON), shown: true, turned: 600 });
    root
}

fn creation_window_review(w: &mut World, long: bool) -> Entity {
    let links = ["Moniker", "Kin", "Trade", "Omen"].iter().enumerate();
    let links = links.map(|(i, label)| ChargenLink { label: pick(long, label, LONG_BUTTON), value: name(long, i, "Sort") }).collect();
    creation_window(w, long, vec![ChargenWindowPart::Links(links)], pick(long, "Health 40", &description()))
}

fn loading(w: &mut World, long: bool) -> Entity {
    w.spawn(LoadingScreen::new(LoadingModel { image: None, progress: Some(0.4), hint: pick(long, "Loading", &description()) })).id()
}

/// The keyboard with rows as long as the shipped letters, a name half typed.
fn typing(w: &mut World, long: bool) -> Entity {
    if long {
        let l = &mut *w.resource_mut::<LegendLabels>();
        for word in [&mut l.capitals, &mut l.symbols, &mut l.space, &mut l.delete, &mut l.done] {
            *word = LONG_BUTTON.into();
        }
    }
    let rows = |rows: [&str; 3]| rows.map(str::to_owned).to_vec();
    let keys = TypeKeysDef {
        label: String::new(),
        order: 0,
        small: rows(["abcdefghij", "klmnopqrst", "uvwxyzmwmw"]),
        capitals: rows(["ABCDEFGHIJ", "KLMNOPQRST", "UVWXYZMWMW"]),
        symbols: rows(["1234567890", "àâäçéèêëîï", "ñôöùûüß:/-"]),
    };
    let field = w.spawn_empty().id();
    open(w, TYPE_SCREEN, TypeScreen::new(field, keys, name(long, 0, "Ash"), None))
}

fn message_box(w: &mut World, long: bool) -> Entity {
    let config = w.get_resource::<MessageBoxConfig>().cloned().unwrap_or_default();
    let plain = ["Leave it", "Take it along", "Break it", "Look again"];
    let buttons = plain.iter().enumerate().map(|(i, word)| if long && i == 2 { LONG_WORD.into() } else { pick(long, word, LONG_BUTTON) }).collect();
    w.resource_mut::<MessageBoxes>().show(pick(long, "Leave it here?", &description()), buttons, &config);
    w.spawn_empty().id()
}

/// An open offer of three quick replies, the last one too far off to be heard.
fn reply_panel(w: &mut World, long: bool) {
    let slot = |value: i32, slot: &str| ReplyOption { value, slot: id(slot), rule: id(slot), label: Some(LineRef { topic: id("reply"), response: id(slot) }), too_far: value == 2 };
    let offer = ReplyOffer {
        id: 9,
        speaker: ActorKey(7),
        player: PlayerId::HOST,
        set: id("guard"),
        urgency: BarkUrgency::Greet,
        options: [slot(0, "pass"), slot(1, "retort"), slot(2, "talk")].into_iter().collect(),
        deadline: Deadline { at_tick: DialogueTick(150), default: REPLY_IGNORE },
        opened: DialogueTick(100),
    };
    let panel = ReplyPanel::new(&offer, &|l: &LineRef| Some(name(long, l.response.as_str().len() % 3, "Just passing through.")), &|action: &str| action.trim_start_matches("reply_").to_owned(), 60.0);
    w.insert_resource(ReplyPanelView { panel: Some(panel), now: DialogueTick(100), context: "quick_replies".into() });
}

/// The HUD with nothing but somebody's words and the answers to them.
fn quick_replies(w: &mut World, long: bool) -> Entity {
    reply_panel(w, long);
    let mut toasts = w.resource_mut::<Toasts>();
    toasts.set_config(sf_ui::ToastConfig { fade_in: 0.0, ..sf_ui::ToastConfig::default() });
    toasts.push(pick(long, "Halt. What brings you here?", &description()));
    open(w, "hud", HudScreen)
}

/// The same with the second answer chosen, kept long enough to be drawn.
fn quick_replies_picked(w: &mut World, long: bool) -> Entity {
    let root = quick_replies(w, long);
    if let Some(panel) = w.resource_mut::<ReplyPanelView>().panel.as_mut() {
        panel.resolved(&ReplyResolved { player: PlayerId::HOST, speaker: ActorKey(7), set: id("guard"), end: ReplyEnd::Picked(id("retort")), rule: None, tick: DialogueTick(120) });
    }
    root
}

/// Everything the HUD can show at once: bars, a prompt with rows, a mark, the followed quest, quick replies and a message.
fn hud(w: &mut World, long: bool) -> Entity {
    let mut db = RecordDb::new();
    sf_ui::hud_layout::register_hud_kinds(&mut db).expect("the HUD's kinds register");
    let source = db.add_source("demo", &[]);
    let rows = PARTS.map(|id| format!("define(kind: \"ui.hud_part\", id: \"{id}\", value: ()),")).concat();
    let more = format!("define(kind: \"ui.hud_part\", id: \"hud.lantern\", value: (shows: Text(\"{}\"), place: (anchor: Some(Left)))),", name(long, 0, "Lantern"));
    let outcome = apply_record_file(&mut db, source, &format!("[{rows}{more}]"), RecordFormat::Ron).expect("the HUD's records parse");
    assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    w.resource_mut::<sf_ui_bevy::HudLayout>().set_records(&db);

    w.insert_resource(HudMarks([("level".to_owned(), name(long, 1, "Ready"))].into()));
    w.insert_resource(QuestLineView { line: Some(QuestLine { quest: name(long, 0, "The tide"), step: pick(long, "Go to the shore", &description()) }), ..QuestLineView::default() });
    let mut view = super::hud();
    if let Some(prompt) = &mut view.prompt {
        prompt.target = Some(name(long, 0, "Door"));
        prompt.rows = (0..4).map(|i| name(long, i, "Bread")).collect();
        prompt.state = vec![pick(long, "Locked", LONG_BUTTON)];
        prompt.highlight = Some(1);
    }
    w.insert_resource(view);
    reply_panel(w, long);
    let mut toasts = w.resource_mut::<Toasts>();
    toasts.set_config(sf_ui::ToastConfig { fade_in: 0.0, ..sf_ui::ToastConfig::default() });
    toasts.push(pick(long, "The bell rings", &description()));
    toasts.push(name(long, 2, "Taken"));
    let mut subtitles = w.resource_mut::<Subtitles>();
    let config = sf_ui::ToastConfig { fade_in: 0.0, ..*subtitles.config() };
    subtitles.set_config(config);
    subtitles.push(pick(long, "Mind the step, it is wet.", &description()));
    open(w, "hud", HudScreen)
}

fn hud_edit(w: &mut World, long: bool) -> Entity {
    hud(w, long);
    open(w, "hud_edit", HudEditScreen::default())
}
