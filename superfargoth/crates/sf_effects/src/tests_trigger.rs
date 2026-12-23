//! Triggers (magic.md "Triggers"): what fires them, on whom, how often, and what ends a chain.

use sf_records::RecordId;

use crate::tests_lab::{FOE, Lab, ME, inflict};
use crate::tests_words::{CONTENT, built};
use crate::*;

/// The lab with the spec's content and `more`.
fn lab(more: &str) -> Lab {
    let (t, issues) = built(&[CONTENT, &format!("[{more}]")], &Limits::default());
    assert_eq!(issues, Vec::<String>::new());
    Lab::new(EffectTable::new(t.effects).unwrap(), SourceTable::new(t.sources).unwrap())
}

/// A spell on oneself whose mark answers `on` with a touch of flame.
fn ward(on: &str) -> String {
    format!(
        r#"define(kind: "sf.effects.word", id: "answer", value: (word: Then(effect: "lab_ward", duration_s: 20.0, {on}))),
        define(kind: "sf.effects.spell", id: "x", value: (words: ["self", "answer", "touch", "flame"])),"#
    )
}

fn happened(on: When, carrier: ActorRef, other: ActorRef) -> TriggerFact {
    TriggerFact { on, carrier, other: Some(other), source: None, amount: Some(12.0), distance_m: Some(2.0), depth: 0 }
}

/// `spell` lands on oneself.
fn start(lab: &mut Lab, spell: &str) {
    let op = inflict(&lab.sources, spell, ME);
    lab.run(ME, &[op]);
}

/// A touch of flame that lands on somebody and then releases `then` there.
fn chain(id: &str, then: &str, cooldown: u32) -> SourceDef {
    let entry = EffectEntry { effect: EffectKey::new("lab_burn"), arg: None, range: Range::Touch, area: 0.0, duration: 0.0, magnitude: (1.0, 1.0) };
    let when = Conditions::default();
    let trigger = Trigger { on: When::Lands, while_running: None, when, chance: 1.0, cooldown, to: Toward::Other, then: then.into() };
    SourceDef { triggers: vec![trigger], ..SourceDef::new(id, SourceClass::Cast, [entry].into_iter().collect()) }
}

#[test]
fn struck_answers_the_attacker_once_per_cooldown_until_the_ward_ran_out() {
    let mut lab = lab("");
    start(&mut lab, "ember_ward");
    let warded = |lab: &Lab| lab.beings[&ME].set.has_tag(&lab.defs, &Tag::new("state.warded"));
    for t in 0..1300 {
        assert_eq!(warded(&lab), t < 1200, "tick {t}");
        if t > 0 {
            lab.facts.push(happened(When::Struck, ME, FOE));
        }
        lab.turn();
    }
    // A blow on tick 1 is answered on 2 and lands on 3; then every 30 ticks, the last for the blow of 1171.
    let expected: Vec<u32> = (0..40).map(|n| 3 + 30 * n).collect();
    assert_eq!(lab.landed(FOE, "lab_burn"), expected);
    assert_eq!(lab.landed(ME, "lab_burn"), []);
}

#[test]
fn strikes_answer_on_whom_the_carrier_struck_and_nobody_else_answers() {
    let mut lab = lab(&ward("on: Strikes, to: Other"));
    start(&mut lab, "x");
    lab.facts = vec![happened(When::Struck, ME, FOE), happened(When::Strikes, FOE, ME), happened(When::Strikes, ME, FOE)];
    (0..4).for_each(|_| lab.turn());
    assert_eq!((lab.landed(FOE, "lab_burn").len(), lab.landed(ME, "lab_burn").len()), (1, 0));
    // Nobody struck: there is no `Other` to answer.
    lab.facts = vec![TriggerFact { other: None, ..happened(When::Strikes, ME, FOE) }];
    (0..4).for_each(|_| lab.turn());
    assert_eq!(lab.landed(FOE, "lab_burn").len(), 1);
}

#[test]
fn a_trigger_asks_its_conditions_and_its_chance() {
    let hits = |on: &str, fact: TriggerFact| {
        let mut lab = lab(&ward(on));
        lab.beings.get_mut(&FOE).unwrap().tags.push(Tag::new("made.of.straw"));
        start(&mut lab, "x");
        for _ in 0..200 {
            lab.facts.push(fact.clone());
            lab.turn();
        }
        lab.landed(FOE, "lab_burn").len()
    };
    let blow = || happened(When::Struck, ME, FOE);
    // The last blows are still on their way.
    assert_eq!(hits("on: Struck, to: Other", blow()), 198);
    assert_eq!(hits("on: Struck, to: Other, chance: 0.0", blow()), 0);
    let half = hits("on: Struck, to: Other, chance: 0.5", blow());
    assert!((70..130).contains(&half), "{half}");
    let asks = r#"on: Struck, to: Other, when: ["event.amount > 10", "event.distance_m < 3", "target.tag.made.of present", "self.tag.state.warded present", "caster.stat.life.pct > 50"]"#;
    assert_eq!(hits(asks, blow()), 198);
    assert_eq!(hits(asks, TriggerFact { amount: Some(9.0), ..blow() }), 0);
    assert_eq!(hits(r#"on: Struck, to: Other, when: ["self.tag.made present"]"#, blow()), 0);
}

#[test]
fn every_counts_from_the_landing() {
    let more = r#"define(kind: "sf.effects.word", id: "beat", value: (word: Then(effect: "lab_ward", duration_s: 2.0, on: Every(0.5), to: Me))),
        define(kind: "sf.effects.spell", id: "x", value: (words: ["self", "beat", "self", "flame"])),"#;
    let mut lab = lab(more);
    lab.tick = 7;
    start(&mut lab, "x");
    (0..200).for_each(|_| lab.turn());
    // Due half a second after the landing and each half second on, landing the tick after; at two seconds the mark is gone.
    assert_eq!(lab.landed(ME, "lab_burn"), [38, 68, 98]);
    assert!(lab.sources.has_every() && !SourceTable::default().has_every());
}

#[test]
fn a_chain_ends_at_the_deepest_release() {
    let landings = |max_depth: u8| {
        let mut lab = lab("");
        lab.sources = SourceTable::new(vec![chain("echo", "echo", 0)]).unwrap();
        lab.limits.max_depth = max_depth;
        let op = inflict(&lab.sources, "echo", ME);
        lab.queue.push((FOE, op));
        (0..40).for_each(|_| lab.turn());
        lab.landed(FOE, "lab_burn")
    };
    assert_eq!(landings(0), [0]);
    assert_eq!(landings(1), [0, 2]);
    assert_eq!(landings(TriggerLimits::default().max_depth), [0, 2, 4, 6]);
}

#[test]
fn a_full_tick_drops_the_rest_and_counts_them() {
    let mut lab = lab(&ward("on: Struck, to: Other"));
    lab.limits.max_per_tick = 2;
    start(&mut lab, "x");
    lab.facts = vec![happened(When::Struck, ME, FOE); 5];
    (0..4).for_each(|_| lab.turn());
    assert_eq!((lab.landed(FOE, "lab_burn").len(), lab.dropped), (2, 3));
}

#[test]
fn a_ring_needs_a_cooldown_somewhere() {
    let refused = |mut sources: Vec<SourceDef>| {
        let issues: Vec<String> = refuse_rings(&mut sources).iter().map(ToString::to_string).collect();
        (issues, sources.iter().map(|s| s.id.as_str().to_owned()).collect::<Vec<_>>())
    };
    let ring = |cooldown| vec![chain("a", "b", 0), chain("b", "c", 0), chain("c", "a", cooldown), chain("self", "self", 0), chain("lead", "a", 0), chain("end", "gone", 0)];
    let (issues, left) = refused(ring(0));
    assert_eq!(issues, [
        "sf.effects.spell `a`: releases itself through `b`, `c`; one of them needs a cooldown_s",
        "sf.effects.spell `b`: releases itself through `c`, `a`; one of them needs a cooldown_s",
        "sf.effects.spell `c`: releases itself through `a`, `b`; one of them needs a cooldown_s",
        "sf.effects.spell `self`: releases itself; its trigger needs a cooldown_s",
    ]);
    assert_eq!(left, ["lead", "end"]);
    let (issues, left) = refused(ring(1));
    assert_eq!((issues.len(), left.len()), (1, 5));
}

#[test]
fn what_flies_is_aimed_at_the_other_party_and_what_is_gone_releases_nothing() {
    let more = ward("on: Struck, to: Other").replace(r#""touch""#, r#""bolt""#);
    let mut lab = lab(&more);
    start(&mut lab, "x");
    lab.facts = vec![happened(When::Struck, ME, FOE)];
    lab.ask_triggers();
    let (who, op) = lab.queue.remove(0);
    lab.run(who, std::slice::from_ref(&op));
    let [EffectRequest::Launch(d)] = lab.requests.as_slice() else { panic!("{:?}", lab.requests) };
    assert_eq!((d.caster, d.aim, d.depth, d.source.record.as_str()), (ME, Some(FOE), 1, "x/then"));
    // A cast's flies where its caster looks.
    lab.requests.clear();
    let dart = RecordId::new("ember_dart");
    lab.run(ME, &[EffectOp::Learn { source: dart.clone() }, EffectOp::Cast { source: dart, target: Some(FOE), rolls: RollSeed(1) }]);
    assert!(matches!(lab.requests.as_slice(), [EffectRequest::Launch(d)] if d.aim.is_none() && d.depth == 0));

    let left = lab.sources.defs().iter().filter(|s| s.id.as_str() != "x/then").cloned().collect();
    lab.sources = SourceTable::new(left).unwrap();
    lab.facts = vec![happened(When::Struck, ME, FOE)];
    lab.ask_triggers();
    assert!(lab.queue.is_empty());
    lab.run(ME, &[op]);
    assert!(matches!(lab.events.last(), Some(EffectEvent::BookRejected { reason: BookRejection::UnknownSource, .. })));
}

#[test]
fn a_landing_reports_itself_once_and_only_when_it_did_something() {
    let mut lab = lab(r#"define(kind: "sf.effects.effect", id: "lab_ward", value: (does: Mark, needs: ["target.tag.never present"])),"#);
    let dart = inflict(&lab.sources, "ember_dart", ME);
    lab.run(FOE, &[dart]);
    let [fact] = lab.facts.as_slice() else { panic!("{:?}", lab.facts) };
    assert_eq!((fact.on, fact.carrier, fact.other, fact.depth), (When::Lands, ME, Some(FOE), 0));
    assert_eq!(fact.source.as_ref().map(|s| s.record.as_str()), Some("ember_dart"));
    assert!(fact.amount.is_some_and(|a| (8.0..12.0).contains(&a)));
    lab.facts.clear();
    start(&mut lab, "ember_ward");
    assert_eq!(lab.facts, []);
}

#[test]
fn the_same_ticks_release_the_same_bytes() {
    let bytes = || {
        let mut lab = lab(&ward("on: Struck, to: Other, chance: 0.5"));
        start(&mut lab, "x");
        for _ in 0..60 {
            lab.facts.extend([happened(When::Struck, ME, FOE), happened(When::Struck, ME, FOE)]);
            lab.turn();
        }
        postcard::to_allocvec(&(lab.events, lab.queue)).unwrap()
    };
    assert_eq!(bytes(), bytes());
}

/// A mark of 30 s with a beat of 20 s, saved at 19 s and loaded by a game that has just started, beats once, a second later.
#[test]
fn a_beat_goes_on_over_a_load_and_a_restart() {
    let more = r#"define(kind: "sf.effects.word", id: "beat", value: (word: Then(effect: "lab_ward", duration_s: 30.0, on: Every(20.0), to: Me))),
        define(kind: "sf.effects.spell", id: "x", value: (words: ["self", "beat", "self", "flame"])),"#;
    let mut before = lab(more);
    before.tick = 5000;
    start(&mut before, "x");
    (0..19 * 60).for_each(|_| before.turn());
    let me = &before.beings[&ME];
    let mut saved = postcard::to_allocvec(&EffectsSave::capture(&me.set, &me.book, before.tick)).unwrap();
    for _ in 0..2 {
        let mut after = lab(more);
        let save: EffectsSave = postcard::from_bytes(&saved).unwrap();
        let (set, book, report) = save.restore(&after.defs, &after.sources, after.tick, &mut EffectIdAlloc::default());
        assert!(report.is_empty());
        // Saved again at once, the age is still the same.
        saved = postcard::to_allocvec(&EffectsSave::capture(&set, &book, after.tick)).unwrap();
        after.beings.get_mut(&ME).unwrap().set = set;
        (0..20 * 60).for_each(|_| after.turn());
        assert_eq!(after.landed(ME, "lab_burn"), [61]);
    }
}

/// The dead neither answer a blow nor beat; what they cast before still lands and releases.
#[test]
fn the_dead_answer_nothing_but_what_they_cast_lands() {
    let more = r#"define(kind: "sf.effects.word", id: "beat", value: (word: Then(effect: "lab_ward", duration_s: 9.0, on: Every(0.5), to: Me))),
        define(kind: "sf.effects.spell", id: "x", value: (words: ["self", "beat", "self", "flame"])),"#;
    let mut lab = lab(more);
    lab.sources = SourceTable::new(lab.sources.defs().iter().cloned().chain([chain("echo", "answer", 0), chain("answer", "none", 0)]).collect()).unwrap();
    start(&mut lab, "x");
    start(&mut lab, "ember_ward");
    lab.hurt(ME, 150.0);
    lab.facts = vec![happened(When::Struck, ME, FOE)];
    (0..60).for_each(|_| lab.turn());
    assert_eq!((lab.landed(FOE, "lab_burn").len(), lab.landed(ME, "lab_burn").len()), (0, 0));
    let echo = inflict(&lab.sources, "echo", ME);
    lab.queue.push((FOE, echo));
    (0..4).for_each(|_| lab.turn());
    assert_eq!(lab.landed(FOE, "lab_burn").len(), 2);
}
