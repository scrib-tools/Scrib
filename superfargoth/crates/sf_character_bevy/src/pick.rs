//! What is drawn at a point of a staged character: the worn item, the held thing, or the bare body.
//!
//! An outfit's meshes are merged per material and live on the GPU only, so no ray reaches them. While [`OnStage`] is on a
//! character, and only then, one build task per change of what it wears assembles the same outfit once more and keeps its
//! triangles with the item each one belongs to. Nothing of it runs per frame: a question ([`StagePicks::pose`]) skins those
//! vertices with the joints the stage's copies hang on, as they were last drawn. Runtime morphs (expressions) are left out.

use std::ops::Range;
use std::sync::Arc;
use std::time::Instant;

use bevy_camera::visibility::Visibility;
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_math::{Affine3A, Mat4, Vec3};
use bevy_mesh::skinning::SkinnedMesh;
use bevy_tasks::{AsyncComputeTaskPool, Task};
use bevy_transform::components::GlobalTransform;
use futures_lite::future;
use sf_character::{AssembledOutfit, HeldItem};
use sf_model::SkinVertex;
use sf_records::RecordId;

use crate::held::HeldProps;
use crate::roles::ViewCopy;
use crate::{Built, Character, CharacterBody, CharacterBuild, Characters, OnStage, OutfitCacheKey, PendingSwap, StageCopy};

/// Triangles in bind space, and whose they are.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Solid {
    pub points: Vec<Vec3>,
    /// One per point; empty: the solid moves as one.
    pub skin: Vec<SkinVertex>,
    /// The palette's inverse binds.
    pub binds: Vec<Affine3A>,
    pub indices: Vec<u32>,
    pub runs: Vec<Run>,
}

/// A run of a [`Solid`]'s indices.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Run {
    pub indices: Range<usize>,
    /// The worn or held item; `None`: the bare body.
    pub owner: Option<RecordId>,
    pub double_sided: bool,
}

impl Solid {
    /// `owners`: the worn item of each part the outfit was assembled from.
    fn of_outfit(outfit: &AssembledOutfit, owners: &[Option<RecordId>]) -> Self {
        let binds = outfit.joints.iter().map(|j| Affine3A::from_mat4(Mat4::from_cols_array(&j.inverse_bind))).collect();
        let mut out = Self { binds, ..Self::default() };
        for mesh in outfit.meshes() {
            let base = out.indices.len();
            out.extend(mesh.vertices.iter().map(|v| Vec3::from_array(v.position)), &mesh.indices);
            out.skin.extend_from_slice(&mesh.skin);
            out.runs.extend(mesh.spans.iter().map(|s| Run {
                indices: base + s.indices.start..base + s.indices.end,
                owner: owners.get(s.part).cloned().flatten(),
                double_sided: mesh.material.double_sided,
            }));
        }
        out
    }

    pub(crate) fn extend(&mut self, points: impl Iterator<Item = Vec3>, indices: &[u32]) {
        let base = u32::try_from(self.points.len()).unwrap_or(u32::MAX);
        self.points.extend(points);
        self.indices.extend(indices.iter().map(|&i| i.saturating_add(base)));
    }

    /// The points in the world, on these joints.
    fn skinned(&self, joints: &[Affine3A]) -> Vec<Vec3> {
        let palette: Vec<Affine3A> = joints.iter().zip(&self.binds).map(|(j, b)| *j * *b).collect();
        let pose = |(p, s): (&Vec3, &SkinVertex)| {
            let one = |k: usize| palette.get(usize::from(s.joints[k])).map_or(Vec3::ZERO, |m| m.transform_point3(*p) * s.weights[k]);
            (0..s.weights.len()).filter(|&k| s.weights[k] > 0.0).map(one).sum()
        };
        self.points.iter().zip(&self.skin).map(pose).collect()
    }

    fn triangle(&self, points: &[Vec3], at: usize) -> Option<[Vec3; 3]> {
        let corner = |k: usize| points.get(*self.indices.get(at + k)? as usize).copied();
        Some([corner(0)?, corner(1)?, corner(2)?])
    }
}

/// One staged character's triangles, as it is dressed.
struct Ready {
    key: OutfitCacheKey,
    body: Solid,
    held: Vec<(HeldItem, Solid)>,
    ms: f32,
}

/// On a staged character's root: its triangles, or the task that makes them. Goes with [`OnStage`].
#[derive(Component, Default)]
pub struct StagePick {
    /// What it wears or holds changed since the last task began.
    wanted: bool,
    task: Option<Task<Result<Ready, String>>>,
    ready: Option<Ready>,
}

impl StagePick {
    /// What the last preparation took, milliseconds on a build thread; `None` while there is none, or an older outfit's.
    #[must_use]
    pub fn prepared_ms(&self) -> Option<f32> {
        self.ready.as_ref().filter(|_| !self.wanted && self.task.is_none()).map(|r| r.ms)
    }
}

type Staged<'a> = (Entity, Ref<'a, Character>, Ref<'a, CharacterBody>, Option<&'a mut StagePick>, Has<CharacterBuild>, Has<PendingSwap>);

/// One preparation per change of what a staged character wears or holds, after its own build is through.
pub(crate) fn prepare_picks(mut commands: Commands, characters: Option<Res<Characters>>, mut staged: Query<Staged, With<OnStage>>) {
    let Some(characters) = characters else { return };
    for (root, spec, body, pick, building, swapping) in &mut staged {
        let Some(mut pick) = pick else {
            commands.entity(root).try_insert(StagePick { wanted: true, ..StagePick::default() });
            continue;
        };
        // Two items that look the same share an outfit: the character changes then, its body does not.
        pick.wanted |= spec.is_changed() || body.is_changed();
        if pick.wanted && !building && !swapping {
            let (shared, spec, key) = (Arc::clone(&characters.shared), Character::clone(&spec), body.key.clone());
            pick.task = Some(AsyncComputeTaskPool::get().spawn(async move {
                let started = Instant::now();
                let built = shared.build(&spec, sf_character::View::ThirdPerson, key.bodies, key.roles, true)?;
                let Built { recipe, key, outfit, owners, held, .. } = built;
                let body = Solid::of_outfit(&outfit.ok_or("the outfit was not assembled")?, &owners);
                let held = recipe.held.into_iter().zip(held).filter_map(|(item, cooked)| Some((cooked?.solid(&item.item), item)));
                let held = held.map(|(solid, item)| (item, solid)).collect();
                Ok(Ready { key, body, held, ms: started.elapsed().as_secs_f32() * 1000.0 })
            }));
            pick.wanted = false;
        }
        if let Some(done) = pick.task.as_mut().and_then(|t| future::block_on(future::poll_once(t))) {
            pick.task = None;
            match done {
                Ok(ready) => {
                    log::debug!("stage pick: {} triangles ready in {:.1} ms, off the frame", ready.body.indices.len() / 3, ready.ms);
                    pick.ready = Some(ready);
                }
                Err(e) => log::warn!("stage pick: {e}; the body on the stage cannot be taken hold of"),
            }
        }
    }
}

type Copy<'a> = (&'a ViewCopy, &'a GlobalTransform, &'a Visibility, Option<&'a SkinnedMesh>);

/// Asks the staged characters what is drawn where.
#[derive(SystemParam)]
pub struct StagePicks<'w, 's> {
    staged: Query<'w, 's, (&'static CharacterBody, &'static StagePick, Option<&'static HeldProps>), With<OnStage>>,
    children: Query<'w, 's, &'static Children>,
    parents: Query<'w, 's, &'static ChildOf>,
    copies: Query<'w, 's, Copy<'static>, With<StageCopy>>,
    places: Query<'w, 's, &'static GlobalTransform>,
}

impl StagePicks<'_, '_> {
    /// The triangles of the staged character `root` where they were last drawn. `None` until what it wears now is prepared.
    #[must_use]
    pub fn pose(&self, root: Entity) -> Option<PosedBody<'_>> {
        let (dressed, pick, props) = self.staged.get(root).ok()?;
        let ready = pick.ready.as_ref().filter(|r| r.key == dressed.key)?;
        let shown: Vec<Copy> = self.children.iter_descendants(root).filter_map(|e| self.copies.get(e).ok()).filter(|c| *c.2 != Visibility::Hidden).collect();
        let on = |solid: &Solid, (_, place, _, skin): Copy| {
            if solid.skin.is_empty() {
                let place = place.affine();
                return solid.points.iter().map(|&p| place.transform_point3(p)).collect();
            }
            let joint = |&j: &Entity| self.places.get(j).map(GlobalTransform::affine).unwrap_or_default();
            solid.skinned(&skin.map(|s| s.joints.iter().map(joint).collect::<Vec<_>>()).unwrap_or_default())
        };
        let mut solids = Vec::with_capacity(1 + ready.held.len());
        // Every mesh of the outfit has the same palette.
        if let Some(&copy) = shown.iter().find(|c| dressed.meshes.contains(&c.0.source)) {
            solids.push((&ready.body, on(&ready.body, copy)));
        }
        for (item, solid) in &ready.held {
            let Some(prop) = props.and_then(|p| p.props.iter().find(|p| p.item == *item)) else { continue };
            let its = |c: &&Copy| self.parents.get(c.0.source).is_ok_and(|p| p.parent() == prop.entity);
            if let Some(&copy) = shown.iter().find(its) {
                solids.push((solid, on(solid, copy)));
            }
        }
        Some(PosedBody { solids })
    }
}

/// A staged character's triangles in the world at one moment.
pub struct PosedBody<'a> {
    solids: Vec<(&'a Solid, Vec<Vec3>)>,
}

/// What a ray met first.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PickHit<'a> {
    /// The worn or held item's record; `None`: the bare body.
    pub owner: Option<&'a RecordId>,
    /// In lengths of the ray's direction.
    pub distance: f32,
}

impl PosedBody<'_> {
    /// The nearest triangle in the ray's way that is drawn from there (a one-sided one shows its front only).
    #[must_use]
    pub fn hit(&self, from: Vec3, toward: Vec3) -> Option<PickHit<'_>> {
        let mut nearest: Option<PickHit> = None;
        for (solid, points) in &self.solids {
            for run in &solid.runs {
                for at in run.indices.clone().step_by(3) {
                    let Some(distance) = solid.triangle(points, at).and_then(|t| meets(from, toward, t, run.double_sided)) else { continue };
                    if nearest.is_none_or(|n| distance < n.distance) {
                        nearest = Some(PickHit { owner: run.owner.as_ref(), distance });
                    }
                }
            }
        }
        nearest
    }

    /// Every triangle of the body, its clothes and what it holds.
    pub fn triangles(&self) -> impl Iterator<Item = [Vec3; 3]> + '_ {
        self.solids.iter().flat_map(|(solid, points)| (0..solid.indices.len()).step_by(3).filter_map(move |at| solid.triangle(points, at)))
    }
}

/// How far along the ray the triangle is (Möller and Trumbore 1997). Its front is the side it winds counter-clockwise on.
fn meets(from: Vec3, toward: Vec3, corners: [Vec3; 3], double_sided: bool) -> Option<f32> {
    let edges = [corners[1] - corners[0], corners[2] - corners[0]];
    let across = toward.cross(edges[1]);
    let facing = edges[0].dot(across);
    if facing == 0.0 || (facing < 0.0 && !double_sided) {
        return None;
    }
    let to = from - corners[0];
    let side = to.cross(edges[0]);
    let (first, second) = (to.dot(across) / facing, toward.dot(side) / facing);
    let far = edges[1].dot(side) / facing;
    (first >= 0.0 && second >= 0.0 && first + second <= 1.0 && far > 0.0).then_some(far)
}
