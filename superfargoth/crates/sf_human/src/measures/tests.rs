use sf_records::{RecordDb, RecordFormat, apply_record_file};

use super::{Book, Ruler, Sliders, apply_default_records, fit, register_kinds};
use crate::sample::made_up;
use crate::{Deltas, HumanModel, HumanShape, Shape, ShapeKind, evaluate};

/// The made-up human with six numbers, none of which is a slider by itself: each changes several things.
pub(crate) fn model() -> HumanModel {
    let mut m = made_up();
    // Arms are what is left and right of the trunk.
    let arm = |p: [f32; 3]| {
        if p[1] > 0.95 && p[0].abs() > 0.17 {
            p[0].signum()
        } else {
            0.0
        }
    };
    let jaw = |p: [f32; 3]| p[1] > 1.55 && p[1] < 1.65;
    add(&mut m, "z_1", move |p| {
        [p[0] * 0.02, p[1] * 0.04, p[2] * 0.02]
    });
    add(&mut m, "z_2", move |p| {
        [p[0] * 0.10, p[1] * -0.01, p[2] * 0.12]
    });
    add(&mut m, "z_3", move |p| [arm(p) * 0.03, 0.0, p[2] * 0.03]);
    add(&mut m, "z_4", move |p| {
        [
            0.0,
            if p[1] > 0.55 { 0.02 } else { p[1] * 0.036 },
            p[2] * -0.05,
        ]
    });
    add(&mut m, "f_1", move |p| {
        if jaw(p) {
            [p[0] * 0.10, 0.0, p[2] * 0.05]
        } else {
            [0.0; 3]
        }
    });
    add(&mut m, "f_2", move |p| {
        if jaw(p) {
            [p[0] * 0.05, 0.0, p[2] * -0.10]
        } else {
            [0.0; 3]
        }
    });
    m.check().unwrap();
    m
}

fn add(m: &mut HumanModel, name: &str, offset: impl Fn([f32; 3]) -> [f32; 3]) {
    let vertices: Vec<_> = m.positions.iter().map(|&p| offset(p)).collect();
    let joints: Vec<_> = m.joints.iter().map(|j| offset(j.position)).collect();
    m.add_shape(Shape {
        name: name.to_owned(),
        kind: ShapeKind::Identity,
        vertices: Deltas::whole(&vertices, 0.0),
        joints: Deltas::whole(&joints, 0.0),
    })
    .unwrap();
}

const RECORDS: &str = r#"[
  define(kind: "sf.human.population", id: "people", value: (numbers: ["z_*", "f_*"], bodies: 200, farthest: 4)),
  define(kind: "sf.human.point", id: "jaw.right", value: On(group: "head", at: [(4, 0.5), (7, 0.5)])),
  define(kind: "sf.human.point", id: "jaw.left", value: On(group: "head", at: [(5, 0.5), (6, 0.5)])),
  define(kind: "sf.human.point", id: "jaw.back", value: On(group: "head", at: [(4, 0.5), (5, 0.5)])),
  define(kind: "sf.human.point", id: "jaw.front", value: On(group: "head", at: [(6, 0.5), (7, 0.5)])),
  define(kind: "sf.human.measure", id: "height", value: (unit: Metre, average: (1.5, 1.9), of: [Extent(Up)])),
  define(kind: "sf.human.measure", id: "weight", value: (unit: Kilogram, average: (30, 150), of: [Volume(surface: "skin", density: 980)])),
  define(kind: "sf.human.measure", id: "shoulders", value: (unit: Metre, average: (0.2, 0.5), of: [Path(through: ["left_arm", "right_arm"])])),
  define(kind: "sf.human.measure", id: "waist", value: (unit: Metre, average: (0.5, 1.2), of: [
    Girth(from: "hips", to: "neck", between: (0.1, 0.5), pick: Narrowest, joints: ["hips", "spine_1", "spine_3"])])),
  define(kind: "sf.human.measure", id: "jaw.width", value: (unit: Metre, average: (0.1, 0.3), of: [Path(through: ["jaw.right", "jaw.left"])])),
  define(kind: "sf.human.measure", id: "jaw.depth", value: (unit: Metre, average: (0.1, 0.3), of: [Path(through: ["jaw.back", "jaw.front"], along: Forward)])),
  define(kind: "sf.human.slider", id: "tall", value: (page: "body", changes: { "height": 1 }, holds: ["weight", "shoulders"], uses: ["z_*"], range: (-3, 3))),
  define(kind: "sf.human.slider", id: "heavy", value: (page: "body", changes: { "weight": 1 }, holds: ["height", "shoulders"], uses: ["z_*"], range: (-3, 3))),
  define(kind: "sf.human.slider", id: "broad", value: (page: "body", changes: { "shoulders": 1 }, holds: ["height", "weight"], uses: ["z_*"], range: (-3, 3))),
  define(kind: "sf.human.slider", id: "jaw", value: (page: "face", changes: { "jaw.width": 1 }, holds: ["jaw.*"], uses: ["f_*"], range: (-3, 3))),
  define(kind: "sf.human.preset", id: "giant", value: (weights: { "tall": 2.5, "heavy": 1.5 })),
]"#;

pub(crate) fn book(more: &str) -> Book {
    let mut db = RecordDb::new();
    register_kinds(&mut db).unwrap();
    let source = db.add_source("test", &[]);
    for text in [RECORDS, more] {
        let done = apply_record_file(&mut db, source, text, RecordFormat::Ron).unwrap();
        assert!(done.errors.is_empty(), "{:?}", done.errors);
    }
    Book::from_records(&db)
}

fn person(weights: &[(&str, f32)]) -> HumanShape {
    HumanShape(weights.iter().map(|(n, w)| ((*n).to_owned(), *w)).collect())
}

fn read(m: &HumanModel, b: &Book, who: &HumanShape, measure: &str) -> f32 {
    let ruler = Ruler::new(m, b);
    let body = evaluate(m, who);
    ruler.read(&body.positions, &body.joints)[ruler.names().position(|n| n == measure).unwrap()]
}

#[test]
fn the_tape_reads_what_the_body_was_made_with() {
    let (m, b) = (made_up(), book("[]"));
    let at = |measure| read(&m, &b, &person(&[]), measure);
    let near = |a: f32, b: f32| assert!((a - b).abs() < 1e-3, "{a} for {b}");
    near(at("height"), 1.74);
    near(at("shoulders"), 0.36);
    near(at("jaw.width"), 0.18);
    near(at("jaw.depth"), 0.20);
    // The narrowest ring of the trunk is 0.28 by 0.18.
    assert!((at("waist") - 0.92).abs() < 0.03, "{}", at("waist"));
    // Heavier by the volume of what grew, never negative: the triangles look outward.
    assert!(
        at("weight") > 30.0
            && read(&m, &b, &person(&[("body_000", 1.0)]), "weight") > at("weight") * 1.2
    );
}

#[test]
fn a_slider_changes_its_measure_by_a_spread_and_holds_the_others() {
    let (mut m, b) = (model(), book("[]"));
    let sliders = fit(&m, &b);
    assert_eq!(sliders.left_out, Vec::<String>::new());
    sliders.add_to(&mut m).unwrap();
    let proofs = sliders.prove(&m, &b);
    assert_eq!(proofs.len(), 4);
    for p in proofs {
        for (measure, want, found) in &p.changes {
            assert!(
                (want - found).abs() < 0.1,
                "{}: {measure} {found} for {want}",
                p.slider
            );
        }
        let (measure, leak) = p.leak.unwrap();
        assert!(leak.abs() < 0.1, "{}: {measure} moved by {leak}", p.slider);
    }
}

#[test]
fn one_more_slider_needs_a_file() {
    let more = r#"[define(kind: "sf.human.slider", id: "belly", value: (page: "body", changes: { "waist": 1 }, holds: ["height", "shoulders"], uses: ["z_*"], range: (-1, 1)))]"#;
    let (mut m, b) = (model(), book(more));
    let old = fit(&m, &book("[]"));
    let new = fit(&m, &b);
    assert!(
        old.is_for(&m, &book("[]")) && !old.is_for(&m, &b),
        "an old result is known for one"
    );
    new.add_to(&mut m).unwrap();
    let (thin, round) = (
        read(&m, &b, &person(&[]), "waist"),
        read(&m, &b, &person(&[("belly", 1.0)]), "waist"),
    );
    assert!(round > thin + 0.01, "{round} after {thin}");
}

#[test]
fn what_the_model_cannot_do_is_left_out_and_named() {
    let more = r#"[
      define(kind: "sf.human.measure", id: "tail", value: (unit: Metre, average: (0, 9), of: [Path(through: ["hips", "tail_tip"])])),
      define(kind: "sf.human.measure", id: "wrong", value: (unit: Metre, average: (5, 9), of: [Path(through: ["hips", "neck"])])),
      define(kind: "sf.human.slider", id: "tail", value: (page: "body", changes: { "tail": 1 }, uses: ["z_*"], range: (-1, 1))),
      define(kind: "sf.human.slider", id: "both", value: (page: "face", changes: { "jaw.width": 1 }, holds: ["jaw.depth"], uses: ["f_2"], range: (-1, 1))),
      define(kind: "sf.human.preset", id: "cat", value: (weights: { "tail": 1 })),
    ]"#;
    let s = fit(&model(), &book(more));
    assert_eq!(s.sliders.len(), 4);
    for start in [
        "measure tail: neither a point nor a joint",
        "measure wrong: 0.",
        "slider tail: nothing measures tail",
        "slider both: the model cannot",
        "person cat: goes without tail",
    ] {
        assert!(
            s.left_out.iter().any(|l| l.starts_with(start)),
            "{start:?} is not in {:#?}",
            s.left_out
        );
    }
    assert!(
        !fit(&made_up(), &book("[]")).left_out.is_empty(),
        "a model without those numbers has no sliders"
    );
}

#[test]
fn harmless_sliders_never_add_up_to_an_impossible_body() {
    let (m, b) = (model(), book("[]"));
    let sliders = fit(&m, &b);
    let mild = person(&[("tall", 0.5), ("jaw", 1.0), ("body_000", 0.2)]);
    assert_eq!(
        sliders.limit(&mild),
        mild,
        "inside the limits nothing changes"
    );
    let wild = person(&[
        ("tall", 99.0),
        ("heavy", -99.0),
        ("broad", 3.0),
        ("jaw", 1.0),
        ("body_000", 0.2),
        ("tall", f32::NAN),
        ("tall", 3.0),
    ]);
    let tame = sliders.limit(&wild);
    let of = |n: &str| tame.get(n).unwrap();
    assert!(of("tall") > 0.0 && of("tall") < 3.0 && of("heavy") < 0.0 && of("heavy") > -3.0);
    assert!(
        (of("tall") / of("broad") - 1.0).abs() < 1e-5,
        "one page shrinks alike"
    );
    assert_eq!(
        (of("jaw"), of("body_000")),
        (1.0, 0.2),
        "the other page and other shapes stay"
    );
    let again = sliders.limit(&tame);
    assert!(
        again
            .0
            .iter()
            .zip(&tame.0)
            .all(|(a, b)| (a.1 - b.1).abs() < 1e-4),
        "a limited person is within the limits"
    );
    assert_eq!(
        sliders
            .limit(&person(&[("tall", f32::INFINITY)]))
            .get("tall"),
        Some(0.0)
    );
    let giant = sliders.limit(&b.presets["giant"].person());
    assert!(giant.get("tall").unwrap() > 1.0);
}

#[test]
fn the_result_is_text_that_comes_back_and_the_same_every_time() {
    let (m, b) = (model(), book("[]"));
    let sliders = fit(&m, &b);
    assert_eq!(
        Sliders::from_text(&sliders.to_text().unwrap()).unwrap(),
        sliders
    );
    assert_eq!(fit(&m, &b), sliders);
}

#[test]
fn the_frameworks_own_records_read_and_stand_on_the_made_up_human() {
    let mut db = RecordDb::new();
    register_kinds(&mut db).unwrap();
    let source = db.add_source("framework", &[]);
    let done = apply_default_records(&mut db, source).unwrap();
    assert!(done.errors.is_empty(), "{:?}", done.errors);
    let mut b = Book::from_records(&db);
    for (name, s) in &b.sliders {
        assert!(
            s.changes.keys().all(|m| b.measures.contains_key(m)),
            "{name} changes what nothing measures"
        );
        assert!(
            s.holds
                .iter()
                .all(|p| b.measures.keys().any(|m| sf_records::glob(p, m))),
            "{name} holds what nothing measures"
        );
        assert!(s.range.0 < 0.0 && s.range.1 > 0.0);
    }
    for (name, p) in &b.presets {
        for (slider, w) in &p.weights {
            let s = b
                .sliders
                .get(slider)
                .unwrap_or_else(|| panic!("{name} sets {slider}, which is no slider"));
            assert!(*w >= s.range.0 && *w <= s.range.1, "{name}: {slider} {w}");
        }
    }
    assert!(b.presets.len() >= 10);
    // Every measure of the body finds its joints and skin here, but the calf (no triangle of the made-up leg is all shin); the face needs the real model's points.
    let m = model();
    let ruler = Ruler::new(&m, &b);
    let missing: Vec<_> = ruler
        .left_out()
        .iter()
        .filter(|l| l.starts_with("measure body.") && !l.contains("left_knee"))
        .collect();
    assert!(missing.is_empty(), "{missing:?}");
    b.population.numbers = vec!["z_*".to_owned()];
    b.sliders
        .values_mut()
        .for_each(|s| s.uses = vec!["z_*".to_owned()]);
    let found = fit(&m, &b);
    assert!(
        found.sliders.iter().any(|s| s.name == "height"),
        "{:#?}",
        found.left_out
    );
}
