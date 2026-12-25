#![allow(clippy::float_cmp)] // exact by design: record and sheet values pass through
//! What Morrowind's own combat rules read of a fighter (`defense`, "Person"): the numbers of made-up records and sheets arrive in the
//! rules' table, for a person, a creature and the player.

use mw_combat::classic::{Held, Kind, PersonStats};
use mw_combat::modern::CombatStats;
use sf_character_bevy::Character;
use sf_combat_bevy::Combatant;
use sf_stats_bevy::sf_stats::{ActorKey, ApplyCtx, Cause, CauseKind, Inputs, Role, Settle, Sheet, StatDef, StatKind, StatOp, StatOwner, StatTable, TestModel, apply};
use sf_stats_bevy::{StatRules, StatTableRes, Stats};
use tes3::esp::{Armor, ArmorData, ArmorType, Creature, CreatureData, CreatureFlags, Weapon, WeaponData, WeaponType};

use super::*;
use crate::defense::{DefenseRecords, HeldCondition};
use crate::tests_hit_fx::carries;
use crate::vitals::CombatSheet;

const KEYS: [&str; 11] = ["strength", "endurance", "agility", "luck", "longblade", "handtohand", "block", "sanctuary", "unarmored", "encumbrance", "capacity"];

struct Rig {
    app: App,
    table: StatTable,
    next: u64,
}

impl Rig {
    fn new() -> Self {
        let def = |key: &str| StatDef { key: key.into(), kind: StatKind::Value { min: 0.0, cap: None }, group: "test".into(), public: false, label: String::new() };
        let table = StatTable::new(KEYS.map(def).to_vec(), &[(Role::Encumbrance, "encumbrance".into()), (Role::CarryCapacity, "capacity".into())]).unwrap();
        let mut db = RecordDb::new();
        db.register::<Weapon>("WEAP").unwrap();
        db.register::<Armor>("ARMO").unwrap();
        db.register::<Creature>("CREA").unwrap();
        let src = db.add_source("test", &[]);
        for (id, weapon_type) in [("zorp_long", WeaponType::LongBladeOneHand), ("zorp_great", WeaponType::LongBladeTwoClose), ("zorp_bow", WeaponType::MarksmanBow)] {
            db.define(src, RecordId::new(id), Weapon { id: id.into(), data: WeaponData { weapon_type, chop_max: 9, ..Default::default() }, ..Default::default() }).unwrap();
        }
        // Weightless: its rating counts as it is, whatever the skill.
        let data = ArmorData { armor_type: ArmorType::Shield, armor_rating: 50, health: 100, ..Default::default() };
        db.define(src, RecordId::new("zorp_shield"), Armor { id: "zorp_shield".into(), data, ..Default::default() }).unwrap();
        for (id, creature_flags) in [("zorp_beast", CreatureFlags::WALKS), ("zorp_biped", CreatureFlags::BIPED)] {
            let data = CreatureData { attack1: (2, 3), ..Default::default() };
            db.define(src, RecordId::new(id), Creature { id: id.into(), data, creature_flags, ..Default::default() }).unwrap();
        }
        let equip = mw_actors::equip::EquipRules::from_db(&db);
        let mut app = App::new();
        app.init_resource::<Time>()
            .add_plugins(sf_stats_bevy::SfStatsPlugin)
            .insert_resource(StatTableRes(Arc::new(table.clone())))
            .insert_resource(StatRules(Arc::new(TestModel::default().rules())))
            .init_resource::<combat::ModernRules>()
            .init_resource::<combat::CombatTuning>();
        defense::systems(&mut app, DefenseRecords::new(Arc::new(db), equip, 1.0));
        Self { app, table, next: 1 }
    }

    /// A fighter with `values` for [`KEYS`]; its entity and id.
    fn fighter(&mut self, character: Character, items: &[&str], values: [f32; 11]) -> (Entity, CharacterId) {
        let (id, owner) = (CharacterId(self.next), StatOwner::Actor(ActorKey(u128::from(self.next))));
        self.next += 1;
        let (inputs, mut s, rules) = (Inputs::default(), Sheet::new(&self.table), TestModel::default().rules());
        let ops: Vec<StatOp> = KEYS.iter().zip(values).map(|(k, value)| StatOp::SetBase { stat: self.table.find(k).unwrap(), value }).collect();
        let ctx = ApplyCtx { owner, cause: Cause { kind: CauseKind::Rules, source: None, tick: 0 }, inputs: &inputs };
        assert_eq!(apply(&self.table, &rules, &mut s, &ops, &ctx, &mut Vec::new()), 0);
        s.settle(&self.table, &rules, &inputs, Settle::NewCharacter);
        let moves = sf_combat::load(&mw_combat::SWORD_1H, &tests_combat::slot_len).unwrap();
        let fighter = mw_combat::fighter(id, &moves, 1.0, 1.0, (0.3, 1.8), false);
        let who = self.app.world_mut().spawn((character, Combatant::new(fighter), CombatSheet::of(owner), Stats::new(owner, s, inputs))).id();
        carries(&mut self.app, who, items);
        (who, id)
    }

    fn step(&mut self) {
        self.app.world_mut().run_schedule(FixedUpdate);
    }

    fn stats(&self, id: CharacterId) -> CombatStats {
        self.app.world().resource::<combat::ModernRules>().0.stats[&id].clone()
    }

    fn person(&self, id: CharacterId) -> PersonStats {
        self.stats(id).person.expect("it has a sheet")
    }
}

fn npc() -> Character {
    Character::record(mw_actors::NPC_KIND, RecordId::new("zorp"))
}

fn beast(id: &str) -> Character {
    Character::record(mw_actors::CREATURE_KIND, RecordId::new(id))
}

/// Strength 60, Endurance 30, Agility 45, Luck 35, Long Blade 70, Hand to Hand 25, Block 20, Sanctuary 5, 50 of 200 carried.
const VALUES: [f32; 11] = [60.0, 30.0, 45.0, 35.0, 70.0, 25.0, 20.0, 5.0, 0.0, 50.0, 200.0];

#[test]
fn a_persons_sheet_weapon_and_shield_arrive() {
    let mut rig = Rig::new();
    let (_, armed) = rig.fighter(npc(), &["zorp_long", "zorp_shield"], VALUES);
    let (_, both_hands) = rig.fighter(npc(), &["zorp_great", "zorp_shield"], VALUES);
    let (_, archer) = rig.fighter(npc(), &["zorp_bow", "zorp_shield"], VALUES);
    let (_, bare) = rig.fighter(npc(), &[], VALUES);
    rig.step();
    let want = PersonStats {
        kind: Kind::Person,
        player: false,
        held: Held::Weapon,
        shield: true,
        skill: 70.0,
        hand_to_hand: 25.0,
        block: 20.0,
        strength: 60.0,
        endurance: 30.0,
        agility: 45.0,
        luck: 35.0,
        sanctuary: 5.0,
        encumbrance: 0.25,
    };
    assert_eq!(rig.person(armed), want);
    assert_eq!(rig.person(both_hands), PersonStats { shield: false, ..want });
    assert_eq!(rig.person(archer), PersonStats { held: Held::Launcher, shield: false, skill: 0.0, ..want });
    // Nothing in hand: it hits by Hand to Hand, with no weapon's numbers.
    assert_eq!(rig.person(bare), PersonStats { held: Held::Nothing, shield: false, skill: 25.0, ..want });
    assert!(rig.stats(bare).attack.is_none() && rig.stats(armed).attack.is_some());
    // A tenth of the body is the shield's (rating 50), nothing else is worn: 5. Without it 0.
    let rating = |id| rig.stats(id).defend.unwrap().armor_rating;
    assert!((rating(armed) - 5.0).abs() < 1e-4 && rating(bare).abs() < 1e-4, "{} {}", rating(armed), rating(bare));
}

/// Its Combat value aims whatever it does; one on two legs is told from one on four.
#[test]
fn a_creatures_numbers_arrive() {
    let mut rig = Rig::new();
    let (_, four) = rig.fighter(beast("zorp_beast"), &[], VALUES);
    let (_, two) = rig.fighter(beast("zorp_biped"), &["zorp_long"], VALUES);
    rig.step();
    let p = rig.person(four);
    assert_eq!((p.kind, p.held, p.skill, p.hand_to_hand, p.block), (Kind::Beast, Held::Nothing, 20.0, 25.0, 20.0));
    let p = rig.person(two);
    assert_eq!((p.kind, p.held, p.skill), (Kind::Biped, Held::Weapon, 20.0));
    assert!(rig.stats(two).attack.is_some_and(|a| a.weapon.range(mw_combat::modern::SwingType::Chop).1 == 9.0));
    assert!(rig.stats(four).attack.is_none() && rig.stats(four).natural.is_some());
}

/// The player is known as one, and its worn blade is worth its condition: what changes counts at the next tick.
#[test]
fn the_players_numbers_arrive_and_follow_its_sheet_and_its_blade() {
    let mut rig = Rig::new();
    let (who, id) = rig.fighter(npc(), &["zorp_long"], VALUES);
    rig.app.world_mut().entity_mut(who).insert(PlayerBody);
    rig.step();
    assert!(rig.person(id).player);
    let condition = |rig: &Rig| rig.stats(id).attack.unwrap().weapon.condition;
    assert_eq!(condition(&rig), 1.0);
    rig.app.world_mut().entity_mut(who).insert(HeldCondition { weapon: RecordId::new("zorp_long"), share: 0.4 });
    rig.step();
    assert_eq!(condition(&rig), 0.4);
    // Another weapon's condition is not this one's.
    rig.app.world_mut().entity_mut(who).insert(HeldCondition { weapon: RecordId::new("zorp_great"), share: 0.4 });
    rig.step();
    assert_eq!(condition(&rig), 1.0);
}
