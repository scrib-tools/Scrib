//! Enemy bar nodes (C30b, combat-hud.md "Build plan"): node visibility follows [`EnemyBars`] (hidden
//! with none, shown with its alpha), the target bar sits over the enemy through the player camera,
//! the boss bar carries the name, the poise strip shows only with a meter. Look: sanity only.

use bevy_app::App;
use bevy_camera::visibility::Visibility;
use bevy_camera::{Camera, CameraProjection, ComputedCameraValues, PerspectiveProjection, RenderTargetInfo};
use bevy_color::{Alpha, Color};
use bevy_ecs::prelude::*;
use bevy_math::{UVec2, Vec2};
use bevy_transform::components::GlobalTransform;
use bevy_ui::widget::Text;
use bevy_ui::{BackgroundColor, Display, Node, UiTargetCamera, Val};
use sf_action::CharacterId;
use sf_camera_bevy::PlayerCamera;

use crate::bar_nodes::{BarKind, EnemyBarNode, EnemyBarStyle};
use crate::bars::{BossBar, CombatHudSettings};
use crate::lock::{LockOn, Lockable};
use crate::tests_bars::{app, blow, frame, health, hit, player, spawn};
use crate::Combatant;

const VIEW: Vec2 = Vec2::new(1280.0, 720.0);

struct Scene {
    app: App,
    camera: Entity,
    me: Entity,
    dummy: Entity,
}

/// The player camera at the origin looking down -Z, and a dummy at 60/100 whose bar point (aim
/// height + `above_m`) is level with the eye 5 m ahead: the bar is centred on the view.
fn scene() -> Scene {
    let mut app = app();
    let me = player(&mut app);
    let dummy = spawn(&mut app, CharacterId(2), 5.0, 60.0);
    app.world_mut().entity_mut(dummy).insert((GlobalTransform::from_xyz(0.0, -1.9, -5.0), Lockable { aim_height: 1.3 }));
    let clip_from_view =
        PerspectiveProjection { fov: 60f32.to_radians(), aspect_ratio: VIEW.x / VIEW.y, near: 0.1, ..PerspectiveProjection::default() }.get_clip_from_view();
    let camera = Camera {
        computed: ComputedCameraValues {
            clip_from_view,
            target_info: Some(RenderTargetInfo { physical_size: UVec2::new(1280, 720), scale_factor: 1.0 }),
            ..ComputedCameraValues::default()
        },
        ..Camera::default()
    };
    let camera = app.world_mut().spawn((camera, GlobalTransform::IDENTITY, PlayerCamera::new(me))).id();
    Scene { app, camera, me, dummy }
}

fn root(app: &mut App, kind: BarKind) -> (EnemyBarNode, Visibility, Node, Option<Entity>) {
    let mut q = app.world_mut().query::<(&EnemyBarNode, &Visibility, &Node, Option<&UiTargetCamera>)>();
    let all: Vec<_> = q.iter(app.world()).filter(|r| r.0.kind == kind).map(|(b, v, n, t)| (*b, *v, n.clone(), t.map(|t| t.0))).collect();
    assert_eq!(all.len(), 1, "one {kind:?} bar");
    all.into_iter().next().unwrap()
}

fn part(app: &App, e: Entity) -> (Node, BackgroundColor) {
    (app.world().get::<Node>(e).unwrap().clone(), *app.world().get::<BackgroundColor>(e).unwrap())
}

fn percent(v: Val) -> f32 {
    let Val::Percent(p) = v else { panic!("{v:?}") };
    p
}

#[test]
fn the_target_bar_follows_the_view_model_over_the_enemy_and_hides_without_one() {
    let Scene { mut app, camera, me, dummy } = scene();
    frame(&mut app, 1);
    assert_eq!(root(&mut app, BarKind::Target).1, Visibility::Hidden, "no focus: hidden");
    assert_eq!(root(&mut app, BarKind::Boss).1, Visibility::Hidden, "no boss: hidden");

    app.world_mut().entity_mut(me).insert(LockOn(dummy));
    frame(&mut app, 2);
    let style = *app.world().resource::<EnemyBarStyle>();
    let (bar, visibility, node, on) = root(&mut app, BarKind::Target);
    assert_eq!(visibility, Visibility::Inherited);
    assert_eq!(on, Some(camera), "drawn in the player camera's view");
    assert_eq!(node.width, Val::Px(style.target_width));
    assert_eq!((node.left, node.top), (Val::Px(640.0 - style.target_width / 2.0), Val::Px(360.0 - style.target_height)), "centred above the point");
    let (health, colour) = part(&app, bar.health);
    assert!((percent(health.width) - 60.0).abs() < 1e-3 && colour.0 == style.health, "{health:?} {colour:?}");
    assert!((percent(part(&app, bar.trail).0.width) - 60.0).abs() < 1e-3);
    assert_eq!(part(&app, bar.poise).0.display, Display::None, "no meter: no strip");

    // Unlocked after a hit: the fade reaches the colours (alpha 0.5 at 3.25 s).
    app.world_mut().entity_mut(me).remove::<LockOn>();
    hit(&mut app, me, dummy);
    frame(&mut app, 100);
    frame(&mut app, 100 + 195);
    let (bar, visibility, ..) = root(&mut app, BarKind::Target);
    assert_eq!(visibility, Visibility::Inherited);
    let alpha = part(&app, bar.health).1.0.alpha();
    assert!((alpha - 0.5 * style.health.alpha()).abs() < 1e-5, "{alpha}");
    frame(&mut app, 100 + 210);
    assert_eq!(root(&mut app, BarKind::Target).1, Visibility::Hidden, "faded out: hidden");

    // Behind the camera: hidden, back in view: shown.
    app.world_mut().entity_mut(me).insert(LockOn(dummy));
    app.world_mut().entity_mut(dummy).insert(GlobalTransform::from_xyz(0.0, -1.9, 5.0));
    frame(&mut app, 400);
    assert_eq!(root(&mut app, BarKind::Target).1, Visibility::Hidden, "behind the camera");
    app.world_mut().entity_mut(dummy).insert(GlobalTransform::from_xyz(0.0, -1.9, -5.0));
    frame(&mut app, 401);
    assert_eq!(root(&mut app, BarKind::Target).1, Visibility::Inherited);

    // The poise meter: a strip under the bar, and the bar moves up by it.
    app.world_mut().resource_mut::<CombatHudSettings>().poise = true;
    app.world_mut().get_mut::<Combatant>(dummy).unwrap().fighter.vitals.poise = Some(sf_combat::Pool { cur: 30.0, max: 40.0 });
    frame(&mut app, 402);
    let (bar, _, node, _) = root(&mut app, BarKind::Target);
    assert_eq!(part(&app, bar.poise).0.display, Display::Flex);
    assert!((percent(part(&app, bar.poise_fill).0.width) - 25.0).abs() < 1e-3);
    assert_eq!(node.top, Val::Px(360.0 - style.target_height - style.gap - style.poise_height));

    // Enemy bars off: hidden.
    app.world_mut().resource_mut::<CombatHudSettings>().enemy_bars = false;
    frame(&mut app, 403);
    assert_eq!(root(&mut app, BarKind::Target).1, Visibility::Hidden);
}

#[test]
fn the_boss_bar_shows_its_name_at_the_bottom_and_takes_the_enemy_off_the_target_bar() {
    let Scene { mut app, camera, me, dummy } = scene();
    app.world_mut().entity_mut(me).insert(LockOn(dummy));
    app.world_mut().entity_mut(dummy).insert(BossBar { name: "The Champion".into(), engaged: true });
    frame(&mut app, 1);
    let style = *app.world().resource::<EnemyBarStyle>();
    let (bar, visibility, node, on) = root(&mut app, BarKind::Boss);
    assert_eq!((visibility, on), (Visibility::Inherited, Some(camera)));
    assert_eq!((node.width, node.bottom, node.left), (Val::Px(style.boss_width), Val::Px(style.boss_bottom), Val::Percent(50.0)));
    assert_eq!(app.world().get::<Text>(bar.name.unwrap()).unwrap().0, "The Champion");
    assert!((percent(part(&app, bar.health).0.width) - 60.0).abs() < 1e-3);
    assert_eq!(root(&mut app, BarKind::Target).1, Visibility::Hidden, "one readout per enemy");
    app.world_mut().get_mut::<BossBar>(dummy).unwrap().engaged = false;
    frame(&mut app, 2);
    assert_eq!(root(&mut app, BarKind::Boss).1, Visibility::Hidden);
    assert_eq!(root(&mut app, BarKind::Target).1, Visibility::Inherited);
}

#[test]
fn a_colour_the_theme_sheet_writes_becomes_the_base_and_still_fades() {
    let Scene { mut app, me, dummy, .. } = scene();
    app.world_mut().entity_mut(me).insert(LockOn(dummy));
    frame(&mut app, 1);
    let (bar, ..) = root(&mut app, BarKind::Target);
    assert_eq!(app.world().get::<Name>(bar.health).unwrap().as_str(), "sf-enemy-target-health");
    // What `sf_ui_css` does for `#sf-enemy-target-health { background-color: ... }`.
    let themed = Color::srgb(0.1, 0.2, 0.9);
    app.world_mut().get_mut::<BackgroundColor>(bar.health).unwrap().0 = themed;
    frame(&mut app, 2);
    assert_eq!(part(&app, bar.health).1.0, themed, "the sheet's colour stays");
    app.world_mut().entity_mut(me).remove::<LockOn>();
    hit(&mut app, me, dummy);
    frame(&mut app, 100);
    frame(&mut app, 100 + 195);
    assert_eq!(part(&app, bar.health).1.0, themed.with_alpha(0.5), "and fades (alpha 0.5 at 3.25 s)");
}

/// Over the enemy at another interface size too, and as clear as the layout says without adding up; a colour the theme
/// writes stays the base of both fades.
#[test]
fn the_target_bar_keeps_its_place_at_another_interface_size_and_fades_with_the_layout() {
    use sf_ui::{HudLayoutDef, HudPlace};
    use sf_ui_bevy::{HudLayout, HudLayoutPlugin, HudShaped};
    let Scene { mut app, me, dummy, .. } = scene();
    app.add_plugins(HudLayoutPlugin).insert_resource(bevy_ui::UiScale(1.6));
    let mut db = sf_records::RecordDb::new();
    sf_ui::register_hud_kinds(&mut db).unwrap();
    let source = db.add_source("test", &[]);
    let row = r#"[define(kind: "ui.hud_part", id: "hud.target", value: (move: false, resize: false))]"#;
    assert!(sf_records::apply_record_file(&mut db, source, row, sf_records::RecordFormat::Ron).unwrap().errors.is_empty());
    let place = HudPlace { opacity: Some(0.5), scale: Some(2.0), offset: Some((50.0, 50.0)), ..HudPlace::default() };
    let mut layout = app.world_mut().resource_mut::<HudLayout>();
    layout.set_records(&db);
    layout.set_player(HudLayoutDef { parts: [("hud.target".to_owned(), place)].into(), ..HudLayoutDef::default() });
    app.world_mut().entity_mut(me).insert(LockOn(dummy));
    frame(&mut app, 2);
    let theme = Color::srgba(0.1, 0.2, 0.3, 0.8);
    let (bar, _, node, _) = root(&mut app, BarKind::Target);
    let style = *app.world().resource::<EnemyBarStyle>();
    let (Val::Px(left), Val::Px(top)) = (node.left, node.top) else { panic!("{node:?}") };
    assert!(((left + style.target_width / 2.0) * 1.6 - 640.0).abs() < 1e-2 && ((top + style.target_height) * 1.6 - 360.0).abs() < 1e-2, "{left} {top}");
    assert!(app.world().get::<HudShaped>(bar.track).is_none() && app.world_mut().query::<&HudShaped>().iter(app.world()).count() == 0, "not moved, not scaled");
    assert_eq!(part(&app, bar.health).1.0, style.health.with_alpha(style.health.alpha() * 0.5));
    let write = move |mut colours: Query<&mut BackgroundColor>, mut done: Local<bool>| {
        if !std::mem::replace(&mut *done, true) {
            colours.get_mut(bar.health).unwrap().0 = theme;
        }
    };
    app.add_systems(bevy_app::Update, write);
    for _ in 0..100 {
        frame(&mut app, 2);
    }
    assert_eq!(part(&app, bar.health).1.0, theme.with_alpha(theme.alpha() * 0.5));
    app.world_mut().resource_mut::<HudLayout>().set_player(HudLayoutDef::default());
    frame(&mut app, 2);
    assert_eq!(part(&app, bar.health).1.0, theme);
}

/// The lit part lies on the bar from the health left up to the health before, standing out of it; dark, it has no width.
#[test]
fn what_a_blow_took_is_drawn_where_it_was() {
    let Scene { mut app, me, dummy, .. } = scene();
    app.world_mut().entity_mut(me).insert(LockOn(dummy));
    frame(&mut app, 1);
    let (bar, ..) = root(&mut app, BarKind::Target);
    assert!(percent(part(&app, bar.taken).0.width).abs() < 1e-3, "nothing struck");
    blow(&mut app, me, dummy, 20.0, sf_combat::GuardResult::Unguarded);
    health(&mut app, dummy, 40.0);
    frame(&mut app, 2);
    let style = *app.world().resource::<EnemyBarStyle>();
    let (node, colour) = part(&app, bar.taken);
    assert!((percent(node.left) - 40.0).abs() < 1e-3 && (percent(node.width) - 20.0).abs() < 1e-3, "{node:?}");
    assert_eq!((node.top, node.height, colour.0), (Val::Px(-style.taken_out), Val::Px(style.target_height + 2.0 * style.taken_out), style.taken));
    assert_eq!(app.world().get::<Name>(bar.taken).unwrap().as_str(), "sf-enemy-target-taken");
    frame(&mut app, 2 + 33);
    let alpha = part(&app, bar.taken).1.0.alpha();
    assert!((0.05..0.95).contains(&alpha), "fading: {alpha}");
    frame(&mut app, 2 + 40);
    assert!(percent(part(&app, bar.taken).0.width).abs() < 1e-3, "dark again");
}
