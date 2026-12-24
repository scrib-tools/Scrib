//! The weather map in a running game (weather/patches.md "The weather map"): the world from above with its weather now or
//! some hours ahead ([`AHEAD`]), the player's mark, the host's towns, and under it the main weather, what drifts over the
//! player and what comes next. The picture is [`WeatherPicture`], the page's own; nothing is simulated here.
//!
//! A developer's panel in the lower left corner, off ([`ENABLED`]: the Features panel, a scene's panel, the console). Closed:
//! no node, no picture, no system runs. Open: a picture every [`INTERVAL`] while the clock goes on, at once when a value here
//! or the weather's records change, none while nothing does.

use bevy_app::{App, Plugin, Update};
use bevy_asset::{Assets, Handle, RenderAssetUsages};
use bevy_color::Color;
use bevy_ecs::prelude::*;
use bevy_image::Image;
use bevy_math::DVec2;
use bevy_render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy_text::{TextColor, TextFont};
use bevy_time::{Real, Time};
use bevy_ui::prelude::*;
use bevy_ui::widget::ImageNode;
use bevy_ui::{GlobalZIndex, PositionType};
use sf_records::RecordId;
use sf_sky_bevy::sf_ids::clock::hours_ms;
use sf_sky_bevy::{GameClock, SkyConfig};
use sf_tunables::{AnyDef, Category, Cost, Def, Effect, FeatureSwitch, Lifetime, Source, Unit, def};
use sf_tunables_bevy::TunablesAppExt;
use sf_weather::picture::WeatherPicture;
use sf_weather_bevy::{WeatherRecords, WeatherSystems, WorldWeather, WorldWeatherMap};

mod words;
#[cfg(test)]
mod tests;

pub use words::words;

/// `weather.map.enabled`: the panel.
pub const ENABLED: Def<bool> = def!(bool "weather.map.enabled" = false)
    .help("The weather map: the world from above with its weather, lower left")
    .source(Source::Reference("a developer's panel: closed until asked for"))
    .lifetime(Lifetime::Live);

/// The switch on the Features panel.
pub const SWITCH: FeatureSwitch = FeatureSwitch::new(&ENABLED)
    .label("Weather map")
    .category(Category::Debug)
    .effect(Effect::Skips)
    .cost(&[Cost::Cpu("sf_weathermap_bevy::paint")])
    .at(file!(), line!());

/// `weather.map.ahead_h`: how far after now the map shows the weather, game hours.
pub const AHEAD: Def<f32> = def!(float "weather.map.ahead_h" = 0.0)
    .range(0.0, 240.0)
    .help("Weather map: how many game hours from now it shows (0 = now)")
    .source(Source::Reference("identity: now"))
    .lifetime(Lifetime::Live);

/// `weather.map.next_h`: how far ahead the panel looks for what comes next over the player, game hours.
pub const NEXT: Def<f32> = def!(float "weather.map.next_h" = 48.0)
    .range(1.0, 240.0)
    .help("Weather map: how many game hours ahead it looks for the next rain, storm or fog over you")
    .source(Source::Guess)
    .lifetime(Lifetime::Live);

/// `weather.map.height_vh`: the picture's height, percent of the window's.
pub const HEIGHT: Def<f32> = def!(float "weather.map.height_vh" = 45.0)
    .range(10.0, 90.0)
    .help("Weather map: its height on the screen, percent of the window")
    .source(Source::Guess)
    .lifetime(Lifetime::Live);

/// `weather.map.interval_s`: real seconds between two pictures.
pub const INTERVAL: Def<f32> = def!(float "weather.map.interval_s" = 1.0)
    .range(0.0, 10.0)
    .unit(Unit::Seconds)
    .help("Weather map: real seconds between two pictures (0 = every frame)")
    .source(Source::Guess)
    .lifetime(Lifetime::Live);

/// This crate's tunables (the game catalog lists them).
pub const TUNABLES: &[&dyn AnyDef] = &[&ENABLED, &AHEAD, &NEXT, &HEIGHT, &INTERVAL];

/// The picture's longer side, pixels.
const LONGEST: u32 = 320; // tunables: const (a developer's picture; its cost is the points', not the pixels')
const FONT_PX: f32 = 13.0; // tunables: const (a developer's panel)
const NAME_PX: f32 = 11.0; // tunables: const (a developer's panel)
const BACK: Color = Color::srgba(0.02, 0.025, 0.03, 0.85); // tunables: const (a developer's panel)

/// The tunables as the panel reads them.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct WeatherMapSettings {
    pub enabled: bool,
    pub ahead_h: f32,
    pub next_h: f32,
    pub height_vh: f32,
    pub interval_s: f32,
}

impl Default for WeatherMapSettings {
    fn default() -> Self {
        Self {
            enabled: ENABLED.default_value(),
            ahead_h: AHEAD.default_value(),
            next_h: NEXT.default_value(),
            height_vh: HEIGHT.default_value(),
            interval_s: INTERVAL.default_value(),
        }
    }
}

/// What the host knows about its world.
#[derive(Resource, Clone)]
pub struct WeatherMapHost {
    /// Towns and the like, world X, Z.
    pub places: Vec<(String, DVec2)>,
    /// The names of main weathers and presets for people.
    pub name: fn(&RecordId) -> String,
}

impl Default for WeatherMapHost {
    fn default() -> Self {
        Self { places: Vec::new(), name: sf_weather::chart::plain_name }
    }
}

/// The panel. Beside [`sf_weather_bevy::WeatherPlugin`]; a host with towns or names of its own inserts [`WeatherMapHost`].
pub struct WeatherMapPlugin;

impl Plugin for WeatherMapPlugin {
    fn build(&self, app: &mut App) {
        let _bound = app.add_tunable(&ENABLED).bind_resource(|s: &mut WeatherMapSettings, v| s.enabled = v);
        let _bound = app.add_tunable(&AHEAD).bind_resource(|s: &mut WeatherMapSettings, v| s.ahead_h = v);
        let _bound = app.add_tunable(&NEXT).bind_resource(|s: &mut WeatherMapSettings, v| s.next_h = v);
        let _bound = app.add_tunable(&HEIGHT).bind_resource(|s: &mut WeatherMapSettings, v| s.height_vh = v);
        let _bound = app.add_tunable(&INTERVAL).bind_resource(|s: &mut WeatherMapSettings, v| s.interval_s = v);
        app.add_feature_switch(&SWITCH)
            .init_resource::<WeatherMapSettings>()
            .init_resource::<WeatherMapHost>()
            .add_systems(Update, close.run_if(resource_exists::<Panel>.and_then(closed)))
            .add_systems(
                Update,
                paint
                    .after(WeatherSystems::Evaluate)
                    .run_if(|s: Res<WeatherMapSettings>| s.enabled)
                    .run_if(resource_exists::<WorldWeatherMap>.and_then(resource_exists::<Assets<Image>>)),
            );
    }
}

fn closed(settings: Res<WeatherMapSettings>) -> bool {
    !settings.enabled
}

/// The open panel.
#[derive(Resource)]
struct Panel {
    root: Entity,
    frame: Entity,
    text: Entity,
    image: Handle<Image>,
    picture: WeatherPicture,
    /// What the last picture showed, and how long ago in real seconds.
    shown: Option<Moment>,
    since_s: f32,
}

/// All a picture depends on but the records and the settings, whose changes are asked for.
#[derive(Clone, Copy, PartialEq)]
struct Moment {
    now: f64,
    mark: Option<DVec2>,
}

#[allow(clippy::needless_pass_by_value)]
fn close(panel: Res<Panel>, mut images: ResMut<Assets<Image>>, mut commands: Commands) {
    commands.entity(panel.root).despawn();
    images.remove(&panel.image);
    commands.remove_resource::<Panel>();
}

/// Opens the panel over the map's world (anew when another world is under it) and paints when a picture is due.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)]
fn paint(
    (settings, host): (Res<WeatherMapSettings>, Res<WeatherMapHost>),
    (clock, config, real): (Res<GameClock>, Res<SkyConfig>, Res<Time<Real>>),
    (records, world, map): (Res<WeatherRecords>, Res<WorldWeather>, Res<WorldWeatherMap>),
    panel: Option<ResMut<Panel>>,
    mut images: ResMut<Assets<Image>>,
    mut nodes: Query<&mut Node>,
    mut texts: Query<&mut Text>,
    mut commands: Commands,
) {
    let Some(mut panel) = panel else {
        let opened = open(&settings, &host, &map, &mut images, &mut commands);
        commands.insert_resource(opened);
        return;
    };
    let panel = &mut *panel;
    if !panel.picture.shows(map.map.raster()) {
        // Another world: its panel opens in the next frame.
        commands.entity(panel.root).despawn();
        images.remove(&panel.image);
        commands.remove_resource::<Panel>();
        return;
    }
    panel.since_s += real.delta_secs();
    let moment = Moment { now: clock.now.hours(), mark: map.camera };
    let asked = settings.is_changed() || records.is_changed() || world.is_changed() || panel.shown.is_none();
    let due = panel.since_s >= settings.interval_s && panel.shown != Some(moment);
    if !(asked || due) {
        return;
    }
    (panel.shown, panel.since_s) = (Some(moment), 0.0);
    if settings.is_changed()
        && let Ok(mut node) = nodes.get_mut(panel.frame)
    {
        node.height = Val::Vh(settings.height_vh);
    }
    let mut then = *clock;
    then.skip(hours_ms(f64::from(settings.ahead_h)));
    let hour = config.sky_clock(&then).hour(&config.0.calendar);
    if let Some(mut image) = images.get_mut(&panel.image) {
        panel.picture.paint(&records.0, &world.0, then.now.hours(), hour, moment.mark, image.data.get_or_insert_default());
    }
    if let Ok(mut text) = texts.get_mut(panel.text) {
        let said = words(&records.0, &world.0, &map, (moment.now, then.now.hours()), hour, settings.next_h, host.name);
        if text.0 != said {
            text.0 = said;
        }
    }
}

/// Spawns the panel, still without weather.
#[allow(clippy::cast_precision_loss)]
fn open(settings: &WeatherMapSettings, host: &WeatherMapHost, map: &WorldWeatherMap, images: &mut Assets<Image>, commands: &mut Commands) -> Panel {
    let picture = WeatherPicture::new(map.map.raster(), LONGEST);
    let [w, h] = picture.size();
    let size = Extent3d { width: w, height: h, depth_or_array_layers: 1 };
    // Kept on the CPU too: the next picture goes into the same bytes.
    let image = images.add(Image::new_fill(size, TextureDimension::D2, &[0, 0, 0, 255], TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::default()));
    let root = commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(8.0),
                bottom: Val::Px(8.0),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(4.0),
                padding: UiRect::all(Val::Px(6.0)),
                ..Node::default()
            },
            BackgroundColor(BACK),
            GlobalZIndex(i32::MAX - 3),
        ))
        .id();
    let frame = commands
        .spawn((
            Node { height: Val::Vh(settings.height_vh), aspect_ratio: Some(w as f32 / h as f32), ..Node::default() },
            ImageNode::new(image.clone()),
            ChildOf(root),
        ))
        .id();
    for (name, at) in &host.places {
        let Some(at) = picture.place(*at) else { continue };
        commands.spawn((
            Text::new(name),
            TextFont::from_font_size(NAME_PX),
            TextColor(Color::WHITE),
            Node { position_type: PositionType::Absolute, left: Val::Percent(100.0 * at.x), top: Val::Percent(100.0 * at.y), ..Node::default() },
            ChildOf(frame),
        ));
    }
    let text = commands.spawn((Text::new(""), TextFont::from_font_size(FONT_PX), TextColor(Color::WHITE), ChildOf(root))).id();
    Panel { root, frame, text, image, picture, shown: None, since_s: 0.0 }
}
