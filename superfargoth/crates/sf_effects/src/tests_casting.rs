//! The casting clock (magic.md "Casting"): when each way of casting leaves, what breaks it, and what it costs.

// Exact float assertions are the point (CONTRIBUTING "Tests": logic and data are exact).
#![allow(clippy::float_cmp)]

use crate::tests_lab::{FOE, LIFE, Lab, ME, POWER, inflict};
use crate::tests_words::{CONTENT, built};
use crate::*;

const MORE: &str = r#"[
  define(kind: "sf.effects.effect", id: "hush", value: (does: Mark, grants: ["state.silenced"])),
  define(kind: "sf.effects.word", id: "hush", value: (word: Does(effect: "hush", duration_s: 0.1))),
  define(kind: "sf.effects.spell", id: "quiet", value: (words: ["touch", "hush"])),
  define(kind: "sf.effects.spell", id: "slow_dart", value: (words: ["bolt", "flame"], casting: WindUp(seconds: 1.0), cooldown_s: 2.0)),
  define(kind: "sf.effects.spell", id: "slow_breath", value: (words: ["self", "mend"], casting: Held(wind_up_s: 0.5, every_s: 0.5, longest_s: 1.2), cooldown_s: 2.0)),
  define(kind: "sf.effects.spell", id: "calm_breath", value: (words: ["self", "mend"], casting: Held(every_s: 0.5, longest_s: 8.0, breaks: Never))),
  define(kind: "sf.effects.spell", id: "dear_breath", value: (words: ["self", "mend"], casting: Held(every_s: 0.5, longest_s: 8.0), cost: 30.0)),
]"#;

const BLOW: CastInput = CastInput::Harmed { staggered: false, guarded: false };
const STAGGER: CastInput = CastInput::Harmed { staggered: true, guarded: false };
const GUARDED: CastInput = CastInput::Harmed { staggered: false, guarded: true };
const HARM: CastStep = CastStep::Broke(BrokenBy::Harm);

/// The lab where `ME` knows every spell.
fn lab() -> Lab {
    let (t, issues) = built(&[CONTENT, MORE], &Limits::default());
    assert_eq!(issues, Vec::<String>::new());
    let mut lab = Lab::new(EffectTable::new(t.effects).unwrap(), SourceTable::new(t.sources).unwrap());
    let learn: Vec<EffectOp> = lab.sources.defs().iter().map(|d| EffectOp::Learn { source: d.id.clone() }).collect();
    lab.run(ME, &learn);
    lab
}

fn press(spell: &str) -> CastInput {
    CastInput::Press(spell.into())
}

/// `ticks` ticks with `input` on theirs; the steps with the tick they came on.
fn play(lab: &mut Lab, ticks: u32, input: &[(u32, CastInput)]) -> Vec<(u32, CastStep)> {
    let mut steps = Vec::new();
    for _ in 0..ticks {
        let now: Vec<CastInput> = input.iter().filter(|(t, _)| *t == lab.tick).map(|(_, i)| i.clone()).collect();
        let tick = lab.tick;
        steps.extend(lab.cast(ME, &now).into_iter().map(|step| (tick, step)));
        lab.turn();
    }
    steps
}

fn releases(steps: &[(u32, CastStep)]) -> Vec<u32> {
    steps.iter().filter(|(_, s)| matches!(s, CastStep::Release { .. })).map(|(t, _)| *t).collect()
}

#[test]
fn an_instant_spell_leaves_on_the_tick_of_the_press() {
    let mut lab = lab();
    let steps = play(&mut lab, 20, &[(5, press("ember_dart")), (6, CastInput::LetGo)]);
    assert_eq!(steps, [(5, CastStep::Started), (5, CastStep::Release { pulse: 0 }), (5, CastStep::Done)]);
    assert_eq!(lab.now(ME, POWER), 91.0);
}

#[test]
fn a_wind_up_leaves_when_it_is_over_held_or_not() {
    let mut lab = lab();
    let steps = play(&mut lab, 200, &[(5, press("great_ember")), (6, CastInput::LetGo), (20, press("ember_dart"))]);
    assert_eq!(steps, [(5, CastStep::Started), (95, CastStep::Release { pulse: 0 }), (95, CastStep::Done)]);
}

#[test]
fn a_held_spell_leaves_again_until_it_is_let_go_or_over() {
    // Eight seconds of one pulse each half second.
    let mut held = lab();
    held.hurt(ME, 90.0);
    let steps = play(&mut held, 600, &[(0, press("mending_breath"))]);
    assert_eq!(releases(&steps), (0..16).map(|n| 30 * n).collect::<Vec<u32>>());
    assert_eq!(steps.last(), Some(&(480, CastStep::Done)));
    assert_eq!(held.now(ME, POWER), 100.0 - 16.0 * 2.0, "each pulse is paid");
    // 5 life a second for as long as it was held, and 0.6 s after the last pulse.
    let healed = held.now(ME, LIFE) - 10.0;
    assert!((healed - 8.1 * 5.0).abs() < 0.2, "{healed}");

    let mut short = lab();
    let steps = play(&mut short, 200, &[(0, press("mending_breath")), (61, CastInput::LetGo)]);
    assert_eq!((releases(&steps), steps.last()), (vec![0, 30, 60], Some(&(61, CastStep::Done))));
    // A tap is one pulse, unless it winds up first.
    let mut tap = lab();
    let steps = play(&mut tap, 60, &[(0, press("mending_breath")), (0, CastInput::LetGo), (9, press("slow_breath")), (20, CastInput::LetGo)]);
    assert_eq!((releases(&steps), steps.last(), tap.now(ME, POWER)), (vec![0], Some(&(20, CastStep::Done)), 98.0));
    // `longest_s` counts from the first pulse.
    let steps = play(&mut lab(), 200, &[(0, press("slow_breath"))]);
    assert_eq!((releases(&steps), steps.last()), (vec![30, 60, 90], Some(&(102, CastStep::Done))));
}

#[test]
fn each_way_of_casting_breaks_by_its_own_rule() {
    let last = |spell: &str, input: CastInput| play(&mut lab(), 40, &[(0, press(spell)), (20, input)]).pop().unwrap();
    assert_eq!(last("mending_breath", BLOW), (20, HARM));
    assert_eq!(last("mending_breath", STAGGER), (20, HARM));
    assert_eq!(last("mending_breath", GUARDED), (30, CastStep::Release { pulse: 1 }), "a guarded blow is no harm");
    assert_eq!(last("great_ember", BLOW), (0, CastStep::Started), "it winds on");
    assert_eq!(last("great_ember", STAGGER), (20, HARM));
    assert_eq!(last("calm_breath", STAGGER), (30, CastStep::Release { pulse: 1 }));
    for spell in ["mending_breath", "great_ember", "calm_breath"] {
        assert_eq!(last(spell, CastInput::Gone), (20, CastStep::Broke(BrokenBy::Gone)));
    }
}

#[test]
fn silence_ends_the_cast_under_way_and_refuses_the_next() {
    for spell in ["mending_breath", "great_ember", "calm_breath"] {
        let mut lab = lab();
        play(&mut lab, 20, &[(0, press(spell))]);
        let hush = inflict(&lab.sources, "quiet", FOE);
        lab.run(ME, &[hush]);
        // Six ticks of silence, then it is over.
        let steps = play(&mut lab, 30, &[(22, press(spell)), (26, press("ember_dart"))]);
        assert_eq!(steps, [
            (20, CastStep::Broke(BrokenBy::Silence)),
            (22, CastStep::Refused(CastFailReason::Silenced)),
            (26, CastStep::Started),
            (26, CastStep::Release { pulse: 0 }),
            (26, CastStep::Done),
        ]);
    }
}

#[test]
fn a_broken_wind_up_costs_nothing_and_starts_no_cooldown() {
    let mut lab = lab();
    // Broken on the very tick it was due.
    let steps = play(&mut lab, 80, &[(0, press("slow_dart")), (60, STAGGER)]);
    assert_eq!((steps.last(), lab.now(ME, POWER)), (Some(&(60, HARM)), 100.0));
    assert_eq!(releases(&play(&mut lab, 80, &[(80, press("slow_dart"))])), [140]);
    assert_eq!(lab.now(ME, POWER), 91.0);
}

#[test]
fn a_hold_ends_without_resource() {
    let mut lab = lab();
    let steps = play(&mut lab, 200, &[(0, press("dear_breath"))]);
    assert_eq!((releases(&steps), steps.last()), (vec![0, 30, 60], Some(&(90, CastStep::Refused(CastFailReason::NoMana)))));
    assert_eq!(lab.now(ME, POWER), 10.0);
    // And does not start again.
    assert_eq!(play(&mut lab, 5, &[(200, press("dear_breath"))]), [(200, CastStep::Refused(CastFailReason::NoMana))]);
}

#[test]
fn a_cooldown_counts_from_the_last_release() {
    let mut lab = lab();
    let steps = play(&mut lab, 400, &[(0, press("slow_dart")), (179, press("slow_dart")), (180, press("slow_dart"))]);
    let no = CastStep::Refused(CastFailReason::Recharging);
    assert_eq!((releases(&steps), steps.contains(&(179, no))), (vec![60, 240], true));
    // The pulses of one hold do not wait for it; the next hold does: 90 + 120.
    let held = [(0, press("slow_breath")), (209, press("slow_breath")), (210, press("slow_breath"))];
    let steps = play(&mut self::lab(), 260, &held);
    assert_eq!((releases(&steps), steps.contains(&(209, no))), (vec![30, 60, 90, 240], true));
}

#[test]
fn a_fizzle_ends_a_hold_and_what_is_not_there_does_not_start() {
    let mut lab = lab();
    play(&mut lab, 10, &[(0, press("mending_breath"))]);
    let clock = lab.casts.get_mut(&ME).unwrap();
    assert_eq!(cast_failed(clock, &"ember_dart".into(), CastFailReason::Fizzle), None);
    let ended = cast_failed(clock, &"mending_breath".into(), CastFailReason::Fizzle);
    assert_eq!((ended.map(|e| e.1), clock.is_none()), (Some(CastStep::Refused(CastFailReason::Fizzle)), true));
    let refused = |lab: &mut Lab, spell: &str| {
        let at = lab.tick;
        play(lab, 1, &[(at, press(spell))])[0].1
    };
    assert_eq!(refused(&mut lab, "lost"), CastStep::Refused(CastFailReason::UnknownSource));
    lab.run(ME, &[EffectOp::Forget { source: "ember_dart".into() }]);
    assert_eq!(refused(&mut lab, "ember_dart"), CastStep::Refused(CastFailReason::NotKnown));
    // A source without a way of casting leaves with the game's own move.
    lab.sources = SourceTable::new(vec![SourceDef::new("ember_ward", SourceClass::Cast, EffectList::new())]).unwrap();
    assert_eq!(refused(&mut lab, "ember_ward"), CastStep::Refused(CastFailReason::NotCastable));
}

#[test]
fn the_same_presses_give_the_same_bytes() {
    let bytes = || {
        let mut lab = lab();
        lab.hurt(ME, 50.0);
        let steps = play(&mut lab, 300, &[(0, press("mending_breath")), (100, BLOW), (110, press("ember_dart")), (111, press("great_ember"))]);
        assert_eq!(releases(&steps), [0, 30, 60, 90, 110, 201]);
        postcard::to_allocvec(&(steps, lab.events)).unwrap()
    };
    assert_eq!(bytes(), bytes());
}
