//! What of this game's world reacts to magic besides its bodies (`sf_reactions_bevy`; bodies and bolts: `mw_rpg_bevy::cast::world`).
//!
//! - **A level's objects** ([`of`]): one with `tags` is a carrier of them.
//! - **The game's own** ([`bodies`]): crates, furniture and lights of the bake, by the material of their def (`sf.effects.thing`).
//! - **What can be used** ([`thing`]): one with a def too burns, breaks and is lit as its records say (`sf_burning_things_bevy`).
//! - **Rain** ([`rain`]): what falls and wets the ground, however the weather came. Kept while the camera is indoors, as the
//!   weather is; a roof keeps it off.
//! - **Grass** ([`grow`]): ground where the groundcover grows, outdoors, and a level's lawns ([`Lawn`]) can catch fire; plants are
//!   gone where it is scorched ([`scorch`]).
//! - **Water** ([`bathed`]): who wades or swims, as the swim rule says.
//! - **Kit action** `start_over`: a test level's button that puts everything back as at the start.

use std::sync::Arc;

use bevy::prelude::*;
use mw_environment_bevy::swim::InWater;
use mw_interaction_bevy::ResidentFurniture;
use sf_burning_things_bevy::{Bodies, Body, BurningThingsPlugin, Thing};
use mw_world::ids;
use sf_effects_bevy::sf_effects::Tag;
use sf_groundcover::{GroundSample, ScatterSettings, Scatterer};
use sf_groundcover_bevy::{Cleared, GroundcoverSource};
use sf_level::Object;
use sf_level_bevy::place::PlacedAs;
use sf_level_bevy::points::Point;
use sf_reactions_bevy::{Bathed, Carrying, Growth, Rain, ReactionSettings, ReactionSystems, Reacts, StartOver, Turf, TurfCell, WorldRulesRes};
use sf_scenekit_bevy::KitAppExt;
use sf_weather_bevy::sf_weather::SurfaceChannel;
use sf_weather_bevy::{CurrentWeather, WeatherRecords};
use sf_world::PlacementId;
use sf_world_bevy::ActiveWorldspace;

/// The least height of a carrier: ground has none of its own, and feet hover a little over it.
// tunables: const (error handling: feet hover a little over the ground they stand on)
const LEAST_HEIGHT_M: f32 = 0.25;

/// What the ground is where plants grow: a word between the code and the records.
pub const GRASS: &str = "material.grass";
/// What has burnt out; no plant stands there.
const BURNT: &str = "state.burnt";
/// A level's object with this tag is a [`Lawn`] of its other tags.
pub const TURF: &str = "place.turf";

/// Ground of a level that grows something, on its entity: a rectangle along the axes.
#[derive(Component, Clone, Debug, PartialEq)]
pub struct Lawn {
    /// The world's x and z it starts and ends at.
    from: (f64, f64),
    to: (f64, f64),
    grows: Growth,
}

pub fn add(app: &mut App) {
    app.add_plugins(BurningThingsPlugin).insert_resource(Bodies(bodies));
    app.init_resource::<Rain>().add_systems(FixedPreUpdate, rain);
    app.init_resource::<Bathed>().add_systems(FixedUpdate, bathed.before(ReactionSystems).run_if(|s: Option<Res<ReactionSettings>>| s.is_some_and(|s| s.enabled)));
    app.add_systems(FixedUpdate, grow.before(ReactionSystems).run_if(|s: Option<Res<ReactionSettings>>| s.is_some_and(|s| s.enabled)))
        .add_systems(Update, scorch.run_if(|cells: Query<(), With<TurfCell>>, c: Option<Res<Cleared>>| c.is_some_and(|c| !c.squares.is_empty() || !cells.is_empty())));
    app.add_message::<StartOver>().kit_action("start_over", |world, _| {
        world.write_message(StartOver);
        "As at the start".to_owned()
    });
}

/// How big the game's objects are: their visuals, else the size the index knows (a static that is part of its cell's batch).
fn bodies(world: &mut World, ids: &[PlacementId]) -> Vec<Option<Body>> {
    let live = mw_interaction_bevy::debris::live_boxes(world, ids);
    let resident = world.get_resource::<ResidentFurniture>();
    let known = |id: &PlacementId| {
        let extent = resident?.extent(*id).filter(|e| e.radius_m > 0.0)?;
        // The box of that half diagonal, on the object's origin.
        Some(Body { on: None, middle: Vec3::ZERO, half: Vec3::splat(extent.radius_m * extent.scale / 3f32.sqrt()) })
    };
    let seen = |(id, live): (&PlacementId, Option<(Entity, Vec3, Vec3)>)| live.map(|(on, middle, half)| Body { on: Some(on), middle, half }).or_else(|| known(id));
    ids.iter().zip(live).map(seen).collect()
}

/// The carrier `object` is, placed as `kind`; `None`: it has no tags. As wide as its footprint's longer side.
#[must_use]
pub fn of(object: &Object, kind: PlacedAs) -> Option<Reacts> {
    let own: Vec<Tag> = object.tags.iter().map(|t| Tag::new(t)).collect();
    if own.is_empty() || own.iter().any(|t| t.as_str() == TURF) {
        return None;
    }
    let (width, length) = object.shape.footprint();
    let height = object.shape.height();
    // A prop's entity is at its middle (one that is tipped over: its foot is not followed).
    let foot = if kind == PlacedAs::Prop { Vec3::NEG_Y * (height / 2.0) } else { Vec3::ZERO };
    Some(Reacts { own, radius: width.max(length) / 2.0, height: height.max(LEAST_HEIGHT_M), foot, owner: None })
}

/// The lawn `object` is; `None`: it is none.
#[must_use]
pub fn lawn(object: &Object) -> Option<Lawn> {
    let (turf, grows): (Vec<&String>, Vec<&String>) = object.tags.iter().partition(|t| *t == TURF);
    if turf.is_empty() {
        return None;
    }
    let (at, (width, length)) = (object.at.as_dvec3(), object.shape.footprint());
    let half = (f64::from(width) / 2.0, f64::from(length) / 2.0);
    let grows = Growth { height: at.y, tags: grows.into_iter().map(|t| Tag::new(t)).collect() };
    Some(Lawn { from: (at.x - half.0, at.z - half.1), to: (at.x + half.0, at.z + half.1), grows })
}

/// What `source` grows at a place: [`GRASS`] where any of its plants does.
fn wild(source: &GroundcoverSource, x: f64, z: f64) -> Option<Growth> {
    let scatter = Scatterer::new(&source.cover, &source.overrides, ScatterSettings::default());
    if !source.cover.indices().any(|s| scatter.density_at(&*source.ground, x, z, s) > 0.0) {
        return None;
    }
    let mut here = GroundSample::blank();
    source.ground.sample(x, z, &mut here);
    here.valid.then(|| Growth { height: f64::from(here.height), tags: vec![Tag::new(GRASS)] })
}

/// Says what grows where the player is, when that place or what grows there is another.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn grow(
    mut commands: Commands,
    (source, active): (Option<Res<GroundcoverSource>>, Res<ActiveWorldspace>),
    lawns: Query<&Lawn>,
    new: Query<(), Added<Lawn>>,
    mut gone: RemovedComponents<Lawn>,
    turf: Option<Res<Turf>>,
) {
    let other = active.is_changed() || source.as_ref().is_some_and(Res::is_changed) || !new.is_empty() || gone.read().count() > 0;
    if !other && turf.is_some() {
        return;
    }
    let source = source.filter(|_| active.0.as_ref() == Some(&ids::exterior())).map(|s| s.clone());
    let lawns: Vec<Lawn> = lawns.iter().cloned().collect();
    commands.insert_resource(Turf(Arc::new(move |x, z| {
        let on = lawns.iter().find(|l| (l.from.0..l.to.0).contains(&x) && (l.from.1..l.to.1).contains(&z));
        on.map(|l| l.grows.clone()).or_else(|| wild(source.as_ref()?, x, z))
    })));
}

/// No plant stands where the grass is burnt.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn scorch(cells: Query<(&TurfCell, &Carrying)>, rules: Res<WorldRulesRes>, settings: Res<ReactionSettings>, mut cleared: ResMut<Cleared>) {
    let burnt = Tag::new(BURNT);
    let squares = cells.iter().filter(|(_, c)| rules.0.has(c.states(), &burnt)).map(|(cell, _)| cell.0).collect();
    cleared.set_if_neq(Cleared { size_m: f64::from(settings.turf_cell_m), squares });
}

/// What ties the carrier to the object the player uses.
#[must_use]
pub fn thing(point: Option<&Point>) -> Option<Thing> {
    point.map(|p| Thing(p.placement))
}

#[allow(clippy::needless_pass_by_value)] // system parameters
fn rain(current: Option<Res<CurrentWeather>>, records: Option<Res<WeatherRecords>>, mut rain: ResMut<Rain>) {
    let (Some(current), Some(records)) = (current.filter(|c| c.valid), records) else { return };
    let falls = current.frame.precip.iter().filter(|p| records.0.precip_kind(p.kind).accumulates == SurfaceChannel::Wet);
    rain.set_if_neq(Rain(falls.map(|p| p.intensity).sum()));
}

/// Kept as it is while the same bodies are in the water, so that they wake nobody.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn bathed(water: Option<Res<InWater>>, mut bathed: ResMut<Bathed>) {
    let Some(water) = water else { return };
    if water.0 != bathed.0 {
        bathed.0.clone_from(&water.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shipped plants on made-up ground: grass on a channel they grow on, nothing on bare ground or under water.
    #[test]
    fn grass_grows_where_the_groundcover_does() {
        let cover = mw_world::groundcover::GroundcoverData::builtin().unwrap().build().unwrap();
        let ground = sf_groundcover_bevy::FnGround(|x: f64, z: f64, out: &mut GroundSample| {
            let grass = if x > 0.0 { 1.0 } else { 0.0 };
            *out = GroundSample { height: 7.0, water_distance: if z > 0.0 { 5.0 } else { -5.0 }, valid: true, channels: vec![grass], ..GroundSample::blank() };
        });
        let source = GroundcoverSource { cover: Arc::new(cover), overrides: Arc::new(sf_groundcover::Overrides::none()), ground: Arc::new(ground) };
        assert_eq!(wild(&source, 3.0, 3.0), Some(Growth { height: 7.0, tags: vec![Tag::new(GRASS)] }));
        assert_eq!((wild(&source, -3.0, 3.0), wild(&source, 3.0, -3.0)), (None, None));
    }

    #[test]
    fn an_object_with_tags_is_a_carrier_as_wide_as_its_footprint() {
        let level = |objects: &str| {
            let text = format!("(name: \"zz\", cameras: [(name: \"c\", eye: (0.0, 2.0, 5.0), target: (0.0, 0.0, 0.0))], objects: [{objects}])");
            sf_level::Level::parse(&text).expect("the level parses")
        };
        let l = level("(shape: Ground(size: (2.0, 4.0)), tags: [\"zz.pond\"]), (shape: Box(size: (1.0, 1.2, 0.8)), dynamic: Some(5.0), tags: [\"zz.box\"]), (shape: Ground(size: (9.0, 9.0)))");
        let pond = of(&l.objects[0], PlacedAs::Still).expect("it has a tag");
        assert_eq!((pond.radius, pond.height, pond.foot), (2.0, LEAST_HEIGHT_M, Vec3::ZERO));
        let crate_ = of(&l.objects[1], PlacedAs::Prop).expect("it has a tag");
        assert_eq!((crate_.radius, crate_.height, crate_.foot, crate_.own), (0.5, 1.2, Vec3::NEG_Y * 0.6, vec![Tag::new("zz.box")]));
        assert_eq!(of(&l.objects[2], PlacedAs::Still), None);
    }
}
