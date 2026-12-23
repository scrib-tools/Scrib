//! Tags, `Mark` and `needs` (magic.md "Tags", "Conditions").

use smallvec::smallvec;

use crate::tests_lab::{FOE, LIFE, Lab, ME, inflict, stats};
use crate::*;

fn tag(t: &str) -> Tag {
    Tag::new(t)
}

fn texts(all: &[&str]) -> Vec<String> {
    all.iter().map(|&t| t.to_owned()).collect()
}

fn entry(effect: &str, duration: f32) -> EffectEntry {
    EffectEntry { effect: effect.into(), arg: None, range: Range::OnSelf, area: 0.0, duration, magnitude: (0.0, 0.0) }
}

/// `soak` wets for a tenth of a second; `chill` freezes who is wet and hurt, from a caster who carries `gift`.
fn lab() -> Lab {
    let mut soak = EffectDef::new("soak", Archetype::Mark);
    soak.grants.push(tag("state.wet"));
    let mut chill = EffectDef::new("chill", Archetype::Mark);
    chill.grants.push(tag("state.frozen"));
    chill.needs = Conditions::parse(&texts(&["target.tag.state.wet present", "target.stat.life.pct < 50 and caster.tag.gift = 1"]), Some(&stats())).unwrap();
    let source = |id: &str, seconds| SourceDef::new(id, SourceClass::Cast, smallvec![entry(id, seconds)]);
    Lab::new(EffectTable::new(vec![soak, chill]).unwrap(), SourceTable::new(vec![source("soak", 0.1), source("chill", 5.0)]).unwrap())
}

#[test]
fn a_tag_covers_itself_and_what_lies_under_it() {
    assert!(tag("element").covers(&tag("Element.Fire")) && tag("element.fire").covers(&tag("element.fire")));
    assert!(!tag("element").covers(&tag("elemental")) && !tag("element.fire").covers(&tag("element")));
}

#[test]
fn a_running_mark_grants_its_tags_and_no_longer() {
    let mut lab = lab();
    lab.run(FOE, &[inflict(&lab.sources, "soak", ME)]);
    let wet = |lab: &Lab, t: &str| lab.beings[&FOE].set.has_tag(&lab.defs, &tag(t));
    assert!(wet(&lab, "state.wet") && wet(&lab, "state") && !wet(&lab, "state.frozen"));
    for _ in 0..5 {
        lab.step();
    }
    assert!(wet(&lab, "state.wet"), "0.1 s are 6 ticks");
    lab.step();
    assert!(!wet(&lab, "state.wet") && lab.beings[&FOE].set.is_empty());
    assert_eq!((lab.now(FOE, LIFE), lab.requests.len()), (100.0, 0), "a mark does nothing itself");
}

#[test]
fn needs_ask_about_both_sides_and_reject_by_name() {
    let mut lab = lab();
    let chill = [inflict(&lab.sources, "chill", ME)];
    let soak = [inflict(&lab.sources, "soak", ME)];
    let frozen = |lab: &Lab| lab.beings[&FOE].set.has_tag(&lab.defs, &tag("state.frozen"));
    lab.run(FOE, &soak);
    lab.beings.get_mut(&ME).unwrap().tags = vec![tag("gift.old")];
    lab.run(FOE, &chill);
    assert!(!frozen(&lab), "not hurt");
    lab.hurt(FOE, 51.0);
    lab.beings.get_mut(&ME).unwrap().tags.clear();
    lab.run(FOE, &chill);
    assert!(!frozen(&lab), "the caster has no gift");
    let rejected = lab.events.iter().filter(|e| matches!(e, EffectEvent::Rejected { reason: Rejection::Needs, effect, .. } if effect.as_str() == "chill"));
    assert_eq!(rejected.count(), 2);
    lab.beings.get_mut(&ME).unwrap().tags = vec![tag("gift.old")];
    lab.run(FOE, &chill);
    assert!(frozen(&lab));
    lab.run(ME, &chill);
    assert!(!lab.beings[&ME].set.has_tag(&lab.defs, &tag("state")), "cast on oneself both sides are one: dry");
}

#[test]
fn who_is_silenced_casts_nothing() {
    let mut lab = lab();
    let cast = |id: &str| EffectOp::Cast { source: id.into(), target: None, rolls: RollSeed(1) };
    lab.run(ME, &[EffectOp::Learn { source: "soak".into() }]);
    lab.beings.get_mut(&ME).unwrap().tags = vec![tag(SILENCED)];
    lab.run(ME, &[cast("soak")]);
    assert!(matches!(lab.events.last(), Some(EffectEvent::CastFailed { reason: CastFailReason::Silenced, .. })));
    lab.beings.get_mut(&ME).unwrap().tags.clear();
    lab.run(ME, &[cast("soak")]);
    assert!(lab.beings[&ME].set.has_tag(&lab.defs, &tag("state.wet")));
}

#[test]
fn a_condition_that_cannot_be_read_says_which_and_why() {
    let bad = |t: &str| Conditions::parse(&texts(&["self.tag.a present", t]), Some(&stats())).unwrap_err();
    assert_eq!(bad("self.stat.life <"), "[1] `self.stat.life <`: malformed condition");
    assert_eq!(bad("world.hour > 3"), "[1] `world.hour > 3`: nobody answers `world.hour`");
    assert_eq!(bad("moon.full present"), "[1] `moon.full present`: nobody answers `moon.full`");
    assert_eq!(bad("target.stat.lief < 5"), "[1] `target.stat.lief < 5`: there is no stat `lief`");
    let read = Conditions::parse(&texts(&["event.amount >= 5 or event.distance_m < @self.stat.power"]), Some(&stats())).unwrap();
    assert!(read.hold(&MagicFacts { amount: Some(5.0), ..MagicFacts::default() }) && !read.hold(&MagicFacts::default()));
    assert!(Conditions::default().is_always() && Conditions::default().hold(&MagicFacts::default()));
}
