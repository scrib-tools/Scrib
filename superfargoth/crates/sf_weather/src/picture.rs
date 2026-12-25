//! The weather map as a picture (weather/patches.md "The weather map"): the land from above with its
//! weather at one moment, as pixels for a panel in the game. The same layers, land and colours as the
//! page ([`crate::chart`]); nothing is simulated here, and nothing is kept but the land.

use glam::{DVec2, Vec2};

use crate::book::WeatherBook;
use crate::layers::{LAYERS, SEA, Scale, WIND_FULL, ground};
use crate::map::{ClimateRaster, WeatherMap};
use crate::state::WeatherState;

/// Points the weather is looked at along the longer side; the pixels between are blended.
const POINTS: u32 = 64; // tunables: const (the picture's resolution against its cost)
/// Wind arrows along the longer side.
const ARROWS: u32 = 10; // tunables: const (the picture's layout)
/// An arrow's length in a full wind, as a share of the room it has, and its head.
const ARROW: f32 = 0.8; // tunables: const (the picture's layout)
const ARROW_HEAD_PX: f32 = 4.0; // tunables: const (the picture's layout)
/// Radius of the mark, pixels.
const MARK_PX: f32 = 4.0; // tunables: const (the picture's layout)

/// Paints the weather over one world. Rows run along +Z, so -Z is up.
pub struct WeatherPicture {
    map: WeatherMap,
    min: DVec2,
    extent: DVec2,
    /// Pixels.
    size: [u32; 2],
    /// The land without weather: RGBA rows, sRGB.
    land: Vec<u8>,
    /// Per pixel, on a line between climates or on a coast.
    borders: Vec<bool>,
    points: [u32; 2],
    /// The weather at the points: sRGB times its cover, and the cover.
    weather: Vec<[f32; 4]>,
}

/// `along` steps on the longer side of `extent`, the other side in proportion.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn steps(extent: DVec2, along: u32) -> [u32; 2] {
    let step = extent.max_element() / f64::from(along);
    [extent.x, extent.y].map(|s| ((s / step).round() as u32).max(1))
}

/// The world place in the middle of step `(x, y)` of `[w, h]`.
fn middle(min: DVec2, extent: DVec2, [w, h]: [u32; 2], x: u32, y: u32) -> DVec2 {
    min + extent * DVec2::new((f64::from(x) + 0.5) / f64::from(w), (f64::from(y) + 0.5) / f64::from(h))
}

impl WeatherPicture {
    /// A picture of the world of `raster`, `longest` pixels on its longer side.
    #[allow(clippy::many_single_char_names)]
    pub fn new(raster: &ClimateRaster, longest: u32) -> Self {
        let (min, max) = raster.bounds();
        let extent = max - min;
        let size = steps(extent, longest.max(1));
        let shown: Vec<_> = raster.land().into_iter().filter(|(_, squares)| !squares.is_empty()).map(|(c, _)| c).collect();
        // By pixel: 0 the sea, else a climate's number from 1.
        let region = |p: DVec2| {
            let square = ((p - min) / raster.cell_m()).floor().as_ivec2();
            let owner = raster.climate(square.x, square.y).filter(|_| raster.is_land(p));
            owner.and_then(|c| shown.iter().position(|s| *s == c)).map_or(0, |i| i + 1)
        };
        let [w, h] = size;
        let regions: Vec<usize> = (0..w * h).map(|i| region(middle(min, extent, size, i % w, i / w))).collect();
        let land = regions
            .iter()
            .flat_map(|&r| {
                let [r, g, b] = if r == 0 { SEA } else { ground(r - 1) };
                [r, g, b, 255]
            })
            .collect();
        let row = w as usize;
        let borders = (0..regions.len()).map(|i| (i % row > 0 && regions[i - 1] != regions[i]) || (i >= row && regions[i - row] != regions[i])).collect();
        let points = steps(extent, POINTS.min(longest.max(1)));
        let weather = vec![[0.0; 4]; (points[0] * points[1]) as usize];
        Self { map: WeatherMap::new(raster.clone(), 8, raster.cell_m()), min, extent, size, land, borders, points, weather }
    }

    /// Width and height, pixels.
    pub fn size(&self) -> [u32; 2] {
        self.size
    }

    /// Whether it is a picture of the world of `raster`.
    pub fn shows(&self, raster: &ClimateRaster) -> bool {
        self.map.raster().same_as(raster)
    }

    /// Where world X, Z `p` lies in the picture, 0..1 from its upper left corner (`None`: outside it).
    pub fn place(&self, p: DVec2) -> Option<Vec2> {
        let at = (p - self.min) / self.extent;
        (at.cmpge(DVec2::ZERO).all() && at.cmplt(DVec2::ONE).all()).then(|| at.as_vec2())
    }

    /// Paints the weather at game hour `hours` into `out` (RGBA rows, sRGB, opaque), and a mark at world X, Z `mark`.
    pub fn paint(&mut self, book: &WeatherBook, state: &WeatherState, hours: f64, hour_of_day: f32, mark: Option<DVec2>, out: &mut Vec<u8>) {
        self.map.update_table(book, state, hours, hour_of_day);
        let scale = Scale::of(book);
        let [w, _] = self.points;
        for (i, over) in (0_u32..).zip(&mut self.weather) {
            let r = self.map.sample(middle(self.min, self.extent, self.points, i % w, i / w));
            *over = [0.0; 4];
            for l in &LAYERS {
                let cover = (l.at)(&r, &scale).clamp(0.0, 1.0) * l.most;
                for (sum, c) in over.iter_mut().zip(l.colour.map(f32::from).into_iter().chain([1.0])) {
                    *sum = c * cover + *sum * (1.0 - cover);
                }
            }
        }
        out.clone_from(&self.land);
        self.lay_weather(out);
        self.draw_wind(out);
        if let Some(at) = mark.and_then(|p| self.place(p)) {
            self.draw_mark(out, at);
        }
    }

    /// Blends the points' weather over every pixel, then the lines between the climates.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss, clippy::many_single_char_names)]
    fn lay_weather(&self, out: &mut [u8]) {
        /// How much of a line's white shows.
        const LINE: f32 = 0.35; // tunables: const (the picture's colours)
        let ([w, h], [pw, ph]) = (self.size, self.points);
        // The two points a pixel lies between, and how far it is on its way to the second.
        let between = |i: u32, n: u32, of: u32| {
            let at = ((i as f32 + 0.5) / n as f32 * of as f32 - 0.5).clamp(0.0, (of - 1) as f32);
            let first = at as u32;
            (first as usize, (first + 1).min(of - 1) as usize, at.fract())
        };
        let columns: Vec<_> = (0..w).map(|x| between(x, w, pw)).collect();
        for y in 0..h {
            let (up, down, v) = between(y, h, ph);
            for (x, &(left, right, u)) in columns.iter().enumerate() {
                let i = (y * w) as usize + x;
                let at = |px: usize, py: usize| self.weather[px + py * pw as usize];
                let (a, b, c, d) = (at(left, up), at(right, up), at(left, down), at(right, down));
                let over: [f32; 4] = std::array::from_fn(|k| (a[k] * (1.0 - u) + b[k] * u) * (1.0 - v) + (c[k] * (1.0 - u) + d[k] * u) * v);
                for k in 0..3 {
                    let seen = over[k] + f32::from(out[4 * i + k]) * (1.0 - over[3]);
                    let lined = if self.borders[i] { seen + (255.0 - seen) * LINE } else { seen };
                    out[4 * i + k] = lined.round() as u8;
                }
            }
        }
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
    fn draw_wind(&self, out: &mut [u8]) {
        let grid = steps(self.extent, ARROWS);
        let size = Vec2::new(self.size[0] as f32, self.size[1] as f32);
        let room = size.x / grid[0] as f32;
        for i in 0..grid[0] * grid[1] {
            let p = middle(self.min, self.extent, grid, i % grid[0], i / grid[0]);
            let wind = self.map.sample(p).wind();
            let half = wind / WIND_FULL * (0.5 * ARROW * room);
            let half = half.clamp_length_max(0.5 * ARROW * room);
            if half.length() < 1.0 {
                continue;
            }
            let centre = ((p - self.min) / self.extent).as_vec2() * size;
            let (tail, tip, back) = (centre - half, centre + half, -half.normalize() * ARROW_HEAD_PX);
            let head = [0.5_f32, -0.5].map(|turn| tip + Vec2::from_angle(turn).rotate(back));
            for (offset, colour) in [(Vec2::ONE, [0; 3]), (Vec2::ZERO, [255; 3])] {
                self.line(out, tail + offset, tip + offset, colour);
                for h in head {
                    self.line(out, tip + offset, h + offset, colour);
                }
            }
        }
    }

    fn line(&self, out: &mut [u8], a: Vec2, b: Vec2, colour: [u8; 3]) {
        let n = (b - a).abs().max_element().ceil().max(1.0);
        let mut i = 0.0;
        while i <= n {
            self.dot(out, a.lerp(b, i / n), colour);
            i += 1.0;
        }
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn dot(&self, out: &mut [u8], at: Vec2, colour: [u8; 3]) {
        let at = at.floor().as_ivec2();
        let [w, h] = self.size.map(u32::cast_signed);
        if (0..w).contains(&at.x) && (0..h).contains(&at.y) {
            let i = 4 * (at.x + at.y * w) as usize;
            out[i..i + 3].copy_from_slice(&colour);
        }
    }

    /// A white disc in a black ring.
    #[allow(clippy::cast_precision_loss)]
    fn draw_mark(&self, out: &mut [u8], at: Vec2) {
        let at = at * Vec2::new(self.size[0] as f32, self.size[1] as f32);
        let mut y = -MARK_PX;
        while y <= MARK_PX {
            let mut x = -MARK_PX;
            while x <= MARK_PX {
                let away = Vec2::new(x, y).length();
                if away <= MARK_PX {
                    self.dot(out, at + Vec2::new(x, y), if away > MARK_PX - 1.5 { [0; 3] } else { [255; 3] });
                }
                x += 1.0;
            }
            y += 1.0;
        }
    }
}
