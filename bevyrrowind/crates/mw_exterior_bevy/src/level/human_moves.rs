//! What a level's people do (superfargoth human-rig.md): the clips of `human/moves.ron` on the skeleton that file names, read from the
//! animation library off the frame. Until they are there, and when they are missing, a person stands on joints of its own.

use std::path::PathBuf;
use std::sync::Arc;

use bevy::prelude::*;
use bevy::tasks::{AsyncComputeTaskPool, Task, block_on, poll_once};
use mw_bake::anim::{HumanoidTarget, MwAnimRules, anim_importers, cook_library_clip, library_rig};
use mw_bake::sources::AnimSources;
use mw_boot_bevy::hot_reload::DataChanged;
use serde::Deserialize;
use sf_anim::{Clip, ClipRules, Looping, RigHints, Skeleton};
use sf_anim_bevy::{AnimAsset, AnimLod, Animator, SkeletonBinding, spawn_rig};
use sf_anim_graph::asset::{GraphAsset, ParamKind};
use sf_anim_graph::{CompileSource, compile};
use sf_bake::ProductKey;
use sf_character::RigMap;
use sf_human_bevy::HumanMover;
use sf_scenekit_bevy::KitAppExt;
use sf_scenekit_bevy::sf_scenekit::KitValue;
use sf_vfs::{Vfs, VfsPath};

const PATH: &str = "human/moves.ron";
/// The graph's parameter that says what a person does; the option list and the action of the panel's row.
const DOES: &str = "does";
const OPTIONS: &str = "human-does";
const ACTION: &str = "human.does";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    skeleton: String,
    graph: GraphAsset,
}

/// What this person does, by its name in the file.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub(super) struct Does(pub String);

#[derive(Resource, Clone)]
pub(super) struct Moves {
    asset: Arc<AnimAsset>,
    map: Arc<RigMap>,
    pub names: Vec<String>,
}

#[derive(Resource)]
struct Reading(Task<Result<Moves, String>>);

struct Library<'a> {
    sources: &'a AnimSources,
    target: &'a HumanoidTarget,
}

impl CompileSource for Library<'_> {
    fn clip(&mut self, reference: &str) -> Result<(ProductKey, Clip), String> {
        let (source, clip) = reference.split_once(':').ok_or_else(|| format!("clip {reference:?}: <source>:<clip> is needed"))?;
        let rules = ClipRules { looping: Looping::Whole, ..ClipRules::default() };
        let clip = cook_library_clip(source, &file(self.sources, source)?.1, Some(clip), &rules, self.target)?;
        Ok((ProductKey::new("human.moves", reference), clip))
    }
    fn subgraph(&mut self, path: &str) -> Result<GraphAsset, String> {
        Err(format!("{path}: no other graph is read here"))
    }
}

/// A source's first file, as the importers know it and on disk.
fn file(sources: &AnimSources, source: &str) -> Result<(String, PathBuf), String> {
    let of = sources.manifest.sources.get(source).ok_or_else(|| format!("no animation source {source:?}"))?;
    let name = &of.files.first().ok_or_else(|| format!("animation source {source:?} has no file"))?.name;
    let path = AnimSources::virtual_path(source, name);
    let real = sources.real_path(&path).ok_or_else(|| format!("{name} is not there (Git LFS, or the animation library)"))?;
    Ok((path, real))
}

fn read(vfs: &Vfs) -> Result<Moves, String> {
    let (found, wrong) = vfs.read_parsed(&VfsPath::new(PATH).map_err(|e| e.to_string())?, |t| ron::from_str::<File>(t).map_err(|e| e.to_string()));
    let File { skeleton: source, graph } = found.ok_or_else(|| if wrong.is_empty() { format!("no {PATH}") } else { wrong.join("; ") })?;
    let sources = AnimSources::local_from_vfs(vfs)?;
    let (path, real) = file(&sources, &source)?;
    let bytes = std::fs::read(&real).map_err(|e| format!("{}: {e}", real.display()))?;
    let made = anim_importers().for_path(&path).ok_or_else(|| format!("{path}: no importer"))?.import(&path, &bytes).map_err(|e| format!("{}: {e}", real.display()))?;
    let mut rules = MwAnimRules::skeleton_rules();
    rules.root_motion_joint.clone_from(&made.root_motion);
    let joints = made.skeleton.as_ref().ok_or_else(|| format!("{path}: no skeleton"))?;
    let (skeleton, _) = Skeleton::with_rules(joints, &rules).map_err(|e| e.to_string())?;
    let (map, rig) = library_rig(&skeleton, &source).ok_or_else(|| format!("{path}: no humanoid"))?;
    let hints = RigHints { profile: map.profile(&skeleton).ok(), ..RigHints::default() };
    let profile = sf_anim::detect_profile(&skeleton, &hints).map_err(|e| e.to_string())?;
    let target = HumanoidTarget { skeleton, map, rig, profile };
    let names = graph.params.iter().find_map(|p| if let (DOES, ParamKind::Names(n)) = (p.name.as_str(), &p.kind) { Some(n.clone()) } else { None });
    let names = names.ok_or_else(|| format!("{PATH}: the graph has no names {DOES:?}"))?;
    let mut clips = Library { sources: &sources, target: &target };
    let compiled = compile(PATH, &graph, &target.skeleton, &mut clips).map_err(|e| e.to_string())?;
    let clips = compiled.clips.iter().map(|c| clips.clip(&c.reference).map(|(_, clip)| Arc::new(clip))).collect::<Result<_, _>>()?;
    let asset = AnimAsset::new(Arc::new(target.skeleton), Arc::new(compiled), clips).map_err(|e| e.to_string())?;
    Ok(Moves { asset: Arc::new(asset), map: Arc::new(target.map), names })
}

/// Reads the file now, and again when a dev build sees it saved. `vfs` is the game's.
pub(super) fn add(app: &mut App, vfs: Arc<Vfs>) {
    app.insert_resource(start(vfs)).add_message::<DataChanged>().add_systems(Update, (again, arrive).chain());
    app.kit_options(OPTIONS, |w| w.get_resource::<Moves>().map(|m| m.names.clone()).unwrap_or_default()).kit_action(ACTION, |world, value| {
        let Some(moves) = world.get_resource::<Moves>().cloned() else { return "their clips are not there: they stand".to_owned() };
        let Some(name) = value.and_then(|v| if let KitValue::Index(i) = v { moves.names.get(i) } else { None }) else { return "pick one".to_owned() };
        for (mut does, animator) in world.query::<(&mut Does, Option<&mut Animator>)>().iter_mut(world) {
            does.0.clone_from(name);
            if let Some(mut animator) = animator {
                tell(&mut animator, &moves.names, name);
            }
        }
        format!("they {name}")
    });
}

fn start(vfs: Arc<Vfs>) -> Reading {
    Reading(AsyncComputeTaskPool::get_or_init(Default::default).spawn(async move { read(&vfs) }))
}

fn again(mut changes: MessageReader<DataChanged>, mut commands: Commands) {
    if let Some(changed) = changes.read().filter(|c| c.files.iter().any(|f| f.eq_ignore_ascii_case(PATH))).last() {
        commands.insert_resource(start(Arc::clone(&changed.vfs)));
    }
}

#[expect(clippy::cast_precision_loss, reason = "a handful of names")]
fn tell(animator: &mut Animator, names: &[String], name: &str) {
    if let Some(at) = names.iter().position(|n| n == name) {
        animator.set_float(DOES, at as f32);
    } else {
        warn!("a person cannot {name:?}: {PATH} has {names:?}");
    }
}

/// The clips are there: everyone who does something gets the skeleton. The person is swapped onto it when its figure fits.
fn arrive(mut commands: Commands, reading: Option<ResMut<Reading>>, people: Query<(Entity, &Does, Option<&SkeletonBinding>)>) {
    let Some(mut reading) = reading.filter(|_| !people.is_empty()) else { return };
    let Some(done) = block_on(poll_once(&mut reading.0)) else { return };
    commands.remove_resource::<Reading>();
    let moves = match done {
        Ok(moves) => moves,
        Err(e) => return warn!("the people stand, their clips cannot be read: {e}"),
    };
    for (who, does, old) in &people {
        for &bone in old.iter().flat_map(|b| &b.joints) {
            commands.entity(bone).try_despawn();
        }
        let mut animator = Animator::new(Arc::clone(&moves.asset));
        tell(&mut animator, &moves.names, &does.0);
        commands.entity(who).insert((animator, AnimLod::new(moves.asset.rest_height()), HumanMover(Arc::clone(&moves.map))));
        spawn_rig(&mut commands, who, &moves.asset.skeleton);
    }
    info!("level: the people can {}", moves.names.join(", "));
    commands.insert_resource(moves);
}
