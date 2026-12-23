//! Motions of a def: the pose over time, a pose found at a load, what a bad entry costs.

use glam::Vec3;
use sf_records::{RecordDb, RecordFormat, RecordId, apply_record_file};

use crate::data::{DataIssue, DefData, Vocabulary, compile, register_kinds};
use crate::motion::{Motion, MotionState, offset};

const DT: f32 = 1.0 / 60.0;

fn load(motions: &str) -> (Vec<Motion>, Vec<DataIssue>) {
    let mut db = RecordDb::new();
    register_kinds(&mut db).expect("kinds");
    let source = db.add_source("mod_0", &[]);
    let text = format!(r#"[define(kind: "sf.interact.def", id: "yard/thing", value: (motions: {{ {motions} }}))]"#);
    let done = apply_record_file(&mut db, source, &text, RecordFormat::Ron).expect("parses");
    assert!(done.errors.is_empty(), "{:?}", done.errors);
    let mut v = Vocabulary::default();
    v.tags.extend(["bent".to_owned(), "humming".to_owned()]);
    let id = RecordId::new("yard/thing");
    let (layer, issues) = compile(&id, db.get::<DefData>(&id).expect("a def"), &v);
    (layer.motions.into_iter().filter_map(|(_, m)| m).collect(), issues)
}

/// Where the point `p` of the object is.
fn at(m: &[Motion], s: &[MotionState], p: Vec3) -> Vec3 {
    let f = offset(m, s);
    f.translation + f.rotation * p
}

#[test]
fn a_turn_goes_out_stays_and_comes_back_and_moves_add_up() {
    let (m, issues) = load(
        r#""a": Some((while: (all: ["bent"]), turn: Some((axis: (2.0, 0.0, 0.0), degrees: 90.0)), about: (0.0, 1.0, 0.0), in_s: Some(0.5))),
           "b": Some((while: (all: ["humming"]), move: Some((0.0, -0.1, 0.0)), in_s: Some(0.0), out_s: Some(0.0)))"#,
    );
    assert!(issues.is_empty() && m.len() == 2, "{issues:?}");
    let top = Vec3::new(0.0, 2.0, 0.0);
    let mut s = [MotionState::default(); 2];
    assert_eq!(at(&m, &s, top), top);
    assert!(s[0].set(&m[0], true) && !s[0].set(&m[0], true));
    let mut last = 0.0;
    for _ in 0..29 {
        assert!(s[0].advance(&m[0], DT, 9.0));
        let z = at(&m, &s, top).z;
        assert!(z > last, "always further");
        last = z;
    }
    s[0].advance(&m[0], DT, 9.0);
    s[0].advance(&m[0], DT, 9.0);
    assert!(at(&m, &s, top).distance(Vec3::new(0.0, 1.0, 1.0)) < 1e-4, "about its point, by its angle");
    assert_eq!(s[0], MotionState::settled_at(true));
    s[1].set(&m[1], true);
    assert!(!s[1].advance(&m[1], DT, 9.0), "no time: at once");
    assert!(at(&m, &s, top).distance(Vec3::new(0.0, 1.0, 0.9)) < 1e-4, "the shift is in the turned frame");
    s[0].set(&m[0], false);
    for _ in 0..61 {
        s[0].advance(&m[0], DT, 1.0);
    }
    assert_eq!(s[0], MotionState::settled_at(false), "the host's time where the record has none");
}

#[test]
fn a_swing_dies_down_goes_on_without_a_jump_and_is_still_after_a_load() {
    let (m, _) = load(r#""s": Some((while: (all: ["humming"]), swing: Some((axis: (0.0, 0.0, 1.0), degrees: 20.0, hz: 1.0, fade_s: 1.0)), out_s: Some(0.3)))"#);
    let deg = |s: &MotionState| m[0].offset(s).rotation.to_scaled_axis().z.to_degrees();
    let mut s = MotionState::default();
    s.set(&m[0], true);
    let (mut early, mut late, mut frames) = (0.0_f32, 0.0_f32, 0);
    while s.advance(&m[0], DT, 1.0) {
        frames += 1;
        let peak = if frames < 60 { &mut early } else { &mut late };
        *peak = peak.max(deg(&s).abs());
    }
    assert!(early > 12.0 && late > 1.0 && late < early / 2.0, "{early} {late}");
    assert!(frames < 600 && deg(&s).abs() < 1e-6, "at rest while the state is still there");
    assert!(deg(&MotionState::settled_at(true)).abs() < 1e-6);

    s.set(&m[0], false);
    s.set(&m[0], true);
    for _ in 0..13 {
        s.advance(&m[0], DT, 1.0);
    }
    let before = deg(&s);
    s.set(&m[0], false);
    s.set(&m[0], true);
    assert!((deg(&s) - before).abs() < 0.1, "{before} {}", deg(&s));
}

#[test]
fn a_bad_motion_is_one_issue_and_the_rest_applies() {
    let (m, issues) = load(
        r#""ok": Some((while: (all: ["bent"]), move: Some((0.0, 1.0, 0.0)))),
           "typo": Some((while: (all: ["bnet"]), move: Some((0.0, 1.0, 0.0)))),
           "never": Some((move: Some((0.0, 1.0, 0.0)))),
           "nothing": Some((while: (all: ["bent"]))),
           "axis": Some((while: (all: ["bent"]), turn: Some((axis: (0.0, 0.0, 0.0), degrees: 9.0)))),
           "rate": Some((while: (all: ["bent"]), swing: Some((axis: (0.0, 0.0, 1.0), degrees: 9.0, hz: 0.0, fade_s: 1.0)))),
           "time": Some((while: (all: ["bent"]), move: Some((0.0, 1.0, 0.0)), in_s: Some(-1.0))),
           "gone": None"#,
    );
    assert_eq!(m.len(), 1);
    let mut fields: Vec<_> = issues.iter().map(|i| i.field.as_str()).collect();
    fields.sort_unstable();
    let want = ["motions.axis.turn", "motions.never.while", "motions.nothing.move", "motions.rate.swing", "motions.time.in_s", "motions.typo.while"];
    assert_eq!(fields, want);
}
