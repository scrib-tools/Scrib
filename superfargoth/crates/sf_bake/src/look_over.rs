//! Looking over what is stored ([`Store::look_over`]). A bake takes a product as made when its trace holds and its object is there;
//! nothing reads the object, so one the disk damaged is served for good. A look reads each, checks it against its name and deletes the
//! damaged ones: the next bake finds them gone and makes them.
//!
//! An object belongs to every product with the same bytes, of any step and profile. A damaged one is damaged for all of them, so
//! deleting it takes nothing from the others; a profile that is not baked again finds it missing where it was unreadable before.

use std::collections::BTreeMap;
use std::io;

use rayon::prelude::*;

use crate::early::unfinished;
use crate::{Digest, ProductKey, Store};

/// What [`Store::look_over`] found. Objects, each under the first product that has it.
#[derive(Debug, Default)]
pub struct LookedOver {
    pub good: usize,
    /// Listed, but gone from the store: the next bake makes them.
    pub gone: Vec<ProductKey>,
    /// Damaged, and deleted.
    pub damaged: Vec<ProductKey>,
    /// Could not be read, or were damaged and could not be deleted. They are as they were.
    pub trouble: Vec<(ProductKey, io::Error)>,
    /// `stop` said so before all were looked at.
    pub stopped: bool,
}

enum Found {
    Good,
    Gone,
    Damaged,
    Trouble(io::Error),
}

impl Store {
    /// Reads and checks every object of `steps` in `profile`'s manifest, on the rayon pool, and deletes those that are damaged (module
    /// docs). `begin` is told how many there are, `stop` is asked before each, `told` after each.
    ///
    /// Before the first is looked at the profile loses its finish and its fingerprint: from then on, and after a stop or a kill, it counts
    /// as not finished until a bake came to its end. The manifest stays.
    ///
    /// Deleted is only what was read twice and was wrong both times. An object that cannot be read (locked, no permission) stays.
    ///
    /// # Errors
    /// The manifest cannot be read, or the profile not be marked: then nothing was looked at or deleted.
    pub fn look_over(&self, profile: &str, steps: &[String], begin: impl FnOnce(usize), stop: impl Fn() -> bool + Sync, told: impl Fn() + Sync) -> io::Result<LookedOver> {
        let manifest = self.load_manifest(profile)?;
        self.forget_finish(profile)?;
        // One that was never baked has nothing to take back.
        if self.manifest_path(profile).with_extension("fingerprint").try_exists()? {
            self.save_profile_fingerprint(profile, &unfinished())?;
        }
        let mut objects: BTreeMap<Digest, &ProductKey> = BTreeMap::new();
        for (key, digest) in manifest.products.iter().filter(|(key, _)| steps.contains(&key.step)) {
            objects.entry(*digest).or_insert(key);
        }
        begin(objects.len());
        let objects: Vec<_> = objects.into_iter().collect();
        let look = |(digest, key): &(Digest, &ProductKey)| {
            if stop() {
                return None;
            }
            let found = self.look_at(digest);
            told();
            Some(((*key).clone(), found))
        };
        let found: Vec<_> = objects.par_iter().map(look).collect();
        let mut looked = LookedOver::default();
        for found in found {
            match found {
                None => looked.stopped = true,
                Some((_, Found::Good)) => looked.good += 1,
                Some((key, Found::Gone)) => looked.gone.push(key),
                Some((key, Found::Damaged)) => looked.damaged.push(key),
                Some((key, Found::Trouble(e))) => looked.trouble.push((key, e)),
            }
        }
        Ok(looked)
    }

    fn look_at(&self, digest: &Digest) -> Found {
        // Twice: a slip of the memory is no damage of the file.
        let wrong = || Ok::<_, io::Error>(!self.verify(digest)? && !self.verify(digest)?);
        match wrong() {
            Ok(false) => Found::Good,
            Ok(true) => self.remove_object(digest).map_or_else(Found::Trouble, |()| Found::Damaged),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Found::Gone,
            Err(e) => Found::Trouble(e),
        }
    }
}

#[cfg(test)]
#[path = "look_over_tests.rs"]
mod tests;
