//! `A1` tests (crime-adapter.md "Tests": Ownership, Stolen; exact vs `OpenMW` MM 78-106, 886-925,
//! 982-1135 at `ca5e2576`).

use sf_coords::WorldPos;
use sf_crime::{
    ActorTargetState, Confiscated, Cooling, LockConfig, LockState, OwnerKey, Ownership, OwnershipVerdict, StandardLockRules,
    StolenLedger, UseVerdict, VetoPolicy,
};
use sf_ids::ActorKey;
use sf_records::RecordId;

use crate::{
    CONFISCATED_LOCK_LEVEL, MwStolenRules, MwTake, MwTaken, MwTarget, MwTheft, MwUse, confiscate_to_chest, give_back,
    give_back_key, is_allowed_to_use, is_gold, is_item_stolen_from, is_lifted, is_owned, item_taken, merchant_view,
    ownership, theft_value,
};

const RULES: StandardLockRules =
    StandardLockRules(LockConfig { tier_levels: [20, 40, 60, 80], hp_per_level: 2, skill: None });
const PLAYER: ActorKey = ActorKey(1);
const FARGOTH: ActorKey = ActorKey(9);

fn id(s: &str) -> RecordId {
    RecordId::new(s)
}

/// Content ownership as A0 reads it (`fargoth` placed at 9).
fn own(owner: Option<&str>, global: Option<&str>, faction: Option<&str>, rank: Option<i32>) -> Ownership {
    ownership(owner, global, faction, rank, |npc| (npc == "fargoth").then_some(sf_world::PlacementId(9)))
}

fn owned_by_fargoth() -> OwnershipVerdict {
    OwnershipVerdict::Owned { owner: OwnerKey::Actor(FARGOTH), victim: Some(FARGOTH) }
}

fn mages() -> OwnershipVerdict {
    OwnershipVerdict::Owned { owner: OwnerKey::Faction(id("mages")), victim: None }
}

#[test]
fn is_owned_matches_openmw() {
    let free = OwnershipVerdict::Free;
    assert_eq!(is_owned(&own(Some("Fargoth"), None, None, None), PLAYER, None, false), owned_by_fargoth());
    assert_eq!(is_owned(&own(Some("player"), None, None, None), PLAYER, None, false), free, "the player's own");
    let guild = own(None, None, Some("Mages"), Some(3));
    assert_eq!(is_owned(&guild, PLAYER, Some(2), false), mages(), "member below INDX");
    assert_eq!(is_owned(&guild, PLAYER, Some(3), false), free, "member at INDX");
    assert_eq!(is_owned(&guild, PLAYER, None, false), mages(), "non-member");
    // BNAM global set to 1 frees both kinds.
    let globals = |g: &RecordId| i32::from(*g == id("freehouse"));
    let actor_lifted = own(Some("fargoth"), Some("FreeHouse"), None, None);
    let guild_lifted = own(None, Some("FreeHouse"), Some("Mages"), Some(3));
    assert!(is_lifted(&actor_lifted, globals) && is_lifted(&guild_lifted, globals));
    assert!(!is_lifted(&own(Some("fargoth"), Some("other"), None, None), globals), "a global at 0 frees nothing");
    assert_eq!(is_owned(&actor_lifted, PLAYER, None, true), free);
    assert_eq!(is_owned(&guild_lifted, PLAYER, None, true), free);
}

fn use_of(target: MwTarget<'_>, verdict: OwnershipVerdict, sneaking: bool) -> UseVerdict {
    is_allowed_to_use(&MwUse { target, base: "chest_small_01", has_tooltip: true, verdict, sneaking })
}

fn crime_fargoth() -> UseVerdict {
    UseVerdict::Crime { owner: Some(OwnerKey::Actor(FARGOTH)), victim: Some(FARGOTH) }
}

#[test]
fn is_allowed_to_use_matches_openmw() {
    let door = |locked, trapped| MwTarget::Door { locked, trapped };
    assert_eq!(use_of(door(false, false), owned_by_fargoth(), false), UseVerdict::Allowed, "unlocked untrapped door");
    assert_eq!(use_of(door(true, false), owned_by_fargoth(), false), crime_fargoth(), "locked owned door");
    assert_eq!(use_of(door(false, true), owned_by_fargoth(), false), crime_fargoth(), "trapped owned door");
    assert_eq!(use_of(door(true, false), OwnershipVerdict::Free, false), UseVerdict::Allowed, "locked unowned door");
    // No tooltip: free even when owned.
    let hidden = MwUse { target: MwTarget::Object, base: "x", has_tooltip: false, verdict: owned_by_fargoth(), sneaking: false };
    assert_eq!(is_allowed_to_use(&hidden), UseVerdict::Allowed);
    // Activators: only beds are owned.
    let act = |script| MwTarget::Activator { script };
    assert_eq!(use_of(act(Some("LeverScript")), owned_by_fargoth(), false), UseVerdict::Allowed);
    assert_eq!(use_of(act(None), owned_by_fargoth(), false), UseVerdict::Allowed);
    assert_eq!(use_of(act(Some("BedActivate")), owned_by_fargoth(), false), crime_fargoth(), "an owned bed");
    assert_eq!(use_of(act(Some("bedActivate")), owned_by_fargoth(), false), crime_fargoth(), "case-insensitive");
    // NPC targets: its inventory belongs to it.
    let npc = |s| MwTarget::Npc(s);
    let inv = || is_owned(&Ownership::inventory_of(FARGOTH), PLAYER, None, false);
    assert_eq!(use_of(npc(ActorTargetState::Awake), inv(), true), crime_fargoth(), "sneaking: the pickpocket gate");
    assert_eq!(use_of(npc(ActorTargetState::Awake), inv(), false), UseVerdict::Allowed);
    assert_eq!(use_of(npc(ActorTargetState::KnockedOut), inv(), false), crime_fargoth(), "knocked down");
    assert_eq!(use_of(npc(ActorTargetState::InCombat), inv(), true), UseVerdict::Allowed, "in combat");
    assert_eq!(use_of(npc(ActorTargetState::Dead), inv(), true), UseVerdict::Allowed, "dead");
    // Objects: the ownership verdict; the evidence chest never.
    assert_eq!(use_of(MwTarget::Object, owned_by_fargoth(), false), crime_fargoth());
    assert_eq!(use_of(MwTarget::Object, OwnershipVerdict::Free, false), UseVerdict::Allowed);
    let chest = |verdict| {
        is_allowed_to_use(&MwUse { target: MwTarget::Object, base: "Stolen_Goods", has_tooltip: true, verdict, sneaking: false })
    };
    assert_eq!(chest(OwnershipVerdict::Free), UseVerdict::Crime { owner: None, victim: None }, "stolen_goods never free");
    assert_eq!(chest(mages()), UseVerdict::Crime { owner: Some(OwnerKey::Faction(id("mages"))), victim: None });
}

fn take<'a>(item: &'a str, count: u32, verdict: &'a UseVerdict, victim_alive: bool, alarm: bool) -> MwTake<'a> {
    MwTake { item, count, value: 10, verdict, faction: None, victim_alive, alarm, day: 4, at: WorldPos::default() }
}

#[test]
fn item_taken_records_and_commits_as_openmw() {
    let mut l = StolenLedger::default();
    let fargoth = crime_fargoth();
    // 3 swords from Fargoth's chest: (sword, fargoth) = 3, theft value 3 x 10.
    let t = item_taken(&take("Iron Sword", 3, &fargoth, true, true)).unwrap();
    assert_eq!(t.theft, Some(MwTheft { victim: Some(FARGOTH), faction: None, value: 30 }));
    assert!(l.record_taken(t.lot.unwrap()));
    assert_eq!(l.stolen_from(&id("iron sword"), FARGOTH, None), 3);
    // Gold: never recorded, the value is the count.
    let gold = item_taken(&take("Gold_001", 25, &fargoth, true, true)).unwrap();
    assert!(!l.record_taken(gold.lot.unwrap()));
    assert_eq!(gold.theft.unwrap().value, 25);
    assert!(is_gold("gold_100") && !is_gold("gold_050"));
    assert_eq!((theft_value("gold_005", 7, 5), theft_value("ring", 7, 5)), (7, 35));
    // A dead owner: not recorded (the theft still commits with the alarm).
    let dead = item_taken(&take("ring", 1, &fargoth, false, true)).unwrap();
    assert!(!l.record_taken(dead.lot.unwrap()) && dead.theft.is_some());
    // A faction chest keys the faction; pickpocket passes no alarm.
    let guild = UseVerdict::Crime { owner: Some(OwnerKey::Faction(id("mages"))), victim: None };
    let mut g = take("ring", 2, &guild, false, false);
    g.faction = Some(id("mages"));
    let MwTaken { lot, theft } = item_taken(&g).unwrap();
    assert_eq!((lot.as_ref().map(|l| l.owner.clone()), theft), (Some(OwnerKey::Faction(id("mages"))), None));
    assert!(l.record_taken(lot.unwrap()), "no victim actor: recorded");
    // Allowed: nothing. An unowned evidence chest: the theft, no lot.
    assert_eq!(item_taken(&take("ring", 1, &UseVerdict::Allowed, true, true)), None);
    let chest = UseVerdict::Crime { owner: None, victim: None };
    assert_eq!(item_taken(&take("ring", 1, &chest, true, true)).unwrap().lot, None);
}

#[test]
fn merchants_give_back_and_confiscation_as_openmw() {
    let mut l = StolenLedger::default();
    let fargoth = crime_fargoth();
    let guild = UseVerdict::Crime { owner: Some(OwnerKey::Faction(id("mages"))), victim: None };
    for (verdict, count) in [(&fargoth, 2), (&guild, 1)] {
        l.record_taken(item_taken(&take("ring", count, verdict, true, true)).unwrap().lot.unwrap());
    }
    // isItemStolenFrom: by id or by primary faction.
    let ring = id("ring");
    assert!(is_item_stolen_from(&l, &ring, &merchant_view(FARGOTH, "")));
    assert!(is_item_stolen_from(&l, &ring, &merchant_view(ActorKey(5), "Mages")));
    assert!(!is_item_stolen_from(&l, &ring, &merchant_view(ActorKey(5), "Fighters Guild")));
    // Give-back key: the victim's faction when the item's faction is it.
    let ajira = merchant_view(ActorKey(5), "Mages");
    assert_eq!(give_back_key(&ajira, Some(&id("mages"))), OwnerKey::Faction(id("mages")));
    assert_eq!(give_back_key(&ajira, None), OwnerKey::Actor(ActorKey(5)));
    // Held 2 of {fargoth 2, guild 1}: confiscate 2 (Fargoth's), the guild's 1 stays; chest locked at 50.
    let mut c = l.clone();
    let key = Some(LockState { key: Some(id("key_evidence")), ..LockState::default() });
    let (moved, lock) = confiscate_to_chest(&mut c, |_| 2, key.as_ref(), &RULES);
    assert_eq!(moved, vec![Confiscated { item: ring.clone(), owner: OwnerKey::Actor(FARGOTH), count: 2 }]);
    assert_eq!(c.iter().map(|(i, o, lots)| (i.clone(), o.clone(), lots[0].count)).collect::<Vec<_>>(), vec![(
        ring.clone(),
        OwnerKey::Faction(id("mages")),
        1
    )]);
    let want = LockState { level: CONFISCATED_LOCK_LEVEL, locked: true, key: Some(id("key_evidence")), hp: 100, ..LockState::default() };
    assert_eq!(lock, want);
    // Selling one ring to the guild merchant gives one back: theft 1 x 10.
    let (n, theft) = give_back(&mut l, &ring, &ajira, Some(&id("mages")), 3, 10);
    assert_eq!((n, theft), (1, MwTheft { victim: Some(ActorKey(5)), faction: Some(id("mages")), value: 10 }));
    assert_eq!(l.stolen_count(&ring), 2);
    // Presets: Classic permanent, victim only; Modern reconciles (oldest first) and cools.
    assert_eq!(MwStolenRules::classic(), MwStolenRules { policy: VetoPolicy::VictimOnly, cooling: Cooling::Permanent, reconcile: false });
    let modern = MwStolenRules::modern(3, 0.0);
    assert!(modern.reconcile && modern.policy == VetoPolicy::Hot);
    l.reconcile(&ring, 1);
    assert_eq!(l.stolen_count(&ring), 1);
}
