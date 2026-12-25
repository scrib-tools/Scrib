//! The journal as an open book on a page in the world, headless: where its parts lie, what the mouse, the keys and a pad do on it,
//! and that it costs nothing while nothing changes. What it looks like is the owner's to judge.

use std::time::Duration;

use bevy::camera::visibility::VisibilityPlugin;
use bevy::camera::{CameraProjectionPlugin, CameraUpdateSystems};
use bevy::ecs::system::RunSystemOnce;
use bevy::input::mouse::{MouseButtonInput, MouseScrollUnit, MouseWheel};
use bevy::input::{ButtonState, InputPlugin};
use bevy::input_focus::InputFocus;
use bevy::picking::input::PointerInputPlugin;
use bevy::picking::{InteractionPlugin, PickingPlugin};
use bevy::prelude::*;
use bevy::render::camera::camera_system;
use bevy::render::texture::ManualTextureViews;
use bevy::text::TextPlugin;
use bevy::time::TimeUpdateStrategy;
use bevy::ui::{UiPlugin, UiScale};
use bevy::window::{PrimaryWindow, WindowEvent, WindowPlugin};
use bevy_enhanced_input::prelude::EnhancedInputPlugin;
use sf_rpg::tracked::{PlayerQuests, TrackCommand, can_track};
use sf_rpg::{EntryDraft, GameTime, RecordId, RpgCommand, StageFlags, WorldRpg};
use sf_rpg_ui::{Alphabet, BookContent, JournalLabels, JournalScreen, JournalSeen, QuestFilter};
use sf_ui_bevy::page::{Page, PageAim, PagePointer, PageSurface, Pages};
use sf_ui_bevy::{ScreenStackRes, SfUiPlugin, UiRegistryRes, UiScreenRoot, UiSettings, UiTextPlugin, WHEEL_LINE};

use crate::demo::clip::{clip_faults, shown_texts};
use crate::demo::sizes::{LONG_BUTTON, LONG_NAME};
use crate::demo::{self, DemoWorld};
use crate::journal::{JournalButton, JournalFragment, JournalIntent, JournalPanel, JournalParts};
use crate::*;

const LOGICAL: Vec2 = Vec2::new(920.0, 640.0);
/// Of the demo's three quests one that can be followed.
const QUEST: &str = "ledger";

/// The words of the demo, or others.
struct Labels {
    demo: DemoWorld,
    day: &'static str,
    quest: Option<&'static str>,
}

impl JournalLabels for Labels {
    fn quest_name(&self, quest: &RecordId) -> Option<String> {
        self.quest.map(str::to_owned).or_else(|| self.demo.labels().quest_name(quest))
    }

    fn topic_name(&self, topic: &RecordId) -> Option<String> {
        self.demo.labels().topic_name(topic)
    }

    fn day_heading(&self, day: u32) -> String {
        format!("{} {}", self.day, day + 1)
    }
}

#[derive(Resource)]
struct Game {
    labels: Labels,
    version: u64,
    quests: PlayerQuests,
}

impl JournalSource for Game {
    fn world(&self) -> &WorldRpg {
        self.labels.demo.world()
    }

    fn labels(&self) -> &dyn JournalLabels {
        &self.labels
    }

    fn labels_version(&self) -> u64 {
        self.version
    }

    fn tracked(&self) -> Option<&RecordId> {
        self.quests.tracked()
    }

    fn can_track(&self, quest: &RecordId) -> bool {
        can_track(quest, self.world(), &self.labels.demo)
    }
}

/// A journal on a page in the world.
struct Held {
    app: App,
    root: Entity,
    sheet: Entity,
    page: Page,
    window: Entity,
    pad: Entity,
}

impl Held {
    /// The journal `made` with `entries` entries, the interface at `ui_scale`.
    fn open(entries: usize, ui_scale: f32, made: fn(JournalScreen) -> JournalUi) -> Self {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, TransformPlugin, AssetPlugin::default(), ImagePlugin::default(), bevy::image::TextureAtlasPlugin))
            .add_plugins((WindowPlugin { primary_window: None, ..default() }, CameraProjectionPlugin, TextPlugin, UiPlugin, InputPlugin))
            .init_asset::<Mesh>()
            .init_asset::<bevy::mesh::skinning::SkinnedMeshInverseBindposes>()
            .add_plugins((VisibilityPlugin, PointerInputPlugin, PickingPlugin, InteractionPlugin, bevy::ui_widgets::ButtonPlugin, EnhancedInputPlugin))
            .add_plugins((SfUiPlugin, UiTextPlugin, SfScreensPlugin, JournalUiPlugin::<Game>::default()))
            .init_resource::<ManualTextureViews>()
            .insert_resource(UiScale(ui_scale))
            .insert_resource(UiRegistryRes(demo::registry()))
            .insert_resource(Game { labels: Labels { demo: demo::world(entries, 30), day: "Day", quest: None }, version: 0, quests: PlayerQuests::default() })
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(16)))
            .add_systems(PostUpdate, camera_system.in_set(CameraUpdateSystems))
            .add_systems(Update, |mut asked: MessageReader<TrackAsked>, mut game: ResMut<Game>| {
                for TrackAsked(command) in asked.read() {
                    follow(&mut game, command.clone());
                }
            });
        let window = app.world_mut().spawn((Window { resolution: (1600, 900).into(), ..default() }, PrimaryWindow)).id();
        app.finish();
        let pad = app.world_mut().spawn(Gamepad::default()).id();
        let sheet = app.world_mut().spawn(Transform::default()).id();
        let page = Page::new(Vec2::new(0.46, 0.32), LOGICAL);
        let world = app.world_mut();
        let camera = world.run_system_once(move |mut pages: Pages| pages.open(sheet, page)).unwrap().camera;
        let screen = JournalScreen::new(Alphabet::default(), 2, JournalSeen::default());
        let root = world.spawn((UiScreenRoot("journal".into()), made(screen), UiTargetCamera(camera))).id();
        let registry = world.resource::<UiRegistryRes>().0.clone();
        world.resource_mut::<ScreenStackRes>().0.push(&registry, "journal").unwrap();
        let mut held = Self { app, root, sheet, page, window, pad };
        held.frames(6);
        held
    }

    fn frames(&mut self, n: usize) {
        (0..n).for_each(|_| self.app.update());
    }

    fn get<C: Component>(&self, entity: Entity) -> &C {
        self.app.world().get::<C>(entity).unwrap()
    }

    fn ui(&self) -> &JournalUi {
        self.get(self.root)
    }

    fn parts(&self) -> &JournalParts {
        self.get(self.root)
    }

    fn game(&mut self) -> Mut<'_, Game> {
        self.app.world_mut().resource_mut::<Game>()
    }

    fn tracked(&self) -> Option<&RecordId> {
        self.app.world().resource::<Game>().quests.tracked()
    }

    fn ask(&mut self, intent: JournalIntent) {
        self.app.world_mut().get_mut::<JournalUi>(self.root).unwrap().request(intent);
        self.frames(4);
    }

    fn px(&self) -> Vec2 {
        self.get::<PageSurface>(self.sheet).px.as_vec2()
    }

    /// Where a node lies on the page, in UI pixels.
    fn rect(&self, entity: Entity) -> Rect {
        let scale = self.px() / LOGICAL;
        Rect::from_center_size(self.get::<UiGlobalTransform>(entity).translation / scale, self.get::<ComputedNode>(entity).size() / scale)
    }

    fn is_shown(&self, entity: Entity) -> bool {
        self.get::<ComputedNode>(entity).size().min_element() > 0.0
    }

    fn words(&self, entity: Entity) -> String {
        let world = self.app.world();
        let own = world.get::<Text>(entity).map(|t| t.0.clone()).or_else(|| world.get::<TextSpan>(entity).map(|t| t.0.clone()));
        let under = world.get::<Children>(entity).into_iter().flatten().map(|c| self.words(*c));
        own.into_iter().chain(under).collect()
    }

    /// The words of the two pages.
    fn read(&self) -> [String; 2] {
        self.parts().bodies().map(|b| if self.is_shown(b) { self.words(b) } else { String::new() })
    }

    /// The button that asks for `intent`.
    fn button(&mut self, intent: &JournalIntent) -> Entity {
        let mut all = self.app.world_mut().query::<(Entity, &JournalButton)>();
        all.iter(self.app.world()).find(|(_, b)| b.0 == *intent).unwrap_or_else(|| panic!("no button for {intent:?}")).0
    }

    fn named(&mut self, name: &str) -> Vec<Entity> {
        let mut all = self.app.world_mut().query::<(Entity, &Name)>();
        all.iter(self.app.world()).filter(|(_, n)| n.as_str() == name).map(|(e, _)| e).collect()
    }

    fn fragments(&mut self) -> Vec<Entity> {
        self.app.world_mut().query_filtered::<Entity, With<JournalFragment>>().iter(self.app.world()).collect()
    }

    fn click(&mut self, entity: Entity) {
        assert!(self.is_shown(entity), "nothing to click");
        let to = self.page.point(self.rect(entity).center() / LOGICAL);
        self.app.world_mut().resource_mut::<PagePointer>().aim = PageAim::Ray(Ray3d::new(to + Vec3::Z, Dir3::NEG_Z));
        self.frames(2);
        for state in [ButtonState::Pressed, ButtonState::Released] {
            let input = MouseButtonInput { button: MouseButton::Left, state, window: self.window };
            self.app.world_mut().write_message(WindowEvent::MouseButtonInput(input));
            self.frames(1);
        }
        self.frames(3);
    }

    /// The wheel, over the middle of `entity`.
    fn wheel(&mut self, entity: Entity, unit: MouseScrollUnit, y: f32) {
        assert!(self.is_shown(entity), "nothing under the wheel");
        let to = self.page.point(self.rect(entity).center() / LOGICAL);
        self.app.world_mut().resource_mut::<PagePointer>().aim = PageAim::Ray(Ray3d::new(to + Vec3::Z, Dir3::NEG_Z));
        self.frames(2);
        let input = MouseWheel { unit, x: 0.0, y, window: self.window, phase: bevy::input::touch::TouchPhase::Moved };
        self.app.world_mut().write_message(WindowEvent::MouseWheel(input));
        self.frames(3);
    }

    fn press(&mut self, press: Press) {
        match press {
            Press::Key(key) => {
                self.app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(key);
                self.frames(1);
                self.app.world_mut().resource_mut::<ButtonInput<KeyCode>>().release(key);
            }
            Press::Pad(button) => {
                for down in [true, false] {
                    let mut pad = self.app.world_mut().get_mut::<Gamepad>(self.pad).unwrap();
                    if down {
                        pad.digital_mut().press(button);
                    } else {
                        pad.digital_mut().release(button);
                    }
                    pad.analog_mut().set(button, if down { 1.0 } else { 0.0 });
                    self.frames(1);
                }
            }
        }
        self.frames(3);
    }

    fn focus(&self) -> Option<Entity> {
        self.app.world().resource::<InputFocus>().get()
    }

    /// Presses the directions in `way` until the focus is on `to`, each as often as it moves the focus.
    fn walk(&mut self, way: &[Press], to: Entity) {
        for step in way {
            for _ in 0..40 {
                let from = self.focus();
                if from == Some(to) {
                    return;
                }
                self.press(*step);
                if self.focus() == from {
                    break;
                }
            }
        }
        let on = self.focus().map(|f| self.words(f));
        assert_eq!(self.focus(), Some(to), "the focus ends on {on:?}, not on {:?}", self.words(to));
    }
}

#[derive(Clone, Copy, Debug)]
enum Press {
    Key(KeyCode),
    Pad(GamepadButton),
}

fn follow(game: &mut Game, command: TrackCommand) {
    let Game { labels, quests, .. } = game;
    quests.apply(command, labels.demo.world(), &labels.demo);
}

fn quest() -> BookContent {
    BookContent::Quest(RecordId::new(QUEST))
}

const DIARY: JournalIntent = JournalIntent::Open(BookContent::Journal);
const QUESTS: JournalIntent = JournalIntent::Panel(JournalPanel::Quests);
const TOPICS: JournalIntent = JournalIntent::Panel(JournalPanel::Topics);

#[test]
fn the_book_fills_its_page_and_opens_at_the_newest() {
    for ui_scale in [1.0, 1.5] {
        let mut held = Held::open(14, ui_scale, JournalUi::book);
        assert!(held.rect(held.root).size().distance(LOGICAL) < 1.5, "the page, not the window: {:?}", held.rect(held.root));
        let whole = Rect::from_corners(Vec2::ZERO, LOGICAL).inflate(1.0);
        let boxes: Vec<Entity> = ["sf-journal-leaf", "sf-journal-foot", "sf-journal-ribbon"].iter().flat_map(|n| held.named(n)).collect();
        assert_eq!(boxes.len(), 7);
        for part in boxes {
            let rect = held.rect(part);
            assert!(whole.contains(rect.min) && whole.contains(rect.max), "{:?} at {rect:?}", held.get::<Name>(part));
        }

        let ui = held.ui();
        assert!(ui.screen.page_count() > 2 && !ui.list_open());
        assert_eq!((ui.screen.pages_per_spread(), ui.screen.spread_index() + 1), (2, ui.screen.spread_count()));
        assert!(held.read().concat().contains("Entry 14."), "{:?}", held.read());
        // The spread before it has two pages: each is as large, holds its lines, and has its number.
        held.ask(JournalIntent::Prev);
        let first = held.ui().screen.first_visible_page();
        let [left, right] = held.parts().bodies();
        assert!(held.rect(left).size().distance(held.rect(right).size()) < 1.5);
        for body in [left, right] {
            let lines: f32 = held.get::<Children>(body).iter().map(|c| held.rect(c).height()).sum();
            assert!(lines > 0.0 && lines <= held.rect(body).height() + 1.0, "{lines} in {:?}", held.rect(body));
        }
        let mut numbers = held.named("sf-journal-page-number");
        numbers.sort_by(|a, b| held.rect(*a).min.x.total_cmp(&held.rect(*b).min.x));
        let numbers: Vec<String> = numbers.into_iter().map(|e| held.words(e)).collect();
        assert_eq!(numbers, [(first + 1).to_string(), (first + 2).to_string()]);
        let marked: Vec<String> = held.named("sf-journal-ribbon").into_iter().filter(|e| held.get::<sf_ui_css::UiClass>(*e).0.contains("selected")).map(|e| held.words(e)).collect();
        assert_eq!(marked, ["Journal"]);
    }
}

#[test]
fn a_list_takes_the_left_page_and_the_quest_the_right() {
    let mut held = Held::open(14, 1.0, JournalUi::book);
    held.ask(JournalIntent::Prev);
    let [_, right] = held.read();
    let body = held.rect(held.parts().bodies()[1]);
    held.ask(QUESTS);
    assert!(held.ui().list_open());
    assert_ne!(held.read()[1], right);
    assert_eq!(held.read()[0], "", "the list lies on the left page");
    assert!(matches!(held.ui().screen.content(), BookContent::Quest(_)), "a quest is open on the right one");
    for chosen in [QuestFilter::Active, QuestFilter::Finished, QuestFilter::All] {
        held.ask(JournalIntent::QuestFilter(chosen));
        for filter in [QuestFilter::Active, QuestFilter::Finished, QuestFilter::All] {
            let button = held.button(&JournalIntent::QuestFilter(filter));
            assert_eq!(held.get::<sf_ui_css::UiClass>(button).0.contains("selected"), filter == chosen, "{filter:?} with {chosen:?} chosen");
        }
    }
    let row = held.parts().row(&RecordId::new(QUEST)).unwrap();
    let list = held.rect(row);
    assert!(held.is_shown(row) && list.max.x < body.min.x, "{list:?}");

    held.ask(JournalIntent::Open(quest()));
    let [left, first] = held.read();
    assert!(left.is_empty() && first.starts_with("The Keeper's Ledger"), "{first}");
    assert!(held.is_shown(held.parts().track_button()));
    assert_eq!(held.rect(held.parts().bodies()[1]), body, "the Follow button moves no line");
    let pages = held.ui().screen.page_count();
    assert!(pages > 1);
    held.ask(JournalIntent::Next);
    assert_eq!((held.ui().screen.first_visible_page(), held.ui().screen.page_count()), (1, pages), "one page at a time");
    assert_ne!(held.read()[1], first);

    held.ask(TOPICS);
    let topic = held.parts().rows().next().map(|(id, _)| id.clone()).unwrap();
    held.ask(JournalIntent::Open(BookContent::Topic(topic)));
    assert!(held.ui().list_open() && !held.is_shown(held.parts().track_button()));

    held.ask(DIARY);
    let screen = &held.ui().screen;
    assert!(!held.ui().list_open());
    assert_eq!((screen.pages_per_spread(), screen.spread_index() + 1), (2, screen.spread_count()));
    assert!(!held.read()[0].is_empty());
}

#[test]
fn turn_open_and_follow_with_the_mouse_at_interface_100_and_150() {
    for ui_scale in [1.0, 1.5] {
        let mut held = Held::open(14, ui_scale, JournalUi::book);
        let last = held.ui().screen.spread_index();
        let (prev, next, track) = (held.parts().prev_button(), held.parts().next_button(), held.parts().track_button());
        held.click(prev);
        assert_eq!(held.ui().screen.spread_index(), last - 1);
        held.click(next);
        assert_eq!(held.ui().screen.spread_index(), last);

        let ribbon = held.button(&QUESTS);
        held.click(ribbon);
        let row = held.parts().row(&RecordId::new(QUEST)).unwrap();
        held.click(row);
        assert_eq!(held.ui().screen.content(), &quest());
        held.click(track);
        assert_eq!(held.tracked(), Some(&RecordId::new(QUEST)));
        assert_eq!((held.words(track), held.words(row)), ("Stop tracking".into(), "The Keeper's Ledger (tracked)".into()));
        held.click(track);
        assert_eq!(held.tracked(), None);

        let ribbon = held.button(&DIARY);
        held.click(ribbon);
        assert_eq!((held.ui().screen.content(), held.ui().list_open()), (&BookContent::Journal, false));
    }
}

#[test]
fn the_book_works_with_keys_and_with_a_pad() {
    use Press::{Key, Pad};
    let keys = [KeyCode::KeyQ, KeyCode::KeyE, KeyCode::KeyF, KeyCode::ArrowLeft, KeyCode::ArrowRight, KeyCode::ArrowUp, KeyCode::ArrowDown, KeyCode::Enter].map(Key);
    let pad = [
        GamepadButton::LeftTrigger,
        GamepadButton::RightTrigger,
        GamepadButton::West,
        GamepadButton::DPadLeft,
        GamepadButton::DPadRight,
        GamepadButton::DPadUp,
        GamepadButton::DPadDown,
        GamepadButton::South,
    ]
    .map(Pad);
    for [prev, next, view, left, right, up, down, confirm] in [keys, pad] {
        let mut held = Held::open(14, 1.0, JournalUi::book);
        let last = held.ui().screen.spread_index();
        held.press(prev);
        assert_eq!(held.ui().screen.spread_index(), last - 1);
        held.press(next);
        assert_eq!(held.ui().screen.spread_index(), last);
        assert_eq!(held.focus(), Some(held.parts().next_button()));

        // From the corner to the list, to a quest, to its button, and back into the list.
        held.press(view);
        assert_eq!((held.ui().panel(), held.ui().list_open()), (JournalPanel::Quests, true));
        let row = held.parts().row(&RecordId::new(QUEST)).unwrap();
        held.walk(&[left, up, down], row);
        held.press(confirm);
        assert_eq!(held.ui().screen.content(), &quest());
        assert_eq!(held.focus(), Some(row), "it stays in the list");
        let track = held.parts().track_button();
        held.walk(&[down, right], track);
        held.press(confirm);
        assert_eq!(held.tracked(), Some(&RecordId::new(QUEST)));
        held.walk(&[left, up, down], row);

        // The topics are other rows; closing the list hides them. Either way the focus stays on something to see.
        held.press(view);
        assert_eq!((held.ui().panel(), held.ui().list_open()), (JournalPanel::Topics, true));
        assert_eq!(held.focus(), Some(held.parts().next_button()));
        let row = held.parts().rows().next().unwrap().1;
        held.walk(&[left, up, down], row);
        held.press(view);
        assert_eq!((held.ui().screen.content(), held.ui().list_open()), (&BookContent::Journal, false));
        assert_eq!(held.focus(), Some(held.parts().next_button()));
        held.press(view);
        assert_eq!((held.ui().panel(), held.ui().list_open()), (JournalPanel::Quests, true));
    }
}

#[test]
fn no_text_is_clipped_in_the_book() {
    let mut wrong = Vec::new();
    for (long, ui_scale) in [(false, 1.0), (false, 1.5), (true, 1.0)] {
        let mut held = Held::open(14, ui_scale, JournalUi::book);
        if long {
            let mut game = held.game();
            (game.labels.quest, game.version) = (Some(LONG_NAME), 1);
            let mut labels = held.app.world_mut().resource_mut::<ScreenLabels>();
            (labels.track, labels.active, labels.finished) = (LONG_BUTTON.into(), LONG_BUTTON.into(), LONG_BUTTON.into());
        }
        for text in [75_u16, 100, 125, 150] {
            held.app.world_mut().resource_mut::<UiSettings>().text_scale = f32::from(text) / 100.0;
            held.frames(8);
            let topic = BookContent::Topic(RecordId::new("amber"));
            for intents in [vec![DIARY], vec![DIARY, JournalIntent::Prev], vec![QUESTS, JournalIntent::Open(quest())], vec![TOPICS, JournalIntent::Open(topic)]] {
                for intent in intents {
                    held.ask(intent);
                }
                let screen = held.px();
                assert!(shown_texts(held.app.world_mut()).len() > 5);
                for f in clip_faults(held.app.world_mut(), screen) {
                    wrong.push(format!("text {text} %, interface {ui_scale}, long {long}: {} {:?} by {} in {}: {:?}", f.node, f.kind, f.over, f.inside, f.words));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{} faults:\n{}", wrong.len(), wrong.join("\n"));
}

/// A game marks its resource changed in every frame it touches it.
#[test]
fn an_idle_book_draws_and_lays_out_nothing_while_its_source_is_marked_changed() {
    for made in [JournalUi::book, JournalUi::new] {
        let mut held = Held::open(14, 1.0, made);
        held.app.add_systems(PreUpdate, |mut game: ResMut<Game>| game.set_changed());
        // The page is drawn for a while after it opened.
        held.frames(100);
        let drawn = held.fragments();
        let camera = held.get::<PageSurface>(held.sheet).camera;
        assert!(!drawn.is_empty());
        for frame in 0..100 {
            held.frames(1);
            assert!(!held.get::<Camera>(camera).is_active, "drawn in frame {frame}");
        }
        assert_eq!(held.fragments(), drawn, "not one block was made again");
        held.ask(JournalIntent::Prev);
        assert_ne!(held.fragments(), drawn);
    }
}

#[test]
fn new_words_an_entry_a_topic_or_a_followed_quest_show_at_once() {
    for made in [JournalUi::book, JournalUi::new] {
        let mut held = Held::open(2, 1.0, made);
        assert!(held.read().concat().contains("Day 1"), "{:?}", held.read());
        (held.game().labels.day, held.game().version) = ("Dies", 1);
        held.frames(3);
        assert!(held.read().concat().contains("Dies 1"), "{:?}", held.read());

        let entry = EntryDraft { source: None, text: "The well is dry.".into(), time: GameTime { day: 0, minute: 5 } };
        let stage = RpgCommand::SetStage { quest: RecordId::new(QUEST), stage: 10, flags: StageFlags::default(), entry: Some(entry) };
        held.game().labels.demo.world.apply(stage).unwrap();
        held.frames(3);
        assert!(held.read().concat().contains("The well is dry."), "{:?}", held.read());

        held.ask(QUESTS);
        let row = held.parts().row(&RecordId::new(QUEST)).expect("the quest it began");
        assert_eq!(held.words(row), "The Keeper's Ledger");
        follow(&mut held.game(), TrackCommand::Track(RecordId::new(QUEST)));
        held.frames(3);
        assert_eq!(held.words(row), "The Keeper's Ledger (tracked)");

        held.ask(TOPICS);
        let topic = RecordId::new("anvils");
        assert!(held.parts().row(&topic).is_none());
        held.game().labels.demo.world.apply(RpgCommand::AddTopic(topic.clone())).unwrap();
        held.frames(3);
        assert!(held.parts().row(&topic).is_some());
    }
}

/// Over the whole screen: a dark ground, the tabs above the book, room below for the line of keys, which has the way out. The
/// followed quest is open when the quests are.
#[test]
fn the_screen_is_covered_and_its_tabs_stand_above_the_book() {
    let mut held = Held::open(14, 1.0, JournalUi::new);
    assert!(held.rect(held.root).size().distance(LOGICAL) < 1.5);
    let [book] = held.named("sf-journal-spread")[..] else { panic!("one book") };
    let book = held.rect(book);
    assert!(book.min.x >= 0.0 && book.max.x <= LOGICAL.x && book.max.y < LOGICAL.y * 0.95, "{book:?}");
    let above = held.named("sf-journal-tab");
    assert_eq!(above.len(), 3);
    for button in above {
        assert!(held.rect(button).max.y <= book.min.y, "{:?}", held.rect(button));
    }
    follow(&mut held.game(), TrackCommand::Track(RecordId::new(QUEST)));
    held.ask(QUESTS);
    assert_eq!(held.ui().screen.content(), &quest());
}

/// A line of the wheel turns one spread, small steps of a trackpad add up, and over a list that scrolls no page turns.
#[test]
fn the_wheel_turns_the_pages_and_leaves_a_list_to_scroll() {
    let mut held = Held::open(14, 1.0, JournalUi::new);
    let page = held.named("sf-journal-leaf-body")[1];
    let at = |held: &Held| held.ui().screen.first_visible_page();
    // It opens at its end.
    let last = at(&held);
    assert!(last >= 2);
    held.wheel(page, MouseScrollUnit::Line, 1.0);
    assert_eq!(at(&held), last - 2);
    held.wheel(page, MouseScrollUnit::Line, -1.0);
    assert_eq!(at(&held), last);
    held.wheel(page, MouseScrollUnit::Pixel, 0.6 * WHEEL_LINE);
    assert_eq!(at(&held), last);
    held.wheel(page, MouseScrollUnit::Pixel, 0.6 * WHEEL_LINE);
    assert_eq!(at(&held), last - 2);
    held.ask(TOPICS);
    let before = at(&held);
    let topics = held.named("sf-journal-list")[0];
    held.wheel(topics, MouseScrollUnit::Line, 1.0);
    assert_eq!(at(&held), before);
}

#[test]
fn an_empty_journal_and_an_empty_list_say_so() {
    for made in [JournalUi::book, JournalUi::new] {
        let mut held = Held::open(0, 1.0, made);
        assert_eq!(held.read()[0], ScreenLabels::default().journal_empty);
        held.game().labels.demo.world = WorldRpg::default();
        held.ask(QUESTS);
        let words: Vec<String> = held.named("sf-journal-none").into_iter().filter(|e| held.is_shown(*e)).map(|e| held.words(e)).collect();
        assert!(words.contains(&ScreenLabels::default().journal_none), "{words:?}");
        assert_eq!(held.parts().rows().count(), 0);
    }
}
