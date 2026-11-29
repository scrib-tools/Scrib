//! `AI14h`: the `ai.use <tag> [radius]` console verb ([`crate::use_verb`]) on the chair harness
//! ([`super::slot_use_tests`]: two chairs, A 2 m east and B 4 m west of home, on the flat room),
//! run through the console as the owner types it. Exact: the verb puts a script `UseNear` at the
//! NPC's spot on top and the slot host seats it; no slot of the tag, none in range, none its body
//! can play, a bad radius, no tag or no actor: an error line and the stack as it was. The
//! real-content proof (Eight Plates' seats are playable by every NPC body) is `mw_exterior_bevy`'s
//! `real_install_eight_plates_has_slots_npc_bodies_can_play` (`AI14c`).

use bevy_app::App;
use bevy_ecs::entity::Entity;
use bevy_math::Vec3;
use mw_ai::MorrowindPolicy;
use sf_ai::{DirectiveKind, DirectiveSource, DirectiveSpec, DirectiveStack, GameTime, SlotWant};
use sf_ai_bevy::{AiActor, AiDirectives, AiSelected};
use sf_anim_bevy::Animator;
use sf_console_bevy::sf_console::Level;
use sf_console_bevy::{ConsolePlugin, ConsoleSubmit, DevConsole};
use sf_controller_bevy::Mover;
use sf_ids::{ActorKey, GameInstant};
use sf_world::Location;

use super::drive_tests::{home, nav_ws, spawn_wanderer};
use super::slot_use_tests::{BED_LOOP, LOOP, asset, chair, chairs_app, held, run_until_seated, using};
use crate::directive_drive::DirectiveDrive;
use crate::use_verb::{COMMAND, USE_RADIUS_M};

/// The chair harness with the console and actor 1 selected.
fn app() -> App {
    chairs_app(&chair(), |app| {
        app.add_plugins(ConsolePlugin).insert_resource(AiSelected(Some(ActorKey(1))));
    })
}

/// Actor 1 at home + 1 m south, its body's one slot clip `seat_loop`, its stack only the record wander.
fn spawn(app: &mut App, seat_loop: &str) -> Entity {
    let e = spawn_wanderer(app, &nav_ws(), home().offset(Vec3::new(0.0, 0.0, 1.0)), 1, 8);
    let body = app.world_mut().spawn(Animator::new(asset(seat_loop))).id();
    app.world_mut().get_mut::<Mover>(e).unwrap().animator = Some(body);
    let now = GameTime::from(GameInstant::from_minutes(8 * 60));
    let mut stack = DirectiveStack::new(ActorKey(1), now);
    let wander = DirectiveKind::StayNear { home: Location::new(nav_ws(), home()), radius: 3.0 };
    stack.push(DirectiveSpec::new(wander, DirectiveSource::Record).repeating(), now, &MorrowindPolicy, &mut Vec::new());
    app.world_mut().resource_mut::<AiDirectives>().insert(stack);
    app.world_mut().entity_mut(e).insert((AiActor(ActorKey(1)), DirectiveDrive::default()));
    app.update();
    e
}

/// Runs one console line; the lines it logged, with their level.
fn run(app: &mut App, line: &str) -> Vec<(Level, String)> {
    let before = app.world().resource::<DevConsole>().log().lines().len();
    app.world_mut().write_message(ConsoleSubmit::exec(line));
    app.update();
    app.world().resource::<DevConsole>().log().lines().skip(before).map(|l| (l.level, l.text.clone())).collect()
}

fn stack(app: &App) -> &DirectiveStack {
    app.world().resource::<AiDirectives>().get(ActorKey(1)).unwrap()
}

#[test]
fn the_verb_pushes_a_script_use_near_and_the_npc_sits() {
    let mut app = app();
    let e = spawn(&mut app, LOOP);
    let lines = run(&mut app, &format!("{COMMAND} seat 10"));
    assert!(
        lines.iter().any(|(l, t)| *l == Level::Info && t.contains("uses `seat` within 10 m: 2 slot(s) it can use (2 found)")),
        "{lines:?}"
    );
    let top = stack(&app).serving().expect("the use serves").clone();
    assert_eq!(top.spec.source, DirectiveSource::Script);
    let DirectiveKind::UseNear { place, radius, want } = &top.spec.kind else { panic!("{:?}", top.spec.kind) };
    assert_eq!((*radius, want), (10.0, &SlotWant { all: vec!["seat".to_owned()] }));
    assert_eq!(place.worldspace, nav_ws());
    assert!(place.pos.delta_f32(home().offset(Vec3::new(0.0, 0.0, 1.0))).length() < 0.1, "not at the NPC's spot");
    run_until_seated(&mut app, &[e], 30).expect("the NPC never sat");
    assert!(using(&app, e).is_some() && held(&app, 1));
}

#[test]
fn without_a_radius_the_verb_uses_the_tunable() {
    let mut app = app();
    spawn(&mut app, LOOP);
    let lines = run(&mut app, &format!("{COMMAND} sit"));
    let want = format!("within {} m: 2 slot(s)", USE_RADIUS_M.default_value());
    assert!(lines.iter().any(|(l, t)| *l == Level::Info && t.contains(&want)), "{want}: {lines:?}");
}

/// No such tag, nothing in range, slots only another body could play, a bad radius, no tag: an
/// error line and the record wander still serving; no actor chosen says so.
#[test]
fn the_verb_refuses_without_a_slot_it_can_use_and_pushes_nothing() {
    for (seat_loop, line, says) in [
        (LOOP, format!("{COMMAND} bed 10"), "(0 found"),
        (LOOP, format!("{COMMAND} seat 1"), "(0 found"),
        (BED_LOOP, format!("{COMMAND} seat 10"), "(2 found, none whose own clips"),
        (LOOP, format!("{COMMAND} seat -2"), "a positive number"),
        (LOOP, COMMAND.to_owned(), "usage"),
    ] {
        let mut app = app();
        spawn(&mut app, seat_loop);
        let before = stack(&app).serving().map(|d| d.id);
        let lines = run(&mut app, &line);
        assert!(!lines.iter().any(|(l, _)| *l == Level::Info), "{line}: {lines:?}");
        assert!(lines.iter().any(|(l, t)| *l == Level::Error && t.contains(says)), "{line}: {lines:?}");
        assert_eq!((stack(&app).len(), stack(&app).serving().map(|d| d.id)), (1, before), "{line}: the stack changed");
    }
    let mut app = app();
    spawn(&mut app, LOOP);
    app.world_mut().resource_mut::<AiSelected>().0 = None;
    let lines = run(&mut app, &format!("{COMMAND} seat"));
    assert!(lines.iter().any(|(l, t)| *l == Level::Error && t.contains("no actor")), "{lines:?}");
}
