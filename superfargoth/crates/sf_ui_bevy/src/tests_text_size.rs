//! The player's text size on real text nodes, laid out by `bevy_ui` without a window.

use bevy::ecs::change_detection::Tick;
use bevy::prelude::*;
use bevy::text::{FontSize, RemSize, TextLayoutInfo};
use bevy_ui_widgets::SliderDragState;

use crate::tests_text::ui_app;
use crate::{Toasts, UiSettings};

fn text(app: &mut App, size: FontSize) -> Entity {
    let font = TextFont { font_size: size, ..default() };
    app.world_mut().spawn((Text::new("a word"), font, Node { align_self: AlignSelf::Start, ..default() })).id()
}

fn scale(app: &mut App, factor: f32) {
    app.world_mut().resource_mut::<UiSettings>().text_scale = factor;
    app.update();
}

fn size(app: &App, e: Entity) -> FontSize {
    app.world().get::<TextFont>(e).unwrap().font_size
}

fn width(app: &App, e: Entity) -> f32 {
    app.world().get::<TextLayoutInfo>(e).unwrap().size.x
}

#[test]
fn every_text_grows_and_is_its_own_size_again_at_1() {
    let mut app = ui_app(1.0);
    let sizes = [FontSize::Px(20.0), FontSize::Vh(2.0), FontSize::Rem(1.0)];
    let texts = sizes.map(|s| text(&mut app, s));
    let span = app.world_mut().spawn((TextSpan::new("more"), TextFont { font_size: FontSize::Px(10.0), ..default() }, ChildOf(texts[0]))).id();
    app.update();
    let changed = |app: &App| -> Vec<Tick> {
        texts.iter().chain([&span]).map(|e| app.world().entity(*e).get_change_ticks::<TextFont>().unwrap().changed).collect()
    };
    let (ticks, before) = (changed(&app), texts.map(|e| width(&app, e)));
    app.update();
    app.update();
    assert_eq!(changed(&app), ticks, "at 1 nothing is written");
    assert_eq!(texts.map(|e| size(&app, e)), sizes);

    scale(&mut app, 1.5);
    let bigger = [FontSize::Px(30.0), FontSize::Vh(3.0), FontSize::Rem(1.0)];
    for _ in 0..3 {
        assert_eq!(texts.map(|e| size(&app, e)), bigger, "enlarged once");
        assert_eq!(size(&app, span), FontSize::Px(15.0));
        for (now, then) in texts.map(|e| width(&app, e)).into_iter().zip(before) {
            assert!((now / then - 1.5).abs() < 0.05, "drawn {now}, before {then}");
        }
        app.update();
    }
    assert!((app.world().resource::<RemSize>().0 - 30.0).abs() < 1e-6, "boxes in rem");

    // Another size, then none: each from the text's own.
    scale(&mut app, 0.75);
    assert_eq!(size(&app, texts[0]), FontSize::Px(15.0));
    scale(&mut app, 1.0);
    app.update();
    assert_eq!(texts.map(|e| size(&app, e)), sizes);
    assert_eq!(texts.map(|e| width(&app, e).to_bits()), before.map(f32::to_bits));
    assert!((app.world().resource::<RemSize>().0 - 20.0).abs() < 1e-6);
}

/// At another interface size a text is drawn that many times larger whatever its unit; only a font in `vh` is written for it, as Bevy's scale has the
/// others. Both sizes multiply.
#[test]
fn the_interface_size_is_put_once_on_every_text() {
    let mut app = ui_app(1.0);
    let sizes = [FontSize::Px(20.0), FontSize::Vh(2.0), FontSize::Rem(1.0)];
    let texts = sizes.map(|s| text(&mut app, s));
    app.update();
    let before = texts.map(|e| width(&app, e));
    let set = |app: &mut App, interface: f32| {
        app.world_mut().resource_mut::<UiSettings>().interface_scale = interface;
        app.update();
    };
    set(&mut app, 1.5);
    assert_eq!(texts.map(|e| size(&app, e)), [FontSize::Px(20.0), FontSize::Vh(3.0), FontSize::Rem(1.0)]);
    let grown = |app: &App, by: f32| {
        for (now, then) in texts.map(|e| width(app, e)).into_iter().zip(before) {
            assert!((now / then - by).abs() < 0.05, "drawn {now}, before {then}, not {by} times");
        }
    };
    grown(&app, 1.5);
    scale(&mut app, 1.5);
    grown(&app, 2.25);
    assert!((app.world().resource::<RemSize>().0 - 30.0).abs() < 1e-6, "Bevy's scale has the rest");
    scale(&mut app, 1.0);
    // While a slider is dragged the interface stays as it is: it may be the slider of this very size.
    let slider = app.world_mut().spawn(SliderDragState::default()).id();
    app.world_mut().get_mut::<SliderDragState>(slider).unwrap().dragging = true;
    set(&mut app, 1.0);
    grown(&app, 1.5);
    app.world_mut().get_mut::<SliderDragState>(slider).unwrap().dragging = false;
    app.update();
    app.update();
    assert_eq!(texts.map(|e| size(&app, e)), sizes);
    assert_eq!(texts.map(|e| width(&app, e).to_bits()), before.map(f32::to_bits));
}

/// Code reads and writes a text's own size while it is enlarged, whenever in the frame it does.
#[test]
fn a_size_written_while_enlarged_is_the_texts_own() {
    #[derive(Resource)]
    struct Seen(FontSize);
    let mut app = ui_app(1.0);
    let word = text(&mut app, FontSize::Px(20.0));
    app.insert_resource(Seen(FontSize::Px(0.0)));
    app.add_systems(Update, move |fonts: Query<&TextFont>, mut seen: ResMut<Seen>| seen.0 = fonts.get(word).unwrap().font_size);
    scale(&mut app, 1.5);
    app.update();
    assert_eq!(app.world().resource::<Seen>().0, FontSize::Px(20.0));
    // After the frame, over the lent 30 px.
    app.world_mut().get_mut::<TextFont>(word).unwrap().font_size = FontSize::Px(40.0);
    app.update();
    assert_eq!((app.world().resource::<Seen>().0, size(&app, word)), (FontSize::Px(40.0), FontSize::Px(60.0)));
    scale(&mut app, 1.0);
    assert_eq!(size(&app, word), FontSize::Px(40.0));
}

/// Toasts once multiplied by themselves.
#[test]
fn a_toast_is_enlarged_once() {
    let mut app = ui_app(1.0);
    scale(&mut app, 1.5);
    app.world_mut().resource_mut::<Toasts>().push("The ferry leaves at dusk");
    app.update();
    app.update();
    let mut texts = app.world_mut().query::<(&Text, &TextFont)>();
    let toast = texts.iter(app.world()).find(|(t, _)| t.0.contains("ferry")).unwrap().1.font_size;
    assert_eq!(toast, FontSize::Px(27.0), "18 px by 1.5");
}

/// On a larger window `Val::Px` grows by Bevy's scale and `vh` by itself: a font in `vh` is not enlarged for the window a second time.
#[test]
fn a_large_window_enlarges_every_text_once() {
    let mut app = ui_app(1.0);
    let sizes = [FontSize::Px(20.0), FontSize::Vh(2.0)];
    let texts = sizes.map(|s| text(&mut app, s));
    let mut window = Window::default();
    window.resolution.set_physical_resolution(2560, 1440);
    app.world_mut().spawn((window, bevy::window::PrimaryWindow));
    app.update();
    app.update();
    assert!((app.world().resource::<UiScale>().0 - 4.0 / 3.0).abs() < 1e-6);
    assert_eq!(texts.map(|e| size(&app, e)), sizes, "nothing left to lend");
    app.world_mut().resource_mut::<UiSettings>().interface_scale = 1.5;
    app.update();
    let vh = size(&app, texts[1]);
    assert!(matches!(vh, FontSize::Vh(v) if (v - 3.0).abs() < 1e-4), "the player's part only: {vh:?}");
}
