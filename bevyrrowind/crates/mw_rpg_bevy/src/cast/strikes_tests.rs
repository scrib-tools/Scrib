//! Weapons that cast when they strike, headless over made-up blades: a landed blow is written as the combat step writes it,
//! by the player, an NPC and a creature.

#![allow(clippy::float_cmp)]

use std::sync::Arc;
use std::time::Duration;

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use bevy_time::{Fixed, Time, TimePlugin, TimeUpdateStrategy};
use mw_player_bevy::combat::Wielded;
use mw_player_bevy::vitals::CombatSheet;
use mw_rpg::{MwEquipRules, MwSlot};
use mw_walkers_bevy::physics::Dead;
use sf_action::TagId;
use sf_character::{Hand, HeldItem};
use sf_character_bevy::{Character, CharacterPlacement};
use sf_combat::{GuardResult, Side, Tier};
use sf_combat_bevy::HitLanded;
use sf_effects_bevy::sf_effects::{Archetype, EffectDef, EffectRequest, EffectTable, ItemKey, RequestPhase, RollSeed, Tag};
use sf_effects_bevy::{EffectRequestMessage, EffectTableRes};
use sf_records::{RecordDb, RecordId};
use sf_rpg::{ActorKey, Attrs, PlayerId};
use sf_sky_bevy::GameClock;
use sf_stats_bevy::sf_stats::{CauseKind, StatOp, StatOwner};
use sf_stats_bevy::{StatCommand, StatTableRes};
use sf_tunables_bevy::Tunables;
use sf_ui_bevy::Toasts;
use sf_world::PlacementId;
use tes3::esp::{
    AttributeId2, Creature, CreatureFlags, Effect, EffectId2, EffectRange, EnchantType, Enchanting, EnchantingData, FixedString, Npc, SkillId2, Weapon,
    WeaponData, WeaponType,
};

use super::strikes::lands;
use super::tests::{HERO, player, stat};
use crate::body_loot::{LootRequest, apply_loots, seed_body};
use crate::breakable::charge_left;
use crate::dialogue::Rpg;
use crate::effects::test_records::{NPC, WEAPON_ITEM};
use crate::worn::Enchantments;

/// Fortify Strength 7 on self, Drain Strength 5 on touch, Drain Agility 4 on target; 20 charge of 50 a blow before the skill.
const BLADE: &str = "test_blade_strikes";
const GUARD: &str = "test_guard";
const FIEND: &str = "test_fiend";
const MAX: f32 = 50.0;

/// What a blow did to the victim's strength and agility and to the attacker's strength.
const ALL: (f32, f32, f32) = (-5.0, -4.0, 7.0);
const NOTHING: (f32, f32, f32) = (0.0, 0.0, 0.0);

pub(super) struct Rig {
    pub(super) app: App,
    /// The player's sheet and body.
    hero: Entity,
    pub(super) body: Entity,
    rat: Entity,
}

fn define(d: &mut RecordDb) {
    let src = d.add_source("strikes", &[]);
    let effect = |magic_effect, attribute, range, magnitude| Effect {
        magic_effect,
        skill: SkillId2::None,
        attribute,
        range,
        area: 0,
        duration: 600,
        min_magnitude: magnitude,
        max_magnitude: magnitude,
    };
    let effects = vec![
        effect(EffectId2::FortifyAttribute, AttributeId2::Strength, EffectRange::OnSelf, 7),
        effect(EffectId2::DrainAttribute, AttributeId2::Strength, EffectRange::OnTouch, 5),
        effect(EffectId2::DrainAttribute, AttributeId2::Agility, EffectRange::OnTarget, 4),
    ];
    let data = EnchantingData { enchant_type: EnchantType::CastOnStrike, cost: 20, max_charge: 50, ..EnchantingData::default() };
    d.define(src, RecordId::new("test_strike_e"), Enchanting { id: "test_strike_e".into(), effects, data, ..Enchanting::default() }).unwrap();
    let data = WeaponData { weapon_type: WeaponType::LongBladeOneHand, health: 100, chop_max: 9, ..WeaponData::default() };
    d.define(src, RecordId::new(BLADE), Weapon { id: BLADE.into(), enchanting: "test_strike_e".into(), data, ..Weapon::default() }).unwrap();
    let inventory = vec![(1, FixedString(BLADE.into()))];
    let guard = Npc { id: GUARD.into(), inventory: inventory.clone(), ..d.get::<Npc>(&RecordId::new(NPC)).expect("test npc").clone() };
    d.define(src, RecordId::new(GUARD), guard).unwrap();
    let fiend = Creature { id: FIEND.into(), creature_flags: CreatureFlags::WEAPON_AND_SHIELD, inventory, ..Creature::default() };
    for mut c in [fiend, Creature { id: "rat".into(), ..Creature::default() }] {
        (c.data.strength, c.data.agility, c.data.health, c.data.combat) = (20, 20, 50, 40);
        d.define(src, RecordId::new(&c.id), c).unwrap();
    }
}

/// The player with a rat in front, and a body that can strike.
fn rig() -> Rig {
    rig_of(|_| {})
}

/// As [`rig`], with `more` records.
pub(super) fn rig_of(more: impl FnOnce(&mut RecordDb)) -> Rig {
    let mut db = crate::effects::test_records::spell_db(&[]);
    let d = Arc::get_mut(&mut db).expect("not shared yet");
    define(d);
    more(d);
    let mut clock = GameClock::default();
    // Only skipped time passes: the refill is exact.
    clock.paused = true;
    let mut app = App::new();
    app.add_plugins(TimePlugin)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(Time::<Fixed>::from_hz(60.0))
        .insert_resource(clock)
        .init_resource::<Toasts>();
    crate::stats::add(&mut app, Some(db.clone()));
    super::items_tests::add_bag(&mut app, db);
    app.add_message::<LootRequest>().add_message::<crate::inventory::ContainerOpened>().add_systems(Update, apply_loots);
    app.update();
    let hero = player(&mut app);
    let body = super::items_tests::stand(&mut app);
    app.world_mut().entity_mut(body).insert(CombatSheet::of(HERO));
    let mut rig = Rig { app, hero, body, rat: Entity::PLACEHOLDER };
    rig.rat = rig.spawn("CREA", "rat", 1);
    rig.switch(true);
    rig
}

impl Rig {
    pub(super) fn run(&mut self) {
        for _ in 0..3 {
            self.app.update();
        }
    }

    fn switch(&mut self, on: bool) {
        let mut t = self.app.world_mut().resource_mut::<Tunables>();
        let id = t.id("magic.strikes.enabled").expect("registered");
        t.set_text(id, if on { "true" } else { "false" }).expect("a switch value");
        self.run();
    }

    pub(super) fn stat_op(&mut self, owner: StatOwner, key: &str, op: impl Fn(sf_stats_bevy::sf_stats::StatIdx) -> StatOp) {
        let stat = self.app.world().resource::<StatTableRes>().0.find(key).unwrap();
        self.app.world_mut().write_message(StatCommand::new(owner, CauseKind::Rules, vec![op(stat)]));
    }

    /// A fighter of a record, as the world places it.
    pub(super) fn spawn(&mut self, kind: &str, id: &str, key: u128) -> Entity {
        let sheet = CombatSheet::of(StatOwner::Actor(ActorKey(key)));
        let e = self.app.world_mut().spawn((CharacterPlacement(PlacementId(key)), Character::record(kind, RecordId::new(id)), sheet)).id();
        self.run();
        e
    }

    /// The player holds `item`, as the moveset has it, from a stack of `count`.
    pub(super) fn wield(&mut self, item: &str, count: u32) {
        let db = self.app.world().resource::<crate::inventory::ItemRecords>().0.clone();
        let loadout = &mut self.app.world_mut().resource_mut::<Rpg>().state.pc.loadout;
        let stack = loadout.add(RecordId::new(item), count, Attrs::new()).unwrap();
        MwEquipRules::from_records(&db).equip(loadout, stack).unwrap();
        self.app.world_mut().entity_mut(self.body).insert(Wielded { weapon: Some(RecordId::new(item)), class: 0 });
    }

    pub(super) fn hit(&mut self, attacker: Entity, defender: Entity, guard: GuardResult) {
        self.app.world_mut().write_message(HitLanded {
            raw: 0.0,
            absorbed: 0.0,
            note: None,
            token: None,
            attacker,
            defender,
            hit: 0,
            point: sf_coords::WorldPos::ORIGIN,
            kind: TagId::of("slash"),
            tier: Tier::Small,
            side: Side::Front,
            guard,
            feel: TagId::of("medium"),
            credit: Some(attacker),
            damage: sf_combat::Dealt::default(),
            buildup: sf_combat::Dealt::default(),
            push: 0.0,
        });
    }

    /// The player strikes the rat.
    fn strike(&mut self) {
        self.hit(self.body, self.rat, GuardResult::Unguarded);
        self.run();
    }

    /// What the strikes so far did to the rat's strength and agility and to `attacker`'s strength, whose own is `base`.
    fn done(&self, attacker: Entity, base: f32) -> (f32, f32, f32) {
        let now = |e, key| stat(&self.app, e, key).0;
        (now(self.rat, "strength") - 20.0, now(self.rat, "agility") - 20.0, now(attacker, "strength") - base)
    }

    fn strength(&self, e: Entity) -> f32 {
        stat(&self.app, e, "strength").0
    }

    fn cost(&self, e: Entity) -> f32 {
        mw_effects::cast_charge(20.0, stat(&self.app, e, "enchant").0)
    }

    /// `(count, charge left)` of the player's stacks of the blade.
    fn blades(&self) -> Vec<(u32, Option<f32>)> {
        let bag = self.app.world().resource::<Rpg>().state.pc.loadout.inventory().stacks();
        bag.iter().filter(|s| s.item == RecordId::new(BLADE)).map(|s| (s.count, charge_left(&s.attrs))).collect()
    }

    /// How often the player read that the charge is short since the last look.
    fn told(&mut self) -> usize {
        let mut toasts = self.app.world_mut().resource_mut::<Toasts>();
        let read: Vec<_> = toasts.queue().visible().iter().map(|t| (t.id, t.text == "item-no-charge")).collect();
        for (id, _) in &read {
            toasts.dismiss(*id);
        }
        read.iter().filter(|(_, it)| *it).count()
    }

    /// The charge of the blade in the corpse of `e`, searched now.
    fn searched(&mut self, e: Entity, key: u128) -> Option<f32> {
        self.app.world_mut().entity_mut(e).insert(Dead);
        self.app.world_mut().write_message(LootRequest { player: PlayerId::HOST, target: PlacementId(key) });
        self.run();
        let store = &self.app.world().resource::<Rpg>().state.inventories[&ActorKey(key)].loadout;
        charge_left(&store.inventory().stacks().iter().find(|s| s.item == RecordId::new(BLADE)).expect("in the corpse").attrs)
    }
}

/// Guarded or not; nothing flies; the strike is paid and trains Enchant as one.
#[test]
fn a_landed_blow_casts_on_the_victim_and_the_wielder_and_is_paid() {
    for guard in [GuardResult::Unguarded, GuardResult::Held] {
        let mut r = rig();
        let (base, cost) = (r.strength(r.hero), r.cost(r.hero));
        r.wield(BLADE, 1);
        let mut ops = r.app.world().resource::<Messages<StatCommand>>().get_cursor_current();
        let mut requests = r.app.world().resource::<Messages<EffectRequestMessage>>().get_cursor_current();
        let (mut uses, mut flown) = (Vec::new(), 0);
        r.hit(r.body, r.rat, guard);
        for _ in 0..4 {
            r.app.update();
            uses.extend(ops.read(r.app.world().resource()).flat_map(|c| c.ops.clone()).filter(|op| matches!(op, StatOp::UseSkill { .. })));
            flown += requests.read(r.app.world().resource()).count();
        }
        assert_eq!((r.done(r.hero, base), r.blades(), flown), (ALL, vec![(1, Some(MAX - cost))], 0), "{guard:?}");
        let skill = r.app.world().resource::<StatTableRes>().0.find("enchant").unwrap();
        assert_eq!(uses, [StatOp::UseSkill { skill, use_kind: 3, scale: 1.0 }], "{guard:?}");
    }
}

#[test]
fn bare_hands_a_plain_blade_and_the_switch_off_cast_nothing() {
    let mut r = rig();
    let base = r.strength(r.hero);
    r.app.world_mut().entity_mut(r.body).insert(Wielded::default());
    r.strike();
    r.wield(WEAPON_ITEM, 1);
    r.strike();
    r.wield(BLADE, 1);
    // A swap in the bag during the blow: the moveset still has the dagger, which is what struck.
    r.app.world_mut().entity_mut(r.body).insert(Wielded { weapon: Some(RecordId::new(WEAPON_ITEM)), class: 0 });
    r.strike();
    r.app.world_mut().entity_mut(r.body).insert(Wielded { weapon: Some(RecordId::new(BLADE)), class: 0 });
    r.switch(false);
    r.strike();
    r.switch(true);
    assert_eq!((r.done(r.hero, base), r.blades(), r.told()), (NOTHING, vec![(1, None)], 0), "and no blow waits for the switch");
    assert!(!rig_default(), "off until the owner has tried it");
}

fn rig_default() -> bool {
    super::strikes::StrikeSettings::default().enabled
}

/// The player is told once, not at every blow; charge comes back with only the strikes on, and the blade casts again.
#[test]
fn a_weapon_without_charge_is_only_a_weapon_until_it_refills() {
    let mut r = rig();
    let cost = r.cost(r.hero);
    r.wield(BLADE, 1);
    r.strike();
    r.strike();
    let left = MAX - cost - cost;
    assert!(left < cost && r.told() == 0);
    r.strike();
    r.strike();
    assert_eq!((r.blades(), r.told()), (vec![(1, Some(left))], 1));
    // 24 hours at 30 game seconds a second and 0.05 a second.
    r.app.world_mut().resource_mut::<GameClock>().skip(24 * 60 * 60_000);
    r.run();
    assert_eq!(r.blades(), [(1, None)]);
    r.strike();
    assert_eq!(r.blades(), [(1, Some(MAX - cost))]);
    r.strike();
    r.strike();
    assert_eq!(r.told(), 1, "told again once it had struck");
}

#[test]
fn one_blade_of_a_stack_is_spent_and_stays_in_hand() {
    let mut r = rig();
    let cost = r.cost(r.hero);
    r.wield(BLADE, 3);
    let hand = |r: &Rig| r.app.world().resource::<Rpg>().state.pc.loadout.slot(MwSlot::CarriedRight.id()).expect("in hand");
    let stack = hand(&r);
    r.strike();
    assert_eq!(hand(&r), stack);
    let bag = &r.app.world().resource::<Rpg>().state.pc.loadout;
    let held = bag.inventory().get(stack).expect("the same stack");
    assert_eq!((bag.is_equipped(stack), held.count, charge_left(&held.attrs)), (true, 1, Some(MAX - cost)));
    assert_eq!(bag.count(&RecordId::new(BLADE)), 3);
    r.strike();
    let mut blades = r.blades();
    blades.sort_by_key(|b| b.0);
    assert_eq!(blades, [(1, Some(MAX - cost - cost)), (2, None)]);
}

/// A cleave: each body struck pays, and the charge of the tick is not spent twice. The same for an NPC.
#[test]
fn strikes_of_one_tick_share_the_charge() {
    let mut r = rig();
    let other = r.spawn("CREA", "rat", 2);
    let guard = r.spawn("NPC_", GUARD, 3);
    r.wield(BLADE, 1);
    for attacker in [r.body, guard] {
        for defender in [r.rat, other, r.rat] {
            r.hit(attacker, defender, GuardResult::Unguarded);
        }
    }
    r.run();
    let (mine, its) = (r.cost(r.hero), r.cost(guard));
    assert!(mine * 3.0 > MAX && its * 3.0 > MAX, "a third blow is too many");
    assert_eq!(r.blades(), [(1, Some(MAX - mine - mine))]);
    assert_eq!(r.strength(other), 20.0 - 5.0 - 5.0, "each fighter's own");
    assert_eq!(r.searched(guard, 3), Some(MAX - its - its));
}

/// Their weapon runs out too, and the corpse holds it as it was left.
#[test]
fn an_npc_and_a_creature_strike_with_their_records_weapon() {
    for (kind, id) in [("NPC_", GUARD), ("CREA", FIEND)] {
        let mut r = rig();
        let who = r.spawn(kind, id, 2);
        let (base, cost) = (r.strength(who), mw_effects::cast_charge(20.0, stat_or_0(&r, who, "enchant")));
        let mut left = MAX;
        for _ in 0..4 {
            r.hit(who, r.rat, GuardResult::Unguarded);
            r.run();
            left = if left < cost { left } else { left - cost };
        }
        assert_eq!((r.done(who, base), r.told()), (ALL, 0), "{id}");
        assert_eq!((r.searched(who, 2), left < cost), (Some(left), true), "{id}");
        assert!(r.app.world().get::<super::strikes::StrikeCharge>(who).is_none(), "{id}: given to the corpse");
    }
}

fn stat_or_0(r: &Rig, e: Entity, key: &str) -> f32 {
    if r.app.world().resource::<StatTableRes>().0.find(key).is_some() { stat(&r.app, e, key).0 } else { 0.0 }
}

/// After dark an NPC is given what to hold: a torch alone is no blade. One with a store strikes with what that has in hand.
#[test]
fn an_npc_strikes_with_what_it_has_in_hand() {
    let mut r = rig();
    let guard = r.spawn("NPC_", GUARD, 2);
    let (base, cost) = (r.strength(guard), r.cost(guard));
    let hold = |r: &mut Rig, item: &str| {
        let model = sf_vfs::VfsPath::new("a.nif").unwrap();
        let held = HeldItem { item: RecordId::new(item), model, hand: Hand::Main, drawn: None, sheathed: None, light: None };
        let mut character = r.app.world_mut().get_mut::<Character>(guard).unwrap();
        let Character::Record { state, .. } = &mut *character else { panic!("a record") };
        state.held = Some(vec![held]);
        r.hit(guard, r.rat, GuardResult::Unguarded);
        r.run();
    };
    hold(&mut r, crate::effects::test_records::MISC_ITEM);
    assert_eq!(r.done(guard, base), NOTHING);
    hold(&mut r, BLADE);
    assert_eq!(r.done(guard, base), ALL);

    let db = r.app.world().resource::<crate::inventory::ItemRecords>().0.clone();
    let store = seed_body(&db, "NPC_", &RecordId::new(GUARD));
    r.app.world_mut().resource_mut::<Rpg>().state.inventories.insert(ActorKey(2), store);
    r.hit(guard, r.rat, GuardResult::Unguarded);
    r.run();
    assert_eq!(r.searched(guard, 2), Some(MAX - cost), "the store's own blade paid, and keeps its charge");
}

/// The blow kills: what the weapon casts still reaches the dead (trapping a soul needs it), and is no new attack.
#[test]
fn a_killing_blow_casts_on_the_dead_and_is_no_attack_on_them() {
    #[derive(Resource, Default)]
    struct Hurt(usize);
    let mut r = rig();
    r.app.init_resource::<Hurt>().add_systems(Update, |mut m: MessageReader<sf_ai_bevy::AiDamaged>, mut h: ResMut<Hurt>| h.0 += m.read().count());
    // Both drains ask the game for something instead, as trapping a soul will.
    let table = r.app.world().resource::<EffectTableRes>().0.clone();
    let blade = r.app.world().resource::<Enchantments>().0[&RecordId::new("test_strike_e")].clone();
    let asked = blade.source.effects[2].effect.clone();
    let defs = table.defs().map(|(_, d)| if d.key == asked { EffectDef { archetype: Archetype::Request { kind: Tag::new("trap") }, ..d.clone() } } else { d.clone() });
    r.app.insert_resource(EffectTableRes(Arc::new(EffectTable::new(defs.collect()).unwrap())));
    r.wield(BLADE, 1);
    r.strike();
    assert_eq!(r.app.world().resource::<Hurt>().0, 1, "alive: an attack");

    let mut requests = r.app.world().resource::<Messages<EffectRequestMessage>>().get_cursor_current();
    r.wield(BLADE, 1);
    let fresh = r.spawn("CREA", "rat", 2);
    // The death is on the sheet when the strike lands, as `vitals::return_differences` leaves it.
    r.stat_op(StatOwner::Actor(ActorKey(2)), "health", |pool| StatOp::PoolSetCurrent { pool, value: 0.0 });
    r.hit(r.body, fresh, GuardResult::Unguarded);
    let mut trapped = Vec::new();
    for _ in 0..4 {
        r.app.update();
        trapped.extend(requests.read(r.app.world().resource()).filter_map(|m| match &m.0 {
            EffectRequest::Effect { kind, phase, target, caster, .. } => Some((kind.clone(), *phase, *target, *caster)),
            _ => None,
        }));
    }
    let trap = (Tag::new("trap"), RequestPhase::Start, StatOwner::Actor(ActorKey(2)), Some(HERO));
    assert_eq!(trapped, [trap.clone(), trap]);
    assert_eq!(r.app.world().resource::<Hurt>().0, 1, "nobody was attacked");
}

/// The door for arrows, bolts and thrown weapons: what struck flew off, so its self entries land where it did.
#[test]
fn ammunition_lands_everything_on_the_victim() {
    let r = rig();
    let blade = &r.app.world().resource::<Enchantments>().0[&RecordId::new("test_strike_e")];
    let on = |ammunition| -> Vec<StatOwner> {
        lands(blade, ItemKey(0), HERO, StatOwner::Actor(ActorKey(1)), RollSeed(1), ammunition).iter().map(|c| c.target).collect()
    };
    assert_eq!((on(false), on(true)), (vec![HERO, StatOwner::Actor(ActorKey(1))], vec![StatOwner::Actor(ActorKey(1))]));
}
