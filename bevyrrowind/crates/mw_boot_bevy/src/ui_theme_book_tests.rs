//! A book under the shipped sheet: its pages are cut for the letters the sheet draws, not for the ones the code asked for.

use std::time::Duration;

use bevy::camera::{ComputedCameraValues, RenderTargetInfo, Viewport};
use bevy::prelude::*;
use bevy::text::{ComputedTextBlock, FontSource, RemSize, TextSpan};
use bevy::time::TimeUpdateStrategy;
use bevy_enhanced_input::prelude::EnhancedInputPlugin;
use sf_tunables::SetBy;
use sf_tunables_bevy::{Tunables, TunablesPlugin, Value};
use sf_ui::{Align, Block, Paragraph, RichDoc, RunStyle};
use sf_ui_bevy::{ReaderBody, ReaderFragment, ReaderState, RichReader, SfUiPlugin, UiScreenRoot, UiTextPlugin};
use sf_ui_css::UiClass;
use sf_ui_screens::SfScreensPlugin;

use super::mod_tests::set;
use super::*;

const TARGET: UVec2 = UVec2::new(1920, 1080);

fn app() -> App {
    let vfs = Arc::new(Vfs::builder().mount(source(None)).build());
    let mut app = App::new();
    add_source(&mut app, vfs);
    app.add_plugins((MinimalPlugins, TransformPlugin, AssetPlugin::default(), ImagePlugin::default(), bevy::image::TextureAtlasPlugin))
        .add_plugins((WindowPlugin { primary_window: None, exit_condition: bevy::window::ExitCondition::DontExit, ..default() }, bevy::text::TextPlugin))
        .add_plugins((bevy::input::InputPlugin, PickingPlugin, InteractionPlugin, bevy::ui::UiPlugin))
        .init_resource::<ManualTextureViews>()
        .add_plugins((EnhancedInputPlugin, TunablesPlugin, SfUiPlugin, UiTextPlugin, SfScreensPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(16)));
    add(&mut app, &mw_mods::base_record_db());
    set(&mut app, "morrowind", SetBy::Mod);
    app.world_mut().spawn((
        Camera2d,
        Camera {
            computed: ComputedCameraValues { target_info: Some(RenderTargetInfo { physical_size: TARGET, scale_factor: 1.0 }), ..default() },
            viewport: Some(Viewport { physical_size: TARGET, ..default() }),
            ..default()
        },
    ));
    app.finish();
    app
}

/// A title of 1.5 times the body and 14 paragraphs.
fn book() -> Arc<RichDoc> {
    let mut doc = RichDoc::default();
    let mut paragraph = |words: &str, size: f32| {
        let mut p = Paragraph::new(Align::Start);
        p.push_text(words, &RunStyle { size, ..RunStyle::default() });
        doc.push(Block::Paragraph(p));
    };
    paragraph("On the keeping of bees, and of those who keep them", 1.5);
    for _ in 0..14 {
        paragraph("The hive stands where the morning sun finds it first, and the keeper who built it knows every stone of the wall behind. ".repeat(3).trim_end(), 1.0);
    }
    Arc::new(doc)
}

/// Per text of the open pages: the height kept for it and the heights of its drawn lines.
fn texts(app: &mut App) -> Vec<(f32, Vec<f32>)> {
    let mut texts = app.world_mut().query_filtered::<(&Node, &ComputedTextBlock), With<ReaderFragment>>();
    let lines = |b: &ComputedTextBlock| b.buffer().lines().map(|l| l.metrics().line_height).collect();
    texts.iter(app.world()).map(|(n, b)| (if let Val::Px(h) = n.height { h } else { f32::NAN }, lines(b))).collect()
}

/// The sheet's font and its size for a page (2.2 % of the screen's height) go on every text (CSS inherits them), whatever size and face the code gave a run: the code's
/// own 18 px of the built-in face must not decide where a page ends. So at every text size the player picks.
#[test]
fn a_book_is_cut_for_the_letters_the_sheet_draws() {
    let mut app = app();
    let root = app.world_mut().spawn((UiScreenRoot("reading".into()), Node::default())).id();
    let paper = app.world_mut().spawn((Name::new("sf-reading-book"), UiClass::new("sf-reading-book"), Node { height: Val::Vh(84.0), ..default() }, ChildOf(root))).id();
    let reader = app.world_mut().spawn((RichReader::book(book()).filling(), ChildOf(paper))).id();
    let views = [1.0, 1.5, 0.75, 1.0].map(|factor| {
        let mut tunables = app.world_mut().resource_mut::<Tunables>();
        let id = tunables.id("ui.size.text").unwrap();
        tunables.set_noted(id, Value::Float(f64::from(factor)), SetBy::User, None).unwrap();
        views_when_drawn(&mut app, reader, 0.022 * 1080.0 * factor)
    });
    assert!(views[1] > views[0] && views[0] > views[2] && views[0] == views[3], "bigger text, more pages: {views:?}");
}

/// Waits for the book in the sheet's font at `px`, cut for the size its page has now (the cut is a frame behind the layout, so
/// letters that fit are not enough), every text in the space kept for it, the first page full and no more.
fn views_when_drawn(app: &mut App, reader: Entity, px: f32) -> usize {
    // The space kept is that of whole drawn lines; what hangs below is the unseen start of the next page.
    let fits = |(kept, lines): &(f32, Vec<f32>)| (1..=lines.len()).any(|n| (lines[..n].iter().sum::<f32>() - kept).abs() < 0.1);
    let mut seen = Vec::new();
    for _ in 0..1000 {
        app.update();
        let mut runs = app.world_mut().query_filtered::<&TextFont, (With<TextSpan>, Without<ReaderFragment>)>();
        let themed = runs.iter(app.world()).all(|f| (f.font_size.eval(TARGET.as_vec2(), RemSize::default()) - px).abs() < 0.01 && f.font != FontSource::default());
        seen = texts(app);
        let mut bodies = app.world_mut().query::<(&ReaderBody, &ComputedNode)>();
        let page_now = bodies.iter(app.world()).find(|(b, _)| b.reader == reader && b.index == 0).map(|(_, node)| node.content_box().size());
        let state = app.world().get::<ReaderState>(reader).unwrap();
        let cut_for = state.pagination().map(|p| Vec2::new(p.format().width, p.format().height.unwrap()));
        if themed && !seen.is_empty() && seen.iter().all(fits) && page_now == cut_for {
            let pagination = state.pagination().unwrap();
            let (filled, page): (f32, f32) = (pagination.pages()[0].items.iter().map(|i| i.height).sum(), pagination.format().height.unwrap());
            assert!(filled <= page && filled > page * 0.75, "{px}: {filled} of {page} px");
            return state.view_count();
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    panic!("{px}: kept and drawn: {seen:?}");
}
