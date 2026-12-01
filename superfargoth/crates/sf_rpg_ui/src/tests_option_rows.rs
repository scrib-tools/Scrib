//! DQ-42 unit tests (dialogue-checks.md "Tests"): row text per state (open, locked with have/need,
//! locked failed, a check with odds band + percent, a score check as have/need, the `critical`
//! mark, hidden rows), the interjection line, and the dialogue view listing, focusing and picking
//! options and showing interjections.

use sf_rpg::options::{OptionRow, OptionState};
use sf_rpg::rules::{CmpOp, FactKey, FactValue, LineRef, Req, RuleIdx, Test};
use sf_rpg::{
    ActorKey, ConversationCtx, DialogueDb, DialogueOutput, DialogueRules, DialogueSession, PlayerId, RecordId,
    TopicEntry, TopicKind,
};

use crate::dialogue::{DialogueFocus, DialogueRequest, DialogueView, EntryKind};
use crate::option_rows::{
    CheckShown, OddsBand, OddsEdges, OptionLabels, OptionRowView, interjection_line, option_row, stat_number,
};

fn id(s: &str) -> RecordId {
    RecordId::new(s)
}

fn row(value: i32, state: OptionState) -> OptionRow {
    OptionRow {
        value,
        rule: id("opt"),
        idx: RuleIdx(0),
        label: Some(LineRef { topic: id("opts"), response: id("opt") }),
        check: None,
        state,
    }
}

fn persuasion(have: i64) -> Req {
    Req { key: FactKey(40), test: Test::Cmp(CmpOp::Ge, 40.0), have: FactValue::Int(have), other: None }
}

fn name(_: &Req) -> String {
    "Persuasion".to_owned()
}

fn roll(odds: u32, critical: bool) -> CheckShown {
    CheckShown { stat: "Persuasion".into(), odds, score: false, have: 35.0, dc: 15, critical }
}

fn text(state: OptionState, check: Option<&CheckShown>) -> Option<(String, bool)> {
    option_row(&row(1, state), "Convince him", check, &name, &OptionLabels::default(), OddsEdges::default())
        .map(|r| (r.text(), r.enabled))
}

#[test]
fn row_text_per_state() {
    assert_eq!(text(OptionState::Open, None), Some(("Convince him".into(), true)));
    let locked = OptionState::Locked { reqs: vec![persuasion(35)].into(), failed: false };
    assert_eq!(text(locked, None), Some(("[Persuasion 35/40] Convince him".into(), false)));
    let failed = OptionState::Locked { reqs: vec![].into(), failed: true };
    assert_eq!(text(failed, Some(&roll(620, false))), Some(("[Failed] Convince him".into(), false)), "no odds once failed");
    assert_eq!(text(OptionState::Hidden, None), None);
    let fraction = Req { have: FactValue::Float(35.5), ..persuasion(0) };
    assert_eq!(
        text(OptionState::Locked { reqs: vec![fraction].into(), failed: false }, None).map(|t| t.0),
        Some("[Persuasion 35.5/40] Convince him".into())
    );
    let present = Req { test: Test::Present, have: FactValue::Missing, ..persuasion(0) };
    assert_eq!(
        text(OptionState::Locked { reqs: vec![present].into(), failed: false }, None).map(|t| t.0),
        Some("[Persuasion] Convince him".into()),
        "a non-numeric requirement shows its name"
    );
}

#[test]
fn a_roll_shows_its_band_and_percent() {
    assert_eq!(text(OptionState::Open, Some(&roll(620, false))).map(|t| t.0), Some("[Persuasion: Even 62%] Convince him".into()));
    assert_eq!(text(OptionState::Open, Some(&roll(650, false))).map(|t| t.0), Some("[Persuasion: Likely 65%] Convince him".into()));
    assert_eq!(text(OptionState::Open, Some(&roll(345, false))).map(|t| t.0), Some("[Persuasion: Unlikely 35%] Convince him".into()));
    let edges = OddsEdges::default();
    assert_eq!(
        [0, 1, 349, 350, 649, 650, 999, 1000].map(|p| edges.band(p)),
        [
            OddsBand::Impossible,
            OddsBand::Unlikely,
            OddsBand::Unlikely,
            OddsBand::Even,
            OddsBand::Even,
            OddsBand::Likely,
            OddsBand::Likely,
            OddsBand::Certain
        ]
    );
    let r = option_row(&row(3, OptionState::Open), "x", Some(&roll(1000, false)), &name, &OptionLabels::default(), edges)
        .expect("shown");
    assert_eq!((r.value, r.band, r.text()), (3, Some(OddsBand::Certain), "[Persuasion: Certain 100%] x".to_owned()));
}

#[test]
fn a_score_check_shows_have_and_need() {
    let score = CheckShown { score: true, have: 35.0, dc: 40, ..roll(0, false) };
    assert_eq!(text(OptionState::Open, Some(&score)).map(|t| t.0), Some("[Persuasion 35/40] Convince him".into()));
}

#[test]
fn a_critical_check_is_marked() {
    assert_eq!(
        text(OptionState::Open, Some(&roll(500, true))).map(|t| t.0),
        Some("[Persuasion: Even 50%] [One chance] Convince him".into())
    );
    assert_eq!(stat_number(40.0), "40");
}

#[test]
fn an_interjection_names_the_skill() {
    let template = OptionLabels::default().interjection;
    assert_eq!(interjection_line(&template, "Speechcraft", "He is lying."), "SPEECHCRAFT - He is lying.");
}

#[test]
fn localized_labels_come_from_fluent_and_keep_fallbacks() {
    let fr: sf_ui::LanguageIdentifier = "fr".parse().unwrap();
    let source = sf_ui::L10nSource {
        mod_id: "m".into(),
        locale: fr.clone(),
        path: "l10n/fr/m.ftl".into(),
        text: "dialogue-odds-likely = Probable\ndialogue-check-odds = { $band } ({ $percent } %) : { $stat }\n\
               dialogue-interjection = [{ $skill }] { $text }\n"
            .into(),
    };
    let (l10n, issues) = sf_ui::Localizer::build(&[fr], &[source], false);
    assert!(issues.is_empty(), "{issues:?}");
    let labels = OptionLabels::localized(&l10n);
    assert_eq!(labels.failed, OptionLabels::default().failed, "a missing message keeps its fallback");
    let r = option_row(&row(3, OptionState::Open), "x", Some(&roll(700, false)), &name, &labels, OddsEdges::default())
        .expect("shown");
    assert_eq!(r.tags, ["Probable (70 %) : Persuasion"]);
    assert_eq!(interjection_line(&labels.interjection, "Speechcraft", "Non."), "[SPEECHCRAFT] Non.");
}

struct Rules;

impl DialogueRules for Rules {
    fn accepts(&self, _: &ConversationCtx, _: &RecordId, _: &RecordId) -> bool {
        true
    }
    fn render(&self, _: &ConversationCtx, _: &RecordId, response: &RecordId) -> String {
        response.as_str().to_owned()
    }
}

fn view_row(value: i32, label: &str, enabled: bool) -> OptionRowView {
    OptionRowView { value, label: label.into(), tags: vec![], enabled, band: None }
}

#[test]
fn the_view_lists_focuses_and_picks_options() {
    let mut db = DialogueDb::new();
    db.insert_topic(id("greet"), TopicEntry { kind: TopicKind::Greeting, name: "greet".into(), responses: vec![id("hi")] });
    db.set_greetings(vec![id("greet")]);
    let ctx = ConversationCtx { player: PlayerId::HOST, speaker: ActorKey(7), speaker_base: id("npc"), choice: None };
    let (session, out) = DialogueSession::open(&db, &Rules, ctx);
    let mut view = DialogueView::new("Npc");
    view.apply_outputs(&db, &out);
    view.refresh(&db, session.state(), &[], &sf_rpg::Topics::default());

    view.set_options(vec![view_row(1, "Locked", false), view_row(3, "Leave", true)]);
    assert_eq!(view.options().len(), 2);
    assert_eq!(view.activate(DialogueFocus::Option(0)), None, "a locked row is not pickable");
    assert_eq!(view.activate(DialogueFocus::Option(1)), Some(DialogueRequest::PickOption(3)), "the host's value");
    assert!(matches!(&view.entries().last().expect("echo").kind, EntryKind::Chosen { label } if label == "Leave"));

    view.set_skill_names([(id("speechcraft"), "Speechcraft".to_owned())].into());
    view.apply_outputs(
        &db,
        &[DialogueOutput::Interjection { skill: id("speechcraft"), topic: id("t"), response: id("r"), text: "He lies.".into() }],
    );
    assert!(matches!(
        &view.entries().last().expect("entry").kind,
        EntryKind::Interjection { skill, text } if skill == "Speechcraft" && text == "He lies."
    ));
}
