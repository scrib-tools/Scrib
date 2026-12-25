//! One page with old and new bodies side by side, for the person who judges them.

use std::fmt::Write;

use glam::Vec3;

use super::{Built, OldBody, RaceFitter, ReadTones, skin_factors};
use crate::faces::Shot;
use crate::faces::page::{base64, escape};
use crate::faces::picture::Eye;

pub struct RaceRow<'a> {
    pub name: &'a str,
    pub old: &'a OldBody,
    pub built: &'a Built,
    pub tones: &'a ReadTones,
}

/// A surface to draw, normals smoothed where corners stand in one place of the mesh.
struct Drawn {
    corners: Vec<Vec3>,
    normals: Vec<Vec3>,
    triangles: Vec<[usize; 3]>,
}

impl Drawn {
    fn new(corners: Vec<Vec3>, triangles: Vec<[usize; 3]>) -> Self {
        let mut normals = vec![Vec3::ZERO; corners.len()];
        for t in &triangles {
            let n = (corners[t[1]] - corners[t[0]]).cross(corners[t[2]] - corners[t[0]]);
            for &i in t {
                normals[i] += n;
            }
        }
        Self { corners, normals, triangles }
    }
}

/// The page, one file. `png` packs a picture, `pixels` is the size of each. Old and new stand in one scale.
#[must_use]
pub fn page(fitter: &RaceFitter<'_>, rows: &[RaceRow<'_>], pixels: u32, png: impl Fn(&Shot) -> Vec<u8>) -> String {
    // tunables: const (from the front and from the side)
    const TURNS: [f32; 2] = [0.0, 90.0];
    // tunables: const (a body without a picture is drawn grey)
    const GREY: [f32; 3] = [0.4; 3];
    let human = fitter.human;
    let mut out = String::from(HEAD);
    for row in rows {
        let old = drawn(row.old);
        let new = Drawn::new(
            fitter.vertices(&row.built.shape).into_iter().map(Vec3::from_array).collect(),
            human.surfaces.iter().flat_map(|s| &s.triangles).map(|t| human.vertices_of(*t)).collect(),
        );
        let (tone, factors) = row.tones.skin.as_ref().map_or((GREY, vec![[1.0; 3]; new.corners.len()]), |s| (s.tone, skin_factors(human, s, fitter.rule)));
        // Which part and which of its triangles a drawn one is.
        let of: Vec<(usize, usize)> = row.old.parts.iter().enumerate().flat_map(|(p, part)| (0..part.triangles.len()).map(move |t| (p, t))).collect();
        let painted = |t: usize, s: Vec3| {
            let part = &row.old.parts[of[t].0];
            let Some(picture) = part.picture.as_ref().filter(|_| !part.uvs.is_empty()) else { return GREY };
            let [a, b, c] = part.triangles[of[t].1].map(|i| glam::Vec2::from_array(part.uvs[i as usize]));
            picture.linear(a * s.x + b * s.y + c * s.z)
        };
        let skin = |t: usize, s: Vec3| {
            let [a, b, c] = new.triangles[t].map(|i| Vec3::from_array(factors[i]));
            let factor = (a * s.x + b * s.y + c * s.z).to_array();
            std::array::from_fn(|i| tone[i] * factor[i])
        };
        let _ = write!(out, "<section><h2>{}</h2><div>", escape(row.name));
        for turn in TURNS {
            let eye = Eye::new(old.corners.iter().chain(&new.corners).copied(), turn, pixels);
            for (title, shot) in [("Old", eye.lit(&old.corners, &old.normals, &old.triangles, painted)), ("New", eye.lit(&new.corners, &new.normals, &new.triangles, skin))] {
                let _ = write!(out, "<figure><img alt=\"\" src=\"data:image/png;base64,{}\"><figcaption>{title}</figcaption></figure>", base64(&png(&shot)));
            }
        }
        out.push_str("</div><p>");
        for line in row.built.said(fitter.book) {
            let _ = write!(out, "{}<br>", escape(&line));
        }
        for (region, varied) in &row.tones.painted {
            let _ = write!(out, "{}: painted light and marks left out, lightness varied by {varied:.0} of 100<br>", escape(region));
        }
        out.push_str("</p></section>");
    }
    out.push_str("</main></body></html>");
    out
}

/// The parts one after the other, corners apart where the parts are.
fn drawn(old: &OldBody) -> Drawn {
    let (mut corners, mut triangles) = (Vec::new(), Vec::new());
    for part in &old.parts {
        let first = corners.len();
        corners.extend(part.positions.iter().map(|p| Vec3::from_array(*p)));
        triangles.extend(part.triangles.iter().map(|t| t.map(|i| first + i as usize)));
    }
    Drawn::new(corners, triangles)
}

const HEAD: &str = "<!DOCTYPE html><html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
<title>Old and new bodies</title><style>body{margin:0;background:#363638;color:#ddd;font:16px/1.5 Georgia,serif}main{padding:24px}\
section{border-top:1px solid #666;padding:12px 0}h1,h2{font-weight:normal;margin:0}section div{display:flex;flex-wrap:wrap;gap:8px}\
figure{margin:0}img{display:block}figcaption,p{color:#aaa;font-size:14px}</style></head><body><main><h1>Old and new bodies</h1>\
<p>Old and new stand in one scale. The new bodies have no hair and the average face. Judge size, build and skin.</p>";
