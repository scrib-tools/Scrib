//! The fit: turn, shift, size and the face's numbers together, as one linear system for each step.

use std::collections::{BTreeMap, HashMap};

use glam::{Mat3, Quat, Vec3};

use super::colours::colours;
use super::likeness::{Likeness, source};
use super::marks::marks;
use super::old::{Hit, Solid, bounds, nearest_shares};
use super::picture::Eye;
use super::{FaceRule, FittedHead, Marks, OldHead, OldHeadError, Place};
use crate::HumanModel;
use crate::measures::fit::numbers;
use crate::measures::ruler::spot;
use crate::measures::solve::solve;
use crate::measures::{Book, Point};

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum FitError {
    #[error(transparent)]
    Old(#[from] OldHeadError),
    #[error("the model has {0}")]
    Model(String),
    #[error("the fit found no answer: the old head and the rule do not go together")]
    NoAnswer,
    #[error("the fitted head has {found} vertices, the model's {group:?} has {wanted}: it was made with another model")]
    Fitted { group: String, wanted: usize, found: usize },
}

/// Turn, shift and size: 3 + 3 + 1 unknowns after the numbers.
pub(super) const PLACE: usize = 7;

/// Where the old head sits on the new one: `turn * p * size + shift`.
#[derive(Clone, Copy, Debug)]
pub(super) struct Seat {
    pub turn: Quat,
    pub shift: Vec3,
    pub size: f32,
}

impl Seat {
    pub fn to_new(self, p: Vec3) -> Vec3 {
        self.turn * p * self.size + self.shift
    }

    pub fn to_old(self, p: Vec3) -> Vec3 {
        self.turn.inverse() * (p - self.shift) / self.size
    }
}

/// A place of the model that the numbers move.
#[derive(Clone, Debug)]
pub(super) struct Moving {
    pub(super) rest: Vec3,
    by: Vec<Vec3>,
}

impl Moving {
    pub(super) fn at(&self, z: &[f64]) -> Vec3 {
        #[expect(clippy::cast_possible_truncation, reason = "a weight")]
        self.by.iter().zip(z).fold(self.rest, |p, (b, z)| p + *b * *z as f32)
    }
}

/// A place of the model, where it belongs on the old head, and how far that may be off (one standard deviation).
pub(super) type Held = (Moving, Vec3, f32);

/// A model made ready to be laid on any number of old heads.
pub struct Fitter<'a> {
    pub(super) model: &'a HumanModel,
    pub(super) rule: &'a FaceRule,
    pub(super) points: &'a BTreeMap<String, Point>,
    names: Vec<String>,
    /// The skin that is looked at.
    pub(super) skin: Vec<Moving>,
    /// Its share of the whole skin's surface.
    pub(super) areas: Vec<f32>,
    /// The triangles around each, by places in `skin_all`.
    around: Vec<Vec<[usize; 3]>>,
    /// All skin vertices, for normals.
    skin_all: Vec<Moving>,
    /// Where a vertex of the model is among them.
    pub(super) place: HashMap<usize, usize>,
    pub(super) sample: Vec<usize>,
    pub(super) triangles: Vec<[usize; 3]>,
    border: Vec<bool>,
}

pub(super) struct System {
    pub(super) matrix: Vec<Vec<f64>>,
    pub(super) column: Vec<f64>,
    /// Twice the negative logarithm of how likely this is, without the prior.
    pub(super) cost: f64,
}

impl System {
    pub(super) fn new(size: usize) -> Self {
        Self { matrix: vec![vec![0.0; size]; size], column: vec![0.0; size], cost: 0.0 }
    }

    fn add(&mut self, row: &[f64], rest: f64, weight: f64) {
        for (i, a) in row.iter().enumerate() {
            let w = a * weight;
            self.column[i] += w * rest;
            self.matrix[i][..=i].iter_mut().zip(row).for_each(|(m, b)| *m += w * b);
        }
        self.cost += weight * rest * rest;
    }

    /// Holds the numbers with `prior`, fills the other half and solves; `None` without an answer.
    pub(super) fn answer(&mut self, prior: f32) -> Option<Vec<f64>> {
        let size = self.column.len();
        for i in 0..size {
            // Turn, shift and size are held by nothing but this when too little is seen.
            self.matrix[i][i] += if i + PLACE < size { f64::from(prior) + 1e-6 } else { 1e-6 };
            for j in 0..i {
                self.matrix[j][i] = self.matrix[i][j];
            }
        }
        let x = solve(&self.matrix, std::slice::from_ref(&self.column))?.pop()?;
        x.iter().all(|v| v.is_finite()).then_some(x)
    }
}

/// Writes what a pair of places says into a [`System`].
pub(super) struct Rows {
    row: Vec<f64>,
    numbers: usize,
    middle: Vec3,
}

impl Rows {
    pub(super) fn new(fitter: &Fitter) -> Self {
        Self { row: vec![0.0; fitter.names.len() + PLACE], numbers: fitter.names.len(), middle: fitter.middle() }
    }

    fn add(&mut self, system: &mut System, m: &Moving, q: Vec3, along: Vec3, weight: f32) {
        for (r, b) in self.row.iter_mut().zip(&m.by) {
            *r = f64::from(b.dot(along));
        }
        let arm = q - self.middle;
        let place = [arm.cross(along), along].map(|v| (-v).to_array());
        for (r, v) in self.row[self.numbers..].iter_mut().zip(place.iter().flatten().chain([&-arm.dot(along)])) {
            *r = f64::from(*v);
        }
        system.add(&self.row, f64::from(along.dot(q - m.rest)), f64::from(weight));
    }

    pub(super) fn held(&mut self, system: &mut System, held: &[Held], seat: Seat) {
        for (m, at, sigma) in held {
            for along in [Vec3::X, Vec3::Y, Vec3::Z] {
                self.add(system, m, seat.to_new(*at), along, sigma.powi(-2));
            }
        }
    }
}

pub(super) struct Try {
    pub(super) seat: Seat,
    pub(super) z: Vec<f64>,
    pub(super) cost: f64,
    /// Of the numbers and the place, with the prior in it.
    pub(super) matrix: Vec<Vec<f64>>,
}

impl<'a> Fitter<'a> {
    /// `model` has passed [`HumanModel::check`].
    ///
    /// # Errors
    /// The model has no such numbers or no such skin.
    pub fn new(model: &'a HumanModel, book: &'a Book, rule: &'a FaceRule) -> Result<Self, FitError> {
        let numbers = numbers(model, &rule.numbers);
        if numbers.is_empty() {
            return Err(FitError::Model(format!("no number called {}", rule.numbers.join(" or "))));
        }
        let mut votes = vec![0; model.positions.len()];
        rule.skin.iter().flat_map(|g| model.group(g)).for_each(|&v| votes[v as usize] += 1);
        let all: Vec<usize> = (0..votes.len()).filter(|&v| !rule.skin.is_empty() && votes[v] == rule.skin.len()).collect();
        if all.is_empty() {
            return Err(FitError::Model(format!("no skin in {}", rule.skin.join(" and "))));
        }
        let mut skin_all: Vec<Moving> =
            all.iter().map(|&v| Moving { rest: Vec3::from_array(model.positions[v]), by: vec![Vec3::ZERO; numbers.len()] }).collect();
        let place: HashMap<usize, usize> = all.iter().enumerate().map(|(i, &v)| (v, i)).collect();
        for (n, number) in numbers.iter().enumerate() {
            for &(shape, weight) in &number.parts {
                for (v, offset) in model.shapes[shape].vertices.iter() {
                    if let Some(&i) = place.get(&v) {
                        skin_all[i].by[n] += Vec3::from_array(offset) * weight;
                    }
                }
            }
        }
        let mut border = vec![false; all.len()];
        let mut triangles = Vec::new();
        for t in model.surfaces.iter().flat_map(|s| &s.triangles) {
            let t = t.map(|c| place.get(&(model.corners[c as usize].vertex as usize)).copied());
            if let [Some(a), Some(b), Some(c)] = t {
                triangles.push([a, b, c]);
            } else {
                t.into_iter().flatten().for_each(|i| border[i] = true);
            }
        }
        let every = all.len().div_ceil(rule.samples.max(1) as usize);
        let sample: Vec<usize> = (0..all.len()).step_by(every).collect();
        let mut near = vec![Vec::new(); all.len()];
        let mut area = vec![0.0; all.len()];
        for t in &triangles {
            let [a, b, c] = t.map(|i| skin_all[i].rest);
            for &i in t {
                near[i].push(*t);
                area[i] += (b - a).cross(c - a).length();
            }
        }
        let whole: f32 = sample.iter().map(|&i| area[i]).sum();
        Ok(Self {
            model,
            rule,
            points: &book.points,
            names: numbers.into_iter().map(|n| n.name).collect(),
            skin: sample.iter().map(|&i| skin_all[i].clone()).collect(),
            areas: sample.iter().map(|&i| area[i] / whole.max(f32::MIN_POSITIVE)).collect(),
            around: sample.iter().map(|&i| std::mem::take(&mut near[i])).collect(),
            border,
            skin_all,
            place,
            sample,
            triangles,
        })
    }

    /// Lays the model on an old head. Seconds for a head of a thousand triangles.
    ///
    /// # Errors
    /// The old head is broken, or nothing of it meets the model.
    pub fn fit(&self, old: &OldHead, marks: &Marks) -> Result<Likeness, FitError> {
        old.check()?;
        let solid = Solid::new(old);
        let mut notes = Vec::new();
        let source = self.source(old, marks);
        let marks = self.marks(&solid, marks, &mut notes);
        let starts = match seat_of(&marks) {
            Some(seat) => vec![seat],
            None => self.seats(&solid),
        };
        let tries = starts.into_iter().filter_map(|s| self.follow(&solid, &marks, s));
        let best = tries.min_by(|a, b| a.cost.total_cmp(&b.cost)).ok_or(FitError::NoAnswer)?;
        self.told(old, &solid, best, source, notes)
    }

    /// What there is to say about an answer.
    pub(super) fn told(&self, old: &OldHead, solid: &Solid, best: Try, source: String, mut notes: Vec<String>) -> Result<Likeness, FitError> {
        let place = self.skin_of(&best.z);
        // A snout can be had with a nose nobody has: what counts is the face that will be shown.
        let shown = self.skin_of(&self.inside(&best.z));
        let mut far: Vec<f32> = (0..solid.corners.len())
            .filter(|&c| !solid.open[c])
            .filter_map(|c| self.off(&shown, best.seat.to_new(solid.corners[c])))
            .collect();
        far.sort_by(f32::total_cmp);
        let error = (share_of(&far, 1, 2), share_of(&far, 19, 20));
        let fits = !far.is_empty() && error.1 <= self.rule.fits;
        if !fits {
            notes.push(format!("one corner in twenty lies {:.0} mm or more from the new face: no face this model can make", error.1 * 1000.0));
        }
        #[expect(clippy::cast_possible_truncation, reason = "a weight")]
        let numbers = self.names.iter().cloned().zip(best.z.iter().map(|z| *z as f32)).collect();
        let colours = colours(self, old, solid, best.seat, &place, &best.z, &mut notes);
        let marks = colours.get("skin").and_then(|tone| marks(self, old, solid, best.seat, &place, &best.z, *tone, &mut notes));
        Ok(Likeness {
            source,
            numbers,
            colours,
            marks,
            size: best.seat.size,
            sure: self.sure(best.matrix).ok_or(FitError::NoAnswer)?,
            error,
            fits,
            farthest: self.rule.farthest,
            gap: None,
            notes,
        })
    }

    /// The numbers as they will be shown.
    pub(super) fn inside(&self, z: &[f64]) -> Vec<f64> {
        let farthest = f64::from(self.rule.farthest.max(0.0));
        z.iter().map(|z| z.clamp(-farthest, farthest)).collect()
    }

    /// Names a head, its points, the model and the rule: a [`Likeness`] made from them [is for it](Likeness::is_for).
    #[must_use]
    pub fn source(&self, old: &OldHead, marks: &Marks) -> String {
        source(self, old, marks, None)
    }

    /// [`Self::source`], with a head fitted elsewhere when there is one.
    #[must_use]
    pub fn source_of(&self, old: &OldHead, marks: &Marks, fitted: Option<&FittedHead>) -> String {
        source(self, old, marks, fitted)
    }

    /// The person's skin with these numbers, by places of [`Self::triangles`].
    pub(super) fn skin_of(&self, z: &[f64]) -> Vec<Vec3> {
        self.skin_all.iter().map(|m| m.at(z)).collect()
    }

    /// The model's vertices, by places of [`Self::skin_of`].
    pub(super) fn vertices(&self) -> Vec<usize> {
        let mut out = vec![0; self.skin_all.len()];
        self.place.iter().for_each(|(&v, &i)| out[i] = v);
        out
    }

    pub(super) fn names(&self) -> &[String] {
        &self.names
    }

    /// A named point as the numbers move it: `group#place`, a record or a joint.
    fn named(&self, name: &str) -> Result<Moving, String> {
        let direct = name.split_once('#').and_then(|(group, at)| Some(Point::On { group: group.to_owned(), at: vec![(at.parse().ok()?, 1.0)] }));
        let mut points = BTreeMap::new();
        if let Some(p) = direct.or_else(|| self.points.get(name).cloned()) {
            points.insert(name.to_owned(), p);
        }
        if let Some(Point::On { group, at }) = points.get(name) {
            let vertices = self.model.group(group);
            let known = |&(i, w): &(u32, f32)| Some((&self.skin_all[*self.place.get(&(*vertices.get(i as usize)? as usize))?], w));
            if let Some(parts) = at.iter().map(known).collect::<Option<Vec<_>>>() {
                let by = (0..self.names.len()).map(|n| parts.iter().map(|(m, w)| m.by[n] * *w).sum()).collect();
                return Ok(Moving { rest: parts.iter().map(|(m, w)| m.rest * *w).sum(), by });
            }
        }
        let spot = spot(self.model, &points, name)?;
        let joints: Vec<[f32; 3]> = self.model.joints.iter().map(|j| j.position).collect();
        let rest = spot.at(&self.model.positions, &joints);
        let mut by = Vec::new();
        for n in numbers(self.model, &self.rule.numbers) {
            // Off the skin that is looked at: a joint, an eye. Few, so the shapes are read whole.
            let mut skin = vec![[0.0; 3]; self.model.positions.len()];
            let mut bones = vec![[0.0; 3]; joints.len()];
            for (shape, weight) in n.parts {
                self.model.shapes[shape].vertices.add_to(&mut skin, weight);
                self.model.shapes[shape].joints.add_to(&mut bones, weight);
            }
            by.push(spot.at(&skin, &bones));
        }
        Ok(Moving { rest, by })
    }

    /// Where a named point is on a person.
    pub(super) fn point(&self, name: &str, z: &[f64]) -> Result<Vec3, String> {
        self.named(name).map(|m| m.at(z))
    }

    pub(super) fn marks(&self, solid: &Solid, marks: &Marks, notes: &mut Vec<String>) -> Vec<Held> {
        let mut out = Vec::new();
        let mut views = HashMap::new();
        for mark in &marks.0 {
            let at = match &mark.place {
                Place::At(p) => Some(Vec3::from_array(*p)),
                Place::Picture(uv) => solid.of_uv((*uv).into()).map(|h| h.point),
                Place::View { view, at } => self.rule.views.iter().find(|v| v.name == *view).and_then(|v| {
                    let seen = views.entry(view.as_str()).or_insert_with(|| {
                        Eye::new(solid.corners.iter().copied(), v.turn, self.rule.pixels).draw(&solid.corners, &solid.triangles)
                    });
                    pixel(*at, self.rule.pixels).and_then(|i| seen[i]).map(|(t, s)| solid.hit(t, s).point)
                }),
            };
            let sigma = mark.sigma.unwrap_or(self.rule.point_sigma);
            match (self.named(&mark.point), at) {
                (Ok(point), Some(at)) if at.is_finite() && sigma > 0.0 => out.push((point, at, sigma)),
                (Err(why), _) => notes.push(format!("a point is left out: {why}")),
                _ => notes.push(format!("a point is left out: {} meets no skin of the old head", mark.point)),
            }
        }
        out
    }

    /// Starts without points: both heads upright, faces forward, tops and faces on one another.
    pub(super) fn seats(&self, solid: &Solid) -> Vec<Seat> {
        let (low, high) = solid.bounds();
        let (new_low, new_high) = bounds(self.skin.iter().map(|m| m.rest));
        let wide = (new_high.x - new_low.x) / (high.x - low.x).max(f32::MIN_POSITIVE);
        let seat = |s: &f32| {
            let size = wide * s;
            let shift = Vec3::new((new_low.x + new_high.x - (low.x + high.x) * size) / 2.0, new_high.y - high.y * size, new_high.z - high.z * size);
            Seat { turn: Quat::IDENTITY, shift, size }
        };
        self.rule.sizes.iter().map(seat).collect()
    }

    fn follow(&self, solid: &Solid, marks: &[Held], mut seat: Seat) -> Option<Try> {
        let count = self.names.len();
        let mut z = vec![0.0; count];
        let mut last = None;
        for step in &self.rule.steps {
            for _ in 0..step.times {
                let mut system = self.system(solid, marks, seat, &z, step.reach);
                let x = system.answer(step.prior)?;
                z.copy_from_slice(&x[..count]);
                seat = self.moved(seat, &x[count..]);
                last = Some(system);
            }
        }
        // What this answer costs, not the one before it.
        let reach = self.rule.steps.last()?.reach;
        let cost = self.system(solid, marks, seat, &z, reach).cost + z.iter().map(|z| z * z).sum::<f64>();
        Some(Try { seat, z, cost, matrix: last?.matrix })
    }

    fn middle(&self) -> Vec3 {
        self.skin.iter().zip(&self.areas).map(|(m, a)| m.rest * *a).sum()
    }

    #[expect(clippy::cast_possible_truncation, reason = "a small change of place")]
    pub(super) fn moved(&self, seat: Seat, x: &[f64]) -> Seat {
        let v = |i: usize| Vec3::new(x[i] as f32, x[i + 1] as f32, x[i + 2] as f32);
        let turn = Quat::from_scaled_axis(v(0));
        // A size never turns inside out in one step.
        let size = (x[6] as f32).clamp(-0.3, 0.3) + 1.0;
        let middle = self.middle();
        Seat { turn: (turn * seat.turn).normalize(), shift: turn * (seat.shift - middle) * size + middle + v(3), size: seat.size * size }
    }

    pub(super) fn system(&self, solid: &Solid, marks: &[Held], seat: Seat, z: &[f64], reach: f32) -> System {
        let count = self.names.len();
        let mut system = System::new(count + PLACE);
        let mut rows = Rows::new(self);
        rows.held(&mut system, marks, seat);
        let place = self.skin_of(z);
        let normals: Vec<Vec3> = self.around.iter().map(|ts| normal(ts, &place)).collect();
        #[expect(clippy::cast_precision_loss, reason = "a count of corners")]
        let said = solid.open.iter().filter(|o| !**o).count() as f32;
        // Both ways together weigh as much as the old head has corners to say something with.
        let each = 0.5 / (self.rule.surface_sigma * self.rule.surface_sigma);
        let mut lost = 0.0;
        let mut pair = |system: &mut System, m: &Moving, p: Vec3, q: Vec3, n: Vec3, agree: f32, weight: f32| {
            let near = 1.0 - (p - q).length_squared() / (reach * reach);
            if near <= 0.0 || agree < self.rule.agree {
                lost += f64::from(weight * reach * reach);
                return;
            }
            let weight = weight * near * near;
            rows.add(system, m, q, n, weight * (1.0 - self.rule.slide));
            for along in [Vec3::X, Vec3::Y, Vec3::Z] {
                rows.add(system, m, q, along, weight * self.rule.slide);
            }
        };
        for (i, m) in self.skin.iter().enumerate() {
            let p = place[self.sample[i]];
            let hit = solid.nearest(seat.to_old(p));
            if self.border[self.sample[i]] || solid.at_open_edge(&hit) {
                continue;
            }
            let n = seat.turn * hit.normal;
            pair(&mut system, m, p, seat.to_new(hit.point), n, n.dot(normals[i]), each * said * self.areas[i]);
        }
        for (c, corner) in solid.corners.iter().enumerate().filter(|(c, _)| !solid.open[*c]) {
            let q = seat.to_new(*corner);
            let n = seat.turn * solid.normals[c];
            let far = |i: usize| place[self.sample[i]].distance_squared(q) + if normals[i].dot(n) < self.rule.agree { 1.0 } else { 0.0 };
            let Some(i) = (0..self.skin.len()).min_by(|&a, &b| far(a).total_cmp(&far(b))) else { continue };
            if !self.border[self.sample[i]] {
                pair(&mut system, &self.skin[i], place[self.sample[i]], q, normals[i], normals[i].dot(n), each);
            }
        }
        // `cost` was summed against the rest, which is not what is left: set it right with the answer at hand.
        system.cost = residual(&system, z) + lost;
        system
    }

    /// How far a place is from the new skin; `None` past its border (the neck).
    #[expect(clippy::many_single_char_names, reason = "a triangle")]
    fn off(&self, place: &[Vec3], q: Vec3) -> Option<f32> {
        let near = (0..self.sample.len()).min_by(|&a, &b| {
            place[self.sample[a]].distance_squared(q).total_cmp(&place[self.sample[b]].distance_squared(q))
        })?;
        if self.border[self.sample[near]] {
            return None;
        }
        let to = |t: &[usize; 3]| {
            let [a, b, c] = t.map(|i| place[i]);
            let s = nearest_shares(q, [a, b, c]);
            (a * s.x + b * s.y + c * s.z).distance(q)
        };
        self.around[near].iter().map(to).min_by(f32::total_cmp)
    }

    /// The share of how faces differ that is pinned down: 1 minus what the fit leaves open, both summed over the skin.
    fn sure(&self, matrix: Vec<Vec<f64>>) -> Option<f32> {
        let count = self.names.len();
        let unit = |i: usize| (0..matrix.len()).map(|j| if i == j { 1.0 } else { 0.0 }).collect();
        let left = solve(&matrix, &(0..count).map(unit).collect::<Vec<_>>())?;
        let (mut open, mut all) = (0.0, 0.0);
        for (i, row) in left.iter().enumerate() {
            for (j, open_there) in row.iter().enumerate().take(i + 1) {
                let same: f64 = self.skin.iter().zip(&self.areas).map(|(m, a)| f64::from(m.by[i].dot(m.by[j]) * *a)).sum();
                open += open_there * same * if i == j { 1.0 } else { 2.0 };
                all += if i == j { same } else { 0.0 };
            }
        }
        #[expect(clippy::cast_possible_truncation, reason = "a share")]
        (all > 0.0).then(|| (1.0 - open / all).clamp(0.0, 1.0) as f32)
    }
}

/// What is left of the rests with numbers `z` and the seat as it is: `cost - 2 z c + z M z`.
fn residual(system: &System, z: &[f64]) -> f64 {
    let mut out = system.cost;
    for (i, a) in z.iter().enumerate() {
        out -= 2.0 * a * system.column[i];
        for (j, b) in z.iter().enumerate().take(i + 1) {
            out += a * b * system.matrix[i][j] * if i == j { 1.0 } else { 2.0 };
        }
    }
    out.max(0.0)
}

fn normal(triangles: &[[usize; 3]], place: &[Vec3]) -> Vec3 {
    let one = |t: &[usize; 3]| (place[t[1]] - place[t[0]]).cross(place[t[2]] - place[t[0]]);
    triangles.iter().map(one).sum::<Vec3>().normalize_or(Vec3::Y)
}

pub(super) fn share_of(sorted: &[f32], part: usize, of: usize) -> f32 {
    sorted.get(sorted.len() * part / of).or(sorted.last()).copied().unwrap_or(f32::MAX)
}

#[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss, reason = "tested to lie inside")]
fn pixel(at: [f32; 2], pixels: u32) -> Option<usize> {
    let inside = at.iter().all(|c| *c >= 0.0 && *c < pixels as f32);
    inside.then(|| at[1] as usize * pixels as usize + at[0] as usize)
}

/// The best turn, shift and size for the points (Horn 1987, the quaternion as the strongest direction of a 4 x 4 matrix). `None`: fewer than
/// three, or all in a line.
#[expect(clippy::many_single_char_names, reason = "Horn's own letters")]
pub(super) fn seat_of(marks: &[Held]) -> Option<Seat> {
    // tunables: const (maths: when the second spread is nothing beside the first, the points lie in a line)
    const LINE: f32 = 1e-4;
    let weight: f32 = marks.iter().map(|m| m.2.powi(-2)).sum();
    let middle = |of: fn(&Held) -> Vec3| marks.iter().map(|m| of(m) * m.2.powi(-2)).sum::<Vec3>() / weight;
    let (new, old) = (middle(|m| m.0.rest), middle(|m| m.1));
    let mut s = Mat3::ZERO;
    let mut spread = 0.0;
    let mut around = Mat3::ZERO;
    for (m, at, sigma) in marks {
        let (a, b, w) = (*at - old, m.rest - new, sigma.powi(-2));
        s += Mat3::from_cols(b * a.x, b * a.y, b * a.z) * w;
        around += Mat3::from_cols(a * a.x, a * a.y, a * a.z) * w;
        spread += w * a.length_squared();
    }
    let minors = around.x_axis.cross(around.y_axis).z + around.y_axis.cross(around.z_axis).x + around.z_axis.cross(around.x_axis).y;
    if marks.len() < 3 || minors <= LINE * spread * spread {
        return None;
    }
    let (x, y, z) = (s.x_axis, s.y_axis, s.z_axis);
    // Rows for (w, x, y, z); the trace of s is added so that the strongest direction is the largest one.
    let n = [
        [x.x + y.y + z.z, y.z - z.y, z.x - x.z, x.y - y.x],
        [y.z - z.y, x.x - y.y - z.z, y.x + x.y, z.x + x.z],
        [z.x - x.z, y.x + x.y, y.y - x.x - z.z, z.y + y.z],
        [x.y - y.x, z.x + x.z, z.y + y.z, z.z - x.x - y.y],
    ];
    let lift: f32 = n.iter().flatten().map(|c| c.abs()).sum();
    let mut q = [1.0, 0.1, 0.1, 0.1];
    for _ in 0..500 {
        let next: [f32; 4] = [0, 1, 2, 3].map(|i| (0..4).map(|j| n[i][j] * q[j]).sum::<f32>() + lift * q[i]);
        let long = next.iter().map(|c| c * c).sum::<f32>().sqrt();
        q = next.map(|c| c / long);
    }
    let turn = Quat::from_xyzw(q[1], q[2], q[3], q[0]).normalize();
    let size = marks.iter().map(|(m, at, w)| (turn * (*at - old)).dot(m.rest - new) * w.powi(-2)).sum::<f32>() / spread;
    (size > 0.0).then(|| Seat { turn, shift: new - turn * old * size, size })
}

/// The nearest place of the old head to a place of the new one, when it is skin and not the end of it.
pub(super) fn under(solid: &Solid, seat: Seat, p: Vec3, reach: f32) -> Option<Hit> {
    let hit = solid.nearest(seat.to_old(p));
    (seat.to_new(hit.point).distance(p) <= reach && !solid.at_open_edge(&hit)).then_some(hit)
}
