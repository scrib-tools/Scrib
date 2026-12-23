//! Soul Trap headless, over a made-up spirit, blade and gems: the blow, the effect and the death run their real systems.

use bevy_ecs::prelude::*;
use mw_rpg::{SoulGems, soul_of};
use sf_effects_bevy::Effects;
use sf_records::{RecordDb, RecordId};
use sf_rpg::{ActorKey, Attrs, Loadout};
use sf_stats_bevy::sf_stats::{StatOp, StatOwner};
use sf_tunables_bevy::Tunables;
use sf_ui_bevy::Toasts;
use sf_ui_inventory::ItemCatalog;
use tes3::esp::{
    AttributeId2, Creature, Effect, EffectId, EffectId2, EffectRange, EnchantType, Enchanting, EnchantingData, MagicEffect, MiscItem, MiscItemData, Npc, SkillId2,
    Weapon, WeaponData, WeaponType,
};

use super::strikes_tests::{Rig, rig_of};
use super::tests::stat;
use crate::dialogue::Rpg;
use crate::inventory::ItemRecords;

/// Soul Trap for 1 s on touch.
const BLADE: &str = "test_blade_traps";
/// A creature with a soul of 40.
const SPIRIT: &str = "test_spirit";
/// Gems for souls up to 30, 60 and 150.
const GEMS: [&str; 3] = ["test_gem_small", "test_gem_middle", "test_gem_large"];

fn define(d: &mut RecordDb) {
    mw_rpg::register_soul_kinds(d).unwrap();
    let src = d.add_source("souls", &[]);
    d.define(src, RecordId::new("test"), SoulGems { prefix: "test_gem".into(), ..SoulGems::default() }).unwrap();
    d.define(src, RecordId::new("test_soultrap"), MagicEffect { effect_id: EffectId::SoulTrap, ..MagicEffect::default() }).unwrap();
    let trap = Effect {
        magic_effect: EffectId2::SoulTrap,
        skill: SkillId2::None,
        attribute: AttributeId2::None,
        range: EffectRange::OnTouch,
        area: 0,
        duration: 1,
        min_magnitude: 0,
        max_magnitude: 0,
    };
    let data = EnchantingData { enchant_type: EnchantType::CastOnStrike, cost: 5, max_charge: 100, ..EnchantingData::default() };
    d.define(src, RecordId::new("test_trap_e"), Enchanting { id: "test_trap_e".into(), effects: vec![trap], data, ..Enchanting::default() }).unwrap();
    let data = WeaponData { weapon_type: WeaponType::LongBladeOneHand, health: 100, chop_max: 9, ..WeaponData::default() };
    d.define(src, RecordId::new(BLADE), Weapon { id: BLADE.into(), enchanting: "test_trap_e".into(), data, ..Weapon::default() }).unwrap();
    let mut spirit = Creature { id: SPIRIT.into(), name: "Pale Spirit".into(), ..Creature::default() };
    (spirit.data.health, spirit.data.soul) = (50, 40);
    d.define(src, RecordId::new(SPIRIT), spirit).unwrap();
    for (gem, value) in GEMS.into_iter().zip([10, 20, 50]) {
        let data = MiscItemData { value, ..MiscItemData::default() };
        d.define(src, RecordId::new(gem), MiscItem { id: gem.into(), name: "Gem".into(), data, ..MiscItem::default() }).unwrap();
    }
}

/// The player with the blade in hand, `gems` in the bag, and a spirit of placement `2` in front.
fn trapping(on: bool, gems: &[(&str, u32)]) -> (Rig, Entity) {
    let mut r = rig_of(define);
    switch(&mut r, on);
    r.wield(BLADE, 1);
    for (gem, count) in gems {
        r.app.world_mut().resource_mut::<Rpg>().state.pc.loadout.add(RecordId::new(gem), *count, Attrs::new()).unwrap();
    }
    let spirit = r.spawn("CREA", SPIRIT, 2);
    (r, spirit)
}

fn switch(r: &mut Rig, on: bool) {
    let mut t = r.app.world_mut().resource_mut::<Tunables>();
    let id = t.id("magic.souls.enabled").expect("registered");
    t.set_text(id, if on { "true" } else { "false" }).expect("a switch value");
    r.run();
}

fn strike(r: &mut Rig, who: Entity) {
    r.hit(r.body, who, sf_combat::GuardResult::Unguarded);
}

fn health(r: &mut Rig, value: f32) {
    r.stat_op(StatOwner::Actor(ActorKey(2)), "health", |pool| StatOp::PoolSetCurrent { pool, value });
}

fn bag(r: &Rig) -> &Loadout {
    &r.app.world().resource::<Rpg>().state.pc.loadout
}

/// `(gem, count)` of the filled stacks.
fn filled(r: &Rig) -> Vec<(String, u32)> {
    let stacks = bag(r).inventory().stacks().iter();
    stacks.filter(|s| soul_of(&s.attrs) == Some(&RecordId::new(SPIRIT))).map(|s| (s.item.to_string(), s.count)).collect()
}

fn told(r: &Rig) -> usize {
    r.app.world().resource::<Toasts>().queue().visible().iter().filter(|t| t.text.contains("trapped a soul")).count()
}

/// Trapped first or by the blow that kills: one piece of the smallest gem that is large enough, and it says whose soul it is.
#[test]
fn a_trapped_death_fills_one_piece_of_the_smallest_gem_that_is_large_enough() {
    for killing_blow in [false, true] {
        let (mut r, spirit) = trapping(true, &[(GEMS[2], 1), (GEMS[0], 1), (GEMS[1], 3)]);
        strike(&mut r, spirit);
        if !killing_blow {
            r.run();
            assert_eq!(filled(&r), [], "alive");
        }
        health(&mut r, 0.0);
        r.run();
        r.run();
        assert_eq!((filled(&r), told(&r)), (vec![(GEMS[1].to_owned(), 1)], 1), "killing blow: {killing_blow}");
        assert_eq!(bag(&r).count(&RecordId::new(GEMS[1])), 3);
        let gem = bag(&r).inventory().stacks().iter().find(|s| soul_of(&s.attrs).is_some()).unwrap();
        assert_eq!(r.app.world().resource::<ItemRecords>().describe(gem).name, "Gem (Pale Spirit)");
        let bytes = postcard::to_stdvec(bag(&r)).unwrap();
        assert_eq!(postcard::from_bytes::<Loadout>(&bytes).unwrap(), *bag(&r), "saved with the bag");
        // Struck again, and streamed in again as the corpse it is, the trap still on it: it has no second soul.
        strike(&mut r, spirit);
        r.run();
        let overlay = r.app.world().resource::<sf_world_bevy::WorldOverlay>().0.clone();
        crate::stats::persist_actor_stats(r.app.world_mut(), &mut overlay.write().unwrap());
        r.app.world_mut().despawn(spirit);
        let corpse = r.spawn("CREA", SPIRIT, 2);
        let trap = |e: &sf_effects_bevy::sf_effects::ActiveEffect| e.effect.as_str() == mw_effects::SOUL_TRAP && e.phase.is_live();
        assert!(r.app.world().get::<Effects>(corpse).unwrap().active.sources().iter().any(|s| s.effects.iter().any(trap)), "came back trapped");
        assert!(stat(&r.app, corpse, "health").1 <= 0.0, "came back dead");
        assert_eq!((filled(&r).len(), told(&r)), (1, 1));
    }
}

#[test]
fn no_gem_too_late_or_switched_off_traps_nothing() {
    let nothing = |r: &Rig, why: &str| assert_eq!((filled(r), told(r)), (vec![], 0), "{why}");
    let kill_trapped = |r: &mut Rig, spirit| {
        strike(r, spirit);
        r.run();
        health(r, 0.0);
        r.run();
    };
    let (mut r, spirit) = trapping(true, &[(GEMS[0], 5)]);
    kill_trapped(&mut r, spirit);
    nothing(&r, "every gem too small");

    let (mut r, spirit) = trapping(false, &[(GEMS[1], 1)]);
    kill_trapped(&mut r, spirit);
    switch(&mut r, true);
    nothing(&r, "off, and no death waits for the switch");
    assert!(!super::souls::SoulSettings::default().enabled, "off until the owner has tried it");

    let (mut r, spirit) = trapping(true, &[(GEMS[1], 1)]);
    strike(&mut r, spirit);
    (0..80).for_each(|_| r.app.update());
    health(&mut r, 0.0);
    r.run();
    nothing(&r, "the trap ran out");
    (0..10).for_each(|_| r.app.update());
    strike(&mut r, spirit);
    r.run();
    nothing(&r, "a trap on a corpse");
}

/// The shipped row makes the game's gems gems, and people have no soul.
#[test]
fn the_shipped_file_names_the_gems_and_people_have_no_soul() {
    let mut d = RecordDb::new();
    mw_records::register_kinds(&mut d).unwrap();
    mw_rpg::register_soul_kinds(&mut d).unwrap();
    let src = d.add_source("shipped", &[]);
    let out = sf_records::apply_record_file(&mut d, src, &mw_base::GAME.text("records/soul_gems.ron"), sf_records::RecordFormat::Ron).unwrap();
    assert!(out.errors.is_empty(), "{:?}", out.errors);
    let family = mw_rpg::gem_family(&d, &RecordId::new("Misc_SoulGem_Azura")).unwrap();
    assert!(family.keeps.contains(&RecordId::new("Misc_SoulGem_Azura")) && family.restored.is_some() && family.failed.is_some());
    let (gem, cup) = (RecordId::new("Misc_SoulGem_Petty"), RecordId::new("misc_cup"));
    for id in [&gem, &cup] {
        d.define(src, id.clone(), MiscItem { data: MiscItemData { value: 10, ..MiscItemData::default() }, ..MiscItem::default() }).unwrap();
    }
    assert_eq!((mw_rpg::gem_capacity(&d, &gem), mw_rpg::gem_capacity(&d, &cup)), (Some(30.0), None));
    let mut people = rig_of(define);
    let db = people.app.world_mut().resource::<ItemRecords>().0.clone();
    let person = db.iter::<Npc>().next().expect("a test npc").0;
    assert_eq!((mw_rpg::soul_size(&db, person), mw_rpg::soul_size(&db, &RecordId::new(SPIRIT))), (None, Some(40)));
}
