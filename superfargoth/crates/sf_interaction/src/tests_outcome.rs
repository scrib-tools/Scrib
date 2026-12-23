//! `IN49a` core: outcome records from files into [`Outcomes`]: which one answers on which object, what a bad entry
//! costs, and the text key behind a refusal's reason.

use sf_records::{RecordDb, RecordFormat, RecordId, SourceId, apply_record_file};

use crate::data::{DataIssue, ObjectFacts, Problem, VerbData, Vocabulary, register_kinds};
use crate::outcome::{HoldEnd, NOISE_USE, NoiseMade, Outcomes};
use crate::{LIT, TagId, Ttl};

fn vocab() -> Vocabulary {
    let mut v = Vocabulary::default();
    v.add_verb("hum", VerbData::default());
    v.add_verb("twist", VerbData::default());
    v.tags.extend(["lit", "holding.fork", "bolted"].map(str::to_owned));
    v.owned.insert(TagId::of("bolted"));
    v
}

fn load(files: &[&str]) -> (Outcomes, Vec<DataIssue>) {
    let mut db = RecordDb::new();
    register_kinds(&mut db).expect("kinds");
    let mut sources: Vec<SourceId> = Vec::new();
    for (i, text) in files.iter().enumerate() {
        let source = db.add_source(format!("mod_{i}"), &sources);
        sources.push(source);
        let done = apply_record_file(&mut db, source, text, RecordFormat::Ron).expect("parses");
        assert!(done.errors.is_empty(), "{:?}", done.errors);
    }
    let mut v = vocab();
    v.add_records(&db);
    Outcomes::from_db(&db, &v)
}

fn facts(record: &str, model: Option<&str>, class: &str) -> ObjectFacts {
    ObjectFacts { record: RecordId::new(record), model: model.map(str::to_owned), class: TagId::of(class) }
}

#[test]
fn the_most_specific_outcome_of_the_verb_answers() {
    let (o, issues) = load(&[r#"[
        define(kind: "sf.interact.def", id: "gongs", value: (verbs: { "hum": () })),
        define(kind: "sf.interact.outcome", id: "all", value: (verb: "hum", say: "a")),
        define(kind: "sf.interact.outcome", id: "class", value: (verb: "hum", match: (class: "brass"), say: "a")),
        define(kind: "sf.interact.outcome", id: "short", value: (verb: "hum", match: (prefix: "go"), say: "a")),
        define(kind: "sf.interact.outcome", id: "long", value: (verb: "hum", match: (prefix: "gong_"), say: "a")),
        define(kind: "sf.interact.outcome", id: "model", value: (verb: "hum", match: (model: "G/Big.mesh"), say: "a")),
        define(kind: "sf.interact.outcome", id: "layer", value: (verb: "hum", def: "gongs", say: "a")),
        define(kind: "sf.interact.outcome", id: "one", value: (verb: "hum", match: (record: "Gong_7"), say: "a")),
        define(kind: "sf.interact.outcome", id: "other", value: (verb: "twist", match: (record: "gong_7"), say: "a")),
    ]"#]);
    assert!(issues.is_empty(), "{issues:?}");
    let gongs = [RecordId::new("gongs")];
    let hum = |f: ObjectFacts, layers: &[RecordId]| o.resolve(TagId::of("hum"), &f, layers).map(|o| o.id.as_str().to_owned());
    let big = Some("g/BIG.mesh");
    assert_eq!(hum(facts("gong_7", big, "brass"), &gongs).as_deref(), Some("one"));
    assert_eq!(hum(facts("gong_8", big, "brass"), &gongs).as_deref(), Some("layer"));
    assert_eq!(hum(facts("gong_8", big, "brass"), &[]).as_deref(), Some("model"));
    assert_eq!(hum(facts("gong_8", None, "brass"), &[]).as_deref(), Some("long"));
    assert_eq!(hum(facts("gourd", None, "brass"), &[]).as_deref(), Some("short"));
    assert_eq!(hum(facts("bell", None, "brass"), &[]).as_deref(), Some("class"));
    assert_eq!(hum(facts("bell", None, "wood"), &[]).as_deref(), Some("all"));
    assert_eq!(o.resolve(TagId::of("twist"), &facts("bell", None, "brass"), &[]), None, "no outcome for the verb here");
}

#[test]
fn the_later_mod_wins_an_equal_match() {
    let a = r#"[define(kind: "sf.interact.outcome", id: "z", value: (verb: "hum", match: (prefix: "gong"), say: "a"))]"#;
    let b = r#"[define(kind: "sf.interact.outcome", id: "a", value: (verb: "hum", match: (prefix: "gong"), say: "b"))]"#;
    for (files, want) in [([a, b], "a"), ([b, a], "z")] {
        let (o, _) = load(&files);
        assert_eq!(o.resolve(TagId::of("hum"), &facts("gong_1", None, ""), &[]).expect("matches").id.as_str(), want);
    }
}

#[test]
fn every_field_compiles_and_a_reason_gives_its_text_back() {
    let (o, issues) = load(&[r#"[
        define(kind: "sf.interact.outcome", id: "full", value: (
            verb: "hum",
            needs: [(tags: (all: ["holding.fork"], none: ["tired"]), say: "gong-no-fork")],
            adds: { "tired": Secs(4.0), "warm": UntilRemoved }, removes: ["cold"],
            noise: (reach_m: 30.0),
            say: "gong-hum", sound: "gong/low", clip: "strike", effect: "dust", opens: "tuning",
            gives: { "flake.gold": 2 }, takes: { "chalk": 1 }, stats: { "calm": -1.5 },
        )),
        define(kind: "sf.interact.outcome", id: "chill", value: (verb: "twist", adds: { "cold": UntilRemoved })),
    ]"#]);
    assert!(issues.is_empty(), "{issues:?}");
    let full = o.get(&RecordId::new("full")).expect("valid");
    assert_eq!(full.adds, [(TagId::of("tired"), Ttl::Secs(4.0)), (TagId::of("warm"), Ttl::UntilRemoved)]);
    assert_eq!(full.removes, [TagId::of("cold")]);
    assert_eq!(full.noise, Some(NoiseMade { reach_m: 30.0, kind: NOISE_USE, reveals_maker: true }));
    assert_eq!((full.host.gives.as_slice(), full.host.takes.as_slice()), (&[("flake.gold".to_owned(), 2)][..], &[("chalk".to_owned(), 1)][..]));
    assert_eq!((full.host.stats.as_slice(), full.host.opens.as_deref()), (&[("calm".to_owned(), -1.5)][..], Some("tuning")));

    let fork = TagId::of("holding.fork");
    assert_eq!(full.refusal(&[fork]), None);
    let refused = full.refusal(&[fork, TagId::of("tired")]).expect("tired");
    assert_eq!(o.reason_text(refused.reason), Some("gong-no-fork"));
    assert_eq!(o.reason_text(LIT), None, "another gate's reason has no text here");
}

/// `(kind, field)` of `text`'s issues and whether the outcome `x` survived.
fn judged(text: &str) -> (Vec<(Problem, String)>, bool) {
    let (o, issues) = load(&[&format!(r#"[define(kind: "sf.interact.outcome", id: "x", value: ({text}))]"#)]);
    assert!(issues.iter().all(|i| i.record_kind == "sf.interact.outcome" && i.source.as_deref() == Some("mod_0")), "{issues:?}");
    (issues.into_iter().map(|i| (i.kind, i.field)).collect(), o.get(&RecordId::new("x")).is_some())
}

#[test]
fn a_bad_entry_is_one_issue_and_only_what_bounds_a_use_takes_the_record_with_it() {
    let kept = [
        (r#"verb: "hum", say: "a", noise: (reach_m: 0.0)"#, Problem::BadValue, "noise.reach_m"),
        (r#"verb: "hum", say: "a", gives: { "flake": 0 }"#, Problem::BadValue, "gives.flake"),
        (r#"verb: "hum", say: """#, Problem::BadValue, "say"),
    ];
    for (text, kind, field) in kept {
        assert_eq!(judged(text), (vec![(kind, field.to_owned())], true), "{text}");
    }
    let dropped = [
        (r#"verb: "hmu", say: "a""#, Problem::UnknownVerb, "verb"),
        (r#"verb: "hum", say: "a", needs: [(tags: (all: ["holding.frok"]), say: "b")]"#, Problem::UnknownTag, "needs.0.tags"),
        (r#"verb: "hum", say: "a", needs: [(tags: (all: ["lit"]), say: "")]"#, Problem::BadValue, "needs.0.say"),
        (r#"verb: "hum", say: "a", match: (class: "brass", record: "gong")"#, Problem::MatchKeys, "match"),
        (r#"verb: "hum", say: "a", match: (class: "brass"), def: "gongs""#, Problem::MatchKeys, "match"),
        (r#"verb: "hum", say: "a", def: "gnogs""#, Problem::MissingDef, "def"),
        (r#"verb: "hum", gives: { "flake": 1 }"#, Problem::Unnoticed, ""),
        // What bounds a use: without it the rest would give for nothing or without end.
        (r#"verb: "hum", say: "a", takes: { "flake": 0 }, gives: { "gem": 1 }"#, Problem::BadValue, "takes.flake"),
        (r#"verb: "hum", adds: { "warm": Secs(0.0) }, gives: { "gem": 1 }"#, Problem::BadValue, "adds.warm"),
        (r#"verb: "hum", adds: { "too.warm": UntilRemoved }"#, Problem::DottedKey, "adds.too.warm"),
        (r#"verb: "hum", adds: { "lit": UntilRemoved }"#, Problem::BadValue, "adds.lit"),
        (r#"verb: "hum", adds: { "burning": Secs(5.0) }"#, Problem::BadValue, "adds.burning"),
        (r#"verb: "hum", adds: { "charred": UntilRemoved }"#, Problem::BadValue, "adds.charred"),
        (r#"verb: "hum", say: "a", removes: ["wram"]"#, Problem::UnknownTag, "removes.0"),
        (r#"verb: "hum", say: "a", removes: ["bolted"]"#, Problem::BadValue, "removes.0"),
    ];
    for (text, kind, field) in dropped {
        assert_eq!(judged(text), (vec![(kind, field.to_owned())], false), "{text}");
    }
}

/// A use that goes on lasts as long as a state it adds: without one the record is dropped.
#[test]
fn a_held_use_needs_a_state_and_ends_by_all_three_unless_it_says_which() {
    let (o, issues) = load(&[r#"[
        define(kind: "sf.interact.outcome", id: "plain", value: (verb: "hum", adds: { "humming": UntilRemoved }, held: ())),
        define(kind: "sf.interact.outcome", id: "jump", value: (verb: "hum", adds: { "humming": Secs(9.0) }, held: (until: [Jump]))),
        define(kind: "sf.interact.outcome", id: "bare", value: (verb: "hum", say: "a", held: ())),
        define(kind: "sf.interact.outcome", id: "once", value: (verb: "hum", say: "a")),
    ]"#]);
    assert_eq!(issues.len(), 1, "{issues:?}");
    assert_eq!((issues[0].field.as_str(), &issues[0].kind), ("held", &Problem::BadValue));
    let until = |id: &str| o.get(&RecordId::new(id)).map(|o| o.held.as_ref().map(|h| h.until.clone()));
    assert_eq!(until("plain"), Some(Some(vec![HoldEnd::Move, HoldEnd::Jump, HoldEnd::Hit])));
    assert_eq!(until("jump"), Some(Some(vec![HoldEnd::Jump])));
    assert_eq!((until("bare"), until("once")), (None, Some(None)));
}
