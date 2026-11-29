//! `MA8d`: the game's schedules over the real content, and the switch.

use bevy::ecs::system::RunSystemOnce;
use mw_ai::schedules::{SCHEDULES, register_schedule_kinds, town_of};
use mw_walkers_bevy::directives::{Renewing, seed_stack};
use mw_walkers_bevy::schedule_edges::seed_schedule;
use sf_ai::{ActorKey, DirectiveKind, DirectiveSource, DirectiveStack, GameTime};
use sf_ai_bevy::{AiDirectives, AiLogical, AiScheduleEdges, AiSchedules, apply_schedule_edges};
use sf_records::{RecordFormat, RecordId, SourceId, apply_record_file};
use sf_sky_bevy::GameInstant;
use sf_tunables_bevy::Value;
use sf_vfs::Vfs;
use sf_world::Location;
use tes3::esp::{Cell, Npc};

use super::*;

/// No package target resolves (the test seeds one NPC alone).
struct NoTargets;

impl mw_ai::packages::PackageResolver for NoTargets {
    fn actor(&self, _: &str) -> Option<ActorKey> {
        None
    }
    fn placement(&self, _: &str) -> Option<sf_world::PlacementId> {
        None
    }
}

/// The switch's app: [`ScheduleSwitch`] over `rules` and the tunable, at its default.
fn switch_app(rules: MorrowindSchedules, cal: CalendarView) -> App {
    let mut app = App::new();
    let id = app.add_tunable(&SCHEDULES).id();
    app.insert_resource(ScheduleSwitch { id, rules, cal });
    app
}

/// The installed game's record db, or `None` (printed) without an install.
fn real_db() -> Option<(mw_install::MorrowindInstall, RecordDb)> {
    let Ok((install, _)) = mw_install::MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return None;
    };
    let vfs = mw_vfs::mount_install(&install, Vfs::builder()).unwrap().vfs;
    let content = mw_records::load(&vfs, &install.game_files()).unwrap();
    Some((install, content.db))
}

/// `db` with the builtin mod's schedule records applied (`mw_mods/data/records/schedules.ron`).
fn db_with_schedules(db: &mut RecordDb) -> &RecordDb {
    register_schedule_kinds(db).unwrap();
    let builtin = db.add_source("mw", &[]);
    let text = include_str!("../../mw_mods/data/records/schedules.ron");
    let outcome = apply_record_file(db, builtin, text, RecordFormat::Ron).unwrap();
    assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    db
}

/// A scheduled NPC placed in a Balmora cell.
struct Scheduled {
    pattern: String,
    key: ActorKey,
    npc: RecordId,
    post: Location,
}

/// Every NPC placed in a Balmora cell (`town_of`) that `rules` schedules, by key.
fn balmora_scheduled(db: &RecordDb, rules: &MorrowindSchedules) -> Vec<Scheduled> {
    let mut out: Vec<Scheduled> = db
        .iter::<Cell>()
        .filter(|(_, c)| town_of(c).eq_ignore_ascii_case("Balmora"))
        .flat_map(|(_, c)| c.references.iter().map(move |(k, r)| (c, k, r)))
        .filter_map(|(c, &(source, refr_index), r)| {
            db.get::<Npc>(&RecordId::new(&r.id))?;
            let key = ActorKey(mw_world::ids::placement_id(&db.source(SourceId(source)).name, refr_index).0);
            let sched = rules.index.schedules.get(&key)?;
            let post = Location::new(mw_world::ids::worldspace_of(c), mw_world::convert::world_pos(r.translation));
            Some(Scheduled { pattern: sched.id.to_string(), key, npc: RecordId::new(&r.id), post })
        })
        .collect();
    out.sort_by_key(|s| s.key);
    out
}

fn sync(app: &mut App) -> bool {
    app.world_mut().run_system_once(sync_schedules).unwrap();
    app.world().contains_resource::<AiSchedules>()
}

/// Over the real install with the builtin schedule records: the first resolved Balmora shopkeeper
/// (lowest placement), seeded at 07:59, has the bed pair (`go_to` + `use_near`) above its record packages (the
/// shop's night window is 20-08); the edges push the post pair (`go_to` + `stay_near` at its placement) at
/// 08:00 and the bed pair again at 20:00. The switch on by default inserts `AiSchedules`; off removes it, and the
/// same NPC's stack then stays its record packages at all three times. Skips without an install.
#[test]
fn real_install_a_balmora_shopkeeper_keeps_hours_unless_the_switch_is_off() {
    let Some((_, mut db)) = real_db() else { return };
    let db = db_with_schedules(&mut db);
    let cal = crate::ai_ambient::ai_calendar(db).unwrap();
    let rules = build(db, &cal);

    // The first resolved Balmora shopkeeper: (key, record id, placement).
    let Scheduled { key, npc, post: home, .. } =
        balmora_scheduled(db, &rules).into_iter().find(|s| s.pattern == "mw.shop").expect("a scheduled Balmora shopkeeper");
    let sched = rules.index.schedules[&key].clone();
    let bed = sched.windows.iter().find(|w| matches!(w.act, sf_ai::WindowAct::Use { .. })).expect("a bed window").place.clone();
    eprintln!("{npc} ({key:?}): post {:?}, bed {:?}", home.pos, bed);

    let mut app = switch_app(rules, cal);
    assert!(sync(&mut app), "the switch is on by default");
    let schedules = app.world_mut().remove_resource::<AiSchedules>().unwrap();

    // Day 1 (the calendar's days are 24 h).
    let t = |h: u64, m: u64| GameInstant(((24 + h) * 60 + m) * 60_000);
    let seeded = |now: GameInstant, schedules: Option<&AiSchedules>| -> DirectiveStack {
        let packages = &db.get::<Npc>(&npc).unwrap().ai_packages;
        let ctx = mw_ai::packages::PackageCtx { actor: npc.clone(), home: home.clone(), resolver: &NoTargets };
        let (mut stack, _) = seed_stack(key, GameTime::from(now), mw_ai::packages::directives(packages, &ctx));
        seed_schedule(&mut stack, schedules, now, &Renewing::default(), &mut Vec::new());
        stack
    };
    let sources = |s: &DirectiveStack| s.iter().map(|d| (d.spec.kind.name(), d.spec.source)).collect::<Vec<_>>();
    let record_only = sources(&seeded(t(7, 59), None));
    assert!(record_only.iter().all(|(_, s)| *s == DirectiveSource::Record), "{record_only:?}");

    // Each time: the stack's sources and the top GoTo's goal, given `schedules`.
    let run = |schedules: Option<&AiSchedules>| {
        let mut directives = AiDirectives::default();
        directives.insert(seeded(t(7, 59), schedules));
        let (mut edges, mut store, policy, mut events) = (AiScheduleEdges::default(), AiLogical::default(), Renewing::default(), Vec::new());
        let mut out = Vec::new();
        for now in [t(7, 59), t(8, 0), t(20, 0)] {
            apply_schedule_edges(&mut edges, &mut directives, &mut store, schedules, false, now, &policy, &mut events);
            let s = directives.get(key).unwrap();
            let goal = match &s.top().unwrap().spec.kind {
                DirectiveKind::GoTo(goal) => Some(goal.clone()),
                _ => None,
            };
            out.push((sources(s), goal));
        }
        out
    };

    let on = run(Some(&schedules));
    eprintln!("on: {:?}", on.iter().map(|(s, _)| s).collect::<Vec<_>>());
    let bed_pair = [("go_to", DirectiveSource::Schedule), ("use_near", DirectiveSource::Schedule)];
    assert_eq!(on[0].0[..2], bed_pair, "07:59: still the night's bed window (20-08), from seed");
    assert_eq!(on[0].0[2..], record_only[..]);
    assert_eq!(on[0].1.as_ref(), Some(&bed), "07:59: to the bed");
    assert_eq!(on[1].0[..2], [("go_to", DirectiveSource::Schedule), ("stay_near", DirectiveSource::Schedule)]);
    assert_eq!(on[1].0[2..], record_only[..], "08:00: the post pair above the record packages");
    assert_eq!(on[1].1.as_ref(), Some(&home), "08:00: to the post");
    assert_eq!(on[2].0[..2], bed_pair);
    assert_eq!(on[2].0[2..], record_only[..], "20:00: the bed pair replaces the post pair");
    assert_eq!(on[2].1.as_ref(), Some(&bed), "20:00: to the bed");

    // Off: the resource goes, the stacks stay the record packages.
    app.insert_resource(schedules);
    let id = app.world().resource::<ScheduleSwitch>().id;
    app.world_mut().resource_mut::<Tunables>().set(id.into(), Value::Bool(false)).unwrap();
    assert!(!sync(&mut app), "off removes AiSchedules");
    let off = run(None);
    assert!(off.iter().all(|(s, goal)| *s == record_only && goal.is_none()), "{off:?}");
    // And back on.
    app.world_mut().resource_mut::<Tunables>().set(id.into(), Value::Bool(true)).unwrap();
    assert!(sync(&mut app), "on inserts it again");
}

/// The family of a bed's lying slot (`mw_interaction` bed defs).
const BED_LIE: &str = "bed.lie";

/// `MA8e` reachability for the owner's Balmora day check (AI-4): every Balmora NPC the game schedules
/// (no vanilla publican is, `MA8c`) gets a route from its post to its bed on the real door graph, and,
/// with a bake, its bed's def has a `bed.lie` slot. Vanilla house doors are locked (the commoners'
/// own, `lock 30`, no key), so the route admits a locked door only when this NPC owns it or carries
/// its key (the Creation Kit rule: an actor passes a locked door it owns or has the key to, `MA8g`
/// builds it into the game's routes); every other refused door stays shut. Per NPC and per pattern
/// counts printed (with and without the owner rule). Skips without an install; the slot half skips
/// without a bake.
#[test]
fn real_install_balmora_scheduled_npcs_reach_a_bed_they_can_lie_in() {
    use std::collections::{BTreeMap, HashMap};
    use std::sync::Arc;

    use mw_ai::PathGrids;
    use sf_nav::{RouteRules, TraverseTimes};
    use sf_world::{LinkId, PlacementId};

    use crate::nav_links::{ApproachCounts, DOOR_APPROACH_M, door_states, link_rules, refused_doors};

    let Some((install, mut db)) = real_db() else { return };
    let db = db_with_schedules(&mut db);
    let cal = crate::ai_ambient::ai_calendar(db).unwrap();
    let rules = build(db, &cal);
    let links = mw_doors_bevy::WorldLinks::build(db).links;
    let grids = Arc::new(PathGrids::build(db));
    let graph = link_rules(grids, DOOR_APPROACH_M.default_value(), Arc::new(ApproachCounts::default())).build(&links);
    let refused = refused_doors(db).doors;
    let states = door_states(&links, &refused);

    // Locked load doors: placement -> (owner, key), lowercase.
    let mut locked: HashMap<PlacementId, (Option<String>, Option<String>)> = HashMap::new();
    for (_, cell) in db.iter::<Cell>() {
        for (&(source, refr_index), r) in &cell.references {
            if r.destination.is_some() && r.lock_level.is_some_and(|l| l > 0) {
                let low = |s: &Option<String>| s.as_deref().map(str::to_ascii_lowercase).filter(|s| !s.trim().is_empty());
                locked.insert(mw_world::ids::placement_id(&db.source(SourceId(source)).name, refr_index), (low(&r.owner), low(&r.key)));
            }
        }
    }
    // The links `npc` may open: every refused end is a locked door it owns or holds the key to.
    let openable = |npc: &RecordId| -> Vec<LinkId> {
        let id = npc.as_str().to_ascii_lowercase();
        let carried: Vec<String> =
            db.get::<Npc>(npc).map(|n| n.inventory.iter().map(|(_, item)| item.to_ascii_lowercase()).collect()).unwrap_or_default();
        let opens = |door: Option<PlacementId>| {
            let Some(door) = door.filter(|d| refused.contains(d)) else { return true };
            locked.get(&door).is_some_and(|(owner, key)| owner.as_deref() == Some(&id) || key.as_ref().is_some_and(|k| carried.contains(k)))
        };
        links.iter().filter(|l| states.state(l.id()) == sf_nav::DoorState::Locked && opens(l.a.door) && opens(l.b.door)).map(sf_world::DoorLink::id).collect()
    };

    // The baked defs (the bed's slot half), when there is a bake.
    let defs = mw_bake::default_cache_root()
        .and_then(|root| sf_bake::Store::open(root).ok())
        .and_then(|store| store.load_manifest(&mw_bake::profile_name(&install)).ok().map(|m| mw_interaction_bevy::load_defs(&store, &m)))
        .filter(|defs| !defs.0.is_empty());
    if defs.is_none() {
        eprintln!("no bake for this install: the bed.lie half is skipped");
    }
    // The base record placed at `at` (a bed's location is its placement's).
    let base_at = |at: &Location| -> Option<String> {
        db.iter::<Cell>().filter(|(_, c)| mw_world::ids::worldspace_of(c) == at.worldspace).find_map(|(_, c)| {
            c.references.values().find(|r| mw_world::convert::world_pos(r.translation) == at.pos).map(|r| r.id.clone())
        })
    };

    // pattern -> (NPCs, routed without the owner rule, routed with it, bed.lie)
    let mut counts: BTreeMap<String, [usize; 4]> = BTreeMap::new();
    let scheduled = balmora_scheduled(db, &rules);
    for s in &scheduled {
        let sched = &rules.index.schedules[&s.key];
        let bed = &sched.windows.iter().find(|w| matches!(w.act, sf_ai::WindowAct::Use { .. })).expect("a bed window").place;
        let never = |_: LinkId| false;
        let today = graph.route(&s.post, bed, &|id| states.state(id), &RouteRules { speed_mps: 1.5, traverse: TraverseTimes::default(), unlock: &never });
        let mine = openable(&s.npc);
        let owner = |id: LinkId| mine.contains(&id);
        let route = graph.route(&s.post, bed, &|id| states.state(id), &RouteRules { speed_mps: 1.5, traverse: TraverseTimes::default(), unlock: &owner });
        let bed_id = base_at(bed);
        let lie = defs.as_ref().map(|defs| {
            bed_id.as_ref().and_then(|id| defs.get(&RecordId::new(id))).is_some_and(|def| def.slots.iter().any(|slot| slot.clips.0 == BED_LIE))
        });
        let doors = |r: &Option<sf_nav::WorldRoute>| r.as_ref().map_or_else(|| "no route".to_owned(), |r| format!("{} door(s)", r.legs.len()));
        eprintln!(
            "{} {}: {} -> bed in {} ({}): {} ({} without the owner rule), bed.lie {lie:?}",
            s.pattern,
            s.npc,
            s.post.worldspace,
            bed.worldspace,
            bed_id.as_deref().unwrap_or("?"),
            doors(&route),
            doors(&today),
        );
        let c = counts.entry(s.pattern.clone()).or_default();
        c[0] += 1;
        c[1] += usize::from(today.is_some());
        c[2] += usize::from(route.is_some());
        c[3] += usize::from(lie == Some(true));
        let route = route.unwrap_or_else(|| panic!("{} ({}): no route from its post to its bed", s.npc, s.pattern));
        for leg in &route.legs {
            assert!(
                states.state(leg.link) != sf_nav::DoorState::Locked || mine.contains(&leg.link),
                "{}: the route takes a door it may not open",
                s.npc
            );
        }
        assert_ne!(lie, Some(false), "{} ({}): its bed has no {BED_LIE} slot", s.npc, s.pattern);
    }
    for (pattern, [n, today, routed, lie]) in &counts {
        eprintln!("Balmora {pattern}: {n} scheduled, {routed} route post -> bed ({today} without the owner rule), {lie} beds with a {BED_LIE} slot");
    }
    for pattern in ["mw.shop", "mw.commoner"] {
        assert!(counts.contains_key(pattern), "no Balmora NPC runs {pattern}");
    }
    assert!(!counts.contains_key("mw.tavern"), "no vanilla publican is scheduled (MA8c)");
}
