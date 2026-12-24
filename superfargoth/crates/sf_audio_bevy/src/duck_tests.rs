//! Ducking asks only the voices a rule waits for.

use std::cell::Cell;

use sf_audio::{DuckRule, DuckTrigger};

use super::*;

fn rule(trigger: DuckTrigger) -> DuckRule {
    DuckRule { trigger, target: Bus::Music, depth_db: 8.0, attack_s: 0.1, release_s: 0.5 }
}

#[test]
fn only_voices_a_rule_waits_for_are_asked() {
    let asked = Cell::new(0);
    let near = |near: bool| {
        asked.set(asked.get() + 1);
        near
    };
    let count = |rules: &[DuckRule], voices: &[(Bus, f32, bool)]| {
        asked.set(0);
        let playing = triggers_playing(rules, voices.iter().copied(), near);
        (asked.get(), Bus::ALL.into_iter().filter(|b| playing[*b as usize]).collect::<Vec<_>>())
    };
    // A crowd of fires and steps, and nobody speaks.
    let mut crowd = vec![(Bus::Sfx, 1.0, true); 64];
    let speech = [rule(DuckTrigger::Bus(Bus::Voice))];
    let held = [rule(DuckTrigger::Hold("loading".into()))];
    assert_eq!(count(&speech, &crowd), (0, vec![]));
    assert_eq!(count(&held, &crowd), (0, vec![]));
    // A silent line, one out of earshot, one that is heard, and one more that needs no asking.
    crowd.extend([(Bus::Voice, 0.0, true), (Bus::Voice, 1.0, false), (Bus::Voice, 1.0, true), (Bus::Voice, 1.0, true)]);
    assert_eq!(count(&speech, &crowd), (2, vec![Bus::Voice]));
    assert_eq!(count(&held, &crowd), (0, vec![]));
}

/// Any rules, any voices: the envelopes end where they did when every voice was asked.
#[test]
fn the_envelopes_are_the_same_as_when_every_voice_was_asked() {
    let mut dice = 0x9E37_79B9_7F4A_7C15_u64;
    let mut roll = |n: usize| {
        dice ^= dice << 13;
        dice ^= dice >> 7;
        dice ^= dice << 17;
        usize::try_from(dice % n as u64).unwrap()
    };
    let mut ducked = 0;
    for _ in 0..500 {
        let rules: Vec<_> = (0..roll(4)).map(|_| if roll(4) == 0 { DuckTrigger::Hold("menu".into()) } else { DuckTrigger::Bus(Bus::ALL[roll(8)]) }).map(rule).collect();
        let (mut now, mut all) = (Ducker::new(rules.clone()), Ducker::new(rules));
        for _ in 0..8 {
            let voices: Vec<_> = (0..roll(6)).map(|_| (Bus::ALL[roll(8)], [0.0, 0.5, 1.0][roll(3)], roll(3) > 0)).collect();
            let playing = triggers_playing(now.rules(), voices.iter().copied(), |near| near);
            now.tick(0.05, |bus| playing[bus as usize]);
            all.tick(0.05, |bus| voices.iter().any(|(b, level, near)| *b == bus && *level > 0.0 && *near));
            let db = |d: &Ducker| Bus::ALL.map(|b| d.duck_db(b).to_bits());
            assert_eq!(db(&now), db(&all));
            ducked += usize::from(all.duck_db(Bus::Music) > 0.0);
        }
    }
    assert!((500..3_900).contains(&ducked), "{ducked}: both");
}
