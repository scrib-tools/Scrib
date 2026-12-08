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
    app.insert_resource(ScheduleSwitch::new(id, rules, cal));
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

/// `db` with the builtin mod's schedule records applied (`bevyrrowind/base/records/schedules.ron`).
fn db_with_schedules(db: &mut RecordDb) -> &RecordDb {
    register_schedule_kinds(db).unwrap();
    let builtin = db.add_source("mw", &[]);
    let text = &mw_base::GAME.text("records/schedules.ron");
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
            let sched = rules.index().schedules.get(&key)?;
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
/// shop's night window is 22-08); the edges push the post pair (`go_to` + `do` at its placement) at
/// 08:00, the evening's at its bed at 20:00 and the bed pair again at 22:00. The switch on by default inserts `AiSchedules`; off removes it, and the
/// same NPC's stack then stays its record packages at all four times. Skips without an install.
#[test]
fn real_install_a_balmora_shopkeeper_keeps_hours_unless_the_switch_is_off() {
    let Some((_, mut db)) = real_db() else { return };
    let db = db_with_schedules(&mut db);
    let cal = crate::ai_ambient::ai_calendar(db).unwrap();
    let rules = build(db, &cal);

    // The first resolved Balmora shopkeeper: (key, record id, placement).
    let Scheduled { key, npc, post: home, .. } =
        balmora_scheduled(db, &rules).into_iter().find(|s| s.pattern == "mw.shop").expect("a scheduled Balmora shopkeeper");
    let sched = rules.index().schedules[&key].clone();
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
        for now in [t(7, 59), t(8, 0), t(20, 0), t(22, 0)] {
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
    assert_eq!(on[0].0[..2], bed_pair, "07:59: still the night's bed window (22-08), from seed");
    assert_eq!(on[0].0[2..], record_only[..]);
    assert_eq!(on[0].1.as_ref(), Some(&bed), "07:59: to the bed");
    let do_pair = [("go_to", DirectiveSource::Schedule), ("do", DirectiveSource::Schedule)];
    assert_eq!(on[1].0[..2], do_pair);
    assert_eq!(on[1].0[2..], record_only[..], "08:00: the post pair above the record packages");
    assert_eq!(on[1].1.as_ref(), Some(&home), "08:00: to the post");
    assert_eq!(on[2].0[..2], do_pair);
    assert_eq!(on[2].0[2..], record_only[..], "20:00: the evening's pair replaces the post pair");
    assert_eq!(on[2].1.as_ref(), Some(&bed), "20:00: home, where the bed is");
    assert_eq!(on[3].0[..2], bed_pair);
    assert_eq!(on[3].0[2..], record_only[..], "22:00: the bed pair replaces the evening's");
    assert_eq!(on[3].1.as_ref(), Some(&bed), "22:00: to the bed");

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

/// The patterns of who owns no bed (`schedules.ron`).
const NO_BED: [&str; 2] = ["mw.shop_no_bed", "mw.commoner_no_bed"];

/// `MA8e` reachability for the owner's Balmora day check (AI-4): every Balmora NPC the game schedules with a bed
/// (no vanilla publican is, `MA8c`) gets a route from its post to its bed on the real door graph, and,
/// with a bake, its bed's def has a `bed.lie` slot. Vanilla house doors are locked (the commoners'
/// own, `lock 30`, no key), so the route reads the doors as this NPC does (`DoorOpeners`, `MA8g1`: a
/// locked door it owns, whose faction it is in at rank, or whose key it carries reads closed; the Creation
/// Kit rule); every other refused door stays shut. Per NPC and per pattern
/// counts printed (with and without the owner rule). Skips without an install; the slot half skips
/// without a bake.
#[test]
fn real_install_balmora_scheduled_npcs_reach_a_bed_they_can_lie_in() {
    use std::collections::BTreeMap;
    use std::sync::Arc;

    use mw_ai::PathGrids;
    use mw_walkers_bevy::door_openers::Opener;
    use sf_nav::{RouteRules, TraverseTimes};
    use sf_world::LinkId;

    use crate::nav_links::{ApproachCounts, DOOR_APPROACH_M, door_openers, door_states, link_rules, refused_doors};

    let Some((install, mut db)) = real_db() else { return };
    let db = db_with_schedules(&mut db);
    let cal = crate::ai_ambient::ai_calendar(db).unwrap();
    let rules = build(db, &cal);
    let links = mw_doors_bevy::WorldLinks::build(db).links;
    let grids = Arc::new(PathGrids::build(db));
    let graph = link_rules(grids, DOOR_APPROACH_M.default_value(), Arc::new(ApproachCounts::default())).build(&links);
    let refused = refused_doors(db);
    let states = door_states(&links, &refused.doors);
    let openers = door_openers(&links, &refused);
    eprintln!("{} locked links open for their owners or key holders", openers.0.len());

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
        let sched = &rules.index().schedules[&s.key];
        let bed = sched.windows.iter().find(|w| matches!(w.act, sf_ai::WindowAct::Use { .. })).map(|w| &w.place);
        // Who owns no bed in town stays by its post at night; every other pattern has a bed.
        assert_eq!(bed.is_none(), NO_BED.contains(&s.pattern.as_str()), "{} ({}): bed window {bed:?}", s.npc, s.pattern);
        let Some(bed) = bed else { continue };
        let never = |_: LinkId| false;
        let today = graph.route(&s.post, bed, &|id| states.state(id), &RouteRules { speed_mps: 1.5, traverse: TraverseTimes::default(), unlock: &never });
        let opener = Opener::of_npc(db.get::<Npc>(&s.npc).expect("the NPC record"));
        let door = |id: LinkId| openers.state_for(id, states.state(id), Some(&opener));
        let route = graph.route(&s.post, bed, &door, &RouteRules { speed_mps: 1.5, traverse: TraverseTimes::default(), unlock: &never });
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
                openers.state_for(leg.link, states.state(leg.link), Some(&opener)) != sf_nav::DoorState::Locked,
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

/// AIX-1 over the real install: the game's schedules (`add`) come staggered by `ai.schedule.offset_max_s`, so
/// Balmora's shops no longer all close on the same minute; an override through the store rebuilds the rules
/// (`sync_stagger`) and replaces `AiSchedules`; at 0 every shop is back on the pattern's 20:00. Skips without an
/// install.
#[test]
fn real_install_balmora_shops_close_on_staggered_minutes_and_the_tunable_rebuilds_them() {
    use sf_ai::ScheduleRules;

    let Some((_, mut db)) = real_db() else { return };
    let db = db_with_schedules(&mut db);
    let mut app = App::new();
    add(&mut app, db);
    // Each Balmora shopkeeper's closing minute under the rules in force.
    let closing = |app: &App| -> std::collections::BTreeSet<u32> {
        let rules = &app.world().resource::<ScheduleSwitch>().rules;
        balmora_scheduled(db, rules)
            .iter()
            .filter(|s| s.pattern == "mw.shop")
            .map(|s| rules.schedule_of(s.key).expect("scheduled").windows[0].to.0)
            .collect()
    };
    assert_eq!(app.world().resource::<ScheduleSwitch>().rules.stagger_max_min(), 20, "20 game minutes by default");
    let staggered = closing(&app);
    assert!(staggered.len() > 1, "Balmora's shops close on {staggered:?}");
    assert!(staggered.iter().all(|m| (19 * 60 + 40..=20 * 60 + 20).contains(m)), "{staggered:?}");

    assert!(sync(&mut app), "schedules on");
    let id = app.world().resource::<ScheduleStagger>().0;
    app.world_mut().resource_mut::<Tunables>().set(id.into(), Value::Float(0.0)).unwrap();
    app.world_mut().run_system_once(sync_stagger).unwrap();
    assert_eq!(closing(&app), [20 * 60].into_iter().collect(), "no stagger: all at 20:00");
    let shop = balmora_scheduled(db, &app.world().resource::<ScheduleSwitch>().rules).into_iter().find(|s| s.pattern == "mw.shop").expect("a shop");
    let live = app.world().resource::<AiSchedules>().rules().schedule_of(shop.key).expect("scheduled").windows[0].to;
    assert_eq!(live, sf_ai::DayMinute::hm(20, 0), "AiSchedules replaced: the running rules are the new ones");
}

/// AIX-3 live reload: a placed shopkeeper (an extender, as the AI lab feeds its cast) on `mw.shop`; the record
/// files reload with the shop's day moved to 08-22 and its post window ends at 22:00 (21:00 now falls in it), the
/// live `AiSchedules` replaced and the extender's NPC kept; a reload that reported record errors (its db empty,
/// as a file that failed to parse applies nothing) keeps the old schedules.
#[test]
fn a_record_reload_moves_a_pattern_s_hours_live_and_a_broken_one_keeps_the_old() {
    let text = &mw_base::GAME.text("records/schedules.ron");
    let edited = text
        .replace(r#"(from: "08:00", to: "20:00", place: Anchor("post")"#, r#"(from: "08:00", to: "22:00", place: Anchor("post")"#)
        .replace(r#"(from: "20:00", to: "22:00", place: Anchor("bed")"#, r#"(from: "22:00", to: "23:00", place: Anchor("bed")"#)
        .replace(r#"(from: "22:00", to: "08:00", place: Anchor("bed")"#, r#"(from: "23:00", to: "08:00", place: Anchor("bed")"#);
    assert_ne!(&edited, text, "the fixture edit applies");
    let db_of = |text: &str| {
        let mut db = RecordDb::new();
        register_schedule_kinds(&mut db).unwrap();
        let source = db.add_source("mw", &[]);
        let outcome = apply_record_file(&mut db, source, text, RecordFormat::Ron).unwrap();
        assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
        db
    };
    let (before, after) = (db_of(text), db_of(&edited));
    let cal = crate::ai_ambient::ai_calendar(&before).unwrap();
    let shopkeeper = ActorKey(7);
    let place = |x: f64| Location::new(sf_world::WorldspaceId::new("t.lab"), sf_coords::WorldPos::from_f64(bevy::math::DVec3::new(x, 0.0, 0.0)));
    let feed = IndexExtender(Arc::new(move |db: &RecordDb, cal: &CalendarView, index: &mut ScheduleIndex| {
        let safety = mw_ai::schedules::QuestSafety::build(db);
        let npc = Npc { id: "t_shopkeeper".into(), ..Npc::default() };
        index.insert_placed(db, cal, &safety, shopkeeper, &npc, &RecordId::new("mw.shop"), &place(0.0), Some(&place(10.0))).unwrap();
        Vec::new()
    }));
    let mut app = App::new();
    let id = app.add_tunable(&SCHEDULES).id();
    app.add_message::<RecordsChanged>();
    let mut switch = ScheduleSwitch::new(id, MorrowindSchedules::default(), cal.clone());
    switch.extenders.push(feed);
    assert!(switch.rebuild(&before).is_empty());
    app.insert_resource(switch.wanted(true).unwrap()).insert_resource(switch);
    let post_ends = |app: &App| app.world().resource::<AiSchedules>().rules().schedule_of(shopkeeper).map(|s| s.windows[0].to);
    assert_eq!(post_ends(&app), Some(sf_ai::schedule::DayMinute::hm(20, 0)), "the shipped pattern");

    let reload = |app: &mut App, db: RecordDb, errors: Vec<String>| {
        app.insert_resource(LiveRecords(Arc::new(db)));
        app.world_mut().write_message(RecordsChanged { files: vec!["records/schedules.ron".into()], errors });
        app.world_mut().run_system_once(reload_schedules).unwrap();
    };
    reload(&mut app, after, Vec::new());
    assert_eq!(post_ends(&app), Some(sf_ai::schedule::DayMinute::hm(22, 0)), "the edited pattern, live");
    let s = app.world().resource::<AiSchedules>().rules().schedule_of(shopkeeper).cloned().unwrap();
    let mut at = cal.start_instant();
    at.0 = (at.0 / cal.day_ms() + 3) * cal.day_ms() + 21 * cal.day_ms() / 24;
    let span = s.active_window(&cal, at).unwrap();
    assert_eq!(span.end.0 % cal.day_ms(), 22 * cal.day_ms() / 24, "21:00 is in the post window, which ends at 22:00");

    reload(&mut app, RecordDb::new(), vec!["mw: records/schedules.ron: parse failed".into()]);
    assert_eq!(post_ends(&app), Some(sf_ai::schedule::DayMinute::hm(22, 0)), "a broken reload keeps the old schedules");
}
