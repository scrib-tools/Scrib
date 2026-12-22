//! The followed quest on the screens (quests.md "Tracked quest"): the journal's button. Headless (UI layout and text, no
//! window or GPU), as `tests.rs`.

use std::time::Duration;

use bevy::camera::{ComputedCameraValues, RenderTargetInfo};
use bevy::input::InputPlugin;
use bevy::picking::{InteractionPlugin, PickingPlugin};
use bevy::prelude::*;
use bevy::text::TextPlugin;
use bevy::time::TimeUpdateStrategy;
use bevy::ui::UiPlugin;
use bevy::ui_widgets::Activate;
use bevy_enhanced_input::prelude::*;
use sf_rpg::tracked::{PlayerQuests, QuestNames, can_track};
use sf_rpg::{RecordId, WorldRpg};
use sf_rpg_ui::{Alphabet, BookContent, JournalLabels, JournalScreen, JournalSeen, QuestFilter};
use sf_ui_bevy::{ScreenStackRes, SfUiPlugin, UiRegistryRes, UiScreenRoot, UiTextPlugin};

use crate::demo::DemoWorld;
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
    .add_plugins((SfScreensPlugin, JournalUiPlugin::<Game>::default()))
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
