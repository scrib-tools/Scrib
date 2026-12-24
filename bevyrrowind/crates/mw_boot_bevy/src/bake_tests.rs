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
