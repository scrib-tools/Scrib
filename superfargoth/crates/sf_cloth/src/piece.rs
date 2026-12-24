//! A part of a model made ready to hang ([`sheets`]): split into its separate cloths, each laid on its sheet, drawn once instead of from
//! two sides, and divided finely enough to bend.

use std::collections::HashMap;

use glam::Vec3;

use crate::mesh::cells;
use crate::{BendSettings, ClothFit, ClothKind, ClothPart, Hold, fit};

/// Triangles with what their corners carry. `uvs` and `colors` are empty when the model has none.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Geometry {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub colors: Vec<[f32; 4]>,
    pub indices: Vec<u32>,
}

/// One cloth of a part, in the model's space.
#[derive(Clone, Debug, PartialEq)]
pub struct Sheet {
    pub fit: ClothFit,
    pub mesh: Geometry,
    /// Cloth space of each vertex: `u`, `v`, distance off the sheet.
    pub cloth: Vec<[f32; 3]>,
}

/// Vertices this near each other are one corner, in the model's metres.
const WELD: f32 = 1e-4; // tunables: const (a check: told from rounding errors)
/// How far off its sheet a piece may be, as a share of its shorter side. A pole or a beam is half as thick as it is wide.
const FLATTEST: f32 = 0.3; // tunables: const (a check: told from a solid thing)
/// Halvings of one edge at most.
const PASSES: usize = 16; // tunables: const (a check: an end for what never gets small enough)

/// The cloths `part` holds, by `rule` and of `kind`. All of its pieces or none: one that is no sheet, or whose shorter side is under
/// `smallest`, refuses the whole part, which then stays the model's own. `rest` is the middle of the model's other parts.
pub fn sheets(part: &Geometry, rule: &ClothPart, kind: &ClothKind, rest: Option<Vec3>, smallest: f32, settings: &BendSettings) -> Result<Vec<Sheet>, String> {
    let hold = kind.held.hold()?;
    let top = Vec3::from(rule.top);
    let mut sheets = Vec::new();
    for piece in part.pieces() {
        let look = piece.look().ok_or("a piece without area")?;
        let (mut fit, _) = fit(&piece.positions, top, rule.front.map_or(look, Vec3::from))?;
        let shorter = fit.size.0.min(fit.size.1);
        if shorter < smallest || fit.off > FLATTEST * shorter {
            return Err(format!("a piece {:.2} by {:.2} and {:.2} off its sheet: too small, or no sheet", fit.size.0, fit.size.1, fit.off));
        }
        if rule.front.is_none()
            && let Some([u, ..]) = rest.map(|rest| fit.place(rest))
            && ((hold == Hold::Left && u > 0.5) || (hold == Hold::Right && u < 0.5))
        {
            fit = fit.turned();
        }
        let cells = cells(kind, fit.size, settings);
        #[expect(clippy::cast_precision_loss, reason = "a few hundred at most")]
        let cell = (fit.size.0 / cells[0] as f32).min(fit.size.1 / cells[1] as f32);
        // No finer along the longer side than the most cells there: the diagonal of a cell.
        #[expect(clippy::cast_precision_loss, reason = "a few hundred at most")]
        let cell = cell.max(fit.size.0.max(fit.size.1) / settings.max_cells.max(1) as f32);
        let mesh = piece.facing(fit.normal).divided(cell * std::f32::consts::SQRT_2);
        let cloth = mesh.positions.iter().map(|p| fit.place(Vec3::from(*p))).collect();
        sheets.push(Sheet { fit, mesh, cloth });
    }
    if sheets.is_empty() { Err("no triangles".into()) } else { Ok(sheets) }
}

/// The first corner of the piece `i` belongs to.
fn root(joined: &mut [u32], mut i: u32) -> u32 {
    while joined[i as usize] != i {
        joined[i as usize] = joined[joined[i as usize] as usize];
        i = joined[i as usize];
    }
    i
}

impl Geometry {
    fn triangles(&self) -> impl Iterator<Item = [u32; 3]> {
        self.indices.as_chunks::<3>().0.iter().copied()
    }

    /// Twice the area, along the side the triangle is seen from.
    fn turn(&self, t: [u32; 3]) -> Vec3 {
        let [a, b, c] = t.map(|i| Vec3::from(self.positions[i as usize]));
        (b - a).cross(c - a)
    }

    /// The middle of its area, and the area: what several parts' common middle is made of.
    #[must_use]
    pub fn middle(&self) -> Option<(Vec3, f32)> {
        let (sum, area) = self.triangles().fold((Vec3::ZERO, 0.0), |(sum, area), t| {
            let size = 0.5 * self.turn(t).length();
            (sum + t.map(|i| Vec3::from(self.positions[i as usize])).into_iter().sum::<Vec3>() / 3.0 * size, area + size)
        });
        (area > 0.0).then(|| (sum / area, area))
    }

    /// Where its largest triangle looks, the first of several.
    fn look(&self) -> Option<Vec3> {
        let largest = self.triangles().map(|t| self.turn(t)).reduce(|best, n| if n.length() > best.length() * (1.0 + 1e-4) { n } else { best })?;
        largest.try_normalize()
    }

    /// Its connected pieces, corners at one place joined (a seam of the texture does not part it).
    #[must_use]
    pub fn pieces(&self) -> Vec<Self> {
        let mut at: HashMap<[i64; 3], Vec<u32>> = HashMap::new();
        let mut corner: Vec<u32> = Vec::with_capacity(self.positions.len());
        for (i, p) in (0_u32..).zip(&self.positions) {
            let p = Vec3::from(*p);
            #[expect(clippy::cast_possible_truncation, reason = "a grid number")]
            let key = (p / WELD).floor().as_dvec3().to_array().map(|x| x as i64);
            let near = (0..27).find_map(|n| {
                let cell = [key[0] + n / 9 - 1, key[1] + n / 3 % 3 - 1, key[2] + n % 3 - 1];
                at.get(&cell)?.iter().copied().find(|j| p.distance(Vec3::from(self.positions[*j as usize])) <= WELD)
            });
            corner.push(near.unwrap_or(i));
            if near.is_none() {
                at.entry(key).or_default().push(i);
            }
        }
        let mut joined: Vec<u32> = (0..).take(self.positions.len()).collect();
        let triangles: Vec<_> = self.triangles().filter(|t| self.turn(*t).length_squared() > 0.0).collect();
        for t in &triangles {
            let [a, b, c] = t.map(|i| root(&mut joined, corner[i as usize]));
            joined[b as usize] = a;
            let c = root(&mut joined, c);
            joined[c as usize] = a;
        }
        let mut pieces: Vec<(u32, Self, HashMap<u32, u32>)> = Vec::new();
        for t in triangles {
            let of = root(&mut joined, corner[t[0] as usize]);
            let n = pieces.iter().position(|p| p.0 == of).unwrap_or_else(|| {
                pieces.push((of, Self::default(), HashMap::new()));
                pieces.len() - 1
            });
            let (_, piece, taken) = &mut pieces[n];
            for i in t {
                let new = *taken.entry(i).or_insert_with(|| {
                    // The joined corner's place, so that edges that meet are the same to the bit.
                    piece.positions.push(self.positions[corner[i as usize] as usize]);
                    piece.normals.extend(self.normals.get(i as usize));
                    piece.uvs.extend(self.uvs.get(i as usize));
                    piece.colors.extend(self.colors.get(i as usize));
                    u32::try_from(piece.positions.len() - 1).unwrap_or(u32::MAX)
                });
                piece.indices.push(new);
            }
        }
        pieces.into_iter().map(|(_, piece, _)| piece).collect()
    }

    /// Of triangles drawn twice, from both sides, the one that looks to `front`; every one turned to look there.
    fn facing(mut self, front: Vec3) -> Self {
        let mut kept: Vec<[u32; 3]> = Vec::new();
        let mut seen: HashMap<[[u32; 3]; 3], usize> = HashMap::new();
        for t in self.triangles().collect::<Vec<_>>() {
            let mut key = t.map(|i| self.positions[i as usize].map(|x| (x + 0.0).to_bits()));
            key.sort_unstable();
            let looks = self.turn(t).dot(front) >= 0.0;
            match seen.get(&key) {
                Some(n) if looks => kept[*n] = t,
                Some(_) => {}
                None => {
                    seen.insert(key, kept.len());
                    kept.push(t);
                }
            }
        }
        for t in &mut kept {
            if self.turn(*t).dot(front) < 0.0 {
                t.swap(1, 2);
            }
        }
        for normal in &mut self.normals {
            if Vec3::from(*normal).dot(front) < 0.0 {
                *normal = (-Vec3::from(*normal)).to_array();
            }
        }
        // Vertices of the dropped side stay behind unused: `divided` leaves them out.
        self.indices = kept.into_iter().flatten().collect();
        self
    }

    /// The same surface with no edge longer than `longest`. An edge is halved by its length alone, so two triangles that share it stay
    /// joined without a gap, over a seam too.
    #[must_use]
    pub fn divided(&self, longest: f32) -> Self {
        let mut to = self.clone();
        let long = |to: &Self, a: u32, b: u32| Vec3::from(to.positions[a as usize]).distance_squared(Vec3::from(to.positions[b as usize])) > longest * longest;
        for _ in 0..PASSES {
            let mut halves: HashMap<(u32, u32), u32> = HashMap::new();
            let mut next = Vec::with_capacity(to.indices.len() * 2);
            for [a, b, c] in to.triangles().collect::<Vec<_>>() {
                let cut = [(a, b), (b, c), (c, a)].map(|(p, q)| long(&to, p, q).then(|| *halves.entry((p.min(q), p.max(q))).or_insert_with(|| to.halve(p, q))));
                // Turned so that the first edge is cut, and with two cut the third is whole.
                let ([a, b, c], cut) = match cut {
                    [None, Some(_), _] => ([b, c, a], [cut[1], cut[2], cut[0]]),
                    [None | Some(_), None, Some(_)] => ([c, a, b], [cut[2], cut[0], cut[1]]),
                    _ => ([a, b, c], cut),
                };
                match cut {
                    [Some(ab), Some(bc), Some(ca)] => next.extend([a, ab, ca, ab, b, bc, ca, bc, c, ab, bc, ca]),
                    [Some(ab), Some(bc), None] => next.extend([ab, b, bc, a, ab, bc, a, bc, c]),
                    [Some(ab), ..] => next.extend([a, ab, c, ab, b, c]),
                    _ => next.extend([a, b, c]),
                }
            }
            to.indices = next;
            if halves.is_empty() {
                break;
            }
        }
        to.used()
    }

    /// Adds the vertex halfway between two.
    fn halve(&mut self, a: u32, b: u32) -> u32 {
        fn mix<const N: usize>(of: &mut Vec<[f32; N]>, a: u32, b: u32) {
            if let (Some(a), Some(b)) = (of.get(a as usize), of.get(b as usize)) {
                let half = std::array::from_fn(|i| f32::midpoint(a[i], b[i]));
                of.push(half);
            }
        }
        mix(&mut self.positions, a, b);
        mix(&mut self.uvs, a, b);
        mix(&mut self.colors, a, b);
        mix(&mut self.normals, a, b);
        if let Some(normal) = self.normals.last_mut() {
            *normal = Vec3::from(*normal).normalize_or(Vec3::Z).to_array();
        }
        u32::try_from(self.positions.len() - 1).unwrap_or(u32::MAX)
    }

    /// Without the vertices no triangle has.
    fn used(&self) -> Self {
        let mut to = Self::default();
        let mut taken: HashMap<u32, u32> = HashMap::new();
        for i in &self.indices {
            let new = *taken.entry(*i).or_insert_with(|| {
                to.positions.push(self.positions[*i as usize]);
                to.normals.extend(self.normals.get(*i as usize));
                to.uvs.extend(self.uvs.get(*i as usize));
                to.colors.extend(self.colors.get(*i as usize));
                u32::try_from(to.positions.len() - 1).unwrap_or(u32::MAX)
            });
            to.indices.push(new);
        }
        to
    }
}
