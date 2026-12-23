//! LW-WIRE headless tests: a synthetic world (runs everywhere) and the Arrille's Tradehouse proof over
//! the real install (skipped without one): taking an owned item through the game's take message
//! files a theft against its owner, and the barter veto refuses selling it back to that owner.

use bevy_app::{App, FixedUpdate};
use bevy_time::{Fixed, Time};
use sf_crime::{ObjectLaw, OffenceAttempt, Ownership, CONFISCATE_LABEL, REFUSE_LABEL};
use sf_crime_bevy::OffenceAttempted;
use sf_ids::PlayerKey;
use sf_interaction_bevy::InteractionPlugin;
use sf_rpg::service::Side;
use sf_rpg::{Attrs, CharacterRpg, StackId};
use sf_script_bevy::sf_script::ScriptRuntime;
use sf_script_bevy::{Scripts, ScriptsPlugin};
use sf_tunables_bevy::TunablesPlugin;

use super::*;

#[derive(Resource, Default)]
pub(crate) struct Filed(pub(crate) Vec<OffenceAttempt>);

fn gather(mut filed: ResMut<Filed>, mut offences: MessageReader<OffenceAttempted>) {
    filed.0.extend(offences.read().map(|o| o.0.clone()));
}

pub(crate) fn app(db: Arc<RecordDb>) -> App {
    let mut app = App::new();
    app.insert_resource(Scripts::new(ScriptRuntime::default()))
        .add_plugins((TunablesPlugin, ScriptsPlugin, InteractionPlugin))
        .insert_resource(Time::<Fixed>::from_hz(60.0))
        .init_resource::<Filed>()
        .add_systems(FixedUpdate, gather.after(CrimeHostSystems::Apply));
    add(&mut app, Some(db));
    app.world_mut().spawn(PlayerCharacter { key: PlayerKey(1) });
    app.update();
    app.world_mut().run_schedule(FixedUpdate);
    app
}

fn take(app: &mut App, from: TakenSource, item: &str, count: u32) {
    app.world_mut().write_message(ItemsTaken { player: PlayerId::HOST, from, item: RecordId::new(item), count });
    app.update();
    app.world_mut().run_schedule(FixedUpdate);
    // The vetter is published after the host's tick.
    app.world_mut().run_schedule(FixedUpdate);
}

fn sell(item: &str, count: u32) -> TradeLine {
    TradeLine {
        side: Side::Sell,
        source: Holder::Player(PlayerId::HOST),
        stack: StackId(1),
        item: RecordId::new(item),
        attrs: Attrs::new(),
        count,
        price: 1,
    }
}

fn vet(app: &App, merchant: ActorKey, item: &str, held: u32) -> Result<(), DealVeto> {
    let now = app.world().resource::<StolenVetNow>().0.clone();
    let sale = StolenSale { player: PlayerId::HOST, merchant, faction: None, fence_keys: Vec::new(), held: &|_| held };
    now.vet(&sale, &[sell(item, 1)])
}

fn label(r: Result<(), DealVeto>) -> Option<String> {
    r.err().map(|v| v.reason.0.as_str().to_owned())
}


#[test]
fn a_synthetic_owned_take_files_theft_and_the_owner_confiscates() {
    const OWNER: ActorKey = ActorKey(77);
    const SHELF: PlacementId = PlacementId(5);
    let mut app = app(Arc::new(RecordDb::default()));
    assert_eq!(app.world().resource::<CrimeView>().players.len(), 1, "the player is in the view");
    app.world_mut().resource_mut::<ObjectLaws>().insert_base(
        SHELF,
        ObjectLaw { ownership: Ownership { owner: Owner::Actor(OWNER), lifted_by: None }, ..ObjectLaw::default() },
    );
    // An unowned take files nothing.
    take(&mut app, TakenSource::Placement(PlacementId(6)), "apple", 1);
    assert!(app.world().resource::<Filed>().0.is_empty());
    take(&mut app, TakenSource::Placement(SHELF), "apple", 2);
    let filed = &app.world().resource::<Filed>().0;
    assert_eq!(filed.len(), 1, "{filed:?}");
    assert_eq!(filed[0].kind, RecordId::new(MwOffence::Theft.id()));
    assert_eq!(filed[0].victim, Some(OWNER));
    assert_eq!(filed[0].subject, Some(SHELF));
    assert_eq!(label(vet(&app, OWNER, "apple", 2)), Some(CONFISCATE_LABEL.to_owned()), "the owner takes it back");
    assert_eq!(label(vet(&app, ActorKey(99), "apple", 2)), Some(REFUSE_LABEL.to_owned()), "another merchant: hot");
    assert_eq!(vet(&app, ActorKey(99), "bread", 1), Ok(()), "honest goods pass");
    let ends = |r: Result<(), DealVeto>| r.is_err_and(|v| v.closes);
    assert_eq!((ends(vet(&app, OWNER, "apple", 2)), ends(vet(&app, ActorKey(99), "apple", 2))), (true, false), "only the owner ends the trade");
}

#[test]
fn gold_is_currency_never_a_lot() {
    const SHELF: PlacementId = PlacementId(5);
    let mut app = app(Arc::new(RecordDb::default()));
    app.world_mut().resource_mut::<ObjectLaws>().insert_base(
        SHELF,
        ObjectLaw { ownership: Ownership { owner: Owner::Actor(ActorKey(7)), lifted_by: None }, ..ObjectLaw::default() },
    );
    take(&mut app, TakenSource::Placement(SHELF), "gold_001", 25);
    let filed = &app.world().resource::<Filed>().0;
    assert_eq!(filed.len(), 1);
    assert_eq!(filed[0].arg, 25, "gold's theft value is its count");
    assert!(app.world().resource::<StolenLedgers>().get(PlayerId::HOST).is_none_or(|l| l.stolen_count(&RecordId::new("gold_001")) == 0));
}

/// The LW-WIRE2 world: the synthetic app with an `Rpg`, `owner` owning `shelf`, the player holding
/// `honest` pieces of `item` of its own and then taking `taken` from the shelf.
fn trade_app(owner: ActorKey, shelf: PlacementId, item: &str, honest: u32, taken: u32) -> App {
    let db = Arc::new(RecordDb::default());
    let mut app = app(db.clone());
    let mut rpg = Rpg::new(db).expect("an Rpg over no records");
    rpg.state.inventories.insert(owner, CharacterRpg::default());
    if honest > 0 {
        rpg.state.pc.loadout.add(RecordId::new(item), honest, Attrs::new()).expect("honest pieces");
    }
    app.insert_resource(rpg);
    app.world_mut().resource_mut::<ObjectLaws>().insert_base(
        shelf,
        ObjectLaw { ownership: Ownership { owner: Owner::Actor(owner), lifted_by: None }, ..ObjectLaw::default() },
    );
    // The take path moved the pieces in, then told the host.
    app.world_mut().resource_mut::<Rpg>().state.pc.loadout.add(RecordId::new(item), taken, Attrs::new()).expect("taken");
    take(&mut app, TakenSource::Placement(shelf), item, taken);
    app
}

fn held(app: &App, holder: Holder, item: &str) -> u64 {
    let rpg = app.world().resource::<Rpg>();
    let loadout = match holder {
        Holder::Player(_) => &rpg.state.pc.loadout,
        Holder::Actor(a) => &rpg.state.inventories[&a].loadout,
    };
    loadout.count(&RecordId::new(item))
}

fn stolen(app: &App, item: &str) -> u32 {
    app.world().resource::<StolenLedgers>().get(PlayerId::HOST).map_or(0, |l| l.stolen_count(&RecordId::new(item)))
}

/// The player sells or drops `count` pieces of `item` (out of the inventory, any path).
fn lose(app: &mut App, item: &str, count: u32) {
    let mut rpg = app.world_mut().resource_mut::<Rpg>();
    rpg.state.pc.loadout.remove(&RecordId::new(item), count).expect("taken out");
    app.world_mut().run_schedule(FixedUpdate);
    app.world_mut().run_schedule(FixedUpdate);
}

#[test]
fn a_confiscation_veto_moves_the_victims_goods_back_and_files_theft_against_it() {
    const OWNER: ActorKey = ActorKey(77);
    let mut app = trade_app(OWNER, PlacementId(5), "apple", 1, 2);
    assert_eq!((held(&app, Holder::Player(PlayerId::HOST), "apple"), stolen(&app, "apple")), (3, 2));
    // Selling two to the owner: one honest piece covers one of them, the other is the owner's.
    app.world_mut().write_message(SaleVetoed {
        player: PlayerId::HOST,
        merchant: OWNER,
        merchant_faction: None,
        lines: vec![sell("apple", 2)],
        reason: RecordId::new(CONFISCATE_LABEL),
    });
    app.world_mut().run_schedule(FixedUpdate);
    app.world_mut().run_schedule(FixedUpdate);
    assert_eq!(held(&app, Holder::Player(PlayerId::HOST), "apple"), 2, "one piece left the player");
    assert_eq!(held(&app, Holder::Actor(OWNER), "apple"), 1, "and went to its owner");
    assert_eq!(stolen(&app, "apple"), 1, "the ledger gave that lot back");
    let filed = &app.world().resource::<Filed>().0;
    assert_eq!(filed.len(), 2, "the take, then the confiscation: {filed:?}");
    assert_eq!(filed[1].kind, RecordId::new(MwOffence::Theft.id()));
    assert_eq!((filed[1].victim, filed[1].victim_aware), (Some(OWNER), true));
    // Another veto reason moves nothing.
    app.world_mut().write_message(SaleVetoed {
        player: PlayerId::HOST,
        merchant: OWNER,
        merchant_faction: None,
        lines: vec![sell("apple", 1)],
        reason: RecordId::new(REFUSE_LABEL),
    });
    app.world_mut().run_schedule(FixedUpdate);
    assert_eq!(held(&app, Holder::Player(PlayerId::HOST), "apple"), 2);
}

#[test]
fn selling_an_honest_copy_first_keeps_the_stolen_one_hot() {
    const OTHER: ActorKey = ActorKey(99);
    let mut app = trade_app(ActorKey(77), PlacementId(5), "apple", 1, 1);
    assert_eq!(vet(&app, OTHER, "apple", 2), Ok(()), "one of two may go: the honest one");
    lose(&mut app, "apple", 1);
    assert_eq!(stolen(&app, "apple"), 1, "held 1 still covers the stolen piece");
    assert_eq!(label(vet(&app, OTHER, "apple", 1)), Some(REFUSE_LABEL.to_owned()), "the last one is hot");
    lose(&mut app, "apple", 1);
    assert_eq!(stolen(&app, "apple"), 0, "dropped or used: the ledger follows the inventory");
}

#[test]
fn classic_keeps_the_ledger_after_a_sale() {
    let mut app = trade_app(ActorKey(77), PlacementId(5), "apple", 0, 1);
    app.insert_resource(MwStolenMode { reconcile: false });
    lose(&mut app, "apple", 1);
    assert_eq!(stolen(&app, "apple"), 1, "Classic: stolen forever, as OpenMW");
}

fn lock_edge(app: &mut App, command: sf_crime_bevy::CrimeCommand) {
    app.world_mut().write_message(command);
    app.world_mut().run_schedule(FixedUpdate);
}

fn lock_of(app: &App, object: PlacementId) -> Option<(i32, bool)> {
    app.world().resource::<ObjectLaws>().get(object)?.lock.as_ref().map(|l| (l.level, l.locked))
}

fn tagged_locked(app: &App, object: PlacementId) -> bool {
    let tags = app.world().resource::<sf_interaction_bevy::InteractionStateTags>();
    tags.tags(object).contains(&TagId::of(sf_crime::TAG_LOCKED))
}

/// LW-AI2: a scheduled lock (a shop's street door at closing) is a `CrimeCommand` edge: a level-less
/// `Lock` on a door with no lock locks it at Morrowind's script default, the gate's `locked` tag
/// follows, the morning `Unlock` opens it keeping the level; a content lock keeps its own level.
#[test]
fn scheduled_lock_edges_lock_a_shop_door_at_the_script_default_and_open_it_at_morning() {
    use sf_crime_bevy::CrimeCommand::{Lock, Unlock};
    const SHOP_DOOR: PlacementId = PlacementId(40);
    const VAULT: PlacementId = PlacementId(41);
    let mut app = app(Arc::new(RecordDb::default()));
    assert_eq!(lock_of(&app, SHOP_DOOR), None, "no lock in the content");
    lock_edge(&mut app, Lock { object: SHOP_DOOR, level: None });
    assert_eq!(lock_of(&app, SHOP_DOOR), Some((mw_crime::SCRIPT_LOCK_LEVEL, true)), "evening: locked at 100");
    assert!(tagged_locked(&app, SHOP_DOOR), "the gate and prompt see it locked");
    lock_edge(&mut app, Unlock { object: SHOP_DOOR });
    assert_eq!(lock_of(&app, SHOP_DOOR), Some((mw_crime::SCRIPT_LOCK_LEVEL, false)), "morning: open, level kept");
    assert!(!tagged_locked(&app, SHOP_DOOR));
    // A door with its own (unlocked) content lock relocks at its own level.
    app.world_mut().resource_mut::<ObjectLaws>().insert_base(
        VAULT,
        ObjectLaw {
            lock: Some(sf_crime::LockState { level: 30, locked: false, ..sf_crime::LockState::default() }),
            ..ObjectLaw::default()
        },
    );
    lock_edge(&mut app, Lock { object: VAULT, level: None });
    assert_eq!(lock_of(&app, VAULT), Some((30, true)));
    // An explicit level (the AI's choice for night locks) wins.
    lock_edge(&mut app, Lock { object: SHOP_DOOR, level: Some(20) });
    assert_eq!(lock_of(&app, SHOP_DOOR), Some((20, true)));
}

pub(crate) fn install_db() -> Option<RecordDb> {
    let Ok((install, _)) = mw_install::MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return None;
    };
    let vfs = mw_vfs::mount_install(&install, sf_vfs::Vfs::builder()).unwrap().vfs;
    Some(mw_records::load(&vfs, &install.game_files()).unwrap().db)
}

const TRADEHOUSE: &str = "seyda neen, arrille's tradehouse";

/// Reachability for owner check LW-7: Arrille's Tradehouse has items Arrille owns that the player
/// can pick up; taking one files a theft against Arrille and Arrille refuses to buy it back.
#[test]
fn arrille_tradehouse_owned_take_is_theft_and_arrille_refuses_it() {
    let Some(db) = install_db() else { return };
    let placement = |source: u32, refr: u32| mw_world::ids::placement_id(&db.source(SourceId(source)).name, refr);
    let mut arrille = None;
    let mut in_house: Vec<(PlacementId, RecordId)> = Vec::new();
    for (_, cell) in db.iter::<Cell>() {
        let here = clean(&cell.name) == TRADEHOUSE;
        for (&(source, refr), r) in &cell.references {
            if clean(&r.id) == "arrille" && arrille.is_none() {
                arrille = Some(ActorKey(placement(source, refr).0));
            }
            if here {
                in_house.push((placement(source, refr), RecordId::new(&clean(&r.id))));
            }
        }
    }
    let arrille = arrille.expect("Arrille is placed");
    assert!(!in_house.is_empty(), "the Tradehouse cell is in the install");
    let db = Arc::new(db);
    let mut app = app(db.clone());
    let laws = app.world().resource::<ObjectLaws>();
    let owned: Vec<(PlacementId, RecordId)> = in_house
        .iter()
        .filter(|(p, _)| laws.get(*p).is_some_and(|l| l.ownership.owner == Owner::Actor(arrille)))
        .filter(|(_, base)| mw_rpg_bevy::inventory::take_kind(&db, base) == Some(mw_rpg_bevy::inventory::TakeKind::Item))
        .cloned()
        .collect();
    eprintln!("Arrille's Tradehouse: {} refs, {} loose items Arrille owns", in_house.len(), owned.len());
    let (shelf, item) = owned.first().cloned().expect("Arrille owns a loose item in his Tradehouse");
    take(&mut app, TakenSource::Placement(shelf), item.as_str(), 1);
    let filed = &app.world().resource::<Filed>().0;
    assert_eq!(filed.len(), 1, "{filed:?}");
    assert_eq!(filed[0].kind, RecordId::new(MwOffence::Theft.id()));
    assert_eq!(filed[0].victim, Some(arrille));
    assert_eq!(filed[0].item.as_ref(), Some(&item));
    let ledger = app.world().resource::<StolenLedgers>().get(PlayerId::HOST).expect("a ledger").clone();
    assert_eq!(ledger.stolen_count(&item), 1);
    assert_eq!(label(vet(&app, arrille, item.as_str(), 1)), Some(CONFISCATE_LABEL.to_owned()), "Arrille takes it back");
}

/// A stolen piece dropped and taken back is stolen from the same owner, though the fixed tick forgets what is not held.
#[test]
fn a_dropped_stolen_piece_is_still_stolen_when_taken_back() {
    const OWNER: ActorKey = ActorKey(77);
    let mut app = trade_app(OWNER, PlacementId(5), "apple", 1, 2);
    let (mark, apple) = (*app.world().resource::<LooseMark>(), RecordId::new("apple"));
    let blob = (mark.leave)(app.world_mut(), PlayerId::HOST, &apple, 3, 3).expect("two stolen pieces leave");
    lose(&mut app, "apple", 3);
    assert_eq!(stolen(&app, "apple"), 0);
    app.world_mut().resource_mut::<Rpg>().state.pc.loadout.add(apple.clone(), 3, Attrs::new()).expect("back");
    (mark.back)(app.world_mut(), PlayerId::HOST, &apple, &blob);
    app.world_mut().run_schedule(FixedUpdate);
    app.world_mut().run_schedule(FixedUpdate);
    assert_eq!(stolen(&app, "apple"), 2);
    assert_eq!(label(vet(&app, OWNER, "apple", 2)), Some(CONFISCATE_LABEL.to_owned()));
}

/// A broken piece of a dropped stack is honest unless every piece lying there is stolen; the mark stays right.
#[test]
fn a_broken_dropped_piece_takes_its_stolen_mark_only_when_all_pieces_are_stolen() {
    let lot = |count, day| (OwnerKey::Faction(RecordId::new("f")), Lot { count, day, at: WorldPos::ORIGIN });
    let blob = |lots: &[(OwnerKey, Lot)]| postcard::to_extend(lots, vec![STOLEN_VERSION]).unwrap();
    let two_old_one_new = blob(&[lot(1, 5), lot(1, 9)]);
    // Three pieces, two stolen: the lost one was honest, the mark is whole.
    assert_eq!(stolen_shrink(&two_old_one_new, 3), two_old_one_new);
    // Two pieces, both stolen: the oldest lot loses one.
    assert_eq!(stolen_shrink(&two_old_one_new, 2), blob(&[lot(1, 9)]));
    // One piece, stolen: no mark left.
    assert!(stolen_shrink(&blob(&[lot(1, 5)]), 1).is_empty());
}

/// The skill-use seam (a made-up attempt: no pick or probe action yet): the host's
/// [`LockSkillUsed`] for the host player becomes one `UseSkill` of that stat with the SKIL use
/// kind of the attempt (pick 1, probe 0); another player's does nothing here.
#[test]
fn a_successful_pick_or_probe_trains_security() {
    use sf_crime::{AttemptKind, SkillUse};
    use sf_stats_bevy::sf_stats::{StatIdx, StatOp, StatOwner};

    #[derive(Resource, Default)]
    struct Sent(Vec<(StatOwner, StatOp)>);
    fn collect(mut cmds: MessageReader<StatCommand>, mut sent: ResMut<Sent>) {
        for c in cmds.read() {
            sent.0.extend(c.ops.iter().map(|op| (c.owner, op.clone())));
        }
    }
    let mut app = App::new();
    app.add_message::<LockSkillUsed>()
        .add_message::<StatCommand>()
        .init_resource::<Sent>()
        .add_systems(Update, (security_uses, collect).chain());
    let security = sf_crime::StatId(7);
    for (player, attempt) in [(PlayerId::HOST, AttemptKind::Pick), (PlayerId::HOST, AttemptKind::Probe), (PlayerId::new(1).unwrap(), AttemptKind::Pick)] {
        app.world_mut().write_message(LockSkillUsed { player, skill: SkillUse { skill: security, attempt }, tick: 0 });
    }
    app.update();
    let hero = StatOwner::Player(HOST_KEY);
    let skill = StatIdx(7);
    assert_eq!(
        app.world().resource::<Sent>().0,
        vec![
            (hero, StatOp::UseSkill { skill, use_kind: 1, scale: 1.0 }),
            (hero, StatOp::UseSkill { skill, use_kind: 0, scale: 1.0 }),
        ]
    );
}
