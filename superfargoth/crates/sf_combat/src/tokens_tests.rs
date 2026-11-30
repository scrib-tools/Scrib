//! C6a exact tests (combat-npc.md "Tests").

use super::*;

const PLAYER: CharacterId = CharacterId(1);
const A: CharacterId = CharacterId(10);
const B: CharacterId = CharacterId(11);
const C: CharacterId = CharacterId(12);

fn tuning() -> TokenTuning {
    TokenTuning::default()
}

fn ask(who: CharacterId, placement: f32) -> TokenRequest {
    TokenRequest { who, target: PLAYER, kind: TokenKind::Melee, placement }
}

fn whats(events: &TokenEvents) -> Vec<(CharacterId, TokenEventKind)> {
    events.iter().map(|e| (e.who, e.what)).collect()
}

fn holders(book: &TokenBook) -> Vec<CharacterId> {
    book.pools.get(&(PLAYER, TokenKind::Melee)).map(|p| p.holders.iter().map(|h| h.who).collect()).unwrap_or_default()
}

#[test]
fn defaults_match_the_spec() {
    let t = tuning();
    assert_eq!(t.caps, TokenCaps { melee: 2, ranged: 2, charged: 1 });
    assert_eq!(t.max_chain, 3);
    assert_eq!(ticks(t.grant_timeout_s), 120);
    assert_eq!(ticks(t.cooldown_s), 48);
}

/// `w_dist × clamp(1 - d / reach, 0, 1) + w_wait × min(waited / cap, 1)` (+ `w_counter`).
#[test]
fn placement_formula() {
    let t = tuning();
    assert!((t.placement(1.0, 2.0, 2.0, false) - (0.5 + 0.25)).abs() < 1e-6);
    assert!((t.placement(3.0, 2.0, 10.0, false) - 0.5).abs() < 1e-6, "out of reach, waited past the cap");
    assert!((t.placement(0.0, 2.0, 0.0, true) - 1.5).abs() < 1e-6, "a counter adds w_counter");
    assert!(t.placement(f32::NAN, 2.0, 0.0, false).abs() < 1e-6);
    assert!(t.placement(1.0, 0.0, 0.0, false).abs() < 1e-6, "no reach: no distance term");
}

/// Cap 2: three requests → two grants (best placed first), one `Denied`; the same tick sees them.
#[test]
fn a_full_pool_denies_the_third() {
    let mut book = TokenBook::default();
    let ev = step(&mut book, &tuning(), &[ask(A, 0.5), ask(B, 0.6), ask(C, 0.55)], &[], Tick(0));
    assert_eq!(whats(&ev), [(B, TokenEventKind::Granted), (C, TokenEventKind::Granted), (A, TokenEventKind::Denied)]);
    assert_eq!(holders(&book), [B, C]);
    assert!(book.holds(B, PLAYER, TokenKind::Melee) && !book.holds(A, PLAYER, TokenKind::Melee));
    // Asking again while holding is a no-op.
    assert!(step(&mut book, &tuning(), &[ask(B, 0.9)], &[], Tick(1)).is_empty());
    // Another kind or target is another pool.
    let lunge = TokenRequest { kind: TokenKind::Charged, ..ask(A, 0.1) };
    let other = TokenRequest { target: CharacterId(2), ..ask(A, 0.1) };
    assert_eq!(whats(&step(&mut book, &tuning(), &[lunge, other], &[], Tick(2))), [(A, TokenEventKind::Granted), (A, TokenEventKind::Granted)]);
}

/// Steal: a requester placed over the worst uncommitted holder by more than the margin takes its token;
/// within the margin it is denied; a committed holder is never robbed.
#[test]
fn steal_by_placement_and_margin_keeps_committed_holders() {
    let t = tuning();
    let mut book = TokenBook::default();
    step(&mut book, &t, &[ask(A, 0.3), ask(B, 0.6)], &[], Tick(0));
    assert_eq!(whats(&step(&mut book, &t, &[ask(C, 0.45)], &[], Tick(1))), [(C, TokenEventKind::Denied)], "0.45 is not over 0.3 + 0.2");
    let ev = step(&mut book, &t, &[ask(C, 0.55)], &[], Tick(2));
    assert_eq!(whats(&ev), [(A, TokenEventKind::Stolen { by: C }), (C, TokenEventKind::Granted)]);
    assert_eq!(holders(&book), [B, C], "granted best first; the thief takes the victim's place");
    assert_eq!(book.holder(C, PLAYER, TokenKind::Melee).unwrap().since, Tick(2));
    // Robbed is a release: A cools down.
    assert!(book.cooldowns.contains_key(&(A, PLAYER, TokenKind::Melee)));

    // Both committed: nobody can be robbed, whatever the placement.
    assert!(book.commit(B, PLAYER, TokenKind::Melee) && book.commit(C, PLAYER, TokenKind::Melee));
    assert_eq!(whats(&step(&mut book, &t, &[ask(CharacterId(13), 5.0)], &[], Tick(3))), [(CharacterId(13), TokenEventKind::Denied)]);
    assert!(!book.commit(A, PLAYER, TokenKind::Melee), "no hold, nothing to commit");
}

/// Released at recovery start unless a chain continuation is committed; forced at `max_chain` moves.
#[test]
fn release_at_recovery_kept_through_a_chain_forced_at_max_chain() {
    let t = tuning();
    let mut book = TokenBook::default();
    step(&mut book, &t, &[ask(A, 0.5)], &[], Tick(0));
    let melee = TokenKind::Melee;
    assert!(book.commit(A, PLAYER, melee));
    assert_eq!(book.at_recovery(A, PLAYER, melee, true, &t), None, "move 1 of 3, chain committed: kept");
    let first = book.at_recovery(A, PLAYER, melee, false, &t);
    assert_eq!(first, Some(TokenRelease::Hold { who: A, target: PLAYER, kind: melee, reason: ReleaseReason::Recovery }));
    book.commit(A, PLAYER, melee);
    assert_eq!(book.at_recovery(A, PLAYER, melee, true, &t), None, "move 2");
    book.commit(A, PLAYER, melee);
    let capped = book.at_recovery(A, PLAYER, melee, true, &t).expect("move 3: the cap");
    assert_eq!(capped, TokenRelease::Hold { who: A, target: PLAYER, kind: melee, reason: ReleaseReason::ChainCap });
    let ev = step(&mut book, &t, &[], &[capped], Tick(30));
    assert_eq!(whats(&ev), [(A, TokenEventKind::Released(ReleaseReason::ChainCap))]);
    assert!(book.pools.is_empty(), "an empty pool is dropped");
    assert_eq!(book.at_recovery(A, PLAYER, melee, false, &t), None, "no hold");
}

/// Grant timeout (uncommitted, strictly past 2 s = 120 ticks) and hold max (past 6 s, committed too).
#[test]
fn timeouts_expire_and_end_holds() {
    let t = tuning();
    let mut book = TokenBook::default();
    step(&mut book, &t, &[ask(A, 0.5), ask(B, 0.5)], &[], Tick(0));
    book.commit(B, PLAYER, TokenKind::Melee);
    assert!(step(&mut book, &t, &[], &[], Tick(120)).is_empty(), "at the timeout: still held");
    assert_eq!(whats(&step(&mut book, &t, &[], &[], Tick(121))), [(A, TokenEventKind::Expired)]);
    assert!(step(&mut book, &t, &[], &[], Tick(360)).is_empty());
    assert_eq!(whats(&step(&mut book, &t, &[], &[], Tick(361))), [(B, TokenEventKind::Released(ReleaseReason::HoldMax))]);
    assert!(book.pools.is_empty());
}

/// After a release the fighter waits `cooldown_s` (48 ticks) before asking the same pool; other pools are open.
#[test]
fn cooldown_blocks_the_same_pool_only() {
    let t = tuning();
    let mut book = TokenBook::default();
    step(&mut book, &t, &[ask(A, 0.5)], &[], Tick(0));
    let release = TokenRelease::Hold { who: A, target: PLAYER, kind: TokenKind::Melee, reason: ReleaseReason::Recovery };
    step(&mut book, &t, &[], &[release], Tick(10));
    assert_eq!(whats(&step(&mut book, &t, &[ask(A, 0.5)], &[], Tick(57))), [(A, TokenEventKind::Denied)]);
    let lunge = TokenRequest { kind: TokenKind::Charged, ..ask(A, 0.5) };
    assert_eq!(whats(&step(&mut book, &t, &[lunge], &[], Tick(57))), [(A, TokenEventKind::Granted)]);
    assert_eq!(whats(&step(&mut book, &t, &[ask(A, 0.5)], &[], Tick(58))), [(A, TokenEventKind::Granted)]);
    assert!(!book.cooldowns.contains_key(&(A, PLAYER, TokenKind::Melee)), "spent cooldowns are dropped");
}

/// A stagger (reaction) or death releases every hold of the fighter; a lost target drops its pools.
#[test]
fn stagger_death_and_target_loss_release() {
    let t = tuning();
    let mut book = TokenBook::default();
    let lunge = TokenRequest { kind: TokenKind::Charged, ..ask(A, 0.5) };
    step(&mut book, &t, &[ask(A, 0.5), lunge, ask(B, 0.4)], &[], Tick(0));
    let ev = step(&mut book, &t, &[], &[TokenRelease::Fighter { who: A, reason: ReleaseReason::Reaction }], Tick(5));
    assert_eq!(whats(&ev), [(A, TokenEventKind::Released(ReleaseReason::Reaction)), (A, TokenEventKind::Released(ReleaseReason::Reaction))]);
    assert_eq!(holders(&book), [B]);
    let ev = step(&mut book, &t, &[], &[TokenRelease::Fighter { who: B, reason: ReleaseReason::Death }], Tick(6));
    assert_eq!(whats(&ev), [(B, TokenEventKind::Released(ReleaseReason::Death))]);

    step(&mut book, &t, &[ask(C, 0.5)], &[], Tick(7));
    let ev = step(&mut book, &t, &[ask(CharacterId(13), 0.5)], &[TokenRelease::Target { target: PLAYER }], Tick(8));
    assert_eq!(whats(&ev), [(C, TokenEventKind::Released(ReleaseReason::TargetLost)), (CharacterId(13), TokenEventKind::Granted)]);
    assert!(book.cooldowns.keys().all(|(_, t, _)| *t != PLAYER), "a lost target leaves no cooldowns");
    assert_eq!(holders(&book), [CharacterId(13)], "a request after the loss starts a fresh pool");
}

/// The same inputs in shuffled order give the identical book and events (sorted processing; ties to the lower id).
#[test]
fn shuffled_inputs_give_the_same_book() {
    let t = tuning();
    let reqs = [ask(C, 0.5), ask(A, 0.5), ask(B, 0.5), TokenRequest { kind: TokenKind::Charged, ..ask(B, 0.2) }, ask(CharacterId(14), 0.9)];
    let mut first = TokenBook::default();
    let ev1 = step(&mut first, &t, &reqs, &[], Tick(0));
    let mut reversed = reqs;
    reversed.reverse();
    let mut second = TokenBook::default();
    let ev2 = step(&mut second, &t, &reversed, &[], Tick(0));
    assert_eq!(first, second);
    assert_eq!(ev1, ev2);
    assert_eq!(holders(&first), [CharacterId(14), A], "best placed, then the lower id of the ties");
}

/// Host state round-trips (postcard, as the net layer would send it).
#[test]
fn the_book_round_trips() {
    let t = tuning();
    let mut book = TokenBook::default();
    step(&mut book, &t, &[ask(A, 0.5), ask(B, 0.4)], &[], Tick(0));
    book.commit(A, PLAYER, TokenKind::Melee);
    step(&mut book, &t, &[], &[TokenRelease::Fighter { who: B, reason: ReleaseReason::Takeover }], Tick(3));
    let bytes = postcard::to_allocvec(&book).unwrap();
    let back: TokenBook = postcard::from_bytes(&bytes).unwrap();
    assert_eq!(back, book);
    assert_eq!(back.cooldowns.len(), 1);
}

/// A live edit of the cap applies at once: holders over a lowered cap keep their tokens, new ones wait.
#[test]
fn a_lowered_cap_keeps_holders_and_denies_newcomers() {
    let mut t = tuning();
    let mut book = TokenBook::default();
    step(&mut book, &t, &[ask(A, 0.5), ask(B, 0.5)], &[], Tick(0));
    book.commit(A, PLAYER, TokenKind::Melee);
    book.commit(B, PLAYER, TokenKind::Melee);
    t.caps.melee = 1;
    assert_eq!(whats(&step(&mut book, &t, &[ask(C, 0.5)], &[], Tick(1))), [(C, TokenEventKind::Denied)]);
    assert_eq!(book.pools[&(PLAYER, TokenKind::Melee)].cap, 1);
    assert_eq!(holders(&book), [A, B]);
}
