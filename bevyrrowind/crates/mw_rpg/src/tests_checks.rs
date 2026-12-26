//! DQ-42b pack data and formula: the shipped `checks.ron` parses and compiles beside the INFOs
//! and the quick replies, every line it names has text and every check outcome an answer; an
//! unknown `player.stat.<id>` fails the load; `MwSkillCheckRules` odds are 50 % at `dc` and move
//! `k` % per point.

use std::collections::HashMap;

use sf_records::RecordId;
use sf_rpg::DialogueDb;
use sf_rpg::checks::{self, CheckMode, CheckRules as _, CheckSpec, outcome_concept};
use sf_rpg::rules::Concept;
use tes3::esp::FilterFunction;

use crate::checks::{DialoguePack, MwSkillCheckRules, stat_id, unknown_stats};
use crate::replies::PackReplies;
use crate::{MwRules, PackRuleError, stat_function};

fn id(s: &str) -> RecordId {
    RecordId::new(s)
}

#[test]
fn builtin_checks_parse_and_compile_beside_the_replies() {
    let checks = DialoguePack::builtin_checks().expect("checks.ron parses");
    let mut pack = PackReplies::builtin().expect("replies.ron parses").to_pack();
    let replies = pack.rules.len();
    pack.extend(checks.clone());
    let rules = MwRules::compile_with(&DialogueDb::new(), &HashMap::new(), &pack, 60.0).expect("pack compiles");
    assert_eq!(rules.db.len(), replies + checks.rules.len());
    assert_eq!(rules.checks.len(), checks.checks.len());
    // Every line has text; every option set has options; every check has both outcomes.
    for r in &checks.rules {
        if let Some(line) = &r.line {
            assert!(checks.text(&line.response).is_some_and(|t| !t.is_empty()), "{}", r.id);
        }
        if let Some(set) = &r.options {
            let concept = Concept::Named(sf_rpg::options::set_concept(set));
            assert!(checks.rules.iter().any(|o| o.concept == concept), "{set}: options");
        }
        if let Some(then) = &r.then {
            assert!(checks.rules.iter().any(|o| o.concept == Concept::Named(then.concept.clone())), "{}: answer", r.id);
        }
    }
    for c in &checks.checks {
        assert!(stat_id(&c.stat).is_some_and(|s| stat_function(s).is_some()), "{}: a player stat", c.id);
        for passed in [true, false] {
            let concept = Concept::Named(outcome_concept(&c.id, passed));
            assert!(checks.rules.iter().any(|o| o.concept == concept), "{}: outcome {passed}", c.id);
        }
        assert!(rules.checks.get(&c.id).is_some(), "{}: compiled", c.id);
    }
    assert!(unknown_stats(&pack).is_empty());
}

#[test]
fn an_unknown_player_stat_fails_the_load() {
    let text = r#"(
        rules: [(id: "option.x.a", concept: Named("option.x"), requires: ["player.stat.speechkraft >= 40"])],
        checks: [(id: "x.roll", stat: "player.stat.charm", dc: 10, mode: Roll)],
    )"#;
    let pack = DialoguePack::parse(text).expect("parses");
    assert_eq!(
        unknown_stats(&pack),
        [(id("option.x.a"), "player.stat.speechkraft".to_owned()), (id("x.roll"), "player.stat.charm".to_owned())]
    );
    let err = MwRules::compile_with(&DialogueDb::new(), &HashMap::new(), &pack, 60.0).expect_err("refused");
    assert_eq!(err, PackRuleError::UnknownStat { id: id("option.x.a"), key: "player.stat.speechkraft".into() });
    assert!(err.to_string().contains("option.x.a"), "{err}");
    // A comparison with another stat is checked too.
    let cmp = r#"(rules: [(id: "o", concept: Named("option.y"), requires: ["player.stat.speechcraft > @player.stat.wits"])])"#;
    assert_eq!(unknown_stats(&DialoguePack::parse(cmp).unwrap()), [(id("o"), "player.stat.wits".to_owned())]);
    assert!(DialoguePack::parse("(rules: [], colour: 3)").is_err(), "unknown fields are refused");
}

#[test]
fn stat_ids_name_the_pc_filter_functions() {
    assert_eq!(stat_function("speechcraft"), Some(FilterFunction::PcSpeechcraft));
    assert_eq!(stat_function("personality"), Some(FilterFunction::PcPersonality));
    assert_eq!(stat_function("Mercantile"), Some(FilterFunction::PcMercantile));
    assert_eq!(stat_function("handtohand"), Some(FilterFunction::PcHandToHand));
    assert_eq!(stat_function("luck"), Some(FilterFunction::PcLuck));
    assert_eq!(stat_function("health"), None);
    // All 35, each its own function.
    let all: Vec<_> = mw_stats::ATTRIBUTES.iter().chain(&mw_stats::SKILLS).filter_map(|s| stat_function(s)).collect();
    assert_eq!(all.len(), 35);
    assert!(all.iter().enumerate().all(|(i, f)| !all[..i].contains(f)));
}

#[test]
fn percentile_checks_are_even_at_dc_and_move_k_percent_per_point() {
    let roll = CheckSpec { dc: 30, mode: CheckMode::Roll };
    let k1 = MwSkillCheckRules { percent_per_point: 1.0 };
    assert_eq!(checks::odds(&k1, roll, 30.0), 500);
    assert_eq!(checks::odds(&k1, roll, 31.0), 510);
    assert_eq!(checks::odds(&k1, roll, 29.0), 490);
    assert_eq!(checks::odds(&k1, roll, 45.0), 650);
    assert_eq!(checks::odds(&k1, roll, 90.0), 1000, "clamped at 100 %");
    assert_eq!(checks::odds(&k1, roll, 0.0), 200);
    assert_eq!(checks::odds(&k1, CheckSpec { dc: 80, mode: CheckMode::Roll }, 10.0), 0, "clamped at 0 %");
    let k2 = MwSkillCheckRules { percent_per_point: 2.0 };
    assert_eq!(checks::odds(&k2, roll, 35.0), 600);
    // Roll-under: at 50 % rolls 0-49 pass; the margin is target - roll.
    assert_eq!(k1.pass(roll, 30.0, 49), (true, 1));
    assert_eq!(k1.pass(roll, 30.0, 50), (false, 0));
    assert_eq!(k1.pass(roll, 30.0, 0), (true, 50));
    // Score checks are the framework's: stat >= dc, no die.
    let score = CheckSpec { dc: 30, mode: CheckMode::Score };
    assert_eq!(checks::odds(&k1, score, 30.0), 1000);
    assert_eq!(checks::odds(&k1, score, 29.0), 0);
}

/// The pack files come from the reader (the VFS) by path, the embedded copy where it has none;
/// they compile into one pack (BG-127).
#[test]
fn pack_texts_read_by_path_and_fall_back_per_file() {
    use crate::checks::{CALLOUTS_PATH, CHAT_PATH, CHECKS_PATH, PackTexts};
    let modded = "(checks: [])";
    let read = |path: &str| (path == CHECKS_PATH).then(|| modded.to_owned());
    let (texts, missing) = PackTexts::read(&read);
    assert_eq!(texts.checks, modded, "the reader's file wins");
    assert_eq!(texts.chat, PackTexts::builtin().chat);
    assert_eq!(missing, [crate::checks::REPLIES_PATH, CHAT_PATH, CALLOUTS_PATH]);
    let (_, pack) = texts.pack().expect("compiles");
    assert!(pack.checks.is_empty(), "the replaced file's checks are gone");
    let (_, shipped) = PackTexts::builtin().pack().expect("the shipped files compile");
    assert!(!shipped.checks.is_empty());
    // A file that is nowhere says nothing, and the others still load.
    assert_eq!(crate::checks::shipped_or_empty("dialogue/no_such.ron"), "()");
    let gone = PackTexts { replies: "()".into(), chat: "()".into(), ..PackTexts::builtin() };
    assert_eq!(gone.pack().expect("compiles").1.checks, shipped.checks);
}

#[test]
fn a_rule_without_an_id_is_refused_by_its_file() {
    use crate::checks::{CHECKS_PATH, PackTexts};
    let texts = PackTexts { checks: r#"(rules: [(concept: Topic("weather"))])"#.into(), ..PackTexts::builtin() };
    let error = texts.pack().expect_err("a rule needs its id");
    assert!(error.starts_with(CHECKS_PATH) && error.contains("weather"), "{error}");
}
