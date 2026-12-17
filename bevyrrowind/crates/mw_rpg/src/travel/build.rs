//! [`build`]: the providers of a record set as `sf_travel` networks (module docs, travel-adapter.md "Networks per provider
//! kind", "Stop identity" and "Operators and replacement").

use std::collections::{BTreeMap, HashMap, HashSet};

use mw_world::convert::{world_pos, world_transform};
use mw_world::ids::{exterior, interior, placement_id};
use sf_ids::ActorKey;
use sf_records::{RecordDb, RecordId, SourceId};
use sf_travel::{
    OperatorSlot, OperatorStatus, PathRef, Pose, Stop, StopKey, TravelNetwork, TravelRoute, distances_m, estimate_length_m,
};
use sf_world::{Location, PlacementId, WorldspaceId};
use tes3::esp::{Bodypart, BodypartId, BodypartFlags, BodypartType, Cell, Class, Npc, NpcData, NpcFlags, Reference, Region};

use super::{Fallback, MwTravelParams, OPERATOR_PREFIX, STOP_PREFIX, TAG_PROVIDER_INTERIOR, TravelKind, kinds};

/// What a build is asked for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TravelOptions {
    /// The modern preset: routes carry each kind's `modern_time_rule` (usually route time) instead of `time_rule`.
    pub modern: bool,
    pub params: MwTravelParams,
    /// `travel.route.detour_ratio`: route length over flat distance for an `Estimate`.
    pub detour_ratio: f32,
}

impl Default for TravelOptions {
    fn default() -> Self {
        Self { modern: super::ROUTE_TIME.default_value(), params: MwTravelParams::default(), detour_ratio: sf_travel::DETOUR_RATIO.default_value() }
    }
}

/// A provider's vehicle reference in its cell (for the later real ride).
#[derive(Clone, Debug, PartialEq)]
pub struct VehicleBinding {
    pub stop: StopKey,
    /// The vehicle reference's base id.
    pub vehicle: String,
    pub reference: PlacementId,
    pub at: Location,
    pub distance_m: f32,
}

/// Counts of one kind (by its name).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KindCount {
    pub providers: usize,
    /// `DODT` entries of its providers, whatever became of them.
    pub entries: usize,
    pub arrival_only: usize,
    /// Entries that became routes.
    pub routes: usize,
}

/// What a build did, for the log.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TravelReport {
    pub by_kind: BTreeMap<String, KindCount>,
    /// `travel: unknown cell "<name>" in <npc id> DODT #n`, one per skipped entry.
    pub unknown_cells: Vec<String>,
    /// Providers no cell places (no stop).
    pub unplaced: Vec<String>,
    /// Providers no kind row catches (no stop).
    pub unkinded: Vec<String>,
    /// Entries that land on their own provider's stop (no route).
    pub self_entries: usize,
    pub bindings: usize,
    /// Stops with no route in or out.
    pub orphans: usize,
}

impl TravelReport {
    /// The report as log lines: one error per skipped entry, one count line per kind, one for the rest.
    #[must_use]
    pub fn lines(&self) -> Vec<String> {
        let mut out = self.unknown_cells.clone();
        out.extend(self.unplaced.iter().map(|p| format!("travel: provider {p} is placed in no cell")));
        out.extend(self.unkinded.iter().map(|p| format!("travel: provider {p} fits no travel kind")));
        for (kind, c) in &self.by_kind {
            out.push(format!(
                "travel: {kind}: {} providers, {} entries, {} routes, {} arrival-only stops",
                c.providers, c.entries, c.routes, c.arrival_only
            ));
        }
        out.push(format!(
            "travel: {} vehicle bindings, {} self entries, {} unknown cells, {} orphan stops",
            self.bindings,
            self.self_entries,
            self.unknown_cells.len(),
            self.orphans
        ));
        out
    }
}

/// What [`build`] makes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TravelBuild {
    /// Stops and routes by network record id, in a fixed order.
    pub networks: Vec<(RecordId, TravelNetwork)>,
    /// A replacement operator per provider stop: its template record (`mw.travel.op:<stop key>`) and the NPC it is.
    pub templates: Vec<(RecordId, Npc)>,
    pub bindings: Vec<VehicleBinding>,
    /// What each route's landing place is called (`OpenMW` `getCellName`: the cell's name, else its region's), by its stops.
    pub names: BTreeMap<(StopKey, StopKey), String>,
    pub report: TravelReport,
}

impl TravelBuild {
    /// Defines the networks and the templates as records of `source`.
    pub fn define(&self, db: &mut RecordDb, source: SourceId) -> Result<(), sf_records::RecordError> {
        for (id, net) in &self.networks {
            db.define(source, id.clone(), net.clone())?;
        }
        for (id, npc) in &self.templates {
            db.define(source, id.clone(), npc.clone())?;
        }
        Ok(())
    }
}

/// A reference found in a cell.
struct Placed<'a> {
    cell: usize,
    key: (u32, u32),
    r: &'a Reference,
}

struct Ctx<'a> {
    cells: Vec<&'a Cell>,
}

impl Ctx<'_> {
    fn ws(&self, cell: usize) -> WorldspaceId {
        let c = self.cells[cell];
        if c.is_interior() { interior(&c.name) } else { exterior() }
    }

    fn at(&self, cell: usize, p: [f32; 3]) -> Location {
        Location::new(self.ws(cell), world_pos(p))
    }
}

/// The yaw (radians about +Y) of a reference rotation.
fn yaw(rotation: [f32; 3]) -> f32 {
    world_transform([0.0; 3], rotation, 1.0).rotation.to_euler(glam::EulerRot::YXZ).0
}

fn lc(s: &str) -> String {
    s.to_ascii_lowercase()
}

/// A stop under construction.
struct StopB {
    key: StopKey,
    kind: usize,
    board: Option<Location>,
    arrive: Pose,
    /// Provider npc id (lowercase) and index into `providers`, for provider stops.
    provider: Option<usize>,
    incoming: Vec<(f32, Pose)>,
    routes_touching: usize,
}

struct ProviderB<'a> {
    /// The placed NPC, as the world's actors are keyed.
    actor: ActorKey,
    id: String,
    npc: &'a Npc,
    stop: usize,
    kind: usize,
}

fn dist_m(a: &Location, b: &Location) -> Option<f32> {
    distances_m(a, b).map(|(d3, _)| d3)
}

/// The kind of a provider placed at `at` in `cell` (lookup: class, nearest vehicle, cell).
fn kind_of(
    cx: &Ctx<'_>,
    rows: &[(RecordId, TravelKind)],
    npc: &Npc,
    at: &Location,
    cell: usize,
    vehicles: &HashMap<usize, Vec<Placed<'_>>>,
    bind_m: f32,
) -> Option<usize> {
    let class = lc(&npc.class);
    if let Some(i) = rows.iter().position(|(_, k)| k.classes.iter().any(|c| lc(c) == class)) {
        return Some(i);
    }
    if let Some((id, _)) = nearest_vehicle(cx, vehicles, cell, at, bind_m, |_| true) {
        let id = lc(&id);
        if let Some(i) = rows.iter().position(|(_, k)| k.vehicles.iter().any(|v| lc(v) == id)) {
            return Some(i);
        }
    }
    let interior = cx.cells[cell].is_interior();
    rows.iter().position(|(_, k)| match k.fallback {
        Some(Fallback::Any) => true,
        Some(Fallback::Interior) => interior,
        Some(Fallback::Exterior) => !interior,
        None => false,
    })
}

/// The vehicle reference of `cell` nearest `at` within `bind_m` that `wanted` accepts: its id, its index in the cell's list.
fn nearest_vehicle(
    cx: &Ctx<'_>,
    vehicles: &HashMap<usize, Vec<Placed<'_>>>,
    cell: usize,
    at: &Location,
    bind_m: f32,
    wanted: impl Fn(&str) -> bool,
) -> Option<(String, usize)> {
    let mut best: Option<(f32, usize)> = None;
    for (i, v) in vehicles.get(&cell)?.iter().enumerate() {
        if !wanted(&lc(&v.r.id)) {
            continue;
        }
        let d = dist_m(at, &cx.at(cell, v.r.translation))?;
        if d <= bind_m && best.is_none_or(|(b, _)| d < b) {
            best = Some((d, i));
        }
    }
    best.map(|(_, i)| (vehicles[&cell][i].r.id.clone(), i))
}

/// FNV-1a, for a stable seed from a stop key.
fn seed(key: &str) -> u64 {
    key.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
}

/// The ids of the skin heads and hairs of each race and sex, for the templates' faces.
fn faces(db: &RecordDb) -> BTreeMap<(String, bool, bool), Vec<String>> {
    let mut out: BTreeMap<(String, bool, bool), Vec<String>> = BTreeMap::new();
    for (_, p) in db.iter::<Bodypart>() {
        let hair = match p.data.part {
            BodypartId::Head => false,
            BodypartId::Hair => true,
            _ => continue,
        };
        if p.data.vampire || p.data.bodypart_type != BodypartType::Skin || p.data.flags.contains(BodypartFlags::NOT_PLAYABLE) {
            continue;
        }
        out.entry((lc(&p.race), p.data.flags.contains(BodypartFlags::FEMALE), hair)).or_default().push(p.id.clone());
    }
    for v in out.values_mut() {
        v.sort_by_key(|s| lc(s));
    }
    out
}

/// What each exterior cell is called, by grid: its own name, else its region's.
fn exterior_names(db: &RecordDb, cells: &[&Cell]) -> HashMap<(i32, i32), String> {
    let named = |c: &Cell| {
        if !c.name.is_empty() {
            return Some(c.name.clone());
        }
        let region = c.region.as_ref()?;
        db.get::<Region>(&RecordId::new(region)).map(|r| r.name.clone()).filter(|n| !n.is_empty())
    };
    cells.iter().filter(|c| !c.is_interior()).filter_map(|c| Some((c.data.grid, named(c)?))).collect()
}

/// The name of the exterior cell at a position in Morrowind units.
fn exterior_name(names: &HashMap<(i32, i32), String>, at: [f32; 3]) -> Option<String> {
    const CELL_UNITS: f32 = 8192.0; // tunables: const (the format's exterior cell size)
    #[allow(clippy::cast_possible_truncation, reason = "a grid index")]
    let grid = |v: f32| (v / CELL_UNITS).floor() as i32;
    names.get(&(grid(at[0]), grid(at[1]))).cloned()
}

/// Builds the networks, replacement templates and vehicle bindings of `db` (module docs).
#[must_use]
#[allow(clippy::too_many_lines, reason = "one pass per stage, each commented")]
pub fn build(db: &RecordDb, opts: &TravelOptions) -> TravelBuild {
    let rows = kinds(db);
    let mut report = TravelReport::default();
    let mut cells: Vec<&Cell> = db.iter::<Cell>().map(|(_, c)| c).collect();
    cells.sort_by(|a, b| lc(&a.name).cmp(&lc(&b.name)).then(a.data.grid.cmp(&b.data.grid)));
    let cx = Ctx { cells };
    // A cell name a DODT may name, to its worldspace (an interior wins over a same-named exterior).
    let mut by_name: HashMap<String, WorldspaceId> = HashMap::new();
    for (i, c) in cx.cells.iter().enumerate() {
        if c.name.is_empty() {
            continue;
        }
        let e = by_name.entry(lc(&c.name));
        if c.is_interior() {
            e.insert_entry(cx.ws(i));
        } else {
            e.or_insert_with(exterior);
        }
    }

    // Providers (sorted by id) and the vehicle ids of every row.
    let providers: BTreeMap<String, &Npc> =
        db.iter::<Npc>().filter(|(_, n)| !n.travel_destinations.is_empty()).map(|(_, n)| (lc(&n.id), n)).collect();
    let vehicle_ids: HashSet<String> = rows.iter().flat_map(|(_, k)| k.vehicles.iter().map(|v| lc(v))).collect();
    let mut placed: HashMap<String, Vec<Placed<'_>>> = HashMap::new();
    let mut vehicles: HashMap<usize, Vec<Placed<'_>>> = HashMap::new();
    for (ci, cell) in cx.cells.iter().enumerate() {
        let mut refs: Vec<(&(u32, u32), &Reference)> = cell.references.iter().filter(|(_, r)| r.deleted != Some(true)).collect();
        refs.sort_by_key(|(k, _)| **k);
        for (&key, r) in refs {
            let id = lc(&r.id);
            if providers.contains_key(&id) {
                placed.entry(id.clone()).or_default().push(Placed { cell: ci, key, r });
            }
            if vehicle_ids.contains(&id) {
                vehicles.entry(ci).or_default().push(Placed { cell: ci, key, r });
            }
        }
    }

    // Pass 1: one stop per provider placement.
    let mut stops: Vec<StopB> = Vec::new();
    let mut provs: Vec<ProviderB<'_>> = Vec::new();
    let mut bindings = Vec::new();
    for (id, &npc) in &providers {
        let Some(spots) = placed.get(id) else {
            report.unplaced.push(id.clone());
            continue;
        };
        for (n, p) in spots.iter().enumerate() {
            let at = cx.at(p.cell, p.r.translation);
            let Some(kind) = kind_of(&cx, &rows, npc, &at, p.cell, &vehicles, opts.params.vehicle_bind_m) else {
                report.unkinded.push(id.clone());
                continue;
            };
            let name = &rows[kind].1.name;
            let key = StopKey::new(&if n == 0 { format!("{STOP_PREFIX}{name}:{id}") } else { format!("{STOP_PREFIX}{name}:{id}#{}", n + 1) });
            let own: HashSet<String> = rows[kind].1.vehicles.iter().map(|v| lc(v)).collect();
            if let Some((vid, i)) = nearest_vehicle(&cx, &vehicles, p.cell, &at, opts.params.vehicle_bind_m, |v| own.contains(v)) {
                let v = &vehicles[&p.cell][i];
                let vat = cx.at(p.cell, v.r.translation);
                bindings.push(VehicleBinding {
                    stop: key.clone(),
                    vehicle: vid,
                    reference: placement_id(&db.source(SourceId(v.key.0)).name, v.key.1),
                    distance_m: dist_m(&at, &vat).unwrap_or(0.0),
                    at: vat,
                });
            }
            let arrive = Pose { at: at.clone(), yaw: yaw(p.r.rotation) };
            stops.push(StopB { key, kind, board: Some(at), arrive, provider: Some(provs.len()), incoming: Vec::new(), routes_touching: 0 });
            let actor = ActorKey(placement_id(&db.source(SourceId(p.key.0)).name, p.key.1).0);
            provs.push(ProviderB { actor, id: id.clone(), npc, stop: stops.len() - 1, kind });
            report.by_kind.entry(name.clone()).or_default().providers += 1;
        }
    }

    // Pass 2: every entry becomes a route to the nearest same-kind provider stop within the radius, else to an arrival-only one.
    let merge = opts.params.stop_merge_m;
    let outside = exterior_names(db, &cx.cells);
    let mut names = BTreeMap::new();
    let mut routes: Vec<(usize, usize, TravelRoute)> = Vec::new();
    for prov in &provs {
        let (id, npc, from, kind) = (prov.id.clone(), prov.npc, prov.stop, prov.kind);
        let row = &rows[kind].1;
        let first_placement = !stops[from].key.0.as_str().contains('#');
        for (n, d) in npc.travel_destinations.iter().enumerate() {
            if first_placement {
                report.by_kind.entry(row.name.clone()).or_default().entries += 1;
            }
            let ws = if d.cell.is_empty() { Some(exterior()) } else { by_name.get(&lc(&d.cell)).cloned() };
            let Some(ws) = ws else {
                report.unknown_cells.push(format!("travel: unknown cell \"{}\" in {id} DODT #{n}", d.cell));
                continue;
            };
            let place = if d.cell.is_empty() { exterior_name(&outside, d.translation) } else { Some(d.cell.clone()) };
            let pose = Pose { at: Location::new(ws, world_pos(d.translation)), yaw: yaw(d.rotation) };
            let nearest = |provider_only: bool| {
                let mut best: Option<(f32, usize)> = None;
                for (si, s) in stops.iter().enumerate() {
                    if rows[s.kind].1.name != row.name || s.provider.is_some() != provider_only {
                        continue;
                    }
                    let spot = s.board.as_ref().unwrap_or(&s.arrive.at);
                    if let Some(dm) = dist_m(spot, &pose.at).filter(|&dm| dm <= merge) && best.is_none_or(|(b, _)| dm < b) {
                        best = Some((dm, si));
                    }
                }
                best.map(|(_, i)| i)
            };
            let target = nearest(true).or_else(|| nearest(false)).unwrap_or_else(|| {
                stops.push(StopB {
                    key: StopKey::new(&format!("{STOP_PREFIX}{}:arr:{id}#{n}", row.name)),
                    kind,
                    board: None,
                    arrive: pose.clone(),
                    provider: None,
                    incoming: Vec::new(),
                    routes_touching: 0,
                });
                report.by_kind.entry(row.name.clone()).or_default().arrival_only += 1;
                stops.len() - 1
            });
            if target == from {
                report.self_entries += 1;
                continue;
            }
            let board = stops[from].board.clone().expect("provider stops have a board point");
            let length_m = estimate_length_m(&board, &pose.at, opts.detour_ratio).unwrap_or(0.0);
            let mut tags: Vec<RecordId> = row.cue.iter().cloned().collect();
            if board.worldspace != exterior() {
                tags.push(RecordId::new(TAG_PROVIDER_INTERIOR));
            }
            let time_rule = if opts.modern { row.modern_time_rule.clone() } else { row.time_rule.clone() };
            if let Some(place) = place {
                names.entry((stops[from].key.clone(), stops[target].key.clone())).or_insert(place);
            }
            stops[target].incoming.push((dist_m(&board, &pose.at).unwrap_or(f32::MAX), pose.clone()));
            stops[from].routes_touching += 1;
            stops[target].routes_touching += 1;
            routes.push((
                from,
                target,
                TravelRoute {
                    from: stops[from].key.clone(),
                    to: stops[target].key.clone(),
                    directed: true,
                    mode: row.mode.clone(),
                    path: PathRef::Estimate { length_m },
                    arrive: Some(pose),
                    speed_mps: row.speed_mps,
                    price_rule: row.price_rule.clone(),
                    time_rule,
                    schedule: row.schedule.clone(),
                    tags,
                },
            ));
            report.by_kind.entry(row.name.clone()).or_default().routes += 1;
        }
    }

    // A provider stop's arrival is the incoming landing nearest its board point.
    for s in &mut stops {
        if s.board.is_some()
            && let Some((_, p)) = s.incoming.iter().min_by(|a, b| a.0.total_cmp(&b.0))
        {
            s.arrive = p.clone();
        }
    }
    report.orphans = stops.iter().filter(|s| s.routes_touching == 0).count();
    report.bindings = bindings.len();

    // Networks, operator slots and templates.
    let faces = faces(db);
    let mut networks: BTreeMap<RecordId, TravelNetwork> = BTreeMap::new();
    let mut templates = Vec::new();
    for s in &stops {
        let row = &rows[s.kind].1;
        let net = networks.entry(row.network.clone()).or_insert_with(|| TravelNetwork { kind: row.network.clone(), stops: Vec::new(), routes: Vec::new() });
        let operator = s.provider.map(|pi| {
            let template = RecordId::new(&format!("{OPERATOR_PREFIX}{}", s.key.0));
            templates.push((template.clone(), template_npc(db, &faces, provs[pi].npc, template.as_str(), s.key.0.as_str())));
            OperatorSlot { template, actor: Some(provs[pi].actor), status: OperatorStatus::Live }
        });
        net.stops.push(Stop { key: s.key.clone(), arrive: s.arrive.clone(), board: s.board.clone(), place: None, discover: sf_travel::Discover::Always, operator });
    }
    for (from, _, route) in routes {
        let net = rows[stops[from].kind].1.network.clone();
        networks.get_mut(&net).expect("the origin's network exists").routes.push(route);
    }
    TravelBuild { networks: networks.into_iter().collect(), templates, bindings, names, report }
}

/// The replacement operator of a provider stop: same race, sex, class, level and destinations; a face and hair drawn from
/// the race's parts by the stop key; no script, faction or id of the original; the class name as its name.
fn template_npc(db: &RecordDb, faces: &BTreeMap<(String, bool, bool), Vec<String>>, npc: &Npc, id: &str, key: &str) -> Npc {
    let female = npc.npc_flags.contains(NpcFlags::FEMALE);
    let pick = |hair: bool, salt: u64| {
        faces.get(&(lc(&npc.race), female, hair)).filter(|v| !v.is_empty()).map_or_else(String::new, |v| {
            let i = usize::try_from(seed(key).wrapping_add(salt) % v.len() as u64).unwrap_or(0);
            v[i].clone()
        })
    };
    let name = db.get::<Class>(&RecordId::new(&npc.class)).map_or_else(|| npc.class.clone(), |c| c.name.clone());
    Npc {
        id: id.to_owned(),
        name,
        race: npc.race.clone(),
        class: npc.class.clone(),
        head: pick(false, 0),
        hair: pick(true, 1),
        npc_flags: (npc.npc_flags & NpcFlags::FEMALE) | NpcFlags::AUTO_CALCULATE,
        data: NpcData { level: npc.data.level, ..NpcData::default() },
        travel_destinations: npc.travel_destinations.clone(),
        ..Npc::default()
    }
}
