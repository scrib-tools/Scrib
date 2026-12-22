//! C6d exact tests (combat-npc.md "Tests"): a move under the floor warns with the exact fields and
//! still loads; an authored slow windup lifts it over the floor.

use super::*;
use crate::npc::TacticRow;

const SHEET: &str = include_str!("../tests/data/test_sword.ron");
const LIGHT1_SLOTS: &str = r#"slots: ["attack.test.light1", "attack.test.light1_rec"],"#;

fn sheet(text: &str) -> CompiledSheet {
    crate::load(text, &|_| Some(0.5)).expect("the test sheet loads")
}

fn row(mov: &str, token: Option<TokenKind>) -> TacticRow {
    TacticRow { mov: mov.into(), token, ..TacticRow::default() }
}

fn table(rows: Vec<TacticRow>) -> Tactics {
    Tactics { sheet: "test".into(), rows, ..Tactics::default() }
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-4
}

#[test]
fn a_fast_move_warns_with_its_fields_and_everything_still_loads() {
    let s = sheet(SHEET);
    let t = table(vec![row("light1", Some(TokenKind::Melee)), row("thrust", Some(TokenKind::Melee)), row("roll", None), row("nope", None)]);
    let w = telegraph("bandit", &t, &s, &TelegraphFloors::default());
    assert_eq!(w.len(), 3, "{w:?}");
    let SheetWarning::TelegraphBelowFloor { tactics, mov, startup_s, floor_s } = &w[0] else { panic!("{w:?}") };
    assert_eq!((tactics.as_str(), mov.as_str()), ("bandit", "light1"));
    assert!(close(*startup_s, 0.18) && close(*floor_s, 0.25), "{startup_s} / {floor_s}");
    let SheetWarning::TelegraphBelowFloor { mov, startup_s, floor_s, .. } = &w[1] else { panic!("{w:?}") };
    assert!(mov == "thrust" && close(*startup_s, 0.10) && close(*floor_s, 0.5), "a Heavy move takes the heavy floor");
    assert_eq!(w[2], SheetWarning::MoveMissing { tactics: "bandit".into(), mov: "nope".into() });
    // Warns, never refuses: the sheet and its moves are all there.
    assert!(s.moves.moves.contains_key(&s.rule_key("light1")) && s.moves.moves.contains_key(&s.rule_key("thrust")));
    assert!(w[0].to_string().contains("light1") && w[0].to_string().contains("0.180"), "{}", w[0]);
}

#[test]
fn a_slow_authored_windup_lifts_it_over_the_floor() {
    // The windup held at half speed until the hit's clip time: the hit lands at 0.36 s move time.
    let held = SHEET.replacen(LIGHT1_SLOTS, &format!("{LIGHT1_SLOTS} phases: [(0.0, 0.5), (0.18, 1.0)],"), 1);
    assert_ne!(held, SHEET, "the fixture changed");
    let s = sheet(&held);
    let t = table(vec![row("light1", Some(TokenKind::Melee))]);
    assert_eq!(telegraph("bandit", &t, &s, &TelegraphFloors::default()), Vec::new());
    let first = s.moves.moves[&s.rule_key("light1")].hits.iter().map(|h| h.start).min().expect("a hit");
    assert!(close(first.secs(), 0.36), "{}", first.secs());
}

#[test]
fn a_charged_row_takes_the_heavy_floor_and_the_floor_is_live() {
    let s = sheet(SHEET);
    // light2 hits at 0.20 s: over a 0.15 s light floor, under the heavy one when charged.
    let floors = TelegraphFloors { light_s: 0.15, heavy_s: 0.5 };
    assert_eq!(telegraph("t", &table(vec![row("light2", Some(TokenKind::Melee))]), &s, &floors), Vec::new());
    let w = telegraph("t", &table(vec![row("light2", Some(TokenKind::Charged))]), &s, &floors);
    assert!(matches!(&w[..], [SheetWarning::TelegraphBelowFloor { floor_s, .. }] if close(*floor_s, 0.5)), "{w:?}");
}

#[test]
fn a_chain_naming_a_move_the_sheet_lacks_warns() {
    let s = sheet(SHEET);
    let mut first = row("roll", None);
    first.chain = vec![("roll".into(), 1.0, false), ("nope".into(), 1.0, false)];
    let w = telegraph("bandit", &table(vec![first]), &s, &TelegraphFloors::default());
    assert_eq!(w, [SheetWarning::MoveMissing { tactics: "bandit".into(), mov: "nope".into() }]);
}
