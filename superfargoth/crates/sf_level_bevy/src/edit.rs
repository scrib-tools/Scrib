//! A level changed while one stands in it: an object moved, turned, scaled, copied, taken away, each step undone, and the
//! whole kept as a level file ([`LevelEdit::text`]). Only the object touched is built again.
//!
//! What a host tied something of its own to (an object that names an interaction def, or is held) is refused: that would
//! still stand for the old place.

use std::collections::BTreeSet;

use bevy_ecs::prelude::*;
use bevy_ecs::system::RunSystemOnce;
use bevy_shape::Ray3d;
use bevy_transform::components::GlobalTransform;
use glam::Vec3;
use sf_level::{Level, Object, Shape};
use sf_physics::BodyId;
use sf_physics_bevy::Physics;
use sf_world::WorldspaceId;

use crate::place::{LevelHost, LevelProp};

/// Which of the level's objects this entity is, and its body.
#[derive(Component, Clone, Debug)]
pub struct LevelPart {
    pub index: usize,
    pub worldspace: WorldspaceId,
    pub body: Option<BodyId>,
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

/// The standing level as it was changed; there from the first change ([`begin`]) until the level is built again.
#[derive(Resource, Debug)]
pub struct LevelEdit {
    /// Objects keep their number while one edits: a deleted one is in `gone`, a copy comes at the end.
    level: Level,
    gone: BTreeSet<usize>,
    /// Which object, and what it was before (`None`: it was not there), the last step last.
    steps: Vec<(usize, Option<Object>)>,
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

    fn standing(&self, index: usize) -> Option<&Object> {
        self.level.objects.get(index).filter(|_| !self.gone.contains(&index))
    }

    fn put(&mut self, index: usize, object: Option<Object>) {
        match object {
            Some(o) if index == self.level.objects.len() => self.level.objects.push(o),
            Some(o) => {
                self.level.objects[index] = o;
                self.gone.remove(&index);
            }
            None => {
                self.gone.insert(index);
            }
        }
    }

    /// A name no object has: `name`, then a number.
    fn free_name(&self, name: &str) -> String {
        let stem = name.trim_end_matches(|c: char| c.is_ascii_digit()).trim_end_matches('-');
        let taken = |n: &str| self.level.objects.iter().any(|o| o.name.as_deref() == Some(n));
        (2..).map(|i| format!("{stem}-{i}")).find(|n| !taken(n)).unwrap_or_default()
    }
}

/// The changes of `level`, which stands, begin; nothing if they have.
pub fn begin(world: &mut World, level: impl FnOnce(&World) -> Option<Level>) {
    if !world.contains_resource::<LevelEdit>()
        && let Some(level) = level(world)
    {
        world.insert_resource(LevelEdit { level, gone: BTreeSet::new(), steps: Vec::new() });
    }
}

/// Changes the object that `entity` is; the entity it is now (`None`: deleted), for a copy the copy's.
///
/// # Errors
/// Why it is not done; then nothing changed.
pub fn change(world: &mut World, entity: Entity, change: Change) -> Result<Option<Entity>, String> {
    let part = world.get::<LevelPart>(entity).cloned().ok_or("not an object of a level")?;
    let edit = world.get_resource::<LevelEdit>().ok_or("no level stands here")?;
    let mut object = edit.standing(part.index).cloned().ok_or("not an object of this level")?;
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
    let mut after = LevelEdit { level: edit.level.clone(), gone: edit.gone.clone(), steps: Vec::new() };
    after.put(index, (change != Change::Delete).then_some(object));
    let known = edit.level(&edit.level.name).problems();
    if let Some(new) = after.level(&edit.level.name).problems().into_iter().find(|p| !known.contains(p)) {
        return Err(new);
    }
    let before = edit.standing(index).cloned();
    let object = after.standing(index).cloned();
    world.resource_mut::<LevelEdit>().steps.push((index, before));
    apply(world, &part.worldspace, index, object)
}

/// Takes the last change back; the entity it brought back or changed. `Ok(None)`: a copy is gone again.
///
/// # Errors
/// Nothing was changed.
pub fn undo(world: &mut World, ws: &WorldspaceId) -> Result<Option<Entity>, String> {
    let step = world.get_resource_mut::<LevelEdit>().and_then(|mut e| e.steps.pop());
    let (index, object) = step.ok_or("nothing to undo")?;
    apply(world, ws, index, object)
}

/// Object `index` becomes `object`, in the level and in the world.
fn apply(world: &mut World, ws: &WorldspaceId, index: usize, object: Option<Object>) -> Result<Option<Entity>, String> {
    let mut parts = world.query::<(Entity, &LevelPart)>();
    let old = parts.iter(world).find(|(_, p)| p.index == index && p.worldspace == *ws).map(|(e, p)| (e, p.body));
    if let Some((entity, body)) = old {
        world.despawn(entity);
        if let (Some(id), Some(mut physics)) = (body, world.get_resource_mut::<Physics>())
            && let Some(bodies) = physics.world_mut(ws)
        {
            bodies.remove(id);
        }
    }
    let stands = object.is_some();
    let mut edit = world.resource_mut::<LevelEdit>();
    edit.put(index, object);
    if !stands {
        return Ok(None);
    }
    let (level, ws) = (edit.level.clone(), ws.clone());
    world.run_system_once(move |mut host: LevelHost| host.place_one(&level, &ws, index).map(|p| p.entity)).map_err(|e| e.to_string())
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
