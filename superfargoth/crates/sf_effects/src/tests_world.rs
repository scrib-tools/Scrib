//! States and reactions (magic.md "The world reacts") under made-up names.

use sf_records::{RecordDb, RecordFormat, RecordId, apply_record_file};

use crate::*;

const STATES: &str = r#"[
  define(kind: "sf.effects.state", id: "glowing", value: (tag: "state.glowing", lasts_s: 6.0, leaves: "cinder", fx: "sparks",
    gives_off: (tags: ["element.heat"], reach_m: 1.0, after_s: 2.0, every_s: 1.0))),
  define(kind: "sf.effects.state", id: "cinder", value: (tag: "state.cinder")),
  define(kind: "sf.effects.state", id: "damp", value: (tag: "state.damp", lasts_s: 4.0, patch_m: 1.0)),
  define(kind: "sf.effects.state", id: "pond", value: (tag: "state.damp.deep", gives_off: (tags: ["element.water"], every_s: 0.5))),
  define(kind: "sf.effects.state", id: "glazed", value: (tag: "state.glazed", lasts_s: 3.0, leaves: "damp", grip: 0.2)),
  define(kind: "sf.effects.state", id: "stung", value: (tag: "state.stung", lasts_s: 2.5, pulse: (spell: "sting", every_s: 1.0))),
]"#;

const REACTIONS: [&str; 6] = [
    r#"define(kind: "sf.effects.reaction", id: "a_light", value: (on: ["element.heat"], has: ["fuel"], lacks: ["state.damp", "state.glazed", "state.glowing", "state.cinder"], gives: "glowing"))"#,
    r#"define(kind: "sf.effects.reaction", id: "b_dry", value: (on: ["element.heat"], has: ["state.damp"], takes: ["state.damp"]))"#,
    r#"define(kind: "sf.effects.reaction", id: "c_thaw", value: (on: ["element.heat"], has: ["state.glazed"], takes: ["state.glazed"], gives: "damp"))"#,
    r#"define(kind: "sf.effects.reaction", id: "d_douse", value: (on: ["element.water"], lacks: ["state.glazed"], takes: ["state.glowing"], gives: "damp"))"#,
    r#"define(kind: "sf.effects.reaction", id: "e_glaze", value: (on: ["element.cold"], has: ["state.damp"], takes: ["state.damp"], gives: "glazed"))"#,
    r#"define(kind: "sf.effects.reaction", id: "f_sting", value: (on: ["element.cold"], has: ["body"], gives: "stung"))"#,
];

fn built(files: &[&str]) -> (WorldRules, Vec<String>) {
    let mut db = RecordDb::new();
    register_kinds(&mut db).unwrap();
    for text in files {
        let source = db.add_source("a mod", &[]);
        assert_eq!(apply_record_file(&mut db, source, text, RecordFormat::Ron).unwrap().errors, []);
    }
    let (rules, issues) = WorldRules::build(&db, |id| *id == RecordId::new("sting"));
    (rules, issues.iter().map(ToString::to_string).collect())
}

fn rules() -> WorldRules {
    let (rules, issues) = built(&[STATES, &format!("[{}]", REACTIONS.join(","))]);
    assert_eq!(issues, Vec::<String>::new());
    rules
}

fn tags(names: &[&str]) -> Vec<Tag> {
    names.iter().map(|n| Tag::new(n)).collect()
}

fn thing(rules: &WorldRules, own: &[&str]) -> WorldStates {
    rules.carrier(&tags(own))
}

fn on(rules: &WorldRules, carrier: &WorldStates) -> Vec<String> {
    carrier.running().map(|s| rules.state_id(s).to_string()).collect()
}

fn wait(rules: &WorldRules, carrier: &mut WorldStates, seconds: u16) -> Vec<Ticked> {
    (0..seconds * 4).map(|_| rules.tick(carrier, 0.25)).collect()
}

const HEAT: &str = "element.heat";
const WATER: &str = "element.water";
const COLD: &str = "element.cold";

#[test]
fn heat_lights_dry_fuel_and_it_ends_as_cinder_for_good() {
    let rules = rules();
    let mut plank = thing(&rules, &["fuel.wood"]);
    assert!(rules.meet(&mut plank, &tags(&[HEAT])));
    assert_eq!(on(&rules, &plank), ["glowing"]);
    assert!(!rules.meet(&mut plank, &tags(&[HEAT])), "one that glows is not lit anew");
    let ticks = wait(&rules, &mut plank, 6);
    assert_eq!(on(&rules, &plank), ["cinder"]);
    // At 2, 3, 4 and 5 s; at 6 s it is over.
    assert_eq!(ticks.iter().filter(|t| !t.gives_off.is_empty()).count(), 4);
    assert_eq!(ticks.iter().position(|t| !t.gives_off.is_empty()), Some(7));
    assert!(!rules.meet(&mut plank, &tags(&[HEAT])), "a cinder does not burn");
    wait(&rules, &mut plank, 100);
    assert_eq!(on(&rules, &plank), ["cinder"]);
    assert!(!rules.is_busy(&plank), "a state for good asks for no ticks");
}

#[test]
fn heat_dries_damp_fuel_first() {
    let rules = rules();
    let mut plank = thing(&rules, &["fuel.wood"]);
    rules.meet(&mut plank, &tags(&[WATER]));
    assert_eq!(on(&rules, &plank), ["damp"]);
    assert!(rules.meet(&mut plank, &tags(&[HEAT])));
    assert_eq!(on(&rules, &plank), Vec::<String>::new());
    rules.meet(&mut plank, &tags(&[HEAT]));
    assert_eq!(on(&rules, &plank), ["glowing"]);
    rules.meet(&mut plank, &tags(&[WATER]));
    assert_eq!(on(&rules, &plank), ["damp"], "water puts it out");
}

#[test]
fn a_pond_is_back_as_soon_as_nothing_else_runs() {
    let rules = rules();
    let mut pond = thing(&rules, &["place.ground", "state.damp.deep"]);
    assert_eq!(on(&rules, &pond), ["pond"]);
    assert!(wait(&rules, &mut pond, 60).iter().any(|t| !t.gives_off.is_empty()));
    rules.meet(&mut pond, &tags(&[COLD]));
    assert_eq!(on(&rules, &pond), ["glazed"]);
    assert!((rules.grip(&pond) - 0.2).abs() < f32::EPSILON);
    wait(&rules, &mut pond, 3);
    assert_eq!(on(&rules, &pond), ["pond"], "it leaves damp: the pond is damp");
    assert!((rules.grip(&pond) - 1.0).abs() < f32::EPSILON);
    assert!(!rules.meet(&mut pond, &tags(&[HEAT])), "dried for no time at all");
    assert_eq!(on(&rules, &pond), ["pond"]);
    rules.meet(&mut pond, &tags(&[COLD]));
    rules.meet(&mut pond, &tags(&[HEAT]));
    assert_eq!(on(&rules, &pond), ["pond"]);
}

#[test]
fn a_character_gets_its_pulse_at_once_and_then_by_the_clock() {
    let rules = rules();
    let mut body = thing(&rules, &["body.small"]);
    rules.meet(&mut body, &tags(&[COLD]));
    let ticks = wait(&rules, &mut body, 3);
    let at: Vec<usize> = ticks.iter().enumerate().filter(|(_, t)| !t.pulses.is_empty()).map(|(i, _)| i).collect();
    assert_eq!(at, [0, 4, 8]);
    assert!(body.is_bare());
}

/// Every order of the reactions' records does the same to every carrier.
#[test]
fn the_order_of_the_records_does_not_matter() {
    let run = |order: &[&str]| {
        let (rules, issues) = built(&[&format!("[{}]", order.join(",")), STATES]);
        assert_eq!(issues, Vec::<String>::new());
        let mut seen = Vec::new();
        for own in [&["fuel.wood", "body"][..], &["place.ground", "state.damp.deep"]] {
            let mut carrier = thing(&rules, own);
            for arrives in [&[HEAT][..], &[WATER, COLD], &[COLD], &[HEAT, COLD], &[HEAT, WATER], &[HEAT], &[HEAT, WATER, COLD]] {
                rules.meet(&mut carrier, &tags(arrives));
                seen.push(on(&rules, &carrier));
            }
        }
        seen
    };
    let forward = run(&REACTIONS);
    let mut order = REACTIONS;
    for _ in 0..order.len() {
        order.rotate_left(1);
        assert_eq!(run(&order), forward);
    }
    order.reverse();
    assert_eq!(run(&order), forward);
}

#[test]
fn two_neighbours_do_not_keep_each_other_alight() {
    let rules = rules();
    let mut row = [thing(&rules, &["fuel"]), thing(&rules, &["fuel"])];
    rules.meet(&mut row[0], &tags(&[HEAT]));
    let mut caught = 0;
    for _ in 0..200 {
        for i in 0..row.len() {
            for state in rules.tick(&mut row[i], 0.25).gives_off {
                let off = rules.state(state).gives_off.clone().unwrap();
                caught += u32::from(rules.meet(&mut row[1 - i], &off.tags));
            }
        }
    }
    assert_eq!(caught, 1);
    assert!(row.iter().all(|r| on(&rules, r) == ["cinder"]));
}

#[test]
fn a_bad_record_is_named_and_left_out() {
    let bad = |kind: &str, value: &str| {
        let text = format!("[define(kind: \"sf.effects.{kind}\", id: \"zz_odd\", value: ({value}))]");
        let (rules, issues) = built(&[STATES, &format!("[{}]", REACTIONS.join(",")), &text]);
        assert_eq!(rules, self::rules(), "the rest stays");
        assert_eq!(issues.len(), 1, "{issues:?}");
        issues[0].clone()
    };
    let odd = "tag: \"state.odd\"";
    for (value, said) in [
        (format!("{odd}, lasts_s: -1.0"), "lasts_s: must be 0 or more, not -1"),
        (format!("{odd}, grip: 0.0"), "grip: must be over 0 and up to 1, not 0"),
        (format!("{odd}, leaves: \"damp\""), "leaves: never comes, as the state lasts for good; give it `lasts_s`"),
        (format!("{odd}, lasts_s: 1.0, leaves: \"nowhere\""), "leaves: there is no state `nowhere`"),
        (format!("{odd}, pulse: (spell: \"nothing\", every_s: 1.0)"), "pulse: there is no spell `nothing`"),
        (format!("{odd}, gives_off: (tags: [\"x\"], every_s: 0.0)"), "gives_off: every_s: must be over 0, not 0"),
        ("tag: \"state.damp\"".to_owned(), "tag: state `damp` has `state.damp` already; give each state its own"),
    ] {
        assert_eq!(bad("state", &value), format!("sf.effects.state `zz_odd`: {said}"));
    }
    for (value, said) in [
        ("on: [], gives: \"damp\"", "on: names no tag, so nothing sets it off"),
        ("on: [\"x\"]", "takes nothing and gives nothing"),
        ("on: [\"x\"], takes: [\"state.lost\"]", "takes: no state has the tag `state.lost`"),
        ("on: [\"x\"], gives: \"nowhere\"", "gives: there is no state `nowhere`"),
    ] {
        assert_eq!(bad("reaction", value), format!("sf.effects.reaction `zz_odd`: {said}"));
    }
}

#[test]
fn a_state_that_is_left_out_takes_along_who_leaves_it() {
    let (rules, issues) = built(&[r#"[
      define(kind: "sf.effects.state", id: "one", value: (tag: "state.one", lasts_s: 1.0, leaves: "two")),
      define(kind: "sf.effects.state", id: "two", value: (tag: "state.two", lasts_s: 1.0, leaves: "three")),
      define(kind: "sf.effects.state", id: "three", value: (tag: "state.three", grip: 7.0)),
    ]"#]);
    assert_eq!(rules, WorldRules::default());
    assert_eq!(issues.len(), 3, "{issues:?}");
}

#[test]
fn a_state_wears_its_thing_down_from_its_first_turn_on_and_a_host_can_set_it() {
    let mut db = RecordDb::new();
    register_kinds(&mut db).unwrap();
    let source = db.add_source("test", &[]);
    let text = r#"[
      define(kind: "sf.effects.state", id: "rust", value: (tag: "state.rust", harms: Some((amount: 1.0, every_s: 0.5, kind: "rust")), lamp: ["zz.lamp"])),
      define(kind: "sf.effects.state", id: "bad_a", value: (tag: "state.a", harms: Some((amount: 1.0, every_s: 0.0, kind: "rust")))),
      define(kind: "sf.effects.state", id: "bad_b", value: (tag: "state.b", spills: Some((tags: [])))),
    ]"#;
    assert_eq!(apply_record_file(&mut db, source, text, RecordFormat::Ron).unwrap().errors, []);
    let (rules, issues) = WorldRules::build(&db, |_| true);
    assert_eq!(issues.len(), 2, "{issues:?}");
    let own = [Tag::new("zz.lamp.oil")];
    let rust = rules.lamp_of(&own).expect("a narrower tag is a lamp too");
    let mut thing = rules.carrier(&own);
    assert!(rules.set(&mut thing, rust, true) && !rules.set(&mut thing, rust, true));
    let due: Vec<bool> = (0..4).map(|_| !rules.tick(&mut thing, 0.25).harms.is_empty()).collect();
    assert_eq!(due, [false, true, false, true]);
    assert!(rules.is_busy(&thing) && rules.set(&mut thing, rust, false) && !rules.is_busy(&thing));
}
