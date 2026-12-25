//! The point in `bevyrrowind bake` from which the game may start (bake.md "What bakes when"), and what comes behind it.

use std::io;

use mw_world::ids;
use sf_bake::{Baker, Manifest, Store};
use sf_terrain::bake::BakedTerrain;

/// The steps the bake runs behind the point: the game starts without them, and no step before the point reads them.
/// - The far field: without it the plugin is left out as with `--off farfield`; large things are drawn one by one to the far
///   ring, which costs frames, and there is nothing beyond.
/// - The map: its screen shows the places alone.
/// - What stands in the running waters: a water is read back only on the very ground and solids it was solved on, so an old
///   tile serves the old water or none (then the rivers are drawn as without a solve). The waters lie beside the store.
///
/// Old ones are listed until the new are there ([`Store::save_early`]): far proxies of a house a mod took away stay in the
/// distance, as before the bake.
///
/// Not here: the walking tiles that may follow too ([`crate::nav::first`]). An old one would hide a wall a mod moved, so the
/// ones that still hold are found out before the point and listed as made; one that is missing the game builds itself.
pub const LATER: [&str; 13] = joined([FAR, MAP, WATER]);

/// The far field's steps in [`LATER`].
const FAR: &[&str] = &[
    sf_lod::products::TEXTURE_STEP,
    sf_lod::products::POLICY_STEP,
    sf_lod::products::IMPOSTOR_STEP,
    sf_lod::products::L1_STEP,
    sf_lod::products::L2_STEP,
    sf_lod::products::L3_STEP,
    sf_lod::products::DIR_STEP,
    sf_lod::products::NEAR_STEP,
];
/// The map's.
const MAP: &[&str] = &[sf_map_bake::MAP_INDEX, sf_map_bake::MAP_PX, sf_map_bake::MAP_TILE, sf_map_bake::MAP_REGIONS];
/// The running waters'.
const WATER: &[&str] = &[sf_water::solids::STEP];

/// The `lists` one after another; does not compile unless they come to `N`.
const fn joined<const N: usize, const M: usize>(lists: [&[&'static str]; M]) -> [&'static str; N] {
    let mut all = [""; N];
    let (mut n, mut list) = (0, 0);
    while list < M {
        let mut i = 0;
        while i < lists[list].len() {
            all[n] = lists[list][i];
            (n, i) = (n + 1, i + 1);
        }
        list += 1;
    }
    assert!(n == N);
    all
}

/// The steps of [`LATER`] that `work` makes, by the name the bake asks for it; none for another work.
#[must_use]
pub fn steps_of(work: &str) -> &'static [&'static str] {
    match work {
        "far" => FAR,
        "map" => MAP,
        "water" => WATER,
        _ => &[],
    }
}

/// Whether `manifest` has what the game refuses to open without (`mw_exterior_bevy` `exterior::build`).
#[must_use]
pub fn opens(store: &Store, manifest: &Manifest) -> bool {
    let exterior = ids::exterior();
    manifest.get(sf_world::bake::DIR_STEP, exterior.as_str()).is_some() && !BakedTerrain::new(store.clone(), manifest, exterior.clone()).tiles().is_empty()
}

/// Saves what `baker` made so far as `profile`'s manifest and says that the game may start: `true`, once a bake. When the
/// game would not open with it, nothing is saved, an older manifest stays, and that is said. `also`: steps besides
/// [`LATER`] that are still to come; `partly`: what else is, in words. A product that failed does not hold the start back, as it did not when the bake was
/// one piece; the line counts them, the end of the bake names them.
pub fn may_start(baker: &Baker, profile: &str, also: &[&str], partly: Option<&str>) -> io::Result<bool> {
    let made = baker.manifest();
    if !opens(baker.store(), &made) {
        println!("the game cannot start on this bake yet: the exterior's index or ground is missing; the end says why");
        return Ok(false);
    }
    let kept = baker.store().save_early(profile, &made, &[&LATER, also].concat())?;
    let missing = match baker.failures().len() {
        0 => String::new(),
        n => format!(", {n} could not be made (the end says which matter)"),
    };
    let old = if kept == 0 { String::new() } else { format!("; {kept} from the last bake stand in for what follows") };
    let partly = partly.map(|p| format!(", {p}")).unwrap_or_default();
    println!("the game may start now: {} products saved{missing}{old}. Still to come: the distance, the map, running water{partly}", made.products.len());
    Ok(true)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use sf_bake::{BakeError, Digest, Inputs, PlanCx, ProductKey, RunCx, Step};
    use sf_terrain::TileCoord;
    use sf_terrain::bake::{TILE_STEP, tile_subject};

    use super::*;

    struct NoInputs;
    impl Inputs for NoInputs {
        fn file_fingerprint(&self, _: &str) -> Result<Option<Digest>, BakeError> {
            Ok(None)
        }
        fn read_file(&self, path: &str) -> Result<Vec<u8>, BakeError> {
            Err(BakeError::Other(path.to_owned()))
        }
        fn record_fingerprint(&self, _: &str, _: &str) -> Result<Option<Digest>, BakeError> {
            Ok(None)
        }
    }

    /// Any step by name: the subject's own bytes, `bad` refused.
    struct Echo(&'static str);
    impl Step for Echo {
        fn id(&self) -> &'static str {
            self.0
        }
        fn version(&self) -> u32 {
            1
        }
        fn plan(&self, _: &str, _: &mut PlanCx) -> Result<(), BakeError> {
            Ok(())
        }
        fn run(&self, subject: &str, _: &mut RunCx<'_>) -> Result<Vec<u8>, BakeError> {
            if subject == "bad" { Err(BakeError::Other("refused".into())) } else { Ok(subject.as_bytes().to_vec()) }
        }
    }

    fn baked(store: &Store, keys: &[ProductKey]) -> Baker {
        let mut baker = Baker::new(store.clone(), Arc::new(NoInputs));
        for step in [sf_world::bake::DIR_STEP, TILE_STEP, "mesh", "rocks", LATER[0]] {
            baker.register(Echo(step));
        }
        baker.bake(keys);
        baker
    }

    #[test]
    fn the_game_may_start_once_its_ground_is_there_and_never_loses_an_older_start() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        let world = ids::exterior();
        let index = ProductKey::new(sf_world::bake::DIR_STEP, world.as_str());
        let ground = ProductKey::new(TILE_STEP, tile_subject(&world, TileCoord::new(0, 0, 0)));
        let key = |step: &str| ProductKey::new(step, "x");
        // The old bake, whole.
        let old = baked(&store, &[index.clone(), ground.clone(), key("mesh"), key("rocks"), key(LATER[0])]).manifest();
        store.save_manifest("p", &old).unwrap();
        store.save_profile_fingerprint("p", &Digest::of(b"mods")).unwrap();
        for part in [&[index.clone(), key("mesh")][..], &[ground.clone(), key("mesh")]] {
            assert!(!may_start(&baked(&store, part), "p", &["rocks"], None).unwrap());
            assert_eq!(store.load_manifest("p").unwrap(), old, "the older start stays");
        }
        // A product that fails holds nothing back; the rocks and the distance of the old bake stay.
        let made = baked(&store, &[index, ground, key("mesh"), ProductKey::new("mesh", "bad")]);
        assert!(may_start(&made, "p", &["rocks"], Some("2 of 3 walking tiles")).unwrap());
        assert_eq!(store.load_manifest("p").unwrap(), old);
        assert_ne!(store.profile_fingerprint("p"), Some(Digest::of(b"mods")), "`mods` does not call it up to date");
    }
}
