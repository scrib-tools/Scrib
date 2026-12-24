use bevy::MinimalPlugins;
use bevy_asset::Assets;
use bevy_camera::primitives::Aabb;
use bevy_camera::visibility::{InheritedVisibility, ViewVisibility, Visibility};
use bevy_input::InputPlugin;
use bevy_math::{Dir3, Vec3};
use bevy_mesh::{Mesh, Mesh3d};
use bevy_shape::{Cuboid, Ray3d};
use bevy_transform::TransformPlugin;
use bevy_transform::components::Transform;
use bevy_ui::{ComputedNode, Display, Node, UiGlobalTransform};
use sf_console::VarSpec;

use super::*;
use crate::{ConsoleAppExt, ConsolePlugin, PickHit};

fn app() -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        InputPlugin,
        TransformPlugin,
        ConsolePlugin,
        ConsoleOverlayPlugin,
    ));
    app.add_console_var(VarSpec::bool("test.flag", true));
    app.update();
    app
}

fn console(app: &App) -> &DevConsole {
    app.world().resource::<DevConsole>()
}

fn log_lines(app: &App) -> Vec<String> {
    console(app).log().lines().map(|l| l.text.clone()).collect()
}

fn last_line(app: &App) -> String {
    log_lines(app).pop().unwrap_or_default()
}

/// One key press (and release) as the window would send it.
fn press(app: &mut App, key_code: KeyCode, logical_key: Key) {
    let text = match &logical_key {
        Key::Character(c) => Some(c.clone()),
        _ => None,
    };
    for state in [ButtonState::Pressed, ButtonState::Released] {
        app.world_mut().write_message(KeyboardInput {
            key_code,
            logical_key: logical_key.clone(),
            state,
            text: text.clone().filter(|_| state == ButtonState::Pressed),
            repeat: false,
            window: Entity::PLACEHOLDER,
        });
    }
}

fn type_text(app: &mut App, text: &str) {
    for c in text.chars() {
        // The physical key doesn't matter for text; one that isn't a toggle key.
        press(app, KeyCode::KeyA, Key::Character(c.to_string().into()));
    }
}

fn prompt(app: &App) -> String {
    app.world()
        .resource::<ConsoleOverlay>()
        .prompt
        .text()
        .to_owned()
}

fn is_open(app: &App) -> bool {
    app.world().resource::<ConsoleOpen>().0
}

#[test]
fn front_end_types_completes_submits_and_browses_history() {
    let mut app = app();
    type_text(&mut app, "x");
    app.update();
    assert!(!is_open(&app));
    assert_eq!(prompt(&app), "", "closed: typing goes to the game");

    // The toggle key opens and isn't typed.
    press(&mut app, KeyCode::Backquote, Key::Character("`".into()));
    type_text(&mut app, "tog");
    press(&mut app, KeyCode::Tab, Key::Tab);
    type_text(&mut app, "test.f");
    press(&mut app, KeyCode::Tab, Key::Tab);
    app.update();
    assert!(is_open(&app));
    assert_eq!(prompt(&app), "toggle test.flag ");

    // While open, game systems reading ButtonInput see nothing.
    app.world_mut().write_message(KeyboardInput {
        key_code: KeyCode::KeyW,
        logical_key: Key::Character("w".into()),
        state: ButtonState::Pressed,
        text: None,
        repeat: false,
        window: Entity::PLACEHOLDER,
    });
    app.update();
    assert!(
        !app.world()
            .resource::<ButtonInput<KeyCode>>()
            .pressed(KeyCode::KeyW)
    );

    // Enter submits: the line runs this frame.
    press(&mut app, KeyCode::Enter, Key::Enter);
    app.update();
    let tunables = app.world().resource::<Tunables>();
    let id = tunables.id("test.flag").unwrap();
    assert!(!tunables.flag(id));
    assert_eq!(prompt(&app), "");
    assert_eq!(last_line(&app), "test.flag = off (default on) [on|off]");
    assert_eq!(
        console(&app).history().entries().collect::<Vec<_>>(),
        ["toggle test.flag"]
    );

    // The input line and scrollback show it.
    let mut input = app.world_mut().query_filtered::<&Text, With<InputLine>>();
    assert_eq!(input.single(app.world()).unwrap().0, "> |");
    let mut spans = app.world_mut().query::<&TextSpan>();
    let shown: String = spans.iter(app.world()).map(|s| s.0.as_str()).collect();
    assert!(
        shown.contains("> toggle test.flag\ntest.flag = off"),
        "{shown}"
    );

    // Ctrl+L clears the scrollback.
    press(&mut app, KeyCode::ControlLeft, Key::Control);
    app.world_mut().write_message(KeyboardInput {
        key_code: KeyCode::ControlLeft,
        logical_key: Key::Control,
        state: ButtonState::Pressed,
        text: None,
        repeat: false,
        window: Entity::PLACEHOLDER,
    });
    press(&mut app, KeyCode::KeyL, Key::Character("l".into()));
    app.update();
    let shown: String = spans.iter(app.world()).map(|s| s.0.as_str()).collect();
    assert_eq!(shown, "", "nothing left on screen");
    assert_eq!(prompt(&app), "", "Ctrl+L isn't typed");
    press(&mut app, KeyCode::ControlLeft, Key::Control);

    // Up recalls it; the popup lists completions; Escape closes the popup, clears, closes.
    press(&mut app, KeyCode::ArrowUp, Key::ArrowUp);
    app.update();
    assert_eq!(prompt(&app), "toggle test.flag");
    press(&mut app, KeyCode::Escape, Key::Escape);
    type_text(&mut app, "re");
    app.update();
    let mut popup = app
        .world_mut()
        .query_filtered::<(&Node, &Text), With<Popup>>();
    let (node, text) = popup.single(app.world()).unwrap();
    assert_eq!(node.display, Display::Flex);
    assert_eq!(text.0, "  reset");
    press(&mut app, KeyCode::Escape, Key::Escape);
    app.update();
    let (node, _) = popup.single(app.world()).unwrap();
    assert_eq!((node.display, prompt(&app).as_str()), (Display::None, "re"));
    press(&mut app, KeyCode::Escape, Key::Escape);
    press(&mut app, KeyCode::Escape, Key::Escape);
    app.update();
    assert!(!is_open(&app));

    // Closed: input reaches the game again.
    app.world_mut().write_message(KeyboardInput {
        key_code: KeyCode::KeyW,
        logical_key: Key::Character("w".into()),
        state: ButtonState::Pressed,
        text: None,
        repeat: false,
        window: Entity::PLACEHOLDER,
    });
    app.update();
    assert!(
        app.world()
            .resource::<ButtonInput<KeyCode>>()
            .pressed(KeyCode::KeyW)
    );
}

#[test]
fn down_highlights_a_candidate_and_enter_accepts_it() {
    let mut app = app();
    app.add_console_var(VarSpec::bool("test.other", false));
    press(&mut app, KeyCode::Backquote, Key::Character("`".into()));
    type_text(&mut app, "test.");
    press(&mut app, KeyCode::ArrowDown, Key::ArrowDown);
    press(&mut app, KeyCode::ArrowDown, Key::ArrowDown);
    app.update();
    let mut popup = app
        .world_mut()
        .query_filtered::<(&Node, &Text), With<Popup>>();
    let (node, text) = popup.single(app.world()).unwrap();
    assert_eq!(node.display, Display::Flex);
    assert_eq!(text.0, "  test.flag\n> test.other");
    assert_eq!(prompt(&app), "test.", "Down doesn't browse history while the popup is up");
    // Enter accepts the highlight and sends nothing; a second Enter sends the line.
    press(&mut app, KeyCode::Enter, Key::Enter);
    app.update();
    assert_eq!(prompt(&app), "test.other ");
    assert_eq!(console(&app).history().entries().count(), 0);
    press(&mut app, KeyCode::Enter, Key::Enter);
    app.update();
    assert_eq!(last_line(&app), "test.other = off [on|off]");
}

#[test]
fn popup_window_keeps_the_highlight_in_view() {
    let names: Vec<String> = (0..5).map(|i| format!("c{i}")).collect();
    let more = "  (+3 more: Down, or Tab extends)";
    assert_eq!(popup_text(&names, None, 2), format!("  c0\n  c1\n{more}"));
    assert_eq!(popup_text(&names, Some(3), 2), format!("  c2\n> c3\n{more}"));
}

/// A reflected game component, to check the inspector's formatting.
#[derive(Component, bevy_reflect::Reflect)]
#[reflect(Component)]
enum Mood {
    Calm,
    Angry { level: u8, targets: Vec<String> },
}

/// A cell with an NPC (pick root) holding a mesh, and a crate elsewhere.
fn scene(app: &mut App) -> (Entity, Entity, Entity) {
    let world = app.world_mut();
    let cell = world
        .spawn((
            Name::new("Cell"),
            Transform::from_xyz(10.0, 0.0, 0.0),
            Visibility::default(),
        ))
        .id();
    let npc = world
        .spawn((
            Name::new("Guard"),
            PickRoot,
            Transform::from_xyz(1.0, 2.0, 3.0),
            Visibility::default(),
            ChildOf(cell),
        ))
        .id();
    let mesh = world
        .spawn((Name::new("Head"), Transform::default(), ChildOf(npc)))
        .id();
    world.spawn((Name::new("crate_01"), Transform::default()));
    (cell, npc, mesh)
}

fn run(app: &mut App, line: &str) {
    app.world_mut().write_message(ConsoleSubmit::typed(line));
    app.update();
}

#[test]
fn commands_act_on_the_selection() {
    let mut app = app();
    app.register_type::<Name>().register_type::<Mood>();
    app.add_inspector_rows(|world, e, rows| {
        if world.get::<PickRoot>(e).is_some() {
            rows.push(("record".into(), "npc_guard".into()));
        }
    });
    let (cell, npc, _) = scene(&mut app);
    app.world_mut().entity_mut(npc).insert(Mood::Angry {
        level: 3,
        targets: vec!["player".into(), "dog".into()],
    });
    let _ = Mood::Calm;

    run(&mut app, "getpos");
    assert_eq!(
        last_line(&app),
        "getpos: nothing selected: click an object, or `prid <name>`"
    );
    run(&mut app, "prid nobody");
    assert_eq!(
        last_line(&app),
        "prid: no entity named \"nobody\"; try `find nobody`"
    );

    run(&mut app, "prid guard; getpos");
    assert_eq!(app.world().resource::<ConsoleSelection>().0, Some(npc));
    assert_eq!(
        last_line(&app),
        format!("Guard ({npc}): 11.000 2.000 3.000")
    );

    // World position in, local position kept under the parent; same-line getpos sees it.
    run(&mut app, "setpos 0 0 -1.5; getpos");
    assert_eq!(
        app.world().get::<Transform>(npc).unwrap().translation,
        Vec3::new(-10.0, 0.0, -1.5)
    );
    assert_eq!(
        last_line(&app),
        format!("Guard ({npc}): 0.000 0.000 -1.500")
    );
    run(&mut app, "setpos 1 2");
    assert!(last_line(&app).starts_with("setpos: missing <z>"));

    run(&mut app, "disable");
    assert_eq!(
        app.world().get::<Visibility>(npc),
        Some(&Visibility::Hidden)
    );
    run(&mut app, "enable");
    assert_eq!(
        app.world().get::<Visibility>(npc),
        Some(&Visibility::Inherited)
    );

    run(&mut app, "clear; find \"D\"");
    assert_eq!(
        log_lines(&app),
        [
            "2 entities match \"d\"".to_owned(),
            format!("  Guard ({npc})"),
            format!("  Head ({})", app.world().get::<Children>(npc).unwrap()[0]),
        ]
    );

    // The inspector: name, id, transform, parents, the app's game row, components.
    let rows = inspect(app.world(), npc);
    let get = |k: &str| {
        rows.iter()
            .find(|(key, _)| key == k)
            .map(|(_, v)| v.as_str())
    };
    assert_eq!(get("name"), Some("Guard"));
    assert_eq!(get("entity"), Some(npc.to_string().as_str()));
    assert_eq!(get("translation"), Some("-10.000 0.000 -1.500"));
    assert_eq!(get("world"), Some("0.000 0.000 -1.500"));
    assert_eq!(get("  Name"), None, "shown above, not again");
    assert_eq!(get("parents"), Some(format!("Cell ({cell})").as_str()));
    assert_eq!(get("children"), Some("1"));
    assert_eq!(get("record"), Some("npc_guard"));
    // Registered components show their name and value; others say so.
    assert_eq!(get("  PickRoot"), Some("marker"), "{rows:?}");
    assert_eq!(
        get("  Mood"),
        Some("Angry { level: 3, targets: [2: \"player\", \"dog\"] }"),
        "{rows:?}"
    );

    // The panel shows while open with a selection.
    app.world_mut().resource_mut::<ConsoleOpen>().0 = true;
    app.update();
    let mut panel = app
        .world_mut()
        .query_filtered::<(&Node, &Children), With<inspect::InspectorPanel>>();
    let (node, children) = panel.single(app.world()).unwrap();
    assert_eq!(node.display, Display::Flex);
    let title = app.world().get::<Text>(children[0]).unwrap();
    assert_eq!(title.0, format!("Guard ({npc})\n"));

    run(&mut app, "delete");
    assert!(app.world().get_entity(npc).is_err());
    assert_eq!(app.world().resource::<ConsoleSelection>().0, None);
    assert_eq!(last_line(&app), format!("deleted Guard ({npc})"));
}

/// A unit cube mesh at `at` that the ray cast can see.
fn cube(app: &mut App, at: Vec3, visible: bool) -> Entity {
    let mesh = Mesh::from(Cuboid::default());
    let aabb = Aabb::from_min_max(Vec3::splat(-0.5), Vec3::splat(0.5));
    let handle = app.world_mut().resource_mut::<Assets<Mesh>>().add(mesh);
    let visibility = if visible {
        InheritedVisibility::VISIBLE
    } else {
        InheritedVisibility::HIDDEN
    };
    app.world_mut()
        .spawn((
            Mesh3d(handle),
            aabb,
            Transform::from_translation(at),
            visibility,
            ViewVisibility::default(),
        ))
        .id()
}

fn pick(app: &mut App, direction: Dir3) -> Option<Entity> {
    app.world_mut().write_message(ConsolePick {
        ray: Ray3d::new(Vec3::ZERO, direction),
    });
    app.update();
    app.world().resource::<ConsoleSelection>().0
}

#[test]
fn pick_ray_selects_the_nearest_visible_mesh_root() {
    let mut app = app();
    app.init_resource::<Assets<Mesh>>();
    // Down -Z: a hidden cube at 3, the NPC's mesh at 5, a wall at 9.
    let npc = app
        .world_mut()
        .spawn((PickRoot, Transform::from_xyz(0.0, 0.0, -5.0)))
        .id();
    let body = cube(&mut app, Vec3::ZERO, true);
    app.world_mut().entity_mut(body).insert(ChildOf(npc));
    cube(&mut app, Vec3::new(0.0, 0.0, -3.0), false);
    let wall = cube(&mut app, Vec3::new(0.0, 0.0, -9.0), true);
    // Down +X: a loose mesh with no pick root.
    let rock = cube(&mut app, Vec3::new(4.0, 0.0, 0.0), true);
    app.update(); // GlobalTransform

    assert_eq!(pick(&mut app, Dir3::NEG_Z), Some(npc));
    assert_eq!(pick(&mut app, Dir3::X), Some(rock));
    assert_eq!(pick(&mut app, Dir3::Y), None, "a miss deselects");
    app.world_mut().despawn(npc);
    assert_eq!(pick(&mut app, Dir3::NEG_Z), Some(wall));
}

/// Takes a mesh's vertices as the renderer does with a `RENDER_WORLD` mesh: the asset stays, unreadable.
fn upload(app: &mut App, e: Entity) {
    let id = app.world().get::<Mesh3d>(e).unwrap().0.id();
    let mut meshes = app.world_mut().resource_mut::<Assets<Mesh>>();
    meshes
        .get_mut(id)
        .unwrap()
        .take_gpu_data()
        .expect("not taken yet");
}

/// How often the made-up picker of [`with_picker`] was asked, and what it says.
#[derive(Resource, Default)]
struct Told {
    asked: usize,
    hit: Option<PickHit>,
}

fn with_picker(app: &mut App) {
    app.init_resource::<Told>()
        .add_console_picker(|_: In<Ray3d>, mut told: ResMut<Told>| {
            told.asked += 1;
            told.hit.clone()
        });
}

fn hit(entity: impl Into<Option<Entity>>, distance: f32) -> PickHit {
    PickHit {
        entity: entity.into(),
        distance,
        label: None,
    }
}

/// BG-107: the game's meshes live on the GPU only; whoever knows the world says what is there.
#[test]
fn an_unreadable_mesh_is_selected_through_a_picker() {
    let mut app = app();
    app.init_resource::<Assets<Mesh>>();
    with_picker(&mut app);
    let guard = app
        .world_mut()
        .spawn((Name::new("Guard"), Transform::from_xyz(0.0, 0.0, -5.0)))
        .id();
    let body = cube(&mut app, Vec3::ZERO, true);
    app.world_mut().entity_mut(body).insert(ChildOf(guard));
    upload(&mut app, body);
    app.update();
    assert_eq!(app.world().resource::<Told>().asked, 0, "nobody clicked");

    app.world_mut().resource_mut::<Told>().hit = Some(hit(guard, 4.6));
    assert_eq!(pick(&mut app, Dir3::NEG_Z), Some(guard));
    assert_eq!(last_line(&app), format!("selected Guard ({guard})"));
    assert_eq!(app.world().resource::<Told>().asked, 1);
    app.update();
    assert_eq!(app.world().resource::<Told>().asked, 1, "once per click");

    app.world_mut().resource_mut::<Told>().hit = None;
    assert_eq!(pick(&mut app, Dir3::NEG_Z), None);
    assert_eq!(last_line(&app), "nothing there");
}

#[test]
fn the_nearest_of_pickers_and_meshes_is_selected() {
    let mut app = app();
    app.init_resource::<Assets<Mesh>>();
    with_picker(&mut app);
    // A readable crate, its face at 4.5, and somebody the picker knows.
    let crate_ = cube(&mut app, Vec3::new(0.0, 0.0, -5.0), true);
    let guard = app.world_mut().spawn(Transform::default()).id();
    app.update();
    let mut tell = |told: PickHit| {
        app.world_mut().resource_mut::<Told>().hit = Some(told);
        (pick(&mut app, Dir3::NEG_Z), last_line(&app))
    };
    assert_eq!(tell(hit(guard, 2.0)).0, Some(guard), "in front");
    assert_eq!(tell(hit(guard, 9.0)).0, Some(crate_), "behind");
    // Something without an entity of its own hides what is behind it, not what is drawn on it.
    assert_eq!(tell(hit(None, 2.0)), (None, "nothing there".into()));
    assert_eq!(tell(hit(None, 4.49)).0, Some(crate_), "its own collision");
    let wall = PickHit {
        entity: None,
        distance: 2.0,
        label: Some("made/wall".into()),
    };
    assert_eq!(
        tell(wall),
        (None, "nothing to select: made/wall".into())
    );
    // The picker knows the whole that a readable part belongs to.
    app.world_mut().entity_mut(crate_).insert(ChildOf(guard));
    app.world_mut().resource_mut::<Told>().hit = Some(hit(guard, 4.8));
    assert_eq!(pick(&mut app, Dir3::NEG_Z), Some(guard));
}

/// The whole way of a click: a window with a cursor, a camera that is not at the origin, the mouse button.
#[test]
fn a_click_through_the_window_reaches_the_pickers() {
    use bevy_camera::{
        Camera3d, CameraProjection, ComputedCameraValues, PerspectiveProjection, RenderTargetInfo,
    };
    use bevy_math::{UVec2, Vec2};
    use bevy_window::Window;

    #[derive(Resource, Default)]
    struct Rays(Vec<Ray3d>);

    let mut app = app();
    app.init_resource::<Rays>()
        .add_console_picker(|ray: In<Ray3d>, mut rays: ResMut<Rays>| {
            rays.0.push(*ray);
            None
        });
    let size = UVec2::new(800, 600);
    let mut window = Window::default();
    window.resolution.set_physical_resolution(size.x, size.y);
    // Under the console panel, left of the middle.
    window.set_cursor_position(Some(Vec2::new(200.0, 450.0)));
    app.world_mut().spawn((window, PrimaryWindow));
    let seen_by = |order: isize| bevy_camera::Camera {
        order,
        computed: ComputedCameraValues {
            clip_from_view: PerspectiveProjection {
                aspect_ratio: 800.0 / 600.0,
                ..Default::default()
            }
            .get_clip_from_view(),
            target_info: Some(RenderTargetInfo {
                physical_size: size,
                scale_factor: 1.0,
            }),
            ..Default::default()
        },
        ..Default::default()
    };
    let eye = Vec3::new(100.0, 2.0, -40.0);
    app.world_mut()
        .spawn((Camera3d::default(), seen_by(0), Transform::from_translation(eye)));
    // A portrait's camera and the interface's, both drawn later.
    app.world_mut()
        .spawn((Camera3d::default(), sf_view_bevy::Offscreen, seen_by(5)));
    app.world_mut().spawn((seen_by(9), Transform::default()));
    app.update();

    let click = |app: &mut App| {
        for state in [ButtonState::Pressed, ButtonState::Released] {
            app.world_mut()
                .write_message(bevy_input::mouse::MouseButtonInput {
                    button: MouseButton::Left,
                    state,
                    window: Entity::PLACEHOLDER,
                });
            app.update();
        }
    };
    click(&mut app);
    assert!(app.world().resource::<Rays>().0.is_empty(), "closed");
    app.world_mut().resource_mut::<ConsoleOpen>().0 = true;
    app.update();
    click(&mut app);
    let rays = app.world().resource::<Rays>().0.clone();
    assert_eq!(rays.len(), 1, "one click, one ray");
    assert!(rays[0].origin.distance(eye) < 0.5, "{rays:?}");
    let d = *rays[0].direction;
    assert!(d.x < -0.1 && d.y < -0.1 && d.z < -0.5, "left and down: {d}");
    assert_eq!(last_line(&app), "nothing there");

    // An app's own panel under the cursor takes the click; hidden, it does not.
    let panel = app
        .world_mut()
        .spawn((
            BlocksPick,
            Node::default(),
            ComputedNode {
                size: Vec2::new(100.0, 100.0),
                ..ComputedNode::DEFAULT
            },
            UiGlobalTransform::from_xy(200.0, 450.0),
        ))
        .id();
    click(&mut app);
    assert_eq!(app.world().resource::<Rays>().0.len(), 1, "on the panel");
    app.world_mut()
        .get_mut::<Node>(panel)
        .expect("the panel's node")
        .display = Display::None;
    click(&mut app);
    assert_eq!(app.world().resource::<Rays>().0.len(), 2, "hidden panel");
}
