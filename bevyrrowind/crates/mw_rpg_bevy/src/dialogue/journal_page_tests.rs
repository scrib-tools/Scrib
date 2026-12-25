//! The journal in the hands: the shipped page and use on a made-up body, with the real camera, mouse, keys and pad, over the
//! real [`Rpg`] of made-up quests. What it looks like is the owner's to judge.

use std::sync::Arc;
use std::time::Duration;

use bevy::camera::CameraProjectionPlugin;
use bevy::camera::visibility::VisibilityPlugin;
use bevy::input::ButtonState;
use bevy::input::gamepad::{Gamepad, GamepadButton};
use bevy::input::mouse::MouseButtonInput;
use bevy::picking::input::PointerInputPlugin;
use bevy::prelude::*;
use bevy::render::camera::camera_system;
use bevy::render::texture::ManualTextureViews;
use bevy::time::TimeUpdateStrategy;
use bevy::ui::UiScale;
use bevy::window::{PrimaryWindow, WindowEvent};
use mw_game_core::player::{PlayerBody, PlayerMode};
use sf_action::{ActionState, BASE_RULES, CharacterId, CharacterParams, RuleKey, RuleSet, SlotInfo, SlotTable};
use sf_action_bevy::{ActionBody, ActionCharacter, ActionRules};
use sf_calendar::CalendarView;
use sf_camera_bevy::{CameraFrame, PlayerCamera, SfCameraPlugin};
use sf_controller::{GroundHit, GroundProbe, Locomotion, MoverParams, ProbeQuery};
use sf_coords::{WorldPos, WorldTransform};
use sf_held_page_bevy::{HeldPagePlugin, HeldPageSystems, HolderStruck, PageInHands, PageTaken};
use sf_interaction_bevy::sf_interaction::Frame;
use sf_interaction_bevy::sf_interaction::data::Vocabulary;
use sf_interaction_bevy::{
    ActiveUse, HeldProp, HolderBody, HolderBones, InteractionPlugin as ObjectUsePlugin, ObjectUseData, ObjectUser, UseClock, UseProp, rebuild_object_use_data,
};
use sf_physics_bevy::HeldAttach;
use sf_records::{RecordDb, RecordFormat, RecordId, apply_record_file};
use sf_rpg::{EntryDraft, GameTime, RpgCommand, StageFlags};
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};
use sf_ui::{L10nSource, LanguageIdentifier, Localizer};
use sf_ui_bevy::page::{Page, PageSurface};
use sf_ui_bevy::UiLocalizer;
use sf_ui_screens::journal::{JournalButton, JournalIntent, JournalPanel, JournalParts};
use sf_ui_screens::{JournalLayout, JournalUiPlugin};

use super::super::{Rpg, services, words};
use super::*;

/// Of the made-up quests two of different names.
const QUESTS: [&str; 2] = ["tst_kettle", "tst_mill"];

const HANDS: &str = r#"[define(kind: "sf.anim.hand_frame", id: "humanoid", value: (left_bone: "hand_l", right_bone: "hand_r",
    points: { "mouth": (bone: "head"), "chest": (bone: "chest") }))]"#;

/// The camera meets nothing.
#[derive(Resource)]
struct Air;

impl GroundProbe for Air {
    fn probe(&self, _: &[ProbeQuery], out: &mut [Option<GroundHit>]) {
        out.fill(None);
    }
}

pub(crate) struct Game {
    pub(crate) app: App,
    pub(crate) body: Entity,
    camera: Entity,
    pad: Entity,
}

impl Game {
    /// In play with `journal.hand.enabled` as asked, the interface at `ui_scale`.
    pub(crate) fn new(in_hand: bool, ui_scale: f32) -> Self {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, TransformPlugin, AssetPlugin::default(), ImagePlugin::default(), bevy::image::TextureAtlasPlugin))
            .add_plugins((WindowPlugin { primary_window: None, ..default() }, CameraProjectionPlugin, bevy::text::TextPlugin, bevy::ui::UiPlugin))
            .init_asset::<Mesh>()
            .init_asset::<StandardMaterial>()
            .init_asset::<bevy::mesh::skinning::SkinnedMeshInverseBindposes>()
            .add_plugins((bevy::input::InputPlugin, VisibilityPlugin, PointerInputPlugin, PickingPlugin, InteractionPlugin, bevy::ui_widgets::ButtonPlugin))
            .add_plugins((bevy_enhanced_input::prelude::EnhancedInputPlugin, TunablesPlugin, sf_ui_bevy::SfUiPlugin, sf_ui_bevy::UiTextPlugin))
            .add_plugins((sf_ui_screens::SfScreensPlugin, JournalUiPlugin::<Rpg>::default(), ObjectUsePlugin, HeldPagePlugin, SfCameraPlugin::<Air>::default()))
            .init_resource::<ManualTextureViews>()
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(20)))
            .insert_resource(UiScale(ui_scale))
            .insert_resource(Air)
            .insert_resource(ActionRules {
                rules: RuleSet::from_ron(&BASE_RULES).unwrap(),
                slots: Box::new(["loco.move", "air.fall"].iter().fold(SlotTable::new(), |t, s| t.with(s, SlotInfo::looping()))),
            })
            .insert_resource(UiRegistryRes(mw_boot_bevy::ui_screens::screens()))
            .insert_resource(mw_controls_bevy::strings())
            .insert_resource(PlayerMode { on: true, paused: false, body: None, last_ground: None })
            .insert_resource(Rpg::new(Arc::new(crate::quest_track::tests::records())).unwrap())
            .add_systems(PostUpdate, camera_system.in_set(bevy::camera::CameraUpdateSystems))
            .add_systems(PostUpdate, attach.before(HeldPageSystems::Place))
            .add_observer(ready);
        add(&mut app);
        words::add(&mut app);
        crate::quest_track::add(&mut app);
        app.add_systems(Update, services::sync_clock.after(ScreenSystems::Input));
        mw_controls_bevy::add(&mut app);

        let mut db = RecordDb::new();
        sf_interaction_bevy::sf_interaction::data::register_kinds(&mut db).unwrap();
        for (name, text) in [("shipped", mw_base::GAME.text("records/object_use.ron")), ("made up", HANDS.to_owned())] {
            let source = db.add_source(name, &[]);
            assert!(apply_record_file(&mut db, source, &text, RecordFormat::Ron).unwrap().errors.is_empty());
        }
        assert!(rebuild_object_use_data(app.world_mut(), &db, &Vocabulary::default()));

        app.world_mut().spawn((Window { resolution: (1600, 900).into(), ..default() }, PrimaryWindow));
        let character = ActionCharacter::new(CharacterId(1), ActionState::new(RuleKey::of("loco")), CharacterParams::default());
        let stands = ActionBody::new(Locomotion::new(WorldPos::ORIGIN, 0.0), MoverParams::default(), WorldPos::ORIGIN);
        let body = app.world_mut().spawn((PlayerBody, character, stands, Transform::default())).id();
        let camera = app.world_mut().spawn((PlayerCamera::new(body), Camera3d::default(), Transform::default())).id();
        let pad = app.world_mut().spawn(Gamepad::default()).id();
        app.finish();
        let mut game = Self { app, body, camera, pad };
        for quest in QUESTS {
            let entry = EntryDraft { source: None, text: format!("About {quest}."), time: GameTime::default() };
            let command = RpgCommand::SetStage { quest: RecordId::new(quest), stage: 10, flags: StageFlags::default(), entry: Some(entry) };
            game.app.world_mut().resource_mut::<Rpg>().state.world.apply(command).unwrap();
        }
        game.switch(in_hand);
        game
    }

    pub(crate) fn frames(&mut self, n: usize) {
        (0..n).for_each(|_| self.app.update());
    }

    pub(crate) fn switch(&mut self, on: bool) {
        self.app.world_mut().write_message(SetTunable::new("journal.hand.enabled", if on { "true" } else { "false" }, SetBy::Console));
        self.frames(4);
    }

    pub(crate) fn key(&mut self, key: KeyCode) {
        self.app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(key);
        self.frames(1);
        self.app.world_mut().resource_mut::<ButtonInput<KeyCode>>().release(key);
        self.frames(4);
    }

    pub(crate) fn tap(&mut self, button: GamepadButton) {
        for down in [true, false] {
            let mut pad = self.app.world_mut().get_mut::<Gamepad>(self.pad).unwrap();
            if down { pad.digital_mut().press(button) } else { pad.digital_mut().release(button) }
            pad.analog_mut().set(button, if down { 1.0 } else { 0.0 });
            self.frames(1);
        }
        self.frames(4);
    }

    pub(crate) fn is_open(&self, id: &str) -> bool {
        self.app.world().resource::<ScreenStackRes>().0.is_open(id)
    }

    pub(crate) fn pauses(&self) -> bool {
        self.app.world().resource::<ScreenStackRes>().0.pauses_game()
    }

    pub(crate) fn character(&mut self) -> Mut<'_, ActionCharacter> {
        self.app.world_mut().get_mut(self.body).unwrap()
    }

    /// The layout and the camera of each journal there is.
    pub(crate) fn journals(&mut self) -> Vec<(JournalLayout, Option<Entity>)> {
        let mut all = self.app.world_mut().query::<(&JournalUi, Option<&UiTargetCamera>)>();
        all.iter(self.app.world()).map(|(ui, on)| (ui.layout(), on.map(|c| c.0))).collect()
    }

    pub(crate) fn sheets(&mut self) -> usize {
        self.app.world_mut().query::<&PageInHands>().iter(self.app.world()).count()
    }

    /// The journal is the book on the page in the player's hands.
    pub(crate) fn assert_held(&mut self, why: &str) {
        let (sheet, surface) = self.app.world_mut().query::<(&PageInHands, &PageSurface)>().single(self.app.world()).map(|(p, s)| (p.clone(), s.clone())).unwrap();
        assert_eq!((sheet.holder, sheet.camera), (self.body, self.camera), "{why}");
        assert_eq!(self.journals(), [(JournalLayout::Book, Some(surface.camera))], "{why}: drawn on the sheet");
        assert!(self.is_open(JOURNAL_PAGE) && !self.is_open(JOURNAL), "{why}");
        assert!(self.app.world().get::<ActiveUse>(self.body).is_some_and(|u| u.use_id.as_str() == "book.hold_open"), "{why}");
    }

    pub(crate) fn assert_nothing_left(&mut self, why: &str) {
        assert!(!self.is_open(JOURNAL_PAGE) && !self.is_open(JOURNAL), "{why}: still open");
        assert_eq!((self.journals(), self.sheets()), (Vec::new(), 0), "{why}: a screen or a sheet is left");
        let world = self.app.world();
        assert!(world.get::<ActiveUse>(self.body).is_none() && world.get::<CameraFrame>(self.camera).is_none(), "{why}: the hands or the camera");
    }

    pub(crate) fn parts(&mut self) -> &JournalParts {
        self.app.world_mut().query::<&JournalParts>().single(self.app.world()).unwrap()
    }

    /// The words under a node.
    pub(crate) fn words(&self, node: Entity) -> String {
        let world = self.app.world();
        let own = world.get::<Text>(node).map(|t| t.0.clone()).or_else(|| world.get::<TextSpan>(node).map(|t| t.0.clone()));
        own.into_iter().chain(world.get::<Children>(node).into_iter().flatten().map(|c| self.words(*c))).collect()
    }

    /// Clicks a node of the page where the player's camera shows it on the window.
    pub(crate) fn click(&mut self, node: Entity) {
        let world = self.app.world_mut();
        let window = world.query_filtered::<Entity, With<PrimaryWindow>>().single(world).unwrap();
        let (page, surface, sheet) = world.query::<(&Page, &PageSurface, &GlobalTransform)>().single(world).unwrap();
        let on_page = world.get::<UiGlobalTransform>(node).unwrap().translation / surface.px.as_vec2();
        assert!(world.get::<ComputedNode>(node).unwrap().size().min_element() > 0.0 && on_page.min_element() > 0.0 && on_page.max_element() < 1.0, "not on the page");
        let at = page.in_world(sheet) * ((on_page - 0.5) * Vec2::new(page.size.x, -page.size.y)).extend(0.0);
        let at = world.get::<Camera>(self.camera).unwrap().world_to_viewport(world.get(self.camera).unwrap(), at).expect("before the camera");
        world.get_mut::<Window>(window).unwrap().set_cursor_position(Some(at));
        self.frames(2);
        for state in [ButtonState::Pressed, ButtonState::Released] {
            self.app.world_mut().write_message(WindowEvent::MouseButtonInput(MouseButtonInput { button: MouseButton::Left, state, window }));
            self.frames(1);
        }
        self.frames(4);
    }

    pub(crate) fn tracked(&self) -> Option<&str> {
        self.app.world().resource::<Rpg>().quests.tracked().map(RecordId::as_str)
    }
}

/// The game's side of a use (`mw_player_bevy::held_page`): the body's bones, and where the hands have the sheet.
fn ready(taken: On<PageTaken>, mut commands: Commands) {
    let at = |x: f32, y: f32| Frame { translation: Vec3::new(x, y, 0.0), rotation: Quat::IDENTITY };
    let bones = [("hand_l", at(0.3, 1.0)), ("hand_r", at(-0.3, 1.0)), ("chest", at(0.0, 1.3)), ("head", at(0.0, 1.6))];
    let body = HolderBody { rotation: Quat::IDENTITY, scale: Vec3::ONE };
    #[allow(clippy::default_trait_access, reason = "the tags' SmallVec is not a dependency here")]
    let user = ObjectUser { skeleton: "humanoid".into(), right_handed: true, tags: Default::default() };
    let bones = HolderBones(bones.map(|(n, f)| (n.to_owned(), f)).into(), Some(body));
    commands.entity(taken.holder).insert((user, bones, UseClock::default(), HeldAttach(None)));
}

fn attach(mut holders: Query<(Option<&ActiveUse>, &mut HeldAttach)>, props: Query<&UseProp>) {
    for (using, mut attach) in &mut holders {
        let at = using.and_then(|u| props.get(u.prop).ok()).map(|p| p.world);
        attach.0 = at.map(|f| WorldTransform { pos: WorldPos::ORIGIN.offset(f.translation), rotation: f.rotation, scale: Vec3::ONE });
    }
}

#[test]
fn the_shipped_page_of_the_journal_has_its_use() {
    let game = Game::new(true, 1.0);
    let data = game.app.world().resource::<ObjectUseData>();
    assert!(data.issues().is_empty(), "{:?}", data.issues());
    let page = data.page(&RecordId::new(JOURNAL)).expect("the journal's page");
    assert!(data.get(&page.use_id).is_some());
    let screens = mw_boot_bevy::ui_screens::screens();
    assert!([JOURNAL, JOURNAL_PAGE].iter().all(|id| screens.screen(id).is_some()));
}

/// One way to end reading.
type Close = fn(&mut Game);

#[test]
fn every_way_out_ends_screen_and_sheet() {
    let ways: [(&str, Close); 8] = [
        ("the key", |g| g.key(KeyCode::KeyJ)),
        ("Back", |g| g.key(KeyCode::Escape)),
        ("Back on a pad", |g| g.tap(GamepadButton::East)),
        ("a hit", |g| {
            let holder = g.body;
            g.app.world_mut().write_message(HolderStruck { holder });
        }),
        ("a fall", |g| g.character().state.mov = RuleKey::of("air.fall")),
        ("water", |g| g.character().state.body.swimming = true),
        ("a weapon", |g| g.character().state.mode.combat = true),
        ("a second menu", |g| {
            let world = g.app.world_mut();
            world.resource_scope(|world, screens: Mut<UiRegistryRes>| world.resource_mut::<ScreenStackRes>().0.push(&screens.0, "dialogue").map(|_| ())).unwrap();
        }),
    ];
    let mut game = Game::new(true, 1.0);
    for (way, close) in ways {
        game.key(KeyCode::KeyJ);
        game.assert_held(way);
        close(&mut game);
        game.frames(4);
        game.assert_nothing_left(way);
        assert_eq!(game.is_open("dialogue"), way == "a second menu", "{way}");
        game.app.world_mut().resource_mut::<ScreenStackRes>().0.close("dialogue");
        let mut c = game.character();
        (c.state.mov, c.state.mode.combat, c.state.body.swimming) = (RuleKey::of("loco"), false, false);
        game.frames(4);
    }
}

#[test]
fn off_busy_or_carrying_opens_the_flat_one_which_pauses() {
    let mut game = Game::new(false, 1.0);
    let flat = |game: &mut Game, why: &str| {
        game.frames(4);
        game.key(KeyCode::KeyJ);
        assert!(game.is_open(JOURNAL) && !game.is_open(JOURNAL_PAGE), "{why}");
        assert_eq!((game.journals(), game.sheets()), (vec![(JournalLayout::Screen, None)], 0), "{why}");
        assert!(game.pauses(), "{why}");
        game.key(KeyCode::KeyJ);
        game.assert_nothing_left(why);
    };
    flat(&mut game, "off");
    game.switch(true);
    game.character().state.mode.combat = true;
    flat(&mut game, "a weapon is drawn");
    game.character().state.mode.combat = false;
    let prop = game.app.world_mut().spawn_empty().id();
    let body = game.body;
    game.app.world_mut().entity_mut(body).insert(HeldProp { prop, class: None, gates: sf_interaction_bevy::sf_interaction::object_use::CarryGates::default() });
    flat(&mut game, "carrying");
    game.app.world_mut().entity_mut(body).remove::<HeldProp>();
    game.app.world_mut().resource_mut::<PlayerMode>().on = false;
    flat(&mut game, "the free camera");
    game.app.world_mut().resource_mut::<PlayerMode>().on = true;
    game.key(KeyCode::KeyJ);
    game.assert_held("the hands are free again");
}

#[test]
fn the_page_does_not_pause() {
    let mut game = Game::new(true, 1.0);
    game.key(KeyCode::KeyJ);
    game.assert_held("J");
    assert!(!game.pauses());
}

/// The mouse on the window, through the player's camera and the page's pointer, to the quest the game follows.
#[test]
fn a_quest_is_followed_through_the_pages_pointer() {
    for ui_scale in [1.0, 1.5] {
        let mut game = Game::new(true, ui_scale);
        assert_eq!(game.tracked(), Some(QUESTS[1]), "the newest, by itself");
        game.key(KeyCode::KeyJ);
        // The camera leans in.
        game.frames(60);
        let mut buttons = game.app.world_mut().query::<(Entity, &JournalButton)>();
        let quests = buttons.iter(game.app.world()).find(|(_, b)| b.0 == JournalIntent::Panel(JournalPanel::Quests)).expect("the quests' ribbon").0;
        game.click(quests);
        let row = game.parts().row(&RecordId::new(QUESTS[0])).expect("the quest's row");
        game.click(row);
        let track = game.parts().track_button();
        game.click(track);
        assert_eq!(game.tracked(), Some(QUESTS[0]), "at {ui_scale}");
        game.click(track);
        assert_eq!(game.tracked(), None, "at {ui_scale}");
        game.assert_held("read on");
    }
}

/// The pause menu closes itself and asks; its entry only opens.
#[test]
fn the_pause_menus_ask_opens_the_page() {
    let mut game = Game::new(true, 1.0);
    for _ in 0..2 {
        game.app.world_mut().write_message(JournalOpen);
        game.frames(4);
        game.assert_held("asked for");
    }
    game.tap(GamepadButton::East);
    game.assert_nothing_left("Back on a pad");
}

/// An open journal takes up another language and the calendar once it is there, in the window as on the page.
#[test]
fn new_words_and_the_calendar_reach_an_open_journal() {
    for in_hand in [false, true] {
        let mut game = Game::new(in_hand, 1.0);
        game.key(KeyCode::KeyJ);
        let read = |game: &mut Game| {
            game.frames(4);
            game.parts().bodies().map(|b| game.words(b)).concat()
        };
        assert!(read(&mut game).contains("Day 1"), "{in_hand}: {}", read(&mut game));
        let mut db = RecordDb::new();
        sf_calendar::register_kinds(&mut db).unwrap();
        let source = db.add_source("shipped", &[]);
        apply_record_file(&mut db, source, &mw_base::GAME.text("records/calendar.ron"), RecordFormat::Ron).unwrap();
        game.app.insert_resource(CalendarView::new(&sf_calendar::main_calendar(&db)).unwrap());
        let month = |game: &Game| game.app.world().resource::<Rpg>().words.months[7].clone();
        let dated = read(&mut game);
        assert!(dated.contains(&month(&game)) && dated.contains("(Day 1)"), "{in_hand}: {dated}");
        let locale: LanguageIdentifier = "en".parse().unwrap();
        let text = mw_base::GAME.text("l10n/en/bevyrrowind.ftl").replace("(Day {", "(Sunrise {");
        let source = L10nSource { mod_id: "other".into(), locale: locale.clone(), path: "other.ftl".into(), text };
        game.app.insert_resource(UiLocalizer(Localizer::build(&[locale], &[source], false).0));
        let renamed = read(&mut game);
        assert!(renamed.contains("(Sunrise 1)") && !renamed.contains("(Day 1)"), "{in_hand}: {renamed}");
    }
}
