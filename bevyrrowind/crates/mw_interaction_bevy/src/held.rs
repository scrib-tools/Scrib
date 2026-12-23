//! The player's holder link (IN35; superfargoth `interaction-carry.md` "One link, two presentations",
//! `interaction-object-use.md`): what the player holds.
//!
//! - **Grab.** When the player body's carrier picks something up, [`link`] finds its item (the pivot whose body
//!   it holds), resolves its prop class through the data layers' bindings (`sf.interact.bind` → a layer's
//!   `prop_class`) and puts a [`HeldProp`] on the body: the class's `<class>.carry` use gives its carry gates
//!   (`mw_walkers_bevy` `carry_commands` applies them). One thing held: the carrier refuses a second grab.
//! - **Presentation (owner 2026-12-03, grip lab).** The player carries in front of the character on the physics
//!   spring, in first and third person, and throws from there: no use runs and nothing rides the player's hand.
//!   NPCs hold in their hands (`mw_walkers_bevy::npc_hold`, the carry use on the shared host).
//! - **Ends.** The carrier lets go (put down, thrown, broke, lost, handed over): the link goes.

use bevy_ecs::prelude::*;
use bevy_log::prelude::*;
use mw_game_core::player::PlayerBody;
use mw_player_bevy::held::{HeldPresent, held_prop};
use sf_interaction_bevy::{Furniture, FurniturePivot, HeldProp, InteractionData, ObjectUseData};
use sf_physics_bevy::{Holder, ItemBase, ItemPivot, Physics, PhysicsStreaming};
use sf_records::RecordId;

type LinkBody<'a> = (Entity, &'a Holder, Option<&'a HeldProp>, Option<&'a HeldPresent>);

/// Grab → link, let-go → no link (module docs).
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
pub(crate) fn link(
    mut commands: Commands,
    defs: Option<Res<InteractionData>>,
    uses: Res<ObjectUseData>,
    physics: Option<Res<Physics>>,
    streaming: Option<Res<PhysicsStreaming>>,
    bodies: Query<LinkBody, With<PlayerBody>>,
    items: Query<(Entity, &ItemPivot, Option<&ItemBase>)>,
    (furniture, pieces): (Option<Res<Furniture>>, Query<(Entity, &FurniturePivot)>),
) {
    let Some(physics) = physics else { return };
    let table = uses.table();
    for (e, holder, held, present) in &bodies {
        match holder.carrier.held() {
            None if held.is_some() || present.is_some() => {
                commands.entity(e).remove::<(HeldProp, HeldPresent)>();
            }
            Some(body) if present.is_none() => {
                let ws = physics.worlds.active();
                let item = ws.zip(streaming.as_deref()).and_then(|(ws, s)| {
                    items.iter().find(|(_, p, _)| &p.worldspace == ws && s.body(ws, p.id) == Some(body))
                });
                // A piece of furniture (`crate::furniture_carry`): its placement's record gives the class.
                let piece = ws.zip(streaming.as_deref()).zip(furniture.as_deref()).and_then(|((ws, s), f)| {
                    let (e, p) = pieces.iter().find(|(_, p)| &p.worldspace == ws && s.body(ws, p.id) == Some(body))?;
                    let of = &f.get(p.id)?.placement;
                    Some((e, ItemBase { base: of.base.clone(), model: of.model.as_ref().map(|m| m.as_str().to_owned()) }))
                });
                let found = item.map(|(e, _, base)| (e, base)).or_else(|| piece.as_ref().map(|(e, base)| (*e, Some(base))));
                // A carried body that is no placement: held, with no class and no gates.
                let Some((prop, base)) = found else {
                    commands.entity(e).insert(HeldPresent::default());
                    continue;
                };
                let held = held_prop(prop, base, defs.as_deref(), table);
                info!("held prop: {} (class {:?})", base.map_or("?", |b| b.base.id.as_str()), held.class.as_ref().map(RecordId::as_str));
                commands.entity(e).insert((held, HeldPresent::default()));
            }
            _ => {}
        }
    }
}
