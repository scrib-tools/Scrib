//! `nav.draw links` (nav.md "Debug draw"): the links the generator made in the resident tiles, and
//! where it looked and made none, with why. A tile keeps only its links, so the reasons come from
//! running its generation again ([`sf_nav::NavBackend::link_report`]) over its geometry. Only a host
//! that still has the geometry can: it gives [`NavLinkReports`], and a run without one says so.
//!
//! The switch is the console variable [`LINK_VIEW`]. Reports run on the async pool, a few at a time,
//! nearest first, each tile once until its geometry or the tile goes; `gizmos.rs` draws them
//! (feature `debug`), and one log line says the counts.

use std::collections::BTreeMap;
use std::sync::Arc;

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use bevy_log::{info, warn};
use bevy_tasks::{AsyncComputeTaskPool, Task, futures::check_ready};
use sf_console_bevy::ConsoleAppExt;
use sf_console_bevy::sf_console::{VarSpec, Vars};
use sf_coords::WorldPos;
use sf_nav::{LinkRefusal, LinkReport, NavError, TileKey, TraverseKind};
use sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};
use sf_tunables_bevy::{SetBy, TunableId, Tunables, TunablesAppExt};

use crate::console::NO_GIZMOS;
use crate::{NavDrawFrame, NavMeshes, NavSystems};

/// The on/off variable of the view; `nav.draw links` flips it.
pub const LINK_VIEW: &str = "nav.draw.links";

/// `nav.draw.links_range_m`: [`NavLinkView`] shows tiles whose middle is this near the camera. A
/// screen of links around the player; not measured.
pub const LINKS_RANGE_M: Def<f32> = def!(float "nav.draw.links_range_m" = 30.0)
    .range(5.0, 200.0)
    .unit(Unit::Meters)
    .help("nav.draw links shows the navmesh tiles within this distance of the camera")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// This module's tunables.
pub const TUNABLES: &[&dyn AnyDef] = &[&LINKS_RANGE_M];

/// Reports running at once.
const IN_FLIGHT: usize = 2; // tunables: const (capacity)

/// The colours of `gizmos.rs`, in the log line.
pub(crate) const LEGEND: &str =
    "mantle green, vault cyan, drop orange, jump magenta, refused red";

/// Every reason, in the log line's order.
const REASONS: [LinkRefusal; 7] = [
    LinkRefusal::TooHigh,
    LinkRefusal::TooLow,
    LinkRefusal::TooDeep,
    LinkRefusal::NoLanding,
    LinkRefusal::Blocked,
    LinkRefusal::TileFull,
    LinkRefusal::Duplicate,
];

pub(crate) fn refusal_name(why: LinkRefusal) -> &'static str {
    match why {
        LinkRefusal::TooHigh => "too high",
        LinkRefusal::TooLow => "too low",
        LinkRefusal::TooDeep => "too deep",
        LinkRefusal::NoLanding => "no landing",
        LinkRefusal::Blocked => "blocked",
        LinkRefusal::TileFull => "full",
        LinkRefusal::Duplicate => "duplicate",
    }
}

/// Runs one tile's link generation again; `None` for a tile that isn't the host's.
pub type LinkReporter = dyn Fn(&TileKey) -> Option<Result<LinkReport, NavError>> + Send + Sync;

/// What the host with the tiles' geometry gives the view. Called off the frame; replacing the
/// resource asks for every tile again.
#[derive(Resource, Clone)]
pub struct NavLinkReports(pub Arc<LinkReporter>);

enum State {
    /// Not asked yet (or out of range).
    Waiting,
    Asked(Task<Option<Result<LinkReport, NavError>>>),
    /// `None`: not the host's tile, or its report failed (warned once).
    Done(Option<LinkReport>),
}

struct ViewTile {
    /// The frame of the report's points.
    origin: WorldPos,
    middle: WorldPos,
    state: State,
}

/// The view: whether it is on, and the reports so far.
#[derive(Resource)]
pub struct NavLinkView {
    var: TunableId,
    range_m: f32,
    on: bool,
    tiles: BTreeMap<TileKey, ViewTile>,
    /// The last line it logged.
    pub line: String,
}

impl NavLinkView {
    #[must_use]
    pub fn on(&self) -> bool {
        self.on
    }

    /// The reports to draw in `frame`, each with the frame of its points.
    pub fn shown<'a>(&'a self, frame: &'a NavDrawFrame) -> impl Iterator<Item = (WorldPos, &'a LinkReport)> {
        self.tiles.iter().filter_map(move |(key, t)| {
            let State::Done(Some(report)) = &t.state else {
                return None;
            };
            self.away(frame, key, t.middle).map(|_| (t.origin, report))
        })
    }

    /// How far the camera is from a tile in the shown worldspace; `None` out of range.
    fn away(&self, frame: &NavDrawFrame, key: &TileKey, middle: WorldPos) -> Option<f32> {
        if frame.worldspace.as_ref().is_some_and(|w| *w != key.ws) {
            return None;
        }
        let d = frame.eye.map_or(0.0, |e| frame.origin.delta_f32(middle).distance(e.at));
        (d <= self.range_m).then_some(d)
    }

    /// `84 links (mantle 40, drop 44), refused: too high 24, too deep 12` over the finished tiles;
    /// `None` before the first.
    #[must_use]
    pub fn counts(&self) -> Option<String> {
        let reports = || {
            self.tiles.values().filter_map(|t| match &t.state {
                State::Done(r) => r.as_ref(),
                _ => None,
            })
        };
        reports().next()?;
        let list = |counts: Vec<(String, usize)>| {
            let some = counts.into_iter().filter(|c| c.1 > 0);
            some.map(|(name, n)| format!("{name} {n}")).collect::<Vec<_>>().join(", ")
        };
        let kinds = TraverseKind::ALL.map(|k| {
            let n = reports().flat_map(|r| &r.links).filter(|l| l.kind == k).count();
            (format!("{k:?}").to_lowercase(), n)
        });
        let whys = REASONS.map(|w| (refusal_name(w).to_owned(), reports().map(|r| r.count(w)).sum()));
        let links: usize = kinds.iter().map(|k| k.1).sum();
        let (kinds, whys) = (list(kinds.into()), list(whys.into()));
        let kinds = if links == 0 { String::new() } else { format!(" ({kinds})") };
        let whys = if whys.is_empty() { "nothing".to_owned() } else { whys };
        Some(format!("{links} links{kinds}, refused: {whys}"))
    }

    fn say(&mut self, line: String) {
        info!("{line}");
        self.line = line;
    }

    fn say_counts(&mut self) {
        let tiles = self.tiles.values().filter(|t| matches!(t.state, State::Done(Some(_)))).count();
        if let Some(counts) = self.counts() {
            self.say(format!("nav.draw links: {tiles} tiles, {counts}; {LEGEND}{NO_GIZMOS}"));
        }
    }
}

/// `nav.draw links` flips the view, `nav.draw off` clears it; another layer leaves it.
pub(crate) fn command(layer: &str, vars: &mut Vars) -> Result<(), String> {
    let Some(var) = vars.id(LINK_VIEW) else {
        return Ok(());
    };
    let was = vars.flag(var);
    let on = match layer {
        "links" => !was,
        "off" => false,
        _ => was,
    };
    if on != was {
        vars.set_by(var, on.into(), SetBy::Console)?;
    }
    Ok(())
}

pub(crate) fn add(app: &mut App) {
    let help = "Draw the navmesh links near the camera, and where there is none and why";
    // tunables: not in the catalog (a debug drawing's switch, made with the console, not a value of the game)
    let var = app.add_console_var(VarSpec::bool(LINK_VIEW, false).help(help));
    app.insert_resource(NavLinkView {
        var,
        range_m: LINKS_RANGE_M.default_value(),
        on: false,
        tiles: BTreeMap::new(),
        line: String::new(),
    })
    .add_systems(Update, update.after(NavSystems::Residency));
    let _range = app.add_tunable(&LINKS_RANGE_M).bind_resource(|v: &mut NavLinkView, m| v.range_m = m);
}

fn update(
    tunables: Res<Tunables>,
    meshes: Option<Res<NavMeshes>>,
    source: Option<Res<NavLinkReports>>,
    frame: Res<NavDrawFrame>,
    mut view: ResMut<NavLinkView>,
) {
    // Off too, or a change made meanwhile would be missed.
    if source.as_ref().is_none_or(DetectChanges::is_changed) && !view.tiles.is_empty() {
        view.tiles.clear();
    }
    let on = tunables.flag(view.var);
    let turned = on != view.on;
    if turned {
        view.on = on;
    }
    if !on {
        if turned {
            view.say("nav.draw links off".to_owned());
        }
        return;
    }
    let (Some(source), Some(meshes)) = (source, meshes) else {
        if turned {
            let line = "nav.draw links: no geometry to look at in this run (only a level keeps its own)";
            view.say(line.to_owned());
        }
        return;
    };
    let view = &mut *view;
    keep_resident(&mut view.tiles, &meshes);
    let mut finished = false;
    for (key, t) in &mut view.tiles {
        let State::Asked(task) = &mut t.state else {
            continue;
        };
        let Some(report) = check_ready(task) else {
            continue;
        };
        finished = true;
        let report = report.and_then(|r| r.map_err(|e| warn!("nav.draw links: {key:?}: {e}")).ok());
        t.state = State::Done(report);
    }
    let mut running = view.tiles.values().filter(|t| matches!(t.state, State::Asked(_))).count();
    while running < IN_FLIGHT {
        let waiting = view.tiles.iter().filter(|(_, t)| matches!(t.state, State::Waiting));
        let near = waiting.filter_map(|(k, t)| Some((view.away(&frame, k, t.middle)?, k)));
        let Some(key) = near.min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, k)| k.clone()) else {
            break;
        };
        let (report, of) = (source.0.clone(), key.clone());
        let task = AsyncComputeTaskPool::get().spawn(async move { report(&of) });
        if let Some(t) = view.tiles.get_mut(&key) {
            t.state = State::Asked(task);
        }
        running += 1;
    }
    if running == 0 && (finished || turned) {
        view.say_counts();
    }
}

/// Forgets the tiles that left and lists the new ones.
fn keep_resident(tiles: &mut BTreeMap<TileKey, ViewTile>, meshes: &NavMeshes) {
    let resident = meshes.0.tile_summaries();
    tiles.retain(|k, _| resident.iter().any(|r| r.key == *k));
    for r in resident {
        if tiles.contains_key(&r.key) {
            continue;
        }
        let Some(geo) = meshes.0.tile_geometry(&r.key) else {
            continue;
        };
        #[allow(clippy::cast_precision_loss, reason = "a tile's vertex count")]
        let middle = geo.verts.iter().sum::<glam::Vec3>() / geo.verts.len().max(1) as f32;
        let middle = geo.origin.offset(middle);
        tiles.insert(r.key, ViewTile { origin: geo.origin, middle, state: State::Waiting });
    }
}
