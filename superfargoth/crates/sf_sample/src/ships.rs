//! A level's ships (`sf_ship_bevy`): launched when the level is built, drawn as the boxes they are made of; their stations are used
//! like any other object, and turn as their controls stand.

use bevy::prelude::*;
use sf_buoyancy_bevy::{BuoyancyPlugin, BuoyancySystems};
use sf_coords::{WorldPos, WorldTransform};
use sf_level::{Level, Shape};
use sf_physics_bevy::Physics;
use sf_interaction_bevy::sf_interaction::Frame;
use sf_ship_bevy::crew::{CrewPlugin, Stations};
use sf_ship_bevy::sf_ship::{Control, Controls};
use sf_ship_bevy::{Helm, Ship, ShipPlugin, ShipWind, launch};
use sf_water_bevy::WaterWind;
use sf_water_host_bevy::{Water, WaterHostSystems};
use sf_world_bevy::{ActiveWorldspace, WorldspaceRegistry, to_grid};

use crate::ActiveLevel;
use crate::usable::{Usable, Usables};

/// Wood, for want of a picture.
const PLANKS: Color = Color::srgb(0.42, 0.29, 0.17); // tunables: const (a grey-box colour)

const CLOTH: Color = Color::srgb(0.86, 0.82, 0.72); // tunables: const (a grey-box colour)
/// Its drawn cloth: as wide as this times its height, and as thick, m.
const SAIL: (f32, f32) = (1.2, 0.08); // tunables: const (a grey-box shape)
/// A rolled up sail is still seen, as a share of its height.
const ROLLED: f32 = 0.06; // tunables: const (a grey-box shape)

/// The drawn cloth of the sail with this number; its place is the yard's, at the top of the cloth.
#[derive(Component)]
struct Cloth(usize);

/// Metal, for the stations one works.
const IRON: Color = Color::srgb(0.25, 0.27, 0.30); // tunables: const (a grey-box colour)
/// How far a station's drawn thing turns while its control goes from one end to the other, radians.
const TURNS: f32 = 2.0 * std::f32::consts::TAU; // tunables: const (a grey-box motion)

/// The drawn thing of the station with this number.
#[derive(Component)]
struct Gear(usize);

/// Needs the level's water ([`crate::pool::add`]).
pub(crate) fn add(app: &mut App, level: &Level) {
    if level.ships.is_empty() || !app.world().contains_resource::<Water>() {
        return;
    }
    app.add_plugins((BuoyancyPlugin::<Water>::default(), ShipPlugin, CrewPlugin))
        .configure_sets(FixedUpdate, WaterHostSystems::Step.before(BuoyancySystems::Apply))
        .add_systems(FixedUpdate, blow.before(BuoyancySystems::Apply))
        .add_systems(Update, (trim, turn))
        .add_systems(Startup, put.after(crate::build).before(crate::player::enter));
}

/// The ships have the wind that makes the waves.
fn blow(sea: Option<Res<WaterWind>>, mut wind: ResMut<ShipWind>) {
    let blows = sea.and_then(|s| s.sea.as_ref().map(sf_water::SeaWind::wind));
    let blows = blows.map_or(Vec3::ZERO, |w| Vec3::new(w.toward.x, 0.0, w.toward.y).normalize_or_zero() * w.speed);
    wind.set_if_neq(ShipWind(blows));
}

/// The cloth as far down and turned as the ship's controls say.
fn trim(ships: Query<(&Ship, &Helm, &Children)>, mut cloths: Query<(&Cloth, &mut Transform)>) {
    for (ship, helm, parts) in &ships {
        for part in parts {
            let Ok((cloth, mut place)) = cloths.get_mut(*part) else { continue };
            let (Some(sail), Some(trim)) = (ship.def.sails.get(cloth.0), helm.controls.sails.get(cloth.0)) else { continue };
            let turned = Quat::from_rotation_arc(Vec3::NEG_Z, sail.normal(*trim));
            let set = place.with_rotation(turned).with_scale(Vec3::new(1.0, trim.set.clamp(ROLLED, 1.0), 1.0));
            place.set_if_neq(set);
        }
    }
}

/// How a control stands.
fn stands(controls: &Controls, what: Control) -> f32 {
    match what {
        Control::Wheel => controls.wheel,
        Control::Anchor => controls.anchor,
        Control::Set(i) => controls.sails.get(i).map_or(0.0, |s| s.set),
        Control::Yard(i) => controls.sails.get(i).map_or(0.0, |s| s.yard),
    }
}

/// Wheels and winches turn with what they work: a wheel to its side, everything else away from or toward the one who works it.
fn turn(ships: Query<(&Ship, &Helm, &Children)>, mut gears: Query<(&Gear, &mut Transform)>) {
    for (ship, helm, parts) in &ships {
        for part in parts {
            let Ok((gear, mut place)) = gears.get_mut(*part) else { continue };
            let Some(work) = ship.def.stations.get(gear.0).and_then(|s| s.works.first()) else { continue };
            let angle = -stands(&helm.controls, work.what) * TURNS;
            let turned = place.with_rotation(if work.what == Control::Wheel { Quat::from_rotation_z(angle) } else { Quat::from_rotation_x(angle) });
            place.set_if_neq(turned);
        }
    }
}

#[allow(clippy::too_many_arguments)] // system parameters
fn put(
    mut commands: Commands,
    level: Res<ActiveLevel>,
    active: Res<ActiveWorldspace>,
    mut registry: ResMut<WorldspaceRegistry>,
    mut physics: ResMut<Physics>,
    mut usables: ResMut<Usables>,
    mut meshes: Option<ResMut<Assets<Mesh>>>,
    mut materials: Option<ResMut<Assets<StandardMaterial>>>,
) {
    let Some(ws) = &active.0 else { return };
    let entry = registry.ensure(&mut commands, ws);
    let planks = materials.as_mut().map(|m| m.add(StandardMaterial { base_color: PLANKS, perceptual_roughness: 0.9, ..default() }));
    let cloth = materials.as_mut().map(|m| m.add(StandardMaterial { base_color: CLOTH, perceptual_roughness: 1.0, ..default() }));
    let iron = materials.as_mut().map(|m| m.add(StandardMaterial { base_color: IRON, perceptual_roughness: 0.6, ..default() }));
    for ship in &level.0.ships {
        let pose = WorldTransform { pos: WorldPos::from_f64(ship.at.as_dvec3()), rotation: Quat::from_rotation_y(ship.yaw.to_radians()), scale: Vec3::ONE };
        let mut afloat = match launch(&mut physics, ws, &ship.ship, pose) {
            Ok(afloat) => afloat,
            Err(e) => {
                warn!("ship {:?} is left out: {e}", ship.name);
                continue;
            }
        };
        if let Some(controls) = &ship.controls {
            afloat.1.controls.clone_from(controls);
        }
        let stations = Stations::of(&ship.ship, &format!("{}/{}", level.0.name, ship.name));
        for (station, &placement) in ship.ship.stations.iter().zip(&stations.placements) {
            let frame = Frame { translation: ship.at + pose.rotation * station.place.at, rotation: pose.rotation };
            let mut usable = Usable::new(None, placement, frame, &Shape::Box { size: station.place.size }).carried(afloat.3.id, station.place.at);
            usable.name = Some(station.name.clone());
            usables.0.push(usable);
        }
        let (cell, at) = to_grid(pose.pos);
        let place = Transform { rotation: pose.rotation, ..at };
        let mut hull = commands.spawn((Name::new(ship.name.clone()), afloat, stations, cell, place, Visibility::Visible, ChildOf(entry.root)));
        if let (Some(meshes), Some(planks), Some(cloth), Some(iron)) = (meshes.as_mut(), &planks, &cloth, &iron) {
            hull.with_children(|hull| {
                for part in &ship.ship.parts {
                    let mesh = Mesh3d(meshes.add(Cuboid::from_size(part.size)));
                    hull.spawn((mesh, MeshMaterial3d(planks.clone()), Transform::from_translation(part.center())));
                }
                for (i, station) in ship.ship.stations.iter().enumerate() {
                    let mesh = Mesh3d(meshes.add(Cuboid::from_size(station.place.size)));
                    hull.spawn((Gear(i), mesh, MeshMaterial3d(iron.clone()), Transform::from_translation(station.place.center())));
                }
                for (i, sail) in ship.ship.sails.iter().enumerate() {
                    // It hangs from its yard, so that rolling it up leaves the yard where it is.
                    let high = (sail.drawn_m2 / SAIL.0).sqrt();
                    let hangs = Cuboid::new(SAIL.0 * high, high, SAIL.1).mesh().build().translated_by(Vec3::NEG_Y * 0.5 * high);
                    hull.spawn((Cloth(i), Mesh3d(meshes.add(hangs)), MeshMaterial3d(cloth.clone()), Transform::from_translation(sail.yard)));
                }
            });
        }
    }
}
