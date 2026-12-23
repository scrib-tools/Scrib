//! `IN34` core: link records from files, what a bad entry costs, and what waits for an absent target.

use sf_records::{RecordDb, RecordFormat, apply_record_file};

use crate::TagId;
use crate::data::{DataIssue, VerbData, Vocabulary, register_kinds};
use crate::link::{Links, PendingLink, PendingLinks};

fn load(text: &str) -> (Links, Vec<DataIssue>) {
    let mut db = RecordDb::new();
    register_kinds(&mut db).expect("kinds");
    let source = db.add_source("mod_0", &[]);
    let done = apply_record_file(&mut db, source, text, RecordFormat::Ron).expect("parses");
    assert!(done.errors.is_empty(), "{:?}", done.errors);
    let mut v = Vocabulary::default();
    for verb in ["heave", "lift"] {
        v.add_verb(verb, VerbData::default());
    }
    Links::from_db(&db, &v)
}

#[test]
fn a_link_names_its_objects_and_pairs_verbs() {
    let (links, issues) = load(r#"[
        define(kind: "sf.interact.link", id: "hatch", value: (from: "yard/crank", to: ["yard/hatch", "yard/hatch"], runs: { "heave": "lift" })),
        define(kind: "sf.interact.link", id: "typo", value: (from: "a", to: ["", "b"], runs: { "heave": "lift", "haeve": "lift" })),
        define(kind: "sf.interact.link", id: "nowhere", value: (from: "a", runs: { "heave": "lift" })),
        define(kind: "sf.interact.link", id: "no_verb", value: (from: "a", to: ["b"], runs: { "heave": "lfit" })),
    ]"#);
    let of = |id: &str| links.iter().find(|l| l.id.as_str() == id);
    let hatch = of("hatch").expect("valid");
    assert_eq!((hatch.from.as_str(), hatch.to.as_slice()), ("yard/crank", &["yard/hatch".to_owned()][..]));
    assert_eq!((hatch.follows(TagId::of("heave")), hatch.follows(TagId::of("lift"))), (Some(TagId::of("lift")), None));
    assert_eq!(of("typo").expect("the rest applies").to, ["b"]);
    assert!(of("nowhere").is_none() && of("no_verb").is_none());
    let mut found: Vec<_> = issues.iter().map(|i| (i.record.as_str(), i.field.as_str(), i.source.as_deref())).collect();
    found.sort_unstable();
    let from = Some("mod_0");
    assert_eq!(found, [("no_verb", "runs", from), ("no_verb", "runs.heave", from), ("nowhere", "to", from), ("typo", "runs.haeve", from), ("typo", "to.0", from)]);
}

#[test]
fn an_absent_target_owes_each_links_last_verb_and_the_save_keeps_it() {
    let p = |link: &str, verb: &str, actor| PendingLink { link: TagId::of(link), verb: TagId::of(verb), actor };
    let mut owed = PendingLinks::default();
    assert!(owed.to_bytes().is_empty());
    owed.push(p("crank", "lift", 1));
    owed.push(p("button", "lift", u128::MAX - 3));
    owed.push(p("crank", "heave", 2));
    let mut back = PendingLinks::from_bytes(&owed.to_bytes());
    assert_eq!(back, owed);
    assert_eq!([back.pop(), back.pop(), back.pop()], [Some(p("button", "lift", u128::MAX - 3)), Some(p("crank", "heave", 2)), None]);
    let bytes = owed.to_bytes();
    for bad in [&[][..], &[9, 0], &bytes[..bytes.len() - 1]] {
        assert!(PendingLinks::from_bytes(bad).is_empty());
    }
}
