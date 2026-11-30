//! The streaming tests of `ByroRedux` `crates/renderer/src/texture_registry_tests.rs` (MIT, commit
//! `f7da2b3d6bdee6e9ba92615e474e1bbd3f8fbec2`), translated: same names, fixtures (a 64×64,
//! 7-level BC1 chain) and expectations. Their DDS byte payloads are per-level buffers here.

use std::collections::HashMap;

use super::*;
use crate::stream::budget::{BudgetSource, TextureBudget};
use crate::stream::residency::{ResidencyChange, WantedCase, WantedMip};

const WINDOW: u64 = 120;
const RETRY: u64 = 600;

/// BC1 bytes of level `l` of a 64×64 chain: 8 bytes per 4×4 block.
fn bc1_level(l: u32) -> u64 {
    let side = (64u64 >> l).max(1);
    side.div_ceil(4).pow(2) * 8
}

const BC1_FROM_0: u64 = 2744;
const BC1_FROM_3: u64 = 56;

fn policy() -> StreamPolicy {
    StreamPolicy { demote_after_frames: WINDOW, read_failure_retry_frames: RETRY }
}

/// The levels of a read from chain level `from` to the end of the 7-level chain.
fn levels_from(from: u32) -> Vec<LevelUpload> {
    (from..7).map(|level| LevelUpload { level, bytes: vec![0x5A; usize::try_from(bc1_level(level)).unwrap()] }).collect()
}

fn stream_source() -> StreamSource {
    StreamSource::new(64, 64, (0..7).map(bc1_level).collect())
}

fn registry() -> StreamRegistry {
    StreamRegistry::new(policy())
}

/// Insert a streamed texture with its floor at `floor_first`, resident from `first`.
fn insert(reg: &mut StreamRegistry, floor_first: u32, first: u32) -> TextureHandle {
    let mut r = Residency::at_floor(7, floor_first, 0);
    r.first_resident = first;
    reg.insert(stream_source(), r)
}

fn drawn(level: u32) -> WantedMip {
    WantedMip { level, case: WantedCase::Drawn, distance: 1.0 }
}

#[test]
fn fixture_sizes_match_byroredux() {
    assert_eq!((0..7).map(bc1_level).sum::<u64>(), BC1_FROM_0);
    assert_eq!((3..7).map(bc1_level).sum::<u64>(), BC1_FROM_3);
}

/// TXS-RES-002 — a promotion keeps the texture's handle: it is queued against the handle, and
/// landing it moves only the entry's resident range.
#[test]
fn promotion_keeps_handle_and_slot_count() {
    let mut reg = registry();
    let handle = insert(&mut reg, 2, 2);
    reg.reads_in_flight.insert(handle, 0);
    assert_eq!(reg.queue_promotion_bytes(handle, 0, levels_from(0)), PromotionLanding::Queued);
    let changes = reg.take_changes(u64::MAX, 64);
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].upload.iter().map(|l| l.level).collect::<Vec<_>>(), vec![0, 1], "only the new levels");
    assert_eq!(changes[0].staged_bytes, bc1_level(0) + bc1_level(1));
    assert!(reg.land(handle, changes[0].change));
    assert_eq!(reg.residency(handle).unwrap().first_resident, 0);
    assert_eq!(reg.len(), 1);
}

/// A promotion refuses bytes that don't reach its target.
#[test]
fn promotion_refuses_bytes_that_start_below_its_target() {
    let mut reg = registry();
    let handle = insert(&mut reg, 2, 2);
    assert_eq!(reg.queue_promotion_bytes(handle, 0, levels_from(1)), PromotionLanding::Unusable);
    assert_eq!(reg.pending_change_count(), 0);
    // A level of the wrong length is refused too.
    let mut bad = levels_from(0);
    bad[0].bytes.pop();
    assert_eq!(reg.queue_promotion_bytes(handle, 0, bad), PromotionLanding::Unusable);
}

/// The last release cancels a queued promotion.
#[test]
fn last_drop_cancels_queued_promotion() {
    let mut reg = registry();
    let handle = insert(&mut reg, 2, 2);
    assert_eq!(reg.queue_promotion_bytes(handle, 0, levels_from(0)), PromotionLanding::Queued);
    assert!(reg.release(handle));
    assert_eq!(reg.pending_change_count(), 0);
    assert!(!reg.release(handle), "released once");
}

/// A floor-only texture asks the host for its promotion, and the bytes the host reads back queue
/// the change.
#[test]
fn promotion_requests_round_trip_through_the_host() {
    let mut reg = registry();
    insert(&mut reg, 2, 2);
    reg.promotion_requests.push((0, 0));
    let requests = reg.take_promotion_requests(8);
    assert_eq!(requests, vec![PromotionRequest { handle: 0, target: 0 }]);
    assert!(reg.take_promotion_requests(8).is_empty(), "taken once");
    assert_eq!(reg.queue_promotion_bytes(0, 0, levels_from(2)), PromotionLanding::Unusable, "floor bytes cannot promote");
    assert_eq!(reg.queue_promotion_bytes(0, 0, levels_from(0)), PromotionLanding::Queued);
    assert_eq!(reg.pending_change_count(), 1);
    assert_eq!(reg.queue_promotion_bytes(9, 0, levels_from(0)), PromotionLanding::NothingToDo, "unknown handle");
}

/// #7129 — a promotion whose read failed is not requested again until the backoff has passed.
#[test]
fn a_failed_promotion_read_backs_off_before_it_is_requested_again() {
    let wanted = HashMap::from([(0, WantedMip { level: 0, case: WantedCase::Drawn, distance: 1.0 })]);
    for fail in ["no bytes", "short bytes"] {
        let mut reg = registry();
        insert(&mut reg, 2, 2);
        reg.set_frame(50);
        reg.apply_wanted(&wanted);
        assert_eq!(reg.take_promotion_requests(8).len(), 1, "{fail}: wanted finer, so requested");
        match fail {
            "no bytes" => reg.note_promotion_read_failed(0),
            _ => assert_eq!(reg.queue_promotion_bytes(0, 0, levels_from(2)), PromotionLanding::Unusable),
        }
        for frame in [51, 50 + RETRY - 1] {
            reg.set_frame(frame);
            reg.apply_wanted(&wanted);
            assert!(reg.take_promotion_requests(8).is_empty(), "{fail}: frame {frame} is inside the backoff");
        }
        reg.set_frame(50 + RETRY);
        reg.apply_wanted(&wanted);
        assert_eq!(reg.take_promotion_requests(8).len(), 1, "{fail}: asked for again after the backoff");
    }
}

/// TXS-WANT-005 — a demotion is queued with no upload, never coarser than the floor, and only
/// when it moves the texture.
#[test]
fn demotion_queues_from_the_header_alone() {
    let mut reg = registry();
    assert!(!reg.queue_demotion(0, 1), "not streamed");
    insert(&mut reg, 2, 0);
    assert!(!reg.queue_demotion(0, 0), "already at level 0");
    assert!(reg.queue_demotion(0, 5), "demotes, clamped to the floor");
    assert_eq!(reg.pending_change_count(), 1);
    let queued = &reg.pending[0];
    assert_eq!(queued.staged_bytes, 0, "a demotion stages nothing");
    assert_eq!((queued.change.old_first, queued.change.new_first), (0, 2));
    assert!(queued.upload.is_empty());
}

/// TXS-UP-004 — one flush takes changes in queue order while their staged bytes fit the bound,
/// and always at least one.
#[test]
fn promotion_flush_takes_in_order_within_the_byte_bound() {
    let queued = |staged_bytes| PendingChange {
        handle: 0,
        change: ResidencyChange { mip_count: 7, old_first: 2, new_first: 0 },
        upload: Vec::new(),
        staged_bytes,
    };
    let pending: Vec<PendingChange> = [300u64, 300, 500, 10].into_iter().map(queued).collect();
    assert_eq!(promotion_take_count(&pending, 600, 64), 2);
    assert_eq!(promotion_take_count(&pending, 100, 64), 1, "first always goes");
    assert_eq!(promotion_take_count(&pending, 2_000, 64), 4);
    assert_eq!(promotion_take_count(&[], 2_000, 64), 0);
    assert_eq!(promotion_take_count(&pending, 2_000, 3), 3, "the change-count cap binds even when the bytes fit");
}

/// TXS-WANT-003/004 — deficits become promotion requests ordered drawn before TLAS-only, then
/// larger deficit, then nearer; a streamed texture no instance wants is wanted at its floor.
#[test]
fn promotion_queue_orders_drawn_first() {
    let mut reg = registry();
    for _ in 0..4 {
        insert(&mut reg, 3, 3);
    }
    let want = |level, case, distance| WantedMip { level, case, distance };
    let wanted = HashMap::from([
        (0, want(2, WantedCase::TlasOnly, 1.0)),
        (1, want(1, WantedCase::Drawn, 50.0)),
        (2, want(0, WantedCase::Drawn, 80.0)),
        // handle 3 is not drawn anywhere: wanted at its floor, no request.
    ]);
    let stats = reg.apply_wanted(&wanted);
    assert_eq!((stats.deficits, stats.requests, stats.demotions), (3, 3, 0));
    assert_eq!(reg.promotion_requests, vec![(2, 0), (1, 1), (0, 2)]);
    assert_eq!(reg.source(3).unwrap().wanted, Some((3, WantedCase::Neither)));
    reg.apply_wanted(&wanted);
    assert_eq!(reg.promotion_requests.len(), 3, "rebuilt each pass, not appended to");
}

/// Ours — the load-time cap bounds the wanted level: no request finer than the cap.
#[test]
fn the_load_cap_bounds_promotions() {
    let mut reg = registry();
    let r = Residency::at_floor(7, 3, 0).capped(1);
    reg.insert(stream_source(), r);
    reg.apply_wanted(&HashMap::from([(0, drawn(0))]));
    assert_eq!(reg.promotion_requests, vec![(0, 1)]);
}

/// TXS-WANT-005 — a texture wanted coarser than it is resident is demoted only after the window,
/// and not within that many frames of its last promotion.
#[test]
fn wanted_pass_demotes_only_after_the_hysteresis_window() {
    let mut reg = registry();
    insert(&mut reg, 3, 0);
    let none = HashMap::new();
    reg.set_frame(10);
    reg.source_mut(0).unwrap().last_promoted_frame = Some(10);
    for frame in 10..10 + WINDOW {
        reg.set_frame(frame);
        assert_eq!(reg.apply_wanted(&none).demotions, 0, "frame {frame}: inside the window");
    }
    reg.set_frame(10 + WINDOW);
    assert_eq!(reg.apply_wanted(&none).demotions, 1);
    let change = reg.pending[0].change;
    assert_eq!((change.old_first, change.new_first), (0, 3), "down to the floor");
}

/// TXS-TEL-002 — landed changes are counted, and a promotion and a demotion of one texture landing
/// within the window of each other (either order) count as churn.
#[test]
fn landed_changes_count_churn_inside_the_hysteresis_window() {
    let mut reg = registry();
    insert(&mut reg, 2, 2);
    let promote = ResidencyChange { mip_count: 7, old_first: 2, new_first: 0 };
    let demote = ResidencyChange { mip_count: 7, old_first: 0, new_first: 2 };
    reg.set_frame(100);
    reg.note_change_landed(0, promote);
    assert_eq!(reg.source(0).unwrap().last_promoted_frame, Some(100));
    reg.set_frame(100 + WINDOW);
    reg.note_change_landed(0, demote);
    assert_eq!(reg.counters.churn, 0, "a demotion after the window is not churn");
    reg.set_frame(100 + 2 * WINDOW - 1);
    reg.note_change_landed(0, promote);
    assert_eq!(reg.counters.churn, 1, "promoted back inside the window");
    reg.set_frame(100 + 2 * WINDOW);
    reg.note_change_landed(0, demote);
    assert_eq!(reg.counters.churn, 2, "demoted inside the window of a promotion");
    assert_eq!((reg.counters.promotions, reg.counters.demotions), (2, 2));
    reg.note_change_landed(9, promote);
    assert_eq!(reg.counters.promotions, 3, "an unstreamed handle still counts");
    assert_eq!(reg.counters.churn, 2, "but cannot churn");
}

/// Queued demotions don't keep the settle clock running.
#[test]
fn promotions_idle_ignores_queued_demotions() {
    let mut reg = registry();
    insert(&mut reg, 3, 0);
    assert!(reg.queue_demotion(0, 3));
    assert!(reg.promotions_idle());
    insert(&mut reg, 3, 3);
    assert_eq!(reg.queue_promotion_bytes(1, 0, levels_from(0)), PromotionLanding::Queued);
    assert!(!reg.promotions_idle());
}

// ---- Budget (TXS-BUD) -------------------------------------------------------------------------

fn budget_of(bytes: u64) -> TextureBudget {
    TextureBudget { bytes, source: BudgetSource::Override, capacity_bytes: 0, reserve_bytes: 0 }
}

/// A registry of streamed textures with floors from level 3. `resident[h]` is handle `h`'s first
/// resident level.
fn budgeted_registry(resident: &[u32], budget: u64) -> StreamRegistry {
    let mut reg = registry();
    for &first in resident {
        insert(&mut reg, 3, first);
    }
    reg.set_texture_budget(Some(budget_of(budget)));
    reg
}

/// TXS-BUD-003 — over budget, the texture nothing wants is demoted first, down to its floor.
#[test]
fn over_budget_the_unwanted_texture_is_demoted_first() {
    let mut reg = budgeted_registry(&[0, 0, 0], 3 * BC1_FROM_0 - 2688);
    let stats = reg.apply_wanted(&HashMap::from([(0, drawn(0)), (2, drawn(0))]));
    assert_eq!(reg.queued_targets(), vec![(1, 3)], "handle 1: not drawn");
    assert_eq!((stats.evictions, stats.demotions), (1, 1));
    assert_eq!(reg.counters.evictions, 1);
}

/// TXS-BUD-002/003 — wanted textures are demoted one level at a time, never below the floor;
/// floors alone over the budget end the pass at the floors, with one warning.
#[test]
fn a_budget_below_the_wanted_set_demotes_to_the_floors_and_no_further() {
    let mut reg = budgeted_registry(&[0, 0], 10);
    let stats = reg.apply_wanted(&HashMap::from([(0, drawn(0)), (1, drawn(0))]));
    assert_eq!(reg.queued_targets(), vec![(0, 3), (1, 3)]);
    assert!(reg.budget_floor_warned, "floors alone exceed the budget: one warning");
    let w = stats.floor_warning.expect("warning returned");
    assert_eq!((w.budget_bytes, w.floor_bytes), (10, 2 * BC1_FROM_3));
    assert!(reg.promotion_requests.is_empty());
}

/// TXS-BUD-003 — one level at a time: only the levels the budget needs.
#[test]
fn eviction_stops_as_soon_as_the_budget_is_met() {
    let mut reg = budgeted_registry(&[0, 0], 2 * BC1_FROM_0 - 2048);
    reg.apply_wanted(&HashMap::from([(0, drawn(0)), (1, drawn(0))]));
    assert_eq!(reg.queued_targets(), vec![(0, 1)], "one level of one texture");
}

/// TXS-BUD-003 — tied textures each give up one level before any gives up a second.
#[test]
fn tied_textures_each_give_up_one_level() {
    let mut reg = budgeted_registry(&[0, 0], 2 * BC1_FROM_0 - 2049);
    reg.apply_wanted(&HashMap::from([(0, drawn(0)), (1, drawn(0))]));
    assert_eq!(reg.queued_targets(), vec![(0, 1), (1, 1)]);
}

/// TXS-BUD-003 — among tied textures, levels finer than wanted go before wanted ones.
#[test]
fn tied_textures_give_up_surplus_before_wanted_levels() {
    let mut reg = budgeted_registry(&[0, 0], 2 * BC1_FROM_0 - 2048);
    reg.apply_wanted(&HashMap::from([(0, drawn(0)), (1, drawn(1))]));
    assert_eq!(reg.queued_targets(), vec![(1, 1)]);

    let mut reg = budgeted_registry(&[0, 0], 2 * BC1_FROM_0 - 2049);
    reg.apply_wanted(&HashMap::from([(0, drawn(0)), (1, drawn(1))]));
    assert_eq!(reg.queued_targets(), vec![(0, 1), (1, 1)]);
}

/// TXS-BUD-003 / TXS-WANT-005 — the window comes before surplus.
#[test]
fn a_recent_texture_keeps_its_surplus_while_an_outside_one_loses_a_wanted_level() {
    let mut reg = budgeted_registry(&[0, 0], 2 * BC1_FROM_0 - 2048);
    reg.set_frame(1000);
    reg.source_mut(0).unwrap().last_promoted_frame = Some(990);
    reg.apply_wanted(&HashMap::from([(0, drawn(1)), (1, drawn(0))]));
    assert_eq!(reg.queued_targets(), vec![(1, 1)]);
}

/// TXS-BUD-004 — a promotion evicts only textures last wanted strictly before it.
#[test]
fn a_promotion_cannot_take_surplus_from_a_texture_wanted_this_frame() {
    let mut reg = budgeted_registry(&[3, 0], BC1_FROM_0 + BC1_FROM_3 + 100);
    reg.set_frame(10);
    let stats = reg.apply_wanted(&HashMap::from([(0, drawn(0)), (1, drawn(3))]));
    assert!(reg.promotion_requests.is_empty(), "declined");
    assert!(reg.queued_targets().is_empty(), "a declined promotion evicts nothing");
    assert_eq!((stats.declines, stats.evictions), (1, 0));
}

/// TXS-BUD-004 — nor from an older texture inside the hysteresis window.
#[test]
fn a_promotion_cannot_take_from_a_texture_inside_the_hysteresis_window() {
    let mut reg = budgeted_registry(&[3, 0], BC1_FROM_0 + BC1_FROM_3 + 100);
    reg.set_frame(1000);
    let older = reg.source_mut(1).unwrap();
    older.last_wanted_frame = 900;
    older.last_promoted_frame = Some(950);
    let stats = reg.apply_wanted(&HashMap::from([(0, drawn(0))]));
    assert!(reg.promotion_requests.is_empty(), "declined");
    assert!(reg.queued_targets().is_empty());
    assert_eq!((stats.declines, stats.evictions), (1, 0));
}

/// TXS-BUD-004 — funding follows TXS-BUD-003's order: the oldest first, then tied textures one
/// level each.
#[test]
fn funding_takes_the_oldest_first_and_ties_one_level_each() {
    let held = BC1_FROM_3 + 2 * BC1_FROM_0 + (BC1_FROM_3 + 128);
    let promotion = BC1_FROM_0 - BC1_FROM_3;
    let short_by = |short: u64| {
        let mut reg = budgeted_registry(&[3, 0, 0, 2], held + promotion - short);
        reg.set_frame(1000);
        for (handle, wanted_at) in [(1, 500), (2, 500), (3, 400)] {
            reg.source_mut(handle).unwrap().last_wanted_frame = wanted_at;
        }
        reg.apply_wanted(&HashMap::from([(0, drawn(0))]));
        assert_eq!(reg.promotion_requests, vec![(0, 0)], "short by {short}: funded");
        reg.queued_targets()
    };
    assert_eq!(short_by(100), vec![(3, 3)], "only the oldest pays");
    assert_eq!(short_by(128 + 2049), vec![(1, 1), (2, 1), (3, 3)]);
}

/// TXS-BUD-004 — two promotions funded in one pass continue the same round.
#[test]
fn a_second_funded_promotion_continues_the_round() {
    let held = 2 * BC1_FROM_3 + 2 * BC1_FROM_0;
    let promotion = BC1_FROM_0 - BC1_FROM_3;
    let mut reg = budgeted_registry(&[3, 3, 0, 0], held + promotion - 1);
    reg.set_frame(1000);
    let near = WantedMip { distance: 5.0, ..drawn(0) };
    let far = WantedMip { distance: 50.0, ..drawn(0) };
    reg.apply_wanted(&HashMap::from([(0, near), (1, far)]));
    assert_eq!(reg.promotion_requests, vec![(0, 0), (1, 0)]);
    assert_eq!(reg.queued_targets(), vec![(2, 1), (3, 1)]);
}

/// TXS-BUD-004 — a promotion that does not fit evicts the unwanted first.
#[test]
fn a_promotion_that_does_not_fit_evicts_the_unwanted_first() {
    let mut reg = budgeted_registry(&[3, 0], BC1_FROM_0 + BC1_FROM_3 + 100);
    reg.set_frame(10);
    let stats = reg.apply_wanted(&HashMap::from([(0, drawn(0))]));
    assert_eq!(reg.promotion_requests, vec![(0, 0)], "the drawn texture is promoted");
    assert_eq!(reg.queued_targets(), vec![(1, 3)], "funded by the unwanted one");
    assert_eq!((stats.declines, stats.evictions), (0, 1));
}

/// TXS-BUD-004 — when eviction cannot make room the promotion is declined, counted once, and
/// nothing thrashes.
#[test]
fn a_promotion_that_cannot_fit_is_declined_once_and_nothing_thrashes() {
    let mut reg = budgeted_registry(&[0, 3], BC1_FROM_0 + BC1_FROM_3 + 100);
    let wanted = HashMap::from([(0, drawn(0)), (1, drawn(0))]);
    for pass in 0..3 {
        let stats = reg.apply_wanted(&wanted);
        assert!(reg.promotion_requests.is_empty(), "pass {pass}: declined");
        assert!(reg.queued_targets().is_empty(), "pass {pass}: the holder is untouched");
        assert_eq!(stats.declines, u32::from(pass == 0), "counted once per episode");
    }
    assert_eq!(reg.counters.declines, 1);
    assert_eq!(reg.residency(0).unwrap().first_resident, 0);
    assert_eq!(reg.residency(1).unwrap().first_resident, 3);
}

/// Of two drawn promotions that cannot both fit, the one the queue ranks first is kept.
#[test]
fn the_higher_priority_promotion_gets_the_room() {
    let mut reg = budgeted_registry(&[3, 3], 2 * BC1_FROM_3 + (BC1_FROM_0 - BC1_FROM_3) + 100);
    let near = WantedMip { distance: 5.0, ..drawn(0) };
    let far = WantedMip { distance: 50.0, ..drawn(0) };
    let stats = reg.apply_wanted(&HashMap::from([(0, far), (1, near)]));
    assert_eq!(reg.promotion_requests, vec![(1, 0)]);
    assert_eq!((stats.requests, stats.declines), (1, 1));
}

/// No budget, no budget pass.
#[test]
fn without_a_budget_nothing_is_evicted_or_declined() {
    let mut reg = budgeted_registry(&[0, 3], 1);
    reg.set_texture_budget(None);
    let stats = reg.apply_wanted(&HashMap::from([(0, drawn(0)), (1, drawn(0))]));
    assert_eq!(reg.promotion_requests, vec![(1, 0)]);
    assert_eq!((stats.evictions, stats.declines), (0, 0));
    assert!(reg.queued_targets().is_empty());
}

/// A queued change counts against the budget even though it has not landed.
#[test]
fn queued_changes_count_against_the_budget() {
    let mut reg = budgeted_registry(&[3, 3], BC1_FROM_0 + BC1_FROM_3 + 100);
    assert_eq!(reg.queue_promotion_bytes(0, 0, levels_from(0)), PromotionLanding::Queued);
    let stats = reg.apply_wanted(&HashMap::from([(0, drawn(0)), (1, drawn(0))]));
    assert!(reg.promotion_requests.is_empty(), "handle 1 would overrun");
    assert_eq!(stats.declines, 1);
}

/// TXS-WANT-005 under pressure — the texture promoted inside the window is spared.
#[test]
fn budget_eviction_spares_a_texture_promoted_inside_the_hysteresis_window() {
    let mut reg = budgeted_registry(&[0, 0], 2 * BC1_FROM_0 - 2048);
    reg.set_frame(1000);
    reg.source_mut(0).unwrap().last_promoted_frame = Some(990);
    reg.apply_wanted(&HashMap::from([(0, drawn(0)), (1, drawn(0))]));
    assert_eq!(reg.queued_targets(), vec![(1, 1)], "handle 1 is the victim");

    let mut reg = budgeted_registry(&[0, 0], 2 * BC1_FROM_0 - 2048);
    reg.set_frame(1000);
    reg.source_mut(0).unwrap().last_promoted_frame = Some(1000 - 500);
    reg.apply_wanted(&HashMap::from([(0, drawn(0)), (1, drawn(0))]));
    assert_eq!(reg.queued_targets(), vec![(0, 1)], "outside the window: handle order");
}

/// Room for one promotion to level 0 beside one floor, and not for two.
const ROOM_FOR_ONE: u64 = BC1_FROM_0 + BC1_FROM_3 + 100;

/// A registry whose handle 0 has a promotion to level 0 being read by the host.
fn registry_reading_handle_0() -> StreamRegistry {
    let mut reg = budgeted_registry(&[3, 3], ROOM_FOR_ONE);
    reg.apply_wanted(&HashMap::from([(0, drawn(0))]));
    assert_eq!(reg.take_promotion_requests(8).len(), 1, "handle 0 is handed to the host");
    reg
}

/// TXS-BUD-008 — a promotion counts against the budget from the hand-off of its read until it
/// lands, the read fails or the texture is released.
#[test]
fn promotion_read_in_flight_counts_against_budget() {
    let mut reg = registry_reading_handle_0();
    let wanted = HashMap::from([(1, drawn(0))]);
    for pass in 0..3 {
        let stats = reg.apply_wanted(&wanted);
        assert!(reg.take_promotion_requests(8).is_empty(), "pass {pass}: no room");
        assert_eq!(stats.evictions, 0, "pass {pass}: a texture being read is not evicted");
    }
    assert_eq!(reg.queue_promotion_bytes(0, 0, levels_from(0)), PromotionLanding::Queued);
    assert!(reg.planned_bytes() <= ROOM_FOR_ONE, "planned {}", reg.planned_bytes());
    reg.apply_wanted(&wanted);
    assert!(reg.take_promotion_requests(8).is_empty(), "the queued change still counts");
    assert!(reg.planned_bytes() <= ROOM_FOR_ONE);

    for fail in ["no bytes", "short bytes"] {
        let mut reg = registry_reading_handle_0();
        match fail {
            "no bytes" => reg.note_promotion_read_failed(0),
            _ => assert_eq!(reg.queue_promotion_bytes(0, 0, levels_from(2)), PromotionLanding::Unusable),
        }
        reg.apply_wanted(&wanted);
        assert_eq!(reg.promotion_requests, vec![(1, 0)], "{fail}: handle 1 gets the room");
    }

    let mut reg = registry_reading_handle_0();
    assert!(reg.release(0));
    reg.apply_wanted(&wanted);
    assert_eq!(reg.promotion_requests, vec![(1, 0)], "released: handle 1 gets the room");
    assert_eq!(
        reg.queue_promotion_bytes(0, 0, levels_from(0)),
        PromotionLanding::NothingToDo,
        "the late read has nothing to land on"
    );
}

/// TXS-BUD-008 — a texture whose promotion is being read is not asked for again.
#[test]
fn a_texture_being_read_is_not_requested_again() {
    let mut reg = registry_reading_handle_0();
    let stats = reg.apply_wanted(&HashMap::from([(0, drawn(0))]));
    assert_eq!(stats.deficits, 1, "still short of detail");
    assert!(reg.promotion_requests.is_empty());
}

/// TXS-BUD-002 — a budget that shrinks under a read takes from others; when only the read and
/// floors are left the plan stays over until the read lands, and the next pass takes it down.
#[test]
fn a_budget_that_shrinks_under_a_read_takes_from_others_then_the_landed_texture() {
    let mut reg = budgeted_registry(&[3, 0], 2 * BC1_FROM_0);
    reg.apply_wanted(&HashMap::from([(0, drawn(0))]));
    assert_eq!(reg.take_promotion_requests(8).len(), 1);
    assert!(reg.queued_targets().is_empty(), "both fit");
    reg.set_texture_budget(Some(budget_of(ROOM_FOR_ONE)));
    reg.apply_wanted(&HashMap::new());
    assert_eq!(reg.queued_targets(), vec![(1, 3)]);

    let mut reg = registry_reading_handle_0();
    reg.set_texture_budget(Some(budget_of(100)));
    reg.apply_wanted(&HashMap::from([(0, drawn(0))]));
    assert!(reg.queued_targets().is_empty(), "the read cannot be evicted");
    assert_eq!(reg.queue_promotion_bytes(0, 0, levels_from(0)), PromotionLanding::Queued);
    assert_eq!(reg.planned_bytes(), BC1_FROM_0 + BC1_FROM_3, "as counted while reading");
    let change = reg.take_changes(u64::MAX, 64).remove(0).change;
    assert!(reg.land(0, change));
    reg.apply_wanted(&HashMap::from([(0, drawn(0))]));
    assert_eq!(reg.queued_targets(), vec![(0, 3)]);
}

/// A stale change (planned against a residency that moved) is refused at landing.
#[test]
fn a_stale_change_is_refused_at_landing() {
    let mut reg = registry();
    insert(&mut reg, 3, 3);
    assert_eq!(reg.queue_promotion_bytes(0, 1, levels_from(1)), PromotionLanding::Queued);
    let stale = ResidencyChange { mip_count: 7, old_first: 2, new_first: 0 };
    assert!(!reg.land(0, stale));
    let change = reg.take_changes(u64::MAX, 64).remove(0).change;
    assert!(reg.land(0, change));
    assert!(!reg.land(0, change), "landed once");
    assert_eq!(reg.counters.uploaded_bytes, bc1_level(1) + bc1_level(2));
}

/// The plan's output doesn't depend on the order the wanted map yields: same requests and
/// demotions from many map instances (deterministic hasher seeds differ per map).
#[test]
fn the_pass_is_independent_of_map_order() {
    let run = || {
        let mut reg = budgeted_registry(&[3, 0, 0, 3, 0], 3 * BC1_FROM_0);
        reg.set_frame(500);
        let wanted: HashMap<_, _> =
            [(0, drawn(0)), (3, WantedMip { distance: 2.0, ..drawn(1) }), (4, drawn(2))].into_iter().collect();
        reg.apply_wanted(&wanted);
        (reg.promotion_requests.clone(), reg.queued_targets())
    };
    let first = run();
    for _ in 0..16 {
        assert_eq!(run(), first);
    }
}

/// BC1 bytes of level `l` of a 2048×2048 chain (12 levels).
fn bc1_2k_level(l: u32) -> u64 {
    let side = (2048u64 >> l).max(1);
    side.div_ceil(4).pow(2) * 8
}

/// `ByroRedux` §12.6's synthetic pass: 3 000 streamed 2048² BC1 textures with their floor at
/// level 3 (256 px), resident from levels 0..=3, two thirds of them wanted at levels 0..=3 and
/// last wanted over the past 1 000 frames, the budget equal to what is resident (`over_permille`
/// 0: tight, nothing over) or that much under it. Built fresh for each timed pass, since a pass
/// queues changes.
fn synthetic_pass(over_permille: u64) -> (StreamRegistry, HashMap<TextureHandle, WantedMip>) {
    const COUNT: u32 = 3_000;
    const FRAME: u64 = 1_000;
    let mut seed: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut next = move |modulo: u64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed % modulo
    };
    let mut reg = registry();
    let mut resident = 0;
    let mut wanted = HashMap::new();
    for _ in 0..COUNT {
        let first = u32::try_from(next(4)).unwrap();
        let mut r = Residency::at_floor(12, 3, (3..12).map(bc1_2k_level).sum());
        r.first_resident = first;
        let handle = reg.insert(StreamSource::new(2048, 2048, (0..12).map(bc1_2k_level).collect()), r);
        resident += reg.source(handle).unwrap().bytes_from(first);
        reg.source_mut(handle).unwrap().last_wanted_frame = FRAME - next(FRAME);
        if next(3) != 0 {
            let level = u32::try_from(next(4)).unwrap();
            #[allow(clippy::cast_precision_loss)]
            let distance = 1.0 + next(20_000) as f32 / 100.0;
            wanted.insert(handle, WantedMip { level, case: WantedCase::Drawn, distance });
        }
    }
    reg.set_texture_budget(Some(budget_of(resident - resident * over_permille / 1_000)));
    reg.set_frame(FRAME);
    (reg, wanted)
}

/// `ByroRedux` §12.6 timed `apply_wanted` on 3 000 streamed textures, median of 301 passes:
/// 0.18 ms with the budget tight and nothing over, 0.26 ms with a quarter over budget.
#[test]
#[ignore = "measurement: apply_wanted ms over 3 000 streamed textures, median of 301 (run with --release)"]
fn apply_wanted_cost_3000_textures() {
    for (label, over_permille) in [("tight, nothing over", 0), ("a quarter over budget", 200)] {
        let mut ms = Vec::with_capacity(301);
        let mut stats = WantedStats::default();
        for _ in 0..301 {
            let (mut reg, wanted) = synthetic_pass(over_permille);
            let start = std::time::Instant::now();
            stats = std::hint::black_box(reg.apply_wanted(&wanted));
            ms.push(start.elapsed().as_secs_f64() * 1_000.0);
        }
        ms.sort_by(f64::total_cmp);
        println!(
            "apply_wanted 3000 textures, {label}: median {:.3} ms, p90 {:.3} ms (deficits {}, requests {}, evictions {}, declines {})",
            ms[150], ms[270], stats.deficits, stats.requests, stats.evictions, stats.declines
        );
    }
}
