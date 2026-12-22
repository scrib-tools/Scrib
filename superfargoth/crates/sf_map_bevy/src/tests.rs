//! `MAP1b` headless tests (map.md "Slices"): a fixed-tick app over a synthetic layer, as
//! `sf_save_bevy`'s tests drive theirs (`SfSavePlugin`, then `run_schedule(FixedUpdate)`). Made-up
//! names; no game data.

use std::path::{Path, PathBuf};

use bevy_ecs::message::Messages;
use glam::Vec2;
use sf_ids::PlayerId;
use sf_map::{
    DiscoverRule, LocKey, MapBook, MapCommand, MapError, MapLayer, MapLayerId, MapParams, MapPlace, MapSave, NewPin, PinId, PinOp,
    PlaceFilter, PlaceKind, Rect2, SAVE_VERSION, CompassRule,
};
use sf_records::RecordId;
use sf_save_bevy::sf_save::{FileKind, SaveFile, SaveWriter, SectionFlags, SectionKey, encode};
use sf_save_bevy::sections::key;
use sf_save_bevy::{LoadDone, LoadError, LoadRequest, SaveConfig, SaveDone, SaveRequest, SfSavePlugin};
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};

use crate::*;

fn rid(s: &str) -> RecordId {
    RecordId::new(s)
}

fn v(x: f32, y: f32) -> Vec2 {
    Vec2::new(x, y)
}

fn ashfen() -> MapLayerId {
    MapLayerId::new("ashfen")
}

fn me() -> PlayerId {
    PlayerId::HOST
}

fn place(name: &str, pos: Vec2, discover: DiscoverRule) -> (RecordId, MapPlace) {
    (
        rid(name),
        MapPlace {
            id: rid(""),
            layer: ashfen(),
            name: LocKey(format!("place-{name}")),
            match_name: name.into(),
            kind: rid("mark"),
            pos,
            footprint: None,
            region: None,
            discover,
        },
    )
}

/// `ashfen`, 1024 m at 64 m cells; an `Always`, a `Near` and a `Scripted` place.
fn book() -> MapBook {
    let layer = MapLayer { id: ashfen(), bounds_m: Rect2::new(Vec2::ZERO, Vec2::splat(1024.0)), reveal_cell_m: None, m_per_px: 4.0, style: rid("quiet") };
    let kind = PlaceKind {
        icon: String::new(),
        label_class: String::new(),
        label_priority: 1,
        zoom_min: None,
        zoom_max: None,
        compass: CompassRule::Never,
        reveals_footprint: false,
    };
    let places = vec![
        place("p_always", v(100.0, 100.0), DiscoverRule::Always),
        place("p_near", v(520.0, 500.0), DiscoverRule::Near { radius_m: Some(50.0) }),
        place("p_script", v(900.0, 100.0), DiscoverRule::Scripted),
    ];
    let (book, issues) = MapBook::build(vec![(rid("ashfen"), layer)], vec![(rid("mark"), kind)], places, vec![], vec![], &MapParams::default());
    assert_eq!(issues, []);
    book
}

fn app(root: &Path) -> App {
    let mut app = App::new();
    let config = SaveConfig { root: root.to_owned(), background: false, ..SaveConfig::default() };
    app.add_plugins((TunablesPlugin, SfSavePlugin { config }, MapPlugin)).insert_resource(MapBookRes(book()));
    app.add_save_section_for_tests();
    app.update(); // the tunable binds
    app
}

trait AddSection {
    fn add_save_section_for_tests(&mut self);
}

impl AddSection for App {
    fn add_save_section_for_tests(&mut self) {
        use sf_save_bevy::SaveSections;
        self.world_mut().resource_mut::<SaveSections>().add(map_section());
    }
}

fn tick(app: &mut App) {
    app.world_mut().run_schedule(FixedUpdate);
}

fn send(app: &mut App, cmd: MapCommand) {
    app.world_mut().write_message(MapCommandMsg(cmd));
}

fn drain<M: Message>(app: &mut App) -> Vec<M> {
    app.world_mut().resource_mut::<Messages<M>>().drain().collect()
}

fn discovered(app: &mut App) -> Vec<String> {
    drain::<PlaceDiscoveredMsg>(app).into_iter().map(|m| m.0.place.as_str().to_owned()).collect()
}

fn revealed(app: &App, at: Vec2) -> bool {
    app.world().resource::<MapRevealRes>().0.player(me()).is_some_and(|p| p.is_revealed(&ashfen(), at))
}

fn state(app: &App) -> MapSave {
    MapSave::capture(&app.world().resource::<MapRevealRes>().0)
}

fn new_pin(at: Vec2) -> MapCommand {
    MapCommand::Pin(me(), PinOp::Add(NewPin { layer: ashfen(), pos: at, icon: rid("flag"), text: None, tracked: false }))
}

#[test]
fn an_explorer_stamps_the_fog_and_discovers_each_place_once() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = app(dir.path());
    a.world_mut().resource_mut::<MapExplorers>().set(me(), ashfen(), v(500.0, 500.0));
    tick(&mut a);
    assert!(revealed(&a, v(500.0, 500.0)));
    assert!(revealed(&a, v(560.0, 500.0)), "inside the default 120 m");
    assert!(!revealed(&a, v(800.0, 500.0)));
    // The join discovers the `Always` place, the stamp the near one, once each.
    assert_eq!(discovered(&mut a), ["p_always", "p_near"]);
    // The same spot, and a move under step_m (8 m): nothing new, nothing stamped.
    tick(&mut a);
    a.world_mut().resource_mut::<MapExplorers>().set(me(), ashfen(), v(503.0, 500.0));
    tick(&mut a);
    assert_eq!(discovered(&mut a), Vec::<String>::new());
    assert_eq!(a.world().resource::<MapRevealRes>().0.player(me()).unwrap().last_stamp, Some((ashfen(), v(500.0, 500.0))));
    // Far enough: stamps again, the place is not announced twice.
    a.world_mut().resource_mut::<MapExplorers>().set(me(), ashfen(), v(800.0, 500.0));
    tick(&mut a);
    assert!(revealed(&a, v(800.0, 500.0)));
    assert_eq!(discovered(&mut a), Vec::<String>::new());
    // The discovery is what travel reads.
    let res = a.world().resource::<MapRevealRes>();
    assert!(res.is_discovered(me(), &rid("p_near")));
    assert!(!res.is_discovered(me(), &rid("p_script")));
    assert!(!res.is_discovered(PlayerId::new(1).unwrap(), &rid("p_near")));
}

#[test]
fn commands_apply_in_order_then_explorers_and_answer_with_the_pin_id() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = app(dir.path());
    send(&mut a, MapCommand::Discover { player: me(), filter: PlaceFilter::NamePrefix("P_SCR".into()) });
    send(&mut a, new_pin(v(10.0, 10.0)));
    send(&mut a, new_pin(v(20.0, 20.0)));
    send(&mut a, MapCommand::Pin(me(), PinOp::Remove(PinId(0))));
    send(&mut a, MapCommand::Apply { player: me(), record: rid("nope") });
    tick(&mut a);
    let done = drain::<MapCommandDone>(&mut a);
    assert_eq!(done.len(), 5);
    assert_eq!(done[0].pin, None);
    assert_eq!(done[1].pin, Some(PinId(0)));
    assert_eq!(done[2].pin, Some(PinId(1)));
    assert_eq!(done[3].result, Ok(()));
    assert_eq!(done[3].pin, None);
    assert_eq!(done[4].result, Err(MapError::UnknownRecord(rid("nope"))));
    // Ids are not reused.
    send(&mut a, new_pin(v(30.0, 30.0)));
    tick(&mut a);
    assert_eq!(drain::<MapCommandDone>(&mut a)[0].pin, Some(PinId(2)));
    assert_eq!(discovered(&mut a), ["p_always", "p_script"]);
}

#[test]
fn a_tunable_override_reaches_the_running_system() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = app(dir.path());
    assert_eq!(a.world().resource::<MapSettings>().0, MapParams::default());
    a.world_mut().write_message(SetTunable::new("map.reveal.radius_m", "300", SetBy::Console));
    a.update();
    assert!((a.world().resource::<MapSettings>().0.reveal_radius_m - 300.0).abs() < 1e-6);
    a.world_mut().resource_mut::<MapExplorers>().set(me(), ashfen(), v(500.0, 500.0));
    tick(&mut a);
    assert!(revealed(&a, v(500.0, 720.0)), "220 m away is inside the overridden 300 m");
    assert!(MapParams::default().reveal_radius_m < 220.0, "the default alone would not have reached it");
}

#[test]
fn a_step_override_acts_on_the_next_step() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = app(dir.path());
    let step = MapParams::default().reveal_step_m;
    let last = |a: &App| a.world().resource::<MapRevealRes>().0.player(me()).unwrap().last_stamp.clone().unwrap().1;
    let walk = |a: &mut App, x: f32| {
        a.world_mut().resource_mut::<MapExplorers>().set(me(), ashfen(), v(x, 500.0));
        tick(a);
    };
    walk(&mut a, 500.0);
    walk(&mut a, 500.0 + step * 0.5);
    assert_eq!(last(&a), v(500.0, 500.0), "under the step");
    a.world_mut().write_message(SetTunable::new("map.reveal.step_m", (step * 0.25).to_string(), SetBy::Console));
    a.update();
    walk(&mut a, 500.0 + step * 0.4);
    assert_eq!(last(&a), v(500.0 + step * 0.4, 500.0));
}

fn save_file(app: &mut App) -> PathBuf {
    app.world_mut().write_message(SaveRequest::quick());
    app.update();
    let mut done = drain::<SaveDone>(app);
    assert_eq!(done.len(), 1, "{done:?}");
    done.pop().unwrap().0.unwrap().path
}

fn load_file(app: &mut App, path: &Path) -> Result<(), LoadError> {
    app.world_mut().write_message(LoadRequest::path(path));
    app.update();
    let mut done = drain::<LoadDone>(app);
    assert_eq!(done.len(), 1, "{done:?}");
    done.pop().unwrap().0.map(drop)
}

/// A copy of `path` with one more section.
fn with_section(path: &Path, version: u32, raw: &[u8]) -> PathBuf {
    let f = SaveFile::open(std::fs::read(path).unwrap()).unwrap();
    let mut w = SaveWriter::new(FileKind::World, &f.meta().unwrap());
    for e in f.entries().iter().skip(1) {
        w.add_stored(e, f.stored(&e.key).unwrap(), e.flags).unwrap();
    }
    w.add(key("map"), version, SectionFlags::NONE, raw).unwrap();
    let out = path.with_extension("extra.sfsave");
    std::fs::write(&out, w.finish()).unwrap();
    out
}

fn played(app: &mut App) {
    app.world_mut().resource_mut::<MapExplorers>().set(me(), ashfen(), v(500.0, 500.0));
    tick(app);
    send(app, new_pin(v(42.0, 7.0)));
    send(app, MapCommand::Discover { player: me(), filter: PlaceFilter::Id(rid("p_script")) });
    tick(app);
}

#[test]
fn the_map_round_trips_through_a_save_into_a_fresh_app() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = app(dir.path());
    played(&mut a);
    let first = save_file(&mut a);
    let f = SaveFile::open(std::fs::read(&first).unwrap()).unwrap();
    assert_eq!(key("map").to_string(), "sf/map");
    assert_eq!(f.entry(&key("map")).unwrap().version, SAVE_VERSION);

    let mut b = app(dir.path());
    assert_eq!(state(&b), MapSave::default());
    load_file(&mut b, &first).unwrap();
    assert_eq!(state(&b), state(&a));
    assert!(revealed(&b, v(500.0, 500.0)));
    let pm = b.world().resource::<MapRevealRes>().0.player(me()).unwrap();
    assert!(pm.places.contains(&rid("p_script")));
    assert_eq!(pm.pins.pins().len(), 1);
    // Bit-identical on the way back out.
    let again = save_file(&mut b);
    let raw = |p: &Path| SaveFile::open(std::fs::read(p).unwrap()).unwrap().raw(&key("map")).unwrap();
    assert_eq!(raw(&again), raw(&first));
    // A pin placed after the load keeps counting.
    send(&mut b, new_pin(v(1.0, 1.0)));
    tick(&mut b);
    assert_eq!(drain::<MapCommandDone>(&mut b).last().unwrap().pin, Some(PinId(1)));
}

#[test]
fn a_newer_or_corrupt_save_is_refused_and_leaves_the_state_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = app(dir.path());
    let base = save_file(&mut a); // no section: nothing played
    let mut b = app(dir.path());
    played(&mut b);
    let before = state(&b);
    assert_ne!(before, MapSave::default());

    let newer = with_section(&base, SAVE_VERSION + 1, &[0]);
    let err = load_file(&mut b, &newer).unwrap_err();
    assert!(err.to_string().contains("sf/map"), "{err}");
    assert_eq!(state(&b), before);

    // Current version, fog that does not decode: refused by the check, before anything applies.
    let mut bad = before.clone();
    bad.players[0].grids[0].runs = vec![0xff];
    let corrupt = with_section(&base, SAVE_VERSION, &encode(&bad));
    let err = load_file(&mut b, &corrupt).unwrap_err();
    assert!(matches!(err, LoadError::Check { .. }), "{err:?}");
    assert!(err.to_string().contains("corrupt"), "{err}");
    assert_eq!(state(&b), before);

    // A save without the section loads as a fresh map (full replace).
    load_file(&mut b, &base).unwrap();
    assert_eq!(state(&b), MapSave::default());
}

#[test]
fn a_removed_place_is_dropped_on_load_and_an_added_always_place_is_announced() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = app(dir.path());
    played(&mut a);
    let path = save_file(&mut a);
    let mut b = app(dir.path());
    // The data lost `p_script` and gained an `Always` place.
    let places = vec![
        place("p_always", v(100.0, 100.0), DiscoverRule::Always),
        place("p_new", v(300.0, 300.0), DiscoverRule::Always),
    ];
    let layer_rec = MapLayer { id: ashfen(), bounds_m: Rect2::new(Vec2::ZERO, Vec2::splat(1024.0)), reveal_cell_m: None, m_per_px: 4.0, style: rid("quiet") };
    let kind_rec = PlaceKind {
        icon: String::new(),
        label_class: String::new(),
        label_priority: 1,
        zoom_min: None,
        zoom_max: None,
        compass: CompassRule::Never,
        reveals_footprint: false,
    };
    let (changed, _) = MapBook::build(vec![(rid("ashfen"), layer_rec)], vec![(rid("mark"), kind_rec)], places, vec![], vec![], &MapParams::default());
    b.insert_resource(MapBookRes(changed));
    load_file(&mut b, &path).unwrap();
    let pm = b.world().resource::<MapRevealRes>().0.player(me()).unwrap();
    assert!(!pm.places.contains(&rid("p_script")));
    assert!(pm.places.contains(&rid("p_new")));
    assert_eq!(discovered(&mut b), ["p_new"]);
}

#[test]
fn the_section_key_is_sf_map() {
    assert_eq!(SectionKey::new("sf", "map").unwrap(), key("map"));
}
