//! A made-up slate with a made-up screen, held by a body that runs its use as a game would, before the real camera and the
//! real mouse of the UI.

use std::sync::Arc;
use std::time::Duration;

use bevy::camera::visibility::VisibilityPlugin;
use bevy::camera::CameraProjectionPlugin;
use bevy::ecs::system::RunSystemOnce;
use bevy::input::ButtonState;
use bevy::input::mouse::MouseButtonInput;
use bevy::picking::PickingPlugin;
use bevy::picking::input::PointerInputPlugin;
use bevy::picking::prelude::InteractionPlugin as PickingInteractionPlugin;
use bevy::prelude::*;
use bevy::render::camera::camera_system;
use bevy::render::texture::ManualTextureViews;
use bevy::time::TimeUpdateStrategy;
use bevy_ui_widgets::{Activate, Button as PageButton, ButtonPlugin};
use bevy::window::WindowEvent;
use sf_action::{ActionState, BASE_RULES, CharacterId, CharacterParams, RuleKey, RuleSet, SlotInfo, SlotTable};
use sf_action_bevy::{ActionBody, SfActionPlugin};
use sf_camera_bevy::SfCameraPlugin;
use sf_controller::{CollisionMesh, Locomotion, MoverParams, StaticShape, StaticWorld, SurfaceId};
use sf_coords::{WorldPos, WorldTransform};
use sf_interaction_bevy::sf_interaction::data::{Vocabulary, register_kinds};
use sf_interaction_bevy::{HolderBody, HolderBones, InteractionPlugin, ObjectUser, UseClock, rebuild_object_use_data};
use sf_records::{RecordDb, RecordFormat, apply_record_file};
use sf_tunables_bevy::TunablesPlugin;
use sf_ui_bevy::UiRegistryRes;
use sf_ui_bevy::page::UiPagePlugin;

use super::*;

const RECORDS: &str = r#"[
    define(kind: "sf.anim.hand_frame", id: "thing", value: (left_bone: "l", right_bone: "r", points: { "eyes": (bone: "head") })),
    define(kind: "sf.interact.prop_class", id: "slate", value: ()),
    define(kind: "sf.interact.use", id: "slate.read", value: (
        hands: both, grips: { "left": (at: (0.3, 0.0, 0.0)), "right": (at: (-0.3, 0.0, 0.0)) },
        prop_motion: before_body(point: "eyes", at: (t: (0.0, -0.3, 0.4), r: (-50.0, 0.0, 0.0))), held: true, length_s: 5.0, clips: "use.read.slate",
    )),
    define(kind: "sf.interact.page", id: "slate", value: (use: "slate.read", size: (0.6, 0.4), logical: (900.0, 600.0), thickness: 0.004, fill: 0.8)),
]"#;
const SCREEN: &str = "slate-screen";
const SCREENS: &str = r#"
[[define]]
kind = "ui.screen"
id = "slate-screen"
value = { layer = "Menu", implementation = { Template = "slate" } }

[[define]]
kind = "ui.screen"
id = "ledger"
value = { layer = "Menu", implementation = { Template = "ledger" } }

[[define]]
kind = "ui.screen"
id = "question"
value = { layer = "Modal", implementation = { Template = "question" } }
"#;

#[derive(Resource)]
struct Ground(StaticWorld);

impl sf_controller::GroundProbe for Ground {
    fn probe(&self, queries: &[sf_controller::ProbeQuery], out: &mut [Option<sf_controller::GroundHit>]) {
        self.0.probe(queries, out);
    }
}

#[derive(Resource, Default)]
struct Pressed(usize);

/// What happens to the body, once, before the page is watched.
#[derive(Resource, Default)]
struct Happens(Option<fn(&mut ActionCharacter)>);

struct Run {
    app: App,
    holder: Entity,
    camera: Entity,
}

fn app() -> Run {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, TransformPlugin, AssetPlugin::default(), ImagePlugin::default(), bevy::image::TextureAtlasPlugin))
        .add_plugins((WindowPlugin { primary_window: None, ..default() }, CameraProjectionPlugin, bevy::text::TextPlugin, bevy::ui::UiPlugin, bevy::input::InputPlugin))
        .add_plugins((PickingPlugin, PointerInputPlugin, PickingInteractionPlugin, ButtonPlugin, TunablesPlugin, UiPagePlugin))
        .init_asset::<Mesh>()
        .init_asset::<StandardMaterial>()
        .init_asset::<bevy::mesh::skinning::SkinnedMeshInverseBindposes>()
        .add_plugins((VisibilityPlugin, SfActionPlugin::<Ground>::default(), SfCameraPlugin::<Ground>::default(), InteractionPlugin, HeldPagePlugin))
        .init_resource::<ManualTextureViews>()
        .init_resource::<Pressed>()
        .init_resource::<Happens>()
        .init_resource::<ScreenStackRes>()
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(20)))
        .insert_resource(ground())
        .insert_resource(rules())
        .insert_resource(registry())
        .add_systems(PostUpdate, camera_system.in_set(bevy::camera::CameraUpdateSystems))
        .add_systems(Update, bones.before(ObjectUseSystems::Step))
        .add_systems(Update, happens.after(ObjectUseSystems::Step).before(HeldPageSystems::Watch))
        .add_systems(PostUpdate, attach.before(HeldPageSystems::Place))
        .add_observer(ready)
        .add_observer(|_: On<Activate>, mut pressed: ResMut<Pressed>| pressed.0 += 1);
    let mut db = RecordDb::new();
    register_kinds(&mut db).unwrap();
    let src = db.add_source("made-up", &[]);
    apply_record_file(&mut db, src, RECORDS, RecordFormat::Ron).unwrap();
    assert!(rebuild_object_use_data(app.world_mut(), &db, &Vocabulary::default()));
    assert!(app.world().resource::<ObjectUseData>().issues().is_empty(), "{:?}", app.world().resource::<ObjectUseData>().issues());

    app.world_mut().spawn((Window { resolution: (1600, 900).into(), ..default() }, PrimaryWindow));
    let character = ActionCharacter::new(CharacterId(1), ActionState::new(RuleKey::of("loco")), CharacterParams::default());
    let body = ActionBody::new(Locomotion::new(WorldPos::ORIGIN, 0.0), MoverParams::default(), WorldPos::ORIGIN);
    let holder = app.world_mut().spawn((character, body, Transform::default())).id();
    let camera = app.world_mut().spawn((PlayerCamera::new(holder), Camera3d::default(), Transform::default())).id();
    app.finish();
    let mut run = Run { app, holder, camera };
    run.frames(20);
    run
}

fn ground() -> Ground {
    let (far, mut world) = (20.0, StaticWorld::new(WorldPos::ORIGIN));
    let positions = [[-far, 0.0, -far], [-far, 0.0, far], [far, 0.0, far], [far, 0.0, -far]].to_vec();
    let mesh = CollisionMesh { positions, triangles: vec![[0, 1, 2], [0, 2, 3]], surfaces: vec![SurfaceId::DEFAULT; 2] };
    world.insert(&Arc::new(StaticShape::new(&mesh).unwrap()), WorldTransform { pos: WorldPos::ORIGIN, rotation: Quat::IDENTITY, scale: Vec3::ONE });
    world.rebuild();
    Ground(world)
}

fn rules() -> ActionRules {
    let slots = ["loco.move", "air.fall"].iter().fold(SlotTable::new(), |t, s| t.with(s, SlotInfo::looping()));
    // The framework has no forced move of its own: one more, made of its fall.
    let base = BASE_RULES.to_string();
    let (from, to) = (base.find("(\n        id: \"air.fall\"").unwrap(), base.find("slots: [\"air.fall\"]").unwrap());
    let to = to + base[to..].find("\n    ),").unwrap() + "\n    ),".len();
    let forced = base[from..to].replace("id: \"air.fall\"", "id: \"stagger\"").replace("kind: Air", "kind: Forced");
    let text = format!("{}{forced}\n    {}", &base[..from], &base[from..]);
    ActionRules { rules: RuleSet::from_ron(&text).unwrap(), slots: Box::new(slots) }
}

fn registry() -> UiRegistryRes {
    let mut db = RecordDb::new();
    sf_ui::register_kinds(&mut db).unwrap();
    let src = db.add_source("made-up", &[]);
    apply_record_file(&mut db, src, SCREENS, RecordFormat::Toml).unwrap();
    UiRegistryRes(sf_ui::UiRegistry::build(&db).0)
}

/// The game's side: what a use needs, its bones (a head at 1.6 m that looks along +Z), and where it has the thing.
fn ready(taken: On<PageTaken>, mut commands: Commands) {
    #[allow(clippy::default_trait_access, reason = "the tags' SmallVec is not a dependency here")]
    let user = ObjectUser { skeleton: "thing".into(), right_handed: true, tags: Default::default() };
    commands.entity(taken.holder).insert((user, HolderBones::default(), UseClock::default(), HeldAttach(None)));
}

fn bones(mut holders: Query<&mut HolderBones, With<ActiveUse>>) {
    let at = |x: f32, y: f32| Frame { translation: Vec3::new(x, y, 0.0), rotation: Quat::IDENTITY };
    for mut bones in &mut holders {
        bones.0 = [("l", at(0.3, 1.0)), ("r", at(-0.3, 1.0)), ("head", at(0.0, 1.6))].map(|(n, f)| (n.to_owned(), f)).into();
        bones.1 = Some(HolderBody { rotation: Quat::IDENTITY, scale: Vec3::ONE });
    }
}

fn attach(mut holders: Query<(Option<&ActiveUse>, &mut HeldAttach)>, props: Query<&UseProp>) {
    for (using, mut attach) in &mut holders {
        let at = using.and_then(|u| props.get(u.prop).ok()).map(|p| p.world);
        attach.0 = at.map(|f| WorldTransform { pos: WorldPos::ORIGIN.offset(f.translation), rotation: f.rotation, scale: Vec3::ONE });
    }
}

fn happens(mut what: ResMut<Happens>, mut bodies: Query<&mut ActionCharacter>) {
    if let Some(what) = what.0.take() {
        bodies.iter_mut().for_each(|mut c| what(&mut c));
    }
}

impl Run {
    fn frames(&mut self, n: usize) {
        (0..n).for_each(|_| self.app.update());
    }

    /// Takes the slate, with a screen that is one button in the page's top left quarter.
    fn take(&mut self) -> Option<PageSurface> {
        let (holder, camera) = (self.holder, self.camera);
        let world = self.app.world_mut();
        let surface = world.run_system_once(move |mut pages: HeldPages| pages.take(holder, camera, &RecordId::new("slate"), SCREEN)).unwrap()?;
        world.resource_scope(|world, registry: Mut<UiRegistryRes>| world.resource_mut::<ScreenStackRes>().0.push(&registry.0, SCREEN).map(|_| ())).unwrap();
        let node = Node { position_type: PositionType::Absolute, width: px(450), height: px(300), ..default() };
        let root = world.spawn((Node { width: percent(100), height: percent(100), ..default() }, UiTargetCamera(surface.camera), Slate)).id();
        world.spawn((node, PageButton, bevy::picking::hover::Hovered::default(), BackgroundColor(Color::WHITE), ChildOf(root)));
        Some(surface)
    }

    fn sheet(&mut self) -> Option<Entity> {
        self.app.world_mut().query_filtered::<Entity, With<PageInHands>>().iter(self.app.world()).next()
    }

    fn happens(&mut self, what: fn(&mut ActionCharacter)) {
        self.app.world_mut().resource_mut::<Happens>().0 = Some(what);
    }

    fn is_open(&self) -> bool {
        self.app.world().resource::<ScreenStackRes>().0.is_open(SCREEN)
    }

    /// Nothing of the page is left: sheet, page camera, use, frame, screen, and the mouse is Bevy's.
    fn assert_gone(&mut self, surface: &PageSurface, why: &str) {
        self.frames(3);
        assert!(self.sheet().is_none() && !self.is_open(), "{why}: sheet or screen left");
        let world = self.app.world_mut();
        assert!(world.get_entity(surface.camera).is_err(), "{why}: the page's camera is left");
        assert!(world.get::<ActiveUse>(self.holder).is_none(), "{why}: the use goes on");
        assert!(world.get::<CameraFrame>(self.camera).is_none(), "{why}: the camera still looks");
        assert_eq!(world.resource::<PagePointer>().aim, PageAim::Off, "{why}");
        assert!(world.resource::<bevy::picking::input::PointerInputSettings>().is_mouse_enabled, "{why}: the mouse is not back");
        assert_eq!(world.query::<&UseProp>().iter(world).count(), 0, "{why}");
        let slates: Vec<Entity> = world.query_filtered::<Entity, With<Slate>>().iter(world).collect();
        for slate in slates {
            world.despawn(slate);
        }
    }

    /// A button of the mouse as the window reports it, to all that read it.
    fn mouse(&mut self, state: ButtonState) {
        let window = self.app.world_mut().query_filtered::<Entity, With<PrimaryWindow>>().single(self.app.world()).unwrap();
        let input = MouseButtonInput { button: MouseButton::Left, state, window };
        self.app.world_mut().write_message(input);
        self.app.world_mut().write_message(WindowEvent::MouseButtonInput(input));
    }

    fn cursor(&mut self, at: Vec2) {
        let mut window = self.app.world_mut().query_filtered::<&mut Window, With<PrimaryWindow>>();
        window.single_mut(self.app.world_mut()).unwrap().set_cursor_position(Some(at));
    }

    fn click(&mut self, at: Vec2) {
        let window = self.app.world_mut().query_filtered::<Entity, With<PrimaryWindow>>().single(self.app.world()).unwrap();
        self.app.world_mut().get_mut::<Window>(window).unwrap().set_cursor_position(Some(at));
        self.frames(2);
        for state in [ButtonState::Pressed, ButtonState::Released] {
            self.app.world_mut().write_message(WindowEvent::MouseButtonInput(MouseButtonInput { button: MouseButton::Left, state, window }));
            self.frames(1);
        }
        self.frames(1);
    }
}

/// The root of the made-up screen.
#[derive(Component)]
struct Slate;

#[test]
fn a_page_is_held_read_and_pressed_with_the_mouse() {
    let mut run = app();
    let surface = run.take().expect("a page");
    run.frames(60);
    let sheet = run.sheet().unwrap();
    let world = run.app.world();
    assert!(world.get::<ActiveUse>(run.holder).is_some_and(|u| u.prop == sheet && u.use_id.as_str() == "slate.read"));
    let at = world.get::<Transform>(sheet).unwrap();
    assert!(at.translation.distance(Vec3::new(0.0, 1.3, 0.4)) < 0.01, "before the body: {}", at.translation);
    assert_eq!(world.get::<Visibility>(sheet), Some(&Visibility::Inherited));

    // The camera reads it upright and straight on.
    let pose = world.get::<PlayerCamera>(run.camera).unwrap().pose().unwrap();
    assert!((pose.framed - 1.0).abs() < 1e-6);
    let page = world.get::<Page>(sheet).unwrap().in_world(world.get::<GlobalTransform>(sheet).unwrap());
    assert!(pose.rotation.angle_between(page.rotation) < 1e-3 && (page.rotation * Vec3::Y).y > 0.5, "the page's top is up");
    // Four fifths of 900 rows, as wide as the slate's shape.
    let shown = world.get::<PageSurface>(sheet).unwrap();
    assert_eq!((shown.px, &shown.camera), (UVec2::new(1080, 720), &surface.camera));

    // The page is 1080 by 720 in the middle of the window: the button is its top left quarter.
    for (at, presses) in [(Vec2::new(300.0, 130.0), 1), (Vec2::new(760.0, 420.0), 2), (Vec2::new(1000.0, 200.0), 2), (Vec2::new(300.0, 700.0), 2)] {
        run.click(at);
        assert_eq!(run.app.world().resource::<Pressed>().0, presses, "at {at}");
    }
}

#[test]
fn the_image_follows_the_window_up_to_its_limit_and_the_sheet_shows_it() {
    let mut run = app();
    run.take().unwrap();
    run.frames(3);
    let sheet = run.sheet().unwrap();
    let rows = |run: &mut Run| {
        run.frames(3);
        let world = run.app.world();
        let (surface, front) = (world.get::<PageSurface>(sheet).unwrap(), world.get::<PageInHands>(sheet).unwrap().front);
        let material = world.resource::<Assets<StandardMaterial>>().get(&world.get::<MeshMaterial3d<StandardMaterial>>(front).unwrap().0).unwrap();
        assert_eq!((&material.base_color_texture, &material.emissive_texture), (&Some(surface.image.clone()), &Some(surface.image.clone())));
        surface.px.y
    };
    assert_eq!(rows(&mut run), 720);
    let mut windows = run.app.world_mut().query::<(Entity, &mut Window)>();
    let (window, mut w) = windows.single_mut(run.app.world_mut()).unwrap();
    w.resolution.set(2000.0, 1000.0);
    run.app.world_mut().write_message(bevy::window::WindowResized { window, width: 2000.0, height: 1000.0 });
    assert_eq!(rows(&mut run), 800);
    run.app.world_mut().resource_mut::<HeldPageSettings>().image_px_max = 500;
    assert_eq!(rows(&mut run), 500);
}

#[test]
fn each_way_to_put_it_away_leaves_nothing_and_it_can_be_taken_again() {
    type Way = (&'static str, fn(&mut Run));
    let ways: [Way; 10] = [
        ("the screen closed", |r| assert!(r.app.world_mut().resource_mut::<ScreenStackRes>().0.close(SCREEN))),
        ("Back", |r| assert!(r.app.world_mut().resource_mut::<ScreenStackRes>().0.pop(Layer::Menu).is_some())),
        ("a hit the game tells of", |r| {
            let holder = r.holder;
            r.app.world_mut().write_message(HolderStruck { holder });
        }),
        ("a stagger", |r| r.happens(|c| c.state.mov = RuleKey::of("stagger"))),
        ("a fall", |r| r.happens(|c| c.state.mov = RuleKey::of("air.fall"))),
        ("water", |r| r.happens(|c| c.state.body.swimming = true)),
        ("a weapon", |r| r.happens(|c| c.state.mode.combat = true)),
        ("the use stopped", |r| {
            let holder = r.holder;
            r.app.world_mut().write_message(StopUse { holder });
        }),
        ("the sheet despawned", |r| {
            let sheet = r.sheet().unwrap();
            r.app.world_mut().despawn(sheet);
        }),
        ("the holder in another world", |r| {
            let root = r.app.world_mut().spawn(Transform::default()).id();
            r.app.world_mut().entity_mut(r.holder).insert(ChildOf(root));
        }),
    ];
    let mut run = app();
    for (why, way) in ways {
        let surface = run.take().unwrap_or_else(|| panic!("before {why}: a page"));
        assert!(run.take().is_none(), "one at a time");
        run.frames(10);
        assert!(run.sheet().is_some() && run.is_open(), "before {why}: held");
        way(&mut run);
        run.assert_gone(&surface, why);
        let mut c = run.app.world_mut().get_mut::<ActionCharacter>(run.holder).unwrap();
        (c.state.mov, c.state.mode.combat, c.state.body.swimming) = (RuleKey::of("loco"), false, false);
        run.frames(5);
    }
    // The holder itself goes.
    let surface = run.take().unwrap();
    run.frames(5);
    let holder = run.holder;
    run.app.world_mut().despawn(holder);
    run.frames(1);
    run.holder = run.camera;
    run.assert_gone(&surface, "the holder despawned");
}

/// Another screen of the page's own layer puts it away and stays; one of a layer above, a question, does not.
#[test]
fn another_menu_over_the_page_puts_it_away() {
    let mut run = app();
    let surface = run.take().unwrap();
    run.frames(10);
    let open = |run: &mut Run, id: &str| {
        let registry = run.app.world().resource::<UiRegistryRes>().0.clone();
        run.app.world_mut().resource_mut::<ScreenStackRes>().0.push(&registry, id).unwrap();
        run.frames(3);
    };
    open(&mut run, "question");
    assert!(run.sheet().is_some() && run.is_open(), "a question is asked over the page");
    open(&mut run, "ledger");
    run.assert_gone(&surface, "another menu");
    let stack = &run.app.world().resource::<ScreenStackRes>().0;
    assert!(stack.is_open("ledger") && stack.is_open("question"), "only the page's own screen closes");
}

#[test]
fn a_hit_leaves_the_page_when_the_tunable_says_so_and_full_hands_take_none() {
    let mut run = app();
    run.app.world_mut().resource_mut::<HeldPageSettings>().close_on_damage = false;
    run.take().unwrap();
    run.frames(5);
    let holder = run.holder;
    run.app.world_mut().write_message(HolderStruck { holder });
    run.frames(3);
    assert!(run.sheet().is_some());

    let mut run = app();
    run.app.world_mut().get_mut::<ActionCharacter>(run.holder).unwrap().state.mode.combat = true;
    assert!(run.take().is_none(), "a weapon is drawn");
}

#[test]
fn a_use_that_never_begins_is_put_away() {
    let mut run = app();
    let surface = run.take().unwrap();
    // Nobody samples the holder's bones, and no use can run without its host.
    run.app.world_mut().entity_mut(run.holder).remove::<ObjectUser>();
    run.frames(2);
    assert!(run.is_open());
    run.frames(60);
    run.assert_gone(&surface, "never begun");
}

#[test]
fn the_settings_follow_their_tunables() {
    let mut run = app();
    let mut tunables = run.app.world_mut().resource_mut::<sf_tunables_bevy::Tunables>();
    let id = tunables.id("ui.held_page.min_page_luminance").unwrap();
    tunables.set_noted(id, sf_tunables_bevy::Value::Float(0.5), sf_tunables_bevy::SetBy::Console, None).unwrap();
    run.frames(2);
    assert!((run.app.world().resource::<HeldPageSettings>().min_page_luminance - 0.5).abs() < 1e-6);
}

/// A thing carried runs no use (the player's): the hands are full all the same, and it is left alone.
#[test]
fn hands_that_carry_something_take_no_page() {
    let mut run = app();
    let cup = run.app.world_mut().spawn_empty().id();
    run.app.world_mut().entity_mut(run.holder).insert((HeldProp { prop: cup, class: None, gates: default() }, HeldAttach(None)));
    assert!(run.take().is_none());
    run.frames(5);
    assert_eq!(run.app.world().get::<HeldAttach>(run.holder), Some(&HeldAttach(None)), "the cup stays where its carrier has it");
    run.app.world_mut().entity_mut(run.holder).remove::<HeldProp>();
    assert!(run.take().is_some(), "put down");
}

/// What is before the page on the window has the mouse: a box that asks something, and a tool's panel where it is.
#[test]
fn the_mouse_is_the_windows_where_something_is_before_the_page() {
    let mut run = app();
    run.take().unwrap();
    run.frames(60);
    let at = Vec2::new(300.0, 130.0);
    let is_on_page = |run: &Run| run.app.world().resource::<PagePointer>().at().is_some();
    let ask = |run: &mut Run, open: bool| {
        run.app.world_mut().resource_scope(|world, registry: Mut<UiRegistryRes>| {
            let stack = &mut world.resource_mut::<ScreenStackRes>().0;
            if open { stack.push(&registry.0, "question").map(|_| ()).unwrap() } else { assert!(stack.close("question")) }
        });
    };
    ask(&mut run, true);
    run.click(at);
    assert!(!is_on_page(&run) && run.sheet().is_some(), "the page stays in the hands under the box");
    assert_eq!(run.app.world().resource::<Pressed>().0, 0);
    ask(&mut run, false);
    run.click(at);
    assert!(is_on_page(&run));
    assert_eq!(run.app.world().resource::<Pressed>().0, 1);

    let node = Node { position_type: PositionType::Absolute, width: px(400), height: px(200), ..default() };
    let panel = run.app.world_mut().spawn((node, CoversPages)).id();
    run.frames(2);
    run.click(at);
    assert_eq!((is_on_page(&run), run.app.world().resource::<Pressed>().0), (false, 1), "on the panel");
    run.click(Vec2::new(450.0, 300.0));
    assert_eq!((is_on_page(&run), run.app.world().resource::<Pressed>().0), (true, 2), "beside it");
    run.app.world_mut().despawn(panel);
    run.click(at);
    assert_eq!(run.app.world().resource::<Pressed>().0, 3);
}

/// A slider pulled past the edge of its panel keeps the mouse, and so does what is dragged on the page.
#[test]
fn a_drag_stays_on_the_side_it_began() {
    let mut run = app();
    run.take().unwrap();
    run.frames(60);
    let node = Node { position_type: PositionType::Absolute, width: px(400), height: px(200), ..default() };
    run.app.world_mut().spawn((node, CoversPages));
    let (panel, page) = (Vec2::new(300.0, 130.0), Vec2::new(450.0, 300.0));
    for (from, to, on_page) in [(panel, page, false), (page, panel, true)] {
        run.cursor(from);
        run.frames(3);
        run.mouse(ButtonState::Pressed);
        run.frames(2);
        run.cursor(to);
        run.frames(3);
        assert_eq!(run.app.world().resource::<PagePointer>().at().is_some(), on_page, "while the button is down");
        run.mouse(ButtonState::Released);
        run.frames(3);
        assert_eq!(run.app.world().resource::<PagePointer>().at().is_some(), !on_page, "let go");
    }
}

/// Something else is in the hands: no page, and that use goes on.
#[test]
fn hands_that_use_another_thing_take_no_page() {
    let mut run = app();
    let other = run.app.world_mut().spawn_empty().id();
    let use_id = RecordId::new("slate.read");
    run.app.world_mut().trigger(PageTaken { holder: run.holder, sheet: other, use_id: use_id.clone() });
    let prop_world = Frame { translation: Vec3::ZERO, rotation: Quat::IDENTITY };
    let bounds = Bounds { min: Vec3::splat(-0.1), max: Vec3::splat(0.1) };
    run.app.world_mut().write_message(StartUse { holder: run.holder, prop: other, use_id, prop_world, bounds, place: None, travel: None });
    run.frames(5);
    assert!(run.take().is_none());
    run.frames(5);
    assert!(run.app.world().get::<ActiveUse>(run.holder).is_some_and(|u| u.prop == other));
    assert!(run.sheet().is_none());
}
