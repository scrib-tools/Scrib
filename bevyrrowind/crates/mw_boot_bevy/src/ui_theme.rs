//! The Morrowind UI theme (ROADMAP 2.2 U3): a `ui.theme` record (`base/records/ui_themes.ron`)
//! plus its stylesheet, served by the builtin mod's VFS layer like any mod's content (hard rule 3), restyling the stock
//! `sf_ui_screens` screens through `sf_ui_css` with no code in them.
//!
//! - **Palette**: Morrowind.ini `[FontColor]` (`color_normal`, `color_link`, `color_answer`, ...)
//!   as CSS custom properties `--mw-normal`, `--mw-link`, `--mw-answer`, ... generated at mount
//!   from the install's ini, vanilla values where a key is missing ([`VANILLA_COLORS`]).
//! - **Textures**: the journal book is the BSA's `textures/tx_menubook.dds`. Morrowind's frames
//!   (`menu_thick_border_*`, `menu_button_frame_*`) are eight separate pieces, packed into one
//!   image each at start by [`crate::ui_frames`] (`.mw-frame-*` classes, imported first); the
//!   screens draw bronze CSS borders until they take those classes (look pass L1b).
//! - **Font**: `OpenMW`'s Mystic Cards (SIL OFL 1.1, derived from Isak Larborn's Pelagiad), a
//!   TrueType lookalike of Morrowind's "Magic Cards" bitmap font, shipped unmodified with its
//!   licence next to it (`ui/morrowind/fonts/`).

use std::fmt::Write as _;
use std::sync::Arc;

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use bevy_log::warn;
use mw_install::MorrowindIni;
use sf_records::RecordDb;
use sf_ui::UiRegistry;
use sf_ui_bevy::UiRegistryRes;
use sf_ui_css::{UiCssPlugin, UiCssSheets, UiCssSourcePlugin, UiCssSystems};
use sf_ui_screens::ThemePlugin;
use sf_vfs::{MemSource, Vfs};

/// The game theme's stylesheet, made here with the install's colours (a further theme's sheet is just a file under
/// `base/ui/themes/`, which is mounted with the base folder), as its record in `base/records/ui_themes.ron` names it.
pub const STYLESHEET: &str = "ui/themes/morrowind/theme.css";
/// The font, beside the sheet.
const FONT: &str = "ui/themes/morrowind/MysticCards.ttf";
const FONT_LICENSE: &str = "ui/themes/morrowind/MysticCardsFontLicense.txt";

/// Vanilla Morrowind.ini `[FontColor]` (GOTY install), the fallback for each missing key.
pub const VANILLA_COLORS: &[(&str, [u8; 3])] = &[
    ("color_normal", [202, 165, 96]),
    ("color_normal_over", [223, 201, 159]),
    ("color_normal_pressed", [243, 237, 221]),
    ("color_active", [96, 112, 202]),
    ("color_active_over", [159, 169, 223]),
    ("color_active_pressed", [223, 226, 244]),
    ("color_disabled", [179, 168, 135]),
    ("color_disabled_over", [223, 201, 159]),
    ("color_disabled_pressed", [243, 237, 221]),
    ("color_link", [112, 126, 207]),
    ("color_link_over", [143, 155, 218]),
    ("color_link_pressed", [175, 184, 228]),
    ("color_journal_link", [37, 49, 112]),
    ("color_journal_link_over", [58, 77, 175]),
    ("color_journal_link_pressed", [112, 126, 207]),
    ("color_journal_topic", [0, 0, 0]),
    ("color_journal_topic_over", [58, 77, 175]),
    ("color_journal_topic_pressed", [112, 126, 207]),
    ("color_answer", [150, 50, 30]),
    ("color_answer_over", [223, 201, 159]),
    ("color_answer_pressed", [243, 237, 221]),
    ("color_header", [223, 201, 159]),
    ("color_notify", [223, 201, 159]),
    ("color_background", [0, 0, 0]),
    ("color_focus", [80, 80, 80]),
    ("color_health", [200, 60, 30]),
    ("color_magic", [53, 69, 159]),
    ("color_fatigue", [0, 150, 60]),
    ("color_misc", [0, 205, 205]),
    ("color_positive", [223, 201, 159]),
    ("color_negative", [200, 60, 30]),
    ("color_count", [223, 201, 159]),
];

/// `r,g,b` (each 0-255) as written in Morrowind.ini.
fn parse_rgb(value: &str) -> Option<[u8; 3]> {
    let mut parts = value.split(',').map(|p| p.trim().parse::<u8>().ok());
    let rgb = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(rgb)
}

/// The `:root` token block: `--mw-normal-over: rgb(223, 201, 159);` per `[FontColor]` key.
pub fn tokens(ini: Option<&MorrowindIni>) -> String {
    let mut css = String::from(":root {\n");
    for (key, vanilla) in VANILLA_COLORS {
        let [r, g, b] = ini.and_then(|i| i.get("FontColor", key)).and_then(parse_rgb).unwrap_or(*vanilla);
        let name = key.trim_start_matches("color_").replace('_', "-");
        let _ = writeln!(css, "    --mw-{name}: rgb({r}, {g}, {b});");
    }
    css.push_str("}\n\n");
    css
}

/// The sheet's first line: the packed menu frames' classes ([`crate::ui_frames`], a top layer
/// mounted at start; the builtin mod serves an empty sheet under it so the import always resolves).
const FRAMES_IMPORT: &str = "@import url(\"sf_ui_content://ui/themes/morrowind/frames.css\");\n";

/// The shipped rules below the token block, `bevyrrowind/base/ui/morrowind/theme.css` (read when the layer is built at start).
pub const RULES_PATH: &str = "ui/morrowind/theme.css";

/// [`RULES_PATH`]'s text.
///
/// # Panics
/// The game's base folder or the file is missing.
pub fn shipped_rules() -> String {
    mw_base::GAME.text(RULES_PATH)
}

/// The builtin mod's theme layer: the stylesheet (the frames import, tokens from `ini`, then the
/// shipped rules), an empty frames sheet, the font and its licence.
pub fn source(ini: Option<&MorrowindIni>) -> MemSource {
    let sheet = String::from(FRAMES_IMPORT) + &tokens(ini) + &shipped_rules();
    MemSource::new("builtin:mw_ui_theme")
        .with(STYLESHEET, sheet)
        .with(crate::ui_frames::FRAMES_CSS, "/* Menu frames: generated at start (mw_boot_bevy::ui_frames). */\n")
        .with(crate::ui_frames::GOLDEN_CSS, "/* Menu frames: generated at start (mw_boot_bevy::ui_frames). */\n")
        .with(FONT, include_bytes!("../ui/morrowind/fonts/MysticCards.ttf").as_slice())
        .with(FONT_LICENSE, include_str!("../ui/morrowind/fonts/MysticCardsFontLicense.txt"))
}

/// Before `DefaultPlugins`: the content source the composed sheet imports from (the game VFS;
/// not watched: sheet hot reload needs the watched source shared, TODO).
pub fn add_source(app: &mut App, vfs: Arc<Vfs>) {
    app.add_plugins(UiCssSourcePlugin::new(sf_vfs::bevy::asset_source(vfs)));
}

/// After `SfUiPlugin` and the game's registry: styling on, with the themes and presets of `db` (every loaded mod's, the later
/// wins), the style sheets of the mods and the player's theme (`ui.theme.active`; the game's own is an `sf.tunable` record).
///
/// `ThemeDef::fonts` reaches nothing: books and notes measure their pages with `RichTextTheme`, whose font is not the
/// theme's today, so setting it would change every page of the default look.
pub fn add(app: &mut App, db: &RecordDb) {
    if !app.world().contains_resource::<sf_ui_css::UiCssRootDir>() {
        warn!("ui theme off: no CSS content source (ui_theme::add_source before DefaultPlugins)");
        return;
    }
    app.add_plugins((UiCssPlugin, ThemePlugin));
    app.world_mut().resource_mut::<UiCssSheets>().mods = crate::mods::ui_sheets();
    app.world_mut().resource_mut::<UiRegistryRes>().0.set_looks(looks(db));
    app.add_systems(Update, live_looks.before(UiCssSystems));
}

/// The looks (`ui.theme`, `ui.preset`) of `db`; what is wrong with them is said here, once.
fn looks(db: &RecordDb) -> UiRegistry {
    let (looks, conflicts) = UiRegistry::build(db);
    for conflict in conflicts {
        warn!("ui looks: {conflict}");
    }
    looks
}

/// The looks again after a saved record file (dev builds).
fn live_looks(live: Option<Res<crate::hot_reload::LiveRecords>>, mut registry: ResMut<UiRegistryRes>) {
    if let Some(live) = live.filter(DetectChanges::is_changed) {
        registry.0.set_looks(looks(&live.0));
    }
}

#[cfg(test)]
#[path = "ui_theme_mod_tests.rs"]
mod mod_tests;

#[cfg(test)]
#[path = "hud_part_mod_tests.rs"]
mod hud_part_mod_tests;

#[cfg(test)]
#[path = "modding_page_tests.rs"]
mod modding_page_tests;

#[cfg(test)]
#[path = "ui_theme_quiet_tests.rs"]
mod quiet_tests;

#[cfg(test)]
#[path = "ui_theme_book_tests.rs"]
mod book_tests;

#[cfg(test)]
#[path = "ui_theme_sizes_tests.rs"]
mod sizes_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_take_the_ini_and_fall_back_to_vanilla() {
        let ini = MorrowindIni::parse(b"[FontColor]\r\ncolor_normal=1,2,3\r\ncolor_link=bad\r\n");
        let css = tokens(Some(&ini));
        assert!(css.contains("--mw-normal: rgb(1, 2, 3);"), "{css}");
        assert!(css.contains("--mw-link: rgb(112, 126, 207);"), "malformed falls back: {css}");
        assert!(css.contains("--mw-journal-link-over: rgb(58, 77, 175);"));
        assert_eq!(tokens(None).matches("--mw-").count(), VANILLA_COLORS.len());
    }

    /// The main menu's text on its scrim, over the brightest picture there can be: 4.5:1 (WCAG AA), lit and quiet.
    #[test]
    fn menu_text_reads_on_the_scrim() {
        let sheet = shipped_rules();
        let token = |name: &str| -> Vec<f64> {
            let line = sheet.lines().find(|l| l.trim_start().starts_with(&format!("{name}: rgb"))).unwrap_or_else(|| panic!("no {name}"));
            let inside = line.split(['(', ')']).nth(1).expect("a colour");
            inside.split(',').map(|n| n.trim().parse().expect("a number")).collect()
        };
        let luminance = |c: &[f64]| {
            let lin = |v: f64| if v / 255.0 <= 0.04045 { v / 255.0 / 12.92 } else { ((v / 255.0 + 0.055) / 1.055).powf(2.4) };
            0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2])
        };
        let scrim = token("--menu-scrim");
        let over_white: Vec<f64> = scrim[..3].iter().map(|c| c * scrim[3] + 255.0 * (1.0 - scrim[3])).collect();
        for name in ["--menu-quiet", "--menu-focus"] {
            let ratio = (luminance(&token(name)) + 0.05) / (luminance(&over_white) + 0.05);
            assert!(ratio >= 4.5, "{name}: {ratio:.2}");
        }
    }

    /// Windows, boxes and framed buttons are styled by role (the frame art comes from
    /// frames.css); the bronze CSS borders they replaced are gone.
    #[test]
    fn sheet_styles_roles_not_bronze_borders() {
        let sheet = &shipped_rules();
        for role in [".sf-window {", ".sf-box {", ".sf-framed,"] {
            assert!(sheet.contains(role), "no {role} rule");
        }
        assert!(!sheet.contains("var(--mw-frame)"), "thick bronze border left");
        assert!(!sheet.contains("--mw-frame:"), "bronze token left");
        // Only the HUD bars keep a CSS border in the game's colours (not role-tagged yet); the quiet style's borders
        // (focus square, slot mark) take its own tokens (inventory.md "Style"), and the marks drawn on the map's paper (pins,
        // ring) its ink.
        assert_eq!(sheet.matches("border-color: var(--mw-").count(), 1, "a frame colour outside the HUD");
        let quiet = sheet.matches("border-color: var(--quiet-").count();
        let map = sheet.matches("border-color: var(--map-ink)").count();
        assert_eq!(sheet.matches("border-color:").count(), 1 + quiet + map, "a border of no style");
        let frames: Vec<_> = crate::ui_frames::FRAME_SETS.iter().flat_map(|s| s.roles).collect();
        for role in [".sf-window", ".sf-box", ".sf-framed"] {
            assert!(frames.contains(&&role), "no frame draws {role}");
        }
    }

    /// A row that cannot be picked is grey (BG-131): its rule comes after every other `.sf-button` rule. A question over a
    /// menu's rows is opaque (BG-389).
    #[test]
    fn dead_rows_are_grey_and_questions_opaque() {
        let sheet = &shipped_rules();
        let dead = sheet.find(".sf-button.disabled {").expect("a rule for dead rows");
        assert!(!sheet[dead + 1..].contains("\n.sf-button"), "a later button rule wins over it");
        let opaque = sheet.split('}').find(|r| r.contains(".sf-dialogue-submenu-panel")).expect("the opaque popups");
        for question in [".sf-question", ".sf-main-menu-confirm", ".sf-options-confirm", ".sf-pause-confirm", ".sf-saveload-confirm", ".sf-service-confirm"] {
            assert!(opaque.contains(question), "{question} shows the rows behind it");
        }
        assert!(opaque.contains("background-color: rgb(0, 0, 0)"));
    }

    /// BG-427: with the real theme sheet, its real font and the framework's folder, no sign of the shipped strings (and none of
    /// `EXTRA`, written in code) is a box. Real text layout; glyph 0 is the box.
    #[test]
    fn no_shipped_sign_is_a_box_in_the_theme_font() {
        use bevy::picking::{InteractionPlugin, PickingPlugin};
        use bevy::prelude::*;
        use bevy::text::{ComputedTextBlock, FontSource, TextPlugin};
        use bevy::ui::UiPlugin;

        /// Signs the screens write in code: the save list's dot, arrows, ticks.
        const EXTRA: &str = "1 p.m. \u{b7} Played 2 min \u{2192} \u{25b2} \u{2022} \u{2713}";
        let words = mw_base::GAME.text("l10n/en/bevyrrowind.ftl");
        let signs: std::collections::BTreeSet<char> = words.lines().filter(|l| !l.starts_with('#')).flat_map(str::chars).filter(|c| !c.is_ascii()).collect();
        let line = format!("{EXTRA}{}", signs.into_iter().collect::<String>());

        let framework = sf_base::FRAMEWORK.dir().unwrap();
        let vfs = Vfs::builder().mount(sf_vfs::DirSource::scan("framework", framework).unwrap()).mount(source(None)).build();
        let mut app = App::new();
        add_source(&mut app, Arc::new(vfs));
        app.add_plugins((MinimalPlugins, AssetPlugin::default(), WindowPlugin::default(), ImagePlugin::default()))
            .add_plugins((bevy::image::TextureAtlasPlugin, TextPlugin, bevy::input::InputPlugin))
            .add_plugins((PickingPlugin, InteractionPlugin, UiPlugin, UiCssPlugin))
            .init_resource::<ManualTextureViews>()
            .init_resource::<bevy::input_focus::InputFocus>()
            .init_resource::<bevy::input_focus::InputFocusVisible>()
            .insert_resource(UiCssSheets { framework: vec![STYLESHEET.to_owned()], ..Default::default() });
        app.finish();
        let label = app.world_mut().spawn((Text::new(line.clone()), Node::default())).id();
        app.world_mut().spawn((sf_ui_bevy::UiScreenRoot("menu".into()), Node::default())).add_child(label);
        // (in the theme's font, letters, boxes)
        let drawn = |app: &App| {
            let world = app.world();
            let themed = world.get::<TextFont>(label).unwrap().font != FontSource::default();
            let block = world.get::<ComputedTextBlock>(label).unwrap().buffer();
            let runs = block.lines().flat_map(|l| l.runs().collect::<Vec<_>>());
            let ids: Vec<u32> = runs.flat_map(|r| r.clusters().flat_map(|c| c.glyphs().map(|g| g.id).collect::<Vec<_>>()).collect::<Vec<_>>()).collect();
            (themed, ids.len(), ids.iter().filter(|id| **id == 0).count())
        };
        for _ in 0..1000 {
            app.update();
            if matches!(drawn(&app), (true, 1.., 0)) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("(themed, letters, boxes) {:?} of {line}", drawn(&app));
    }
}
