#![allow(clippy::float_cmp)] // exact by design: the sheet gets exactly what combat applied (stats.md S5)
//! Combat vitals from character stats (stats.md S5, [`crate::vitals`]): the player's and the
//! training dummy's combat pools are their sheets', and what combat applies goes back exactly.

use mw_game_core::player::{HOST_KEY, PlayerCharacter};
use sf_action_bevy::ActionSystems;
use sf_combat_bevy::{CombatSystems, Combatant};
use sf_stats_bevy::sf_stats::{ActorKey, CauseKind, StatEvent, StatOp, StatOwner};
use sf_stats_bevy::{StatCommand, StatMessage, StatSystems, StatTableRes, StatTick, Stats};

use super::*;
use crate::tests::{Statics, app_setup};
use crate::vitals::CombatSheet;
use crate::vitals::testing::{FATIGUE, HEALTH, add_stats, pool_of, sheet};

const PLAYER: StatOwner = StatOwner::Player(HOST_KEY);
/// Morrowind.esm's `player` record: health, magicka, fatigue.
const PLAYER_POOLS: [f32; 3] = [35.0, 50.0, 200.0];

/// Every published stat event.
#[derive(Resource, Default)]
struct Log(Vec<StatEvent>);

fn log(mut events: MessageReader<StatMessage>, mut out: ResMut<Log>) {
    out.0.extend(events.read().map(|m| m.0.clone()));
}

/// The armed player with the stats plugin, its character's sheet and the game's action rules
/// (the sheet's moves, so a roll starts). Returns the body and the character entity.
fn armed_with_stats() -> (App, Entity, Entity) {
    let sheet_def = sf_combat::load(&mw_combat::SWORD_1H, &tests_combat::slot_len).expect("sheet compiles");
    let (mut app, player) = app_setup(60, &mw_controls_bevy::keymap(), |app| {
        add_stats(app);
        combat::add(app, Some(sheet_def.clone()), &PlayerClips::default());
        app.init_resource::<Log>().add_systems(Update, log);
    });
    app.insert_resource(rules(&[], Some(&sheet_def)));
    let stats = sheet(&app, PLAYER, PLAYER_POOLS);
    let character = app.world_mut().spawn((PlayerCharacter { key: HOST_KEY }, stats)).id();
    app.world_mut().entity_mut(player).insert(PlayerBody);
    frames(&mut app, 5);
    (app, player, character)
}

fn frames(app: &mut App, n: usize) {
    for _ in 0..n {
        app.update();
    }
}

fn tick(app: &App) -> u32 {
    app.world().resource::<StatTick>().0
}

/// `(old, new)` of every `Changed` of `stat` on `owner` with cause `Combat`.
fn combat_changes(app: &App, owner: StatOwner, stat: sf_stats_bevy::sf_stats::StatIdx) -> Vec<(f32, f32)> {
    let changes = app.world().resource::<Log>().0.iter().filter_map(|e| match *e {
        StatEvent::Changed { owner: o, stat: s, old, new, cause } if o == owner && s == stat && cause.kind == CauseKind::Combat => Some((old, new)),
        _ => None,
    });
    changes.collect()
}

#[test]
fn the_player_body_links_its_characters_sheet_and_combat_sees_its_pools() {
    let (app, player, character) = armed_with_stats();
    assert_eq!(app.world().get::<CombatSheet>(player).map(|l| l.owner), Some(PLAYER));
    assert!(app.world().get::<Stats>(character).unwrap().inputs.combatant, "combat owns the stamina regen");
    let v = app.world().get::<Combatant>(player).unwrap().fighter.vitals;
    assert_eq!((v.health.cur, v.health.max), (35.0, 35.0), "health 1:1");
    assert_eq!((v.stamina.cur, v.stamina.max), (100.0, 100.0), "stamina = fatigue x 0.5");
}

/// Presses Dodge on the player's command once.
fn press_dodge(mut chars: Query<&mut ActionCharacter, With<PlayerBody>>, mut done: Local<bool>) {
    for mut c in &mut chars {
        if !*done {
            // With a direction: a neutral dodge backsteps (C2c2).
            c.command.stick = Vec2::Y;
            c.command.buttons.pressed.insert(ActionClass::Dodge);
            c.command.buttons.held.insert(ActionClass::Dodge);
            *done = true;
        }
    }
}

#[test]
fn a_roll_costs_the_players_fatigue_through_the_stamina_mapping() {
    let (mut app, player, character) = armed_with_stats();
    let roll = app.world().resource::<combat::PlayerCombat>().sheet.as_ref().unwrap().rule_key("roll");
    app.add_systems(FixedUpdate, press_dodge.in_set(ActionSystems::Command));
    let mut rolled = false;
    for _ in 0..10 {
        app.update();
        rolled |= app.world().get::<ActionCharacter>(player).unwrap().state.mov == roll;
    }
    assert!(rolled, "the roll started");
    // The sheet's roll costs 12 stamina: 24 fatigue, charged on the start tick.
    let changes = combat_changes(&app, PLAYER, FATIGUE);
    assert_eq!(changes.first(), Some(&(200.0, 176.0)), "{changes:?}");
    let (fatigue, max) = pool_of(&app, character, FATIGUE);
    assert!(max == 200.0 && fatigue < max, "fatigue {fatigue}/{max}");
    assert!(app.world().resource::<Log>().0.iter().all(|e| !matches!(e, StatEvent::Changed { stat, .. } if *stat == HEALTH)), "health untouched");
}

#[test]
fn combat_regen_replaces_the_stats_regen_for_a_combatant_and_hands_it_back_without_a_body() {
    let (mut app, player, character) = armed_with_stats();
    {
        let table = app.world().resource::<StatTableRes>().0.clone();
        let rules = app.world().resource::<sf_stats_bevy::StatRules>().0.clone();
        let mut stats = app.world_mut().get_mut::<Stats>(character).unwrap();
        let cause = sf_stats_bevy::sf_stats::Cause { kind: CauseKind::Debug, source: None, tick: 0 };
        assert_eq!(stats.apply(&table, &rules, &[StatOp::PoolSetCurrent { pool: FATIGUE, value: 140.0 }], cause, &mut Vec::new()), 0);
    }
    let t0 = tick(&app);
    frames(&mut app, 20);
    let ticks = tick(&app) - t0;
    assert!(ticks >= 10, "{ticks} fixed ticks");
    // Combat's 45 stamina/s at 60 Hz = 0.75 stamina = 1.5 fatigue a tick, and nothing from the
    // stats model's own fatigue regen (10/s) on top.
    #[allow(clippy::cast_precision_loss)]
    let want = 140.0 + 1.5 * ticks as f32;
    assert_eq!(pool_of(&app, character, FATIGUE).0, want);
    // The body goes (F11, free camera): the character keeps regenerating, by the stats model.
    app.world_mut().despawn(player);
    let before = pool_of(&app, character, FATIGUE).0;
    frames(&mut app, 6);
    assert!(!app.world().get::<Stats>(character).unwrap().inputs.combatant, "no combatant links it");
    let after = pool_of(&app, character, FATIGUE).0;
    assert!(after > before && after - before < 1.5 * 6.0, "stats regen {before} -> {after}");
}

/// A landed hit as the combat step applies it: the defender's health drops by `amount`.
#[derive(Resource, Default)]
struct Hit(Option<(Entity, f32)>);

fn land_hit(mut hit: ResMut<Hit>, mut fighters: Query<&mut Combatant>) {
    let Some((who, amount)) = hit.0.take() else { return };
    if let Ok(mut c) = fighters.get_mut(who) {
        c.fighter.vitals.apply(sf_combat::PoolDelta { health: -amount, ..sf_combat::PoolDelta::default() });
    }
}

/// The armed player and a standing training dummy whose dressed character carries a sheet (as
/// `mw_rpg_bevy::stats` gives every NPC character); returns the dummy body and avatar.
fn with_dummy() -> (App, Entity, Entity) {
    let (mut app, _player, _character) = armed_with_stats();
    dummy::systems::<Statics>(&mut app);
    app.init_resource::<Hit>().add_systems(FixedUpdate, land_hit.after(CombatSystems::Step).before(StatSystems::Combat));
    let root = app.world_mut().spawn_empty().id();
    let feet = WorldPos::ORIGIN.offset(Vec3::new(0.0, 1.5, 7.0));
    let d = dummy::spawn(&mut app.world_mut().commands(), 0, (feet, 0.0), root);
    app.world_mut().flush();
    let avatar = app.world().get::<Children>(d).and_then(|c| c.iter().find(|&e| app.world().entity(e).contains::<dummy::DummyAvatar>())).unwrap();
    let stats = sheet(&app, StatOwner::Actor(ActorKey(u128::from(avatar.to_bits()))), [28.0, 40.0, 150.0]);
    app.world_mut().entity_mut(avatar).insert(stats);
    frames(&mut app, 30);
    (app, d, avatar)
}

#[test]
fn a_hit_on_the_dummy_lowers_its_sheets_health_and_a_sheet_death_refills_it() {
    let (mut app, d, avatar) = with_dummy();
    let owner = app.world().get::<Stats>(avatar).unwrap().owner;
    assert_eq!(app.world().get::<CombatSheet>(d).map(|l| l.owner), Some(owner));
    assert_eq!(pool_of(&app, avatar, HEALTH), (dummy::DUMMY_HEALTH, dummy::DUMMY_HEALTH), "the dummy's health on its sheet");
    app.world_mut().resource_mut::<Hit>().0 = Some((d, 13.0));
    frames(&mut app, 3);
    assert_eq!(pool_of(&app, avatar, HEALTH).0, 87.0, "exactly the hit's damage");
    assert_eq!(combat_changes(&app, owner, HEALTH), [(100.0, 87.0)]);
    assert_eq!(app.world().get::<Combatant>(d).unwrap().fighter.vitals.health.cur, 87.0, "combat reads it back");
    // A hit leaving 0.5 health: alive to combat (> 0), dead to the sheet (< 1): `Depleted` is the
    // death, the dummy refills.
    app.world_mut().resource_mut::<Hit>().0 = Some((d, 86.5));
    frames(&mut app, 3);
    let depleted = app.world().resource::<Log>().0.iter().any(|e| matches!(e, StatEvent::Depleted { owner: o, pool, .. } if *o == owner && *pool == HEALTH));
    assert!(depleted, "Depleted(health)");
    assert_eq!(pool_of(&app, avatar, HEALTH), (dummy::DUMMY_HEALTH, dummy::DUMMY_HEALTH), "refilled");
}

/// BG-444: a blow that leaves the player less than one health kills them: `Depleted` comes a tick before the refresh
/// would show combat a zero, and the death cycle only takes a body that is dead when it looks.
#[test]
fn a_blow_that_leaves_less_than_one_health_kills_the_player() {
    let (mut app, player, _character) = armed_with_stats();
    app.init_resource::<Hit>().add_systems(FixedUpdate, land_hit.after(CombatSystems::Step).before(StatSystems::Combat));
    app.world_mut().entity_mut(player).insert(sf_death_bevy::DeathCycle);
    app.world_mut().resource_mut::<Hit>().0 = Some((player, PLAYER_POOLS[0] - 0.8));
    frames(&mut app, 3);
    assert!(app.world().get::<Combatant>(player).unwrap().fighter.dead());
    assert!(app.world().resource::<sf_death_bevy::PlayerDeath>().is_dead(), "the death screen's cycle runs");
}

/// A sheet death is the health after all of a tick's commands: a dip undone in the same tick kills nobody, a killing blow
/// with a heal beside it kills once, and combat reads the same health as the sheet both times.
#[test]
fn effects_of_one_tick_kill_once_or_not_at_all() {
    let (mut app, player, character) = armed_with_stats();
    app.init_resource::<Fallen>().add_systems(Update, |mut died: MessageReader<sf_combat_bevy::CombatantDied>, mut n: ResMut<Fallen>| n.0 += died.read().count());
    let by = |delta, below_zero, above_max| {
        StatCommand::new(PLAYER, CauseKind::Effect, vec![StatOp::PoolAdjust { pool: HEALTH, delta, below_zero, above_max }])
    };
    let both = |app: &App| (app.world().get::<Combatant>(player).unwrap().fighter.vitals.health.cur, pool_of(app, character, HEALTH).0);
    app.world_mut().write_message(by(-50.0, true, false));
    app.world_mut().write_message(by(45.0, false, true));
    frames(&mut app, 3);
    assert_eq!((both(&app), app.world().resource::<Fallen>().0), ((30.0, 30.0), 0), "a fortify replaced by a weaker one");
    app.world_mut().write_message(by(-1000.0, false, false));
    app.world_mut().write_message(by(20.0, false, false));
    frames(&mut app, 3);
    assert_eq!((both(&app), app.world().resource::<Fallen>().0), ((0.0, 0.0), 1), "a killing blow and a heal");
}

/// Every `CombatantDied`.
#[derive(Resource, Default)]
struct Fallen(usize);

/// C2a: a sparring dummy's hit on the player goes to the player's sheet through the S5 wiring:
/// exactly the rules' damage (attack 10 x mv 1.0), cause `Combat`, and combat reads it back.
#[test]
fn a_sparring_hit_lowers_the_players_sheet_health_by_the_rules_amount() {
    let (mut app, player, character) = armed_with_stats();
    dummy::systems::<Statics>(&mut app);
    tests_sparring::slash_tracks(&mut app);
    // light1 only, one swing in the run (the shipped table may open with a heavy).
    tests_sparring::light1_only(&mut app, 10.0);
    let root = app.world_mut().spawn_empty().id();
    let feet = app.world().get::<ActionBody>(player).unwrap().loco.position;
    dummy::spawn_kind(&mut app.world_mut().commands(), 0, dummy::DummyKind::Sparring, (feet.offset(Vec3::new(0.0, 0.0, 1.2)), std::f32::consts::PI), root);
    app.world_mut().flush();
    assert_eq!(pool_of(&app, character, HEALTH).0, PLAYER_POOLS[0]);
    // The duelist strikes once it stands and holds the token; one swing, one landing.
    frames(&mut app, 150);
    let after = PLAYER_POOLS[0] - mw_combat::DEFAULT_ATTACK;
    assert_eq!(pool_of(&app, character, HEALTH).0, after);
    assert_eq!(combat_changes(&app, PLAYER, HEALTH), [(PLAYER_POOLS[0], after)]);
    assert_eq!(app.world().get::<Combatant>(player).unwrap().fighter.vitals.health.cur, after, "combat reads it back");
}

/// `god` in the game: with the player's health kept, a sparring dummy's killing hit, a killing fall and a script's loss leave
/// it, and nobody dies; let go, each of the last two kills, and so does the hit.
#[test]
fn a_kept_health_outlives_a_hit_a_fall_and_a_script() {
    for keeps in [true, false] {
        let (mut app, player, character) = armed_with_stats();
        app.init_resource::<Fallen>().add_systems(Update, |mut died: MessageReader<sf_combat_bevy::CombatantDied>, mut n: ResMut<Fallen>| n.0 += died.read().count());
        app.world_mut().write_message(sf_stats_bevy::KeepHealth { owner: PLAYER, on: keeps });
        let set = |app: &mut App, value| {
            app.world_mut().write_message(StatCommand::new(PLAYER, CauseKind::Debug, vec![StatOp::PoolSetCurrent { pool: HEALTH, value }]));
            frames(app, 3);
            app.world_mut().resource_mut::<Fallen>().0 = 0;
        };
        let state = |app: &App| {
            let c = app.world().get::<Combatant>(player).unwrap();
            (pool_of(app, character, HEALTH).0, c.fighter.vitals.health.cur, app.world().resource::<Fallen>().0)
        };
        // What `mw_rpg_bevy::fall` and a script's `ModCurrentHealth` write.
        for kind in [CauseKind::Rules, CauseKind::Script] {
            set(&mut app, 5.0);
            app.world_mut().write_message(StatCommand::new(PLAYER, kind, vec![StatOp::PoolAdjust { pool: HEALTH, delta: -999.0, below_zero: false, above_max: false }]));
            frames(&mut app, 3);
            assert_eq!(state(&app), if keeps { (5.0, 5.0, 0) } else { (0.0, 0.0, 1) }, "{kind:?}, kept: {keeps}");
        }
        set(&mut app, 5.0);
        dummy::systems::<Statics>(&mut app);
        tests_sparring::slash_tracks(&mut app);
        tests_sparring::light1_only(&mut app, 10.0);
        let root = app.world_mut().spawn_empty().id();
        let feet = app.world().get::<ActionBody>(player).unwrap().loco.position;
        dummy::spawn_kind(&mut app.world_mut().commands(), 0, dummy::DummyKind::Sparring, (feet.offset(Vec3::new(0.0, 0.0, 1.2)), std::f32::consts::PI), root);
        app.world_mut().flush();
        app.init_resource::<Landed>().add_systems(Update, |mut hits: MessageReader<sf_combat_bevy::HitLanded>, mut n: ResMut<Landed>| n.0 += hits.read().count());
        frames(&mut app, 150);
        assert_eq!(app.world().resource::<Landed>().0, 1, "one hit, kept: {keeps}");
        // The arena refills a player that died.
        let full = PLAYER_POOLS[0];
        assert_eq!(state(&app), if keeps { (5.0, 5.0, 0) } else { (full, full, 1) }, "a hit, kept: {keeps}");
    }
}

/// Every `HitLanded`.
#[derive(Resource, Default)]
struct Landed(usize);

/// C3a-mw: a combatant with an outfit and a sheet gets its Morrowind poise pool and behaviour, and the
/// movesets take the Morrowind poise numbers. The test table has no Strength/Endurance: a heavy cuirass
/// gives base 40 + 0.3 x 60 = 58, full; bare, the maximum drops to 40 and the current value with it.
#[test]
fn an_outfitted_combatant_gets_its_morrowind_poise_pool() {
    use mw_combat::feel::HEAVY_ARMOR;
    use mw_combat::poise::{ArmourPart, PoiseParams};
    use sf_combat::Pool;
    let (mut app, player, _) = armed_with_stats();
    let fighter = |app: &App| app.world().get::<Combatant>(player).unwrap().fighter.clone();
    assert_eq!(fighter(&app).vitals.poise, None, "no outfit, no pool");
    let params = PoiseParams::default();
    assert_eq!(app.world().resource::<sf_combat_bevy::CombatData>().movesets.poise, params.tuning());
    app.world_mut().entity_mut(player).insert(poise::PoiseOutfit(vec![(ArmourPart::Cuirass, HEAVY_ARMOR)]));
    frames(&mut app, 3);
    let f = fighter(&app);
    let pool = f.vitals.poise.expect("a pool");
    assert!((pool.max - 58.0).abs() < 1e-4 && pool.cur == pool.max, "{pool:?}");
    assert_eq!(f.poise, params.spec());
    app.world_mut().entity_mut(player).insert(poise::PoiseOutfit(Vec::new()));
    frames(&mut app, 3);
    assert_eq!(fighter(&app).vitals.poise, Some(Pool { cur: 40.0, max: 40.0 }));
}

/// C27: a dressed combatant's worn weight becomes its `EquipLoad` at the refresh and the gate's `ActionLoad`.
/// The test table has no carry capacity (no Strength): bare is 0 (Light), anything worn is past every tier.
#[test]
fn a_dressed_combatant_gets_its_equip_load() {
    use sf_action::LoadClass;
    use sf_action_bevy::ActionLoad;
    use sf_combat_bevy::EquipLoad;
    let (mut app, player, _) = armed_with_stats();
    app.world_mut().entity_mut(player).insert((poise::WornWeight(0.0), EquipLoad(0.5)));
    frames(&mut app, 3);
    assert_eq!(app.world().get::<EquipLoad>(player), Some(&EquipLoad(0.0)), "bare: 0");
    assert_eq!(app.world().get::<ActionLoad>(player), Some(&ActionLoad(LoadClass::Light)));
    app.world_mut().entity_mut(player).insert(poise::WornWeight(10.0));
    frames(&mut app, 3);
    assert_eq!(app.world().get::<EquipLoad>(player), Some(&EquipLoad(mw_combat::load::OVERBURDENED)), "no capacity");
    assert_eq!(app.world().get::<ActionLoad>(player), Some(&ActionLoad(LoadClass::Over)));
}

/// The pool keeps its current value under a new maximum, full the first time.
#[test]
fn poise_pool_keeps_current_up_to_the_new_max() {
    use crate::vitals::poise_pool;
    use sf_combat::Pool;
    assert_eq!(poise_pool(None, 58.0), Pool { cur: 58.0, max: 58.0 });
    assert_eq!(poise_pool(Some(Pool { cur: 30.0, max: 58.0 }), 70.0), Pool { cur: 30.0, max: 70.0 });
    assert_eq!(poise_pool(Some(Pool { cur: 50.0, max: 58.0 }), 40.0), Pool { cur: 40.0, max: 40.0 });
}

/// CB-10's switches (`poise::PoiseOverride`): a sparring dummy dressed full heavy gets base 40 + 60 = 100 (the
/// test table has no Strength/Endurance), bare 40, each change full; pools off leaves it none; its own outfit
/// (no records here) none either. The body stands in for a sparring dummy (`dummy::Sparring`).
#[test]
fn the_poise_override_dresses_sparring_dummies_and_switches_pools_off() {
    use crate::poise::{DummyOutfit, PoiseOverride};
    use sf_combat::Pool;
    let (mut app, body, _) = armed_with_stats();
    poise::add(&mut app, None);
    app.world_mut().entity_mut(body).insert(dummy::Sparring);
    app.world_mut().spawn((sf_character_bevy::Character::record("NPC_", RecordId::new("fargoth")), ChildOf(body)));
    let pool = |app: &App| app.world().get::<Combatant>(body).unwrap().fighter.vitals.poise;
    let set = |app: &mut App, over: PoiseOverride| {
        *app.world_mut().resource_mut::<PoiseOverride>() = over;
        frames(app, 3);
    };
    frames(&mut app, 3);
    assert_eq!(pool(&app), None, "own outfit without records: no pool");
    set(&mut app, PoiseOverride { on: true, dummy: DummyOutfit::Heavy, ..PoiseOverride::default() });
    assert_eq!(pool(&app), Some(Pool { cur: 100.0, max: 100.0 }));
    app.world_mut().get_mut::<Combatant>(body).unwrap().fighter.vitals.poise = Some(Pool { cur: 20.0, max: 100.0 });
    set(&mut app, PoiseOverride { on: true, dummy: DummyOutfit::Bare, ..PoiseOverride::default() });
    assert_eq!(pool(&app), Some(Pool { cur: 40.0, max: 40.0 }), "a change refills");
    set(&mut app, PoiseOverride { on: false, dummy: DummyOutfit::Bare, ..PoiseOverride::default() });
    assert_eq!(pool(&app), None, "pools off");
    set(&mut app, PoiseOverride { on: true, dummy: DummyOutfit::Heavy, ..PoiseOverride::default() });
    assert_eq!(pool(&app), Some(Pool { cur: 100.0, max: 100.0 }), "back on, full");
    assert_eq!(DummyOutfit::Own.next().next().next(), DummyOutfit::Own);
}

/// CB-19's switch (`poise::PoiseOverride::player`, C27c): the player dressed in a set wears its records' pieces and
/// summed weight (an id without its record adds nothing), so its equip load follows (the test table has no carry
/// capacity: anything worn is Over, bare Light); bare and its own outfit weigh 0; each change refills its pool;
/// the sparring dummies' override leaves the player alone. Real sets and weights: `mw_exterior_bevy`
/// `real_install_the_sparring_gate_is_reachable`.
#[test]
fn the_player_armour_override_dresses_the_player_and_sets_its_load() {
    use crate::poise::{DummyOutfit, PlayerArmour, PoiseOutfit, PoiseOverride, WornWeight};
    use sf_action::LoadClass;
    use sf_action_bevy::ActionLoad;
    use tes3::esp::{Armor, ArmorData, ArmorType};
    let (mut app, player, _) = armed_with_stats();
    let mut db = RecordDb::new();
    db.register::<Armor>("ARMO").unwrap();
    let src = db.add_source("test", &[]);
    for (id, armor_type, weight) in [("glass_helm", ArmorType::Helmet, 3.0), ("glass_cuirass", ArmorType::Cuirass, 18.0)] {
        let a = Armor { id: id.into(), data: ArmorData { armor_type, weight, ..Default::default() }, ..Default::default() };
        db.define(src, RecordId::new(id), a).unwrap();
    }
    let rules = mw_actors::equip::EquipRules::from_db(&db);
    let glass = poise::set_outfit_and_weight(&db, &rules, PlayerArmour::Glass.ids().unwrap());
    assert_eq!(glass.0.len(), 2, "only the two records found");
    assert!((glass.1 - 21.0).abs() < 1e-6, "{}", glass.1);
    poise::add(&mut app, Some(Arc::new(db)));
    app.world_mut().spawn((sf_character_bevy::Character::record("NPC_", RecordId::new("player")), ChildOf(player)));
    let set = |app: &mut App, player: PlayerArmour, dummy: DummyOutfit| {
        app.world_mut().resource_mut::<PoiseOverride>().player = player;
        app.world_mut().resource_mut::<PoiseOverride>().dummy = dummy;
        frames(app, 3);
    };
    let worn = |app: &App| (app.world().get::<WornWeight>(player).copied(), app.world().get::<ActionLoad>(player).copied());
    let pool = |app: &App| app.world().get::<Combatant>(player).unwrap().fighter.vitals.poise;
    frames(&mut app, 3);
    assert_eq!(worn(&app), (Some(WornWeight(0.0)), Some(ActionLoad(LoadClass::Light))), "own outfit, no record: bare");
    set(&mut app, PlayerArmour::Glass, DummyOutfit::Own);
    assert_eq!(worn(&app), (Some(WornWeight(21.0)), Some(ActionLoad(LoadClass::Over))));
    assert_eq!(app.world().get::<PoiseOutfit>(player), Some(&PoiseOutfit(glass.0.clone())));
    let full = pool(&app).expect("a pool");
    assert!((full.cur - full.max).abs() < 1e-6);
    app.world_mut().get_mut::<Combatant>(player).unwrap().fighter.vitals.poise = Some(sf_combat::Pool { cur: 1.0, max: full.max });
    set(&mut app, PlayerArmour::Glass, DummyOutfit::Heavy);
    // Not refilled (its regeneration may have added a little).
    assert!(pool(&app).is_some_and(|p| p.cur < 0.5 * full.max), "the dummies' switch leaves the player as it is: {:?}", pool(&app));
    set(&mut app, PlayerArmour::Bare, DummyOutfit::Heavy);
    assert_eq!(worn(&app), (Some(WornWeight(0.0)), Some(ActionLoad(LoadClass::Light))));
    assert_eq!(pool(&app).map(|p| p.cur == p.max), Some(true), "a change refills");
    let mut cycle = PlayerArmour::Own;
    let labels: Vec<_> = (0..6)
        .map(|_| {
            cycle = cycle.next();
            cycle.label()
        })
        .collect();
    assert_eq!(labels, ["bare", "glass", "bonemold", "ebony", "daedric", "own"]);
}

/// C13b: a combatant with a sheet gets its defence in the rules' table: a weightless helm rating 10 (the test
/// table has no armour skills, so bare slots rate 0) gives 0.1 x 10 = 1; the GMST's silver multiplier is
/// copied. Its fighter id keys the entry.
#[test]
fn a_combatant_with_a_sheet_gets_its_defence_in_the_rules_table() {
    use crate::defense::{DefenseRecords, WornArmour, WornPiece};
    use mw_combat::poise::ArmourPart;
    let (mut app, player, _) = armed_with_stats();
    let rules = mw_actors::equip::EquipRules::from_db(&RecordDb::new());
    defense::systems(&mut app, DefenseRecords::new(Arc::new(RecordDb::new()), rules, 1.5));
    app.world_mut().entity_mut(player).insert(WornArmour(vec![WornPiece { part: ArmourPart::Helmet, rating: 10.0, class: None }]));
    frames(&mut app, 3);
    let id = app.world().get::<Combatant>(player).unwrap().fighter.id;
    let modern = &app.world().resource::<combat::ModernRules>().0;
    let defend = modern.stats.get(&id).and_then(|s| s.defend.clone()).expect("a defence entry");
    assert!((defend.armor_rating - 1.0).abs() < 1e-5, "{defend:?}");
    assert!(defend.resist.is_empty() && defend.resist_normal == 0.0);
    assert!((modern.params.silver_mult - 1.5).abs() < 1e-6);
}

/// BG-308: what the player puts on or takes off counts at once: weight, load class, pool and armour pieces; a wounded
/// pool is not refilled by it.
#[test]
fn changing_armour_changes_the_load_the_poise_and_the_rating_at_once() {
    use crate::defense::{DefenseRecords, WornArmour};
    use crate::poise::WornWeight;
    use sf_action::LoadClass;
    use sf_action_bevy::ActionLoad;
    use sf_character_bevy::Character;
    use tes3::esp::{Armor, ArmorData, ArmorType};
    let (mut app, player, _) = armed_with_stats();
    let mut db = RecordDb::new();
    db.register::<Armor>("ARMO").unwrap();
    let src = db.add_source("test", &[]);
    let a = Armor { id: "cuirass".into(), data: ArmorData { armor_type: ArmorType::Cuirass, weight: 18.0, ..Default::default() }, ..Default::default() };
    db.define(src, RecordId::new("cuirass"), a).unwrap();
    let shield = Armor { id: "shield".into(), data: ArmorData { armor_type: ArmorType::Shield, weight: 9.0, armor_rating: 12, ..Default::default() }, ..Default::default() };
    db.define(src, RecordId::new("shield"), shield).unwrap();
    let (db, rules) = (Arc::new(db), mw_actors::equip::EquipRules::from_db(&RecordDb::new()));
    poise::add(&mut app, Some(db.clone()));
    hit_feel::add(&mut app, Some(db.clone()));
    defense::systems(&mut app, DefenseRecords::new(db, rules, 1.0));
    let avatar = app.world_mut().spawn((Character::record("NPC_", RecordId::new("player")), ChildOf(player))).id();
    let mut wear = |ids: &[&str]| {
        if let Character::Record { state, .. } = &mut *app.world_mut().get_mut::<Character>(avatar).unwrap() {
            state.worn = Some(ids.iter().map(|i| RecordId::new(i)).collect());
        }
        frames(&mut app, 3);
        let w = app.world();
        let pool = w.get::<Combatant>(player).unwrap().fighter.vitals.poise.unwrap();
        (w.get::<WornWeight>(player).unwrap().0, w.get::<ActionLoad>(player).unwrap().0, w.get::<WornArmour>(player).unwrap().0.len(), pool.max)
    };
    let bare = wear(&[]);
    let dressed = wear(&["cuirass"]);
    assert_eq!((bare.0, bare.1, bare.2), (0.0, LoadClass::Light, 0));
    assert_eq!((dressed.0, dressed.1, dressed.2), (18.0, LoadClass::Over, 1));
    assert!(dressed.3 > bare.3, "{dressed:?} {bare:?}");
    assert_eq!(wear(&[]), bare);
    // What a hit on the body sounds like: one of eight places.
    let plates = |app: &App| app.world().get::<sf_combat_bevy::HitMaterial>(player).unwrap().body.iter().filter(|m| **m != sf_combat::feel::FLESH).count();
    assert_eq!(wear(&["cuirass"]), dressed);
    assert_eq!(plates(&app), 1, "the cuirass");
    // A shield in hand, and gone again.
    let mut hold = |items: &[&str]| {
        let held = |id: &&str| sf_character::HeldItem { item: RecordId::new(id), model: sf_vfs::VfsPath::new("a.nif").unwrap(), hand: sf_character::Hand::Off, drawn: None, sheathed: None, light: None };
        if let Character::Record { state, .. } = &mut *app.world_mut().get_mut::<Character>(avatar).unwrap() {
            (state.worn, state.held) = (Some(Vec::new()), Some(items.iter().map(held).collect()));
        }
        frames(&mut app, 3);
        let w = app.world();
        let pieces = w.get::<WornArmour>(player).unwrap().0.iter().map(|p| (p.part, p.rating)).collect::<Vec<_>>();
        (w.get::<WornWeight>(player).unwrap().0, pieces, w.get::<Combatant>(player).unwrap().fighter.vitals.poise.unwrap().max)
    };
    let with = hold(&["shield"]);
    assert_eq!((with.0, with.1.as_slice()), (9.0, &[(mw_combat::poise::ArmourPart::Shield, 12.0)][..]));
    assert!(with.2 > bare.3, "{with:?} {bare:?}");
    let without = hold(&["iron dagger"]);
    assert_eq!((without.0, without.1.len(), without.2), (0.0, 0, bare.3));
    assert_eq!(plates(&app), 0, "nothing worn, all flesh");
}

/// Items made in play (here even with their own `id` empty) are in the fight as content is; records replaced under the same id, or gone,
/// leave nothing of the old ones.
#[test]
fn made_items_fight_and_replaced_ones_leave_nothing() {
    use crate::defense::{DefenseRecords, WornArmour};
    use sf_character_bevy::Character;
    use tes3::esp::{Armor, ArmorData, ArmorType, Weapon, WeaponData, WeaponType};
    let (mut app, player, _) = armed_with_stats();
    let mut db = RecordDb::new();
    db.register::<Armor>("ARMO").unwrap();
    db.register::<Weapon>("WEAP").unwrap();
    let (base, rules) = (Arc::new(db), mw_actors::equip::EquipRules::from_db(&RecordDb::new()));
    poise::add(&mut app, Some(base.clone()));
    hit_feel::add(&mut app, Some(base.clone()));
    defense::systems(&mut app, DefenseRecords::new(base.clone(), rules, 1.0));
    let made = |weight: f32, chop_max: u8| {
        let mut db = RecordDb::over(base.clone());
        let src = db.add_source("play", &[]);
        let armour = ArmorData { armor_type: ArmorType::Cuirass, weight, ..Default::default() };
        db.define(src, RecordId::new("save:armor.0"), Armor { data: armour, ..Default::default() }).unwrap();
        let blade = WeaponData { weapon_type: WeaponType::LongBladeOneHand, chop_max, ..Default::default() };
        db.define(src, RecordId::new("save:sword.0"), Weapon { data: blade, ..Default::default() }).unwrap();
        Arc::new(db)
    };
    let mut character = Character::record("NPC_", RecordId::new("player"));
    let Character::Record { state, .. } = &mut character else { unreachable!() };
    state.worn = Some(vec![RecordId::new("save:armor.0")]);
    let model = sf_vfs::VfsPath::new("a.nif").unwrap();
    state.held = Some(vec![sf_character::HeldItem { item: RecordId::new("save:sword.0"), model, hand: sf_character::Hand::Main, drawn: None, sheathed: None, light: None }]);
    app.world_mut().spawn((character, ChildOf(player)));
    let mut with = |records: Arc<RecordDb>| {
        set_item_records(app.world_mut(), records);
        frames(&mut app, 3);
        let w = app.world();
        let plates = w.get::<sf_combat_bevy::HitMaterial>(player).unwrap().body.iter().filter(|m| **m != sf_combat::feel::FLESH).count();
        let blade = w.get::<combat::Wielded>(player).unwrap().weapon.clone();
        let chop = blade.as_ref().map(|id| w.resource::<DefenseRecords>().db().get::<Weapon>(id).unwrap().data.chop_max);
        (w.get::<poise::WornWeight>(player).unwrap().0, w.get::<WornArmour>(player).unwrap().0.len(), plates, blade.map(|b| b.as_str().to_owned()), chop)
    };
    let sword = || Some("save:sword.0".to_owned());
    assert_eq!(with(made(18.0, 12)), (18.0, 1, 1, sword(), Some(12)));
    assert_eq!(with(made(9.0, 30)), (9.0, 1, 1, sword(), Some(30)), "another item under the same id");
    assert_eq!(with(base.clone()), (0.0, 0, 0, None, None), "gone");
}

/// The rolls' root travel from the last bake, m, at the sheet's root scales.
#[test]
#[ignore = "measurement: distance of the rolls and backsteps by load"]
fn measure_the_rolls_travel() {
    let Some(asset) = mw_testkit::last_humanoid() else { return };
    for (slot, scales) in [("dodge.roll.fwd", &[0.75, 0.65, 0.55, 0.38][..]), ("dodge.backstep", &[1.0, 0.6][..])] {
        let clip = &asset.clips[usize::from(asset.graph.slot_clip(slot).expect("a clip"))];
        let way = (clip.root_at(clip.duration).position - clip.root_at(0.0).position).length();
        println!("{slot}: {:?}", scales.iter().map(|s| format!("{:.2}", way * s)).collect::<Vec<_>>());
    }
}

/// Combatants the refresh wrote, by its own place in the tick.
#[derive(Resource, Default)]
struct Written(usize);

fn count_written(changed: Query<(), Changed<Combatant>>, mut n: ResMut<Written>) {
    n.0 += changed.iter().count();
}

/// Combat takes 5 health from this fighter in the next tick.
#[derive(Resource, Default)]
struct Blow(Option<Entity>);

fn blow(mut on: ResMut<Blow>, mut fighters: Query<&mut Combatant>) {
    if let Some(e) = on.0.take() {
        fighters.get_mut(e).expect("a fighter").fighter.vitals.health.cur -= 5.0;
    }
}

/// Ten fighters linked to their sheets and 500 bystanders, under the vitals glue alone (the combat step writes every
/// fighter each tick anyway). Every update is one fixed tick.
fn a_crowd() -> (App, Vec<Entity>, Vec<Entity>) {
    let mut app = App::new();
    app.add_plugins((TaskPoolPlugin::default(), bevy_time::TimePlugin));
    app.insert_resource(bevy_time::TimeUpdateStrategy::ManualDuration(std::time::Duration::from_micros(15_625)));
    add_stats(&mut app);
    app.init_resource::<Written>().init_resource::<Blow>().add_systems(
        FixedUpdate,
        (
            (vitals::refresh_vitals, count_written, blow).chain().after(StatSystems::Apply).before(StatSystems::Combat),
            vitals::return_differences.in_set(StatSystems::Combat),
        ),
    );
    let person = |app: &mut App, i: u128| {
        let stats = sheet(app, StatOwner::Actor(ActorKey(i)), PLAYER_POOLS);
        app.world_mut().spawn(stats).id()
    };
    let bystanders = (0..500).map(|i| person(&mut app, 1000 + i)).collect();
    let moves = sf_combat::load(&mw_combat::SWORD_1H, &tests_combat::slot_len).expect("sheet compiles");
    let fighters = (0..10).map(|i| {
        let e = person(&mut app, i.into());
        let fighter = mw_combat::fighter(CharacterId(i), &moves, 1.0, 1.0, (0.3, 1.8), false);
        app.world_mut().entity_mut(e).insert((Combatant::new(fighter), CombatSheet::of(StatOwner::Actor(ActorKey(i.into())))));
        e
    });
    let fighters = fighters.collect();
    frames(&mut app, 3);
    app.world_mut().resource_mut::<Written>().0 = 0;
    (app, fighters, bystanders)
}

fn flag(app: &App, e: Entity) -> bool {
    app.world().get::<Stats>(e).expect("a sheet").inputs.combatant
}

fn set_flag(app: &mut App, e: Entity) {
    app.world_mut().get_mut::<Stats>(e).expect("a sheet").inputs.combatant = true;
}

/// A sheet that was read would have lost the flag set on it behind the glue's back: a counter in the sheets themselves.
#[test]
fn five_hundred_bystanders_are_not_read_and_a_still_fighter_is_not_written() {
    let (mut app, fighters, bystanders) = a_crowd();
    assert!(fighters.iter().all(|&e| flag(&app, e)) && !bystanders.iter().any(|&e| flag(&app, e)));
    for &e in &bystanders {
        set_flag(&mut app, e);
    }
    let t0 = tick(&app);
    frames(&mut app, 100);
    assert_eq!(tick(&app) - t0, 100);
    assert_eq!(bystanders.iter().filter(|&&e| !flag(&app, e)).count(), 0, "none read in 100 ticks");
    assert_eq!(app.world().resource::<Written>().0, 0, "ten fighters at rest: none written");
    // What combat takes after the rest is on the sheet in its tick, and only that fighter was written.
    app.world_mut().resource_mut::<Blow>().0 = Some(fighters[3]);
    frames(&mut app, 1);
    assert_eq!((pool_of(&app, fighters[3], HEALTH).0, pool_of(&app, fighters[4], HEALTH).0), (30.0, 35.0));
    frames(&mut app, 10);
    assert_eq!(app.world().resource::<Written>().0, 1);
    // One sheet arrives: all are read once, and those nobody links lose the flag in that tick.
    let new = sheet(&app, StatOwner::Actor(ActorKey(5000)), PLAYER_POOLS);
    app.world_mut().spawn(new);
    frames(&mut app, 1);
    assert_eq!(bystanders.iter().filter(|&&e| flag(&app, e)).count(), 0);
}

/// After a long rest: a fighter that is none any more, one that is parked with its worldspace, a sheet that arrives with the
/// flag, and one loaded over a linked one, each in the tick the old scan had it.
#[test]
fn a_flag_goes_with_its_fighter_in_the_same_tick() {
    let (mut app, fighters, _) = a_crowd();
    frames(&mut app, 100);
    app.world_mut().entity_mut(fighters[0]).remove::<(Combatant, CombatSheet)>();
    frames(&mut app, 1);
    assert!(!flag(&app, fighters[0]) && flag(&app, fighters[1]));
    // Parked as a fighter, back as a bystander.
    frames(&mut app, 100);
    app.world_mut().entity_mut(fighters[1]).insert(bevy_ecs::entity_disabling::Disabled);
    frames(&mut app, 100);
    assert!(flag(&app, fighters[1]), "out of reach of every query");
    app.world_mut().entity_mut(fighters[1]).remove::<(bevy_ecs::entity_disabling::Disabled, Combatant, CombatSheet)>();
    frames(&mut app, 1);
    assert!(!flag(&app, fighters[1]));
    // Never linked in this run.
    frames(&mut app, 100);
    let mut new = sheet(&app, StatOwner::Actor(ActorKey(5000)), PLAYER_POOLS);
    new.inputs.combatant = true;
    let stranger = app.world_mut().spawn(new).id();
    frames(&mut app, 1);
    assert!(!flag(&app, stranger));
    // A load: a new sheet over the linked one, without the flag.
    frames(&mut app, 100);
    let loaded = sheet(&app, StatOwner::Actor(ActorKey(2)), [20.0, 50.0, 200.0]);
    app.world_mut().entity_mut(fighters[2]).insert(loaded);
    frames(&mut app, 1);
    assert!(flag(&app, fighters[2]));
    assert_eq!(app.world().get::<Combatant>(fighters[2]).unwrap().fighter.vitals.health.cur, 20.0);
    frames(&mut app, 100);
    app.world_mut().entity_mut(fighters[2]).remove::<(Combatant, CombatSheet)>();
    frames(&mut app, 1);
    assert!(!flag(&app, fighters[2]));
}

/// The table can come after the sheets: the first tick that has it reads them all.
#[test]
fn a_flag_from_before_the_table_is_cleared_by_the_first_tick_with_one() {
    let (mut app, _, bystanders) = a_crowd();
    let table = app.world_mut().remove_resource::<StatTableRes>().expect("the table");
    let mut old = app.world().get::<Stats>(bystanders[7]).expect("a sheet").clone();
    old.inputs.combatant = true;
    app.world_mut().entity_mut(bystanders[7]).insert(old);
    frames(&mut app, 5);
    assert!(flag(&app, bystanders[7]), "nothing runs without a table");
    app.world_mut().insert_resource(table);
    frames(&mut app, 1);
    assert!(!flag(&app, bystanders[7]));
}
