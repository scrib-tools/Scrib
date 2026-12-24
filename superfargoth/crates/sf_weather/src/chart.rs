//! The weather map as a page (weather/patches.md "The weather map"): what the field does over a
//! world for some days, sampled here and written into one self-contained HTML file. The page only
//! draws what it was given; nothing is simulated in it.

use std::fmt::Write as _;

use glam::DVec2;
use serde::Serialize;
use sf_atmos::fog::KOSCHMIEDER;
use sf_records::RecordId;

use crate::book::{ClimateIx, PresetIx, WeatherBook};
use crate::map::{ClimateRaster, ClimateRow, Site, WeatherMap, row};
use crate::patch::{LivePatch, add_patches};
use crate::records::PrecipLook;
use crate::state::WeatherState;

const PAGE: &str = include_str!("chart.html");

/// Values of a picture's points: 0 to 15.
const LEVELS: u8 = 16;
/// Directions of a wind arrow.
const DIRECTIONS: u8 = 24;
/// Points along the longer side of the pictures, and of the arrows.
const POINTS: u32 = 64; // tunables: const (the page's resolution against its size)
const ARROWS: u32 = 12; // tunables: const (the page's resolution against its size)
/// A visibility from here on shows no fog, and one down to here the thickest, meters.
const FOG_SEEN_M: [f32; 2] = [10_000.0, 500.0]; // tunables: const (the picture's scale)
/// The wind of the longest arrow, m/s.
const WIND_FULL: f32 = 20.0; // tunables: const (the picture's scale)
/// Places looked at per climate for [`share_of_time`].
const PLACES: usize = 24; // tunables: const (sample count of an estimate)

/// What to draw.
pub struct ChartInput<'a> {
    pub title: &'a str,
    /// A line or two under the title.
    pub note: &'a str,
    pub book: &'a WeatherBook,
    pub state: &'a WeatherState,
    pub raster: &'a ClimateRaster,
    /// Towns and the like, world X, Z.
    pub places: &'a [(String, DVec2)],
    /// The names of climates, regimes and presets for people.
    pub name: &'a dyn Fn(&RecordId) -> String,
    /// Game hours of the first picture, how long, and between two pictures.
    pub from: f64,
    pub days: f64,
    pub step_hours: f64,
    /// Days the table of [`share_of_time`] looks at.
    pub table_days: f64,
}

/// One climate's weather over a long time.
#[derive(Clone, Debug)]
pub struct ShareOfTime {
    pub climate: ClimateIx,
    /// By preset: the share its records ask for, and the share of the time it has (with the patches over it).
    pub asked: Vec<f64>,
    pub got: Vec<f64>,
}

/// How often each climate has each weather over `days` from `from`, looked at every hour in some
/// places of its land. A place under a patch for more than half has the patch's weather.
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub fn share_of_time(book: &WeatherBook, state: &WeatherState, raster: &ClimateRaster, from: f64, days: f64) -> Vec<ShareOfTime> {
    let presets = book.presets.len();
    let hours = (days * 24.0).max(1.0) as u32;
    let mut out: Vec<(ShareOfTime, Vec<DVec2>)> = raster
        .land()
        .into_iter()
        .filter(|(_, squares)| !squares.is_empty())
        .map(|(climate, squares)| {
            let n = squares.len().min(PLACES);
            let places = (0..n).map(|i| raster.square_min(squares[i * squares.len() / n]) + 0.5 * raster.cell_m()).collect();
            let mut asked = vec![0.0; presets];
            for (p, w) in &book.c(climate).weights {
                asked[p.0 as usize] += f64::from(*w);
            }
            let total: f64 = asked.iter().sum::<f64>().max(f64::MIN_POSITIVE);
            for a in &mut asked {
                *a /= total;
            }
            (ShareOfTime { climate, asked, got: vec![0.0; presets] }, places)
        })
        .collect();
    for h in 0..hours {
        let t = from + f64::from(h);
        let patches = state.patches(book, t);
        for (share, places) in &mut out {
            let own = state.current(book, share.climate, t);
            let forced = state.forced_share(book, share.climate, t);
            let each = 1.0 / (f64::from(hours) * places.len() as f64);
            for p in places.iter() {
                if let Some(preset) = over_place(book, share.climate, &patches, *p, forced).or(own) {
                    share.got[preset.0 as usize] += each;
                }
            }
        }
    }
    out.into_iter().map(|(s, _)| s).collect()
}

/// The preset of the patch that lies over more than half of the weather at `p`, if one does.
fn over_place(book: &WeatherBook, climate: ClimateIx, patches: &[LivePatch], p: DVec2, forced: f32) -> Option<PresetIx> {
    let mut site: Site = smallvec::smallvec![(climate, 1.0)];
    add_patches(&mut site, patches, p, |_| forced);
    let top = site.iter().skip(1).max_by(|a, b| a.1.total_cmp(&b.1))?;
    (top.1 > 0.5).then(|| book.patch_preset(top.0)).flatten()
}

/// A picture the page can switch on.
struct Layer {
    key: &'static str,
    name: &'static str,
    at: fn(&ClimateRow, &Scale) -> f32,
}

struct Scale {
    /// Strikes per game hour of the preset with the most.
    strikes: f32,
    /// The thickest dust of a preset.
    dust: f32,
}

fn falling(r: &ClimateRow, look: PrecipLook) -> f32 {
    if r.look == Some(look) { r.ch[row::PRECIP] } else { 0.0 }
}

fn fog(r: &ClimateRow, _: &Scale) -> f32 {
    let seen = KOSCHMIEDER / (r.ch[row::FOG_DENSITY] + r.ch[row::BANK_DENSITY] * r.ch[row::BANK_COVERAGE] + r.ch[row::VALLEY_DENSITY]).max(1e-9);
    (FOG_SEEN_M[0] / seen).ln() / (FOG_SEEN_M[0] / FOG_SEEN_M[1]).ln()
}

const LAYERS: [Layer; 6] = [
    Layer { key: "cloud", name: "Clouds", at: |r, _| r.ch[row::COVERAGE] },
    Layer { key: "fog", name: "Fog", at: fog },
    Layer { key: "dust", name: "Ash and dust", at: |r, s| (r.ch[row::DUST] / s.dust).max(falling(r, PrecipLook::Dust)) },
    Layer { key: "rain", name: "Rain", at: |r, _| falling(r, PrecipLook::Streak) },
    Layer { key: "snow", name: "Snow", at: |r, _| falling(r, PrecipLook::Flake) },
    Layer { key: "storm", name: "Lightning", at: |r, s| r.ch[row::LIGHTNING] / s.strikes },
];

/// Pictures of values below `radix`, one after another: each value less the same point's one picture
/// before (modulo `radix`) as a letter from `A` on, a run of more than one with its length after it.
struct Packed {
    radix: u8,
    last: Vec<u8>,
    text: String,
    run: (u8, u32),
    /// Whether any value was not 0.
    any: bool,
}

impl Packed {
    fn new(radix: u8, points: usize) -> Self {
        Self { radix, last: vec![0; points], text: String::new(), run: (0, 0), any: false }
    }

    fn push(&mut self, point: usize, value: u8) {
        let value = value % self.radix;
        self.any |= value != 0;
        let step = (value + self.radix - self.last[point]) % self.radix;
        self.last[point] = value;
        if self.run.0 == step {
            self.run.1 += 1;
        } else {
            self.flush();
            self.run = (step, 1);
        }
    }

    fn flush(&mut self) {
        let (step, n) = self.run;
        if n > 0 {
            self.text.push(char::from(b'A' + step));
        }
        if n > 1 {
            let _ = write!(self.text, "{n}");
        }
        self.run = (step, 0);
    }

    fn done(mut self) -> String {
        self.flush();
        self.text
    }
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn level(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * f32::from(LEVELS - 1)).round() as u8
}

#[derive(Serialize)]
struct Page<'a> {
    title: &'a str,
    note: &'a str,
    from: f64,
    step: f64,
    frames: u32,
    /// World X, Z of the corner, and the size, meters.
    min: [f64; 2],
    size: [f64; 2],
    /// Points of the pictures and of the arrows.
    points: [u32; 2],
    arrows: [u32; 2],
    wind_full: f32,
    levels: u8,
    directions: u8,
    regions: Vec<PageRegion>,
    /// Squares of the raster: 0 sea, else the region's number from 1.
    squares: [u32; 2],
    land: String,
    places: Vec<(&'a str, i64, i64)>,
    layers: Vec<PageLayer>,
    wind_to: String,
    wind_speed: String,
    regimes: Vec<(f64, String)>,
    regime_odds: Vec<(String, f32)>,
    presets: Vec<String>,
    patches: Vec<PagePatch>,
    per_day: Vec<(String, f64)>,
    table_days: f64,
}

#[derive(Serialize)]
struct PageRegion {
    name: String,
    /// Its own weather (without the patches over it): when it changes, to which preset.
    forecast: Vec<(f64, u32)>,
    asked: Vec<f64>,
    got: Vec<f64>,
}

#[derive(Serialize)]
struct PageLayer {
    key: &'static str,
    name: &'static str,
    data: String,
}

#[derive(Serialize)]
struct PagePatch {
    preset: u32,
    from: f64,
    to: f64,
    /// Where it is born and where it dies.
    a: [i64; 2],
    b: [i64; 2],
    radius: i64,
}

#[allow(clippy::cast_possible_truncation)]
fn whole(p: DVec2) -> [i64; 2] {
    [p.x.round() as i64, p.y.round() as i64]
}

fn rounded(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

/// A grid of `along` points on the longer side of `size`, square cells as near as it goes.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn grid(size: DVec2, along: u32) -> [u32; 2] {
    let cell = size.max_element() / f64::from(along);
    [size.x, size.y].map(|s| ((s / cell).round() as u32).max(1))
}

fn centres(min: DVec2, size: DVec2, [w, h]: [u32; 2]) -> impl Iterator<Item = DVec2> {
    (0..w * h).map(move |i| min + size * DVec2::new((f64::from(i % w) + 0.5) / f64::from(w), (f64::from(i / w) + 0.5) / f64::from(h)))
}

/// Every square's region: 0 sea, else its number in `shares` from 1. One picture after another of a single
/// point, so each square is told by the one before. More than 25 regions use numbers again.
#[allow(clippy::cast_possible_truncation)]
fn drawn_land(raster: &ClimateRaster, shares: &[ShareOfTime]) -> String {
    let (w, h) = raster.squares();
    let mut land = Packed::new(26, 1);
    for square in 0..w * h {
        let owner = raster.climate((square % w).cast_signed(), (square / w).cast_signed());
        let owner = owner.filter(|_| raster.is_land(raster.square_min(square) + 0.5 * raster.cell_m()));
        land.push(0, owner.and_then(|c| shares.iter().position(|s| s.climate == c)).map_or(0, |i| (i % 25 + 1) as u8));
    }
    land.done()
}

/// The page, as one HTML file.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)]
pub fn page(input: &ChartInput) -> String {
    let ChartInput { book, state, raster, .. } = *input;
    let (min, max) = raster.bounds();
    let size = max - min;
    let (points, arrows) = (grid(size, POINTS), grid(size, ARROWS));
    let step = input.step_hours.max(0.05);
    let frames = (input.days * 24.0 / step).round().max(1.0) as u32 + 1;
    let until = input.from + f64::from(frames - 1) * step;

    let presets: Vec<&RecordId> = (0..book.presets.len()).map(|p| book.preset_id(PresetIx(p as u32))).collect();
    let most = |f: &dyn Fn(PresetIx) -> f32| (0..presets.len()).map(|p| f(PresetIx(p as u32))).fold(1e-6, f32::max);
    let scale = Scale {
        strikes: most(&|p| book.preset_record(p).lightning.as_ref().map_or(0.0, |l| l.per_hour)),
        dust: most(&|p| book.preset_record(p).sky.dust),
    };

    let mut map = WeatherMap::new(raster.clone(), 8, raster.cell_m());
    let at: Vec<DVec2> = centres(min, size, points).collect();
    let arrow_at: Vec<DVec2> = centres(min, size, arrows).collect();
    let mut pictures: Vec<Packed> = LAYERS.iter().map(|_| Packed::new(LEVELS, at.len())).collect();
    let (mut to, mut speed) = (Packed::new(DIRECTIONS, arrow_at.len()), Packed::new(LEVELS, arrow_at.len()));
    for f in 0..frames {
        let t = input.from + f64::from(f) * step;
        map.update_table(book, state, t, t.rem_euclid(24.0) as f32);
        for (i, p) in at.iter().enumerate() {
            let r = map.sample(*p);
            for (picture, layer) in pictures.iter_mut().zip(&LAYERS) {
                picture.push(i, level((layer.at)(&r, &scale)));
            }
        }
        for (i, p) in arrow_at.iter().enumerate() {
            let w = map.sample(*p).wind();
            let turn = w.y.atan2(w.x) / std::f32::consts::TAU;
            to.push(i, (turn.rem_euclid(1.0) * f32::from(DIRECTIONS)).round() as u8 % DIRECTIONS);
            speed.push(i, level(w.length() / WIND_FULL));
        }
    }

    let shares = share_of_time(book, state, raster, input.from, input.table_days);
    let regions: Vec<PageRegion> = shares
        .iter()
        .map(|s| {
            let mut forecast: Vec<(f64, u32)> = Vec::new();
            let changes = ((until - input.from) / book.c(s.climate).clock.min_interval).ceil() as usize + 2;
            for e in state.forecast(book, s.climate, input.from, changes).iter().filter(|e| e.start <= until) {
                if forecast.last().is_none_or(|l| l.1 != e.preset.0) {
                    forecast.push((rounded(e.start), e.preset.0));
                }
            }
            let round = |v: &[f64]| v.iter().copied().map(rounded).collect();
            PageRegion { name: (input.name)(book.climate_id(s.climate)), forecast, asked: round(&s.asked), got: round(&s.got) }
        })
        .collect();

    let mut regimes = Vec::new();
    let mut t = input.from;
    while t <= until {
        let Some((id, start)) = state.regime(book, t) else { break };
        let name = (input.name)(&id);
        if regimes.last().is_none_or(|(_, n): &(f64, String)| *n != name) {
            regimes.push((rounded(start), name));
        }
        t += 0.25;
    }

    let mut patches: Vec<PagePatch> = state
        .patches_between(book, input.from, until)
        .iter()
        .filter_map(|e| {
            let half = 0.5 * e.life;
            let preset = book.patch_preset(e.row)?.0;
            Some(PagePatch { preset, from: rounded(e.birth()), to: rounded(e.death()), a: whole(e.target - e.velocity * half), b: whole(e.target + e.velocity * half), radius: e.radius as i64 })
        })
        .collect();
    patches.sort_by(|a, b| a.from.total_cmp(&b.from));

    let page = Page {
        title: input.title,
        note: input.note,
        from: input.from,
        step,
        frames,
        min: min.into(),
        size: size.into(),
        points,
        arrows,
        wind_full: WIND_FULL,
        levels: LEVELS,
        directions: DIRECTIONS,
        regions,
        squares: raster.squares().into(),
        land: drawn_land(raster, &shares),
        places: input.places.iter().map(|(n, p)| (n.as_str(), whole(*p)[0], whole(*p)[1])).collect(),
        layers: pictures.into_iter().zip(&LAYERS).filter(|(p, _)| p.any).map(|(p, l)| PageLayer { key: l.key, name: l.name, data: p.done() }).collect(),
        wind_to: to.done(),
        wind_speed: speed.done(),
        regimes,
        regime_odds: book.regimes().iter().map(|(id, c)| ((input.name)(id), *c)).collect(),
        presets: presets.into_iter().map(|id| (input.name)(id)).collect(),
        patches,
        per_day: book.patch_rows().filter_map(|r| Some(((input.name)(book.preset_id(book.patch_preset(r)?)), rounded(book.patches_per_day(r))))).collect(),
        table_days: input.table_days,
    };
    let data = serde_json::to_string(&page).expect("plain data");
    // `<` in a name can't end the script or start a tag.
    PAGE.replace("/*DATA*/null", &data.replace('<', "\\u003c"))
}

/// A record id for people: what comes after its last `/`, words apart, a capital first.
pub fn plain_name(id: &RecordId) -> String {
    let words = id.as_str().rsplit('/').next().unwrap_or_default().replace(['_', '-'], " ");
    let mut letters = words.chars();
    letters.next().map_or_else(String::new, |c| c.to_uppercase().chain(letters).collect())
}
