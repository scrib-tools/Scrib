//! The host cast path headless ([`crate::effects::test_records::spell_db`], modern rules): a
//! self Restore Health spell cast through a [`CastRequest`] heals and costs magicka; a touch
//! spell lands on the contact, not on the caster; a request from another player does nothing.

#![allow(clippy::float_cmp)]

use std::time::Duration;

use bevy_app::App;
use bevy_ecs::prelude::*;
use bevy_time::{Fixed, Time, TimePlugin, TimeUpdateStrategy};
use mw_game_core::player::{HOST_KEY, PlayerCharacter};
use sf_character_bevy::Character;
use sf_effects_bevy::sf_effects::EffectOp;
use sf_effects_bevy::{EffectCommand, Effects};
use sf_records::RecordId;
use sf_rpg::PlayerId;
use sf_stats_bevy::sf_stats::{CauseKind, StatOp, StatOwner};
use sf_stats_bevy::{StatCommand, StatTableRes, Stats};

use super::CastRequest;
use crate::effects::test_records::{HARM_SPELL, HEAL_SPELL, TARGET_SPELL, TOUCH_SPELL};

pub(super) const HERO: StatOwner = StatOwner::Player(HOST_KEY);

pub(super) fn app() -> App {
    app_over(crate::effects::test_records::spell_db(&[("rat", 20)]))
}

pub(super) fn app_over(db: std::sync::Arc<sf_records::RecordDb>) -> App {
    let mut app = App::new();
    app.add_plugins(TimePlugin)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
            1.0 / 60.0,
        )))
        .insert_resource(Time::<Fixed>::from_hz(60.0));
    crate::stats::add(&mut app, Some(db));
    app.update();
    app
}

pub(super) fn player(app: &mut App) -> Entity {
    app.world_mut()
        .query_filtered::<Entity, With<PlayerCharacter>>()
        .single(app.world())
        .unwrap()
}

/// `(modified or max, current)` of `key` on `e`.
pub(super) fn stat(app: &App, e: Entity, key: &str) -> (f32, f32) {
    let table = &app.world().resource::<StatTableRes>().0;
    let idx = table.find(key).unwrap();
    let v = app.world().get::<Stats>(e).unwrap().view(table);
    (v.modified(idx), v.current(idx))
}

pub(super) fn learn(app: &mut App, spell: &str) {
    let op = EffectOp::Learn {
        source: RecordId::new(spell),
    };
    app.world_mut()
        .write_message(EffectCommand::new(HERO, vec![op]));
    app.update();
}

fn cast(app: &mut App, player: PlayerId, spell: &str, target: Option<StatOwner>) {
    app.world_mut().write_message(CastRequest {
        player,
        source: RecordId::new(spell),
        target,
    });
}

#[test]
fn a_self_heal_cast_heals_and_costs_magicka() {
    let mut app = app();
    let hero = player(&mut app);
    learn(&mut app, HEAL_SPELL);
    let health = app
        .world()
        .resource::<StatTableRes>()
        .0
        .find("health")
        .unwrap();
    let hurt = StatOp::PoolAdjust {
        pool: health,
        delta: -30.0,
        below_zero: false,
        above_max: false,
    };
    app.world_mut()
        .write_message(StatCommand::new(HERO, CauseKind::Debug, vec![hurt]));
    app.update();
    let (max, hurt) = stat(&app, hero, "health");
    let magicka = stat(&app, hero, "magicka");
    assert_eq!(hurt, max - 30.0);
    assert_eq!(magicka.1, magicka.0, "full magicka");

    cast(&mut app, PlayerId::HOST, HEAL_SPELL, None);
    for _ in 0..150 {
        app.update();
    }
    assert_eq!(stat(&app, hero, "magicka").1, magicka.1 - 5.0, "cost 5");
    let healed = stat(&app, hero, "health").1;
    assert!(
        (healed - (hurt + 20.0)).abs() < 1e-3,
        "10 a second for 2 s: {healed} from {hurt}"
    );
    let heal = RecordId::new(HEAL_SPELL);
    let fx = app.world().get::<Effects>(hero).unwrap();
    assert!(
        fx.active.sources().iter().all(|s| s.source.record != heal),
        "the heal ended"
    );

    // Another player's request: nothing cast.
    cast(&mut app, PlayerId::new(1).unwrap(), HEAL_SPELL, None);
    for _ in 0..3 {
        app.update();
    }
    assert_eq!(stat(&app, hero, "magicka").1, magicka.1 - 5.0);
}

#[test]
fn a_touch_cast_lands_on_the_contact() {
    let mut app = app();
    let hero = player(&mut app);
    let rat = app
        .world_mut()
        .spawn(Character::record("CREA", RecordId::new("rat")))
        .id();
    app.update();
    let rat_owner = app.world().get::<Effects>(rat).unwrap().owner;
    learn(&mut app, TOUCH_SPELL);
    let hero_strength = stat(&app, hero, "strength").0;
    let magicka = stat(&app, hero, "magicka").1;

    // No contact: the touch entries are dropped, the cost is spent.
    cast(&mut app, PlayerId::HOST, TOUCH_SPELL, None);
    for _ in 0..3 {
        app.update();
    }
    assert_eq!(stat(&app, rat, "strength").0, 20.0);
    assert_eq!(stat(&app, hero, "magicka").1, magicka - 5.0);

    cast(&mut app, PlayerId::HOST, TOUCH_SPELL, Some(rat_owner));
    for _ in 0..3 {
        app.update();
    }
    assert_eq!(
        stat(&app, rat, "strength").0,
        30.0,
        "Fortify Strength 10 on the rat"
    );
    assert_eq!(
        stat(&app, hero, "strength").0,
        hero_strength,
        "not on the caster"
    );
    assert_eq!(stat(&app, hero, "magicka").1, magicka - 10.0);
    let rat_fx = app.world().get::<Effects>(rat).unwrap();
    assert_eq!(rat_fx.active.sources().len(), 1);
    assert_eq!(rat_fx.active.sources()[0].caster, Some(HERO));
}

#[test]
fn the_console_cast_learns_then_casts() {
    let mut app = app();
    let hero = player(&mut app);
    let magicka = stat(&app, hero, "magicka").1;
    let line = super::console_cast(app.world_mut(), HEAL_SPELL, None).unwrap();
    assert!(line.contains("learned first"), "{line}");
    for _ in 0..3 {
        app.update();
    }
    let fx = app.world().get::<Effects>(hero).unwrap();
    assert!(fx.book.knows(&RecordId::new(HEAL_SPELL)));
    assert_eq!(stat(&app, hero, "magicka").1, magicka - 5.0);
    assert!(super::console_cast(app.world_mut(), "no_such_spell", None).is_err());
}

/// `Spellcast_Success` (`OpenMW` `spellcasting.cpp:374-375`): a successful cast of a spell trains
/// its school once, use kind 0; a power trains nothing (`spellIncreasesSkill`).
#[test]
fn a_successful_spell_cast_trains_its_school_once() {
    use sf_stats_bevy::StatMessage;
    use sf_stats_bevy::sf_stats::StatEvent;

    #[derive(Resource, Default)]
    struct Used(Vec<(String, u8)>);
    fn collect(mut events: MessageReader<StatMessage>, table: Res<StatTableRes>, mut used: ResMut<Used>) {
        for StatMessage(e) in events.read() {
            if let StatEvent::SkillUsed { skill, use_kind, .. } = e {
                used.0.push((table.0.def(*skill).key.as_str().to_owned(), *use_kind));
            }
        }
    }

    let mut app = app();
    app.init_resource::<Used>()
        .add_systems(bevy_app::FixedUpdate, collect.after(sf_stats_bevy::StatSystems::Events));
    learn(&mut app, HEAL_SPELL);
    learn(&mut app, crate::effects::test_records::RACE_POWER);
    cast(&mut app, PlayerId::HOST, HEAL_SPELL, None);
    for _ in 0..10 {
        app.update();
    }
    // The test MGEFs keep the record default school (0, Alteration).
    assert_eq!(app.world().resource::<Used>().0, vec![("alteration".to_owned(), super::SPELLCAST_SUCCESS)]);

    cast(&mut app, PlayerId::HOST, crate::effects::test_records::RACE_POWER, None);
    for _ in 0..10 {
        app.update();
    }
    assert_eq!(app.world().resource::<Used>().0.len(), 1, "a power trains nothing");
}

/// A5b, the host half: the first spell the player knows is readied by itself with the way it leaves the hand, the
/// cast move's release casts it, a caster without the magicka gets no move, and the next-spell press goes round.
#[test]
fn the_readied_spell_is_cast_at_the_moves_release() {
    use mw_game_core::player::PlayerBody;
    use mw_player_bevy::combat::{NextSpell, ReadiedCast};
    use sf_action::TagId;
    use sf_combat_bevy::{CastCue, CastMoment};
    use super::readied::Readied;

    let mut app = app();
    let hero = player(&mut app);
    let body = app.world_mut().spawn((PlayerBody, sf_action_bevy::ActionBody::new(sf_controller::Locomotion::new(sf_coords::WorldPos::ORIGIN, 0.0), sf_controller::MoverParams::default(), sf_coords::WorldPos::ORIGIN))).id();
    app.update();
    assert!(app.world().get::<ReadiedCast>(body).unwrap().variant.is_some(), "the start power readies itself");
    let start: Vec<EffectOp> = app.world().get::<Effects>(hero).unwrap().book.known().iter().map(|id| EffectOp::Forget { source: id.clone() }).collect();
    app.world_mut().write_message(EffectCommand::new(HERO, start));
    for _ in 0..3 {
        app.update();
    }
    assert_eq!(app.world().get::<ReadiedCast>(body), Some(&ReadiedCast { variant: None }), "an empty book casts nothing");
    for spell in [HEAL_SPELL, TOUCH_SPELL] {
        learn(&mut app, spell);
    }
    app.update();
    let ready = |app: &App| (app.world().resource::<Readied>().source.clone(), app.world().get::<ReadiedCast>(body).unwrap().variant);
    assert_eq!(ready(&app), (Some(RecordId::new(HEAL_SPELL)), Some(TagId::of("self"))));

    let magicka = stat(&app, hero, "magicka").1;
    let cue = |app: &mut App, at| {
        app.world_mut().write_message(CastCue { who: body, at });
        for _ in 0..3 {
            app.update();
        }
    };
    cue(&mut app, CastMoment::Start);
    assert_eq!(stat(&app, hero, "magicka").1, magicka, "nothing is spent before the release");
    cue(&mut app, CastMoment::Cancelled);
    cue(&mut app, CastMoment::Release);
    assert_eq!(stat(&app, hero, "magicka").1, magicka, "a cast cut short casts nothing");
    cue(&mut app, CastMoment::Start);
    cue(&mut app, CastMoment::Release);
    assert!(stat(&app, hero, "magicka").1 < magicka, "the release casts and costs");

    for (press, spell, way) in [(1, TOUCH_SPELL, "touch"), (2, HEAL_SPELL, "self")] {
        app.world_mut().write_message(NextSpell);
        for _ in 0..3 {
            app.update();
        }
        assert_eq!(ready(&app), (Some(RecordId::new(spell)), Some(TagId::of(way))), "press {press}");
    }
    let pool = app.world().resource::<StatTableRes>().0.find("magicka").unwrap();
    let empty = StatOp::PoolAdjust { pool, delta: -1000.0, below_zero: false, above_max: false };
    app.world_mut().write_message(StatCommand::new(HERO, CauseKind::Debug, vec![empty]));
    for _ in 0..3 {
        app.update();
    }
    assert_eq!(ready(&app), (Some(RecordId::new(HEAL_SPELL)), None), "no magicka: readied, but no move");
}

/// The cast press's touch lands on whoever stands in front, minding their own business (a `Mover`, no fighter), and
/// on nobody behind the caster.
#[test]
fn the_readied_touch_spell_lands_on_a_bystander_in_front() {
    use mw_game_core::player::PlayerBody;
    use sf_combat_bevy::{CastCue, CastMoment};
    use sf_controller::{Locomotion, MoverParams, forward};
    use sf_coords::WorldPos;

    let mut app = app();
    let hero = player(&mut app);
    let start = Locomotion::new(WorldPos::ORIGIN, 0.0);
    let body = app.world_mut().spawn((PlayerBody, sf_action_bevy::ActionBody::new(start, MoverParams::default(), WorldPos::ORIGIN))).id();
    let ahead = WorldPos::ORIGIN.offset(forward(0.0) * 1.2);
    let rat = app.world_mut().spawn(Character::record("CREA", RecordId::new("rat"))).id();
    app.update();
    let forget: Vec<EffectOp> = app.world().get::<Effects>(hero).unwrap().book.known().iter().map(|id| EffectOp::Forget { source: id.clone() }).collect();
    app.world_mut().write_message(EffectCommand::new(HERO, forget));
    for _ in 0..3 {
        app.update();
    }
    learn(&mut app, HARM_SPELL);
    let behind = WorldPos::ORIGIN.offset(forward(0.0) * -1.2);
    for (at, lands) in [(behind, false), (ahead, true)] {
        app.world_mut().entity_mut(rat).insert(sf_controller_bevy::Mover::new(at, 0.0, MoverParams::default(), WorldPos::ORIGIN));
        for moment in [CastMoment::Start, CastMoment::Release] {
            app.world_mut().write_message(CastCue { who: body, at: moment });
            for _ in 0..3 {
                app.update();
            }
        }
        assert_eq!(app.world().get::<Effects>(rat).unwrap().active.sources().is_empty(), !lands, "at {:?}", at.to_f64());
    }
}

/// A harmful touch spell is an attack to its target, blamed on the caster; a helpful one is not.
#[test]
fn a_harmful_touch_spell_is_an_attack_and_a_helpful_one_is_not() {
    #[derive(Resource, Default)]
    struct Hurt(Vec<sf_ai_bevy::AiDamaged>);
    let mut app = app();
    app.init_resource::<Hurt>()
        .add_systems(bevy_app::Update, |mut m: MessageReader<sf_ai_bevy::AiDamaged>, mut h: ResMut<Hurt>| h.0.extend(m.read().copied()));
    let hero = player(&mut app);
    let rat = app.world_mut().spawn(Character::record("CREA", RecordId::new("rat"))).id();
    app.update();
    let owner = app.world().get::<Effects>(rat).unwrap().owner;
    for (spell, attacks) in [(TOUCH_SPELL, 0), (HARM_SPELL, 1)] {
        learn(&mut app, spell);
        cast(&mut app, PlayerId::HOST, spell, Some(owner));
        for _ in 0..4 {
            app.update();
        }
        let hurt = &app.world().resource::<Hurt>().0;
        assert_eq!(hurt.len(), attacks, "{spell}: {hurt:?}");
    }
    let hurt = app.world().resource::<Hurt>().0[0];
    assert_eq!((hurt.victim, hurt.by), (rat, Some(hero)));
    assert!(hurt.harm > 0.0, "a stronger spell angers more: {}", hurt.harm);

    // In the world the player is its body: that is who the target turns to, not the unseen character sheet.
    let body = app.world_mut().spawn(mw_game_core::player::PlayerBody).id();
    cast(&mut app, PlayerId::HOST, HARM_SPELL, Some(owner));
    for _ in 0..4 {
        app.update();
    }
    assert_eq!(app.world().resource::<Hurt>().0.last().unwrap().by, Some(body));

    // Two players: the caster's own body, whichever of the two the world lists first.
    let seen = |key| sf_ai_bevy::Perceivable { target: sf_ai::PerceptTarget::Player(key), chest_m: 1.2, head_m: 1.6 };
    app.world_mut().entity_mut(body).insert(seen(sf_stats_bevy::sf_stats::PlayerKey(77)));
    let mine = app.world_mut().spawn((mw_game_core::player::PlayerBody, seen(HOST_KEY))).id();
    cast(&mut app, PlayerId::HOST, HARM_SPELL, Some(owner));
    for _ in 0..4 {
        app.update();
    }
    assert_eq!(app.world().resource::<Hurt>().0.last().unwrap().by, Some(mine), "not the other player");
}

/// The spell that kills is an attack on the living: what it did reaches the sheets after the attack is told.
#[test]
fn the_spell_that_kills_is_still_an_attack() {
    #[derive(Resource, Default)]
    struct Hurt(Vec<sf_ai_bevy::AiDamaged>);
    use tes3::esp::{AttributeId2, Effect, EffectId, EffectId2, EffectRange, MagicEffect, SkillId2, Spell, SpellData, SpellType};
    const KILLER: &str = "made_up_killer";
    let mut db = crate::effects::test_records::spell_db(&[("rat", 20)]);
    let records = std::sync::Arc::get_mut(&mut db).expect("not shared yet");
    let src = records.add_source("killer", &[]);
    records.define(src, RecordId::new("damagehealth"), MagicEffect { effect_id: EffectId::DamageHealth, ..MagicEffect::default() }).unwrap();
    // No duration: all of it at the landing, in the tick that reports the attack.
    let effect = Effect {
        magic_effect: EffectId2::DamageHealth,
        skill: SkillId2::None,
        attribute: AttributeId2::None,
        range: EffectRange::OnTouch,
        area: 0,
        duration: 0,
        min_magnitude: 100,
        max_magnitude: 100,
    };
    let data = SpellData { spell_type: SpellType::Spell, cost: 1, ..SpellData::default() };
    records.define(src, RecordId::new(KILLER), Spell { id: KILLER.into(), effects: vec![effect], data, ..Spell::default() }).unwrap();
    let mut app = app_over(db);
    app.init_resource::<Hurt>()
        .add_systems(bevy_app::Update, |mut m: MessageReader<sf_ai_bevy::AiDamaged>, mut h: ResMut<Hurt>| h.0.extend(m.read().copied()));
    let hero = player(&mut app);
    let rat = app.world_mut().spawn(Character::record("CREA", RecordId::new("rat"))).id();
    app.update();
    let owner = app.world().get::<Effects>(rat).unwrap().owner;
    learn(&mut app, KILLER);
    assert!(stat(&app, rat, "health").1 > 1.0, "alive");
    // Landing by landing: the first one kills, a second one finds it dead.
    for landing in ["it kills", "on the dead"] {
        cast(&mut app, PlayerId::HOST, KILLER, Some(owner));
        for _ in 0..4 {
            app.update();
        }
        assert_eq!(stat(&app, rat, "health").1, 0.0, "{landing}");
        let hurt: Vec<_> = app.world().resource::<Hurt>().0.iter().map(|h| (h.victim, h.by)).collect();
        assert_eq!(hurt, [(rat, Some(hero))], "{landing}");
    }
}

/// BG-372: a heal cast while dead does nothing.
#[test]
fn a_dead_player_casts_nothing() {
    let mut app = app();
    let hero = player(&mut app);
    learn(&mut app, HEAL_SPELL);
    let health = app.world().resource::<StatTableRes>().0.find("health").unwrap();
    let kill = StatOp::PoolSetCurrent { pool: health, value: 0.0 };
    app.world_mut().write_message(StatCommand::new(HERO, CauseKind::Rules, vec![kill]));
    app.update();
    app.update();
    let magicka = stat(&app, hero, "magicka").1;
    assert_eq!(stat(&app, hero, "health").1, 0.0, "dead");
    cast(&mut app, PlayerId::HOST, HEAL_SPELL, None);
    for _ in 0..4 {
        app.update();
    }
    assert_eq!((stat(&app, hero, "health").1, stat(&app, hero, "magicka").1), (0.0, magicka), "still dead, nothing spent");
}

/// The readied spell the player sees, and the one the book has.
fn readied(app: &mut App) -> (Option<RecordId>, Option<RecordId>) {
    let hero = player(app);
    let book = app.world().get::<Effects>(hero).unwrap().book.selected().cloned();
    (app.world().resource::<super::readied::Readied>().source.clone(), book)
}

fn pick(app: &mut App, spell: &str) {
    app.world_mut().write_message(super::readied::PickSpell(RecordId::new(spell)));
    app.update();
}

/// The window pauses the world: the pick shows at once and is the book's on the first tick after.
#[test]
fn a_spell_picked_while_paused_is_readied_at_once_and_selected_on_the_next_tick() {
    use bevy_time::Virtual;
    let mut app = app();
    for spell in [HEAL_SPELL, TOUCH_SPELL, HARM_SPELL] {
        learn(&mut app, spell);
    }
    app.update();
    app.world_mut().resource_mut::<Time<Virtual>>().pause();
    app.update();
    let (_, before) = readied(&mut app);
    for spell in [HARM_SPELL, TOUCH_SPELL] {
        pick(&mut app, spell);
        for _ in 0..5 {
            assert_eq!(readied(&mut app), (Some(RecordId::new(spell)), before.clone()), "at once, and it stays");
            app.update();
        }
    }
    app.world_mut().resource_mut::<Time<Virtual>>().unpause();
    for _ in 0..3 {
        app.update();
    }
    let touch = Some(RecordId::new(TOUCH_SPELL));
    assert_eq!(readied(&mut app), (touch.clone(), touch), "the last pick");
}

#[test]
fn a_target_spell_is_not_picked_while_bolts_are_off() {
    let mut app = app();
    for spell in [HEAL_SPELL, TARGET_SPELL] {
        learn(&mut app, spell);
    }
    pick(&mut app, HEAL_SPELL);
    for unknown_or_flying in [TARGET_SPELL, HARM_SPELL] {
        pick(&mut app, unknown_or_flying);
        for _ in 0..3 {
            app.update();
        }
        let heal = Some(RecordId::new(HEAL_SPELL));
        assert_eq!(readied(&mut app), (heal.clone(), heal), "{unknown_or_flying}");
    }
    app.world_mut().resource_mut::<super::bolts::BoltSettings>().enabled = true;
    pick(&mut app, TARGET_SPELL);
    assert_eq!(readied(&mut app).0, Some(RecordId::new(TARGET_SPELL)));
}

#[test]
fn a_next_spell_press_goes_on_from_a_pending_pick() {
    use bevy_time::Virtual;
    use mw_player_bevy::combat::NextSpell;
    let mut app = app();
    for spell in [HEAL_SPELL, TOUCH_SPELL, HARM_SPELL] {
        learn(&mut app, spell);
    }
    pick(&mut app, HEAL_SPELL);
    app.update();
    app.world_mut().resource_mut::<Time<Virtual>>().pause();
    pick(&mut app, TOUCH_SPELL);
    app.world_mut().write_message(NextSpell);
    app.update();
    assert_eq!(readied(&mut app).0, Some(RecordId::new(HARM_SPELL)), "after the picked one, not after the book's");
    // Back to the book's own: the ops that wait must not win.
    pick(&mut app, HEAL_SPELL);
    app.world_mut().resource_mut::<Time<Virtual>>().unpause();
    for _ in 0..3 {
        app.update();
    }
    let heal = Some(RecordId::new(HEAL_SPELL));
    assert_eq!(readied(&mut app), (heal.clone(), heal));
}
