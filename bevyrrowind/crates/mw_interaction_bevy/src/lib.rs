//! The game's wiring of the interaction shell (`bevyrrowind/docs/specs/interaction-adapter.md`,
//! slice `IN32c1`; superfargoth `docs/specs/interaction.md` "Activation contract"). The logic is
//! in `mw_interaction` (defs, activation rows) and `sf_interaction(_bevy)` (index, claims, focus,
//! activation, seats); this crate connects them to the streamed world, the player and its input.
//!
//! - **Defs** ([`FurnitureDefs`]): the baked `mw.interact.defs` product (`mw_bake::interact`, `IN32b2`),
//!   base `RecordId` → def, read once at startup ([`load_defs`]). A missing or undecodable product
//!   logs one warning and gives no defs: the game runs as before (nothing indexed, every target
//!   def-less).
//! - **Index** ([`index`]): a placement-spawner hook on the census classes (statics, activators,
//!   containers) writes `IndexChange::Insert` (the def, the placement's world frame, the cell entity
//!   as owner) when a placement with a def enters R0, and `IndexChange::Remove` (`OwnerUnloaded`)
//!   when it leaves (also on a discard). `mw.rules.interaction.sit` off (Classic) indexes no
//!   furniture; flipping it live removes or re-inserts the resident furniture.
//! - **Doors** ([`door`]): a hook on the Door class spawns a swing door's (not a travel-door exit)
//!   visuals under a `DoorPivot` (at its rest state while outside R0) and, in R0, indexes it
//!   with `mw_interaction::door_def`, lists its body as kinematic and restores its saved rest
//!   state (`DoorRest`); the shell's `Doors`
//!   registers and swings it, and each toggle writes its rest state to the placement overlay
//!   (owner `door`). Log: `interact: N swing doors indexed in <worldspace> cell (x, y, z)`.
//! - **Door bodies** (the shell's `door_body`; [`door`] lists each resident swing door in its
//!   `DoorBodies`): each swing step of the shell (`DoorMoved`) moves the door's kinematic body to the leaf (a restored rest teleports it, also for a body inserted later),
//!   a step whose leaf would overlap a character's capsule is held (the door pauses in their path),
//!   and the `DoorPivot` follows the body's interpolated pose each frame (the shell's leaf
//!   without physics).
//! - **Player user** ([`input`]): the player body gets an `InteractionUser` (`PLAYER`, the live
//!   `interact.claim.priority_player`, no tags), so the seat default (`IN2b2`) seats it.
//! - **Focus**: the focus ray's raw first hit (`mw_player_bevy::Focus::hit`) is the player's one
//!   `FocusCandidates` per fixed tick (score from distance; none: empty). A target with a def
//!   prompts the verb its focus offers, from the furniture rows (`mw_interaction::activation::ROWS`:
//!   "Sit", "Lie down", "Lean", a static bed's "Sleep"); every other target keeps `activatable`'s
//!   name and verb, and so does a def'd census container or activator whose best verb is its class's own (the baked
//!   slotless class verb, `IN32c0`: "Open", "Use"; its pose verbs follow in the hold list), with
//!   that verb's own row prompt when `activatable`'s is another (an open swing door's `close`:
//!   "Close", `IN33c2c`).
//! - **Activation** (`IN47c2`, [`input`] module docs): the controls' interact keys are latched per
//!   frame and sent each fixed tick as the player's `InteractInput` (tap `E` = primary, hold = the
//!   verb list, `Q` = secondary, held to commit a Take of an owned object: [`commit_rules`]); the
//!   shell's gesture becomes one `ActivateCommand` (`FocusState::gesture_command`) between
//!   `InteractionSystems::Focus` and `::Activate`. `--activate N`'s automatic presses
//!   (`mw_player_bevy::UsePresses`, written by `mw_scripts_bevy`) still take the best verb
//!   ([`FocusState::command`]). Baked defs listing more than `interact.focus.list_warn_rows` verbs
//!   log once at startup.
//! - **Carry** ([`carry`], IN-CARRY-KEYS): a loose item's second verb is Carry (Q; E on an owned
//!   one), a grab into the body's hands, not an activation; while carrying, no focus, interact puts
//!   down, attack throws and guard puts down (`mw_walkers_bevy` `carry_commands`).
//! - **Lights** ([`light`], `IN19c`): a hook on the Light class spawns a fire light's visuals under
//!   a [`LightAnchor`] carrying its lit state (saved byte, else lit) and, in R0, indexes it with
//!   `mw_interaction::light_interactable` (slot disabled when `mw.rules.interaction.snuff` is off)
//!   and restores its saved state (`LightRest`); each `LightChanged` sets the anchor and writes
//!   the overlay byte (owner `light`), and the anchor hides its point lights and darkens its glow
//!   surfaces while unlit. A snuff / relight prompts verb-only ("Snuff", "Relight"); a carryable
//!   light keeps "Take". The host inserts the records ([`light::insert_records`]).
//! - **Breakables** ([`breakable`], `IN38b1`): the breakable `CONT` and `MISC` records
//!   ([`BreakablesTable`], `mw_interaction::breakable::classify`; scripted and script-named ones
//!   refused) get their `destructible_def` on top of their furniture def (or a slotless def of their
//!   own) as they enter R0, so the shell's `Destructibles` registers them, and their saved state
//!   back (`DestructRest`); `DestructionRules` follow the live `mw.rules.interaction.break*`
//!   tunables ([`BreakSettings`]); each `DestructChanged` of a standing placement is saved to the
//!   overlay (owner `destruct`). Dev builds: `Delete` breaks the focused breakable. The host
//!   inserts the records ([`breakable::insert_records`]).
//! - **Rest** (`IN3a`): the shell's `RestRequested` (a static bed's approved `sleep`) is logged, the
//!   host's only consumer until a rest UI exists.
//! - **Noise** ([`noise`], `IN18c`): each shell `InteractionNoise` (door, break, impact, thrown
//!   landing) is reported to perception as one `sf_ai_bevy::NoiseEvent` (kinds from
//!   [`noise::KIND_BASE`], maker as source), heard on the next perception tick.
//! - **Materials** ([`material`], `IN41a2`): the furniture defs take their material from their base
//!   id once at load (`mw_interaction::material::classify`; a breakable's class wins), and the
//!   eight material defs (live `mw.interact.material.*` tunables) fill the shell's
//!   `InteractionMaterials` and register their impact noise kinds. The host calls
//!   [`material::add`] after [`add`].
//! - **Owners** ([`owner`], `IN14c2`): every owned CELL ref's change owner (its NPC's placement key,
//!   else its faction's tag) goes into the shell's `ChangeOwners` once at load, so the world changes
//!   of doors, lights and breaks carry it, also a break released after its cell unloaded. The host
//!   inserts the records ([`owner::insert_records`]).
//! - **Debris** ([`debris`], `IN1d2`): a break's debris set is cut once per base from the broken
//!   object's own bounds (its `LiveRoot` subtree's `Aabb`s in model space, else its index radius)
//!   into the shell's `DebrisSets`, and each spawned piece gets a box mesh, the object's surface (or
//!   its material's flat colour), its worldspace root as parent and that worldspace's content layer.
//!
//! - **Defs from data** ([`data`], `IN48c`): the furniture, door and light hooks resolve their code
//!   defs through the shell's `InteractionData` (`sf.interact.*` records over [`PackVocabulary`]),
//!   with the sit and snuff switches still winning; the host rebuilds it at load
//!   ([`data::insert_records`]) and on a dev record reload ([`data::rebuild`]), and each change
//!   re-indexes the residents whose def changed.
//! - **Links** ([`links`], `IN34`): a lever's use on another object: the names of the world's references, and the uses
//!   that wait for an object which is not loaded, in the overlay (owner `link`).
//! - **Reset** ([`reset`], `IN15b`): the world's `OverlayReset` follows the game clock and the
//!   `world.reset.*` tunables; door, light and damage states saved to the overlay are stamped
//!   (`State`, `Broken`), so a cell loading after their window brings them back as authored.
//!
//! Log lines: `interact: N furniture defs loaded (S slots)` at startup and
//! `interact: indexed M furniture placements in <worldspace> (x, y, z)` once per cell activation.
//!
//! [`FocusState::command`]: sf_interaction_bevy::FocusState::command

pub mod bash;
pub mod breakable;
pub mod carry;
pub mod data;
pub mod debris;
pub mod door;
pub mod furniture_carry;
pub mod held;
pub mod index;
pub mod input;
pub mod light;
pub mod ladder;
pub mod ride;
mod links;
pub mod material;
pub mod noise;
pub mod object_states;
pub mod owner;
mod report;
pub mod reset;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_data;
#[cfg(test)]
mod tests_door;
#[cfg(test)]
mod tests_bash;
#[cfg(test)]
mod tests_breakable;
#[cfg(test)]
mod tests_carry;
#[cfg(test)]
mod tests_debris;
#[cfg(test)]
mod tests_door_body;
#[cfg(test)]
mod tests_furniture;
#[cfg(test)]
mod tests_furniture_carry;
#[cfg(test)]
mod tests_furniture_cross;
#[cfg(test)]
mod tests_motion;
#[cfg(test)]
mod tests_held;
#[cfg(test)]
mod tests_hearing_reach;
#[cfg(test)]
mod tests_idle;
#[cfg(test)]
mod tests_input;
#[cfg(test)]
mod tests_light;
#[cfg(test)]
mod tests_material;
#[cfg(test)]
mod tests_noise;
#[cfg(test)]
mod tests_owner;
#[cfg(test)]
mod tests_object_use;
#[cfg(test)]
mod tests_reach;

use std::collections::BTreeMap;
use std::sync::Arc;

use bevy_app::{App, FixedUpdate, PostStartup, RunFixedMainLoop, RunFixedMainLoopSystems, Update};
use bevy_ecs::prelude::*;
use bevy_log::{info, warn};
use mw_bake::interact::{INTERACT_DEFS, SUBJECT, decode_interact_defs};
use mw_game_core::player::FocusUpdate;
use mw_player_bevy::{Focus, UsePresses};
use sf_bake::{Manifest, Store};
use sf_interaction::InteractableDef;
use sf_interaction_bevy::{
    FurnitureRested, PendingUses,
    DestroySystems, DoorSystems, InteractionCommits, InteractionDataChanged, InteractionPlugin, InteractionSystems, LightSystems,
};
use sf_physics_bevy::PhysicsSystems;
use sf_records::RecordId;
use sf_tunables_bevy::{TunablesAppExt, tunable_changed};

pub use bash::{BashSwitch, OrganicContainers};
pub use breakable::{BreakSettings, BreakablesTable};
pub use data::PackVocabulary;
pub use debris::{DebrisLooks, DebrisSettings};
pub use door::{DoorHook, SwingDoor, SwingDoors, TravelDoors};
pub use index::{Extent, ResidentFurniture, SitSwitch};
pub use sf_player_bevy::{ButtonEdges, InteractButtons, InteractLatch, InteractListOpen};
pub use input::{PLAYER_USER, commit_rules, furniture_prompt, long_lists};
pub use noise::InteractionNoiseKinds;
pub use light::{LightAnchor, LightAnchors, LightFactsTable, LightHook, ResidentLights, SnuffSwitch};

/// The world is left for good (the main menu, a new game): nothing unloads its objects one by one, so what the shell and
/// this adapter keep of them is dropped at once ([`sf_interaction_bevy::forget_world`]).
pub fn forget_world(world: &mut World) {
    sf_interaction_bevy::forget_world(world);
    object_states::forget_restored(world);
    index::forget(world);
    light::forget(world);
    door::forget(world);
    furniture_carry::forget(world);
}

/// The baked furniture defs, by base record.
#[derive(Resource, Clone, Debug, Default)]
pub struct FurnitureDefs(pub BTreeMap<RecordId, Arc<InteractableDef>>);

impl FurnitureDefs {
    #[must_use]
    pub fn get(&self, base: &RecordId) -> Option<&Arc<InteractableDef>> {
        self.0.get(base)
    }
}

/// The `mw.interact.defs` product from the bake cache; no defs (one warning) when it is missing
/// or does not decode (a bake older than the product's format).
#[must_use]
pub fn load_defs(store: &Store, manifest: &Manifest) -> FurnitureDefs {
    let Some(digest) = manifest.get(INTERACT_DEFS, SUBJECT) else {
        warn!("interact: no {INTERACT_DEFS} product (run `bevyrrowind bake`): furniture offers no verbs");
        return FurnitureDefs::default();
    };
    let decoded = store.get(&digest).map_err(|e| e.to_string()).and_then(|b| decode_interact_defs(&b).map_err(|e| e.to_string()));
    match decoded {
        Ok(product) => {
            let slots: usize = product.defs.iter().map(|d| d.slots.len()).sum();
            let defs: BTreeMap<RecordId, Arc<InteractableDef>> =
                product.defs.into_iter().map(|d| (d.id.clone(), Arc::new(d))).collect();
            info!("interact: {} furniture defs loaded ({slots} slots)", defs.len());
            FurnitureDefs(defs)
        }
        Err(e) => {
            warn!("interact: {INTERACT_DEFS} unreadable ({e}; re-run `bevyrrowind bake`): furniture offers no verbs");
            FurnitureDefs::default()
        }
    }
}

/// Adds the interaction shell to the game with the baked defs of `store` / `manifest`.
pub fn add(app: &mut App, store: &Store, manifest: &Manifest) {
    add_with_defs(app, load_defs(store, manifest));
}

/// What this frame's cells brought into the index, one line per cell and kind.
fn log_indexed(bash: Option<ResMut<bash::BashLog>>, furniture: ResMut<index::IndexLog>, doors: ResMut<door::SwingDoorLog>, lights: ResMut<light::LightLog>) {
    bash::log_indexed(bash);
    index::log_indexed(furniture);
    door::log_indexed(doors);
    light::log_indexed(lights);
}

/// Somebody's use waits for the gates (`ActivationSystems::Gates`).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn uses_wait(pending: Res<PendingUses>) -> bool {
    !pending.uses().is_empty()
}

/// Adds the interaction shell with `defs` (module docs). Needs `sf_script_bevy::ScriptsPlugin`
/// (the scripts answer every activation) and, for the player parts, `mw_player_bevy::add`.
pub fn add_with_defs(app: &mut App, defs: FurnitureDefs) {
    if !app.is_plugin_added::<InteractionPlugin>() {
        app.add_plugins(InteractionPlugin);
    }
    app.register_tunables(mw_interaction::TUNABLES);
    let sit = app.add_tunable(&mw_interaction::tunables::SIT).id();
    let snuff = app.add_tunable(&mw_interaction::tunables::SNUFF).id();
    let bash = app.add_tunable(&mw_interaction::tunables::BASH).id();
    app.insert_resource(BashSwitch(bash));
    breakable::bind_settings(app);
    app.add_systems(FixedUpdate, breakable::sync_rules.run_if(resource_changed::<BreakSettings>).before(DestroySystems::Damage))
        .add_systems(FixedUpdate, breakable::save_rest.after(DestroySystems::Damage));
    #[cfg(feature = "dev")]
    app.add_systems(Update, breakable::dev_break);
    app.insert_resource(defs)
        .insert_resource(PackVocabulary(mw_interaction::data::vocabulary()))
        .add_systems(Update, data::reinsert_changed.run_if(on_message::<InteractionDataChanged>))
        .insert_resource(SitSwitch(sit))
        .insert_resource(SnuffSwitch(snuff))
        .init_resource::<LightFactsTable>()
        .init_resource::<LightAnchors>()
        .init_resource::<ResidentLights>()
        .init_resource::<light::LightLog>()
        .init_resource::<light::DarkMaterials>()
        .add_observer(light::forget_anchor)
        .add_systems(PostStartup, light::hook_spawners)
        .add_systems(Update, light::sync_snuff.run_if(tunable_changed(snuff)))
        .add_systems(Update, (light::follow_changes, light::apply_anchors).chain().after(LightSystems))
        .init_resource::<ResidentFurniture>()
        .init_resource::<index::IndexLog>()
        .init_resource::<SwingDoors>()
        .init_resource::<door::SwingDoorLog>()
        .init_resource::<Focus>()
        .init_resource::<UsePresses>()
        .init_resource::<InteractButtons>()
        .init_resource::<InteractListOpen>()
        .init_resource::<InteractLatch>()
        .insert_resource(InteractionCommits(commit_rules()))
        .add_systems(PostStartup, input::lint_lists)
        .add_systems(RunFixedMainLoop, input::latch.in_set(RunFixedMainLoopSystems::BeforeFixedMainLoop))
        .add_systems(FixedUpdate, input::list_open.after(InteractionSystems::Focus))
        .add_systems(PostStartup, (index::hook_spawners, door::hook_spawners))
        .add_systems(FixedUpdate, index::follow_rested.after(sf_interaction_bevy::FurnitureSystems::Rest).run_if(on_message::<FurnitureRested>))
        .add_systems(Update, (index::sync_sit.run_if(tunable_changed(sit)), log_indexed, input::player_user))
        .add_message::<sf_physics_bevy::CarryInput>()
        .add_systems(Update, carry::hide_focus.in_set(FocusUpdate).after(mw_player_bevy::FocusRay).before(input::prompt))
        .add_systems(Update, input::prompt.in_set(FocusUpdate).after(mw_player_bevy::FocusRay))
        .add_systems(FixedUpdate, carry::put_down.before(input::candidates))
        .add_systems(
            Update,
            held::link
                .after(PhysicsSystems::Carry)
                .before(sf_interaction_bevy::ObjectUseSystems::Step),
        )
        .add_systems(FixedUpdate, input::candidates.after(InteractionSystems::Apply).before(InteractionSystems::Focus))
        .add_systems(FixedUpdate, input::commands.after(InteractionSystems::Focus).before(InteractionSystems::Activate))
        .add_systems(Update, door::save_rest.after(DoorSystems::Default))
        .add_systems(
            Update,
            report::log_reports.after(sf_interaction_bevy::SeatSystems::Request).after(sf_interaction_bevy::RestSystems),
        );
    noise::add(app);
    furniture_carry::add(app);
    object_states::add(app);
    links::add(app);
    ladder::add(app);
    ride::add(app);
    debris::add(app);
    reset::add(app);
}
