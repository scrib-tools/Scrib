//! Creature tactics and the sheet of one rig (C6f; `superfargoth/docs/specs/combat-npc.md` "Creatures (C6f)").
//!
//! Game-agnostic: a rig's attack clips become one sheet move each; the longest lunge at or above [`LUNGE_M`] is the one
//! `Charged` + `WallStagger` row; a species file wins over the generated default. The host passes clip knowledge in as
//! closures (which clips a rig has, how an attack clip is cooked), so no clip or record name is named here.

// --- Tactics per rig (C6f) -----------------------------------------------------------------------

use crate::npc::{MoveGeometry, TacticRow, Tactics, Whiff};
use crate::tokens::TokenKind;
use sf_tunables::{Def, Lifetime, Net, Scope, Source, Unit, def};

/// A creature move whose baked root travel (`Start` to `Hit`) is at least this is a lunge: the one `Charged` row of
/// the generated sheet. 0.75 m marks 12 rigs of 75 (`combat-npc.md` "Creatures (C6f)").
pub const LUNGE_M: Def<f32> = def!(float "combat.creature.lunge_m" = 0.75)
    .range(0.25, 2.0)
    .unit(Unit::Meters)
    .help("Creature attacks: a move travelling at least this far is a charged lunge (one per sheet)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// One generated sheet move: its key, the root travel the bake measured (m), and its strike volume's sweep (m) and arc
/// (degrees) as the host measured them (`MoveGeometry::measure`; 0 until it has).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RigMove {
    pub key: String,
    pub travel_m: f32,
    pub sweep_m: f32,
    pub arc_deg: f32,
}

/// The default tactics of a rig sheet (`sheet` key, `moves` in `Attack1..N` order): a `Melee` row of weight 1 per move;
/// the single move with the longest travel, if it reaches `lunge_m`, a `Charged` row with `whiff: WallStagger`
/// (one, so a creature keeps a quick attack). Ties go to the first move.
#[must_use]
pub fn generate_tactics(sheet: &str, moves: &[RigMove], lunge_m: f32) -> Tactics {
    let lunge = moves
        .iter()
        .enumerate()
        .filter(|(_, m)| m.travel_m.is_finite() && m.travel_m >= lunge_m)
        .fold(None::<(usize, f32)>, |best, (i, m)| match best {
            Some((_, t)) if t >= m.travel_m => best,
            _ => Some((i, m.travel_m)),
        })
        .map(|(i, _)| i);
    let rows = moves
        .iter()
        .enumerate()
        .map(|(i, m)| {
            let charged = lunge == Some(i);
            TacticRow {
                mov: m.key.clone(),
                token: Some(if charged { TokenKind::Charged } else { TokenKind::Melee }),
                whiff: charged.then_some(Whiff::WallStagger),
                reach: Some(MoveGeometry { travel_m: m.travel_m.max(0.0), sweep_m: m.sweep_m, arc_deg: m.arc_deg }),
                ..TacticRow::default()
            }
        })
        .collect();
    Tactics { sheet: sheet.to_owned(), rows, ..Tactics::default() }
}

/// The tactics a rig fights with: the file's (`file` is its text, read through the VFS at [`tactics_path`]) when there
/// is one, else [`generate_tactics`].
///
/// # Errors
/// The file's RON error (a bad file is an error to show, never silently replaced by the default).
pub fn tactics_for(sheet: &str, moves: &[RigMove], lunge_m: f32, file: Option<&str>) -> Result<Tactics, ron::error::SpannedError> {
    file.map_or_else(|| Ok(generate_tactics(sheet, moves, lunge_m)), Tactics::from_ron)
}

#[cfg(test)]
mod tactics_tests {
    use super::*;

    fn moves(travel: &[f32]) -> Vec<RigMove> {
        travel.iter().enumerate().map(|(i, &t)| RigMove { key: format!("attack{}", i + 1), travel_m: t, ..RigMove::default() }).collect()
    }

    fn charged(t: &Tactics) -> Vec<&str> {
        t.rows.iter().filter(|r| r.token == Some(TokenKind::Charged)).map(|r| r.mov.as_str()).collect()
    }

    #[test]
    fn the_longest_travel_over_the_threshold_is_the_one_charged_lunge() {
        // A made-up beast: Attack1 0.97, Attack2 0.61, Attack3 0.81: two over 0.75, only the longest is charged.
        let t = generate_tactics("beast", &moves(&[0.97, 0.61, 0.81]), LUNGE_M.default_value());
        assert_eq!(charged(&t), ["attack1"]);
        assert_eq!(t.rows.len(), 3);
        assert!(t.rows.iter().all(|r| (r.weight - 1.0).abs() < f32::EPSILON));
        assert_eq!(t.rows[0].whiff, Some(Whiff::WallStagger));
        assert!(t.rows[1..].iter().all(|r| r.token == Some(TokenKind::Melee) && r.whiff.is_none()));
        assert!((t.rows[2].reach.unwrap().travel_m - 0.81).abs() < 1e-6);
    }

    #[test]
    fn nothing_under_the_threshold_is_charged_and_the_threshold_is_the_tunable() {
        let m = moves(&[0.1, 0.6]);
        assert!(charged(&generate_tactics("s", &m, 0.75)).is_empty());
        assert_eq!(charged(&generate_tactics("s", &m, 0.5)), ["attack2"], "an override of lunge_m changes the sheet");
        assert!(charged(&generate_tactics("s", &[], 0.75)).is_empty());
        assert!(charged(&generate_tactics("s", &moves(&[f32::NAN]), 0.0)).is_empty());
    }

    #[test]
    fn a_file_wins_over_the_generated_default() {
        let m = moves(&[1.4, 0.2]);
        let file = r#"(sheet: "beast", rows: [(move: "attack2", token: Melee, weight: 3.0)])"#;
        let t = tactics_for("beast", &m, 0.75, Some(file)).unwrap();
        assert_eq!(t.rows.len(), 1);
        assert!(charged(&t).is_empty());
        let t = tactics_for("beast", &m, 0.75, None).unwrap();
        assert_eq!(charged(&t), ["attack1"]);
        assert!(tactics_for("beast", &m, 0.75, Some("(((")).is_err());
    }

    #[test]
    fn a_whiff_row_round_trips_through_the_file_format() {
        let t = Tactics::from_ron(r#"(sheet: "b", rows: [(move: "attack1", token: Charged, whiff: WallStagger)])"#).unwrap();
        assert_eq!(t.rows[0].whiff, Some(Whiff::WallStagger));
    }
}

// --- The sheet of one rig (C6f) -------------------------------------------------------------------

use crate::rig::for_rig;
use crate::sheet::{At, SheetDef, WindowDef};

/// One attack clip as the host cooked it: the move's windows, its `Hit(0)` window (move clip s), whether the hit was
/// synthesised (the clip has no hit key), and the baked root travel to the hit (m).
#[derive(Clone, Debug)]
pub struct AttackClip {
    pub windows: Vec<WindowDef>,
    pub hit: (f32, f32),
    pub synthetic_hit: bool,
    pub travel_m: f32,
}

/// A creature rig's sheet, ready to compile and register.
#[derive(Clone, Debug)]
pub struct RigSheet {
    /// The cooked sheet (`id` the rig's), slots `<id>/<clip>`.
    pub def: SheetDef,
    /// `(slot, graph clip)` the host binds.
    pub bound: Vec<(String, String)>,
    /// The kept attack moves, in sheet order, with their travel (for [`tactics_for`]).
    pub moves: Vec<RigMove>,
    /// What the host logs once: dropped moves, clips with no `Hit` key.
    pub notes: Vec<String>,
}

/// The template cut to a rig (`id`; `has_clip` says which graph clips it plays) and every attack move cooked from its
/// clip's own keys (`attack` cooks one by graph clip name and the template's startup turn; `None`: no keys, the move is
/// dropped).
pub fn build_rig_sheet(template: &SheetDef, id: &str, has_clip: &dyn Fn(&str) -> bool, attack: &dyn Fn(&str, f32) -> Option<AttackClip>) -> RigSheet {
    let (mut def, bound) = for_rig(template, id, has_clip);
    let clip_of = |slot: &str| bound.iter().find(|(s, _)| s == slot).map(|(_, c)| c.clone());
    let (mut moves, mut notes) = (Vec::new(), Vec::new());
    let turn = template.defaults.turn;
    let mut dropped = Vec::new();
    for (key, m) in &mut def.moves {
        if m.category != sf_action::Category::Attack {
            continue;
        }
        let Some(clip) = m.slots.first().and_then(|s| clip_of(s)) else { continue };
        let Some(a) = attack(&clip, turn) else {
            notes.push(format!("{id}: clip {clip} has no Start/Stop keys; move {key} dropped"));
            dropped.push(key.clone());
            continue;
        };
        if a.synthetic_hit {
            notes.push(format!("{id}: clip {clip} has no Hit key; the hit is synthesised"));
        }
        m.windows = a.windows;
        m.phases.clear();
        for h in &mut m.hits {
            h.window = (a.hit.0, At::Secs(a.hit.1));
        }
        m.hits.truncate(1);
        moves.push(RigMove { key: key.clone(), travel_m: a.travel_m, ..RigMove::default() });
    }
    for k in &dropped {
        def.moves.remove(k);
    }
    for m in def.moves.values_mut() {
        m.next.retain(|_, t| !dropped.contains(t));
    }
    RigSheet { def, bound, moves, notes }
}

#[cfg(test)]
mod rig_tests {
    use super::*;

    const TEMPLATE: &str = r#"(
    id: "creature",
    rig: "creature",
    defaults: (turn: 360.0, hit_stop: (ease: 0.10), blend_in: 0.10),
    weapon: (socket: "strike", segment: ((0.0, 0.0, 0.0), (0.0, 0.0, 0.0)), radius: 0.35),
    moves: {
        "swipe1": (
            category: Attack, classes: [Light], from: [Any], rank: 10,
            slots: ["Swipe1"], root_scale: 1.0,
            hits: [(window: (0.3, End), mv: 1.0, stamina: 0.0, kind: "claw", tier: Small, stop: 0.05)],
        ),
        "swipe2": (
            category: Attack, classes: [Heavy], from: [Any], rank: 10,
            slots: ["Swipe2"], root_scale: 1.0,
            hits: [(window: (0.3, End), mv: 1.0, stamina: 0.0, kind: "claw", tier: Medium, stop: 0.07)],
        ),
        "swipe3": (
            category: Attack, classes: [Offhand], from: [Any], rank: 10,
            slots: ["Swipe3"], root_scale: 1.0,
            hits: [(window: (0.3, End), mv: 1.0, stamina: 0.0, kind: "claw", tier: Medium, stop: 0.07)],
        ),
    },
    reactions: {
        (Small, Front): (slot: "Flinch"),
        (Small, Left): (slot: "Flinch"),
        (Small, Right): (slot: "Flinch"),
        (Small, Back): (slot: "Flinch"),
        (Medium, Front): (slot: "Flinch"),
        (Large, Front): (slot: "Flinch"),
        (Knockdown, Front): (slot: "Fall", get_up: (slot: "Rise", roll_out: 0.5, free: 1.0)),
    },
    costs: (jump: 0.0, sprint_per_s: 0.0),
)
"#;

    fn template() -> SheetDef {
        SheetDef::from_ron(TEMPLATE).expect("the test template parses")
    }

    fn clips(travel: f32) -> impl Fn(&str, f32) -> Option<AttackClip> {
        move |c: &str, turn: f32| {
            let hit = match c {
                "Swipe1" => 0.5,
                _ => 0.4,
            };
            let windows = vec![WindowDef::Turn(turn, 0.0, At::Secs(hit - 0.1))];
            (c != "Swipe3").then_some(AttackClip { windows, hit: (hit - 0.1, hit + 0.2), synthetic_hit: c == "Swipe2", travel_m: travel })
        }
    }

    #[test]
    fn a_rig_sheet_is_cooked_from_its_clips_keys() {
        let has = |c: &str| ["Swipe1", "Swipe2", "Swipe3", "Flinch"].contains(&c);
        let rs = build_rig_sheet(&template(), "beast", &has, &clips(0.97));
        // Swipe3 has no keys: dropped; swipe1 and 2 kept with the slots of this rig.
        assert_eq!(rs.def.moves.keys().collect::<Vec<_>>(), ["swipe1", "swipe2"]);
        assert_eq!(rs.def.moves["swipe1"].slots, ["beast/Swipe1"]);
        assert_eq!(rs.moves.iter().map(|m| m.key.as_str()).collect::<Vec<_>>(), ["swipe1", "swipe2"]);
        // The cooked hit window and windows land on the move, the startup turn is the template's.
        let h = &rs.def.moves["swipe1"].hits[0];
        assert!((h.window.0 - 0.4).abs() < 1e-5 && matches!(h.window.1, At::Secs(t) if (t - 0.7).abs() < 1e-5), "{:?}", h.window);
        assert!(matches!(rs.def.moves["swipe1"].windows[0], WindowDef::Turn(t, _, _) if (t - 360.0).abs() < 1e-5));
        // No fall clip: the reaction is dropped; Flinch stays.
        assert_eq!(rs.def.reactions.len(), 6);
        assert!(rs.notes.iter().any(|n| n.contains("Swipe3")));
        assert!(rs.notes.iter().any(|n| n.contains("Swipe2") && n.contains("no Hit key")));
        // The travel feeds the tactics: a lunge becomes the one Charged row.
        let t = generate_tactics("beast", &rs.moves, LUNGE_M.default_value());
        assert_eq!(t.rows.iter().filter(|r| r.token == Some(TokenKind::Charged)).count(), 1);
        // The sheet compiles with its own slot names.
        let ok = crate::compile(&rs.def, &|s| rs.bound.iter().any(|(b, _)| b == s).then_some(1.0));
        assert!(ok.is_ok(), "{ok:?}");
    }
}
