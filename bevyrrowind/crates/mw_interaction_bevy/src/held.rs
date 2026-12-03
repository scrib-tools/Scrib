//! The player's holder link (IN35; superfargoth `interaction-carry.md` "One link, two presentations",
//! `interaction-object-use.md`): what the player holds, and how it is shown.
//!
//! - **Grab.** When the player body's carrier picks something up, [`link`] finds its item (the pivot whose body
//!   it holds), resolves its prop class through the data layers' bindings (`sf.interact.bind` → a layer's
//!   `prop_class`) and puts a [`HeldProp`] on the body: the class's `<class>.carry` use gives its carry gates
//!   (`mw_walkers_bevy` `carry_commands` applies them). One thing held: the carrier refuses a second grab.
//! - **Presentation.** Third person and a carried (not dragged) prop of a class with a carry use: the use runs
//!   (`StartUse <class>.carry` with the use's inputs, `mw_player_bevy::held` feeds and draws it), so the prop
//!   rides the hand for its use (a cup upright, a chair by its backrest). First person, a drag, or no carry use:
//!   the physics spring. A camera switch stops or starts the use; the link (the carrier's grab and the
//!   `HeldProp`) stays.
//! - **Ends.** The carrier lets go (put down, thrown, broke, lost): the link and any use go. The use ends on its
//!   own (an interruption's `on_interrupt`, the clip's `release`): the carrier releases the prop with the use's
//!   velocity (dropped with the hand's velocity × `interact.use.drop_velocity_mul`, released at rest). `stow`
//!   is not built for carried props: they drop.
//! - Every holder's [`UseWarning`] is logged here (the shell does not log).

use bevy_ecs::prelude::*;
use bevy_log::prelude::*;
use bevy_math::Vec3;
use mw_game_core::player::PlayerBody;
use mw_player_bevy::combat::PlayerView;
use mw_player_bevy::held::{HUMANOID_FAMILY, HeldHost, UseSpace};
use sf_interaction::data::ObjectFacts;
use sf_interaction::object_use::{Bounds, ObjectUseTable};
use sf_interaction::{Frame, TagId};
use sf_interaction_bevy::{
    ActiveUse, CARRY_USE, HeldProp, HolderBones, InteractionData, ObjectUseData, ObjectUser, StartUse, StopUse, UseClock, UseEnded,
    UseOutcome, UseWarning,
};
use sf_physics_bevy::sf_physics::GrabMode;
use sf_physics_bevy::{CarryInput, HeldAttach, Holder, ItemBase, ItemPivot, Physics, PhysicsStreaming};
use sf_records::RecordId;
use smallvec::SmallVec;

/// The link's presentation state on the player body (present from the grab to the let-go; a carried body that
/// is no item placement has it without a [`HeldProp`]: spring only).
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HeldPresent {
    /// A carry use was asked for (its `ActiveUse` appears after the runtime's next step).
    pub use_started: bool,
}

/// The facts of an item for the data layers (as `crate::data::facts` for a placement).
fn item_facts(base: &ItemBase) -> ObjectFacts {
    ObjectFacts { record: base.base.id.clone(), model: base.model.clone(), class: TagId::of(&base.base.kind.to_ascii_lowercase()) }
}

/// The carry use of `class`, if the table has one.
fn carry_use(table: &ObjectUseTable, class: Option<&RecordId>) -> Option<RecordId> {
    class.and_then(|c| table.use_of(c, CARRY_USE)).map(|u| u.id.clone())
}

type LinkBody<'a> = (Entity, &'a Holder, Option<&'a HeldProp>, Option<&'a HeldPresent>, Has<ActiveUse>, Has<ObjectUser>);

/// Grab → link, presentation per view, ends (module docs).
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
pub(crate) fn link(
    mut commands: Commands,
    view: Option<Res<PlayerView>>,
    defs: Option<Res<InteractionData>>,
    uses: Res<ObjectUseData>,
    physics: Option<Res<Physics>>,
    streaming: Option<Res<PhysicsStreaming>>,
    bodies: Query<LinkBody, With<PlayerBody>>,
    items: Query<(Entity, &ItemPivot, Option<&ItemBase>)>,
    mut starts: MessageWriter<StartUse>,
    mut stops: MessageWriter<StopUse>,
) {
    let Some(physics) = physics else { return };
    let first_person = view.is_some_and(|v| v.first_person);
    let table = uses.table();
    for (e, holder, held, present, in_use, is_user) in &bodies {
        let carried = holder.carrier.held();
        match (carried, held) {
            (None, _) if held.is_none() && present.is_none() => {}
            (None, _) => {
                // Let go: the link and any use go.
                if present.is_some_and(|p| p.use_started) || in_use {
                    stops.write(StopUse { holder: e });
                }
                commands.entity(e).remove::<(HeldProp, HeldPresent)>().insert(HeldAttach(None));
            }
            (Some(_), None) if present.is_some() => {}
            (Some(body), None) => {
                let ws = physics.worlds.active();
                let item = ws.zip(streaming.as_deref()).and_then(|(ws, s)| {
                    items.iter().find(|(_, p, _)| &p.worldspace == ws && s.body(ws, p.id) == Some(body))
                });
                let Some((prop, _, base)) = item else {
                    warn!("held prop: the carried body is no item placement (no use, spring only)");
                    commands.entity(e).insert(HeldPresent::default());
                    continue;
                };
                let class = base.zip(defs.as_deref()).and_then(|(b, d)| d.prop_class(&item_facts(b)).cloned());
                let gates = class.as_ref().and_then(|c| table.use_of(c, CARRY_USE)).map(|u| u.gates).unwrap_or_default();
                info!("held prop: {} (class {:?})", base.map_or("?", |b| b.base.id.as_str()), class.as_ref().map(RecordId::as_str));
                commands.entity(e).insert((HeldProp { prop, class, gates }, HeldPresent::default()));
            }
            (Some(body), Some(held)) => {
                let started = present.is_some_and(|p| p.use_started);
                let use_id = carry_use(table, held.class.as_ref());
                let want = !first_person && holder.carrier.mode() == Some(GrabMode::Carry) && use_id.is_some();
                if want && !started {
                    let Some(w) = physics.worlds.active().and_then(|ws| physics.worlds.get(ws)) else { continue };
                    let (Some(pose), Some((min, max))) = (w.pose(body), w.local_bounds(body)) else { continue };
                    let space = UseSpace::new(pose.pos);
                    let prop_world = Frame { translation: Vec3::ZERO, rotation: pose.rotation };
                    let mut c = commands.entity(e);
                    c.insert((space, HolderBones::default(), UseClock::default(), HeldPresent { use_started: true }));
                    c.insert_if_new(HeldHost::default());
                    if !is_user {
                        c.insert(ObjectUser { skeleton: HUMANOID_FAMILY.into(), right_handed: true, tags: SmallVec::new() });
                    }
                    starts.write(StartUse { holder: e, prop: held.prop, use_id: use_id.expect("wanted"), prop_world, bounds: Bounds { min, max } });
                } else if !want && started {
                    stops.write(StopUse { holder: e });
                    commands.entity(e).insert((HeldPresent { use_started: false }, HeldAttach(None)));
                }
            }
        }
    }
}

/// A use that ended on its own lets go of the carried prop (module docs, "Ends"); every holder's warnings are
/// logged.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn ends(
    mut commands: Commands,
    mut ended: MessageReader<UseEnded>,
    mut warnings: MessageReader<UseWarning>,
    bodies: Query<&Holder, With<HeldProp>>,
    mut carry: MessageWriter<CarryInput>,
) {
    for w in warnings.read() {
        warn!("object use {} on {:?}: {:?}", w.use_id.as_str(), w.holder, w.problem);
    }
    for end in ended.read() {
        let Ok(holder) = bodies.get(end.holder) else { continue };
        let velocity = match end.outcome {
            UseOutcome::Stopped => continue,
            UseOutcome::Dropped { velocity } => velocity,
            UseOutcome::Released => Vec3::ZERO,
            UseOutcome::Stowed => {
                info!("held prop: stow is not built for carried props; dropped");
                Vec3::ZERO
            }
        };
        if holder.carrier.held().is_some() {
            carry.write(CarryInput::Release { holder: end.holder, velocity });
        }
        commands.entity(end.holder).insert((HeldPresent { use_started: false }, HeldAttach(None)));
    }
}
