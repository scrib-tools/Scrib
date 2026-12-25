//! The spellmaker's room's reach (`levels/spellmaking.ron`, scene `level-spellmaking`, check SPM-1): the level and its panel
//! load, the scene switches spellmaking on, gold and spells reach the player; over a real install its ids are what the check
//! needs. That such a spellmaker sells a spell of such effects: `mw_rpg_bevy` `service_list_screen/tests/making.rs`
//! (`a_spell_is_made_with_the_pad_alone`).
use std::sync::Arc;
use std::time::Duration;

use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use mw_effects::{MwEffects, flag};
use mw_game_core::player::{HOST_KEY, PlayerBody};
use mw_rpg::{MwService, provider_facts};
use mw_rpg_bevy::dialogue::Rpg;
use mw_rpg_bevy::effects::test_records::spell_db;
use sf_effects_bevy::{EffectIndex, Effects};
use sf_records::RecordId;
use sf_stats_bevy::sf_stats::StatOwner;
use sf_tunables_bevy::TunablesPlugin;
use tes3::esp::{AttributeId2, Effect, EffectId, EffectId2, EffectRange, MagicEffect, Npc, Spell, SpellData, SpellType};

use super::alchemy_lab_tests::on_in_the_scene;

const LEVEL: &str = "spellmaking";
const SWITCH: &str = "spellmaking.enabled";
/// What the check asks for, and the level's spell that has it.
const AT_TARGET: &str = "fireball";
const ON_AN_ATTRIBUTE: &str = "fortitude";
const ON_SELF: &str = "hearth heal";

fn level() -> sf_level::Level {
    crate::level::find(LEVEL).expect("the spellmaker's room loads").1
}

#[test]
fn the_spellmakers_room_loads_and_the_scene_switches_it_on() {
    let level = level();
    assert_eq!(level.problems(), Vec::<String>::new());
    assert_eq!(level.player_known, [AT_TARGET, ON_AN_ATTRIBUTE, ON_SELF]);
    let [maker] = &level.actors[..] else { panic!("one spellmaker: {:?}", level.actors) };
    let (stand, start) = (level.spawn(&maker.spawn).expect("their place"), level.spawn("start").expect("a start"));
    let steps = stand.at.distance(start.at);
    assert!((1.5..=5.0).contains(&steps), "a few steps from the player: {steps} m");
    let eye = level.cameras[0].eye;
    assert!((eye.x - start.at.x).abs() < 1e-3 && (eye.z - start.at.z).abs() < 1e-3, "the player drops at the start");

    let kit = crate::level::kit::find(LEVEL).expect("the kit parses").expect("the level has a kit");
    assert_eq!(kit.tunables().collect::<Vec<_>>(), [SWITCH, "ui.typing.enabled"], "spellmaking, and a name typed with the pad");
    assert_eq!(kit.checks.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["SPM-1"]);
    assert!(on_in_the_scene("level-spellmaking", LEVEL, "SPM-1", SWITCH));
    // Without flying spells one at target does nothing, so it can't be bought (`magic_window::idle`).
    let scene = mw_base::GAME.text("scenes.ron");
    let scene = scene.split_once("name: \"level-spellmaking\"").unwrap().1.split_once("name: \"").unwrap().0;
    assert!(scene.contains("\"--set\", \"magic.bolt.enabled=true\""), "{scene}");
}

fn spell(id: &str, magic_effect: EffectId2, attribute: AttributeId2, range: EffectRange) -> Spell {
    let effect = Effect { magic_effect, attribute, range, duration: 1, min_magnitude: 1, max_magnitude: 1, ..Effect::default() };
    Spell { id: id.into(), name: id.into(), data: SpellData { spell_type: SpellType::Spell, cost: 1, ..SpellData::default() }, effects: vec![effect], ..Spell::default() }
}

/// The level's gold and spells reach the player, once; the records are made up under the level's ids.
#[test]
fn the_gold_and_the_spells_reach_the_player_once() {
    let level = level();
    let mut db = spell_db(&[]);
    let made_up = Arc::get_mut(&mut db).expect("not shared yet");
    let src = made_up.add_source("room", &[]);
    made_up.define(src, RecordId::new("firedamage"), MagicEffect { effect_id: EffectId::FireDamage, ..MagicEffect::default() }).unwrap();
    for s in [
        spell(AT_TARGET, EffectId2::FireDamage, AttributeId2::None, EffectRange::OnTarget),
        spell(ON_AN_ATTRIBUTE, EffectId2::FortifyAttribute, AttributeId2::Endurance, EffectRange::OnSelf),
        spell(ON_SELF, EffectId2::RestoreHealth, AttributeId2::None, EffectRange::OnSelf),
    ] {
        made_up.define(src, RecordId::new(&s.id), s).unwrap();
    }

    let mut app = App::new();
    app.add_plugins((MinimalPlugins, TunablesPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(Time::<Fixed>::from_hz(60.0))
        .insert_resource(Rpg::new(db.clone()).expect("rpg host"));
    mw_rpg_bevy::stats::add(&mut app, Some(db));
    super::add(&mut app, &level);
    super::super::known::add(&mut app, &level);
    let gold = |app: &App| app.world().resource::<Rpg>().state.pc.loadout.count(&RecordId::new("gold_001"));
    app.update();
    assert_eq!(gold(&app), 0, "no player yet");
    app.world_mut().spawn(PlayerBody);
    for _ in 0..10 {
        app.update();
    }
    assert_eq!((level.player_items.len(), gold(&app)), (1, u64::from(level.player_items[0].1)));
    let player = app.world().resource::<EffectIndex>().get(StatOwner::Player(HOST_KEY)).expect("the player's book");
    let known = app.world().get::<Effects>(player).unwrap().book.known();
    for id in &level.player_known {
        assert_eq!(known.iter().filter(|s| **s == RecordId::new(id)).count(), 1, "{id} in {known:?}");
    }
}

/// Over the real install: the NPC offers spellmaking and is not out to fight; the three spells have effects of the kinds the
/// check asks for, all allowed in spellmaking. Prints what could make them refuse (no test for it: that is dialogue).
#[test]
#[ignore = "needs a Morrowind install; proves what check SPM-1 asks for is there"]
fn real_install_the_spellmaker_offers_and_the_spells_fit() {
    let db = &mw_testkit::vanilla().expect("a Morrowind install").db;
    let level = level();
    let maker = RecordId::new(&level.actors[0].id);
    let npc = db.get::<Npc>(&maker).unwrap_or_else(|| panic!("no NPC {maker}"));
    let facts = provider_facts(db, &maker).expect("a provider");
    println!("{maker}: {:?}, faction {:?} rank {}, disposition {}, AI {:?}", facts.services, npc.faction, npc.data.rank, npc.data.disposition, npc.ai_data);
    assert!(MwService::Spellmaking.offered(&facts), "{:?}", facts.services);
    assert!(npc.ai_data.fight < 70, "does not attack on sight: {}", npc.ai_data.fight);

    let fx = MwEffects::from_db(db);
    let info = |id: &str| {
        let spell = db.get::<Spell>(&RecordId::new(id)).unwrap_or_else(|| panic!("no spell {id}"));
        println!("{id}: {:?} {:?}", spell.data, spell.effects);
        assert_eq!(spell.data.spell_type, SpellType::Spell, "{id}");
        let effect = spell.effects.first().expect("an effect").magic_effect;
        let info = fx.info(usize::try_from(effect as i16).expect("an effect")).filter(|i| i.has_record).expect("its record");
        assert!(info.has(flag::ALLOW_SPELLMAKING) && info.def().is_some(), "{id}: offered, and does something in our game");
        info
    };
    assert!(info(AT_TARGET).ranges().target);
    assert!(info(ON_AN_ATTRIBUTE).has(flag::TARGET_ATTRIBUTE));
    let own = info(ON_SELF);
    assert!(own.ranges().on_self && !own.has(flag::TARGET_ATTRIBUTE) && !own.has(flag::TARGET_SKILL));
}
