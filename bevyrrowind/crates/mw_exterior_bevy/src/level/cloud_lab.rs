//! The cloud lab (`levels/cloud-lab.ron`, test-levels.md "Cloud lab"; weather/clouds.md CL-1..CL-7, visual checks WE-20
//! and WE-22): an 8 km plate with marker towers under the live clouds, and one panel (`levels/cloud-lab.kit.ron`), no lab
//! keys (CONTRIBUTING: test scenes are driven from a panel).
//!
//! One source of truth: the weather book. Everything on screen is the picked weather exactly as the game shows it.
//!
//! - **Weather tab.** A button per weather of the loaded book ([`KitAppExt::kit_options`], so a new weather is a new button;
//!   a pick forces it on every climate at once), the genus and the sliders. The sliders ARE that weather's own values from
//!   `weather/clouds.ron` (coverage, base, thickness, density, wetness, cirrus, wind speed at cloud height): moving one edits
//!   that weather in the live book (no pin, no override), its button then says "(edited)". Edits stay per weather. "Reset
//!   this weather" restores the file's values; "Save to clouds.ron" writes every edited weather's changed values into its
//!   patch row ([`file_edit`]: text edit, comments kept), after which the hot reload sees no change.
//! - **All weathers tab.** The `sky.clouds.*` look tunables every weather shares (Console layer, never saved; the tab's
//!   reset peels them).
//! - **Looks.** Named sets of those tunables from `levels/cloud-lab.looks.toml`, a button each ("Look"): a pick writes its
//!   values at the Console layer, so the sliders show them, and peels what only the other looks set.
//! - **Scene tab.** Sky shafts and the hour: scene controls, not weather.
//! - One line on screen: the weather, its genus, "edited" when it is.
//! - Rain and snow: no precipitation shows in this lab; the level sets no surface weather, so only the clouds are tested.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::Arc;

use bevy::prelude::*;
use mw_environment_bevy::weather::{force_everywhere, hold_everywhere};
use sf_records::{file_edit, RecordId};
use sf_scenekit_bevy::sf_scenekit::KitValue;
use sf_scenekit_bevy::{KitAppExt, set_open};
use sf_sky_bevy::sf_ids::clock::MS_PER_HOUR;
use sf_sky_bevy::GameClock;
use sf_tunables_bevy::{PeelTunable, SetBy, SetTunable};
use sf_weather_bevy::sf_weather::{CloudTerms, PresetIx};
use sf_weather_bevy::{WeatherRecords, WorldWeatherMap};

/// The level this module drives.
pub const LEVEL: &str = "cloud-lab";

/// The lab opens on this weather.
const START: mw_weather::WeatherType = mw_weather::WeatherType::Cloudy;

/// The kit's weather and genus choices and their option providers.
const WEATHER: &str = "lab-weather";
const WEATHERS: &str = "lab-weathers";
const GENUS: &str = "lab-genus";
const GENERA: &str = "lab-genera";
const LOOK: &str = "lab-look";
const LOOKS: &str = "lab-looks";

/// The looks' file in the game's base folder.
const LOOKS_FILE: &str = "levels/cloud-lab.looks.toml";

/// One named set of cloud tunables.
#[derive(serde::Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
struct Look {
    name: String,
    #[serde(default)]
    set: BTreeMap<String, String>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct LooksFile {
    look: Vec<Look>,
}

/// The looks on offer, the one last picked and the text they were read from.
#[derive(Resource, Default)]
struct Looks {
    offered: Vec<Look>,
    picked: Option<usize>,
    text: String,
}

impl Looks {
    /// Takes the file's text; a broken file keeps the looks there were.
    fn read(&mut self, text: String) {
        if text == self.text {
            return;
        }
        match toml::from_str::<LooksFile>(&text) {
            Ok(f) => {
                self.offered = f.look;
                self.picked = self.picked.filter(|i| *i < self.offered.len());
            }
            Err(e) => warn!("cloud-lab: {LOOKS_FILE}: {e}"),
        }
        self.text = text;
    }
}

fn read_looks(mut looks: ResMut<Looks>) {
    looks.read(mw_base::GAME.text(LOOKS_FILE));
}

/// Puts look `i` on the sliders.
fn pick_look(world: &mut World, i: usize) -> String {
    let looks = world.resource::<Looks>().offered.clone();
    let Some(look) = looks.get(i) else { return "no such look".to_owned() };
    for name in looks.iter().flat_map(|l| l.set.keys()).filter(|n| !look.set.contains_key(*n)).collect::<BTreeSet<_>>() {
        world.write_message(PeelTunable { name: name.clone(), layer: Some(SetBy::Console) });
    }
    for (name, value) in &look.set {
        world.write_message(SetTunable::new(name, value, SetBy::Console));
    }
    world.resource_mut::<Looks>().picked = Some(i);
    format!("look: {}", look.name)
}

/// One slider of the Weather tab: its action, the record key it writes into `clouds.ron`, and how it reads and writes the
/// weather's cloud terms.
struct DeckRow {
    action: &'static str,
    key: &'static str,
    get: fn(&CloudTerms) -> f32,
    set: fn(&mut CloudTerms, f32),
}

/// The Weather tab's sliders.
const DECK: [DeckRow; 7] = [
    DeckRow { action: "lab-coverage", key: "clouds.coverage", get: |c| c.coverage, set: |c, v| c.coverage = v },
    DeckRow { action: "lab-base", key: "clouds.base", get: |c| c.base, set: |c, v| c.base = v },
    DeckRow { action: "lab-thickness", key: "clouds.thickness", get: |c| c.thickness, set: |c, v| c.thickness = v },
    DeckRow { action: "lab-density", key: "clouds.density", get: |c| c.density, set: |c, v| c.density = v },
    DeckRow { action: "lab-wetness", key: "clouds.wetness", get: |c| c.wetness, set: |c, v| c.wetness = v },
    DeckRow { action: "lab-cirrus", key: "clouds.cirrus", get: |c| c.cirrus, set: |c, v| c.cirrus = v },
    DeckRow { action: "lab-wind", key: "clouds.speed", get: |c| c.speed, set: |c, v| c.speed = v },
];

/// Every action the kit names (the lab's test checks the kit binds exactly these).
pub const ACTIONS: [&str; 14] = [
    WEATHER, GENUS, LOOK, "lab-reset", "lab-save", "lab-live", "lab-hour", "lab-coverage", "lab-base", "lab-thickness", "lab-density",
    "lab-wetness", "lab-cirrus", "lab-wind",
];

#[derive(Component)]
struct LabLine;

/// What is picked, the file's values to reset to, and what the line last showed.
#[derive(Resource)]
struct CloudLab {
    /// The picked weather's preset record.
    pick: Option<RecordId>,
    started: bool,
    shown: Option<String>,
    /// Each weather's cloud terms as the loaded records give them (reset target, "edited" reference).
    baseline: Vec<(RecordId, CloudTerms)>,
    /// The book `baseline` was taken from or last edited (address): another one is a records reload, which discards edits.
    seen: usize,
    /// `weather/clouds.ron` on disk (where Save writes); `None` when the base folder is not on disk.
    file: Option<PathBuf>,
}

impl CloudLab {
    fn new(file: Option<PathBuf>) -> Self {
        Self { pick: None, started: false, shown: None, baseline: Vec::new(), seen: 0, file }
    }
}

pub fn add(app: &mut App) {
    app.insert_resource(CloudLab::new(mw_base::GAME.dir().ok().map(|d| d.join(mw_weather::CLOUD_RECORDS))))
        .add_systems(Startup, spawn_line)
        .add_systems(Update, read_looks.run_if(bevy::time::common_conditions::on_timer(std::time::Duration::from_secs(1))))
        .add_systems(Update, (track, start, hold, line).chain());
    register(app);
}

fn address(book: &Arc<sf_weather_bevy::sf_weather::WeatherBook>) -> usize {
    Arc::as_ptr(book) as usize
}

/// A book that is not the one the lab edited last is a records reload (or the first look): its values are the new baseline.
fn track(world: &mut World) {
    let Some(book) = world.get_resource::<WeatherRecords>().map(|r| r.0.clone()) else { return };
    if world.resource::<CloudLab>().seen == address(&book) {
        return;
    }
    let baseline = book.preset_genera().into_iter().filter_map(|(id, _)| Some((id.clone(), book.clouds(book.preset(&id)?).clone()))).collect();
    let mut lab = world.resource_mut::<CloudLab>();
    lab.baseline = baseline;
    lab.seen = address(&book);
}

/// The kit's actions and its option providers.
fn register(app: &mut App) {
    let mut looks = Looks::default();
    looks.read(mw_base::GAME.text(LOOKS_FILE));
    app.insert_resource(looks);
    app.kit_options(LOOKS, |world| world.get_resource::<Looks>().map(|l| l.offered.iter().map(|l| l.name.clone()).collect()).unwrap_or_default())
        .kit_value(LOOK, |world| world.get_resource::<Looks>()?.picked.map(KitValue::Index))
        .kit_action(LOOK, |world, value| match value {
            Some(KitValue::Index(i)) => pick_look(world, i),
            _ => "pick a look".to_owned(),
        });
    app.kit_options(WEATHERS, weather_options)
        .kit_options(GENERA, genus_options)
        .kit_value(WEATHER, |world| {
            let pick = world.get_resource::<CloudLab>()?.pick.clone()?;
            presets(world).iter().position(|(p, _)| *p == pick).map(KitValue::Index)
        })
        .kit_action(WEATHER, |world, value| match value {
            Some(KitValue::Index(i)) => pick(world, i),
            _ => "pick a weather".to_owned(),
        })
        .kit_value(GENUS, |world| {
            let genus = picked_clouds(world)?.genus?;
            genera(world).iter().position(|g| *g == genus).map(KitValue::Index)
        })
        .kit_action(GENUS, |world, value| {
            let Some(KitValue::Index(i)) = value else { return String::new() };
            let Some(genus) = genera(world).get(i).cloned() else { return "no such genus".to_owned() };
            edit(world, |book, p| {
                book.set_genus(p, &genus);
            })
        })
        .kit_action("lab-reset", |world, _| reset(world))
        .kit_action("lab-save", |world, _| match save_edits(world) {
            Ok(note) | Err(note) => note,
        })
        .kit_value("lab-live", |world| Some(KitValue::Text(live_text(world))))
        .kit_action("lab-hour", |world, value| {
            let Some(KitValue::Float(h)) = value else { return String::new() };
            let Some(mut clock) = world.get_resource_mut::<GameClock>() else { return "no clock in this run".to_owned() };
            let day = 24 * MS_PER_HOUR;
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)]
            let at = (h.clamp(0.0, 24.0) * MS_PER_HOUR as f64) as u64;
            clock.now.0 = clock.now.0 / day * day + at;
            // A test scene holds the picked weather: the hour moves the sun, never the weather schedule (owner 2026-12-14).
            hold(world);
            format!("hour {h:.2}")
        })
        .kit_value("lab-hour", |world| Some(KitValue::Float(world.get_resource::<GameClock>()?.now.hours().rem_euclid(24.0))));
    for row in DECK {
        app.kit_value(row.action, move |world| Some(KitValue::Float(f64::from((row.get)(&picked_clouds(world)?)))))
            .kit_action(row.action, move |world, value| {
                let Some(KitValue::Float(v)) = value else { return String::new() };
                #[allow(clippy::cast_possible_truncation)]
                let v = v as f32;
                edit(world, |book, p| {
                    let mut clouds = book.clouds(p).clone();
                    (row.set)(&mut clouds, v);
                    book.set_clouds(p, clouds);
                })
            });
    }
}

/// The book's weathers with their genus, in book order.
fn presets(world: &World) -> Vec<(RecordId, Option<RecordId>)> {
    world.get_resource::<WeatherRecords>().map(|r| r.0.preset_genera()).unwrap_or_default()
}

/// The book's genus records, by position on the type axis.
fn genera(world: &World) -> Vec<RecordId> {
    let Some(records) = world.get_resource::<WeatherRecords>() else { return Vec::new() };
    let mut genera = records.0.genera().to_vec();
    genera.sort_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
    genera.into_iter().map(|(id, _)| id).collect()
}

/// The picked weather's cloud terms as the live book holds them.
fn picked_clouds(world: &World) -> Option<CloudTerms> {
    let id = world.get_resource::<CloudLab>()?.pick.clone()?;
    let book = &world.get_resource::<WeatherRecords>()?.0;
    Some(book.clouds(book.preset(&id)?).clone())
}

/// Whether weather `id` differs from the file's values.
fn is_edited(world: &World, id: &RecordId) -> bool {
    let (Some(lab), Some(records)) = (world.get_resource::<CloudLab>(), world.get_resource::<WeatherRecords>()) else { return false };
    let Some(p) = records.0.preset(id) else { return false };
    lab.baseline.iter().find(|(b, _)| b == id).is_some_and(|(_, base)| base != records.0.clouds(p))
}

/// Runs `change` on the picked weather in the live book (copy on write: the book is swapped, as a records reload does).
fn edit(world: &mut World, change: impl FnOnce(&mut sf_weather_bevy::sf_weather::WeatherBook, PresetIx)) -> String {
    let Some(id) = world.get_resource::<CloudLab>().and_then(|l| l.pick.clone()) else { return "pick a weather first".to_owned() };
    let Some(mut records) = world.get_resource_mut::<WeatherRecords>() else { return "no weather in this run".to_owned() };
    let book = Arc::make_mut(&mut records.0);
    let Some(p) = book.preset(&id) else { return "no such weather".to_owned() };
    change(book, p);
    let at = address(&records.0);
    world.resource_mut::<CloudLab>().seen = at;
    String::new()
}

/// One option per weather of the book; an edited one says so.
fn weather_options(world: &World) -> Vec<String> {
    presets(world).iter().map(|(id, _)| if is_edited(world, id) { format!("{} (edited)", weather_name(id)) } else { weather_name(id) }).collect()
}

/// One option per genus record.
fn genus_options(world: &World) -> Vec<String> {
    genera(world).iter().map(genus_label).collect()
}

/// Option `i` of [`weather_options`]: that weather forced on every climate now (no transition). Returns the toast.
fn pick(world: &mut World, i: usize) -> String {
    let Some((id, genus)) = presets(world).get(i).cloned() else { return "no such weather".to_owned() };
    match force_everywhere(world, &id, Some(0.0)) {
        Ok(()) => {
            world.resource_mut::<CloudLab>().pick = Some(id.clone());
            format!("{}: {}", weather_name(&id), genus_text(genus.as_ref()))
        }
        Err(why) => why.to_owned(),
    }
}

/// The test scene holds its pick (owner 2026-12-14; [`hold_everywhere`]: forced again whenever a climate shows another
/// weather at the clock's time). Runs every frame.
fn hold(world: &mut World) {
    let Some(id) = world.get_resource::<CloudLab>().and_then(|l| l.pick.clone()) else { return };
    if let Err(why) = hold_everywhere(world, &id) {
        warn!("cloud-lab: cannot hold {}: {why}", weather_name(&id));
    }
}

/// "Reset this weather": the file's values for the picked weather.
fn reset(world: &mut World) -> String {
    let Some(id) = world.get_resource::<CloudLab>().and_then(|l| l.pick.clone()) else { return "pick a weather first".to_owned() };
    let Some(base) = world.resource::<CloudLab>().baseline.iter().find(|(b, _)| *b == id).map(|(_, c)| c.clone()) else { return "no file values yet".to_owned() };
    edit(world, |book, p| book.set_clouds(p, base));
    format!("{}: back to the file's values", weather_name(&id))
}

/// "Save to clouds.ron": every edited weather's changed values into its patch row. `Ok`/`Err` carry the toast.
#[allow(clippy::float_cmp)] // exact on purpose: any edit, however small, is saved
fn save_edits(world: &mut World) -> Result<String, String> {
    let path = world.resource::<CloudLab>().file.clone().ok_or("no base folder on disk to save into")?;
    let (Some(records), lab) = (world.get_resource::<WeatherRecords>().map(|r| r.0.clone()), world.resource::<CloudLab>()) else { return Err("no weather in this run".to_owned()) };
    let mut text = std::fs::read_to_string(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let mut written = Vec::new();
    for (id, base) in &lab.baseline {
        let Some(p) = records.preset(id) else { continue };
        let now = records.clouds(p);
        if now == base {
            continue;
        }
        let mut entries: Vec<(&str, String)> = DECK.iter().filter(|r| (r.get)(now) != (r.get)(base)).map(|r| (r.key, file_edit::float_text((r.get)(now)))).collect();
        if now.genus != base.genus && let Some(g) = &now.genus {
            entries.push(("clouds.genus", file_edit::string_text(g.as_str())));
        }
        text = file_edit::set_in_patch(&text, "weather.preset", id.as_str(), &entries).map_err(|e| format!("not saved: {e}"))?;
        written.push((id.clone(), now.clone()));
    }
    if written.is_empty() {
        return Ok("nothing edited".to_owned());
    }
    std::fs::write(&path, text).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    let names: Vec<String> = written.iter().map(|(id, _)| weather_name(id)).collect();
    let mut lab = world.resource_mut::<CloudLab>();
    for (id, now) in written {
        if let Some(b) = lab.baseline.iter_mut().find(|(b, _)| *b == id) {
            b.1 = now;
        }
    }
    Ok(format!("saved {} into {}", names.join(", "), mw_weather::CLOUD_RECORDS))
}

/// The lab's start: the launch's forced weather (`--weather`), else Cloudy, once the weather exists; the panel open.
fn start(world: &mut World) {
    if world.resource::<CloudLab>().started || world.get_resource::<WorldWeatherMap>().is_none() || world.get_resource::<WeatherRecords>().is_none() {
        return;
    }
    world.resource_mut::<CloudLab>().started = true;
    let launched = world.get_resource::<sf_weather_bevy::WorldWeather>().and_then(|w| {
        w.0.overrides.iter().find_map(|o| match o {
            sf_weather_bevy::sf_weather::Override::Force { preset, .. } => Some(preset.clone()),
            sf_weather_bevy::sf_weather::Override::Weights { .. } | sf_weather_bevy::sf_weather::Override::Park(_) => None,
        })
    });
    let id = launched.unwrap_or_else(|| START.preset_id());
    if let Some(i) = presets(world).iter().position(|(p, _)| *p == id) {
        info!("cloud-lab: {}", pick(world, i));
    } else {
        warn!("cloud-lab: the book has no {id}");
    }
    set_open(world, true);
}

fn weather_name(id: &RecordId) -> String {
    mw_weather::preset_name_of(id).map_or_else(
        || {
            // A weather a record file adds: its id after the mod prefix.
            let mut name = genus_label(id).replace('_', " ");
            if let Some(first) = name.get_mut(..1) {
                first.make_ascii_uppercase();
            }
            name
        },
        str::to_owned,
    )
}

/// A genus record's short name (its id after the mod prefix).
fn genus_label(id: &RecordId) -> String {
    id.as_str().rsplit('/').next().unwrap_or_else(|| id.as_str()).to_owned()
}

fn genus_text(genus: Option<&RecordId>) -> String {
    genus.map_or_else(|| "no genus (cloud type as generated)".to_owned(), |g| format!("genus {}", genus_label(g)))
}

/// The weather, its genus, and whether it is edited.
fn live_text(world: &World) -> String {
    let Some(id) = world.get_resource::<CloudLab>().and_then(|l| l.pick.clone()) else { return "no weather picked".to_owned() };
    let genus = picked_clouds(world).and_then(|c| c.genus);
    format!("{} | {}{}", weather_name(&id), genus_text(genus.as_ref()), if is_edited(world, &id) { " | edited" } else { "" })
}

fn spawn_line(mut commands: Commands) {
    commands.spawn((
        LabLine,
        Text::new(""),
        TextFont::from_font_size(15.0),
        TextColor(Color::srgb(0.95, 0.95, 0.85)),
        BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.6)),
        Node { position_type: PositionType::Absolute, bottom: Val::Px(6.0), left: Val::Px(6.0), padding: UiRect::all(Val::Px(6.0)), ..Node::default() },
    ));
}

fn line(world: &mut World) {
    let what = live_text(world);
    if world.resource::<CloudLab>().shown.as_ref() == Some(&what) {
        return;
    }
    world.resource_mut::<CloudLab>().shown = Some(what.clone());
    let mut q = world.query_filtered::<&mut Text, With<LabLine>>();
    for mut t in q.iter_mut(world) {
        t.0.clone_from(&what);
    }
}

#[cfg(test)]
pub(super) mod tests {
    use std::sync::Arc;

    use bevy::prelude::*;
    use sf_records::{apply_record_file, RecordDb, RecordFormat, RecordId};
    use sf_scenekit_bevy::sf_scenekit::{Bind, Kit, KitValue, Row};
    use sf_scenekit_bevy::{current, press, ActiveKit, KitActions, KitToast};
    use sf_sky_bevy::GameClock;
    use sf_weather_bevy::sf_weather::WeatherBook;
    use sf_weather_bevy::{WeatherRecords, WorldWeather, WorldWeatherMap};

    use super::{genus_options, hold, is_edited, live_text, register, track, weather_options, CloudLab, Looks, ACTIONS, GENERA, LOOKS, WEATHERS};

    /// The shipped weather records (the book's presets, and the clouds file's text) over one test region.
    pub(in crate::level) fn db_with(clouds: &str) -> RecordDb {
        let mut db = RecordDb::new();
        db.register::<tes3::esp::Region>("REGN").unwrap();
        db.register::<tes3::esp::Cell>("CELL").unwrap();
        mw_weather::register_kinds(&mut db).unwrap();
        let esm = db.add_source("Test.esm", &[]);
        db.define(esm, RecordId::new("Test Region"), tes3::esp::Region { id: "Test Region".into(), name: "Test Region".into(), ..Default::default() }).unwrap();
        let cell = tes3::esp::Cell { region: Some("Test Region".into()), data: tes3::esp::CellData { grid: (0, 0), ..Default::default() }, ..Default::default() };
        db.define(esm, RecordId::new("Test Cell"), cell).unwrap();
        let source = mw_weather::MwWeather::build(&db, None).define_into(&mut db, &[esm]).unwrap();
        for (name, text) in [(mw_weather::EXTRA_PRESET_RECORDS, mw_base::GAME.text(mw_weather::EXTRA_PRESET_RECORDS)), (mw_weather::CLOUD_RECORDS, clouds.to_owned())] {
            let applied = apply_record_file(&mut db, source, &text, RecordFormat::Ron).unwrap();
            assert!(applied.errors.is_empty(), "{name}: {:?}", applied.errors);
        }
        db
    }

    pub(in crate::level) fn shipped() -> String {
        mw_base::GAME.text(mw_weather::CLOUD_RECORDS)
    }

    /// The lab's world: the real book, a world weather, a clock, the real kit; Save writes a copy of the shipped file.
    fn app(db: &RecordDb, file: std::path::PathBuf) -> App {
        let setup = mw_environment_bevy::weather::WeatherSetup::build(db, bevy::math::DVec3::ZERO, 12.0, None, 7);
        let map = WorldWeatherMap::new(setup.raster().expect("a climate raster"));
        let mut app = App::new();
        app.insert_resource(GameClock::default())
            .insert_resource(WeatherRecords(setup.book.clone()))
            .insert_resource(WorldWeather(setup.state.clone()))
            .insert_resource(map)
            .insert_resource(CloudLab::new(Some(file)))
            .init_resource::<KitToast>()
            .insert_resource(ActiveKit { scene: "level-cloud-lab".into(), kit: Kit::parse(&mw_base::GAME.text("levels/cloud-lab.kit.ron")).expect("the lab's kit parses") })
            .add_systems(Update, (track, hold).chain());
        register(&mut app);
        app.update();
        app
    }

    fn temp_file(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("cloud-lab-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("clouds.ron");
        std::fs::write(&file, shipped()).unwrap();
        file
    }

    fn read(app: &App, row: &str) -> Option<KitValue> {
        let r = app.world().resource::<ActiveKit>().kit.row(row).cloned().unwrap();
        current(app.world(), &r)
    }

    fn book(app: &App) -> Arc<WeatherBook> {
        app.world().resource::<WeatherRecords>().0.clone()
    }

    fn pick_weather(app: &mut App, preset: &str) -> RecordId {
        let id = RecordId::new(preset);
        let i = book(app).preset_genera().iter().position(|(p, _)| *p == id).expect("the weather is in the book");
        press(app.world_mut(), "weather", Some(KitValue::Index(i))).expect("the pick goes through");
        id
    }

    /// WE-22 reach: the kit binds only what the lab registers (no key, no override row), every weather of the shipped book
    /// has a button and names a genus, and every row the owner sees is reachable.
    #[test]
    fn the_panel_lists_every_weather_and_binds_only_what_exists() {
        let app = app(&db_with(&shipped()), temp_file("reach"));
        let kit = app.world().resource::<ActiveKit>().kit.clone();
        let lists = [sf_atmos_bevy::TUNABLES, sf_weather_bevy::TUNABLES, mw_environment_bevy::look::TUNABLES, sf_sky_bevy::sf_sky::exposure::TUNABLES];
        let mut known: Vec<&str> = lists.iter().flat_map(|l| l.iter().map(|d| d.name())).collect();
        known.extend(mw_devtools_bevy::live_switches::LIVE.iter().map(|l| l.def.name()));
        let actions = app.world().resource::<KitActions>().clone();
        kit.check_bindings(|n| known.contains(&n), |a| actions.has(a)).expect("every row binds something that exists");
        kit.check_options(|o| actions.has_options(o)).expect("the choices have their providers");
        assert!(kit.quick_keys().is_empty(), "no quick key: the lab is driven from the panel");
        for a in ACTIONS {
            assert!(kit.rows().any(|r| matches!(r.bind(), Ok(Bind::Action(x)) if x == a)), "{a} is on a row");
        }
        for o in [WEATHERS, GENERA, LOOKS] {
            assert!(kit.rows().any(|r| matches!(r, Row::Choice { options_from: Some(f), .. } if f == o)), "{o} feeds a row");
        }
        let names: Vec<&str> = kit.sections.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["Weather", "Sculpted", "All weathers", "Scene", "Image"]);
        assert!(kit.rows().all(|r| !matches!(r.bind(), Ok(Bind::Tunable(t)) if t == "sky.clouds.noise.v2")), "no old / new toggle");

        let presets = book(&app).preset_genera();
        assert!(presets.len() >= 10, "the lab offers the book's weathers");
        let options = weather_options(app.world());
        assert_eq!(options.len(), presets.len(), "one button per weather, nothing else");
        for (id, genus) in &presets {
            assert!(genus.is_some(), "{id} names a genus in clouds.ron");
            assert!(options.contains(&super::weather_name(id)), "{id} has a button");
        }
        assert!(genus_options(app.world()).len() >= 7, "every genus of the file is offered");
    }

    /// WE-26 reach: the weathers the check names get whole sculpted forms from the shipped file, a closed deck gets none, and
    /// nothing in the file names a form that isn't there.
    #[test]
    fn the_shipped_weathers_have_their_sculpted_forms() {
        let app = app(&db_with(&shipped()), temp_file("forms"));
        let book = book(&app);
        assert!(book.warnings.iter().all(|w| !w.contains("cloud form")), "{:?}", book.warnings);
        let share = |weather: &str| {
            let (id, _) = book.preset_genera().into_iter().find(|(id, _)| id.to_string().ends_with(weather)).expect(weather);
            let genus = book.genus_table().at(book.clouds(book.preset(&id).unwrap()).cloud_type);
            (genus.form_share, genus.forms.count)
        };
        assert_eq!(share("/cloudy"), (1.0, 4));
        assert_eq!(share("/clear"), (1.0, 4));
        assert_eq!(share("/thunderstorm"), (1.0, 12), "three kinds of storm");
        assert_eq!(share("/overcast"), (0.0, 0));
        // The weathers that bring their own: whole, at their own size, and none of them asks the other weathers' genera to change.
        for (weather, sheet) in [("stratocumulus", true), ("mammatus", true), ("cloud_sea", true), ("lenticular", false), ("cirrus", false), ("supercell", false)] {
            let id = RecordId::new(&format!("mw_weather/{weather}"));
            let own = book.own_forms(book.preset(&id).expect(weather)).expect(weather);
            assert_eq!((own.set.count, own.sheet), (4, sheet), "{weather}");
            assert!(weather_options(app.world()).contains(&super::weather_name(&id)), "{weather} has a button");
        }
        assert!(book.form_recipes().len() <= (sf_atmos_bevy::sf_atmos::forms::MAX_FORM_SLOTS / sf_atmos_bevy::sf_atmos::forms::FORM_SEEDS) as usize);
    }

    /// Every shipped form is there once its creases are cut: a full core, and cloud from its base up. Prints what each covers
    /// (`--nocapture`).
    #[test]
    fn every_shipped_form_keeps_a_body() {
        use sf_atmos_bevy::sf_atmos::forms::{bake_form, FormAtlas, FORM_SEEDS, FORM_SIZE};
        let app = app(&db_with(&shipped()), temp_file("bodies"));
        let book = book(&app);
        let [nx, ny, nz] = FORM_SIZE;
        for (r, recipe) in book.form_recipes().iter().enumerate() {
            let body = bake_form(recipe, 1);
            let column = |x: usize, z: usize| (0..ny).map(move |y| (z * ny + y) * nx + x);
            let covered = (0..nx * nz).filter(|i| column(i % nx, i / nx).any(|t| body[t] > 25)).count();
            let at = |y: usize| (0..nx * nz).filter(|i| body[(i / nx * ny + y) * nx + i % nx] > 25).count();
            let more_than = |least: u8| body.iter().map(|v| usize::from(*v > least)).sum::<usize>();
            let (full, any) = (more_than(254), more_than(25));
            println!("form {r}: {} % of its square from below; by height {:?} %; {} % of its cloud is core", covered * 100 / (nx * nz), [6, 16, 32, 48, 58].map(|y| at(y) * 100 / (nx * nz)), full * 100 / any.max(1));
            assert!(full > 500, "form {r} has a core: {full}");
            assert!((0..ny).filter(|y| at(*y) > 0).count() > ny / 2, "form {r} fills its deck's height");
        }
        let started = std::time::Instant::now();
        let atlas = FormAtlas::bake(book.form_recipes());
        println!("{} forms ({:?} texels) bake in {:?}", atlas.slots, atlas.size(), started.elapsed());
        assert_eq!(atlas.slots as usize, book.form_recipes().len() * FORM_SEEDS as usize, "every form has its slots");
    }

    /// WE-26 reach: every look of the shipped file sets only cloud tunables that exist, to values they take; picking one puts
    /// them on the sliders, and the next pick leaves nothing of it behind.
    #[test]
    fn a_look_sets_its_values_and_leaves_nothing_behind() {
        use sf_tunables_bevy::{TunableRefused, Tunables, TunablesAppExt, TunablesPlugin};
        let mut app = app(&db_with(&shipped()), temp_file("looks"));
        app.add_plugins(TunablesPlugin);
        app.register_tunables(sf_atmos_bevy::TUNABLES);
        app.update();
        let looks = app.world().resource::<Looks>().offered.clone();
        assert!(looks.len() >= 3);
        let values = |app: &App| -> Vec<String> {
            let t = app.world().resource::<Tunables>();
            sf_atmos_bevy::TUNABLES.iter().map(|d| format!("{:?}", t.get(t.id(d.name()).unwrap()))).collect()
        };
        let game = values(&app);
        for (i, look) in looks.iter().enumerate().rev() {
            press(app.world_mut(), "look", Some(KitValue::Index(i))).unwrap();
            app.update();
            assert!(app.world().resource::<Messages<TunableRefused>>().is_empty(), "{}: a value was refused", look.name);
            assert_eq!(values(&app) == game, look.set.is_empty(), "{}", look.name);
        }
        assert_eq!(values(&app), game, "back on the usual clouds");
    }

    /// A slider edit changes that weather's live values (and the weather's button says edited), nothing else; the edit
    /// survives switching weather and back; Reset restores the file's values.
    #[test]
    fn a_slider_edits_one_weather_in_the_book_and_reset_restores_it() {
        let mut app = app(&db_with(&shipped()), temp_file("edit"));
        let cloudy = pick_weather(&mut app, "mw_weather/cloudy");
        let before = book(&app);
        assert!(!is_edited(app.world(), &cloudy));
        assert!(live_text(app.world()).contains("Cloudy") && !live_text(app.world()).contains("edited"));
        assert_eq!(read(&app, "coverage"), Some(KitValue::Float(f64::from(before.clouds(before.preset(&cloudy).unwrap()).coverage))), "the slider IS the weather's value");

        press(app.world_mut(), "coverage", Some(KitValue::Float(0.8))).unwrap();
        press(app.world_mut(), "wind", Some(KitValue::Float(33.0))).unwrap();
        let after = book(&app);
        let (p, c) = (after.preset(&cloudy).unwrap(), before.preset(&cloudy).unwrap());
        assert_eq!((after.clouds(p).coverage, after.clouds(p).speed), (0.8, 33.0));
        assert_eq!((after.clouds(p).base, after.clouds(p).thickness, after.clouds(p).genus.clone()), (before.clouds(c).base, before.clouds(c).thickness, before.clouds(c).genus.clone()), "only the edited values changed");
        for (id, _) in after.preset_genera().iter().filter(|(id, _)| *id != cloudy) {
            let (a, b) = (after.preset(id).unwrap(), before.preset(id).unwrap());
            assert_eq!(after.clouds(a), before.clouds(b), "{id} is untouched");
        }
        assert!(is_edited(app.world(), &cloudy) && live_text(app.world()).contains("edited"));
        assert!(weather_options(app.world()).iter().any(|o| o == "Cloudy (edited)"), "{:?}", weather_options(app.world()));
        assert_eq!(weather_options(app.world()).iter().filter(|o| o.contains("edited")).count(), 1);

        // Another weather shows its own values; coming back finds the edit.
        pick_weather(&mut app, "mw_weather/foggy");
        assert!(!live_text(app.world()).contains("edited"));
        assert_ne!(read(&app, "coverage"), Some(KitValue::Float(0.8_f32.into())));
        pick_weather(&mut app, "mw_weather/cloudy");
        assert_eq!(read(&app, "coverage"), Some(KitValue::Float(f64::from(0.8_f32))));

        // A genus change moves the cloud type with it; Reset undoes everything.
        let genera = genus_options(app.world());
        let stratus = genera.iter().position(|g| g == "stratus").expect("stratus");
        press(app.world_mut(), "genus", Some(KitValue::Index(stratus))).unwrap();
        let now = book(&app);
        assert!(now.clouds(now.preset(&cloudy).unwrap()).cloud_type.abs() < 1e-6, "stratus sits at the flat end of the axis");
        press(app.world_mut(), "reset", None).unwrap();
        let reset = book(&app);
        assert_eq!(reset.clouds(reset.preset(&cloudy).unwrap()), before.clouds(before.preset(&cloudy).unwrap()));
        assert!(!is_edited(app.world(), &cloudy));
    }

    /// Save writes the edited weathers into the file (comments kept), loading that file gives the book the lab shows, and a
    /// records reload with it changes nothing.
    #[test]
    fn save_writes_the_file_and_it_reloads_equal() {
        let file = temp_file("save");
        let mut app = app(&db_with(&shipped()), file.clone());
        pick_weather(&mut app, "mw_weather/windy");
        press(app.world_mut(), "wind", Some(KitValue::Float(41.0))).unwrap();
        press(app.world_mut(), "thickness", Some(KitValue::Float(1500.0))).unwrap();
        pick_weather(&mut app, "mw_weather/thunderstorm");
        let genera = genus_options(app.world());
        press(app.world_mut(), "genus", Some(KitValue::Index(genera.iter().position(|g| g == "cumulus").unwrap()))).unwrap();
        press(app.world_mut(), "cirrus", Some(KitValue::Float(0.5))).unwrap();
        let live = book(&app);

        press(app.world_mut(), "save", None).unwrap();
        let saved = std::fs::read_to_string(&file).unwrap();
        assert!(saved.starts_with(shipped().lines().next().unwrap()), "the file's header comment stays");
        assert!(saved.contains("// Low ragged decks the ash blows under."), "comments stay");
        assert!(saved.contains("\"clouds.speed\": 41.0"), "{saved}");
        assert_ne!(saved, shipped());
        assert!(!is_edited(app.world(), &RecordId::new("mw_weather/windy")), "saved: no longer edited");
        assert!(weather_options(app.world()).iter().all(|o| !o.contains("edited")));

        // The saved file is the game's data: the book it gives equals what the lab showed.
        let reloaded = WeatherBook::from_db(&db_with(&saved));
        assert!(live.same_records_as(&reloaded));
        for (id, _) in live.preset_genera() {
            let (a, b) = (live.preset(&id).unwrap(), reloaded.preset(&id).unwrap());
            assert_eq!(live.clouds(a), reloaded.clouds(b), "{id} reloads equal");
        }
        // The hot reload swaps that book in: the lab sees a new book, takes it as the baseline, and nothing is edited.
        let mut records = WeatherRecords(live.clone());
        assert!(mw_environment_bevy::weather_reload::swap(&mut records, reloaded));
        app.world_mut().insert_resource(records);
        app.update();
        assert!(weather_options(app.world()).iter().all(|o| !o.contains("edited")));
        press(app.world_mut(), "save", None).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), saved, "nothing edited: nothing written");
    }

    /// The hour slider moves the sun, never the picked weather (owner 2026-12-14): back to an earlier hour than the pick,
    /// every climate still shows it.
    #[test]
    fn the_hour_keeps_the_picked_weather() {
        let file = temp_file("hour");
        let mut app = app(&db_with(&shipped()), file);
        press(app.world_mut(), "hour", Some(KitValue::Float(20.0))).unwrap();
        let id = pick_weather(&mut app, "mw_weather/foggy");
        press(app.world_mut(), "hour", Some(KitValue::Float(2.0))).unwrap();
        let book = book(&app);
        let now = app.world().resource::<GameClock>().now.hours();
        let climates = app.world().resource::<WorldWeatherMap>().climates().to_vec();
        let state = &app.world().resource::<WorldWeather>().0;
        for c in climates {
            let p = state.current(&book, c, now).expect("a weather");
            assert_eq!(book.preset_id(p), &id, "climate {c:?} keeps the pick at an earlier hour");
        }
    }

    /// Every climate shows weather `id` at the clock's time.
    fn assert_shows(app: &App, id: &RecordId, when: &str) {
        let book = book(app);
        let now = app.world().resource::<GameClock>().now.hours();
        let state = &app.world().resource::<WorldWeather>().0;
        for &c in app.world().resource::<WorldWeatherMap>().climates() {
            let p = state.current(&book, c, now).expect("a weather");
            assert_eq!(book.preset_id(p), id, "climate {c:?} at {now:.2} h, {when}");
        }
    }

    /// The owner's run 3 (2026-12-14): Cloudy picked at 20:00, the clock running x120 (T), the hour slider dragged up to 20:00 and
    /// back to 06:30, Foggy picked, one of its sliders edited (its button relabels). Foggy stays on every climate while
    /// the clock runs a whole day on; the clock set back past the pick by a key (no lab action) does not bring Cloudy back.
    #[test]
    fn the_pick_holds_while_the_clock_runs_after_the_hour_was_dragged() {
        use sf_sky_bevy::sf_ids::clock::MS_PER_HOUR;
        let mut app = app(&db_with(&shipped()), temp_file("hold"));
        press(app.world_mut(), "hour", Some(KitValue::Float(20.0))).unwrap();
        let cloudy = pick_weather(&mut app, "mw_weather/cloudy");
        for h in (29..=80).chain((26..80).rev()) {
            press(app.world_mut(), "hour", Some(KitValue::Float(f64::from(h) * 0.25))).unwrap();
            app.update();
        }
        assert_shows(&app, &cloudy, "the drag keeps Cloudy");
        let foggy = pick_weather(&mut app, "mw_weather/foggy");
        press(app.world_mut(), "density", Some(KitValue::Float(1.5))).unwrap();
        assert!(weather_options(app.world()).iter().any(|o| o == "Foggy (edited)"));
        // x120 game time at 60 frames a second: 2 game seconds a frame; steps of 30 game seconds keep the test short.
        let step = MS_PER_HOUR / 120;
        for frame in 0..(24 * 120) {
            app.world_mut().resource_mut::<GameClock>().now.0 += step;
            app.update();
            if frame % 60 == 0 {
                assert_shows(&app, &foggy, &format!("frame {frame}"));
            }
        }
        assert_shows(&app, &foggy, "a day later");
        let back = app.world().resource::<GameClock>().now.0 - 30 * MS_PER_HOUR;
        app.world_mut().resource_mut::<GameClock>().now.0 = back;
        app.update();
        assert_shows(&app, &foggy, "the clock set back by a key");
        let forces = app.world().resource::<WorldWeather>().0.overrides.len();
        for _ in 0..600 {
            app.world_mut().resource_mut::<GameClock>().now.0 += step;
            app.update();
        }
        assert_eq!(app.world().resource::<WorldWeather>().0.overrides.len(), forces, "a held pick adds nothing while the clock runs");
    }
}
