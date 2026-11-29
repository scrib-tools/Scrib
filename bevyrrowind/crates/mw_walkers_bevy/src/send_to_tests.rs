//! `AI12h`: the `ai.sendto <cell>` console verb ([`crate::send_to`]) on the cross-door harness
//! ([`super::cross_goto_tests`]: a flat room `nav_room` with one fade door to the interior
//! `inside`), run through the console as the owner types it. The real-content proof (a Balmora
//! NPC into a Balmora interior over the real graph) is `mw_exterior_bevy`'s
//! `real_install_send_to_routes_a_balmora_npc_through_a_balmora_door`.

use std::collections::HashMap;

use bevy_app::App;
use sf_ai::{DirectiveKind, DirectiveSource};
use sf_ai_bevy::AiSelected;
use sf_console_bevy::sf_console::Level;
use sf_console_bevy::{ConsolePlugin, ConsoleSubmit, DevConsole};
use sf_coords::WorldPos;
use sf_ids::ActorKey;
use sf_nav::{DoorState, LinkSide};
use sf_nav_bevy::{NavDoorStates, NavWorldGraph};
use sf_world::{LinkId, Location};
use sf_world_bevy::ActiveWorldspace;

use super::cross_goto_tests::{graph, inside};
use super::directive_drive_tests::{spawn, stack};
use super::drive_tests::nav_ws;
use crate::directive_drive::DirectiveDrive;
use crate::send_to::COMMAND;

/// The harness with the console, the door graph (its link in `state`) and actor 1 selected.
fn app(state: DoorState) -> (App, LinkId) {
    let (graph, id) = graph();
    let app = super::drive_tests::app_with(|app| {
        app.add_plugins(ConsolePlugin)
            .insert_resource(NavWorldGraph(graph))
            .insert_resource(NavDoorStates(HashMap::from([(id, state)])))
            .insert_resource(ActiveWorldspace(Some(nav_ws())))
            .insert_resource(AiSelected(Some(ActorKey(1))));
    });
    (app, id)
}

/// Runs one console line; the lines it logged, with their level.
fn run(app: &mut App, line: &str) -> Vec<(Level, String)> {
    let before = app.world().resource::<DevConsole>().log().lines().len();
    app.world_mut().write_message(ConsoleSubmit::exec(line));
    app.update();
    app.world().resource::<DevConsole>().log().lines().skip(before).map(|l| (l.level, l.text.clone())).collect()
}

fn logged(lines: &[(Level, String)], level: Level) -> Vec<&str> {
    lines.iter().filter(|(l, _)| *l == level).map(|(_, t)| t.as_str()).collect()
}

/// The verb puts a script `GoTo` to the interior door front on top (the record wander cancelled,
/// as a script `AITravel` does), and the drive routes it through the door: its first leg is the
/// room's side of that link.
#[test]
fn the_verb_pushes_a_script_go_to_inside_and_the_drive_takes_the_door() {
    let (mut app, link) = app(DoorState::Closed);
    let (e, ids) = spawn(&mut app, 1, vec![]);
    app.update();
    let lines = run(&mut app, &format!("{COMMAND} inside"));
    let info = logged(&lines, Level::Info);
    assert!(
        info.iter().any(|l| l.contains("sent to inside: 1 door(s), first from nav_room") && l.ends_with("1 directive(s) cancelled")),
        "{lines:?}"
    );
    let s = stack(&app, 1);
    assert_eq!(s.len(), 1, "the record wander is cancelled");
    assert!(s.get(ids[0]).is_none());
    let top = s.serving().expect("the go_to serves");
    assert_eq!(top.spec.source, DirectiveSource::Script);
    assert_eq!(top.spec.kind, DirectiveKind::GoTo(Location::new(inside(), WorldPos::ORIGIN)));
    for _ in 0..3 {
        app.update();
    }
    let leg = app.world().get::<DirectiveDrive>(e).unwrap().go_to_leg().cloned().expect("the drive routed a leg");
    assert_eq!((leg.link, leg.side), (link, LinkSide::A));
    assert_eq!(leg.arrive.worldspace, inside());
}

/// No route (the only door locked), an unknown cell, the actor's own cell, or no actor chosen:
/// an error line and the stack as it was.
#[test]
fn the_verb_refuses_without_a_route_or_a_cell_and_pushes_nothing() {
    let (mut app, _) = app(DoorState::Locked);
    let (_, ids) = spawn(&mut app, 1, vec![]);
    app.update();
    for (line, says) in [
        (format!("{COMMAND} inside"), "no passable chain of doors"),
        (format!("{COMMAND} nowhere"), "no door leaves that cell"),
        (format!("{COMMAND} nav_room"), "already there"),
        (COMMAND.to_owned(), "usage"),
    ] {
        let lines = run(&mut app, &line);
        assert!(logged(&lines, Level::Info).is_empty(), "{line}: {lines:?}");
        assert!(lines.iter().any(|(l, t)| *l == Level::Error && t.contains(says)), "{line}: {lines:?}");
        let s = stack(&app, 1);
        assert_eq!((s.len(), s.serving().map(|d| d.id)), (1, Some(ids[0])), "{line}: the stack changed");
    }
    app.world_mut().resource_mut::<AiSelected>().0 = None;
    let lines = run(&mut app, &format!("{COMMAND} inside"));
    assert!(lines.iter().any(|(l, t)| *l == Level::Error && t.contains("no actor")), "{lines:?}");
}
