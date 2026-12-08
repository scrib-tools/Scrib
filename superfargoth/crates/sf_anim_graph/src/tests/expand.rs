//! The short notation of a graph file (`expand`).

use crate::asset::{BlendMode, ConditionSpec as C, GraphAsset, NodeSpec, ParamKind, TransitionSpec, parse_graph};
use crate::expand::expand;

fn machine(text: &str) -> Result<Vec<TransitionSpec>, String> {
    let a = expand(&parse_graph(&format!("(nodes: {{ \"m\": StateMachine({text}) }})"))?)?;
    let NodeSpec::StateMachine { transitions, groups, states, .. } = &a.nodes["m"] else { panic!("a machine") };
    assert!(groups.is_empty() && states.iter().all(|s| s.enter.is_empty()), "nothing short is left");
    Ok(transitions.clone())
}

/// `from -> to seconds` per transition.
fn lines(ts: &[TransitionSpec]) -> Vec<String> {
    let secs = |b: &BlendMode| if let BlendMode::Inertialize(s) = b { *s } else { panic!("{b:?}") };
    ts.iter().map(|t| format!("{} -> {} {}", t.from, t.to, secs(&t.blend))).collect()
}

const STATES: &str = r#"states: [(name: "rest", node: "n", enter: [IsFalse("go")]), (name: "hop", node: "n", enter: [IsTrue("go")]), (name: "spin", node: "n")]"#;

#[test]
fn a_rule_between_groups_is_one_transition_per_pair_with_the_targets_conditions() {
    let ts = machine(&format!(
        r#"{STATES}, groups: {{ "calm": ["rest", "hop"], "all": ["calm", "spin"] }},
           transitions: [(from: "all", to: "calm", when: [Finished], blend: Inertialize(0.2))]"#
    ))
    .unwrap();
    assert_eq!(lines(&ts), ["hop -> rest 0.2", "spin -> rest 0.2", "rest -> hop 0.2", "spin -> hop 0.2"]);
    assert_eq!(ts[0].when, [C::Finished, C::IsFalse("go".into())]);
    assert_eq!(ts[2].when, [C::Finished, C::IsTrue("go".into())]);
}

#[test]
fn enter_can_be_left_out_and_restart_takes_a_state_to_itself() {
    let ts = machine(&format!(
        r#"{STATES}, groups: {{ "calm": ["rest", "hop"] }},
           transitions: [(from: "calm", to: "calm", when: [Trigger("t")], blend: Inertialize(0.1), enter: false, restart: true)]"#
    ))
    .unwrap();
    assert_eq!(lines(&ts), ["rest -> rest 0.1", "hop -> rest 0.1", "rest -> hop 0.1", "hop -> hop 0.1"]);
    assert!(ts.iter().all(|t| t.when == [C::Trigger("t".into())]));
}

/// The exception wins before and after the general rule, over a group and over any state.
#[test]
fn the_closer_rule_wins_wherever_it_is_written() {
    let close = r#"(from: "spin", to: "rest", blend: Inertialize(0.5))"#;
    for general in [r#"(from: "all", to: "rest", blend: Inertialize(0.1))"#, r#"(from: "*", to: "rest", blend: Inertialize(0.1))"#] {
        for order in [format!("{close}, {general}"), format!("{general}, {close}")] {
            let ts = machine(&format!(r#"{STATES}, groups: {{ "all": ["hop", "spin"] }}, transitions: [{order}]"#)).unwrap();
            let from_spin = ts.iter().find(|t| t.from == "spin" || t.from == "*").unwrap();
            assert_eq!(lines(std::slice::from_ref(from_spin)), ["spin -> rest 0.5"], "{order}");
            assert_eq!(ts.len(), 2, "{order}");
        }
    }
    let twice = machine(&format!(r#"{STATES}, transitions: [{close}, (from: "spin", to: "rest", blend: Inertialize(0.1))]"#));
    assert!(twice.unwrap_err().contains("blend differently"));
}

#[test]
fn mistakes_in_groups_are_errors() {
    for (groups, rule, why) in [
        (r#""g": ["rest", "nowhere"]"#, r#"(from: "g", to: "hop")"#, "nowhere"),
        (r#""g": ["h"], "h": ["g"]"#, r#"(from: "rest", to: "hop")"#, "contains itself"),
        (r#""hop": ["rest"]"#, r#"(from: "rest", to: "spin")"#, "name of a state"),
        ("", r#"(from: "rset", to: "hop")"#, "rset"),
    ] {
        let e = machine(&format!("{STATES}, groups: {{ {groups} }}, transitions: [{rule}]")).unwrap_err();
        assert!(e.contains(why), "{e}");
    }
}

/// A word the format doesn't have is an error, not a rule that silently does nothing.
#[test]
fn an_unknown_field_is_an_error() {
    for text in ["(node: {})", r#"(nodes: { "m": Clip(clip: "a", lopping: true) })"#, "(procedural: [SpeedMatch(mni: 0.5)])"] {
        assert!(parse_graph(text).is_err(), "{text}");
    }
    assert!(machine(r#"states: [(name: "a", node: "n", entre: [])]"#).is_err());
    assert!(machine(&format!(r#"{STATES}, transitions: [(from: "hop", to: "rest", bled: Cut)]"#)).is_err());
}

#[test]
fn a_switch_is_a_machine_over_the_parameters_names() {
    let text = |cases: &str| format!(r#"(params: [(name: "hat", kind: Names(["none", "tall", "wide"]))], nodes: {{ "s": Switch(on: "hat", blend: Inertialize(0.3), cases: {{ {cases} }}) }})"#);
    let a = expand(&parse_graph(&text(r#""wide": "c", "none": "a""#)).unwrap()).unwrap();
    assert_eq!(a.params[0].kind, ParamKind::Float(0.0));
    let NodeSpec::StateMachine { states, transitions, .. } = &a.nodes["s"] else { panic!("a machine") };
    assert_eq!(states.iter().map(|s| (s.name.as_str(), s.node.as_str())).collect::<Vec<_>>(), [("none", "a"), ("wide", "c")], "in the names' order");
    assert_eq!(lines(transitions), ["* -> none 0.3", "* -> wide 0.3"]);
    assert_eq!(transitions[1].when, [C::Greater("hat".into(), 1.5), C::Less("hat".into(), 2.5)]);
    assert!(expand(&parse_graph(&text(r#""round": "a""#)).unwrap()).unwrap_err().contains("round"));
}

#[test]
fn optional_clips_are_clips_named_by_their_reference_and_clips_win() {
    let a = parse_graph(r#"(clips: { "b": "file#b" }, optional_clips: { "a": "b", "b": None, "c": None })"#).unwrap();
    let long = parse_graph(r#"(clips: { "a": (source: "a", optional: true, fallback: Clip("b")), "b": "file#b", "c": (source: "c", optional: true, fallback: Drop) })"#).unwrap();
    assert_eq!(expand(&a).unwrap(), long);
    assert_eq!(expand(&long).unwrap(), long, "written out already");
    assert_eq!(expand(&GraphAsset::default()).unwrap(), GraphAsset::default());
}
