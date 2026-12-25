//! Graph parameters that follow a live switch (animation.md "Graph asset", `ParamSpec::switch`).
//!
//! A graph file may name a yes-or-no tunable for a `Bool` parameter; then nobody sends it: [`follow_switches`] gives it the
//! tunable's value on every character, so a graph can hold a second set of clips behind one switch and blend to it live, by
//! its own transitions. One more: a parameter in a graph file. A switch no system registered leaves the parameter's default.
//!
//! Nothing runs at rest: the values are written when a tunable changes, and to an [`Animator`] as it is put on its entity
//! ([`follow_on_insert`]). [`Animator::rebind`] carries them over like any parameter; one that only the new graph has takes
//! its value with the next change of a tunable.

use bevy_ecs::prelude::*;
use sf_tunables_bevy::Tunables;
use sf_tunables_bevy::sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Value, def};

use crate::Animator;

/// `anim.gait.new_loops`: graphs that hold a second set of gait loops play it.
// spec: superfargoth/docs/specs/animation-style.md
pub const NEW_LOOPS: Def<bool> = def!(bool "anim.gait.new_loops" = false)
    .help("Everybody walks, jogs and sprints with the new set of loops, where the game has them (off: the ones it had)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// `anim.steps.clip_parts`: graphs that hold the first and the last step of a gait as states of their own play them.
// spec: superfargoth/docs/specs/foot-steps.md
pub const CLIP_PARTS: Def<bool> = def!(bool "anim.steps.clip_parts" = false)
    .help("A body that sets off or stops plays the first and the last step of its own walk, where the walk has them and the way fits (off: it goes straight into the loop and out of it)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// The switches the engine declares for graphs to follow, for the game catalog.
pub const SWITCH_TUNABLES: &[&dyn AnyDef] = &[&NEW_LOOPS, &CLIP_PARTS];

fn follow(animator: &mut Animator, tunables: &Tunables) {
    let Animator { asset, instance, .. } = animator;
    for def in &asset.graph.params {
        let Some(id) = def.switch.as_deref().and_then(|name| tunables.id(name)) else { continue };
        if let (Value::Bool(on), Some(param)) = (tunables.get(id), asset.graph.param(&def.name)) {
            instance.params.set_bool(param, *on);
        }
    }
}

/// A tunable changed: every character's switched parameters take their values.
pub(crate) fn follow_switches(tunables: Res<Tunables>, mut animators: Query<&mut Animator>) {
    for mut animator in &mut animators {
        if animator.asset.graph.params.iter().any(|p| p.switch.is_some()) {
            follow(&mut animator, &tunables);
        }
    }
}

/// A character gets its animation, or another one: its switched parameters start at their switches' values.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn follow_on_insert(insert: On<Insert<Animator>>, tunables: Option<Res<Tunables>>, mut animators: Query<&mut Animator>) {
    if let (Some(tunables), Ok(mut animator)) = (tunables, animators.get_mut(insert.entity)) {
        follow(&mut animator, &tunables);
    }
}
