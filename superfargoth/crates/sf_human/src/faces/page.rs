//! One page with old and new heads side by side, for the person who judges the likeness.

use std::fmt::Write;

use glam::Vec3;

use super::old::Solid;
use super::picture::{Eye, painted};
use super::{Fitter, Likeness, OldHead, Shot};

pub struct PageRow<'a> {
    pub name: &'a str,
    pub old: &'a OldHead,
    pub found: &'a Likeness,
}

/// The page, one file. `png` packs a picture. `exaggerate`: a column of new faces for each. `pixels`: size of each picture.
#[must_use]
pub fn page(fitter: &Fitter, rows: &[PageRow], exaggerate: &[f32], pixels: u32, png: impl Fn(&Shot) -> Vec<u8>) -> String {
    // tunables: const (how far the second picture of each head is turned)
    const TURNS: [f32; 2] = [0.0, 40.0];
    let mut out = String::from(HEAD);
    for row in rows {
        let f = row.found;
        let state = if f.fits { "" } else { " <b>Not a face this model can make.</b>" };
        let _ = write!(
            out,
            "<section><h2>{}</h2><p>Known {:.0} %. Off by {:.1} mm, the worst twentieth {:.1} mm.{state}</p><div>",
            escape(row.name),
            f.sure * 100.0,
            f.error.0 * 1000.0,
            f.error.1 * 1000.0
        );
        let mut show = |title: &str, shot: &Shot| {
            let _ = write!(out, "<figure><img alt=\"\" src=\"data:image/png;base64,{}\"><figcaption>{}</figcaption></figure>", base64(&png(shot)), escape(title));
        };
        let solid = Solid::new(row.old);
        for turn in TURNS {
            let eye = Eye::new(solid.corners.iter().copied(), turn, pixels);
            show("Old, as painted", &painted(&solid, row.old, &eye));
            show("Old, grey", &eye.lit(&solid.corners, &solid.normals, &solid.triangles, |_, _| [0.4; 3]));
            for &by in exaggerate {
                show(&format!("New, features {by:.1}"), &new_head(fitter, f, by, turn, pixels));
            }
        }
        out.push_str("</div>");
        for note in &f.notes {
            let _ = write!(out, "<p class=n>{}</p>", escape(note));
        }
        out.push_str("</section>");
    }
    out.push_str("</main></body></html>");
    out
}

fn new_head(fitter: &Fitter, found: &Likeness, exaggerate: f32, turn: f32, pixels: u32) -> Shot {
    let person = found.person(exaggerate, fitter.rule.farthest);
    let z: Vec<f64> = fitter.names().iter().map(|n| f64::from(person.get(n).unwrap_or(0.0))).collect();
    let skin = fitter.skin_of(&z);
    let mut normals = vec![Vec3::ZERO; skin.len()];
    for t in &fitter.triangles {
        let n = (skin[t[1]] - skin[t[0]]).cross(skin[t[2]] - skin[t[0]]);
        for &i in t {
            normals[i] += n;
        }
    }
    let eye = Eye::new(skin.iter().copied(), turn, pixels);
    let colour = found.colours.get("skin").copied().unwrap_or([0.4; 3]);
    let marks = found.marks.as_ref().and_then(|m| m.factors(fitter.model.positions.len()));
    let vertices = fitter.vertices();
    eye.lit(&skin, &normals, &fitter.triangles, |t, s| {
        let Some(marks) = &marks else { return colour };
        let [a, b, c] = fitter.triangles[t].map(|i| Vec3::from(marks[vertices[i]]));
        ((a * s.x + b * s.y + c * s.z) * Vec3::from(colour)).to_array()
    })
}

pub(crate) fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('"', "&quot;")
}

pub(crate) fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for part in bytes.chunks(3) {
        let all = part.iter().fold(0_u32, |n, b| n << 8 | u32::from(*b)) << (8 * (3 - part.len()));
        for k in 0..4 {
            out.push(if k <= part.len() { char::from(LETTERS[(all >> (18 - 6 * k)) as usize & 63]) } else { '=' });
        }
    }
    out
}

const HEAD: &str = "<!DOCTYPE html><html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
<title>Old and new heads</title><style>body{margin:0;background:#363638;color:#ddd;font:16px/1.5 Georgia,serif}main{padding:24px}\
section{border-top:1px solid #666;padding:12px 0}h1,h2{font-weight:normal;margin:0}section div{display:flex;flex-wrap:wrap;gap:8px}\
figure{margin:0}img{display:block}figcaption,.n{color:#aaa;font-size:14px}</style></head><body><main><h1>Old and new heads</h1>\
<p>The new heads have no hair and no eyes. Brows, lips and scars are painted faintly on the skin. Judge the shape: would you know the person?</p>";
