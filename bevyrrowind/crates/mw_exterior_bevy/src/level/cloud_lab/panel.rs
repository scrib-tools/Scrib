//! The cloud lab's slider panel (WE-20; test-levels.md "Cloud lab"): cloudscape's own cloud controls
//! (github.com/Fishypants/cloudscape `index.html` @3bd765e1, `SCHEMA` :83-102, MIT) with its labels,
//! ranges and defaults, so the owner tunes our port against the web demo control by control.
//!
//! - **Rows write what the game reads:** the deck rows (coverage, type, base, thickness) edit the
//!   pinned deck (`WeatherOverrides::clouds`, the digit keys' path), Wind sets
//!   `WeatherOverrides::cloud_wind_mps`, every other row a `sky.clouds.*` tunable at the `Console`
//!   layer (never saved). Units are cloudscape's (km, its density); [`Row::scale`] converts.
//! - **Wind like the demo:** cloudscape moves its clouds `wind x 0.001 x dt x 25` km
//!   (`index.html`:1961), 25x its m/s label; the row shows both its number and our real m/s.
//! - **Bevy's headless [`Slider`]** (`bevy_ui_widgets`): we keep its value (a controlled widget,
//!   as the options screen does) and place the thumb. A value changed elsewhere (a digit key, the
//!   console) moves the slider; a drag is never pulled back by the tunable's one-frame delay
//!   ([`LabSlider::seen`]).
//! - **H** hides / shows it, **0** resets every row to cloudscape's defaults (the console layer
//!   peeled, deck 6, no wind). Shown (the start), it takes the mouse from gameplay through the menus'
//!   seam, as the F3 features panel does: `PlayerMode::paused` (else `mw_player_bevy::grab_cursor`
//!   grabs and hides the cursor every frame while the free camera flies) and the cursor freed once.
//!   Bevy's free camera keeps flying (keys) and looking (right mouse held).

use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};
use mw_game_core::player::PlayerMode;
use bevy_ui_widgets::{Slider, SliderOrientation, SliderPlugin, SliderRange, SliderStep, SliderThumb, SliderValue, TrackClick, ValueChange};
use sf_atmos_bevy::{AMBIENT_SCALE, CREASE, CURL_M, EROSION, EXTINCTION, FINE_AMOUNT, FINE_TILE, MID_AMOUNT, MID_TILE, ROUGHNESS, SHAPE_TILE, SHARPNESS, SUN_SCALE};
use sf_tunables_bevy::{PeelTunable, SetBy, SetTunable, Tunables, Value};
use sf_weather_bevy::WeatherOverrides;

/// cloudscape's wind: its clouds move 25x the m/s its slider shows (`index.html`:1961).
pub(super) const WIND_X: f32 = 25.0;

/// Where a row's value lives.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Target {
    Coverage,
    Type,
    /// km in the panel, metres in the deck.
    Base,
    Thickness,
    /// cloudscape's number; the override is x [`WIND_X`] m/s.
    Wind,
    Tunable(&'static str),
}

/// One slider: cloudscape's label, range, step and default, and the factor to our value.
#[derive(Clone, Copy, Debug)]
pub(super) struct Row {
    pub label: &'static str,
    pub min: f32,
    pub max: f32,
    pub step: f32,
    pub default: f32,
    pub target: Target,
    /// Our value = the slider's x this.
    pub scale: f32,
}

const fn row(label: &'static str, (min, max, step): (f32, f32, f32), default: f32, target: Target, scale: f32) -> Row {
    Row { label, min, max, step, default, target, scale }
}

/// cloudscape `SCHEMA` order and values (:83-102, its Clouds and Shape groups) plus Sunlight (:80).
/// Its Shape size goes to 20 km; ours stops at the 16 384 m world tile (`sky.clouds.noise.shape_tile_m`).
pub(super) const ROWS: [Row; 18] = [
    row("Coverage", (0.0, 1.0, 0.01), 0.51, Target::Coverage, 1.0),
    row("Type", (0.0, 1.0, 0.01), 1.0, Target::Type, 1.0),
    row("Density", (0.1, 3.0, 0.01), 0.19, Target::Tunable(EXTINCTION.name()), 0.045),
    row("Detail", (0.0, 1.0, 0.01), 0.45, Target::Tunable(EROSION.name()), 1.0),
    row("Base alt.", (0.6, 4.0, 0.05), 1.5, Target::Base, 1_000.0),
    row("Thickness", (0.5, 6.0, 0.05), 2.9, Target::Thickness, 1_000.0),
    row("Wind", (0.0, 80.0, 1.0), 0.0, Target::Wind, WIND_X),
    row("Sharpness", (0.0, 1.0, 0.01), 1.0, Target::Tunable(SHARPNESS.name()), 1.0),
    row("Turbulence", (0.0, 1.0, 0.01), 1.0, Target::Tunable(CURL_M.name()), 180.0),
    row("Ambient", (0.0, 2.0, 0.01), 2.0, Target::Tunable(AMBIENT_SCALE.name()), 1.0),
    row("Crease shade", (0.0, 1.0, 0.01), 0.8, Target::Tunable(CREASE.name()), 1.0),
    row("Sunlight", (0.0, 3.0, 0.01), 2.0, Target::Tunable(SUN_SCALE.name()), 1.0),
    row("Shape size", (2.0, 16.384, 0.1), 2.0, Target::Tunable(SHAPE_TILE.name()), 1_000.0),
    row("Mid size", (0.6, 8.0, 0.05), 1.85, Target::Tunable(MID_TILE.name()), 1_000.0),
    row("Mid amount", (0.0, 1.0, 0.01), 0.11, Target::Tunable(MID_AMOUNT.name()), 1.0),
    row("Fine size", (0.15, 3.0, 0.01), 0.42, Target::Tunable(FINE_TILE.name()), 1_000.0),
    row("Fine amount", (0.0, 1.0, 0.01), 0.78, Target::Tunable(FINE_AMOUNT.name()), 1.0),
    row("Roughness", (0.0, 1.0, 0.01), 1.0, Target::Tunable(ROUGHNESS.name()), 1.0),
];

impl Row {
    /// The slider value snapped to the row's step and range.
    pub fn snap(&self, v: f32) -> f32 {
        let snapped = self.min + ((v - self.min) / self.step).round() * self.step;
        snapped.clamp(self.min, self.max)
    }

    /// The value text beside the slider.
    pub fn text(&self, v: f32) -> String {
        match self.target {
            Target::Type => format!("{v:.2} {}", if v < 0.33 { "stratus" } else if v < 0.66 { "strato-cu" } else { "cumulus" }),
            Target::Base | Target::Thickness => format!("{v:.2} km"),
            Target::Wind => format!("{v:.0} = {:.0} m/s", v * WIND_X),
            Target::Tunable(_) if self.scale >= 1_000.0 => format!("{v:.2} km"),
            _ => format!("{v:.2}"),
        }
    }
}

/// On a row's slider entity.
#[derive(Component)]
struct LabSlider {
    row: usize,
    thumb: Entity,
    text: Entity,
    /// The source value (ours) the slider last showed or wrote.
    seen: Option<f32>,
}

#[derive(Component)]
struct PanelRoot;

/// Open or hidden, and what the panel took from gameplay while shown.
#[derive(Resource, Default)]
struct Panel {
    hidden: bool,
    /// `PlayerMode::paused` before the panel took the mouse; `Some` while it holds it.
    saved_paused: Option<bool>,
}

const THUMB_W: f32 = 10.0;

pub(super) fn add(app: &mut App) {
    if !app.is_plugin_added::<SliderPlugin>() {
        app.add_plugins(SliderPlugin);
    }
    app.init_resource::<Panel>()
        .add_systems(Startup, spawn)
        .add_systems(Update, (keys, sync, cursor).chain())
        .add_observer(on_change);
}

fn spawn(mut commands: Commands) {
    let root = commands
        .spawn((
            PanelRoot,
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(8.0),
                right: Val::Px(8.0),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(3.0),
                padding: UiRect::all(Val::Px(8.0)),
                ..Node::default()
            },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.6)),
        ))
        .id();
    commands.spawn((
        Text::new("Clouds (cloudscape's panel)  H hide  0 reset"),
        TextFont::from_font_size(13.0),
        TextColor(Color::srgb(0.75, 0.75, 0.7)),
        ChildOf(root),
    ));
    for (i, r) in ROWS.iter().enumerate() {
        let line = commands
            .spawn((Node { flex_direction: FlexDirection::Row, align_items: AlignItems::Center, column_gap: Val::Px(8.0), ..Node::default() }, ChildOf(root)))
            .id();
        commands.spawn((
            Text::new(r.label),
            TextFont::from_font_size(13.0),
            TextColor(Color::srgb(0.95, 0.95, 0.85)),
            Node { width: Val::Px(92.0), ..Node::default() },
            ChildOf(line),
        ));
        let range = SliderRange::new(r.min, r.max);
        let slider = commands
            .spawn((
                Slider { track_click: TrackClick::Snap, orientation: SliderOrientation::Horizontal },
                range,
                SliderStep(r.step),
                SliderValue(r.default),
                Node { width: Val::Px(180.0), height: Val::Px(10.0), ..Node::default() },
                BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.25)),
                ChildOf(line),
            ))
            .id();
        let travel = commands
            .spawn((
                Node { position_type: PositionType::Absolute, left: Val::Px(0.0), right: Val::Px(THUMB_W), top: Val::Px(0.0), bottom: Val::Px(0.0), ..Node::default() },
                ChildOf(slider),
            ))
            .id();
        let thumb = commands
            .spawn((
                SliderThumb,
                Node { position_type: PositionType::Absolute, left: thumb_left(range, r.default), top: Val::Px(-4.0), width: Val::Px(THUMB_W), height: Val::Px(18.0), ..Node::default() },
                BackgroundColor(Color::srgb(0.95, 0.95, 0.85)),
                ChildOf(travel),
            ))
            .id();
        let text = commands
            .spawn((
                Text::new(r.text(r.default)),
                TextFont::from_font_size(13.0),
                TextColor(Color::srgb(0.95, 0.95, 0.85)),
                Node { width: Val::Px(110.0), ..Node::default() },
                ChildOf(line),
            ))
            .id();
        commands.entity(slider).insert(LabSlider { row: i, thumb, text, seen: None });
    }
}

fn thumb_left(range: SliderRange, v: f32) -> Val {
    Val::Percent(range.thumb_position(v).clamp(0.0, 1.0) * 100.0)
}

/// Our value of a row now (deck metres, real m/s, the tunable), if it exists yet.
pub(super) fn source(row: &Row, overrides: &WeatherOverrides, tunables: Option<&Tunables>) -> Option<f32> {
    let deck = overrides.clouds.as_ref();
    match row.target {
        Target::Coverage => deck.map(|d| d.coverage),
        Target::Type => deck.map(|d| d.cloud_type),
        Target::Base => deck.map(|d| d.base),
        Target::Thickness => deck.map(|d| d.thickness),
        Target::Wind => Some(overrides.cloud_wind_mps.unwrap_or(0.0)),
        Target::Tunable(name) => {
            let t = tunables?;
            match t.var(t.id(name)?).value() {
                #[allow(clippy::cast_possible_truncation)]
                Value::Float(v) => Some(*v as f32),
                _ => None,
            }
        }
    }
}

/// Writes our value `v` of a row: the deck or the wind at once; a tunable row returns its message.
pub(super) fn write(row: &Row, v: f32, overrides: &mut WeatherOverrides) -> Option<SetTunable> {
    match row.target {
        Target::Wind => overrides.cloud_wind_mps = Some(v),
        Target::Tunable(name) => return Some(SetTunable::new(name, format!("{v}"), SetBy::Console).note("cloud lab panel")),
        deck => {
            if let Some(d) = overrides.clouds.as_mut() {
                match deck {
                    Target::Coverage => d.coverage = v,
                    Target::Type => d.cloud_type = v,
                    Target::Base => d.base = v,
                    Target::Thickness => d.thickness = v,
                    Target::Wind | Target::Tunable(_) => {}
                }
            }
        }
    }
    None
}

/// A drag or a track click: snap, show it, write it.
#[allow(clippy::needless_pass_by_value)] // observer parameters
fn on_change(
    change: On<ValueChange<f32>>,
    mut sliders: Query<&mut LabSlider>,
    mut overrides: ResMut<WeatherOverrides>,
    mut set: MessageWriter<SetTunable>,
    mut commands: Commands,
) {
    let Ok(mut s) = sliders.get_mut(change.source) else { return };
    let row = &ROWS[s.row];
    let v = row.snap(change.value);
    let ours = v * row.scale;
    if let Some(m) = write(row, ours, &mut overrides) {
        set.write(m);
    }
    s.seen = Some(ours);
    commands.entity(change.source).insert(SliderValue(v));
    info!("cloud-lab panel: {} = {}", row.label, row.text(v));
}

/// Moves each slider, thumb and value text to the source when the source changed elsewhere.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn sync(
    overrides: Res<WeatherOverrides>,
    tunables: Option<Res<Tunables>>,
    mut sliders: Query<(Entity, &mut LabSlider, &SliderValue, &SliderRange)>,
    mut nodes: Query<&mut Node, With<SliderThumb>>,
    mut texts: Query<&mut Text>,
    mut commands: Commands,
) {
    for (entity, mut s, value, range) in &mut sliders {
        let row = &ROWS[s.row];
        let mut shown = value.0;
        if let Some(src) = source(row, &overrides, tunables.as_deref())
            && s.seen.is_none_or(|seen| (seen - src).abs() > 1e-4 * row.scale.max(1.0))
        {
            s.seen = Some(src);
            shown = row.snap(src / row.scale);
            if (shown - value.0).abs() > 1e-6 {
                commands.entity(entity).insert(SliderValue(shown));
            }
        }
        if let Ok(mut node) = nodes.get_mut(s.thumb) {
            let left = thumb_left(*range, shown);
            if node.left != left {
                node.left = left;
            }
        }
        if let Ok(mut text) = texts.get_mut(s.text) {
            let t = row.text(shown);
            if text.0 != t {
                text.0 = t;
            }
        }
    }
}

/// H hides / shows; 0 resets to cloudscape's defaults.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn keys(
    input: Res<ButtonInput<KeyCode>>,
    mut panel: ResMut<Panel>,
    mut roots: Query<&mut Node, With<PanelRoot>>,
    mut overrides: ResMut<WeatherOverrides>,
    mut peel: MessageWriter<PeelTunable>,
) {
    if input.just_pressed(KeyCode::KeyH) {
        panel.hidden = !panel.hidden;
        for mut node in &mut roots {
            node.display = if panel.hidden { Display::None } else { Display::Flex };
        }
        info!("cloud-lab panel: {}", if panel.hidden { "hidden" } else { "shown" });
    }
    if input.just_pressed(KeyCode::Digit0) {
        for r in &ROWS {
            if let Target::Tunable(name) = r.target {
                peel.write(PeelTunable { name: name.to_owned(), layer: Some(SetBy::Console) });
            }
        }
        overrides.clouds = Some(super::cloudscape_deck());
        overrides.cloud_wind_mps = Some(0.0);
        info!("cloud-lab panel: reset to cloudscape's defaults");
    }
}

/// Shown: gameplay gives up the mouse (`PlayerMode::paused`) and the cursor is freed once (the
/// player's grab frees only on its own edge). Hidden: gameplay gets it back (the player grabs it
/// again on its edge).
fn cursor(mut panel: ResMut<Panel>, mode: Option<ResMut<PlayerMode>>, mut cursors: Query<&mut CursorOptions, With<PrimaryWindow>>) {
    let Some(mut mode) = mode else { return };
    if !panel.hidden && panel.saved_paused.is_none() {
        panel.saved_paused = Some(mode.paused);
        mode.paused = true;
        if let Ok(mut c) = cursors.single_mut() {
            c.visible = true;
            c.grab_mode = CursorGrabMode::None;
        }
    } else if panel.hidden
        && let Some(paused) = panel.saved_paused.take()
    {
        mode.paused = paused;
    }
}

#[cfg(test)]
mod tests {
    use super::{source, write, Row, Target, ROWS, WIND_X};
    use sf_atmos_bevy::{EXTINCTION, SHAPE_TILE};
    use sf_weather_bevy::WeatherOverrides;

    fn row(label: &str) -> &'static Row {
        ROWS.iter().find(|r| r.label == label).expect(label)
    }

    #[test]
    fn defaults_are_cloudscapes_and_our_tunable_defaults() {
        // cloudscape density 0.19 = our 0.00855 /m; Shape size 2.0 km ~ our 2 048 m tile.
        let d = row("Density");
        assert!((d.default * d.scale - EXTINCTION.default_value()).abs() < 1e-6);
        assert!(EXTINCTION.bounds().is_some_and(|(lo, hi)| d.min * d.scale >= lo && d.max * d.scale <= hi * 1.000_1), "slider inside the tunable range");
        let s = row("Shape size");
        assert!(s.max * s.scale <= SHAPE_TILE.bounds().map_or(f32::MAX, |r| r.1));
        for r in &ROWS {
            assert!(r.min < r.max && r.step > 0.0 && (r.min..=r.max).contains(&r.default), "{}", r.label);
            assert!((r.snap(r.default) - r.default).abs() < 1e-4, "{} default on its step grid", r.label);
        }
    }

    #[test]
    fn deck_and_wind_rows_write_the_overrides() {
        let mut o = WeatherOverrides { clouds: Some(super::super::cloudscape_deck()), ..WeatherOverrides::default() };
        let base = row("Base alt.");
        assert!(write(base, base.snap(2.0) * base.scale, &mut o).is_none());
        assert!(o.clouds.is_some_and(|d| (d.base - 2_000.0).abs() < 0.01));
        let wind = row("Wind");
        assert!(write(wind, 20.0 * wind.scale, &mut o).is_none());
        assert_eq!(o.cloud_wind_mps, Some(20.0 * WIND_X));
        assert_eq!(source(wind, &o, None), Some(500.0));
        assert_eq!(source(row("Coverage"), &o, None), Some(0.51));
        assert!(matches!(row("Detail").target, Target::Tunable(_)));
        assert_eq!(source(row("Detail"), &o, None), None, "no tunables store: no value");
        let m = write(row("Detail"), 0.3, &mut o).expect("a tunable row sends a message");
        assert_eq!((m.name.as_str(), m.value.as_str()), (sf_atmos_bevy::EROSION.name(), "0.3"));
    }

    #[test]
    fn wind_text_shows_both_units() {
        assert_eq!(row("Wind").text(20.0), "20 = 500 m/s");
        assert_eq!(row("Type").text(0.5), "0.50 strato-cu");
    }
}
