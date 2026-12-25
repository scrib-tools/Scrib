//! Working a ship by hand (`docs/specs/ships.md` "Crew"): its stations are things one uses, and whoever holds one moves its
//! controls with the stick.
//!
//! - The host puts [`Stations`] on a ship's entity. Each fixed tick, before the interaction's own step, a station the index does not
//!   have is put into it (at the start, after the data or the world changed), and one that has moved with the hull is moved. The
//!   interaction steps before the physics (doors move bodies), so a station is where the last step left the hull.
//! - Taking a station is a held use (`sf_interaction_bevy::held`): the outcome of its record's verb is `held` and its `until` has no
//!   `Move`, so that the stick is free for the station. Another verb of the record takes the state away again.
//! - While it lasts, the user's stick goes to [`sf_ship::Station::work`] and no longer to their feet. Someone who was carried out of
//!   reach lets go.
//!
//! [`Helm::controls`] stay where they were left. With [`Hands::wheel_only`] whoever holds the wheel also says go and stop
//! ([`ShipDef::steer_alone`]), and a ship whose wheel nobody holds stops, so that it does not leave behind who fell off. Without a ship that has stations nothing runs.

use std::collections::BTreeMap;
use std::sync::Arc;

use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::prelude::*;
use glam::{Vec2, Vec3};
use log::warn;
use sf_action_bevy::{ActionBody, ActionCharacter, ActionSystems};
use sf_coords::{WorldPos, WorldTransform};
use sf_interaction_bevy::held::HeldUses;
use sf_interaction_bevy::rules::InteractionObjectStates;
use sf_interaction_bevy::sf_interaction::data::ObjectFacts;
use sf_interaction_bevy::sf_interaction::{Frame, InvalidReason, TagId};
use sf_interaction_bevy::{IndexChange, InteractionData, InteractionDefs, InteractionFrames, InteractionSystems, InteractionUser, Resolved};
use sf_physics_bevy::{Physics, PhysicsBody};
use sf_records::RecordId;
use sf_ship::{Control, ShipDef};
use sf_world::PlacementId;

use crate::{Hands, Helm, Ship};

/// Further than this from a station's box, level, nobody holds it any more, m.
const REACH: f32 = 2.5; // tunables: const (a guard for whoever was thrown off it, beyond any reach a use begins at)

/// The stations of the ship on this entity, in the order of its file, as the interaction knows them.
#[derive(Component, Clone, Debug)]
pub struct Stations {
    pub placements: Vec<PlacementId>,
    /// Where the index has each, and the data it was put there by.
    put: Vec<Option<(u64, Frame)>>,
}

impl Stations {
    /// `ship`: its name, unique in the world and the same in every run.
    #[must_use]
    pub fn of(def: &ShipDef, ship: &str) -> Self {
        let placements: Vec<_> = def.stations.iter().map(|s| PlacementId::from_key("ship", format!("{ship}/{}", s.name).as_bytes())).collect();
        Self { put: vec![None; placements.len()], placements }
    }
}

/// Needs `InteractionPlugin`, the action layer and [`crate::ShipPlugin`].
pub struct CrewPlugin;

impl Plugin for CrewPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(gone)
            .add_systems(FixedUpdate, berth.before(InteractionSystems::Apply).run_if(any_with_component::<Stations>))
            .add_systems(
                FixedUpdate,
                work.in_set(ActionSystems::Command)
                    .after(InteractionSystems::Apply)
                    .run_if(any_with_component::<Stations>)
                    .run_if(|holds: Res<HeldUses>, hands: Res<Hands>| hands.wheel_only || holds.iter().next().is_some()),
            );
    }
}

/// The frame a ship's place `at` has in the world.
fn frame(pose: &WorldTransform, at: Vec3) -> Frame {
    Frame { translation: WorldPos::ORIGIN.delta_f32(pose.pos) + pose.rotation * at, rotation: pose.rotation }
}

/// Every station is in the index, where its ship is now.
fn berth(
    mut ships: Query<(Entity, &Ship, &PhysicsBody, &mut Stations)>,
    physics: Res<Physics>,
    defs: Res<InteractionDefs>,
    mut data: ResMut<InteractionData>,
    mut frames: ResMut<InteractionFrames>,
    mut index: MessageWriter<IndexChange>,
) {
    let generation = data.generation();
    for (owner, ship, body, mut stations) in &mut ships {
        let Some(pose) = physics.world(&body.worldspace).and_then(|w| w.pose(body.id)) else { continue };
        let stations = &mut *stations;
        for ((station, &placement), put) in ship.def.stations.iter().zip(&stations.placements).zip(&mut stations.put) {
            let object = frame(&pose, station.place.at);
            match put {
                // Asked for, and refused by the data: not again before it changes.
                Some((by, _)) if *by == generation && defs.get(placement).is_none() && resolve(&mut data, &station.interact).is_none() => {}
                Some((by, at)) if *by == generation && defs.get(placement).is_some() => {
                    if *at != object {
                        *at = object;
                        // Whoever holds it, or hangs on its ladder, rides along: its way counts from here.
                        frames.reanchor(placement, object);
                        index.write(IndexChange::Move { placement, object });
                    }
                }
                _ => {
                    *put = Some((generation, object));
                    if let Some(def) = resolve(&mut data, &station.interact) {
                        index.write(IndexChange::Insert { placement, def, object, owner, disabled: std::iter::empty().collect() });
                    } else {
                        warn!("ship station {:?}: no record {:?} to use it by", station.name, station.interact);
                    }
                }
            }
        }
    }
}

fn resolve(data: &mut InteractionData, record: &str) -> Option<Arc<sf_interaction_bevy::sf_interaction::InteractableDef>> {
    let facts = ObjectFacts { record: RecordId::new(record), model: None, class: TagId::of("ship") }; // content: code (the engine's class of a ship's stations)
    match data.resolve(&facts, None) {
        Resolved::Data(def) => Some(Arc::new(def.def.clone())),
        Resolved::Code | Resolved::None => None,
    }
}

/// A ship that is gone takes its stations along.
fn gone(gone: On<Remove<Stations>>, ships: Query<&Stations>, index: Option<MessageWriter<IndexChange>>) {
    if let (Ok(stations), Some(mut index)) = (ships.get(gone.entity), index) {
        index.write_batch(stations.placements.iter().map(|&placement| IndexChange::Remove { placement, reason: InvalidReason::OwnerDestroyed }));
    }
}

/// How far the stick is pushed away from the one who pushes and to their right, by their view.
fn pushed(stick: Vec2, yaw: f32) -> (f32, f32) {
    let ahead = Vec2::new(yaw.sin(), yaw.cos());
    (stick.dot(ahead), stick.dot(Vec2::new(-ahead.y, ahead.x)))
}

/// The stick of whoever holds a station moves its controls (module docs).
fn work(
    mut ships: Query<(&Ship, &mut Helm, &PhysicsBody, &Stations)>,
    mut users: Query<(&InteractionUser, &mut ActionCharacter, &ActionBody)>,
    (holds, hands): (Res<HeldUses>, Res<Hands>),
    mut states: ResMut<InteractionObjectStates>,
    physics: Res<Physics>,
) {
    let by_station: BTreeMap<PlacementId, _> = holds.iter().map(|h| (h.target, h)).collect();
    for (ship, mut helm, body, stations) in &mut ships {
        let mut steered = false;
        for (station, placement) in ship.def.stations.iter().zip(&stations.placements) {
            let Some(hold) = by_station.get(placement) else { continue };
            let Some((_, mut character, at)) = users.iter_mut().find(|(u, ..)| u.actor == hold.actor) else { continue };
            let Some(world) = physics.world(&body.worldspace) else { continue };
            let Some(pose) = world.pose(body.id) else { continue };
            let feet = pose.rotation.inverse() * pose.pos.delta_f32(at.loco.position) - station.place.at;
            let off = (feet.abs() - 0.5 * station.place.size).max(Vec3::ZERO);
            if off.with_y(0.0).length() > REACH {
                // Its state gone, the held use ends by itself this tick.
                for &state in &hold.states {
                    states.0.remove(*placement, state);
                }
                continue;
            }
            let stick = std::mem::take(&mut character.command.stick);
            let pushes = stick.length() > character.params.deadzone;
            let (ahead, right) = if pushes { pushed(stick.clamp_length_max(1.0), character.command.view.yaw) } else { (0.0, 0.0) };
            let dt = world.params().dt();
            if hands.wheel_only && station.works.iter().any(|w| w.what == Control::Wheel) {
                steered = true;
                ship.def.steer_alone(&mut helm.controls, ahead, right, dt);
            } else if pushes {
                station.work(&mut helm.controls, ahead, right, dt);
            }
        }
        if hands.wheel_only && !steered && let Some(world) = physics.world(&body.worldspace) {
            ship.def.steer_alone(&mut helm.bypass_change_detection().controls, -1.0, 0.0, world.params().dt());
        }
    }
}
