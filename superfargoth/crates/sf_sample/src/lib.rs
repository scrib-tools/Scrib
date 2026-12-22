//! The engine's plain starter sample (spec: `superfargoth/docs/specs/sample.md`).
//!
//! [`SamplePlugin`] is the whole game without a window: the level's colliders, one character on the engine's
//! chooser and mover, and the engine's third-person camera. [`ViewPlugin`] draws it, with the engine's HUD ([`HudPlugin`]). The level, the speeds and
//! the keys are text files under `base/` ([`Content`]).

mod content;
mod controls;
mod doors;
mod fight;
mod foes;
mod hud;
mod items;
mod list;
mod people;
mod talk;
mod tunables;
mod usable;
mod view;

use std::sync::Mutex;

use bevy::prelude::*;
use bevy_enhanced_input::prelude::EnhancedInputPlugin;
use sf_action::{ActionState, CharacterId, PlayerId, RuleKey};
use sf_action_bevy::{ActionBody, ActionCharacter, ActionInputPlugin, ActionSystems, PlayerControls, PlayerInput, SfActionPlugin};
use sf_camera_bevy::{PlayerCamera, SfCameraPlugin};
use sf_combat::HurtShape;
use sf_combat_bevy::{CombatData, Combatant};
use sf_controller::{CollisionMesh, Locomotion, SurfaceId};
use sf_coords::{WorldPos, WorldTransform};
use sf_interaction_bevy::InteractionSettings;
use sf_level::{Level, Spawn};
use sf_physics::{BodyDesc, Layer, MeshShape, ShapeRef};
use sf_physics_bevy::{Physics, PhysicsFocus, PhysicsPlugin, PhysicsSystems};
use sf_tunables_bevy::{Tunables, TunablesPlugin};
use sf_ui_bevy::{UiKeymap, UiLocalizer, UiRegistryRes};
use sf_world::WorldspaceId;
use sf_world_bevy::ActiveWorldspace;

use fight::Fights;

pub use content::{BASE, Content, items};
pub use fight::{Blade, CREATURE_KIND, Creature, Fight, Figure, MoveFiles, PLAYER_KIND, PlayerFight, SlotTime};
pub use hud::HudPlugin;
pub use items::{Belongings, Held, Item, Items, Look, Lying};
pub use people::{People, Person, Standing};
pub use talk::{Lines, Story, StorySave};
pub use tunables::{Feel, TUNABLES};
pub use view::ViewPlugin;

/// The spawn the character starts at.
const START: &str = "start"; // content: code (the level format's word for the player's spawn)

/// The level being played.
#[derive(Resource)]
pub struct ActiveLevel(pub Level);

/// The player's character.
#[derive(Component)]
pub struct Player;

/// The sample's simulation and camera (module docs). Needs Bevy's time and input plugins.
pub struct SamplePlugin(Mutex<Option<Parts>>);

/// The files, and what was read and checked from them.
type Parts = (Content, UiKeymap, People, Lines, Fights);

impl SamplePlugin {
    /// # Errors
    /// The controls, the level, what people say or how one fights names something that isn't there; the message names it.
    pub fn new(mut content: Content) -> Result<Self, String> {
        let keymap = controls::keymap(&std::mem::take(&mut content.controls))?;
        if content.level.spawn(START).is_none() {
            return Err(format!("level {}: no spawn named `{START}`", content.level.name));
        }
        let people = people::people(&content.records);
        let fights = Fights::read(&content.moves, &content.records)?;
        items::check(&content.level, &content.items, &people, fights.creatures())?;
        let lines = Lines::read(&content.records, &content.items, &content.strings)?;
        Ok(Self(Mutex::new(Some((content, keymap, people, lines, fights)))))
    }
}

impl Plugin for SamplePlugin {
    fn build(&self, app: &mut App) {
        let taken = self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take();
        let (content, keymap, people, lines, fights) = taken.expect("a plugin builds once");
        app.add_plugins((
            TunablesPlugin,
            EnhancedInputPlugin,
            PhysicsPlugin::default(),
            SfActionPlugin::<Physics>::default(),
            ActionInputPlugin,
            SfCameraPlugin::<Physics>::default(),
        ));
        tunables::add(app);
        usable::add(app, &content);
        items::add(app, &content.level, content.items);
        app.insert_resource(people).insert_resource(lines).init_resource::<Story>();
        doors::add(app);
        fights.add(app);
        // After every plugin that declares a tunable: a value for one not declared yet is refused.
        let mut registry = app.world_mut().resource_mut::<Tunables>();
        let records = content.tunables.iter().map(|(name, record, owner)| (name.as_str(), record, owner.as_str()));
        for refused in sf_tunables::presets::apply_mod_values(&mut registry, records) {
            warn!("{refused}");
        }
        app.insert_resource(UiLocalizer(content.strings)).insert_resource(UiRegistryRes(content.screens));
        app.insert_resource(ActiveWorldspace(Some(WorldspaceId::new(&content.level.name))))
            .insert_resource(ActiveLevel(content.level))
            .insert_resource(keymap)
            // The body rides what the physics step has just moved (`sf_action_bevy`, crate docs).
            .configure_sets(FixedUpdate, PhysicsSystems::Step.before(ActionSystems::Sample))
            .add_systems(Startup, (collide, spawn_player, people::stand, fight::place).chain())
            .add_systems(PreUpdate, (tune, controls::look_speed).run_if(resource_changed::<Feel>).after(sf_tunables_bevy::TunableSystems::Bind));
    }
}

/// The level's fixed colliders: the same triangles the view draws.
fn collide(level: Res<ActiveLevel>, active: Res<ActiveWorldspace>, mut physics: ResMut<Physics>, mut usables: ResMut<usable::Usables>) {
    let Some(ws) = &active.0 else { return };
    for (i, object) in level.0.objects.iter().enumerate().filter(|(_, o)| o.collide) {
        if object.dynamic.is_some() {
            warn!("level {}: `dynamic` objects stand still in the sample for now ({:?})", level.0.name, object.name);
        }
        let mesh = object.mesh();
        let (triangles, surfaces) = (mesh.triangles(), vec![SurfaceId::DEFAULT; mesh.indices.len() / 3]);
        let Some(shape) = MeshShape::new(&CollisionMesh { positions: mesh.positions, triangles, surfaces }) else { continue };
        let pose = WorldTransform { pos: WorldPos::from_f64(object.at.as_dvec3()), rotation: object.rotation(), scale: Vec3::ONE };
        let body = physics.insert(ws, &BodyDesc::fixed(pose, ShapeRef::Mesh(shape), Layer::STATIC));
        usables.set_body(i, body);
    }
}

#[allow(clippy::too_many_arguments)] // system parameters
fn spawn_player(
    mut commands: Commands,
    level: Res<ActiveLevel>,
    feel: Res<Feel>,
    controls: Res<UiKeymap>,
    settings: Res<InteractionSettings>,
    cast: Res<fight::Cast>,
    combat: Res<CombatData>,
    mut focus: ResMut<PhysicsFocus>,
) {
    let Some(&Spawn { at, yaw, .. }) = level.0.spawn(START) else { return };
    let start = WorldPos::from_f64(at.as_dvec3());
    focus.0 = Some(start);
    // Level yaw: degrees, 0 faces -z; the mover's 0 faces +z.
    let yaw = yaw.to_radians() + std::f32::consts::PI;
    let (params, mover) = feel.params();
    let mut state = ActionState::new(RuleKey::of("loco")); // content: code (the framework's base move)
    let armed = fight::arm(&cast, &combat, CharacterId(1), &mut state, (feel.radius, feel.height));
    let body = commands
        .spawn((
            Player,
            Name::new("player"),
            ActionCharacter::new(CharacterId(1), state, params),
            ActionBody::new(Locomotion::new(start, yaw), mover, WorldPos::ORIGIN),
            PlayerInput::new(PlayerId::new(1).expect("one is a player")),
            PlayerControls,
            usable::user(&settings),
            Transform::from_translation(at).with_rotation(Quat::from_rotation_y(yaw)),
            Visibility::default(),
        ))
        .with_child((Figure, Transform::default(), Visibility::default()))
        .id();
    if let Some((combatant, blade)) = armed {
        commands.entity(body).insert((combatant, foes::seen(feel.height)));
        fight::blade(&mut commands, body, blade);
    }
    controls::bind(&mut commands, &controls, &feel, body);
    let mut camera = PlayerCamera::new(body);
    camera.params.orbit.distance.normal = feel.distance;
    camera.set_look(sf_camera::Look::new(yaw, 0.0));
    commands.spawn((camera, Transform::from_translation(at)));
}

/// A changed tunable reaches the characters and the camera at once.
fn tune(feel: Res<Feel>, mut bodies: Query<(&mut ActionCharacter, &mut ActionBody, &mut Combatant, Option<&Creature>)>, mut cameras: Query<&mut PlayerCamera>) {
    for (mut character, mut body, mut combatant, creature) in &mut bodies {
        (character.params, body.params) = creature.map_or_else(|| feel.params(), |c| c.params(&feel));
        combatant.fighter.hurt = HurtShape::from_capsule(body.params.radius, body.params.height);
    }
    for mut camera in &mut cameras {
        camera.params.orbit.distance.normal = feel.distance;
    }
}
