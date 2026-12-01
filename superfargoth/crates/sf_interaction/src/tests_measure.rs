//! `IN44` measurement (ignored, prints numbers, never pass/fail): µs per fixed tick of the claim
//! table (`Claims::tick` + one `apply_batch`) and of the fire step (`step_fire`), on synthetic loads
//! from a Balmora-sized town to a dense modern one. Run in release:
//! `cargo test --release -p sf_interaction measure_ -- --ignored --nocapture --test-threads 1`.
//! Budgets (`interaction.md` "Budgets", `interaction-world-rules.md` "Budgets"): claims < 0.05 ms per
//! tick, fire < 0.1 ms per tick at a full blaze.
#![allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]

use std::time::Instant;

use glam::Vec3;
use sf_ids::ActorKey;
use sf_world::PlacementId;
use smallvec::SmallVec;

use crate::*;

/// Ticks timed per arm (10 s at 60 Hz), after `WARM` untimed ones.
const TICKS: u64 = 600;
const WARM: u64 = 60;

fn params() -> InteractParams {
    InteractParams { tick_hz: 60.0, ..InteractParams::default() }
}

/// A deterministic stream (splitmix64), so every run measures the same requests.
fn next(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Mean and max µs of `samples`.
fn stats(samples: &[f32]) -> (f32, f32) {
    let sum: f32 = samples.iter().sum();
    (sum / samples.len() as f32, samples.iter().copied().fold(0.0, f32::max))
}

/// `users` actors over `users * 2` objects of 4 slots (half of them queued, slots 0-1 one exclusion
/// group). Each tick: every holder renews, 4 % release, every idle actor tries one random slot (a
/// claim, or a ticket when the slot is queued and taken), then lease expiry; events drained as the
/// host does. Renewing every tick is a worst case (the game renews once per lease).
fn claims_arm(users: u32) -> (f32, f32, usize) {
    let p = params();
    let mut claims = Claims::new(p);
    let objects = u64::from(users) * 2;
    let plain = SlotTerms { group: None, queue: None, reach: 1.0, users: TagFilter::default(), enabled: true };
    let queued = SlotTerms { queue: Some(p.queue_capacity), ..plain.clone() };
    let grouped = SlotTerms { group: Some(1), ..plain.clone() };
    let mut rng = 0x1234_u64;
    let mut samples = Vec::new();
    let mut held = 0;
    for t in 1..=WARM + TICKS {
        let now = Tick(t);
        let mut batch = Vec::with_capacity(users as usize);
        for u in 0..users {
            let user = UserKey::Actor(ActorKey(u128::from(u) + 1));
            let roll = next(&mut rng);
            let op = if claims.hold(user).is_some() {
                if roll.is_multiple_of(25) { Op::Release } else { Op::Renew }
            } else {
                let placement = PlacementId(u128::from(roll % objects));
                let i = ((roll >> 32) % 4) as u8;
                let slot = SlotRef { placement, slot: i };
                let terms = match i {
                    0 | 1 => grouped.clone(),
                    2 if placement.0.is_multiple_of(2) => queued.clone(),
                    _ => plain.clone(),
                };
                if terms.queue.is_some() && claims.claim_on(slot).is_some() {
                    Op::Enqueue { slot, terms, tags: SmallVec::new() }
                } else {
                    Op::Claim { slot, terms, tags: SmallVec::new() }
                }
            };
            batch.push(Request { user, priority: (roll % 3) as u8, op });
        }
        let started = Instant::now();
        claims.apply_batch(&batch, now);
        claims.tick(now);
        claims.drain_events().for_each(drop);
        let us = started.elapsed().as_secs_f32() * 1e6;
        if t > WARM {
            samples.push(us);
        }
        held = (0..users).filter(|u| claims.hold(UserKey::Actor(ActorKey(u128::from(*u) + 1))).is_some()).count();
    }
    let (mean, max) = stats(&samples);
    (mean, max, held)
}

#[test]
#[ignore = "measurement: µs per tick of claims (tick + batch) for 250 / 1000 / 4000 actors"]
fn measure_claims() {
    for users in [250, 1000, 4000] {
        let (mean, max, held) = claims_arm(users);
        println!("claims {users} actors: {mean:.1} us mean, {max:.1} us max per tick; {held} holding at the end");
    }
}

const WOOD: Flammable =
    Flammable { ignite_heat: 1.0, fuel_s: 60.0, burnt_stage: Some(2), spread: true, structure: false };

/// `side x side` flammable bodies 2 m apart (inside `fire_spread_radius_m`), ids row-major.
fn grid(side: u32) -> Vec<FireBody> {
    let mut out = Vec::new();
    for r in 0..side {
        for c in 0..side {
            let pos = Vec3::new(c as f32 * 2.0, 0.0, r as f32 * 2.0);
            let placement = PlacementId(u128::from(r * side + c));
            out.push(FireBody { placement, pos, flammable: WOOD, wetness: 0.0, in_settlement: false });
        }
    }
    out
}

/// µs per `step_fire` over `side^2` resident flammables; `lit` bodies around the centre set burning
/// at tick 0 (0 = the idle cost the host pays every tick while anything flammable is resident).
/// Returns (mean, max, burning at the end, heat checks of the last tick).
fn fire_arm(side: u32, lit: u32) -> (f32, f32, usize, usize) {
    let p = params();
    let bodies = grid(side);
    let mut fire = Fire::new();
    let mut states = ObjectStates::default();
    let centre = side / 2;
    let half = lit.isqrt() / 2;
    for r in centre.saturating_sub(half)..(centre + half).min(side) {
        for c in centre.saturating_sub(half)..(centre + half).min(side) {
            states.add(PlacementId(u128::from(r * side + c)), BURNING, Ttl::UntilRemoved, Tick(0), &p);
        }
    }
    let env = FireEnv { wind: glam::Vec2::new(3.0, 0.0) };
    let mut samples = Vec::new();
    for t in 1..=WARM + TICKS {
        let started = Instant::now();
        let events = step_fire(&mut fire, &mut states, &bodies, &env, Tick(t), &p);
        let us = started.elapsed().as_secs_f32() * 1e6;
        drop(events);
        if t > WARM {
            samples.push(us);
        }
    }
    let burning = bodies.iter().filter(|b| states.has(b.placement, BURNING)).count();
    let (mean, max) = stats(&samples);
    (mean, max, burning, fire.checks())
}

#[test]
#[ignore = "measurement: µs per fire step, idle and at a full blaze, 484 / 2025 / 8100 resident flammables"]
fn measure_fire() {
    for side in [22, 45, 90] {
        let n = side * side;
        let (mean, max, _, _) = fire_arm(side, 0);
        println!("fire idle {n} flammables: {mean:.1} us mean, {max:.1} us max per tick");
        let (mean, max, burning, checks) = fire_arm(side, 64);
        println!(
            "fire blaze {n} flammables: {mean:.1} us mean, {max:.1} us max per tick; {burning} burning at the end, \
             {checks} heat checks last tick"
        );
    }
}
