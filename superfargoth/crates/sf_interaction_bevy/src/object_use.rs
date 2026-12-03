//! Object use as data, shell (interaction-object-use.md "Runtime", OU1): [`ObjectUseData`] holds the
//! validated [`ObjectUseTable`] (prop classes, uses, hand poses, hand frames) rebuilt from the record db at load
//! and on every dev record reload; [`rebuild_object_use_data`] sends one [`ObjectUseChanged`] when a rebuild
//! changed anything. Running uses look their use up by id every tick, so an edited grip or `keep` rule applies
//! on the next tick without restarting the use; a removed use is gone from the table (the runtime ends its runs
//! with the use's `on_interrupt`).
//!
//! **Runtime (OU2)**, per frame in [`ObjectUseSystems::Step`]: [`StartUse`] puts an [`ActiveUse`] on the holder;
//! the clip's marks ([`UseClock`], host-fed) attach the prop at `attach` and let go at `release`; a `follow_hand`
//! prop rides the carrying hand's bone at the grip's offset ([`UseProp`]), turned about the wrist by the `keep`
//! rules; a prop track (`slide`, `hinge`, `none`) moves the prop and every hand reaches its grip on it; the other
//! hand's IK target and each hand's finger pose blend in over `interact.use.grip_blend_s` ([`UseHands`], which the
//! host feeds to its graph). [`InterruptUse`] applies `on_interrupt`. Bevy-free maths: `sf_interaction::use_run`.
//!
//! The shell does not log: [`ObjectUseData::issues`] are the last rebuild's skipped rows and [`UseWarning`]s the
//! runtime's problems (missing clip, mark, bone, unmet `keep`), each once per run; the game logs them.

use std::collections::HashMap;
use std::sync::Arc;

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use bevy_time::Time;
use glam::{Quat, Vec3};
use sf_interaction::data::{DataIssue, Vocabulary};
use sf_interaction::object_use::{Bounds, GripHand, Hands, ObjectUse, ObjectUseTable, OnInterrupt, PropMotion, Then, Toward, UseGrip};
use sf_interaction::use_run::{
    MARK_ATTACH, UsePhase, UseRun, UseTimeline, compose, faced_grip, hand_on_grip, keep_correction, keep_subject, prop_in_hand,
    track_offset, track_progress,
};
use sf_interaction::{Frame, TagId};
use sf_records::{RecordDb, RecordId};
use smallvec::SmallVec;

use crate::InteractionSettings;

/// A rebuild changed the object-use table.
#[derive(Message, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ObjectUseChanged {
    /// [`ObjectUseData::generation`] after the rebuild.
    pub generation: u64,
}

/// The validated object-use records (`sf.interact.prop_class`, `sf.interact.use`, `sf.anim.hand_pose`,
/// `sf.anim.hand_frame`).
#[derive(Resource, Debug, Default)]
pub struct ObjectUseData {
    table: Arc<ObjectUseTable>,
    issues: Vec<DataIssue>,
    generation: u64,
}

impl ObjectUseData {
    /// Rebuilds from `db`, `vocab` validating the `users` tags. Returns whether the table changed (then the
    /// generation moves on). The issues are replaced either way.
    pub fn rebuild(&mut self, db: &RecordDb, vocab: &Vocabulary) -> bool {
        let (table, issues) = ObjectUseTable::from_db(db, vocab);
        self.issues = issues;
        if *self.table == table {
            return false;
        }
        self.table = Arc::new(table);
        self.generation += 1;
        true
    }

    /// The table (cheap to clone out for a system that also mutates the world).
    #[must_use]
    pub fn table(&self) -> &Arc<ObjectUseTable> {
        &self.table
    }

    /// A use by id (`cup.drink`).
    #[must_use]
    pub fn get(&self, id: &RecordId) -> Option<&ObjectUse> {
        self.table.get(id)
    }

    /// The last rebuild's skipped rows (with the mod that wrote each).
    #[must_use]
    pub fn issues(&self) -> &[DataIssue] {
        &self.issues
    }

    /// Moves on at each rebuild that changed something.
    #[must_use]
    pub fn generation(&self) -> u64 {
        self.generation
    }
}

/// Rebuilds the world's [`ObjectUseData`] (inserted if missing) and sends one [`ObjectUseChanged`] when it
/// changed. Returns whether it changed.
pub fn rebuild_object_use_data(world: &mut World, db: &RecordDb, vocab: &Vocabulary) -> bool {
    let mut data = world.get_resource_or_init::<ObjectUseData>();
    if !data.rebuild(db, vocab) {
        return false;
    }
    let generation = data.generation();
    world.write_message(ObjectUseChanged { generation });
    true
}

// ---------------------------------------------------------------------------------------------------------
// Runtime (OU2)

/// Left hand index in per-hand arrays.
pub const LEFT: usize = 0;
/// Right hand index in per-hand arrays.
pub const RIGHT: usize = 1;

/// A character that can run uses: its skeleton family (the `sf.anim.hand_frame` record) and handedness.
#[derive(Component, Clone, Debug, PartialEq)]
pub struct ObjectUser {
    pub skeleton: String,
    pub right_handed: bool,
    /// The holder's tags a use's `users` filter tests (body type, size class).
    pub tags: SmallVec<[TagId; 4]>,
}

/// The holder's animated bones this frame, world frames, written by the host before [`ObjectUseSystems::Step`]:
/// at least the hand bones and the bones of the body points of its `sf.anim.hand_frame` record.
#[derive(Component, Clone, Debug, Default, PartialEq)]
pub struct HolderBones(pub HashMap<String, Frame>);

/// The playing use clip's marks and playhead, written by the host (from the clip family it plays for the use).
/// `timeline: None`: the family has no clip (the use runs untimed and warns once).
#[derive(Component, Clone, Debug, Default, PartialEq)]
pub struct UseClock {
    pub timeline: Option<Arc<UseTimeline>>,
    /// Seconds into the clip.
    pub now: f32,
}

/// Start a use: `holder` (an [`ObjectUser`] with [`HolderBones`]) uses `prop` (at `prop_world`, cooked `bounds`).
#[derive(Message, Clone, Debug, PartialEq)]
pub struct StartUse {
    pub holder: Entity,
    pub prop: Entity,
    pub use_id: RecordId,
    pub prop_world: Frame,
    pub bounds: Bounds,
}

/// Why a use was interrupted (the host's stagger, knockdown, physics takeover, AI pre-emption).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InterruptCause {
    Stagger,
    Knockdown,
    Takeover,
    Preempted,
}

/// Interrupt `holder`'s use: its `on_interrupt` rule applies.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct InterruptUse {
    pub holder: Entity,
    pub cause: InterruptCause,
}

/// How a use ended.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum UseOutcome {
    /// The clip's `release`: the prop rests at `prop_world`.
    Released,
    /// Let go as a body with this velocity (m/s, world).
    Dropped { velocity: Vec3 },
    /// Put away by the holder.
    Stowed,
}

/// A use ended (the host releases, drops or stows the prop).
#[derive(Message, Clone, Debug, PartialEq)]
pub struct UseEnded {
    pub holder: Entity,
    pub prop: Entity,
    pub use_id: RecordId,
    pub outcome: UseOutcome,
    pub prop_world: Frame,
}

/// A released use's `then`: the host starts the next use or claims the slot.
#[derive(Message, Clone, Debug, PartialEq)]
pub struct UseNext {
    pub holder: Entity,
    pub prop: Entity,
    pub then: Then,
}

/// Something the game should see in its log (once per run): never a silent fallback.
#[derive(Clone, Debug, PartialEq)]
pub enum UseProblem {
    /// No use record of that id (or it was removed by a reload: the run ended with its `on_interrupt`).
    UnknownUse,
    /// The use's class has no record.
    UnknownClass,
    /// No `sf.anim.hand_frame` for the holder's skeleton family.
    NoHandFrame(String),
    /// A hand bone or body point bone the host did not give.
    NoBone(String),
    /// The holder's tags fail the use's `users` filter.
    NotAUser,
    /// The holder already runs a use (one thing held).
    Busy,
    /// The use's clip family has no clip: attached at once, held until interrupted.
    NoClip(String),
    /// The clip has no `attach` mark: attached at its start.
    NoAttachMark(String),
    /// A `keep` rule could not be met within `interact.use.keep_max_wrist_deg` (its index).
    KeepUnmet(usize),
}

/// One [`UseProblem`] for the game's log.
#[derive(Message, Clone, Debug, PartialEq)]
pub struct UseWarning {
    pub holder: Entity,
    pub use_id: RecordId,
    pub problem: UseProblem,
}

/// A running use on its holder.
#[derive(Component, Clone, Debug, PartialEq)]
pub struct ActiveUse {
    pub use_id: RecordId,
    pub prop: Entity,
    pub bounds: Bounds,
    pub run: UseRun,
    /// The prop where the use started (prop tracks start here; the prop rests here until `attach`).
    pub start: Frame,
    /// The holder's direction from the prop at the start, object frame (grip pivots face it).
    pub holder_dir: Vec3,
    /// The use's `on_interrupt`, kept for a reload that removes the use.
    pub on_interrupt: OnInterrupt,
    /// The carrying hand's velocity, m/s (dropping).
    pub hand_velocity: Vec3,
    last_hand: Option<Vec3>,
    warned_keep: bool,
}

/// The use's hands this frame (the host's grip feed writes them into the graph's hand IK slots and finger pose
/// layer): per hand ([`LEFT`], [`RIGHT`]) the hand bone's world target and weight, and the finger pose and weight.
#[derive(Component, Clone, Debug, Default, PartialEq)]
pub struct UseHands {
    pub ik: [Option<(Frame, f32)>; 2],
    pub pose: [Option<(String, f32)>; 2],
}

/// How the host places a prop in use.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PropPlacement {
    /// Resting where it was (before `attach`).
    Rest,
    /// Rides hand `side`'s bone at `offset` (bone frame): parent it there, or use `world`.
    InHand { side: usize, offset: Frame },
    /// Moved by its track (or held still) at `world`.
    Track,
}

/// The prop of a running use: its pose this frame (kinematic: the host writes it, no physics).
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct UseProp {
    pub holder: Entity,
    pub world: Frame,
    pub placement: PropPlacement,
}

/// Where object uses run, in `Update` (per frame, so a prop follows the drawn hand): the host writes
/// [`HolderBones`] and [`UseClock`] before [`Self::Step`] and reads [`UseHands`] / [`UseProp`] after.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ObjectUseSystems {
    /// [`StartUse`] and [`InterruptUse`] in, every running use stepped, [`UseEnded`] / [`UseNext`] out.
    Step,
}

/// Registers the runtime (called by the interaction plugin).
pub(crate) fn plugin(app: &mut App) {
    app.add_message::<StartUse>()
        .add_message::<InterruptUse>()
        .add_message::<UseEnded>()
        .add_message::<UseNext>()
        .add_message::<UseWarning>()
        .add_systems(
            Update,
            (
                start_uses.run_if(on_message::<StartUse>),
                interrupt_uses.run_if(on_message::<InterruptUse>),
                step_uses.run_if(any_with_component::<ActiveUse>),
            )
                .chain()
                .in_set(ObjectUseSystems::Step),
        );
}

fn hand_side(hand: GripHand, main: usize) -> usize {
    match hand {
        GripHand::Main => main,
        GripHand::Left => LEFT,
        GripHand::Right => RIGHT,
    }
}

/// The hand that carries a `follow_hand` prop: the one-hand use's hand, else the dominant one.
fn carrier(u: &ObjectUse, user: &ObjectUser) -> usize {
    match u.hands {
        Hands::Left => LEFT,
        Hands::Right => RIGHT,
        Hands::Either | Hands::Both => {
            if user.right_handed {
                RIGHT
            } else {
                LEFT
            }
        }
    }
}

fn start_uses(
    mut commands: Commands,
    mut starts: MessageReader<StartUse>,
    data: Res<ObjectUseData>,
    holders: Query<(&ObjectUser, Option<&HolderBones>, Has<ActiveUse>)>,
    mut warnings: MessageWriter<UseWarning>,
) {
    for s in starts.read() {
        let warn = |problem| UseWarning { holder: s.holder, use_id: s.use_id.clone(), problem };
        let Ok((user, bones, busy)) = holders.get(s.holder) else { continue };
        let Some(u) = data.get(&s.use_id) else {
            warnings.write(warn(UseProblem::UnknownUse));
            continue;
        };
        if busy {
            warnings.write(warn(UseProblem::Busy));
            continue;
        }
        if !u.users.matches(&user.tags) {
            warnings.write(warn(UseProblem::NotAUser));
            continue;
        }
        if !data.table().frames.contains_key(&user.skeleton) {
            warnings.write(warn(UseProblem::NoHandFrame(user.skeleton.clone())));
            continue;
        }
        // The holder's bones' centroid: the side its grips face.
        let root = bones.filter(|b| !b.0.is_empty()).map_or(s.prop_world.translation, |b| {
            let (sum, n) = b.0.values().fold((Vec3::ZERO, 0.0), |(sum, n), f| (sum + f.translation, n + 1.0));
            sum / n
        });
        let holder_dir = s.prop_world.rotation.inverse() * (root - s.prop_world.translation);
        commands.entity(s.holder).insert((
            ActiveUse {
                use_id: s.use_id.clone(),
                prop: s.prop,
                bounds: s.bounds,
                run: UseRun::default(),
                start: s.prop_world,
                holder_dir,
                on_interrupt: u.on_interrupt,
                hand_velocity: Vec3::ZERO,
                last_hand: None,
                warned_keep: false,
            },
            UseHands::default(),
        ));
        commands.entity(s.prop).insert(UseProp { holder: s.holder, world: s.prop_world, placement: PropPlacement::Rest });
    }
}

/// Ends a run: the message, the components off.
fn end(commands: &mut Commands, ended: &mut MessageWriter<UseEnded>, holder: Entity, active: &ActiveUse, outcome: UseOutcome, prop_world: Frame) {
    ended.write(UseEnded { holder, prop: active.prop, use_id: active.use_id.clone(), outcome, prop_world });
    commands.entity(holder).remove::<(ActiveUse, UseHands)>();
    if let Ok(mut prop) = commands.get_entity(active.prop) {
        prop.remove::<UseProp>();
    }
}

/// The outcome of `on_interrupt`, `None` for `keep` (the prop stays in the hand).
fn interrupted(rule: OnInterrupt, active: &ActiveUse, settings: &InteractionSettings) -> Option<UseOutcome> {
    match rule {
        OnInterrupt::Drop => Some(UseOutcome::Dropped { velocity: active.hand_velocity * settings.0.use_drop_velocity_mul }),
        OnInterrupt::Stow => Some(UseOutcome::Stowed),
        OnInterrupt::Keep => None,
    }
}

fn interrupt_uses(
    mut commands: Commands,
    mut interrupts: MessageReader<InterruptUse>,
    settings: Res<InteractionSettings>,
    holders: Query<&ActiveUse>,
    props: Query<&UseProp>,
    mut ended: MessageWriter<UseEnded>,
) {
    for i in interrupts.read() {
        let Ok(active) = holders.get(i.holder) else { continue };
        let world = props.get(active.prop).map_or(active.start, |p| p.world);
        if let Some(outcome) = interrupted(active.on_interrupt, active, &settings) {
            end(&mut commands, &mut ended, i.holder, active, outcome, world);
        }
    }
}

/// A holder running a use, as [`step_uses`] reads it.
type Holder<'a> = (Entity, &'a ObjectUser, &'a HolderBones, Option<&'a UseClock>, &'a mut ActiveUse, &'a mut UseHands);

#[allow(clippy::too_many_arguments, clippy::too_many_lines, clippy::many_single_char_names)] // one system: the per-use step reads as one pass
fn step_uses(
    mut commands: Commands,
    time: Option<Res<Time>>,
    data: Res<ObjectUseData>,
    settings: Res<InteractionSettings>,
    mut holders: Query<Holder>,
    mut props: Query<&mut UseProp>,
    mut ended: MessageWriter<UseEnded>,
    mut next: MessageWriter<UseNext>,
    mut warnings: MessageWriter<UseWarning>,
) {
    let dt = time.map_or(0.0, |t| t.delta_secs());
    let p = settings.0;
    let table = data.table().clone();
    for (holder, user, bones, clock, mut active, mut hands) in &mut holders {
        let use_id = active.use_id.clone();
        let warn = |problem| UseWarning { holder, use_id: use_id.clone(), problem };
        // Looked up every tick: a reloaded grip or keep rule applies now, a removed use ends.
        let Some(u) = table.get(&active.use_id) else {
            warnings.write(warn(UseProblem::UnknownUse));
            let world = props.get(active.prop).map_or(active.start, |p| p.world);
            let outcome = interrupted(active.on_interrupt, &active, &settings).unwrap_or(UseOutcome::Released);
            end(&mut commands, &mut ended, holder, &active, outcome, world);
            continue;
        };
        let (Some(class), Some(frame)) = (table.class(&u.class), table.frames.get(&user.skeleton)) else {
            warnings.write(warn(if table.class(&u.class).is_none() {
                UseProblem::UnknownClass
            } else {
                UseProblem::NoHandFrame(user.skeleton.clone())
            }));
            end(&mut commands, &mut ended, holder, &active, UseOutcome::Released, active.start);
            continue;
        };
        active.on_interrupt = u.on_interrupt;
        // The clock: the clip's marks, or none (untimed: attach at once).
        let untimed = UseTimeline::default();
        let (timeline, now) = match clock.and_then(|c| c.timeline.as_deref().map(|t| (t, c.now))) {
            Some(t) => t,
            None => (&untimed, 0.0),
        };
        if active.run.last.is_none() {
            if clock.is_none_or(|c| c.timeline.is_none()) {
                warnings.write(warn(UseProblem::NoClip(u.clips.0.clone())));
            } else if timeline.time_of(MARK_ATTACH).is_none() {
                warnings.write(warn(UseProblem::NoAttachMark(u.clips.0.clone())));
            }
        }
        let edges = active.run.advance(timeline, now, dt);
        let bone = |name: &str| bones.0.get(name).copied();
        let main = carrier(u, user);
        let blend = active.run.blend(p.use_grip_blend_s);
        let (bounds, holder_dir) = (active.bounds, active.holder_dir);
        let palm_obj = |g: &UseGrip| faced_grip(g, class, &bounds, holder_dir);

        // The prop.
        let mut ik: [Option<(Frame, f32)>; 2] = [None, None];
        let (world, placement) = match (active.run.phase, &u.prop_motion) {
            (UsePhase::Reaching, _) => (active.start, PropPlacement::Rest),
            (_, PropMotion::FollowHand) => {
                let carry_grip = u.grips.iter().find(|g| hand_side(g.hand, main) == main).or(u.grips.first());
                let (Some(grip), Some(hand)) = (carry_grip, bone(&frame.bones[main])) else {
                    warnings.write(warn(UseProblem::NoBone(frame.bones[main].clone())));
                    end(&mut commands, &mut ended, holder, &active, UseOutcome::Released, active.start);
                    continue;
                };
                let offset = prop_in_hand(&frame.palm[main], &palm_obj(grip));
                // Keep rules turn the carrying hand about its wrist, within the wrist budget.
                let mut budget = p.use_keep_max_wrist_deg.to_radians();
                let mut corrected = hand;
                for (i, rule) in u.keep.iter().enumerate() {
                    if rule.during.as_deref().is_some_and(|w| !timeline.in_window(w, now)) {
                        continue;
                    }
                    let prop = compose(&corrected, &offset);
                    let subject = keep_subject(rule, class, &bounds);
                    let target = match &rule.toward {
                        Toward::WorldUp => Vec3::Y,
                        Toward::WorldDown => Vec3::NEG_Y,
                        Toward::Body(point) => {
                            let Some((b, t)) = frame.points.get(point) else { continue };
                            let Some(f) = bone(b) else {
                                warnings.write(warn(UseProblem::NoBone(b.clone())));
                                continue;
                            };
                            compose(&f, &Frame { translation: *t, rotation: Quat::IDENTITY }).translation
                                - compose(&prop, &Frame { translation: bounds.centre(), rotation: Quat::IDENTITY }).translation
                        }
                    };
                    let (turn, met) = keep_correction(prop.rotation, subject, target, rule.within, budget);
                    budget -= turn.angle_between(Quat::IDENTITY).abs();
                    corrected.rotation = (turn * corrected.rotation).normalize();
                    if !met && !active.warned_keep {
                        active.warned_keep = true;
                        warnings.write(warn(UseProblem::KeepUnmet(i)));
                    }
                }
                if corrected.rotation != hand.rotation {
                    ik[main] = Some((corrected, blend));
                }
                // The hand's velocity (a drop throws with it).
                if dt > 0.0
                    && let Some(last) = active.last_hand
                {
                    active.hand_velocity = (hand.translation - last) / dt;
                }
                active.last_hand = Some(hand.translation);
                (compose(&corrected, &offset), PropPlacement::InHand { side: main, offset })
            }
            (_, motion) => {
                let progress = track_progress(timeline, now);
                (compose(&active.start, &track_offset(motion, class, &bounds, progress)), PropPlacement::Track)
            }
        };
        if let Ok(mut prop) = props.get_mut(active.prop) {
            *prop = UseProp { holder, world, placement };
        }
        // The hands: every grip not carrying reaches its point on the prop; finger poses blend in.
        let mut pose: [Option<(String, f32)>; 2] = [None, None];
        if active.run.phase != UsePhase::Reaching {
            for g in &u.grips {
                let side = hand_side(g.hand, main);
                let carrying = matches!(placement, PropPlacement::InHand { side: s, .. } if s == side);
                if !carrying {
                    ik[side] = Some((hand_on_grip(&world, &palm_obj(g), &frame.palm[side]), blend));
                }
                pose[side] = g.pose.clone().map(|name| (name, g.curl * blend));
            }
        }
        *hands = UseHands { ik, pose };
        if edges.released {
            let outcome = UseOutcome::Released;
            if let Some(then) = &u.then {
                next.write(UseNext { holder, prop: active.prop, then: then.clone() });
            }
            end(&mut commands, &mut ended, holder, &active, outcome, world);
        }
    }
}
