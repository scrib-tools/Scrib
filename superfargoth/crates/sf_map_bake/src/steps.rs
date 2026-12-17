//! The four map steps (map.md "Map bake") on `sf_bake`, over the adapter's [`MapSource`]:
//!
//! - `map.index`, subject `<layer>|<style>`: the tile grid under the size budget ([`MapIndex`]).
//! - `map.px` (internal), subject `<layer>|<style>|<level>|<x>|<y>`: one tile as RGBA8 sRGB, 256 px.
//!   Level 0 is the raster pass (or an authored image) plus the vector pass; level `n` is its four
//!   children's `map.px` box-filtered in linear light, never decoded BC7.
//! - `map.tile`, the same subject: that tile as a BC7 sRGB KTX2.
//! - `map.regions`, subject `<layer>`: the region index per reveal cell ([`RegionCells`]).
//!
//! Authored beats derived: `map/<layer>/<style>.png` replaces the raster pass (it covers the layer's
//! bounds), `map/<layer>/<style>/<level>/<x>_<y>.png` replaces one tile.

use std::io::Cursor;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use glam::Vec2;
use sf_bake::{BakeError, Baker, Digest, PlanCx, ProductKey, RunCx, Step};
use sf_map::{MapLayerId, Rect2, TILE_PX, TileId};
use sf_records::RecordId;
use sf_texture::ktx2_out::{Bc7Quality, encode_bc7, write_ktx2_bc7};

use crate::index::{
    INDEX_FORMAT, MapIndex, RegionAnchor, authored_image_path, authored_tile_path, index_subject, parse_index_subject, parse_tile_subject,
    pyramid_mib, regions_subject, tile_bytes, tile_subject, tiles_per_level,
};
use crate::params::BakeParams;
use crate::raster::{Samples, box4, hillshade, paper_multiply, shaded, terrain_color, water_color};
use crate::regions::{REGIONS_FORMAT, RegionCells};
use crate::source::{Grid, MapSource};
use crate::style::{ColorRule, MapStyle};
use crate::vector::{VectorInput, draw};

pub const MAP_INDEX: &str = "map.index";
pub const MAP_PX: &str = "map.px";
pub const MAP_TILE: &str = "map.tile";
pub const MAP_REGIONS: &str = "map.regions";

const N: u32 = TILE_PX; // tunables: const (map.md "Budgets and tunables": tile size)

/// A decoded authored image.
struct Image {
    w: u32,
    h: u32,
    rgba: Vec<u8>,
}

/// What the four steps share: the adapter's source and the bake's tunable values.
pub struct MapBake {
    source: Arc<dyn MapSource>,
    params: BakeParams,
    /// The last authored whole-layer image, by content (decoded once for all of a layer's tiles).
    image: Mutex<Option<(Digest, Arc<Image>)>>,
}

/// Registers `map.index`, `map.px`, `map.tile` and `map.regions` on `baker`.
pub fn register_steps(baker: &mut Baker, source: Arc<dyn MapSource>, params: BakeParams) {
    let bake = Arc::new(MapBake { source, params, image: Mutex::new(None) });
    for kind in [Kind::Index, Kind::Px, Kind::Tile, Kind::Regions] {
        baker.register(MapStep { kind, bake: Arc::clone(&bake) });
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Index,
    Px,
    Tile,
    Regions,
}

struct MapStep {
    kind: Kind,
    bake: Arc<MapBake>,
}

fn bad(what: &str, subject: &str) -> BakeError {
    BakeError::Other(format!("{what}: bad subject {subject:?}"))
}

impl Step for MapStep {
    fn id(&self) -> &'static str {
        match self.kind {
            Kind::Index => MAP_INDEX,
            Kind::Px => MAP_PX,
            Kind::Tile => MAP_TILE,
            Kind::Regions => MAP_REGIONS,
        }
    }

    fn version(&self) -> u32 {
        1
    }

    fn plan(&self, subject: &str, cx: &mut PlanCx) -> Result<(), BakeError> {
        cx.param("map.params", self.bake.params.bytes());
        match self.kind {
            Kind::Index | Kind::Regions => {}
            Kind::Px | Kind::Tile => {
                let (layer, style, _) = parse_tile_subject(subject).ok_or_else(|| bad(self.id(), subject))?;
                cx.product(MAP_INDEX, index_subject(&layer, &style));
                if self.kind == Kind::Tile {
                    cx.product(MAP_PX, subject);
                }
            }
        }
        Ok(())
    }

    fn run(&self, subject: &str, cx: &mut RunCx<'_>) -> Result<Vec<u8>, BakeError> {
        match self.kind {
            Kind::Index => self.bake.run_index(subject, cx),
            Kind::Regions => self.bake.run_regions(subject, cx),
            Kind::Px => self.bake.run_px(subject, cx),
            Kind::Tile => {
                let px = cx.product(MAP_PX, subject)?;
                let blocks = encode_bc7(&px, N, N, Bc7Quality::Fast);
                Ok(write_ktx2_bc7(N, N, true, &[blocks]))
            }
        }
    }

    /// BC7 and PNG-like pixels barely compress; raw pixels do.
    fn compress(&self) -> bool {
        self.kind != Kind::Tile
    }
}

fn region_lookup(cells: &RegionCells, at: Vec2) -> u16 {
    cells.index_at(at)
}

impl MapBake {
    fn layer(&self, cx: &mut RunCx<'_>, id: &MapLayerId) -> Result<sf_map::MapLayer, BakeError> {
        self.source.layer(cx, id)?.ok_or_else(|| BakeError::Other(format!("map layer {:?} does not exist", id.0.as_str())))
    }

    fn style(&self, cx: &mut RunCx<'_>, id: &RecordId) -> Result<MapStyle, BakeError> {
        self.source.style(cx, id)?.ok_or_else(|| BakeError::Other(format!("map style {:?} does not exist", id.as_str())))
    }

    fn index_of(cx: &mut RunCx<'_>, layer: &MapLayerId, style: &RecordId) -> Result<MapIndex, BakeError> {
        let bytes = cx.product(MAP_INDEX, &index_subject(layer, style))?;
        MapIndex::decode(&bytes).map_err(|e| BakeError::Other(format!("map index: {e}")))
    }

    fn regions_of(cx: &mut RunCx<'_>, layer: &MapLayerId) -> Result<RegionCells, BakeError> {
        let bytes = cx.product(MAP_REGIONS, &regions_subject(layer))?;
        RegionCells::decode(&bytes).map_err(|e| BakeError::Other(format!("region cells: {e}")))
    }

    fn run_regions(&self, subject: &str, cx: &mut RunCx<'_>) -> Result<Vec<u8>, BakeError> {
        let id = MapLayerId::new(subject);
        let layer = self.layer(cx, &id)?;
        let mut regions = self.source.regions(cx, &id)?;
        regions.sort_by(|a, b| a.id.cmp(&b.id));
        if regions.len() > usize::from(u16::MAX) {
            return Err(BakeError::Other(format!("{} regions do not fit a u16 raster", regions.len())));
        }
        let ids: Vec<String> = regions.iter().map(|r| r.id.as_str().to_owned()).collect();
        let cell_m = layer.reveal_cell_m.unwrap_or(self.params.reveal_cell_m);
        let size = layer.bounds_m.size();
        // The grid `RevealGrid::new` makes for the same bounds and cell size.
        let (w, h) = (((size.x / cell_m).ceil() as u32).max(1), ((size.y / cell_m).ceil() as u32).max(1));
        let mut cells = Vec::with_capacity(w as usize * h as usize);
        if ids.is_empty() {
            cells.resize(w as usize * h as usize, 0);
        } else {
            for j in 0..h {
                for i in 0..w {
                    let at = layer.bounds_m.min + (Vec2::new(i as f32, j as f32) + 0.5) * cell_m;
                    let index = match self.source.region_at(cx, &id, at)? {
                        Some(r) => ids.iter().position(|x| x == r.as_str()).map_or(0, |k| k as u16 + 1),
                        None => 0,
                    };
                    cells.push(index);
                }
            }
        }
        Ok(RegionCells { format: REGIONS_FORMAT, origin: layer.bounds_m.min, cell_m, w, h, ids, cells }.encode())
    }

    fn run_index(&self, subject: &str, cx: &mut RunCx<'_>) -> Result<Vec<u8>, BakeError> {
        let (layer_id, style_id) = parse_index_subject(subject).ok_or_else(|| bad(MAP_INDEX, subject))?;
        let layer = self.layer(cx, &layer_id)?;
        self.style(cx, &style_id)?;
        let bounds = layer.bounds_m;
        let size = bounds.size();
        if !(size.x > 0.0 && size.y > 0.0) {
            return Err(BakeError::Other(format!("map layer {:?} has no area", layer_id.0.as_str())));
        }
        let requested = if layer.m_per_px > 0.0 { layer.m_per_px } else { self.params.m_per_px };
        let mut m_per_px = requested;
        while pyramid_mib(&tiles_per_level(size, m_per_px)) > self.params.max_mib && m_per_px < 1.0e7 {
            m_per_px *= 2.0;
        }
        let tiles = tiles_per_level(size, m_per_px);
        let coarsened = m_per_px > requested;
        if coarsened {
            log::warn!(
                "map: coarsened {} style={} m_per_px {requested} -> {m_per_px} (over map.bake.max_mib={} MiB)",
                layer_id.0.as_str(),
                style_id.as_str(),
                self.params.max_mib
            );
        }
        let authored = cx.file_exists(&authored_image_path(layer_id.0.as_str(), style_id.as_str()))?;
        // Is there a route graph at all? Ask for a tile-sized rectangle at the centre.
        let probe = Rect2::new(bounds.centre(), bounds.centre() + Vec2::splat(N as f32 * m_per_px));
        let roads = self.source.routes(cx, &layer_id, &probe)?.is_some();
        let cells = Self::regions_of(cx, &layer_id)?;
        let region_anchors = region_anchors(&cells);
        let index = MapIndex {
            format: INDEX_FORMAT,
            layer: layer_id.0.as_str().to_owned(),
            style: style_id.as_str().to_owned(),
            bounds_m: bounds,
            m_per_px,
            requested_m_per_px: requested,
            coarsened,
            levels: tiles.len() as u8,
            tiles_per_level: tiles,
            authored,
            roads,
            region_anchors,
        };
        Ok(index.encode())
    }

    fn run_px(&self, subject: &str, cx: &mut RunCx<'_>) -> Result<Vec<u8>, BakeError> {
        let (layer_id, style_id, tile) = parse_tile_subject(subject).ok_or_else(|| bad(MAP_PX, subject))?;
        let index = Self::index_of(cx, &layer_id, &style_id)?;
        if !index.has_tile(tile) {
            return Err(BakeError::Other(format!("{subject}: no such tile")));
        }
        // One authored tile replaces whatever the bake would make there.
        let path = authored_tile_path(layer_id.0.as_str(), style_id.as_str(), tile);
        if cx.file_exists(&path)? {
            let image = decode_png(&cx.read_file(&path)?).map_err(|e| BakeError::Other(format!("{path}: {e}")))?;
            if (image.w, image.h) != (N, N) {
                return Err(BakeError::Other(format!("{path}: an authored tile is {N}x{N} px, this is {}x{}", image.w, image.h)));
            }
            return Ok(image.rgba);
        }
        let style = self.style(cx, &style_id)?;
        if tile.level == 0 { self.level0(cx, &index, &layer_id, &style_id, &style, tile) } else { Self::parent(cx, &index, &layer_id, &style_id, &style, tile) }
    }

    fn parent(
        cx: &mut RunCx<'_>,
        index: &MapIndex,
        layer: &MapLayerId,
        style_id: &RecordId,
        style: &MapStyle,
        t: TileId,
    ) -> Result<Vec<u8>, BakeError> {
        let background = [style.background[0], style.background[1], style.background[2], 255];
        let mut children: Vec<Option<Vec<u8>>> = Vec::with_capacity(4);
        for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            let c = TileId { level: t.level - 1, x: t.x * 2 + dx, y: t.y * 2 + dy };
            children.push(if index.has_tile(c) { Some(cx.product(MAP_PX, &tile_subject(layer, style_id, c))?) } else { None });
        }
        let half = N / 2;
        let texel = |child: usize, x: u32, y: u32| -> [u8; 4] {
            match &children[child] {
                Some(px) => {
                    let o = (y * N + x) as usize * 4;
                    [px[o], px[o + 1], px[o + 2], px[o + 3]]
                }
                None => background,
            }
        };
        let mut out = vec![0u8; (N * N * 4) as usize];
        for j in 0..N {
            for i in 0..N {
                let child = ((j / half) * 2 + i / half) as usize;
                let (x, y) = ((i % half) * 2, (j % half) * 2);
                let px = box4([texel(child, x, y), texel(child, x + 1, y), texel(child, x, y + 1), texel(child, x + 1, y + 1)]);
                out[((j * N + i) * 4) as usize..][..4].copy_from_slice(&px);
            }
        }
        Ok(out)
    }

    fn authored_image(&self, cx: &mut RunCx<'_>, layer: &str, style: &str) -> Result<Arc<Image>, BakeError> {
        let path = authored_image_path(layer, style);
        let bytes = cx.read_file(&path)?;
        let digest = Digest::of(&bytes);
        let mut slot = self.image.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((d, image)) = slot.as_ref()
            && *d == digest
        {
            return Ok(Arc::clone(image));
        }
        let image = Arc::new(decode_png(&bytes).map_err(|e| BakeError::Other(format!("{path}: {e}")))?);
        *slot = Some((digest, Arc::clone(&image)));
        Ok(image)
    }

    #[allow(clippy::too_many_lines, reason = "one tile: raster pass, vector pass, paper")]
    fn level0(
        &self,
        cx: &mut RunCx<'_>,
        index: &MapIndex,
        layer: &MapLayerId,
        style_id: &RecordId,
        style: &MapStyle,
        t: TileId,
    ) -> Result<Vec<u8>, BakeError> {
        let mpp = index.m_per_px;
        let origin = index.tile_min(t);
        let bounds = index.bounds_m;
        let bg = style.background;
        let n2 = N + 2;
        let grid = Grid { origin, step_m: mpp, w: N, h: N };
        let bordered = Grid { origin: origin - Vec2::splat(mpp), step_m: mpp, w: n2, h: n2 };
        let count = (N * N) as usize;
        let check = |what: &str, got: usize, want: usize| {
            if got == want { Ok(()) } else { Err(BakeError::Other(format!("the map source returned {got} {what} samples, {want} wanted"))) }
        };
        let water = self.source.water_depth(cx, layer, &bordered)?;
        check("water", water.len(), (n2 * n2) as usize)?;
        let inside = |p: Vec2| bounds.contains(p);
        let mut rgba = vec![255u8; count * 4];

        if index.authored {
            let image = self.authored_image(cx, layer.0.as_str(), style_id.as_str())?;
            let size = bounds.size();
            for j in 0..N {
                for i in 0..N {
                    let p = grid.at(i, j);
                    let c = if inside(p) {
                        let uv = (p - bounds.min) / size * Vec2::new(image.w as f32, image.h as f32) - 0.5;
                        sample_bilinear(&image, uv)
                    } else {
                        [bg[0], bg[1], bg[2], 255]
                    };
                    rgba[((j * N + i) * 4) as usize..][..4].copy_from_slice(&c);
                }
            }
        } else {
            let heights = self.source.heights(cx, layer, &bordered)?;
            check("height", heights.len(), (n2 * n2) as usize)?;
            let exaggeration = style.exaggeration.unwrap_or(self.params.relief_exaggeration);
            let light = hillshade(&heights, N, N, mpp, exaggeration, style.light_azimuth_deg, style.light_altitude_deg);
            let (albedo, layers) = match &style.color {
                ColorRule::Macro | ColorRule::Layers(_) => (
                    self.source.macro_albedo(cx, layer, &grid)?,
                    if matches!(style.color, ColorRule::Layers(_)) { self.source.terrain_layers(cx, layer, &grid)? } else { None },
                ),
                _ => (None, None),
            };
            let regions = if matches!(style.color, ColorRule::Regions(_)) { Some(Self::regions_of(cx, layer)?) } else { None };
            for j in 0..N {
                for i in 0..N {
                    let (k, hk) = ((j * N + i) as usize, ((j + 1) * n2 + i + 1) as usize);
                    let p = grid.at(i, j);
                    let c = if !inside(p) {
                        bg
                    } else if water[hk] > 0.0 {
                        water_color(&style.water, water[hk])
                    } else {
                        let base = terrain_color(&Samples {
                            height: heights[hk],
                            albedo: albedo.as_ref().and_then(|a| a.get(k).copied()),
                            layer: layers.as_ref().and_then(|l| l.get(k).copied()),
                            region: regions.as_ref().map_or(0, |r| region_lookup(r, p)),
                            rule: &style.color,
                            background: bg,
                        });
                        shaded(base, light[k], style.shade_strength)
                    };
                    rgba[k * 4..k * 4 + 3].copy_from_slice(&c);
                }
            }
        }

        // Vector pass: coast, roads, footprints.
        let margin = style.roads.iter().map(|r| r.stroke.width_px).fold(0.0_f32, f32::max).max(1.0) * mpp;
        let tile_rect = Rect2::new(origin - Vec2::splat(margin), origin + Vec2::splat(N as f32 * mpp + margin));
        let to_px = |p: Vec2| (p - origin) / mpp;
        let roads: Vec<(String, Vec<Vec2>)> = if style.roads.is_empty() || !index.roads {
            Vec::new()
        } else {
            self.source
                .routes(cx, layer, &tile_rect)?
                .unwrap_or_default()
                .into_iter()
                .map(|r| (r.kind, r.points.into_iter().map(to_px).collect()))
                .collect()
        };
        let footprints: Vec<Vec<Vec2>> = if style.footprint.is_none() {
            Vec::new()
        } else {
            self.source
                .places(cx, layer)?
                .into_iter()
                .filter_map(|p| p.footprint)
                .filter(|poly| Rect2::of_points(poly).is_some_and(|b| b.min.x <= tile_rect.max.x && b.max.x >= tile_rect.min.x && b.min.y <= tile_rect.max.y && b.max.y >= tile_rect.min.y))
                .map(|poly| poly.into_iter().map(to_px).collect())
                .collect()
        };
        let mut rgba = draw(rgba, &VectorInput { style, water: &water, n: N, roads: &roads, footprints: &footprints });

        if let Some(paper) = style.paper.filter(|p| p.strength > 0.0) {
        let base = (origin - bounds.min) / mpp;
            for j in 0..N {
                for i in 0..N {
                    let k = ((j * N + i) * 4) as usize;
                    paper_multiply(&paper, &mut rgba[k..k + 4], (base.x + i as f32, base.y + j as f32));
                }
                }
        }
        Ok(rgba)
    }
}

fn region_anchors(cells: &RegionCells) -> Vec<RegionAnchor> {
    let mut sum = vec![(0.0_f64, 0.0_f64, 0u64); cells.ids.len()];
    for j in 0..cells.h {
        for i in 0..cells.w {
            let k = cells.cells[(j * cells.w + i) as usize];
            if k > 0 {
                let s = &mut sum[usize::from(k) - 1];
                s.0 += f64::from(i) + 0.5;
                s.1 += f64::from(j) + 0.5;
                s.2 += 1;
            }
        }
    }
    cells
        .ids
        .iter()
        .zip(sum)
        .filter(|(_, s)| s.2 > 0)
        .map(|(id, s)| RegionAnchor {
            region: id.clone(),
            at: cells.origin + Vec2::new((s.0 / s.2 as f64) as f32, (s.1 / s.2 as f64) as f32) * cells.cell_m,
        })
        .collect()
}

fn sample_bilinear(img: &Image, uv: Vec2) -> [u8; 4] {
    let (x0, y0) = (uv.x.floor(), uv.y.floor());
    let (fx, fy) = (uv.x - x0, uv.y - y0);
    let at = |x: f32, y: f32| {
        let (xi, yi) = ((x.max(0.0) as u32).min(img.w - 1), (y.max(0.0) as u32).min(img.h - 1));
        let o = ((yi * img.w + xi) * 4) as usize;
        [img.rgba[o], img.rgba[o + 1], img.rgba[o + 2], img.rgba[o + 3]]
    };
    let (a, b, c, d) = (at(x0, y0), at(x0 + 1.0, y0), at(x0, y0 + 1.0), at(x0 + 1.0, y0 + 1.0));
    let mut out = [255u8; 4];
    for ch in 0..3 {
        let top = f32::from(a[ch]) * (1.0 - fx) + f32::from(b[ch]) * fx;
        let bot = f32::from(c[ch]) * (1.0 - fx) + f32::from(d[ch]) * fx;
        out[ch] = (top * (1.0 - fy) + bot * fy + 0.5) as u8;
    }
    out
}

/// Decodes a PNG of any colour type to RGBA8.
fn decode_png(bytes: &[u8]) -> Result<Image, String> {
    let mut dec = png::Decoder::new(Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().map_err(|e| e.to_string())?;
    let mut buf = vec![0; reader.output_buffer_size().ok_or("image too large")?];
    let info = reader.next_frame(&mut buf).map_err(|e| e.to_string())?;
    let data = &buf[..info.buffer_size()];
    let rgba: Vec<u8> = match info.color_type {
        png::ColorType::Rgba => data.to_vec(),
        png::ColorType::Rgb => data.as_chunks::<3>().0.iter().flat_map(|p| [p[0], p[1], p[2], 255]).collect(),
        png::ColorType::Grayscale => data.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        png::ColorType::GrayscaleAlpha => data.as_chunks::<2>().0.iter().flat_map(|p| [p[0], p[0], p[0], p[1]]).collect(),
        png::ColorType::Indexed => return Err("indexed PNG was not expanded".into()),
    };
    Ok(Image { w: info.width, h: info.height, rgba })
}

/// The result of [`bake_layer`].
#[derive(Clone, Debug)]
pub struct LayerBake {
    pub index: MapIndex,
    pub index_digest: Digest,
    pub regions_digest: Digest,
    /// `map.tile` product of every tile of the pyramid.
    pub tiles: Vec<(TileId, Digest)>,
    pub mib: f32,
    pub wall_ms: u128,
}

/// Bakes one layer under one style: the index, the region raster and every tile, in parallel on `baker`'s
/// pool, then logs `map: bake <layer> style=<id> levels=L tiles=T MiB=M wall_ms=W`. Register the steps with
/// [`register_steps`] first. A layer without a route graph bakes without roads and says so.
pub fn bake_layer(baker: &Baker, layer: &MapLayerId, style: &RecordId) -> Result<LayerBake, BakeError> {
    let start = Instant::now();
    let index_digest = baker.product(&ProductKey::new(MAP_INDEX, index_subject(layer, style)))?;
    let index = MapIndex::decode(&baker.store().get(&index_digest)?).map_err(|e| BakeError::Other(format!("map index: {e}")))?;
    if !index.roads {
        log::warn!("map: no route graph for {}: baking without roads", index.layer);
    }
    let mut keys = vec![ProductKey::new(MAP_REGIONS, regions_subject(layer))];
    let tiles: Vec<TileId> = index.tiles().collect();
    keys.extend(tiles.iter().map(|&t| ProductKey::new(MAP_TILE, tile_subject(layer, style, t))));
    let report = baker.bake(&keys);
    if let Some((key, err)) = report.failures().next() {
        return Err(BakeError::Other(format!("{key}: {err}")));
    }
    let digests: Vec<Digest> = report.products.iter().filter_map(|(_, r)| r.as_ref().ok().copied()).collect();
    let regions_digest = digests[0];
    let tiles: Vec<(TileId, Digest)> = tiles.into_iter().zip(digests.into_iter().skip(1)).collect();
    // Every tile is the same size: one KTX2 file of one BC7 level.
    let one = match tiles.first() {
        Some((_, d)) => baker.store().get(d)?.len(),
        None => tile_bytes(),
    };
    let mib = (tiles.len() as f64 * one as f64 / (1024.0 * 1024.0)) as f32;
    let wall_ms = start.elapsed().as_millis();
    log::info!(
        "map: bake {} style={} levels={} tiles={} MiB={mib:.1} wall_ms={wall_ms}",
        index.layer,
        index.style,
        index.levels,
        tiles.len()
    );
    Ok(LayerBake { index, index_digest, regions_digest, tiles, mib, wall_ms })
}
