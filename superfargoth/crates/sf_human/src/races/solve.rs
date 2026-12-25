//! Finds the sliders that give the human an old body's measures, all together.

use std::collections::BTreeMap;

use sf_records::glob;

use super::{OldBody, OldBodyError, RaceRule};
use crate::measures::solve::solve;
use crate::measures::{Book, Ruler, Sliders, Unit};
use crate::{HumanModel, HumanShape, JointMap, ModelError, evaluate};

// tunables: const (maths: rounds of Gauss-Newton; it stands still after three or four)
const ROUNDS: u32 = 12;
// tunables: const (maths: the step of a slope, in a slider's own steps)
const STEP: f32 = 0.05;
// tunables: const (maths: each time the person lies past the limit, sliders are held so much closer to the average)
const TIGHTER: f64 = 0.85;

/// What is known of a people besides its body.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RaceWish {
    /// Where a slider stands when the body does not say: a woman's face goes with a woman's body.
    pub lean: BTreeMap<String, f32>,
    /// Measures that this body has otherwise than a human (a leg that bends backward): names or patterns.
    pub skip: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Built {
    pub shape: BTreeMap<String, f32>,
    /// For each measure that was compared.
    pub reached: Vec<Reached>,
    pub notes: Vec<String>,
}

impl Built {
    /// What was reached, a line each, for the file and for whoever reads it.
    #[must_use]
    pub fn said(&self, book: &Book) -> Vec<String> {
        let line = |r: &Reached| {
            let (unit, times) = match book.measures.get(&r.measure).map(|m| m.unit) {
                Some(Unit::Kilogram) => ("kg", 1.0),
                _ => ("cm", 100.0),
            };
            format!("{}: old {:.1}, new {:.1} {unit} ({:+.1})", r.measure, r.wanted * times, r.found * times, (r.found - r.wanted) * times)
        };
        self.reached.iter().map(line).chain(self.notes.iter().cloned()).collect()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Reached {
    pub measure: String,
    pub wanted: f32,
    pub found: f32,
}

/// One slider as what it adds to the mesh and to the joints.
struct Way {
    name: String,
    range: (f32, f32),
    vertices: Vec<[f32; 3]>,
    joints: Vec<[f32; 3]>,
}

/// The human, ready to be compared with old bodies.
pub struct RaceFitter<'a> {
    pub(super) human: &'a HumanModel,
    pub(super) book: &'a Book,
    sliders: &'a Sliders,
    pub(super) rule: &'a RaceRule,
    ruler: Ruler,
    ways: Vec<Way>,
}

impl<'a> RaceFitter<'a> {
    /// `human` without the sliders, `sliders` made for it.
    ///
    /// # Errors
    /// The sliders are another model's.
    pub fn new(human: &'a HumanModel, book: &'a Book, sliders: &'a Sliders, rule: &'a RaceRule) -> Result<Self, ModelError> {
        let mut with = human.clone();
        sliders.add_to(&mut with)?;
        let rest = evaluate(&with, &HumanShape::default());
        let less = |a: &[[f32; 3]], b: &[[f32; 3]]| a.iter().zip(b).map(|(a, b)| std::array::from_fn(|c| a[c] - b[c])).collect();
        let used = sliders.sliders.iter().filter(|s| rule.sliders.iter().any(|p| glob(p, &s.name)));
        let ways = used
            .map(|s| {
                let at_one = evaluate(&with, &HumanShape(vec![(s.name.clone(), 1.0)]));
                Way { name: s.name.clone(), range: s.range, vertices: less(&at_one.positions, &rest.positions), joints: less(&at_one.joints, &rest.joints) }
            })
            .collect();
        // Only what is compared is read, many times over.
        let compared = Book { measures: book.measures.iter().filter(|(n, _)| rule.off.contains_key(*n)).map(|(n, m)| (n.clone(), m.clone())).collect(), ..book.clone() };
        Ok(Self { human, book, sliders, rule, ruler: Ruler::new(human, &compared), ways })
    }

    /// The build of `old`.
    ///
    /// # Errors
    /// The old body is broken, or no human in any way.
    pub fn fit(&self, old: &OldBody, map: &JointMap, wish: &RaceWish) -> Result<Built, OldBodyError> {
        let dressed = old.dressed(self.human, map)?;
        let theirs = Ruler::new(&dressed, self.book);
        let joints: Vec<[f32; 3]> = dressed.joints.iter().map(|j| j.position).collect();
        let read = theirs.read(&dressed.positions, &joints);
        let mut notes: Vec<String> = self.ruler.left_out().iter().map(|l| format!("the human: {l}")).collect();
        // Place among the human's measures, wanted, how far off is no matter.
        let mut goals = Vec::new();
        for (place, name) in self.ruler.names().enumerate() {
            if wish.skip.iter().any(|p| glob(p, name)) {
                continue;
            }
            match theirs.names().position(|n| n == name).map(|i| read[i]) {
                // A girth of 0 met no skin.
                Some(wanted) if wanted.is_finite() && wanted > 0.0 => goals.push((place, wanted, self.rule.off[name].max(1e-4))),
                _ => notes.push(format!("{name}: the old body does not say")),
            }
        }
        if self.ways.is_empty() {
            notes.push("no slider may change".to_owned());
        }
        for name in wish.lean.keys().filter(|n| !self.ways.iter().any(|w| w.name == **n)) {
            notes.push(format!("{name}: no slider that may change, its lean is left out"));
        }
        let (found, held) = self.search(&goals, wish);
        if held {
            notes.push("such a body is past what a human can be: held at the limit".to_owned());
        }
        let measured = self.measure(&found);
        let names: Vec<&str> = self.ruler.names().collect();
        Ok(Built {
            shape: self.ways.iter().zip(&found).map(|(w, x)| (w.name.clone(), *x)).collect(),
            reached: goals.iter().map(|&(i, wanted, _)| Reached { measure: names[i].to_owned(), wanted, found: measured[i] }).collect(),
            notes,
        })
    }

    /// The sliders, and whether they had to be held closer to the average than the rule says.
    fn search(&self, goals: &[(usize, f32, f32)], wish: &RaceWish) -> (Vec<f32>, bool) {
        let mut loose = f64::from(self.rule.loose.max(1e-3));
        let lean: Vec<f32> = self.ways.iter().map(|w| wish.lean.get(&w.name).map_or(0.0, |l| l.clamp(w.range.0, w.range.1))).collect();
        let mut held = false;
        loop {
            let found = self.descend(goals, &lean, loose);
            let person = HumanShape(self.ways.iter().zip(&found).map(|(w, x)| (w.name.clone(), *x)).collect());
            let limited = self.sliders.limit(&person);
            if limited.0.iter().zip(&person.0).all(|(a, b)| (a.1 - b.1).abs() <= 1e-3) {
                return (found, held);
            }
            // The lean alone may lie past the limit.
            if loose < 1e-3 {
                return (limited.0.iter().map(|(_, x)| *x).collect(), true);
            }
            held = true;
            loose *= TIGHTER;
        }
    }

    fn descend(&self, goals: &[(usize, f32, f32)], lean: &[f32], loose: f64) -> Vec<f32> {
        let mut x = lean.to_vec();
        for _ in 0..ROUNDS {
            let now = self.measure(&x);
            let slopes: Vec<Vec<f32>> = (0..x.len())
                .map(|k| {
                    // The mesh is a plain sum, so a step past the end of a range is a body too.
                    let mut there = x.clone();
                    there[k] += STEP;
                    self.measure(&there).iter().zip(&now).map(|(a, b)| (a - b) / STEP).collect()
                })
                .collect();
            let before = x.clone();
            let mut free: Vec<usize> = (0..x.len()).collect();
            // Sliders that would leave their range stop at its end, the others are solved again.
            while let Some(step) = step(goals, &now, &slopes, &before, lean, loose, &free, &x) {
                let ends: Vec<(usize, f32)> = free
                    .iter()
                    .zip(&step)
                    .filter_map(|(&k, d)| {
                        let (low, high) = self.ways[k].range;
                        let to = before[k] + d;
                        (to < low || to > high).then(|| (k, to.clamp(low, high)))
                    })
                    .collect();
                if ends.is_empty() {
                    free.iter().zip(&step).for_each(|(&k, d)| x[k] = before[k] + d);
                    break;
                }
                for (k, end) in ends {
                    x[k] = end;
                    free.retain(|f| *f != k);
                }
            }
            if x.iter().zip(&before).all(|(a, b)| (a - b).abs() < 1e-3) {
                break;
            }
        }
        x
    }

    /// The compared measures of a person.
    fn measure(&self, x: &[f32]) -> Vec<f32> {
        let (vertices, joints) = self.body(x);
        self.ruler.read(&vertices, &joints)
    }

    /// The mesh of a build.
    pub(super) fn vertices(&self, shape: &BTreeMap<String, f32>) -> Vec<[f32; 3]> {
        let x: Vec<f32> = self.ways.iter().map(|w| shape.get(&w.name).copied().unwrap_or(0.0)).collect();
        self.body(&x).0
    }

    fn body(&self, x: &[f32]) -> (Vec<[f32; 3]>, Vec<[f32; 3]>) {
        let mut vertices = self.human.positions.clone();
        let mut joints: Vec<[f32; 3]> = self.human.joints.iter().map(|j| j.position).collect();
        let add = |to: &mut [[f32; 3]], by: &[[f32; 3]], x: f32| to.iter_mut().zip(by).for_each(|(t, b)| (0..3).for_each(|c| t[c] += b[c] * x));
        for (way, &x) in self.ways.iter().zip(x).filter(|(_, x)| **x != 0.0) {
            add(&mut vertices, &way.vertices, x);
            add(&mut joints, &way.joints, x);
        }
        (vertices, joints)
    }
}

/// How far each free slider goes from `before`, the others being moved to `x` already.
#[expect(clippy::too_many_arguments, reason = "one linear system, all of it")]
fn step(goals: &[(usize, f32, f32)], now: &[f32], slopes: &[Vec<f32>], before: &[f32], lean: &[f32], loose: f64, free: &[usize], x: &[f32]) -> Option<Vec<f32>> {
    if free.is_empty() {
        return None;
    }
    let hold = 1.0 / (loose * loose);
    let mut square = vec![vec![0.0; free.len()]; free.len()];
    let mut right = vec![0.0; free.len()];
    for (i, &k) in free.iter().enumerate() {
        square[i][i] = hold;
        right[i] = hold * f64::from(lean[k] - before[k]);
    }
    for &(m, wanted, off) in goals {
        let moved: f32 = slopes.iter().enumerate().filter(|(k, _)| !free.contains(k)).map(|(k, s)| s[m] * (x[k] - before[k])).sum();
        let rest = f64::from((wanted - now[m] - moved) / off);
        let row: Vec<f64> = free.iter().map(|&k| f64::from(slopes[k][m] / off)).collect();
        for (i, a) in row.iter().enumerate() {
            right[i] += a * rest;
            row.iter().enumerate().for_each(|(j, b)| square[i][j] += a * b);
        }
    }
    let mut solved = solve(&square, &[right])?;
    #[expect(clippy::cast_possible_truncation, reason = "a step of a slider")]
    solved.pop().map(|s| s.into_iter().map(|d| d as f32).collect())
}
