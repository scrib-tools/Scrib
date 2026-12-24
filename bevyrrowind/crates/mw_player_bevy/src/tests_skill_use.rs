use std::sync::Arc;

use bevy_app::{App, FixedUpdate};
use mw_actors::equip::EquipRules;
use mw_combat::feel::{HEAVY_ARMOR, LIGHT_ARMOR};
use mw_game_core::player::HOST_KEY;
use sf_action::TagId;
use sf_character::{Hand, HeldItem};
use sf_character_bevy::Character;
use sf_coords::WorldPos;
use sf_combat::{Dealt, GuardResult, Side, Tier};
use sf_combat_bevy::{HitFeelCue, HitLanded};
use sf_records::{RecordDb, RecordId};
use sf_stats_bevy::sf_stats::{Rebase, Role, StatDef, StatEvent, StatIdx, StatKind, StatOwner, StatTable, TestModel};
use sf_stats_bevy::{SfStatsPlugin, StatMessage, StatRules, StatTableRes, Stats};
use tes3::esp::{Weapon, WeaponData, WeaponType};

use super::*;
use crate::defense::DefenseRecords;
use crate::vitals::CombatSheet;

const SKILLS: [&str; 6] = ["longblade", "marksman", "handtohand", "block", "heavyarmor", "unarmored"];

#[derive(Resource, Default)]
struct Used(Vec<(StatIdx, u8)>);

fn collect(mut events: MessageReader<StatMessage>, mut used: ResMut<Used>) {
    for StatMessage(e) in events.read() {
        if let StatEvent::SkillUsed { skill, use_kind, .. } = e {
            used.0.push((*skill, *use_kind));
        }
    }
}

fn setup() -> (App, Entity, Entity, StatTable) {
    let mut defs = vec![StatDef { key: "health".into(), kind: StatKind::Pool { depleted_below: 1.0, rebase: Rebase::KeepCurrent }, group: "t".into(), public: false, label: String::new() }];
    defs.extend(SKILLS.map(|k| StatDef { key: k.into(), kind: StatKind::Value { min: 0.0, cap: None }, group: "t".into(), public: false, label: String::new() }));
    let table = StatTable::new(defs, &[(Role::Health, "health".into())]).expect("table");
    let mut db = RecordDb::new();
    db.register::<Weapon>("WEAP").unwrap();
    let src = db.add_source("test", &[]);
    let sword = Weapon { id: "sword".into(), data: WeaponData { weapon_type: WeaponType::LongBladeOneHand, ..Default::default() }, ..Default::default() };
    db.define(src, RecordId::new("sword"), sword).unwrap();
    let mut app = App::new();
    app.add_plugins((bevy_time::TimePlugin, SfStatsPlugin))
        .insert_resource(StatTableRes(Arc::new(table.clone())))
        .insert_resource(StatRules(Arc::new(TestModel::default().rules())))
        .insert_resource(DefenseRecords::new(Arc::new(db), EquipRules::from_db(&RecordDb::new()), 1.0))
        .add_message::<HitLanded>()
        .add_message::<HitFeelCue>()
        .init_resource::<Used>();
    app.add_systems(FixedUpdate, collect.after(sf_stats_bevy::StatSystems::Events));
    add(&mut app);
    let owner = StatOwner::Player(HOST_KEY);
    let sheet = {
        let (t, r) = (&app.world().resource::<StatTableRes>().0, &app.world().resource::<StatRules>().0);
        let mut s = sf_stats_bevy::sf_stats::Sheet::new(t);
        s.settle(t, r, &sf_stats_bevy::sf_stats::Inputs::default(), sf_stats_bevy::sf_stats::Settle::NewCharacter);
        Stats::new(owner, s, sf_stats_bevy::sf_stats::Inputs::default())
    };
    app.world_mut().spawn(sheet);
    let held = HeldItem { item: RecordId::new("sword"), model: sf_vfs::VfsPath::new("a.nif").unwrap(), hand: Hand::Main, drawn: None, sheathed: None, light: None };
    let mut character = Character::record("NPC_", RecordId::new("player"));
    if let Character::Record { state, .. } = &mut character {
        state.held = Some(vec![held]);
    }
    let player = app.world_mut().spawn((CombatSheet::of(owner), character)).id();
    let foe = app.world_mut().spawn_empty().id();
    (app, player, foe, table)
}

fn hit(attacker: Entity, defender: Entity, guard: GuardResult) -> HitLanded {
    HitLanded {
        attacker,
        defender,
        hit: 0,
        point: WorldPos::default(),
        kind: TagId::of("slash"),
        tier: Tier::Small,
        side: Side::Front,
        guard,
        feel: TagId::of("medium"),
        credit: Some(attacker),
        damage: Dealt::default(),
        buildup: Dealt::default(),
        push: 0.0,
        note: None,
        token: None,
        raw: 0.0,
        absorbed: 0.0,
    }
}

/// `hit` with 5 points of damage dealt.
fn wounding(mut hit: HitLanded) -> HitLanded {
    hit.damage = Dealt::from_packet(&[(sf_combat::DamageType::default(), 5.0)]);
    hit
}

fn cue(attacker: Entity, defender: Entity, guard: GuardResult, material: TagId) -> HitFeelCue {
    HitFeelCue { attacker, defender, point: WorldPos::default(), tier: Tier::Small, guard, class: TagId::of("medium"), material, feel: sf_combat::feel::HitFeel::default() }
}

#[test]
fn the_mappings_follow_the_records() {
    assert_eq!(weapon_skill(WeaponType::AxeTwoHand), "axe");
    assert_eq!(weapon_skill(WeaponType::BluntTwoWide), "bluntweapon");
    assert_eq!(weapon_skill(WeaponType::MarksmanThrown), "marksman");
    assert_eq!(armour_skill(LIGHT_ARMOR), "lightarmor");
    assert_eq!(armour_skill(HEAVY_ARMOR), "heavyarmor");
    assert_eq!(armour_skill(sf_combat::feel::FLESH), "unarmored");
}

/// A scripted exchange: three hits by the player's sword, two held blows (blocks), one wounding blow on heavy armour
/// and one on bare flesh, one blow that dealt nothing, and a foe's own hit on another foe, give exactly 3 + 2 + 1 + 1 `SkillUsed`, each on its skill and
/// use kind 0. A hit between two non-players trains nothing.
#[test]
fn a_scripted_fight_counts_its_skill_uses() {
    let (mut app, player, foe, table) = setup();
    let w = app.world_mut();
    for _ in 0..3 {
        w.write_message(hit(player, foe, GuardResult::Unguarded));
    }
    for _ in 0..2 {
        w.write_message(hit(foe, player, GuardResult::Held));
        w.write_message(cue(foe, player, GuardResult::Held, HEAVY_ARMOR));
    }
    w.write_message(wounding(hit(foe, player, GuardResult::Unguarded)));
    w.write_message(cue(foe, player, GuardResult::Unguarded, HEAVY_ARMOR));
    w.write_message(wounding(hit(foe, player, GuardResult::Unguarded)));
    w.write_message(cue(foe, player, GuardResult::Unguarded, sf_combat::feel::FLESH));
    // A blow that dealt nothing trains no armour (`OpenMW` `healthDamage > 0`).
    w.write_message(hit(foe, player, GuardResult::Unguarded));
    w.write_message(cue(foe, player, GuardResult::Unguarded, HEAVY_ARMOR));
    w.write_message(hit(foe, foe, GuardResult::Unguarded));
    w.run_schedule(FixedUpdate);
    let idx = |k: &str| table.find(k).unwrap();
    let mut used = app.world().resource::<Used>().0.clone();
    used.sort_by_key(|(s, _)| s.0);
    let mut want = vec![(idx("longblade"), 0); 3];
    want.extend([(idx("block"), 0); 2]);
    want.push((idx("heavyarmor"), 0));
    want.push((idx("unarmored"), 0));
    want.sort_by_key(|(s, _)| s.0);
    assert_eq!(used, want);
}

/// Bare hands train Hand-to-hand.
#[test]
fn bare_hands_train_hand_to_hand() {
    let (mut app, player, foe, table) = setup();
    if let Character::Record { state, .. } = &mut *app.world_mut().get_mut::<Character>(player).unwrap() {
        state.held = None;
    }
    app.world_mut().write_message(hit(player, foe, GuardResult::Unguarded));
    app.world_mut().run_schedule(FixedUpdate);
    assert_eq!(app.world().resource::<Used>().0, vec![(table.find("handtohand").unwrap(), 0)]);
}

/// A shot trains the skill it left with: with a sword in hand by the time it lands, and with bare hands after the last thrown piece.
#[test]
fn a_shot_trains_the_skill_it_left_with() {
    let (mut app, player, foe, table) = setup();
    let skill = |k: &str| (table.find(k).unwrap(), 0);
    let shot = |t| HitLanded { note: Some(shot_note(t)), ..hit(player, foe, GuardResult::Unguarded) };
    app.world_mut().write_message(shot(WeaponType::MarksmanBow));
    app.world_mut().write_message(hit(player, foe, GuardResult::Unguarded));
    app.world_mut().run_schedule(FixedUpdate);
    assert_eq!(app.world().resource::<Used>().0, vec![skill("marksman"), skill("longblade")]);
    if let Character::Record { state, .. } = &mut *app.world_mut().get_mut::<Character>(player).unwrap() {
        state.held = None;
    }
    app.world_mut().write_message(shot(WeaponType::MarksmanThrown));
    app.world_mut().run_schedule(FixedUpdate);
    assert_eq!(app.world().resource::<Used>().0.last(), Some(&skill("marksman")));
}

#[test]
fn the_raise_toast_names_the_skill_and_level() {
    assert_eq!(raised_toast(None, "Long Blade", 31.0), "Long Blade 31");
}
