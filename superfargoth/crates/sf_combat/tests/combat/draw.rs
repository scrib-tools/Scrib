//! Draw, hold, loose (combat-delivery.md "Ranged sheet") on a made-up launcher: the strength a release latches, what
//! cancels a draw, and what a shot does where it lands.

use super::*;
use sf_combat::{IncludeDef, Shot, ShotContact, SheetDef};

/// The draw reads 30 ticks to its least and 60 to its full; the shot leaves in the loose's sixth tick.
const TWANGER: &str = r#"moves: {
        "draw": (
            category: Attack, classes: [Heavy], from: [Any], rank: 50,
            slots: ["shoot.test.draw", "shoot.test.hold"], draw: (min: 0.5, full: 1.0, loose: "loose"), move_scale: 0.5, layer: Upper,
            windows: [Accept([Dodge], 0.0, End), Cancel([Dodge], 0.0, End)],
        ),
        "loose": (
            category: Attack, classes: [], slots: ["shoot.test.loose"], move_scale: 0.5, layer: Upper,
            hits: [(source: Shot, window: (0.1, End), mv: 1.0, stamina: 7.0, kind: "twang", tier: Small, stop: 0.05)],
        ),"#;

fn world_with(moves: &str) -> World {
    let sheet = use_sheet_with(moves).expect("the twanger loads");
    assert!(sheet.warnings.is_empty(), "{:?}", sheet.warnings);
    let mut w = World::with_sheet(Box::new(StandardRules::default()), &sheet);
    w.spawn(Vec3::ZERO, 0.0);
    w.spawn(Vec3::new(0.0, 0.0, 5.0), std::f32::consts::PI);
    w.settle();
    w
}

fn held(c: ActionClass) -> Command {
    let mut cmd = Command::default();
    cmd.buttons.held.insert(c);
    cmd
}

/// The button of `c` goes up.
fn let_go(c: ActionClass) -> Command {
    let mut cmd = Command::default();
    cmd.buttons.released.insert(c);
    cmd
}

/// Draws for `ticks` and lets go; the shots that left, `(ticks after the release, strength)`.
fn shoot(w: &mut World, ticks: u32) -> Vec<(u32, f32)> {
    w.press(ActionClass::Heavy);
    assert!(w.started(0, w.key("draw")));
    for _ in 1..ticks {
        w.run(&[held(ActionClass::Heavy)]);
        assert_eq!(w.actors[0].state.mov, w.key("draw"), "held, the draw goes on");
    }
    w.run(&[let_go(ActionClass::Heavy)]);
    let let_go = w.tick;
    w.until_loco(0, 100);
    let shot = |(t, e): &(Tick, CombatEvent)| match *e {
        CombatEvent::ShotReleased { who, mov, hit, strength } => {
            assert_eq!((who, mov, hit), (w.actors[0].fighter.id, w.key("loose"), 0));
            Some((t.0 - let_go.0, strength))
        }
        _ => None,
    };
    w.log.iter().filter_map(shot).collect()
}

#[test]
fn the_strength_is_how_long_it_was_held_past_the_least_draw() {
    for (ticks, want) in [(30, 0.0), (45, 0.5), (60, 1.0), (200, 1.0)] {
        assert_eq!(shoot(&mut world_with(TWANGER), ticks), [(5, want)], "{ticks} ticks");
    }
}

#[test]
fn a_floor_is_the_strength_of_the_least_draw() {
    let floored = TWANGER.replace("full: 1.0", "full: 1.0, floor: 0.5");
    for (ticks, want) in [(30, 0.5), (45, 0.75), (60, 1.0)] {
        assert_eq!(shoot(&mut world_with(&floored), ticks), [(5, want)], "{ticks} ticks");
    }
    assert_eq!(shoot(&mut world_with(&floored), 29), [], "no floor below the least draw");
}

#[test]
fn let_go_before_the_least_draw_nothing_leaves_and_nothing_is_paid() {
    for ticks in [1, 5, 29] {
        let mut w = world_with(TWANGER);
        let before = w.actors[0].fighter.vitals.stamina.cur;
        assert_eq!(shoot(&mut w, ticks), [], "{ticks} ticks");
        assert_eq!(w.actors[0].fighter.vitals.stamina.cur, before);
    }
}

#[test]
fn a_launcher_with_one_draw_length_always_shoots_at_full_strength() {
    let click = TWANGER.replace("full: 1.0", "full: 0.5");
    assert_eq!(shoot(&mut world_with(&click), 30), [(5, 1.0)]);
    assert_eq!(shoot(&mut world_with(&click), 29), []);
}

#[test]
fn a_press_let_go_within_the_tick_draws_nothing_and_a_dodge_ends_a_draw() {
    let mut w = world_with(TWANGER);
    let mut tap = Command::default();
    tap.buttons.pressed.insert(ActionClass::Heavy);
    tap.buttons.released.insert(ActionClass::Heavy);
    w.run(&[tap]);
    assert_ne!(w.actors[0].state.mov, w.key("draw"), "the sheet's plain heavy takes the tap");
    w.until_loco(0, 200);
    w.press(ActionClass::Heavy);
    for _ in 0..40 {
        w.run(&[held(ActionClass::Heavy)]);
    }
    let mut dodge = press(ActionClass::Dodge);
    dodge.buttons.held.insert(ActionClass::Heavy);
    w.run(&[dodge]);
    assert_ne!(w.actors[0].state.mov, w.key("draw"));
    w.until_loco(0, 200);
    assert!(!w.log.iter().any(|(_, e)| matches!(e, CombatEvent::ShotReleased { .. })), "{:?}", w.log);
}

/// The button is gone and nobody let it go (a menu took the controls, a save was loaded): the draw is dropped, at any length.
#[test]
fn a_draw_whose_button_is_gone_without_a_release_is_dropped() {
    for loaded in [false, true] {
        for ticks in [5, 40, 90] {
            let mut w = world_with(TWANGER);
            let before = w.actors[0].fighter.vitals.stamina.cur;
            w.press(ActionClass::Heavy);
            for _ in 1..ticks {
                w.run(&[held(ActionClass::Heavy)]);
            }
            assert_eq!(w.actors[0].state.mov, w.key("draw"));
            if loaded {
                // A save keeps the action state, not the fight.
                w.actors[0].fight = FightState::default();
            }
            w.idle();
            assert_ne!(w.actors[0].state.mov, w.key("loose"), "{ticks} ticks, loaded {loaded}");
            w.until_loco(0, 100);
            assert!(!w.log.iter().any(|(_, e)| matches!(e, CombatEvent::ShotReleased { .. })), "{:?}", w.log);
            assert_eq!(w.actors[0].fighter.vitals.stamina.cur, before);
        }
    }
}

/// A loose whose draw left no record of how long it was held is the least one.
#[test]
fn a_draw_nobody_timed_is_never_a_full_one() {
    let mut w = world_with(&TWANGER.replace("full: 1.0", "full: 1.0, floor: 0.25"));
    w.press(ActionClass::Heavy);
    for _ in 1..90 {
        w.run(&[held(ActionClass::Heavy)]);
    }
    w.actors[0].fight = FightState::default();
    w.run(&[let_go(ActionClass::Heavy)]);
    w.until_loco(0, 100);
    let shots: Vec<f32> = w.log.iter().filter_map(|(_, e)| if let CombatEvent::ShotReleased { strength, .. } = e { Some(*strength) } else { None }).collect();
    assert_eq!(shots, [0.25]);
}

/// The [`TWANGER`] whose click is enough, at one strength.
fn clicker() -> String {
    TWANGER.replace("full: 1.0", "full: 0.5, commit: true")
}

/// The ticks after the press at which a shot left.
fn shots_after(w: &World, press: Tick) -> Vec<u32> {
    w.log.iter().filter(|(_, e)| matches!(e, CombatEvent::ShotReleased { .. })).map(|(t, _)| t.0 - press.0).collect()
}

#[test]
fn a_click_on_a_committed_draw_shoots_once_at_the_least_draw() {
    // Down for `ticks`: 0 is up again within the press's own tick. The shot is where a release at the least draw has it.
    for ticks in [0, 1, 5, 29, 30] {
        let mut w = world_with(&clicker());
        let mut down = press(ActionClass::Heavy);
        if ticks == 0 {
            down = let_go(ActionClass::Heavy);
            down.buttons.pressed.insert(ActionClass::Heavy);
        }
        w.run(&[down]);
        let start = w.tick;
        assert!(w.started(0, w.key("draw")), "{ticks} ticks");
        for _ in 1..ticks {
            w.run(&[held(ActionClass::Heavy)]);
        }
        if ticks > 0 {
            w.run(&[let_go(ActionClass::Heavy)]);
        }
        w.until_loco(0, 200);
        assert_eq!(shots_after(&w, start), [35], "{ticks} ticks");
    }
}

#[test]
fn a_committed_draw_still_held_aims_until_let_go_or_until_its_button_is_lost() {
    let mut w = world_with(&clicker());
    assert_eq!(shoot(&mut w, 200), [(5, 1.0)]);
    // A press during a click's draw holds it again.
    let mut w = world_with(&clicker());
    w.press(ActionClass::Heavy);
    w.run(&[let_go(ActionClass::Heavy)]);
    w.press(ActionClass::Heavy);
    for _ in 0..60 {
        w.run(&[held(ActionClass::Heavy)]);
    }
    assert_eq!(w.actors[0].state.mov, w.key("draw"));
    w.run(&[let_go(ActionClass::Heavy)]);
    assert_eq!(w.actors[0].state.mov, w.key("loose"));
    // A menu takes the button, a save is loaded: no shot. The save forgets a click too.
    for (ticks, loaded, clicked) in [(5, false, false), (90, false, false), (5, true, false), (90, true, false), (5, true, true)] {
        let mut w = world_with(&clicker());
        let before = w.actors[0].fighter.vitals.stamina.cur;
        w.press(ActionClass::Heavy);
        for _ in 1..ticks {
            w.run(&[held(ActionClass::Heavy)]);
        }
        if clicked {
            w.run(&[let_go(ActionClass::Heavy)]);
        }
        assert_eq!(w.actors[0].state.mov, w.key("draw"));
        if loaded {
            w.actors[0].fight = FightState::default();
            w.actors[0].state = ron::from_str(&ron::to_string(&w.actors[0].state).unwrap()).unwrap();
        }
        w.idle();
        assert_ne!(w.actors[0].state.mov, w.key("loose"));
        w.until_loco(0, 100);
        assert!(shots_after(&w, Tick(0)).is_empty(), "{ticks} ticks, loaded {loaded}, clicked {clicked}");
        assert_eq!(w.actors[0].fighter.vitals.stamina.cur, before);
    }
}

/// Another of the draw's buttons that went up before it, or beside the one that holds it, lets nothing go.
#[test]
fn an_old_click_of_the_other_button_is_no_letting_go_of_a_committed_draw() {
    let sheet = clicker().replace("classes: [Heavy]", "classes: [Light, Heavy]");
    for before in [true, false] {
        for (ticks, lost) in [(1, true), (5, true), (90, true), (90, false)] {
            let mut w = world_with(&sheet);
            if before {
                w.run(&[let_go(ActionClass::Light)]);
                w.idle();
            }
            w.press(ActionClass::Heavy);
            for i in 1..ticks {
                let mut cmd = held(ActionClass::Heavy);
                if !before && i == ticks / 2 {
                    cmd.buttons.released.insert(ActionClass::Light);
                }
                w.run(&[cmd]);
            }
            assert_eq!(w.actors[0].state.mov, w.key("draw"));
            if lost {
                w.idle();
            } else {
                w.run(&[let_go(ActionClass::Heavy)]);
            }
            w.until_loco(0, 200);
            assert_eq!(shots_after(&w, Tick(0)).len(), usize::from(!lost), "before {before}, {ticks} ticks, lost {lost}");
        }
    }
}

/// Loose 1 s; the reload outlasts it.
fn slow() -> String {
    clicker().replace("commit: true", "commit: true, reload: 2.0")
}

#[test]
fn a_reload_refuses_the_draws_classes_for_its_seconds_from_the_shot() {
    // Clicks every tick from the shot on; the first draw starts on the tick the reload is over.
    for (sheet, first) in [(slow(), 120), (slow().replace("reload: 2.0", "reload: 3.0"), 180)] {
        let mut w = world_with(&sheet);
        w.press(ActionClass::Heavy);
        while !matches!(w.log.last(), Some((_, CombatEvent::ShotReleased { .. }))) {
            w.run(&[let_go(ActionClass::Heavy)]);
        }
        let shot = w.tick;
        let share = |w: &World| w.actors[0].fight.reload(w.actors[0].fighter.moveset).map(sf_combat::Reload::share);
        assert!(share(&w).unwrap() < 0.01);
        while !w.started(0, w.key("draw")) {
            assert!(w.tick.0 - shot.0 < 400, "never ready");
            if w.tick.0 - shot.0 == first / 2 {
                assert!((share(&w).unwrap() - 0.5).abs() < 0.01);
            }
            w.press(ActionClass::Heavy);
        }
        assert_eq!(w.tick.0 - shot.0, first);
        assert_eq!(share(&w), None);
    }
}

#[test]
fn a_reload_runs_on_through_a_dodge_and_another_weapon() {
    let mut w = world_with(&slow());
    w.press(ActionClass::Heavy);
    while !matches!(w.log.last(), Some((_, CombatEvent::ShotReleased { .. }))) {
        w.run(&[let_go(ActionClass::Heavy)]);
    }
    let gate = |w: &World| gate(&*w.combat, &w.actors[0].fighter, &w.actors[0].fight);
    assert!(gate(&w).contains(ActionClass::Heavy) && !gate(&w).contains(ActionClass::Light), "only the draw's classes");
    for _ in 0..30 {
        w.press(ActionClass::Dodge);
        assert!(gate(&w).contains(ActionClass::Heavy));
    }
    // Another sheet in the hand is free; the first one's reload goes on meanwhile.
    let own = w.actors[0].fighter.moveset;
    w.actors[0].fighter.moveset = sf_action::MovesetKey::of("another");
    assert!(!gate(&w).contains(ActionClass::Heavy));
    for _ in 0..30 {
        w.idle();
    }
    w.actors[0].fighter.moveset = own;
    let left = w.actors[0].fight.reload(own).expect("still loading").left;
    assert_eq!(left, sf_action::ClockTime::from_ticks(120 - 1 - 60));
    // A load forgets it: a save keeps no fight.
    w.actors[0].fight = FightState::default();
    assert!(!gate(&w).contains(ActionClass::Heavy));
}

#[test]
fn a_shot_that_never_left_needs_no_reload() {
    let mut w = world_with(&slow());
    w.press(ActionClass::Heavy);
    w.run(&[let_go(ActionClass::Heavy)]);
    let mut dodge = press(ActionClass::Dodge);
    dodge.buttons.held.remove(ActionClass::Dodge);
    w.run(&[dodge]);
    w.until_loco(0, 200);
    assert!(shots_after(&w, Tick(0)).is_empty());
    assert!(w.actors[0].fight.reloads.is_empty());
}

#[test]
fn a_stagger_ends_a_draw_or_a_loose_before_its_shot() {
    for loose in [false, true] {
        let mut w = world_with(TWANGER);
        w.press(ActionClass::Heavy);
        for _ in 0..40 {
            w.run(&[held(ActionClass::Heavy)]);
        }
        if loose {
            w.run(&[let_go(ActionClass::Heavy)]);
            assert_eq!(w.actors[0].state.mov, w.key("loose"));
        }
        let from = w.actors[1].fighter.clone();
        w.shots.push(ShotContact { shot: shot(&w, &from, 10.0), defender: w.actors[0].fighter.id, point: Vec3::Y, direction: -Vec3::Z });
        let hold = if loose { Command::default() } else { held(ActionClass::Heavy) };
        w.run(&[hold]);
        w.run(&[hold]);
        assert!(!w.actors[0].state.mov.eq(&w.key("draw")) && !w.actors[0].state.mov.eq(&w.key("loose")), "staggered");
        w.until_loco(0, 200);
        assert!(!w.log.iter().any(|(_, e)| matches!(e, CombatEvent::ShotReleased { .. })), "{:?}", w.log);
    }
}

fn shot(w: &World, by: &Fighter, attack: f32) -> Shot {
    Shot::of(&w.movesets, by, false, (w.key("loose"), 0), 0.25, sf_combat::ShotPower::new(attack)).expect("the loose has a shot row")
}

/// The shot carries its own numbers: the shooter has no swing, stands behind the victim, is dead or gone.
#[test]
fn a_shot_lands_without_a_swing_and_freezes_only_its_victim() {
    for (dead, gone) in [(false, false), (true, false), (false, true)] {
        let mut w = world_with(TWANGER);
        let by = w.actors[0].fighter.clone();
        let before = w.actors[1].fighter.vitals.health.cur;
        // It flies along +X into someone facing -Z: from their right side, wherever the shooter stands by now.
        w.shots.push(ShotContact { shot: shot(&w, &by, 9.0), defender: w.actors[1].fighter.id, point: Vec3::new(0.0, 1.0, 5.0), direction: Vec3::X * 40.0 });
        if dead {
            w.actors[0].fighter.vitals.health.cur = 0.0;
        }
        if gone {
            w.actors.remove(0);
        }
        w.idle();
        let hits: Vec<_> = w.log.iter().filter_map(|(_, e)| if let CombatEvent::HitLanded { attacker, side, credit, kind, .. } = *e { Some((attacker, side, credit, kind)) } else { None }).collect();
        assert_eq!(hits.len(), 1, "{:?}", w.log);
        let (attacker, side, credit, kind) = hits[0];
        assert_eq!((attacker, credit, kind), (by.id, Some(by.id), TagId::of("twang")));
        assert!(matches!(side, Side::Left | Side::Right), "{side:?}");
        let victim = w.actors.last().unwrap();
        assert_eq!(before - victim.fighter.vitals.health.cur, 9.0, "the strength is already in its damage");
        assert!(victim.fight.hit_stop.is_some());
        if !gone {
            assert!(w.actors[0].fight.hit_stop.is_none(), "the shooter goes on");
        }
    }
}

#[test]
fn draw_load_checks() {
    for (from, to, why) in [
        ("loose: \"loose\"", "loose: \"nope\"", "unknown move 'nope'"),
        ("full: 1.0", "full: 0.4", "full >= min"),
        ("full: 1.0", "full: 1.0, floor: 1.5", "floor must be in"),
        ("full: 1.0", "full: 1.0, reload: -1.0", "reload must be"),
        ("classes: [], slots", "classes: [Heavy], slots", "only the release starts it"),
    ] {
        let err = use_sheet_with(&TWANGER.replace(from, to)).unwrap_err();
        assert!(err.iter().any(|e| e.message.contains(why)), "{to}: {err:?}");
    }
}

#[test]
fn a_sheet_takes_named_moves_and_reactions_from_another() {
    let sword = SheetDef::from_ron(SHEET).unwrap();
    let read = |n: &str| if n == "sword" { Ok(sword.clone()) } else { Err(format!("no sheet '{n}'")) };
    let name = sword.moves.keys().next().unwrap().clone();
    let bare = || {
        let mut d = sword.clone();
        d.id = "twanger".into();
        d.moves.clear();
        d.reactions.clear();
        d.guard_break = None;
        d
    };
    let include = |sheet: &str, moves: &[&str]| IncludeDef { sheet: sheet.into(), moves: moves.iter().map(|&m| m.to_owned()).collect(), reactions: true };
    let mut d = bare();
    d.include = vec![include("sword", &[&name])];
    assert!(load_def(&d).is_err(), "never resolved");
    d.resolve(&read).unwrap();
    assert_eq!((d.moves.len(), &d.moves[&name]), (1, &sword.moves[&name]), "the one named, as the other sheet has it");
    assert_eq!((&d.reactions, &d.guard_break), (&sword.reactions, &sword.guard_break));
    // Its own move of the name wins.
    let mut d = bare();
    let own = sf_combat::MoveDef { cost: 77.0, ..sword.moves[&name].clone() };
    d.moves.insert(name.clone(), own.clone());
    d.include = vec![include("sword", &[&name])];
    d.resolve(&read).unwrap();
    assert_eq!(d.moves[&name], own);
    for (inc, why) in [(include("nope", &[]), "no sheet 'nope'"), (include("sword", &["zorp"]), "no move 'zorp'")] {
        let mut d = bare();
        d.include = vec![inc];
        assert!(d.resolve(&read).unwrap_err().to_string().contains(why));
    }
    let mut d = bare();
    d.include = vec![include("self", &[])];
    let again = d.clone();
    assert!(d.resolve(&|_| Ok(again.clone())).unwrap_err().to_string().contains("circle"));
}

fn load_def(d: &SheetDef) -> Result<CompiledSheet, Vec<sf_combat::SheetError>> {
    sf_combat::compile(d, &clip_len)
}
