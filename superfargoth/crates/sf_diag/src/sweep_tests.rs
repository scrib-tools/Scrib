use super::*;

fn sched() -> SweepSchedule {
    SweepSchedule::new("x", &["1".into(), "2".into(), "3".into()], 1.0, 0.2, 0.5).unwrap()
}

#[test]
fn sweep_refusals() {
    let v = |s: &[&str]| s.iter().map(|x| (*x).to_owned()).collect::<Vec<_>>();
    assert!(SweepSchedule::new("x", &v(&["1"]), 1.0, 0.0, 0.5).is_err());
    assert!(SweepSchedule::new("x", &v(&["1", "2", "1"]), 1.0, 0.0, 0.5).is_err());
    assert!(SweepSchedule::new("x", &v(&["1", "2"]), 0.0, 0.0, 0.5).is_err());
    assert!(SweepSchedule::new("x", &v(&["1", "2"]), 1.0, 1.0, 0.5).is_err());
}

#[test]
fn sweep_slots_follow_the_phases() {
    let s = sched();
    assert!((s.total_s() - 3.0).abs() < 1e-9);
    assert_eq!(s.slot(0.1), SweepSlot::Settle { index: 0 });
    assert_eq!(s.slot(0.5), SweepSlot::Keep { index: 0 });
    assert_eq!(s.slot(1.1), SweepSlot::Settle { index: 1 });
    assert_eq!(s.slot(2.5), SweepSlot::Keep { index: 2 });
    assert_eq!(s.slot(3.0), SweepSlot::After);
    assert_eq!(s.index_at(-1.0), 0);
}

#[test]
fn sweep_known_deltas_against_the_first_value() {
    let s = sched();
    // 100 fps for 3 s: value 0 = 10 ms, value 1 = 12 ms (frames last 12 ms, so fewer), value 2 = 10 ms.
    let mut frame = Vec::new();
    let mut gpu = Vec::new();
    let mut t = 0.0;
    while t < 3.05 {
        let ms = if (1.0..2.0).contains(&t) { 12.0 } else { 10.0 };
        frame.push(ms);
        gpu.push(ms - 2.0);
        t += ms / 1000.0;
    }
    let stats = value_stats(&s, Columns { frame_ms: &frame, main_ms: None, render_ms: None, gpu_ms: Some(&gpu) });
    assert_eq!(stats.len(), 3);
    let d = deltas_vs_first(&stats);
    assert_eq!(d.len(), 2);
    assert!((d[0].frame_ms - 2.0).abs() < 1e-9 && (d[0].gpu_ms.unwrap() - 2.0).abs() < 1e-9);
    assert_eq!(d[0].main_ms, None);
    assert_eq!(d[0].verdict(0.5), "slower");
    assert_eq!(d[1].verdict(0.5), "noise");
}
