//! A bake in two parts: a host saves what a start needs as soon as it is made ([`Store::save_early`]), then goes on and saves
//! the whole as ever ([`Store::save_manifest`]). In between, and after a stop there, the store holds a list a game can start
//! from and nothing that says the bake was finished.

use std::io;

use crate::{Digest, Manifest, Store};

/// The fingerprint of no profile: a bake of it began, or its products are looked over.
pub(crate) fn unfinished() -> Digest {
    Digest::of(b"sf_bake: not finished")
}

fn without(fingerprint: &Digest) -> Digest {
    Digest::of(&[b"sf_bake: but for what was left ".as_slice(), &fingerprint.0].concat())
}

impl Store {
    /// Saves `made`, the products so far, as `profile`'s manifest before the steps in `later` ran. Returns how many products
    /// of those steps it took over from the manifest it replaces.
    ///
    /// Taken over, as long as they are in the store: a bake that is stopped now must not cost the player what an earlier one
    /// made. They may be out of date, but not more than before this bake, when the same list served them; so a step belongs
    /// in `later` only if its products can stand beside newer ones of the others. A step that made something already is not
    /// mixed: its old products stay out. The manifest at the end is the bake's own and has none of them. As they are listed,
    /// [`Store::gc`] keeps them.
    ///
    /// The stored profile fingerprint becomes one no profile has, first of all: it says that a bake ended, and the one of an
    /// earlier bake may well be the same as this one's. The finish must be gone already ([`Store::forget_finish`]).
    pub fn save_early(&self, profile: &str, made: &Manifest, later: &[&str]) -> io::Result<usize> {
        let old = self.load_manifest(profile)?;
        self.save_profile_fingerprint(profile, &unfinished())?;
        let open: Vec<&str> = later.iter().copied().filter(|s| !made.products.keys().any(|k| k.step == *s)).collect();
        let mut early = made.clone();
        early.products.extend(old.products.into_iter().filter(|(k, d)| open.contains(&k.step.as_str()) && self.contains(d)));
        self.save_manifest(profile, &early)?;
        Ok(early.products.len() - made.products.len())
    }

    /// The end of a bake that was told to go without the steps `left`: saves `made` as [`Self::save_early`] does, so their old products
    /// stay listed. In place of the profile fingerprint `fingerprint` stands one no profile has, which only [`Self::ended_without`] knows.
    pub fn save_without(&self, profile: &str, made: &Manifest, left: &[&str], fingerprint: &Digest) -> io::Result<usize> {
        let kept = self.save_early(profile, made, left)?;
        self.save_profile_fingerprint(profile, &without(fingerprint))?;
        Ok(kept)
    }

    /// Whether `profile`'s last bake came to its end for `fingerprint`, but for what it was told to leave ([`Self::save_without`]).
    #[must_use]
    pub fn ended_without(&self, profile: &str, fingerprint: &Digest) -> bool {
        self.profile_fingerprint(profile) == Some(without(fingerprint))
    }
}

#[cfg(test)]
#[path = "early_tests.rs"]
mod tests;
