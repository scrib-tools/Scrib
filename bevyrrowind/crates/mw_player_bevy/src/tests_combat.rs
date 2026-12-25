//! Combat glue (combat.md "C1b"): the player body is armed with the sword sheet, F draws and
//! sheathes the weapon (a sheathed attack press does nothing), and without stats it keeps its
//! own vitals; C1c: the lock key locks the dummy.

use sf_action_bevy::PlayerAction;
use sf_combat_bevy::Combatant;

use super::*;
use crate::combat::{ReadyWeaponAction, Stance};
use crate::tests::{Statics, action, app_setup, hold_button, hold_key, mock, spawn_pad};

fn armed() -> (App, Entity) {
    armed_with(|_| {})
}

/// The harness's slot clip lengths, s: the sword's Morrowind swings as baked (male `WeaponOneHand`, `AN32a` digest:
/// strike `Start`..`Hit`, follow-throughs 0.333 s), every other slot 0.5.
#[allow(clippy::unnecessary_wraps, reason = "a clip-length lookup for `sf_combat::load`")]
pub(crate) fn slot_len(slot: &str) -> Option<f32> {
    Some(match slot {
        "attack.sword_1h.slash" | "attack.sword_1h.chop" => 0.8,
        "attack.sword_1h.thrust" => 0.533,
        s if s.starts_with("attack.sword_1h.") => 0.333,
        // C32 `pose:drink` (keys to 1.4 s).
        "use.drink" => 1.4,
        "cast.self" | "cast.touch" | "cast.target" => 2.0,
        _ => 0.5,
    })
}

/// [`armed`], `extra` adding plugins before the app finishes.
pub(crate) fn armed_with(extra: impl FnOnce(&mut App)) -> (App, Entity) {
    let sheet = sf_combat::load(&mw_combat::SWORD_1H, &slot_len).expect("sheet compiles");
    let (mut app, player) = app_setup(60, &mw_controls_bevy::keymap(), |app| {
        combat::add(app, Some(sheet), &PlayerClips::default());
        extra(app);
    });
    app.world_mut().entity_mut(player).insert(PlayerBody);
    app.update();
    (app, player)
}

fn stance(app: &App, player: Entity) -> (Stance, bool) {
    let c = app.world().get::<Combatant>(player).expect("armed");
    (*app.world().get::<Stance>(player).unwrap(), c.withheld.contains(ActionClass::Light))
}

#[test]
fn the_player_is_armed_sheathed_with_unsheeted_vitals_without_stats() {
    let (mut app, player) = armed();
    for _ in 0..3 {
        app.update();
    }
    assert_eq!(stance(&app, player), (Stance::Sheathed, true));
    let key = app.world().resource::<combat::PlayerCombat>().sheet.as_ref().unwrap().key;
    assert_eq!(app.world().get::<ActionCharacter>(player).unwrap().state.mode.moveset, Some(key));
    let vitals = app.world().get::<Combatant>(player).unwrap().fighter.vitals;
    let stamina = mw_combat::stamina_from_fatigue(combat::UNSHEETED_VITALS[1]);
    assert!((vitals.stamina.max - stamina).abs() < 1e-3 && vitals.stamina.cur <= vitals.stamina.max, "{vitals:?}");
    assert!(vitals.health.cur > 0.0 && vitals.health.cur <= vitals.health.max);
    assert!(!app.world().entity(player).contains::<vitals::CombatSheet>(), "no stats, no sheet link");
}

/// CB-3 (owner 2026-11-02: attack only with the weapon drawn): sheathed, light and heavy presses
/// start nothing and don't draw; the F key (the real binding) draws, the avatar's readiness
/// follows (its held weapon mounts on the weapon bone), and F again sheathes.
#[test]
fn sheathed_attack_presses_do_nothing_and_the_f_key_draws_and_sheathes() {
    use sf_character::Readiness;
    use sf_character_bevy::CharacterReadiness;
    let (mut app, player) = armed();
    // The game's rules with the sheet's moves (the harness runs the base rules only).
    let sheet = app.world().resource::<combat::PlayerCombat>().sheet.clone();
    app.insert_resource(rules(&[], sheet.as_ref()));
    let avatar = app.world_mut().spawn((mw_game_core::player::PlayerAvatar, ChildOf(player))).id();
    // Landed and standing.
    for _ in 0..30 {
        app.update();
    }
    let shown = |app: &App| app.world().get::<CharacterReadiness>(avatar).map(|r| r.0);
    assert_eq!(shown(&app), Some(Readiness::Sheathed));
    let attacks: Vec<_> = app.world().resource::<combat::PlayerCombat>().sheet.as_ref().unwrap().moves.moves.keys().copied().collect();
    assert!(!attacks.is_empty());
    for class in [ActionClass::Light, ActionClass::Heavy] {
        let attack = action(&mut app, PlayerAction::Button(class));
        mock(&mut app, attack, true);
        for _ in 0..6 {
            app.update();
            let mov = app.world().get::<ActionCharacter>(player).unwrap().state.mov;
            assert!(!attacks.contains(&mov), "{class:?} started a sheet move sheathed");
        }
        app.world_mut().entity_mut(attack).insert(ActionMock::new(TriggerState::None, false, MockSpan::Manual));
        app.update();
        assert_eq!(stance(&app, player), (Stance::Sheathed, true), "{class:?} drew the weapon");
    }
    let mut q = app.world_mut().query_filtered::<Entity, With<Action<ReadyWeaponAction>>>();
    assert!(q.single(app.world()).is_ok(), "one ready-weapon action");
    let tap_f = |app: &mut App| {
        hold_key(app, KeyCode::KeyF, true);
        for _ in 0..2 {
            app.update();
        }
        hold_key(app, KeyCode::KeyF, false);
        for _ in 0..2 {
            app.update();
        }
    };
    tap_f(&mut app);
    assert_eq!(stance(&app, player), (Stance::Drawn, false));
    assert_eq!(shown(&app), Some(Readiness::Drawn));
    // Drawn, the same press attacks (the sheathed check above isn't vacuous).
    let attack = action(&mut app, PlayerAction::Button(ActionClass::Light));
    mock(&mut app, attack, true);
    let light1 = app.world().resource::<combat::PlayerCombat>().sheet.as_ref().unwrap().rule_key("light1");
    let mut seen = Vec::new();
    for _ in 0..6 {
        app.update();
        seen.push(app.world().get::<ActionCharacter>(player).unwrap().state.mov);
    }
    app.world_mut().entity_mut(attack).insert(ActionMock::new(TriggerState::None, false, MockSpan::Manual));
    assert!(seen.contains(&light1), "a drawn light press attacks: {seen:?}, light1 {light1:?}, sheet moves {attacks:?}");
    for _ in 0..120 {
        app.update();
    }
    tap_f(&mut app);
    assert_eq!(stance(&app, player), (Stance::Sheathed, true));
    assert_eq!(shown(&app), Some(Readiness::Sheathed));
}

/// CHAIN-6: d-pad down on a real pad draws the weapon and, pressed again, sheathes it; the other d-pad directions leave
/// it alone.
#[test]
fn the_pads_d_pad_down_draws_and_sheathes() {
    let (mut app, player) = armed();
    let pad = spawn_pad(&mut app);
    for _ in 0..30 {
        app.update();
    }
    assert_eq!(stance(&app, player), (Stance::Sheathed, true));
    let tap = |app: &mut App, button| {
        hold_button(app, pad, button, true);
        for _ in 0..2 {
            app.update();
        }
        hold_button(app, pad, button, false);
        for _ in 0..2 {
            app.update();
        }
    };
    for other in [GamepadButton::DPadUp, GamepadButton::DPadLeft, GamepadButton::DPadRight] {
        tap(&mut app, other);
        assert_eq!(stance(&app, player), (Stance::Sheathed, true), "{other:?} drew the weapon");
    }
    tap(&mut app, GamepadButton::DPadDown);
    assert_eq!(stance(&app, player), (Stance::Drawn, false));
    for _ in 0..30 {
        app.update();
    }
    tap(&mut app, GamepadButton::DPadDown);
    assert_eq!(stance(&app, player), (Stance::Sheathed, true));
}

/// Scaffold `TrainingDummy` (sanity): spawned in the air it waits, then stands on the floor,
/// armed with the sheet; at 0 health it refills.
#[test]
fn a_training_dummy_lands_on_the_floor_armed_and_refills_when_down() {
    let (mut app, _player) = armed();
    dummy::systems::<Statics>(&mut app);
    let root = app.world_mut().spawn_empty().id();
    let feet = WorldPos::ORIGIN.offset(Vec3::new(0.0, 1.5, 7.0));
    let d = dummy::spawn(&mut app.world_mut().commands(), 0, (feet, 0.0), root);
    app.world_mut().flush();
    for _ in 0..30 {
        app.update();
    }
    assert!(!app.world().entity(d).contains::<AwaitingGround>(), "released");
    let body = app.world().get::<ActionBody>(d).unwrap();
    let y = WorldPos::ORIGIN.delta_f32(body.loco.position).y;
    assert!(y.is_finite() && y.abs() < 0.1 && body.loco.grounded.is_some(), "dummy feet at y {y}");
    let mut c = app.world_mut().get_mut::<Combatant>(d).expect("armed");
    assert!(c.fighter.hostile && (c.fighter.vitals.health.max - dummy::DUMMY_HEALTH).abs() < 1e-3);
    c.fighter.vitals.health.cur = 0.0;
    app.world_mut().write_message(sf_combat_bevy::CombatantDied { who: d, killer: None });
    for _ in 0..3 {
        app.update();
    }
    let health = app.world().get::<Combatant>(d).unwrap().fighter.vitals.health;
    assert!((health.cur - health.max).abs() < 1e-3, "refilled: {health:?}");
}

/// CB-1 (owner 2026-10-27): the player walking into a standing training dummy stops against it,
/// capsules never overlapping, and doesn't shove it (sanity: actor-vs-actor blocking).
#[test]
fn the_player_stops_against_a_training_dummy_without_shoving_it() {
    let (mut app, player) = armed();
    dummy::systems::<Statics>(&mut app);
    let root = app.world_mut().spawn_empty().id();
    // The start spawn is at z 10 on the flat floor; the dummy stands 3 m ahead along -Z.
    let d = dummy::spawn(&mut app.world_mut().commands(), 0, (WorldPos::ORIGIN.offset(Vec3::new(0.0, 0.0, 7.0)), 0.0), root);
    app.world_mut().flush();
    for _ in 0..30 {
        app.update();
    }
    let feet = |app: &App, e: Entity| app.world().get::<ActionBody>(e).unwrap().loco.position;
    let flat = |v: Vec3| Vec2::new(v.x, v.z).length();
    let reach = app.world().get::<ActionBody>(player).unwrap().params.radius + app.world().get::<ActionBody>(d).unwrap().params.radius;
    let dummy_at = feet(&app, d);
    let stick = action(&mut app, PlayerAction::Stick);
    mock(&mut app, stick, Vec2::NEG_Y);
    let mut closest = f32::INFINITY;
    for _ in 0..180 {
        app.update();
        closest = closest.min(flat(feet(&app, player).delta_f32(feet(&app, d))));
    }
    assert!(closest.is_finite() && closest >= reach - 0.01, "capsules overlap: {closest:.3} m apart, reach {reach:.3} m");
    assert!(closest < reach + 0.1, "the player reached the dummy: {closest:.3} m");
    let shoved = flat(dummy_at.delta_f32(feet(&app, d)));
    assert!(shoved < 0.01, "the dummy was shoved {shoved:.3} m");
}

/// C1c: the lock key locks the training dummy ahead (the camera's `LockOn` mirrors it) and a
/// second press releases it.
#[test]
fn the_lock_key_locks_the_training_dummy_and_a_second_press_releases_it() {
    let (mut app, player) = armed();
    dummy::systems::<Statics>(&mut app);
    let root = app.world_mut().spawn_empty().id();
    // The start spawn is at z 10 looking down +Z (no camera: view yaw 0); the dummy 3 m ahead.
    let d = dummy::spawn(&mut app.world_mut().commands(), 0, (WorldPos::ORIGIN.offset(Vec3::new(0.0, 0.0, 13.0)), 0.0), root);
    app.world_mut().flush();
    for _ in 0..30 {
        app.update();
    }
    let mut q = app.world_mut().query_filtered::<Entity, With<Action<sf_combat_bevy::LockOnAction>>>();
    let lock = q.single(app.world()).expect("one lock action");
    let press = |app: &mut App| {
        mock(app, lock, true);
        for _ in 0..3 {
            app.update();
        }
        app.world_mut().entity_mut(lock).insert(ActionMock::new(TriggerState::None, false, MockSpan::Manual));
        for _ in 0..3 {
            app.update();
        }
    };
    let target = sf_action::TargetId(app.world().get::<ActionCharacter>(d).unwrap().id.0);
    let locked = |app: &App| app.world().get::<ActionCharacter>(player).unwrap().state.lock;
    assert_eq!(locked(&app), None);
    press(&mut app);
    assert_eq!(locked(&app), Some(target));
    assert_eq!(app.world().get::<sf_camera_bevy::LockOn>(player), Some(&sf_camera_bevy::LockOn(d)));
    press(&mut app);
    assert_eq!(locked(&app), None);
    assert!(app.world().get::<sf_camera_bevy::LockOn>(player).is_none());
}

/// CB-18 is reachable (C30b): in the game's combat setup the sparring partner is a fighter the lock key locks, so the
/// enemy bars show it at full alpha; unlocked, a hit by the player shows it too; the level's boss mark gives it the
/// boss bar (named) and takes it off the target bar; unmarked, the boss bar goes.
#[test]
fn the_sparring_partner_can_be_locked_hit_and_marked_a_boss() {
    use sf_combat_bevy::{EnemyBars, HitLanded};
    let (mut app, player) = armed();
    dummy::systems::<Statics>(&mut app);
    let root = app.world_mut().spawn_empty().id();
    // 3 m ahead of the start (z 10, facing +Z): out of the partner's reach, so it never strikes.
    let d = dummy::spawn_kind(&mut app.world_mut().commands(), 0, dummy::DummyKind::Sparring, (WorldPos::ORIGIN.offset(Vec3::new(0.0, 0.0, 13.0)), std::f32::consts::PI), root);
    app.world_mut().flush();
    for _ in 0..30 {
        app.update();
    }
    assert!(app.world().get::<Combatant>(d).is_some(), "the partner is a fighter");
    let mut q = app.world_mut().query_filtered::<Entity, With<Action<sf_combat_bevy::LockOnAction>>>();
    let lock = q.single(app.world()).expect("one lock action");
    let press = |app: &mut App| {
        mock(app, lock, true);
        for _ in 0..3 {
            app.update();
        }
        app.world_mut().entity_mut(lock).insert(ActionMock::new(TriggerState::None, false, MockSpan::Manual));
        for _ in 0..3 {
            app.update();
        }
    };
    let bars = |app: &App| app.world().resource::<EnemyBars>().clone();
    assert_eq!(bars(&app), EnemyBars::default(), "nothing before a lock or a hit");
    press(&mut app);
    let target = bars(&app).target.expect("locked: the partner's bar");
    assert_eq!((target.entity, target.alpha), (d, 1.0));
    assert!(target.health > 0.0 && target.health <= 1.0);
    press(&mut app);
    assert_eq!(bars(&app).target, None, "released, no hit yet");

    // A hit by the player (the message the combat step writes) shows it without a lock.
    let hit = HitLanded {
        attacker: player,
        defender: d,
        hit: 0,
        point: WorldPos::ORIGIN,
        kind: sf_action::TagId::of("slash"),
        tier: sf_combat::Tier::Small,
        side: sf_combat::Side::default(),
        guard: sf_combat::GuardResult::default(),
        feel: sf_action::TagId::of("medium"),
        credit: Some(player),
        damage: sf_combat::Dealt::default(),
        buildup: sf_combat::Dealt::default(),
        push: 0.0,
        note: None,
        token: None,
        raw: 0.0,
        absorbed: 0.0,
    };
    app.world_mut().write_message(hit);
    app.update();
    assert_eq!(bars(&app).target.map(|t| t.entity), Some(d));

    // The level's boss mark: the boss bar, named, and no target bar for the same enemy.
    app.world_mut().resource_mut::<dummy::DummyBoss>().marked = true;
    app.update();
    let b = bars(&app);
    assert_eq!(b.boss.as_ref().map(|b| (b.entity, b.name.as_str())), Some((d, dummy::BOSS_NAME)));
    assert_eq!(b.target, None);
    app.world_mut().resource_mut::<dummy::DummyBoss>().marked = false;
    app.update();
    assert_eq!(bars(&app).boss, None);
}

/// C1c part 2a: locked on, a sideways stick circles the training dummy while the body keeps
/// facing it (strafe locomotion; the strafe clips are C1c-2b).
#[test]
fn locked_on_a_sideways_stick_strafes_round_the_dummy_facing_it() {
    let (mut app, player) = armed();
    // The game player's mover (rate-capped turns), not the harness's generic springs.
    app.world_mut().get_mut::<ActionBody>(player).unwrap().params = feel::mover_params();
    dummy::systems::<Statics>(&mut app);
    let root = app.world_mut().spawn_empty().id();
    let d = dummy::spawn(&mut app.world_mut().commands(), 0, (WorldPos::ORIGIN.offset(Vec3::new(0.0, 0.0, 13.0)), 0.0), root);
    app.world_mut().flush();
    for _ in 0..30 {
        app.update();
    }
    let mut q = app.world_mut().query_filtered::<Entity, With<Action<sf_combat_bevy::LockOnAction>>>();
    let lock = q.single(app.world()).expect("one lock action");
    mock(&mut app, lock, true);
    for _ in 0..3 {
        app.update();
    }
    app.world_mut().entity_mut(lock).insert(ActionMock::new(TriggerState::None, false, MockSpan::Manual));
    app.update();
    assert!(app.world().get::<ActionCharacter>(player).unwrap().state.lock.is_some(), "locked");
    let feet = |app: &App, e: Entity| app.world().get::<ActionBody>(e).unwrap().loco.position;
    let start = feet(&app, player);
    let stick = action(&mut app, PlayerAction::Stick);
    mock(&mut app, stick, Vec2::X);
    for _ in 0..60 {
        app.update();
    }
    assert!(app.world().get::<ActionCharacter>(player).unwrap().state.lock.is_some(), "still locked");
    let to = feet(&app, player).delta_f32(feet(&app, d));
    let bearing = to.x.atan2(to.z);
    let yaw = app.world().get::<ActionBody>(player).unwrap().loco.motion.yaw;
    assert!(sf_controller::wrap_angle(yaw - bearing).abs() < 0.15, "faces the dummy: yaw {yaw:.3}, bearing {bearing:.3}");
    let moved = start.delta_f32(feet(&app, player));
    let r = Vec2::new(to.x, to.z).length();
    assert!(moved.x.abs() > 1.0 && (2.0..4.5).contains(&r), "strafed round it: moved {moved}, {r:.2} m away");
}

/// A cooked draw or sheathe clip of `length` seconds with the point event `event` at `key`.
pub(crate) fn stance_clip(slot: &str, length: f32, event: &str, key: f32) -> SlotClip {
    use sf_anim::{ClipRules, CookSettings, Event, cook_clip, fixtures};
    let skeleton = fixtures::biped();
    let mut src = fixtures::gait(&skeleton, slot, length, 0.0, 0.1, 0.6, &[("thigh_l", "foot_l", 0.0)]);
    src.events = vec![Event::point(key, event)];
    let clip = cook_clip(&skeleton, &src, &ClipRules::default(), &CookSettings::default()).expect("cooks");
    SlotClip { slot: slot.into(), clip: Arc::new(clip) }
}

/// CB-3 draw and sheathe clips: F starts the draw clip and the avatar's readiness (the weapon
/// prop's mount) flips to Drawn at the clip's attach key, not at the press; attacks stay refused
/// until the draw has played out and are accepted after. F again sheathes: attacks are refused
/// from its first tick and the prop leaves the hand at the detach key. Times from the baked keys.
#[test]
fn the_draw_and_sheathe_clips_move_the_weapon_at_their_keys_and_gate_the_attacks() {
    use sf_character::Readiness;
    use sf_character_bevy::CharacterReadiness;
    let (draw_key, sheathe_key, length) = (0.25, 0.375, 0.5);
    let row = mw_combat::weapon_classes::WeaponClasses::shipped().default.unwrap();
    let clips = PlayerClips {
        slots: vec![
            stance_clip(&row.draw, length, mw_anim::events::EQUIP_ATTACH, draw_key),
            stance_clip(&row.sheathe, length, mw_anim::events::UNEQUIP_DETACH, sheathe_key),
        ],
        skeleton: None,
        ..PlayerClips::default()
    };
    let sheet = sf_combat::load(&mw_combat::SWORD_1H, &slot_len).expect("sheet compiles");
    let (mut app, player) = app_setup(60, &mw_controls_bevy::keymap(), |app| {
        combat::add(app, Some(sheet.clone()), &clips);
    });
    app.world_mut().entity_mut(player).insert(PlayerBody);
    app.insert_resource(rules(&[], Some(&sheet)));
    let timing = app.world().resource::<combat::PlayerCombat>().classes[0].clips;
    assert!((timing.draw.key - draw_key).abs() < 1e-4 && (timing.sheathe.key - sheathe_key).abs() < 1e-4, "{timing:?}");
    assert!(timing.draw.length > draw_key && timing.sheathe.length > sheathe_key, "{timing:?}");
    let avatar = app.world_mut().spawn((mw_game_core::player::PlayerAvatar, ChildOf(player))).id();
    for _ in 0..30 {
        app.update();
    }
    let shown = |app: &App| app.world().get::<CharacterReadiness>(avatar).map(|r| r.0);
    let light1 = sheet.rule_key("light1");
    let mov = |app: &App| app.world().get::<ActionCharacter>(player).unwrap().state.mov;
    assert_eq!(stance(&app, player), (Stance::Sheathed, true));

    // Press F, then attack while the draw plays: (elapsed, shown readiness, withheld) per frame.
    hold_key(&mut app, KeyCode::KeyF, true);
    app.update();
    app.update();
    hold_key(&mut app, KeyCode::KeyF, false);
    let attack = action(&mut app, PlayerAction::Button(ActionClass::Light));
    let mut drawing = Vec::new();
    for _ in 0..120 {
        if drawing.len() == 2 {
            mock(&mut app, attack, true);
        }
        app.update();
        let (s, withheld) = stance(&app, player);
        assert_ne!(mov(&app), light1, "attacked during the draw: {s:?}");
        let Stance::Changing(c) = s else { break };
        assert!(withheld && c.to == Readiness::Drawn);
        drawing.push((c.elapsed, shown(&app)));
    }
    assert_eq!(stance(&app, player), (Stance::Drawn, false), "the draw ended");
    assert!(drawing.len() > 4, "the draw played over several frames: {drawing:?}");
    // The prop moved exactly when the elapsed time crossed the attach key.
    for &(elapsed, readiness) in &drawing {
        let want = if elapsed >= timing.draw.key { Readiness::Drawn } else { Readiness::Sheathed };
        assert_eq!(readiness, Some(want), "at {elapsed:.3} s: {drawing:?}");
    }
    assert!(drawing.iter().any(|d| d.1 == Some(Readiness::Sheathed)) && drawing.iter().any(|d| d.1 == Some(Readiness::Drawn)), "{drawing:?}");
    assert_eq!(shown(&app), Some(Readiness::Drawn));
    // Drawn: a fresh press attacks.
    app.world_mut().entity_mut(attack).insert(ActionMock::new(TriggerState::None, false, MockSpan::Manual));
    app.update();
    mock(&mut app, attack, true);
    let mut seen = Vec::new();
    for _ in 0..6 {
        app.update();
        seen.push(mov(&app));
    }
    app.world_mut().entity_mut(attack).insert(ActionMock::new(TriggerState::None, false, MockSpan::Manual));
    assert!(seen.contains(&light1), "a drawn light press attacks: {seen:?}");
    for _ in 0..120 {
        app.update();
    }

    // F again: the sheathe withholds the attacks from its first frame; the prop leaves at the key.
    hold_key(&mut app, KeyCode::KeyF, true);
    app.update();
    app.update();
    hold_key(&mut app, KeyCode::KeyF, false);
    let mut sheathing = Vec::new();
    for _ in 0..120 {
        let (s, withheld) = stance(&app, player);
        let Stance::Changing(c) = s else {
            if sheathing.is_empty() {
                app.update();
                continue;
            }
            break;
        };
        assert!(withheld && c.to == Readiness::Sheathed, "attacks withheld while sheathing");
        sheathing.push((c.elapsed, shown(&app)));
        app.update();
    }
    assert_eq!(stance(&app, player), (Stance::Sheathed, true), "the sheathe ended");
    assert!(sheathing.len() > 4, "{sheathing:?}");
    for &(elapsed, readiness) in &sheathing {
        let want = if elapsed >= timing.sheathe.key { Readiness::Sheathed } else { Readiness::Drawn };
        assert_eq!(readiness, Some(want), "at {elapsed:.3} s: {sheathing:?}");
    }
    assert_eq!(shown(&app), Some(Readiness::Sheathed));
}

/// First-person combat (combat.md C4 soft aim, camera.md "First person"): the player is armed and
/// drawn with the game's rules, the training dummy stands `dist` m off at `deg` degrees from the
/// view (yaw 0, +Z), and the camera following the player is in `view`. Settled. The camera is
/// data only (no camera plugin): tests set the sampler's view themselves.
fn first_person_arena(dist: f32, deg: f32, view: sf_camera::ViewChoice) -> (App, Entity, Entity, Entity) {
    arena(dist, deg, view, false)
}

/// [`first_person_arena`]; `camera`: with the camera plugin, so the look runs through the player
/// camera (look input, first-person limits) into the commands.
fn arena(dist: f32, deg: f32, view: sf_camera::ViewChoice, camera: bool) -> (App, Entity, Entity, Entity) {
    let (mut app, player) = armed_with(|app| {
        if camera {
            app.add_plugins(SfCameraPlugin::<Statics>::default());
        }
    });
    let sheet = app.world().resource::<combat::PlayerCombat>().sheet.clone();
    app.insert_resource(rules(&[], sheet.as_ref()));
    dummy::systems::<Statics>(&mut app);
    for _ in 0..30 {
        app.update();
    }
    let feet = app.world().get::<ActionBody>(player).unwrap().loco.position;
    let (s, c) = deg.to_radians().sin_cos();
    let root = app.world_mut().spawn_empty().id();
    let d = dummy::spawn(&mut app.world_mut().commands(), 0, (feet.offset(Vec3::new(dist * s, 0.0, dist * c)), std::f32::consts::PI), root);
    let mut cam = PlayerCamera::new(player);
    cam.set_view(view);
    let cam = app.world_mut().spawn((cam, Transform::default())).id();
    app.world_mut().flush();
    hold_key(&mut app, KeyCode::KeyF, true);
    app.update();
    hold_key(&mut app, KeyCode::KeyF, false);
    for _ in 0..30 {
        app.update();
    }
    assert_eq!(stance(&app, player), (Stance::Drawn, false));
    (app, player, d, cam)
}

fn press_lock(app: &mut App) {
    let mut q = app.world_mut().query_filtered::<Entity, With<Action<sf_combat_bevy::LockOnAction>>>();
    let lock = q.single(app.world()).expect("one lock action");
    mock(app, lock, true);
    for _ in 0..3 {
        app.update();
    }
    app.world_mut().entity_mut(lock).insert(ActionMock::new(TriggerState::None, false, MockSpan::Manual));
    for _ in 0..3 {
        app.update();
    }
}

/// First person: a light attack with the dummy 20 deg off the view and 2.5 m away turns the body
/// onto it inside the attack's `Turn` window (light1: to `Max Attack`, 0.37 s, at 360 deg/s), and not after:
/// once the window has closed, neither the view swinging 60 deg away nor the dummy stepping to
/// 40 deg moves the body (no dragging). The lock key locks nothing in first person.
#[test]
fn first_person_light_attack_soft_aims_at_the_dummy_in_its_turn_window_only() {
    let (mut app, player, d, _) = first_person_arena(2.5, 20.0, sf_camera::ViewChoice::FirstPerson);
    press_lock(&mut app);
    assert_eq!(app.world().get::<ActionCharacter>(player).unwrap().state.lock, None, "no hard lock in first person");
    assert!(app.world().get::<sf_camera_bevy::LockOn>(player).is_none());
    let feet = |app: &App, e: Entity| app.world().get::<ActionBody>(e).unwrap().loco.position;
    let to = feet(&app, player).delta_f32(feet(&app, d));
    let bearing = to.x.atan2(to.z);
    assert!((bearing.to_degrees() - 20.0).abs() < 1.0, "the dummy stands 20 deg off the view: {}", bearing.to_degrees());
    let yaw = |app: &App| app.world().get::<ActionBody>(player).unwrap().loco.motion.yaw;
    assert!(yaw(&app).abs() < 0.02, "the body faces the view before the attack: {}", yaw(&app));

    let light1 = app.world().resource::<combat::PlayerCombat>().sheet.as_ref().unwrap().rule_key("light1");
    let attack = action(&mut app, PlayerAction::Button(ActionClass::Light));
    mock(&mut app, attack, true);
    let state = |app: &App| app.world().get::<ActionCharacter>(player).unwrap().state.clone();
    let (mut in_window, mut after) = (Vec::new(), Vec::new());
    let turn_end = window_secs("light1", true);
    let mut target = None;
    for _ in 0..90 {
        app.update();
        let s = state(&app);
        if s.mov != light1 {
            if in_window.is_empty() {
                continue;
            }
            break;
        }
        app.world_mut().entity_mut(attack).insert(ActionMock::new(TriggerState::None, false, MockSpan::Manual));
        let t = s.clock.elapsed.secs();
        target = app.world().get::<Combatant>(player).unwrap().fight.swing.as_ref().and_then(|s| s.aim).or(target);
        if t <= turn_end + 0.01 {
            in_window.push((t, yaw(&app)));
        } else {
            if after.is_empty() {
                // The window has closed: the player looks 60 deg away and the dummy steps to 40 deg.
                app.world_mut().get_mut::<sf_action_bevy::PlayerInput>(player).unwrap().sampler.set_view(sf_action::ViewDir { yaw: 60f32.to_radians(), pitch: 0.0 });
                let (s, c) = 40f32.to_radians().sin_cos();
                let at = feet(&app, player).offset(Vec3::new(2.5 * s, 0.0, 2.5 * c));
                app.world_mut().get_mut::<ActionBody>(d).unwrap().loco.position = at;
            }
            after.push((t, yaw(&app)));
        }
    }
    assert!(!in_window.is_empty() && after.len() > 5, "light1 played: {in_window:?} then {after:?}");
    assert_eq!(target, Some(sf_action::TargetId(app.world().get::<ActionCharacter>(d).unwrap().id.0)), "the dummy is the swing's soft target");
    let turned = in_window.last().unwrap().1;
    assert!((turned - bearing).abs() < 0.02, "on the dummy by the window's end: {turned:.3} vs {bearing:.3} ({in_window:?})");
    for &(t, y) in &after {
        assert!((y - turned).abs() < 1e-3, "turned after the window at {t:.3} s: {y:.3} vs {turned:.3}");
    }
}

/// A lock taken in third person breaks when the camera goes to first person (no hard lock there).
#[test]
fn switching_to_first_person_breaks_a_held_lock() {
    let (mut app, player, _, cam) = first_person_arena(3.0, 0.0, sf_camera::ViewChoice::ThirdPerson);
    press_lock(&mut app);
    assert!(app.world().get::<ActionCharacter>(player).unwrap().state.lock.is_some(), "locked in third person");
    app.world_mut().get_mut::<PlayerCamera>(cam).unwrap().set_view(sf_camera::ViewChoice::FirstPerson);
    for _ in 0..3 {
        app.update();
    }
    assert_eq!(app.world().get::<ActionCharacter>(player).unwrap().state.lock, None);
    assert_eq!(app.world().get::<sf_combat_bevy::LockOwner>(player).unwrap().last, Some(sf_combat::LockEvent::Broke(sf_camera::BreakReason::View)));
    assert!(app.world().get::<sf_camera_bevy::LockOn>(player).is_none());
}

/// Mouse look right by `rad_per_frame` on every frame from now (the camera's look action).
pub(crate) fn look_right(app: &mut App, rad_per_frame: f32) {
    let mut q = app.world_mut().query::<(Entity, &CameraAction)>();
    let look = q.iter(app.world()).find(|(_, t)| **t == CameraAction::Look).expect("camera look action").0;
    app.world_mut().entity_mut(look).insert(ActionMock::new(TriggerState::Fired, Vec2::new(rad_per_frame, 0.0), MockSpan::Manual));
}

/// One frame of a move: action clock, view (camera look) yaw, the view the commands carry, body yaw.
#[derive(Clone, Copy, Debug)]
struct LookSample {
    t: f32,
    view: f32,
    command: f32,
    body: f32,
}

impl LookSample {
    /// The view's yaw off the body's, degrees.
    fn off(&self) -> f32 {
        sf_camera::wrap_angle(self.view - self.body).to_degrees()
    }
}

/// Starts `rule` with `start` and, with the mouse turning right ~2.9 deg a frame, samples every
/// frame of it (the dummy 6 m ahead: out of soft-aim reach).
fn turn_through(view: sf_camera::ViewChoice, start: impl FnOnce(&mut App, Entity), rule: &str) -> Vec<LookSample> {
    turn_through_tail(view, start, rule, 0).0
}

/// [`turn_through`], then `tail` more frames once the move is over (their `t` counts on from its last).
fn turn_through_tail(view: sf_camera::ViewChoice, start: impl FnOnce(&mut App, Entity), rule: &str, tail: usize) -> (Vec<LookSample>, Vec<LookSample>) {
    let (mut app, player, _, cam) = arena(6.0, 0.0, view, true);
    let key = app.world().resource::<combat::PlayerCombat>().sheet.as_ref().unwrap().rule_key(rule);
    start(&mut app, player);
    look_right(&mut app, 0.05);
    let (mut samples, mut after) = (Vec::new(), Vec::new());
    for _ in 0..120 + tail {
        app.update();
        let c = app.world().get::<ActionCharacter>(player).unwrap();
        let ended = c.state.mov != key;
        if ended && samples.is_empty() {
            continue;
        }
        if ended && after.len() >= tail {
            break;
        }
        let command = c.command.view.yaw;
        let t = if ended { samples.last().map_or(0.0, |s: &LookSample| s.t) + f32::from(u16::try_from(after.len() + 1).unwrap_or(u16::MAX)) / 60.0 } else { c.state.clock.elapsed.secs() };
        let body = app.world().get::<ActionBody>(player).unwrap().loco.motion.yaw;
        let view = app.world().get::<PlayerCamera>(cam).unwrap().look().yaw;
        let s = LookSample { t, view, command, body };
        if ended { after.push(s) } else { samples.push(s) }
    }
    assert!(samples.len() > 10, "{rule} played: {samples:?}");
    (samples, after)
}

/// The move time (s) `rule`'s first window of `class` opens at, or the move's end: its sheet time through
/// its per-phase warp (cooked Morrowind swings author clip seconds).
fn window_secs(rule: &str, turn: bool) -> f32 {
    use sf_combat::{At, WindowDef};
    let def = mw_combat::parse_sheet(&mw_combat::SWORD_1H).unwrap();
    let m = &def.moves[rule];
    let warp = sf_action::TimeWarp::from_phases(&m.phases, m.rate).unwrap();
    let t = m
        .windows
        .iter()
        .find_map(|w| match w {
            WindowDef::Turn(_, _, At::Secs(e)) if turn => Some(*e),
            WindowDef::Cancel(c, s, _) if !turn && c.contains(&ActionClass::Move) => Some(*s),
            _ => None,
        })
        .unwrap();
    warp.move_at(t)
}

fn press_light(app: &mut App, _: Entity) {
    let attack = action(app, PlayerAction::Button(ActionClass::Light));
    mock(app, attack, true);
    app.update();
    app.world_mut().entity_mut(attack).insert(ActionMock::new(TriggerState::None, false, MockSpan::Manual));
}

/// C4b: in first person a light attack holds the view within its `look` yaw (45 deg) of the body
/// while committed, whatever the mouse does, and the commands carry that held view; once
/// `Cancel(Move)` opens (light1: at its end, 0.92 s) the limits ease out and the view turns on freely.
#[test]
fn first_person_light_attack_holds_the_view_near_the_body_until_cancel_move() {
    let (mut samples, after) = turn_through_tail(sf_camera::ViewChoice::FirstPerson, press_light, "light1", 30);
    let cancel_move = window_secs("light1", false);
    let limit = 45.0;
    let committed: Vec<_> = samples.iter().filter(|s| s.t < cancel_move).collect();
    assert!(committed.len() > 20, "{samples:?}");
    for s in &committed {
        assert!(s.off().abs() <= limit + 0.01, "the view left the limits at {:.3} s: {:.2} deg ({samples:?})", s.t, s.off());
    }
    let held = committed.iter().map(|s| s.off().abs()).fold(0.0, f32::max);
    assert!(held > limit - 0.5, "the mouse pushed the view to the limit: {held:.2} deg");
    // The commands carry the view the player has (this frame's tick samples this frame's look).
    for s in &samples {
        assert!((s.command - s.view).abs() < 1e-5, "Command.view is the held look: {s:?}");
    }
    samples.extend(after);
    let free = samples.iter().filter(|s| s.t > cancel_move + 0.15).map(|s| s.off().abs()).fold(0.0, f32::max);
    assert!(free > limit + 10.0, "released after Cancel(Move): {free:.1} deg ({samples:?})");
}

/// Third person never limits the look: the same attack and mouse turn leave the body behind.
#[test]
fn third_person_attacks_never_limit_the_look() {
    let samples = turn_through(sf_camera::ViewChoice::ThirdPerson, press_light, "light1");
    let off = samples.iter().filter(|s| s.t < window_secs("light1", false)).map(|s| s.off().abs()).fold(0.0, f32::max);
    assert!(off > 60.0, "third person turned freely while committed: {off:.1} deg ({samples:?})");
}

/// A move without `look` (the roll) leaves the first-person view free.
#[test]
fn a_move_without_look_limits_leaves_the_first_person_view_free() {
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
    let roll = |app: &mut App, _: Entity| {
        app.add_systems(FixedUpdate, press_dodge.in_set(ActionSystems::Command));
    };
    let samples = turn_through(sf_camera::ViewChoice::FirstPerson, roll, "roll");
    let off = samples.iter().map(|s| s.off().abs()).fold(0.0, f32::max);
    // Past an attack's 45 deg limit (the roll is short: 19 frames of mouse at 0.05 rad).
    assert!(off > 50.0, "free look through the roll: {off:.1} deg ({samples:?})");
}

/// `AN34b`: a Morrowind melee section clip carries its accents (params named by group and section,
/// `Max Attack` and `Hit` in clip seconds from its `Start`); a library clip without attack keys,
/// and a section that has no accent nodes (a bow's `shoot`), carry none.
#[test]
fn attack_accents_come_from_a_morrowind_melee_section_clip_only() {
    use mw_anim::events::{ATTACK_CHARGE, ATTACK_HIT};
    use crate::avatar::accent_of;
    use mw_combat::accent::AccentKeys;
    use mw_graphs::names::accent_param;
    use sf_anim::{ClipRules, CookSettings, Event, cook_clip, fixtures};
    let skeleton = fixtures::biped();
    let cooked = |name: &str, payload: &str, keys: bool| {
        let mut src = fixtures::gait(&skeleton, name, 1.0, 0.0, 0.1, 0.6, &[("thigh_l", "foot_l", 0.0)]);
        if keys {
            let mut charge = Event::window(0.125, 0.375, ATTACK_CHARGE);
            charge.payload = payload.into();
            let mut hit = Event::point(0.625, ATTACK_HIT);
            hit.payload = payload.into();
            src.events = vec![charge, hit];
        }
        cook_clip(&skeleton, &src, &ClipRules::default(), &CookSettings::default()).expect("cooks")
    };
    let (params, keys) = accent_of(&cooked("WeaponOneHand", "slash", true)).expect("a slash has accents");
    assert_eq!(params, [accent_param("WeaponOneHand", "slash", "antic"), accent_param("WeaponOneHand", "slash", "over")]);
    assert_eq!(params[0], "accent.weapononehand.slash.antic");
    assert_eq!(keys, AccentKeys { max_attack: 0.375, hit: 0.625 });
    // `mw_graphs` names its cooks by reference.
    assert!(accent_of(&cooked("WeaponOneHand@slash.strike", "slash", true)).is_some());
    assert!(accent_of(&cooked("Sword_Light_A", "", false)).is_none());
    assert!(accent_of(&cooked("BowAndArrow", "shoot", true)).is_none());
}

/// C4: the sheet cooks its Morrowind swings at load from the baked clips' own keys (a mod's set may move them):
/// light1's strike clip keyed later than the male set moves its hit window, its follow clip's length its end;
/// a strike clip without keys (a library swing) keeps the authored windows; every attack still compiles.
#[test]
fn the_sheet_cooks_its_swings_from_the_clips_keys() {
    let clips = keyed_clips();
    let keys = combat::strike_keys(&clips, "attack.sword_1h.slash").expect("keyed strike");
    assert_eq!((keys.min_attack, keys.max_attack, keys.min_hit, keys.hit), (0.4, 0.6, Some(0.7), 1.0));
    assert_eq!(keys.follow(mw_combat::windows::FollowSize::Small), (1.0, 1.5));
    assert!(combat::strike_keys(&clips, "attack.sword_1h.chop").is_none(), "a library swing has no keys");
    // Lengths for the slots the fixture lacks; the slots it has use their clips.
    let len = |s: &str| clips.slots.iter().find(|c| c.slot == s).map_or_else(|| slot_len(s), |c| Some(c.clip.duration));
    let mut def = mw_combat::parse_sheet(&mw_combat::SWORD_1H).unwrap();
    let authored = def.clone();
    let p = mw_combat::windows::WindowParams::default();
    let cooked = mw_combat::windows::cook_sheet(&mut def, &|s| combat::strike_keys(&clips, s), &p);
    assert_eq!(cooked, ["heavy2", "light1"], "the slash moves cook; chop and thrust keep their authored times");
    let hit = |d: &sf_combat::SheetDef, m: &str| mw_combat::windows::hit_window(&d.moves[m].hits[0]);
    assert_eq!(hit(&def, "light1"), (0.7, Some(1.0 + p.hit_tail_s)));
    assert_eq!(def.moves["light3"], authored.moves["light3"]);
    let sheet = sf_combat::compile(&def, &len).expect("compiles");
    let spec = &sheet.moves.moves[&sheet.rule_key("light1")];
    let warp = sf_action::TimeWarp::from_phases(&def.moves["light1"].phases, 1.0).unwrap();
    assert_eq!(spec.length, sf_action::ClockTime::from_secs(warp.move_at(1.5)), "strike 1.0 + follow 0.5 clip s");
    // `load_sheet` does the same on the real clips.
    let loaded = combat::load_sheet(&clips).expect("loads");
    let light1 = &loaded.moves.moves[&loaded.rule_key("light1")];
    assert_eq!((light1.hits[0].start, light1.hits[0].end), (spec.hits[0].start, spec.hits[0].end));
}

/// C-G: the feel gate's live settings re-cook the sheet in play: the raw clip source plays light1 at the clips' own
/// speed (1.5 s: strike 1.0 + follow 0.5) in the player's rules and `CombatData`, retimed brings AN34's length back; a
/// cook tunable (the step-in max) reaches the sword's `Step` window; the hit feel switch and the accent params follow.
#[test]
fn the_combat_tuning_re_cooks_the_sheet_in_play() {
    let clips = keyed_clips();
    let sheet = combat::load_sheet(&clips).expect("loads");
    let (mut app, _) = app_setup(60, &mw_controls_bevy::keymap(), |app| {
        combat::add(app, Some(sheet.clone()), &clips);
        app.init_resource::<avatar::AvatarSlots>();
    });
    app.insert_resource(rules(&clips.slots, Some(&sheet)));
    app.update();
    let light1 = |app: &App| {
        let data = app.world().resource::<sf_combat_bevy::CombatData>();
        let sheet = app.world().resource::<combat::PlayerCombat>().sheet.clone().expect("a sheet");
        let key = sheet.rule_key("light1");
        let rules = &app.world().resource::<ActionRules>().rules;
        let warp = match rules.get(key).expect("light1 is a player rule").rule.owner {
            sf_action::Owner::Clip { warp, .. } => warp,
            o => panic!("{o:?}"),
        };
        let live = data.movesets.spec(sheet.key, key).expect("the sheet's moveset").length;
        (sheet.moves.moves[&key].length, live, (warp.move_at(1.5) - 1.5).abs() < 1e-5)
    };
    let retimed = light1(&app);
    assert!(!retimed.2, "AN34 retimes light1 by phase");
    assert_eq!(retimed.0, retimed.1);

    app.world_mut().resource_mut::<combat::CombatTuning>().source = combat::ClipSource::Raw;
    app.update();
    let raw = light1(&app);
    assert_eq!(raw.0, sf_action::ClockTime::from_secs(1.5), "the clips' own speed");
    assert_eq!(raw.1, raw.0, "CombatData plays the re-cooked sheet");
    assert!(raw.2, "clip time is move time");

    app.world_mut().resource_mut::<combat::CombatTuning>().source = combat::ClipSource::Retimed;
    app.update();
    assert_eq!(light1(&app), retimed);

    let mut tuning = *app.world().resource::<combat::CombatTuning>();
    tuning.windows.step.0 = 0.5;
    tuning.hit_feel = false;
    tuning.accent.antic = 0.0;
    *app.world_mut().resource_mut::<combat::CombatTuning>() = tuning;
    app.update();
    let sheet = app.world().resource::<combat::PlayerCombat>().sheet.clone().unwrap();
    let step = sheet.slots.iter().find(|(s, _)| s == "attack.sword_1h.slash").unwrap().1.windows.iter().find_map(|w| match w.kind {
        sf_action::WindowKind::Step { max_cm, .. } => Some(max_cm),
        _ => None,
    });
    assert_eq!(step, Some(50), "the step-in max, cm");
    assert!(!app.world().resource::<sf_combat_bevy::HitFeelSettings>().enabled);
    assert!(app.world().resource::<avatar::AvatarSlots>().accent_params.antic.abs() < 1e-6);
}

/// The swings' keyed clips: light1's slash keyed later than the male set (Min Attack 0.4, Max Attack 0.6, Min Hit
/// 0.7, Hit 1.0; small follow 0.5 s), a chop without keys (a library swing).
fn keyed_clips() -> PlayerClips {
    use mw_anim::events::{ATTACK_CHARGE, ATTACK_HIT, ATTACK_MIN_HIT};
    use sf_anim::{ClipRules, CookSettings, Event, cook_clip, fixtures};
    use std::sync::Arc;
    let skeleton = fixtures::biped();
    let clip = |name: &str, len: f32, keys: Option<(f32, f32, f32, f32)>| {
        let mut src = fixtures::gait(&skeleton, name, len, 0.0, 0.1, 0.6, &[("thigh_l", "foot_l", 0.0)]);
        if let Some((min_attack, max_attack, min_hit, hit)) = keys {
            let payload = name.split_once('@').map_or("", |(_, s)| s.split('.').next().unwrap_or(""));
            let mut events = vec![Event::window(min_attack, max_attack, ATTACK_CHARGE), Event::point(min_hit, ATTACK_MIN_HIT), Event::point(hit, ATTACK_HIT)];
            for e in &mut events {
                e.payload = payload.into();
            }
            src.events = events;
        }
        Arc::new(cook_clip(&skeleton, &src, &ClipRules::default(), &CookSettings::default()).expect("cooks"))
    };
    let slot = |slot: &str, clip: Arc<Clip>| SlotClip { slot: slot.into(), clip };
    PlayerClips {
        slots: vec![
            // Later than the male slash (0.333 / 0.467 / 0.600 / 0.800): Min Hit 0.7, Hit 1.0, follow 0.5.
            slot("attack.sword_1h.slash", clip("WeaponOneHand@slash.strike", 1.0, Some((0.4, 0.6, 0.7, 1.0)))),
            slot("attack.sword_1h.slash.small", clip("WeaponOneHand@slash.small", 0.5, None)),
            // No keys: the authored chop stands.
            slot("attack.sword_1h.chop", clip("Sword_Light_A", 0.8, None)),
            slot("attack.sword_1h.chop.small", clip("WeaponOneHand@chop.small", 0.333, None)),
        ],
        skeleton: None,
        ..PlayerClips::default()
    }
}

/// Collected [`sf_combat_bevy::ItemUse`]s (C32).
#[derive(Resource, Default)]
struct Uses(Vec<sf_combat_bevy::ItemUse>, Vec<combat::PlayerItemUse>);

fn collect_uses(mut uses: MessageReader<sf_combat_bevy::ItemUse>, mut player: MessageReader<combat::PlayerItemUse>, mut out: ResMut<Uses>) {
    out.0.extend(uses.read().copied());
    out.1.extend(player.read().copied());
}


/// C32 (combat.md "Consumables mid-fight"): without a ready quick item the use-item press does nothing
/// (`Item` withheld); with one, sheathed too, it starts the sheet's drink, which sends one `ItemUse` for
/// the player (spent and applied at the sip) and ends in locomotion; F is ignored meanwhile.
#[test]
fn a_ready_quick_item_drinks_and_sends_one_item_use() {
    use crate::combat::QuickItem;
    let (mut app, player) = armed_with(|app| {
        app.init_resource::<Uses>().add_systems(Update, collect_uses);
    });
    let sheet = app.world().resource::<combat::PlayerCombat>().sheet.clone();
    app.insert_resource(rules(&[], sheet.as_ref()));
    let drink = sheet.as_ref().unwrap().rule_key("use");
    for _ in 0..30 {
        app.update();
    }
    let withheld = |app: &App| app.world().get::<Combatant>(player).unwrap().withheld.contains(ActionClass::Item);
    let mov = |app: &App| app.world().get::<ActionCharacter>(player).unwrap().state.mov;
    assert!(withheld(&app), "no quick item: Item withheld");
    let item = action(&mut app, PlayerAction::Button(ActionClass::Item));
    mock(&mut app, item, true);
    for _ in 0..6 {
        app.update();
        assert_ne!(mov(&app), drink, "a press without a quick item drank");
    }
    app.world_mut().entity_mut(item).insert(ActionMock::new(TriggerState::None, false, MockSpan::Manual));
    app.update();
    app.world_mut().entity_mut(player).insert(QuickItem { ready: true });
    app.update();
    assert!(!withheld(&app), "a ready quick item lets Item through");
    mock(&mut app, item, true);
    let mut started = false;
    for _ in 0..6 {
        app.update();
        started |= mov(&app) == drink;
    }
    app.world_mut().entity_mut(item).insert(ActionMock::new(TriggerState::None, false, MockSpan::Manual));
    assert!(started, "the press drinks");
    // F mid-drink is ignored (the drink holds the upper-body slot).
    for down in [true, true, false, false] {
        hold_key(&mut app, KeyCode::KeyF, down);
        app.update();
    }
    assert_eq!(mov(&app), drink, "still drinking");
    assert_eq!(*app.world().get::<Stance>(player).unwrap(), Stance::Sheathed, "F drew mid-drink");
    for _ in 0..120 {
        app.update();
    }
    assert_ne!(mov(&app), drink, "the drink ended");
    let uses = app.world().resource::<Uses>();
    assert_eq!(uses.0, vec![sf_combat_bevy::ItemUse { who: player, spend: true, apply: true }]);
    assert_eq!(uses.1, vec![combat::PlayerItemUse::Used { spend: true, apply: true }]);
}

#[derive(Resource, Default)]
struct Cues(Vec<sf_combat_bevy::CastMoment>, usize);

fn collect_cues(mut cues: MessageReader<sf_combat_bevy::CastCue>, mut next: MessageReader<combat::NextSpell>, mut out: ResMut<Cues>) {
    out.1 += next.read().count();
    out.0.extend(cues.read().map(|c| c.at));
}

/// A5b (effects-adapter.md): the bound cast key does nothing without a readied spell; with one, sheathed too, it
/// plays the move of the way the spell leaves the hand, whose cues reach the spell host; the next-spell key asks.
#[test]
fn the_cast_key_plays_the_readied_spells_move() {
    use crate::combat::ReadiedCast;
    use sf_combat_bevy::CastMoment::{Release, Start};
    let (mut app, player) = armed_with(|app| {
        app.init_resource::<Cues>().add_systems(Update, collect_cues);
    });
    let sheet = app.world().resource::<combat::PlayerCombat>().sheet.clone();
    app.insert_resource(rules(&[], sheet.as_ref()));
    for _ in 0..30 {
        app.update();
    }
    let tap = |app: &mut App, key| {
        for down in [true, true, false, false] {
            hold_key(app, key, down);
            app.update();
        }
    };
    tap(&mut app, KeyCode::KeyX);
    assert!(app.world().resource::<Cues>().0.is_empty(), "nothing readied: no cast");
    for (variant, mov) in [("self", "cast_self"), ("touch", "cast_touch"), ("target", "cast_target")] {
        app.world_mut().entity_mut(player).insert(ReadiedCast { variant: Some(sf_action::TagId::of(variant)) });
        app.update();
        tap(&mut app, KeyCode::KeyX);
        let playing = app.world().get::<ActionCharacter>(player).unwrap().state.mov;
        assert_eq!(playing, sheet.as_ref().unwrap().rule_key(mov), "{variant}");
        for _ in 0..180 {
            app.update();
        }
        assert_eq!(std::mem::take(&mut app.world_mut().resource_mut::<Cues>().0), [Start, Release], "{variant}");
    }
    assert_eq!(app.world().resource::<Cues>().1, 0);
    tap(&mut app, KeyCode::KeyZ);
    assert_eq!(app.world().resource::<Cues>().1, 1, "Z asks for the next spell, once a press");
}

/// BG-126: the combat plugin registers every combat tunable and reads them from the store: a
/// console set of `combat.poise.per_mv` reaches the movesets' poise numbers, one of the cook's
/// (`mw.combat.clips.step.max_m`) the cook params, with no test level in the app.
#[test]
fn combat_tunables_are_registered_and_read_by_the_plugin() {
    use sf_console_bevy::sf_tunables_bevy::{SetBy, Tunables, Value};
    let (mut app, _) = armed();
    {
        let t = app.world().resource::<Tunables>();
        for def in combat::SF_COMBAT_TUNABLES.iter().chain(combat::MW_COMBAT_TUNABLES) {
            assert!(t.id(def.name()).is_some(), "{} registered by the plugin", def.name());
        }
    }
    {
        let mut t = app.world_mut().resource_mut::<Tunables>();
        let per_mv = t.id("combat.poise.per_mv").unwrap();
        t.set_by(per_mv, Value::Float(33.0), SetBy::Console).unwrap();
        let step = t.id("mw.combat.clips.step.max_m").unwrap();
        t.set_by(step, Value::Float(0.5), SetBy::Console).unwrap();
    }
    app.update();
    let tuning = *app.world().resource::<combat::CombatTuning>();
    assert!((tuning.poise.per_mv - 33.0).abs() < 1e-6);
    assert!((tuning.windows.step.0 - 0.5).abs() < 1e-6);
    let data = app.world().resource::<sf_combat_bevy::CombatData>();
    assert!((data.movesets.poise.per_mv - 33.0).abs() < 1e-6, "the movesets follow the store");
}
