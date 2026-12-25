//! An old head becomes a person (`docs/specs/human-faces.md`): the numbers of the ready-made human that come nearest to a mesh of a few
//! hundred triangles, and the colours read off its picture. Off the game, once per head; the result is a text file ([`Likeness`]).
//!
//! The way: named points first when there are any, then surface to surface, each step one regularised linear system ([`Fitter::fit`]).
//! What the old head does not say stays the average person's, and [`Likeness::sure`] tells how much it said.

mod colours;
mod fitted;
mod likeness;
mod marks;
mod old;
pub(crate) mod page;
pub(crate) mod picture;
mod rule;
mod solve;

#[cfg(test)]
mod fitted_tests;
#[cfg(test)]
mod marks_tests;
#[cfg(test)]
mod tests;

pub use fitted::{FittedHead, FittedHeadError};
pub use likeness::Likeness;
pub use marks::PaintedMarks;
pub use old::{OldHead, OldHeadError, Picture};
pub use page::{PageRow, page};
pub use picture::{Shot, view};
pub use rule::{ColourRule, FACE_RECORDS, FaceRule, FittedRule, Mark, Marks, MarksRule, Place, Step, ViewRule, apply_face_records, register_face_kinds, rule_of};
pub use solve::{FitError, Fitter};
