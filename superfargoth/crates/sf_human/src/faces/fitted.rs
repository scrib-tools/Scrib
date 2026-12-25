//! A head that another program fitted (`docs/specs/human-faces.md`, "A head fitted elsewhere"): it has the vertices of the model's head in
//! the same order, but its numbers mean nothing here. So the numbers of this model are solved from its places, vertex by vertex: nothing
//! has to be guessed about which place belongs to which.

use super::old::Solid;
use super::solve::{Held, PLACE, Rows, Seat, System, Try, seat_of, share_of};
use super::{FitError, Fitter, Likeness, Marks, OldHead};
use crate::measures::solve::solve;

/// The vertices of a fitted head in the order of the model's group ([`super::FittedRule::group`]), in any unit, turned any way, not mirrored.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FittedHead(pub Vec<[f32; 3]>);

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("line {line}: a vertex needs three finite numbers")]
pub struct FittedHeadError {
    pub line: usize,
}

impl FittedHead {
    /// The `v` lines of a Wavefront `.obj`, whatever else is in it.
    ///
    /// # Errors
    /// A `v` line without three finite numbers.
    pub fn from_obj(text: &str) -> Result<Self, FittedHeadError> {
        let vertex = |(i, line): (usize, &str)| {
            let mut words = line.split_whitespace();
            (words.next() == Some("v")).then(|| {
                let mut next = || words.next()?.parse().ok().filter(|n: &f32| n.is_finite());
                next().zip(next()).zip(next()).map(|((x, y), z)| [x, y, z]).ok_or(FittedHeadError { line: i + 1 })
            })
        };
        text.lines().enumerate().filter_map(vertex).collect::<Result<_, _>>().map(Self)
    }
}

impl Fitter<'_> {
    /// The person of this model that looks like `fitted`, with size and colours read off the old head it was fitted to. `marks` only help
    /// to lay the one on the other.
    ///
    /// # Errors
    /// The old head is broken, or `fitted` is no head of this model.
    pub fn follow_head(&self, old: &OldHead, marks: &Marks, fitted: &FittedHead) -> Result<Likeness, FitError> {
        old.check()?;
        let held = self.held(fitted)?;
        let mut like = seat_of(&held).ok_or(FitError::NoAnswer)?;
        let count = self.names().len();
        let mut z = vec![0.0; count];
        let mut matrix = Vec::new();
        for _ in 0..self.rule.fitted.times.max(1) {
            let mut system = System::new(count + PLACE);
            Rows::new(self).held(&mut system, &held, like);
            let x = system.answer(1.0).ok_or(FitError::NoAnswer)?;
            z.copy_from_slice(&x[..count]);
            like = self.moved(like, &x[count..]);
            matrix = system.matrix;
        }
        let shown = self.inside(&z);
        let mut far: Vec<f32> = held.iter().map(|(m, at, _)| m.at(&shown).distance(like.to_new(*at))).collect();
        far.sort_by(f32::total_cmp);

        let solid = Solid::new(old);
        let mut notes = Vec::new();
        let source = self.source_of(old, marks, Some(fitted));
        let marks = self.marks(&solid, marks, &mut notes);
        let starts = seat_of(&marks).map_or_else(|| self.seats(&solid), |s| vec![s]);
        let tries = starts.into_iter().filter_map(|s| self.lay(&solid, &marks, &z, s));
        let (seat, cost) = tries.min_by(|a, b| a.1.total_cmp(&b.1)).ok_or(FitError::NoAnswer)?;
        let told = self.told(old, &solid, Try { seat, z, cost, matrix }, source, notes)?;
        Ok(Likeness { gap: Some(share_of(&far, 1, 2)), ..told })
    }

    /// Each looked at place of the skin and where the fitted head has it.
    fn held(&self, fitted: &FittedHead) -> Result<Vec<Held>, FitError> {
        let rule = &self.rule.fitted;
        let group = self.model.group(&rule.group);
        if group.is_empty() || group.len() != fitted.0.len() {
            return Err(FitError::Fitted { group: rule.group.clone(), wanted: group.len(), found: fitted.0.len() });
        }
        let mut at = vec![None; self.place.len()];
        for (v, p) in group.iter().zip(&fitted.0) {
            if let Some(&i) = self.place.get(&(*v as usize)) {
                at[i] = Some((*p).into());
            }
        }
        let one = |((m, area), i): ((&super::solve::Moving, &f32), &usize)| {
            // A place of no size says nothing.
            let share = area * rule.places;
            (share > 0.0).then_some(())?;
            Some((m.clone(), at[*i]?, rule.sigma / share.sqrt()))
        };
        Ok(self.skin.iter().zip(&self.areas).zip(&self.sample).filter_map(one).collect())
    }

    /// Lays the old head on a face whose numbers stay: only turn, shift and size are looked for. Also what that costs.
    fn lay(&self, solid: &Solid, marks: &[Held], z: &[f64], mut seat: Seat) -> Option<(Seat, f64)> {
        let count = z.len();
        for step in &self.rule.steps {
            for _ in 0..step.times {
                let system = self.system(solid, marks, seat, z, step.reach);
                let mut matrix = vec![vec![0.0; PLACE]; PLACE];
                let mut column = system.column[count..].to_vec();
                for (i, (row, c)) in system.matrix[count..].iter().zip(&mut column).enumerate() {
                    *c -= row.iter().zip(z).map(|(a, z)| a * z).sum::<f64>();
                    for j in 0..=i {
                        matrix[i][j] = row[count + j];
                        matrix[j][i] = row[count + j];
                    }
                    matrix[i][i] += 1e-6;
                }
                let x = solve(&matrix, &[column])?.pop()?;
                if !x.iter().all(|v| v.is_finite()) {
                    return None;
                }
                seat = self.moved(seat, &x);
            }
        }
        Some((seat, self.system(solid, marks, seat, z, self.rule.steps.last()?.reach).cost))
    }
}
