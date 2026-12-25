//! "Nothing changed" for `bevyrrowind bake` ([`sf_bake::InputStamp`], bake.md "Nothing changed"): everything the command
//! reads, in one digest.
//!
//! What goes in: the profile fingerprint (every loose file and archive by size and date, the mods, their order and texture
//! settings, the generated layers), the install's folders and ini, the running executable, every tunable's value
//! (but `sf_bake`'s own, which change no product), the ground
//! texture size the chosen graphics preset loads, and the animation libraries' folders. They are listed whole, not by the manifest's files: `rest_from` takes are read straight from
//! the folder (`anim.rs` `rest_reference`). The user data folder and the profile's name show in the fingerprint; the
//! environment names folders only ([`crate::sources::LIBRARY_ENV`]), which are here by what they resolve to.
//!
//! The executable and not a table of step versions: the keys, the plan parameters and the rules are Rust and bump no
//! version. A new build therefore takes the full look once.

use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use mw_install::MorrowindInstall;
use sf_bake::{Digest, InputStamp, Leftovers, Store};
use sf_terrain::LayerCap;
use sf_tunables::Tunables;

use crate::sources::AnimSources;

/// The hash of the running executable, for [`stamp`].
pub fn executable() -> io::Result<Digest> {
    sf_bake::hash_file(&std::env::current_exe()?)
}

/// The stamp of a bake (module docs). `fingerprint`: the profile's; `executable`: [`executable`]; `ground`:
/// [`crate::world::ground_cap`], the same for the presets that need the same arrays.
pub fn stamp(
    install: &MorrowindInstall,
    fingerprint: Digest,
    executable: Digest,
    tunables: &Tunables,
    ground: LayerCap,
    anim: &AnimSources,
) -> io::Result<Digest> {
    let mut s = InputStamp::new("mw_bake/finish/2");
    s.text("ground layers", &format!("{ground:?}"));
    s.digest("profile", &fingerprint).digest("executable", &executable);
    s.text("install", &install.root.to_string_lossy()).text("data files", &install.data_files.to_string_lossy());
    s.file("ini", &install.root.join("Morrowind.ini"))?;
    let read = |name: &str| !sf_bake::TUNABLES.iter().any(|d| d.name() == name);
    let mut values: Vec<(&str, String)> = tunables.iter().filter(|(_, t)| read(t.name())).map(|(_, t)| (t.name(), format!("{:?}", t.value()))).collect();
    values.sort_unstable();
    for (name, value) in values {
        s.text(name, &value);
    }
    s.folder("animation library", &anim.dir)?;
    if let Some(bundled) = &anim.bundled {
        s.folder("bundled animation", bundled)?;
    }
    Ok(s.finish())
}

/// The folder of the solved waters under a store's root ([`sf_water::network::world::kept_in`]).
fn beside() -> Vec<PathBuf> {
    sf_water::network::world::kept_in(Path::new(""), "any").parent().map(Path::to_path_buf).into_iter().collect()
}

/// The bake at hand and whether the last one stands for it.
pub struct Finishing {
    store: Store,
    profile: String,
    /// Why there is none: then nothing is skipped and nothing kept.
    stamp: io::Result<Digest>,
    /// Went wrong without failing the bake.
    pub left: Leftovers,
}

impl Finishing {
    #[must_use]
    pub fn new(store: &Store, profile: &str, stamp: io::Result<Digest>) -> Self {
        Self { store: store.clone(), profile: profile.to_owned(), stamp, left: Leftovers::default() }
    }

    /// The line to end with when nothing changed since the last finished bake, with what that one left out. `None`: bake;
    /// the old finish is gone by then. `full`: bake whatever is on record.
    pub fn nothing_to_do(&self, full: bool, elapsed: impl Fn() -> Duration) -> io::Result<Option<String>> {
        let why = match &self.stamp {
            _ if full => "asked for (--full)".to_owned(),
            Err(e) => format!("what the bake reads cannot be listed: {e}"),
            Ok(stamp) => match self.store.last_finish(&self.profile, stamp, &beside()) {
                Ok(held) => {
                    let mut said: Vec<String> = held.notes.iter().map(|n| format!("  left out, as in the last full look: {n}")).collect();
                    said.push(format!("nothing changed since the last bake: {} products in place, {:.2?} (--full looks at each)", held.products, elapsed()));
                    return Ok(Some(said.join("\n")));
                }
                Err(look) => look.to_string(),
            },
        };
        println!("full look: {why}");
        self.store.forget_finish(&self.profile)?;
        Ok(None)
    }

    /// The last act of a bake whose manifest is saved. `failed`: it ends with an error, or left something for later. Returns whether the next may skip.
    pub fn end(self, failed: bool) -> io::Result<bool> {
        for line in &self.left.passing {
            eprintln!("  may pass, so the next bake looks again: {line}");
        }
        match self.stamp {
            Ok(stamp) if !failed && self.left.passing.is_empty() => {
                self.store.save_finish(&self.profile, &stamp, &beside(), self.left.lasting)?;
                Ok(true)
            }
            _ => Ok(false),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use mw_graphs::sources::SourcesManifest;
    use sf_bake::Manifest;
    use sf_tunables::Spec;

    use super::*;
    use crate::world::ground_cap;

    /// A made-up install, library folder and store.
    struct World {
        dir: tempfile::TempDir,
        install: MorrowindInstall,
        fingerprint: Digest,
        executable: Digest,
        tunables: Tunables,
        texture_cap: Option<u32>,
        product: Digest,
    }

    impl World {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let data = dir.path().join("game/Data Files");
            fs::create_dir_all(&data).unwrap();
            fs::write(data.join("Morrowind.esm"), b"").unwrap();
            let install = MorrowindInstall::open(dir.path().join("game")).unwrap();
            let mut tunables = Tunables::default();
            tunables.register(Spec::float("made.up", 1.0)).unwrap();
            tunables.register_def(&sf_terrain::LAYERS_BAKE_FLOOR_PX).unwrap();
            tunables.register_def(&sf_bake::CHAINS_AT_ONCE).unwrap();
            tunables.register_all(sf_nav_bake::area::TUNABLES).unwrap();
            let product = Store::open(dir.path().join("store")).unwrap().put(b"a product", false).unwrap();
            Self { dir, install, fingerprint: Digest::of(b"files"), executable: Digest::of(b"build 1"), tunables, texture_cap: Some(1024), product }
        }

        /// One `bake`: whether it looked. The products are always the same one.
        fn bake(&self, full: bool, failed: bool) -> bool {
            let store = Store::open(self.dir.path().join("store")).unwrap();
            let anim = AnimSources::new(SourcesManifest::default(), self.dir.path().join("clips"));
            let finishing = Finishing::new(&store, "p", stamp(&self.install, self.fingerprint, self.executable, &self.tunables, ground_cap(self.texture_cap, &self.tunables), &anim));
            if finishing.nothing_to_do(full, Duration::default).unwrap().is_some() {
                return false;
            }
            store.put(b"a product", false).unwrap();
            let products = [(sf_bake::ProductKey::new("step", "a"), self.product)].into();
            store.save_manifest("p", &Manifest { products }).unwrap();
            assert_eq!(finishing.end(failed).unwrap(), !failed);
            true
        }

        /// The change makes the next bake look, and only that one.
        fn looks_once(&self, what: &str) {
            assert!(self.bake(false, false), "{what}: looks again");
            assert!(!self.bake(false, false), "{what}: then nothing changed");
        }
    }

    #[test]
    fn a_bake_looks_again_after_each_kind_of_change_and_only_then() {
        let mut w = World::new();
        w.looks_once("first bake");
        w.fingerprint = Digest::of(b"files, one changed");
        w.looks_once("a changed file");
        let id = w.tunables.id("made.up").unwrap();
        w.tunables.set_text(id, "2").unwrap();
        w.looks_once("a changed tunable");
        for def in sf_nav_bake::area::TUNABLES {
            let id = w.tunables.id(def.name()).unwrap();
            w.tunables.set_text(id, if def.name().ends_with("_m") { "100" } else { "true" }).unwrap();
            w.looks_once("another start of the walking tiles");
        }
        let chains = w.tunables.id("bake.chains_at_once").unwrap();
        w.tunables.set_text(chains, "1").unwrap();
        assert!(!w.bake(false, false), "how many chains run at once changes no product");
        for lower in [Some(256), Some(512), Some(1024)] {
            w.texture_cap = lower;
            assert!(!w.bake(false, false), "{lower:?}: the same ground");
        }
        w.texture_cap = Some(2048);
        w.looks_once("a preset with larger ground textures");
        w.texture_cap = None;
        assert!(!w.bake(false, false), "no cap: the same ground");
        let floor = w.tunables.id("terrain.layers.bake_floor_px").unwrap();
        w.tunables.set_text(floor, "512").unwrap();
        w.looks_once("another floor");
        w.texture_cap = Some(1024);
        w.looks_once("back to the lower preset");
        assert_eq!(ground_cap(Some(256), &w.tunables).max_edge, Some(512), "the tunable is the floor");
        w.executable = Digest::of(b"build 2");
        w.looks_once("another build");
        fs::create_dir_all(w.dir.path().join("clips/pack")).unwrap();
        w.looks_once("an animation folder");
        fs::write(w.dir.path().join("clips/pack/walk.bvh"), "clip").unwrap();
        w.looks_once("a file in the animation folder");
        fs::create_dir_all(w.dir.path().join("store").join(&beside()[0])).unwrap();
        fs::write(w.dir.path().join("store").join(&beside()[0]).join("river"), "wet").unwrap();
        w.looks_once("a changed water");
        let hex = w.product.hex();
        fs::remove_file(w.dir.path().join("store/objects").join(&hex[..2]).join(&hex[2..])).unwrap();
        w.looks_once("a deleted object");
        assert!(w.bake(true, false), "--full looks");
        assert!(!w.bake(false, false), "and leaves a finish");
    }

    #[test]
    fn a_failed_bake_is_never_skipped() {
        let w = World::new();
        w.looks_once("first bake");
        assert!(w.bake(true, true));
        assert!(w.bake(false, true), "after a failure the next looks again");
        w.looks_once("after a failure");
    }
}
