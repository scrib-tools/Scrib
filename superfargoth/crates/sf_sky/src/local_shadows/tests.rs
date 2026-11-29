//! Exact tests of the one rule, the queue and allocation (spec `local-shadows.md` §6 L1).

use super::*;

const SIZES: AtlasSizes = AtlasSizes { static_px: 2048, live_px: 2048, min_tile: 128, max_tile: 1024 };

fn casters(hash: u64, count: u32) -> Casters {
    Casters { hash, count }
}

/// A still lamp whose six faces each hold `statics` static casters (hash 1) and no dynamic one.
fn lamp(id: u64, importance: f32) -> LightInput {
    let face = FaceInput { statics: casters(1, 10), dynamics: Casters::default(), seen: true };
    LightInput { id: LightId(id), pose: 7, moving: false, importance, tile_px: 512, faces: [face; FACES] }
}

/// The render world: every draw of the last plan came out complete.
fn confirm(core: &mut LocalShadows, plans: &[(LightId, LightPlan)]) {
    let frame = core.frame();
    for (id, plan) in plans {
        core.report(*id, frame, plan.draw_mask() & !plan.live_draw_mask(), plan.live_draw_mask());
    }
}

/// Plans and confirms frames until nothing draws; returns the frames it took.
fn settle_all(core: &mut LocalShadows, lights: &[LightInput]) -> u32 {
    for n in 1..=64 {
        let plans = core.plan(lights, None);
        if plans.iter().all(|(_, p)| p.draw_mask() == 0) {
            return n - 1;
        }
        confirm(core, &plans);
    }
    panic!("never settled");
}

fn plan_of(plans: &[(LightId, LightPlan)], id: u64) -> LightPlan {
    plans.iter().find(|(l, _)| l.0 == id).expect("light planned").1
}

#[test]
fn a_new_lamp_draws_its_static_faces_once_then_nothing() {
    let mut core = LocalShadows::new(SIZES);
    let lights = [lamp(1, 1.0)];
    let first = core.plan(&lights, None);
    let p = plan_of(&first, 1);
    assert_eq!(p.draws, [Draw::Static; FACES]);
    assert!(!p.ready, "nothing confirmed yet");
    assert_eq!(p.static_rects, [None; FACES], "an unconfirmed static draw is not sampled");
    confirm(&mut core, &first);
    let second = core.plan(&lights, None);
    let p = plan_of(&second, 1);
    assert_eq!(p.draw_mask(), 0);
    assert!(p.ready);
    assert!(p.static_rects.iter().all(Option::is_some));
    for _ in 0..10 {
        assert_eq!(plan_of(&core.plan(&lights, None), 1).draw_mask(), 0, "a still lamp never redraws");
    }
}

#[test]
fn an_unconfirmed_draw_is_drawn_again() {
    // SH-36's class: a draw that missed a caster that was not ready must not stick.
    let mut core = LocalShadows::new(SIZES);
    let lights = [lamp(1, 1.0)];
    core.plan(&lights, None);
    core.report(LightId(1), core.frame(), 0b00_0011, 0);
    let p = plan_of(&core.plan(&lights, None), 1);
    assert_eq!(p.draw_mask(), 0b11_1100, "only the unconfirmed faces redraw");
    assert_eq!(core.stats().unconfirmed, 4);
}

#[test]
fn a_report_that_never_comes_counts_as_unconfirmed() {
    let mut core = LocalShadows::new(SIZES);
    let lights = [lamp(1, 1.0)];
    core.plan(&lights, None);
    let mut redrawn = false;
    for _ in 0..=MAX_INFLIGHT_FRAMES + 1 {
        redrawn |= plan_of(&core.plan(&lights, None), 1).draw_mask() == 0b11_1111;
    }
    assert!(redrawn);
}

#[test]
fn each_change_makes_exactly_its_layer_stale() {
    let mut core = LocalShadows::new(SIZES);
    let mut l = lamp(1, 1.0);
    settle_all(&mut core, &[l]);

    // A static change on face 2 (a streamed batch, a door at rest): that face's static layer.
    l.faces[2].statics.hash = 99;
    let p = plan_of(&core.plan(&[l], None), 1);
    assert_eq!(p.draws, [Draw::None, Draw::None, Draw::Static, Draw::None, Draw::None, Draw::None]);
    confirm(&mut core, &[(LightId(1), p)]);
    assert_eq!(settle_all(&mut core, &[l]), 0);

    // A tile resize: every face, into a new rect, the old one sampled until confirmed.
    let before = plan_of(&core.plan(&[l], None), 1).static_rects;
    l.tile_px = 256;
    let p = plan_of(&core.plan(&[l], None), 1);
    assert_eq!(p.draw_mask(), 0b11_1111);
    assert_eq!(p.static_rects, before, "old rects shown while the new ones are unconfirmed");
    assert!(p.draw_static_rects.iter().all(|r| r.is_some_and(|r| r.size == 256)));
    confirm(&mut core, &[(LightId(1), p)]);
    let after = plan_of(&core.plan(&[l], None), 1);
    assert!(after.static_rects.iter().all(|r| r.is_some_and(|r| r.size == 256)));
    assert_eq!(after.draw_mask(), 0);
}

#[test]
fn a_dynamic_caster_draws_over_a_copy_and_a_parked_one_costs_nothing() {
    let mut core = LocalShadows::new(SIZES);
    let mut l = lamp(1, 1.0);
    settle_all(&mut core, &[l]);
    l.faces[0].dynamics = casters(5, 1);
    let p = plan_of(&core.plan(&[l], None), 1);
    assert_eq!(p.draws[0], Draw::DynamicOverStatic);
    assert_eq!(p.draw_mask(), 0b1);
    assert!(p.live_rects[0].is_some(), "a live rect is sampled the frame it is drawn");
    confirm(&mut core, &[(LightId(1), p)]);
    // Parked: same hash, nothing redraws, the live tile stays.
    let p = plan_of(&core.plan(&[l], None), 1);
    assert_eq!(p.draw_mask(), 0);
    assert!(p.live_rects[0].is_some());
    // It moves: only face 0's dynamic layer.
    l.faces[0].dynamics.hash = 6;
    let p = plan_of(&core.plan(&[l], None), 1);
    assert_eq!(p.draws, [Draw::DynamicOverStatic, Draw::None, Draw::None, Draw::None, Draw::None, Draw::None]);
    confirm(&mut core, &[(LightId(1), p)]);
    // It leaves: the live tile goes back, the face samples its static layer.
    l.faces[0].dynamics = Casters::default();
    let p = plan_of(&core.plan(&[l], None), 1);
    assert_eq!(p.draw_mask(), 0);
    assert_eq!(p.live_rects[0], None);
    assert!(p.static_rects[0].is_some());
    assert!(core.stats().live_fill < f32::EPSILON);
}

#[test]
fn a_carried_lamp_put_down_ends_with_one_static_draw_and_no_live_tile() {
    let mut core = LocalShadows::new(SIZES);
    let mut l = lamp(1, 1.0);
    l.moving = true;
    for pose in 0..5 {
        l.pose = pose;
        let p = plan_of(&core.plan(&[l], None), 1);
        assert_eq!(p.draws, [Draw::DynamicAll; FACES], "a moving lamp redraws every face, every caster");
        assert_eq!(p.static_rects, [None; FACES], "no static layer while moving");
        confirm(&mut core, &[(LightId(1), p)]);
    }
    // Put down: the frame it holds still, it is still. Its moving-path depth stays shown.
    l.moving = false;
    let p = plan_of(&core.plan(&[l], None), 1);
    assert_eq!(p.draws, [Draw::Static; FACES]);
    assert!(p.live_rects.iter().all(Option::is_some), "moving-path depth shown until the static draw lands");
    assert!(p.ready);
    confirm(&mut core, &[(LightId(1), p)]);
    let p = plan_of(&core.plan(&[l], None), 1);
    assert_eq!(p.draw_mask(), 0);
    assert_eq!(p.live_rects, [None; FACES]);
    assert!(p.static_rects.iter().all(Option::is_some));
    assert!(core.stats().live_fill < f32::EPSILON);
}

#[test]
fn a_skinned_caster_redraws_every_frame_only_while_seen() {
    let mut core = LocalShadows::new(SIZES);
    let mut l = lamp(1, 1.0);
    settle_all(&mut core, &[l]);
    for frame in 0..4 {
        l.faces[1].dynamics = casters(1000 + frame, 1); // the host folds the frame number in
        let p = plan_of(&core.plan(&[l], None), 1);
        assert_eq!(p.draw_mask(), 0b10);
        confirm(&mut core, &[(LightId(1), p)]);
    }
    l.faces[1].seen = false;
    l.faces[1].dynamics.hash = 2000;
    assert_eq!(plan_of(&core.plan(&[l], None), 1).draw_mask(), 0, "an unseen face's dynamic layer waits");
}

#[test]
fn the_queue_never_starves_a_low_importance_face() {
    let mut core = LocalShadows::new(SIZES);
    // Two skinned NPCs under two lamps, a budget for one face a frame.
    let mut hi = lamp(1, 100.0);
    let mut lo = lamp(2, 1.0);
    settle_all(&mut core, &[hi, lo]);
    let mut lo_drawn_at = None;
    for frame in 0..400u64 {
        hi.faces[0].dynamics = casters(frame, 1);
        lo.faces[0].dynamics = casters(frame, 1);
        let plans = core.plan(&[hi, lo], Some(1));
        let drawn: u32 = plans.iter().map(|(_, p)| p.draw_mask().count_ones()).sum();
        assert_eq!(drawn, 1, "one face a frame");
        if plan_of(&plans, 2).draw_mask() != 0 && lo_drawn_at.is_none() {
            lo_drawn_at = Some(frame);
        }
        confirm(&mut core, &plans);
    }
    let at = lo_drawn_at.expect("the low face is drawn");
    assert!(at <= 101, "drawn once its wait outweighs the importance ratio (frame {at})");
}

#[test]
fn the_budget_draws_most_important_first_and_the_first_layer_always() {
    let mut core = LocalShadows::new(SIZES);
    let lights = [lamp(1, 1.0), lamp(2, 5.0)];
    let plans = core.plan(&lights, Some(10)); // one face of 10 casters
    assert_eq!(plan_of(&plans, 2).draw_mask().count_ones(), 1);
    assert_eq!(plan_of(&plans, 1).draw_mask(), 0);
    let plans = core.plan(&lights, Some(1)); // under one face's cost: still one
    let drawn: u32 = plans.iter().map(|(_, p)| p.draw_mask().count_ones()).sum();
    assert_eq!(drawn, 1);
    assert!(core.stats().queued > 0);
}

#[test]
fn a_full_atlas_shrinks_a_light_whole_and_shows_no_undrawn_rect() {
    // 1024² static atlas: four 512² tiles. Two six-face lamps want twelve.
    let sizes = AtlasSizes { static_px: 1024, live_px: 1024, min_tile: 128, max_tile: 512 };
    let mut core = LocalShadows::new(sizes);
    let lights = [lamp(1, 2.0), lamp(2, 1.0)];
    settle_all(&mut core, &lights);
    let plans = core.plan(&lights, None);
    for (id, p) in &plans {
        assert!(p.ready, "light {id:?} fits once shrunk");
        let sizes: Vec<u16> = p.static_rects.iter().flatten().map(|r| r.size).collect();
        assert_eq!(sizes.len(), FACES);
        assert!(sizes.iter().all(|s| *s == sizes[0]), "one size per light: {sizes:?}");
    }
    let texels: u64 = plans.iter().flat_map(|(_, p)| p.static_rects).flatten().map(|r| u64::from(r.size).pow(2)).sum();
    assert!(texels <= 1024 * 1024);
    assert!(plans.iter().any(|(_, p)| p.static_rects[0].is_some_and(|r| r.size < 512)), "someone was downsized");
}

#[test]
fn a_light_leaving_the_budget_frees_every_tile() {
    let mut core = LocalShadows::new(SIZES);
    let mut l = lamp(1, 1.0);
    l.faces[3].dynamics = casters(4, 2);
    settle_all(&mut core, &[l]);
    assert!(core.stats().static_fill > 0.0 && core.stats().live_fill > 0.0);
    core.plan(&[], None);
    assert!(core.stats().static_fill < f32::EPSILON);
    assert!(core.stats().live_fill < f32::EPSILON);
}

#[test]
fn lost_textures_redraw_everything() {
    let mut core = LocalShadows::new(SIZES);
    let lights = [lamp(1, 1.0)];
    settle_all(&mut core, &lights);
    core.lost();
    assert_eq!(plan_of(&core.plan(&lights, None), 1).draw_mask(), 0b11_1111);
}

#[test]
fn an_empty_face_has_no_tile() {
    let mut core = LocalShadows::new(SIZES);
    let mut l = lamp(1, 1.0);
    l.faces[4].statics = Casters::default();
    settle_all(&mut core, &[l]);
    let p = plan_of(&core.plan(&[l], None), 1);
    assert_eq!(p.static_rects[4], None);
    assert!(p.ready, "an empty face shades lit and does not hold the fade");
}

#[test]
fn churn_leaks_no_tile() {
    // Moves, stops, resizes, movers in and out, half the reports lost: once the lights leave,
    // both atlases are empty again.
    let mut core = LocalShadows::new(SIZES);
    let mut a = lamp(1, 3.0);
    let mut b = lamp(2, 1.0);
    let mut seed = 0x1234_5678_u64;
    let mut next = || {
        seed = mix(seed, 1);
        seed
    };
    for frame in 0..500u64 {
        for l in [&mut a, &mut b] {
            let r = next();
            if r % 7 == 0 {
                l.moving = !l.moving;
            }
            if l.moving {
                l.pose = next();
            }
            if r % 11 == 0 {
                l.tile_px = [128, 256, 512, 1024][(next() % 4) as usize];
            }
            for f in 0..FACES {
                if next() % 5 == 0 {
                    l.faces[f].dynamics = if next() % 2 == 0 { casters(next(), 2) } else { Casters::default() };
                }
                if next() % 13 == 0 {
                    l.faces[f].statics = if next() % 4 == 0 { Casters::default() } else { casters(next(), 9) };
                }
                l.faces[f].seen = next() % 3 != 0;
            }
        }
        let plans = core.plan(&[a, b], Some(40));
        assert_no_overlap(&plans);
        if frame % 2 == 0 {
            confirm(&mut core, &plans);
        }
        let fill = core.stats();
        assert!(fill.static_fill <= 1.0 && fill.live_fill <= 1.0);
    }
    core.plan(&[], None);
    assert!(core.stats().static_fill < f32::EPSILON, "static tiles leaked");
    assert!(core.stats().live_fill < f32::EPSILON, "live tiles leaked");
}

/// No two faces sample or draw into overlapping rects of one atlas (a stray free would let the
/// allocator hand a live tile to another face).
fn assert_no_overlap(plans: &[(LightId, LightPlan)]) {
    let overlaps = |a: AtlasRect, b: AtlasRect| {
        a.x < b.x + b.size && b.x < a.x + a.size && a.y < b.y + b.size && b.y < a.y + a.size
    };
    for (atlas, pick) in [("static", 0), ("live", 1)] {
        let mut rects: Vec<(LightId, usize, AtlasRect)> = Vec::new();
        for (id, p) in plans {
            for f in 0..FACES {
                let mine: Vec<AtlasRect> = if pick == 0 {
                    [p.static_rects[f], p.draw_static_rects[f]].into_iter().flatten().collect()
                } else {
                    p.live_rects[f].into_iter().collect()
                };
                for r in mine {
                    for (oid, of, o) in &rects {
                        assert!(
                            (*oid, *of) == (*id, f) || !overlaps(r, *o),
                            "{atlas} rect {r:?} of {id:?} face {f} overlaps {o:?} of {oid:?} face {of}"
                        );
                    }
                    rects.push((*id, f, r));
                }
            }
        }
    }
}
