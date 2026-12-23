//! `LW1` stolen-goods tests (crime.md "Tests", Ledger; "Fences and stolen goods in services").

use glam::{IVec3, Vec3};
use sf_coords::WorldPos;
use sf_ids::ActorKey;
use sf_records::RecordId;
use sf_rpg::service::{Side, TradeLine};
use sf_rpg::{Attrs, Holder, PlayerId, StackId};

use crate::{
    CONFISCATE_LABEL, Confiscated, Cooling, FenceRules, MerchantView, NoFences, OwnerKey, REFUSE_LABEL, SaleLine,
    StolenLedger, StolenRefusal, Taken, VetoPolicy, fence_price, sale_price, stolen_veto,
};

const ARRILLE: ActorKey = ActorKey(7);
const FARGOTH: ActorKey = ActorKey(9);

fn id(s: &str) -> RecordId {
    RecordId::new(s)
}

fn at(x: f32) -> WorldPos {
    WorldPos::new(IVec3::ZERO, Vec3::new(x, 0.0, 0.0))
}

fn take(item: &str, owner: OwnerKey, count: u32, day: u32) -> Taken {
    Taken { item: id(item), owner, count, day, at: at(0.0), currency: false, victim_dead: false }
}

fn arrille() -> OwnerKey {
    OwnerKey::Actor(ARRILLE)
}

fn fargoth() -> OwnerKey {
    OwnerKey::Actor(FARGOTH)
}

fn guild() -> OwnerKey {
    OwnerKey::Faction(id("fighters guild"))
}

#[test]
fn record_taken_skips_currency_dead_victims_and_nothing() {
    let mut l = StolenLedger::default();
    assert!(!l.record_taken(Taken { currency: true, ..take("gold_001", arrille(), 50, 0) }));
    assert!(!l.record_taken(Taken { victim_dead: true, ..take("ring", arrille(), 1, 0) }));
    assert!(!l.record_taken(take("ring", arrille(), 0, 0)));
    assert!(l.is_empty());
    assert!(l.record_taken(take("ring", arrille(), 2, 0)));
    assert_eq!(l.stolen_count(&id("ring")), 2);
}

#[test]
fn stolen_from_matches_the_merchant_or_its_faction() {
    let mut l = StolenLedger::default();
    l.record_taken(take("ring", arrille(), 2, 0));
    l.record_taken(take("ring", guild(), 3, 0));
    l.record_taken(take("ring", fargoth(), 5, 0));
    assert_eq!(l.stolen_count(&id("ring")), 10);
    assert_eq!(l.stolen_from(&id("ring"), ARRILLE, None), 2);
    assert_eq!(l.stolen_from(&id("ring"), ARRILLE, Some(&id("Fighters Guild"))), 5);
    assert_eq!(l.stolen_from(&id("ring"), ActorKey(99), Some(&id("fighters guild"))), 3);
    assert_eq!(l.stolen_from(&id("bread"), ARRILLE, None), 0);
}

#[test]
fn reconcile_clamps_to_what_is_held_oldest_first_across_owners() {
    let mut l = StolenLedger::default();
    l.record_taken(take("ring", fargoth(), 2, 5));
    l.record_taken(take("ring", arrille(), 3, 1));
    l.record_taken(take("ring", arrille(), 4, 3));
    // Holds 9 -> keeps all; holds 5 -> the 4 oldest go: day 1 (3) then 1 of day 3.
    l.reconcile(&id("ring"), 9);
    assert_eq!(l.stolen_count(&id("ring")), 9);
    l.reconcile(&id("ring"), 5);
    assert_eq!(l.stolen_count(&id("ring")), 5);
    let lots: Vec<(OwnerKey, u32, u32)> =
        l.iter().flat_map(|(_, o, lots)| lots.iter().map(move |x| (o.clone(), x.day, x.count))).collect();
    assert_eq!(lots, vec![(arrille(), 3, 3), (fargoth(), 5, 2)]);
    l.reconcile(&id("ring"), 0);
    assert!(l.is_empty());
}

#[test]
fn cool_drops_by_age_or_distance_never_when_permanent() {
    let mut l = StolenLedger::default();
    l.record_taken(take("ring", arrille(), 1, 0));
    l.record_taken(Taken { at: at(100.0), ..take("cup", arrille(), 1, 4) });
    let modern = Cooling::Modern { days: 7, distance_m: 500.0 };

    let mut perm = l.clone();
    perm.cool(1000, Some(at(1.0e5)), Cooling::Permanent);
    assert_eq!(perm, l);

    // Day 6: nothing is 7 days old, the player is near.
    l.cool(6, Some(at(50.0)), modern);
    assert_eq!(l.stolen_count(&id("ring")) + l.stolen_count(&id("cup")), 2);
    // Day 7: the ring (day 0) is exactly 7 days old and goes.
    l.cool(7, None, modern);
    assert_eq!((l.stolen_count(&id("ring")), l.stolen_count(&id("cup"))), (0, 1));
    // 499 m from the cup's spot keeps it, 500 m drops it.
    l.cool(7, Some(at(599.0)), modern);
    assert_eq!(l.stolen_count(&id("cup")), 1);
    l.cool(7, Some(at(600.0)), modern);
    assert!(l.is_empty());

    // distance_m 0 = no distance rule.
    let mut far = StolenLedger::default();
    far.record_taken(take("ring", arrille(), 1, 0));
    far.cool(1, Some(at(1.0e6)), Cooling::Modern { days: 7, distance_m: 0.0 });
    assert_eq!(far.stolen_count(&id("ring")), 1);
}

#[test]
fn confiscate_follows_map_order_against_what_is_held() {
    let mut l = StolenLedger::default();
    l.record_taken(take("ring", guild(), 3, 0));
    l.record_taken(take("ring", fargoth(), 2, 0));
    l.record_taken(take("ring", arrille(), 2, 0));
    l.record_taken(take("bread", arrille(), 1, 0));
    // Holds 4 rings (sold 3 meanwhile, Classic never reconciled) and the bread.
    let out = l.confiscate(|item| if *item == id("ring") { 4 } else { 1 });
    assert_eq!(
        out,
        vec![
            Confiscated { item: id("bread"), owner: arrille(), count: 1 },
            // Actors (by key) before factions: Arrille 2, Fargoth 2, the guild nothing left.
            Confiscated { item: id("ring"), owner: arrille(), count: 2 },
            Confiscated { item: id("ring"), owner: fargoth(), count: 2 },
        ]
    );
    assert!(l.is_empty());
}

#[test]
fn take_from_gives_back_at_most_what_was_stolen() {
    let mut l = StolenLedger::default();
    l.record_taken(take("ring", arrille(), 2, 0));
    l.record_taken(take("ring", arrille(), 1, 1));
    assert_eq!(l.take_from(&id("ring"), &arrille(), 2), 2);
    assert_eq!(l.stolen_count(&id("ring")), 1);
    assert_eq!(l.take_from(&id("ring"), &arrille(), 5), 1);
    assert!(l.is_empty());
    assert_eq!(l.take_from(&id("ring"), &fargoth(), 1), 0);
}

fn sell(item: &str, count: u32) -> TradeLine {
    TradeLine {
        side: Side::Sell,
        source: Holder::Player(PlayerId::HOST),
        stack: StackId(0),
        item: id(item),
        attrs: Attrs::new(),
        count,
        price: 10,
    }
}

fn merchant(actor: ActorKey) -> MerchantView {
    MerchantView { actor, faction: None, keys: Vec::new() }
}

struct FenceAll;
impl FenceRules for FenceAll {
    fn price_mult(&self, _m: &MerchantView, _i: &RecordId) -> Option<f32> {
        Some(0.5)
    }
}

#[test]
fn the_victim_confiscates_in_both_presets() {
    let mut l = StolenLedger::default();
    l.record_taken(take("ring", arrille(), 2, 0));
    let want = StolenRefusal::Confiscate(vec![Confiscated { item: id("ring"), owner: arrille(), count: 2 }]);
    for policy in [VetoPolicy::VictimOnly, VetoPolicy::Hot] {
        assert_eq!(stolen_veto(&l, &[sell("ring", 2)], |_| 2, &merchant(ARRILLE), &NoFences, policy), Err(want.clone()));
    }
    let veto = want.to_deal_veto();
    assert_eq!(veto.reason.0, id(CONFISCATE_LABEL));
    assert!(veto.effects.is_empty());
    // The victim's faction counts as the victim.
    let mut g = StolenLedger::default();
    g.record_taken(take("ring", guild(), 1, 0));
    let m = MerchantView { actor: ActorKey(42), faction: Some(id("fighters guild")), keys: Vec::new() };
    assert!(matches!(
        stolen_veto(&g, &[sell("ring", 1)], |_| 1, &m, &NoFences, VetoPolicy::VictimOnly),
        Err(StolenRefusal::Confiscate(_))
    ));
}

#[test]
fn classic_sells_to_others_modern_refuses_unless_a_fence() {
    let mut l = StolenLedger::default();
    l.record_taken(take("ring", arrille(), 1, 0));
    let lines = [sell("ring", 1)];
    assert_eq!(stolen_veto(&l, &lines, |_| 1, &merchant(FARGOTH), &NoFences, VetoPolicy::VictimOnly), Ok(()));
    let refused = stolen_veto(&l, &lines, |_| 1, &merchant(FARGOTH), &NoFences, VetoPolicy::Hot);
    assert_eq!(refused, Err(StolenRefusal::Refuse(vec![id("ring")])));
    assert_eq!(refused.unwrap_err().to_deal_veto().reason.0, id(REFUSE_LABEL));
    assert_eq!(stolen_veto(&l, &lines, |_| 1, &merchant(FARGOTH), &FenceAll, VetoPolicy::Hot), Ok(()));
}

#[test]
fn modern_sells_honest_copies_first_and_ignores_buys_and_cooled_goods() {
    let mut l = StolenLedger::default();
    l.record_taken(take("ring", arrille(), 2, 0));
    // Holds 5, 2 stolen: selling 3 is honest, selling 4 touches a hot one.
    assert_eq!(stolen_veto(&l, &[sell("ring", 3)], |_| 5, &merchant(FARGOTH), &NoFences, VetoPolicy::Hot), Ok(()));
    assert!(stolen_veto(&l, &[sell("ring", 2), sell("ring", 2)], |_| 5, &merchant(FARGOTH), &NoFences, VetoPolicy::Hot).is_err());
    // A buy line is never checked.
    let buy = TradeLine { side: Side::Buy, ..sell("ring", 5) };
    assert_eq!(stolen_veto(&l, &[buy], |_| 2, &merchant(ARRILLE), &NoFences, VetoPolicy::Hot), Ok(()));
    // Cooled goods sell anywhere, even to the victim.
    l.cool(30, None, Cooling::Modern { days: 7, distance_m: 0.0 });
    assert_eq!(stolen_veto(&l, &[sell("ring", 2)], |_| 2, &merchant(ARRILLE), &NoFences, VetoPolicy::Hot), Ok(()));
}

#[test]
fn fence_price_floors_and_never_goes_negative() {
    assert_eq!(fence_price(101, 1, 0.5), 50);
    assert_eq!(fence_price(100, 1, 1.0), 100);
    assert_eq!(fence_price(100, 1, -1.0), 0);
}

#[test]
fn a_fence_pays_at_least_one_a_piece_and_never_more_than_the_honest_price() {
    assert_eq!((fence_price(1, 1, 0.5), fence_price(3, 3, 0.5), fence_price(4, 3, 0.5)), (1, 3, 3));
    assert_eq!(fence_price(2, 5, 0.5), 2, "five pieces the honest shop gives 2 for");
    assert_eq!(fence_price(7, 2, 0.5), 3, "above 1 a piece it is the share");
    assert_eq!((fence_price(0, 3, 0.5), fence_price(1, 1, 0.0), fence_price(1, 1, f32::NAN)), (0, 0, 0));
}

/// Pins worth 1, three of five stolen, on one line and split over two: honest ones first, 1 for each hot one.
#[test]
fn hot_pieces_worth_one_are_paid_on_one_line_and_on_two() {
    struct Half;
    impl FenceRules for Half {
        fn price_mult(&self, _: &MerchantView, _: &RecordId) -> Option<f32> {
            Some(0.5)
        }
    }
    let mut l = StolenLedger::default();
    l.record_taken(take("pin", fargoth(), 3, 0));
    let pin = RecordId::new("pin");
    let pays = |before, count, worth: i64| {
        let line = SaleLine { item: &pin, before, count, held: 5 };
        sale_price(&l, line, &merchant(ARRILLE), &Half, VetoPolicy::Hot, |n| i64::from(n) * worth)
    };
    assert_eq!(pays(0, 5, 1), 5);
    assert_eq!((pays(0, 3, 1), pays(3, 2, 1)), (3, 2));
    assert_eq!((pays(0, 4, 1), pays(4, 1, 1)), (4, 1));
    assert_eq!(pays(0, 5, 0), 0, "worth nothing, honest or not");
}

/// What leaves takes the stolen pieces the honest ones do not cover, with their day; they come back as they were.
#[test]
fn stolen_lots_leave_with_the_pieces_and_come_back() {
    let mut l = StolenLedger::default();
    let ring = RecordId::new("ring");
    let at = WorldPos::default();
    for (day, count) in [(3, 1), (5, 2)] {
        l.record_taken(Taken { item: ring.clone(), owner: OwnerKey::Actor(FARGOTH), count, day, at, currency: false, victim_dead: false });
    }
    let whole = l.clone();
    assert!(l.leave(&ring, 2, 5).is_empty(), "two honest copies go first");
    let lots = l.leave(&ring, 2, 3);
    assert_eq!((lots.iter().map(|(_, l)| (l.day, l.count)).collect::<Vec<_>>(), l.stolen_count(&ring)), (vec![(3, 1), (5, 1)], 1));
    l.put_back(&ring, lots);
    assert_eq!((l.stolen_count(&ring), l.stolen_from(&ring, FARGOTH, None)), (whole.stolen_count(&ring), 3));
}
