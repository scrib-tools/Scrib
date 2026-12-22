//! Objects to use: which of them the player faces, the key, and the prompt. What a use does is the engine's
//! (`sf_interaction_bevy`); which objects there are is the level's `interact` and `records/objects.ron`.

use bevy::prelude::*;
use sf_action::ActionClass;
use sf_action_bevy::{ActionBody, ActionCharacter, ActionSystems};
use sf_controller::ProbeQuery;
use sf_coords::WorldPos;
use sf_ids::PlayerKey;
use sf_interaction_bevy::sf_interaction::data::Vocabulary;
use sf_interaction_bevy::sf_interaction::{Button, GestureInput, UserKey};
use sf_interaction_bevy::{
    ActivateCommand, ActivationSystems, FocusCandidates, InteractInput, InteractionData, InteractionPlugin, InteractionSettings, InteractionSystems,
    InteractionUser, PlayerFocus, rebuild_interaction_data,
};
use sf_level::Level;
use sf_physics::{BodyId, Layer};
use sf_physics_bevy::Physics;
use sf_script_bevy::{PLAYER, ScriptsPlugin};
use sf_ui::{Device, FluentArgs};
use sf_ui_bevy::{GamepadFamily, InputMode, UiKeymap, UiLocalizer};
use sf_world::PlacementId;
use sf_world_bevy::ActiveWorldspace;

use crate::{Content, Feel, controls};

/// The state tag the engine keeps on a light that is on; records test it in `requires`.
const LIT: &str = "lit"; // content: code (the engine's light state)

/// The line that tells the player what the key does now; `None` with nothing to use.
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub struct Prompt(pub Option<String>);

/// A level object that names a kind (`interact`).
pub(crate) struct Usable {
    /// Its place in the level's `objects`.
    pub object: usize,
    pub placement: PlacementId,
    at: Vec3,
    rotation: Quat,
    min: Vec3,
    max: Vec3,
    body: Option<BodyId>,
}

#[derive(Resource)]
pub(crate) struct Usables(pub Vec<Usable>);

impl Usables {
    fn new(level: &Level) -> Self {
        let named = level.objects.iter().enumerate().filter(|(_, o)| o.interact.is_some());
        Self(named.zip(sf_level_bevy::points::points(level)).map(|((i, object), point)| {
            let vertices = object.mesh().positions;
            let corner = |pick: fn(Vec3, Vec3) -> Vec3| vertices.iter().map(|p| Vec3::from(*p)).reduce(pick).unwrap_or_default();
            Usable {
                object: i,
                placement: point.placement,
                at: point.object.translation,
                rotation: point.object.rotation,
                min: corner(Vec3::min),
                max: corner(Vec3::max),
                body: None,
            }
        }).collect())
    }

    pub fn set_body(&mut self, object: usize, body: BodyId) {
        if let Some(u) = self.0.iter_mut().find(|u| u.object == object) {
            u.body = Some(body);
        }
    }
}

pub(crate) fn user(settings: &InteractionSettings) -> InteractionUser {
    InteractionUser { user: UserKey::Player(PlayerKey(1)), actor: PLAYER, priority: settings.0.priority_player, tags: std::iter::empty().collect() }
}

pub(crate) fn add(app: &mut App, content: &Content) {
    app.add_plugins((ScriptsPlugin, InteractionPlugin));
    let mut words = Vocabulary::default();
    words.tags.insert(LIT.to_owned());
    rebuild_interaction_data(app.world_mut(), &content.records, &words);
    for issue in app.world().resource::<InteractionData>().issues() {
        warn!("{issue:?}");
    }
    sf_level_bevy::points::add(app, &content.level);
    app.insert_resource(Usables::new(&content.level))
        .init_resource::<Prompt>()
        .add_systems(FixedUpdate, aim.after(ActionSystems::Move).before(InteractionSystems::Focus))
        .add_systems(FixedUpdate, press.after(InteractionSystems::Focus).before(InteractionSystems::Activate))
        .add_systems(Update, prompt.after(ActivationSystems::Default));
}

/// How well `u` can be used from here, and its nearest point; `None` out of reach or not in front.
fn score(u: &Usable, body: &ActionBody, feel: &Feel) -> Option<(f32, Vec3)> {
    let ground = WorldPos::ORIGIN.delta_f32(body.loco.position);
    let chest = ground + Vec3::Y * (0.5 * feel.height);
    let nearest = u.at + u.rotation * (u.rotation.inverse() * (chest - u.at)).clamp(u.min, u.max);
    let to = nearest - ground.with_y(nearest.y.clamp(ground.y, ground.y + feel.height));
    let gap = (to.length() - feel.radius).max(0.0);
    let facing = sf_controller::forward(body.loco.motion.yaw);
    let angle = to.with_y(0.0).try_normalize().map_or(0.0, |d| facing.angle_between(d));
    (gap <= feel.use_reach && angle <= feel.use_angle.to_radians()).then(|| (angle.cos() / (1.0 + gap), nearest))
}

/// What each player faces within reach, and their key: the engine's focus picks among them.
#[allow(clippy::too_many_arguments)] // system parameters
fn aim(
    feel: Res<Feel>,
    settings: Res<InteractionSettings>,
    usables: Res<Usables>,
    active: Res<ActiveWorldspace>,
    physics: Res<Physics>,
    players: Query<(&ActionCharacter, &ActionBody, &InteractionUser)>,
    mut candidates: MessageWriter<FocusCandidates>,
    mut keys: MessageWriter<InteractInput>,
) {
    let world = active.0.as_ref().and_then(|ws| physics.world(ws));
    for (character, body, user) in &players {
        let chest = body.loco.position.offset(Vec3::Y * (0.5 * feel.height));
        // Nothing solid but the object itself stands between.
        let seen = |u: &Usable, point: Vec3| {
            let to = point - WorldPos::ORIGIN.delta_f32(chest);
            let Some(dir) = to.try_normalize() else { return true };
            let hit = world.and_then(|w| w.probe(Layer::STATIC).cast(&ProbeQuery::ray(chest, dir, to.length())));
            hit.is_none_or(|(body, _)| Some(body) == u.body)
        };
        let command = &character.command;
        let key = Button {
            down: command.held(ActionClass::Interact),
            pressed: command.buttons.pressed.contains(ActionClass::Interact),
            released: command.released(ActionClass::Interact),
        };
        let faced = usables.0.iter().filter_map(|u| score(u, body, &feel).filter(|(_, at)| seen(u, *at)).map(|(s, _)| (u.placement, s)));
        candidates.write(FocusCandidates {
            player: user.user,
            candidates: faced.collect(),
            held: key.down,
            priority: settings.0.priority_player,
            tags: user.tags.clone(),
        });
        let input = GestureInput { use_btn: key, ..GestureInput::default() };
        keys.write(InteractInput { player: user.user, input, class_verb: None, class_second: None });
    }
}

fn press(focus: Res<PlayerFocus>, users: Query<&InteractionUser>, mut out: MessageWriter<ActivateCommand>) {
    out.write_batch(users.iter().filter_map(|u| focus.get(u.user)?.gesture_command(u.user, u.actor)));
}

fn prompt(
    focus: Res<PlayerFocus>,
    users: Query<&InteractionUser>,
    data: Res<InteractionData>,
    keymap: Res<UiKeymap>,
    strings: Res<UiLocalizer>,
    (mode, family): (Option<Res<InputMode>>, Option<Res<GamepadFamily>>),
    mut shown: ResMut<Prompt>,
) {
    let line = users.iter().find_map(|u| {
        let state = focus.get(u.user)?;
        let verb = state.verbs().get(state.slots().primary?)?.verb;
        let words = data.vocabulary();
        let key = format!("verb-{}", words.verb_name(verb)?);
        let verb = strings.0.text(&key).or_else(|| words.label(verb).map(str::to_owned))?;
        let device = mode.as_ref().map_or(Device::default(), |m| m.0);
        let glyph = keymap.0.glyph(&controls::use_action(), device, family.as_ref().map(|f| f.0).unwrap_or_default())?;
        let mut args = FluentArgs::new();
        args.set("key", glyph.label);
        args.set("verb", verb);
        Some(strings.0.format("use-prompt", Some(&args)).into_owned())
    });
    shown.set_if_neq(Prompt(line));
}
