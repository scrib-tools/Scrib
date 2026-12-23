//! `IN49a` headless tests: made-up objects, verbs and states from record files alone, through the real plugin (a
//! command, the scripts' slot, the gates, the default): what a use changes, refuses, asks of the host and saves.

use sf_ids::PlayerKey;
use sf_interaction::data::{ObjectFacts, Vocabulary, register_kinds};
use sf_interaction::{LIT, TagId, UserKey};
use sf_records::{RecordDb, RecordFormat, RecordId, SourceId, apply_record_file};
use sf_script_bevy::sf_script::Handle;
use sf_script_bevy::{PLAYER, ScriptsPlugin};
use sf_tunables_bevy::TunablesPlugin;

use super::*;

const GONG: PlacementId = PlacementId(70);
const LAMP: PlacementId = PlacementId(71);
const HZ: f64 = 60.0;

/// A gong hums once, rings for half a second, and is stilled by hand; chalk is needed to mark it.
const BASE: &str = r#"[
    define(kind: "sf.interact.verb", id: "hum", value: (label: "Hum", priority: 2)),
    define(kind: "sf.interact.verb", id: "still", value: (label: "Still")),
    define(kind: "sf.interact.verb", id: "mark", value: (label: "Mark")),
    define(kind: "sf.interact.verb", id: "snuff", value: (label: "Snuff")),
    define(kind: "sf.interact.def", id: "gongs", value: (verbs: {
        "hum": (requires: (none: ["ringing"])), "still": (requires: (all: ["ringing"])), "mark": (),
    })),
    define(kind: "sf.interact.bind", id: "gongs", value: (match: (prefix: "gong_"), def: "gongs")),
    define(kind: "sf.interact.outcome", id: "gong_hum", value: (
        verb: "hum", match: (class: "brass"), adds: { "ringing": Secs(0.5) },
        say: "gong-hums", noise: (reach_m: 25.0), gives: { "flake": 1 },
    )),
    define(kind: "sf.interact.outcome", id: "gong_still", value: (verb: "still", def: "gongs", removes: ["ringing"])),
    define(kind: "sf.interact.outcome", id: "gong_mark", value: (
        verb: "mark", needs: [(tags: (all: ["holding.chalk"]), say: "gong-no-chalk")], adds: { "marked": UntilRemoved },
    )),
    define(kind: "sf.interact.def", id: "wick", value: (slots: { "flame": (
        kind: Light((radius_m: 4.0, intensity: 1.0, lit_default: true)), verb: "snuff", requires: (all: ["lit"]),
    ) })),
    define(kind: "sf.interact.outcome", id: "wick_out", value: (verb: "snuff", match: (record: "wick"), adds: { "smoking": Secs(1.0) })),
]"#;

#[derive(Resource, Default)]
struct Seen {
    asked: Vec<OutcomeRequested>,
    refused: Vec<UseRefused>,
    noises: Vec<InteractionNoise>,
    blobs: Vec<ObjectStatesChanged>,
}

fn see(
    mut seen: ResMut<Seen>,
    mut asked: MessageReader<OutcomeRequested>,
    mut refused: MessageReader<UseRefused>,
    mut noises: MessageReader<InteractionNoise>,
    mut blobs: MessageReader<ObjectStatesChanged>,
) {
    seen.asked.extend(asked.read().cloned());
    seen.refused.extend(refused.read().copied());
    seen.noises.extend(noises.read().cloned());
    seen.blobs.extend(blobs.read().cloned());
}

fn tag(name: &str) -> TagId {
    TagId::of(name)
}

fn load(app: &mut App, files: &[&str]) {
    let mut db = RecordDb::new();
    register_kinds(&mut db).expect("kinds");
    let mut sources: Vec<SourceId> = Vec::new();
    for (i, text) in files.iter().enumerate() {
        let source = db.add_source(format!("mod_{i}"), &sources);
        sources.push(source);
        let done = apply_record_file(&mut db, source, text, RecordFormat::Ron).expect("parses");
        assert!(done.errors.is_empty(), "{:?}", done.errors);
    }
    let mut words = Vocabulary::default();
    words.tags.extend(["lit", "holding.chalk"].map(str::to_owned));
    rebuild_interaction_data(app.world_mut(), &db, &words);
}

/// Resolves and indexes an object as a host's hook does.
fn place(app: &mut App, placement: PlacementId, record: &str) {
    let facts = ObjectFacts { record: RecordId::new(record), model: None, class: tag("brass") };
    let Resolved::Data(def) = app.world_mut().resource_mut::<InteractionData>().resolve(&facts, None) else { panic!("{record}") };
    let owner = app.world_mut().spawn_empty().id();
    app.world_mut().write_message(IndexChange::Insert {
        placement,
        def: Arc::new(def.def.clone()),
        object: Frame { translation: glam::Vec3::new(2.0, 0.0, 1.0), ..Frame::default() },
        owner,
        disabled: SmallVec::new(),
    });
    tick(app);
}

fn app(files: &[&str]) -> App {
    let mut app = App::new();
    app.add_plugins((TunablesPlugin, ScriptsPlugin, InteractionPlugin))
        .insert_resource(Time::<Fixed>::from_hz(HZ))
        .init_resource::<Seen>()
        .add_systems(bevy_app::Last, see);
    app.update();
    load(&mut app, files);
    place(&mut app, GONG, "gong_big");
    place(&mut app, LAMP, "wick");
    app
}

/// One frame: a fixed tick, then `Update`.
fn tick(app: &mut App) {
    app.world_mut().run_schedule(FixedUpdate);
    app.update();
}

fn use_by(app: &mut App, user: u128, actor: Handle, target: PlacementId, verb: &str, tags: &[&str]) {
    app.world_mut().write_message(ActivateCommand {
        user: UserKey::Player(PlayerKey(user)),
        actor,
        target,
        verb: Some(tag(verb)),
        slot: None,
        priority: 200,
        tags: tags.iter().map(|t| tag(t)).collect(),
    });
}

fn use_it(app: &mut App, target: PlacementId, verb: &str, tags: &[&str]) -> Seen {
    use_by(app, 1, PLAYER, target, verb, tags);
    tick(app);
    tick(app); // the noise and the blob go out with the next fixed tick
    std::mem::take(&mut *app.world_mut().resource_mut::<Seen>())
}

/// The verbs the gong offers now.
fn offers(app: &App) -> Vec<TagId> {
    let w = app.world();
    let def = w.resource::<InteractionDefs>().get(GONG).expect("indexed");
    let tags = w.resource::<InteractionStateTags>().tags(GONG);
    sf_interaction::rank_verbs(def, GONG, tags, |_| true).iter().map(|v| v.verb).collect()
}

#[test]
fn a_file_gives_a_verb_its_effect_and_the_state_offers_another_until_it_runs_out() {
    let mut app = app(&[BASE]);
    assert!(app.world().resource::<InteractionData>().issues().is_empty(), "{:?}", app.world().resource::<InteractionData>().issues());
    assert_eq!(offers(&app), [tag("hum"), tag("mark")]);

    let seen = use_it(&mut app, GONG, "hum", &[]);
    let [asked] = seen.asked.as_slice() else { panic!("{:?}", seen.asked) };
    assert_eq!((asked.user, asked.actor, asked.target, asked.verb), (Some(UserKey::Player(PlayerKey(1))), PLAYER, GONG, tag("hum")));
    assert_eq!((asked.effects.say.as_deref(), asked.effects.gives.as_slice()), (Some("gong-hums"), &[("flake".to_owned(), 1)][..]));
    let [noise] = seen.noises.as_slice() else { panic!("{:?}", seen.noises) };
    assert_eq!((noise.loudness_m, noise.maker, noise.reveals_maker), (25.0, asked.user, true));
    assert_eq!(noise.at, glam::Vec3::new(2.0, 0.0, 1.0));
    assert_eq!(offers(&app), [tag("mark"), tag("still")]);

    // It rings out: half a second at 60 Hz, two ticks of it gone.
    for _ in 0..27 {
        tick(&mut app);
    }
    assert!(offers(&app).contains(&tag("still")), "still ringing");
    tick(&mut app);
    tick(&mut app);
    assert_eq!(offers(&app), [tag("hum"), tag("mark")], "the verb is back");

    // Stilled by hand: the other verb's outcome, bound to the def layer, removes the state.
    use_it(&mut app, GONG, "hum", &[]);
    assert_eq!(use_it(&mut app, GONG, "still", &[]).asked.len(), 1);
    assert_eq!(offers(&app), [tag("hum"), tag("mark")]);
}

#[test]
fn an_unmet_need_refuses_with_its_text_and_changes_nothing() {
    let mut app = app(&[BASE]);
    let seen = use_it(&mut app, GONG, "mark", &[]);
    let [refused] = seen.refused.as_slice() else { panic!("{:?}", seen.refused) };
    assert_eq!(app.world().resource::<InteractionData>().reason_text(refused.reason), Some("gong-no-chalk"));
    assert!(seen.asked.is_empty() && app.world().resource::<InteractionObjectStates>().0.is_empty());

    let seen = use_it(&mut app, GONG, "mark", &["holding.chalk"]);
    assert!(seen.refused.is_empty() && seen.asked.len() == 1);
    assert!(app.world().resource::<InteractionStateTags>().tags(GONG).contains(&tag("marked")));
}

#[test]
fn two_uses_of_one_frame_and_a_scripts_use_of_a_hidden_verb_give_once() {
    let mut app = app(&[BASE]);
    use_by(&mut app, 2, Handle(900), GONG, "hum", &[]);
    assert_eq!(use_it(&mut app, GONG, "hum", &[]).asked.len(), 1);
    let script = |app: &mut App| {
        app.world_mut().write_message(ScriptActivate { target: Handle(GONG.0), actor: Handle(5), verb: Some(tag("hum")) });
        tick(app);
        std::mem::take(&mut *app.world_mut().resource_mut::<Seen>()).asked
    };
    assert!(script(&mut app).is_empty(), "it rings already");
    use_it(&mut app, GONG, "still", &[]);
    assert_eq!(script(&mut app).iter().map(|a| a.user).collect::<Vec<_>>(), [None]);
}

#[test]
fn a_verb_with_its_own_default_keeps_it_and_the_outcome_adds() {
    let mut app = app(&[BASE]);
    let seen = use_it(&mut app, LAMP, "snuff", &[]);
    assert_eq!(seen.asked.len(), 1);
    assert!(!app.world().resource::<Lights>().get(LAMP).expect("a light").state.lit, "the light's default ran");
    let tags = app.world().resource::<InteractionStateTags>().tags(LAMP);
    assert!(tags.contains(&tag("smoking")) && !tags.contains(&LIT), "{tags:?}");
}

/// A script's `Activate` names no verb: the needs of what the default would do still count.
#[test]
fn a_use_without_a_verb_meets_the_needs_of_the_default_it_runs() {
    let guard = r#"[define(kind: "sf.interact.outcome", id: "wick_guard", value: (
        verb: "snuff", match: (record: "wick"), needs: [(tags: (all: ["holding.chalk"]), say: "wick-guarded")], say: "wick-out",
    ))]"#;
    let mut app = app(&[BASE, guard]);
    let script = |app: &mut App, target: PlacementId| {
        app.world_mut().write_message(ScriptActivate { target: Handle(target.0), actor: Handle(5), verb: None });
        tick(app);
        std::mem::take(&mut *app.world_mut().resource_mut::<Seen>())
    };
    let seen = script(&mut app, LAMP);
    assert_eq!((seen.refused.len(), seen.asked.len()), (1, 0));
    assert!(app.world().resource::<Lights>().get(LAMP).expect("a light").state.lit, "refused: it stays lit");
    assert_eq!(script(&mut app, GONG).asked.iter().map(|a| a.verb).collect::<Vec<_>>(), [tag("hum")], "its best verb");
}

#[test]
fn a_patch_changes_one_field_and_a_typo_costs_only_its_record() {
    let patch = r#"[
        patch(kind: "sf.interact.outcome", id: "gong_hum", set: { "gives.flake": 3 }),
        define(kind: "sf.interact.outcome", id: "typo", value: (verb: "still", say: "x", removes: ["rnging"])),
    ]"#;
    let mut app = app(&[BASE, patch]);
    let data = app.world().resource::<InteractionData>();
    let found: Vec<_> = data.issues().iter().map(|i| (i.record.as_str(), i.field.as_str(), i.source.as_deref())).collect();
    assert_eq!(found, [("typo", "removes.0", Some("mod_1"))]);
    let seen = use_it(&mut app, GONG, "hum", &[]);
    assert_eq!((seen.asked[0].effects.gives.as_slice(), seen.asked[0].effects.say.as_deref()), (&[("flake".to_owned(), 3)][..], Some("gong-hums")));
    assert_eq!(offers(&app), [tag("mark"), tag("still")]);
}

#[test]
fn states_survive_a_reinsert_and_a_save() {
    let mut a = app(&[BASE]);
    use_it(&mut a, GONG, "mark", &["holding.chalk"]);
    place(&mut a, GONG, "gong_big");
    a.world_mut().write_message(IndexChange::Remove { placement: GONG, reason: InvalidReason::SlotDisabled });
    tick(&mut a);
    place(&mut a, GONG, "gong_big");
    assert!(a.world().resource::<InteractionStateTags>().tags(GONG).contains(&tag("marked")), "a data reload keeps it");

    use_it(&mut a, GONG, "hum", &[]);
    a.world_mut().write_message(IndexChange::unload(GONG));
    tick(&mut a);
    tick(&mut a);
    let blob = a.world().resource::<Seen>().blobs.last().expect("saved").clone();
    assert!(a.world().resource::<InteractionStateTags>().tags(GONG).is_empty());

    let mut b = app(&[BASE]);
    b.world_mut().write_message(ObjectStatesRest { placement: GONG, bytes: blob.bytes });
    tick(&mut b);
    assert_eq!(offers(&b), [tag("mark"), tag("still")], "it still rings");
    assert!(b.world().resource::<InteractionStateTags>().tags(GONG).contains(&tag("marked")));
    for _ in 0..30 {
        tick(&mut b);
    }
    assert_eq!(offers(&b), [tag("hum"), tag("mark")], "and rings out");
}
