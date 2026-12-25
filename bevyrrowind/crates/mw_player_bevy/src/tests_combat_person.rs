#![allow(clippy::float_cmp)] // exact by design: record and sheet values pass through
//! What Morrowind's own combat rules read of a fighter (`defense`, "Person"): the numbers of made-up records and sheets arrive in the
//! rules' table, for a person, a creature and the player. Then real blows through the whole step ([`Duel`]): what they take is what
//! the formulas say (`docs/specs/combat-classic.md`), worked out by hand here.

use mw_combat::classic::{Held, Kind, PersonStats};
use mw_combat::modern::CombatStats;
use sf_character_bevy::Character;
use sf_combat_bevy::{Combatant, HitLanded};
use sf_stats_bevy::sf_stats::{ActorKey, ApplyCtx, Cause, CauseKind, Inputs, Rebase, Role, Settle, Sheet, StatDef, StatKind, StatOp, StatOwner, StatTable, TestModel, apply};
use sf_stats_bevy::{StatRules, StatTableRes, Stats};
use tes3::esp::{Armor, ArmorData, ArmorType, Creature, CreatureData, CreatureFlags, Weapon, WeaponData, WeaponType};

use super::*;
use crate::defense::{DefenseRecords, HeldCondition};
use crate::tests::{Statics, action, mock};
use crate::tests_hit_fx::carries;
use crate::tests_npc::{Log, armed_as, creature, creature_asset, frames, next_hit, strike, tap_f, wait_rig, walker_at};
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

/// Health, magicka, fatigue: nobody dies of a blow, and what a swing costs is nothing to the fatigue term.
const POOLS: [f32; 3] = [1000.0, 50.0, 100_000.0];

/// Values for [`KEYS`]: this Strength, Agility, Luck, skill (Long Blade, Hand to Hand and Block alike); Endurance 40, nothing carried.
pub(crate) fn sheet_of(strength: f32, agility: f32, luck: f32, skill: f32) -> [f32; 11] {
    [strength, 40.0, agility, luck, skill, skill, skill, 0.0, 0.0, 0.0, 200.0]
}

/// The foe [`Duel::new`] puts before the player.
enum Foe<'a> {
    Person(&'a [&'a str]),
    /// Its record's own attack takes 8.
    Beast,
}

/// The player with its sword out, a foe 1.2 m ahead of it, each with a sheet and what it holds. `zorp_ten` deals 10 however far it is drawn
/// and weighs nothing; `zorp_heavy` as much and weighs 40.
struct Duel {
    app: App,
    player: Entity,
    foe: Entity,
}

impl Duel {
    fn new(own: Option<&str>, values: [f32; 11], foe: &Foe, foes: [f32; 11], pools: [f32; 3]) -> Self {
        let mut db = RecordDb::new();
        db.register::<Weapon>("WEAP").unwrap();
        db.register::<Armor>("ARMO").unwrap();
        db.register::<Creature>("CREA").unwrap();
        let src = db.add_source("test", &[]);
        for (id, weight) in [("zorp_ten", 0.0), ("zorp_heavy", 40.0)] {
            let weapon_type = WeaponType::LongBladeOneHand;
            let data = WeaponData { weapon_type, weight, chop_min: 10, chop_max: 10, slash_min: 10, slash_max: 10, thrust_min: 10, thrust_max: 10, ..Default::default() };
            db.define(src, RecordId::new(id), Weapon { id: id.into(), data, ..Default::default() }).unwrap();
        }
        let data = ArmorData { armor_type: ArmorType::Shield, health: 100, ..Default::default() };
        db.define(src, RecordId::new("zorp_shield"), Armor { id: "zorp_shield".into(), data, ..Default::default() }).unwrap();
        let data = CreatureData { attack1: (8, 8), ..Default::default() };
        db.define(src, RecordId::new("zorp"), Creature { id: "zorp".into(), data, ..Default::default() }).unwrap();
        let equip = mw_actors::equip::EquipRules::from_db(&db);

        let (mut app, player) = armed_as(&mw_base::GAME.text("levels/flat-slopes.ron"), pools, |app| {
            stat_table(app);
            mw_walkers_bevy::sight::add::<Statics>(app);
        });
        defense::systems(&mut app, DefenseRecords::new(Arc::new(db), equip, 1.0));
        tests_sparring::light1_only(&mut app, 1.0);
        let host = players_sheet(&mut app);
        set_values(&mut app, host, values);
        if let Some(own) = own {
            let avatar = app.world_mut().spawn((npc(), ChildOf(player))).id();
            tests_weapon_class::give(&mut app, avatar, own);
        }
        let ahead = Vec3::new(0.0, 0.0, 1.2);
        let who = match foe {
            Foe::Person(items) => {
                let who = walker_at(&mut app, player, ahead, POOLS);
                carries(&mut app, who, items);
                who
            }
            Foe::Beast => {
                let who = creature(&mut app, player, ahead.z, "zorp", creature_asset(&["Attack1", "Hit1"]));
                let rested = vitals::testing::sheet(&app, StatOwner::Actor(ActorKey(u128::from(who.to_bits()))), POOLS);
                app.world_mut().entity_mut(who).insert(rested);
                wait_rig(&mut app, "zorp");
                who
            }
        };
        set_values(&mut app, who, foes);
        app.world_mut().entity_mut(who).insert((sf_ai_bevy::AiActor(ActorKey(7)), mw_walkers_bevy::sight::observer(1.8)));
        tap_f(&mut app);
        frames(&mut app, 5);
        assert_eq!(app.world().resource::<combat::ModernRules>().0.set, mw_combat::modern::RuleSet::Morrowind, "what the game fights by");
        Self { app, player, foe: who }
    }

    /// Health and stamina now.
    fn pools(&self, who: Entity) -> (f32, f32) {
        let v = &self.app.world().get::<Combatant>(who).expect("a fighter").fighter.vitals;
        (v.health.cur, v.stamina.cur)
    }

    /// One light swing of the player's that lands on the foe, and the health and stamina it took off it.
    fn blow(&mut self) -> (HitLanded, f32, f32) {
        let hits = |app: &App, foe| app.world().resource::<Log>().hits.iter().filter(|(_, h)| h.defender == foe).count();
        let (before, seen) = (self.pools(self.foe), hits(&self.app, self.foe));
        let attack = action(&mut self.app, PlayerAction::Button(ActionClass::Light));
        mock(&mut self.app, attack, true);
        frames(&mut self.app, 2);
        self.app.world_mut().entity_mut(attack).insert(ActionMock::new(TriggerState::None, false, MockSpan::Manual));
        for _ in 0..90 {
            frames(&mut self.app, 1);
            if hits(&self.app, self.foe) > seen {
                let after = self.pools(self.foe);
                let hit = self.app.world().resource::<Log>().hits.iter().rfind(|(_, h)| h.defender == self.foe).unwrap().1;
                return (hit, before.0 - after.0, before.1 - after.1);
            }
        }
        panic!("the swing lands");
    }

    /// The first blow of the foe's on the player, once the player struck it.
    fn answer(&mut self) -> HitLanded {
        self.blow();
        next_hit(&mut self.app, self.foe, self.player, 0)
    }
}

/// The harness's three pools and [`KEYS`], for sheets made after it.
pub(crate) fn stat_table(app: &mut App) {
    let mut defs = ["health", "magicka", "fatigue"]
        .map(|key| StatDef { key: key.into(), kind: StatKind::Pool { depleted_below: 0.0, rebase: Rebase::KeepRatio }, group: "test".into(), public: false, label: String::new() })
        .to_vec();
    defs.extend(KEYS.map(|key| StatDef { key: key.into(), kind: StatKind::Value { min: 0.0, cap: None }, group: "test".into(), public: false, label: String::new() }));
    let roles = [(Role::Health, "health"), (Role::Mana, "magicka"), (Role::Stamina, "fatigue"), (Role::Encumbrance, "encumbrance"), (Role::CarryCapacity, "capacity")];
    app.insert_resource(StatTableRes(Arc::new(StatTable::new(defs, &roles.map(|(role, key)| (role, key.into()))).unwrap())));
}

/// The player's sheet, after [`armed_as`].
pub(crate) fn players_sheet(app: &mut App) -> Entity {
    app.world_mut().query_filtered::<Entity, With<mw_game_core::player::PlayerCharacter>>().single(app.world()).unwrap()
}

/// `who`'s sheet with `values` for [`KEYS`] ([`sheet_of`]).
pub(crate) fn set_values(app: &mut App, who: Entity, values: [f32; 11]) {
    let (table, rules) = (app.world().resource::<StatTableRes>().0.clone(), app.world().resource::<StatRules>().0.clone());
    let ops: Vec<StatOp> = KEYS.iter().zip(values).map(|(k, value)| StatOp::SetBase { stat: table.find(k).unwrap(), value }).collect();
    let mut stats = app.world_mut().get_mut::<Stats>(who).expect("a sheet");
    assert_eq!(stats.apply(&table, &rules, &ops, Cause { kind: CauseKind::Rules, source: None, tick: 0 }, &mut Vec::new()), 0);
}

fn near(got: f32, want: f32) {
    assert!((got - want).abs() < 1e-3, "{got} of {want}");
}

/// The player: Strength 60, Agility 40, Luck 40, skill 50. The person: Strength 40, Agility 40, Luck 20, skill 30.
/// - Player to person: 10 x (0.5 + 60 x 0.01) = 11. Chance: (50 + 40 / 5 + 40 / 10) x 1.25 = 77.5, less (40 / 5 + 20 / 10) x 1.25 = 12.5: 65 %.
///   11 x 0.65 = 7.15.
/// - Person to player: 10 x (0.5 + 40 x 0.01) = 9. (30 + 8 + 2) x 1.25 = 50, less (8 + 4) x 1.25 = 15: 35 %.
///   9 x 0.35 = 3.15. Both wear nothing.
#[test]
fn a_blow_between_the_player_and_a_person_takes_what_the_formulas_say() {
    let mut d = Duel::new(Some("zorp_ten"), sheet_of(60.0, 40.0, 40.0, 50.0), &Foe::Person(&["zorp_ten"]), sheet_of(40.0, 40.0, 20.0, 30.0), POOLS);
    let (hit, health, _) = d.blow();
    near(hit.damage.total(), 7.15);
    near(health, 7.15);
    let hit = next_hit(&mut d.app, d.foe, d.player, 0);
    near(hit.damage.total(), 3.15);
}

/// A beast's 8 (Strength does not count) with Combat 60, Agility 40, Luck 40: (60 + 8 + 4) x 1.25 = 90, less the player's 15: 75 %, 6.
#[test]
fn a_creatures_blow_takes_what_the_formulas_say() {
    let mut d = Duel::new(Some("zorp_ten"), sheet_of(60.0, 40.0, 40.0, 50.0), &Foe::Beast, sheet_of(90.0, 40.0, 40.0, 60.0), POOLS);
    near(d.answer().damage.total(), 6.0);
}

/// Bare hands, skill 40, Agility 40, Luck 20: 40 x (0.1 + 0.4 s) with s between 0.1 and 1 is 5.6 to 20 fatigue. (40 + 8 + 2) x 1.25 = 62.5, less
/// 12.5: 50 %. 2.8 to 10 fatigue, half of it in stamina; no health.
#[test]
fn bare_hands_take_fatigue_not_health() {
    let mut d = Duel::new(None, sheet_of(60.0, 40.0, 20.0, 40.0), &Foe::Person(&[]), sheet_of(40.0, 40.0, 20.0, 30.0), POOLS);
    let (hit, health, stamina) = d.blow();
    assert_eq!((hit.damage.total(), health), (0.0, 0.0));
    assert!((1.39..=5.01).contains(&stamina), "{stamina}");
}

/// A master of the shield blocks (at most every other blow) a novice's: over 30 swings at least one does no damage and shows as a held
/// guard, at least one goes through.
#[test]
fn a_shield_blocks_some_blows_and_the_guard_shows() {
    let mut d = Duel::new(Some("zorp_ten"), sheet_of(60.0, 40.0, 40.0, 50.0), &Foe::Person(&["zorp_ten", "zorp_shield"]), sheet_of(40.0, 40.0, 40.0, 100.0), POOLS);
    let hits = strike(&mut d.app, d.foe, 30, 60);
    let (held, open): (Vec<HitLanded>, Vec<HitLanded>) = hits.iter().map(|(_, h)| *h).partition(|h| h.guard == sf_combat::GuardResult::Held);
    assert!(!held.is_empty() && !open.is_empty(), "{} held of {}", held.len(), hits.len());
    assert!(held.iter().all(|h| h.damage.total() == 0.0) && open.iter().all(|h| h.damage.total() >= 1.0));
}

/// The same foe and the same blade: skill 90 takes more than skill 22.
#[test]
fn a_skilled_striker_takes_more_than_an_unskilled_one() {
    let by = |skill: f32| Duel::new(Some("zorp_ten"), sheet_of(60.0, 40.0, 40.0, skill), &Foe::Person(&["zorp_ten"]), sheet_of(40.0, 40.0, 20.0, 30.0), POOLS).blow().1;
    // (22 + 12) x 1.25 - 12.5 = 30: 30 % of 11. (90 + 12) x 1.25 - 12.5 = 115: all 11.
    let (novice, master) = (by(22.0), by(90.0));
    near(novice, 3.3);
    near(master, 11.0);
}

/// A swing of a blade of 40 takes 2 + 40 x s x 0.25 fatigue, 3 to 12 for s of 0.1 to 1: with 4 fatigue in all it is soon gone, and every press
/// still swings.
#[test]
fn a_swing_costs_fatigue_and_never_stops_the_next() {
    let mut d = Duel::new(Some("zorp_heavy"), sheet_of(60.0, 40.0, 40.0, 50.0), &Foe::Person(&["zorp_ten"]), sheet_of(40.0, 40.0, 20.0, 30.0), [1000.0, 50.0, 4.0]);
    // Gone: only its own swings cost the player.
    d.app.world_mut().entity_mut(d.foe).despawn();
    let full = d.pools(d.player).1;
    let mut least = full;
    let starts = |app: &App, who| app.world().resource::<Log>().starts.iter().filter(|(_, e, _)| *e == who).count();
    let attack = action(&mut d.app, PlayerAction::Button(ActionClass::Light));
    for n in 0..6 {
        let before = starts(&d.app, d.player);
        mock(&mut d.app, attack, true);
        frames(&mut d.app, 2);
        d.app.world_mut().entity_mut(attack).insert(ActionMock::new(TriggerState::None, false, MockSpan::Manual));
        for _ in 0..70 {
            frames(&mut d.app, 1);
            least = least.min(d.pools(d.player).1);
        }
        assert!(starts(&d.app, d.player) > before, "swing {n}");
    }
    near(full, 2.0);
    assert!(least <= 0.5, "{least}");
}

/// The modern set has the same chance both ways, and no other term of the skill: the blade's most, 10, x 1.1 for Strength 60 x 65 %; back
/// 10 x 0.9 x 35 % (the chances as above; a light swing's motion value is 1).
#[test]
fn the_modern_set_has_the_same_chance_both_ways() {
    let mut d = Duel::new(Some("zorp_ten"), sheet_of(60.0, 40.0, 40.0, 50.0), &Foe::Person(&["zorp_ten"]), sheet_of(40.0, 40.0, 20.0, 30.0), POOLS);
    d.app.world_mut().resource_mut::<combat::ModernRules>().0.set = mw_combat::modern::RuleSet::Modern;
    let there = d.blow().0.damage.total();
    let back = next_hit(&mut d.app, d.foe, d.player, 0).damage.total();
    near(there, 7.15);
    near(back, 3.15);
}

/// No skill, no Agility, no Luck against Agility 40: the chance is 0, and the blow that touches still takes 1.
#[test]
fn a_blow_that_touches_takes_at_least_one() {
    let mut d = Duel::new(Some("zorp_ten"), sheet_of(60.0, 0.0, 0.0, 0.0), &Foe::Person(&["zorp_ten"]), sheet_of(40.0, 40.0, 20.0, 30.0), POOLS);
    near(d.blow().1, 1.0);
}
