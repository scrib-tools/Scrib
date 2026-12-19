//! CPU checks of [`crate::splash`] (Swash `render/spray/splash.ts`): a stone splash orders a crown, scraps, fine
//! drops, mist, a jet and sheets; a drip burst starts dense and fades; everything ordered is finite.

use crate::splash::{BurstKind, ORDER_FLOATS, SHEET_FLOATS, Splashes, SprayBurst, collapse_time, crown_drops, drip_burst};

fn lcg() -> impl FnMut() -> f64 + Send + Sync {
    let mut s: u64 = 42;
    move || {
        s = s.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        ((s >> 11) as f64) / ((1u64 << 53) as f64)
    }
}

fn stone_burst(radius: f32, speed: f32) -> SprayBurst {
    let count = crown_drops(f64::from(radius), f64::from(speed)) as f32;
    SprayBurst::new(BurstKind::Splash, [0.0, 0.0, 4.0], [0.0, 1.0, 0.0], speed, 0.5, count, 0.0021, radius)
}

#[test]
fn a_stone_splash_orders_a_crown_scraps_fine_drops_mist_a_jet_and_sheets() {
    let mut s = Splashes::new(12_000.0);
    s.set_random(lcg());
    let burst = stone_burst(0.075, 3.0);
    assert!(burst.count >= 14.0, "a full splash has at least the crown's drops: {}", burst.count);
    s.add(burst);
    assert!(s.busy(), "the splash is active");
    let mut kinds = [false; 9];
    let mut sheets_seen = 0usize;
    let mut total = 0u32;
    for _ in 0..240 {
        s.collect(1.0 / 60.0);
        for k in 0..s.order_count {
            let o = &s.orders[k * ORDER_FLOATS..(k + 1) * ORDER_FLOATS];
            assert!(o.iter().all(|v| v.is_finite()), "order {k} finite: {o:?}");
            let kind = o[11];
            assert!((0.0..=8.0).contains(&kind), "known order kind {kind}");
            kinds[kind as usize] = true;
            assert!(o[13] >= 1.0, "an order orders at least one particle");
        }
        total = total.max(s.total);
        for k in 0..s.sheet_count {
            let sh = &s.sheets[k * SHEET_FLOATS..(k + 1) * SHEET_FLOATS];
            assert!(sh.iter().all(|v| v.is_finite()), "sheet {k} finite");
        }
        sheets_seen = sheets_seen.max(s.sheet_count);
    }
    assert!(kinds[0], "crown drops ordered");
    assert!(kinds[6], "scraps of torn water ordered");
    assert!(kinds[2], "fine fan drops ordered");
    assert!(kinds[5], "mist puffs ordered");
    assert!(kinds[1], "the jet ordered after the cavity closes");
    assert!(sheets_seen >= 1, "the crown sheet was drawn");
    assert!(total > 0, "particles were ordered");
    assert!(collapse_time(0.075) > 0.0 && collapse_time(0.075) < 0.5);
}

#[test]
fn a_drip_burst_relaxes_and_orders_a_falling_curtain() {
    let mut s = Splashes::new(1200.0);
    s.set_random(lcg());
    let early = drip_burst([1.0, 2.0, 3.0], [0.0, -0.2, 0.0], 0.05, 0.0, 1.0 / 60.0, || 0.5).expect("drops at once");
    assert!(early.count > 0.0 && early.speed >= 0.02 && (early.direction[1] + 1.0).abs() < 1e-6, "falling down: {early:?}");
    let late = drip_burst([1.0, 2.0, 3.0], [0.0, -0.2, 0.0], 0.05, 3.0, 1.0 / 60.0, || 0.0);
    assert!(late.is_none() || late.unwrap().count < early.count);
    s.add(early);
    let mut ordered = 0u32;
    for _ in 0..6 {
        s.collect(1.0 / 60.0);
        ordered += s.total;
        if s.order_count > 0 {
            let o = &s.orders[..ORDER_FLOATS];
            assert_eq!(o[11], 3.0, "drip order");
            assert!(o[0] == 1.0 && o[1] == 2.0 && o[2] == 3.0);
        }
    }
    assert!(ordered > 0, "a drip burst orders drops over its release");
    for _ in 0..600 {
        s.collect(1.0 / 60.0);
    }
    assert!(!s.busy(), "a drip burst ends");
}

#[test]
fn a_heap_orders_every_frame_and_is_never_crowded_out() {
    let mut s = Splashes::new(1000.0);
    s.set_random(lcg());
    let mut heap = SprayBurst::new(BurstKind::Heap, [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], 0.5, 0.0, 200.0, 0.5, 0.1);
    heap.moisture = Some(0.1);
    heap.seed = Some(0.25);
    heap.held = true;
    s.add(heap.clone());
    s.collect(1.0 / 60.0);
    assert_eq!(s.order_count, 1);
    let o = &s.orders[..ORDER_FLOATS];
    assert_eq!(o[11], 8.0, "heap order");
    assert_eq!(o[16], 2.0, "held");
    assert!((o[14] - 0.25).abs() < 1e-6);
    assert!(o[10] > 0.0 && o[10] < 1.0, "damp grains share");
    s.clear();
    assert!(!s.busy());
    assert_eq!(s.order_count, 0);
    s.add(heap);
    s.collect(1.0 / 60.0);
    assert_eq!(s.order_count, 1, "a heap lives one frame and is ordered again by the next add");
    s.collect(1.0 / 60.0);
    assert_eq!(s.order_count, 0, "no heap left");
}
