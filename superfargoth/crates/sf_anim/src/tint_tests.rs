//! Exact tests of the physics tint core (`physics-tint.md` "Tests", `AN40a`).

use crate::tint::*;

const DT: f32 = 1.0 / 60.0;

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-4
}

fn stagger() -> TintProfile {
    TintSet::default().stagger
}

fn req(kind: TintKind, intensity: f32) -> TintRequest {
    TintRequest::new(kind, intensity, TintPriority::Hit, 0)
}

#[test]
fn sample_key_times() {
    let e = stagger().envelope; // attack 0.05, hold 0.35, recover 0.25, release 0.3, weight 0.8, dip 0.3
    let at = |t| sample(&e, 1.0, t, None);
    assert_eq!(at(0.0), TintSample::REST);
    let mid = at(0.025);
    assert!(close(mid.weight, 0.4) && close(mid.strength, 0.65), "{mid:?}");
    let peak = at(0.05);
    assert!(close(peak.weight, 0.8) && close(peak.strength, 0.3), "{peak:?}");
    // Hold: strength held until the last recover_s of the hold (0.15 s), then back to 1 at the hold's end (0.4 s).
    assert!(close(at(0.15).strength, 0.3));
    assert!(close(at(0.275).strength, 0.65) && close(at(0.275).weight, 0.8));
    let end = at(0.4);
    assert!(close(end.strength, 1.0) && close(end.weight, 0.8), "{end:?}");
    // Release: strength stays 1, weight to 0 over 0.3 s.
    assert!(close(at(0.55).weight, 0.4) && close(at(0.55).strength, 1.0));
    assert!(close(at(0.7).weight, 0.0) && close(at(0.7).strength, 1.0));
    assert_eq!(at(5.0), TintSample::REST);
    // Half intensity: half the weight, half the dip.
    let half = sample(&e, 0.5, 0.1, None);
    assert!(close(half.weight, 0.4) && close(half.strength, 0.65), "{half:?}");
    // An early release goes from where it was.
    let early = sample(&e, 1.0, 0.2, Some(0.1));
    assert!(close(early.weight, 0.8 * (1.0 - 0.1 / 0.3)) && close(early.strength, 0.3 + 0.7 * (0.1 / 0.3)), "{early:?}");
    // Zero intensity is nothing at all.
    assert_eq!(sample(&e, 0.0, 0.1, None), TintSample::REST);
}

#[test]
fn gate_order() {
    let s = TintSettings { cap: 4, ..TintSettings::default() };
    let ok = GateInput::default();
    assert_eq!(gate(&ok, &s, false, 0), Ok(()));
    let off = TintSettings { enabled: false, ..s };
    // Every check fails at once: the first in order wins.
    let bad = GateInput { capable: false, held: true, tier: 3, distance_m: 99.0, score: 1.0, takeovers: 9 };
    assert_eq!(gate(&bad, &off, true, 9), Err(Refusal::Preset));
    assert_eq!(gate(&bad, &s, true, 9), Err(Refusal::Unsupported));
    let bad = GateInput { capable: true, ..bad };
    assert_eq!(gate(&bad, &s, true, 9), Err(Refusal::Held));
    let bad = GateInput { held: false, ..bad };
    assert_eq!(gate(&bad, &s, true, 9), Err(Refusal::Tier));
    let bad = GateInput { tier: 1, ..bad };
    assert_eq!(gate(&bad, &s, true, 9), Err(Refusal::Distance));
    let bad = GateInput { distance_m: 15.0, ..bad };
    assert_eq!(gate(&bad, &s, true, 9), Err(Refusal::Cooldown));
    assert_eq!(gate(&bad, &s, false, 9), Err(Refusal::Cap));
    // Takeovers count against the cap.
    assert_eq!(gate(&GateInput { takeovers: 1, ..bad }, &s, false, 3), Err(Refusal::Cap));
    assert_eq!(gate(&GateInput { takeovers: 0, ..bad }, &s, false, 3), Ok(()));
}

#[test]
fn cap_admits_four_of_six() {
    let s = TintSettings { cap: 4, ..TintSettings::default() };
    let mut book = TintBook::default();
    let results: Vec<_> = (0..6).map(|r| book.request(r, &req(TintKind::Stagger, 1.0), &stagger(), &GateInput::default(), &s)).collect();
    assert_eq!(results.iter().filter(|r| **r == Ok(Admitted::New)).count(), 4);
    assert_eq!(results[4..], [Err(Refusal::Cap), Err(Refusal::Cap)]);
    assert_eq!(book.active(), 4);
    // The refused roots cool down: asked again at once, they are refused for the cooldown, not the cap.
    assert!(book.cooling(4) && book.cooling(5));
}

#[test]
fn clock_waits_for_ready_and_runs_out() {
    let s = TintSettings::default();
    let mut book = TintBook::default();
    book.request(1, &req(TintKind::Stagger, 1.0), &stagger(), &GateInput::default(), &s).unwrap();
    for _ in 0..30 {
        assert!(book.advance(DT, &s).is_empty());
    }
    assert_eq!(book.view(1).unwrap().sample, TintSample::REST, "weight 0 until ready");
    book.ready(1);
    let mut events = Vec::new();
    for i in 1..=60 {
        for e in book.advance(DT, &s) {
            events.push((i, e));
        }
    }
    // Ending at the hold's end (0.4 s = tick 24), done after the release (0.3 s more = tick 42).
    assert!(matches!(events[0], (24, (1, TintState::Ending { .. }))), "{events:?}");
    assert_eq!(events[1], (42, (1, TintState::Done(TintEnd::Time))));
    assert_eq!(book.active(), 0);
    assert!(book.cooling(1));
    // Cooldown 1 s.
    let refused = book.request(1, &req(TintKind::Stagger, 1.0), &stagger(), &GateInput::default(), &s);
    assert_eq!(refused, Err(Refusal::Cooldown));
    for _ in 0..60 {
        book.advance(DT, &s);
    }
    assert!(!book.cooling(1));
    assert_eq!(book.request(1, &req(TintKind::Stagger, 1.0), &stagger(), &GateInput::default(), &s), Ok(Admitted::New));
}

#[test]
fn refresh_extends_and_clamps() {
    let s = TintSettings { max_s: 1.0, ..TintSettings::default() };
    let mut book = TintBook::default();
    book.request(1, &req(TintKind::Stagger, 0.5), &stagger(), &GateInput::default(), &s).unwrap();
    book.ready(1);
    for _ in 0..12 {
        book.advance(DT, &s);
    }
    // Same kind again at 0.2 s: the higher intensity, the hold restarted from now.
    assert_eq!(book.request(1, &req(TintKind::Stagger, 1.0), &stagger(), &GateInput::default(), &s), Ok(Admitted::Refreshed));
    assert!(close(book.view(1).unwrap().intensity, 1.0));
    // A third and fourth refresh never take it past max_s (1 s): ending at 1 - release 0.3 = 0.7 s at most.
    let mut ending_at = None;
    for i in 13..=120 {
        if i == 30 || i == 36 {
            book.request(1, &req(TintKind::Stagger, 1.0), &stagger(), &GateInput::default(), &s).unwrap();
        }
        if book.advance(DT, &s).iter().any(|e| matches!(e.1, TintState::Ending { .. })) {
            ending_at = Some(i);
        }
    }
    assert_eq!(ending_at, Some(42), "attack 0.05 + clamped hold 0.65 = 0.7 s");
}

#[test]
fn switch_priority_and_busy() {
    let s = TintSettings::default();
    let mut book = TintBook::default();
    let sway = TintSet::default().sway;
    let mut state = TintRequest::new(TintKind::Sway, 1.0, TintPriority::State, 0);
    book.request(1, &state, &sway, &GateInput::default(), &s).unwrap();
    book.ready(1);
    for _ in 0..30 {
        book.advance(DT, &s);
    }
    let before = book.view(1).unwrap().sample;
    // A hit takes a state tint over, from where it was.
    assert_eq!(book.request(1, &req(TintKind::Stagger, 1.0), &stagger(), &GateInput::default(), &s), Ok(Admitted::Switched));
    let v = book.view(1).unwrap();
    assert_eq!((v.kind, v.sample), (TintKind::Stagger, before));
    // A state request on the running hit is refused (busy), the hit stays.
    state.kind = TintKind::Sag;
    assert_eq!(book.request(1, &state, &TintSet::default().sag, &GateInput::default(), &s), Err(Refusal::Busy));
    assert_eq!(book.view(1).unwrap().kind, TintKind::Stagger);
}

#[test]
fn takeover_promotes_and_preempts_lowest() {
    let s = TintSettings { cap: 4, ..TintSettings::default() };
    let mut book = TintBook::default();
    for (root, score) in [(1, 5.0), (2, 1.0), (3, 3.0), (4, 2.0)] {
        let g = GateInput { score, ..GateInput::default() };
        book.request(root, &req(TintKind::Stagger, 1.0), &stagger(), &g, &s).unwrap();
        book.ready(root);
    }
    // A takeover on a tinted root: promoted at once, no preemption (3 tints + 1 takeover = cap).
    let out = book.takeover_started(3, 1, &s);
    assert_eq!(out, vec![(3, TintState::Done(TintEnd::Promoted))]);
    // A second takeover elsewhere: 3 + 2 > 4, the lowest score (root 2) releases fast.
    let out = book.takeover_started(99, 2, &s);
    assert_eq!(out.len(), 1);
    assert!(matches!(out[0], (2, TintState::Ending { release_s, .. }) if close(release_s, 0.15)), "{out:?}");
    let mut done = Vec::new();
    for _ in 0..12 {
        done.extend(book.advance(DT, &s));
    }
    assert!(done.contains(&(2, TintState::Done(TintEnd::Preempted))), "{done:?}");
}

#[test]
fn immediate_ends() {
    let s = TintSettings::default();
    let mut book = TintBook::default();
    for root in 1..=3 {
        book.request(root, &req(TintKind::Stagger, 1.0), &stagger(), &GateInput::default(), &s).unwrap();
    }
    assert_eq!(book.end(1, TintEnd::Unloaded, &s), Some(TintState::Done(TintEnd::Unloaded)));
    assert_eq!(book.end(2, TintEnd::Failed, &s), Some(TintState::Done(TintEnd::Failed)));
    assert!(matches!(book.end(3, TintEnd::Recovered, &s), Some(TintState::Ending { .. })));
    assert_eq!(book.active(), 1);
    assert_eq!(book.end(7, TintEnd::Failed, &s), None);
}

#[test]
fn classic_refuses_all() {
    let s = TintSettings { enabled: false, ..TintSettings::default() };
    let mut book = TintBook::default();
    for kind in TintKind::ALL {
        let profile = TintSet::default().get(kind).clone();
        assert_eq!(book.request(1, &req(kind, 1.0), &profile, &GateInput::default(), &s), Err(Refusal::Preset));
    }
    assert_eq!(book.active(), 0);
}

#[test]
fn same_inputs_same_states() {
    let run = || {
        let s = TintSettings::default();
        let mut book = TintBook::default();
        let mut log = Vec::new();
        for tick in 0..240u64 {
            if tick % 7 == 0 {
                let root = tick % 9;
                let r = book.request(root, &req(TintKind::Stagger, 0.7), &stagger(), &GateInput { score: f32::from(u8::try_from(root).unwrap()), ..GateInput::default() }, &s);
                log.push(format!("{tick} {root} {r:?}"));
                book.ready(root);
            }
            if tick == 100 {
                log.push(format!("{:?}", book.takeover_started(5, 2, &s)));
            }
            log.push(format!("{:?}", book.advance(DT, &s)));
        }
        log
    };
    assert_eq!(run(), run());
}

#[test]
fn tunables_listed_once_each() {
    assert_eq!(TUNABLES.len(), 44);
    let mut names: Vec<&str> = TUNABLES.iter().map(|d| d.name()).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), 44);
    assert!(names.iter().all(|n| n.starts_with("anim.tint.")));
}
