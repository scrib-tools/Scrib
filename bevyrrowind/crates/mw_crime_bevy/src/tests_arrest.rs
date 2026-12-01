//! `LW14b` headless tests: Morrowind's records fill the host's jurisdictions (the Modern ladder and its
//! decay, `LW5d`, follow the `crime.law.*` tunables), and over the real install (skipped without one) a Balmora guard's arrest:
//! the guard's `PayFine` clears the bounty dialogue reads and moves the stolen goods into the prison's
//! evidence chest; a framework `Pay` takes the fine from the player's gold.

use bevy_app::FixedUpdate;
use sf_crime::{LawStance, ladder_stance};
use sf_crime_bevy::{ArrestRequest, CrimeArrests, CrimeJurisdictions};
use sf_rpg::Attrs;
use sf_rpg::rules::DialogueTick;
use sf_tunables_bevy::{SetBy, SetTunable};

use super::*;
use crate::arrest::MwLaw;
use crate::bounty::MwJurisdictions;
use crate::tests_bounty::{app as bounty_app, go_to, guard_saw_theft, stat, ticks};

fn j(s: &str) -> sf_crime::JurisdictionId {
    mw_crime::jurisdiction_id(s)
}

#[test]
fn morrowind_jurisdictions_fill_the_host_and_follow_the_ladder_tunables() {
    let mut app = tests::app(Arc::new(RecordDb::default()));
    assert!(app.world().get_resource::<MwLaw>().is_some());
    let js = app.world().resource::<CrimeJurisdictions>();
    let hlaalu = js.by_id.get(&j("hlaalu")).expect("Hlaalu is a vanilla row").clone();
    assert_eq!(
        hlaalu.options.iter().map(RecordId::as_str).collect::<Vec<_>>(),
        [mw_crime::ARREST_PAY, mw_crime::ARREST_JAIL, mw_crime::ARREST_RESIST, mw_crime::ARREST_FLEE],
        "Modern offers flee"
    );
    assert_eq!(js.murder, Some(RecordId::new(MwOffence::Murder.id())));
    assert_eq!(ladder_stance(&hlaalu, 39, false), LawStance::Warn);
    assert_eq!(ladder_stance(&hlaalu, 40, false), LawStance::Arrest, "crime.law.arrest_from 40");
    assert_eq!((hlaalu.decay_per_day, hlaalu.murder_floor), (10, 1000), "crime.law.decay_per_day / murder_floor");
    for (name, v) in [("crime.law.arrest_from", "20"), ("crime.law.decay_per_day", "25")] {
        app.world_mut().write_message(SetTunable::new(name, v, SetBy::Console));
        app.update();
    }
    app.world_mut().run_schedule(FixedUpdate);
    let hlaalu = app.world().resource::<CrimeJurisdictions>().by_id[&j("hlaalu")].clone();
    assert_eq!(ladder_stance(&hlaalu, 20, false), LawStance::Arrest, "rebuilt from the override");
    assert_eq!(hlaalu.decay_per_day, 25, "decay rebuilt from the override");
}

/// A loose item some NPC owns (taking it is theft, so it is stolen).
fn owned_item(app: &App, db: &RecordDb) -> (PlacementId, RecordId) {
    let laws = app.world().resource::<ObjectLaws>();
    for (_, cell) in db.iter::<Cell>() {
        for (&(source, refr), r) in &cell.references {
            let p = mw_world::ids::placement_id(&db.source(SourceId(source)).name, refr);
            let base = RecordId::new(&clean(&r.id));
            let owned = laws.get(p).is_some_and(|l| matches!(l.ownership.owner, Owner::Actor(_)));
            if owned && mw_rpg_bevy::inventory::take_kind(db, &base) == Some(mw_rpg_bevy::inventory::TakeKind::Item) {
                return (p, base);
            }
        }
    }
    panic!("an owned loose item in the install")
}

/// A placed `Guard` in a cell under Hlaalu law (its post's: `MwJurisdictionMap::of_law`).
fn hlaalu_guard(db: &RecordDb, map: &mw_crime::MwJurisdictionMap) -> ActorKey {
    for (_, cell) in db.iter::<Cell>() {
        let key = if cell.is_interior() {
            mw_crime::MwCellKey::Interior(clean(&cell.name))
        } else {
            mw_crime::MwCellKey::Exterior(cell.data.grid.0, cell.data.grid.1)
        };
        if map.cell(&key).is_none_or(|(jur, _)| *jur != j("hlaalu")) {
            continue;
        }
        for (&(source, refr), r) in &cell.references {
            let guard = db.get::<tes3::esp::Npc>(&RecordId::new(&clean(&r.id))).is_some_and(|n| clean(&n.class) == mw_crime::GUARD_CLASS);
            if guard {
                return ActorKey(mw_world::ids::placement_id(&db.source(SourceId(source)).name, refr).0);
            }
        }
    }
    panic!("a guard is placed under Hlaalu law")
}

fn count(app: &App, holder: Holder, item: &str) -> u64 {
    let rpg = app.world().resource::<Rpg>();
    let item = RecordId::new(item);
    match holder {
        Holder::Player(_) => rpg.state.pc.loadout.count(&item),
        Holder::Actor(a) => rpg.state.inventories.get(&a).map_or(0, |c| c.loadout.count(&item)),
    }
}

fn confront(app: &mut App, guard: ActorKey) -> sf_crime::ArrestSession {
    app.world_mut().write_message(ArrestRequest::Confront { player: PlayerId::HOST, guard, jurisdiction: j("hlaalu") });
    ticks(app, 1);
    app.world().resource::<CrimeArrests>().session(PlayerId::HOST).cloned().expect("the guard arrests")
}

/// Reachability for the arrest half of owner check LW-8 (Balmora).
#[test]
fn a_balmora_guards_arrest_pays_off_the_bounty_and_takes_the_stolen_goods() {
    let Some(db) = tests::install_db() else { return };
    let db = Arc::new(db);
    let mut app = bounty_app(db.clone());
    app.insert_resource(Rpg::new(db.clone()).expect("an Rpg over the install"));
    ticks(&mut app, 2);

    // 500 gold and one stolen piece.
    let (shelf, item) = owned_item(&app, &db);
    {
        let mut rpg = app.world_mut().resource_mut::<Rpg>();
        rpg.state.pc.loadout.add(RecordId::new(mw_rpg_bevy::inventory::GOLD), 500, Attrs::new()).expect("gold");
        rpg.state.pc.loadout.add(item.clone(), 1, Attrs::new()).expect("the piece");
    }
    app.world_mut().write_message(ItemsTaken { player: PlayerId::HOST, from: TakenSource::Placement(shelf), item: item.clone(), count: 1 });
    ticks(&mut app, 2);
    assert_eq!(app.world().resource::<StolenLedgers>().get(PlayerId::HOST).map(|l| l.stolen_count(&item)), Some(1));

    go_to(&mut app, "hlaalu");
    guard_saw_theft(&mut app, "hlaalu", 150);
    assert_eq!(stat(&mut app, "bounty"), 150);
    assert_eq!(app.world().resource::<CrimeView>().gold.get(&PlayerId::HOST), Some(&500));

    let map = app.world().resource::<MwJurisdictions>().0.clone();
    let guard = hlaalu_guard(&db, &map);
    let session = confront(&mut app, guard);
    assert_eq!((session.bounty, session.fine), (150, 150));
    assert!(session.options.iter().all(|o| o.available), "500 gold covers the fine: {:?}", session.options);

    // The guard's result script: `player->removeitem gold_001 ...` is the script's, then `PayFine`.
    app.world_mut().write_message(mw_rpg_bevy::dialogue::crime_hooks::MwCrimeScriptCall {
        player: PlayerId::HOST,
        speaker: Some(guard),
        script: mw_crime::MwCrimeScript::PayFine,
        tick: DialogueTick(0),
    });
    ticks(&mut app, 3);
    assert_eq!(stat(&mut app, "bounty.hlaalu"), 0);
    assert_eq!(stat(&mut app, "bounty"), 0, "PcCrimeLevel after paying");
    assert!(app.world().resource::<CrimeArrests>().session(PlayerId::HOST).is_none(), "the dialogue settled the arrest");
    assert_eq!(count(&app, Holder::Player(PlayerId::HOST), mw_rpg_bevy::inventory::GOLD), 500, "PayFine takes no gold");
    assert_eq!(count(&app, Holder::Player(PlayerId::HOST), item.as_str()), 0, "the stolen piece is confiscated");
    let content = app.world().resource::<MwCrimeContent>();
    let place = app.world().resource::<CrimeView>().players[0].place.clone();
    let prison = map.jail_for(&j("hlaalu"), &place).and_then(|m| m.prison.clone()).expect("Hlaalu's jail leads to a prison");
    let chest = *content.evidence.get(&prison).unwrap_or_else(|| panic!("{prison} has a stolen_goods chest"));
    eprintln!("evidence chest of {prison}: {chest:?}");
    assert_eq!(count(&app, Holder::Actor(ActorKey(chest.0)), item.as_str()), 1, "into the evidence chest");
    assert!(app.world().resource::<ObjectLaws>().get(chest).and_then(|l| l.lock.as_ref()).is_some_and(|l| l.locked && l.level == 50));

    // A framework choice (AI29's arrest screen or a mod's) takes the fine from the gold.
    guard_saw_theft(&mut app, "hlaalu", 100);
    let _ = confront(&mut app, guard);
    app.world_mut().write_message(ArrestRequest::Choose { player: PlayerId::HOST, option: RecordId::new(mw_crime::ARREST_PAY) });
    ticks(&mut app, 3);
    assert_eq!(count(&app, Holder::Player(PlayerId::HOST), mw_rpg_bevy::inventory::GOLD), 400);
    assert_eq!(stat(&mut app, "bounty"), 0);
}
