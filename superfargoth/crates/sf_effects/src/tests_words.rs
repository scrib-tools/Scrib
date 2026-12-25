//! Magic as text files (magic.md "Record formats", "Way B"): the spec's own content under its made-up names.

// Exact float assertions are the point (CONTRIBUTING "Tests": logic and data are exact).
#![allow(clippy::float_cmp)]

use sf_records::{RecordDb, RecordFormat, RecordId, apply_record_file};

use crate::tests_lab::{FOE, LIFE, Lab, ME, POWER, stats};
use crate::*;

pub(crate) const CONTENT: &str = r#"[
  define(kind: "sf.effects.effect", id: "lab_burn", value: (does: Pool(pool: Fixed("life"), mode: Hurt), tags: ["element.fire"], flags: (harmful: true))),
  define(kind: "sf.effects.effect", id: "lab_mend", value: (does: Pool(pool: Fixed("life"), mode: Heal), tags: ["timed"])),
  define(kind: "sf.effects.effect", id: "lab_ward", value: (does: Mark, grants: ["state.warded"])),
  define(kind: "sf.effects.word", id: "self", value: (word: Travels(shape: OnSelf))),
  define(kind: "sf.effects.word", id: "bolt", value: (word: Travels(shape: Bolt("spell_bolt")), cost_times: 1.5)),
  define(kind: "sf.effects.word", id: "touch", value: (word: Travels(shape: Touch))),
  define(kind: "sf.effects.word", id: "flame", value: (word: Does(effect: "lab_burn", magnitude: (8.0, 12.0)), tags: ["element.fire"], cost: 6.0, max: 3)),
  define(kind: "sf.effects.word", id: "mend", value: (word: Does(effect: "lab_mend", magnitude: (5.0, 5.0), duration_s: 0.6), tags: ["timed"], cost: 2.0)),
  define(kind: "sf.effects.word", id: "stronger", value: (word: Changes(what: [(of: Magnitude, times: 1.5)]), cost_times: 1.6, max: 3)),
  define(kind: "sf.effects.word", id: "wide", value: (word: Changes(what: [(of: Area, plus: 3.0)]), cost_times: 1.5)),
  define(kind: "sf.effects.word", id: "longer", value: (word: Changes(fits: ["timed"], what: [(of: Duration, plus: 2.0)]))),
  define(kind: "sf.effects.word", id: "cheap", value: (word: Changes(what: []), cost_times: 0.1)),
  define(kind: "sf.effects.word", id: "when_struck", value: (cost: 4.0, learn: Rare,
    word: Then(effect: "lab_ward", duration_s: 20.0, on: Struck, to: Other, cooldown_s: 0.5))),
  define(kind: "sf.effects.spell", id: "ember_dart", value: (words: ["bolt", "flame"], casting: Instant)),
  define(kind: "sf.effects.spell", id: "great_ember", value: (words: ["bolt", "flame", "stronger", "stronger", "wide"], casting: WindUp(seconds: 1.5))),
  define(kind: "sf.effects.spell", id: "mending_breath", value: (words: ["self", "mend"], casting: Held(every_s: 0.5, longest_s: 8.0))),
  define(kind: "sf.effects.spell", id: "ember_ward", value: (words: ["self", "when_struck", "touch", "flame"], casting: Instant)),
]"#;

/// The tables of the files in order, each its own source, the issues as shown.
pub(crate) fn built(files: &[&str], limits: &Limits) -> (MagicTables, Vec<String>) {
    let mut db = RecordDb::new();
    register_kinds(&mut db).unwrap();
    for (i, text) in files.iter().enumerate() {
        let source = db.add_source(format!("mod{i}"), &[]);
        let done = apply_record_file(&mut db, source, text, RecordFormat::Ron).unwrap();
        assert_eq!(done.errors, []);
    }
    let (tables, issues) = MagicTables::build(&db, &stats(), limits);
    (tables, issues.iter().map(|i| format!("{i} ({})", i.by)).collect())
}

pub(crate) fn source<'a>(t: &'a MagicTables, id: &str) -> &'a SourceDef {
    t.sources.iter().find(|s| s.id.as_str() == id).unwrap()
}

fn near(a: f32, b: f32) {
    assert!((a - b).abs() < 1e-4, "{a} is not {b}");
}

/// The one issue of [`CONTENT`] with `more` behind it.
fn issue(more: &str) -> String {
    let (_, issues) = built(&[CONTENT, &format!("[{more}]")], &Limits::default());
    assert_eq!(issues.len(), 1, "{issues:?}");
    issues[0].clone()
}

fn spell(words: &str) -> String {
    issue(&format!(r#"define(kind: "sf.effects.spell", id: "x", value: (words: [{words}]))"#))
}

#[test]
fn the_four_spells_have_the_numbers_and_costs_of_their_words() {
    let (t, issues) = built(&[CONTENT], &Limits::default());
    assert_eq!((issues, t.sources.len()), (vec![], 5));
    let dart = source(&t, "ember_dart");
    assert_eq!((dart.cost, dart.casting, dart.travel.clone()), (Some(9.0), Some(Casting::Instant), Some(Shape::Bolt("spell_bolt".into()))));
    assert_eq!((dart.effects[0].range, dart.effects[0].magnitude), (Range::Target, (8.0, 12.0)));
    // The second `stronger` acts with 0.7 of its half, at full price.
    let great = source(&t, "great_ember");
    near(great.effects[0].magnitude.0, 8.0 * 1.5 * 1.35);
    near(great.effects[0].magnitude.1, 12.0 * 1.5 * 1.35);
    near(great.cost.unwrap(), 1.5 * 6.0 * 1.6 * 1.6 * 1.5);
    assert_eq!((great.effects[0].area, great.casting), (3.0, Some(Casting::WindUp { seconds: 1.5, breaks: Breaks::Stagger })));
    let breath = source(&t, "mending_breath");
    assert_eq!((breath.cost, breath.effects[0].duration), (Some(2.0), 0.6));
    assert_eq!(breath.casting, Some(Casting::Held { wind_up_s: 0.0, every_s: 0.5, longest_s: 8.0, breaks: Breaks::Hit }));
    // `then` makes two sources; the ward pays for both.
    let (ward, then) = (source(&t, "ember_ward"), source(&t, "ember_ward/then"));
    assert_eq!((ward.cost, then.cost, then.effects[0].range), (Some(10.0), Some(6.0), Range::Touch));
    let trigger = &ward.triggers[0];
    assert_eq!((trigger.on, trigger.to, trigger.cooldown, &trigger.then), (When::Struck, Toward::Other, 30, &then.id));
    assert_eq!((ward.effects[0].effect.as_str(), ward.effects[0].duration), ("lab_ward", 20.0));
}

#[test]
fn one_more_word_and_one_more_spell_are_a_file() {
    let more = r#"[
      define(kind: "sf.effects.word", id: "frugal", value: (title: "word-frugal", word: Changes(what: [(of: Magnitude, times: 0.5)]), cost_times: 0.6, learn: Rare)),
      define(kind: "sf.effects.spell", id: "thrifty_dart", value: (title: "spell-thrifty-dart", words: ["self", "flame", "frugal"])),
      patch(kind: "sf.effects.word", id: "flame", set: { "cost": 9.0 }),
    ]"#;
    let (t, issues) = built(&[CONTENT, more], &Limits::default());
    assert_eq!(issues, Vec::<String>::new());
    assert_eq!(source(&t, "ember_dart").cost, Some(13.5), "somebody else's word is dearer now");
    let thrifty = source(&t, "thrifty_dart").clone();
    near(thrifty.cost.unwrap(), 9.0 * 0.6);
    assert_eq!(thrifty.effects[0].magnitude, (4.0, 6.0));
    let mut lab = Lab::new(EffectTable::new(t.effects).unwrap(), SourceTable::new(t.sources).unwrap());
    let id = RecordId::new("thrifty_dart");
    lab.run(ME, &[EffectOp::Learn { source: id.clone() }, EffectOp::Cast { source: id, target: None, rolls: RollSeed(1) }]);
    near(lab.now(ME, POWER), 100.0 - 5.4);
    assert!((94.0..=96.0).contains(&lab.now(ME, LIFE)) && lab.now(FOE, LIFE) == 100.0);
}

#[test]
fn a_spell_is_paid_from_the_pool_it_names() {
    let more = r#"[define(kind: "sf.effects.spell", id: "blood", value: (words: ["self", "when_struck", "self", "mend"], cost_of: "life", cost: 40.0))]"#;
    let (t, _) = built(&[CONTENT, more], &Limits::default());
    let mut lab = Lab::new(EffectTable::new(t.effects).unwrap(), SourceTable::new(t.sources).unwrap());
    let cast = EffectOp::Cast { source: "blood".into(), target: None, rolls: RollSeed(1) };
    lab.run(ME, &[EffectOp::Learn { source: "blood".into() }, cast.clone()]);
    assert_eq!((lab.now(ME, LIFE), lab.now(ME, POWER)), (60.0, 100.0));
    lab.run(ME, std::slice::from_ref(&cast));
    lab.run(ME, &[cast]);
    assert_eq!(lab.now(ME, LIFE), 20.0);
    assert!(matches!(lab.events.last(), Some(EffectEvent::CastFailed { reason: CastFailReason::NoMana, .. })));
}

#[test]
fn the_limits_hold() {
    let more = r#"[define(kind: "sf.effects.spell", id: "x", value: (words: ["self", "flame", "cheap", "flame"]))]"#;
    let x = |limits: &Limits| source(&built(&[CONTENT, more], limits).0, "x").clone();
    let plain = Limits::default();
    // The first part stays at a quarter of 6, the second repeat acts with 0.7 at full price.
    near(x(&plain).cost.unwrap(), 1.5 + 6.0);
    near(x(&plain).effects[1].magnitude.0, 5.6);
    near(x(&Limits { min_cost_share: 0.0, ..plain }).cost.unwrap(), 0.6 + 6.0);
    near(x(&Limits { repeat_share: 0.5, ..plain }).effects[1].magnitude.0, 4.0);
    let (_, issues) = built(&[CONTENT], &Limits { max: 4, max_then: 0, ..plain });
    assert_eq!(issues, [
        "sf.effects.spell `great_ember`: has 5 words, at most 4 (mod0)",
        "sf.effects.spell `ember_ward`: word 2 `when_struck` releases a sentence 1 deep, at most 0 (mod0)",
    ]);
}

#[test]
fn every_message_names_record_field_and_cure() {
    let word = |id: &str, word: &str| issue(&format!(r#"define(kind: "sf.effects.word", id: "{id}", value: (word: {word}))"#));
    assert_eq!(word("coal", r#"Does(effect: "burning")"#), "sf.effects.word `coal`: effect `burning` is not defined (mod1)");
    let then = |on: &str, when: &str| word("ward", &format!(r#"Then(effect: "lab_ward", duration_s: 1.0, on: {on}, to: Me, when: [{when}])"#));
    assert_eq!(then("Struck", r#""self.stat.life <""#), "sf.effects.word `ward`: when[0] `self.stat.life <`: malformed condition (mod1)");
    assert_eq!(then("Dies", ""), "sf.effects.word `ward`: on: `Dies` is not built yet (mod1)");
    assert_eq!(then("Every(0.0)", ""), "sf.effects.word `ward`: on: `Every` needs more than 0 seconds (mod1)");
    assert!(word("ward", r#"Then(effect: "lab_burn", duration_s: 1.0, on: Struck, to: Me)"#).contains("effect `lab_burn` is no `Mark`"));
    assert_eq!(
        issue(r#"patch(kind: "sf.effects.spell", id: "ember_dart", set: { "words": ["flame"] })"#),
        "sf.effects.spell `ember_dart`: word 1 `flame` does not travel; a sentence starts with a word that says how it travels (mod1)"
    );
    assert_eq!(spell(r#""bolt", "flame", "longer""#), "sf.effects.spell `x`: word 3 `longer` fits [timed], but `flame` has [element.fire] (mod1)");
    assert_eq!(spell(r#""bolt", "flame", "stronger", "stronger", "stronger", "stronger""#), "sf.effects.spell `x`: `stronger` is used 4 times, at most 3 (mod1)");
    assert_eq!(spell(r#""bolt", "lost""#), "sf.effects.spell `x`: word 2 `lost` is not defined (mod1)");
    assert_eq!(spell(r#""bolt", "wide""#), "sf.effects.spell `x`: nothing behind word 1 `bolt` does anything (mod1)");
    assert_eq!(spell(r#""bolt", "flame", "self""#), "sf.effects.spell `x`: word 3 `self` travels, but only the first word of a sentence does (mod1)");
    assert_eq!(spell(r#""self", "when_struck""#), "sf.effects.spell `x`: nothing follows word 2 `when_struck`, which releases the sentence behind it (mod1)");
    let effect = |rest: &str| issue(&format!(r#"define(kind: "sf.effects.effect", id: "e", value: (does: {rest}))"#));
    assert_eq!(effect(r#"Pool(pool: Fixed("luck"), mode: Hurt)"#), "sf.effects.effect `e`: does: there is no stat `luck` (mod1)");
    assert_eq!(effect(r#"Mark, needs: ["sky.blue present"]"#), "sf.effects.effect `e`: needs[0] `sky.blue present`: nobody answers `sky.blue` (mod1)");
}

#[test]
fn a_word_names_what_its_effect_acts_on() {
    let chill = r#"define(kind: "sf.effects.effect", id: "chill", value: (does: Pool(pool: Arg, mode: Hurt), arg: Stat("pool"))),"#;
    let word = |arg: &str| format!(r#"{chill} define(kind: "sf.effects.word", id: "sap", value: (word: Does(effect: "chill", magnitude: (6.0, 6.0){arg})))"#);
    let spell = r#", define(kind: "sf.effects.spell", id: "tap", value: (words: ["self", "sap"]))"#;
    let (t, issues) = built(&[CONTENT, &format!("[{}{spell}]", word(r#", arg: Stat("power")"#))], &Limits::default());
    assert_eq!(issues, Vec::<String>::new());
    let mut lab = Lab::new(EffectTable::new(t.effects).unwrap(), SourceTable::new(t.sources).unwrap());
    lab.run(ME, &[EffectOp::Learn { source: "tap".into() }, EffectOp::Cast { source: "tap".into(), target: None, rolls: RollSeed(1) }]);
    assert_eq!((lab.now(ME, POWER), lab.now(ME, LIFE)), (94.0, 100.0));
    let bad = |arg: &str| issue(&word(arg));
    assert_eq!(bad(""), "sf.effects.word `sap`: arg: effect `chill` acts on a stat of the group `pool`; name it, as `arg: Stat(\"<stat>\")` (mod1)");
    assert_eq!(bad(r#", arg: Record("a_rock")"#), bad(""));
    assert_eq!(bad(r#", arg: Stat("luck")"#), "sf.effects.word `sap`: arg: there is no stat `luck` (mod1)");
    let extra = r#"define(kind: "sf.effects.word", id: "sap", value: (word: Does(effect: "lab_burn", arg: Stat("life"))))"#;
    assert_eq!(issue(extra), "sf.effects.word `sap`: arg: effect `lab_burn` takes none; leave it out (mod1)");
    let loose = r#"define(kind: "sf.effects.effect", id: "chill", value: (does: Pool(pool: Arg, mode: Hurt)))"#;
    assert!(issue(loose).contains("say of which group, as `arg: Stat(\"<group>\")`"));
}

#[test]
fn a_repeated_word_winds_up_less_and_each_sentence_counts_anew() {
    let more = r#"[
      define(kind: "sf.effects.word", id: "slow", value: (word: Changes(what: [(of: WindUp, plus: 1.0)]), max: 3)),
      define(kind: "sf.effects.spell", id: "x", value: (words: ["self", "flame", "slow", "slow"])),
      define(kind: "sf.effects.spell", id: "y", value: (words: ["self", "when_struck", "slow", "touch", "flame", "slow"])),
    ]"#;
    let (t, issues) = built(&[CONTENT, more], &Limits::default());
    assert_eq!(issues, Vec::<String>::new());
    let winds = |id: &str, limits: &Limits| match source(&built(&[CONTENT, more], limits).0, id).casting {
        Some(Casting::WindUp { seconds, .. }) => seconds,
        other => panic!("{other:?}"),
    };
    near(winds("x", &Limits::default()), 1.7);
    near(winds("x", &Limits { repeat_share: 0.5, ..Limits::default() }), 1.5);
    near(winds("y", &Limits::default()), 2.0);
    assert_eq!(source(&t, "y/then").casting, Some(Casting::Instant));
}

#[test]
fn numbers_that_make_no_sense_are_refused_by_name() {
    let value = |kind: &str, value: &str| issue(&format!(r#"define(kind: "sf.effects.{kind}", id: "n", value: ({value}))"#));
    let does = |rest: &str| value("word", &format!(r#"word: Does(effect: "lab_burn", {rest})"#));
    let then = |rest: &str| value("word", &format!(r#"word: Then(effect: "lab_ward", on: Struck, to: Me, {rest})"#));
    let held = |rest: &str| value("spell", &format!(r#"words: ["self", "mend"], casting: Held({rest})"#));
    let cases = [
        (value("effect", "does: Mark, base_cost: -1.0"), "effect `n`: base_cost: must be 0 or more, not -1"),
        (value("word", "word: Changes(what: []), cost: -3.0"), "word `n`: cost: must be 0 or more, not -3"),
        (value("word", "word: Changes(what: []), cost_times: NaN"), "word `n`: cost_times: must be 0 or more, not NaN"),
        (value("word", "word: Changes(what: [(of: Area, times: -1.0)])"), "word `n`: times: must be 0 or more, not -1"),
        (value("word", "word: Changes(what: [(of: Area, plus: inf)])"), "word `n`: plus: must be a number, not inf"),
        (does("magnitude: (-1.0, 2.0)"), "word `n`: magnitude: must be 0 or more, not -1"),
        (does("magnitude: (3.0, 2.0)"), "word `n`: magnitude: goes from 3 down to 2; the lower one comes first"),
        (does("duration_s: inf"), "word `n`: duration_s: must be 0 or more, not inf"),
        (does("area_m: -2.0"), "word `n`: area_m: must be 0 or more, not -2"),
        (then("duration_s: 0.0"), "word `n`: duration_s: must be over 0, not 0"),
        (then("duration_s: 1.0, cooldown_s: -1.0"), "word `n`: cooldown_s: must be 0 or more, not -1"),
        (then("duration_s: 1.0, chance: 1.5"), "word `n`: chance: must be from 0 to 1, not 1.5"),
        (value("spell", r#"words: ["self", "mend"], cost: -1.0"#), "spell `n`: cost: must be 0 or more, not -1"),
        (value("spell", r#"words: ["self", "mend"], cooldown_s: NaN"#), "spell `n`: cooldown_s: must be 0 or more, not NaN"),
        (value("spell", r#"words: ["self", "mend"], casting: WindUp(seconds: -1.0)"#), "spell `n`: casting: `seconds`: must be 0 or more, not -1"),
        (held("wind_up_s: -1.0, every_s: 1.0, longest_s: 1.0"), "spell `n`: casting: `wind_up_s`: must be 0 or more, not -1"),
        (held("every_s: 0.0, longest_s: 1.0"), "spell `n`: casting: `every_s`: must be over 0, not 0"),
        (held("every_s: 1.0, longest_s: inf"), "spell `n`: casting: `longest_s`: must be over 0, not inf"),
    ];
    for (issue, message) in cases {
        assert_eq!(issue, format!("sf.effects.{message} (mod1)"));
    }
    let less = r#"define(kind: "sf.effects.word", id: "less", value: (word: Changes(what: [(of: Duration, plus: -30.0), (of: Area, plus: -9.0)])))"#;
    let spell = |words: &str| format!(r#"[{less}, define(kind: "sf.effects.spell", id: "x", value: (words: [{words}]))]"#);
    let (t, _) = built(&[CONTENT, &spell(r#""self", "mend", "less""#)], &Limits::default());
    assert_eq!((source(&t, "x").effects[0].duration, source(&t, "x").effects[0].area), (0.0, 0.0), "a change goes down to 0");
    let (_, issues) = built(&[CONTENT, &spell(r#""self", "when_struck", "less", "self", "mend""#)], &Limits::default());
    assert_eq!(issues, ["sf.effects.spell `x`: word 2 `when_struck` waits for 0 seconds after its changes; it needs more (mod1)"]);
    let huge = r#"[define(kind: "sf.effects.word", id: "huge", value: (word: Changes(what: [(of: Magnitude, times: 3e38)]))), define(kind: "sf.effects.spell", id: "x", value: (words: ["self", "flame", "huge"]))]"#;
    let (_, issues) = built(&[CONTENT, huge], &Limits::default());
    assert_eq!(issues, ["sf.effects.spell `x`: word 2 `flame` and its changes come to numbers without end; make them smaller (mod1)"]);
}

#[test]
fn a_spell_named_like_a_released_sentence_is_refused_alone() {
    // It is read before the spell whose name it takes.
    let first = r#"[define(kind: "sf.effects.spell", id: "ember_ward/then", value: (words: ["self", "mend"]))]"#;
    let mut db = RecordDb::new();
    register_kinds(&mut db).unwrap();
    for (name, text) in [("odd", first), ("base", CONTENT)] {
        let source = db.add_source(name, &[]);
        assert_eq!(apply_record_file(&mut db, source, text, RecordFormat::Ron).unwrap().errors, []);
    }
    let (t, issues) = MagicTables::build(&db, &stats(), &Limits::default());
    let issues: Vec<String> = issues.iter().map(ToString::to_string).collect();
    assert_eq!(issues, ["sf.effects.spell `ember_ward/then`: another spell releases a sentence of this name; give this one another id"]);
    assert_eq!(source(&t, "ember_ward/then").effects[0].effect.as_str(), "lab_burn");
    assert!(SourceTable::new(t.sources).is_ok());
}

/// The whole spell goes, whichever of its names the game has, and the message tells whose file it is.
#[test]
fn a_spell_goes_whole_when_the_game_has_one_of_its_names() {
    let mut db = RecordDb::new();
    register_kinds(&mut db).unwrap();
    let source = db.add_source("wards.mod", &[]);
    assert_eq!(apply_record_file(&mut db, source, CONTENT, RecordFormat::Ron).unwrap().errors, []);
    let refused = |effect: &str, spell: &str| {
        let (mut t, _) = MagicTables::build(&db, &stats(), &Limits::default());
        let all = t.sources.len();
        let issues = t.refuse_taken(&db, |e| e.as_str() == effect, |s| s.as_str() == spell);
        let issues: Vec<String> = issues.iter().map(|i| format!("{i} ({})", i.by)).collect();
        (issues, all - t.sources.len(), t.sources.iter().any(|s| s.id.as_str().starts_with("ember_ward")))
    };
    assert_eq!(refused("", ""), (vec![], 0, true));
    let half = "sf.effects.spell `ember_ward`: the game has a `ember_ward/then`, which this one releases; give this one another id (wards.mod)";
    assert_eq!(refused("", "ember_ward/then"), (vec![half.to_owned()], 2, false));
    let whole = "sf.effects.spell `ember_ward`: the game has one of this name; give this one another id (wards.mod)";
    assert_eq!(refused("", "ember_ward"), (vec![whole.to_owned()], 2, false));
    assert_eq!(refused("lab_burn", "").0, ["sf.effects.effect `lab_burn`: the game has one of this name; give this one another id (wards.mod)"]);
}

/// The shapes that strike at once reach the source whole; one that strikes nobody, or is no cone, is refused by name.
#[test]
fn a_shape_that_strikes_at_once_is_carried_to_the_source_and_checked() {
    let word = |shape: &str| format!(r#"define(kind: "sf.effects.word", id: "wave", value: (word: Travels(shape: {shape})))"#);
    let spell = r#"define(kind: "sf.effects.spell", id: "x", value: (words: ["wave", "flame", "wide"]))"#;
    for (text, shape) in [
        ("Around(radius_m: 4.0)", Shape::Around { radius_m: 4.0 }),
        ("Cone(angle_deg: 60.0, length_m: 5.0)", Shape::Cone { angle_deg: 60.0, length_m: 5.0 }),
        ("Beam(length_m: 12.0, radius_m: 0.2)", Shape::Beam { length_m: 12.0, radius_m: 0.2 }),
        ("AtPoint(range_m: 20.0, radius_m: 2.0)", Shape::AtPoint { range_m: 20.0, radius_m: 2.0 }),
    ] {
        let (t, issues) = built(&[CONTENT, &format!("[{}, {spell}]", word(text))], &Limits::default());
        let x = source(&t, "x");
        assert_eq!((issues, &x.travel, x.effects[0].range, x.effects[0].area), (vec![], &Some(shape), Range::Target, 3.0));
    }
    for (text, wrong) in [
        ("Around(radius_m: 0.0)", "shape: radius_m"),
        ("Cone(angle_deg: 270.0, length_m: 5.0)", "shape: angle_deg: must be 180 or less"),
        ("Beam(length_m: 12.0, radius_m: -1.0)", "shape: radius_m"),
        ("AtPoint(range_m: 0.0, radius_m: 2.0)", "shape: range_m"),
    ] {
        let said = issue(&word(text));
        assert!(said.contains(wrong), "{said}");
    }
}
