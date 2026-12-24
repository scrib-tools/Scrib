//! Object use as data, shell (interaction-object-use.md "Runtime", OU1): [`ObjectUseData`] holds the
//! validated [`ObjectUseTable`] (prop classes, uses, hand poses, hand frames) and the [`LifeTable`] over it (bases,
//! moves and activities, `docs/roadmaps/life.md` section 3), rebuilt from the record db at load and on every dev record reload; [`rebuild_object_use_data`] sends one [`ObjectUseChanged`] when a rebuild
//! changed anything. Running uses look their use up by id every tick, so an edited grip or `keep` rule applies
//! on the next tick without restarting the use; a removed use is gone from the table (the runtime ends its runs
//! with the use's `on_interrupt`).
//!
//! **Runtime (OU2)**, per frame in [`ObjectUseSystems::Step`]: [`StartUse`] puts an [`ActiveUse`] on the holder;
//! the clip's marks ([`UseClock`], host-fed) attach the prop at `attach` and let go at `release`; a `follow_hand`
//! prop rides the carrying hand's bone at the grip's offset ([`UseProp`]), turned about the wrist by the `keep`
//! rules; a prop track (`slide`, `hinge`, `none`) moves the prop and every hand reaches its grip on it; the other
//! hand's IK target and each hand's finger pose ([`UseHands`], which the host feeds to its graph). [`InterruptUse`]
//! applies `on_interrupt`. Bevy-free maths: `sf_interaction::use_run`.
//!
//! **Reach and place** (interaction-object-use.md "Reach and place"): the clip is never trusted to reach. Every
//! hand's IK target is its grip on the prop, its weight rising to 1 over `interact.use.reach_s` by the hand's grasp
//! moment (`attach`, a track's first contact, or its own `contact.<hand>`), fingers closing with it; a track moves
//! only with every hand pinned. At `attach` the prop is taken from where it is against the hand and moves onto the
//! grip over `interact.use.grip_blend_s` (no jump even when the hand falls short), and the carrying hand eases off
//! the grip over `reach_s`. A put-down started with [`StartUse::place`] carries the prop by IK to that pose by
//! `release` and ends [`UseOutcome::Placed`] with the prop exactly there; the host sets the body there at rest.
//!
//! The shell does not log: [`ObjectUseData::issues`] are the last rebuild's skipped rows and [`UseWarning`]s the
//! runtime's problems (missing clip, mark, bone, unmet `keep`), each once per run; the game logs them.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use bevy_time::Time;
use glam::{Quat, Vec3};
use sf_interaction::activity::ActivityData;
use sf_interaction::life::LifeTable;
use sf_interaction::data::{DataIssue, Vocabulary};
use sf_interaction::data::PoseFamilies;
use sf_interaction::held_page::{self, HeldPage};
use sf_interaction::mannerism::MannerismTable;
use sf_interaction::object_use::{
    Bounds, CarryGates, GripHand, Hands, KeepRule, ObjectUse, ObjectUseTable, OnInterrupt, PropClass, PropMotion, Then, Toward, UseGrip,
};
use sf_interaction::use_run::{
    ClipMark, MARK_ATTACH, MARK_RELEASE, UsePhase, UseRun, UseTimeline, compose, faced_grip, grasp_time, hand_on_grip, inverse,
    keep_correction, keep_subject, lerp_frame, prop_in_hand, reach_weight, track_offset, track_progress,
};
use sf_interaction::{Frame, TagId};
use sf_records::{RecordDb, RecordId};
use smallvec::SmallVec;

use crate::InteractionSettings;

/// A rebuild changed the object uses, the activities or the mannerisms.
#[derive(Message, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ObjectUseChanged {
    /// [`ObjectUseData::generation`] after the rebuild.
    pub generation: u64,
}

/// The validated object-use records (`sf.interact.prop_class`, `sf.interact.use`, `sf.anim.hand_pose`,
/// `sf.anim.hand_frame`), the activities over them (`sf.interact.activity`), the mannerisms (`sf.interact.mannerism`)
/// how the pose families' clips play (`sf.interact.clip_family`), and the pages to hold (`sf.interact.page`).
#[derive(Resource, Debug, Default)]
pub struct ObjectUseData {
    table: Arc<ObjectUseTable>,
    life: Arc<LifeTable>,
    /// The activity records the life table was built from (it has no equality of its own).
    activity_records: Vec<(RecordId, ActivityData)>,
    mannerisms: Arc<MannerismTable>,
    poses: PoseFamilies,
    pages: BTreeMap<RecordId, HeldPage>,
    issues: Vec<DataIssue>,
    generation: u64,
}

impl ObjectUseData {
    /// Rebuilds from `db`, `vocab` validating the `users` tags. Returns whether a table changed (then the
    /// generation moves on). The issues are replaced either way.
    pub fn rebuild(&mut self, db: &RecordDb, vocab: &Vocabulary) -> bool {
        let (table, mut issues) = ObjectUseTable::from_db(db, vocab);
        let (life, more) = LifeTable::from_db(db, &table);
        issues.extend(more);
        let activity_records: Vec<_> = db.iter::<ActivityData>().map(|(id, d)| (id.clone(), d.clone())).collect();
        let (mannerisms, more) = MannerismTable::from_db(db);
        issues.extend(more);
        let (pages, more) = held_page::from_db(db, &table);
        issues.extend(more);
        self.issues = issues;
        let poses = PoseFamilies::from_db(db);
        if *self.table == table && self.activity_records == activity_records && *self.mannerisms == mannerisms && self.poses == poses && self.pages == pages {
            return false;
        }
        self.pages = pages;
        self.poses = poses;
        self.table = Arc::new(table);
        self.life = Arc::new(life);
        self.activity_records = activity_records;
        self.mannerisms = Arc::new(mannerisms);
        self.generation += 1;
        true
    }

    /// The table (cheap to clone out for a system that also mutates the world).
    #[must_use]
    pub fn table(&self) -> &Arc<ObjectUseTable> {
        &self.table
    }

    /// The bases, moves and activities (activity model 2); a running activity keeps the table it started with.
    #[must_use]
    pub fn life(&self) -> &Arc<LifeTable> {
        &self.life
    }

    /// The everyday gestures and the landmarks they ask for.
    #[must_use]
    pub fn mannerisms(&self) -> &Arc<MannerismTable> {
        &self.mannerisms
    }

    /// How the pose families' clips play.
    #[must_use]
    pub fn poses(&self) -> &PoseFamilies {
        &self.poses
    }

    /// A page to hold, by id.
    #[must_use]
    pub fn page(&self, id: &RecordId) -> Option<&HeldPage> {
        self.pages.get(id)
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
/// at least the hand bones and the bones of the body points of its `sf.anim.hand_frame` record. A host writes them
/// only while a use runs on the holder, together with its [`UseClock`]: a run's first step waits for them
/// ([`ActiveUse::awaits_host`]), so bones written before the run exists would start it without its clock.
#[derive(Component, Clone, Debug, Default, PartialEq)]
pub struct HolderBones(pub HashMap<String, Frame>, pub Option<HolderBody>);

/// How the holder's body stands as its bones are sampled: its facing (+Z ahead, +Y up) and its scale.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HolderBody {
    pub rotation: Quat,
    pub scale: Vec3,
}

/// The playing use clip's marks and playhead, written by the host (from the clip family it plays for the use).
/// `timeline: None`: the family has no clip (the use runs untimed and warns once).
#[derive(Component, Clone, Debug, Default, PartialEq)]
pub struct UseClock {
    pub timeline: Option<Arc<UseTimeline>>,
    /// Seconds into the clip.
    pub now: f32,
    /// From the prop to the palm as the clip takes it (use space): a grip that may swing about the prop swings there.
    /// `None`: toward the body.
    pub grasp_dir: Option<Vec3>,
}

/// Start a use: `holder` (an [`ObjectUser`] with [`HolderBones`]) uses `prop` (at `prop_world`, cooked `bounds`).
#[derive(Message, Clone, Debug, PartialEq)]
pub struct StartUse {
    pub holder: Entity,
    pub prop: Entity,
    pub use_id: RecordId,
    pub prop_world: Frame,
    pub bounds: Bounds,
    /// Where a put-down sets the prop (use space, the prop's pose at rest): the hand carries it there by the clip's
    /// `release` and the use ends with the prop exactly on it ([`UseOutcome::Placed`]). `None`: a use that releases
    /// lets go where the hand leaves it (warned, [`UseProblem::NoPlace`]).
    pub place: Option<Frame>,
    /// How far a slide goes, m: at most its record's `distance`. `None`: all of it.
    pub travel: Option<f32>,
}

/// Why a use was interrupted (the host's stagger, knockdown, physics takeover, AI pre-emption).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InterruptCause {
    Stagger,
    Knockdown,
    Takeover,
    Preempted,
}

/// End `holder`'s use with the prop still held: the host presents it another way (a camera switch to first
/// person hands it to the spring) or lets go itself (a drop, a throw, a hand-over). Ends with
/// [`UseOutcome::Stopped`]; no `on_interrupt`, no `then`.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct StopUse {
    pub holder: Entity,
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
    /// The clip's `release` with a destination ([`StartUse::place`]): the prop is set exactly on `prop_world`, at rest.
    Placed,
    /// Let go as a body with this velocity (m/s, world).
    Dropped { velocity: Vec3 },
    /// Put away by the holder.
    Stowed,
    /// Ended by the host ([`StopUse`]): the prop is where the host keeps it.
    Stopped,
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
    /// A carried use whose clip `release`s was started with no destination: it lets go where the hand leaves it.
    NoPlace,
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
    /// A put-down's destination ([`StartUse::place`]).
    pub place: Option<Frame>,
    /// How far a slide goes ([`StartUse::travel`]).
    pub travel: Option<f32>,
    /// The prop in the carrying hand's frame at `attach` (where it was, against the hand bone): the in-hand offset
    /// moves from it onto the grip's over `interact.use.grip_blend_s`, so the prop never jumps at attach.
    pub attach_from: Option<Frame>,
    /// The carrying hand's velocity, m/s (dropping).
    pub hand_velocity: Vec3,
    last_hand: Option<Vec3>,
    warned_keep: bool,
    /// Seconds the use has waited for the holder's first bone sample (`interact.use.bones_wait_s`); `None` once
    /// the run started on sampled bones.
    bones_wait: Option<f32>,
}

impl ActiveUse {
    /// Whether the run still waits for its host's first sample (its bones in this run's use space, and its clock):
    /// true from the start until the first step on sampled bones. A host binds its clock to the run while this
    /// holds, whatever it hosted before (BG-219).
    #[must_use]
    pub fn awaits_host(&self) -> bool {
        self.bones_wait.is_some()
    }
}

/// The use's hands this frame (the host's grip feed writes them into the graph's hand IK slots and finger pose
/// layer): per hand ([`LEFT`], [`RIGHT`]) the hand bone's world target and weight, and the finger pose and weight.
/// `fixed`: the target stays put in the world (a grip on a resting or tracked prop, a put-down's destination): the
/// host turns it into character space with the frame it draws now; otherwise it derives from the sampled bones (a
/// carried prop, a `keep` turn) and goes back with the frame they were sampled in.
#[derive(Component, Clone, Debug, Default, PartialEq)]
pub struct UseHands {
    pub ik: [Option<(Frame, f32)>; 2],
    pub pose: [Option<(String, f32)>; 2],
    pub fixed: [bool; 2],
    /// The carrying hand's target in the world alone, with its weight (a grip it leaves, a destination it nears): `ik`
    /// without the `keep` turn, which derives from the drawn hand. A host that lets its clip lead that hand reads this.
    pub reach: [Option<(Frame, f32)>; 2],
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
    /// Held before the body ([`PropMotion::BeforeBody`]) at `world`, which goes with the frame its bones were sampled in.
    OnBody,
}

/// The prop of a running use: its pose this frame (kinematic: the host writes it, no physics).
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct UseProp {
    pub holder: Entity,
    pub world: Frame,
    pub placement: PropPlacement,
}

/// The holder link (interaction-carry.md "One link, two presentations", IN35): the one thing `prop` this holder
/// holds, whatever presents it (the first-person spring, a third-person use on the hand, an NPC's hand). The
/// host inserts it on a grab and removes it when the prop leaves the hands; saves, net, AI and hand-overs read
/// it. `gates` are the class's (`sf.interact.carry_class` through the class's carry use): the host feeds them to
/// the holder's moves.
#[derive(Component, Clone, Debug, PartialEq)]
pub struct HeldProp {
    pub prop: Entity,
    /// The prop's class (`None`: no `sf.interact.prop_class` binds it; held on the spring only).
    pub class: Option<RecordId>,
    pub gates: CarryGates,
}

/// The carry use of `class` (`<class>.carry`), the use a held prop rides the hand with.
pub const CARRY_USE: &str = "carry";
/// The put-down use of `class` (`<class>.put_down`): a host that sets a held prop on a destination runs it with
/// [`StartUse::place`] ("Reach and place"); a class without one is set there with no reach.
pub const PUT_DOWN_USE: &str = "put_down";
/// The pick-up use of `class` (`<class>.pick_up`): a host that takes a resting prop for a carry runs it first, with
/// its stand pose and reach ("Reach and place"); a class without one, or a body with no clip for it, is carried at once.
pub const PICK_UP_USE: &str = "pick_up";

/// The marks of a use clip from its cooked events (`sf_anim::Clip::events`: points and windows) and its length.
#[must_use]
pub fn use_timeline(duration: f32, events: &[sf_anim::Event]) -> UseTimeline {
    UseTimeline { duration, marks: events.iter().map(|e| ClipMark { name: e.name.clone(), time: e.time, end: e.end }).collect() }
}

/// Why a hand pose could not be laid on a skeleton.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HandPoseMiss {
    /// No `sf.anim.hand_pose` of that name for the family.
    UnknownPose,
    /// The pose is a clip (`clip:`): the post-pose finger step takes joint rotations only (not built).
    ClipSource(String),
    /// A joint the pose (or its mirror) names is not on the skeleton.
    NoJoint(String),
}

/// The local rotation targets of hand pose `pose` on `side`'s hand ([`LEFT`] / [`RIGHT`]) of a `family`
/// skeleton: per joint, `rest local × pose delta` (hand poses are joint rotations relative to the bind pose,
/// authored for the right hand; the left takes the same deltas on the joints the family's `mirror` map names).
/// The host blends them in by the grip's weight after the graph's pose (`sf_anim_bevy::PoseOverride`).
///
/// # Errors
/// The pose is unknown for the family, a clip, or names a joint the skeleton lacks.
pub fn hand_pose_rotations(
    table: &ObjectUseTable,
    family: &str,
    pose: &str,
    side: usize,
    skeleton: &sf_anim::Skeleton,
) -> Result<Vec<(u16, Quat)>, HandPoseMiss> {
    let src = table.pose(pose, family).ok_or(HandPoseMiss::UnknownPose)?;
    if src.joints.is_empty()
        && let Some(clip) = &src.clip
    {
        return Err(HandPoseMiss::ClipSource(clip.clone()));
    }
    let mirror = table.frames.get(family).map(|f| &f.mirror);
    let mut out = Vec::with_capacity(src.joints.len());
    for (name, delta) in &src.joints {
        let joint = if side == LEFT { mirror.and_then(|m| m.get(name)).unwrap_or(name) } else { name };
        let j = skeleton.find(joint).ok_or_else(|| HandPoseMiss::NoJoint(joint.clone()))?;
        let rest = skeleton.rest().get(j).map_or(Quat::IDENTITY, |t| t.rotation);
        out.push((u16::try_from(j).unwrap_or(u16::MAX), (rest * *delta).normalize()));
    }
    Ok(out)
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
        .add_message::<StopUse>()
        .add_message::<InterruptUse>()
        .add_message::<UseEnded>()
        .add_message::<UseNext>()
        .add_message::<UseWarning>()
        .add_systems(
            Update,
            (
                start_uses.run_if(on_message::<StartUse>),
                interrupt_uses.run_if(on_message::<InterruptUse>),
                stop_uses.run_if(on_message::<StopUse>),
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
        // Its asker gave up on it since: the prop's entity is gone.
        if commands.get_entity(s.prop).is_err() {
            continue;
        }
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
                place: s.place,
                travel: s.travel,
                attach_from: None,
                hand_velocity: Vec3::ZERO,
                last_hand: None,
                warned_keep: false,
                bones_wait: Some(0.0),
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

fn stop_uses(
    mut commands: Commands,
    mut stops: MessageReader<StopUse>,
    holders: Query<&ActiveUse>,
    props: Query<&UseProp>,
    mut ended: MessageWriter<UseEnded>,
) {
    for s in stops.read() {
        let Ok(active) = holders.get(s.holder) else { continue };
        let world = props.get(active.prop).map_or(active.start, |p| p.world);
        end(&mut commands, &mut ended, s.holder, active, UseOutcome::Stopped, world);
    }
}

/// What a use's `keep` rules are met with this frame. `budget`: the most they turn it, radians.
struct Keeping<'a> {
    rules: &'a [KeepRule],
    timeline: &'a UseTimeline,
    now: f32,
    class: &'a PropClass,
    bounds: &'a Bounds,
    points: &'a BTreeMap<String, (String, Vec3)>,
    bones: &'a HashMap<String, Frame>,
    budget: f32,
}

/// `pivot` (a wrist, a prop's own centre) turned in place so that the prop at `offset` from it meets the rules; the last
/// rule's problem, if one has any.
fn keep_turned(k: &Keeping, pivot: Frame, offset: &Frame) -> (Frame, Option<UseProblem>) {
    let (mut turned, mut budget, mut problem) = (pivot, k.budget, None);
    for (i, rule) in k.rules.iter().enumerate() {
        if rule.during.as_deref().is_some_and(|w| !k.timeline.in_window(w, k.now)) {
            continue;
        }
        let prop = compose(&turned, offset);
        let target = match &rule.toward {
            Toward::WorldUp => Vec3::Y,
            Toward::WorldDown => Vec3::NEG_Y,
            Toward::Body(point) => {
                let Some((b, t)) = k.points.get(point) else { continue };
                let Some(f) = k.bones.get(b) else {
                    problem = Some(UseProblem::NoBone(b.clone()));
                    continue;
                };
                compose(f, &Frame { translation: *t, rotation: Quat::IDENTITY }).translation
                    - compose(&prop, &Frame { translation: k.bounds.centre(), rotation: Quat::IDENTITY }).translation
            }
        };
        let (turn, met) = keep_correction(prop.rotation, keep_subject(rule, k.class, k.bounds), target, rule.within, budget);
        budget -= turn.angle_between(Quat::IDENTITY).abs();
        turned.rotation = (turn * turned.rotation).normalize();
        if !met {
            problem = Some(UseProblem::KeepUnmet(i));
        }
    }
    (turned, problem)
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
        // The host samples the drawn skeleton (and sets the clock) from the frame after the start: the run waits
        // for that first sample, then faces its grips from the sampled bones (a start before it had none).
        if let Some(waited) = active.bones_wait {
            if bones.0.is_empty() {
                let waited = waited + dt;
                if waited <= p.use_bones_wait_s {
                    active.bones_wait = Some(waited);
                    continue;
                }
            } else {
                // A prop already in the hand keeps the side it is held by; one still to be taken is faced from the body.
                let main = carrier(u, user);
                let in_hand = clock.and_then(|c| c.timeline.as_deref()).and_then(|t| t.time_of(MARK_ATTACH)).is_some_and(|t| t <= 0.0);
                let palm = bones.0.get(&frame.bones[main]).filter(|_| in_hand).map(|h| compose(h, &frame.palm[main]).translation);
                let from = palm.or_else(|| clock?.grasp_dir.map(|d| active.start.translation + d)).unwrap_or_else(|| {
                    let (sum, n) = bones.0.values().fold((Vec3::ZERO, 0.0), |(sum, n), f| (sum + f.translation, n + 1.0));
                    sum / n
                });
                active.holder_dir = active.start.rotation.inverse() * (from - active.start.translation);
            }
            active.bones_wait = None;
        }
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
            if matches!(u.prop_motion, PropMotion::FollowHand) && timeline.time_of(MARK_RELEASE).is_some() && active.place.is_none() {
                warnings.write(warn(UseProblem::NoPlace));
            }
        }
        let untimed_run = clock.is_none_or(|c| c.timeline.is_none());
        let before = matches!(u.prop_motion, PropMotion::BeforeBody { .. });
        let edges = active.run.advance(timeline, now, dt);
        let bone = |name: &str| bones.0.get(name).copied();
        let main = carrier(u, user);
        let blend = active.run.blend(p.use_grip_blend_s);
        let (bounds, holder_dir) = (active.bounds, active.holder_dir);
        let palm_obj = |g: &UseGrip| faced_grip(g, class, &bounds, holder_dir);
        let track = !matches!(u.prop_motion, PropMotion::FollowHand);
        let reach_s = p.use_reach_s;
        let rules = Keeping { rules: &u.keep, timeline, now, class, bounds: &bounds, points: &frame.points, bones: &bones.0, budget: p.use_keep_max_wrist_deg.to_radians() };

        // The prop.
        let mut ik: [Option<(Frame, f32)>; 2] = [None, None];
        let mut fixed = [false; 2];
        let mut fixed_reach = [None; 2];
        let (world, placement) = match (active.run.phase, &u.prop_motion) {
            (UsePhase::Reaching, _) => (active.start, PropPlacement::Rest),
            (_, PropMotion::FollowHand) => {
                let carry_grip = u.grips.iter().find(|g| hand_side(g.hand, main) == main).or(u.grips.first());
                let (Some(grip), Some(hand)) = (carry_grip, bone(&frame.bones[main])) else {
                    warnings.write(warn(UseProblem::NoBone(frame.bones[main].clone())));
                    end(&mut commands, &mut ended, holder, &active, UseOutcome::Released, active.start);
                    continue;
                };
                // Taken from where it is ("Reach and place"): at attach the prop's pose against the hand, then onto the
                // grip over the grip blend (a hand on its grip makes both the same; a use started on a prop already
                // in the hand keeps it where it was).
                if edges.attached {
                    active.attach_from = Some(compose(&inverse(&hand), &active.start));
                }
                let on_grip = prop_in_hand(&frame.palm[main], &palm_obj(grip));
                let offset = active.attach_from.map_or(on_grip, |from| lerp_frame(&from, &on_grip, blend));
                // Keep rules turn the carrying hand about its wrist, within the wrist budget.
                let (corrected, unmet) = keep_turned(&rules, hand, &offset);
                if let Some(problem) = unmet.filter(|problem| !matches!(problem, UseProblem::KeepUnmet(_)) || !std::mem::replace(&mut active.warned_keep, true)) {
                    warnings.write(warn(problem));
                }
                let kept = (corrected.rotation != hand.rotation).then_some((corrected, blend));
                // The carrying hand in the world: toward a put-down's destination by `release`, else easing off the
                // grip it reached for (the hand that holds the prop at its start pose). A use that attaches at its
                // start (a prop already in the hand) reached for nothing: no ease-out, the hand never pinned.
                let place = active.place.zip(timeline.time_of(MARK_RELEASE)).map(|(place, at)| (compose(&place, &inverse(&offset)), reach_weight(now, at, reach_s)));
                let reach = place.filter(|(_, w)| *w > 0.0).or_else(|| {
                    let grasp = grasp_time(timeline, main == LEFT, false);
                    let w = 1.0 - reach_weight(now, grasp + reach_s, reach_s);
                    (grasp > 0.0 && w > 0.0).then(|| (compose(&active.start, &inverse(&offset)), w))
                });
                ik[main] = match (kept, reach) {
                    (Some((k, kw)), Some((r, rw))) => Some((lerp_frame(&k, &r, rw), kw.max(rw))),
                    (k, r) => r.or(k),
                };
                fixed[main] = reach.is_some();
                fixed_reach[main] = reach;
                // The hand's velocity (a drop throws with it).
                if dt > 0.0
                    && let Some(last) = active.last_hand
                {
                    active.hand_velocity = (hand.translation - last) / dt;
                }
                active.last_hand = Some(hand.translation);
                (compose(&corrected, &offset), PropPlacement::InHand { side: main, offset })
            }
            (_, PropMotion::BeforeBody { point, at }) => {
                let on = frame.points.get(point).and_then(|(b, t)| Some(compose(&bone(b)?, &Frame { translation: *t, rotation: Quat::IDENTITY }).translation));
                let (Some(on), Some(body)) = (on, bones.1) else {
                    warnings.write(warn(UseProblem::NoBone(point.clone())));
                    end(&mut commands, &mut ended, holder, &active, UseOutcome::Released, active.start);
                    continue;
                };
                let centre = Frame { translation: on + body.rotation * (at.translation * body.scale), rotation: (body.rotation * at.rotation).normalize() };
                let about = Frame { translation: -bounds.centre(), rotation: Quat::IDENTITY };
                let (turned, unmet) = keep_turned(&rules, centre, &about);
                if let Some(problem) = unmet.filter(|problem| !matches!(problem, UseProblem::KeepUnmet(_)) || !std::mem::replace(&mut active.warned_keep, true)) {
                    warnings.write(warn(problem));
                }
                // Taken from where it lies, as a prop in the hand is.
                (lerp_frame(&active.start, &compose(&turned, &about), blend), PropPlacement::OnBody)
            }
            (_, motion) => {
                let progress = track_progress(timeline, now);
                let share = match (motion, active.travel) {
                    (PropMotion::Slide { distance, .. }, Some(travel)) if distance.abs() > f32::EPSILON => (travel / distance.abs()).clamp(0.0, 1.0),
                    _ => 1.0,
                };
                (compose(&active.start, &track_offset(motion, class, &bounds, progress * share)), PropPlacement::Track)
            }
        };
        if let Ok(mut prop) = props.get_mut(active.prop) {
            *prop = UseProp { holder, world, placement };
        }
        // The hands: every hand not carrying reaches its grip on the prop by its grasp moment (the carrying hand
        // too, before attach) and stays on it; finger poses close with the reach.
        let mut pose: [Option<(String, f32)>; 2] = [None, None];
        for g in &u.grips {
            let side = hand_side(g.hand, main);
            let on = if before && untimed_run {
                // No clip to reach with: the hands rise with the time held.
                reach_weight(active.run.held_s, reach_s, reach_s)
            } else {
                reach_weight(now, grasp_time(timeline, side == LEFT, track), reach_s)
            };
            let carrying = matches!(placement, PropPlacement::InHand { side: s, .. } if s == side);
            if !carrying && on > 0.0 {
                ik[side] = Some((hand_on_grip(&world, &palm_obj(g), &frame.palm[side]), on));
                fixed[side] = matches!(placement, PropPlacement::Rest | PropPlacement::Track);
            }
            pose[side] = g.pose.clone().map(|name| (name, g.curl * on));
        }
        *hands = UseHands { ik, pose, fixed, reach: fixed_reach };
        if edges.released {
            let placed = matches!(placement, PropPlacement::InHand { .. }) && active.place.is_some();
            let (outcome, world) = match active.place.filter(|_| placed) {
                Some(place) => (UseOutcome::Placed, place),
                None => (UseOutcome::Released, world),
            };
            if let Some(then) = &u.then {
                next.write(UseNext { holder, prop: active.prop, then: then.clone() });
            }
            end(&mut commands, &mut ended, holder, &active, outcome, world);
        }
    }
}
