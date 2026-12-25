//! Headless, with made-up states and made-up objects, all of it from record files; over flat ground.

use std::sync::Arc;
use std::time::Duration;

use bevy_ecs::system::RunSystemOnce;
use bevy_time::{Fixed, Time, TimePlugin, TimeUpdateStrategy};
use sf_controller::{GroundHit, GroundProbe, ProbeQuery};
use sf_effects::{Tag, WorldRules};
use sf_effects_bevy::EffectIndex;
use sf_interaction::data::{ObjectFacts, Vocabulary};
use sf_interaction::{Frame, HostEffects, Tick};
use sf_interaction_bevy::{Destructibles, IndexChange, InteractionData, InteractionPlugin, Resolved, rebuild_interaction_data};
use sf_reactions_bevy::{SfReactionsPlugin, StartOver};
use sf_records::{RecordDb, RecordFormat, RecordId, apply_record_file};
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};
use sf_world::WorldspaceId;
use sf_world_bevy::{ActiveWorldspace, WorldspaceRegistry, to_grid};

use super::*;

const CONTENT: &str = r#"[
  define(kind: "sf.effects.state", id: "glowing", value: (tag: "state.glowing", lasts_s: 30.0,
    gives_off: Some((tags: ["heat"], reach_m: 0.6, after_s: 1.0, every_s: 0.5)), harms: Some((amount: 2.0, every_s: 0.5, kind: "scorch")))),
  define(kind: "sf.effects.state", id: "wick", value: (tag: "state.wick", lamp: ["lantern"], spills: Some((tags: ["heat"], reach_m: 1.0)))),
  define(kind: "sf.effects.reaction", id: "light", value: (on: ["heat"], has: ["fuel"], lacks: ["state"], gives: Some("glowing"))),
  define(kind: "sf.effects.reaction", id: "kindle", value: (on: ["heat"], has: ["lantern"], gives: Some("wick"))),
  define(kind: "sf.effects.reaction", id: "douse", value: (on: ["water"], has: ["state"], takes: ["state"])),
  define(kind: "sf.effects.thing", id: "reed", value: (material: Some("reed"), tags: ["fuel"])),
  define(kind: "sf.effects.thing", id: "lamps", value: (lamp: true, tags: ["lantern"])),
  define(kind: "sf.interact.def", id: "hamper", value: (material: Some("reed"), destructible: Some((health: 6.0, ignore_external: false, loot: None, salvage: [],
    stages: [(at: 0.0, model: None, debris: [], chunks: None, effect: None, on_break: None)])))),
  define(kind: "sf.interact.def", id: "anvil", value: (material: Some("iron"), destructible: Some((health: 6.0, ignore_external: false, loot: None, salvage: [],
    stages: [(at: 0.0, model: None, debris: [], chunks: None, effect: None, on_break: None)])))),
  define(kind: "sf.interact.def", id: "chest", value: (destructible: Some((health: 6.0, ignore_external: false, loot: None, salvage: [],
    stages: [(at: 0.0, model: None, debris: [], chunks: None, effect: None, on_break: None)])))),
  define(kind: "sf.interact.def", id: "lantern", value: (slots: { "flame": Some((kind: Light((radius_m: 4.0, intensity: 1.0, lit_default: true)), verb: "snuff")) },
    destructible: Some((health: 1.0, ignore_external: false, loot: None, salvage: [],
    stages: [(at: 0.0, model: None, debris: [], chunks: None, effect: None, on_break: None)])))),
]"#;

const DT: f64 = 1.0 / 60.0;
const FIRST: PlacementId = PlacementId(1);
const SECOND: PlacementId = PlacementId(2);
const LANTERN: PlacementId = PlacementId(3);

#[derive(Resource, Default)]
struct Yard;

impl GroundProbe for Yard {
    fn probe(&self, _: &[ProbeQuery], out: &mut [Option<GroundHit>]) {
        out.fill(None);
    }
}

/// What was told.
#[derive(Resource, Default)]
struct Seen {
    broken: Vec<PlacementId>,
    lights: Vec<(bool, Option<TagId>)>,
}

fn app(on: bool) -> App {
    let mut db = RecordDb::new();
    sf_effects::register_kinds(&mut db).unwrap();
    sf_interaction::data::register_kinds(&mut db).unwrap();
    let source = db.add_source("test", &[]);
    assert_eq!(apply_record_file(&mut db, source, CONTENT, RecordFormat::Ron).unwrap().errors, []);
    let (rules, issues) = WorldRules::build(&db, |_| true);
    assert_eq!(issues, []);
    let mut app = App::new();
    app.add_plugins((TimePlugin, TunablesPlugin, InteractionPlugin, SfReactionsPlugin::<Yard>::default(), BurningThingsPlugin))
        .init_resource::<Yard>()
        .init_resource::<EffectIndex>()
        .init_resource::<Seen>()
        .insert_resource(Time::<Fixed>::from_hz(60.0))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(DT)))
        .insert_resource(ActiveWorldspace(Some(WorldspaceId::new("yard"))))
        .insert_resource(WorldRulesRes(rules))
        .add_systems(FixedLast, |mut d: MessageReader<Destroyed>, mut l: MessageReader<LightChanged>, mut seen: ResMut<Seen>| {
            seen.broken.extend(d.read().map(|d| d.0.placement));
            seen.lights.extend(l.read().map(|l| (l.0.lit, l.1)));
        });
    let mut vocabulary = Vocabulary::default();
    vocabulary.materials.extend(["reed".to_owned(), "iron".to_owned()]);
    vocabulary.add_verb("snuff", sf_interaction::data::VerbData { label: "Snuff".into(), ..Default::default() });
    rebuild_interaction_data(app.world_mut(), &db, &vocabulary);
    app.update();
    switch(&mut app, on);
    app
}

fn switch(app: &mut App, on: bool) {
    app.world_mut().write_message(SetTunable::new("magic.world.enabled", on.to_string(), SetBy::Console));
    wait(app, 0.05);
}

fn wait(app: &mut App, seconds: f64) {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a few hundred")]
    (0..(seconds / DT).round() as u32).for_each(|_| app.update());
}

/// A thing of the record `def`, 1 m wide, its carrier made of `own`.
fn place(app: &mut App, id: PlacementId, def: &str, own: &str, x: f32) -> Entity {
    let facts = ObjectFacts { record: RecordId::new(def), model: None, class: TagId::of("yard") };
    let Resolved::Data(found) = app.world_mut().resource_mut::<InteractionData>().resolve(&facts, None) else { panic!("no def {def}") };
    let own = vec![Tag::new(own)];
    let made = app.world_mut().run_system_once(move |mut commands: Commands, mut registry: ResMut<WorldspaceRegistry>| {
        let (cell, transform) = to_grid(WorldPos::ORIGIN.offset(Vec3::X * x));
        let root = registry.ensure(&mut commands, &WorldspaceId::new("yard")).root;
        let reacts = Reacts { own: own.clone(), radius: 0.5, height: 1.0, foot: Vec3::ZERO, owner: None };
        commands.spawn((reacts, Thing(id), cell, transform, ChildOf(root))).id()
    });
    let entity = made.unwrap();
    let object = Frame { translation: Vec3::X * x, ..Frame::default() };
    app.world_mut().write_message(IndexChange::Insert { placement: id, def: Arc::new(found.def.clone()), object, owner: entity, disabled: std::iter::empty().collect() });
    wait(app, 0.05);
    entity
}

/// A verb whose outcome says `meets` was used on it.
fn used(app: &mut App, target: PlacementId, meets: &str) {
    app.world_mut().write_message(OutcomeRequested {
        tick: Tick::default(),
        user: None,
        actor: sf_script_bevy::sf_script::Handle(9),
        by_hand: true,
        target,
        verb: TagId::of("touch"),
        outcome: RecordId::new("touch"),
        effects: Arc::new(HostEffects { meets: vec![meets.to_owned()], ..HostEffects::default() }),
        held: None,
    });
    wait(app, 0.1);
}

fn tagged(app: &App, id: PlacementId, tag: &str) -> bool {
    app.world().resource::<InteractionStateTags>().tags(id).contains(&TagId::of(tag))
}

fn lit(app: &App) -> bool {
    app.world().resource::<Lights>().get(LANTERN).expect("a lamp").state.lit
}

fn hand(app: &mut App, lit: bool) {
    app.world_mut().write_message(SetLight { placement: LANTERN, lit, culprit: None, cause: None });
    wait(app, 0.1);
}

#[test]
fn a_chest_set_alight_by_hand_breaks_and_lights_the_next() {
    let mut app = app(true);
    place(&mut app, FIRST, "chest", "fuel", 0.0);
    place(&mut app, SECOND, "chest", "fuel", 1.5);
    used(&mut app, FIRST, "heat");
    assert!(tagged(&app, FIRST, "state.glowing"), "a verb can ask for the state");
    assert!(!tagged(&app, SECOND, "state.glowing"), "only the one that was used");
    wait(&mut app, 1.2);
    assert!(tagged(&app, SECOND, "state.glowing"));
    assert_eq!(app.world().resource::<Seen>().broken, []);
    wait(&mut app, 0.5);
    assert_eq!(app.world().resource::<Seen>().broken, [FIRST], "6 points at 2 each half second");
    wait(&mut app, 1.2);
    assert_eq!(app.world().resource::<Seen>().broken, [FIRST, SECOND]);
}

#[test]
fn water_saves_what_burns_and_the_tag_goes() {
    let mut app = app(true);
    place(&mut app, FIRST, "chest", "fuel", 0.0);
    used(&mut app, FIRST, "heat");
    used(&mut app, FIRST, "water");
    assert!(!tagged(&app, FIRST, "state.glowing"));
    wait(&mut app, 3.0);
    assert_eq!(app.world().resource::<Seen>().broken, []);
    assert!(app.world().resource::<Destructibles>().get(FIRST).is_some());
}

#[test]
fn a_lamp_and_its_state_follow_each_other_once() {
    let mut app = app(true);
    place(&mut app, LANTERN, "lantern", "lantern", 0.0);
    assert!(lit(&app) && tagged(&app, LANTERN, "state.wick"), "lit from the start, so its state runs");
    used(&mut app, LANTERN, "water");
    assert!(!lit(&app) && !tagged(&app, LANTERN, "state.wick"));
    hand(&mut app, true);
    assert!(lit(&app) && tagged(&app, LANTERN, "state.wick"), "by hand the state follows");
    hand(&mut app, false);
    assert!(!lit(&app) && !tagged(&app, LANTERN, "state.wick"));
    used(&mut app, LANTERN, "heat");
    assert!(lit(&app));
    let wick = Some(TagId::of("state.wick"));
    assert_eq!(app.world().resource::<Seen>().lights, [(false, wick), (true, None), (false, None), (true, wick)], "no echo");
    app.world_mut().write_message(StartOver);
    switch(&mut app, false);
    assert!(lit(&app), "switched off it is only a lamp, and stays as it is");
    assert!(!tagged(&app, LANTERN, "state.wick"));
}

#[test]
fn only_a_lit_lamp_that_breaks_sets_fire() {
    for (burns, x) in [(true, 1.2), (false, 1.2), (true, 9.0)] {
        let mut app = app(true);
        place(&mut app, LANTERN, "lantern", "lantern", 0.0);
        place(&mut app, FIRST, "chest", "fuel", x);
        hand(&mut app, burns);
        app.world_mut().write_message(PropDamage { placement: LANTERN, amount: 5.0, kind: TagId::of("blow"), point: Vec3::ZERO, dir: Vec3::X, culprit: None });
        wait(&mut app, 0.1);
        assert_eq!(app.world().resource::<Seen>().broken, [LANTERN]);
        assert_eq!(tagged(&app, FIRST, "state.glowing"), burns && x < 2.0, "lit {burns}, {x} m off");
    }
}

#[test]
fn a_thing_that_is_gone_leaves_no_tag_and_switched_off_nothing_burns() {
    let mut app = app(true);
    let chest = place(&mut app, FIRST, "chest", "fuel", 0.0);
    used(&mut app, FIRST, "heat");
    app.world_mut().despawn(chest);
    assert!(!tagged(&app, FIRST, "state.glowing"));
    switch(&mut app, false);
    place(&mut app, SECOND, "chest", "fuel", 5.0);
    used(&mut app, SECOND, "heat");
    wait(&mut app, 3.0);
    assert!(!tagged(&app, SECOND, "state.glowing"));
    assert_eq!(app.world().resource::<Seen>().broken, []);
}

/// An object of the index alone, as a game's cells bring them.
fn index(app: &mut App, id: PlacementId, def: &str, x: f32) {
    let facts = ObjectFacts { record: RecordId::new(def), model: None, class: TagId::of("yard") };
    let Resolved::Data(found) = app.world_mut().resource_mut::<InteractionData>().resolve(&facts, None) else { panic!("no def {def}") };
    let owner = app.world_mut().run_system_once(|mut commands: Commands, mut registry: ResMut<WorldspaceRegistry>| {
        let (cell, transform) = to_grid(WorldPos::ORIGIN);
        let root = registry.ensure(&mut commands, &WorldspaceId::new("yard")).root;
        commands.spawn((cell, transform, ChildOf(root))).id()
    });
    let object = Frame { translation: Vec3::X * x, ..Frame::default() };
    let change = IndexChange::Insert { placement: id, def: Arc::new(found.def.clone()), object, owner: owner.unwrap(), disabled: std::iter::empty().collect() };
    app.world_mut().write_message(change);
    wait(app, 0.1);
}

fn stands(app: &App, id: PlacementId) -> bool {
    app.world().resource::<Things>().0.contains_key(&id)
}

#[test]
fn objects_of_the_index_burn_by_what_their_def_is_made_of() {
    let mut app = app(false);
    app.insert_resource(Bodies(|_, ids| vec![Some(Body { on: None, middle: Vec3::Y * 0.5, half: Vec3::splat(0.5) }); ids.len()]));
    index(&mut app, FIRST, "hamper", 0.0);
    index(&mut app, SECOND, "anvil", 1.2);
    index(&mut app, LANTERN, "lantern", -1.2);
    assert!(!stands(&app, FIRST), "switched off there is none");
    switch(&mut app, true);
    assert_eq!([FIRST, SECOND, LANTERN].map(|id| stands(&app, id)), [true, false, true], "iron does not react; listed: {:?}", app.world().resource::<stand::Listed>());
    assert!(tagged(&app, LANTERN, "state.wick"), "a lamp that is lit");
    used(&mut app, FIRST, "heat");
    assert!(tagged(&app, FIRST, "state.glowing"));
    // Moved: indexed again elsewhere, and burns on there.
    index(&mut app, FIRST, "hamper", 4.0);
    assert!(tagged(&app, FIRST, "state.glowing"));
    let who = app.world().resource::<Things>().0[&FIRST];
    let at = app.world_mut().run_system_once(move |at: WorldPosOf| at.get(who).unwrap().to_f64().x).unwrap();
    assert!((at - 4.0).abs() < 1e-3, "{at}");
    app.world_mut().write_message(IndexChange::unload(FIRST));
    wait(&mut app, 0.1);
    assert!(!stands(&app, FIRST) && !tagged(&app, FIRST, "state.glowing"));
    switch(&mut app, false);
    assert!(!stands(&app, LANTERN) && lit(&app));
}
