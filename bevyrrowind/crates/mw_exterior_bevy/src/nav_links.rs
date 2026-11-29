//! `MA21`: the game's worldspace graph (`sf_nav_bevy::NavWorldGraph`, nav.md "Doors") over its
//! door links (`sf_world_bevy::DoorLinks`, from `mw_doors_bevy`).
//!
//! - Approach points ([`approach_point`]): each link end's walkable point is the pathgrid node of
//!   that end's cell nearest its arrival position, in front of the door plane (along the arrival
//!   facing) and within `mw.nav.door_approach_m` ([`DOOR_APPROACH_M`]). Interiors look up their own
//!   grid by name; the exterior the arrival's grid square and its 8 neighbours (a door near a cell
//!   border). No such node: the arrival position ([`NavLinkRules::arrival_approach`]), so the
//!   link stays in the graph. Both cases are counted. The pathgrids are the walkers' shared
//!   `mw_walkers_bevy::walkers::Pathgrids` (one build per load, `MA21b`).
//! - Flags: [`NavLinkRules::classic_flags`] (fade-only, one-way when the record is).
//! - Door states ([`door_states`]): a link whose door reference (either end) NPCs may not cross
//!   ([`refused_doors`], `AI12c`: locked above 0, trapped, or an `OnActivate` door script, all at
//!   load) reads [`DoorState::Locked`]; every other link is unreported (closed). The swing doors
//!   (no destination) refused by the same rule ([`refused_swing_doors`]) go to the walkers' door
//!   pass as `NpcRefusedDoors` (`AI14f2`), with one `nav: NPCs refuse N swing doors ...` line.
//! - One line per graph rebuild: `nav: door approach N from pathgrid, M arrival fallback, L locked
//!   links (doors K locked, T trapped, S scripted)` (link ends, links, then refused doors by their
//!   first reason), after the plugin's `nav: world graph ...` line.
//!
//! Spec: `bevyrrowind/docs/specs/ai-adapter.md` (MA21, `AI12c`), `superfargoth/docs/specs/nav.md` "Doors".

use std::collections::{BTreeSet, HashMap, HashSet};
use std::hash::BuildHasher;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use bevy::prelude::*;
use mw_ai::PathGrids;
use mw_walkers_bevy::door_openers::{DoorOpeners, LockOpeners};
use mw_walkers_bevy::door_pass::NpcRefusedDoors;
use mw_walkers_bevy::walkers::{Pathgrids, shared_pathgrids};
use mw_world::ids;
use sf_nav::DoorState;
use sf_nav_bevy::{NavDoorStates, NavLinkRules, NavSystems, NavWorldGraphPlugin, NavWorldGraphStats};
use sf_records::{RecordDb, RecordId, SourceId};
use sf_tunables_bevy::TunablesAppExt;
use sf_world::{DoorLink, LinkEnd, Location, PlacementId};
use sf_world_bevy::DoorLinks;
use tes3::esp::{Cell, Door, Script};

/// `mw.nav.door_approach_m` ([`DoorApproach::max_m`]) and the approach rule live in Bevy-free
/// `mw_ai::nav` (`NV12c2`), so the route bake places its door nodes with the same function.
pub use mw_ai::nav::{DOOR_APPROACH_M, approach_point};

/// The approach search's live values, bound from `mw.nav.*`; a change rebuilds the rules (and so
/// the graph).
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct DoorApproach {
    pub max_m: f32,
}

impl Default for DoorApproach {
    fn default() -> Self {
        Self { max_m: DOOR_APPROACH_M.default_value() }
    }
}

/// Link ends placed since the last report.
#[derive(Default, Debug)]
pub struct ApproachCounts {
    pub pathgrid: AtomicUsize,
    pub fallback: AtomicUsize,
}

/// The counters the current rules write.
#[derive(Resource, Clone, Default)]
struct ApproachCounters(Arc<ApproachCounts>);

/// The rules: [`approach_point`] or the arrival, counted in `counts`; classic flags.
///
/// `world.doors` (the seamless vs classic world rule, ai-adapter.md) will replace
/// [`NavLinkRules::classic_flags`] once it exists.
pub fn link_rules(grids: Arc<PathGrids>, max_m: f32, counts: Arc<ApproachCounts>) -> NavLinkRules {
    NavLinkRules::new(
        move |end: &LinkEnd| {
            if let Some(p) = approach_point(&grids, end, max_m) {
                counts.pathgrid.fetch_add(1, Ordering::Relaxed);
                Some(Location::new(end.worldspace.clone(), p))
            } else {
                counts.fallback.fetch_add(1, Ordering::Relaxed);
                NavLinkRules::arrival_approach(end)
            }
        },
        NavLinkRules::classic_flags,
    )
}

/// Why NPCs may not cross a load door (`AI12c`), in the order [`refused_doors`] tests them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum DoorRefusal {
    /// Lock level above 0.
    Locked,
    /// A trap spell is set (`Reference::trap`, non-empty).
    Trapped,
    /// The door's script has an `OnActivate` block: activation is the script's to answer.
    Scripted,
}

/// The load doors NPCs may not cross, by placement id (as `mw_world::worldspaces::door_ends`
/// names them), each counted once under its first [`DoorRefusal`]. A resource after [`add`] (the
/// report line reads its counts).
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub struct RefusedDoors {
    pub doors: HashSet<PlacementId>,
    pub counts: HashMap<DoorRefusal, usize>,
    /// `MA8g1`: the refused doors that are only locked (no trap, no `OnActivate`), with who opens them.
    pub locks: HashMap<PlacementId, LockOpeners>,
}

impl RefusedDoors {
    /// Refused doors whose first reason is `why`.
    #[must_use]
    pub fn count(&self, why: DoorRefusal) -> usize {
        self.counts.get(&why).copied().unwrap_or(0)
    }
}

/// Door references with a destination that NPCs may not cross: locked (level above 0), trapped,
/// or whose `Door` record's script holds the token `onactivate` (ASCII case-insensitive, as
/// `mw_world::source::script_tokens` splits it; a match inside a comment over-refuses, the safe
/// side). `OpenMW` `openDoors` refuses locked and trapped doors (`aipackage.cpp` 302-308 @ 5f3aafb).
pub fn refused_doors(db: &RecordDb) -> RefusedDoors {
    refused(db, DoorKind::Load)
}

/// The swing doors (`Door` references without a destination: `AI14f`'s door pass) NPCs never
/// open, by the same rule as [`refused_doors`]; the game inserts them as
/// `mw_walkers_bevy::door_pass::NpcRefusedDoors` (`AI14f2`).
pub fn refused_swing_doors(db: &RecordDb) -> RefusedDoors {
    refused(db, DoorKind::Swing)
}

/// Which door references [`refused`] reads.
#[derive(Clone, Copy, PartialEq, Eq)]
enum DoorKind {
    /// With a destination (a link crossing).
    Load,
    /// A `Door` record without a destination (a leaf in the doorway).
    Swing,
}

fn refused(db: &RecordDb, kind: DoorKind) -> RefusedDoors {
    let mut out = RefusedDoors::default();
    // Record id (lowercase) -> `None` when it is no `Door` record, else whether its script handles activation.
    let mut doors: HashMap<String, Option<bool>> = HashMap::new();
    let mut door_record = |id: &str| {
        *doors.entry(id.to_ascii_lowercase()).or_insert_with(|| {
            let door = db.get::<Door>(&RecordId::new(id))?;
            let name = door.script.trim();
            if name.is_empty() {
                return Some(false);
            }
            let Some(script) = db.get::<Script>(&RecordId::new(name)) else { return Some(false) };
            let mut words = BTreeSet::new();
            mw_world::source::script_tokens(&script.text, &mut words);
            Some(words.contains("onactivate"))
        })
    };
    for (_, cell) in db.iter::<Cell>() {
        for (&(source, refr_index), reference) in &cell.references {
            if (kind == DoorKind::Load) != reference.destination.is_some() {
                continue;
            }
            // Load doors: any referenced object (a missing record reads unscripted). Swing: only `Door` records.
            let scripted = door_record(&reference.id);
            if kind == DoorKind::Swing && scripted.is_none() {
                continue;
            }
            let locked = reference.lock_level.is_some_and(|l| l > 0);
            let trapped = reference.trap.as_deref().is_some_and(|t| !t.trim().is_empty());
            let why = if locked {
                DoorRefusal::Locked
            } else if trapped {
                DoorRefusal::Trapped
            } else if scripted == Some(true) {
                DoorRefusal::Scripted
            } else {
                continue;
            };
            let id = ids::placement_id(&db.source(SourceId(source)).name, refr_index);
            if locked && !trapped && scripted != Some(true) {
                // MA8g1: only locked, so its owner, owning faction or key holder passes it.
                let r = reference;
                let opener = LockOpeners::new(r.owner.as_deref(), r.owner_faction.as_deref(), r.owner_faction_rank, r.key.as_deref());
                out.locks.insert(id, opener);
            }
            out.doors.insert(id);
            *out.counts.entry(why).or_default() += 1;
        }
    }
    out
}

/// `MA8g1`: the refused links someone may open (`mw_walkers_bevy::door_openers`): a link whose every
/// refused end is only locked ([`RefusedDoors::locks`]), with those ends' openers; a link with a trapped
/// or scripted end, or no refused end, is left out.
pub fn door_openers(links: &[DoorLink], refused: &RefusedDoors) -> DoorOpeners {
    let mut out = DoorOpeners::default();
    for link in links {
        let ends: Vec<PlacementId> = [link.a.door, link.b.door].into_iter().flatten().filter(|d| refused.doors.contains(d)).collect();
        let locks: Option<Vec<LockOpeners>> = ends.iter().map(|d| refused.locks.get(d).cloned()).collect();
        let anyone = |o: &LockOpeners| o.owner.is_some() || o.faction.is_some() || o.key.is_some();
        if let Some(locks) = locks.filter(|l| !l.is_empty() && l.iter().all(anyone)) {
            out.0.insert(link.id(), locks);
        }
    }
    out
}

/// [`DoorState::Locked`] for each link with a refused door ([`refused_doors`]) at either end; nothing for the rest
/// (they read closed).
///
/// Static, from the load: the game has no runtime lock state yet. The interaction lane's locks
/// (Lock/Unlock, lockpicking) will write their changes here.
pub fn door_states<S: BuildHasher>(links: &[DoorLink], locked: &HashSet<PlacementId, S>) -> NavDoorStates {
    let is_locked = |e: &LinkEnd| e.door.is_some_and(|d| locked.contains(&d));
    NavDoorStates(
        links
            .iter()
            .filter(|l| is_locked(&l.a) || is_locked(&l.b))
            .map(|l| (l.id(), DoorState::Locked))
            .collect(),
    )
}

/// Adds the worldspace graph over [`DoorLinks`] with the game's rules. `db`: the loaded records
/// (`None`: no pathgrids or locks, every approach is the arrival). Call before `links` move into
/// `mw_doors_bevy::add`.
pub fn add(app: &mut App, db: Option<&RecordDb>, links: &[DoorLink]) {
    // MA21b: the walkers' pathgrids (`walkers::add` ran first), else built here once.
    let grids = db.map_or_else(Arc::default, |db| shared_pathgrids(app, db));
    let refused = db.map(refused_doors).unwrap_or_default();
    let states = door_states(links, &refused.doors);
    let openers = door_openers(links, &refused);
    info!("nav: {} locked links open for their owners or key holders", openers.0.len());
    // AI14f2: the swing doors the walkers' door pass never opens.
    let swing = db.map(refused_swing_doors).unwrap_or_default();
    info!(
        "nav: NPCs refuse {} swing doors ({} locked, {} trapped, {} scripted)",
        swing.doors.len(),
        swing.count(DoorRefusal::Locked),
        swing.count(DoorRefusal::Trapped),
        swing.count(DoorRefusal::Scripted)
    );
    app.insert_resource(NpcRefusedDoors(swing.doors));
    let counts = ApproachCounters::default();
    let settings = DoorApproach::default();
    app.add_plugins(NavWorldGraphPlugin::new(|l: &DoorLinks| &l.0))
        .insert_resource(link_rules(grids.clone(), settings.max_m, counts.0.clone()))
        .insert_resource(states)
        .insert_resource(openers)
        .insert_resource(refused)
        .insert_resource(counts)
        .insert_resource(settings)
        .add_systems(Update, rebuild_rules.before(NavSystems::WorldGraph))
        .add_systems(Update, report.after(NavSystems::WorldGraph));
    let _approach = app.add_tunable(&DOOR_APPROACH_M).bind_resource(|s: &mut DoorApproach, v| s.max_m = v);
}

/// A changed [`DoorApproach`] replaces the rules (the plugin then rebuilds the graph).
fn rebuild_rules(
    settings: Res<DoorApproach>,
    grids: Option<Res<Pathgrids>>,
    counts: Res<ApproachCounters>,
    mut rules: ResMut<NavLinkRules>,
) {
    if settings.is_changed() && !settings.is_added() {
        let grids = grids.map_or_else(Arc::default, |g| g.0.clone());
        *rules = link_rules(grids, settings.max_m, counts.0.clone());
    }
}

/// Logs each rebuild's approach counts, the locked links and the refused doors by reason, then
/// resets the approach counts.
fn report(
    stats: Res<NavWorldGraphStats>,
    counts: Res<ApproachCounters>,
    doors: Res<NavDoorStates>,
    refused: Res<RefusedDoors>,
    mut reported: Local<u64>,
) {
    if stats.rebuilds == *reported {
        return;
    }
    *reported = stats.rebuilds;
    let pathgrid = counts.0.pathgrid.swap(0, Ordering::Relaxed);
    let fallback = counts.0.fallback.swap(0, Ordering::Relaxed);
    let locked = doors.0.values().filter(|s| **s == DoorState::Locked).count();
    let (k, t, s) = (
        refused.count(DoorRefusal::Locked),
        refused.count(DoorRefusal::Trapped),
        refused.count(DoorRefusal::Scripted),
    );
    info!(
        "nav: door approach {pathgrid} from pathgrid, {fallback} arrival fallback, {locked} locked links \
         (doors {k} locked, {t} trapped, {s} scripted)"
    );
}

#[cfg(test)]
#[path = "nav_links_tests.rs"]
mod tests;
