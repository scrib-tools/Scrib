//! The theme `quiet` through the real sheets: no original picture on what it restyles, the base's page boxes, a focus that is
//! seen by colour and shape, readable text. The nodes are stand-ins with the screens' names and classes, not the screens.

use bevy::input_focus::{FocusCause, InputFocus, InputFocusVisible};
use bevy::prelude::*;
use bevy::ui_widgets::Button as WidgetButton;
use sf_ui_bevy::{UiScreenRoot, UiStyleRoot};
use sf_ui_css::{UiClass, UiCssReport};
use sf_ui_screens::loading::{LoadingModel, LoadingScreen};

use super::mod_tests::{app, pick, with_the_mod};
use super::*;
use crate::ui_frames::{FRAME_SETS, FRAMES_CSS, GOLDEN_DIR, STRIP_ON, css_rule, golden_rule};

const SHEET: &str = "ui/themes/quiet/theme.css";
const GOLDEN: &str = "ui/themes/golden/theme.css";

/// The set of frames nobody picked (`ui.frames`, the highest `prefer`): these tests put their pictures in its place.
const SHOWN: &str = "closest";

/// The game's loaded content with the packed frames' sheet on top, as an install has it.
fn loaded(dir: &std::path::Path) -> sf_mods::LoadedProfile {
    let mut loaded = with_the_mod(dir);
    let insets = mw_bake::ui_frames::Insets { top: 4, right: 4, bottom: 4, left: 4 };
    let path = |name: &str| format!("ui/themes/morrowind/frames/{name}.png");
    let css: String = FRAME_SETS.iter().map(|set| css_rule(set, &path(set.name), insets)).collect();
    let golden: String = FRAME_SETS.iter().map(|set| golden_rule(set, &path(set.name), insets)).collect();
    loaded.vfs = Arc::new(loaded.vfs.with_top_layer(Arc::new(MemSource::new("frames").with(FRAMES_CSS, css).with(&format!("{GOLDEN_DIR}/{SHOWN}.css"), golden))));
    loaded
}

/// Updates until `done`, for the sheets load off the frame.
fn until(app: &mut App, what: &str, done: impl Fn(&App) -> bool) {
    for _ in 0..1000 {
        app.update();
        if done(app) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("never: {what}");
}

/// A part as a screen spawns it: its name, its classes, a text in it. `button`: the headless button too.
fn part(app: &mut App, parent: Entity, classes: &str, button: bool) -> Entity {
    let name = classes.split_whitespace().next().unwrap().to_owned();
    let mut part = app.world_mut().spawn((Name::new(name), UiClass::new(classes), Node::default(), BackgroundColor::default(), ChildOf(parent)));
    part.with_child((Text::new("word"), TextColor::default()));
    if button {
        part.insert(WidgetButton);
    }
    part.id()
}

/// The original picture on `entity`, by its path.
/// With `/` on every system: a path found beside a style sheet has the system's own.
fn picture(app: &App, entity: Entity) -> Option<String> {
    app.world().get::<ImageNode>(entity)?.image.path().map(|path| path.to_string().replace('\\', "/"))
}

fn text_color(app: &App, entity: Entity) -> Color {
    let text = app.world().get::<Children>(entity).unwrap()[0];
    app.world().get::<TextColor>(text).unwrap().0
}

/// A box's size without its padding and border: where its text goes.
fn inner(app: &App, entity: Entity) -> (f32, f32) {
    let node = app.world().get::<Node>(entity).unwrap();
    let px = |v: Val| if let Val::Px(v) = v { v } else { panic!("{v:?}") };
    let (p, b) = (node.padding, node.border);
    (
        px(node.width) - [p.left, p.right, b.left, b.right].map(px).iter().sum::<f32>(),
        px(node.height) - [p.top, p.bottom, b.top, b.bottom].map(px).iter().sum::<f32>(),
    )
}

#[test]
fn quiet_draws_no_original_picture_and_the_base_has_them_back() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app(&loaded(dir.path()), Some("morrowind"));
    let root = app.world_mut().query_filtered::<Entity, With<UiScreenRoot>>().single(app.world()).unwrap();
    let pictured = ["sf-journal-spread", "sf-reading-book", "sf-reading-scroll", "sf-pause sf-window", "sf-keybinds-rows sf-box", "sf-message-box-panel"]
        .map(|c| part(&mut app, root, c, false));
    let [journal, book, scroll, ..] = pictured;
    let buttons = ["sf-options-reset sf-framed", "sf-message-box-button", "sf-inventory-cell equipped"].map(|c| part(&mut app, root, c, true));
    let drawn: Vec<Entity> = pictured.into_iter().chain(buttons).collect();
    let boxes = [part(&mut app, journal, "sf-reader-page", false), part(&mut app, book, "sf-reader-page", false), part(&mut app, scroll, "sf-reader-scroll", false)];
    let all = |app: &App| drawn.iter().all(|e| picture(app, *e).is_some());
    until(&mut app, "the base's pictures", all);
    let before: Vec<_> = drawn.iter().map(|e| picture(&app, *e)).collect();
    let sizes = boxes.map(|b| inner(&app, b));
    assert_eq!(sizes, [(360.0, 480.0), (360.0, 480.0), (615.0, 352.0)]);

    pick(&mut app, "quiet");
    until(&mut app, "no picture", |app| drawn.iter().all(|e| picture(app, *e).is_none()));
    assert_eq!(boxes.map(|b| inner(&app, b)), sizes, "the text boxes keep their size");
    for paper in [journal, book, scroll] {
        assert!(app.world().get::<BackgroundGradient>(paper).is_some_and(|g| !g.0.is_empty()), "a drawn page");
    }
    assert!(app.world().get::<BackgroundGradient>(buttons[2]).is_some(), "the mark of a worn piece");
    let issues = &app.world().resource::<UiCssReport>().issues;
    assert!(issues.is_empty(), "{issues:?}");

    pick(&mut app, "morrowind");
    until(&mut app, "the base's pictures again", all);
    assert_eq!(drawn.iter().map(|e| picture(&app, *e)).collect::<Vec<_>>(), before);
    assert_eq!(boxes.map(|b| inner(&app, b)), sizes);
    assert!(drawn.iter().all(|e| app.world().get::<BackgroundGradient>(*e).is_none() && app.world().get::<Outline>(*e).is_none()));
}

/// Every kind of button lights by colour and by shape; the shape is a bar (gradient) or an edge (outline in the accent).
#[test]
fn quiet_shows_the_focus_by_colour_and_shape() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app(&loaded(dir.path()), Some("quiet"));
    let root = app.world_mut().query_filtered::<Entity, With<UiScreenRoot>>().single(app.world()).unwrap();
    let kinds = [
        "sf-options-row", "sf-options-reset sf-framed", "sf-message-box-button", "sf-inventory-cell", "sf-inventory-cell equipped",
        "sf-dialogue-choice", "sf-reader-next", "sf-sheet-row muted", "sf-journal-row selected", "sf-options-tab sf-tab selected", "sf-saveload-row disabled",
    ];
    let buttons = kinds.map(|c| part(&mut app, root, c, true));
    let look = |app: &App, e: Entity| {
        let world = app.world();
        (text_color(app, e), world.get::<BackgroundGradient>(e).cloned(), world.get::<Outline>(e).map(|o| (o.color, o.width)))
    };
    let framed = buttons[1];
    until(&mut app, "the sheet", |app| app.world().get::<Outline>(framed).is_some());
    app.world_mut().resource_mut::<InputFocusVisible>().0 = true;
    for (kind, button) in kinds.into_iter().zip(buttons) {
        let plain = look(&app, button);
        app.world_mut().resource_mut::<InputFocus>().set(button, FocusCause::Navigated);
        app.update();
        app.update();
        let lit = look(&app, button);
        assert_ne!(plain.0, lit.0, "{kind}: the colour");
        assert!(plain.1 != lit.1 || plain.2 != lit.2, "{kind}: the shape");
        app.world_mut().resource_mut::<InputFocus>().clear();
        app.update();
        app.update();
        assert_eq!(look(&app, button), plain, "{kind}: left again");
    }
}

/// A row that is chosen while it has the focus, left, and then no longer chosen: no mark stays on it. In both looks the chosen one is told from the others.
#[test]
fn no_mark_stays_on_a_row_the_focus_and_the_choice_have_left() {
    let dir = tempfile::tempdir().unwrap();
    let loaded = loaded(dir.path());
    for theme in ["quiet", "morrowind"] {
        let mut app = app(&loaded, Some(theme));
        let root = app.world_mut().query_filtered::<Entity, With<UiScreenRoot>>().single(app.world()).unwrap();
        let kinds = ["sf-list-row sf-row", "sf-options-tab sf-tab", "sf-setup-button sf-framed"];
        let buttons = kinds.map(|c| part(&mut app, root, c, true));
        let default = TextColor::default().0;
        until(&mut app, "the sheet", |app| buttons.iter().all(|b| text_color(app, *b) != default));
        app.world_mut().resource_mut::<InputFocusVisible>().0 = true;
        // What is seen: a gradient that draws nothing is none.
        let look = |app: &App, e: Entity| {
            let gradient = app.world().get::<BackgroundGradient>(e).map(|g| format!("{:?}", g.0)).filter(|g| g.contains("alpha: 1.0"));
            (text_color(app, e), gradient)
        };
        let settle = |app: &mut App| (0..4).for_each(|_| app.update());
        let focus = |app: &mut App, on: Option<Entity>| {
            let mut focus = app.world_mut().resource_mut::<InputFocus>();
            match on {
                Some(e) => focus.set(e, FocusCause::Navigated),
                None => focus.clear(),
            }
        };
        settle(&mut app);
        for (kind, button) in kinds.into_iter().zip(buttons) {
            let plain = look(&app, button);
            focus(&mut app, Some(button));
            settle(&mut app);
            app.world_mut().entity_mut(button).insert(UiClass::new(format!("{kind} selected")));
            settle(&mut app);
            focus(&mut app, None);
            settle(&mut app);
            if !kind.contains("framed") {
                assert_ne!(look(&app, button), plain, "{theme}, {kind}: the chosen one");
            }
            app.world_mut().entity_mut(button).insert(UiClass::new(kind));
            settle(&mut app);
            assert_eq!(look(&app, button), plain, "{theme}, {kind}: left, and another chosen");
            // Chosen and let go again while the focus stays.
            focus(&mut app, Some(button));
            settle(&mut app);
            let lit = look(&app, button);
            app.world_mut().entity_mut(button).insert(UiClass::new(format!("{kind} selected")));
            settle(&mut app);
            app.world_mut().entity_mut(button).insert(UiClass::new(kind));
            settle(&mut app);
            assert_eq!(look(&app, button), lit, "{theme}, {kind}: still the focus");
            focus(&mut app, None);
            settle(&mut app);
            assert_eq!(look(&app, button), plain, "{theme}, {kind}: left at last");
            // Drawn with the focus already on it, as the first row of a screen that opens.
            let first = part(&mut app, root, kind, true);
            focus(&mut app, Some(first));
            settle(&mut app);
            assert_ne!(look(&app, first), plain, "{theme}, {kind}: the first focus");
            focus(&mut app, None);
            settle(&mut app);
            assert_eq!(look(&app, first), plain, "{theme}, {kind}: the first focus left it");
            // The focus only passes over it, on the first frame it is drawn or later.
            for wait in 0..4 {
                let passed = part(&mut app, root, kind, true);
                (0..wait).for_each(|_| app.update());
                focus(&mut app, Some(passed));
                app.update();
                focus(&mut app, None);
                settle(&mut app);
                assert_eq!(look(&app, passed), plain, "{theme}, {kind}: the focus passed over it after {wait} frames");
            }
        }
    }
}

/// The loading screen is drawn by `quiet`, without the splash, and stays the framework's in the default look.
#[test]
fn only_quiet_draws_the_loading_screen() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app(&loaded(dir.path()), Some("morrowind"));
    let screen = app.world_mut().spawn((LoadingScreen::new(LoadingModel::default()), UiClass::new("sf-loading"))).id();
    let splash = app.world_mut().spawn((UiClass::new("sf-loading-backdrop"), Node::default(), ChildOf(screen))).id();
    for _ in 0..20 {
        app.update();
    }
    assert!(app.world().get::<UiStyleRoot>(screen).is_none());
    pick(&mut app, "quiet");
    until(&mut app, "the splash is out", |app| app.world().get::<Node>(splash).unwrap().display == Display::None);
    assert!(app.world().get::<BackgroundGradient>(screen).is_some());
}

/// 4.5:1 (WCAG AA) for every text on a window's plate over the brightest world, and for every ink on the page's darkest paper.
#[test]
fn quiet_text_reads_on_the_plate_and_on_the_page() {
    for theme in [&[SHEET][..], &[GOLDEN, SHEET]] {
        text_reads(theme);
    }
}

/// The same for the theme of these sheets, the first that names a token giving it.
fn text_reads(theme: &[&str]) {
    let mut sheets: Vec<String> = theme.iter().map(|path| mw_base::GAME.text(path)).collect();
    sheets.push(shipped_rules());
    let token = |name: &str| -> Vec<f64> {
        let of = |name: &str| sheets.iter().find_map(|s| s.lines().find_map(|l| l.trim().strip_prefix(&format!("{name}: ")).map(str::to_owned)));
        let mut line = of(name).unwrap_or_else(|| panic!("no {name}"));
        while let Some(other) = line.strip_prefix("var(").and_then(|l| l.strip_suffix(");")) {
            line = of(other).unwrap_or_else(|| panic!("no {other}"));
        }
        line.split(['(', ')']).nth(1).unwrap().split(',').map(|n| n.trim().parse().unwrap()).collect()
    };
    let luminance = |c: &[f64]| {
        let lin = |v: f64| if v / 255.0 <= 0.04045 { v / 255.0 / 12.92 } else { ((v / 255.0 + 0.055) / 1.055).powf(2.4) };
        0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2])
    };
    let ratio = |a: f64, b: f64| (a.max(b) + 0.05) / (a.min(b) + 0.05);
    let plate = token("--mw-panel");
    let over_white: Vec<f64> = plate[..3].iter().map(|c| c * plate[3] + 255.0 * (1.0 - plate[3])).collect();
    let on_plate = [
        "--mw-normal", "--mw-normal-over", "--mw-normal-pressed", "--mw-disabled", "--mw-header", "--mw-link", "--mw-link-over", "--mw-answer",
        "--mw-answer-over", "--mw-answer-pressed", "--mw-notify", "--mw-negative", "--quiet-accent",
    ];
    let on_page = ["--mw-journal-topic", "--mw-journal-link", "--mw-journal-link-over", "--mw-journal-link-pressed", "--page-heading", "--page-focus"];
    let page = token("--page-shade");
    let texts = on_plate.map(|n| (n, over_white.clone())).into_iter().chain(on_page.map(|n| (n, page.clone())));
    for (name, ground) in texts {
        let ratio = ratio(luminance(&token(name)), luminance(&ground));
        println!("{name}: {ratio:.2}");
        assert!(ratio >= 4.5, "{name}: {ratio:.2}");
    }
}

/// What a new player sees: golden, over every sheet of quiet, each list in its record's order, and none with a fault.
#[test]
fn golden_is_the_look_nobody_picked_over_all_sheets_of_quiet() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app(&loaded(dir.path()), None);
    assert_eq!(app.world().resource::<sf_ui_bevy::UiSettings>().theme.as_str(), "golden");
    let (registry, _) = UiRegistry::build(&mw_mods::base_record_db());
    let quiet = &registry.theme("quiet").unwrap().def;
    assert!(quiet.sheets.len() > 1, "{:?}", quiet.sheets);
    let css = app.world().resource::<sf_ui_css::UiCssState>().composed().unwrap().css.clone();
    let golden = &registry.theme("golden").unwrap().def;
    let sheets = [quiet, golden].into_iter().flat_map(|def| std::iter::once(&def.stylesheet).chain(&def.sheets));
    let frames = &registry.frames_for("default").unwrap().id;
    let places: Vec<_> = sheets.map(|path| css.find(&path.replace("{frames}", frames)).unwrap_or_else(|| panic!("{path} is not in\n{css}"))).collect();
    assert!(places.is_sorted(), "{css}");
    // The shared parts' sheet is the second: once it draws, the first was read too.
    let root = app.world_mut().query_filtered::<Entity, With<UiScreenRoot>>().single(app.world()).unwrap();
    let tip = part(&mut app, root, "sf-x sf-tip", false);
    until(&mut app, "the frames", |app| picture(app, tip).is_some());
    for _ in 0..20 {
        app.update();
    }
    let issues = &app.world().resource::<UiCssReport>().issues;
    assert!(issues.is_empty(), "{issues:?}");
}

/// The player reads its name in the list, from the shipped strings.
#[test]
fn quiet_is_offered_by_its_name() {
    let words = mw_base::GAME.text("l10n/en/bevyrrowind.ftl");
    let db = mw_mods::base_record_db();
    let (registry, conflicts) = UiRegistry::build(&db);
    assert!(conflicts.is_empty(), "{conflicts:?}");
    let quiet = registry.theme("quiet").expect("the record");
    assert!(words.lines().any(|l| l == format!("{} = Quiet", quiet.def.name)));
    let golden = registry.theme("golden").expect("the record");
    assert!(words.lines().any(|l| l == format!("{} = Golden", golden.def.name)));
    assert!(registry.theme_shows_focus("golden") && registry.theme_styles_loading("golden"));
    assert!(registry.theme_shows_focus("quiet") && registry.theme_styles_loading("quiet") && !registry.theme_styles_loading("morrowind"));
}

/// Golden: the data's frames in place of the thin lines, and with none in the data the lines of quiet stay. The focus is a strip with dark ink, also for
/// the words with a colour of their own, and it leaves nothing behind.
#[test]
fn golden_has_the_frames_and_a_strip_for_the_focus() {
    let dir = tempfile::tempdir().unwrap();
    for frames in [true, false] {
        let mut app = app(&if frames { loaded(dir.path()) } else { with_the_mod(dir.path()) }, Some("golden"));
        let root = app.world_mut().query_filtered::<Entity, With<UiScreenRoot>>().single(app.world()).unwrap();
        let parts = ["sf-x sf-window", "sf-x sf-box", "sf-x sf-tip", "sf-carry-key", "sf-x sf-framed"].map(|c| part(&mut app, root, c, c.contains("framed")));
        let lined = |app: &App, e: Entity| app.world().get::<Outline>(e).is_some_and(|o| o.width != Val::Px(0.0));
        until(&mut app, "the frames or the lines", |app| parts.iter().all(|e| picture(app, *e).is_some() == frames && lined(app, *e) != frames));
        let issues = &app.world().resource::<UiCssReport>().issues;
        assert!(issues.is_empty(), "{issues:?}");
    }

    let mut app = app(&loaded(dir.path()), Some("golden"));
    let root = app.world_mut().query_filtered::<Entity, With<UiScreenRoot>>().single(app.world()).unwrap();
    app.world_mut().resource_mut::<InputFocusVisible>().0 = true;
    let (gold, ink) = (Color::srgb_u8(202, 165, 96), Color::srgb_u8(10, 7, 4));
    let kinds = [
        "sf-list-row sf-row", "sf-list-row sf-row selected", "sf-sheet-row sf-row muted", "sf-options-tab sf-tab selected", "sf-pause-entry", "sf-dialogue-topic",
        "sf-x sf-framed", "sf-chargen-tab missing selected", "sf-chargen-option picked", "sf-keybinds-slot unbound", "sf-reader-next", "sf-journal-row selected",
    ];
    for kind in kinds {
        let button = part(&mut app, root, kind, true);
        let value = app.world_mut().spawn((UiClass::new("sf-row-value"), Node::default(), Text::new("7"), TextColor::default(), ChildOf(button))).id();
        until(&mut app, "the sheet", |app| app.world().get::<TextColor>(value).unwrap().0 != TextColor::default().0);
        let look = |app: &App| (text_color(app, button), app.world().get::<TextColor>(value).unwrap().0, app.world().get::<BackgroundGradient>(button).cloned());
        let same = |a: Color, b: Color| a.to_srgba().to_u8_array() == b.to_srgba().to_u8_array();
        let plain = look(&app);
        assert!(!same(plain.0, ink), "{kind}");
        app.world_mut().resource_mut::<InputFocus>().set(button, FocusCause::Navigated);
        (0..4).for_each(|_| app.update());
        let lit = look(&app);
        assert!(same(lit.0, ink) && same(lit.1, ink), "{kind}: {lit:?}");
        let Some(Gradient::Linear(strip)) = lit.2.as_ref().and_then(|g| g.0.first()) else { panic!("{kind}: no strip") };
        assert!(strip.stops.iter().all(|s| same(s.color, gold)), "{kind}: {strip:?}");
        app.world_mut().resource_mut::<InputFocus>().clear();
        (0..4).for_each(|_| app.update());
        assert_eq!(look(&app), plain, "{kind}: left again");
    }
}

/// A set that draws the strip itself: its picture and the ink that reads on it on what has the focus, and nothing of it is left after.
#[test]
fn a_frame_set_may_draw_the_strip() {
    let dir = tempfile::tempdir().unwrap();
    assert!(mw_base::GAME.text(GOLDEN).replace("\r\n", "\n").contains(&format!("{STRIP_ON} {{")), "the parts with a strip");
    let mut content = loaded(dir.path());
    let solid = |w: u32, h: u32, rgba: [u8; 4]| mw_bake::ui_frames::encode_png(&mw_bake::textures::Rgba8 { width: w, height: h, rgba: rgba.repeat((w * h) as usize) }).unwrap();
    let mut pieces = MemSource::new("made up");
    for (suffix, (w, h)) in mw_bake::ui_frames::PIECE_SUFFIXES.iter().zip([(2, 2), (64, 2), (2, 2), (2, 16), (2, 16), (2, 2), (64, 2), (2, 2)]) {
        pieces.insert(&format!("driftwood/menu_head_block{suffix}.png"), solid(w, h, [60, 50, 40, 255])).unwrap();
    }
    pieces.insert("driftwood/menu_head_block_middle.png", solid(64, 16, [60, 50, 40, 128])).unwrap();
    let set = crate::ui_frames::Pieces { id: SHOWN.into(), folder: "driftwood".into(), strip: true };
    let (layer, _) = crate::ui_frames::source(&Vfs::builder().mount(pieces).build(), &[set]);
    content.vfs = Arc::new(content.vfs.with_top_layer(Arc::new(layer)));
    let mut app = app(&content, Some("golden"));
    let root = app.world_mut().query_filtered::<Entity, With<UiScreenRoot>>().single(app.world()).unwrap();
    app.world_mut().resource_mut::<InputFocusVisible>().0 = true;
    for kind in ["sf-list-row sf-row", "sf-options-tab sf-tab selected"] {
        let button = part(&mut app, root, kind, true);
        until(&mut app, "the sheet", |app| text_color(app, button) != TextColor::default().0);
        let look = |app: &App| (text_color(app, button), picture(app, button));
        let plain = look(&app);
        assert_eq!(plain.1, None, "{kind}");
        app.world_mut().resource_mut::<InputFocus>().set(button, FocusCause::Navigated);
        until(&mut app, "the strip", |app| picture(app, button).is_some());
        let lit = look(&app);
        assert!(lit.1.as_deref().is_some_and(|p| p.replace('\\', "/").ends_with(&format!("frames/{SHOWN}/head_block.png"))), "{lit:?}");
        assert_eq!(lit.0.to_srgba().to_u8_array(), [243, 237, 221, 255], "{kind}: pale on a dark strip");
        let Some(Gradient::Linear(under)) = app.world().get::<BackgroundGradient>(button).and_then(|g| g.0.first()) else { panic!("{kind}") };
        assert!(under.stops.iter().all(|s| s.color.alpha() == 0.0), "{kind}: {under:?}");
        app.world_mut().resource_mut::<InputFocus>().clear();
        (0..4).for_each(|_| app.update());
        assert_eq!(look(&app), plain, "{kind}: left again");
    }
    let issues = &app.world().resource::<UiCssReport>().issues;
    assert!(issues.is_empty(), "{issues:?}");
}

/// A theme changes every screen by its tokens: no rule of a screen's sheet names a colour, only the token blocks do.
#[test]
fn no_screens_sheet_names_a_colour_of_its_own() {
    let (registry, _) = UiRegistry::build(&mw_mods::base_record_db());
    let quiet = &registry.theme("quiet").unwrap().def;
    for path in std::iter::once(&quiet.stylesheet).chain(&quiet.sheets).map(String::as_str).chain([GOLDEN]) {
        let sheet = mw_base::GAME.text(path);
        let plain: String = sheet.split("/*").map(|s| s.split_once("*/").map_or(s, |(_, after)| after)).collect();
        for rule in plain.split('}').filter_map(|r| r.split_once('{')).filter(|(on, _)| on.trim() != ":root") {
            let named = rule.1.split([' ', ',', ';', '(', ')', ':']).find(|w| ["rgb", "rgba", "hsl", "black", "white"].contains(w) || w.starts_with('#'));
            assert!(named.is_none(), "{path}: {} names {named:?}", rule.0.trim());
        }
    }
}
