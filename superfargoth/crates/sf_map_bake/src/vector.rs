//! The vector pass (map.md "Map bake"): coast stroke and shallow band from the water field, roads per
//! kind of route, place footprints, all anti-aliased by `tiny-skia`, drawn over a level-0 tile. No labels.

use glam::Vec2;
use tiny_skia::{FillRule, IntSize, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Transform};

use crate::style::{FootprintStyle, MapStyle, Stroke};

/// What the pass draws over a tile; every position is in tile pixels.
pub(crate) struct VectorInput<'a> {
    pub style: &'a MapStyle,
    /// Water depth per sample on the `(n + 2)`-square grid whose sample `k` sits at tile pixel
    /// `k - 0.5` (the raster pass's bordered grid), `n` = the tile size.
    pub water: &'a [f32],
    pub n: u32,
    /// Route polylines by kind, in tile pixels.
    pub roads: &'a [(String, Vec<Vec2>)],
    /// Footprint polygons, in tile pixels.
    pub footprints: &'a [Vec<Vec2>],
}

fn paint(color: [u8; 4]) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color_rgba8(color[0], color[1], color[2], color[3]);
    p.anti_alias = true;
    p
}

fn sk_stroke(s: Stroke) -> tiny_skia::Stroke {
    tiny_skia::Stroke { width: s.width_px, line_cap: LineCap::Round, line_join: LineJoin::Round, ..tiny_skia::Stroke::default() }
}

/// The zero level set of the water depth as line segments in tile pixels (marching squares; water is
/// depth above 0), the crossing placed by linear interpolation between sample centres.
pub(crate) fn coast_segments(water: &[f32], n: u32) -> Vec<(Vec2, Vec2)> {
    let stride = n as usize + 2;
    let at = |i: usize, j: usize| water[j * stride + i];
    let pos = |i: usize, j: usize| Vec2::new(i as f32 - 0.5, j as f32 - 0.5);
    let cross = |ai: usize, aj: usize, bi: usize, bj: usize| {
        let (va, vb) = (at(ai, aj), at(bi, bj));
        let t = if (vb - va).abs() < f32::EPSILON { 0.5 } else { (-va / (vb - va)).clamp(0.0, 1.0) };
        pos(ai, aj).lerp(pos(bi, bj), t)
    };
    let mut out = Vec::new();
    for j in 0..stride - 1 {
        for i in 0..stride - 1 {
            let code = u8::from(at(i, j) > 0.0)
                | u8::from(at(i + 1, j) > 0.0) << 1
                | u8::from(at(i + 1, j + 1) > 0.0) << 2
                | u8::from(at(i, j + 1) > 0.0) << 3;
            if code == 0 || code == 15 {
                continue;
            }
            let top = || cross(i, j, i + 1, j);
            let right = || cross(i + 1, j, i + 1, j + 1);
            let bottom = || cross(i, j + 1, i + 1, j + 1);
            let left = || cross(i, j, i, j + 1);
            match code {
                1 | 14 => out.push((left(), top())),
                2 | 13 => out.push((top(), right())),
                3 | 12 => out.push((left(), right())),
                4 | 11 => out.push((right(), bottom())),
                6 | 9 => out.push((top(), bottom())),
                7 | 8 => out.push((bottom(), left())),
                5 => {
                    out.push((left(), top()));
                    out.push((right(), bottom()));
                }
                10 => {
                    out.push((top(), right()));
                    out.push((bottom(), left()));
                }
                _ => {}
            }
        }
    }
    out
}

fn stroke_lines(map: &mut Pixmap, lines: &[(Vec2, Vec2)], s: Stroke) {
    if s.width_px <= 0.0 || s.color[3] == 0 || lines.is_empty() {
        return;
    }
    let mut pb = PathBuilder::new();
    for (a, b) in lines {
        pb.move_to(a.x, a.y);
        pb.line_to(b.x, b.y);
    }
    if let Some(path) = pb.finish() {
        map.stroke_path(&path, &paint(s.color), &sk_stroke(s), Transform::identity(), None);
    }
}

fn polygon(pts: &[Vec2]) -> Option<tiny_skia::Path> {
    let mut pb = PathBuilder::new();
    let (first, rest) = pts.split_first()?;
    pb.move_to(first.x, first.y);
    for p in rest {
        pb.line_to(p.x, p.y);
    }
    pb.close();
    pb.finish()
}

fn draw_footprint(map: &mut Pixmap, pts: &[Vec2], f: &FootprintStyle) {
    if pts.len() < 3 {
        return;
    }
    let Some(path) = polygon(pts) else { return };
    if f.fill[3] > 0 {
        map.fill_path(&path, &paint(f.fill), FillRule::Winding, Transform::identity(), None);
    }
    if f.outline.width_px > 0.0 && f.outline.color[3] > 0 {
        map.stroke_path(&path, &paint(f.outline.color), &sk_stroke(f.outline), Transform::identity(), None);
    }
}

/// Draws the pass over `rgba` (an opaque `n x n` tile, straight alpha = premultiplied).
pub(crate) fn draw(rgba: Vec<u8>, input: &VectorInput<'_>) -> Vec<u8> {
    let Some(size) = IntSize::from_wh(input.n, input.n) else { return rgba };
    let Some(mut map) = Pixmap::from_vec(rgba.clone(), size) else { return rgba };
    let style = input.style;
    let coast = coast_segments(input.water, input.n);
    if let Some(band) = &style.shallow_band {
        stroke_lines(&mut map, &coast, *band);
    }
    stroke_lines(&mut map, &coast, style.coast);
    for road in &style.roads {
        let mut pb = PathBuilder::new();
        for (kind, pts) in input.roads {
            if *kind != road.kind || pts.len() < 2 {
                continue;
            }
            pb.move_to(pts[0].x, pts[0].y);
            for p in &pts[1..] {
                pb.line_to(p.x, p.y);
            }
        }
        if road.stroke.width_px > 0.0
            && road.stroke.color[3] > 0
            && let Some(path) = pb.finish()
        {
            map.stroke_path(&path, &paint(road.stroke.color), &sk_stroke(road.stroke), Transform::identity(), None);
        }
    }
    if let Some(f) = &style.footprint {
        for pts in input.footprints {
            draw_footprint(&mut map, pts, f);
        }
    }
    map.take()
}
