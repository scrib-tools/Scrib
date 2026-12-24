//! A whole bake of a made-up game without a single record in it.

use std::collections::BTreeSet;
use std::sync::{Mutex, PoisonError};

use sf_ui::setup_parts::SetupPartDef;

use super::*;
use crate::first_start::tests::{Machine, shipped_parts};

static STEPS: Mutex<BTreeSet<&'static str>> = Mutex::new(BTreeSet::new());

/// The steps a bake in this process had registered at its end.
pub(super) fn saw_steps(baker: &sf_bake::Baker) {
    STEPS.lock().unwrap_or_else(PoisonError::into_inner).extend(baker.step_ids());
}

/// Without a record the bake runs all its chains all the same; what fails here for want of content is told on the parts too.
#[test]
fn every_work_and_every_step_of_a_bake_has_one_part_in_the_record() {
    let machine = Machine::new();
    let install = MorrowindInstall::open(machine.at("game")).unwrap();
    let progress = Progress::default();
    let ended = run(&install, Some(machine.at("bake")), &sf_tunables::Tunables::default(), true, |_| sf_terrain::LayerCap::default(), &progress);
    // Without land there is no scene: its steps are the only ones a chain registers later than at its start.
    assert!(ended.unwrap_err().to_string().contains("static scene not baked"));

    let parts = shipped_parts();
    let owners = |of: fn(&SetupPartDef) -> &Vec<String>, name: &str| parts.iter().filter(|p| of(p).iter().any(|n| n == name)).count();
    // Stages that hold others' work, or none of a part.
    let held = ["places", "distance", "finish"];
    let works: BTreeSet<String> = progress.works().0.into_iter().map(|w| w.id).collect();
    for work in &works {
        assert_eq!(owners(|p| &p.work, work), usize::from(!held.contains(&work.as_str())), "work `{work}`");
    }
    let mut steps = STEPS.lock().unwrap_or_else(PoisonError::into_inner).clone();
    // The map has a baker of its own.
    steps.extend(mw_bake::early::LATER);
    steps.extend([mw_bake::scene::CELLS_STEP, mw_bake::scene::CHAINS_STEP]);
    for step in &steps {
        assert_eq!(owners(|p| &p.steps, step), 1, "step `{step}`");
    }
    for part in &parts {
        assert!(part.work.iter().all(|w| works.contains(w)) && part.steps.iter().all(|s| steps.contains(s.as_str())), "{part:?}");
    }
    let failures = progress.failures();
    assert!(failures.iter().any(|f| f.step == "scene") && failures.iter().any(|f| f.step == sf_terrain::bake::LAYERS_STEP), "{failures:#?}");
    for failure in &failures {
        assert_eq!(owners(|p| &p.steps, &failure.step) + owners(|p| &p.work, &failure.step), 1, "{failure:?}");
    }
}

/// The made-up game has no land, so the bake ends with an error and stamps no finish whatever is left: that a bake with something left
/// never does is `Finishing::end`'s flag, and here that neither the fingerprint nor an old product goes.
#[test]
fn what_is_left_keeps_its_old_products_and_the_bake_is_not_called_whole_until_it_is_taken_back() {
    use mw_bake::early::steps_of;
    let machine = Machine::new();
    let install = MorrowindInstall::open(machine.at("game")).unwrap();
    let (store, profile) = (Store::open(machine.at("bake")).unwrap(), mw_bake::profile_name(&install));
    let works = ["far", "map", "rocks", "water"].map(str::to_owned);
    // Each step's part in the record is the one that has its work.
    for (work, step) in works.iter().flat_map(|w| left_steps(std::slice::from_ref(w)).into_iter().map(move |s| (w, s))) {
        assert!(shipped_parts().iter().any(|p| p.can_wait && p.work.contains(work) && p.steps.iter().any(|s| s == step)), "{work}: {step}");
    }
    assert_eq!(left_steps(&works).len(), mw_bake::early::LATER.len() + 1);
    let old = |step: &str| (sf_bake::ProductKey::new(step, "old"), store.put(step.as_bytes(), false).unwrap());
    let before = sf_bake::Manifest { products: left_steps(&works).into_iter().map(old).collect() };
    store.save_manifest(&profile, &before).unwrap();
    let bake = |left: &[String]| {
        let progress = Progress::default();
        assert!(progress.leave(left));
        let ended = run(&install, Some(machine.at("bake")), &sf_tunables::Tunables::default(), false, |_| sf_terrain::LayerCap::default(), &progress);
        assert!(ended.unwrap_err().to_string().contains("static scene not baked"));
        assert_eq!(progress.passed_by(), left);
        store.load_manifest(&profile).unwrap()
    };
    let content = || sf_bake::Digest(crate::mods::profile_identity().unwrap().fingerprint);
    let now = bake(&works);
    assert!(before.products.iter().all(|(key, digest)| now.products.get(key) == Some(digest) && store.verify(digest).unwrap()));
    assert_ne!(store.profile_fingerprint(&profile), Some(content()));
    assert!(store.ended_without(&profile, &content()) && !store.has_finish(&profile));
    // One alone: the others are made, and only its old ones stay.
    let now = bake(&works[1..2]);
    let kept: BTreeSet<&str> = now.products.keys().filter(|k| k.subject == "old").map(|k| k.step.as_str()).collect();
    assert_eq!(kept, steps_of("map").iter().copied().collect());
    let now = bake(&[]);
    assert!(now.products.keys().all(|k| k.subject != "old"), "taken back: the bake's own list");
    assert_eq!(store.profile_fingerprint(&profile), Some(content()));
}
