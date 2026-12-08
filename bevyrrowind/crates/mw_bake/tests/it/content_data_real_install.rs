//! MQ21 content as data (`bevyrrowind/docs/specs/motion-quality.md`): the clip slot manifest comes through
//! the VFS (a layer at `animation/sources.ron` replaces the shipped one), a slot the graph file never names
//! plays by name, and the dev hot re-bake of one changed slot re-runs only that slot's clip.
//! Exact assertions on what resolves and what ran (logic, not look).
//! Skips (passes) without a Morrowind install or Quaternius UAL2 (bundled with Git LFS, or in the library
//! folder).

use std::collections::BTreeSet;
use std::sync::Arc;

use mw_bake::VfsInputs;
use mw_bake::anim::{self, ActorAnimSet, ActorSets};
use mw_bake::anim_hot::{HotAnimBake, HotBakeSetup};
use mw_bake::sources::AnimSources;
use mw_graphs::sources::{SOURCES_PATH, SourcesManifest};
use mw_graphs::{HUMANOID_SETS, Template};
use mw_install::MorrowindInstall;
use sf_anim_graph::CompiledGraph;
use sf_anim_graph::steps::{ANIMGRAPH_COMPILE, graph_subject};
use sf_bake::{Baker, ProductKey, Store};
use sf_vfs::{MemSource, Vfs};

const WAIST: &str = "traverse.mantle.waist";
const VAULT: &str = "traverse.vault";
/// A slot no graph file names: it exists in the manifest layer only.
const NEW_SLOT: &str = "test.manifest_only";

/// The shipped manifest cut to two UAL2 slots (`waist` playing `waist_clip`, the vault) plus, with
/// `extra`, [`NEW_SLOT`] playing `ClimbUp_2m`; every source kept.
fn manifest(waist_clip: &str, extra: bool) -> SourcesManifest {
    let mut m = SourcesManifest::builtin().clone();
    m.slots.retain(|name, _| name == WAIST || name == VAULT);
    for slot in m.slots.values_mut() {
        slot.candidates.retain(|c| c.source == "quaternius_ual2");
    }
    waist_clip.clone_into(&mut m.slots.get_mut(WAIST).unwrap().candidates[0].clip);
    if extra {
        let mut fresh = m.slots[WAIST].clone();
        "ClimbUp_2m".clone_into(&mut fresh.candidates[0].clip);
        m.slots.insert(NEW_SLOT.to_owned(), fresh);
    }
    m
}

/// The builtin layer, `layer` over it as a mod's `animation/sources.ron`, then the install.
fn vfs(install: &MorrowindInstall, layer: &SourcesManifest) -> Arc<Vfs> {
    let base = Vfs::builder().mount(mw_graphs::builtin_source()).mount(MemSource::new("mod").with(SOURCES_PATH, layer.to_ron()));
    Arc::new(mw_vfs::mount_install(install, base).unwrap().vfs)
}

fn setup() -> Option<MorrowindInstall> {
    let Ok((install, _)) = MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return None;
    };
    let sources = AnimSources::local();
    let file = AnimSources::virtual_path("quaternius_ual2", "UAL2_RM.glb");
    if sources.real_path(&file).is_none() {
        eprintln!("{file} not found (Git LFS?); skipping");
        return None;
    }
    Some(install)
}

/// The male humanoid set alone.
fn sets() -> ActorSets {
    let set = &HUMANOID_SETS[0];
    let s = ActorAnimSet {
        skeleton: set.skeleton.to_owned(),
        files: set.animations.iter().map(|f| (*f).to_owned()).collect(),
        humanoid: true,
        graphs: BTreeSet::from([Template::Humanoid.path().to_owned()]),
        actors: 1,
        ..ActorAnimSet::default()
    };
    ActorSets { sets: [(s.skeleton.clone(), s)].into(), ..ActorSets::default() }
}

fn graph(store: &Store, manifest: &sf_bake::Manifest) -> CompiledGraph {
    let key = ProductKey::new(ANIMGRAPH_COMPILE, graph_subject(Template::Humanoid.path(), HUMANOID_SETS[0].skeleton));
    let digest = manifest.products.get(&key).unwrap_or_else(|| panic!("{key} not baked"));
    CompiledGraph::from_bytes(&store.get(digest).unwrap()).unwrap()
}

fn reference(g: &CompiledGraph, slot: &str) -> Option<String> {
    g.slot_clip(slot).map(|c| g.clips[usize::from(c)].reference.clone())
}

/// A VFS layer at `animation/sources.ron` changes what clip a slot resolves to, and adds a slot the
/// graph file never names, playable by name: no rebuild, no graph edit.
#[test]
fn a_vfs_manifest_layer_swaps_a_slots_clip_and_adds_a_slot() {
    let Some(install) = setup() else { return };
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().join("store")).unwrap();
    let bake = |layer: &SourcesManifest| {
        let vfs = vfs(&install, layer);
        let sources = Arc::new(AnimSources::local_from_vfs(&vfs).unwrap());
        assert_eq!(&sources.manifest, layer, "the bake reads the VFS manifest");
        let inputs = Arc::new(VfsInputs::new(vfs, &install, dir.path().join("filehash.memo")).with_anim_sources(sources.clone()));
        let mut baker = Baker::new(store.clone(), inputs);
        let report = anim::bake_animation(&mut baker, &sets(), &sources);
        assert!(report.failures.is_empty(), "{:?}", report.failures);
        graph(&store, &baker.manifest())
    };
    assert!(!mw_graphs::builtin(Template::Humanoid).contains(NEW_SLOT));

    let shipped = bake(&manifest("ClimbUp_1m", false));
    assert_eq!(reference(&shipped, WAIST).as_deref(), Some("quaternius_ual2:ClimbUp_1m"));
    assert_eq!(reference(&shipped, NEW_SLOT), None);

    let modded = bake(&manifest("SafetyVault", true));
    assert_eq!(reference(&modded, WAIST).as_deref(), Some("quaternius_ual2:SafetyVault"), "the layer's clip");
    assert_eq!(reference(&modded, NEW_SLOT).as_deref(), Some("quaternius_ual2:ClimbUp_2m"), "a manifest-only slot plays by name");
    assert_eq!(reference(&modded, VAULT).as_deref(), Some("quaternius_ual2:SafetyVault"));
}

/// A key-pose move of a mod, under a made-up name, that one slot of the mod's manifest plays: it is baked and the graph
/// plays it by the slot's name. No list in Rust names a move.
#[test]
fn a_mods_own_pose_move_is_baked() {
    let Some(install) = setup() else { return };
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().join("store")).unwrap();
    let mut layer = manifest("ClimbUp_1m", false);
    let mut slot = layer.slots[WAIST].clone();
    slot.candidates.clear();
    slot.fallback = sf_anim_graph::asset::ClipFallback::Clip("pose:made_up".into());
    layer.slots.insert(NEW_SLOT.to_owned(), slot);
    let shipped = mw_graphs::poses::builtin_poses().remove(0);
    let text = mw_graphs::poses::builtin_pose(&shipped).unwrap();
    let pack = MemSource::new("mod").with(SOURCES_PATH, layer.to_ron()).with(&mw_graphs::poses::pose_path("made_up"), text);
    let vfs = Arc::new(mw_vfs::mount_install(&install, Vfs::builder().mount(mw_graphs::builtin_source()).mount(pack)).unwrap().vfs);

    let sources = Arc::new(AnimSources::local_from_vfs(&vfs).unwrap());
    assert_eq!(sources.manifest.poses().into_iter().collect::<Vec<_>>(), ["made_up"]);
    let inputs = Arc::new(VfsInputs::new(vfs, &install, dir.path().join("filehash.memo")).with_anim_sources(sources.clone()));
    let mut baker = Baker::new(store.clone(), inputs);
    let report = anim::bake_animation(&mut baker, &sets(), &sources);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    let products = baker.manifest();
    assert!(products.products.keys().any(|k| k.step == anim::ANIM_POSE && k.subject.ends_with("|made_up")), "the move is a product");
    assert_eq!(reference(&graph(&store, &products), NEW_SLOT).as_deref(), Some("pose:made_up"));
}

/// The dev hot re-bake: one slot's clip changed in the manifest re-runs that slot's `anim.retarget` (one
/// per skeleton) and the graph that plays it; every other clip is a cache hit.
#[test]
fn a_hot_rebake_of_one_changed_slot_rebakes_only_that_slot() {
    let Some(install) = setup() else { return };
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().join("store")).unwrap();
    let setup = HotBakeSetup { store: store.clone(), profile: "test".into(), install: install.clone() };
    let mut hot = HotAnimBake::new(setup, None).with_sets(sets());

    let first = hot.rebake(&vfs(&install, &manifest("ClimbUp_1m", false))).unwrap();
    assert!(first.failures.is_empty(), "{:?}", first.failures);
    assert_eq!(first.retargets_built, 2, "cold: both slots' clips");
    assert_eq!(store.load_manifest("test").unwrap(), first.manifest, "saved as the profile manifest");

    let same = hot.rebake(&vfs(&install, &manifest("ClimbUp_1m", false))).unwrap();
    assert_eq!((same.retargets_built, same.graphs_built), (0, 0), "nothing changed: nothing runs");
    assert!(same.graphs.is_empty() && same.slots.is_empty());

    // A UAL2 clip no shipped slot names (the graph file's own chains name the shipped ones: one of
    // those would also fill that slot).
    let file = AnimSources::virtual_path("quaternius_ual2", "UAL2_RM.glb");
    let digest = first.manifest.get(anim::SOURCE_CLIPS, &file).expect("UAL2's clip list");
    let named: BTreeSet<String> = SourcesManifest::builtin().slots.values().flat_map(|s| s.candidates.iter().map(|c| c.clip.clone())).collect();
    let fresh = anim::SourceClipsStep::decode(&store.get(&digest).unwrap()).unwrap().into_iter().find(|c| !named.contains(c)).expect("an unnamed clip");
    let swapped = hot.rebake(&vfs(&install, &manifest(&fresh, false))).unwrap();
    println!(
        "hot re-bake of one slot: {} retargets built, {} hits, {} graphs compiled, {:.1?}",
        swapped.retargets_built, swapped.retargets_hit, swapped.graphs_built, swapped.elapsed
    );
    assert!(swapped.failures.is_empty(), "{:?}", swapped.failures);
    assert_eq!(swapped.retargets_built, 1, "only the changed slot's clip, on the one skeleton");
    assert_eq!(swapped.retargets_hit, 1, "the vault is a hit");
    assert_eq!(swapped.graphs_built, 1);
    assert_eq!(swapped.graphs, [(Template::Humanoid.path().to_owned(), HUMANOID_SETS[0].skeleton.to_owned())]);
    assert_eq!(swapped.slots, [WAIST]);
    assert_eq!(reference(&graph(&store, &swapped.manifest), WAIST), Some(format!("quaternius_ual2:{fresh}")));
}

/// A line that names the clip a slot starts from cooks the same product anew: the graph is the same file, and the running game
/// still gets it (the graph and its slot are listed).
#[test]
fn a_hot_rebake_swaps_a_clip_whose_cook_rule_changed() {
    let Some(install) = setup() else { return };
    let dir = tempfile::tempdir().unwrap();
    let setup = HotBakeSetup { store: Store::open(dir.path().join("store")).unwrap(), profile: "test".into(), install: install.clone() };
    let mut hot = HotAnimBake::new(setup, None).with_sets(sets());
    let plain = manifest("ClimbUp_1m", true);
    let first = hot.rebake(&vfs(&install, &plain)).unwrap();
    assert!(first.failures.is_empty(), "{:?}", first.failures);

    let mut joined = plain.clone();
    NEW_SLOT.clone_into(&mut joined.slots.get_mut(WAIST).unwrap().starts_from);
    let edited = hot.rebake(&vfs(&install, &joined)).unwrap();
    assert!(edited.failures.is_empty(), "{:?}", edited.failures);
    let human = (Template::Humanoid.path().to_owned(), HUMANOID_SETS[0].skeleton.to_owned());
    let before = graph(hot.store(), &first.manifest);
    let after = graph(hot.store(), &edited.manifest);
    assert_eq!(reference(&before, WAIST), reference(&after, WAIST), "the same take plays");
    assert_eq!((edited.retargets_built, edited.graphs.as_slice()), (1, [human].as_slice()));
    assert_eq!(edited.slots, [WAIST]);
    // So does a limit of the manifest's `pose_match` (a smaller share spreads the way to that clip over more of the take).
    joined.pose_match.as_mut().unwrap().share /= 4.0;
    let limited = hot.rebake(&vfs(&install, &joined)).unwrap();
    assert!(limited.failures.is_empty(), "{:?}", limited.failures);
    assert_eq!((limited.retargets_built, limited.slots.as_slice()), (1, [WAIST.to_owned()].as_slice()));
    let back = hot.rebake(&vfs(&install, &plain)).unwrap();
    assert_eq!(back.slots, [WAIST], "and back");
}

/// A slot under a made-up name whose first take starts too far from the clip it joins plays its second, which goes on from
/// there (the rest of the same take: a one-shot is left at its last frame); without the line it plays the first.
#[test]
fn a_take_too_far_from_the_clip_it_joins_gives_way_to_the_next() {
    let Some(install) = setup() else { return };
    let bake = |joins: &str| {
        let mut layer = manifest("ClimbUp_1m", true);
        let mut slot = layer.slots[NEW_SLOT].clone();
        let take = slot.candidates[0].clone();
        let cut = |clip: &str, from: f32, to: f32| mw_graphs::sources::Candidate { clip: clip.into(), range: Some((from, to)), ..take.clone() };
        layer.slots.get_mut(NEW_SLOT).unwrap().candidates = vec![cut("ClimbUp_2m", 0.0, 0.1)];
        slot.candidates = vec![cut("SafetyVault", 0.0, 0.9), cut("ClimbUp_2m", 0.1, 0.9)];
        slot.max_gap_m = Some(0.02);
        joins.clone_into(&mut slot.starts_from);
        layer.slots.insert("test.join".into(), slot);
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().join("store")).unwrap();
        let vfs = vfs(&install, &layer);
        let sources = Arc::new(AnimSources::local_from_vfs(&vfs).unwrap());
        let inputs = Arc::new(VfsInputs::new(vfs, &install, dir.path().join("filehash.memo")).with_anim_sources(sources.clone()));
        let mut baker = Baker::new(store.clone(), inputs);
        let report = anim::bake_animation(&mut baker, &sets(), &sources);
        assert!(report.failures.is_empty(), "a refusal is not a failure: {:?}", report.failures);
        reference(&graph(&store, &baker.manifest()), "test.join").unwrap_or_else(|| panic!("joins {joins:?}: no clip plays: {:?}", report.rejected))
    };
    assert_eq!(bake(""), "quaternius_ual2:SafetyVault@0-0.9");
    assert_eq!(bake(NEW_SLOT), "quaternius_ual2:ClimbUp_2m@0.1-0.9");
}
