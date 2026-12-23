//! What the player's body shows when it uses an object (superfargoth `interaction-outcomes.md`, "As built (gesture)"):
//! a named slot clip in the graph's `upper` slot, else the free hand reaches to the object.
//!
//! - **Asked** by [`UseGestureAsked`] (`mw_rpg_bevy::use_outcome`), run by [`run`] on the [`PlayerBody`]'s [`UseGesture`].
//! - **Clip**: priority 0 and never over what plays there, so a draw, a drink or an attack wins; only our own montage is
//!   stopped. A clip the body does not have is logged once, and the hand reaches.
//! - **Reach**: the right hand with the weapon away, else the left; none if that hand holds something. The weight rises,
//!   holds and falls to 0; the target stays within the arm ([`reach_point`]). [`crate::grip`] feeds it to the hand IK.
//! - **A use that goes on** ([`UseGestureAsked::held`]): its clip loops, or its hand stays, until [`HeldUses`] has it no more.
//!   What had to stop on the way (a draw, a clip without a loop range that ended, the object behind the body) starts again.
//! - A move that owns the body or its arms, something carried or an object use lets the hand go.

use std::collections::BTreeSet;

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_math::prelude::*;
use bevy_time::prelude::*;
use bevy_transform::prelude::*;
use mw_game_core::player::{PlayerAvatar, PlayerBody};
use sf_action::{LEFT, RIGHT};
use sf_action_bevy::{ActionBody, ActionCharacter, ActionRules};
use sf_anim::RootMotionMode;
use sf_anim_bevy::Animator;
use sf_anim_graph::slot::LOOP_FOREVER;
use sf_anim_graph::{MontageClip, MontageId, SlotId, SlotRequest};
use sf_character::{Hand, Readiness};
use sf_character_bevy::HeldProps;
use sf_console_bevy::sf_tunables_bevy::TunablesAppExt;
use sf_console_bevy::sf_tunables_bevy::sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};
use sf_controller::CharacterFrame;
use sf_controller_bevy::Mover;
use sf_coords::WorldPos;
use sf_interaction_bevy::{ActiveUse, HeldUses, HoldId};

use crate::avatar::PlayerFeed;
use crate::combat::Stance;
use crate::{Activation, Focus};

macro_rules! knob {
    ($(#[$doc:meta])* $name:ident, $id:literal = $default:literal, $lo:literal..$hi:literal, $unit:ident, $help:literal) => {
        $(#[$doc])*
        pub const $name: Def<f32> = def!(float $id = $default)
            .range($lo, $hi)
            .unit(Unit::$unit)
            .help($help)
            .source(Source::Guess)
            .scope(Scope::Dev)
            .net(Net::Presentation)
            .lifetime(Lifetime::Live);
    };
}

/// The switch.
pub const ENABLED: Def<bool> = def!(bool "mw.use_gesture.enabled" = true)
    .help("Using an object shows a gesture: its record's clip, else the free hand reaches to it")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);
knob!(/// The hand on its way to the object.
    RISE_S, "mw.use_gesture.rise_s" = 0.22, 0.02..1.0, Seconds, "Reach to a used object: time until the hand is there");
knob!(/// The hand at the object.
    HOLD_S, "mw.use_gesture.hold_s" = 0.12, 0.0..2.0, Seconds, "Reach to a used object: time the hand stays there");
knob!(/// The hand on its way back.
    FALL_S, "mw.use_gesture.fall_s" = 0.3, 0.02..2.0, Seconds, "Reach to a used object: time the hand takes back");
knob!(/// How far of the arm's length the hand goes.
    ARM_SHARE, "mw.use_gesture.arm_share" = 0.92, 0.3..1.0, Ratio, "Reach to a used object: the most of the arm's length it stretches");
knob!(/// How far out to its own side an arm reaches.
    OUT_DEG, "mw.use_gesture.out_deg" = 95.0, 0.0..180.0, Degrees, "Reach to a used object: how far to its own side a hand goes, from straight ahead");
knob!(/// How far across the chest an arm reaches.
    ACROSS_DEG, "mw.use_gesture.across_deg" = 45.0, 0.0..180.0, Degrees, "Reach to a used object: how far across the chest a hand goes, from straight ahead");
knob!(/// Into a clip.
    BLEND_IN_S, "mw.use_gesture.blend_in_s" = 0.15, 0.0..1.0, Seconds, "Gesture clip of a use: blend into it");
knob!(/// Out of a clip.
    BLEND_OUT_S, "mw.use_gesture.blend_out_s" = 0.25, 0.0..1.0, Seconds, "Gesture clip of a use: blend out of it");

pub const TUNABLES: &[&dyn AnyDef] = &[&ENABLED, &RISE_S, &HOLD_S, &FALL_S, &ARM_SHARE, &OUT_DEG, &ACROSS_DEG, &BLEND_IN_S, &BLEND_OUT_S];

/// The live [`TUNABLES`] values.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct UseGestureSettings {
    pub enabled: bool,
    pub rise_s: f32,
    pub hold_s: f32,
    pub fall_s: f32,
    pub arm_share: f32,
    pub out_deg: f32,
    pub across_deg: f32,
    pub blend_in_s: f32,
    pub blend_out_s: f32,
}

impl Default for UseGestureSettings {
    fn default() -> Self {
        Self {
            enabled: ENABLED.default_value(),
            rise_s: RISE_S.default_value(),
            hold_s: HOLD_S.default_value(),
            fall_s: FALL_S.default_value(),
            arm_share: ARM_SHARE.default_value(),
            out_deg: OUT_DEG.default_value(),
            across_deg: ACROSS_DEG.default_value(),
            blend_in_s: BLEND_IN_S.default_value(),
            blend_out_s: BLEND_OUT_S.default_value(),
        }
    }
}

/// The player used something: show it.
#[derive(Message, Clone, Debug, PartialEq)]
pub struct UseGestureAsked {
    /// A slot of `animation/sources.ron`; `None`: the hand reaches.
    pub clip: Option<String>,
    /// Where the object was touched.
    pub at: WorldPos,
    /// The gesture lasts as long as this use.
    pub held: Option<HoldId>,
}

/// Clips asked for that the body does not have, logged once each.
#[derive(Resource, Default, Debug)]
pub(crate) struct MissingClips(pub BTreeSet<String>);

/// The gesture the player's body makes now.
#[derive(Component, Clone, Debug, Default)]
pub struct UseGesture {
    pub(crate) reach: Option<Reach>,
    pub(crate) clip: Option<Playing>,
    /// The use that goes on, to start its gesture again.
    going_on: Option<UseGestureAsked>,
}

#[derive(Clone, Debug)]
pub(crate) struct Playing {
    name: String,
    slot: SlotId,
    id: MontageId,
    held: Option<HoldId>,
}

/// A hand on its way to a point and back.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Reach {
    pub hand: usize,
    at: WorldPos,
    t: f32,
    /// Where the hand was asked to be when this reach began, and how much (a use right after another).
    from: Option<(Vec3, f32)>,
    /// Going back: the weight it had, and since when.
    back: Option<(f32, f32)>,
    /// Character space, metres.
    pub target: Vec3,
    pub weight: f32,
    /// The palm on the wall the hand leaned on when it was taken: kept, so the wrist does not turn at once ([`crate::grip`]).
    pub palm: Option<Quat>,
    held: Option<HoldId>,
}

impl UseGesture {
    /// Whether hand `i` is the gesture's (the wall brace leaves it).
    pub(crate) fn takes(&self, i: usize) -> bool {
        self.clip.is_some() || self.reach.is_some_and(|r| r.hand == i)
    }
}

impl Reach {
    /// `free`: the hand is; `stays`: it does not go back by itself.
    fn step(&mut self, goal: Option<Vec3>, (free, stays): (bool, bool), s: &UseGestureSettings, dt: f32) {
        self.t += dt;
        let Some((w, since)) = self.back.as_mut() else {
            let Some(goal) = goal.filter(|_| free) else {
                self.back = Some((self.weight, 0.0));
                return;
            };
            let k = smooth(self.t / s.rise_s);
            let (start, w) = self.from.unwrap_or((goal, 0.0));
            (self.target, self.weight) = (start.lerp(goal, k), w + (1.0 - w) * k);
            if !stays && self.t >= s.rise_s + s.hold_s {
                self.back = Some((self.weight, 0.0));
            }
            return;
        };
        *since += dt;
        self.weight = *w * (1.0 - smooth(*since / s.fall_s));
        self.target = goal.unwrap_or(self.target);
    }

    fn done(&self) -> bool {
        self.back.is_some() && self.weight <= 0.0
    }
}

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// `point` (character space) brought within the arm of `hand`; `None`: that arm does not go that way.
pub(crate) fn reach_point(point: Vec3, shoulder: Vec3, arm: f32, hand: usize, s: &UseGestureSettings) -> Option<Vec3> {
    let to = point - shoulder;
    let far = to.length();
    if !to.is_finite() || !shoulder.is_finite() || far < 1e-3 || arm <= 0.0 {
        return None;
    }
    let out = if hand == LEFT { to.x } else { -to.x };
    let deg = out.atan2(to.z).to_degrees();
    // Straight up or down has no side.
    let level = Vec2::new(to.x, to.z).length() > 0.2 * far;
    (!level || (-s.across_deg..=s.out_deg).contains(&deg)).then(|| shoulder + to * (arm * s.arm_share / far).min(1.0))
}

/// The hand that reaches, if it is free: `props` are what the character holds, `two_handed` whether an item takes both hands.
fn free_hand(stance: Stance, props: Option<&HeldProps>, two_handed: impl Fn(&sf_records::RecordId) -> bool) -> Option<usize> {
    let shown = |r: Readiness| props.into_iter().flat_map(|h| &h.props).map(|p| &p.item).filter(move |i| i.mount(r).is_some());
    match stance {
        Stance::Sheathed => Some(RIGHT),
        Stance::Changing(_) => None,
        Stance::Drawn => shown(Readiness::Drawn).all(|i| i.hand != Hand::Off && !two_handed(&i.item)).then_some(LEFT),
    }
}

/// A move owns the body or its arms.
fn owned(rules: Option<&ActionRules>, body: &ActionBody, c: &ActionCharacter) -> bool {
    let out = &c.output;
    body.loco.traversing
        || out.clip.is_some()
        || out.warp.is_some()
        || c.state.warp.is_some()
        || crate::combat::upper_move(rules, c)
        || rules.is_some_and(|r| r.down(c))
}

type Bodies<'a> = (&'a ActionBody, &'a ActionCharacter, &'a Transform, &'a PlayerFeed, Option<&'a Stance>, Has<ActiveUse>, &'a mut UseGesture, Entity);

/// The rules, what the player holds, the item records.
type Around<'w> = (Option<Res<'w, ActionRules>>, Option<Res<'w, Focus>>, Option<Res<'w, Activation>>);

/// Starts, advances and ends the gesture (module docs).
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
pub(crate) fn run(
    mut asked: MessageReader<UseGestureAsked>,
    (time, settings, uses): (Res<Time>, Res<UseGestureSettings>, Option<Res<HeldUses>>),
    (rules, focus, records): Around,
    mut missing: ResMut<MissingClips>,
    held: Query<(&HeldProps, &ChildOf), With<PlayerAvatar>>,
    mut bodies: Query<Bodies, With<PlayerBody>>,
    mut animators: Query<(&mut Animator, Option<&Transform>), Without<PlayerBody>>,
) {
    let new = asked.read().last().filter(|_| settings.enabled);
    let on = |held: Option<HoldId>| held.is_some_and(|id| uses.as_ref().is_some_and(|u| u.get(id).is_some()));
    for (body, character, transform, feed, stance, using, mut gesture, entity) in &mut bodies {
        let Some((mut a, drawn_body)) = feed.animator.and_then(|e| animators.get_mut(e).ok()) else { continue };
        let a = &mut *a;
        let asset = a.asset.clone();
        let stance = stance.copied().unwrap_or_default();
        let free = settings.enabled && !using && !focus.as_ref().is_some_and(|f| f.carrying) && !owned(rules.as_deref(), body, character);
        let db = records.as_ref().and_then(|r| r.db.as_deref());
        let two_handed = |i: &sf_records::RecordId| {
            db.and_then(|db| db.get::<tes3::esp::Weapon>(i)).is_some_and(|w| mw_actors::held::two_handed(w.data.weapon_type))
        };
        let hand = free_hand(stance, held.iter().find(|(_, of)| of.parent() == entity).map(|(h, _)| h), two_handed).filter(|_| free);

        // Our clip: played out, taken over, or given up.
        let ours = |a: &Animator, p: &Playing| a.instance.montage(p.slot).is_some_and(|m| m.id == p.id);
        if gesture.clip.as_ref().is_some_and(|p| !ours(a, p)) {
            gesture.clip = None;
        }
        if let Some(q) = new.filter(|q| on(q.held)) {
            gesture.going_on = Some(q.clone());
        } else if gesture.going_on.as_ref().is_some_and(|q| !on(q.held)) {
            gesture.going_on = None;
        }
        // A held gesture that nothing shows any more starts again.
        let idle = gesture.clip.is_none() && gesture.reach.is_none();
        let again = gesture.going_on.clone().filter(|_| idle && settings.enabled);
        let asked = new.or(again.as_ref());
        let over = gesture.clip.as_ref().is_some_and(|p| p.held.is_some() && !on(p.held));
        let same = asked.is_some_and(|q| q.clip.is_some() && q.clip == gesture.clip.as_ref().map(|p| p.name.clone())) && !over;
        if (!free || over || (asked.is_some() && !same))
            && let Some(p) = gesture.clip.take()
        {
            a.instance.stop_slot(&asset.binding(), p.slot, settings.blend_out_s);
        }

        let mut reach_to = None;
        if let Some(q) = asked.filter(|_| free && !same) {
            let slot = asset.graph.slot(mw_graphs::names::slots::UPPER);
            let clip = q.clip.as_ref().map(|name| (name, asset.graph.slot_clip(name)));
            if let (Some(slot), Some((name, Some(clip)))) = (slot, clip) {
                if a.instance.montage(slot).is_none() && !matches!(stance, Stance::Changing(_)) {
                    let req = SlotRequest {
                        root_motion: RootMotionMode::Ignore,
                        blend_in: settings.blend_in_s,
                        blend_out: settings.blend_out_s,
                        loops: if on(q.held) { LOOP_FOREVER } else { 0 },
                        ..SlotRequest::new(MontageClip::Bound(clip))
                    };
                    match a.instance.play_slot(&asset.binding(), slot, req) {
                        Ok(id) => gesture.clip = Some(Playing { name: name.clone(), slot, id, held: q.held }),
                        Err(e) => {
                            bevy_log::warn!("use gesture: {name} did not start ({e})");
                            gesture.going_on = None;
                        }
                    }
                }
            } else {
                if let Some((name, _)) = clip
                    && missing.0.insert(name.clone())
                {
                    bevy_log::warn!("use gesture: the player's body has no clip {name:?} (animation/sources.ron): the hand reaches");
                }
                reach_to = hand.map(|hand| (hand, q.at, q.held));
            }
        }

        let shape = crate::grip::brace_body(a, body, drawn_body.map_or(Vec3::ONE, |t| t.scale));
        let drawn = CharacterFrame::new(body.frame_origin.offset(transform.translation), Mover::yaw_of(transform.rotation));
        let goal = |hand: usize, at: WorldPos| reach_point(drawn.to_local(at), shape.shoulders[hand], shape.arms[hand], hand, &settings);
        if let Some((hand, at, held)) = reach_to
            && let Some(target) = goal(hand, at)
        {
            let last = gesture.reach.filter(|r| r.hand == hand);
            let from = last.map(|r| (r.target, r.weight));
            gesture.reach = Some(Reach { hand, at, t: 0.0, from, back: None, target, weight: from.map_or(0.0, |f| f.1), palm: last.and_then(|r| r.palm), held });
        }
        let clip = gesture.clip.is_some();
        if let Some(r) = &mut gesture.reach {
            // A use that is over lets the hand go back at once.
            let stays = on(r.held);
            let may = hand == Some(r.hand) && !clip && (stays || r.held.is_none());
            r.step(goal(r.hand, r.at), (may, stays), &settings, time.delta_secs());
            if r.done() {
                gesture.reach = None;
            }
        }
    }
}

pub(crate) fn add(app: &mut App) {
    add_parts(app);
    app.add_systems(
        PostUpdate,
        run.after(crate::avatar::feed::<sf_physics_bevy::Physics>)
            .after(crate::combat::play_stance)
            .before(crate::grip::feed)
            .in_set(sf_anim_bevy::AnimSystems::Probe),
    );
}

/// Everything but the system.
fn add_parts(app: &mut App) {
    app.add_message::<UseGestureAsked>()
        .init_resource::<UseGestureSettings>()
        .init_resource::<MissingClips>()
        .register_required_components::<PlayerBody, UseGesture>()
        .register_tunables(TUNABLES);
    let _ = app.add_tunable(&ENABLED).bind_resource(|s: &mut UseGestureSettings, v| s.enabled = v);
    let _ = app.add_tunable(&RISE_S).bind_resource(|s: &mut UseGestureSettings, v| s.rise_s = v);
    let _ = app.add_tunable(&HOLD_S).bind_resource(|s: &mut UseGestureSettings, v| s.hold_s = v);
    let _ = app.add_tunable(&FALL_S).bind_resource(|s: &mut UseGestureSettings, v| s.fall_s = v);
    let _ = app.add_tunable(&ARM_SHARE).bind_resource(|s: &mut UseGestureSettings, v| s.arm_share = v);
    let _ = app.add_tunable(&OUT_DEG).bind_resource(|s: &mut UseGestureSettings, v| s.out_deg = v);
    let _ = app.add_tunable(&ACROSS_DEG).bind_resource(|s: &mut UseGestureSettings, v| s.across_deg = v);
    let _ = app.add_tunable(&BLEND_IN_S).bind_resource(|s: &mut UseGestureSettings, v| s.blend_in_s = v);
    let _ = app.add_tunable(&BLEND_OUT_S).bind_resource(|s: &mut UseGestureSettings, v| s.blend_out_s = v);
}

#[cfg(test)]
#[path = "tests_use_gesture.rs"]
mod tests;
