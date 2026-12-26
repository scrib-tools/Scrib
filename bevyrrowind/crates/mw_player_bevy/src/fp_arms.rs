//! The player's first-person arms (superfargoth `docs/specs/first-person-eye.md` FR2): a
//! [`ViewArms`] beside the avatar of the body the camera follows, while `camera.fp.arms` is on.
//! They are shown in first person to that camera alone, and the avatar's own head, arms and held
//! items to every other camera ([`camera_layers`], `RoleLayers::first_person_arms`). Until they
//! are dressed, and with the switch off, first person shows the body's own arms.
//!
//! What they play ([`drive`]): their own clips from the eye in the moves `first-person.ron` names,
//! the body's pose in every other ([`ArmsClips`]). While the body plays a clip in a slot (a draw, an attack, a block) they play
//! the one the file pairs with it and the weapon held ([`move_clip`]), at the same moment of the move: its clock stays the
//! simulation's.

use bevy_app::prelude::*;
use bevy_camera::Camera;
use bevy_camera::visibility::{RenderLayers, Visibility};
use bevy_ecs::prelude::*;
use bevy_math::Vec3;
use bevy_transform::prelude::Transform;
use mw_combat::sf_tunables::Def;
use mw_game_core::player::{PlayerAvatar, PlayerBody};
use mw_graphs::first_person::{ArmsMotion, ArmsMoves, BodyWhile, StrideGait, stance_value};
use mw_graphs::names::{params as gp, slots};
use sf_people_bevy::held_host::HeldHost;
use sf_action_bevy::{ActionBody, ActionCharacter, ActionRules};
use sf_anim_bevy::{AnimAsset, Animator};
use sf_anim_graph::{MontageClip, MontageStatus, SlotId};
use sf_camera::ViewChoice;
use sf_camera::eye::{ARMS, ARMS_AHEAD_M, ARMS_BLEND_S, ARMS_CATCH_UP, ARMS_CLOSE_FROM_DEG, ARMS_CLOSE_FULL_DEG, ARMS_RUN_SWING, ARMS_SPRINT_RAISE, ARMS_SPRINT_SWING, ARMS_UP_M, OWN_EYE};
use sf_camera_bevy::{CameraSystems, PlayerCamera};
use sf_character::Hand;
use sf_character_bevy::{ArmChain, ArmsBody, ArmsClips, ArmsPlay, ArmsReady, CharacterLayerSystems, CharacterSystems, HeldProps, OnStage, StridePose, ViewArms, ViewReach, ViewArmsSystems, camera_layers};
use sf_console_bevy::sf_tunables_bevy::Tunables;
use sf_controller::Gait;
use sf_interaction_bevy::ActiveUse;
use sf_records::RecordDb;
use sf_view_bevy::{OTHER_VIEWS_LAYER, OWN_VIEW_LAYER};

use crate::Activation;
use crate::avatar::PlayerFeed;
use crate::fp_eye::BodyJoints;

pub(crate) fn add(app: &mut App) {
    app.add_systems(Update, keep.before(CharacterSystems));
    app.add_systems(PostUpdate, show.after(CameraSystems::Rig).before(CharacterLayerSystems));
    app.configure_sets(PostUpdate, ViewArmsSystems.after(CameraSystems::Rig));
    app.add_systems(PostUpdate, drive.after(CameraSystems::Rig).before(ViewArmsSystems));
}

/// What every camera but the eyes' own draws.
pub(crate) fn others() -> RenderLayers {
    RenderLayers::layer(OTHER_VIEWS_LAYER)
}

/// How far the arms are drawn as the world is, 0 to 1, at a look `pitch` (radians, down is
/// negative): their own projection would open the shoulder in view. An eye of its own draws no body for them to meet.
pub(crate) fn closed(tunables: Option<&Tunables>, pitch: f32) -> f32 {
    if tunables.and_then(|t| t.id_of(&OWN_EYE).ok().map(|id| t.read(id))).unwrap_or(OWN_EYE.default_value()) {
        return 0.0;
    }
    let read = |d: &Def<f32>| tunables.and_then(|t| t.id_of(d).ok().map(|id| t.read(id))).unwrap_or(d.default_value());
    let (from, full) = (read(&ARMS_CLOSE_FROM_DEG), read(&ARMS_CLOSE_FULL_DEG));
    let t = ((-pitch.to_degrees() - from) / (full - from).max(1e-3)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// One pair of arms for the avatar the camera follows, none with the switch off. They stay
/// dressed in third person, so a view switch shows them at once.
fn keep(
    mut commands: Commands,
    tunables: Option<Res<Tunables>>,
    cameras: Query<&PlayerCamera>,
    avatars: Query<(Entity, &ChildOf), With<PlayerAvatar>>,
    arms: Query<(Entity, &ViewArms)>,
) {
    let on = tunables.as_ref().and_then(|t| t.id_of(&ARMS).ok().map(|id| t.read(id))).unwrap_or(ARMS.default_value());
    let wanted = avatars.iter().find(|(_, on_body)| on && cameras.iter().any(|c| c.follow == on_body.parent()));
    for (entity, _) in arms.iter().filter(|(_, a)| wanted.is_none_or(|(w, _)| a.of != w)) {
        commands.entity(entity).try_despawn();
    }
    if let Some((of, body)) = wanted.filter(|(w, _)| !arms.iter().any(|(_, a)| a.of == *w)) {
        let arms = ViewArms { of, layers: RenderLayers::layer(OWN_VIEW_LAYER) };
        commands.spawn((Name::new("first-person arms"), arms, Visibility::Hidden, ChildOf(body.parent())));
    }
}

/// The followed body, as far as it decides what the arms play.
type Deciding<'a> = (&'a Transform, &'a PlayerFeed, &'a ActionBody, &'a ActionCharacter, Option<&'a HeldHost>, Has<ActiveUse>);

/// What the arms play this frame, from the file, the body's move and the camera's final eye.
#[allow(clippy::too_many_arguments, clippy::type_complexity)] // a system's parameters
fn drive(
    file: Option<Res<BodyJoints>>,
    rules: Option<Res<ActionRules>>,
    tunables: Option<Res<Tunables>>,
    cameras: Query<&PlayerCamera>,
    bodies: Query<Deciding<'_>, With<PlayerBody>>,
    staged: Query<(), With<OnStage>>,
    animators: Query<&Animator>,
    (held, records, mut began_with): (Query<&HeldProps>, Option<Res<Activation>>, Local<HeldAtStart>),
    mut arms: Query<(&ViewArms, &ChildOf, Option<&ArmsBody>, &mut ArmsClips)>,
) {
    let Some(file) = file else { return };
    let motion = &file.0.motion;
    let read = reader(tunables.as_deref());
    for (view, on_body, dressed, mut clips) in &mut arms {
        let camera = cameras.iter().find(|c| c.follow == on_body.parent());
        let pose = camera.and_then(PlayerCamera::pose).filter(|p| p.view == ViewChoice::FirstPerson && !staged.contains(view.of));
        let Ok((root, feed, body, character, host, using)) = bodies.get(on_body.parent()) else { continue };
        let carrying = host.is_some_and(HeldHost::busy);
        let animator = feed.animator.and_then(|e| animators.get(e).ok());
        let mut next = clips.clone();
        next.eye = pose.map(|p| {
            let turn = root.rotation.inverse();
            (turn * (body.frame_origin.delta_f32(p.eye) - root.translation), turn * p.rotation)
        });
        next.close = pose.map_or(0.0, |p| closed(tunables.as_deref(), p.look.pitch));
        let rule = rules.as_ref().and_then(|r| r.rules.get(character.state.mov)).map(sf_action::CompiledRule::id);
        next.play = animator.zip(dressed).and_then(|(a, d)| {
            let hands = InHands::of(held.get(view.of).ok(), records.as_ref().and_then(|r| r.db.as_deref()));
            move_clip(&motion.moves, a, &d.animation, began_with.of(a, hands))
        });
        next.own_params.clone_from(&motion.moves.own_params);
        next.reach = reach(motion);
        next.on = animator.is_some_and(|a| plays_clips(motion, rule, next.play.is_some(), a, carrying, using));
        next.blend_s = read(&ARMS_BLEND_S);
        next.catch_up = read(&ARMS_CATCH_UP);
        next.place = Vec3::new(0.0, read(&ARMS_UP_M), read(&ARMS_AHEAD_M));
        next.camera = eye_joints(motion);
        next.step.clone_from(&motion.step);
        next.chains = motion.arms.iter().map(|(root, foot)| ArmChain { root: root.clone(), ahead_on: foot.clone() }).collect();
        (next.params, next.stride) = animator.filter(|_| next.play.is_none()).map_or_else(Default::default, |a| strides(motion, a, gait(character), &read));
        clips.set_if_neq(next);
    }
}

/// Whether the arms play their own clips in the move `rule`: one for the body's one-off clip (`over`) or the gait's, unless
/// the file has a reason for the body's pose.
fn plays_clips(motion: &ArmsMotion, rule: Option<&str>, over: bool, body: &Animator, carrying: bool, using: bool) -> bool {
    let reason = |w: &BodyWhile| !(over && matches!(w, BodyWhile::Slot(_))) && holds(w, body, carrying, using);
    (over || rule.is_some_and(|rule| motion.has_clips(rule))) && !motion.body_while.iter().any(reason)
}

/// What the hands hold, as the arms' clips ask for it.
#[derive(Clone, Debug, Default, PartialEq)]
struct InHands {
    /// The type of the main hand's weapon, by its name in the records.
    weapon: Option<String>,
    /// Something but a light in the other hand.
    off_hand: bool,
}

impl InHands {
    fn of(held: Option<&HeldProps>, db: Option<&RecordDb>) -> Self {
        let items = || held.into_iter().flat_map(|h| h.props.iter().map(|p| &p.item)).filter(|i| i.drawn.is_some());
        let weapon = items().filter(|i| i.hand == Hand::Main).find_map(|i| db?.get::<tes3::esp::Weapon>(&i.item)).map(|w| format!("{:?}", w.data.weapon_type));
        Self { weapon, off_hand: items().any(|i| i.hand == Hand::Off && i.light.is_none()) }
    }
}

/// What the hands held when the body's slots were last free: a weapon changed during a move changes the arms' clips once the
/// slots are free again, so a swing ends as it began.
#[derive(Debug, Default)]
struct HeldAtStart(Option<InHands>);

impl HeldAtStart {
    fn of(&mut self, body: &Animator, now: InHands) -> &InHands {
        let kept = self.0.take().filter(|_| in_slot(body).is_some());
        self.0.insert(kept.unwrap_or(now))
    }
}

/// What plays in the body's slots, the outermost.
fn in_slot(body: &Animator) -> Option<(SlotId, MontageStatus)> {
    [slots::FULL, slots::UPPER].into_iter().find_map(|name| body.asset.graph.slot(name).and_then(|s| Some((s, body.instance.montage(s)?))))
}

/// The arms' clip for the one the body plays in a slot, where the file pairs one that the arms have: at the
/// moment of it that goes with the body's.
fn move_clip(moves: &ArmsMoves, body: &Animator, arms: &AnimAsset, hands: &InHands) -> Option<ArmsPlay> {
    let graph = &body.asset.graph;
    let (slot, now) = in_slot(body)?;
    let Some(MontageClip::Bound(playing)) = body.instance.montage_clip(slot) else { return None };
    let clip = body.asset.clips.get(usize::from(*playing))?;
    let names = graph.slot_clips.iter().filter(|(_, c)| c == playing).map(|(name, _)| name.as_str());
    let pairs = names.flat_map(|name| moves.clips_for(name, hands.weapon.as_deref(), hands.off_hand));
    pairs.into_iter().find_map(|(entry, name)| {
        let own = arms.clips.get(usize::from(arms.graph.slot_clip(&name)?))?;
        let at = moves.stretch(entry, clip, own)?.at(now.time);
        // Over the gait and under a torch's arm.
        Some(ArmsPlay { slot: slots::UPPER.to_owned(), clip: name, id: now.id.0, at, blend_in: moves.blend_in, blend_out: moves.blend_out, in_view: entry.in_view_at(now.time / clip.duration.max(1e-3)) })
    })
}

/// Where the file has a clip's hands brought to.
fn reach(motion: &ArmsMotion) -> ViewReach {
    let r = &motion.moves.reach;
    ViewReach { hands: r.hands.clone(), low: r.low.into(), high: r.high.into(), soft: r.soft }
}

/// The joints the clips may have the eye at.
fn eye_joints(motion: &ArmsMotion) -> Vec<(String, Vec3)> {
    motion.camera.iter().map(|(joint, at)| (joint.clone(), Vec3::from(*at))).collect()
}

/// A tunable's present value.
fn reader(tunables: Option<&Tunables>) -> impl Fn(&Def<f32>) -> f32 {
    move |d| tunables.and_then(|t| t.id_of(d).ok().map(|id| t.read(id))).unwrap_or(d.default_value())
}

fn holds(reason: &BodyWhile, body: &Animator, carrying: bool, using: bool) -> bool {
    match reason {
        BodyWhile::Param(name) => param(body, name) > 0.0,
        BodyWhile::Slot(name) => body.asset.graph.slot(name).is_some_and(|slot| body.instance.montage(slot).is_some()),
        BodyWhile::Carrying => carrying,
        BodyWhile::Using => using,
    }
}

fn param(a: &Animator, name: &str) -> f32 {
    a.param(name).map_or(0.0, |id| a.instance.params.get(id)[0])
}

fn gait(character: &ActionCharacter) -> StrideGait {
    match character.output.intent.gait {
        Gait::Walk => StrideGait::Walk,
        Gait::Run => StrideGait::Run,
        Gait::Sprint => StrideGait::Sprint,
        Gait::Sneak => StrideGait::Sneak,
    }
}

/// The file's pose over the clips at this gait, by its strength, and the stance whose clips it wants. None standing.
fn strides(motion: &ArmsMotion, body: &Animator, gait: StrideGait, read: impl Fn(&Def<f32>) -> f32) -> (Vec<(String, f32)>, StridePose) {
    let over = motion.stride(gait, param(body, gp::STANCE)).filter(|_| param(body, gp::MOVING) > 0.0);
    let Some(over) = over else { return Default::default() };
    let (raise, swing) = match gait {
        StrideGait::Sprint => (read(&ARMS_SPRINT_RAISE), read(&ARMS_SPRINT_SWING)),
        _ => (1.0, read(&ARMS_RUN_SWING)),
    };
    let plays = over.plays.as_deref().and_then(stance_value).map(|v| (gp::STANCE.to_owned(), v));
    (plays.into_iter().collect(), StridePose { raise: over.raise.to_radians() * raise, swing: over.swing.to_radians() * swing, apart: over.apart.to_radians(), together: over.together })
}

/// Shows ready arms in first person, and gives every camera its layers in the same frame as the
/// avatar's roles change (`avatar::first_person`). Every frame: a camera that travels gets new ones.
#[allow(clippy::type_complexity)] // a system's parameters
fn show(
    mut commands: Commands,
    players: Query<(Entity, &PlayerCamera)>,
    avatars: Query<(Option<&RenderLayers>, Has<OnStage>), (With<PlayerAvatar>, Without<Camera>)>,
    mut arms: Query<(&ViewArms, &mut Visibility), With<ArmsReady>>,
    mut cameras: Query<(Entity, Option<&mut RenderLayers>), With<Camera>>,
) {
    let eyes = players.iter().find(|(_, c)| c.pose().is_some()).filter(|(_, c)| c.pose().is_some_and(|p| p.view == ViewChoice::FirstPerson));
    let mut seen = None;
    for (view, mut shown) in &mut arms {
        let Ok((world, on_stage)) = avatars.get(view.of) else { continue };
        let now = eyes.filter(|_| !on_stage);
        shown.set_if_neq(if now.is_some() { Visibility::Inherited } else { Visibility::Hidden });
        if let Some((camera, _)) = now {
            seen = Some((camera, world.cloned().unwrap_or_default()));
        }
    }
    for (camera, layers) in &mut cameras {
        let now = layers.as_deref().cloned().unwrap_or_default();
        let want = match &seen {
            Some((eyes, world)) => camera_layers(&now, world, Some(*eyes == camera)),
            None => camera_layers(&now, &now, None),
        };
        match layers {
            Some(mut layers) => {
                layers.set_if_neq(want);
            }
            None if want != now => {
                commands.entity(camera).try_insert(want);
            }
            None => {}
        }
    }
}

#[cfg(test)]
#[path = "tests_fp_arms.rs"]
mod tests;

#[cfg(test)]
#[path = "tests_fp_clips.rs"]
mod tests_clips;
