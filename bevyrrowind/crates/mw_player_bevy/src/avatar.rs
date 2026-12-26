//! The player's visible body (superfargoth `docs/specs/action.md` A2 slice 2): the dressed
//! `player` NPC record (race, sex, head, hair, outfit) as an `sf_character_bevy` character under
//! the [`PlayerBody`], playing the humanoid graph. The capsule stays the gameplay shape, unseen.
//!
//! - **Placement.** The avatar is a child of the body entity, whose `Transform` is the fixed-tick
//!   capsule pose interpolated to the frame and offset by the render-body correction spring
//!   (`sf_action_bevy` `ActionSystems::Interpolate`): the drawn character follows the capsule
//!   with no per-frame jitter at any frame cap, and never feeds back into gameplay.
//! - **Feed** ([`feed`], `PostUpdate` in `AnimSystems::Probe`): the same locomotion parameters
//!   the NPC walkers' feed writes (`sf_controller_bevy::FeedValues`, the walkers'
//!   `ControllerSettings` thresholds), measured from the **drawn** root frame to frame (so the
//!   graph sees smooth motion between fixed ticks), plus `sneaking` and the air pair:
//!   `jumping` is the action layer's launch flag (`ActionState::body.launched`, set on the
//!   launch tick, cleared at touchdown), and `on_ground` is the mover's ground **debounced**
//!   ([`AirDebounce`]): a launch leaves the ground at once, a fall only after [`AIR_GRACE`] in
//!   the air or below [`FALL_SPEED`], so step-down misses on rocks and stairs don't flicker the
//!   fall pose (UE keeps Walking within the step height; Lyra/ALS gate the fall on air time).
//!   `strafing` is set while the intent holds a facing (locked on): walk and run play the 8-way
//!   strafe loops.
//! - **Foot probes** (P-IK1): the per-leg ground samples for foot placement (feet on slopes and
//!   treads, foot lock, pelvis drop) and the ground grade (slope lean, stride warp), from the
//!   walkers' batched probe (`sf_controller_bevy::FootProbes`) against the ground resource `G`
//!   (the game: `Physics`), at the graph's last `probe_origins` in the **drawn** root frame, as
//!   UE's Foot Placement traces from the interpolated mesh. Dropped (the op fades out and holds
//!   the animated pose) while a Warp or Clip move owns the body (its clip and root motion place
//!   the feet), and with `ControllerSettings::foot_probes` off (K, the walkers' A/B too); in the
//!   air the `on_ground` gate fades the op.
//! - **Traversal and combat moves** (action.md B2a, combat.md C1b): while the action layer's Warp
//!   or Clip owner moves the body, the move's slot clip (`traverse.mantle.waist`, an attack, a roll,
//!   a hit reaction; [`AvatarSlots`]) plays in the graph's `full` montage slot with
//!   `RootMotionMode::Progress`; its playhead is the move's chain progress, interpolated between
//!   the last two ticks like the body. When the move ends the slot stops and the graph
//!   inertializes back to locomotion.
//! - **Moves with their own speed** (parkour.md: a slide, a roll out of a landing, a wall run): the mover carries the body, the
//!   move's slot clip plays in the same montage slot on the slot's playhead ([`driven_clip`]). Without a baked clip the graph's
//!   own air and ground states show, as before.
//! - **First person** (superfargoth `docs/specs/first-person.md`, FP-1): the avatar carries
//!   `RoleLayers`, so its outfit is split by role (head, arms, body; held items) and first person
//!   only re-layers it: the head leaves every camera but keeps casting (shadow-only layer, FP-1b;
//!   `RoleLayers::first_person`), the body, arms
//!   and weapon stay drawn, so the player sees their own arms. With the camera's
//!   `ComfortSettings::view_model` (FP-2; off by default until the owner's FP-2 check, console
//!   `flip viewmodel`) arms and weapon cast from the shadow-only layer and their view copies are
//!   drawn instead, with the camera's view-model projection (`sf_character_bevy::ViewModelPlugin`,
//!   fed from [`first_person`]). Third person shows every role and
//!   hides the whole avatar while the camera's collision fade is past [`HIDE_FADE`] (the eye
//!   inside the body). Presentation only: nothing here writes gameplay state.

use bevy_camera::prelude::Visibility;
use bevy_ecs::prelude::*;
use bevy_math::prelude::*;
use bevy_time::prelude::*;
use bevy_time::Fixed;
use bevy_transform::prelude::*;
use std::collections::HashMap;

use sf_action::{Layer, RuleKey, SlotAliases, SlotKey, Tick};
use sf_action_bevy::{ActionAliases, ActionBody, ActionCharacter};
use sf_anim::{RootDelta, RootMotionMode};
use sf_anim_bevy::{AnimLod, AnimTier, Animator};
use sf_anim_graph::{MontageClip, SlotId, SlotRequest};
use sf_camera::ViewChoice;
use sf_camera_bevy::PlayerCamera;
use sf_character_bevy::{ArmsReady, CharacterBody, RoleLayers, ViewArms, ViewModelSettings};
use sf_combat_bevy::{CombatData, Combatant};
use sf_controller::{CharacterFrame, Gait, GroundProbe, LocomotionIntent, MoverMode, Side};
use sf_controller_bevy::{ControllerSettings, FeedGait, FeedValues, FootProbes, Mover, WayMeter};

use mw_game_core::player::{LocoAb, PlayerAvatar, PlayerBody};

use crate::dummy::{DummyAvatar, TrainingDummy};
use crate::npc_fighters::NpcFighter;
use mw_combat::accent::{AccentKeys, AccentParams, accent_weights};
use mw_graphs::names::params as gp;

/// The montage slot traversal clips play in.
const TRAVERSAL_SLOT: &str = mw_graphs::names::slots::FULL;
/// The montage slot a `layer: Upper` move plays in (masked to the upper body, over locomotion).
const UPPER_SLOT: &str = mw_graphs::names::slots::UPPER;
/// Inertialization into a traversal clip and back to locomotion, seconds.
pub(crate) const TRAVERSAL_BLEND_IN: f32 = 0.12;
pub(crate) const TRAVERSAL_BLEND_OUT: f32 = 0.25;
/// Inertialization into a combat clip (sheet `defaults.blend_in`, combat.md "C1b"), seconds.
const CLIP_BLEND_IN: f32 = 0.10;
/// A drawn root that moved further than this in a frame was teleported (door, load): the feed
/// restarts instead of reporting the jump as motion, meters.
const TELEPORT_M: f32 = 3.0;
/// The character kind of `NPC_` records (`mw_actors::source::NPC_KIND`).
const NPC_KIND: &str = "NPC_";
/// In third person the avatar hides while the camera fades the body more than this.
const HIDE_FADE: f32 = 0.5;
/// Unlaunched air time the animation ignores (a step-down miss), seconds.
pub const AIR_GRACE: f32 = 0.1;
/// A vertical speed below this is a real fall even within [`AIR_GRACE`], m/s.
pub const FALL_SPEED: f32 = -2.0;

/// The animation's view of the ground: the mover's fixed-tick ground with the short airtimes of
/// a step-down miss filtered out. Counted in frame time, so frame-rate independent.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AirDebounce {
    /// Seconds airborne since the mover last stood.
    air: f32,
    /// Reported airborne; holds until touchdown.
    airborne: bool,
}

impl AirDebounce {
    /// `on_ground` for the graph this frame. `grounded`: the mover stands (or a traversal holds
    /// it); `launched`: this airtime began with a launch; `vertical_speed`, m/s; `dt`, seconds.
    /// Touchdown reports grounded at once, a launch airborne at once; any other airtime reports
    /// airborne once longer than [`AIR_GRACE`] or faster down than [`FALL_SPEED`].
    pub fn on_ground(&mut self, grounded: bool, launched: bool, vertical_speed: f32, dt: f32) -> bool {
        if grounded {
            *self = Self::default();
            return true;
        }
        self.air += dt.max(0.0);
        self.airborne |= launched || self.air > AIR_GRACE || vertical_speed < FALL_SPEED;
        !self.airborne
    }
}

/// On the player body: its animator and the feed's state between frames.
#[derive(Component, Debug, Default)]
pub struct PlayerFeed {
    /// The avatar's `Animator` entity (`CharacterBody::body`), once dressed.
    pub animator: Option<Entity>,
    last: Option<CharacterFrame>,
    measured: Vec3,
    turn: f32,
    gait: FeedGait,
    way: WayMeter,
    traversal: Option<Traversal>,
    air: AirDebounce,
    /// The last `sneaking` written to the graph (its edges are logged).
    sneaking: bool,
    /// The attack accents being driven (`AN34b`), if the move playing has them.
    accent: Option<AccentRun>,
    /// A ladder's climb clip places the feet ([`crate::ladder_climb`]).
    pub(crate) climbing: bool,
    /// A mount holds the feet ([`crate::ride_pose`]).
    pub(crate) riding: bool,
    /// The clip of a move that keeps its own speed, this frame ([`driven_clip`]).
    pub(crate) driven: Option<DrivenClip>,
}

/// What a move with a drive ([`sf_action::Drive`]) shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct DrivenClip {
    pub clip: SlotKey,
    /// Clip seconds.
    pub playhead: f32,
}

/// The clip a move with a drive shows, `behind` seconds before its last tick: the one of its slot (a wall run's by the side of the
/// wall), a loop wrapped. A move of one clip and a fixed time (a roll) plays the whole clip in that time. `None`: no such move, or
/// its clip isn't in the graph.
pub(crate) fn driven_clip(rule: &sf_action::CompiledRule, character: &ActionCharacter, slots: &AvatarSlots, asset: &sf_anim_bevy::AnimAsset, behind: f32) -> Option<DrivenClip> {
    let drive = rule.rule.drive?;
    let out = &character.output;
    let key = out.slot?;
    let clip = character.state.freerun.wall_side().and_then(|s| slots.sided(key, s)).unwrap_or(key);
    let playing = asset.clips.get(usize::from(asset.graph.slot_clip(slots.name(clip)?)?))?;
    let secs = (out.playhead - behind).max(0.0);
    let whole = match drive {
        sf_action::Drive::Glide { time: Some(t), .. } if rule.slots.len() == 1 && playing.loop_range.is_none() => playing.duration / t,
        _ => 1.0,
    };
    let playhead = if playing.loop_range.is_some() && playing.duration > 0.0 { secs % playing.duration } else { secs * whole };
    Some(DrivenClip { clip, playhead })
}

/// A move's attack accents being driven (`AN34b`, `mw_combat::accent`): the graph params and the
/// keys of its first slot clip, for the move that started at `since`.
#[derive(Clone, Debug)]
struct AccentRun {
    rule: RuleKey,
    since: Tick,
    /// `antic`, `over` params (`mw_graphs::names::accent_param`).
    params: [String; 2],
    keys: AccentKeys,
}

/// The accent params and keys of a Morrowind melee section clip (`AN34b`): its `attack.charge`
/// window's end (`Max Attack`) and its `attack.hit` key, clip seconds from the section's `Start`,
/// and the group named by the clip (`WeaponOneHand` as baked, `WeaponOneHand@slash.strike` as
/// `mw_graphs` cooks it). `None` for any other clip (a library swing has no such keys).
pub fn accent_of(clip: &sf_anim::Clip) -> Option<([String; 2], AccentKeys)> {
    use mw_anim::events::{ATTACK_CHARGE, ATTACK_HIT};
    let charge = clip.events.iter().find(|e| e.name == ATTACK_CHARGE)?;
    let hit = clip.events.iter().find(|e| e.name == ATTACK_HIT && e.payload == charge.payload)?;
    let group = clip.name.split_once('@').map_or(clip.name.as_str(), |(g, _)| g);
    let section = charge.payload.as_str();
    mw_graphs::names::accent_sections().find(|(g, s)| g.eq_ignore_ascii_case(group) && s.eq_ignore_ascii_case(section))?;
    let [antic, over] = mw_graphs::names::ACCENTS;
    let params = [mw_graphs::names::accent_param(group, section, antic), mw_graphs::names::accent_param(group, section, over)];
    Some((params, AccentKeys { max_attack: charge.end?, hit: hit.time }))
}

/// The graph's `sneaking` param from the mover's intent: the sneak gait, standing still too
/// (ROADMAP 2.1f: `sf_action` keeps the gait at rest, crouch is a stance).
pub(crate) fn sneaking(intent: &LocomotionIntent) -> bool {
    intent.gait == Gait::Sneak
}

/// A move's slot clip playing in the montage slot (traversal or combat).
#[derive(Clone, Copy, Debug)]
struct Traversal {
    /// The rule's slot (`ActionOutput::slot`).
    key: SlotKey,
    /// The clip slot playing: `key` through the character's aliases (`interact.sit.enter` ->
    /// `seat.chair.b48.enter.front`), else `key` itself.
    clip: SlotKey,
    slot: SlotId,
    /// The move, the tick it started and its chain index the clip belongs to (a move restarted
    /// by itself, a roll chained into a roll, is a new play: it blends in again).
    rule: RuleKey,
    since: Tick,
    chain: u8,
    /// Clip seconds of the move's earlier chain slots (subtracted from its chain progress).
    offset: f32,
    /// Shown by a procedural enter (`WarpOutput::blend`): the hold that follows keeps playing it.
    shown: bool,
}

/// The action slots the avatar plays from a Warp or Clip move: their graph slot names and
/// clip lengths (clip seconds; a chain's next slot starts after them). Default: every player
/// slot ([`crate::player_slots`]) with no lengths.
#[derive(Resource, Clone, Debug)]
pub struct AvatarSlots {
    names: HashMap<SlotKey, String>,
    durations: HashMap<SlotKey, f32>,
    /// The slot clips with attack accents ([`accent_of`]).
    accents: HashMap<SlotKey, ([String; 2], AccentKeys)>,
    /// The accent weights' live params (`CombatTuning::accent`, copied by `combat::retune_sheet`).
    pub accent_params: AccentParams,
}

impl Default for AvatarSlots {
    fn default() -> Self {
        Self::new(crate::player_slots(), [])
    }
}

impl AvatarSlots {
    pub fn new(names: impl IntoIterator<Item = String>, durations: impl IntoIterator<Item = (String, f32)>) -> Self {
        Self {
            names: names.into_iter().map(|n| (SlotKey::of(&n), n)).collect(),
            durations: durations.into_iter().map(|(n, d)| (SlotKey::of(&n), d)).collect(),
            accents: HashMap::new(),
            accent_params: AccentParams::default(),
        }
    }

    /// Adds the slot clips' attack accents (`AN34b`): `(slot, clip)` pairs, kept where [`accent_of`] finds keys.
    #[must_use]
    pub fn with_accents<'a>(mut self, clips: impl IntoIterator<Item = (&'a str, &'a sf_anim::Clip)>) -> Self {
        self.accents = clips.into_iter().filter_map(|(n, c)| Some((SlotKey::of(n), accent_of(c)?))).collect();
        self
    }

    /// Adds an action slot played by the graph clip named `clip` (a creature rig's `<id>/Attack1` is the graph's `Attack1`),
    /// `duration` clip seconds long (C6f).
    pub fn with_clip(&mut self, slot: &str, clip: &str, duration: f32) {
        let key = SlotKey::of(slot);
        self.names.insert(key, clip.to_owned());
        self.durations.insert(key, duration);
    }

    /// How many slot clips carry attack accents.
    pub fn accent_count(&self) -> usize {
        self.accents.len()
    }

    fn name(&self, key: SlotKey) -> Option<&str> {
        self.names.get(&key).map(String::as_str)
    }

    /// The clip slot of `key` for a wall on this side (`<slot>.left`, `<slot>.right`), if there is one.
    fn sided(&self, key: SlotKey, side: Side) -> Option<SlotKey> {
        let side = if side == Side::Left { "left" } else { "right" };
        let clip = SlotKey::of(&format!("{}.{side}", self.name(key)?));
        self.names.contains_key(&clip).then_some(clip)
    }

    fn duration(&self, key: SlotKey) -> f32 {
        self.durations.get(&key).copied().unwrap_or(0.0)
    }
}

impl PlayerFeed {
    /// The traversal slot playing (its action slot key), if any.
    pub fn traversal(&self) -> Option<SlotKey> {
        self.traversal.map(|t| t.key)
    }

    /// The clip slot playing for [`Self::traversal`] (its rule slot through the aliases).
    #[cfg(test)]
    pub(crate) fn traversal_clip(&self) -> Option<SlotKey> {
        self.traversal.map(|t| t.clip)
    }
}

/// The dressed character under the body (`player` record), tagged [`PlayerAvatar`].
pub(crate) fn avatar_bundle() -> impl Bundle {
    (
        Name::new("player avatar"),
        sf_character_bevy::Character::record(NPC_KIND, sf_records::RecordId::new(crate::hud::PLAYER_RECORD)),
        PlayerAvatar,
        // Split by role at build time; `first_person` re-layers it.
        RoleLayers::world(),
        Transform::IDENTITY,
        Visibility::Inherited,
    )
}

/// Points the body's feed at its avatar's animator once the character is built (and after an
/// outfit swap), and pins the player's animation tier to every-frame updates.
#[allow(clippy::type_complexity)]
pub(crate) fn link(
    avatars: Query<(Entity, Option<&ChildOf>, &CharacterBody), (Or<(With<PlayerAvatar>, With<DummyAvatar>, With<NpcFighter>)>, Changed<CharacterBody>)>,
    mut feeds: Query<&mut PlayerFeed>,
    mut lods: Query<&mut AnimLod>,
) {
    for (dressed, parent, body) in &avatars {
        // The feed's body: the dressed character's own (a promoted NPC), else its parent (an avatar).
        let owner = if feeds.contains(dressed) { Some(dressed) } else { parent.map(ChildOf::parent) };
        if let Some(mut feed) = owner.and_then(|o| feeds.get_mut(o).ok()) {
            feed.animator = Some(body.body);
        }
        if let Ok(mut lod) = lods.get_mut(body.body) {
            lod.forced = Some(AnimTier::A0);
        }
    }
}

/// The graph parameters, drive, foot probes (against the ground `G`) and traversal slot from
/// the body (see the module docs).
#[allow(clippy::needless_pass_by_value, clippy::type_complexity, clippy::too_many_arguments)]
pub(crate) fn feed<G: GroundProbe + Resource>(
    time: Res<Time>,
    fixed: Res<Time<Fixed>>,
    settings: Option<Res<ControllerSettings>>,
    loco_ab: Option<Res<LocoAb>>,
    ground: Option<Res<G>>,
    mut probes: Local<FootProbes>,
    mut players: Query<
        (&ActionBody, &ActionCharacter, Option<&ActionAliases>, &Transform, &mut PlayerFeed, Option<&Combatant>, Has<PlayerBody>),
        Or<(With<PlayerBody>, With<TrainingDummy>, With<NpcFighter>)>,
    >,
    slots: Option<Res<AvatarSlots>>,
    builtin: Local<AvatarSlots>,
    mut animators: Query<(&mut Animator, Option<&Transform>)>,
    rules: Option<Res<sf_action_bevy::ActionRules>>,
    combat: Option<Res<CombatData>>,
    view: Option<Res<crate::combat::PlayerView>>,
) {
    let slots = slots.as_deref().unwrap_or(&builtin);
    // Where each move plays (C32: an upper-body drink).
    let layer = |c: &ActionCharacter| rules.as_deref().and_then(|r| r.rules.get(c.state.mov)).map_or(Layer::Full, |r| r.rule.layer);
    let fallback = ControllerSettings::default();
    let settings = settings.as_deref().unwrap_or(&fallback);
    let ab = loco_ab.as_deref().copied().unwrap_or_default();
    let dt = time.delta_secs();
    let alpha = fixed.overstep_fraction().clamp(0.0, 1.0);
    probes.clear();
    for (body, character, aliases, transform, mut feed, fighter, is_player) in &mut players {
        let feed = &mut *feed;
        let Some((entity, (mut animator, body_transform))) = feed.animator.and_then(|e| animators.get_mut(e).ok().map(|a| (e, a))) else {
            feed.last = None;
            continue;
        };
        // Drawn root this frame, and how it moved since the last one (its frame then).
        let drawn = CharacterFrame::new(body.frame_origin.offset(transform.translation), Mover::yaw_of(transform.rotation));
        let moved = match feed.last {
            Some(last) if dt > 0.0 => {
                let d = last.delta_to(&drawn);
                if d.translation.length() > TELEPORT_M { RootDelta::ZERO } else { d }
            }
            _ => RootDelta::ZERO,
        };
        feed.last = Some(drawn);
        if dt > 0.0 {
            let raw = (Quat::from_rotation_y(-moved.yaw) * moved.translation / dt).with_y(0.0);
            let turn = moved.yaw / dt;
            let keep = 0.5f32.powf(dt / crate::feel::MEASURE_HALFLIFE);
            if raw.is_finite() && turn.is_finite() {
                feed.measured = raw.lerp(feed.measured, keep);
                feed.turn = turn + (feed.turn - turn) * keep;
            }
        }
        let intent = &character.output.intent;
        let braking = intent.desired_velocity.length_squared() < 1e-6;
        let v = FeedValues::measured(feed.measured, feed.turn, braking, intent.gait, settings, feed.gait);
        feed.gait = v.gait();
        // Mover space -> the body's unscaled skeleton space (race height and weight).
        let scale = body_transform.map_or(Vec3::ONE, |t| t.scale);
        let inv = scale.recip();
        let a = &mut *animator;
        a.drive.velocity = v.velocity * inv;
        a.drive.acceleration = drawn.dir_to_local(body.loco.motion.acceleration) * inv;
        a.drive.turn_rate = v.turn;
        // The same body in both views (others see it); the eye rig steadies what the lean does to the head.
        a.drive.sway = 1.0;
        // The bend of a swing at a lower or higher target, as the blade's sweep has it. In first person the arms already
        // follow the look.
        let steady = is_player && view.as_deref().is_some_and(|v| v.first_person);
        (a.drive.aim_pitch, a.drive.aim_sink) = fighter.filter(|_| !steady).map_or((0.0, 0.0), |k| {
            let lean = k.fight.lean.at(alpha);
            let def = combat.as_deref().and_then(|c| c.movesets.sheets.get(&k.fighter.moveset)).and_then(|s| s.lean);
            (lean, def.map_or(0.0, |d| d.sunk(lean, k.fighter.hurt.top.y + k.fighter.hurt.radius)) * inv.y)
        });
        let way = feed.way.step(&body.loco, &body.params, (drawn.position, moved), (!braking, v.moving), inv);
        a.set_float(gp::WAY_GONE, way.gone);
        a.set_float(gp::WAY_LEFT, way.left);
        let mut moved = moved;
        moved.translation *= inv;
        a.drive.moved = a.drive.moved.then(moved);
        a.set_bool(gp::MOVING, v.moving);
        // WALK-0 "forward lane only": free movement feeds straight ahead (locked on keeps it).
        let forward_only = !ab.side_lanes && intent.desired_facing.is_none();
        a.set_vec2(gp::MOVE, mw_graphs::names::lane_direction(v.direction, forward_only));
        // WALK-0 op gates (1: on, the graph's default).
        for (gate, on) in [(gp::SPEED_MATCH, ab.speed_match), (gp::STRIDE_WARP, ab.stride_warp), (gp::LEAN, ab.lean)] {
            a.set_float(gate, if on { 1.0 } else { 0.0 });
        }
        a.set_bool(gp::RUNNING, v.running);
        // The gait set's lanes (walk / jog / sprint) by the measured speed, m/s.
        a.set_float(gp::SPEED, v.speed);
        a.set_float(gp::TURN, v.turn);
        let sneak = sneaking(intent);
        if sneak != feed.sneaking {
            feed.sneaking = sneak;
            bevy_log::info!("player: sneak {}", if sneak { "on" } else { "off" });
        }
        a.set_bool(gp::SNEAKING, sneak);
        // Locked on (not sprinting): the body holds a facing apart from its travel, so the
        // graph plays the strafe loops on the measured direction (`move`).
        a.set_bool(gp::STRAFING, intent.desired_facing.is_some());
        // A warped traversal holds the body off the ground on purpose: not a jump.
        let loco = &body.loco;
        let launched = character.state.body.launched;
        let on_ground = feed.air.on_ground(loco.grounded.is_some() || loco.traversing, launched, loco.vertical_speed, dt);
        a.set_bool(gp::ON_GROUND, on_ground);
        // SW-6 (swimming.md): the graph's swim states follow the mover's water mode.
        a.set_bool(gp::SWIMMING, matches!(loco.mode, MoverMode::Swim { .. }));
        // The flag clears on the tick after touchdown: report it with the ground, not after.
        a.set_bool(gp::JUMPING, launched && !on_ground);
        // A Warp or Clip move owns the body: its clip places the feet, not the ground.
        // A procedural pose part (no clip, `WarpOutput::blend`) keeps the feet on the ground by the foot IK.
        let behind = (1.0 - alpha) * fixed.timestep().as_secs_f32();
        let rule = rules.as_deref().and_then(|r| r.rules.get(character.state.mov));
        feed.driven = rule.and_then(|r| driven_clip(r, character, slots, &a.asset, behind));
        let owned = character.output.warp.is_some_and(|w| w.blend.is_none()) || character.output.clip.is_some() || feed.climbing || feed.riding || feed.driven.is_some();
        if owned || !settings.foot_probes || ground.is_none() {
            FootProbes::drop_samples(a);
        } else {
            probes.queue(entity, a, drawn, scale, settings);
        }
        traversal(feed, a, character, aliases.map(|x| &x.0), slots, body.warp_progress(), alpha, layer(character));
    }
    if let Some(ground) = ground.as_deref()
        && !probes.is_empty()
    {
        probes.probe(ground);
        for span in probes.spans() {
            if let Ok((mut a, _)) = animators.get_mut(span.animator) {
                probes.write(span, &mut a);
            }
        }
    }
}

/// Starts, advances or ends the slot clip of the current Warp or Clip move. `ticks` is the
/// body's move progress at its previous and current tick (`ActionBody::warp_progress`): lerped
/// by the same `alpha` as the drawn body, the clip stays on it however many ticks ran. A Clip
/// move's progress runs over its whole slot chain (attack, then recovery): each slot plays from
/// the chain progress minus the clips before it (`slots`' durations). The rule's slot plays the
/// clip its `aliases` bind it to (a seat's `interact.sit.*`); a changed alias restarts the play.
/// A `layer: Upper` move (C32: a drink the stick walks through) plays in the masked `upper` slot over
/// locomotion, on its slot's playhead (a Sim move has no warp or clip progress).
#[allow(clippy::too_many_arguments)] // the drawn body's inputs
pub(crate) fn traversal(
    feed: &mut PlayerFeed,
    a: &mut Animator,
    character: &ActionCharacter,
    aliases: Option<&SlotAliases>,
    slots: &AvatarSlots,
    ticks: Option<(f32, f32)>,
    alpha: f32,
    layer: Layer,
) {
    let out = &character.output;
    let upper = layer == Layer::Upper;
    let driven = feed.driven.filter(|_| !upper && out.warp.is_none() && out.clip.is_none());
    // A procedural pose part (sf_action pose.rs): the enter shows the loop blending in over the part, held on its
    // first frame (the hold's playhead starts at 0: no phase pop), the exit blends the pose out over it.
    let pose = out.warp.and_then(|w| w.blend);
    let (moving, blend_in) = match (out.warp, out.clip, pose) {
        (Some(_), _, Some(b)) if b.show.is_none() => (None, CLIP_BLEND_IN),
        (Some(_), _, Some(b)) => (Some(0.0), b.secs),
        (Some(w), _, None) => (Some(w.progress), TRAVERSAL_BLEND_IN),
        (None, Some(c), _) => (Some(c.progress), CLIP_BLEND_IN),
        (None, None, _) if upper && out.slot.is_some() => (Some(out.playhead), CLIP_BLEND_IN),
        (None, None, _) => (driven.map(|d| d.playhead), TRAVERSAL_BLEND_IN),
    };
    let ticks = if upper || pose.is_some() || driven.is_some() { None } else { ticks };
    let montage = if upper { UPPER_SLOT } else { TRAVERSAL_SLOT };
    // A looping slot (a held guard, combat.md "C2b") wraps its progress: across the wrap the
    // playhead jumps to the current tick's instead of scrubbing back through the loop.
    let progress = |fallback: f32, offset: f32| {
        let (prev, curr) = ticks.unwrap_or((fallback, fallback));
        let p = if curr < prev { curr } else { prev + (curr - prev) * alpha };
        (p - offset).max(0.0)
    };
    let shown = pose.and_then(|b| b.show).or(out.slot);
    let moving = moving.zip(shown).map(|(p, key)| (p, key, driven.map_or_else(|| aliases.map_or(key, |al| al.resolve(key)), |d| d.clip)));
    let chain_secs = moving.map(|(p, ..)| progress(p, 0.0));
    match (moving, feed.traversal.as_mut()) {
        (Some((p, key, clip)), Some(t)) if t.key == key && t.clip == clip && ((t.rule == out.rule && t.since == character.state.started) || t.shown) => {
            // The loop a procedural enter showed carries on into the hold: no new play.
            (t.rule, t.since, t.shown) = (out.rule, character.state.started, pose.is_some());
            a.instance.set_slot_progress(t.slot, progress(p, t.offset));
        }
        (Some((p, key, clip)), current) => {
            let current = current.map(|t| *t);
            // The next slot of the same move's chain starts where the previous clip ended (an upper-body move's playhead
            // is its slot's own: it starts at 0 again).
            let offset = match current {
                _ if upper || driven.is_some() => 0.0,
                Some(t) if t.rule == out.rule && t.since == character.state.started && out.chain > t.chain => t.offset + slots.duration(t.clip),
                _ => 0.0,
            };
            let previous = current.map(|t| t.slot);
            feed.traversal = start(a, slots, clip, blend_in, montage).map(|slot| {
                a.instance.set_slot_progress(slot, progress(p, offset));
                Traversal { key, clip, slot, rule: out.rule, since: character.state.started, chain: out.chain, offset, shown: pose.is_some() }
            });
            // The previous move's slot stops unless the new clip took it over (it inertializes from it).
            if let Some(slot) = previous
                && feed.traversal.map(|t| t.slot) != Some(slot)
            {
                stop(a, slot, TRAVERSAL_BLEND_OUT);
            }
        }
        (None, Some(t)) => {
            let slot = t.slot;
            // A procedural exit blends the pose out over its whole length.
            stop(a, slot, pose.map_or(TRAVERSAL_BLEND_OUT, |b| b.secs));
            feed.traversal = None;
        }
        (None, None) => {}
    }
    accents(feed, a, slots, chain_secs);
}

/// Drives the attack accents (`AN34b`) of the move playing: on its first clip's keys, by the chain's
/// clip seconds; zeroes the last move's params when it ends or another starts.
fn accents(feed: &mut PlayerFeed, a: &mut Animator, slots: &AvatarSlots, chain_secs: Option<f32>) {
    let playing = feed.traversal.zip(chain_secs);
    let same = |r: &AccentRun| playing.is_some_and(|(t, _)| t.rule == r.rule && t.since == r.since);
    if feed.accent.as_ref().is_some_and(|r| !same(r)) {
        for p in &feed.accent.take().expect("checked").params {
            a.set_float(p, 0.0);
        }
    }
    let Some((t, secs)) = playing else { return };
    if feed.accent.is_none() && t.chain == 0 {
        feed.accent = slots.accents.get(&t.clip).map(|(params, keys)| AccentRun { rule: t.rule, since: t.since, params: params.clone(), keys: *keys });
    }
    if let Some(r) = &feed.accent {
        let (antic, over) = accent_weights(r.keys, secs, slots.accent_params);
        a.set_float(&r.params[0], antic);
        a.set_float(&r.params[1], over);
    }
}

/// Plays the graph's clip for action slot `key` (one of [`AvatarSlots`]) in montage slot `montage`
/// (the full body, or the upper body), driven by progress. A new clip in the same montage slot
/// inertializes from the one playing.
fn start(a: &mut Animator, slots: &AvatarSlots, key: SlotKey, blend_in: f32, montage: &str) -> Option<SlotId> {
    let name = slots.name(key)?;
    let asset = a.asset.clone();
    let graph = &asset.graph;
    let (Some(slot), Some(clip)) = (graph.slot(montage), graph.slot_clip(name)) else {
        bevy_log::warn_once!("player avatar: the graph has no {montage} slot or no clip for {name}");
        return None;
    };
    let req = SlotRequest {
        root_motion: RootMotionMode::Progress,
        blend_in,
        blend_out: TRAVERSAL_BLEND_OUT,
        // The move ends an upper-body clip, not the clip's end: a held draw stays bent on its one frame.
        hold_end: montage == UPPER_SLOT,
        priority: 1,
        ..SlotRequest::new(MontageClip::Bound(clip))
    };
    match a.instance.play_slot(&asset.binding(), slot, req) {
        Ok(_) => Some(slot),
        Err(e) => {
            bevy_log::warn!("player avatar: {name} did not start ({e})");
            None
        }
    }
}

fn stop(a: &mut Animator, slot: SlotId, blend_out: f32) {
    let asset = a.asset.clone();
    a.instance.stop_slot(&asset.binding(), slot, blend_out);
}

/// What the avatar shows for the camera's view and body fade (`None`: no camera pose yet, as
/// third person unfaded) and its view-model setting. See the module docs, "First person".
pub(crate) fn avatar_view(pose: Option<(ViewChoice, f32)>, view_model: bool) -> (Visibility, RoleLayers) {
    match pose {
        Some((ViewChoice::FirstPerson, _)) => (Visibility::Inherited, RoleLayers::first_person(view_model)),
        Some((ViewChoice::ThirdPerson, fade)) if fade > HIDE_FADE => (Visibility::Hidden, RoleLayers::world()),
        _ => (Visibility::Inherited, RoleLayers::world()),
    }
}

/// Schedules [`first_person`]: after the camera rig writes the pose, before the character layer
/// sync, so a view switch is laid out in the frame the camera cuts.
pub(crate) fn add_first_person(app: &mut bevy_app::App) {
    app.add_systems(bevy_app::PostUpdate, first_person.after(sf_camera_bevy::CameraSystems::Rig).before(sf_character_bevy::CharacterLayerSystems));
}

/// Lays the avatar out for the camera's view ([`avatar_view`]) and hands the camera's view-model
/// projection (`ComfortSettings::view_model_projection`: `fov_world` to `fov_body`, the depth
/// slice) to the view copies' material (`ViewModelSettings`, when `ViewModelPlugin` runs).
pub(crate) fn first_person(
    cams: Query<&PlayerCamera>,
    mut avatars: Query<(Entity, &mut Visibility, &mut RoleLayers, Has<sf_character_bevy::OnStage>), With<PlayerAvatar>>,
    arms: Query<&ViewArms, With<ArmsReady>>,
    view_model: Option<ResMut<ViewModelSettings>>,
    tunables: Option<Res<sf_console_bevy::sf_tunables_bevy::Tunables>>,
) {
    let cam = cams.iter().find(|c| c.pose().is_some());
    let pose = cam.and_then(|c| c.pose().map(|p| (p.view, p.fade)));
    let (visibility, roles) = avatar_view(pose, cam.is_some_and(|c| c.settings.view_model));
    let in_body = cam.and_then(PlayerCamera::pose).is_some_and(|p| p.in_body);
    // On a stage (the Wear view) the body is not drawn in the world's view, in third person too: only its shadow stays.
    let staged = (Visibility::Inherited, RoleLayers::shadow_only());
    let first = pose.is_some_and(|(view, _)| view == ViewChoice::FirstPerson);
    for (avatar, mut v, mut r, on_stage) in &mut avatars {
        let (visibility, roles) = if on_stage {
            (staged.0, staged.1.clone())
        } else if first && arms.iter().any(|a| a.of == avatar) {
            // Its own arms are ready: the body's are everyone else's.
            (visibility, RoleLayers::first_person_arms(&crate::fp_arms::others()))
        } else {
            (visibility, roles.clone())
        };
        let roles = if first && in_body && !on_stage { roles.without_body(&crate::fp_arms::others()) } else { roles };
        v.set_if_neq(visibility);
        r.set_if_neq(roles);
    }
    if let (Some(c), Some(mut vm)) = (cam.or_else(|| cams.iter().next()), view_model) {
        let p = c.settings.view_model_projection();
        // Arms of their own close onto the body looking down.
        let open = if arms.is_empty() { 1.0 } else { 1.0 - crate::fp_arms::closed(tunables.as_deref(), c.look().pitch) };
        // What a page in the hands is drawn with is the world's own projection: the hands meet it only in the same one.
        let open = open * (1.0 - c.pose().map_or(0.0, |p| p.framed));
        vm.set_if_neq(ViewModelSettings { fov_scale: 1.0 + (p.k - 1.0) * open, depth: p.depth * open });
    }
}
