//! OU0: object-use record kinds, bounds expressions, validation (interaction-object-use.md).

use glam::Vec3;
use sf_records::{RecordDb, RecordFormat, RecordId, apply_record_file};

use crate::data::{ClipSettle, PoseFamilies, PoseSettle, Problem, Vocabulary, register_kinds};
use crate::object_use::{
    Anchor, Bounds, BoundsExpr, GripHand, Hands, KeepSubject, ObjectUseTable, OnInterrupt, PropMotion, Then, Toward,
    UseData, parse_axis,
};

const RON: &str = r#"[
    define(kind: "sf.anim.hand_pose", id: "wrap_cyl", value: (skeletons: { "humanoid": (joints: { "finger1": (0.0, 0.0, 60.0) }) })),
    define(kind: "sf.anim.hand_pose", id: "hook_handle", value: (skeletons: { "humanoid": (clip: "pose.hook") })),
    define(kind: "sf.anim.hand_frame", id: "humanoid", value: (left_bone: "hand_l", right_bone: "hand_r",
        right: (t: (0.0, 0.08, 0.0)), points: { "mouth": (bone: "head", t: (0.0, 0.0, 0.1)) })),
    define(kind: "sf.interact.prop_class", id: "cup", value: (keypoints: { "opening": "top", "base": "bottom", "body": "centre" })),
    define(kind: "sf.interact.prop_class", id: "chair", value: (keypoints: { "back_top": "top-0.02", "seat": [0.0, 0.45, 0.0] })),
    define(kind: "sf.interact.use", id: "cup.drink", value: (
        hands: either,
        grips: { "main": (at: "body", palm: (t: (0.0, 0.0, -0.04), r: (0.0, 90.0, 0.0)), pose: "wrap_cyl", curl: 1.0) },
        keep: [(keypoint: "opening", toward: "bone:mouth", during: "tilt")],
        clips: "use.drink.cup",
    )),
    define(kind: "sf.interact.use", id: "cup.carry", value: (
        grips: { "main": (at: "body", palm: (t: (0.0, 0.0, -0.04)), pose: "wrap_cyl", curl: 0.9, pivot: "body", twist: 180.0) },
        keep: [(axis: "up", toward: "world_up", within: 15.0)],
        clips: "use.carry.cup",
        then: "cup.drink",
    )),
    define(kind: "sf.interact.use", id: "chair.pull_out", value: (
        hands: both,
        grips: {
            "left": (at: "back_top", palm: (t: (-0.18, 0.0, 0.0), r: (0.0, 0.0, -90.0)), pose: "hook_handle", curl: 0.8),
            "right": (at: "back_top", palm: (t: (0.18, 0.0, 0.0), r: (0.0, 0.0, 90.0)), pose: "hook_handle", curl: 0.8),
        },
        prop_motion: slide(axis: "-z", distance: 0.4),
        then: "slot:sit",
        on_interrupt: keep,
        clips: "use.pull_out.chair",
    )),
]"#;

const TOML: &str = r#"
[[define]]
kind = "sf.anim.hand_pose"
id = "wrap_cyl"
value = { skeletons = { humanoid = { joints = { finger1 = [0, 0, 60] } } } }

[[define]]
kind = "sf.anim.hand_pose"
id = "hook_handle"
value = { skeletons = { humanoid = { clip = "pose.hook" } } }

[[define]]
kind = "sf.anim.hand_frame"
id = "humanoid"
value = { left_bone = "hand_l", right_bone = "hand_r", right = { t = [0, 0.08, 0] }, points = { mouth = { bone = "head", t = [0, 0, 0.1] } } }

[[define]]
kind = "sf.interact.prop_class"
id = "cup"
value = { keypoints = { opening = "top", base = "bottom", body = "centre" } }

[[define]]
kind = "sf.interact.prop_class"
id = "chair"
value = { keypoints = { back_top = "top-0.02", seat = [0.0, 0.45, 0.0] } }

[[define]]
kind = "sf.interact.use"
id = "cup.drink"
[define.value]
hands = "either"
grips.main = { at = "body", palm = { t = [0.0, 0.0, -0.04], r = [0, 90, 0] }, pose = "wrap_cyl", curl = 1.0 }
keep = [{ keypoint = "opening", toward = "bone:mouth", during = "tilt" }]
clips = "use.drink.cup"

[[define]]
kind = "sf.interact.use"
id = "cup.carry"
[define.value]
grips.main = { at = "body", palm = { t = [0.0, 0.0, -0.04] }, pose = "wrap_cyl", curl = 0.9, pivot = "body", twist = 180 }
keep = [{ axis = "up", toward = "world_up", within = 15 }]
clips = "use.carry.cup"
then = "cup.drink"

[[define]]
kind = "sf.interact.use"
id = "chair.pull_out"
[define.value]
hands = "both"
grips.left = { at = "back_top", palm = { t = [-0.18, 0.0, 0.0], r = [0, 0, -90] }, pose = "hook_handle", curl = 0.8 }
grips.right = { at = "back_top", palm = { t = [0.18, 0.0, 0.0], r = [0, 0, 90] }, pose = "hook_handle", curl = 0.8 }
prop_motion = { slide = { axis = "-z", distance = 0.4 } }
then = "slot:sit"
on_interrupt = "keep"
clips = "use.pull_out.chair"
"#;

fn db_with(files: &[(&str, &str, RecordFormat)]) -> RecordDb {
    let mut db = RecordDb::new();
    register_kinds(&mut db).expect("kinds");
    let mut deps = Vec::new();
    for (name, text, format) in files {
        let src = db.add_source(*name, &deps);
        let outcome = apply_record_file(&mut db, src, text, *format).expect("parses");
        assert!(outcome.errors.is_empty(), "{name}: {:?}", outcome.errors);
        deps = vec![src];
    }
    db
}

fn table(db: &RecordDb) -> ObjectUseTable {
    let (table, issues) = ObjectUseTable::from_db(db, &Vocabulary::default());
    assert!(issues.is_empty(), "{issues:?}");
    table
}

#[test]
fn ron_and_toml_files_build_the_same_table() {
    let a = table(&db_with(&[("base", RON, RecordFormat::Ron)]));
    let b = table(&db_with(&[("base", TOML, RecordFormat::Toml)]));
    assert_eq!(a, b);
    assert_eq!((a.classes.len(), a.uses.len(), a.poses.len(), a.frames.len()), (2, 3, 2, 1));

    let drink = a.get(&RecordId::new("cup.drink")).expect("drink");
    assert_eq!((drink.class.as_str(), drink.name(), drink.hands), ("cup", "drink", Hands::Either));
    let main = drink.grip(GripHand::Main).expect("main grip");
    assert_eq!(main.pose.as_deref(), Some("wrap_cyl"));
    assert!((main.palm.rotation.angle_between(glam::Quat::from_rotation_y(90f32.to_radians()))).abs() < 1e-3);
    assert_eq!(drink.keep[0].subject, KeepSubject::Keypoint("opening".into()));
    assert_eq!(drink.keep[0].toward, Toward::Body("mouth".into()));
    assert_eq!(drink.keep[0].during.as_deref(), Some("tilt"));

    let carry = a.get(&RecordId::new("cup.carry")).expect("carry");
    assert_eq!(carry.keep[0].subject, KeepSubject::Axis(Vec3::Y));
    assert!((carry.keep[0].within - 15f32.to_radians()).abs() < 1e-6);
    assert_eq!(carry.then, Some(Then::Use(RecordId::new("cup.drink"))));
    assert!((carry.grip(GripHand::Main).unwrap().twist - std::f32::consts::PI).abs() < 1e-5);

    let pull = a.get(&RecordId::new("chair.pull_out")).expect("pull out");
    assert!(pull.grip(GripHand::Left).is_some() && pull.grip(GripHand::Right).is_some());
    assert_eq!(pull.prop_motion, PropMotion::Slide { axis: Vec3::NEG_Z, distance: 0.4 });
    assert_eq!(pull.then, Some(Then::Slot("sit".into())));
    assert_eq!(pull.on_interrupt, OnInterrupt::Keep);
    assert_eq!(a.uses_of(&RecordId::new("cup")).count(), 2);
    assert!(a.pose("hook_handle", "humanoid").unwrap().clip.is_some());
    assert_eq!(a.frames["humanoid"].points["mouth"].0, "head");
}

#[test]
fn use_data_round_trips_through_ron() {
    let db = db_with(&[("base", RON, RecordFormat::Ron)]);
    let data = db.get::<UseData>(&RecordId::new("chair.pull_out")).expect("defined").clone();
    let text = ron::to_string(&data).expect("serialises");
    let back: UseData = ron::from_str(&text).expect("parses back");
    assert_eq!(back, data);
}

#[test]
fn a_mod_layer_patches_one_grip_field_and_keeps_the_rest() {
    let patch = r#"[
        patch(kind: "sf.interact.use", id: "cup.drink", set: { "grips.main.palm.t": (0.0, 0.01, -0.05), "grips.main.curl": 0.5 }),
    ]"#;
    let base = table(&db_with(&[("base", RON, RecordFormat::Ron)]));
    let patched = table(&db_with(&[("base", RON, RecordFormat::Ron), ("my_mod", patch, RecordFormat::Ron)]));
    let id = RecordId::new("cup.drink");
    let (a, b) = (base.get(&id).unwrap().grip(GripHand::Main).unwrap(), patched.get(&id).unwrap().grip(GripHand::Main).unwrap());
    assert_eq!(b.palm.translation, Vec3::new(0.0, 0.01, -0.05));
    assert!((b.curl - 0.5).abs() < f32::EPSILON);
    assert_eq!((&b.at, &b.pose, b.palm.rotation), (&a.at, &a.pose, a.palm.rotation));
    // Every other record is untouched.
    assert_eq!(base.get(&RecordId::new("cup.carry")), patched.get(&RecordId::new("cup.carry")));
}

#[test]
fn a_mod_patches_which_joins_settle() {
    let files = |more| {
        let base = r#"[define(kind: "sf.interact.clip_family", id: "seat", value: (settle: (exit: true))),
            define(kind: "sf.interact.mannerism", id: "shiver", value: (clip: "life.shiver", channels: [pose]))]"#;
        db_with(&[("base", RON, RecordFormat::Ron), ("families", base, RecordFormat::Ron), ("my_mod", more, RecordFormat::Ron)])
    };
    let cup = |db: &RecordDb| table(db).get(&RecordId::new("cup.drink")).unwrap().settle;
    let shiver = |db: &RecordDb| crate::mannerism::MannerismTable::from_db(db).0.rows()[0].settle;
    let db = files("[]");
    let poses = PoseFamilies::from_db(&db);
    assert_eq!((cup(&db), shiver(&db)), (ClipSettle::default(), ClipSettle::default()));
    assert_eq!(poses.get("seat.chair").settle, PoseSettle { exit: true, ..PoseSettle::default() }, "its kind's");
    assert_eq!(poses.get("bed.lie").settle, PoseSettle::default());
    let db = files(
        r#"[patch(kind: "sf.interact.use", id: "cup.drink", set: { "settle.enter": false }),
        patch(kind: "sf.interact.mannerism", id: "shiver", set: { "settle.leave": false }),
        patch(kind: "sf.interact.clip_family", id: "seat", set: { "settle.hold": false }),
        define(kind: "sf.interact.clip_family", id: "seat.throne", value: (settle: (enter: true)))]"#,
    );
    let poses = PoseFamilies::from_db(&db);
    assert_eq!((cup(&db), shiver(&db)), (ClipSettle { enter: false, leave: true }, ClipSettle { enter: true, leave: false }));
    assert_eq!(poses.get("seat.chair").settle, PoseSettle { hold: false, exit: true, ..PoseSettle::default() });
    assert_eq!(poses.get("seat.throne").settle, PoseSettle { enter: true, ..PoseSettle::default() }, "its own over its kind's");
}

#[test]
fn bounds_expressions_follow_the_model_size() {
    let t = table(&db_with(&[("base", RON, RecordFormat::Ron)]));
    let cup = t.class(&RecordId::new("cup")).unwrap();
    let small = Bounds { min: Vec3::new(-0.04, 0.0, -0.04), max: Vec3::new(0.04, 0.1, 0.04) };
    let tall = Bounds { min: Vec3::new(-0.05, 0.0, -0.05), max: Vec3::new(0.05, 0.2, 0.05) };
    assert_eq!(cup.keypoint("opening", &small), Some(Vec3::new(0.0, 0.1, 0.0)));
    assert_eq!(cup.keypoint("opening", &tall), Some(Vec3::new(0.0, 0.2, 0.0)));
    assert_eq!(cup.keypoint("body", &tall), Some(Vec3::new(0.0, 0.1, 0.0)));
    assert_eq!(cup.keypoint("base", &tall), Some(Vec3::ZERO));
    let chair = t.class(&RecordId::new("chair")).unwrap();
    let b = Bounds { min: Vec3::new(-0.2, 0.0, -0.25), max: Vec3::new(0.2, 1.0, 0.25) };
    assert!((chair.keypoint("back_top", &b).unwrap() - Vec3::new(0.0, 0.98, 0.0)).length() < 1e-6);
    assert_eq!(chair.keypoint("seat", &b), Some(Vec3::new(0.0, 0.45, 0.0)), "a fixed point ignores the bounds");

    // The grammar: anchors, offsets along the up axis or a named axis, other up axes.
    let e = BoundsExpr::parse("max_x-0.03x+0.1").unwrap();
    assert_eq!(e.anchors, [Some(Anchor::Face { axis: 0, max: true }), None, None]);
    let edge = BoundsExpr::parse("top&min_z+0.03z").unwrap();
    assert!((edge.resolve(&b, Vec3::Y) - Vec3::new(0.0, 1.0, -0.22)).length() < 1e-6, "the top edge on the -z side");
    assert!((e.resolve(&b, Vec3::Y) - Vec3::new(0.17, 0.6, 0.0)).length() < 1e-6);
    assert!((BoundsExpr::parse("top").unwrap().resolve(&b, Vec3::Z) - Vec3::new(0.0, 0.5, 0.25)).length() < 1e-6);
    assert!((BoundsExpr::parse("top").unwrap().resolve(&b, Vec3::NEG_Y) - Vec3::new(0.0, 0.0, 0.0)).length() < 1e-6);
    assert_eq!(BoundsExpr::parse("center"), BoundsExpr::parse("centre"));
    for bad in ["middle", "top+", "max_w", "top+abc", "side_x", "top&max_x&min_z&centre"] {
        assert_eq!(BoundsExpr::parse(bad), None, "{bad}");
    }
    assert_eq!(parse_axis("-z"), Some(Vec3::NEG_Z));
    assert_eq!(parse_axis("y"), Some(Vec3::Y));
    assert_eq!(parse_axis("w"), None);
}

#[test]
fn bad_rows_are_skipped_with_one_issue_each_and_the_rest_applies() {
    let bad = r#"[
        define(kind: "sf.interact.prop_class", id: "bucket", value: (keypoints: { "rim": "rim_top" }, up: "sideways")),
        define(kind: "sf.interact.use", id: "cup.spill", value: (grips: { "main": (at: "lip") }, clips: "use.spill.cup")),
        define(kind: "sf.interact.use", id: "cup.toast", value: (hands: both, grips: { "main": (at: "body") }, clips: "use.toast.cup")),
        define(kind: "sf.interact.use", id: "vase.carry", value: (grips: { "main": (at: "centre") }, clips: "use.carry.vase")),
        define(kind: "sf.interact.use", id: "cup.sip", value: (
            grips: { "main": (at: "body", pose: "claw", curl: 1.5) },
            keep: [(axis: "up", keypoint: "opening", toward: "world_up"), (axis: "up", toward: "the_moon")],
            then: "cup.gulp",
            clips: "use.sip.cup",
        )),
    ]"#;
    let db = db_with(&[("base", RON, RecordFormat::Ron), ("bad_mod", bad, RecordFormat::Ron)]);
    let (t, issues) = ObjectUseTable::from_db(&db, &Vocabulary::default());
    // In record order (kinds: poses, frames, classes, then uses).
    let kinds: Vec<(&str, &str, Problem)> = issues.iter().map(|i| (i.record.as_str(), i.field.as_str(), i.kind.clone())).collect();
    assert_eq!(
        kinds,
        vec![
            ("bucket", "up", Problem::BadValue),
            ("cup.spill", "grips.main.at", Problem::UnknownKeypoint),
            ("cup.toast", "grips", Problem::BadValue),
            ("vase.carry", "", Problem::UnknownClass),
            ("cup.sip", "grips.main.pose", Problem::UnknownPose),
            ("cup.sip", "grips.main.curl", Problem::BadValue),
            ("cup.sip", "keep.0", Problem::BadValue),
            ("cup.sip", "keep.1.toward", Problem::BadValue),
            ("cup.sip", "then", Problem::UnknownUse),
        ]
    );
    assert!(issues.iter().all(|i| i.source.as_deref() == Some("bad_mod")), "{issues:?}");
    // The skipped rows are absent; a row with bad optional parts keeps the rest (no pose, curl clamped).
    assert!(t.class(&RecordId::new("bucket")).is_none());
    for gone in ["cup.spill", "cup.toast", "vase.carry"] {
        assert!(t.get(&RecordId::new(gone)).is_none(), "{gone}");
    }
    let sip = t.get(&RecordId::new("cup.sip")).expect("kept");
    let g = sip.grip(GripHand::Main).unwrap();
    assert_eq!((g.pose.as_deref(), g.curl, sip.keep.len(), sip.then.as_ref()), (None, 1.0, 0, None));
    assert_eq!(t.uses.len(), 4);
}

#[test]
fn a_use_takes_its_carry_class_gates_and_its_layer() {
    let extra = r#"[
        define(kind: "sf.interact.carry_class", id: "two_hand", value: (speed_mul: 0.7, can_sprint: false, can_roll: false)),
        define(kind: "sf.interact.carry_class", id: "silly", value: (speed_mul: 3.0)),
        define(kind: "sf.interact.use", id: "chair.carry", value: (
            hands: both,
            grips: { "left": (at: "back_top"), "right": (at: "back_top") },
            carry_class: "two_hand",
            clips: "use.carry.chair",
        )),
        define(kind: "sf.interact.use", id: "chair.shove", value: (
            hands: both, grips: { "left": (at: "seat"), "right": (at: "seat") }, carry_class: "nope", layer: full, clips: "use.shove.chair",
        )),
    ]"#;
    let db = db_with(&[("base", RON, RecordFormat::Ron), ("mod", extra, RecordFormat::Ron)]);
    let (t, issues) = ObjectUseTable::from_db(&db, &Vocabulary::default());
    let kinds: Vec<(&str, &str, Problem)> = issues.iter().map(|i| (i.record.as_str(), i.field.as_str(), i.kind.clone())).collect();
    assert_eq!(kinds, vec![("silly", "speed_mul", Problem::BadValue), ("chair.shove", "carry_class", Problem::UnknownClass)]);
    let carry = t.get(&RecordId::new("chair.carry")).unwrap();
    assert_eq!((carry.gates.speed_mul, carry.gates.can_sprint, carry.gates.can_roll), (0.7, false, false));
    assert_eq!(carry.layer, crate::object_use::UseLayer::Upper);
    // An unknown class gates nothing; a clamped one keeps the range.
    let shove = t.get(&RecordId::new("chair.shove")).unwrap();
    assert_eq!((shove.gates, shove.layer), (crate::object_use::CarryGates::default(), crate::object_use::UseLayer::Full));
    assert!((t.carry_classes[&RecordId::new("silly")].speed_mul - 1.0).abs() < 1e-6);
    // No class named: no gate.
    assert_eq!(t.get(&RecordId::new("cup.drink")).unwrap().gates, crate::object_use::CarryGates::default());
}

/// `IN9b`: `on_leave` names the use that undoes this one when its `then` slot is left; an unknown one is an issue
/// and the use keeps the rest.
#[test]
fn on_leave_names_an_existing_use() {
    let extra = r#"[
        define(kind: "sf.interact.use", id: "chair.push_in", value: (
            hands: both,
            grips: { "left": (at: "back_top"), "right": (at: "back_top") },
            prop_motion: slide(axis: "z", distance: 0.4),
            clips: "use.push_in.chair",
        )),
        define(kind: "sf.interact.use", id: "chair.pull_out", value: (
            hands: both,
            grips: { "left": (at: "back_top"), "right": (at: "back_top") },
            prop_motion: slide(axis: "-z", distance: 0.4),
            then: "slot:sit",
            on_leave: "chair.push_in",
            clips: "use.pull_out.chair",
        )),
        define(kind: "sf.interact.use", id: "chair.tip", value: (
            hands: both,
            grips: { "left": (at: "back_top"), "right": (at: "back_top") },
            on_leave: "chair.fly",
            clips: "use.tip.chair",
        )),
    ]"#;
    let db = db_with(&[("base", RON, RecordFormat::Ron), ("mod", extra, RecordFormat::Ron)]);
    let (t, issues) = ObjectUseTable::from_db(&db, &Vocabulary::default());
    let kinds: Vec<(&str, &str, Problem)> = issues.iter().map(|i| (i.record.as_str(), i.field.as_str(), i.kind.clone())).collect();
    assert_eq!(kinds, vec![("chair.tip", "on_leave", Problem::UnknownUse)]);
    assert_eq!(t.get(&RecordId::new("chair.pull_out")).unwrap().on_leave, Some(RecordId::new("chair.push_in")));
    assert_eq!(t.get(&RecordId::new("chair.tip")).unwrap().on_leave, None);
}

/// `IN9b2`: a use's `approach` is a stand spot in the seat frame (yaw in degrees in the file); placed in a seat's
/// world frame it turns with the seat; a non-finite one is ignored with one issue.
#[test]
fn an_approach_spot_is_data_in_the_seat_frame() {
    let extra = r#"[
        define(kind: "sf.interact.use", id: "chair.pull_out", value: (
            hands: both,
            grips: { "left": (at: "back_top"), "right": (at: "back_top") },
            approach: (at: (0.0, 0.0, -0.85), yaw: 90.0),
            clips: "use.pull_out.chair",
        )),
        define(kind: "sf.interact.use", id: "chair.tip", value: (
            hands: both,
            grips: { "left": (at: "back_top"), "right": (at: "back_top") },
            approach: (at: (0.0, 0.0, inf), yaw: 0.0),
            clips: "use.tip.chair",
        )),
    ]"#;
    let db = db_with(&[("base", RON, RecordFormat::Ron), ("mod", extra, RecordFormat::Ron)]);
    let (t, issues) = ObjectUseTable::from_db(&db, &Vocabulary::default());
    let kinds: Vec<(&str, &str, Problem)> = issues.iter().map(|i| (i.record.as_str(), i.field.as_str(), i.kind.clone())).collect();
    assert_eq!(kinds, vec![("chair.tip", "approach", Problem::BadValue)]);
    assert_eq!(t.get(&RecordId::new("chair.tip")).unwrap().approach, None);
    let a = t.get(&RecordId::new("chair.pull_out")).unwrap().approach.expect("approach");
    assert_eq!(a.at, Vec3::new(0.0, 0.0, -0.85));
    // A seat at (10, 0, 5) facing +X (yaw 90): the spot is 0.85 m behind it, facing +X turned 90 more (-Z).
    let seat = crate::def::Frame { translation: Vec3::new(10.0, 0.0, 5.0), rotation: glam::Quat::from_rotation_y(std::f32::consts::FRAC_PI_2) };
    let (feet, yaw) = a.in_frame(&seat);
    assert!((feet - Vec3::new(9.15, 0.0, 5.0)).length() < 1e-5, "{feet}");
    assert!((yaw.abs() - std::f32::consts::PI).abs() < 1e-5, "{yaw}");
}

#[test]
fn a_class_mass_is_data_a_mod_patches_it_and_a_bad_one_is_ignored_with_one_issue() {
    let extra = r#"[
        define(kind: "sf.interact.prop_class", id: "stool", value: (keypoints: { "seat": "top" }, mass_kg: 4.0)),
        define(kind: "sf.interact.prop_class", id: "crate", value: (keypoints: { "top": "top" }, mass_kg: -2.0)),
    ]"#;
    let over = r#"[ patch(kind: "sf.interact.prop_class", id: "stool", set: { "mass_kg": 6.5 }) ]"#;
    let db = db_with(&[("base", RON, RecordFormat::Ron), ("mod", extra, RecordFormat::Ron)]);
    let (t, issues) = ObjectUseTable::from_db(&db, &Vocabulary::default());
    let kinds: Vec<(&str, &str, Problem)> = issues.iter().map(|i| (i.record.as_str(), i.field.as_str(), i.kind.clone())).collect();
    assert_eq!(kinds, vec![("crate", "mass_kg", Problem::BadValue)]);
    assert_eq!(t.class(&RecordId::new("stool")).unwrap().mass_kg, Some(4.0));
    assert_eq!(t.class(&RecordId::new("crate")).unwrap().mass_kg, None, "kept, on the density path");
    assert_eq!(t.class(&RecordId::new("cup")).unwrap().mass_kg, None, "absent: the density path");
    let db = db_with(&[("base", RON, RecordFormat::Ron), ("mod", extra, RecordFormat::Ron), ("over", over, RecordFormat::Ron)]);
    let (t, _) = ObjectUseTable::from_db(&db, &Vocabulary::default());
    assert_eq!(t.class(&RecordId::new("stool")).unwrap().mass_kg, Some(6.5), "a mod layer patches the mass");
}

/// Reach and place: each hand's grasp moment from the marks (its own contact first, a track's start before the
/// prop moves, else `attach`); the reach weight rises 0 -> 1 over `reach_s` before it, from the clip start when the
/// moment comes sooner, and stays 1 after.
#[test]
#[allow(clippy::float_cmp)] // the marks' times come back exactly
fn grasp_times_and_reach_weights_follow_the_marks() {
    use crate::use_run::{ClipMark, UseTimeline, grasp_time, reach_weight};
    let mark = |name: &str, time: f32| ClipMark { name: name.into(), time, end: None };
    let pick = UseTimeline { duration: 2.0, marks: vec![mark("attach", 0.9), mark("release", 1.8)] };
    assert_eq!((grasp_time(&pick, false, false), grasp_time(&pick, true, false)), (0.9, 0.9));
    let pull = UseTimeline { duration: 2.0, marks: vec![mark("attach", 0.6), mark("contact.left", 0.3), mark("contact.right", 0.5)] };
    assert_eq!((grasp_time(&pull, true, true), grasp_time(&pull, false, true)), (0.3, 0.3), "both hands on before the track");
    assert_eq!(grasp_time(&pull, false, false), 0.5, "a held prop: the hand's own contact");
    assert_eq!(grasp_time(&UseTimeline::default(), false, false), 0.0);

    assert!(reach_weight(0.5, 0.9, 0.3).abs() < 1e-6, "before the window");
    assert!((reach_weight(0.75, 0.9, 0.3) - 0.5).abs() < 1e-6, "half way: smoothstep 0.5");
    assert_eq!((reach_weight(0.9, 0.9, 0.3), reach_weight(1.5, 0.9, 0.3)), (1.0, 1.0));
    assert!((reach_weight(0.1, 0.2, 0.3) - 0.5).abs() < 1e-6, "a grasp sooner than reach_s ramps from the start");
    assert_eq!(reach_weight(0.0, 0.0, 0.3), 1.0, "attach at 0: on at once");
}

/// Reach and place, "Stand pose": the shoulder ends `share` of the arm from the grip, the body faces along the
/// approach, the feet keep their height; a grip too far below for the share puts the shoulder straight above it.
#[test]
fn a_stand_pose_puts_the_shoulder_its_share_of_the_arm_from_the_grip() {
    use crate::use_run::{ReachBody, limb_angle_deg, stand_for};
    use glam::Vec3;
    let body = ReachBody { shoulder: Vec3::new(-0.18, 1.4, 0.02), arm: 0.6, trunk: 0.3 };
    let grip = Vec3::new(1.0, 1.3, 2.0);
    let (feet, yaw) = stand_for(grip, Vec3::new(1.0, 0.1, 0.0), &body, 0.8);
    assert!((feet.y - 0.1).abs() < 1e-6, "feet keep their height");
    assert!(yaw.abs() < 1e-5, "faces along the approach (+Z): {yaw}");
    let shoulder = body.shoulder_at(feet, yaw);
    assert!((shoulder.distance(grip) - 0.48).abs() < 1e-4, "0.8 of the arm: {}", shoulder.distance(grip));
    assert!((shoulder.x - grip.x).abs() < 1e-5, "the shoulder on the approach line: {shoulder}");
    let (feet, yaw) = stand_for(Vec3::new(0.0, 0.3, 1.0), Vec3::ZERO, &body, 0.8);
    let shoulder = body.shoulder_at(feet, yaw);
    assert!(shoulder.with_y(0.0).distance(Vec3::new(0.0, 0.0, 1.0)) < 1e-5, "straight above a low grip: {shoulder}");
    assert!((body.reach(0.8) - 0.78).abs() < 1e-6);
    assert!((limb_angle_deg(Vec3::ZERO, Vec3::X, Vec3::new(2.0, 0.0, 0.0)) - 180.0).abs() < 1e-3);
    assert!((limb_angle_deg(Vec3::ZERO, Vec3::X, Vec3::new(1.0, 1.0, 0.0)) - 90.0).abs() < 1e-3);
}
