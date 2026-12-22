//! The map screen's view-model (map.md "Map screen"), the screen's test surface: where the camera is,
//! which tiles are visible and where they sit on screen, and the labels that survive declutter.
//!
//! Zoom is screen pixels per layer metre. Screen +y points down, as the layer's +z does. The tile pyramid
//! has [`TILE_PX`]-pixel tiles; level 0 is `m_per_px` metres per pixel and each level doubles it.

use std::collections::{BTreeSet, HashMap};

use glam::Vec2;
use sf_ids::PlayerId;
use sf_records::RecordId;

use crate::book::MapBook;
use crate::grid::RevealGrid;
use crate::model::{MapLayer, MapLayerId, MapPlace};
use crate::params::MapParams;
use crate::reveal::DiscoverySource;

/// Tile edge in pixels.
pub const TILE_PX: u32 = 256; // tunables: const (map.md "Budgets and tunables": tile size)

/// One tile of the pyramid.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TileId {
    pub level: u8,
    pub x: u32,
    pub y: u32,
}

impl TileId {
    /// The tile one level up that covers this one.
    #[must_use]
    pub fn parent(self) -> Self {
        Self { level: self.level + 1, x: self.x / 2, y: self.y / 2 }
    }
}

/// Which tiles are loaded right now (the screen's LRU answers).
pub trait TileSource {
    fn has_tile(&self, layer: &MapLayerId, tile: TileId) -> bool;
}

/// A rectangle in screen pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScreenRect {
    pub min: Vec2,
    pub max: Vec2,
}

impl ScreenRect {
    pub fn overlaps(&self, other: &Self) -> bool {
        self.min.x < other.max.x && self.max.x > other.min.x && self.min.y < other.max.y && self.max.y > other.min.y
    }

    fn grown(&self, by: f32) -> Self {
        Self { min: self.min - Vec2::splat(by), max: self.max + Vec2::splat(by) }
    }
}

/// A tile to draw: `tile` is what to draw, `wanted` what the zoom asked for (a loaded ancestor stands in
/// for a missing tile, slippy-map standard).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VisibleTile {
    pub tile: TileId,
    pub wanted: TileId,
    pub rect: ScreenRect,
}

/// Camera of the map screen: per-machine presentation state, never saved.
#[derive(Clone, Debug, PartialEq)]
pub struct MapView {
    pub layer: MapLayerId,
    /// Layer metres at the viewport centre.
    pub centre: Vec2,
    /// Screen pixels per metre.
    pub zoom: f32,
}

impl MapView {
    pub fn new(layer: &MapLayer, viewport: Vec2, params: &MapParams) -> Self {
        let mut v = Self { layer: layer.id.clone(), centre: layer.bounds_m.centre(), zoom: 0.0 };
        v.clamp(layer, viewport, params);
        v
    }

    /// Smallest zoom: the whole layer fits the viewport (never past the largest zoom).
    pub fn zoom_min(layer: &MapLayer, viewport: Vec2, params: &MapParams) -> f32 {
        let size = layer.bounds_m.size();
        (viewport.x / size.x).min(viewport.y / size.y).min(Self::zoom_max(layer, params))
    }

    /// Largest zoom: the finest tile magnified by `map.screen.max_magnify`.
    pub fn zoom_max(layer: &MapLayer, params: &MapParams) -> f32 {
        params.max_magnify / layer.m_per_px
    }

    /// Puts zoom and centre back in range: zoom between the two limits, the view inside the layer (centred
    /// on an axis where the layer is smaller than the viewport).
    pub fn clamp(&mut self, layer: &MapLayer, viewport: Vec2, params: &MapParams) {
        let (lo, hi) = (Self::zoom_min(layer, viewport, params), Self::zoom_max(layer, params));
        self.zoom = if self.zoom.is_finite() { self.zoom.clamp(lo, hi) } else { lo };
        let half = viewport / (2.0 * self.zoom);
        let b = &layer.bounds_m;
        let axis = |c: f32, lo: f32, hi: f32, half: f32| if hi - lo <= 2.0 * half { f32::midpoint(lo, hi) } else { c.clamp(lo + half, hi - half) };
        self.centre = Vec2::new(axis(self.centre.x, b.min.x, b.max.x, half.x), axis(self.centre.y, b.min.y, b.max.y, half.y));
    }

    pub fn world_to_screen(&self, world: Vec2, viewport: Vec2) -> Vec2 {
        (world - self.centre) * self.zoom + viewport * 0.5
    }

    pub fn screen_to_world(&self, screen: Vec2, viewport: Vec2) -> Vec2 {
        (screen - viewport * 0.5) / self.zoom + self.centre
    }

    /// A mouse drag of `delta_px`: the map follows the cursor.
    pub fn pan_px(&mut self, delta_px: Vec2, layer: &MapLayer, viewport: Vec2, params: &MapParams) {
        self.centre -= delta_px / self.zoom;
        self.clamp(layer, viewport, params);
    }

    /// Zooms by `factor` keeping the world point under `cursor_px` where it is (unless a clamp stops it).
    pub fn zoom_about(&mut self, cursor_px: Vec2, factor: f32, layer: &MapLayer, viewport: Vec2, params: &MapParams) {
        let anchor = self.screen_to_world(cursor_px, viewport);
        self.zoom *= factor;
        self.clamp(layer, viewport, params);
        self.centre = anchor - (cursor_px - viewport * 0.5) / self.zoom;
        self.clamp(layer, viewport, params);
    }

    /// The pyramid's top level: one tile covers the whole layer.
    pub fn top_level(layer: &MapLayer) -> u8 {
        let size = layer.bounds_m.size();
        let ratio = size.x.max(size.y) / (TILE_PX as f32 * layer.m_per_px);
        // tunables: const (maths: smallest L with 2^L >= ratio)
        ratio.log2().ceil().max(0.0) as u8
    }

    /// The level whose texels are no coarser than the screen's: finest that is not magnified, else 0.
    pub fn level_for_zoom(&self, layer: &MapLayer) -> u8 {
        let l = (1.0 / (self.zoom * layer.m_per_px)).log2().floor();
        l.clamp(0.0, f32::from(Self::top_level(layer))) as u8
    }

    /// The tiles to draw, coarse first (finer ones draw over a stand-in parent). A tile `source` does not
    /// hold is replaced by its nearest loaded ancestor (once, however many children it stands for); none
    /// loaded at all: nothing for that area.
    pub fn visible_tiles(&self, layer: &MapLayer, viewport: Vec2, source: &dyn TileSource) -> Vec<VisibleTile> {
        let level = self.level_for_zoom(layer);
        let top = Self::top_level(layer);
        let tile_m = TILE_PX as f32 * layer.m_per_px * f32::from(1u16 << level);
        let b = &layer.bounds_m;
        let (w0, w1) = (self.screen_to_world(Vec2::ZERO, viewport), self.screen_to_world(viewport, viewport));
        let count = ((b.size() / tile_m).ceil().as_uvec2()).max(glam::UVec2::ONE);
        let range = |lo: f32, hi: f32, o: f32, n: u32| {
            let a = (((lo - o) / tile_m).floor().max(0.0)) as u32;
            let z = ((((hi - o) / tile_m).ceil() - 1.0).min(n as f32 - 1.0)).max(-1.0);
            (a, z)
        };
        let (x0, x1) = range(w0.x, w1.x, b.min.x, count.x);
        let (y0, y1) = range(w0.y, w1.y, b.min.y, count.y);
        let mut seen = BTreeSet::new();
        let mut out = Vec::new();
        if x1 < 0.0 || y1 < 0.0 {
            return out;
        }
        for y in y0..=y1 as u32 {
            for x in x0..=x1 as u32 {
                let wanted = TileId { level, x, y };
                let mut tile = wanted;
                while !source.has_tile(&self.layer, tile) && tile.level < top {
                    tile = tile.parent();
                }
                if !source.has_tile(&self.layer, tile) || !seen.insert(tile) {
                    continue;
                }
                let span = TILE_PX as f32 * layer.m_per_px * f32::from(1u16 << tile.level);
                let lo = b.min + Vec2::new(tile.x as f32, tile.y as f32) * span;
                let rect = ScreenRect { min: self.world_to_screen(lo, viewport), max: self.world_to_screen(lo + Vec2::splat(span), viewport) };
                out.push(VisibleTile { tile, wanted, rect });
            }
        }
        out.sort_by_key(|t| (std::cmp::Reverse(t.tile.level), t.tile.y, t.tile.x));
        out
    }

    /// Where a player's fog grid sits on screen (the fog mask is drawn over it).
    pub fn fog_rect(&self, grid: &RevealGrid, viewport: Vec2) -> ScreenRect {
        let size = Vec2::new(grid.width() as f32, grid.height() as f32) * grid.cell_m();
        ScreenRect { min: self.world_to_screen(grid.origin(), viewport), max: self.world_to_screen(grid.origin() + size, viewport) }
    }

    /// The labels that could be drawn: discovered places of this layer whose kind's zoom range holds and
    /// whose label box is on screen. `measure` gives a place's label size in pixels (the UI knows its text).
    pub fn label_candidates(
        &self,
        book: &MapBook,
        source: &dyn DiscoverySource,
        player: PlayerId,
        viewport: Vec2,
        measure: &dyn Fn(&MapPlace) -> Vec2,
    ) -> Vec<LabelCandidate> {
        self.named_places(book, source, player)
            .filter_map(|p| self.label(p.id.clone(), book.kind_of(p).label_priority, p.pos, measure(p), viewport))
            .collect()
    }

    /// The places whose name this view may show, wherever they are: discovered, on this layer, their kind's zoom range holds.
    pub fn named_places<'a>(&self, book: &'a MapBook, source: &dyn DiscoverySource, player: PlayerId) -> impl Iterator<Item = &'a MapPlace> {
        book.places().iter().filter(move |p| {
            let kind = book.kind_of(p);
            p.layer == self.layer
                && kind.zoom_min.is_none_or(|z| self.zoom >= z)
                && kind.zoom_max.is_none_or(|z| self.zoom <= z)
                && source.is_discovered(player, &p.id)
        })
    }

    /// The label of something at `at` (layer metres), its box of `size` pixels centred there. `None`: off screen.
    pub fn label(&self, id: RecordId, priority: u8, at: Vec2, size: Vec2, viewport: Vec2) -> Option<LabelCandidate> {
        let anchor = self.world_to_screen(at, viewport);
        let rect = ScreenRect { min: anchor - size * 0.5, max: anchor + size * 0.5 };
        rect.overlaps(&ScreenRect { min: Vec2::ZERO, max: viewport }).then_some(LabelCandidate { id, priority, rect })
    }
}

/// A label that wants a place on screen.
#[derive(Clone, Debug, PartialEq)]
pub struct LabelCandidate {
    pub id: RecordId,
    /// Higher wins.
    pub priority: u8,
    pub rect: ScreenRect,
}

/// Greedy declutter, deterministic: highest priority first, then id; a label is dropped when its box,
/// kept `gap_px` clear, overlaps one already placed. Uses a screen-space bucket grid. The input order does
/// not matter. Returns the placed labels in that same order.
pub fn declutter(mut labels: Vec<LabelCandidate>, gap_px: f32) -> Vec<LabelCandidate> {
    const BUCKET_PX: f32 = 96.0; // tunables: const (a speed knob of the screen-space grid, never a result)
    labels.sort_by(|a, b| b.priority.cmp(&a.priority).then_with(|| a.id.cmp(&b.id)));
    let mut grid: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
    let mut placed: Vec<LabelCandidate> = Vec::new();
    let cells = |r: &ScreenRect| {
        let (a, b) = ((r.min / BUCKET_PX).floor(), (r.max / BUCKET_PX).floor());
        (a.y as i32..=b.y as i32).flat_map(move |y| (a.x as i32..=b.x as i32).map(move |x| (x, y)))
    };
    for l in labels {
        let wide = l.rect.grown(gap_px * 0.5);
        let clash = cells(&wide)
            .filter_map(|c| grid.get(&c))
            .flatten()
            .any(|&i| wide.overlaps(&placed[i].rect.grown(gap_px * 0.5)));
        if clash {
            continue;
        }
        let idx = placed.len();
        for c in cells(&wide) {
            grid.entry(c).or_default().push(idx);
        }
        placed.push(l);
    }
    placed
}
