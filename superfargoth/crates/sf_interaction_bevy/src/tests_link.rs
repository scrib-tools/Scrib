//! `IN34` headless tests: made-up cranks, a hatch and a lamp from record files alone, through the real plugin (a command,
//! the gates, the defaults of door and light): what a use of one does to another.

use sf_ids::PlayerKey;
use sf_interaction::data::{ObjectFacts, Vocabulary, register_kinds};
use sf_interaction::{LIT, PendingLinks, TagId, UserKey};
use sf_records::{RecordDb, RecordFormat, RecordId, apply_record_file};
use sf_script_bevy::sf_script::Handle;
use sf_script_bevy::{PLAYER, ScriptsPlugin};
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};

use super::*;

const HATCH: PlacementId = PlacementId(80);
const LAMP: PlacementId = PlacementId(81);
const CRANK: PlacementId = PlacementId(82);
/// Two wheels that turn each other, and a row of cogs that each turn the next.
const WHEELS: [PlacementId; 2] = [PlacementId(83), PlacementId(84)];
const COGS: [PlacementId; 4] = [PlacementId(90), PlacementId(91), PlacementId(92), PlacementId(93)];

const BASE: &str = r#"[
    define(kind: "sf.interact.verb", id: "heave", value: (label: "Heave")),
    define(kind: "sf.interact.verb", id: "ease", value: (label: "Ease")),
    define(kind: "sf.interact.verb", id: "spin", value: (label: "Spin")),
    define(kind: "sf.interact.verb", id: "open", value: (label: "Open")),
    define(kind: "sf.interact.verb", id: "close", value: (label: "Close")),
    define(kind: "sf.interact.verb", id: "snuff", value: (label: "Snuff")),
    define(kind: "sf.interact.def", id: "crank", value: (verbs: {
        "heave": (requires: (none: ["thrown"])), "ease": (requires: (all: ["thrown"])),
    })),
    define(kind: "sf.interact.outcome", id: "crank_on", value: (verb: "heave", def: "crank", adds: { "thrown": UntilRemoved })),
    define(kind: "sf.interact.outcome", id: "crank_off", value: (verb: "ease", def: "crank", removes: ["thrown"])),
    define(kind: "sf.interact.def", id: "hatch", value: (
        slots: { "leaf": (kind: Door((hinge: (0.0, 0.0, 0.0), axis: (0.0, 1.0, 0.0), open_deg: 90.0, both_ways: false, close_behind: false)), verb: "spin", requires: (all: ["thrown"])) },
        verbs: { "open": (requires: (none: ["door.open"])), "close": (requires: (all: ["door.open"])) },
    )),
    define(kind: "sf.interact.def", id: "wick", value: (slots: { "flame": (
        kind: Light((radius_m: 4.0, intensity: 1.0, lit_default: true)), verb: "snuff", requires: (all: ["lit"]),
    ) })),
    define(kind: "sf.interact.def", id: "wheel", value: (verbs: { "spin": () })),
    define(kind: "sf.interact.link", id: "hatch", value: (from: "crank", to: ["hatch"], runs: { "heave": "open", "ease": "close" })),
    define(kind: "sf.interact.link", id: "dark", value: (from: "crank", to: ["lamp"], runs: { "heave": "snuff" })),
    define(kind: "sf.interact.link", id: "ring_a", value: (from: "wheel_0", to: ["wheel_1"], runs: { "spin": "spin" })),
    define(kind: "sf.interact.link", id: "ring_b", value: (from: "wheel_1", to: ["wheel_0"], runs: { "spin": "spin" })),
    define(kind: "sf.interact.link", id: "cog_0", value: (from: "cog_0", to: ["cog_1"], runs: { "spin": "spin" })),
    define(kind: "sf.interact.link", id: "cog_1", value: (from: "cog_1", to: ["cog_2"], runs: { "spin": "spin" })),
    define(kind: "sf.interact.link", id: "cog_2", value: (from: "cog_2", to: ["cog_3"], runs: { "spin": "spin" })),
]"#;

#[derive(Resource, Default)]
struct Seen {
    used: Vec<(PlacementId, Handle)>,
    refused: Vec<PlacementId>,
    reports: Vec<LinkReport>,
    pended: Vec<LinkPended>,
    settled: Vec<PlacementId>,
}

fn see(
    mut seen: ResMut<Seen>,
    mut used: MessageReader<UseApproved>,
    mut refused: MessageReader<UseRefused>,
    mut reports: MessageReader<LinkReport>,
    mut pended: MessageReader<LinkPended>,
    mut settled: MessageReader<LinkSettled>,
) {
    seen.used.extend(used.read().map(|u| (PlacementId(u.activation.target.0), u.activation.actor)));
    seen.refused.extend(refused.read().map(|u| PlacementId(u.activation.target.0)));
    seen.reports.extend(reports.read().cloned());
    seen.pended.extend(pended.read().copied());
    seen.settled.extend(settled.read().map(|s| s.target));
}

/// Refuses every use of the hatch while it is there (a lock).
#[derive(Resource)]
struct Bolted;

fn bolt(on: Option<Res<Bolted>>, mut pending: ResMut<PendingUses>) {
    for u in pending.uses_mut().iter_mut().filter(|u| on.is_some() && u.activation.target.0 == HATCH.0) {
        u.refuse(TagId::of("bolted"));
    }
}

fn load(app: &mut App, more: &str) {
    let mut db = RecordDb::new();
    register_kinds(&mut db).expect("kinds");
    let source = db.add_source("mod", &[]);
    for text in [BASE, more] {
        let done = apply_record_file(&mut db, source, text, RecordFormat::Ron).expect("parses");
        assert!(done.errors.is_empty(), "{:?}", done.errors);
    }
    let mut words = Vocabulary::default();
    words.tags.extend(["lit", "door.open"].map(str::to_owned));
    rebuild_interaction_data(app.world_mut(), &db, &words);
    let data = app.world().resource::<InteractionData>();
    assert!(data.issues().is_empty(), "{:?}", data.issues());
}

fn place(app: &mut App, placement: PlacementId, record: &str) {
    let facts = ObjectFacts { record: RecordId::new(record), model: None, class: TagId::default() };
    let Resolved::Data(def) = app.world_mut().resource_mut::<InteractionData>().resolve(&facts, None) else { panic!("{record}") };
    let owner = app.world_mut().spawn_empty().id();
    app.world_mut().write_message(IndexChange::Insert { placement, def: Arc::new(def.def.clone()), object: Frame::default(), owner, disabled: SmallVec::new() });
    frames(app, 1);
}

/// The yard without its hatch.
fn yard(more: &str) -> App {
    let mut app = App::new();
    app.add_plugins((TunablesPlugin, ScriptsPlugin, InteractionPlugin))
        .insert_resource(Time::<Fixed>::from_hz(60.0))
        .init_resource::<Seen>()
        .add_systems(Update, bolt.in_set(ActivationSystems::Gates))
        .add_systems(bevy_app::Last, see);
    let mut names = LinkNames::default();
    for (name, id) in [("hatch", HATCH), ("lamp", LAMP), ("crank", CRANK), ("wheel_0", WHEELS[0]), ("wheel_1", WHEELS[1])] {
        names.0.insert(name.into(), id);
    }
    names.0.extend(COGS.iter().enumerate().map(|(i, id)| (format!("cog_{i}"), *id)));
    app.insert_resource(names);
    app.update();
    load(&mut app, more);
    place(&mut app, LAMP, "wick");
    place(&mut app, CRANK, "crank");
    WHEELS.iter().chain(&COGS).for_each(|w| place(&mut app, *w, "wheel"));
    app
}

fn frames(app: &mut App, n: usize) {
    for _ in 0..n {
        app.world_mut().run_schedule(FixedUpdate);
        app.update();
    }
}

fn command(app: &mut App, user: u128, target: PlacementId, verb: &str) {
    app.world_mut().write_message(ActivateCommand {
        user: UserKey::Player(PlayerKey(user)),
        actor: if user == 1 { PLAYER } else { Handle(user) },
        target,
        verb: Some(TagId::of(verb)),
        slot: None,
        priority: 200,
        tags: SmallVec::new(),
    });
}

/// The player uses it; what happened in the frames its chain takes.
fn use_it(app: &mut App, target: PlacementId, verb: &str) -> Seen {
    command(app, 1, target, verb);
    frames(app, 12);
    std::mem::take(&mut *app.world_mut().resource_mut::<Seen>())
}

fn open(app: &App) -> bool {
    app.world().resource::<Doors>().get(HATCH).expect("a door").state.open
}

fn tags(app: &App, p: PlacementId) -> Vec<TagId> {
    app.world().resource::<InteractionStateTags>().tags(p).to_vec()
}

#[test]
fn a_crank_opens_and_closes_the_hatch_and_snuffs_the_lamp() {
    let mut app = yard("[]");
    place(&mut app, HATCH, "hatch");
    let seen = use_it(&mut app, CRANK, "heave");
    assert_eq!(seen.used, [(CRANK, PLAYER), (HATCH, PLAYER), (LAMP, PLAYER)], "by the one who pulled");
    assert!(open(&app) && !tags(&app, LAMP).contains(&LIT));
    assert_eq!(use_it(&mut app, CRANK, "heave").used, [], "it is thrown: not offered");
    assert_eq!(use_it(&mut app, CRANK, "ease").used, [(CRANK, PLAYER), (HATCH, PLAYER)]);
    assert!(!open(&app));

    // Opened by hand: the crank has nothing to do there, and says nothing.
    use_it(&mut app, HATCH, "open");
    let seen = use_it(&mut app, CRANK, "heave");
    assert_eq!((seen.used.as_slice(), seen.reports.as_slice()), (&[(CRANK, PLAYER)][..], &[][..]));
    assert!(open(&app));
}

#[test]
fn two_pulls_of_one_frame_act_once() {
    let mut app = yard("[]");
    place(&mut app, HATCH, "hatch");
    command(&mut app, 2, CRANK, "heave");
    let seen = use_it(&mut app, CRANK, "heave");
    assert_eq!(seen.used.iter().filter(|(p, _)| *p == HATCH).count(), 1, "{:?}", seen.used);
}

#[test]
fn a_ring_and_a_long_chain_end_with_one_report() {
    let mut app = yard("[]");
    let seen = use_it(&mut app, WHEELS[0], "spin");
    assert_eq!(seen.used.iter().map(|u| u.0).collect::<Vec<_>>(), [WHEELS[0], WHEELS[1], WHEELS[0]]);
    assert_eq!(seen.reports, [LinkReport { link: RecordId::new("ring_a"), problem: LinkProblem::Loop }]);
    let again = use_it(&mut app, WHEELS[0], "spin");
    assert_eq!((again.used.len(), again.reports.len()), (3, 0), "reported once, and the next use runs again");

    let seen = use_it(&mut app, COGS[0], "spin");
    assert_eq!((seen.used.iter().map(|u| u.0).collect::<Vec<_>>(), seen.reports.len()), (COGS.to_vec(), 0));
    app.world_mut().write_message(SetTunable::new(LINK_MAX_STEPS.name(), "2", SetBy::Console));
    frames(&mut app, 1);
    let seen = use_it(&mut app, COGS[0], "spin");
    assert_eq!(seen.used.iter().map(|u| u.0).collect::<Vec<_>>(), COGS[..3]);
    assert_eq!(seen.reports, [LinkReport { link: RecordId::new("cog_2"), problem: LinkProblem::TooLong }]);
}

#[test]
fn a_bolted_hatch_refuses_and_the_crank_stays_thrown() {
    let mut app = yard("[]");
    place(&mut app, HATCH, "hatch");
    app.insert_resource(Bolted);
    let seen = use_it(&mut app, CRANK, "heave");
    assert_eq!(seen.refused, [HATCH]);
    assert!(!open(&app) && tags(&app, CRANK).contains(&TagId::of("thrown")));
}

#[test]
fn an_absent_hatch_opens_when_it_comes() {
    let mut app = yard("[]");
    assert_eq!(use_it(&mut app, CRANK, "heave").pended.iter().map(|p| p.target).collect::<Vec<_>>(), [HATCH]);
    place(&mut app, HATCH, "hatch");
    frames(&mut app, 6);
    assert!(open(&app));
    let seen = std::mem::take(&mut *app.world_mut().resource_mut::<Seen>());
    assert_eq!((seen.used.as_slice(), seen.settled.as_slice()), (&[(HATCH, PLAYER)][..], &[HATCH][..]));

    // Pulled there and back while it was away: only the last pull counts.
    app.world_mut().write_message(IndexChange::unload(HATCH));
    frames(&mut app, 1);
    use_it(&mut app, CRANK, "ease");
    use_it(&mut app, CRANK, "heave");
    place(&mut app, HATCH, "hatch");
    frames(&mut app, 6);
    let seen = std::mem::take(&mut *app.world_mut().resource_mut::<Seen>());
    assert_eq!(seen.used, [(HATCH, PLAYER)]);
    assert!(open(&app));
}

#[test]
fn a_hosts_saved_uses_replace_those_in_memory() {
    let mut app = yard("[]");
    let entry = use_it(&mut app, CRANK, "heave").pended[0].entry;
    let mut saved = PendingLinks::default();
    saved.push(entry);

    // Another world was loaded: nothing waits there.
    app.world_mut().write_message(LinkPendingRest { target: HATCH, pending: PendingLinks::default() });
    place(&mut app, HATCH, "hatch");
    frames(&mut app, 6);
    assert!(!open(&app));

    let mut other = yard("[]");
    other.world_mut().write_message(LinkPendingRest { target: HATCH, pending: PendingLinks::from_bytes(&saved.to_bytes()) });
    place(&mut other, HATCH, "hatch");
    frames(&mut other, 6);
    assert!(open(&other));
}

#[test]
fn a_name_or_a_verb_that_does_not_exist_is_reported_once() {
    let more = r#"[
        define(kind: "sf.interact.link", id: "lost", value: (from: "crank", to: ["hutch"], runs: { "heave": "open" })),
        define(kind: "sf.interact.link", id: "mute", value: (from: "crank", to: ["lamp"], runs: { "heave": "open" })),
        define(kind: "sf.interact.link", id: "elsewhere", value: (from: "far", to: ["farther"], runs: { "heave": "open" })),
    ]"#;
    let mut app = yard(more);
    let first = std::mem::take(&mut app.world_mut().resource_mut::<Seen>().reports);
    assert_eq!(first, [LinkReport { link: RecordId::new("lost"), problem: LinkProblem::UnknownTarget("hutch".into()) }]);
    let mute = LinkReport { link: RecordId::new("mute"), problem: LinkProblem::NoVerb("lamp".into()) };
    assert_eq!(use_it(&mut app, CRANK, "heave").reports, [mute]);
    use_it(&mut app, CRANK, "ease");
    assert_eq!(use_it(&mut app, CRANK, "heave").reports, []);
}

#[test]
fn a_loaded_target_without_uses_is_reported_and_nothing_waits() {
    use sf_script_bevy::{Placed, ScriptPlacements};
    let mut app = yard("[]");
    let there = Placed { record: "stone".into(), worldspace: "yard".into(), position: [0.0; 3], radius: 1.0 };
    app.world_mut().resource_mut::<ScriptPlacements>().loaded.insert(Handle(HATCH.0), there);
    let seen = use_it(&mut app, CRANK, "heave");
    let nothing = LinkReport { link: RecordId::new("hatch"), problem: LinkProblem::NoUses("hatch".into()) };
    assert_eq!((seen.reports.as_slice(), seen.settled.as_slice()), (&[nothing][..], &[HATCH][..]));
    use_it(&mut app, CRANK, "ease");
    let again = use_it(&mut app, CRANK, "heave");
    assert_eq!((again.reports.len(), again.settled.as_slice()), (0, &[HATCH][..]), "reported once, and never kept");

    // One that waits and comes back without the verb: a report as well.
    app.world_mut().resource_mut::<ScriptPlacements>().loaded.clear();
    use_it(&mut app, CRANK, "ease");
    assert_eq!(use_it(&mut app, CRANK, "heave").settled, []);
    place(&mut app, HATCH, "wheel");
    frames(&mut app, 6);
    let seen = std::mem::take(&mut *app.world_mut().resource_mut::<Seen>());
    let mute = LinkReport { link: RecordId::new("hatch"), problem: LinkProblem::NoVerb("hatch".into()) };
    assert_eq!((seen.used.len(), seen.reports, seen.settled), (0, vec![mute], vec![HATCH]));
}
