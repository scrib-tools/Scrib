//! DQ-39c pack data: the shipped `replies.ron` parses, compiles beside the INFOs, every option
//! and outcome line has its text, every outcome concept has a rule, and a bad rule fails the load.

use std::collections::HashMap;

use sf_records::RecordId;
use sf_rpg::DialogueDb;
use sf_rpg::replies::TALK_OPEN;
use sf_rpg::rules::{Concept, DialogueEffect, RuleDef};

use crate::replies::PackReplies;
use crate::{MwDialogue, MwRules};

fn id(s: &str) -> RecordId {
    RecordId::new(s)
}

#[test]
fn builtin_pack_parses_and_compiles_beside_the_infos() {
    let pack = PackReplies::builtin().expect("replies.ron parses");
    let rules = MwRules::compile_with(&DialogueDb::new(), &HashMap::new(), &pack.to_pack(), 60.0).expect("pack rules compile");
    assert_eq!(rules.db.len(), pack.rules.len());
    // The guard and common sets each offer three slots, each with a label.
    for set in ["guard", "common"] {
        let options: Vec<&RuleDef> =
            pack.rules.iter().filter(|r| r.concept == Concept::Named(id(&format!("reply.{set}")))).collect();
        assert_eq!(options.len(), 3, "{set}");
        for r in options {
            let line = r.line.as_ref().expect("an option has a label");
            assert!(pack.text(&line.response).is_some_and(|t| !t.is_empty()), "{}", r.id);
            assert!(r.slot.is_some(), "{}", r.id);
        }
    }
    // Every outcome concept a reply names is a rule with text (or opens the window).
    for r in &pack.rules {
        let Some(then) = &r.then else { continue };
        if then.concept.as_str() == TALK_OPEN {
            continue;
        }
        let outcome = pack.rules.iter().find(|o| o.concept == Concept::Named(then.concept.clone())).expect("outcome rule");
        let line = outcome.line.as_ref().expect("outcome line");
        assert!(pack.text(&line.response).is_some(), "{}", outcome.id);
    }
    // A reply's effect is its rule's (DQ-42b), found by id on the compiled pack.
    let effects = |r: &str| rules.pack_rule(&id(r)).map(|i| rules.db.rule(i).effects.clone());
    assert_eq!(effects("reply.guard.retort"), Some(vec![DialogueEffect::Disposition(-5)]));
    assert_eq!(effects("reply.guard.pass"), Some(Vec::new()));
}

#[test]
fn a_bad_pack_rule_fails_the_load_with_its_id() {
    let text = r#"(rules: [(id: "reply.bad", concept: Named("reply.x"), criteria: ["speaker.class sometimes guard"])])"#;
    let pack = PackReplies::parse(text).expect("parses");
    let err = MwDialogue::from_topics_with(Vec::new(), &pack.to_pack(), 60.0).expect_err("refused");
    assert!(err.to_string().contains("reply.bad"), "{err}");
    assert!(PackReplies::parse("(rules: [], colour: 3)").is_err(), "unknown fields are refused");
}
