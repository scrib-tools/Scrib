//! CB-29 is reachable (scene `level-sparring`): over the real level file, with the scene's own `--set` flags, the player walks from the
//! start to a stand before the higher and one before the lower dummy and strikes them, in both views.
//!
//! The walk, the ground, the swing and the lean are the game's; made up is the blade's path, since the clips need an install: `light1`
//! sweeps level at the height it has on the baked clips (`docs/ledger/combat-feel.md`, BG-456).

use std::f32::consts::PI;

use bevy::prelude::*;
use mw_game_core::player::PlayerBody;
use mw_player_bevy::combat::Stance;
use mw_player_bevy::dummy::{self, TrainingDummy};
use mw_player_bevy::{PLAYER_CHARACTER, feel};
use sf_action::{ActionClass, ActionState, CharacterParams, PlayerId, RuleKey, SlotKey};
use sf_action_bevy::{ActionBody, ActionCharacter, InputTaken, PlayerControls, PlayerInput};
use sf_anim::{SocketTrack, Trs};
use sf_camera::{Look, ViewChoice};
use sf_camera_bevy::PlayerCamera;
use sf_combat::LeanRules;
use sf_combat_bevy::{CombatData, HitLanded};
use sf_controller::Locomotion;
use sf_coords::WorldPos;
use sf_level::Level;
use sf_tunables_bevy::{SetBy, SetTunable, Tunables};
use sf_ui::{SettingsStore, UiRegistry};
use sf_ui_bevy::{UiRegistryRes, UiSettingsStore};

use super::archery_tests::{game_with, open, records};
use super::sparring_lab::LEVEL;

/// `light1`'s slot: its length, and from when to when the blade crosses.
const SLASH: (&str, f32, f32, f32) = ("attack.sword_1h.slash", 0.8, 0.6, 0.8);
/// The blade's height through `light1`, and its radius, m.
const BLADE: (f32, f32) = (1.2, 0.08);
const HEIGHT: f32 = 0.75;

/// A dummy, the ways to it from the start (x, z) and where the last one stops.
struct Way {
    to: &'static str,
    by: &'static [(f32, f32)],
}
const HIGH: Way = Way { to: "dummy-high", by: &[(3.0, 0.0), (4.0, -4.0), (4.4, -5.0)] };
const LOW: Way = Way { to: "dummy-low", by: &[(7.5, -1.0), (7.5, -5.0), (7.5, -6.1)] };

#[derive(Resource, Default)]
struct Hits(Vec<Entity>);

struct Lab {
    app: App,
    body: Entity,
    camera: Entity,
}

/// What one swing did, and where from: over the other's feet (m, positive: the player is higher) and beside them.
#[derive(Debug)]
struct Blow {
    landed: bool,
    above: f32,
    away: f32,
}

fn level() -> Level {
    crate::level::find(LEVEL).expect("the level loads").1
}

/// The `--set` words of the scene's entry.
fn scene_sets() -> Vec<(String, String)> {
    let scenes = mw_base::GAME.text("scenes.ron");
    let entry = scenes.split("name: \"level-sparring\"").nth(1).expect("the scene").split("name: \"").next().unwrap();
    let flags = entry.split("flags: [").nth(1).expect("its flags").split(']').next().unwrap();
    let words: Vec<&str> = flags.split(',').map(|w| w.trim().trim_matches('"')).collect();
    let sets = words.windows(2).filter(|w| w[0] == "--set").map(|w| w[1].split_once('=').expect("name=value"));
    sets.map(|(name, value)| (name.to_owned(), value.to_owned())).collect()
}

impl Lab {
    /// The game as it is without the scene's flags, the player on `start` with the sword drawn, the partner standing still.
    fn new(view: ViewChoice) -> Self {
        let level = level();
        let mut app = game_with(&level, records(std::iter::empty()), |app| {
            let (settings, _) = UiRegistry::build(&sf_records::RecordDb::new());
            app.insert_resource(UiSettingsStore(SettingsStore::new(&settings))).insert_resource(UiRegistryRes(settings));
            app.init_resource::<Hits>().add_systems(Update, |mut m: MessageReader<HitLanded>, mut h: ResMut<Hits>| h.0.extend(m.read().map(|h| h.defender)));
            dummy::add(app);
        });
        let (slot, len, from, to) = SLASH;
        let track = SocketTrack::from_fn(len, 60.0, |t| Trs {
            translation: Vec3::new(-1.0 + 2.0 * ((t - from) / (to - from)).clamp(0.0, 1.0), BLADE.0, 0.3),
            rotation: Quat::from_rotation_y(PI),
            ..Trs::IDENTITY
        });
        app.world_mut().resource_mut::<CombatData>().sockets.insert(SlotKey::of(slot), track);
        open(&mut app, &level);
        let start = level.spawn("start").expect("a start").at;
        let body = ActionBody::new(Locomotion::new(WorldPos::from_f64(start.as_dvec3()), PI), feel::mover_params(), WorldPos::ORIGIN);
        let who = ActionCharacter::new(PLAYER_CHARACTER, ActionState::new(RuleKey::of("loco")), CharacterParams::default());
        let input = PlayerInput::new(PlayerId::new(0).unwrap());
        let body = app.world_mut().spawn((PlayerBody, who, body, input, PlayerControls, InputTaken, Transform::IDENTITY)).id();
        let mut camera = PlayerCamera::new(body);
        camera.set_view(view);
        let camera = app.world_mut().spawn((camera, Transform::default())).id();
        let mut lab = Self { app, body, camera };
        lab.set("mw.combat.sparring.enabled", "false");
        lab.ticks(3);
        *lab.app.world_mut().get_mut::<Stance>(lab.body).unwrap() = Stance::Drawn;
        lab.ticks(30);
        lab
    }

    fn set(&mut self, name: &str, value: &str) {
        self.app.world_mut().write_message(SetTunable::new(name, value.to_owned(), SetBy::Console));
        self.ticks(2);
    }

    fn scene(&mut self) {
        for (name, value) in scene_sets() {
            self.set(&name, &value);
        }
    }

    fn ticks(&mut self, n: usize) {
        for _ in 0..n {
            self.app.update();
        }
    }

    fn feet(&self, who: Entity) -> Vec3 {
        WorldPos::ORIGIN.delta_f32(self.app.world().get::<ActionBody>(who).unwrap().loco.position)
    }

    /// The dummy that stands nearest to spawn point `name`.
    fn dummy(&mut self, name: &str) -> Entity {
        let at = level().spawn(name).unwrap_or_else(|| panic!("no {name}")).at;
        let dummies: Vec<Entity> = self.app.world_mut().query_filtered::<Entity, With<TrainingDummy>>().iter(self.app.world()).collect();
        let who = dummies.into_iter().min_by(|a, b| self.feet(*a).distance(at).total_cmp(&self.feet(*b).distance(at))).expect("dummies");
        assert!(self.feet(who).distance(at) < 0.1, "{name} stands where the level puts it: {}", self.feet(who));
        who
    }

    fn look(&mut self, to: Vec3) {
        let to = to.normalize();
        self.app.world_mut().get_mut::<PlayerCamera>(self.camera).unwrap().set_look(Look::new(to.x.atan2(to.z), to.y.asin()));
    }

    /// The stick as the camera hands it on: in the world.
    fn stick(&mut self, to: Vec3) {
        self.app.world_mut().get_mut::<PlayerInput>(self.body).unwrap().sampler.set_stick(to.xz());
    }

    /// On foot to `(x, z)`, looking there; slow for the last metre.
    fn walk(&mut self, (x, z): (f32, f32)) {
        for _ in 0..600 {
            let left = Vec3::new(x, 0.0, z) - self.feet(self.body).with_y(0.0);
            if left.length() < 0.08 {
                break;
            }
            self.look(left);
            self.stick(left.normalize() * if left.length() > 1.0 { 1.0 } else { 0.35 });
            self.ticks(1);
        }
        self.stick(Vec3::ZERO);
        self.ticks(20);
        let left = Vec3::new(x, 0.0, z) - self.feet(self.body).with_y(0.0);
        assert!(left.length() < 0.25, "walked to ({x}, {z}), stands at {}", self.feet(self.body));
    }

    /// Walks `way` and swings once at who stands there, looking at their chest.
    fn walk_and_strike(&mut self, way: &Way) -> Blow {
        self.walk_and_strike_looking(way, None)
    }

    /// [`Self::walk_and_strike`], the look `pitch` degrees up instead of at them.
    fn walk_and_strike_looking(&mut self, way: &Way, pitch: Option<f32>) -> Blow {
        let target = self.dummy(way.to);
        for at in way.by {
            self.walk(*at);
        }
        let (me, them) = (self.feet(self.body), self.feet(target));
        self.look(them - me);
        if let Some(pitch) = pitch {
            self.look((them - me).with_y(0.0).normalize() + Vec3::Y * pitch.to_radians().tan());
        }
        self.ticks(20);
        self.app.world_mut().resource_mut::<Hits>().0.clear();
        let press = |lab: &mut Self, down: bool| {
            let mut input = lab.app.world_mut().get_mut::<PlayerInput>(lab.body).unwrap();
            if down { input.sampler.press(ActionClass::Light) } else { input.sampler.release(ActionClass::Light) }
        };
        press(self, true);
        self.ticks(3);
        press(self, false);
        self.ticks(90);
        let hits = &self.app.world().resource::<Hits>().0;
        assert!(hits.iter().all(|h| *h == target), "nobody else is struck");
        let after = self.feet(self.body);
        assert!((after.y - me.y).abs() < 0.05, "the swing does not carry the player off the edge: {me} to {after}");
        Blow { landed: !hits.is_empty(), above: me.y - them.y, away: (them - me).with_y(0.0).length() }
    }
}

fn both_heights(view: ViewChoice) {
    for lean in [true, false] {
        for (way, above) in [(&HIGH, -HEIGHT), (&LOW, HEIGHT)] {
            let mut lab = Lab::new(view);
            lab.scene();
            lab.set("combat.lean.view_pitch.enabled", "false");
            lab.set("combat.lean.enabled", if lean { "true" } else { "false" });
            let blow = lab.walk_and_strike(way);
            assert!((blow.above - above).abs() < 0.05 && blow.away < 1.1, "{}: {blow:?}", way.to);
            // Upright the blade goes over whoever stands this much lower: what the lean is for.
            let over = BLADE.0 - BLADE.1 + blow.above - lab.app.world().get::<ActionCharacter>(lab.body).unwrap().params.height;
            assert!(above < 0.0 || over > 0.0, "{over}");
            assert_eq!(blow.landed, lean || above < 0.0, "{} lean {lean}: {blow:?}", way.to);
        }
    }
}

#[test]
fn from_the_start_the_higher_and_the_lower_dummy_are_walked_to_and_struck_third_person() {
    both_heights(ViewChoice::ThirdPerson);
}

#[test]
fn from_the_start_the_higher_and_the_lower_dummy_are_walked_to_and_struck_first_person() {
    both_heights(ViewChoice::FirstPerson);
}

/// First person: the blow goes where the look goes, so the low one is struck looking at them and missed looking ahead, the
/// high one looking at them; third person looks where it likes and the blow finds its target. The lean toward a target stands
/// as the scene has it.
#[test]
fn a_blow_goes_up_and_down_with_the_look_in_first_person_only() {
    use ViewChoice::{FirstPerson, ThirdPerson};
    let blow = |view, way: &Way, pitch: Option<f32>| {
        let mut lab = Lab::new(view);
        lab.scene();
        let blow = lab.walk_and_strike_looking(way, pitch);
        println!("{} {pitch:?}: {blow:?}", way.to);
        let command = lab.app.world().get::<ActionCharacter>(lab.body).unwrap().command;
        assert_eq!(command.swing_pitch, (view == FirstPerson).then_some(command.view.pitch));
        blow.landed
    };
    assert_eq!([(&LOW, None), (&LOW, Some(0.0)), (&HIGH, None)].map(|(way, pitch)| blow(FirstPerson, way, pitch)), [true, false, true]);
    assert!(blow(ThirdPerson, &LOW, Some(0.0)));
}

/// The lean is on in the game. Off there, on in the scene: the blow with the look, the wider turn and the early click reach the fight
/// itself; the click without a change of the player's own option.
#[test]
fn the_scene_turns_on_what_the_game_has_off() {
    let mut lab = Lab::new(ViewChoice::ThirdPerson);
    let live = |lab: &Lab| {
        let world = lab.app.world();
        let cone = world.resource::<sf_combat_bevy::LockConfig>().soft.cone.to_degrees().round();
        (world.resource::<CombatData>().lean, cone, world.get::<ActionCharacter>(lab.body).unwrap().params.accept_early_ticks > 0)
    };
    assert!(matches!(live(&lab), (LeanRules { to_target: true, by_view: false, .. }, 30.0, false)));
    lab.scene();
    assert!(matches!(live(&lab), (LeanRules { to_target: true, by_view: true, .. }, 45.0, true)));
    let world = lab.app.world();
    assert_eq!(world.resource::<UiSettingsStore>().0.get_bool(sf_combat_bevy::settings::EARLY_BUFFER_KEY), Some(false));
    let (level, tunables) = (crate::level::kit::find(LEVEL).unwrap().expect("a kit"), world.resource::<Tunables>());
    for (name, _) in scene_sets() {
        assert!(level.rows().any(|r| format!("{r:?}").contains(&name)) && tunables.id(&name).is_some(), "{name} is on the panel");
    }
    lab.set("combat.assist.early_buffer.enabled", "false");
    assert!(!live(&lab).2, "and off again");
}
