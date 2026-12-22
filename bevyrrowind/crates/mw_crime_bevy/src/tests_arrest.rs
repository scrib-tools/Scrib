//! `LW14b` headless tests: Morrowind's records fill the host's jurisdictions (the Modern ladder and its
//! decay, `LW5d`, follow the `crime.law.*` tunables), and over the real install (skipped without one) a Balmora guard's arrest:
//! the guard's `PayFine` clears the bounty dialogue reads and moves the stolen goods into the prison's
//! evidence chest; a framework `Pay` takes the fine from the player's gold.

use bevy_app::FixedUpdate;
use mw_rpg_bevy::stats::MwStats;
use sf_crime::{LawStance, ladder_stance};
use sf_stats_bevy::sf_stats::{CauseKind, StatOp, StatOwner};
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

/// A placed `Guard` in an exterior cell named `town` (its key, NPC record and cell name).
fn guard_in(db: &RecordDb, town: &str) -> (ActorKey, RecordId, String) {
    for (_, cell) in db.iter::<Cell>() {
        if cell.is_interior() || !clean(&cell.name).eq_ignore_ascii_case(town) {
            continue;
        }
        for (&(source, refr), r) in &cell.references {
            let base = clean(&r.id);
            if db.get::<tes3::esp::Npc>(&RecordId::new(&base)).is_some_and(|n| clean(&n.class) == mw_crime::GUARD_CLASS) {
                let key = ActorKey(mw_world::ids::placement_id(&db.source(SourceId(source)).name, refr).0);
                return (key, RecordId::new(&base), clean(&cell.name));
            }
        }
    }
    panic!("a guard is placed in {town}")
}

/// What one greeting choice of a Balmora guard did: the player's gold after it, `GetPCInJail`.
fn choose(rpg: &mut Rpg, guard: ActorKey, value: i32, sheets: &mw_rpg_bevy::dialogue::WorldSheets<'_>) -> (u64, bool) {
    let (mut talk, mut view) = rpg.open(guard, sheets).expect("the guard talks");
    rpg.request(&mut talk, &mut view, &sf_rpg_ui::DialogueRequest::Choose(value), sheets);
    (rpg.state.pc.loadout.count(&RecordId::new(mw_rpg_bevy::inventory::GOLD)), rpg.pc_in_jail(PlayerId::HOST))
}

/// Reachability for owner check LW-8 in the game, without the AI side (no guard walks up yet): a bounty set from
/// the dev console (`SetPCCrimeLevel`), then talking to a real Balmora guard offers the arrest choices; one choice's
/// result script takes the fine from the player's gold, another sends the player to jail (`GoToJail`:
/// `GetPCInJail` 1). The calls leaving the dialogue (`mw_rpg_bevy` `crime_hooks` tests), the fine and the
/// confiscation (above) and the prison (`tests_jail`) are proven by their own tests.
#[test]
fn a_balmora_guard_offers_pay_and_jail_to_a_player_with_a_console_bounty() {
    const GOLD_HELD: u64 = 500;
    let Some(db) = tests::install_db() else { return };
    let db = Arc::new(db);
    let mut app = bounty_app(db.clone());
    ticks(&mut app, 2);
    go_to(&mut app, "hlaalu");
    let (guard, base, cell) = guard_in(&db, "Balmora");
    let named = app.world().resource::<MwJurisdictions>().0.npc_law.get(&guard).cloned();
    assert!(named.as_ref().is_none_or(|l| *l == j("hlaalu")), "{base} keeps Hlaalu's law: {named:?}");

    // The console line: a script write to the single value, which the mirror moves into Hlaalu's counter.
    let mut rpg = Rpg::new(db.clone()).expect("an Rpg over the install");
    let out = rpg.run_console("SetPCCrimeLevel 150", None, &mw_rpg_bevy::dialogue::WorldSheets(app.world())).expect("the console runs it");
    assert!(out.iter().any(|l| l.contains("CounterSet")), "a bounty write: {out:?}");
    // The game's host sends the console's stat write as this command (`stat_commands`).
    let mut characters = app.world_mut().query::<&PlayerCharacter>();
    let owner = StatOwner::Player(characters.single(app.world()).unwrap().key);
    let single = app.world().resource::<MwStats>().table.idx.bounty;
    app.world_mut().write_message(StatCommand::new(owner, CauseKind::Script, vec![StatOp::CounterSet { stat: single, value: 150.0 }]));
    ticks(&mut app, 3);
    assert_eq!((stat(&mut app, "bounty"), stat(&mut app, "bounty.hlaalu")), (150, 150));

    assert!(rpg.add_actor(guard, &base, &cell), "{base} in {cell}");
    rpg.state.pc.loadout.add(RecordId::new(mw_rpg_bevy::inventory::GOLD), u32::try_from(GOLD_HELD).unwrap(), Attrs::new()).expect("gold");
    let sheets = mw_rpg_bevy::dialogue::WorldSheets(app.world());
    let (_, view) = rpg.open(guard, &sheets).expect("the guard talks");
    let choices: Vec<_> = view.choices().iter().map(|c| (c.label.clone(), c.value)).collect();
    eprintln!("{base} in {cell} greets a 150 bounty with {choices:?}");
    assert!(choices.len() >= 2, "the arrest greeting offers choices: {choices:?}");

    let mut paid = None;
    let mut jailed = None;
    for (label, value) in &choices {
        let mut fresh = Rpg::new(db.clone()).expect("an Rpg");
        assert!(fresh.add_actor(guard, &base, &cell));
        fresh.state.pc.loadout.add(RecordId::new(mw_rpg_bevy::inventory::GOLD), u32::try_from(GOLD_HELD).unwrap(), Attrs::new()).expect("gold");
        let (gold, in_jail) = choose(&mut fresh, guard, *value, &sheets);
        eprintln!("  {label:?} ({value}): gold {gold}, in jail {in_jail}");
        if gold < GOLD_HELD && !in_jail {
            paid = Some(label.clone());
        }
        if in_jail {
            jailed = Some(label.clone());
        }
    }
    assert!(paid.is_some(), "a choice pays the fine from the gold: {choices:?}");
    assert!(jailed.is_some(), "a choice goes to jail: {choices:?}");

    // The check's second town: Sadrith Mora is under another law, with a guard to talk to.
    let map = app.world().resource::<MwJurisdictions>().0.clone();
    let (_, _, far) = guard_in(&db, "Sadrith Mora");
    let grid = db
        .iter::<Cell>()
        .find(|(_, c)| !c.is_interior() && clean(&c.name) == far)
        .map(|(_, c)| c.data.grid)
        .expect("Sadrith Mora's cell");
    let law = map.cell(&mw_crime::MwCellKey::Exterior(grid.0, grid.1)).map(|(jur, _)| jur.clone());
    eprintln!("Sadrith Mora is under {law:?}");
    assert!(law.is_some_and(|l| l != j("hlaalu")), "another jurisdiction than Balmora's");
}

#[derive(Resource, Default)]
struct Talks {
    asked: Vec<sf_rpg::talk::TalkRequest>,
    events: Vec<sf_crime_bevy::ArrestEvent>,
    heat: usize,
}

#[allow(clippy::needless_pass_by_value)]
fn gather_talks(
    mut seen: ResMut<Talks>,
    mut asked: MessageReader<sf_rpg::talk::TalkRequest>,
    mut events: MessageReader<sf_crime_bevy::ArrestEvent>,
    mut effects: MessageReader<sf_crime_bevy::LawEffect>,
) {
    seen.asked.extend(asked.read().copied());
    seen.events.extend(events.read().cloned());
    seen.heat += effects.read().filter(|e| matches!(e.0, sf_crime::CrimeEffect::Heat(_))).count();
}

fn closed(guard: ActorKey, opened: bool) -> sf_rpg::talk::TalkClosed {
    sf_rpg::talk::TalkClosed { speaker: guard, player: PlayerId::HOST, cause: sf_rpg::talk::TalkCause::Arrest, opened }
}

/// `LW14c` over the real install: a guard's arrest opens his talk; closing it unsettled resists (heat), a talk the
/// dialogue could not open dismisses the arrest, a talk that paid closes on a settled session and adds nothing.
#[test]
fn an_arrest_opens_the_guards_talk_and_walking_away_resists() {
    let Some(db) = tests::install_db() else { return };
    let db = Arc::new(db);
    let mut app = bounty_app(db.clone());
    app.insert_resource(Rpg::new(db.clone()).expect("an Rpg over the install"))
        .init_resource::<Talks>()
        .add_systems(FixedUpdate, gather_talks.after(CrimeHostSystems::Concern));
    ticks(&mut app, 2);
    go_to(&mut app, "hlaalu");
    guard_saw_theft(&mut app, "hlaalu", 150);
    let map = app.world().resource::<MwJurisdictions>().0.clone();
    let guard = hlaalu_guard(&db, &map);
    let talk = sf_rpg::talk::TalkRequest { speaker: guard, player: PlayerId::HOST, cause: sf_rpg::talk::TalkCause::Arrest };

    // The guard's arrest opens his arrest greeting, once.
    let _ = confront(&mut app, guard);
    ticks(&mut app, 1);
    assert_eq!(app.world().resource::<Talks>().asked, vec![talk]);

    // Another conversation's close, or another speaker's, changes nothing.
    app.world_mut().write_message(sf_rpg::talk::TalkClosed { cause: sf_rpg::talk::TalkCause::Activate, ..closed(guard, true) });
    app.world_mut().write_message(closed(ActorKey(1), true));
    ticks(&mut app, 2);
    assert!(app.world().resource::<CrimeArrests>().session(PlayerId::HOST).is_some());

    // Walking away from it is the refusal: resist, heat, the session ends; the bounty stays.
    app.world_mut().write_message(closed(guard, true));
    ticks(&mut app, 2);
    assert!(app.world().resource::<CrimeArrests>().session(PlayerId::HOST).is_none(), "resisted");
    assert_eq!(app.world().resource::<Talks>().heat, 1, "resisting raises heat once");
    assert_eq!(stat(&mut app, "bounty"), 150);

    // A talk the dialogue could not open dismisses the arrest: no heat.
    let _ = confront(&mut app, guard);
    app.world_mut().write_message(closed(guard, false));
    ticks(&mut app, 2);
    assert!(app.world().resource::<CrimeArrests>().session(PlayerId::HOST).is_none(), "dismissed");
    assert!(app.world().resource::<Talks>().events.iter().any(|e| matches!(e, sf_crime_bevy::ArrestEvent::Dismissed { .. })));
    assert_eq!(app.world().resource::<Talks>().heat, 1);

    // Paying in the talk settles at the call; its close in the same tick adds nothing.
    let _ = confront(&mut app, guard);
    app.world_mut().write_message(mw_rpg_bevy::dialogue::crime_hooks::MwCrimeScriptCall {
        player: PlayerId::HOST,
        speaker: Some(guard),
        script: mw_crime::MwCrimeScript::PayFine,
        tick: DialogueTick(0),
    });
    app.world_mut().write_message(closed(guard, true));
    ticks(&mut app, 3);
    assert_eq!(stat(&mut app, "bounty"), 0, "paid");
    assert_eq!(app.world().resource::<Talks>().heat, 1, "no resist after paying");
    assert_eq!(app.world().resource::<Talks>().asked, vec![talk; 3], "one talk per arrest");

    // The player dies in the middle of it (out of `CrimeView`): the talk's close is no refusal.
    guard_saw_theft(&mut app, "hlaalu", 150);
    let _ = confront(&mut app, guard);
    assert!(app.world().resource::<CrimeArrests>().session(PlayerId::HOST).is_some());
    let me = app.world_mut().query_filtered::<Entity, With<PlayerCharacter>>().single(app.world()).unwrap();
    app.world_mut().despawn(me);
    app.world_mut().write_message(closed(guard, true));
    ticks(&mut app, 2);
    assert!(app.world().resource::<CrimeArrests>().session(PlayerId::HOST).is_none(), "the arrest is dropped");
    assert_eq!(app.world().resource::<Talks>().heat, 1, "and nobody resisted");
}
