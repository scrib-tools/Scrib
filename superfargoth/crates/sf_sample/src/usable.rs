//! Objects to use: which of them the player faces, the keys, and the prompt for the HUD. What a use does is the engine's
//! (`sf_interaction_bevy`); which objects there are is the level's `interact` and `records/objects.ron`.

use bevy::app::RunFixedMainLoop;
use bevy::prelude::*;
use bevy_enhanced_input::prelude::ContextActivity;
use sf_action::ActionClass;
use sf_action_bevy::{ActionBody, ActionCharacter, ActionSystems, PlayerControls};
use sf_controller::ProbeQuery;
use sf_coords::WorldPos;
use sf_ids::PlayerKey;
use sf_interaction_bevy::aim::{Facing, by_facing};
use sf_interaction_bevy::sf_interaction::data::Vocabulary;
use sf_interaction_bevy::sf_interaction::{Button, Frame, GestureInput, LightState, TagId, UserKey};
use sf_interaction_bevy::{
    ActivateCommand, ActivationSystems, Door, DoorRest, Doors, FocusCandidates, FocusState, InteractInput, InteractionData, InteractionPlugin, InteractionSettings, InteractionSystems,
    InteractionUser, LightRest, Lights, ObjectStatesRest, PlayerFocus, rebuild_interaction_data,
};
use sf_death_bevy::Dead;
use sf_level::{Level, Shape};
use sf_physics::{BodyId, Layer, PhysicsWorld};
use sf_physics_bevy::Physics;
use sf_player_bevy::{InteractButtons, InteractLatch, InteractListOpen};
use sf_records::RecordId;
use sf_script_bevy::{PLAYER, ScriptsPlugin};
use sf_ui_bevy::UiLocalizer;
use sf_ui_screens::{HudView, ScreenSystems, SecondaryPrompt, UsePrompt};
use sf_world::PlacementId;
use sf_world_bevy::ActiveWorldspace;

use crate::items::{Belongings, Items, puts_down};
use crate::{Content, Feel, Player, controls};

/// The state tag the engine keeps on a light that is on; records test it in `requires`.
const LIT: &str = "lit"; // content: code (the engine's light state)
/// The same for a door that is open or opening.
const DOOR_OPEN: &str = "door.open"; // content: code (the engine's door state)

/// Whoever carries an item has this state with the item's id behind it, so a record can ask for a key: `has.<item>`.
const HAS: &str = "has."; // content: code (a state kept here)

/// A level object that names a kind (`interact`), or an item that lies in the world.
pub(crate) struct Usable {
    /// Its place in the level's `objects`; an item has none.
    pub object: Option<usize>,
    pub placement: PlacementId,
    frame: Frame,
    min: Vec3,
    max: Vec3,
    pub body: Option<BodyId>,
    /// What a body carries about: its foot, as that body sees it.
    foot: Option<Vec3>,
    /// The item it is, if it is one.
    pub item: Option<RecordId>,
    /// What the prompt calls it: a key of `l10n/`, or the words themselves.
    pub name: Option<String>,
}

impl Usable {
    pub fn new(object: Option<usize>, placement: PlacementId, frame: Frame, shape: &Shape) -> Self {
        let vertices = shape.mesh().positions;
        let corner = |pick: fn(Vec3, Vec3) -> Vec3| vertices.iter().map(|p| Vec3::from(*p)).reduce(pick).unwrap_or_default();
        Self { object, placement, frame, min: corner(Vec3::min), max: corner(Vec3::max), body: None, foot: None, item: None, name: None }
    }

    /// A part of `body`, `foot` in that body's frame.
    pub fn carried(self, body: BodyId, foot: Vec3) -> Self {
        Self { body: Some(body), foot: Some(foot), ..self }
    }

    /// Where it is now.
    fn place(&self, world: Option<&PhysicsWorld>) -> Frame {
        let body = || Some((world?.pose(self.body?)?, self.foot?));
        body().map_or(self.frame, |(pose, foot)| Frame { translation: WorldPos::ORIGIN.delta_f32(pose.pos) + pose.rotation * foot, rotation: pose.rotation })
    }
}

#[derive(Resource)]
pub(crate) struct Usables(pub Vec<Usable>);

impl Usables {
    fn new(level: &Level) -> Self {
        let named = level.objects.iter().enumerate().filter(|(_, o)| o.interact.is_some());
        Self(named.zip(sf_level_bevy::points::points(level)).map(|((i, object), p)| Usable::new(Some(i), p.placement, p.object, &object.shape)).collect())
    }

    /// `lift`: a prop's, how far the body's middle is above its foot.
    pub fn set_body(&mut self, object: usize, body: BodyId, lift: Option<f32>) {
        if let Some(u) = self.0.iter_mut().find(|u| u.object == Some(object)) {
            (u.body, u.foot) = (Some(body), lift.map(|l| Vec3::NEG_Y * l));
        }
    }
}

pub(crate) fn user(settings: &InteractionSettings) -> InteractionUser {
    InteractionUser { user: UserKey::Player(PlayerKey(1)), actor: PLAYER, priority: settings.0.priority_player, tags: std::iter::empty().collect() }
}

pub(crate) fn add(app: &mut App, content: &Content) {
    app.add_plugins((ScriptsPlugin, InteractionPlugin));
    let mut words = Vocabulary::default();
    words.tags.extend([LIT, DOOR_OPEN, crate::pot::TAKES, crate::pot::NEAR, crate::pot::FILLED].map(str::to_owned));
    words.tags.extend(content.items.0.keys().map(|item| format!("{HAS}{item}")));
    rebuild_interaction_data(app.world_mut(), &content.records, &words);
    for issue in app.world().resource::<InteractionData>().issues() {
        warn!("{issue:?}");
    }
    sf_level_bevy::points::add(app, &content.level);
    sf_level_bevy::view::add(app, &content.level);
    app.insert_resource(Usables::new(&content.level))
        .init_resource::<HudView>()
        .init_resource::<InteractLatch>()
        .add_systems(RunFixedMainLoop, latch.in_set(RunFixedMainLoopSystems::BeforeFixedMainLoop))
        .add_systems(FixedUpdate, carry.run_if(resource_changed::<Belongings>.or_else(any_match_filter::<Added<InteractionUser>>)).before(aim))
        .add_systems(FixedUpdate, aim.after(ActionSystems::Move).before(InteractionSystems::Focus))
        .add_systems(FixedUpdate, (list_open, press).after(InteractionSystems::Focus).before(InteractionSystems::Activate))
        .add_systems(Update, prompt.after(ActivationSystems::Default).after(crate::items::lay).before(ScreenSystems::Sync));
}

/// Lights and doors as their records have them at the start, and no object in a state its uses gave it.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn rest(usables: Res<Usables>, mut states: MessageWriter<ObjectStatesRest>, lights: Res<Lights>, doors: Res<Doors>, mut lit: MessageWriter<LightRest>, mut shut: MessageWriter<DoorRest>) {
    states.write_batch(usables.0.iter().map(|u| ObjectStatesRest { placement: u.placement, bytes: Vec::new() }));
    lit.write_batch(lights.iter().map(|(placement, l)| LightRest { placement, lit: LightState::initial(&l.light).lit }));
    shut.write_batch(doors.iter().map(|(placement, _)| DoorRest { placement, open: false, sign: 1 }));
}

/// The keys of this frame, for its fixed ticks; none while the player's body hears none.
fn latch(
    buttons: Res<InteractButtons>,
    settings: Res<InteractionSettings>,
    time: Res<Time>,
    players: Query<&ContextActivity<PlayerControls>, (With<Player>, Without<Dead>)>,
    mut latch: ResMut<InteractLatch>,
) {
    latch.gather(&buttons, players.iter().any(|a| **a), &settings.0, time.delta_secs());
}

/// What the player has, as states a verb can ask for.
fn carry(has: Res<Belongings>, mut users: Query<&mut InteractionUser, With<Player>>) {
    for mut user in &mut users {
        user.tags = has.0.loadout.inventory().stacks().iter().map(|s| TagId::of(&format!("{HAS}{}", s.item))).collect();
    }
}

/// The list's keys are live while it is open.
fn list_open(focus: Res<PlayerFocus>, users: Query<&InteractionUser, With<Player>>, mut open: ResMut<InteractListOpen>) {
    open.set_if_neq(InteractListOpen(users.iter().any(|u| focus.get(u.user).is_some_and(FocusState::list_open))));
}

/// What the player faces within reach, and the keys: the engine's focus picks among them.
#[allow(clippy::too_many_arguments)] // system parameters
fn aim(
    feel: Res<Feel>,
    settings: Res<InteractionSettings>,
    usables: Res<Usables>,
    doors: Res<Doors>,
    active: Res<ActiveWorldspace>,
    physics: Res<Physics>,
    players: Query<(&ActionCharacter, &ActionBody, &InteractionUser), With<Player>>,
    mut latch: ResMut<InteractLatch>,
    mut candidates: MessageWriter<FocusCandidates>,
    mut keys: MessageWriter<InteractInput>,
) {
    let world = active.0.as_ref().and_then(|ws| physics.world(ws));
    let keys_now = latch.take();
    for (character, body, user) in &players {
        let chest = body.loco.position.offset(Vec3::Y * (0.5 * feel.height));
        // Nothing solid but the object itself stands between.
        let seen = |u: &Usable, point: Vec3| {
            let to = point - WorldPos::ORIGIN.delta_f32(chest);
            let Some(dir) = to.try_normalize() else { return true };
            let hit = world.and_then(|w| w.probe(Layer::STATIC).cast(&ProbeQuery::ray(chest, dir, to.length())));
            hit.is_none_or(|(body, _)| Some(body) == u.body)
        };
        let who = Facing {
            feet: body.loco.position,
            height: feel.height,
            radius: feel.radius,
            forward: sf_controller::forward(body.loco.motion.yaw),
            reach: feel.use_reach,
            angle: feel.use_angle.to_radians(),
        };
        // The use key is one of the character's own actions, so whoever writes its commands (a playtest) uses things too.
        let command = &character.command;
        let use_btn = Button {
            down: command.held(ActionClass::Interact),
            pressed: command.buttons.pressed.contains(ActionClass::Interact),
            released: command.released(ActionClass::Interact),
        };
        let input = GestureInput { use_btn, ..keys_now };
        let faced = usables.0.iter().filter_map(|u| {
            // A door is where its leaf is, a prop where it was pushed.
            let place = doors.get(u.placement).map_or_else(|| u.place(world), Door::leaf);
            by_facing(&who, &place, u.min, u.max).filter(|(_, at)| seen(u, *at)).map(|(s, _)| (u.placement, s))
        });
        candidates.write(FocusCandidates {
            player: user.user,
            candidates: faced.collect(),
            held: input.use_btn.down,
            priority: settings.0.priority_player,
            tags: user.tags.clone(),
        });
        keys.write(InteractInput { player: user.user, input, class_verb: None, class_second: None });
    }
}

fn press(focus: Res<PlayerFocus>, users: Query<&InteractionUser>, mut out: MessageWriter<ActivateCommand>) {
    out.write_batch(users.iter().filter_map(|u| focus.get(u.user)?.gesture_command(u.user, u.actor)));
}

#[allow(clippy::too_many_arguments)] // system parameters
fn prompt(
    focus: Res<PlayerFocus>,
    users: Query<&InteractionUser>,
    data: Res<InteractionData>,
    usables: Res<Usables>,
    items: Res<Items>,
    has: Res<Belongings>,
    strings: Res<UiLocalizer>,
    mut hud: ResMut<HudView>,
) {
    let called = |name: &String| strings.0.text(name).unwrap_or_else(|| name.clone());
    let prompt = users.iter().find_map(|u| {
        let mut more = UsePrompt::default();
        let (verb, target) = if puts_down(&focus, u, &has) {
            (strings.0.text("put-down")?, has.held().and_then(|s| items.0.get(&s.item)).map(|i| called(&i.name)))
        } else {
            let state = focus.get(u.user)?;
            let words = data.vocabulary();
            let word = |i: usize| {
                let verb = state.verbs().get(i)?.verb;
                strings.0.text(&format!("verb-{}", words.verb_name(verb)?)).or_else(|| words.label(verb).map(str::to_owned))
            };
            let slots = state.slots();
            let verb = word(slots.primary?)?;
            more.secondary = slots.secondary.and_then(word).map(|verb| SecondaryPrompt { verb, action: controls::second_action(), commit: slots.secondary_commit });
            more.commit_progress = state.commit_progress();
            if state.list_open() {
                more.rows = (0..state.verbs().len()).map(|i| word(i).unwrap_or_else(|| "?".into())).collect();
                more.highlight = state.highlight();
            }
            // Just taken away: the focus hears of it with the next tick.
            let target = usables.0.iter().find(|u| Some(u.placement) == state.target())?;
            (verb, target.name.as_ref().map(called))
        };
        // The action layer has no say here: a press always reaches `press`.
        Some(UsePrompt { verb, target, ready: true, action: Some(controls::use_action()), ..more })
    });
    if hud.prompt != prompt {
        hud.prompt = prompt;
    }
}
