//! The kit's own look and timing (registered by `sf_scenekit_bevy`'s plugin, listed in a game's
//! tunables catalog). Colours are linear-ish sRGB triples, alpha apart.

use sf_tunables::{AnyDef, Def, Source, Unit, def};

/// `scenekit.toast_s`: how long a confirmation stays on screen.
pub const TOAST_S: Def<f32> = def!(float "scenekit.toast_s" = 3.0)
    .range(0.5, 30.0)
    .unit(Unit::Seconds)
    .help("Scene kit: seconds a change's confirmation toast stays bottom-centre")
    .source(Source::Guess);
/// `scenekit.panel_width_px`: the right-docked panel's width.
pub const PANEL_WIDTH_PX: Def<f32> = def!(float "scenekit.panel_width_px" = 340.0)
    .range(200.0, 1200.0)
    .unit(Unit::Pixels)
    .help("Scene kit: the panel's width (logical px)")
    .source(Source::Guess);
/// `scenekit.font_px`: the panel's, the line's and the toast's text size.
pub const FONT_PX: Def<f32> = def!(float "scenekit.font_px" = 14.0)
    .range(8.0, 40.0)
    .unit(Unit::Pixels)
    .help("Scene kit: text size of the panel, the scene line and the toast")
    .source(Source::Guess);
/// `scenekit.glyph_ratio`: mean glyph width over the font size, to fit the scene line on one line.
pub const GLYPH_RATIO: Def<f32> = def!(float "scenekit.glyph_ratio" = 0.6)
    .range(0.3, 1.0)
    .unit(Unit::Ratio)
    .help("Scene kit: mean glyph width / font size used to shorten the scene line to the window width")
    .source(Source::Guess);
/// `scenekit.open_key`: the chord that opens and closes the panel.
pub const OPEN_KEY: Def<&'static str> = def!(text "scenekit.open_key" = "ctrl+backspace")
    .help("Scene kit: the panel's open/close chord ([ctrl+][alt+][shift+]<key>: backspace, home, end, insert, delete, pageup, pagedown, f1..f12); the pad opens it with L3+R3")
    .source(Source::Industry("Unity Rendering Debugger: Ctrl+Backspace on keyboard, L3+R3 on a pad"));
/// `scenekit.color.bg`: the panel's, the line's and the toast's background.
pub const BG: Def<[f32; 3]> = def!(float3 "scenekit.color.bg" = [0.0, 0.0, 0.0])
    .range([0.0, 0.0, 0.0], [1.0, 1.0, 1.0])
    .help("Scene kit: background colour (sRGB)")
    .source(Source::Guess);
/// `scenekit.bg_alpha`: the background's opacity.
pub const BG_ALPHA: Def<f32> = def!(float "scenekit.bg_alpha" = 0.72)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Scene kit: background opacity")
    .source(Source::Guess);
/// `scenekit.color.text`: labels and values.
pub const TEXT: Def<[f32; 3]> = def!(float3 "scenekit.color.text" = [0.95, 0.95, 0.85])
    .range([0.0, 0.0, 0.0], [1.0, 1.0, 1.0])
    .help("Scene kit: text colour (sRGB)")
    .source(Source::Guess);
/// `scenekit.color.dim`: hints, the inactive tabs and options.
pub const DIM: Def<[f32; 3]> = def!(float3 "scenekit.color.dim" = [0.62, 0.62, 0.58])
    .range([0.0, 0.0, 0.0], [1.0, 1.0, 1.0])
    .help("Scene kit: dimmed text colour (sRGB)")
    .source(Source::Guess);
/// `scenekit.color.accent`: the live option, an ON switch, the active tab and the focused row.
pub const ACCENT: Def<[f32; 3]> = def!(float3 "scenekit.color.accent" = [0.45, 0.85, 0.45])
    .range([0.0, 0.0, 0.0], [1.0, 1.0, 1.0])
    .help("Scene kit: accent colour of what is live or focused (sRGB)")
    .source(Source::Guess);
/// `scenekit.color.button`: a button's face.
pub const BUTTON: Def<[f32; 3]> = def!(float3 "scenekit.color.button" = [0.22, 0.22, 0.25])
    .range([0.0, 0.0, 0.0], [1.0, 1.0, 1.0])
    .help("Scene kit: button face colour (sRGB)")
    .source(Source::Guess);

/// Every kit tunable.
pub const TUNABLES: &[&dyn AnyDef] = &[&TOAST_S, &PANEL_WIDTH_PX, &FONT_PX, &GLYPH_RATIO, &OPEN_KEY, &BG, &BG_ALPHA, &TEXT, &DIM, &ACCENT, &BUTTON];
