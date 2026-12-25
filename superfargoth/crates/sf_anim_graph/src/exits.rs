//! The ways out of a held state, read from the graph (knockdown.md "Ways up"): a host that clears a flag (`down`) picks
//! which clip the graph leaves by with a number (`choice`), and needs the clips to pick among. One more way is a state in
//! the graph's file, never code.

use crate::compiled::{CompiledGraph, Condition, NodeKind, Transition, Value};

/// One way out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WayOut {
    /// What the choice parameter must be; `0` for the plain way, which asks for none.
    pub value: f32,
    /// Its clip slot.
    pub clip: u16,
}

impl CompiledGraph {
    /// The clips that play once when the bool `flag` clears, by the value of `choice` they ask for: the plain way (no
    /// other condition) first, then in file order. The first clip of a value wins. Empty without such a flag.
    #[must_use]
    pub fn ways_out(&self, flag: &str, choice: &str) -> Vec<WayOut> {
        let id = |name: &str| self.params.iter().position(|p| p.name == name).and_then(|i| u16::try_from(i).ok());
        let Some(flag) = id(flag) else { return Vec::new() };
        let choice = id(choice);
        // Choices are whole numbers, told apart as `Equals` does: within half.
        let mut out: Vec<WayOut> = Vec::new();
        for node in &self.nodes {
            let NodeKind::StateMachine(m) = &node.kind else { continue };
            for t in &m.transitions {
                let Some(value) = asks(t, flag, choice) else { continue };
                let NodeKind::Player(p) = &self.nodes[m.states[usize::from(t.to)].node as usize].kind else { continue };
                if let ([clip], false) = (p.lanes.as_slice(), p.looping)
                    && out.iter().all(|w| (w.value - value).abs() >= 0.5)
                {
                    out.push(WayOut { value, clip: *clip });
                }
            }
        }
        out.sort_by_key(|w| w.value.abs() >= 0.5);
        out
    }
}

/// The choice a transition asks for once `flag` is clear; `None`: it isn't such a way, or it asks for more.
fn asks(t: &Transition, flag: u16, choice: Option<u16>) -> Option<f32> {
    let (mut cleared, mut above, mut below) = (false, None, None);
    for c in &t.when {
        match c {
            Condition::IsFalse(Value::Param(p, _)) if *p == flag => cleared = true,
            Condition::Greater(Value::Param(p, _), v) if Some(*p) == choice => above = Some(*v),
            Condition::Less(Value::Param(p, _), v) if Some(*p) == choice => below = Some(*v),
            _ => return None,
        }
    }
    match (cleared, above, below) {
        (true, None, None) => Some(0.0),
        (true, Some(a), Some(b)) => Some(f32::midpoint(a, b)),
        _ => None,
    }
}

#[cfg(all(test, feature = "bake"))]
mod tests {
    use sf_anim::fixtures::{biped, gait};
    use sf_anim::{ClipRules, CookSettings, cook_clip};
    use sf_bake::ProductKey;

    use crate::asset::GraphAsset;
    use crate::{CompileSource, compile_str};

    struct Any(sf_anim::Clip);

    impl CompileSource for Any {
        fn clip(&mut self, reference: &str) -> Result<(ProductKey, sf_anim::Clip), String> {
            Ok((ProductKey::new("anim.cook", reference), self.0.clone()))
        }
        fn subgraph(&mut self, _: &str) -> Result<GraphAsset, String> {
            Err("none".into())
        }
    }

    #[test]
    fn a_graphs_file_says_which_ways_lead_out() {
        let skeleton = biped();
        let src = gait(&skeleton, "walk", 1.0, 1.4, 0.5, 0.6, &[("thigh_l", "foot_l", 0.0), ("thigh_r", "foot_r", 0.5)]);
        let clip = cook_clip(&skeleton, &src, &ClipRules::default(), &CookSettings::default()).unwrap();
        let ron = r#"(
            params: [(name: "flat", kind: Bool(false)), (name: "rise", kind: Float(0.0)), (name: "wet", kind: Bool(false))],
            nodes: {
                "stand": Clip(clip: "stand", looping: true), "lie": Clip(clip: "lie", looping: true),
                "a": Clip(clip: "a", looping: false), "b": Clip(clip: "b", looping: false), "c": Clip(clip: "c", looping: false),
                "all": StateMachine(
                    states: [(name: "stand", node: "stand"), (name: "lie", node: "lie"), (name: "a", node: "a"), (name: "b", node: "b"), (name: "c", node: "c")],
                    initial: "stand",
                    transitions: [
                        (from: "stand", to: "lie", when: [IsTrue("flat")], blend: Inertialize(0.1)),
                        (from: "lie", to: "a", when: [IsFalse("flat"), Equals("rise", 3)], blend: Inertialize(0.1)),
                        (from: "lie", to: "c", when: [IsFalse("flat"), IsTrue("wet")], blend: Inertialize(0.1)),
                        (from: "lie", to: "b", when: [IsFalse("flat")], blend: Inertialize(0.1)),
                        (from: "lie", to: "stand", when: [IsFalse("flat")], blend: Inertialize(0.1)),
                    ],
                ),
            },
            layers: [(node: "all")],
        )"#;
        let graph = compile_str("rise", ron, &skeleton, &mut Any(clip)).unwrap();
        let ways: Vec<_> = graph.ways_out("flat", "rise").iter().map(|w| (w.value, graph.clips[usize::from(w.clip)].reference.as_str())).collect();
        assert_eq!(ways, [(0.0, "b"), (3.0, "a")], "the plain way first; neither one that asks for more nor a loop");
        assert!(graph.ways_out("nothing", "rise").is_empty());
    }
}
