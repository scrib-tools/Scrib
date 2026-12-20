//! `A0` tests (crime-adapter.md "Tests"; synthetic refs and GMSTs, then the real install).

use sf_crime::{LockConfig, LockState, ObjectLaw, Owner, Ownership, StandardLockRules, TrapState};
use sf_ids::ActorKey;
use sf_records::{RecordDb, RecordId, SourceId};
use sf_world::PlacementId;
use tes3::esp::{GameSetting, GameSettingValue};

use crate::{MwCrimeGmst, RefLaw, RefLawCounts, RefLawRow, ZERO_LOCK, lock_from_content, ownership, trap_from_content};

const RULES: StandardLockRules =
    StandardLockRules(LockConfig { tier_levels: [20, 40, 60, 80], hp_per_level: 2, skill: None });
const FARGOTH: PlacementId = PlacementId(9);

fn id(s: &str) -> RecordId {
    RecordId::new(s)
}

fn lock(level: i32, locked: bool, key: Option<&str>) -> LockState {
    LockState { level, locked, key: key.map(id), hp: RULES.0.hp_per_level * level.unsigned_abs(), broken: false, impossible: false }
}

#[test]
fn content_lock_rule() {
    assert_eq!(lock_from_content(None, None, &RULES), None);
    assert_eq!(lock_from_content(Some(0), Some(" \0"), &RULES), None, "padding is no key");
    assert_eq!(lock_from_content(Some(30), None, &RULES), Some(lock(30, true, None)));
    assert_eq!(lock_from_content(Some(0), Some("Key_Arrille\0"), &RULES), Some(lock(0, true, Some("key_arrille"))), "a key locks");
    assert_eq!(lock_from_content(Some(-30), None, &RULES), Some(lock(30, false, None)), "unlocked once-locked: level kept");
    assert_eq!(lock_from_content(Some(ZERO_LOCK), None, &RULES), Some(lock(0, true, None)), "ZeroLock: locked at 0");
}

#[test]
fn content_trap() {
    assert_eq!(trap_from_content(Some("Trap_Fire00")), TrapState { source: Some(id("trap_fire00")) });
    assert_eq!(trap_from_content(Some("\0")), TrapState::default());
    assert_eq!(trap_from_content(None), TrapState::default());
}

#[test]
fn content_ownership() {
    let placed = |npc: &str| (npc == "fargoth").then_some(FARGOTH);
    let own = |owner, global, faction, rank| ownership(owner, global, faction, rank, placed);
    let actor = Ownership { owner: Owner::Actor(ActorKey(9)), lifted_by: None };
    assert_eq!(own(Some("Fargoth"), None, None, None), actor);
    assert_eq!(own(Some("player"), None, None, None), Ownership::default(), "the player's own");
    assert_eq!(own(Some("fargoth"), None, Some("Mages Guild"), Some(3)), actor, "an NPC owner wins");
    let guild = |min_rank| Ownership { owner: Owner::Faction { id: id("mages guild"), min_rank }, lifted_by: None };
    assert_eq!(own(None, None, Some("Mages Guild"), Some(3)), guild(3));
    assert_eq!(own(None, None, Some("Mages Guild"), None), guild(0), "no INDX: any member");
    assert_eq!(own(Some("ghost"), None, Some("Mages Guild"), Some(1)), guild(1), "an unplaced owner: the faction stands in");
    assert_eq!(own(Some("ghost"), None, None, None), Ownership::default());
    assert_eq!(
        own(Some("fargoth"), Some("FreeHouse\0"), None, None),
        Ownership { owner: Owner::Actor(ActorKey(9)), lifted_by: Some(id("freehouse")) }
    );
    assert_eq!(own(None, Some("freehouse"), None, None), Ownership::default(), "a global frees nothing unowned");
}

fn row(p: u128, base: &str) -> RefLawRow<'_> {
    RefLawRow { placement: Some(PlacementId(p)), base, ..RefLawRow::default() }
}

#[test]
fn table_is_sparse_last_version_wins_npc_first_placement() {
    let rows = [
        RefLawRow { is_npc: true, ..row(9, "fargoth") },
        RefLawRow { is_npc: true, ..row(10, "fargoth") },
        RefLawRow { owner: Some("fargoth"), ..row(1, "chest_small") },
        RefLawRow { owner_faction: Some("mages guild"), faction_rank: Some(2), ..row(2, "chest_small") },
        RefLawRow { lock_level: Some(50), trap: Some("trap_fire00"), ..row(3, "door") },
        row(4, "barrel"),
        RefLawRow { owner: Some("ghost"), ..row(5, "barrel") },
        // A later plugin's edit of ref 3: unlocked, the trap removed.
        RefLawRow { lock_level: Some(-50), ..row(3, "door") },
    ];
    let t = RefLaw::build(rows, &RULES);
    let at = |p| t.objects.get(&PlacementId(p));
    assert_eq!(at(1).map(|l| l.ownership.owner.clone()), Some(Owner::Actor(ActorKey(9))), "first placement");
    assert_eq!(at(2).map(|l| l.ownership.owner.clone()), Some(Owner::Faction { id: id("mages guild"), min_rank: 2 }));
    assert_eq!(at(3), Some(&ObjectLaw { lock: Some(lock(50, false, None)), ..ObjectLaw::default() }), "last version");
    assert_eq!(at(4), None, "nothing to say: not kept");
    assert_eq!(at(5), None, "unplaced owner, no faction");
    assert_eq!(at(9), None);
    assert_eq!(
        t.counts,
        RefLawCounts {
            refs: 7,
            owned_actor: 1,
            owned_faction: 1,
            lifted_by_global: 0,
            unplaced_owner: 1,
            locks: 1,
            locked: 0,
            keyed: 0,
            trapped: 0,
        }
    );
    assert!(RefLaw::build([RefLawRow { placement: None, ..row(1, "x") }], &RULES).objects.is_empty());
}

fn gmst(db: &mut RecordDb, src: SourceId, name: &str, value: GameSettingValue) {
    db.define(src, RecordId::new(name), GameSetting { id: name.into(), value, ..Default::default() }).unwrap();
}

#[test]
fn gmsts_read_from_records_a_mod_wins() {
    let mut db = RecordDb::new();
    db.register::<GameSetting>("GMST").unwrap();
    let src = db.add_source("test", &[]);
    assert_eq!(MwCrimeGmst::from_db(&db), MwCrimeGmst::default());
    assert_eq!(MwCrimeGmst::default().attack_threshold(), 10_000);
    gmst(&mut db, src, "iCrimeThreshold", GameSettingValue::Integer(500));
    gmst(&mut db, src, "fCrimeStealing", GameSettingValue::Float(0.5));
    gmst(&mut db, src, "iDaysinPrisonMod", GameSettingValue::Float(50.9));
    let g = MwCrimeGmst::from_db(&db);
    assert_eq!((g.crime_threshold, g.days_in_prison_mod, g.attack_threshold()), (500, 50, 5000), "a float truncates");
    assert!((g.crime_stealing - 0.5).abs() < f32::EPSILON);
    assert_eq!(g.crime_killing, MwCrimeGmst::default().crime_killing, "missing: the fallback");
}

pub(crate) fn install_db() -> Option<RecordDb> {
    let Ok((install, _)) = mw_install::MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return None;
    };
    let vfs = mw_vfs::mount_install(&install, sf_vfs::Vfs::builder()).unwrap().vfs;
    Some(mw_records::load(&vfs, &install.game_files()).unwrap().db)
}

/// Real-install counts (skipped without an install): the load reaches owned, faction-owned, locked,
/// keyed and trapped refs.
#[test]
fn real_install_counts() {
    let Some(db) = install_db() else { return };
    let t = RefLaw::from_records(&db, &RULES);
    let c = t.counts;
    eprintln!("mw_crime A0 real install: {c:?}, kept {}", t.objects.len());
    assert!(c.refs > 0 && c.owned_actor > 0 && c.owned_faction > 0, "{c:?}");
    assert!(c.locked > 0 && c.keyed > 0 && c.trapped > 0, "{c:?}");
    assert!(t.objects.len() <= c.refs);
}

/// The fallbacks are the install's values (crime-adapter.md "GMSTs read": the U column).
#[test]
#[ignore = "needs Morrowind.esm"]
fn gmst_fallbacks_match_the_install() {
    let Some(db) = install_db() else { return };
    let g = MwCrimeGmst::from_db(&db);
    eprintln!("mw_crime GMSTs from the install: {g:?}");
    assert_eq!(g, MwCrimeGmst::default());
}

/// `OpenMW`'s use kinds: `Security_DisarmTrap` 0, `Security_PickLock` 1 (`loadskil.hpp:69-70`).
#[test]
fn security_use_kinds_follow_the_skill_record() {
    assert_eq!(crate::security_use_kind(sf_crime::AttemptKind::Probe), 0);
    assert_eq!(crate::security_use_kind(sf_crime::AttemptKind::Pick), 1);
}
