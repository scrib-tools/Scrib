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
//! - The use's own end and the warnings: `mw_walkers_bevy::held_host::ends` (shared with NPCs).

use bevy_ecs::prelude::*;
use bevy_log::prelude::*;
use mw_game_core::player::PlayerBody;
use mw_player_bevy::combat::PlayerView;
use mw_player_bevy::held::{HeldPresent, carry_use, held_prop, start_use};
use sf_interaction_bevy::{ActiveUse, HeldProp, InteractionData, ObjectUseData, ObjectUser, StartUse, StopUse};
use sf_physics_bevy::sf_physics::GrabMode;
use sf_physics_bevy::{HeldAttach, Holder, ItemBase, ItemPivot, Physics, PhysicsStreaming};
use sf_records::RecordId;

type LinkBody<'a> = (Entity, &'a Holder, Option<&'a HeldProp>, Option<&'a HeldPresent>, Has<ActiveUse>, Has<ObjectUser>);

/// Grab → link, presentation per view, let-go (module docs; a use's own end: `held_host::ends`).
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
        match (holder.carrier.held(), held) {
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
                let held = held_prop(prop, base, defs.as_deref(), table);
                info!("held prop: {} (class {:?})", base.map_or("?", |b| b.base.id.as_str()), held.class.as_ref().map(RecordId::as_str));
                commands.entity(e).insert((held, HeldPresent::default()));
            }
            (Some(body), Some(held)) => {
                let started = present.is_some_and(|p| p.use_started);
                let use_id = carry_use(table, held);
                let want = !first_person && holder.carrier.mode() == Some(GrabMode::Carry) && use_id.is_some();
                if want && !started {
                    let Some(w) = physics.worlds.active().and_then(|ws| physics.worlds.get(ws)) else { continue };
                    start_use(&mut commands, &mut starts, e, held, use_id.expect("wanted"), w, body, is_user);
                } else if !want && started {
                    stops.write(StopUse { holder: e });
                    commands.entity(e).insert((HeldPresent { use_started: false }, HeldAttach(None)));
                }
            }
        }
    }
}
