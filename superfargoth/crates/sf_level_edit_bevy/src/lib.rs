//! A level changed from the console while one stands in it (`docs/specs/test-levels.md`): a click selects an object, `level.move`,
//! `level.turn`, `level.scale`, `level.copy`, `level.delete` and `level.undo` change it, `level.save <name>` keeps the whole as a
//! level file. Only the object touched is built again, with its body.
//!
//! What a host tied something of its own to (an object that names an interaction def, or is held) is refused: that would
//! still stand for the old place. A navmesh is not built again, so who walks by one still goes around the old place.
//!
//! A game adds [`LevelEditPlugin`] beside the console and hands in [`LevelEditHost`].

mod commands;

use std::collections::BTreeSet;
use std::path::PathBuf;

use bevy_ecs::prelude::*;
use bevy_ecs::system::RunSystemOnce;
use bevy_shape::Ray3d;
use bevy_transform::components::GlobalTransform;
use glam::Vec3;
use sf_level::{Level, Object, Shape};
use sf_level_bevy::place::{self, LevelHost, LevelPart, LevelProp, PlacedObject};
use sf_world::WorldspaceId;
use sf_world_bevy::WorldspaceRegistry;

pub use commands::LevelEditPlugin;

/// What only the game knows.
#[derive(Resource, Clone)]
pub struct LevelEditHost {
    /// The level that stands, and where; `None`: none does.
    pub level: fn(&World) -> Option<(Level, WorldspaceId)>,
    /// Where `level.save` writes; `None`: this run saves nothing.
    pub folder: Option<PathBuf>,
    /// An object was built again: what the game adds to each object of a level.
    pub built: fn(&mut World, &PlacedObject, &Object),
}

/// What is done to one object.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Change {
    /// By so many metres, in the world's directions.
    Move(Vec3),
    /// By so many degrees about the vertical.
    Turn(f32),
    /// Its shape, this many times as large, about the middle of its foot.
    Scale(f32),
    /// A second one beside it.
    Copy,
    Delete,
}

/// The standing level as it was changed; there from the first click or change ([`begin`]) until the level is built again.
#[derive(Resource, Debug)]
pub struct LevelEdit {
    worldspace: WorldspaceId,
    /// The worldspace's root: another one is a level built again, from its file.
    root: Entity,
    /// Objects keep their number while one edits: a deleted one is in `gone`, a copy comes at the end.
    level: Level,
    gone: BTreeSet<usize>,
    /// Which object, and what it was before (`None`: it was not there), the last step last.
    steps: Vec<(usize, Option<Object>)>,
    /// The files this run wrote: only these are written over.
    saved: BTreeSet<PathBuf>,
}

impl LevelEdit {
    /// The level as it stands now, under `name`.
    #[must_use]
    pub fn level(&self, name: &str) -> Level {
        let mut level = self.level.clone();
        name.clone_into(&mut level.name);
        let mut index = 0..;
        level.objects.retain(|_| !index.next().is_some_and(|i| self.gone.contains(&i)));
        level
    }

    /// [`Self::level`] as the text of a level file.
    ///
    /// # Errors
    /// The level cannot be written.
    pub fn text(&self, name: &str) -> Result<String, String> {
        self.level(name).to_text().map_err(|e| e.to_string())
    }

    /// Object number `index`, if it stands.
    #[must_use]
    pub fn standing(&self, index: usize) -> Option<&Object> {
        self.level.objects.get(index).filter(|_| !self.gone.contains(&index))
    }

    fn put(&mut self, index: usize, object: Option<Object>) {
        match object {
            Some(o) => {
                if index == self.level.objects.len() {
                    self.level.objects.push(o);
                } else {
                    self.level.objects[index] = o;
                }
                self.gone.remove(&index);
            }
            None => {
                self.gone.insert(index);
            }
        }
    }

    /// A name no object has, nor had: `name`, then a number.
    fn free_name(&self, name: &str) -> String {
        let stem = name.trim_end_matches(|c: char| c.is_ascii_digit()).trim_end_matches('-');
        let taken = |n: &str| self.level.objects.iter().filter_map(|o| o.name.as_deref()).any(|o| o.eq_ignore_ascii_case(n));
        (2..=self.level.objects.len() + 2).map(|i| format!("{stem}-{i}")).find(|n| !taken(n)).unwrap_or_default()
    }

    /// What is wrong with the level if object `index` becomes `object`.
    fn problem(&self, index: usize, object: Option<&Object>) -> Option<String> {
        let mut level = self.level(&self.level.name);
        let at = index - self.gone.range(..index).count();
        let stood = self.standing(index).is_some();
        match object {
            Some(o) if stood => level.objects[at] = o.clone(),
            Some(o) => level.objects.insert(at, o.clone()),
            None if stood => drop(level.objects.remove(at)),
            None => {}
        }
        level.problems().into_iter().next()
    }
}

/// The changes of the level that stands begin; nothing if they have. False without a level.
pub fn begin(world: &mut World) -> bool {
    let root = |world: &World, ws: &WorldspaceId| world.get_resource::<WorldspaceRegistry>().and_then(|r| r.get(ws)).map(|e| e.root);
    if let Some(edit) = world.get_resource::<LevelEdit>() {
        if root(world, &edit.worldspace) == Some(edit.root) {
            return true;
        }
        world.remove_resource::<LevelEdit>();
    }
    let Some((level, worldspace)) = world.get_resource::<LevelEditHost>().and_then(|host| (host.level)(world)) else { return false };
    let Some(root) = root(world, &worldspace) else { return false };
    world.insert_resource(LevelEdit { worldspace, root, level, gone: BTreeSet::new(), steps: Vec::new(), saved: BTreeSet::new() });
    true
}

/// Changes the object that `entity` is; the entity it is now (`None`: deleted), for a copy the copy's.
///
/// # Errors
/// Why it is not done; then nothing changed.
pub fn change(world: &mut World, entity: Entity, change: Change) -> Result<Option<Entity>, String> {
    let part = world.get::<LevelPart>(entity).cloned().ok_or("not an object of the level")?;
    if !begin(world) {
        return Err("no level stands here".to_owned());
    }
    let edit = world.resource::<LevelEdit>();
    let mut object = edit.standing(part.index).filter(|_| part.worldspace == edit.worldspace).cloned().ok_or("not an object of the level")?;
    if object.interact.is_some() || object.held.is_some() {
        return Err("something uses this object, so it is changed in the level's file only".to_owned());
    }
    let mut index = part.index;
    match change {
        Change::Move(by) => object.at += by,
        Change::Turn(deg) => object.yaw = (object.yaw + deg).rem_euclid(360.0),
        Change::Scale(by) if by > 0.0 && by.is_finite() => object.shape = object.shape.scaled(by),
        Change::Scale(_) => return Err("a size is more than 0".to_owned()),
        Change::Copy => {
            index = edit.level.objects.len();
            object.at += object.rotation() * Vec3::X * object.shape.footprint().0;
            object.name = object.name.as_deref().map(|n| edit.free_name(n));
        }
        Change::Delete => {}
    }
    let object = (change != Change::Delete).then_some(object);
    if let Some(problem) = edit.problem(index, object.as_ref()) {
        return Err(problem);
    }
    let before = edit.standing(index).cloned();
    world.resource_mut::<LevelEdit>().steps.push((index, before));
    apply(world, index, object)
}

/// Takes the last change back; the entity it brought back or changed. `Ok(None)`: a copy is gone again.
///
/// # Errors
/// Nothing was changed.
pub fn undo(world: &mut World) -> Result<Option<Entity>, String> {
    let step = if begin(world) { world.resource_mut::<LevelEdit>().steps.pop() } else { None };
    let (index, object) = step.ok_or("nothing to undo")?;
    apply(world, index, object)
}

/// Object `index` becomes `object`, in the level and in the world.
fn apply(world: &mut World, index: usize, object: Option<Object>) -> Result<Option<Entity>, String> {
    let ws = world.resource::<LevelEdit>().worldspace.clone();
    let mut parts = world.query::<(Entity, &LevelPart)>();
    let old = parts.iter(world).find(|(_, p)| p.index == index && p.worldspace == ws).map(|(e, p)| (e, p.body));
    if let Some((entity, body)) = old {
        world.despawn(entity);
        if let Some(body) = body {
            place::remove_body(world, &ws, body);
        }
    }
    world.resource_mut::<LevelEdit>().put(index, object.clone());
    let Some(object) = object else { return Ok(None) };
    let placed = world.run_system_once_with(|(In(index), InRef(object), InRef(ws)): (In<usize>, InRef<Object>, InRef<WorldspaceId>), mut host: LevelHost| host.place_one(index, object, ws), (index, &object, &ws));
    let placed = placed.map_err(|e| e.to_string())?.ok_or("the object was not built")?;
    if let Some(built) = world.get_resource::<LevelEditHost>().map(|h| h.built) {
        built(world, &placed, &object);
    }
    Ok(Some(placed.entity))
}

/// Writes the level as it stands as `<name>.ron` into the game's folder for them; the file's path.
///
/// # Errors
/// No level or no folder, an odd name, a file of that name that this run did not write, or what the disk says.
pub fn save(world: &mut World, name: &str) -> Result<PathBuf, String> {
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_')) {
        return Err("a level's name is letters, digits, - and _".to_owned());
    }
    if !begin(world) {
        return Err("no level stands here".to_owned());
    }
    let folder = world.get_resource::<LevelEditHost>().and_then(|h| h.folder.clone()).ok_or("this run saves no levels")?;
    let path = folder.join(format!("{name}.ron")); // content: code (the level format's file ending)
    let edit = world.resource::<LevelEdit>();
    if path.exists() && !edit.saved.contains(&path) {
        return Err(format!("{} is there already: choose another name", path.display()));
    }
    let text = edit.text(name)?;
    // Beside it first: a write that fails half way leaves the last one whole.
    let part = folder.join(format!("{name}.part"));
    std::fs::create_dir_all(&folder).and_then(|()| std::fs::write(&part, text)).and_then(|()| std::fs::rename(&part, &path)).map_err(|e| format!("{}: {e}", path.display()))?;
    world.resource_mut::<LevelEdit>().saved.insert(path.clone());
    Ok(path)
}

/// The nearest object of the standing level along `ray` (in render space, as `GlobalTransform`), and how far. The drawn
/// meshes are on the graphics card only, so the shapes are asked.
#[must_use]
pub fn met(ray: Ray3d, edit: &LevelEdit, parts: &Query<(Entity, &LevelPart, &GlobalTransform, Has<LevelProp>)>) -> Option<(Entity, f32)> {
    let hits = parts.iter().filter_map(|(entity, part, transform, prop)| {
        let object = edit.standing(part.index)?;
        let to_object = transform.affine().inverse();
        // A prop stands about its middle.
        let lift = match object.shape {
            Shape::Box { size } if prop => Vec3::Y * 0.5 * size.y,
            _ => Vec3::ZERO,
        };
        let (from, along) = (to_object.transform_point3(ray.origin) + lift, to_object.transform_vector3(*ray.direction));
        let mesh = object.mesh();
        let near = mesh.triangles().iter().filter_map(|t| crossing(from, along, t.map(|i| Vec3::from(mesh.positions[i as usize])))).min_by(f32::total_cmp)?;
        Some((entity, near))
    });
    hits.min_by(|a, b| a.1.total_cmp(&b.1))
}

/// How far along `along` a triangle's front is met (Möller and Trumbore; a side seen from behind is not met).
#[allow(clippy::many_single_char_names)] // the names of the paper
fn crossing(from: Vec3, along: Vec3, [a, b, c]: [Vec3; 3]) -> Option<f32> {
    let (ab, ac) = (b - a, c - a);
    let p = along.cross(ac);
    let det = ab.dot(p);
    if det <= 1e-9 {
        return None;
    }
    let s = from - a;
    let (u, q) = (s.dot(p) / det, s.cross(ab));
    let v = along.dot(q) / det;
    let t = ac.dot(q) / det;
    (u >= 0.0 && v >= 0.0 && u + v <= 1.0 && t >= 0.0).then_some(t)
}

#[cfg(test)]
mod tests;
