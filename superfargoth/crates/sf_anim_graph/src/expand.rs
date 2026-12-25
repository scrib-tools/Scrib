//! The short notation of a graph file, written out (animation.md "Graph asset", "Short notation").
//!
//! [`expand`] turns the words that only the file has into the ones the compiler knows, so the compiled graph and the
//! runtime are the same whichever way a graph is written:
//!
//! - **Groups** (`StateMachine.groups`): a transition's `from` and `to` name a state or a group of states (Unreal's
//!   state alias). It stands for one transition per pair.
//! - **`enter`** of a state: conditions every transition into it adds to its own (`enter: false` leaves them out).
//! - **The closer rule wins.** Two transitions between the same states on the same conditions: the one whose `from`
//!   names fewer states is kept, wherever it is written (Esoterica's global transitions give way to an explicit one).
//!   Equally close and blending differently is an error. Conditions are the same in any order. Between different
//!   conditions the order of the file decides.
//! - **`Switch`**: one state per name of a [`ParamKind::Names`] parameter.
//! - **`Equals`** and **`optional_clips`**.

use std::collections::BTreeMap;

use crate::asset::{BlendMode, ClipFallback, ClipRef, ConditionSpec, GraphAsset, NodeSpec, ParamKind, StateSpec, TransitionSpec};

const ANY: &str = "*";

/// `asset` with its short notation written out (module docs). An asset without any comes back as it is.
///
/// # Errors
/// An unknown or circular group, a group named as a state, a `Switch` on a parameter without names or a case it has
/// not, two equally close transitions that blend differently.
pub fn expand(asset: &GraphAsset) -> Result<GraphAsset, String> {
    let mut out = asset.clone();
    for (name, fallback) in std::mem::take(&mut out.optional_clips) {
        let fallback = fallback.map_or(ClipFallback::Drop, ClipFallback::Clip);
        out.clips.entry(name.clone()).or_insert(ClipRef { source: name, optional: true, fallback: Some(fallback) });
    }
    let mut names: BTreeMap<&str, &[String]> = BTreeMap::new();
    for (p, spec) in asset.params.iter().zip(&mut out.params) {
        if let ParamKind::Names(list) = &p.kind {
            names.insert(&p.name, list);
            spec.kind = ParamKind::Float(0.0);
        }
    }
    for (name, node) in &mut out.nodes {
        let at = |e: String| format!("node {name:?}: {e}");
        if let NodeSpec::Switch { on, blend, cases } = node {
            *node = switch(on, blend, cases, &names).map_err(at)?;
        }
        if let NodeSpec::StateMachine { states, groups, transitions, .. } = node {
            *transitions = rules(states, groups, transitions).map_err(at)?;
            groups.clear();
            for s in states {
                s.enter.clear();
            }
        }
    }
    Ok(out)
}

/// Place `name` has in the names of parameter `param`, the parameter's value for it.
#[allow(clippy::cast_precision_loss)]
fn value_of(param: &str, name: &str, names: &BTreeMap<&str, &[String]>) -> Result<f32, String> {
    let list = names.get(param).ok_or_else(|| format!("parameter {param:?} has no names (kind: Names([..]))"))?;
    list.iter().position(|n| n == name).map(|i| i as f32).ok_or_else(|| format!("parameter {param:?} has no name {name:?}"))
}

fn switch(on: &str, blend: &BlendMode, cases: &BTreeMap<String, String>, names: &BTreeMap<&str, &[String]>) -> Result<NodeSpec, String> {
    let mut cases = cases.iter().map(|(name, node)| Ok((value_of(on, name, names)?, name, node))).collect::<Result<Vec<_>, String>>()?;
    cases.sort_by(|a, b| a.0.total_cmp(&b.0));
    let states = cases.iter().map(|(_, name, node)| StateSpec { name: (*name).clone(), node: (*node).clone(), root_motion: None, enter: Vec::new() });
    let transitions = cases.iter().map(|(value, name, _)| TransitionSpec {
        from: ANY.into(),
        to: (*name).clone(),
        when: vec![ConditionSpec::Equals(on.to_owned(), *value)],
        blend: blend.clone(),
        interruptible: true,
        enter: true,
        restart: false,
        at: None,
    });
    Ok(NodeSpec::StateMachine { initial: None, states: states.collect(), groups: BTreeMap::new(), transitions: transitions.collect() })
}

/// The states `name` stands for: itself, or a group's, each once and in the order written.
fn members<'a>(name: &'a str, states: &[StateSpec], groups: &'a BTreeMap<String, Vec<String>>, path: &mut Vec<&'a str>, out: &mut Vec<&'a str>) -> Result<(), String> {
    let Some(group) = groups.get(name) else {
        if !states.iter().any(|s| s.name == name) {
            return Err(format!("unknown state {name:?}, and no group has that name"));
        }
        if !out.contains(&name) {
            out.push(name);
        }
        return Ok(());
    };
    if path.contains(&name) {
        return Err(format!("group {name:?} contains itself"));
    }
    path.push(name);
    for m in group {
        members(m, states, groups, path, out)?;
    }
    path.pop();
    Ok(())
}

fn written_out(when: &[ConditionSpec]) -> Vec<ConditionSpec> {
    when.iter()
        .flat_map(|c| match c {
            ConditionSpec::Equals(p, v) => vec![ConditionSpec::Greater(p.clone(), v - 0.5), ConditionSpec::Less(p.clone(), v + 0.5)],
            other => vec![other.clone()],
        })
        .collect()
}

fn rules(states: &[StateSpec], groups: &BTreeMap<String, Vec<String>>, transitions: &[TransitionSpec]) -> Result<Vec<TransitionSpec>, String> {
    if let Some(name) = groups.keys().find(|g| g.as_str() == ANY || states.iter().any(|s| &s.name == *g)) {
        return Err(format!("group {name:?} has the name of a state"));
    }
    let resolve = |name: &str| -> Result<Vec<String>, String> {
        let mut out = Vec::new();
        members(name, states, groups, &mut Vec::new(), &mut out)?;
        Ok(out.into_iter().map(str::to_owned).collect())
    };
    for g in groups.keys() {
        resolve(g)?;
    }
    // Each with the number of states its `from` named.
    let mut out: Vec<(usize, TransitionSpec)> = Vec::new();
    for t in transitions {
        let (from, reach) = if t.from == ANY { (vec![ANY.to_owned()], usize::MAX) } else { resolve(&t.from).map(|f| (f.clone(), f.len()))? };
        // A state named outright may go to itself; a group's rule, or one from any state, does so only when it says `restart`.
        let itself = t.restart || (!groups.contains_key(&t.from) && !groups.contains_key(&t.to));
        for to in resolve(&t.to)? {
            let enter = states.iter().find(|s| s.name == to).filter(|_| t.enter).map_or(&[][..], |s| &s.enter);
            let when = written_out(&[&t.when[..], enter].concat());
            // The any-state rule never takes a state to itself, so that pair is a rule of its own.
            let again = (t.from == ANY && t.restart).then_some(&to);
            for f in from.iter().filter(|f| itself || **f != to).chain(again) {
                let new = TransitionSpec { from: f.clone(), to: to.clone(), when: when.clone(), enter: true, restart: false, ..t.clone() };
                add(&mut out, reach, new)?;
            }
        }
    }
    Ok(out.into_iter().map(|(_, t)| t).collect())
}

/// Whether two transitions ask for the same, in whatever order.
fn same_conditions(a: &[ConditionSpec], b: &[ConditionSpec]) -> bool {
    a.iter().all(|c| b.contains(c)) && b.iter().all(|c| a.contains(c))
}

/// Adds `new`, or lets the closer of it and the one it repeats stand.
fn add(out: &mut Vec<(usize, TransitionSpec)>, reach: usize, new: TransitionSpec) -> Result<(), String> {
    let repeats = |t: &TransitionSpec, from: &str| t.from == from && t.to == new.to && same_conditions(&t.when, &new.when);
    if let Some((r, old)) = out.iter_mut().find(|(_, t)| repeats(t, &new.from)) {
        if reach == *r && (old.blend != new.blend || old.interruptible != new.interruptible || old.at != new.at) {
            return Err(format!("two transitions {:?} -> {:?} on the same conditions blend differently", new.from, new.to));
        }
        if reach < *r {
            (*r, *old) = (reach, new);
        }
        return Ok(());
    }
    // Ahead of the any-state rule it is an exception to.
    let at = out.iter().position(|(_, t)| repeats(t, ANY)).unwrap_or(out.len());
    out.insert(at, (reach, new));
    Ok(())
}
