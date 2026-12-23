//! The `nav.*` console commands (nav.md "Debug draw", console.md): `nav.stats`, `nav.draw`,
//! `nav.links` (the worldspace graph's last rebuild) and `nav.path` (the walk between two points,
//! read only: play scripts and level checks steer by it).

use bevy_app::App;
use bevy_ecs::prelude::World;
use glam::DVec3;
use sf_console_bevy::ConsoleAppExt;
use sf_console_bevy::sf_console::{ArgKind, CommandSpec, Param};

use sf_coords::WorldPos;
use sf_nav::{Goal, PathQuery, PathStatus, QueryFilter};
use sf_world::Location;

use crate::link_view;
use crate::{NavDebugPaths, NavDraw, NavDrawFrame, NavMeshes, NavStats, NavWorldGraphStats, PathLayer};

/// Every `nav.draw` layer, then `off`.
const LAYERS: [&str; 9] = [
    "tiles",
    "links",
    "doors",
    "obstacles",
    "paths",
    "boundary",
    "coarse",
    "graph",
    "off",
];

/// The layers whose data a later slice builds, and that slice.
fn not_built(layer: &str) -> Option<&'static str> {
    Some(match layer {
        "doors" => "NV4",
        "obstacles" => "NV10",
        "boundary" => "NV7b",
        "coarse" => "NV12",
        "graph" => "NV11",
        _ => return None,
    })
}

/// Appended to state lines when the gizmos aren't compiled in.
pub(crate) const NO_GIZMOS: &str = if cfg!(feature = "debug") {
    ""
} else {
    " (no gizmos: sf_nav_bevy is built without feature `debug`)"
};

/// The walk from `from` to `to` in the shown worldspace over the resident tiles, as one line of
/// `x,y,z` points. The search is not sliced: a debug command, never called by the game.
fn path_line(world: &World, from: DVec3, to: DVec3) -> Result<String, String> {
    let meshes = world.get_resource::<NavMeshes>().ok_or("no navmesh backend")?;
    let space = world.resource::<NavDrawFrame>().worldspace.clone().ok_or("no worldspace shown")?;
    let class = meshes.0.tile_summaries().first().map(|t| t.key.class).ok_or("no resident tiles")?;
    let at = |p: DVec3| Location::new(space.clone(), WorldPos::from_f64(p));
    let query = PathQuery::new(class, at(from), Goal::Point(at(to)), QueryFilter::default());
    let path = meshes.0.find_path_now(query).map_err(|e| e.to_string())?;
    let points: Vec<String> = path
        .waypoints
        .iter()
        .map(|w| {
            let p = w.pos.to_f64();
            format!("{:.1},{:.1},{:.1}", p.x, p.y, p.z)
        })
        .collect();
    let end = if path.status == PathStatus::Complete { "complete" } else { "partial" };
    Ok(format!("nav.path {end}: {}", points.join(" ")))
}

pub(crate) fn register(app: &mut App) {
    let mut path = CommandSpec::new("nav.path")
        .help("The walk between two world points (metres) over the resident navmesh, as x,y,z points; `partial` ends where the mesh does");
    for name in ["from_x", "from_y", "from_z", "to_x", "to_y", "to_z"] {
        path = path.param(Param::new(name, ArgKind::float()));
    }
    app.add_console_command(path, |inv| {
        let n = |name| inv.args.float(name).unwrap_or_default();
        let (from, to) = (
            DVec3::new(n("from_x"), n("from_y"), n("from_z")),
            DVec3::new(n("to_x"), n("to_y"), n("to_z")),
        );
        let line = path_line(inv.ctx, from, to)?;
        inv.log.info(&line);
        Ok(())
    })
    .add_console_command(
        CommandSpec::new("nav.stats").help(
            "Navmesh tiles resident per agent class, polygons, MiB, query queue depth, ms per tick, rebuilds",
        ),
        |inv| {
            let line = NavStats::of(inv.ctx).line();
            inv.log.info(&line);
            Ok(())
        },
    )
    .add_console_command(
        CommandSpec::new("nav.links")
            .help("Worldspace graph: door links, links skipped at build, exits per worldspace"),
        |inv| {
            let line = inv.ctx.get_resource::<NavWorldGraphStats>().map_or_else(
                || "nav: no world graph (NavWorldGraphPlugin not added)".to_owned(),
                NavWorldGraphStats::line,
            );
            inv.log.info(&line);
            Ok(())
        },
    )
    .add_console_command(
        CommandSpec::new("nav.draw")
            .help(
                "Toggle a navmesh debug layer: tiles, paths [actor] (all recorded paths without one), \
                 links (and why there is none), doors, obstacles, boundary <actor>, coarse, graph; `off` clears every layer",
            )
            .param(Param::new("layer", ArgKind::choice(&LAYERS)))
            .param(Param::new("actor", ArgKind::Str).optional()),
        |inv| {
            let layer = inv.args.str("layer").unwrap_or_default().to_owned();
            let actor = inv
                .args
                .str("actor")
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned);
            if let Some(slice) = not_built(&layer) {
                inv.log.warn(&format!("nav.draw {layer}: not built yet ({slice})"));
                return Ok(());
            }
            // The link view is a variable, so a panel's switch and this command are one.
            link_view::command(&layer, inv.vars)?;
            let world = &mut *inv.ctx;
            let line = match layer.as_str() {
                // The view says what it counts, once it has.
                "links" => return Ok(()),
                "off" => {
                    *world.resource_mut::<NavDraw>() = NavDraw::default();
                    "nav.draw: every layer off".to_owned()
                }
                "tiles" => {
                    let tiles = world
                        .get_resource::<NavMeshes>()
                        .map_or(0, |b| b.0.tile_summaries().len());
                    let mut draw = world.resource_mut::<NavDraw>();
                    draw.tiles = !draw.tiles;
                    if draw.tiles {
                        format!("nav.draw tiles on ({tiles} resident){NO_GIZMOS}")
                    } else {
                        "nav.draw tiles off".to_owned()
                    }
                }
                "paths" => {
                    let want = actor.map_or(PathLayer::All, PathLayer::Actor);
                    let recorded = world.resource::<NavDebugPaths>().0.len();
                    let mut draw = world.resource_mut::<NavDraw>();
                    if draw.paths.as_ref() == Some(&want) {
                        draw.paths = None;
                        "nav.draw paths off".to_owned()
                    } else {
                        let whose = match &want {
                            PathLayer::All => format!("all {recorded} recorded"),
                            PathLayer::Actor(a) => format!("actor {a}"),
                        };
                        draw.paths = Some(want);
                        format!("nav.draw paths on ({whose}){NO_GIZMOS}")
                    }
                }
                other => return Err(format!("nav.draw: unknown layer {other:?}")),
            };
            inv.log.info(&line);
            Ok(())
        },
    );
}
