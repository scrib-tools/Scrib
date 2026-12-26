use super::*;

fn steps(effect: &str, from_mps: f32) -> Vec<SpeedStep> {
    vec![SpeedStep { from_mps, effect: RecordId::new(effect) }]
}

fn rules() -> Below {
    let speck = |from_per_m, effect: &str| DriftStep { from_per_m, effect: RecordId::new(effect) };
    Below {
        reach_m: 20.0,
        drift: vec![speck(0.4, "murk"), speck(0.1, "clear"), speck(2.0, NOTHING)],
        breath: Some(BreathFx { effect: RecordId::new("puff"), every_s: 4.0, empty_every_s: 1.0, puffs: 3, gap_s: 0.1 }),
        plunge: Some(Plunge { steps: steps("cloud", 2.0), waits_s: 1.0, max_size: 3.0 }),
        trail: Some(Trail { every_m: 0.5, steps: steps("trail", 1.5), max_size: 2.0 }),
        plume: Some(Plume { steps: steps("plume", 5.0), max_size: 2.0, max_amount: 6.0 }),
    }
}

/// `secs` of a body whose mouth and one hand are where `at` says, under water of height 0.
fn play(at: impl Fn(f64) -> ([f64; 3], [f64; 3]), air: Option<f32>, secs: f64, hz: f64) -> Vec<(f64, DiveCue)> {
    let (rules, mut diver, mut seen) = (rules(), Diver::new(1.0), Vec::new());
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    for i in 0..=(secs * hz) as u32 {
        let t = f64::from(i) / hz;
        let (mouth, hand) = at(t);
        let mut out = Vec::new();
        #[allow(clippy::cast_possible_truncation)]
        diver.step(&rules, &DiverNow { mouth, limbs: &[hand], surface: 0.0, air }, (1.0 / hz) as f32, &mut out);
        seen.extend(out.into_iter().map(|c| (t, c)));
    }
    seen
}

fn count(seen: &[(f64, DiveCue)], kind: DiveKind) -> usize {
    seen.iter().filter(|(_, c)| c.kind == kind).count()
}

const STILL: ([f64; 3], [f64; 3]) = ([0.0, -2.0, 0.0], [0.5, -2.0, 0.0]);

#[test]
fn breath_comes_in_strings_and_quickens_as_the_air_runs_out() {
    let strings = |air, hz| count(&play(|_| STILL, Some(air), 24.5, hz), DiveKind::Breath);
    for hz in [30.0, 60.0, 144.0] {
        // One string of three every 4 s, every 2.5 s, every second.
        let n = [strings(1.0, hz), strings(0.5, hz), strings(0.0, hz)];
        assert!((17..=18).contains(&n[0]) && (26..=30).contains(&n[1]) && (69..=74).contains(&n[2]), "{hz}: {n:?}");
    }
    assert_eq!(count(&play(|_| STILL, None, 20.0, 60.0), DiveKind::Breath), 0, "it needs no air");
    assert_eq!(count(&play(|_| ([0.0, 0.2, 0.0], STILL.1), Some(0.5), 20.0, 60.0), DiveKind::Breath), 0, "its mouth is over the water");
}

#[test]
fn who_dives_in_takes_air_down_once_by_speed() {
    let dive = |mps: f64| play(move |t| { let y = (1.0 - mps * t).max(-3.0); ([0.0, y, 0.0], [0.5, y, 0.0]) }, None, 3.0, 60.0);
    let seen = dive(4.0);
    let cloud: Vec<_> = seen.iter().filter(|(_, c)| c.kind == DiveKind::Plunge).collect();
    assert!(cloud.len() == 1 && (cloud[0].1.size - 2.0).abs() < 0.1 && cloud[0].1.at[1] < 0.0, "{cloud:?}");
    assert_eq!(count(&dive(1.0), DiveKind::Plunge), 0, "slid in");
    assert_eq!(count(&play(|t| ([0.0, -3.0 + 4.0 * t, 0.0], STILL.1), None, 1.5, 60.0), DiveKind::Plunge), 0, "came up");
}

#[test]
fn a_fast_hand_trails_air_by_its_way() {
    let hand = |mps: f64, y: f64| play(move |t| (STILL.0, [mps * t, y, 0.0]), None, 2.0, 60.0);
    // 6 m of way, once every half metre.
    let seen = hand(3.0, -1.0);
    assert!((11..=12).contains(&count(&seen, DiveKind::Trail)) && seen.iter().all(|(_, c)| (c.size - 2.0).abs() < 0.05), "{seen:?}");
    assert!(hand(1.0, -1.0).is_empty(), "slow");
    assert!(hand(3.0, 0.5).is_empty(), "in the air");
    assert!(hand(f64::NAN, -1.0).is_empty());
}

#[test]
fn who_is_put_somewhere_leaves_nothing() {
    let seen = play(|t| if t < 1.0 { ([0.0, 9.0, 0.0], [0.0, 9.0, 0.0]) } else { STILL }, None, 2.0, 60.0);
    assert!(seen.is_empty(), "{seen:?}");
}

#[test]
fn murky_water_has_its_own_specks() {
    let of = |per_m| rules().drift(per_m).map(|id| id.as_str().to_owned());
    assert_eq!((of(0.05), of(0.2), of(0.5), of(3.0), of(f32::NAN)), (None, Some("clear".into()), Some("murk".into()), None, None));
    let (rules, plume) = (rules(), |r: &Below, v| r.plume.as_ref().unwrap().at(v).map(|(_, size)| size));
    assert_eq!((plume(&rules, 3.0), plume(&rules, 7.5), plume(&rules, 50.0)), (None, Some(1.5), Some(2.0)));
}
