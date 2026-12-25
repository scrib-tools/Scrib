//! Headless: a made-up mount and a real action body, from an approved use and a stick to the far side of a ditch and back on foot.

use std::time::Duration;

use bevy_math::Vec2;
use bevy_time::{TimePlugin, TimeUpdateStrategy};
use sf_action::{ActionState, BASE_RULES, CharacterId, CharacterParams, Origin, RuleKey, RuleSetBuilder, SlotInfo, SlotTable};
use sf_action_bevy::SfActionPlugin;
use sf_controller::{GroundHit, SurfaceId};
use sf_ids::PlayerKey;
use sf_interaction::{Button, GestureInput, UserKey};
use sf_interaction::data::{Vocabulary, register_kinds};
use sf_interaction_bevy::{ActivateCommand, InteractionPlugin, rebuild_interaction_data};
use sf_mount::MountFile;
use sf_records::{RecordDb, RecordFormat, apply_record_file};
use sf_script_bevy::{PLAYER, ScriptsPlugin};
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};
use smallvec::SmallVec;

use super::*;

const BEAST: PlacementId = PlacementId(77);
const ME: UserKey = UserKey::Player(PlayerKey(1));
const RECORDS: &str = r#"[
    define(kind: "sf.interact.verb", id: "ride", value: (label: "Ride")),
    define(kind: "sf.interact.def", id: "mount/strider", value: (verbs: { "ride": Some((requires: Some((none: ["ridden"])))) })),
]"#;

/// Flat ground with a ditch 2 m wide and 4 m deep at z 40, and no end of the world.
#[derive(Resource)]
struct Ditch;

impl GroundProbe for Ditch {
    fn probe(&self, queries: &[ProbeQuery], out: &mut [Option<GroundHit>]) {
        for (q, out) in queries.iter().zip(out) {
            let at = q.origin.to_f64();
            let floor = if (40.0..42.0).contains(&at.z) { -4.0 } else { 0.0 };
            #[allow(clippy::cast_possible_truncation)] // a test's few metres
            let gap = (at.y - floor) as f32 - q.radius - q.half_height;
            *out = (q.dir.y < -0.99 && gap <= q.max && gap > -1.0).then(|| GroundHit::new(WorldPos::from_f64(at.with_y(floor)), Vec3::Y, gap.max(0.0), SurfaceId::default()));
        }
    }
}

#[derive(Resource, Default)]
struct Keys(Vec2, Vec<ActionClass>, Vec<ActionClass>);

fn keys(mut keys: ResMut<Keys>, mut bodies: Query<&mut ActionCharacter>) {
    for mut c in &mut bodies {
        c.command = Command { stick: keys.0, ..Command::default() };
        for k in std::mem::take(&mut keys.1) {
            c.command.buttons.pressed.insert(k);
        }
        for k in &keys.2 {
            c.command.buttons.held.insert(*k);
        }
    }
}

struct Rig {
    app: App,
    me: Entity,
    beast: Entity,
}

impl Rig {
    fn new() -> Self {
        let mut app = App::new();
        let slots = ["loco.move", "air.fall"].into_iter().fold(SlotTable::new(), |t, s| t.with(s, SlotInfo::looping()));
        let slots = ["air.jump", "hurt", "air.land.normal", "air.land.hard"].into_iter().fold(slots, |t, s| t.with(s, SlotInfo::once(0.3)));
        let mut rules = RuleSetBuilder::new();
        rules.add_ron(&Origin::Framework, &BASE_RULES);
        app.add_plugins((TimePlugin, TunablesPlugin, ScriptsPlugin, InteractionPlugin, SfActionPlugin::<Ditch>::default(), MountPlugin::<Ditch>::default()))
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
            .insert_resource(ActionRules { rules: rules.build().expect("base rules"), slots: Box::new(slots) })
            .insert_resource(Ditch)
            .init_resource::<Keys>()
            .add_systems(FixedUpdate, keys.in_set(ActionSystems::Sample));
        app.world_mut().write_message(SetTunable::new("mounts.enabled", "true", SetBy::Console));
        let mut db = RecordDb::new();
        register_kinds(&mut db).expect("kinds");
        let source = db.add_source("mod", &[]);
        assert!(apply_record_file(&mut db, source, RECORDS, RecordFormat::Ron).expect("parses").errors.is_empty());
        let mut words = Vocabulary::default();
        words.tags.insert("ridden".to_owned());
        rebuild_interaction_data(app.world_mut(), &db, &words);
        let file = MountFile::parse(include_str!("../../../base/framework/mounts/mounts.toml")).expect("the shipped mounts");
        let kind = Arc::new(file.get("strider").expect("a strider").clone());
        let beast = app.world_mut().spawn(Mount::new(kind, BEAST, WorldspaceId::new("yard"), WorldPos::ORIGIN, 0.0)).id();
        let feet = WorldPos::ORIGIN.offset(Vec3::new(1.2, 0.0, 0.0));
        let body = ActionBody::new(Locomotion::new(feet, 0.0), MoverParams::default(), WorldPos::ORIGIN);
        let user = InteractionUser { user: ME, actor: PLAYER, priority: 200, tags: SmallVec::new() };
        let me = app.world_mut().spawn((ActionCharacter::new(CharacterId(1), ActionState::new(RuleKey::of("loco")), CharacterParams::default()), body, user)).id();
        let mut rig = Self { app, me, beast };
        rig.run(0.2);
        rig
    }

    fn run(&mut self, seconds: f32) {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a few seconds
        (0..(seconds * 60.0) as usize).for_each(|_| self.app.update());
    }

    fn ride(&mut self) {
        let use_it = ActivateCommand { user: ME, actor: PLAYER, target: BEAST, verb: Some(RIDE), slot: None, priority: 200, tags: SmallVec::new() };
        self.app.world_mut().write_message(use_it);
        self.run(1.0);
    }

    fn press(&mut self, k: ActionClass) {
        self.app.world_mut().resource_mut::<Keys>().1.push(k);
        self.run(0.05);
    }

    fn stick(&mut self, x: f32, z: f32) {
        self.app.world_mut().resource_mut::<Keys>().0 = Vec2::new(x, z);
    }

    fn mount(&self) -> &Mount {
        self.app.world().get(self.beast).expect("the mount")
    }

    fn at(&self) -> Vec3 {
        self.mount().loco.position.to_f64().as_vec3()
    }

    fn feet(&self) -> Vec3 {
        self.app.world().get::<ActionBody>(self.me).expect("a body").loco.position.to_f64().as_vec3()
    }

    fn on(&self) -> bool {
        let e = self.app.world().entity(self.me);
        assert_eq!(e.contains::<Riding>(), e.contains::<Carried>());
        e.contains::<Riding>()
    }
}

#[test]
fn on_its_back_at_a_walk_and_off_again() {
    let mut r = Rig::new();
    r.ride();
    assert!(r.on() && r.mount().rider() == Some(r.me), "in the saddle");
    assert!((r.feet().y - (1.55 - 0.9)).abs() < 0.05, "its hips on the saddle: {}", r.feet());
    r.stick(0.0, 1.0);
    r.run(3.0);
    assert_eq!(r.mount().gait(), Some("walk"));
    assert!(r.at().z > 3.0 && (r.feet().z - r.at().z).abs() < 0.2, "{} {}", r.at(), r.feet());
    r.press(ActionClass::Interact);
    r.stick(0.0, 0.0);
    r.run(4.0);
    assert!(!r.on() && r.mount().rider().is_none(), "on foot, the mount is free");
    assert!(r.feet().y.abs() < 0.02 && r.feet().distance(r.at()) > 0.7, "beside it: {} {}", r.feet(), r.at());
    let stood = r.at();
    r.ride();
    assert!(r.on(), "and up again");
    assert!(r.at().distance(stood) < 0.05);
}

#[test]
fn it_stops_at_the_ditch_and_jumps_it_when_asked() {
    let mut r = Rig::new();
    r.ride();
    r.stick(0.0, 1.0);
    r.run(0.1);
    r.press(ActionClass::Sprint);
    r.press(ActionClass::Sprint);
    r.run(12.0);
    let z = r.at().z;
    assert!((37.0..40.0).contains(&z) && r.at().y.abs() < 0.05 && r.mount().speed() < 0.2, "it stands before the ditch: {} {}", r.at(), r.mount().speed());
    // Back for a run-up, then over. It does not step over the edge as it turns.
    r.stick(0.0, -1.0);
    for _ in 0..200 {
        r.run(0.02);
        assert!(r.at().z < 40.0 && r.at().y.abs() < 0.05, "{}", r.at());
    }
    r.stick(0.0, 1.0);
    while r.at().z < 36.0 {
        r.run(0.02);
        assert!(r.on());
    }
    r.press(ActionClass::Jump);
    r.run(2.0);
    assert!(r.at().z > 42.0 && r.at().y.abs() < 0.05, "over the ditch: {}", r.at());
    assert!(r.on(), "and the rider with it");
}

#[test]
fn faster_gaits_turn_wider_and_a_lost_mount_lets_its_rider_fall() {
    let mut r = Rig::new();
    r.ride();
    r.stick(0.0, -1.0);
    r.run(3.0);
    assert!(r.at().z < -1.0, "it turned round");
    r.app.world_mut().despawn(r.beast);
    r.run(1.0);
    assert!(!r.on() && r.feet().y.abs() < 0.02, "on the ground: {}", r.feet());
}

#[test]
fn nothing_can_be_ridden_while_switched_off() {
    let mut r = Rig::new();
    r.app.world_mut().write_message(SetTunable::new("mounts.enabled", "false", SetBy::Console));
    r.run(0.1);
    r.ride();
    assert!(!r.on());
}

/// A game whose use key never reaches the body's command: its interact keys get the rider off, and the press that got it on
/// does not.
#[test]
fn the_interact_key_of_the_player_gets_off_and_the_press_that_got_on_does_not() {
    let mut r = Rig::new();
    let press = |r: &mut Rig, player| {
        let input = GestureInput { use_btn: Button { down: true, pressed: true, released: false }, ..GestureInput::default() };
        r.app.world_mut().write_message(InteractInput { player, input, class_verb: None, class_second: None });
    };
    press(&mut r, ME);
    r.ride();
    r.run(1.0);
    assert!(r.on(), "still up");
    press(&mut r, UserKey::Player(PlayerKey(2)));
    r.run(1.0);
    assert!(r.on(), "somebody else's key");
    press(&mut r, ME);
    r.run(1.5);
    assert!(!r.on());
}

/// Called from where its rider walked to, it comes and waits there; nobody else's whistle brings it, nor one it cannot hear.
#[test]
fn a_whistle_brings_the_one_ridden_last() {
    #[derive(Resource, Default)]
    struct Said(Vec<Answered>);
    let mut r = Rig::new();
    r.app.init_resource::<Said>().add_systems(Update, |mut a: MessageReader<Answer>, mut s: ResMut<Said>| s.0.extend(a.read().map(|a| a.answer)));
    let whistle = |r: &mut Rig, seconds| {
        let rider = r.me;
        r.app.world_mut().write_message(Whistle { rider });
        r.run(seconds);
        std::mem::take(&mut r.app.world_mut().resource_mut::<Said>().0)
    };
    assert_eq!(whistle(&mut r, 0.2), [Answered::NoMount], "it rode none yet");
    r.ride();
    r.press(ActionClass::Interact);
    r.run(3.0);
    assert!(!r.on());
    let put = |r: &mut Rig, z: f32| {
        let me = r.me;
        r.app.world_mut().get_mut::<ActionBody>(me).expect("a body").loco.position = WorldPos::ORIGIN.offset(Vec3::new(4.0, 0.0, z));
        r.run(0.1);
    };
    put(&mut r, -30.0);
    assert_eq!(whistle(&mut r, 15.0), [Answered::Comes]);
    let off = r.at().distance(r.feet());
    let (waits, radius) = (r.mount().kind.waits, r.mount().kind.radius);
    assert!(off <= waits && off > radius + 0.3 && r.mount().speed() < 0.05, "beside its caller: {off} m");
    assert!(!r.app.world().entity(r.beast).contains::<Comes>(), "it waits");
    r.ride();
    assert!(r.on(), "and lets them up again");
    r.press(ActionClass::Interact);
    r.run(3.0);
    // Beyond the ditch: as near as it dares, and it says so.
    put(&mut r, 60.0);
    assert_eq!(whistle(&mut r, 40.0), [Answered::Comes, Answered::NoWay]);
    assert!(r.at().z < 40.0 && r.at().y.abs() < 0.05, "{}", r.at());
    put(&mut r, 500.0);
    assert_eq!(whistle(&mut r, 0.2), [Answered::TooFar]);
}

/// A big one lowers its back for the climb and stands up with its rider.
#[test]
fn one_that_kneels_is_up_again_with_its_rider() {
    let mut r = Rig::new();
    let mut kind = (*r.mount().kind).clone();
    (kind.kneel, kind.climb) = (0.8, 2.0);
    r.app.world_mut().get_mut::<Mount>(r.beast).expect("the mount").kind = Arc::new(kind);
    let use_it = ActivateCommand { user: ME, actor: PLAYER, target: BEAST, verb: Some(RIDE), slot: None, priority: 200, tags: SmallVec::new() };
    r.app.world_mut().write_message(use_it);
    let mut lowest = 0.0_f32;
    for _ in 0..50 {
        r.run(0.02);
        lowest = lowest.max(r.mount().knelt[1]);
    }
    assert!(lowest > 0.7, "{lowest}");
    r.run(1.5);
    assert!(r.on() && r.mount().knelt.iter().all(|k| k.abs() < 1e-6));
    assert!((r.feet().y - (1.55 - 0.9)).abs() < 0.05, "{}", r.feet());
}
