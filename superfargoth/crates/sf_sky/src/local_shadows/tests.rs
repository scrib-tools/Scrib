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

/// A budget of `casters` static casters a frame, any number of faces.
fn within(casters: u32) -> DrawBudget {
    DrawBudget { casters, faces: u32::MAX }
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

/// Movers held: a mover is drawn once where it is first seen and again only when what lies under it changes; let go, it
/// is drawn where it is now. A moving light is not held.
#[test]
fn held_movers_are_drawn_once_and_a_moving_light_goes_on() {
    let mut core = LocalShadows::new(SIZES);
    let mut l = lamp(1, 1.0);
    settle_all(&mut core, &[l]);
    core.set_hold_movers(true);
    let mut at = 100;
    let mut walk = |core: &mut LocalShadows, l: &mut LightInput| {
        (0..20)
            .map(|_| {
                at += 1;
                l.faces[0].dynamics = casters(at, 1);
                let plans = core.plan(&[*l], None);
                confirm(core, &plans);
                assert!(plan_of(&plans, 1).live_rects[0].is_some(), "it keeps a shadow");
                core.stats().dynamic_draws
            })
            .sum::<u32>()
    };
    assert_eq!(walk(&mut core, &mut l), 1, "once, when it comes");
    l.faces[0].statics.hash = 2;
    assert!((1..=2).contains(&walk(&mut core, &mut l)), "again over the changed wall");
    assert_eq!(walk(&mut core, &mut l), 0);
    core.set_hold_movers(false);
    assert_eq!(walk(&mut core, &mut l), 20, "let go: every frame");
    core.set_hold_movers(true);
    l.moving = true;
    assert!(walk(&mut core, &mut l) >= 20, "a moving light is drawn every frame");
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
    // Two lamps whose static layers go stale (the high one every frame), a budget for one face a
    // frame: static layers wait their turn (dynamic ones never wait, BG-116).
    let mut hi = lamp(1, 100.0);
    let mut lo = lamp(2, 1.0);
    settle_all(&mut core, &[hi, lo]);
    lo.faces[0].statics = casters(500, 1);
    let mut lo_drawn_at = None;
    for frame in 0..400u64 {
        hi.faces[0].statics = casters(1000 + frame, 1);
        let plans = core.plan(&[hi, lo], Some(within(1)));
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
    let plans = core.plan(&lights, Some(within(10))); // one face of 10 casters
    assert_eq!(plan_of(&plans, 2).draw_mask().count_ones(), 1);
    assert_eq!(plan_of(&plans, 1).draw_mask(), 0);
    let plans = core.plan(&lights, Some(within(1))); // under one face's cost: still one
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
    let mut live_before = [[None; FACES]; 2];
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
        let plans = core.plan(&[a, b], Some(within(40)));
        assert_no_overlap(&plans);
        // BG-235: a counted draw is in the plan, and a new live rect is drawn the frame it is sampled.
        let s = core.stats();
        assert_eq!(s.static_draws + s.dynamic_draws, planned(&plans), "frame {frame}");
        for ((_, p), before) in plans.iter().zip(&mut live_before) {
            for (f, old) in before.iter_mut().enumerate() {
                let drawn = p.live_draw_mask() & (1 << f) != 0;
                assert!(p.live_rects[f].is_none() || p.live_rects[f] == *old || drawn, "frame {frame} face {f}: an undrawn live rect is sampled");
                *old = p.live_rects[f];
            }
        }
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

/// `n` still lamps, importance falling with the id, each wanting `tile_px`.
fn lamps(n: u64, tile_px: u16) -> Vec<LightInput> {
    #[allow(clippy::cast_precision_loss)]
    (1..=n).map(|id| LightInput { tile_px, ..lamp(id, 100.0 / id as f32) }).collect()
}

/// Every light shows a static tile on all six faces, one side per light, within the fill.
fn assert_all_shadowed(core: &LocalShadows, plans: &[(LightId, LightPlan)], atlas_px: u16) {
    for (id, p) in plans {
        assert!(p.ready, "light {id:?} is shadowed");
        let sides: Vec<u16> = p.static_rects.iter().flatten().map(|r| r.size).collect();
        assert_eq!(sides.len(), FACES, "light {id:?} has all six faces");
        assert!(sides.iter().all(|s| *s == sides[0]), "one side per light: {sides:?}");
    }
    let texels: u64 = plans.iter().flat_map(|(_, p)| p.static_rects).flatten().map(|r| u64::from(r.size).pow(2)).sum();
    let cap = u64::from(atlas_px).pow(2);
    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let fill_cap = (cap as f64 * f64::from(FIT_FILL.default_value())) as u64;
    assert!(texels <= fill_cap, "{texels} texels within the fill of {cap}");
    assert_eq!(core.stats().no_tile, 0);
    assert_eq!(core.stats().queued, 0);
}

#[test]
fn an_oversubscribed_atlas_shadows_every_light() {
    // Medium: 16 lamps x 6 faces x 512² = 25 M texels wanted, a 4096² atlas holds 16.8 M.
    let sizes = AtlasSizes { static_px: 4096, live_px: 4096, min_tile: 128, max_tile: 512 };
    let mut core = LocalShadows::new(sizes);
    let lights = lamps(16, 512);
    settle_all(&mut core, &lights);
    let plans = core.plan(&lights, None);
    assert_all_shadowed(&core, &plans, 4096);
    // The room left goes to the most important: lamp 1 keeps 512, the last ones 256.
    assert_eq!(plan_of(&plans, 1).static_rects[0].map(|r| r.size), Some(512));
    assert_eq!(plan_of(&plans, 16).static_rects[0].map(|r| r.size), Some(256));

    // High: 48 lamps wanting 512 to 1024 in an 8192² atlas.
    let sizes = AtlasSizes { static_px: 8192, live_px: 8192, min_tile: 128, max_tile: 1024 };
    let mut core = LocalShadows::new(sizes);
    let mut lights = lamps(48, 1024);
    for l in lights.iter_mut().skip(12) {
        l.tile_px = 512;
    }
    settle_all(&mut core, &lights);
    let plans = core.plan(&lights, None);
    assert_all_shadowed(&core, &plans, 8192);
}

#[test]
fn lights_arriving_one_by_one_all_end_shadowed() {
    // New holders come one a frame while earlier ones hold big tiles: the earlier ones shrink,
    // each face showing its old tile until the new one is drawn.
    let sizes = AtlasSizes { static_px: 4096, live_px: 4096, min_tile: 128, max_tile: 512 };
    let mut core = LocalShadows::new(sizes);
    let all = lamps(16, 512);
    for n in 1..=all.len() {
        let lights = &all[..n];
        let plans = core.plan(lights, Some(within(256)));
        assert_no_overlap(&plans);
        confirm(&mut core, &plans);
    }
    for _ in 0..200 {
        let plans = core.plan(&all, Some(within(256)));
        assert_no_overlap(&plans);
        confirm(&mut core, &plans);
    }
    let plans = core.plan(&all, Some(within(256)));
    assert_all_shadowed(&core, &plans, 4096);
}

#[test]
fn small_importance_changes_do_not_flip_tile_sides() {
    let sizes = AtlasSizes { static_px: 4096, live_px: 4096, min_tile: 128, max_tile: 512 };
    let mut core = LocalShadows::new(sizes);
    let mut lights = lamps(16, 512);
    settle_all(&mut core, &lights);
    let before: Vec<_> = core.plan(&lights, None).into_iter().map(|(id, p)| (id, p.static_rects)).collect();
    let mut seed = 0x9E37_u64;
    for _ in 0..300 {
        for l in &mut lights {
            seed = mix(seed, 3);
            // Within 15 % of its importance: neighbours swap places in the order often.
            #[allow(clippy::cast_precision_loss)]
            let jitter = 0.85 + 0.3 * (seed % 1000) as f32 / 1000.0;
            #[allow(clippy::cast_precision_loss)]
            let base = 100.0 / l.id.0 as f32;
            l.importance = base * jitter;
        }
        let plans = core.plan(&lights, None);
        assert_eq!(plans.iter().map(|(_, p)| u32::from(p.draw_mask())).sum::<u32>(), 0, "nothing redraws");
        confirm(&mut core, &plans);
    }
    let after: Vec<_> = core.plan(&lights, None).into_iter().map(|(id, p)| (id, p.static_rects)).collect();
    assert_eq!(before, after, "every tile kept");
}

#[test]
fn a_resized_tile_shows_its_old_rect_until_its_redraw_is_confirmed() {
    let sizes = AtlasSizes { static_px: 2048, live_px: 2048, min_tile: 128, max_tile: 512 };
    let mut core = LocalShadows::new(sizes);
    // Alone, lamp 1 gets 512 tiles.
    let first = lamps(1, 512);
    settle_all(&mut core, &first);
    let old = plan_of(&core.plan(&first, None), 1).static_rects;
    assert!(old.iter().all(|r| r.is_some_and(|r| r.size == 512)));
    // Six more lamps: 42 faces x 512² overflow the 2048² atlas, so lamp 1 shrinks.
    let all = lamps(7, 512);
    let plans = core.plan(&all, None);
    let p = plan_of(&plans, 1);
    assert_eq!(p.static_rects, old, "still shows its drawn tiles");
    assert!(p.draw_static_rects.iter().flatten().all(|r| r.size < 512), "redraws into smaller ones");
    assert_ne!(p.draw_mask(), 0, "faces with room redraw first, the rest when tiles free");
    assert!(p.ready);
    assert_no_overlap(&plans);
    // Unconfirmed: the old tiles stay shown.
    let p = plan_of(&core.plan(&all, None), 1);
    assert_eq!(p.static_rects, old);
    // Confirmed: the new ones are shown.
    for _ in 0..12 {
        let plans = core.plan(&all, None);
        confirm(&mut core, &plans);
    }
    let p = plan_of(&core.plan(&all, None), 1);
    assert!(p.static_rects.iter().all(|r| r.is_some_and(|r| r.size < 512)));
    assert!(p.static_rects.iter().all(|r| !old.contains(r)), "the old tiles went back");
}

/// BG-356: a lamp coming near shrinks every lamp's tiles at once. The redraws are spread, a few faces a
/// frame, and no face is without its shadow while it waits.
#[test]
fn a_resize_of_every_lamp_is_drawn_a_few_faces_a_frame() {
    let sizes = AtlasSizes { static_px: 2048, live_px: 2048, min_tile: 128, max_tile: 512 };
    let mut core = LocalShadows::new(sizes);
    let budget = Some(DrawBudget { casters: u32::MAX, faces: 4 });
    settle_all(&mut core, &lamps(2, 512));
    let all = lamps(7, 512);
    let (mut most, mut total, mut frames) = (0, 0, 0);
    for frame in 0..200 {
        let plans = core.plan(&all, budget);
        assert_no_overlap(&plans);
        for id in 1..=2 {
            assert!(plan_of(&plans, id).static_rects.iter().all(Option::is_some), "lamp {id} keeps a shadow on every face");
        }
        let drawn = core.stats().static_draws;
        most = most.max(drawn);
        total += drawn;
        if drawn > 0 {
            frames = frame + 1;
        }
        confirm(&mut core, &plans);
    }
    assert_eq!(most, 4);
    assert!(total >= 42, "all seven lamps drawn: {total}");
    assert!(frames <= total.div_ceil(4) + 4, "{total} faces took {frames} frames");
    let plans = core.plan(&all, budget);
    assert_all_shadowed(&core, &plans, 2048);
}

#[test]
fn a_lamp_of_no_importance_is_drawn_within_a_bounded_wait() {
    // A lamp fading out of the budget (importance 0) beside a skinned NPC that redraws every frame.
    let mut core = LocalShadows::new(SIZES);
    let mut hi = lamp(1, 100.0);
    let fading = lamp(2, 0.0);
    settle_all(&mut core, &[hi]);
    let mut drawn_at = None;
    for frame in 0..400u64 {
        hi.faces[0].dynamics = casters(frame, 1);
        let plans = core.plan(&[hi, fading], Some(within(1)));
        if plan_of(&plans, 2).draw_mask() != 0 {
            drawn_at = Some(frame);
            break;
        }
        confirm(&mut core, &plans);
    }
    let floor = QUEUE_FLOOR.default_value();
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let bound = (1.0 / floor).ceil() as u64 + 1;
    let at = drawn_at.expect("the fading lamp is drawn");
    assert!(at <= bound, "drawn at frame {at}, bound {bound}");
}

#[test]
fn live_tiles_fit_the_live_atlas() {
    // 16 lamps, every face holding a walking NPC: 96 live faces in a 4096² Live Atlas.
    let sizes = AtlasSizes { static_px: 4096, live_px: 4096, min_tile: 128, max_tile: 512 };
    let mut core = LocalShadows::new(sizes);
    let mut lights = lamps(16, 512);
    settle_all(&mut core, &lights);
    for frame in 0..400u64 {
        for l in &mut lights {
            for f in 0..FACES {
                l.faces[f].dynamics = casters(frame, 1);
            }
        }
        let plans = core.plan(&lights, Some(within(4096)));
        assert_no_overlap(&plans);
        confirm(&mut core, &plans);
    }
    let plans = core.plan(&lights, Some(within(4096)));
    assert_eq!(core.stats().no_tile, 0);
    for (id, p) in &plans {
        assert_eq!(p.live_mask(), 0b11_1111, "light {id:?} has a live tile on every face");
    }
    assert!(core.stats().live_fill <= 1.0);
}

#[test]
fn statics_appearing_everywhere_at_once_end_drawn_under_a_budget() {
    // The census on arrival: 16 lamps hold big tiles for one face, then their other faces' statics
    // stream in at once, while an animated NPC moves in face 1 of each. The atlas must shrink
    // everyone while full, under a 256-caster budget, and no face may wait for a tile forever.
    // Fourteen 1024² tiles on face 0 fill the 4096² atlas to the fit before the rest arrive.
    let sizes = AtlasSizes { static_px: 4096, live_px: 4096, min_tile: 128, max_tile: 1024 };
    let mut core = LocalShadows::new(sizes);
    let mut lights = lamps(14, 1024);
    for l in &mut lights {
        for f in 1..FACES {
            l.faces[f].statics = Casters::default();
        }
        l.faces[0].statics = casters(1, 40);
    }
    settle_all(&mut core, &lights);
    for l in &mut lights {
        for f in 1..FACES {
            l.faces[f].statics = casters(2, 40);
        }
    }
    let mut settled_at = None;
    for frame in 0..600u64 {
        for l in &mut lights {
            l.faces[1].dynamics = casters(frame, 3);
        }
        let plans = core.plan(&lights, Some(within(256)));
        assert_no_overlap(&plans);
        let all_static = plans.iter().all(|(_, p)| p.ready && p.static_rects.iter().all(Option::is_some));
        if all_static && core.stats().no_tile == 0 && settled_at.is_none() {
            settled_at = Some(frame);
        }
        confirm(&mut core, &plans);
    }
    let at = settled_at.expect("every face ends with a drawn static tile");
    assert!(at < 400, "settled at frame {at}");
    // Steady state: only the NPC faces redraw, over a copy of their static layer.
    let plans = core.plan(&lights, Some(within(256)));
    for (_, p) in &plans {
        assert_eq!(p.draw_mask() & !0b10, 0);
        assert!(p.draws[1] == Draw::None || p.draws[1] == Draw::DynamicOverStatic);
    }
}

/// BG-116: a dynamic layer never waits for the budget. Ten lamps, each with a caster moving in
/// every face (cost 6 a face, 360 a frame) under a 64-caster budget: every face is redrawn every
/// frame. A static layer made stale meanwhile still lands (that face draws its static layer
/// that frame, its live layer the next).
#[test]
fn moving_casters_are_drawn_every_frame_whatever_the_budget() {
    let sizes = AtlasSizes { static_px: 4096, live_px: 4096, min_tile: 128, max_tile: 1024 };
    let mut core = LocalShadows::new(sizes);
    let mut lights = lamps(10, 256);
    settle_all(&mut core, &lights);
    let mut static_landed = None;
    for frame in 0..40u64 {
        for l in &mut lights {
            for f in 0..FACES {
                l.faces[f].dynamics = casters(frame, 5);
            }
        }
        if frame == 20 {
            lights[9].faces[3].statics = casters(9, 11);
        }
        let plans = core.plan(&lights, Some(within(64)));
        for (id, p) in &plans {
            let static_now = p.draw_mask() & !p.live_draw_mask();
            assert_eq!(p.live_draw_mask() | static_now, 0b11_1111, "frame {frame}, light {id:?}: every moving face redrawn");
            if static_now != 0 {
                assert_eq!((id.0, static_now), (10, 1 << 3), "only the stale static face");
                static_landed.get_or_insert(frame);
            }
        }
        confirm(&mut core, &plans);
    }
    assert_eq!(static_landed, Some(20), "the stale static layer lands the frame it went stale");
}

/// BG-116 (owner 2026-11-30, SH-46): a carried item's shadow moves in steps in the census. A
/// census-sized room (27 lamps, 6 faces of 30 statics each, NPCs on 8 lamps), one item at rest
/// in 4 lamps' reach, picked up and carried for 120 frames under the game's 256-caster budget:
/// prints the frames its faces were not redrawn and the longest wait.
#[test]
#[ignore = "measurement: BG-116 carried item in a busy room"]
fn measure_a_carried_item_in_a_busy_room() {
    let sizes = AtlasSizes { static_px: 4096, live_px: 4096, min_tile: 128, max_tile: 1024 };
    let mut core = LocalShadows::new(sizes);
    let item_faces: [(usize, usize); 8] = [(0, 2), (0, 3), (1, 2), (1, 3), (2, 2), (2, 3), (3, 2), (3, 3)];
    #[allow(clippy::cast_precision_loss)]
    let mut lights: Vec<LightInput> = (0..27u64)
        .map(|i| {
            let mut l = lamp(i, 1.0 / (1.0 + i as f32));
            for f in 0..FACES {
                l.faces[f].statics = casters(1000 + i * 8 + f as u64, 30);
            }
            l
        })
        .collect();
    let set = |lights: &mut Vec<LightInput>, frame: u64, carried: Option<u64>| {
        for (i, l) in lights.iter_mut().enumerate() {
            for f in 0..FACES {
                let base = 1000 + i as u64 * 8 + f as u64;
                let npc = i < 8 && f < 3;
                let item = item_faces.contains(&(i, f));
                l.faces[f].statics = if item && carried.is_none() { casters(base ^ 0xAB, 31) } else { casters(base, 30) };
                l.faces[f].dynamics = match (npc, item.then_some(carried).flatten()) {
                    (true, Some(p)) => casters(mix(frame, p), 4),
                    (true, None) => casters(frame, 3),
                    (false, Some(p)) => casters(p, 1),
                    (false, None) => Casters::default(),
                };
            }
        }
    };
    for frame in 0..400u64 {
        set(&mut lights, frame, None);
        let plans = core.plan(&lights, Some(within(256)));
        confirm(&mut core, &plans);
    }
    let (mut missed, mut run, mut longest) = (0u32, 0u32, 0u32);
    let mut draws = std::collections::BTreeMap::<&str, u32>::new();
    for frame in 400..520u64 {
        set(&mut lights, frame, Some(frame * 7919));
        let plans = core.plan(&lights, Some(within(256)));
        let s = core.stats();
        let mut all = true;
        for &(i, f) in &item_faces {
            let d = plan_of(&plans, i as u64).draws[f];
            *draws.entry(match d { Draw::None => "none", Draw::Static => "static", Draw::DynamicOverStatic => "over", Draw::DynamicAll => "all" }).or_default() += 1;
            all &= matches!(d, Draw::DynamicOverStatic | Draw::DynamicAll);
        }
        if all { run = 0 } else { missed += 1; run += 1; longest = longest.max(run) }
        if frame < 410 || frame % 20 == 0 {
            println!("frame {frame}: item faces redrawn {all}, cost {}, queued {}, oldest_wait {}", s.cost, s.queued, s.oldest_wait);
        }
        confirm(&mut core, &plans);
    }
    println!("carried 120 frames: {missed} frames with an item face not redrawn, longest run {longest}; item face draws {draws:?}");
}

/// Draws the plans hold (what the render world draws and reports).
fn planned(plans: &[(LightId, LightPlan)]) -> u32 {
    plans.iter().map(|(_, p)| p.draw_mask().count_ones()).sum()
}

/// BG-235: an animated caster redraws its face every frame, and that face's static tile is resized.
/// A face draws one layer a frame, so the static redraw takes one frame of it and the dynamic layer
/// the next; before, both were counted as drawn, the plan held only the last one, and the static
/// draw was lost, expired and planned again forever.
#[test]
fn a_static_resize_lands_under_a_caster_that_redraws_every_frame() {
    let mut core = LocalShadows::new(SIZES);
    let mut l = lamp(1, 1.0);
    let mut missed = 0;
    let mut static_draws = 0;
    for frame in 0..200u64 {
        l.faces[1].dynamics = casters(1000 + frame, 5);
        if frame == 20 {
            l.tile_px = 256;
        }
        let plans = core.plan(&[l], Some(within(256)));
        let p = plan_of(&plans, 1);
        let s = core.stats();
        assert_eq!(s.static_draws + s.dynamic_draws, planned(&plans), "frame {frame}: every counted draw is in the plan");
        if frame >= 20 {
            static_draws += u32::from(p.draws[1] == Draw::Static);
            missed += u32::from(p.live_draw_mask() & 0b10 == 0);
        }
        confirm(&mut core, &plans);
    }
    assert_eq!(core.stats().unconfirmed, 0);
    assert_eq!(static_draws, 1, "the resized static face is drawn once");
    assert_eq!(missed, 1, "its dynamic layer lags that one frame");
    let p = plan_of(&core.plan(&[l], Some(within(256))), 1);
    assert!(p.static_rects.iter().all(|r| r.is_some_and(|r| r.size == 256)), "{:?}", p.static_rects);
}

/// What a run of [`busy_room`] measured.
#[derive(Debug, Default)]
struct BusyRoom {
    /// Frames each lamp waited from its entry until it was ready.
    ready_after: Vec<u64>,
    /// Last frame a static layer was drawn, and how many were drawn in all.
    last_static: u64,
    static_draws: u32,
    /// Most static casters drawn in one frame.
    worst_static_cost: u32,
    /// Longest run of frames a face with a mover went without a dynamic draw.
    longest_lag: u32,
    end: FrameStats,
}

/// Frame the viewer of [`busy_room`] starts to walk, and the one it stops at.
const WALK: std::ops::Range<u64> = 200..500;

/// BG-235: Arrille's main room (dev log 2026-12-07, Medium: 4096² atlases, 1024² tiles). Two lamps
/// hold their tiles, twelve enter one a frame, the viewer stands, walks along them ([`WALK`]) and
/// stands again. ~45 statics a face, animated NPCs in 49 of the 84 faces (~2800 casters a frame),
/// importance falling with the distance squared, a 256-caster budget, reports two frames late as
/// with pipelined rendering.
fn busy_room(frames: u64) -> BusyRoom {
    let sizes = AtlasSizes { static_px: 4096, live_px: 4096, min_tile: 128, max_tile: 1024 };
    let mut core = LocalShadows::new(sizes);
    let mut lights = lamps(14, 1024);
    for (i, l) in lights.iter_mut().enumerate() {
        for f in 0..FACES {
            l.faces[f].statics = casters(100 + (i * FACES + f) as u64, 45);
        }
    }
    settle_all(&mut core, &lights[..2]);
    let npc = |i: usize, f: usize| (i * FACES + f) * 7 % 12 < 7;
    let mut reports: std::collections::VecDeque<(u64, Vec<(LightId, LightPlan)>)> = std::collections::VecDeque::new();
    let mut out = BusyRoom { ready_after: vec![u64::MAX; lights.len()], ..BusyRoom::default() };
    let mut lag = [[0u32; FACES]; 14];
    for frame in 0..frames {
        #[allow(clippy::cast_precision_loss)]
        let walked = (frame.clamp(WALK.start, WALK.end) - WALK.start) as f32 * 0.05;
        for (i, l) in lights.iter_mut().enumerate() {
            #[allow(clippy::cast_precision_loss)]
            let distance = (i as f32 * 1.2 - walked).hypot(1.0);
            l.importance = distance.powi(-2);
            l.tile_px = if distance < 4.0 { 1024 } else { 512 };
            for f in (0..FACES).filter(|f| npc(i, *f)) {
                l.faces[f].dynamics = casters(10_000 + frame, 57);
            }
        }
        if reports.len() == 2 {
            let (plan, plans) = reports.pop_front().expect("two in flight");
            for (id, p) in &plans {
                core.report(*id, plan, p.draw_mask() & !p.live_draw_mask(), p.live_draw_mask());
            }
        }
        let entered = lights.len().min(3 + usize::try_from(frame).unwrap_or(usize::MAX));
        let plans = core.plan(&lights[..entered], Some(within(256)));
        assert_no_overlap(&plans);
        let s = core.stats();
        out.static_draws += s.static_draws;
        out.worst_static_cost = out.worst_static_cost.max(s.static_draws * 45);
        if s.static_draws > 0 {
            out.last_static = frame;
        }
        for (i, (_, p)) in plans.iter().enumerate() {
            if p.ready {
                out.ready_after[i] = out.ready_after[i].min(frame.saturating_sub((i as u64).saturating_sub(2)));
            }
            for f in (0..FACES).filter(|f| npc(i, *f)) {
                lag[i][f] = if p.live_draw_mask() & (1 << f) != 0 { 0 } else { lag[i][f] + 1 };
                out.longest_lag = out.longest_lag.max(lag[i][f]);
            }
        }
        reports.push_back((core.frame(), plans));
    }
    out.end = core.stats();
    out
}

#[test]
fn a_busy_room_draws_its_statics_then_only_its_movers() {
    let run = busy_room(1500);
    println!("busy room: {run:?}");
    // 84 static faces of 45 casters, five a frame: 17 frames for the room. Counting the movers against
    // the budget left one face a frame (the last lamp waited 73 frames).
    assert!(run.ready_after.iter().all(|f| *f <= 20), "a lamp entering is shadowed at once: {:?}", run.ready_after);
    assert!(run.worst_static_cost <= 256, "static layers keep their budget ({})", run.worst_static_cost);
    assert_eq!(run.end.unconfirmed, 0, "every planned draw is drawn and reported");
    assert_eq!((run.end.static_draws, run.end.queued), (0, 0), "nothing static left to draw");
    assert!(run.last_static < WALK.end + 60, "the static layers settle once the viewer stands (last drawn at frame {})", run.last_static);
}
