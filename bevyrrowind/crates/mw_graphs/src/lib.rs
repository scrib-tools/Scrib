//! Morrowind animation graphs for `sf_anim_graph` (Bevy-free).
//!
//! - The graphs ([`Template`]: humanoid, first person, creature) are files of the base folder
//!   (`bevyrrowind/base/animation/graphs/`, VFS paths as `mw_actors::ActorConfig` names them), written by hand; a mod
//!   replaces one like any graph asset. [`names`]: the parameters, slots and states the code uses of them.
//! - [`AnimSet`]: one skeleton with its KF/NIF animation groups, the
//!   `CompileSource` that resolves the templates' clip references
//!   (`Group`, `Group@section`, `Group@head`, `Group@tail`) and cooks them.
//! - [`validate`]: compile a template for a skeleton and report how every
//!   clip resolved; [`coverage`]: which groups each creature model has.
//! - [`sim::Sim`]: headless simulation (parameter scripts → states, clips,
//!   events), for tests and tools.
//! - [`script`]: `PlayGroup` / `LoopGroup` → montage slot requests.
//! - [`sources`]: the animation-sources manifest (third-party libraries the
//!   user brings, per clip slot); the bake adds its slots to the graphs.
//!
//! Spec: `docs/specs/actors-adapter.md` "Graph assets as built".

pub mod first_person;
pub mod names;
pub mod poses;
pub mod script;
pub mod sim;
pub mod sources;
mod source;

use std::fmt::Write as _;

pub use names::{Stance, Template, asset};
use sf_anim_graph::CompiledGraph;
pub use source::{ATTACK_SUBPARTS, AnimSet, ClipPart, HUMANOID_SETS, HumanoidSet, attack_part, creature_animations, offset_part};

/// The game's base content folder as a VFS layer (graphs, key-pose moves, the clip slot manifest): the lowest layer, a
/// mod file at the same path replaces any. For tests and tools; the game mounts it through `mw_mods`.
pub fn builtin_source() -> sf_vfs::DirSource {
    let dir = mw_base::GAME.dir().unwrap_or_else(|e| panic!("{e}"));
    sf_vfs::DirSource::scan("base:game", dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
}

/// The shipped RON of a template.
pub fn builtin(t: Template) -> String {
    mw_base::GAME.text(t.path())
}

/// The template a creature plays, from its CREA flags: biped creatures
/// (dremora, golden saints, skeletons, liches) share the humanoid
/// skeleton layout and animation (`xbase_anim.kf` layered under their own,
/// [`creature_animations`]), so they take the humanoid graph with its
/// weapon stances; every other creature takes the creature graph.
pub fn creature_template(flags: u32) -> Template {
    if flags & mw_anim::rig::crea_flags::BIPED != 0 { Template::Humanoid } else { Template::Creature }
}

/// Each hand's palm axes `[left, right]`, in the hand joint's frame (fingers, palm normal),
/// from a humanoid skeleton's rest pose (`sf_character::RigMap::palm_axes` over
/// [`mw_anim::rig::humanoid`]'s map: `Bip01 L Hand` with `Finger0..4`). The wall brace turns
/// a palm flat on the face with them. `None` per hand on a skeleton that doesn't map.
pub fn palm_axes(skeleton: &sf_anim::Skeleton) -> [Option<(glam::Vec3, glam::Vec3)>; 2] {
    use sf_character::Side;
    let Ok(rig) = mw_anim::rig::humanoid(skeleton) else { return [None, None] };
    [Side::Left, Side::Right].map(|side| rig.map.palm_axes(skeleton, side))
}

/// How a template compiled for one skeleton.
#[derive(Clone, Debug)]
pub struct Validation {
    pub graph: CompiledGraph,
    /// Clips that took a fallback: `(name, missing references, resolved to)`.
    pub fell_back: Vec<(String, Vec<String>, Option<String>)>,
    /// Optional clips that dropped (with what only they fed).
    pub dropped: Vec<String>,
    /// States of the `locomotion` machine that survived.
    pub states: Vec<String>,
}

/// Compiles the shipped template for `set` and reports clip resolutions.
pub fn validate(set: &mut AnimSet, t: Template) -> Result<Validation, String> {
    let asset = asset(t);
    let graph = set.compile(&format!("{}:{}", set.name, t.path()), &asset)?;
    let mut fell_back = Vec::new();
    let mut dropped = Vec::new();
    for r in graph.resolutions.iter().filter(|r| r.fell_back()) {
        match r.slot {
            Some(s) => fell_back.push((r.name.clone(), r.missing.clone(), Some(graph.clips[usize::from(s)].reference.clone()))),
            None => dropped.push(r.name.clone()),
        }
    }
    let states = graph.node(names::LOCOMOTION).map(|n| graph.state_names(n).into_iter().map(str::to_owned).collect()).unwrap_or_default();
    Ok(Validation { graph, fell_back, dropped, states })
}

/// One creature model's row in the coverage report.
#[derive(Clone, Debug)]
pub struct Coverage {
    pub model: String,
    /// CREA ids using it.
    pub creatures: Vec<String>,
    pub mover: mw_anim::rig::CreatureMover,
    pub template: Template,
    pub groups: usize,
    /// `Err`: the template didn't compile (or the model didn't load).
    pub result: Result<Validation, String>,
}

/// A table: per model, mover, template, group count, states kept, clips dropped.
pub fn coverage(rows: &[Coverage]) -> String {
    let mut out = String::new();
    let ok = rows.iter().filter(|r| r.result.is_ok()).count();
    let _ = writeln!(out, "{} creature models, {ok} compile with their template", rows.len());
    for r in rows {
        let _ = write!(out, "{:40} {:7} {:?} {:3} groups  ", r.model, format!("{:?}", r.mover), r.template, r.groups);
        match &r.result {
            Ok(v) => {
                let _ = writeln!(out, "{} states, dropped: {}", v.states.len(), v.dropped.join(" "));
            }
            Err(e) => {
                let _ = writeln!(out, "ERROR {e}");
            }
        }
    }
    out
}

#[cfg(test)]
mod step_tests;
#[cfg(test)]
mod tests;
