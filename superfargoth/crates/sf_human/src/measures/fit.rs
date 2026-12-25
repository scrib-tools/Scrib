//! From many measured bodies to sliders.

use std::collections::{BTreeMap, HashMap};
use std::thread;

use serde::{Deserialize, Serialize};
use sf_records::glob;

use super::book::{Book, Slider};
use super::ruler::Ruler;
use super::solve::{normals, solve};
use crate::{HumanModel, HumanShape, Mix, ModelError, ShapeKind, evaluate};

/// A slider that reaches less of what it wants, or moves what it holds by as much, is left out.
// tunables: const (a check of the data, not a feel: half is where the slider's name stops being true)
const REACHES: f64 = 0.5;
/// Keeps the solution small where two measures say nearly the same.
// tunables: const (maths: ridge of a system whose rows have length 1)
const RIDGE: f64 = 1e-4;

/// What [`fit`] found, for one model and one [`Book`]. Made off the game, kept as text beside the model ([`Self::to_text`]).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Sliders {
    /// The records and the model it was made from.
    source: String,
    /// The body alone, as [`Self::fits`] asks for it; empty in a file of before.
    #[serde(default)]
    body: String,
    pub measures: Vec<FittedMeasure>,
    pub sliders: Vec<FittedSlider>,
    farthest: f32,
    /// What the model could not follow, with the reason: for the log.
    pub left_out: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FittedMeasure {
    pub name: String,
    pub average: f32,
    /// One standard deviation among people.
    pub spread: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FittedSlider {
    pub name: String,
    pub page: String,
    pub range: (f32, f32),
    /// Weights of the model's shapes at 1.
    parts: Vec<(String, f32)>,
    /// How it lies to each slider (in [`Sliders::sliders`]' order): products of their directions, in standard deviations.
    products: Vec<f32>,
}

/// What a slider really does to the average person, set to 1: for a test and for the tool that fits.
#[derive(Clone, Debug, PartialEq)]
pub struct Proof {
    pub slider: String,
    /// Measure, wanted change, change found on the mesh, both in spreads.
    pub changes: Vec<(String, f32, f32)>,
    /// The measure it should have held that moved most, and by how many spreads.
    pub leak: Option<(String, f32)>,
}

/// One number of a person: a shape or a mix of the model, as weights of shapes by index.
pub(crate) struct Number {
    pub name: String,
    pub parts: Vec<(usize, f32)>,
}

/// Finds the sliders of `book` for `model` (which has passed [`HumanModel::check`]). Seconds to a minute for a full model.
#[must_use]
pub fn fit(model: &HumanModel, book: &Book) -> Sliders {
    let ruler = Ruler::new(model, book);
    let mut out = Sliders {
        source: source(model, book),
        body: body(model),
        farthest: book.population.farthest,
        left_out: ruler.left_out().to_vec(),
        ..Sliders::default()
    };
    let numbers = numbers(model, &book.population.numbers);
    if numbers.is_empty() {
        out.left_out.push(format!(
            "the model has no shape called {}",
            book.population.numbers.join(" or ")
        ));
        return out;
    }
    let Some((average, follows)) = measure_people(model, &ruler, &numbers, book.population.bodies)
    else {
        out.left_out
            .push("the measures of the bodies are no numbers".to_owned());
        return out;
    };

    // Measures by name, each with its row in spreads: how it follows every number, length 1.
    let mut rows: BTreeMap<&str, Vec<f64>> = BTreeMap::new();
    for (m, name) in ruler.names().enumerate() {
        let spread = follows[m].iter().map(|f| f * f).sum::<f64>().sqrt();
        let (low, high) = book.measures[name].average;
        if average[m] < f64::from(low) || average[m] > f64::from(high) {
            out.left_out.push(format!("measure {name}: {:.3} for the average person, {low} to {high} expected: its points do not fit this model", average[m]));
        } else if spread < 1e-6 {
            out.left_out
                .push(format!("measure {name}: no number of a person changes it"));
        } else {
            rows.insert(name, follows[m].iter().map(|f| f / spread).collect());
            out.measures.push(FittedMeasure {
                name: name.to_owned(),
                average: narrow(average[m]),
                spread: narrow(spread),
            });
        }
    }

    let mut directions: Vec<Vec<f64>> = Vec::new();
    for (name, slider) in &book.sliders {
        match direction(slider, &rows, &numbers) {
            Ok((z, missing)) => {
                out.left_out.extend(
                    missing
                        .into_iter()
                        .map(|m| format!("slider {name}: goes without {m}")),
                );
                out.sliders.push(FittedSlider {
                    name: name.clone(),
                    page: slider.page.clone(),
                    range: slider.range,
                    parts: parts(model, &numbers, &z),
                    products: Vec::new(),
                });
                directions.push(z);
            }
            Err(why) => out.left_out.push(format!("slider {name}: {why}")),
        }
    }
    for (slider, a) in out.sliders.iter_mut().zip(&directions) {
        slider.products = directions
            .iter()
            .map(|b| narrow(a.iter().zip(b).map(|(a, b)| a * b).sum()))
            .collect();
    }
    for (name, preset) in &book.presets {
        let known = |n: &String| {
            out.sliders.iter().any(|s| s.name == *n)
                || model.shape(n).is_some()
                || model.mixes.iter().any(|m| m.name == *n)
        };
        let unknown: Vec<&str> = preset
            .weights
            .keys()
            .filter(|n| !known(n))
            .map(String::as_str)
            .collect();
        if !unknown.is_empty() {
            out.left_out.push(format!(
                "person {name}: goes without {}",
                unknown.join(", ")
            ));
        }
    }
    out
}

/// The shapes and mixes that make a person, by the patterns of the population.
pub(crate) fn numbers(model: &HumanModel, patterns: &[String]) -> Vec<Number> {
    let fits = |name: &str| patterns.iter().any(|p| glob(p, name));
    let index: HashMap<&str, usize> = model
        .shapes
        .iter()
        .enumerate()
        .map(|(i, s)| (s.name.as_str(), i))
        .collect();
    let shapes = model
        .shapes
        .iter()
        .enumerate()
        .filter(|(_, s)| s.kind == ShapeKind::Identity && fits(&s.name));
    let mixes = model.mixes.iter().filter(|m| fits(&m.name));
    let of_mix = |m: &Mix| {
        m.parts
            .iter()
            .filter_map(|(p, w)| Some((*index.get(p.as_str())?, *w)))
            .collect()
    };
    shapes
        .map(|(i, s)| Number {
            name: s.name.clone(),
            parts: vec![(i, 1.0)],
        })
        .chain(mixes.map(|m| Number {
            name: m.name.clone(),
            parts: of_mix(m),
        }))
        .collect()
}

/// The average of each measure, and how it follows each number. Every body comes with its opposite: half their difference has nothing
/// in it that is even, so a girth that grows with the square of a weight does not pass for a slope.
fn measure_people(
    model: &HumanModel,
    ruler: &Ruler,
    numbers: &[Number],
    bodies: u32,
) -> Option<(Vec<f64>, Vec<Vec<f64>>)> {
    let pairs = (bodies as usize / 2).max(numbers.len() * 2);
    let body = |z: &[f64], sign: f64| {
        let mut weights = vec![0.0_f64; model.shapes.len()];
        for (n, z) in numbers.iter().zip(z) {
            n.parts
                .iter()
                .for_each(|&(shape, share)| weights[shape] += sign * z * f64::from(share));
        }
        let mut vertices = model.positions.clone();
        let mut joints: Vec<[f32; 3]> = model.joints.iter().map(|j| j.position).collect();
        for (shape, w) in model
            .shapes
            .iter()
            .zip(&weights)
            .filter(|(_, w)| **w != 0.0)
        {
            shape.vertices.add_to(&mut vertices, narrow(*w));
            shape.joints.add_to(&mut joints, narrow(*w));
        }
        ruler.read(&vertices, &joints)
    };
    let pair = |i: usize| {
        let z = normals(i as u64, numbers.len());
        let (one, other) = (body(&z, 1.0), body(&z, -1.0));
        let half = |sign: f64| {
            one.iter()
                .zip(&other)
                .map(|(a, b)| f64::midpoint(f64::from(*a), sign * f64::from(*b)))
                .collect::<Vec<f64>>()
        };
        (half(1.0), half(-1.0), z)
    };
    let workers = thread::available_parallelism().map_or(1, usize::from);
    let people: Vec<(Vec<f64>, Vec<f64>, Vec<f64>)> = thread::scope(|scope| {
        let work = |w: usize| {
            scope.spawn(move || (w..pairs).step_by(workers).map(pair).collect::<Vec<_>>())
        };
        let handles: Vec<_> = (0..workers).map(work).collect();
        // Back in the order of the pairs, so that the sums do not depend on the machine.
        let mut parts: Vec<_> = handles
            .into_iter()
            .map(|h| h.join().expect("measuring does not panic").into_iter())
            .collect();
        (0..pairs)
            .filter_map(|i| parts[i % workers].next())
            .collect()
    });

    let measures = people[0].0.len();
    let mut average = vec![0.0; measures];
    let mut square = vec![vec![0.0; numbers.len()]; numbers.len()];
    let mut along = vec![vec![0.0; numbers.len()]; measures];
    for (even, odd, z) in &people {
        average.iter_mut().zip(even).for_each(|(a, e)| *a += e);
        for (i, zi) in z.iter().enumerate() {
            square[i]
                .iter_mut()
                .zip(z)
                .for_each(|(s, zj)| *s += zi * zj);
            along.iter_mut().zip(odd).for_each(|(s, o)| s[i] += zi * o);
        }
    }
    #[expect(clippy::cast_precision_loss, reason = "a few thousand")]
    let count = pairs as f64;
    for a in &mut average {
        *a /= count;
    }
    if average
        .iter()
        .chain(along.iter().flatten())
        .any(|n| !n.is_finite())
    {
        return None;
    }
    Some((average, solve(&square, &along)?))
}

/// The nearest person to the average who has the slider's changes, as numbers; and the changes the model cannot make.
fn direction(
    slider: &Slider,
    rows: &BTreeMap<&str, Vec<f64>>,
    numbers: &[Number],
) -> Result<(Vec<f64>, Vec<String>), String> {
    let may: Vec<bool> = numbers
        .iter()
        .map(|n| slider.uses.iter().any(|p| glob(p, &n.name)))
        .collect();
    let row = |name: &str| {
        rows.get(name).map(|r| {
            r.iter()
                .zip(&may)
                .map(|(f, may)| if *may { *f } else { 0.0 })
                .collect::<Vec<f64>>()
        })
    };
    let mut wanted: Vec<(Vec<f64>, f64)> = Vec::new();
    let mut missing = Vec::new();
    for (name, change) in &slider.changes {
        match row(name) {
            Some(r) => wanted.push((r, f64::from(*change))),
            None => missing.push(name.clone()),
        }
    }
    if wanted.is_empty() {
        return Err(format!("nothing measures {}", missing.join(", ")));
    }
    let changes = wanted.len();
    let held = rows.keys().filter(|name| {
        !slider.changes.contains_key(**name) && slider.holds.iter().any(|p| glob(p, name))
    });
    // A measure that none of its numbers move holds by itself.
    wanted.extend(
        held.filter_map(|name| row(name))
            .filter(|r| r.iter().any(|f| f.abs() > 1e-9))
            .map(|r| (r, 0.0)),
    );

    let dot = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>();
    let mut square: Vec<Vec<f64>> = wanted
        .iter()
        .map(|(a, _)| wanted.iter().map(|(b, _)| dot(a, b)).collect())
        .collect();
    (0..square.len()).for_each(|i| square[i][i] += RIDGE);
    let right: Vec<f64> = wanted.iter().map(|(_, change)| *change).collect();
    let share = solve(&square, &[right])
        .and_then(|mut x| x.pop())
        .ok_or("its measures cannot be told apart")?;
    let mut z = vec![0.0; numbers.len()];
    for ((r, _), s) in wanted.iter().zip(&share) {
        z.iter_mut().zip(r).for_each(|(z, f)| *z += s * f);
    }
    let found: Vec<(f64, f64)> = wanted.iter().map(|(row, change)| (dot(row, &z), *change)).collect();
    let (moved, held) = found.split_at(changes);
    let (reached, all) = moved.iter().fold((0.0, 0.0), |(r, a), (found, change)| (r + found * change, a + change * change));
    let largest = moved.iter().fold(0.0_f64, |m, (_, change)| m.max(change.abs()));
    let leaks = held.iter().any(|(found, _)| found.abs() > largest * (1.0 - REACHES));
    if all <= 0.0 || reached / all < REACHES || leaks {
        return Err("the model cannot change this and hold the rest".to_owned());
    }
    Ok((z, missing))
}

/// A direction as weights of the model's shapes.
fn parts(model: &HumanModel, numbers: &[Number], z: &[f64]) -> Vec<(String, f32)> {
    let mut weights = vec![0.0_f64; model.shapes.len()];
    for (n, z) in numbers.iter().zip(z) {
        n.parts
            .iter()
            .for_each(|&(shape, share)| weights[shape] += z * f64::from(share));
    }
    model
        .shapes
        .iter()
        .zip(weights)
        .filter(|(_, w)| w.abs() > 1e-6)
        .map(|(s, w)| (s.name.clone(), narrow(w)))
        .collect()
}

/// Names the model and the records, so that an old result is known for one.
fn source(model: &HumanModel, book: &Book) -> String {
    let mut hasher = blake3::Hasher::new();
    let mut add = |bytes: Result<Vec<u8>, postcard::Error>| {
        hasher.update(&bytes.unwrap_or_default());
    };
    add(postcard::to_stdvec(&(
        &book.points,
        &book.measures,
        &book.sliders,
        &book.population,
    )));
    add(postcard::to_stdvec(&(
        &model.name,
        &model.positions,
        &model.mixes,
    )));
    model
        .shapes
        .iter()
        .for_each(|s| add(postcard::to_stdvec(&s.name)));
    hasher.finalize().to_hex().to_string()
}

/// Names what the weights of a slider's shapes act on: points, joints and shapes. Mixes and groups may be added to a model afterwards.
pub(crate) fn body(model: &HumanModel) -> String {
    let mut hasher = blake3::Hasher::new();
    let mut add = |bytes: Result<Vec<u8>, postcard::Error>| {
        hasher.update(&bytes.unwrap_or_default());
    };
    add(postcard::to_stdvec(&model.positions));
    for joint in &model.joints {
        add(postcard::to_stdvec(&(&joint.name, joint.position)));
    }
    model.shapes.iter().for_each(|s| add(postcard::to_stdvec(s)));
    hasher.finalize().to_hex().to_string()
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "a length or a weight of a person"
)]
fn narrow(n: f64) -> f32 {
    n as f32
}

impl Sliders {
    /// Whether it was made from this model and these records (the ready people do not count).
    #[must_use]
    pub fn is_for(&self, model: &HumanModel, book: &Book) -> bool {
        self.source == source(model, book)
    }

    /// Whether it was made from this very body, whatever the records say by now. A file that does not know: `None`.
    #[must_use]
    pub fn fits(&self, model: &HumanModel) -> Option<bool> {
        (!self.body.is_empty()).then(|| self.body == body(model))
    }

    /// Gives the model the sliders, as [`Mix`]es.
    ///
    /// # Errors
    /// They were made for another model, or a shape has a slider's name.
    pub fn add_to(&self, model: &mut HumanModel) -> Result<(), ModelError> {
        self.sliders.iter().try_for_each(|s| {
            model.add_mix(Mix {
                name: s.name.clone(),
                parts: s.parts.clone(),
            })
        })
    }

    /// The person with every slider inside its range and each page's together no farther from the average than people are. Too far:
    /// the page's sliders shrink alike. Other weights stay as they are.
    #[must_use]
    pub fn limit(&self, person: &HumanShape) -> HumanShape {
        let set = |s: &FittedSlider| {
            person
                .get(&s.name)
                .filter(|w| w.is_finite())
                .map_or(0.0, |w| w.max(s.range.0).min(s.range.1))
        };
        let weights: Vec<f32> = self.sliders.iter().map(set).collect();
        let shrink = |page: &str| {
            let on = |i: usize| self.sliders[i].page == page;
            let square: f32 = (0..weights.len())
                .filter(|&i| on(i))
                .map(|i| {
                    let products = self.sliders[i].products.iter().zip(&weights).enumerate();
                    weights[i]
                        * products
                            .filter(|(j, _)| on(*j))
                            .map(|(_, (p, w))| p * w)
                            .sum::<f32>()
                })
                .sum();
            let length = square.max(0.0).sqrt();
            if length > self.farthest {
                self.farthest / length
            } else {
                1.0
            }
        };
        let mut done: Vec<&str> = Vec::new();
        let mut out = Vec::new();
        for (name, weight) in &person.0 {
            match self.sliders.iter().position(|s| s.name == *name) {
                None => out.push((name.clone(), *weight)),
                Some(_) if done.contains(&name.as_str()) => {}
                Some(i) => {
                    done.push(name);
                    out.push((name.clone(), weights[i] * shrink(&self.sliders[i].page)));
                }
            }
        }
        HumanShape(out)
    }

    /// Sets each slider to 1 and measures what it did. `model` has the sliders ([`Self::add_to`]).
    #[must_use]
    pub fn prove(&self, model: &HumanModel, book: &Book) -> Vec<Proof> {
        let ruler = Ruler::new(model, book);
        let read = |person: &HumanShape| {
            let body = evaluate(model, person);
            ruler.read(&body.positions, &body.joints)
        };
        let rest = read(&HumanShape::default());
        let of = |slider: &FittedSlider| {
            let moved = read(&HumanShape(vec![(slider.name.clone(), 1.0)]));
            let change = |name: &str| {
                let at = ruler.names().position(|n| n == name)?;
                let spread = self.measures.iter().find(|m| m.name == name)?.spread;
                Some((moved[at] - rest[at]) / spread)
            };
            let wish = &book.sliders[&slider.name];
            let held = self.measures.iter().filter(|m| {
                !wish.changes.contains_key(&m.name) && wish.holds.iter().any(|p| glob(p, &m.name))
            });
            Proof {
                slider: slider.name.clone(),
                changes: wish
                    .changes
                    .iter()
                    .filter_map(|(m, want)| Some((m.clone(), *want, change(m)?)))
                    .collect(),
                leak: held
                    .filter_map(|m| Some((m.name.clone(), change(&m.name)?)))
                    .max_by(|a, b| a.1.abs().total_cmp(&b.1.abs())),
            }
        };
        self.sliders
            .iter()
            .filter(|s| book.sliders.contains_key(&s.name))
            .map(of)
            .collect()
    }

    /// # Errors
    /// Never for what [`fit`] made.
    pub fn to_text(&self) -> Result<String, ron::Error> {
        ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::new().depth_limit(3))
    }

    /// # Errors
    /// The text is not one of [`Self::to_text`].
    pub fn from_text(text: &str) -> Result<Self, ron::error::SpannedError> {
        ron::from_str(text)
    }
}
