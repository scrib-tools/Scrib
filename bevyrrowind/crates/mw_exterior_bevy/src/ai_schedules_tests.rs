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
    let Ok((install, _)) = mw_install::MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return;
    };
    let vfs = mw_vfs::mount_install(&install, Vfs::builder()).unwrap().vfs;
    let mut content = mw_records::load(&vfs, &install.game_files()).unwrap();
    register_schedule_kinds(&mut content.db).unwrap();
    let builtin = content.db.add_source("mw", &[]);
    let text = include_str!("../../mw_mods/data/records/schedules.ron");
    let outcome = apply_record_file(&mut content.db, builtin, text, RecordFormat::Ron).unwrap();
    assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    let db = &content.db;
    let cal = crate::ai_ambient::ai_calendar(db).unwrap();
    let rules = build(db, &cal);

    // The first resolved Balmora shopkeeper: (key, record id, placement).
    let (key, npc, home) = db
        .iter::<Cell>()
        .filter(|(_, c)| town_of(c).eq_ignore_ascii_case("Balmora"))
        .flat_map(|(_, c)| c.references.iter().map(move |(k, r)| (c, k, r)))
        .filter_map(|(c, &(source, refr_index), r)| {
            db.get::<Npc>(&RecordId::new(&r.id))?;
            let key = ActorKey(mw_world::ids::placement_id(&db.source(SourceId(source)).name, refr_index).0);
            let sched = rules.index.schedules.get(&key)?;
            let at = Location::new(mw_world::ids::worldspace_of(c), mw_world::convert::world_pos(r.translation));
            (sched.id.as_str() == "mw.shop").then(|| (key, RecordId::new(&r.id), at))
        })
        .min_by_key(|(k, _, _)| *k)
        .expect("a scheduled Balmora shopkeeper");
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
