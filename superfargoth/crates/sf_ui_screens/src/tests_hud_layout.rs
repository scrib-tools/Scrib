//! The HUD's parts under a layout (`sf_ui_bevy::hud_layout`), over the nodes the screens really spawn.
#![allow(clippy::float_cmp, clippy::cast_precision_loss)] // exact values copied, not computed; screen sizes

use bevy::camera::{ComputedCameraValues, RenderTargetInfo, Viewport};
use bevy::input::InputPlugin;
use bevy::picking::{InteractionPlugin, PickingPlugin};
use bevy::prelude::*;
use bevy::text::TextPlugin;
use bevy::ui::UiPlugin;
use bevy_enhanced_input::prelude::EnhancedInputPlugin;
use sf_records::{RecordDb, RecordFormat, apply_record_file};
use sf_ui::hud_layout::{Anchor9, HudPlace, HudShown, register_hud_kinds};
use sf_ui::{HudLayoutDef, ToastConfig};
use sf_ui_bevy::{HudBoxes, HudLayout, HudPart, HudShaped, SfUiPlugin, Toasts, UiPart, UiTextPlugin};

use crate::*;

const PARTS: [&str; 8] = ["hud.bars", "hud.compass", "hud.prompt", "hud.marks", "hud.quest", "hud.replies", "hud.toasts", "hud.crosshair"];
const SCREENS: [UVec2; 5] = [UVec2::new(1280, 720), UVec2::new(1920, 1080), UVec2::new(2560, 1440), UVec2::new(3440, 1440), UVec2::new(1280, 800)];

fn app(size: UVec2, ui_scale: f32, parts: &[&str]) -> App {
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
        SfScreensPlugin,
        QuestLinePlugin,
    ))
    .insert_resource(UiScale(ui_scale));
    let mut db = RecordDb::new();
    register_hud_kinds(&mut db).unwrap();
    let source = db.add_source("test", &[]);
    let rows = parts.iter().map(|id| format!("define(kind: \"ui.hud_part\", id: \"{id}\", value: ()),")).collect::<Vec<_>>().concat();
    assert!(apply_record_file(&mut db, source, &format!("[{rows}]"), RecordFormat::Ron).unwrap().errors.is_empty());
    app.world_mut().resource_mut::<HudLayout>().set_records(&db);
    app.world_mut().spawn((
        Camera2d,
        Camera {
            computed: ComputedCameraValues { target_info: Some(RenderTargetInfo { physical_size: size, scale_factor: 1.0 }), ..default() },
            viewport: Some(Viewport { physical_size: size, ..default() }),
            ..default()
        },
    ));
    app.insert_resource(HudMarks([("level".to_owned(), "Ready".to_owned())].into()));
    app.insert_resource(QuestLineView { line: Some(QuestLine { quest: "The tide".into(), step: "Go to the shore".into() }), ..default() });
    app.insert_resource(HudView {
        bars: vec![HudBar { id: "health".into(), label: "Health".into(), current: 5.0, max: 10.0 }],
        heading: Some(45.0),
        crosshair: true,
        prompt: Some(UsePrompt { verb: "Open".into(), ready: true, rows: vec!["Take".into(), "Read".into()], ..default() }),
    });
    app.world_mut().resource_mut::<Toasts>().set_config(ToastConfig { fade_in: 0.0, ..ToastConfig::default() });
    app.world_mut().resource_mut::<Toasts>().push("The bell rings");
    app.world_mut().spawn(HudScreen);
    app.finish();
    frames(&mut app, 4);
    app
}

fn frames(app: &mut App, n: usize) {
    for _ in 0..n {
        app.update();
    }
}

fn lay(app: &mut App, parts: &[(&str, HudPlace)]) {
    let parts = parts.iter().map(|(id, place)| ((*id).to_owned(), *place)).collect();
    app.world_mut().resource_mut::<HudLayout>().set_player(HudLayoutDef { parts, ..HudLayoutDef::default() });
    frames(app, 3);
}

fn at(anchor: Anchor9, offset: (f32, f32)) -> HudPlace {
    HudPlace { anchor: Some(anchor), offset: Some(offset), ..default() }
}

fn node(app: &mut App, name: &str) -> Entity {
    let mut parts = app.world_mut().query::<(Entity, &UiPart)>();
    parts.iter(app.world()).find(|(_, p)| p.0 == name).unwrap_or_else(|| panic!("no {name}")).0
}

fn drawn(app: &mut App, id: &str) -> Rect {
    let mut boxes = bevy::ecs::system::SystemState::<HudBoxes>::new(app.world_mut());
    boxes.get(app.world()).unwrap().drawn(id).unwrap_or_else(|| panic!("{id} shows nothing"))
}

fn alpha_of(app: &App, node: Entity) -> f32 {
    app.world().get::<TextColor>(node).map(|c| c.0).or_else(|| app.world().get::<BackgroundColor>(node).map(|c| c.0)).unwrap().alpha()
}

type Look = (Option<&'static str>, Node, UiTransform, Option<BackgroundColor>, Option<TextColor>, Option<BorderColor>);

/// Every node's look, in spawn order.
fn looks(app: &mut App) -> Vec<Look> {
    let mut nodes = app.world_mut().query::<(Entity, Option<&UiPart>, &Node, &UiTransform, Option<&BackgroundColor>, Option<&TextColor>, Option<&BorderColor>)>();
    let mut all: Vec<_> = nodes.iter(app.world()).map(|(e, p, n, t, b, c, d)| (e, (p.map(|p| p.0), n.clone(), *t, b.copied(), c.copied(), d.copied()))).collect();
    all.sort_by_key(|(e, _)| *e);
    all.into_iter().map(|(_, look)| look).collect()
}

#[test]
fn with_no_layout_nothing_is_written() {
    let mut plain = app(SCREENS[1], 1.0, &[]);
    let mut app = app(SCREENS[1], 1.0, &PARTS);
    let (want, now) = (looks(&mut plain), looks(&mut app));
    // The systems that spawn the parts have no order among them, so two apps count their entities differently.
    let sorted = |looks: &[Look]| {
        let mut text: Vec<_> = looks.iter().map(|look| format!("{look:?}")).collect();
        text.sort();
        text
    };
    assert_eq!(sorted(&want), sorted(&now));
    assert!(now.iter().all(|look| look.2 == UiTransform::IDENTITY));
    let world = app.world_mut();
    assert_eq!(world.query::<&HudShaped>().iter(world).count(), 0);
    let mut ids: Vec<_> = world.query::<&HudPart>().iter(world).map(|p| p.id.clone().into_owned()).collect();
    ids.sort();
    ids.dedup();
    let mut want = PARTS.to_vec();
    want.sort_unstable();
    assert_eq!(ids, want, "the parts the screens spawn");
    // One part under a layout leaves the others alone.
    lay(&mut app, &[("hud.compass", at(Anchor9::TopLeft, (0.0, 0.0)))]);
    let compass = Some("sf-hud-compass");
    assert!(looks(&mut app).iter().zip(&now).all(|(a, b)| a == b || a.0 == compass));
}

#[test]
fn a_moved_part_keeps_its_distance_from_its_corner_at_every_size() {
    for size in SCREENS {
        for ui_scale in [1.0, 2.0] {
            let mut app = app(size, ui_scale, &PARTS);
            let own = drawn(&mut app, "hud.compass").size();
            for scale in [1.0, 1.5] {
                lay(&mut app, &[("hud.compass", HudPlace { scale: Some(scale), ..at(Anchor9::TopRight, (10.0, 20.0)) })]);
                let (rect, unit) = (drawn(&mut app, "hud.compass"), size.y as f32 / 1080.0);
                let gap = Vec2::new(size.x as f32 - rect.max.x, rect.min.y);
                assert!((gap - Vec2::new(37.0, 47.0) * unit).abs().max_element() <= 1.5, "{size} {ui_scale} {scale}: {gap}");
                assert!((rect.size() - own * scale).abs().max_element() <= 1.5, "{size} {ui_scale} {scale}: {} {own}", rect.size());
            }
            // Far outside: it stops at the edge.
            lay(&mut app, &[("hud.compass", at(Anchor9::TopLeft, (9000.0, -9000.0)))]);
            let rect = drawn(&mut app, "hud.compass");
            assert!((rect.max.x - size.x as f32).abs() <= 1.5 && rect.min.y.abs() <= 1.5, "{size} {ui_scale}: {rect:?}");
        }
    }
}

#[test]
fn a_moved_prompt_stays_centred_with_its_list_beside_it() {
    let mut app = app(SCREENS[1], 1.0, &PARTS);
    let long = "Open the very heavy door at the end of the harbour wall";
    for scale in [1.0, 1.5] {
        for (anchor, above) in [(Anchor9::Top, false), (Anchor9::Center, false), (Anchor9::Bottom, true)] {
            for verb in ["Open", long] {
                let mut view = app.world_mut().resource_mut::<HudView>();
                view.prompt.as_mut().unwrap().verb = verb.into();
                lay(&mut app, &[("hud.prompt", HudPlace { scale: Some(scale), ..at(anchor, (0.0, 100.0)) })]);
                let prompt = drawn(&mut app, "hud.prompt");
                assert!((prompt.center().x - 960.0).abs() <= 2.0, "{anchor:?} {verb}: {prompt:?}");
                let list = node(&mut app, "sf-hud-prompt-list");
                let list = app.world().get::<UiGlobalTransform>(list).unwrap().translation;
                assert!((list.x - 960.0).abs() <= 2.0, "{anchor:?}: {list}");
                assert_eq!(list.y < prompt.center().y, above, "{anchor:?} {scale}: {list} {prompt:?}");
            }
        }
    }
}

#[test]
fn a_reset_puts_the_nodes_back() {
    let mut app = app(SCREENS[1], 1.0, &PARTS);
    let before = looks(&mut app);
    let place = HudPlace { scale: Some(1.4), opacity: Some(0.5), ..at(Anchor9::Left, (5.0, 5.0)) };
    lay(&mut app, &PARTS.map(|id| (id, place)));
    assert_ne!(looks(&mut app), before);
    // Written by its own code meanwhile: kept.
    let quest = node(&mut app, "sf-hud-quest");
    app.world_mut().get_mut::<Node>(quest).unwrap().top = px(99);
    frames(&mut app, 2);
    assert_ne!(app.world().get::<Node>(quest).unwrap().top, px(99), "the layout wins");
    lay(&mut app, &[]);
    let node = app.world_mut().get_mut::<Node>(quest).unwrap();
    assert_eq!(node.top, px(99));
    node.into_inner().top = px(80);
    assert_eq!(looks(&mut app), before);
    // Only larger: it stays where it hangs.
    let bars = drawn(&mut app, "hud.bars");
    lay(&mut app, &[("hud.bars", HudPlace { scale: Some(1.5), ..default() })]);
    let larger = drawn(&mut app, "hud.bars");
    assert!((larger.min.x - bars.min.x).abs() < 1.0 && (larger.max.y - bars.max.y).abs() < 1.0 && larger.width() > bars.width() * 1.4, "{bars:?} {larger:?}");
}

#[test]
fn an_opacity_multiplies_what_the_writers_say_and_never_adds_up() {
    let mut app = app(SCREENS[1], 1.0, &PARTS);
    let (toast, heading, prompt) = (node(&mut app, "sf-toast"), node(&mut app, "sf-hud-compass-heading"), node(&mut app, "sf-hud-prompt-text"));
    let own = [toast, heading, prompt].map(|e| alpha_of(&app, e));
    let before = looks(&mut app);
    let half = PARTS.map(|id| (id, HudPlace { opacity: Some(0.5), ..default() }));
    lay(&mut app, &half);
    // The toast's colour is written each frame, the heading's never again.
    frames(&mut app, 100);
    assert_eq!([toast, heading, prompt].map(|e| alpha_of(&app, e)), own.map(|a| a * 0.5));
    // Written once meanwhile, as a theme does.
    app.add_systems(Update, move |mut texts: Query<&mut TextColor>, mut done: Local<bool>| {
        if !std::mem::replace(&mut *done, true) {
            texts.get_mut(heading).unwrap().0 = Color::srgba(1.0, 0.0, 0.0, 0.8);
        }
    });
    frames(&mut app, 100);
    assert_eq!(app.world().get::<TextColor>(heading).unwrap().0, Color::srgba(1.0, 0.0, 0.0, 0.8 * 0.5));
    lay(&mut app, &[]);
    assert_eq!(app.world().get::<TextColor>(heading).unwrap().0, Color::srgba(1.0, 0.0, 0.0, 0.8));
    let colour = before.iter().find(|l| l.0 == Some("sf-hud-compass-heading")).unwrap().4.unwrap();
    app.world_mut().get_mut::<TextColor>(heading).unwrap().0 = colour.0;
    assert_eq!(looks(&mut app), before, "back to the bit");
}

/// What Bevy's extraction sees: a change of the opacity is reported once, on every painted node, and a still part is not.
#[test]
fn a_change_of_the_opacity_is_reported_once() {
    #[derive(Resource, Default)]
    struct Seen(usize);
    let mut app = app(SCREENS[1], 1.0, &PARTS);
    let heading = node(&mut app, "sf-hud-compass-heading");
    app.init_resource::<Seen>().add_systems(First, move |changed: Query<(), Changed<TextColor>>, mut seen: ResMut<Seen>| seen.0 += usize::from(changed.contains(heading)));
    frames(&mut app, 2);
    let mut seen = 0;
    for opacity in [Some(0.5), Some(0.2), None] {
        app.world_mut().resource_mut::<Seen>().0 = 0;
        lay(&mut app, &[("hud.compass", HudPlace { opacity, ..default() })]);
        frames(&mut app, 5);
        seen += app.world().resource::<Seen>().0;
    }
    assert_eq!(seen, 3);
}

#[test]
fn a_part_that_never_shows_draws_nothing_and_its_own_code_goes_on() {
    let mut app = app(SCREENS[1], 1.0, &PARTS);
    let nodes = looks(&mut app);
    lay(&mut app, &PARTS.map(|id| (id, HudPlace { shown: Some(HudShown::Never), ..default() })));
    app.world_mut().resource_mut::<Toasts>().push("Another one");
    frames(&mut app, 2);
    for (name, _, _, background, text, border) in looks(&mut app) {
        let colours = [background.map(|c| c.0), text.map(|c| c.0), border.map(|c| c.top)];
        assert!(colours.into_iter().flatten().all(|c| c.alpha() == 0.0), "{name:?} is drawn");
    }
    let prompt = node(&mut app, "sf-hud-prompt");
    assert_eq!(app.world().get::<Node>(prompt).unwrap().display, Display::Flex, "Display is its own");
    app.world_mut().resource_mut::<HudView>().prompt = None;
    frames(&mut app, 2);
    assert_eq!(app.world().get::<Node>(prompt).unwrap().display, Display::None);
    assert!(nodes.iter().any(|l| l.4.is_some_and(|c| c.0.alpha() > 0.0)));
}

#[test]
fn a_moved_toast_column_is_not_lifted() {
    let mut app = app(SCREENS[1], 1.0, &PARTS);
    let under = app.world_mut().spawn((sf_ui_bevy::notify::UnderToasts, HudPart::new("hud.replies"), Node { position_type: PositionType::Absolute, bottom: px(0), width: px(200), height: px(400), ..default() })).id();
    frames(&mut app, 3);
    let lifted = drawn(&mut app, "hud.toasts");
    assert!(lifted.max.y < 700.0, "{lifted:?}");
    lay(&mut app, &[("hud.toasts", at(Anchor9::Bottom, (0.0, 0.0)))]);
    let placed = drawn(&mut app, "hud.toasts");
    assert!((placed.max.y - 1053.0).abs() <= 1.5, "{placed:?}");
    // The node under it moved away lifts nothing.
    lay(&mut app, &[("hud.replies", at(Anchor9::Top, (0.0, 0.0)))]);
    assert!(app.world().get::<HudShaped>(under).unwrap().moved());
    app.world_mut().resource_mut::<Toasts>().set_config(ToastConfig::default());
    app.world_mut().run_system_cached(|mut toasts: ResMut<Toasts>| {
        let up: Vec<_> = toasts.queue().visible().iter().map(|t| t.id).collect();
        for id in up {
            toasts.dismiss(id);
        }
    }).unwrap();
    frames(&mut app, 60);
    let column = node(&mut app, "sf-toasts");
    assert_eq!(app.world().get::<Node>(column).unwrap().bottom, percent(12));
}
