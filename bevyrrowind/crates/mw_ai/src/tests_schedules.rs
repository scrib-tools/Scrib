//! `MA8b`: who gets which schedule, and where its anchors land (`schedules.rs`).

use std::collections::BTreeMap;

use sf_ai::{ActorKey, DayMinute, PlaceRef, ScheduleDef, ScheduleRules, WindowAct, WindowDef};
use sf_calendar::{Calendar, CalendarView};
use sf_records::{RecordDb, RecordId, SourceId};
use sf_world::Location;
use tes3::esp::{
    AiPackage, AiWanderPackage, Cell, CellData, CellFlags, DialogueInfo, Door, Npc, NpcFlags, Reference, Script, ServiceFlags,
    Static, TravelDestination,
};

use crate::ambient::NoShelter;
use crate::schedules::{
    ANCHOR_BED, ANCHOR_POST, MorrowindSchedules, PatternReport, ScheduleIndex, ScheduleRule, ScheduleVeto, Who,
    addressed_in, register_schedule_kinds, town_of,
};

const FILE: &str = "Fixture.esm";
/// Wander distance, units (7.3 m): under the commoner's 32 m cap.
const WANDER_UNITS: u16 = 512;

fn window(from: u32, to: u32, anchor: &str, act: WindowAct) -> WindowDef {
    WindowDef { days: None, from: DayMinute::hm(from, 0), to: DayMinute::hm(to, 0), place: PlaceRef::Anchor(anchor.into()), occasion: None, act }
}

fn pattern(post_from: u32, post_to: u32, cap_m: f32) -> ScheduleDef {
    ScheduleDef {
        windows: vec![
            window(post_from, post_to, ANCHOR_POST, WindowAct::Stay { radius_m: cap_m }),
            window(post_to, post_from, ANCHOR_BED, WindowAct::Use { radius_m: 3.0, tags: vec!["bed.lie".into()] }),
        ],
    }
}

fn npc(id: &str, class: &str, services: ServiceFlags, wander: u16) -> Npc {
    let mut n = Npc {
        id: id.into(),
        class: class.into(),
        ai_packages: vec![AiPackage::Wander(AiWanderPackage { distance: wander, ..AiWanderPackage::default() })],
        ..Npc::default()
    };
    n.ai_data.services = services;
    n
}

fn reference(refr_index: u32, id: &str, owner: Option<&str>, at: [f32; 3]) -> Reference {
    Reference { refr_index, id: id.into(), owner: owner.map(Into::into), translation: at, ..Reference::default() }
}

struct Fixture {
    db: RecordDb,
    src: SourceId,
}

impl Fixture {
    fn new() -> Self {
        let mut db = RecordDb::new();
        mw_records::register_kinds(&mut db).unwrap();
        register_schedule_kinds(&mut db).unwrap();
        let src = db.add_source(FILE, &[]);
        let mut f = Self { db, src };
        f.define("mw.shop", pattern(8, 20, 16.0));
        f.define("mw.tavern", pattern(10, 2, 16.0));
        f.define("mw.commoner", pattern(7, 21, 32.0));
        f.define("mw.tavern", ScheduleRule { schedule: RecordId::new("mw.tavern"), who: Who::Class("Publican".into()), order: 10, night_lock: None });
        f.define("mw.shop", ScheduleRule { schedule: RecordId::new("mw.shop"), who: Who::Serves, order: 20, night_lock: Some(30) });
        f.define("mw.commoner", ScheduleRule { schedule: RecordId::new("mw.commoner"), who: Who::Wanderer, order: 30, night_lock: None });
        f.define("furn_de_bed_01", Static { id: "furn_de_bed_01".into(), mesh: "f\\furn_de_bed_01.nif".into(), ..Static::default() });
        f.define("furn_de_table_01", Static { id: "furn_de_table_01".into(), mesh: "f\\furn_de_table_01.nif".into(), ..Static::default() });
        f
    }

    fn define<T: Send + Sync + 'static>(&mut self, id: &str, value: T) {
        self.db.define(self.src, RecordId::new(id), value).unwrap();
    }

    fn npcs(&mut self, npcs: Vec<Npc>) {
        for n in npcs {
            let id = n.id.clone();
            self.define(&id, n);
        }
    }

    fn cell(&mut self, name: &str, interior: bool, refs: Vec<Reference>) {
        let flags = if interior { CellFlags::IS_INTERIOR } else { CellFlags::empty() };
        let src = self.src.0;
        let references = refs.into_iter().map(|r| ((src, r.refr_index), r)).collect();
        let cell = Cell { name: name.into(), data: CellData { flags, grid: (0, 0) }, references, ..Cell::default() };
        self.define(&format!("cell:{name}"), cell);
    }
}

fn key(refr_index: u32) -> ActorKey {
    ActorKey(mw_world::ids::placement_id(FILE, refr_index).0)
}

fn at(cell: &str, interior: bool, p: [f32; 3]) -> Location {
    let worldspace = if interior { mw_world::ids::interior(cell) } else { mw_world::ids::exterior() };
    Location::new(worldspace, mw_world::convert::world_pos(p))
}

/// (schedule id, post place, post radius m, bed place).
fn shape(rules: &MorrowindSchedules, actor: ActorKey) -> Option<(String, Location, f32, Location)> {
    let s = rules.schedule_of(actor)?;
    assert_eq!(s.windows.len(), 2);
    let (post, bed) = (&s.windows[0], &s.windows[1]);
    assert_eq!(bed.act, WindowAct::Use { radius_m: 3.0, tags: vec!["bed.lie".into()] });
    Some((s.id.to_string(), post.place.clone(), post.act.radius_m(), bed.place.clone()))
}

#[test]
#[expect(clippy::too_many_lines, reason = "one fixture town and its exact answers")]
fn rules_pick_in_order_and_anchor_on_the_post_and_an_owned_bed() {
    let mut f = Fixture::new();
    let barter = ServiceFlags::BARTERS_WEAPONS;
    let none = ServiceFlags::empty();
    f.npcs(vec![
        npc("commoner", "Commoner", none, WANDER_UNITS),
        npc("trader", "Trader", barter, 0),
        npc("publican", "Publican", barter, 0),
        npc("streetseller", "Pawnbroker", barter, WANDER_UNITS),
        npc("homeless", "Trader", barter, 0),
        npc("stranger", "Trader", barter, 0),
        npc("indoor", "Commoner", none, WANDER_UNITS),
        npc("guard", "Guard", none, WANDER_UNITS),
        Npc { npc_flags: NpcFlags::ESSENTIAL, ..npc("essential", "Commoner", none, WANDER_UNITS) },
        Npc { script: "questscript".into(), ..npc("scripted", "Trader", barter, 0) },
        Npc { script: "NoLore".into(), ..npc("lorefree", "Commoner", none, WANDER_UNITS) },
        npc("moved", "Commoner", none, WANDER_UNITS),
        npc("talker", "Commoner", none, WANDER_UNITS),
    ]);
    // Another NPC's quest script sends `moved` away; `talker` says something only in Balmora.
    f.define("questscript", Script { id: "questscript".into(), text: "begin questscript\n\"Moved\"->AITravel 1 2 3\nend".into(), ..Script::default() });
    let info = DialogueInfo { id: "1".into(), speaker_id: "Talker".into(), speaker_cell: "Balmora".into(), ..DialogueInfo::default() };
    f.define("topic|1", info);
    // A response filtered on its cell but spoken by anyone bars nobody.
    f.define("topic|2", DialogueInfo { id: "2".into(), speaker_cell: "Balmora".into(), ..DialogueInfo::default() });
    let p = |x: f32| [x, 0.0, 0.0];
    f.cell("Balmora", false, vec![
        reference(1, "commoner", None, p(100.0)),
        reference(2, "streetseller", None, p(200.0)),
        reference(3, "guard", None, p(300.0)),
        reference(4, "essential", None, p(400.0)),
        reference(5, "lorefree", None, p(500.0)),
        reference(7, "moved", None, p(700.0)),
        reference(8, "talker", None, p(800.0)),
        // A deleted placement is nobody.
        Reference { deleted: Some(true), ..reference(6, "commoner", None, p(600.0)) },
    ]);
    f.cell("Balmora, Trader", true, vec![
        reference(10, "trader", None, p(10.0)),
        // Two owned beds in the shop: the lowest placement id wins.
        reference(11, "furn_de_bed_01", Some("trader"), p(11.0)),
        reference(12, "furn_de_bed_01", Some("Trader"), p(12.0)),
        // Owned furniture that is not a bed, and an unowned bed.
        reference(13, "furn_de_table_01", Some("homeless"), p(13.0)),
        reference(14, "furn_de_bed_01", None, p(14.0)),
        reference(15, "homeless", None, p(15.0)),
        reference(16, "scripted", None, p(16.0)),
    ]);
    f.cell("Balmora, Inn", true, vec![reference(20, "publican", None, p(20.0)), reference(21, "indoor", None, p(21.0))]);
    f.cell("Balmora, Commoner House", true, vec![
        reference(30, "furn_de_bed_01", Some("commoner"), p(30.0)),
        reference(31, "furn_de_bed_01", Some("publican"), p(31.0)),
        reference(32, "furn_de_bed_01", Some("streetseller"), p(32.0)),
        reference(33, "furn_de_bed_01", Some("indoor"), p(33.0)),
        reference(34, "furn_de_bed_01", Some("lorefree"), p(34.0)),
        // A deleted bed is no bed.
        Reference { deleted: Some(true), ..reference(35, "furn_de_bed_01", Some("homeless"), p(35.0)) },
    ]);
    // The stranger's only bed is in another town.
    f.cell("Caldera, House", true, vec![reference(40, "furn_de_bed_01", Some("stranger"), p(40.0))]);
    f.cell("Balmora, Stranger's Room", true, vec![reference(41, "stranger", None, p(41.0))]);

    let cal = CalendarView::new(&Calendar::default()).unwrap();
    let rules = MorrowindSchedules::new(ScheduleIndex::build(&f.db, &cal));
    let index = rules.index();
    assert!(index.bad_rules.is_empty(), "{:?}", index.bad_rules);
    let wander_m = mw_world::convert::meters(f32::from(WANDER_UNITS));
    let ext = |x| at("Balmora", false, p(x));
    let house = |x| at("Balmora, Commoner House", true, p(x));
    let shop = |x| at("Balmora, Trader", true, p(x));

    let commoner = shape(&rules, key(1)).unwrap();
    assert_eq!(commoner, ("mw.commoner".into(), ext(100.0), wander_m, house(30.0)), "the record's wander, under the cap");
    // A wandering trader serves first.
    assert_eq!(shape(&rules, key(2)).unwrap(), ("mw.shop".into(), ext(200.0), wander_m, house(32.0)));
    // `NoLore` only flags dialogue.
    assert_eq!(shape(&rules, key(5)).unwrap(), ("mw.commoner".into(), ext(500.0), wander_m, house(34.0)));
    let lowest_x = if mw_world::ids::placement_id(FILE, 11) < mw_world::ids::placement_id(FILE, 12) { 11.0 } else { 12.0 };
    assert_eq!(
        shape(&rules, key(10)).unwrap(),
        ("mw.shop".into(), shop(10.0), 0.0, shop(lowest_x)),
        "no wander: stands at its post; the lowest owned bed"
    );
    // The publican serves too, but its rule comes first.
    let inn = at("Balmora, Inn", true, p(20.0));
    assert_eq!(shape(&rules, key(20)).unwrap(), ("mw.tavern".into(), inn, 0.0, house(31.0)));

    // No owned bed, a bed in another town, a wanderer indoors (no rule picks it): vanilla.
    for (refr, why) in [(15, "no bed"), (41, "bed in Caldera"), (21, "indoor wanderer")] {
        assert!(rules.schedule_of(key(refr)).is_none(), "{why}");
    }
    for refr in [3, 4, 6, 16] {
        assert!(rules.schedule_of(key(refr)).is_none(), "vetoed or deleted: {refr}");
    }
    for refr in [7, 8] {
        assert!(rules.schedule_of(key(refr)).is_none(), "moved by a script or talks by its cell: {refr}");
    }
    assert_eq!(index.schedules.len(), 5);
    // The indoor wanderer was picked by no rule: in no line.
    let report = |resolved, vetoed: &[(ScheduleVeto, usize)], no_bed| PatternReport {
        resolved,
        vetoed: vetoed.iter().copied().collect(),
        no_bed,
    };
    let want = BTreeMap::from([
        (
            RecordId::new("mw.commoner"),
            report(
                2,
                &[
                    (ScheduleVeto::Quest(NoShelter::Essential), 1),
                    (ScheduleVeto::Quest(NoShelter::Guard), 1),
                    (ScheduleVeto::AddressedByScript, 1),
                    (ScheduleVeto::CellDialogue, 1),
                ],
                0,
            ),
        ),
        (RecordId::new("mw.shop"), report(2, &[(ScheduleVeto::Quest(NoShelter::Scripted), 1)], 2)),
        (RecordId::new("mw.tavern"), report(1, &[], 0)),
    ]);
    assert_eq!(index.report, want);
    assert_eq!(index.report_lines()[0], "mw.commoner: 2 resolved, 0 no bed, vetoed 4 (Quest(Essential) 1, Quest(Guard) 1, AddressedByScript 1, CellDialogue 1)");
}

#[test]
fn scripts_address_npcs_by_position_functions_and_get_distance() {
    let cases: &[(&str, &[&str])] = &[
        ("\"Fargoth\"->PositionCell 0 0 0 0 \"Seyda Neen\"", &["fargoth"]),
        ("fargoth->aitravel 1 2 3", &["fargoth"]),
        ("if ( \"hrisskar flat-foot\"->AIFollow player 0 0 0 0 )", &["hrisskar flat-foot"]),
        ("Vodunius -> Position 1 2 3 4", &["vodunius"]),
        ("a->SetPos x 10", &["a"]),
        ("a->MoveWorld x 10", &["a"]),
        ("a->AIEscort player 0 1 2 3", &["a"]),
        ("a->AIEscortCell player \"x\" 0 1 2 3", &["a"]),
        ("a->AIFollowCell player \"x\" 0 1 2 3", &["a"]),
        // The distance test names its argument, with or without a caller.
        ("if ( player->GetDistance \"Jiub\" < 200 )", &["jiub"]),
        ("if ( GetDistance, caius < 200 )", &["caius"]),
        // Neither moves the actor nor measures its distance.
        ("fargoth->AddItem gold_001 10", &[]),
        ("fargoth->GetDistanceX", &[]),
        ("fargoth->PositionX", &[]),
        ("fargoth->Disable", &[]),
        // Comments drop, a `;` inside quotes does not start one.
        ("; fargoth->PositionCell 0 0 0 0 \"x\"", &[]),
        ("messagebox \"a; b\" ; fargoth->Position 1 2 3 4", &[]),
        ("\"a;b\"->Position 1 2 3 4", &["a;b"]),
    ];
    for (text, want) in cases {
        assert_eq!(addressed_in(text), *want, "{text}");
    }
    // Several lines, every hit in order.
    assert_eq!(addressed_in("begin x\nfoo->Position 1 2 3 4\nbar->AITravel 1 2 3\nend"), ["foo", "bar"]);
}

#[test]
fn a_rule_without_its_schedule_is_left_out_and_towns_come_from_cell_names() {
    let mut f = Fixture::new();
    f.define("mw.ghost", ScheduleRule { schedule: RecordId::new("mw.missing"), who: Who::Serves, order: 0, night_lock: None });
    let cal = CalendarView::new(&Calendar::default()).unwrap();
    let index = ScheduleIndex::build(&f.db, &cal);
    assert_eq!(index.bad_rules.len(), 1);
    assert_eq!(index.bad_rules[0].0, RecordId::new("mw.ghost"));

    let cell = |name: &str, interior: bool| Cell {
        name: name.into(),
        data: CellData { flags: if interior { CellFlags::IS_INTERIOR } else { CellFlags::empty() }, grid: (0, 0) },
        ..Cell::default()
    };
    assert_eq!(town_of(&cell("Balmora, Council Club", true)), "Balmora");
    assert_eq!(town_of(&cell("Balmora", false)), "Balmora");
    assert_eq!(town_of(&cell("", false)), "");
    assert_eq!(town_of(&cell("Vivec, Foreign Quarter, Lower Waistworks", true)), "Vivec");
}

/// AIL-2a: an NPC placed by a test level gets the named pattern at the post and bed it is given,
/// with the same vetoes, post radius and report as a build.
#[test]
fn a_level_npc_is_inserted_on_its_named_schedule() {
    use crate::schedules::PlacedSkip;

    let f = Fixture::new();
    let cal = CalendarView::new(&Calendar::default()).unwrap();
    let safety = crate::schedules::QuestSafety::default();
    let mut index = ScheduleIndex::default();
    let post = at("lab", true, [100.0, 0.0, 0.0]);
    let bed = at("lab", true, [500.0, 0.0, 0.0]);
    let keeper = npc("lab_keeper", "Trader", ServiceFlags::BARTERS_WEAPONS, WANDER_UNITS);
    let shop = RecordId::new("mw.shop");
    index.insert_placed(&f.db, &cal, &safety, ActorKey(7), &keeper, &shop, &post, Some(&bed)).expect("inserted");
    let rules = MorrowindSchedules::new(index.clone());
    // The record wander (7.3 m) caps the shop's 16 m post radius, as a build does.
    let (id, p, radius, b) = shape(&rules, ActorKey(7)).expect("scheduled");
    assert_eq!((id.as_str(), p, b), ("mw.shop", post.clone(), bed.clone()));
    assert!((radius - mw_world::convert::meters(f32::from(WANDER_UNITS))).abs() < 1e-3, "{radius}");

    // No bed for a bed window: left out and counted.
    assert_eq!(index.insert_placed(&f.db, &cal, &safety, ActorKey(8), &keeper, &shop, &post, None), Err(PlacedSkip::NoPlace));
    assert_eq!(
        index.insert_placed(&f.db, &cal, &safety, ActorKey(9), &keeper, &RecordId::new("mw.none"), &post, Some(&bed)),
        Err(PlacedSkip::NoSchedule)
    );
    let mut essential = keeper.clone();
    essential.npc_flags |= NpcFlags::ESSENTIAL;
    let vetoed = index.insert_placed(&f.db, &cal, &safety, ActorKey(10), &essential, &shop, &post, Some(&bed));
    assert_eq!(vetoed, Err(PlacedSkip::Vetoed(ScheduleVeto::Quest(NoShelter::Essential))));
    assert_eq!(index.schedules.keys().copied().collect::<Vec<_>>(), [ActorKey(7)]);
    let report = &index.report[&shop];
    assert_eq!((report.resolved, report.no_bed, report.vetoed.values().sum::<usize>()), (1, 1, 1));
}

/// AIX-1: one business keeps its own hours (a rule by NPC, a rule by cell, both before the shop rule), and the
/// staggered rules move each NPC's windows by its own seeded offset.
#[test]
fn an_npc_or_cell_rule_gives_one_business_its_hours_and_the_stagger_moves_each_npc() {
    let mut f = Fixture::new();
    f.define("mw.shop.late", pattern(10, 22, 16.0));
    f.define("mw.shop.early", pattern(6, 18, 16.0));
    f.define("late", ScheduleRule { schedule: RecordId::new("mw.shop.late"), who: Who::Npc("Arrille".into()), order: 5, night_lock: None });
    f.define("early", ScheduleRule { schedule: RecordId::new("mw.shop.early"), who: Who::Cell("balmora, early shop".into()), order: 6, night_lock: None });
    let barter = ServiceFlags::BARTERS_WEAPONS;
    f.npcs(vec![npc("arrille", "Trader", barter, 0), npc("baker", "Trader", barter, 0), npc("smith", "Trader", barter, 0)]);
    let p = |x: f32| [x, 0.0, 0.0];
    f.cell("Balmora, Arrille", true, vec![reference(1, "arrille", None, p(1.0)), reference(2, "furn_de_bed_01", Some("arrille"), p(2.0))]);
    f.cell("Balmora, Early Shop", true, vec![reference(3, "baker", None, p(3.0)), reference(4, "furn_de_bed_01", Some("baker"), p(4.0))]);
    f.cell("Balmora, Smithy", true, vec![reference(5, "smith", None, p(5.0)), reference(6, "furn_de_bed_01", Some("smith"), p(6.0))]);

    let cal = CalendarView::new(&Calendar::default()).unwrap();
    let index = ScheduleIndex::build(&f.db, &cal);
    let plain = MorrowindSchedules::new(index.clone());
    let hours = |rules: &MorrowindSchedules, refr: u32| {
        let s = rules.schedule_of(key(refr)).expect("scheduled");
        (s.id.to_string(), s.windows[0].from, s.windows[0].to)
    };
    assert_eq!(hours(&plain, 1), ("mw.shop.late".into(), DayMinute::hm(10, 0), DayMinute::hm(22, 0)), "the NPC rule wins");
    assert_eq!(hours(&plain, 3), ("mw.shop.early".into(), DayMinute::hm(6, 0), DayMinute::hm(18, 0)), "the cell rule wins");
    assert_eq!(hours(&plain, 5), ("mw.shop".into(), DayMinute::hm(8, 0), DayMinute::hm(20, 0)), "the rest keep the shop's");

    let staggered = MorrowindSchedules::staggered(index, 20, &cal);
    assert_eq!(staggered.index().schedules, plain.index().schedules, "the index keeps the patterns' minutes");
    for (refr, from, to) in [(1, 10, 22), (3, 6, 18), (5, 8, 20)] {
        let shift = sf_ai::stagger_minutes(key(refr), 20);
        let moved = |h: u32| DayMinute(u32::try_from(i64::from(h * 60) + i64::from(shift)).unwrap());
        let (_, f, t) = hours(&staggered, refr);
        assert_eq!((f, t), (moved(from), moved(to)), "placement {refr} by {shift} min");
    }
    let shifts: Vec<i32> = [1, 3, 5].iter().map(|r| sf_ai::stagger_minutes(key(*r), 20)).collect();
    assert_eq!(shifts, [-5, -13, 17], "exact offsets of the three shopkeepers");
}

/// A door reference leading into `to` (`""`: the exterior).
fn door(refr_index: u32, to: &str) -> Reference {
    let destination = Some(TravelDestination { translation: [0.0; 3], rotation: [0.0; 3], cell: to.into() });
    Reference { destination, ..reference(refr_index, "door_shop", None, [0.0; 3]) }
}

/// `MA8f`: the doors into a shop whose keepers keep hours lock while none of them is at its post, at the level of
/// their rules; locked, trapped and scripted doors, the shop's way out and a tavern stay as authored.
#[test]
fn shop_entrances_lock_while_no_keeper_is_at_its_post() {
    use crate::night_locks::{NightLock, ShopDoors};
    let mut f = Fixture::new();
    f.define("mw.shop.late", pattern(10, 22, 16.0));
    let late = ScheduleRule { schedule: RecordId::new("mw.shop.late"), who: Who::Npc("Late".into()), order: 5, night_lock: Some(40) };
    f.define("late", late);
    f.define("door_shop", Door { id: "door_shop".into(), ..Door::default() });
    f.define("door_scripted", Door { id: "door_scripted".into(), script: "doorscript".into(), ..Door::default() });
    let barter = ServiceFlags::BARTERS_WEAPONS;
    f.npcs(vec![
        npc("trader", "Trader", barter, 0),
        npc("smith", "Trader", barter, 0),
        npc("late", "Trader", barter, 0),
        npc("publican", "Publican", barter, 0),
    ]);
    let bed = |i, owner| reference(i, "furn_de_bed_01", Some(owner), [0.0; 3]);
    // Interiors keyed by name, as the content's cells are (a door's destination names one).
    let mut cell = |name: &str, interior: bool, refs: Vec<Reference>| {
        let flags = if interior { CellFlags::IS_INTERIOR } else { CellFlags::empty() };
        let references = refs.into_iter().map(|r| ((f.src.0, r.refr_index), r)).collect();
        let c = Cell { name: name.into(), data: CellData { flags, grid: (0, 0) }, references, ..Cell::default() };
        f.define(name, c);
    };
    cell("Balmora, Trader", true, vec![reference(1, "trader", None, [0.0; 3]), bed(2, "trader"), door(3, "")]);
    cell("Balmora, Smithy", true, vec![
        reference(10, "smith", None, [0.0; 3]),
        reference(11, "late", None, [0.0; 3]),
        bed(12, "smith"),
        bed(13, "late"),
    ]);
    cell("Balmora, Inn", true, vec![reference(20, "publican", None, [0.0; 3]), bed(21, "publican")]);
    cell("Balmora", false, vec![
        door(30, "Balmora, Trader"),
        door(31, "Balmora, Smithy"),
        door(32, "Balmora, Inn"),
        Reference { lock_level: Some(20), ..door(33, "Balmora, Trader") },
        Reference { trap: Some("trap_fire".into()), ..door(34, "Balmora, Trader") },
        Reference { id: "door_scripted".into(), ..door(35, "Balmora, Trader") },
        Reference { key: Some("key_trader".into()), ..door(36, "Balmora, Trader") },
    ]);

    let cal = CalendarView::new(&Calendar::default()).unwrap();
    let index = ScheduleIndex::build(&f.db, &cal);
    assert_eq!(index.keepers.len(), 3, "{:?}", index.keepers);
    assert_eq!(index.keepers[&key(1)].open, [0], "the post window");
    let inn = mw_world::ids::interior("Balmora, Inn");
    assert_eq!(index.always_open.iter().collect::<Vec<_>>(), [&inn], "the publican serves without a night lock");
    let doors = ShopDoors::build(&f.db);
    let id = |r| mw_world::ids::placement_id(FILE, r);
    let trader_doors = &doors.0[&mw_world::ids::interior("Balmora, Trader")];
    assert_eq!(trader_doors, &[id(30)], "only the free entrance: not its own way out, a locked, trapped, scripted or keyed door");

    let rules = MorrowindSchedules::new(index.clone());
    let locked = |h: u32, m: u32| {
        let t = sf_ids::GameInstant(cal.day_ms() * 3 + u64::from(h * 60 + m) * 60_000);
        doors.locked_at(&index, &rules, &cal, t)
    };
    let trader = NightLock { level: 30, keepers: vec!["trader".into()] };
    let smithy = NightLock { level: 40, keepers: vec!["late".into(), "smith".into()] };
    let both = BTreeMap::from([(id(30), trader.clone()), (id(31), smithy)]);
    assert_eq!(locked(8, 0), BTreeMap::new(), "08:00: open");
    assert_eq!(locked(19, 59), BTreeMap::new(), "19:59: open");
    assert_eq!(locked(20, 0), BTreeMap::from([(id(30), trader)]), "20:00: the trader is off to bed; the late keeper still serves");
    assert_eq!(locked(22, 0), both, "22:00: both shops shut");
    assert_eq!(locked(7, 59), both, "07:59: still shut");
    assert_eq!(locked(9, 0), BTreeMap::new(), "the smith opens at 08:00, before the late keeper");
}

/// LF-3: with nothing to do, a `Do` at the post is the `Stay` it replaces: the record's wander distance, capped.
#[test]
fn a_do_at_the_post_keeps_the_record_wander_distance() {
    for (wander, cap_m) in [(0, 16.0), (WANDER_UNITS, 16.0), (WANDER_UNITS, 2.0)] {
        let radii = [WindowAct::Stay { radius_m: cap_m }, WindowAct::Do { radius_m: cap_m, what: None }].map(|act| {
            let mut f = Fixture::new();
            let mut day = pattern(8, 20, cap_m);
            day.windows[0].act = act;
            day.windows[0].occasion = Some("toil".into());
            f.define("t.day", day);
            f.define("t.rule", ScheduleRule { schedule: RecordId::new("t.day"), who: Who::Class("Netmaker".into()), order: 1, night_lock: None });
            f.npcs(vec![npc("netmaker", "Netmaker", ServiceFlags::empty(), wander)]);
            f.cell("Loft", true, vec![reference(1, "netmaker", None, [0.0; 3]), reference(2, "furn_de_bed_01", Some("netmaker"), [100.0, 0.0, 0.0])]);
            let cal = CalendarView::new(&Calendar::default()).unwrap();
            let rules = MorrowindSchedules::new(ScheduleIndex::build(&f.db, &cal));
            rules.schedule_of(key(1)).unwrap().windows[0].act.radius_m()
        });
        assert!((radii[0] - radii[1]).abs() < 1e-6 && radii[0] <= cap_m, "{radii:?}");
        assert_eq!(radii[0] > 0.0, wander > 0);
    }
}
