//! `IN43` headless: a made-up ladder and a real action body on flat ground, from an `ActivateCommand` and a stick to the
//! feet at the other end.

use std::time::Duration;

use bevy_time::{TimePlugin, TimeUpdateStrategy};
use glam::{Vec2, Vec3};
use sf_action::{ActionClass, ActionState, BASE_RULES, CharacterId, CharacterParams, Origin, RuleKey, RuleSetBuilder, SlotInfo, SlotTable, ViewDir};
use sf_action_bevy::{ActionBody, ActionCharacter, ActionRules, ActionSystems, Carried, Operated, SfActionPlugin};
use sf_controller::{GroundHit, GroundProbe, Locomotion, MoverParams, ProbeQuery, SurfaceId};
use sf_coords::WorldPos;
use sf_ids::PlayerKey;
use sf_interaction::data::{ObjectFacts, Vocabulary, register_kinds};
use sf_interaction::{Side, SlotRef, TagId, UserKey};
use sf_records::{RecordDb, RecordFormat, RecordId, apply_record_file};
use sf_script_bevy::sf_script::Handle;
use sf_script_bevy::{PLAYER, ScriptsPlugin};
use sf_tunables_bevy::TunablesPlugin;
use smallvec::SmallVec;

use super::*;

const LOFT: PlacementId = PlacementId(43);
pub(super) const ME: UserKey = UserKey::Player(PlayerKey(1));
const TOP: f32 = 3.0;

const RECORDS: &str = r#"[
    define(kind: "sf.interact.verb", id: "scale", value: (label: "Scale")),
    define(kind: "sf.interact.def", id: "loft_steps", value: (slots: { "way": (
        kind: Ladder((chain: [(0.0, 0.0, 0.3), (0.0, 3.0, 0.3)], rung_spacing: 0.3)), verb: "scale",
        entrances: [(side: Bottom, approach: (0.0, 0.0, 0.8)), (side: Top, approach: (0.0, 3.0, -0.6))],
    ) })),
]"#;

/// Ground at 0, and a loft at [`TOP`] behind the ladder (z < 0).
#[derive(Resource)]
struct Loft;

impl GroundProbe for Loft {
    fn probe(&self, queries: &[ProbeQuery], out: &mut [Option<GroundHit>]) {
        for (q, out) in queries.iter().zip(out) {
            let at = q.origin.to_f64().as_vec3();
            let floor = if at.z < 0.0 && at.y >= TOP - 0.01 { TOP } else { 0.0 };
            let gap = at.y - q.radius - q.half_height - floor;
            *out = (q.dir.y < -0.99 && gap <= q.max).then(|| {
                let point = WorldPos::from_f64(Vec3::new(at.x, floor, at.z).as_dvec3());
                GroundHit::new(point, Vec3::Y, gap.max(0.0), SurfaceId::default())
            });
        }
    }
}

/// The player's stick and presses, for every tick until changed (a press: one).
#[derive(Resource, Default)]
pub(super) struct Keys(pub Vec2, pub Option<ActionClass>);

fn keys(mut keys: ResMut<Keys>, mut bodies: Query<&mut ActionCharacter>) {
    for mut c in &mut bodies {
        c.command.stick = keys.0;
        // It looks along the ladder's way, -z.
        c.command.view = ViewDir { yaw: std::f32::consts::PI, pitch: 0.0 };
        c.command.buttons = sf_action::ButtonEdges::default();
        if let Some(k) = keys.1.take() {
            c.command.buttons.pressed.insert(k);
        }
    }
}

#[derive(Resource, Default)]
struct Told(Vec<LadderStep>);

fn app(z: f32) -> (App, Entity) {
    rig(RECORDS, "loft_steps", LOFT, z)
}

/// The object `id` of `records` at the origin and a walking player `z` m from it.
pub(super) fn rig(records: &str, id: &str, placement: PlacementId, z: f32) -> (App, Entity) {
    let mut app = App::new();
    let slots = SlotTable::new()
        .with("loco.move", SlotInfo::looping())
        .with("air.fall", SlotInfo::looping())
        .with("air.jump", SlotInfo::once(0.3))
        .with("hurt", SlotInfo::once(0.3))
        .with("air.land.normal", SlotInfo::once(0.25))
        .with("air.land.hard", SlotInfo::once(0.5));
    let mut rules = RuleSetBuilder::new();
    rules.add_ron(&Origin::Framework, &BASE_RULES);
    rules.add_ron(&Origin::Mod("test".into()), r#"[
        (id: "hurt", kind: Forced, category: Forced, slots: ["hurt"]),
        (id: "down", kind: Forced, category: Forced, slots: ["hurt"], owner: Physics, exits: [(on: HandBack, to: Rule("loco"))]),
    ]"#);
    app.add_plugins((TimePlugin, TunablesPlugin, ScriptsPlugin, InteractionPlugin, SfActionPlugin::<Loft>::default()))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(ActionRules { rules: rules.build().expect("base rules"), slots: Box::new(slots) })
        .insert_resource(Loft)
        .init_resource::<Keys>()
        .init_resource::<Told>()
        .add_systems(FixedUpdate, keys.in_set(ActionSystems::Sample))
        .add_systems(bevy_app::Last, |mut told: ResMut<Told>, mut r: MessageReader<LadderReport>| told.0.extend(r.read().map(|r| r.step)));
    let mut db = RecordDb::new();
    register_kinds(&mut db).expect("kinds");
    let source = db.add_source("mod", &[]);
    assert!(apply_record_file(&mut db, source, records, RecordFormat::Ron).expect("parses").errors.is_empty());
    rebuild_interaction_data(app.world_mut(), &db, &Vocabulary::default());
    let facts = ObjectFacts { record: RecordId::new(id), model: None, class: TagId::default() };
    let Resolved::Data(def) = app.world_mut().resource_mut::<InteractionData>().resolve(&facts, None) else { panic!("a def") };
    let (def, owner) = (Arc::new(def.def.clone()), app.world_mut().spawn_empty().id());
    app.world_mut().write_message(IndexChange::Insert { placement, def, object: Frame::default(), owner, disabled: SmallVec::new() });
    let feet = WorldPos::from_f64(Vec3::new(0.2, if z < 0.0 { TOP } else { 0.0 }, z).as_dvec3());
    let body = ActionBody::new(Locomotion::new(feet, 0.0), MoverParams::default(), WorldPos::ORIGIN);
    let user = InteractionUser { user: ME, actor: PLAYER, priority: 200, tags: SmallVec::new() };
    let character = ActionCharacter::new(CharacterId(1), ActionState::new(RuleKey::of("loco")), CharacterParams::default());
    let e = app.world_mut().spawn((character, body, user)).id();
    frames(&mut app, 5);
    (app, e)
}

pub(super) fn frames(app: &mut App, n: usize) {
    (0..n).for_each(|_| app.update());
}

fn use_ladder(app: &mut App, actor: Handle) {
    app.world_mut().write_message(ActivateCommand { user: ME, actor, target: LOFT, verb: Some(TagId::of("scale")), slot: Some(0), priority: 200, tags: SmallVec::new() });
}

pub(super) fn feet(app: &App, e: Entity) -> Vec3 {
    seat::feet_of(app.world().get::<ActionBody>(e).expect("a body"))
}

fn free(app: &App, e: Entity) -> bool {
    let e = app.world().entity(e);
    !e.contains::<Carried>() && !e.contains::<Operated>() && app.world().resource::<InteractionClaims>().0.hold(ME).is_none()
}

fn told(app: &mut App) -> Vec<LadderStep> {
    std::mem::take(&mut app.world_mut().resource_mut::<Told>().0)
}

/// On the ladder at the end it stands at.
fn on(z: f32) -> (App, Entity) {
    let (mut app, e) = app(z);
    use_ladder(&mut app, PLAYER);
    frames(&mut app, 40);
    (app, e)
}

#[test]
fn up_the_ladder_onto_the_loft_and_down_again() {
    let (mut app, e) = on(1.0);
    assert!((feet(&app, e) - Vec3::new(0.0, 0.0, 0.3)).length() < 0.01, "on the first rung: {}", feet(&app, e));
    assert_eq!(app.world().resource::<InteractionClaims>().0.claim_on(SlotRef { placement: LOFT, slot: 0 }).map(|c| c.user), Some(ME));
    app.world_mut().resource_mut::<Keys>().0 = Vec2::NEG_Y;
    frames(&mut app, 60);
    let half = feet(&app, e);
    assert!((half.y - 1.2).abs() < 0.05 && !free(&app, e), "a second at 1.2 m/s: {half}");
    let (prev, curr) = app.world().get::<ActionBody>(e).expect("a body").poses();
    assert!((prev.position.delta_f32(curr.position).y - 0.02).abs() < 1e-3, "drawn between the ticks");
    frames(&mut app, 115);
    app.world_mut().resource_mut::<Keys>().0 = Vec2::ZERO;
    frames(&mut app, 10);
    assert!((feet(&app, e) - Vec3::new(0.0, TOP, -0.6)).length() < 0.35 && feet(&app, e).z < -0.5, "stands on the loft: {}", feet(&app, e));
    assert!((feet(&app, e).y - TOP).abs() < 0.02 && free(&app, e));
    assert!(app.world().get::<ActionBody>(e).expect("a body").loco.grounded.is_some());
    assert_eq!(told(&mut app), [LadderStep::On(Side::Bottom), LadderStep::Off(Side::Top)]);

    use_ladder(&mut app, PLAYER);
    app.world_mut().resource_mut::<Keys>().0 = Vec2::Y;
    frames(&mut app, 175);
    app.world_mut().resource_mut::<Keys>().0 = Vec2::ZERO;
    frames(&mut app, 10);
    assert!(feet(&app, e).y.abs() < 0.02 && feet(&app, e).z > 0.7 && free(&app, e), "{}", feet(&app, e));
    assert_eq!(told(&mut app), [LadderStep::On(Side::Top), LadderStep::Off(Side::Bottom)]);
}

#[test]
fn a_jump_halfway_falls_and_counts_the_fall_from_there() {
    let (mut app, e) = on(1.0);
    app.world_mut().resource_mut::<Keys>().0 = Vec2::NEG_Y;
    frames(&mut app, 75);
    let from = feet(&app, e).y;
    *app.world_mut().resource_mut::<Keys>() = Keys(Vec2::ZERO, Some(ActionClass::Jump));
    let mut fall = 0.0f32;
    for _ in 0..60 {
        app.update();
        fall = fall.max(app.world().get::<ActionCharacter>(e).expect("one").state.body.fall_height);
    }
    assert!(feet(&app, e).y.abs() < 0.02 && free(&app, e));
    assert!(from > 1.3 && (fall - from).abs() < 0.2, "fell {fall} from {from}");
    assert_eq!(told(&mut app)[1..], [LadderStep::LetGo(LetGo::Jump)]);
}

#[test]
fn a_second_use_gets_off_near_an_end_only() {
    let (mut app, e) = on(1.0);
    app.world_mut().resource_mut::<Keys>().0 = Vec2::NEG_Y;
    frames(&mut app, 75);
    app.world_mut().resource_mut::<Keys>().0 = Vec2::ZERO;
    use_ladder(&mut app, PLAYER);
    frames(&mut app, 30);
    assert!(!free(&app, e) && feet(&app, e).y > 1.3, "the middle is no end");
    let rest = app.world().get::<Carried>(e).expect("on it").rest.0.to_f64().as_vec3();
    assert!((rest - Vec3::new(0.0, TOP, -0.6)).length() < 1e-3 || (rest - Vec3::new(0.0, 0.0, 0.8)).length() < 1e-3, "a save stands: {rest}");
    app.world_mut().resource_mut::<Keys>().0 = Vec2::Y;
    frames(&mut app, 45);
    app.world_mut().resource_mut::<Keys>().0 = Vec2::ZERO;
    use_ladder(&mut app, PLAYER);
    frames(&mut app, 30);
    assert!(free(&app, e) && feet(&app, e).y.abs() < 0.02, "{}", feet(&app, e));
}

#[test]
fn a_ladder_a_world_or_a_place_that_goes_frees_the_climber() {
    let gone: [fn(&mut App, Entity); 3] = [
        |app, _| {
            app.world_mut().write_message(IndexChange::unload(LOFT));
        },
        |app, _| forget_world(app.world_mut()),
        |app, e| app.world_mut().get_mut::<ActionBody>(e).expect("one").teleport(WorldPos::from_f64(Vec3::new(9.0, 0.0, 9.0).as_dvec3()), 0.0),
    ];
    for (i, go) in gone.into_iter().enumerate() {
        let (mut app, e) = on(1.0);
        app.world_mut().resource_mut::<Keys>().0 = Vec2::NEG_Y;
        frames(&mut app, 60);
        app.world_mut().resource_mut::<Keys>().0 = Vec2::ZERO;
        go(&mut app, e);
        frames(&mut app, 60);
        assert!(free(&app, e) && feet(&app, e).y.abs() < 0.02, "{i}: {}", feet(&app, e));
        assert_eq!(feet(&app, e).x > 8.0, i == 2, "{i}: a teleport stays where it went");
        assert!(app.world().resource::<LadderUses>().get(ME).is_none());
    }
}

/// A blow (its reaction, a stagger's or a death's, is a forced move) and the host's word for a death without one.
#[test]
fn a_blow_or_the_hosts_word_lets_go() {
    for blow in [true, false] {
        let (mut app, e) = on(1.0);
        app.world_mut().resource_mut::<Keys>().0 = Vec2::NEG_Y;
        frames(&mut app, 75);
        app.world_mut().resource_mut::<Keys>().0 = Vec2::ZERO;
        app.world_mut().write_message(LetGoOfLadder { entity: Entity::PLACEHOLDER });
        frames(&mut app, 3);
        assert!(!free(&app, e) && feet(&app, e).y > 1.3, "someone else's word is not for it");
        if blow {
            let hurt = sf_action::Forced { rule: RuleKey::of("hurt"), side: 0 };
            app.world_mut().get_mut::<ActionCharacter>(e).expect("one").state.forced = Some(hurt);
        } else {
            app.world_mut().write_message(LetGoOfLadder { entity: e });
        }
        frames(&mut app, 60);
        assert!(free(&app, e) && feet(&app, e).y.abs() < 0.02, "{blow}: {}", feet(&app, e));
        assert_eq!(told(&mut app)[1..], [LadderStep::LetGo(if blow { LetGo::Struck } else { LetGo::Host })]);
    }
}
