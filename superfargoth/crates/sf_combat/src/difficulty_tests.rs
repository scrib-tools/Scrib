//! C28a exact tests (combat-difficulty.md "Tests"): shipped values, caps, skill, startup rate,
//! damage scale, assist windows, and a switch mid-fight that changes only numbers.

// Exact values: the shipped table's decimals as parsed, compared to the same literals.
#![allow(clippy::float_cmp)]

use sf_action::{CharacterId, Tick};

use super::*;
use crate::tokens::{ReleaseReason, TokenBook, TokenEventKind, TokenKind, TokenRelease, TokenRequest, step};

const PLAYER: CharacterId = CharacterId(1);
const A: CharacterId = CharacterId(10);
const B: CharacterId = CharacterId(11);
const C: CharacterId = CharacterId(12);

fn table() -> DifficultyTable {
    DifficultyTable::builtin()
}

#[test]
fn shipped_profiles_have_their_values() {
    let t = table();
    assert_eq!(t.default, "normal");
    let ids: Vec<&str> = t.rows.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(ids, ["story", "normal", "hard"]);
    let s = t.row("story");
    assert_eq!((s.tokens, s.skill_scale, s.startup_rate, s.damage_to_player, s.damage_by_player), ((-1, -1, 0), 0.5, 0.85, 0.5, 1.5));
    let n = t.row("normal");
    assert_eq!(*n, DifficultyRow { id: "normal".into(), ..DifficultyRow::default() }, "normal is the neutral row");
    let h = t.row("hard");
    assert_eq!((h.tokens, h.skill_scale, h.startup_rate, h.damage_to_player, h.damage_by_player), ((1, 1, 1), 1.25, 1.0, 1.5, 1.0));
    assert_eq!(t.row("nightmare").id, "normal", "unknown id falls back to the default");
}

#[test]
fn bad_tables_are_refused() {
    assert!(DifficultyTable::from_ron(r#"DifficultyTable(default: "x", rows: [(id: "normal")])"#).is_err(), "default not a row");
    assert!(DifficultyTable::from_ron(r#"DifficultyTable(default: "a", rows: [(id: "a", startup_rate: 0.0)])"#).is_err(), "frozen windups");
    assert!(DifficultyTable::from_ron(r#"DifficultyTable(default: "a", rows: [(id: "a", damage_to_player: -1.0)])"#).is_err());
    let ok = DifficultyTable::from_ron(r#"DifficultyTable(default: "a", rows: [(id: "a", damage_to_player: 2.0)])"#).expect("partial row");
    assert_eq!(ok.row("a").skill_scale, 1.0, "unset fields are neutral");
}

#[test]
fn token_caps_offset_the_normal_counts() {
    let base = TokenTuning::default();
    let caps = |id: &str| {
        let c = token_caps(table().row(id), &base).caps;
        (c.melee, c.ranged, c.charged)
    };
    assert_eq!(caps("story"), (1, 1, 1));
    assert_eq!(caps("normal"), (2, 2, 1));
    assert_eq!(caps("hard"), (3, 3, 2));
    let floored = DifficultyRow { tokens: (-100, 0, -1), ..DifficultyRow::default() };
    let c = token_caps(&floored, &base);
    assert_eq!((c.caps.melee, c.caps.ranged, c.caps.charged), (0, 2, 0));
    assert_eq!(TokenTuning { caps: base.caps, ..c }, base, "only the caps change");
}

#[test]
fn skill_scales_and_clamps() {
    let r = ReactTuning::default();
    assert_eq!(skill(Some(0.8), table().row("hard"), &r), 1.0, "0.8 × 1.25 clamps");
    assert_eq!(skill(Some(0.8), table().row("story"), &r), 0.4);
    assert_eq!(skill(None, table().row("normal"), &r), 0.5, "skill.default");
}

#[test]
fn startup_rate_by_row_and_target_assist() {
    let at = AssistTuning::default();
    let slow = Assists { slow_windups: true, ..Assists::default() };
    assert_eq!(startup_rate(table().row("normal"), None, &at), 1000);
    assert_eq!(startup_rate(table().row("story"), None, &at), 850);
    assert_eq!(startup_rate(table().row("story"), Some(Assists::default()), &at), 850);
    assert_eq!(startup_rate(table().row("story"), Some(slow), &at), 700);
    assert_eq!(startup_rate(table().row("hard"), Some(slow), &at), 700);
    assert_eq!(startup_rate(table().row("story"), Some(slow), &AssistTuning { windup_rate: 0.9, ..at }), 850, "the slower one wins");
}

#[test]
fn damage_scales_only_between_players_and_npcs() {
    let s = table().row("story").clone();
    assert_eq!(damage_scale(&s, false, true), 0.5, "player takes");
    assert_eq!(damage_scale(&s, true, false), 1.5, "player deals");
    assert_eq!(damage_scale(&s, true, true), 1.0, "PvP");
    assert_eq!(damage_scale(&s, false, false), 1.0, "NPC-NPC");
}

#[test]
fn assist_windows() {
    let at = AssistTuning::default();
    let all = Assists { slow_windups: true, wide_parry: true, wide_dodge: true, early_buffer: true };
    assert_eq!(parry_ticks(8, all, &at), 12);
    assert_eq!(parry_ticks(8, Assists::default(), &at), 8, "the item's window stays the base");
    assert_eq!(perfect_dodge_ticks(6, all, &at), 9);
    assert_eq!(perfect_dodge_ticks(6, Assists::default(), &at), 6);
    assert_eq!(buffer_early_ticks(all, &at), 9, "0.15 s");
    assert_eq!(buffer_early_ticks(Assists::default(), &at), 0);
}

fn ask(who: CharacterId) -> TokenRequest {
    TokenRequest { who, target: PLAYER, kind: TokenKind::Melee, placement: 0.0 }
}

fn release(who: CharacterId) -> TokenRelease {
    TokenRelease::Hold { who, target: PLAYER, kind: TokenKind::Melee, reason: ReleaseReason::Recovery }
}

fn what(events: &[crate::tokens::TokenEvent], who: CharacterId) -> Option<TokenEventKind> {
    events.iter().find(|e| e.who == who).map(|e| e.what)
}

#[test]
fn a_switch_mid_fight_changes_only_numbers() {
    let base = TokenTuning::default();
    let normal = token_caps(table().row("normal"), &base);
    let story = token_caps(table().row("story"), &base);
    let mut book = TokenBook::default();
    let ev = step(&mut book, &normal, &[ask(A), ask(B)], &[], Tick(0));
    assert_eq!((what(&ev, A), what(&ev, B)), (Some(TokenEventKind::Granted), Some(TokenEventKind::Granted)));
    // Switch to story (cap 1): nothing is revoked.
    let before = book.clone();
    let ev = step(&mut book, &story, &[], &[], Tick(1));
    assert!(ev.is_empty(), "{ev:?}");
    let key = (PLAYER, TokenKind::Melee);
    assert_eq!(book.pools[&key].cap, 1, "the pool's cap is the only number that moved");
    assert_eq!(book.pools[&key].holders, before.pools[&key].holders, "both holds kept");
    assert_eq!(book.cooldowns, before.cooldowns);
    assert!(book.holds(A, PLAYER, TokenKind::Melee) && book.holds(B, PLAYER, TokenKind::Melee));
    // New grants obey the new cap.
    let ev = step(&mut book, &story, &[ask(C)], &[], Tick(2));
    assert_eq!(what(&ev, C), Some(TokenEventKind::Denied));
    let ev = step(&mut book, &story, &[ask(C)], &[release(A)], Tick(3));
    assert_eq!(what(&ev, C), Some(TokenEventKind::Denied), "one held = the cap");
    let ev = step(&mut book, &story, &[ask(C)], &[release(B)], Tick(4));
    assert_eq!(what(&ev, C), Some(TokenEventKind::Granted));
    assert!(book.holds(C, PLAYER, TokenKind::Melee) && !book.holds(A, PLAYER, TokenKind::Melee));
}
