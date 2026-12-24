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
    let held = ["look", "places", "distance", "finish"];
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

/// This game has no land, so its bake ends with an error whatever is left: neither the fingerprint nor an old product goes for that.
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

#[test]
fn each_step_behind_the_start_point_is_of_one_work_and_that_work_and_the_step_are_of_one_part() {
    use mw_bake::early::{LATER, steps_of};
    let works = ["far", "map", "water"];
    for step in LATER {
        assert_eq!(works.iter().filter(|w| steps_of(w).contains(&step)).count(), 1, "{step}");
    }
    let parts = shipped_parts();
    let part = |work: &str| parts.iter().find(|p| p.work.iter().any(|w| w == work)).unwrap();
    for work in works.iter().chain(&["rocks"]) {
        let steps = left_steps(&[(*work).to_owned()]);
        assert!(!steps.is_empty() && steps.iter().all(|s| part(work).steps.iter().any(|p| p == s)), "{work}");
    }
    // And none is in a part that no work brings.
    let left: BTreeSet<_> = left_steps(&["far", "map", "water", "rocks"].map(str::to_owned)).into_iter().collect();
    let listed: BTreeSet<_> = parts.iter().filter(|p| p.can_wait).flat_map(|p| p.steps.iter().map(String::as_str)).collect();
    assert_eq!(left, listed);
}

/// A game of one flat cell of land.
fn island(machine: &Machine) -> MorrowindInstall {
    use tes3::esp::{Cell, FileType, Header, Landscape, LandscapeFlags, Plugin, TextureIndices, VertexHeights};
    let land = Landscape {
        grid: (0, 0),
        landscape_flags: LandscapeFlags::USES_VERTEX_HEIGHTS_AND_NORMALS | LandscapeFlags::USES_TEXTURES,
        vertex_heights: VertexHeights { offset: 4.0, data: Box::new([[0; 65]; 65]) },
        texture_indices: TextureIndices { data: Box::new([[0; 16]; 16]) },
        ..Landscape::default()
    };
    let mut cell = Cell::default();
    cell.data.grid = (0, 0);
    let objects = vec![Header { file_type: FileType::Esm, ..Header::default() }.into(), cell.into(), land.into()];
    std::fs::write(machine.at("game/Data Files/Morrowind.esm"), Plugin { objects }.save_bytes().unwrap()).unwrap();
    // The ground's own picture: 4 by 4, uncompressed, one colour.
    let mut picture = vec![0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 4, 0, 24, 0];
    picture.extend([90; 48]);
    std::fs::create_dir_all(machine.at("game/Data Files/Textures")).unwrap();
    std::fs::write(machine.at("game/Data Files/Textures/_land_default.tga"), picture).unwrap();
    // No clips: a checkout may have only the names of the shipped ones.
    std::fs::create_dir_all(machine.at("game/Data Files/animation")).unwrap();
    std::fs::write(machine.at("game/Data Files/animation/sources.ron"), "(sources: {}, slots: {})").unwrap();
    MorrowindInstall::open(machine.at("game")).unwrap()
}

/// Every object's bytes and date, by its path.
fn objects(machine: &Machine) -> std::collections::BTreeMap<String, (Vec<u8>, std::time::SystemTime)> {
    let root = machine.at("bake/objects");
    let files = sf_bake::folder_files(&root).unwrap().unwrap();
    files.into_iter().map(|f| (f.path.clone(), (std::fs::read(root.join(&f.path)).unwrap(), root.join(&f.path).metadata().unwrap().modified().unwrap()))).collect()
}

#[test]
fn a_whole_bake_is_stamped_and_a_damaged_product_of_a_part_prepared_again_is_made_anew() {
    let machine = Machine::new();
    let install = island(&machine);
    let profile = mw_bake::profile_name(&install);
    let bake = |progress: &Progress| run(&install, Some(machine.at("bake")), &sf_tunables::Tunables::default(), false, |_| sf_terrain::LayerCap::default(), progress);
    let open = || Store::open(machine.at("bake")).unwrap();
    let whole = || (open().has_finish(&profile), open().profile_fingerprint(&profile) == Some(sf_bake::Digest(crate::mods::profile_identity().unwrap().fingerprint)));
    let usual = Progress::default();
    bake(&usual).unwrap();
    assert_eq!(whole(), (true, true));
    let first = open().load_manifest(&profile).unwrap();
    // Left: not stamped, its products listed. Taken back: stamped, and the same list.
    open().forget_finish(&profile).unwrap();
    let progress = Progress::default();
    let map = ["map".to_owned()];
    assert!(progress.leave(&map));
    bake(&progress).unwrap();
    assert_eq!(whole(), (false, false));
    let left = open().load_manifest(&profile).unwrap();
    let steps = mw_bake::early::steps_of("map");
    assert!(first.products.iter().filter(|(k, _)| steps.contains(&k.step.as_str())).all(|(k, d)| left.products.get(k) == Some(d)));
    bake(&Progress::default()).unwrap();
    assert_eq!((whole(), open().load_manifest(&profile).unwrap()), ((true, true), first.clone()));

    // One of the ground's files is damaged on disk: a bake does not notice.
    let parts = shipped_parts();
    let ground = &parts.iter().find(|p| p.id == "ground").unwrap().steps;
    let before = objects(&machine);
    let (_, digest) = first.products.iter().find(|(k, _)| k.step == sf_terrain::bake::TILE_STEP).unwrap();
    let path = format!("{}/{}", &digest.hex()[..2], &digest.hex()[2..]);
    let file = machine.at("bake/objects").join(&path);
    let mut bytes = before[&path].0.clone();
    *bytes.last_mut().unwrap() ^= 1;
    std::fs::write(&file, bytes).unwrap();
    bake(&Progress::default()).unwrap();
    assert!(!open().verify(digest).unwrap());
    // A stop right after the look: the damaged file is gone, and nothing says that the bake is whole.
    let store = open();
    let looked = store.look_over(&profile, ground, |_| {}, || false, || {}).unwrap();
    assert_eq!((looked.damaged.len(), looked.gone.len(), looked.trouble.len()), (1, 0, 0));
    assert!(!file.exists() && whole() == (false, false));
    // Again in one go, from the damage on.
    std::fs::write(&file, "wet").unwrap();
    let progress = Progress::default();
    progress.look_over(ground.clone());
    bake(&progress).unwrap();
    assert_eq!((whole(), open().load_manifest(&profile).unwrap()), ((true, true), first));
    // What this small game cannot make fails no bake, and the look adds nothing to it.
    assert_eq!(progress.failures(), usual.failures());
    assert!(progress.snapshot().finished.iter().any(|s| s.id == LOOK_STAGE && s.done > 0));
    let after = objects(&machine);
    assert!(after.keys().eq(before.keys()), "no other object came or went");
    assert_eq!(after[&path].0, before[&path].0, "byte for byte");
    assert!(after.iter().all(|(p, now)| *p == path || *now == before[p]), "no other file was written");
}
