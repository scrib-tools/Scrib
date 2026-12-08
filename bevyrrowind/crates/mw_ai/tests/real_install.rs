//! Pathgrids and wander planning on the real game data, around Balmora.
//! Skips (passes) when no Morrowind install is detected.

use mw_ai::{CellKey, PathGrids, Wander, WanderPlanner, WanderStep};
use mw_install::MorrowindInstall;
use mw_world::convert::{CELL_UNITS, UNIT_METERS_F64, world_pos};
use sf_records::RecordId;
use sf_vfs::Vfs;
use tes3::esp::{Cell, Npc, PathGrid};

/// Per interior: wanderers with grid nodes in range, their nearest-node
/// distances, and their homes.
type InteriorWanderers = std::collections::BTreeMap<String, (u32, Vec<f32>, Vec<[f32; 3]>)>;

fn is_balmora(name: &str) -> bool {
    name.to_ascii_lowercase().starts_with("balmora")
}

#[test]
#[allow(clippy::cast_precision_loss, clippy::too_many_lines)]
fn balmora_pathgrids_and_wanderers() {
    let Ok((install, _)) = MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return;
    };
    let vfs = mw_vfs::mount_install(&install, Vfs::builder()).unwrap().vfs;
    let content = mw_records::load(&vfs, &install.game_files()).unwrap();
    let db = &content.db;

    let grids = PathGrids::build(db);
    eprintln!(
        "{} pathgrids, {} empty, {} errors",
        grids.grids.len(),
        grids.empty,
        grids.errors.len()
    );
    assert!(grids.grids.len() > 1000, "{}", grids.grids.len());
    assert!(
        grids.errors.len() * 100 < grids.grids.len(),
        "{:?}",
        grids.errors
    );

    // Every Balmora pathgrid parses; exterior points fall inside their square.
    let (mut balmora, mut exterior, mut points, mut edges, mut one_way) = (0, 0, 0, 0, 0);
    for (_, grid) in db
        .iter::<PathGrid>()
        .filter(|(_, g)| is_balmora(&g.cell) && !g.points.is_empty())
    {
        let key = PathGrids::key_of(db, grid);
        let graph = grids
            .get(&key)
            .unwrap_or_else(|| panic!("{key:?} did not parse"));
        balmora += 1;
        points += graph.len();
        edges += graph.edge_count();
        one_way += graph.one_way_edges();
        assert!(
            graph
                .edges()
                .all(|(a, b)| a < graph.len() && b < graph.len())
        );
        if let CellKey::Exterior(gx, gy) = key {
            exterior += 1;
            let tol = 256.0;
            for p in graph.positions() {
                let e = p.to_f64() / UNIT_METERS_F64;
                let (x, y) = (e.x, -e.z);
                let (x0, y0) = (f64::from(gx) * CELL_UNITS, f64::from(gy) * CELL_UNITS);
                assert!(
                    (x0 - tol..=x0 + CELL_UNITS + tol).contains(&x)
                        && (y0 - tol..=y0 + CELL_UNITS + tol).contains(&y),
                    "{key:?}: point ({x}, {y}) outside its cell"
                );
            }
        }
    }
    eprintln!(
        "Balmora: {balmora} grids ({exterior} exterior), {points} points, {edges} edges ({one_way} one-way)"
    );
    assert!(balmora > 20 && exterior >= 2, "{balmora} / {exterior}");

    // Balmora NPCs with a wander radius: near their grid, and their goals
    // are reachable grid nodes within the radius of home.
    let mut rng = fastrand::Rng::with_seed(5);
    let (mut wanderers, mut with_nodes, mut grid_walks) = (0, 0, 0);
    let mut nearest_ext = Vec::new();
    // Interiors: (wanderers with grid nodes in range, nearest-node distances).
    let mut interiors = InteriorWanderers::new();
    for (_, cell) in db.iter::<Cell>().filter(|(_, c)| is_balmora(&c.name)) {
        for r in cell.references.values() {
            let Some(npc) = db.get::<Npc>(&RecordId::new(&r.id)) else {
                continue;
            };
            let Some(mut wander) = Wander::of_npc(npc).filter(|w| w.distance > 0.0) else {
                continue;
            };
            wanderers += 1;
            let home = world_pos(r.translation);
            let key = if cell.is_interior() {
                CellKey::of_cell(cell)
            } else {
                CellKey::exterior_at(home)
            };
            let Some(graph) = grids.get(&key) else {
                continue;
            };
            let nearest = graph
                .position(graph.nearest(home).unwrap())
                .delta_f32(home)
                .length();
            if !cell.is_interior() {
                nearest_ext.push(nearest);
            }
            if graph.within(home, wander.distance).is_empty() {
                continue;
            }
            with_nodes += 1;
            if cell.is_interior() {
                let e = interiors.entry(cell.name.clone()).or_default();
                e.0 += 1;
                e.1.push(nearest);
                e.2.push(home.delta_f32(sf_coords::WorldPos::ORIGIN).to_array().map(|v| -v));
            }
            wander.idle_chances = [0; 8];
            let planner = WanderPlanner::new(wander, home);
            if let WanderStep::Walk {
                nodes,
                via_grid: true,
            } = planner.next(Some(graph), home, &mut rng)
            {
                let goal = nodes.last().unwrap().pos;
                assert!(
                    home.delta_f32(goal).length() <= wander.distance + 1e-3,
                    "{}",
                    r.id
                );
                grid_walks += 1;
            }
        }
    }
    nearest_ext.sort_by(f32::total_cmp);
    let median = nearest_ext
        .get(nearest_ext.len() / 2)
        .copied()
        .unwrap_or(f32::NAN);
    eprintln!(
        "{wanderers} wandering NPCs, {with_nodes} with grid nodes in range, {grid_walks} grid walks; \
         exterior NPC to nearest node median {median:.2} m over {}",
        nearest_ext.len()
    );
    // Interior wanderers walk their cell's grid (interior points are
    // absolute, like interior references): homes sit on the grid.
    for (name, (n, nearest, homes)) in &interiors {
        let worst = nearest.iter().copied().fold(0.0_f32, f32::max);
        eprintln!(
            "interior {name}: {n} wanderers with nodes, nearest node <= {worst:.1} m, homes {homes:.1?}"
        );
    }
    assert!(!interiors.is_empty(), "no Balmora interior wanderers");
    let all: Vec<f32> = interiors.values().flat_map(|(_, d, _)| d.iter().copied()).collect();
    let near = all.iter().filter(|&&d| d < 8.0).count();
    assert!(near * 10 >= all.len() * 8, "{near} / {} interior homes near a node", all.len());
    assert!(wanderers >= 10, "{wanderers}");
    assert!(
        with_nodes * 10 >= wanderers * 7,
        "{with_nodes} / {wanderers}"
    );
    assert!(
        grid_walks * 10 >= with_nodes * 9,
        "{grid_walks} / {with_nodes}"
    );
    // The exterior offset rule: street NPCs stand near their grid.
    assert!(nearest_ext.len() >= 3 && median < 8.0, "median {median} m");
}

/// `AI27d` reachability: Balmora's streets have NPCs who shelter in a storm, and public interiors
/// they can walk into (a load door out to the exterior that is neither locked nor trapped).
#[test]
fn balmora_shelterers_and_public_interiors() {
    use mw_ai::{AmbientIndex, shelter_veto};
    use sf_ai::ActorKey;
    let Ok((install, _)) = MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return;
    };
    let vfs = mw_vfs::mount_install(&install, Vfs::builder()).unwrap().vfs;
    let content = mw_records::load(&vfs, &install.game_files()).unwrap();
    let db = &content.db;
    let index = AmbientIndex::build(db);
    eprintln!("shelterers {}, vetoed {:?}, public interiors {}", index.shelterers.len(), index.vetoed, index.public.len());

    // Street NPCs in Balmora's exterior squares (the cell records named Balmora).
    let mut street = 0;
    let mut sheltering = Vec::new();
    let mut classes = std::collections::BTreeMap::<String, (u32, u32)>::new();
    for (_, cell) in db.iter::<Cell>().filter(|(_, c)| !c.is_interior() && is_balmora(&c.name)) {
        for (&(source, refr_index), r) in &cell.references {
            let Some(npc) = db.get::<Npc>(&RecordId::new(&r.id)) else { continue };
            street += 1;
            let key = ActorKey(mw_world::ids::placement_id(&db.source(sf_records::SourceId(source)).name, refr_index).0);
            let shelters = index.shelterers.contains(&key);
            assert_eq!(shelters, shelter_veto(npc).is_none(), "{}", r.id);
            let e = classes.entry(npc.class.clone()).or_default();
            e.0 += 1;
            if shelters {
                e.1 += 1;
                sheltering.push(r.id.clone());
            }
        }
    }
    eprintln!("Balmora street NPCs {street}, sheltering {}: {sheltering:?}", sheltering.len());
    eprintln!("by class (placed, sheltering): {classes:?}");
    assert!(sheltering.len() >= 5, "{sheltering:?}");
    for (class, (_, n)) in &classes {
        let lower = class.to_ascii_lowercase();
        assert!(*n == 0 || !(lower.contains("guard") || lower.contains("ordinator")), "{class} shelters");
    }

    // Balmora's public interiors, each with an open way out.
    let mut reachable = Vec::new();
    for (_, cell) in db.iter::<Cell>().filter(|(_, c)| c.is_interior() && is_balmora(&c.name)) {
        if !index.public.contains(&mw_world::ids::interior(&cell.name)) {
            continue;
        }
        let open_out = cell.references.values().any(|r| {
            r.destination.as_ref().is_some_and(|d| d.cell.trim().is_empty())
                && r.lock_level.is_none_or(|l| l <= 0)
                && r.trap.as_deref().is_none_or(|t| t.trim().is_empty())
        });
        if open_out {
            reachable.push(cell.name.clone());
        }
    }
    reachable.sort();
    eprintln!("Balmora public interiors with an open door out: {reachable:?}");
    let has = |part: &str| reachable.iter().any(|n| n.to_ascii_lowercase().contains(part));
    assert!(reachable.len() >= 3, "{reachable:?}");
    assert!(has("temple") && has("guild of mages") && has("guild of fighters"), "{reachable:?}");
}

/// `AI27f` reachability: the data's round resolves on the real content. Seyda Neen's lamplighter
/// is a placed street NPC who also shelters; each of its lamps is a fire light the interaction
/// shell gives a light def (so it is registered and can be relit); and the walk to it finds ground.
/// The navmesh is not built here: the terrain under the lamp and the town's pathgrid nodes stand in
/// for it, inside the box the host searches around the lamp's origin.
#[test]
fn seyda_neen_lamp_round_resolves_to_registered_lamps_by_the_streets() {
    use mw_ai::{AmbientIndex, LampRoundsData};
    use sf_ai::ActorKey;
    use tes3::esp::{Light, LightFlags};
    let Ok((install, _)) = MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return;
    };
    let vfs = mw_vfs::mount_install(&install, Vfs::builder()).unwrap().vfs;
    let content = mw_records::load(&vfs, &install.game_files()).unwrap();
    let db = &content.db;
    let rounds = LampRoundsData::builtin().unwrap().resolve(db);
    eprintln!("lamp rounds: {:?}, skipped {:?}", rounds.rounds.iter().map(|r| (&r.town, r.lamps.len())).collect::<Vec<_>>(), rounds.skipped);
    assert!(rounds.skipped.is_empty(), "{:?}", rounds.skipped);
    let [round] = &rounds.rounds[..] else { panic!("{rounds:?}") };
    assert_eq!(round.town, "Seyda Neen");

    let grids = PathGrids::build(db);
    let mut lighter = None;
    let mut lamps = Vec::new();
    let mut cell_refs = Vec::new();
    let mut terrain = mw_world::terrain::HeightSampler::new(db);
    let mut nodes = Vec::new();
    for (_, cell) in db.iter::<Cell>().filter(|(_, c)| !c.is_interior() && c.name.eq_ignore_ascii_case("Seyda Neen")) {
        if let Some(graph) = grids.get(&CellKey::of_cell(cell)) {
            nodes.extend(graph.positions());
        }
        for (&(source, refr_index), r) in &cell.references {
            let p = mw_world::ids::placement_id(&db.source(sf_records::SourceId(source)).name, refr_index);
            if ActorKey(p.0) == round.lamplighter {
                lighter = Some(r.id.clone());
            }
            if round.lamps.contains(&p) {
                lamps.push((p, r.id.clone(), world_pos(r.translation)));
                cell_refs.push((p, r.translation));
            }
        }
    }
    assert_eq!(lighter.as_deref(), Some("eldafire"));
    assert!(AmbientIndex::build(db).shelterers.contains(&round.lamplighter), "the lamplighter walks the streets");
    assert_eq!(lamps.len(), round.lamps.len(), "every lamp placed in the town");
    assert_eq!(lamps.len(), 8);
    assert!(!nodes.is_empty(), "Seyda Neen has a pathgrid");
    let mut far = Vec::new();
    for (p, id, at) in &lamps {
        let light = db.get::<Light>(&RecordId::new(id)).unwrap();
        let flags = light.data.flags;
        #[allow(clippy::cast_precision_loss)]
        let facts = mw_interaction::LightFacts {
            radius_m: mw_world::convert::meters(light.data.radius as f32),
            fire: flags.contains(LightFlags::FIRE),
            carryable: flags.contains(LightFlags::CAN_CARRY),
            negative: flags.contains(LightFlags::NEGATIVE),
            off_by_default: flags.contains(LightFlags::OFF_BY_DEFAULT),
        };
        assert!(mw_interaction::light_def(&facts).is_some(), "{id} {p:?} gets no light def: {facts:?}");
        // The walk's target is the navmesh point in the host's box around the lamp's origin
        // (`sf_nav::DEFAULT_EXTENT`). Ground in that box: the terrain under the lamp, or a path
        // node (a street on a walkway or stairs) inside it.
        let ext = sf_nav::DEFAULT_EXTENT;
        let r = cell_refs.iter().find(|(q, _)| q == p).unwrap().1;
        let above_terrain = terrain.height(r[0], r[1]).map(|h| mw_world::convert::meters(r[2] - h));
        let node = nodes
            .iter()
            .map(|n| n.delta_f32(*at))
            .filter(|d| d.x.abs() <= ext.x && d.z.abs() <= ext.z && d.y.abs() <= ext.y)
            .min_by(|a, b| a.length().total_cmp(&b.length()));
        eprintln!("lamp {p:?} at {:?}: {above_terrain:?} m above terrain, path node in the box {node:?}", at.to_f64());
        // Else (`AI27e2`) the box under it, down to the hang height.
        let under = above_terrain.is_some_and(|h| (0.0..=LAMP_HANG_MAX_M).contains(&h));
        if !(above_terrain.is_some_and(|h| h.abs() <= ext.y) || node.is_some() || under) {
            far.push(*p);
        }
    }
    assert!(far.is_empty(), "lamps with no ground in the host's boxes: {far:?}");
}

/// `ai.ambient.lamp_hang_max_m`'s default (`mw_walkers_bevy::lamp_round::LAMP_HANG_MAX_M`; this
/// Bevy-free crate cannot name it).
const LAMP_HANG_MAX_M: f32 = 8.0;

/// `MA8c`: the schedule validator over Morrowind.esm with the builtin mod's patterns
/// (`bevyrrowind/base/records/schedules.ron`, applied here as the mod pipeline would: `mw_mods` depends on this crate).
#[test]
fn schedule_validator_report_over_the_real_install() {
    use std::collections::BTreeMap;

    use mw_ai::schedules::{ScheduleIndex, register_schedule_kinds, town_of};
    use sf_ai::ActorKey;
    use sf_records::{RecordFormat, SourceId, apply_record_file};
    let Ok((install, _)) = MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return;
    };
    let vfs = mw_vfs::mount_install(&install, Vfs::builder()).unwrap().vfs;
    let mut content = mw_records::load(&vfs, &install.game_files()).unwrap();
    let db = &mut content.db;
    register_schedule_kinds(db).unwrap();
    let builtin = db.add_source("mw", &[]);
    let text = &mw_base::GAME.text("records/schedules.ron");
    let outcome = apply_record_file(db, builtin, text, RecordFormat::Ron).unwrap();
    assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    let db = &content.db;
    let cal = sf_calendar::CalendarView::new(&sf_calendar::Calendar::default()).unwrap();
    let index = ScheduleIndex::build(db, &cal);
    for line in index.report_lines() {
        eprintln!("schedules: {line}");
    }
    assert!(index.bad_rules.is_empty(), "{:?}", index.bad_rules);
    let (mut balmora, mut guards, mut publicans) = (BTreeMap::<String, Vec<String>>::new(), 0, Vec::new());
    for (_, cell) in db.iter::<Cell>() {
        for (&(source, refr_index), reference) in &cell.references {
            let Some(npc) = db.get::<Npc>(&RecordId::new(&reference.id)) else { continue };
            let key = ActorKey(mw_world::ids::placement_id(&db.source(SourceId(source)).name, refr_index).0);
            if town_of(cell).eq_ignore_ascii_case("Balmora") && npc.class.eq_ignore_ascii_case("Publican") {
                publicans.push((npc.id.clone(), npc.script.clone(), index.schedules.contains_key(&key)));
            }
            let Some(sched) = index.schedules.get(&key) else { continue };
            assert_ne!(reference.deleted, Some(true));
            guards += usize::from(npc.class.eq_ignore_ascii_case("Guard"));
            if town_of(cell).eq_ignore_ascii_case("Balmora") {
                balmora.entry(sched.id.to_string()).or_default().push(npc.id.clone());
            }
        }
    }
    for (pattern, npcs) in &balmora {
        eprintln!("Balmora {pattern}: {} ({})", npcs.len(), npcs.join(", "));
    }
    eprintln!("Balmora publicans (id, script, scheduled): {publicans:?}");
    assert_eq!(guards, 0, "guards keep their posts");
    for pattern in ["mw.shop", "mw.commoner"] {
        assert!(balmora.get(pattern).is_some_and(|n| !n.is_empty()), "no Balmora NPC runs {pattern}: {balmora:?}");
    }
    // Every vanilla publican carries its tavern's room-rental script (`Pub_*`: renting is dialogue on the publican,
    // the room's cleanup needs it in the tavern's cell), so taverns never close, like Skyrim's innkeepers.
    assert!(publicans.len() >= 3, "{publicans:?}");
    assert!(publicans.iter().all(|(_, script, scheduled)| !script.is_empty() && !scheduled), "{publicans:?}");
}

/// AIL-2a2: the AI lab's cast (`data/ai/labs/ai-lab.ron`) passes the schedule vetoes on its patterns and the
/// lamplighter rule on the real records, so the lab's NPCs run what its stations show.
#[test]
fn the_ai_lab_cast_passes_the_vetoes() {
    use mw_ai::lab::AiLabData;
    use mw_ai::schedules::{QuestSafety, ScheduleIndex, register_schedule_kinds};
    use mw_ai::LampRounds;
    use sf_ai::ActorKey;
    use sf_records::{RecordFormat, apply_record_file};
    use sf_world::{Location, PlacementId, WorldspaceId};
    let Ok((install, _)) = MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return;
    };
    let vfs = mw_vfs::mount_install(&install, Vfs::builder()).unwrap().vfs;
    let mut content = mw_records::load(&vfs, &install.game_files()).unwrap();
    let db = &mut content.db;
    register_schedule_kinds(db).unwrap();
    let builtin = db.add_source("mw", &[]);
    let text = &mw_base::GAME.text("records/schedules.ron");
    assert!(apply_record_file(db, builtin, text, RecordFormat::Ron).unwrap().errors.is_empty());
    let db = &content.db;
    let cal = sf_calendar::CalendarView::new(&sf_calendar::Calendar::default()).unwrap();
    let safety = QuestSafety::build(db);
    let data = AiLabData::builtin("ai-lab").unwrap();
    let lab = WorldspaceId::new("level/ai-lab");
    let at = |x: f32| Location::new(lab.clone(), world_pos([x, 0.0, 0.0]));
    let mut index = ScheduleIndex::default();
    for (i, s) in (0u128..).zip(&data.schedules) {
        let npc = db.get::<Npc>(&RecordId::new(&s.actor)).unwrap_or_else(|| panic!("{} is no NPC record", s.actor));
        let pattern = RecordId::new(&s.pattern);
        let inserted = index.insert_placed(db, &cal, &safety, ActorKey(i), npc, &pattern, &at(0.0), Some(&at(500.0)));
        assert_eq!(inserted, Ok(()), "{} on {}", s.actor, s.pattern);
    }
    let round = data.lamp_round.unwrap();
    let npc = db.get::<Npc>(&RecordId::new(&round.lamplighter)).expect("lamplighter record");
    let lamps = (1u128..=6).map(PlacementId);
    assert_eq!(LampRounds::default().insert_placed("ai lab", npc, ActorKey(99), lamps), Ok(()));
}

/// `MA5`: the installed game's awareness settings are the fallbacks `mw_ai::awareness` ships (`OpenMW`'s editor
/// defaults); printed either way.
#[test]
fn awareness_settings_from_the_real_install_match_the_fallbacks() {
    use mw_ai::awareness::AwarenessGmst;
    let Ok((install, _)) = MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return;
    };
    let vfs = mw_vfs::mount_install(&install, Vfs::builder()).unwrap().vfs;
    let content = mw_records::load(&vfs, &install.game_files()).unwrap();
    let read = AwarenessGmst::from_db(&content.db);
    println!("awareness settings: {read:?}");
    assert_eq!(read, AwarenessGmst::default());
}

/// `AI21c`: the relation hook over the real NPC records. A guard (class Guard), a Hlaalu member who is no guard,
/// and an NPC of no faction meet a Hlaalu-owned object and an object the Hlaalu member owns: guard, faction-mate,
/// stranger; the owner is the owner. The records are found by their fields (printed), not hardcoded ids.
#[test]
fn relations_over_the_real_npc_records() {
    use glam::DVec3;
    use mw_ai::relations::{ActorTie, MwRelations, faction_key};
    use sf_ai::{ActorKey, Concern, ConcernId, ConcernKindId, ConcernRelation, RelationOf};
    use sf_coords::WorldPos;
    use sf_world::WorldspaceId;
    let Ok((install, _)) = MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return;
    };
    let vfs = mw_vfs::mount_install(&install, Vfs::builder()).unwrap().vfs;
    let content = mw_records::load(&vfs, &install.game_files()).unwrap();
    let db = &content.db;
    let find = |pred: &dyn Fn(&Npc) -> bool| db.iter::<Npc>().map(|(_, n)| n).find(|n| pred(n)).map(|n| (n.id.clone(), ActorTie::of(&n.class, &n.faction)));
    let is_guard = |n: &Npc| n.class.eq_ignore_ascii_case("guard");
    let (guard_id, guard) = find(&|n| is_guard(n)).expect("a guard record");
    let (mate_id, mate) = find(&|n| !is_guard(n) && n.faction.eq_ignore_ascii_case("hlaalu")).expect("a Hlaalu record");
    let (lone_id, lone) = find(&|n| !is_guard(n) && n.faction.trim().is_empty()).expect("a record of no faction");
    eprintln!("guard {guard_id}, Hlaalu {mate_id}, no faction {lone_id}");
    let guards = db.iter::<Npc>().filter(|(_, n)| is_guard(n)).count();
    eprintln!("{guards} guard records");
    assert!(guard.guard && !mate.guard && !lone.guard);
    assert_eq!(mate.faction, faction_key("Hlaalu"));
    assert_eq!(lone.faction, None);
    let (g, m, l) = (ActorKey(1), ActorKey(2), ActorKey(3));
    let mut r = MwRelations::default();
    r.set(g, guard);
    r.set(m, mate);
    r.set(l, lone);
    let concern = |owner: Option<ActorKey>, owner_group: Option<u64>| Concern {
        id: ConcernId(0),
        kind: ConcernKindId(0),
        object: None,
        room: None,
        owner,
        owner_group,
        space: WorldspaceId::new("w"),
        at: WorldPos::from_f64(DVec3::ZERO),
        culprit: None,
        known_by: Vec::new(),
        severity: 0.5,
        born: 0,
        last: 0,
        ttl_s: 60.0,
        count: 1,
        claimed_by: None,
    };
    let hlaalu_door = concern(None, faction_key("hlaalu"));
    assert_eq!(r.relation(g, &hlaalu_door), ConcernRelation::Guard);
    assert_eq!(r.relation(m, &hlaalu_door), ConcernRelation::Faction);
    assert_eq!(r.relation(l, &hlaalu_door), ConcernRelation::Stranger);
    let mates_chest = concern(Some(m), None);
    assert_eq!(r.relation(m, &mates_chest), ConcernRelation::Owner);
    assert_eq!(r.relation(g, &mates_chest), ConcernRelation::Guard);
    assert_eq!(r.relation(l, &mates_chest), ConcernRelation::Stranger);
}

/// `AI49` reachability: every NPC of the real content gets a temperament from the shipped rows
/// (`bevyrrowind/base/records/temperaments.ron` over `sf_ai`'s five), through the same keys the game asks; prints the
/// spread.
#[test]
fn every_real_npc_class_has_a_temperament() {
    use mw_ai::relations::ActorTie;
    let Ok((install, _)) = MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return;
    };
    let vfs = mw_vfs::mount_install(&install, Vfs::builder()).unwrap().vfs;
    let content = mw_records::load(&vfs, &install.game_files()).unwrap();
    let mut rows = sf_records::RecordDb::new();
    sf_ai::register_concern_kinds(&mut rows).unwrap();
    let source = rows.add_source("rows", &[]);
    assert!(sf_ai::apply_default_concerns(&mut rows, source).unwrap().errors.is_empty());
    let text = &mw_base::GAME.text("records/temperaments.ron");
    let out = sf_records::apply_record_file(&mut rows, source, text, sf_records::RecordFormat::Ron).unwrap();
    assert!(out.errors.is_empty(), "{:?}", out.errors);
    let (t, errors) = sf_ai::Temperaments::from_db(&rows);
    assert!(errors.is_empty(), "{errors:?}");
    let mut spread: std::collections::BTreeMap<&str, u32> = std::collections::BTreeMap::new();
    let mut missing = std::collections::BTreeSet::new();
    for (id, npc) in content.db.iter::<Npc>() {
        match ActorTie::with_temperament(&npc.class, &npc.faction, id.as_str(), &t).temperament {
            Some(p) => *spread.entry(t.name(p).unwrap()).or_default() += 1,
            None => {
                missing.insert(npc.class.to_ascii_lowercase());
            }
        }
    }
    eprintln!("temperaments of {} NPC records: {spread:?}", content.db.iter::<Npc>().count());
    assert!(missing.is_empty(), "classes without a temperament row: {missing:?}");
    assert_eq!(spread.len(), 5, "every shipped temperament is used");
}

/// LF-3: every `Do` window of Balmora's and Seyda Neen's scheduled NPCs lies in a place of the shipped rules that offers at
/// least two things for its occasion; printed: who is in which, and what it holds.
#[test]
fn scheduled_npcs_have_places_that_offer_something() {
    use std::collections::BTreeMap;

    use mw_ai::schedules::{ScheduleIndex, register_schedule_kinds, town_of};
    use sf_ai::place::{Areas, PlaceKinds};
    use sf_ai::{ActorKey, WindowAct};
    use sf_records::{RecordFormat, SourceId, apply_record_file};
    let Ok((install, _)) = MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return;
    };
    let vfs = mw_vfs::mount_install(&install, Vfs::builder()).unwrap().vfs;
    let mut content = mw_records::load(&vfs, &install.game_files()).unwrap();
    let db = &mut content.db;
    register_schedule_kinds(db).unwrap();
    let builtin = db.add_source("mw", &[]);
    for file in ["records/schedules.ron", "records/places.ron"] {
        let outcome = apply_record_file(db, builtin, &mw_base::GAME.text(file), RecordFormat::Ron).unwrap();
        assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    }
    let db = &content.db;
    let (kinds, issues) = PlaceKinds::from_db(db);
    assert!(issues.is_empty(), "{issues:?}");
    let (found, bad) = mw_ai::places::areas(db);
    assert!(bad.is_empty(), "{bad:?}");
    let (mut areas, mut of) = (Areas::default(), BTreeMap::<String, usize>::new());
    for a in found {
        *of.entry(a.kind.to_string()).or_default() += 1;
        areas.insert(a);
    }
    eprintln!("areas: {of:?}");
    let cal = sf_calendar::CalendarView::new(&sf_calendar::Calendar::default()).unwrap();
    let index = ScheduleIndex::build(db, &cal);
    let mut seen = 0;
    for (_, cell) in db.iter::<Cell>().filter(|(_, c)| ["Balmora", "Seyda Neen"].iter().any(|t| town_of(c).eq_ignore_ascii_case(t))) {
        for (&(source, refr_index), reference) in &cell.references {
            let key = ActorKey(mw_world::ids::placement_id(&db.source(SourceId(source)).name, refr_index).0);
            let Some(sched) = index.schedules.get(&key) else { continue };
            for (i, w) in sched.windows.iter().enumerate() {
                let (WindowAct::Do { radius_m, .. }, Some(occasion)) = (&w.act, &w.occasion) else { continue };
                let here: Vec<_> = areas.in_range(&w.place, *radius_m).collect();
                let offers = here.iter().flat_map(|a| kinds.offers(&a.kind).unwrap().values()).filter(|o| o.occasions.contains(occasion)).count();
                let names: Vec<String> = here.iter().map(|a| format!("{} ({}, {:.0} m)", a.kind, a.id, a.reach_m)).collect();
                eprintln!("{} in {:?}, {} window {i} {occasion}: {offers} offers of {names:?}", reference.id, cell.name, sched.id);
                assert!(offers >= 2, "{} has nothing to do for {occasion}", reference.id);
                seen += 1;
            }
        }
    }
    assert!(seen > 10, "{seen} windows");
}
