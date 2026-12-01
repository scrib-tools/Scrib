//! `LW-COOP` headless tests, two players (crime.md "Co-op" 5-6, "Tests" Co-op): crime is per
//! player (reports, ledgers, bounty and `Pardon` name the offender only, and crime ids of two
//! players never collide), and an arrest session claims its guard (another player's request to it
//! is `Busy`; two guards hold two arrests side by side). The lock half of the spec's Co-op test
//! (both open the same chest, one `LockChanged`) is `tests_host`'s gate test.

use sf_crime::{ArrestRefusal, CrimeEffect, CrimeId, JurisdictionId, ReportEvent};
use sf_ids::{ActorKey, PlayerId};
use sf_records::RecordId;

use super::*;
use crate::arrest::OPTION_PAY;
use crate::tests_arrest as arrest;
use crate::tests_reports as reports;

fn b() -> PlayerId {
    tests_host::p1()
}

/// `SetBounty`s as (player, jurisdiction, value).
fn bounties(effects: &[CrimeEffect]) -> Vec<(PlayerId, JurisdictionId, i32)> {
    effects
        .iter()
        .filter_map(|e| match e {
            CrimeEffect::SetBounty { player, jurisdiction, value } => Some((*player, jurisdiction.clone(), *value)),
            _ => None,
        })
        .collect()
}

/// The player a settled arrest's effect is for (the Pay effects).
fn player_of(e: &CrimeEffect) -> Option<PlayerId> {
    match e {
        CrimeEffect::TakeGold { player, .. }
        | CrimeEffect::SetBounty { player, .. }
        | CrimeEffect::Confiscate { player, .. }
        | CrimeEffect::Holster { player } => Some(*player),
        CrimeEffect::Pardon(p) => Some(p.player),
        _ => None,
    }
}

#[test]
fn each_players_theft_charges_only_its_own_bounty_ledger_and_pardon() {
    let a = PlayerId::HOST;
    // A starts at 5 in jurisdiction "a" (the reports app), B at 0.
    let mut app = reports::app(vec![(reports::PASSER, 1.0)]);
    reports::steal_by(&mut app, &[a, b()], "a");
    let g = reports::got(&mut app);
    let filed: Vec<_> = g.filed.iter().map(|r| (r.offender, r.crime)).collect();
    assert_eq!(filed, vec![(a, CrimeId(1)), (b(), CrimeId(1))], "one report each, ids per player");
    let (a_report, b_report) = (g.filed[0].id, g.filed[1].id);

    // A's report arrives: A's bounty and ledger only.
    reports::update(&mut app, a_report, ReportEvent::Arrived { guard: reports::GUARD });
    let g = reports::got(&mut app);
    assert_eq!(bounties(&g.effects), vec![(a, reports::jur("a"), 15)]);
    assert_eq!(g.committed.iter().map(|c| c.player).collect::<Vec<_>>(), vec![a]);
    {
        let law = app.world().resource::<CrimeLaw>();
        assert_eq!(law.ledger(a, &reports::jur("a")).expect("A's ledger").causes.len(), 1);
        assert!(law.ledger(b(), &reports::jur("a")).is_none_or(|l| l.causes.is_empty()), "B's record is untouched");
    }

    // B's report of its own crime 1 still charges B: A's crime 1 being charged is no dedupe for B.
    reports::update(&mut app, b_report, ReportEvent::Arrived { guard: reports::GUARD });
    let g = reports::got(&mut app);
    assert_eq!(bounties(&g.effects), vec![(b(), reports::jur("a"), 10)]);

    // A's pardon names A only; B's crime stays on record.
    app.world_mut().write_message(LawCommand::Pardon { player: a, jurisdiction: reports::jur("a") });
    reports::tick(&mut app);
    let g = reports::got(&mut app);
    assert!(matches!(&g.effects[..], [CrimeEffect::Pardon(p)] if p.player == a && p.through == CrimeId(1)), "{:?}", g.effects);
    let law = app.world().resource::<CrimeLaw>();
    assert!(law.ledger(a, &reports::jur("a")).expect("A").is_pardoned(CrimeId(1)));
    assert!(!law.ledger(b(), &reports::jur("a")).expect("B").is_pardoned(CrimeId(1)));
}

#[test]
fn an_arrest_claims_its_guard_and_two_arrests_run_side_by_side() {
    let a = arrest::P;
    let other_guard = ActorKey(8);
    // A: bounty 100, 500 gold; B: bounty 50, no gold; both in "a", both at `Arrest`.
    let mut app = arrest::app(100, 500);
    {
        let mut view = app.world_mut().resource_mut::<CrimeView>();
        view.players.push(tests_host::player(b(), 2, tests_host::P1_HANDLE));
        view.current.insert(b(), arrest::jur("a"));
        view.bounties.insert((b(), arrest::jur("a")), 50);
    }
    let confront = |player, guard| ArrestRequest::Confront { player, guard, jurisdiction: arrest::jur("a") };

    arrest::send(&mut app, confront(a, arrest::GUARD));
    assert!(matches!(&arrest::events(&mut app)[..], [ArrestEvent::Opened(s)] if s.player == a && s.bounty == 100));
    // The guard is A's now: B can neither be confronted by it nor surrender to it.
    arrest::send(&mut app, confront(b(), arrest::GUARD));
    arrest::send(&mut app, ArrestRequest::Surrender { player: b(), guard: arrest::GUARD, jurisdiction: arrest::jur("a") });
    let busy = ArrestEvent::Refused { player: b(), guard: Some(arrest::GUARD), reason: ArrestRefusal::Busy };
    assert_eq!(arrest::events(&mut app), vec![busy.clone(), busy]);
    // Another guard arrests B beside A.
    arrest::send(&mut app, confront(b(), other_guard));
    let ev = arrest::events(&mut app);
    assert!(matches!(&ev[..], [ArrestEvent::Opened(s)] if s.player == b() && s.guard == other_guard && s.bounty == 50), "{ev:?}");

    // A pays: every effect is A's, and B's session stays open.
    arrest::send(&mut app, ArrestRequest::Choose { player: a, option: RecordId::new(OPTION_PAY) });
    let fx = arrest::effects(&mut app);
    assert!(!fx.is_empty());
    assert!(fx.iter().all(|e| player_of(e) == Some(a)), "{fx:?}");
    assert!(matches!(&arrest::events(&mut app)[..], [ArrestEvent::Settled { player, .. }] if *player == a));
    {
        let arrests = app.world().resource::<CrimeArrests>();
        assert!(arrests.session(a).is_none());
        assert_eq!(arrests.session(b()).map(|s| s.guard), Some(other_guard));
    }

    // The first guard is free again once B's own session ends.
    arrest::send(&mut app, ArrestRequest::Dismiss { player: b() });
    arrest::send(&mut app, confront(b(), arrest::GUARD));
    let ev = arrest::events(&mut app);
    assert!(matches!(&ev[..], [ArrestEvent::Dismissed { .. }, ArrestEvent::Opened(s)] if s.guard == arrest::GUARD), "{ev:?}");
}
