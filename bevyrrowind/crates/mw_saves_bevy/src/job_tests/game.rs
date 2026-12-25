//! The game a made-up job is played in: its records ([`Content`]) and the headless game over them ([`Game`]).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use bevy::input::InputPlugin;
use bevy::picking::PickingPlugin;
use bevy::prelude::*;
use bevy::text::TextPlugin;
use bevy::time::TimeUpdateStrategy;
use bevy::ui::UiPlugin;
use mw_game_core::player::{HOST_KEY, PlayerMode};
use mw_rpg_bevy::dialogue::{GlobalScripts, RegionCell, Rpg, ScriptRegion};
use mw_rpg_bevy::inventory::GOLD;
use mw_rpg_bevy::item_use::UseItemRequest;
use mw_rpg_bevy::reading::READING;
use sf_character_bevy::{Character, CharacterPlacement};
use sf_coords::WorldTransform;
use sf_interaction_bevy::sf_interaction::UserKey;
use sf_interaction_bevy::{ActivateCommand, InteractionPlugin};
use sf_records::{RecordDb, RecordId, SourceId};
use sf_rpg::PlayerId;
use sf_rpg_ui::DialogueRequest;
use sf_save_bevy::{LoadDone, LoadRequest, SaveConfig, SaveDone, SaveRequest, SfSavePlugin};
use sf_sky_bevy::GameClock;
use sf_ui_bevy::{MessageBoxAnswer, MessageBoxConfig, MessageBoxes, ReaderAction, ReaderEvent, RichReader, ScreenStackRes};
use sf_ui_screens::{DialogueRequestEvent, DialogueScreen};
use sf_world::{IndexedPlacement, Partition, Placement, PlacementClass, PlacementFlags, PlacementId, RecordRef};
use sf_world_bevy::{ActivateCx, PlacementSpawner, PlacementSpawners, SpawnCx, WorldOverlay};
use tes3::esp::{
    Book, Cell, Dialogue, DialogueInfo, DialogueType2, Filter, FilterComparison, FilterType, FilterValue, GlobalValue, GlobalVariable,
    MiscItem, Npc, QuestState, Reference, Script, StartScript,
};

/// The plugin the made-up records come from.
const PLUGIN: &str = "job.esp";

/// A condition of a line.
pub(super) enum If<'a> {
    /// The quest is at this stage or past it.
    Stage(&'a str, i32),
    /// The player has it.
    Has(&'a str),
}

/// Made-up records and where the placed ones stand: all in the exterior cell (0, 0).
pub(super) struct Content {
    db: RecordDb,
    src: SourceId,
    placed: Vec<(String, PlacementClass)>,
    /// The last line of each topic: the next one is asked after it.
    last: BTreeMap<String, String>,
}

impl Content {
    /// Nothing but coins.
    pub(super) fn new() -> Self {
        let mut db = RecordDb::new();
        mw_records::register_kinds(&mut db).unwrap();
        let src = db.add_source(PLUGIN, &[]);
        db.define(src, RecordId::new(GOLD), MiscItem { id: GOLD.into(), ..MiscItem::default() }).unwrap();
        Self { db, src, placed: Vec::new(), last: BTreeMap::new() }
    }

    /// Someone standing in the cell.
    pub(super) fn person(&mut self, id: &str) {
        self.db.define(self.src, RecordId::new(id), Npc { id: id.into(), name: id.into(), ..Npc::default() }).unwrap();
        self.placed.push((id.into(), PlacementClass::Actor));
    }

    /// A thing lying in the cell, with its script's body.
    pub(super) fn thing(&mut self, id: &str, script: &str) {
        let script = self.script(id, script);
        self.thing_with(id, Some(script));
    }

    /// A note lying in the cell, with its script's body.
    pub(super) fn note(&mut self, id: &str, text: &str, script: &str) {
        let script = self.script(id, script);
        self.db.define(self.src, RecordId::new(id), Book { id: id.into(), text: text.into(), script, ..Book::default() }).unwrap();
        self.placed.push((id.into(), PlacementClass::Dynamic));
    }

    /// A thing lying in the cell without a script, or with that one ([`Self::script`]).
    pub(super) fn thing_with(&mut self, id: &str, script: Option<String>) {
        self.item_with(id, script);
        self.placed.push((id.into(), PlacementClass::Dynamic));
    }

    /// A thing that lies nowhere, without a script, or with that one.
    pub(super) fn item_with(&mut self, id: &str, script: Option<String>) {
        let script = script.unwrap_or_default();
        self.db.define(self.src, RecordId::new(id), MiscItem { id: id.into(), script, ..MiscItem::default() }).unwrap();
    }

    /// A script that runs from the start of the game, by its body.
    pub(super) fn at_the_start(&mut self, of: &str, body: &str) {
        let script = self.script(of, body);
        self.db.define(self.src, RecordId::new(of), StartScript { id: of.into(), script, ..StartScript::default() }).unwrap();
    }

    /// A number all scripts share.
    pub(super) fn number(&mut self, id: &str) {
        let number = GlobalVariable { id: id.into(), value: GlobalValue::Short(0), ..GlobalVariable::default() };
        self.db.define(self.src, RecordId::new(id), number).unwrap();
    }

    /// A script record; its id.
    pub(super) fn script(&mut self, of: &str, body: &str) -> String {
        let id = format!("{of}_script");
        let text = format!("Begin {id}\n{body}\nEnd\n");
        self.db.define(self.src, RecordId::new(&id), Script { id: id.clone(), text, ..Script::default() }).unwrap();
        id
    }

    /// A quest and its journal entries; the last one finishes it when `ends`.
    pub(super) fn quest(&mut self, id: &str, name: &str, entries: &[(i32, &str)], ends: bool) {
        let dial = Dialogue { id: id.into(), dialogue_type: DialogueType2::Journal, ..Dialogue::default() };
        let mut infos = vec![DialogueInfo { id: format!("{id}_name"), text: name.into(), quest_state: Some(QuestState::Name), ..DialogueInfo::default() }];
        for (n, (stage, text)) in entries.iter().enumerate() {
            let quest_state = (ends && n + 1 == entries.len()).then_some(QuestState::Finished);
            let mut info = DialogueInfo { id: format!("{id}_{stage}"), text: (*text).into(), quest_state, ..DialogueInfo::default() };
            info.data.disposition = *stage;
            infos.push(info);
        }
        for info in infos {
            self.db.define(self.src, mw_records::keys::info(&dial, &info), info).unwrap();
        }
        self.db.define(self.src, RecordId::new(id), dial).unwrap();
    }

    /// What `who` greets with: the first greeting whose conditions hold.
    pub(super) fn greeting(&mut self, who: &str, when: &[If<'_>], text: &str) {
        self.said("Greeting 0", DialogueType2::Greeting, who, when, text, "");
    }

    /// What `who` says of `topic` and what it does (`MWScript`): the first line whose conditions hold.
    pub(super) fn line(&mut self, topic: &str, who: &str, when: &[If<'_>], text: &str, does: &str) {
        self.said(topic, DialogueType2::Topic, who, when, text, does);
    }

    fn said(&mut self, topic: &str, dialogue_type: DialogueType2, who: &str, when: &[If<'_>], text: &str, does: &str) {
        let dial = Dialogue { id: topic.into(), dialogue_type, ..Dialogue::default() };
        let first = !self.last.contains_key(topic);
        let id = format!("line_{}", self.db.iter::<DialogueInfo>().count());
        let prev_id = self.last.insert(topic.into(), id.clone()).unwrap_or_default();
        let filters = when.iter().map(|c| {
            let (filter_type, id, least) = match c {
                If::Stage(quest, stage) => (FilterType::Journal, *quest, *stage),
                If::Has(item) => (FilterType::Item, *item, 1),
            };
            Filter { filter_type, id: id.into(), comparison: FilterComparison::GreaterEqual, value: FilterValue::Integer(least), ..Filter::default() }
        });
        let mut info = DialogueInfo {
            id,
            prev_id,
            text: text.into(),
            speaker_id: who.into(),
            script_text: does.into(),
            filters: filters.collect(),
            ..DialogueInfo::default()
        };
        info.data.speaker_rank = -1;
        info.data.player_rank = -1;
        self.db.define(self.src, mw_records::keys::info(&dial, &info), info).unwrap();
        if first {
            self.db.define(self.src, RecordId::new(topic), dial).unwrap();
        }
    }

    /// The records with the cell that holds the placed ones, and those placements.
    pub(super) fn finish(mut self) -> Records {
        let mut cell = Cell::default();
        let mut placements = Vec::new();
        for ((base, class), n) in self.placed.iter().zip(1..) {
            cell.references.insert((0, n), Reference { mast_index: 0, refr_index: n, id: base.clone(), ..Reference::default() });
            let placement = Placement {
                id: mw_world::ids::placement_id(PLUGIN, n),
                base: RecordRef::new(if *class == PlacementClass::Actor { "NPC_" } else { "MISC" }, base.as_str()),
                model: None,
                transform: WorldTransform::IDENTITY,
                class: *class,
                flags: PlacementFlags::empty(),
            };
            placements.push(IndexedPlacement { placement, radius: 0.5 });
        }
        self.db.define(self.src, mw_records::keys::exterior((0, 0)), cell).unwrap();
        Records { db: Arc::new(self.db), placements }
    }
}

/// [`Content::finish`]'s.
pub(super) struct Records {
    db: Arc<RecordDb>,
    placements: Vec<IndexedPlacement>,
}

/// Stand-in for the renderer's spawners: nothing to see. The game's hooks around it make the things usable.
struct Unseen;

impl PlacementSpawner for Unseen {
    fn spawn(&self, _: &mut World, _: &SpawnCx<'_>, _: &IndexedPlacement) -> u32 {
        0
    }
}

/// The game with its dialogue, journal, scripts, use pipeline, inventory, reading and save plugins; no window, no picture.
pub(super) struct Game<'a> {
    app: App,
    content: &'a Records,
}

impl<'a> Game<'a> {
    /// A new game: the player stands in the cell.
    pub(super) fn new(content: &'a Records, saves: &Path) -> Self {
        let mut game = Self::started(content, saves);
        game.enter_cell();
        game
    }

    /// The game started again (a new process), with that save loaded.
    pub(super) fn continued(content: &'a Records, saves: &Path, save: &Path) -> Self {
        let mut game = Self::started(content, saves);
        game.load(save);
        game
    }

    fn started(content: &'a Records, saves: &Path) -> Self {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            TransformPlugin,
            AssetPlugin::default(),
            ImagePlugin::default(),
            bevy::image::TextureAtlasPlugin,
            TextPlugin,
            UiPlugin,
            InputPlugin,
            (PickingPlugin, bevy::picking::InteractionPlugin),
        ))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(Time::<Fixed>::from_hz(60.0))
        .init_resource::<WorldOverlay>()
        .init_resource::<GameClock>()
        .add_plugins(InteractionPlugin)
        // Nothing streams, travels or looks around here; the systems that listen for it still run.
        .add_message::<sf_world_bevy::CellLoaded>()
        .init_resource::<mw_player_bevy::Focus>()
        .init_resource::<mw_player_bevy::UsePresses>()
        .insert_resource(PlayerMode { on: true, paused: false, body: None, last_ground: None });
        let mut spawners = PlacementSpawners::default();
        for class in [PlacementClass::Actor, PlacementClass::Dynamic] {
            spawners.set(class, Arc::new(Unseen));
        }
        app.insert_resource(spawners);
        // As `mw_exterior_bevy::exterior` adds them.
        let db = Some(content.db.clone());
        mw_rpg_bevy::dialogue::add(&mut app, db.clone(), None, None);
        mw_rpg_bevy::stats::add(&mut app, db.clone());
        mw_scripts_bevy::add(&mut app, Arc::new(sf_vfs::Vfs::builder().build()), 0);
        mw_rpg_bevy::inventory::add(&mut app, db);
        mw_rpg_bevy::inventory_ui::add(&mut app, false);
        app.add_plugins(SfSavePlugin { config: SaveConfig { root: saves.to_owned(), background: false, ..SaveConfig::default() } });
        crate::register(&mut app);
        // Stand-in for the player's body: the cell it stands in.
        app.world_mut().resource_mut::<ScriptRegion>().centre = Some(RegionCell::Exterior(0, 0));
        app.finish();
        app.cleanup();
        let mut game = Self { app, content };
        game.wait();
        game
    }

    /// A few frames, each a script tick when no menu stops the clock.
    pub(super) fn wait(&mut self) {
        for _ in 0..8 {
            self.app.update();
        }
    }

    // --- The cell: stand-in for the streaming ------------------------------------------------------------------------

    /// The cell's placements come in, as the overlay has them.
    fn enter_cell(&mut self) {
        let worldspace = mw_world::ids::exterior();
        let world = self.app.world_mut();
        let here = {
            let overlay = world.resource::<WorldOverlay>().0.read().unwrap();
            overlay.apply(&worldspace, Partition::Single, IVec3::ZERO, &self.content.placements)
        };
        let cell_entity = world.spawn_empty().id();
        for p in here {
            let spawner = world.resource::<PlacementSpawners>().for_class(p.placement.class).unwrap().clone();
            if p.placement.class == PlacementClass::Actor {
                let who = Character::record(p.placement.base.kind.clone(), p.placement.base.id.clone());
                world.spawn((who, CharacterPlacement(p.placement.id)));
            }
            spawner.activate(world, &ActivateCx { worldspace: &worldspace, cell: IVec3::ZERO, cell_entity, discard: false }, &p);
        }
        self.wait();
    }

    /// Everything in the cell goes, as when it unloads.
    fn leave_cell(&mut self) {
        let world = self.app.world_mut();
        let worldspace = mw_world::ids::exterior();
        for p in &self.content.placements {
            let spawner = world.resource::<PlacementSpawners>().for_class(p.placement.class).unwrap().clone();
            let cx = ActivateCx { worldspace: &worldspace, cell: IVec3::ZERO, cell_entity: Entity::PLACEHOLDER, discard: true };
            spawner.deactivate(world, &cx, p);
        }
        let people: Vec<Entity> = world.query_filtered::<Entity, With<Character>>().iter(world).collect();
        for e in people {
            world.despawn(e);
        }
    }

    fn placement(&self, base: &str) -> PlacementId {
        self.content.placements.iter().find(|p| p.placement.base.id.as_str() == base).expect("placed in the cell").placement.id
    }

    /// Whether `base` stands or lies in the cell.
    pub(super) fn is_there(&self, base: &str) -> bool {
        let handle = sf_script_bevy::sf_script::Handle(self.placement(base).0);
        self.app.world().resource::<sf_script_bevy::ScriptPlacements>().get(handle).is_some()
    }

    // --- What the player does ----------------------------------------------------------------------------------------

    /// The use key on `base`: talk to it, take it, open it.
    pub(super) fn use_on(&mut self, base: &str) {
        let target = self.placement(base);
        self.app.world_mut().write_message(ActivateCommand {
            user: UserKey::Player(HOST_KEY),
            actor: sf_script_bevy::PLAYER,
            target,
            verb: None,
            slot: None,
            priority: 0,
            tags: default(),
        });
        self.wait();
    }

    /// The open talk's window.
    fn talk(&mut self) -> (Entity, Mut<'_, DialogueScreen>) {
        let world = self.app.world_mut();
        world.query::<(Entity, &mut DialogueScreen)>().single_mut(world).expect("a talk is open")
    }

    /// The last thing said.
    pub(super) fn heard(&mut self) -> String {
        let (_, screen) = self.talk();
        let mut lines = screen.view.entries().filter_map(|e| if let sf_rpg_ui::EntryKind::Line(l) = &e.kind { Some(l.text()) } else { None });
        lines.next_back().expect("something was said")
    }

    fn answer(&mut self, request: DialogueRequest) {
        let screen = self.talk().0;
        self.app.world_mut().write_message(DialogueRequestEvent { screen, request });
        self.wait();
    }

    /// The topic's row in the open talk; the answer.
    pub(super) fn ask(&mut self, topic: &str) -> String {
        let topic = RecordId::new(topic);
        assert!(self.talk().1.view.topics().get(&topic).is_some(), "{topic} is offered");
        self.answer(DialogueRequest::Ask(topic));
        self.heard()
    }

    pub(super) fn goodbye(&mut self) {
        self.answer(DialogueRequest::Goodbye);
        assert!(!self.is_open("dialogue"), "the talk is over");
    }

    fn is_open(&self, screen: &str) -> bool {
        self.app.world().resource::<ScreenStackRes>().0.is_open(screen)
    }

    /// The use of a carried thing from the bag.
    pub(super) fn use_from_bag(&mut self, item: &str) {
        let item = RecordId::new(item);
        let rpg = self.app.world().resource::<Rpg>();
        let stack = rpg.state.pc.loadout.inventory().stacks().iter().find(|s| s.item == item).expect("in the bag").id;
        self.app.world_mut().write_message(UseItemRequest { player: PlayerId::HOST, stack, slot: None });
        self.wait();
    }

    /// A button of the open page, which closes on it.
    pub(super) fn page(&mut self, action: ReaderAction) {
        assert!(self.is_open(READING), "a page is open");
        let world = self.app.world_mut();
        let reader = world.query_filtered::<Entity, With<RichReader>>().single(world).expect("one page");
        world.write_message(ReaderEvent { reader, action });
        self.wait();
        assert!(!self.is_open(READING), "the page is closed");
    }

    /// The box on screen, with its text and its buttons, if there is one.
    pub(super) fn asked(&self) -> Option<(String, Vec<String>)> {
        let world = self.app.world();
        let boxes = &world.resource::<MessageBoxes>().0;
        assert_eq!(self.is_open(world.resource::<MessageBoxConfig>().screen.as_str()), !boxes.is_empty(), "a box that is up has the keys");
        boxes.current().map(|b| (b.text.clone(), b.buttons.clone()))
    }

    /// A button of the box on screen, not heard before the next frame.
    pub(super) fn choose(&mut self, index: usize) {
        let choice = self.app.world_mut().resource_mut::<MessageBoxes>().0.choose(index).expect("a box with that button");
        self.app.world_mut().write_message(MessageBoxAnswer(choice));
    }

    /// The player walks to where no script of the cell runs, or back into the cell.
    pub(super) fn walk(&mut self, away: bool) {
        let to = if away { 50 } else { 0 };
        self.app.world_mut().resource_mut::<ScriptRegion>().centre = Some(RegionCell::Exterior(to, 0));
        self.wait();
    }

    // --- Saves -------------------------------------------------------------------------------------------------------

    /// A quick save; its file.
    pub(super) fn save(&mut self) -> PathBuf {
        self.app.world_mut().write_message(SaveRequest::quick());
        self.app.update();
        let done = self.app.world_mut().resource_mut::<Messages<SaveDone>>().drain().last().expect("an answer");
        done.0.expect("saved").path
    }

    /// The save's world replaces this one and the cell comes in again.
    pub(super) fn load(&mut self, save: &Path) {
        self.leave_cell();
        self.app.world_mut().write_message(LoadRequest::path(save));
        self.app.update();
        let done = self.app.world_mut().resource_mut::<Messages<LoadDone>>().drain().last().expect("an answer");
        done.0.expect("loaded");
        self.enter_cell();
    }

    // --- What the player has -----------------------------------------------------------------------------------------

    /// How many the player carries.
    pub(super) fn has(&self, item: &str) -> u64 {
        self.rpg().state.pc.loadout.count(&RecordId::new(item))
    }

    /// The quest's stage and whether it is finished.
    pub(super) fn quest(&self, quest: &str) -> (i32, bool) {
        let state = self.rpg().state.world.quests.get(&RecordId::new(quest));
        (state.stage, state.finished)
    }

    /// The stages the quest's journal entries were written at, in order.
    pub(super) fn journal(&self, quest: &str) -> Vec<i32> {
        self.rpg().state.world.journal.for_quest(&RecordId::new(quest)).filter_map(|e| e.stage).collect()
    }

    /// The quest the player follows.
    pub(super) fn followed(&self) -> Option<&str> {
        self.rpg().quests.tracked().map(RecordId::as_str)
    }

    /// A number of the scripts.
    pub(super) fn number(&self, id: &str) -> f32 {
        self.rpg().state.globals.get(&RecordId::new(id)).copied().unwrap_or(0.0)
    }

    /// The scripts that slept through the last tick.
    pub(super) fn asleep(&self) -> usize {
        self.app.world().resource::<GlobalScripts>().rested()
    }

    fn rpg(&self) -> &Rpg {
        self.app.world().resource::<Rpg>()
    }
}
