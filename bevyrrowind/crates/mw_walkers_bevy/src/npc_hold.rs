//! NPC held props (IN9; superfargoth `interaction-carry.md` "NPC", `interaction-object-use.md`): a walker picks up
//! a loose item for a use and holds it in its hands, through the player's one link and the shared host
//! ([`crate::held_host`]).
//!
//! - **Ask.** [`HoldProp`] `{ holder, prop }` (a plan's `Pick`, AI31; a script): the walker gets a physics
//!   `Holder` on first use (limits from the pack's default Strength until NPC attributes reach physics), then
//!   its carrier grabs the item's body directly (`CarryInput::GrabBody`, no pick ray): one link, as the player's.
//! - **Link.** The carried item gets a `HeldProp` (class from the data layers' bindings, gates from its
//!   `<class>.carry` use) and its carry use starts at once: an NPC is always drawn in third person, so the prop
//!   rides its hand (kinematic on the hand pose, `held_host::place`), never the spring. An NPC holds only *for a
//!   use*: an item whose class has no carry use, or too heavy to carry (a drag), is let go at once with a
//!   warning (dragging furniture is IN6's).
//! - **Ends.** [`LetGo`] `{ holder }` (a plan's `Place`, AI31) puts it down where it is; a use ending on its own
//!   (a stagger's `on_interrupt`) releases it (`held_host::ends`); the link goes with the grab.
//! - Carry gates on walker locomotion (`speed_mul` on the errand's walk) are AI31's (ai.md "Errands").

use bevy_ecs::prelude::*;
use bevy_log::prelude::*;
use sf_interaction_bevy::{ActiveUse, HeldProp, InteractionData, ObjectUseData, ObjectUser, StartUse, StopUse};
use sf_physics_bevy::sf_physics::GrabMode;
use sf_physics_bevy::{CarryInput, HeldAttach, Holder, ItemBase, ItemPivot, Physics, PhysicsStreaming};

use crate::held_host::{HeldPresent, carry_use, held_prop, start_use};
use crate::walkers::Walker;

/// A walker picks up `prop` (an item pivot entity) for its carry use (module docs).
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct HoldProp {
    pub holder: Entity,
    pub prop: Entity,
}

/// A walker puts down what it holds, where it is (module docs).
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct LetGo {
    pub holder: Entity,
}

/// A hold waiting for the walker's carrier (its first views are recorded the frame it is inserted).
#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct PendingHold {
    prop: Entity,
}

/// Asks in: a carrier for the walker, then the grab of the item's body (module docs, "Ask").
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
pub(crate) fn hold(
    mut commands: Commands,
    mut asks: MessageReader<HoldProp>,
    mut lets: MessageReader<LetGo>,
    walkers: Query<(Option<&Holder>, Option<&PendingHold>), With<Walker>>,
    pending: Query<(Entity, &PendingHold, &Holder)>,
    pivots: Query<&ItemPivot>,
    physics: Option<Res<Physics>>,
    streaming: Option<Res<PhysicsStreaming>>,
    mut carry: MessageWriter<CarryInput>,
) {
    for (e, p, holder) in &pending {
        commands.entity(e).remove::<PendingHold>();
        if holder.carrier.held().is_some() {
            continue;
        }
        let ws = physics.as_deref().and_then(|ph| ph.worlds.active());
        let body = pivots.get(p.prop).ok().zip(ws).zip(streaming.as_deref()).and_then(|((pivot, ws), s)| s.body(ws, pivot.id));
        if let Some(body) = body {
            carry.write(CarryInput::GrabBody { holder: e, body });
        } else {
            warn!("npc hold: {:?} is no item with a body in the active world", p.prop);
        }
    }
    for ask in asks.read() {
        let Ok((holder, waiting)) = walkers.get(ask.holder) else {
            warn!("npc hold: {:?} is not a walker", ask.holder);
            continue;
        };
        if holder.is_some_and(|h| h.carrier.held().is_some()) || waiting.is_some() {
            warn!("npc hold: {:?} already holds something (one at a time)", ask.holder);
            continue;
        }
        let mut c = commands.entity(ask.holder);
        if holder.is_none() {
            c.insert(Holder::new(mw_physics::holder_limits(mw_physics::DEFAULT_STRENGTH)));
        }
        c.insert(PendingHold { prop: ask.prop });
    }
    for l in lets.read() {
        carry.write(CarryInput::Drop(l.holder));
    }
}

type LinkBody<'a> = (Entity, &'a Holder, Option<&'a HeldProp>, Option<&'a HeldPresent>, Has<ActiveUse>, Has<ObjectUser>);

/// Grab → link and use; let-go → the link goes (module docs, "Link").
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
pub(crate) fn link(
    mut commands: Commands,
    defs: Option<Res<InteractionData>>,
    uses: Res<ObjectUseData>,
    physics: Option<Res<Physics>>,
    streaming: Option<Res<PhysicsStreaming>>,
    bodies: Query<LinkBody, With<Walker>>,
    items: Query<(Entity, &ItemPivot, Option<&ItemBase>)>,
    mut starts: MessageWriter<StartUse>,
    mut stops: MessageWriter<StopUse>,
    mut carry: MessageWriter<CarryInput>,
) {
    let Some(physics) = physics else { return };
    let table = uses.table();
    for (e, holder, held, present, in_use, is_user) in &bodies {
        match (holder.carrier.held(), held) {
            (None, _) if held.is_none() && present.is_none() => {}
            (None, _) => {
                if present.is_some_and(|p| p.use_started) || in_use {
                    stops.write(StopUse { holder: e });
                }
                commands.entity(e).remove::<(HeldProp, HeldPresent)>().insert(HeldAttach(None));
            }
            (Some(_), _) if present.is_some_and(|p| p.use_started) => {}
            (Some(body), _) => {
                let ws = physics.worlds.active();
                let item = ws.zip(streaming.as_deref()).and_then(|(ws, s)| {
                    items.iter().find(|(_, p, _)| &p.worldspace == ws && s.body(ws, p.id) == Some(body))
                });
                let held = item.map(|(prop, _, base)| held_prop(prop, base, defs.as_deref(), table));
                let use_id = held.as_ref().and_then(|h| carry_use(table, h));
                let carried = holder.carrier.mode() == Some(GrabMode::Carry);
                let (Some(held), Some(use_id), true) = (held, use_id, carried) else {
                    warn!("npc hold: {e:?} let go of {body:?}: no item with a carry use, or too heavy to carry (NPCs hold for a use)");
                    carry.write(CarryInput::Drop(e));
                    commands.entity(e).insert(HeldPresent::default());
                    continue;
                };
                let Some(w) = ws.and_then(|ws| physics.worlds.get(ws)) else { continue };
                info!("npc hold: {e:?} holds {:?} for {}", held.prop, use_id.as_str());
                if start_use(&mut commands, &mut starts, e, &held, use_id, w, body, is_user) {
                    commands.entity(e).insert(held);
                }
            }
        }
    }
}
