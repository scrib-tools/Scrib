//! A level's `humans` (superfargoth test-levels.md "Part 2"; parametric-human.md): a [`Human`] at each place it names, under the level's
//! worldspace. Drawn while `character.human.enabled` is on.
//!
//! The rows of the level's kit name the actions, so one more slider is one more row: `human.shape.<name>` sets the weight of that shape,
//! `human.face.<name>` that of that expression, the switch `human.wear.<name>` puts that garment on or takes it off; all on the first
//! person of the file. `human.race` and `human.person` say of which people it is, and who of them. What they do: `moves`.

use bevy::camera::visibility::RenderLayers;
use bevy::prelude::*;
use mw_assets::SharedVfs;
use sf_app_bevy::WorldAlive;
use sf_coords::WorldPos;
use sf_human_bevy::sf_human::HumanShape;
use sf_human_bevy::sf_human::races::RaceMember;
use sf_human_bevy::{Human, HumanLibrary};
use sf_level::{HumanPlace, Level};
use sf_scenekit_bevy::sf_scenekit::{Bind, KitValue, Row};
use sf_scenekit_bevy::{ActiveKit, KitAppExt};
use sf_world::WorldspaceId;
use sf_world_bevy::{WorldspaceRegistry, to_grid};

#[path = "human_moves.rs"]
mod moves;

/// What a row's action starts with, and which weights of a [`Human`] it sets.
const WEIGHTS: [(&str, Of); 2] = [("human.shape.", |h| &mut h.shape), ("human.face.", |h| &mut h.expressions)];

/// What the action of a row starts with that puts a garment on.
const WEAR: &str = "human.wear.";

/// Which people the person is of, the list of those there are, and which of its persons.
const RACE: &str = "human.race";
const RACES: &str = "human-races";
const PERSON: &str = "human.person";

type Of = fn(&mut Human) -> &mut HumanShape;

/// The level's people, and where they are.
#[derive(Resource)]
struct People(Vec<HumanPlace>, WorldspaceId);

/// The person the sliders act on.
#[derive(Component)]
struct Adjusted;

/// Adds the people to a run of `level`, and the actions its kit names (so after `kit::add`); nothing for a level without `humans`.
pub fn add(app: &mut App, level: &Level, worldspace: &WorldspaceId) {
    if level.humans.is_empty() {
        return;
    }
    app.insert_resource(People(level.humans.clone(), worldspace.clone())).add_systems(OnEnter(WorldAlive), spawn.after(crate::exterior::WorldSetup));
    rows(app);
    if level.humans.iter().any(|h| h.does.is_some())
        && let Some(vfs) = app.world().get_resource::<SharedVfs>().map(|v| v.0.clone())
    {
        moves::add(app, vfs);
    }
}

fn rows(app: &mut App) {
    let Some(kit) = app.world().get_resource::<ActiveKit>() else { return };
    let action = |r: &Row| if let Ok(Bind::Action(a)) = r.bind() { Some(a.to_owned()) } else { None };
    let actions: Vec<String> = kit.kit.rows().filter_map(action).collect();
    app.kit_options(RACES, races);
    for id in actions {
        if id == RACE {
            app.kit_action(&id, |world, value| race(world, value.as_ref())).kit_value(&id, |world| {
                let of = adjusted(world)?.member.as_ref()?.race.clone();
                races(world).iter().position(|r| *r == of).map(KitValue::Index)
            });
            continue;
        }
        if id == PERSON {
            #[expect(clippy::cast_precision_loss, reason = "a slider's number")]
            app.kit_action(&id, |world, value| person(world, value.as_ref())).kit_value(&id, |world| Some(KitValue::Float(adjusted(world)?.member.as_ref()?.person as f64)));
            continue;
        }
        if let Some(name) = id.strip_prefix(WEAR) {
            let (put, read) = (name.to_owned(), name.to_owned());
            app.kit_action(&id, move |world, value| wear(world, &put, value.as_ref()));
            app.kit_value(&id, move |world| {
                let human = world.try_query_filtered::<&Human, With<Adjusted>>()?.single(world).ok()?;
                Some(KitValue::Bool(human.worn.contains(&read)))
            });
            continue;
        }
        let Some((name, of)) = WEIGHTS.iter().find_map(|(start, of)| Some((id.strip_prefix(start)?.to_owned(), *of))) else { continue };
        let read = name.clone();
        app.kit_action(&id, move |world, value| set(world, &name, of, value.as_ref()));
        app.kit_value(&id, move |world| {
            // Read through a copy: `of` gives the weights to be changed.
            let mut human = world.try_query_filtered::<&Human, With<Adjusted>>()?.single(world).ok()?.clone();
            Some(KitValue::Float(f64::from(of(&mut human).get(&read).unwrap_or(0.0))))
        });
    }
}

fn adjusted(world: &World) -> Option<&Human> {
    world.try_query_filtered::<&Human, With<Adjusted>>()?.single(world).ok()
}

/// The peoples there are now, by id.
fn races(world: &World) -> Vec<String> {
    world.get_resource::<HumanLibrary>().map(|l| l.races().all.keys().cloned().collect()).unwrap_or_default()
}

fn race(world: &mut World, value: Option<&KitValue>) -> String {
    let all = races(world);
    let Some(race) = value.and_then(|v| if let KitValue::Index(i) = v { all.get(*i) } else { None }) else { return "pick one".to_owned() };
    let Ok(mut human) = world.query_filtered::<&mut Human, With<Adjusted>>().single_mut(world) else { return "nobody is here".to_owned() };
    human.member.get_or_insert_default().race.clone_from(race);
    format!("of {race}")
}

#[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a slider's whole number")]
fn person(world: &mut World, value: Option<&KitValue>) -> String {
    let Some(KitValue::Float(number)) = value else { return "a number is needed".to_owned() };
    let Ok(mut human) = world.query_filtered::<&mut Human, With<Adjusted>>().single_mut(world) else { return "nobody is here".to_owned() };
    let Some(member) = &mut human.member else { return "pick a people first".to_owned() };
    member.person = number.max(0.0).round() as u64;
    String::new()
}

/// An empty answer: the panel says from which weight to which.
#[expect(clippy::cast_possible_truncation, reason = "a slider's number")]
fn set(world: &mut World, name: &str, of: Of, value: Option<&KitValue>) -> String {
    let Some(KitValue::Float(weight)) = value else { return "a number is needed".to_owned() };
    let Ok(mut human) = world.query_filtered::<&mut Human, With<Adjusted>>().single_mut(world) else { return "nobody is here".to_owned() };
    let weights = &mut of(&mut human).0;
    match weights.iter_mut().find(|(n, _)| n == name) {
        Some((_, w)) => *w = *weight as f32,
        None => weights.push((name.to_owned(), *weight as f32)),
    }
    String::new()
}

/// Puts the garment on or takes it off.
fn wear(world: &mut World, name: &str, value: Option<&KitValue>) -> String {
    let Some(KitValue::Bool(on)) = value else { return "on or off is needed".to_owned() };
    let Ok(mut human) = world.query_filtered::<&mut Human, With<Adjusted>>().single_mut(world) else { return "nobody is here".to_owned() };
    human.worn.retain(|w| w != name);
    if *on {
        human.worn.push(name.to_owned());
    }
    String::new()
}

fn spawn(mut commands: Commands, mut registry: ResMut<WorldspaceRegistry>, people: Res<People>, library: Option<Res<HumanLibrary>>) {
    let People(people, worldspace) = &*people;
    let entry = registry.ensure(&mut commands, worldspace);
    for (i, place) in people.iter().enumerate() {
        let (cell, at) = to_grid(WorldPos::from_f64(place.at.as_dvec3()));
        let member = place.race.clone().map(|race| RaceMember { race, person: place.person });
        let mut shape = place.shape.clone();
        if let (Some(head), Some(library)) = (&place.head, &library) {
            match library.face(head) {
                // What the file asks for itself wins over the found face.
                Ok(face) => shape.extend(face.0.into_iter().filter(|(n, _)| !place.shape.iter().any(|(own, _)| own == n))),
                Err(why) => warn!("level: the face {head:?}: {why}"),
            }
        }
        let mut person = commands.spawn((
            Name::new(format!("human {}", place.model)),
            Human { model: place.model.clone(), shape: HumanShape(shape), expressions: HumanShape(place.face.clone()), worn: place.worn.clone(), member },
            cell,
            at.with_rotation(Quat::from_rotation_y(place.yaw.to_radians())),
            RenderLayers::layer(entry.layer),
            ChildOf(entry.root),
        ));
        if let Some(does) = &place.does {
            person.insert(moves::Does(does.clone()));
        }
        if i == 0 {
            person.insert(Adjusted);
        }
    }
    info!("level: {} people", people.len());
}

#[cfg(test)]
#[path = "human_tests.rs"]
mod tests;
