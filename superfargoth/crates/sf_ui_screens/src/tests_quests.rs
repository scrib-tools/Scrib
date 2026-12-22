//! The followed quest on the screens (quests.md "Tracked quest"): the journal's button and the HUD's line. Headless (UI layout and text, no
//! window or GPU), as `tests.rs`.

use std::time::Duration;

use bevy::camera::{ComputedCameraValues, RenderTargetInfo};
use bevy::input::InputPlugin;
use bevy::input_focus::InputFocus;
use bevy::picking::{InteractionPlugin, PickingPlugin};
use bevy::prelude::*;
use bevy::text::{ComputedTextBlock, TextPlugin};
use bevy::time::TimeUpdateStrategy;
use bevy::ui::UiPlugin;
use bevy::ui_widgets::Activate;
use bevy_enhanced_input::prelude::*;
use sf_rpg::tracked::{PlayerQuests, QuestNames, can_track};
use sf_rpg::{RecordId, WorldRpg};
use sf_rpg_ui::tracked_line::TrackedLine;
use sf_rpg_ui::{Alphabet, BookContent, JournalLabels, JournalScreen, JournalSeen, QuestFilter};
use sf_ui_bevy::{ScreenStackRes, SfUiPlugin, UiRegistryRes, UiScreenRoot, UiTextPlugin};

use crate::demo::DemoWorld;
use crate::hud::HudParts;
use crate::journal::{JournalIntent, JournalParts};
use crate::*;

const TARGET: UVec2 = UVec2::new(1600, 1000);
/// Of the demo's three quests, the finished one.
const OVER: &str = "ferry";

/// The demo's journal, with a quest followed.
#[derive(Resource)]
struct Game {
    demo: DemoWorld,
    quests: PlayerQuests,
}

impl QuestNames for DemoWorld {
    fn listed_as(&self, quest: &RecordId) -> Option<&str> {
        self.world().quests.iter().find(|(q, _)| *q == quest).map(|(q, _)| q.as_str())
    }
}

impl JournalSource for Game {
    fn world(&self) -> &WorldRpg {
        self.demo.world()
    }

    fn labels(&self) -> &dyn JournalLabels {
        self.demo.labels()
    }

    fn tracked(&self) -> Option<&RecordId> {
        self.quests.tracked()
    }

    fn can_track(&self, quest: &RecordId) -> bool {
        can_track(quest, self.world(), &self.demo)
    }
}

fn game() -> App {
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
        PickingPlugin,
        InteractionPlugin,
        EnhancedInputPlugin,
        SfUiPlugin,
        UiTextPlugin,
    ))
    .add_plugins((SfScreensPlugin, QuestLinePlugin, JournalUiPlugin::<Game>::default()))
    .insert_resource(UiRegistryRes(demo::registry()))
    .insert_resource(Game { demo: demo::world(14, 4), quests: PlayerQuests::default() })
    .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(16)))
    .add_systems(Update, |mut asked: MessageReader<TrackAsked>, mut game: ResMut<Game>| {
        for TrackAsked(command) in asked.read() {
            let Game { demo, quests } = &mut *game;
            quests.apply(command.clone(), demo.world(), demo);
        }
    });
    app.world_mut().spawn((
        Camera2d,
        Camera {
            computed: ComputedCameraValues {
                target_info: Some(RenderTargetInfo { physical_size: TARGET, scale_factor: 1.0 }),
                ..default()
            },
            viewport: Some(bevy::camera::Viewport { physical_size: TARGET, ..default() }),
            ..default()
        },
    ));
    app.finish();
    app
}

fn frames(app: &mut App, n: usize) {
    for _ in 0..n {
        app.update();
    }
}

/// The label of a button, `None` while it is hidden.
fn words(app: &App, button: Entity) -> Option<String> {
    let world = app.world();
    let shown = world.get::<ComputedNode>(button).unwrap().size().x > 0.0;
    let label = world.get::<Children>(button).unwrap()[0];
    shown.then(|| world.get::<Text>(label).unwrap().0.clone())
}

#[test]
fn the_track_button_follows_the_open_quest_and_stops() {
    let mut app = game();
    let screen = JournalScreen::new(Alphabet::default(), 2, JournalSeen::default());
    let root = app.world_mut().spawn((UiScreenRoot("journal".into()), JournalUi::new(screen))).id();
    let registry = app.world().resource::<UiRegistryRes>().0.clone();
    app.world_mut().resource_mut::<ScreenStackRes>().0.push(&registry, "journal").unwrap();
    frames(&mut app, 3);
    let button = app.world().get::<JournalParts>(root).unwrap().track_button();
    let ask = |app: &mut App, intent: JournalIntent| {
        app.world_mut().get_mut::<JournalUi>(root).unwrap().request(intent);
        frames(app, 3);
    };
    let row = |app: &App, quest: &str| words(app, app.world().get::<JournalParts>(root).unwrap().row(&RecordId::new(quest)).unwrap()).unwrap();
    assert_eq!(words(&app, button), None, "the diary is no quest");

    let ledger = RecordId::new("ledger");
    ask(&mut app, JournalIntent::Open(BookContent::Quest(ledger.clone())));
    assert_eq!(words(&app, button).as_deref(), Some("Track this quest"));
    app.world_mut().trigger(Activate { entity: button });
    frames(&mut app, 3);
    assert_eq!(app.world().resource::<Game>().quests.tracked(), Some(&ledger));
    assert_eq!(words(&app, button).as_deref(), Some("Stop tracking"));
    assert_eq!(row(&app, "ledger"), "The Keeper's Ledger (tracked)");

    // Another quest is open: the button is its own, the mark stays on the followed one.
    ask(&mut app, JournalIntent::Open(BookContent::Quest(RecordId::new("lost_ring"))));
    assert_eq!(words(&app, button).as_deref(), Some("Track this quest"));
    assert_eq!((row(&app, "ledger"), row(&app, "lost_ring")), ("The Keeper's Ledger (tracked)".into(), "The Lost Ring".into()));

    ask(&mut app, JournalIntent::Open(BookContent::Quest(ledger)));
    app.world_mut().trigger(Activate { entity: button });
    frames(&mut app, 3);
    assert_eq!(app.world().resource::<Game>().quests.tracked(), None);
    assert_eq!(row(&app, "ledger"), "The Keeper's Ledger");

    ask(&mut app, JournalIntent::QuestFilter(QuestFilter::Finished));
    ask(&mut app, JournalIntent::Open(BookContent::Quest(RecordId::new(OVER))));
    assert_eq!(words(&app, button), None, "a finished quest is not followed");
}

/// Presses `key` for a frame.
fn tap(app: &mut App, key: KeyCode) {
    app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(key);
    app.update();
    app.world_mut().resource_mut::<ButtonInput<KeyCode>>().release(key);
    frames(app, 3);
}

/// The arrow keys and the pad's directions reach the button from where the journal opens; Enter and A press it.
#[test]
fn the_track_button_is_reached_and_pressed_without_a_mouse() {
    let mut app = game();
    // Navigation skips what cannot be seen; in the game `VisibilityPlugin` (it needs meshes) says what can.
    app.add_systems(PostUpdate, |mut parts: Query<&mut InheritedVisibility>| parts.iter_mut().for_each(|mut v| *v = InheritedVisibility::VISIBLE));
    let screen = JournalScreen::new(Alphabet::default(), 2, JournalSeen::default());
    let root = app.world_mut().spawn((UiScreenRoot("journal".into()), JournalUi::new(screen))).id();
    let registry = app.world().resource::<UiRegistryRes>().0.clone();
    app.world_mut().resource_mut::<ScreenStackRes>().0.push(&registry, "journal").unwrap();
    frames(&mut app, 3);
    let ledger = RecordId::new("ledger");
    app.world_mut().get_mut::<JournalUi>(root).unwrap().request(JournalIntent::Open(BookContent::Quest(ledger.clone())));
    frames(&mut app, 3);
    let button = app.world().get::<JournalParts>(root).unwrap().track_button();
    let focus = |app: &App| app.world().resource::<InputFocus>().get();
    assert!(focus(&app).is_some_and(|f| f != button));
    // The page buttons and the track button are in one row.
    tap(&mut app, KeyCode::ArrowRight);
    if focus(&app) != Some(button) {
        tap(&mut app, KeyCode::ArrowRight);
    }
    assert_eq!(focus(&app), Some(button));
    tap(&mut app, KeyCode::Enter);
    assert_eq!(app.world().resource::<Game>().quests.tracked(), Some(&ledger));

    tap(&mut app, KeyCode::ArrowLeft);
    assert!(focus(&app).is_some_and(|f| f != button));
    let pad = app.world_mut().spawn(Gamepad::default()).id();
    for push in [GamepadButton::DPadRight, GamepadButton::South] {
        for (down, amount) in [(true, 1.0), (false, 0.0)] {
            let mut pad = app.world_mut().get_mut::<Gamepad>(pad).unwrap();
            if down {
                pad.digital_mut().press(push);
            } else {
                pad.digital_mut().release(push);
            }
            pad.analog_mut().set(push, amount);
            frames(&mut app, 3);
        }
    }
    assert_eq!((focus(&app), app.world().resource::<Game>().quests.tracked()), (Some(button), None));
}

/// The HUD with a quest followed since before it was shown.
fn hud(shown: TrackedLine) -> (App, Entity, Entity) {
    let mut app = game();
    app.insert_resource(QuestLineSettings { shown, lines: 2, flash_s: 0.4, fade_s: 0.2 });
    say(&mut app, "Ask the miller.", 0);
    let root = app.world_mut().spawn((UiScreenRoot("hud".into()), HudScreen)).id();
    frames(&mut app, 6);
    let line = app.world_mut().query_filtered::<Entity, With<QuestLineParts>>().single(app.world()).unwrap();
    (app, root, line)
}

fn say(app: &mut App, step: &str, news: u32) {
    let mut view = app.world_mut().resource_mut::<QuestLineView>();
    view.line = Some(QuestLine { quest: "The Lost Kettle".into(), step: step.into() });
    view.changes += news;
}

fn is_shown(app: &App, line: Entity) -> bool {
    app.world().get::<ComputedNode>(line).unwrap().size().y > 0.0
}

fn step(app: &App, line: Entity) -> (String, f32) {
    let step = app.world().get::<QuestLineParts>(line).unwrap().step();
    (app.world().get::<Text>(step).unwrap().0.clone(), app.world().get::<TextColor>(step).unwrap().0.alpha())
}

#[test]
fn the_line_shows_the_step_and_takes_no_clicks() {
    let (mut app, root, line) = hud(TrackedLine::Always);
    assert!(is_shown(&app, line));
    let world = app.world();
    assert_eq!(world.get::<HudSlot>(line), Some(&HudSlot("hud.quest")));
    assert_eq!(world.get::<ChildOf>(line).unwrap().parent(), root);
    let name = world.get::<QuestLineParts>(line).unwrap().quest();
    assert_eq!(world.get::<Text>(name).unwrap().0, "The Lost Kettle");
    assert_eq!(step(&app, line).0, "Ask the miller.");
    for node in std::iter::once(line).chain(world.get::<Children>(line).unwrap().iter()) {
        assert_eq!(world.get::<Pickable>(node), Some(&Pickable::IGNORE));
    }

    // Two quiet marks come and go above it: it stays, and nothing overlaps.
    let marks = [("a", "Level up ready"), ("b", "Spark")].map(|(id, text)| (id.to_owned(), text.to_owned()));
    app.insert_resource(HudMarks(marks.into()));
    frames(&mut app, 3);
    assert!(is_shown(&app, line), "the marks replace only their own children");
    let edge = |e: Entity, side: f32| app.world().get::<UiGlobalTransform>(e).unwrap().translation.y + side * app.world().get::<ComputedNode>(e).unwrap().size().y / 2.0;
    let last = app.world().get::<HudParts>(root).unwrap().mark("b").unwrap();
    assert!(edge(last, 1.0) <= edge(line, -1.0), "below the marks");

    // A whole journal entry ends in an ellipsis on the last line.
    let entry = "The miller has not seen the kettle since the flood, but his daughter sold one much like it to a pedlar on the coast road. ".repeat(3);
    say(&mut app, &entry, 0);
    frames(&mut app, 12);
    let (text, _) = step(&app, line);
    let node = app.world().get::<QuestLineParts>(line).unwrap().step();
    assert!(text.ends_with('\u{2026}') && entry.starts_with(text.trim_end_matches('\u{2026}')) && text.len() > 30, "{text}");
    assert_eq!(app.world().get::<ComputedTextBlock>(node).unwrap().buffer().len(), 2);
    assert_ne!(app.world().get::<Visibility>(node), Some(&Visibility::Hidden));
    // More room, live: more of it.
    app.world_mut().resource_mut::<QuestLineSettings>().lines = 4;
    frames(&mut app, 12);
    assert!(step(&app, line).0.len() > text.len());
}

#[test]
fn off_hides_the_line() {
    let (mut app, _, line) = hud(TrackedLine::Off);
    assert!(!is_shown(&app, line));
    say(&mut app, "Go to Oda.", 1);
    frames(&mut app, 3);
    assert!(!is_shown(&app, line), "a change too");
    app.world_mut().resource_mut::<QuestLineSettings>().shown = TrackedLine::Always;
    frames(&mut app, 3);
    assert!(is_shown(&app, line), "live");
    app.world_mut().resource_mut::<QuestLineView>().line = None;
    frames(&mut app, 3);
    assert!(!is_shown(&app, line), "nothing is followed");
}

/// At 16 ms a frame: shown for 0.4 s, gone after 0.2 s more. Time stands still while the HUD is hidden.
#[test]
fn a_changed_step_shows_and_fades() {
    let (mut app, root, line) = hud(TrackedLine::OnChange);
    assert!(!is_shown(&app, line), "what it said from the start is no news");
    *app.world_mut().get_mut::<Visibility>(root).unwrap() = Visibility::Hidden;
    say(&mut app, "Go to Oda.", 1);
    frames(&mut app, 100);
    *app.world_mut().get_mut::<Visibility>(root).unwrap() = Visibility::Inherited;
    frames(&mut app, 10);
    assert!(is_shown(&app, line));
    assert_eq!(step(&app, line), ("Go to Oda.".to_owned(), 1.0));
    frames(&mut app, 22);
    let (_, alpha) = step(&app, line);
    assert!(is_shown(&app, line) && alpha > 0.0 && alpha < 1.0, "{alpha}");
    frames(&mut app, 10);
    assert!(!is_shown(&app, line));
    say(&mut app, "Bring it home.", 1);
    frames(&mut app, 3);
    assert_eq!((is_shown(&app, line), step(&app, line)), (true, ("Bring it home.".to_owned(), 1.0)));
}
