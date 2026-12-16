//! Stage copies: a character drawn a second time, by a camera that shows nothing else (`sf_stage_bevy`, the
//! inventory's dressing view).
//!
//! While [`OnStage`] is on a character's root, every mesh of its body, its clothes and what it holds has a
//! [`StageCopy`]: a [`ViewCopy`] on the stage's layers, so it shares mesh, material and joints and follows them. The
//! world's own picture does not change: no part is re-layered, and no light of the world reaches the copies.
//!
//! A copy is seen whatever its *character* does: in first person the head is on no camera's layer, and a camera
//! pressed against the body hides the whole of it. Only what is hidden on its own (a held thing whose model is not
//! there yet) stays hidden here too.

use bevy_camera::visibility::{RenderLayers, Visibility};
use bevy_ecs::prelude::*;
use bevy_mesh::Mesh3d;
use bevy_pbr::{MeshMaterial3d, StandardMaterial};
use bevy_transform::components::GlobalTransform;
use sf_view_bevy::Offscreen;

use crate::roles::{Source, ViewCopy, spawn_copy};

/// On a character's root: draw it on these layers too. Take it off and the copies go.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct OnStage(pub RenderLayers);

/// A copy made for [`OnStage`].
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StageCopy;

/// When the copies follow their parts, in `PostUpdate`.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct StageCopySystems;

type Part = (With<Mesh3d>, With<MeshMaterial3d<StandardMaterial>>, Without<ViewCopy>);

/// Every mesh of a staged character has its copy; the copies of a character that left the stage go.
#[allow(clippy::too_many_arguments, clippy::type_complexity)] // system parameters
pub(crate) fn sync_stage_copies(
    mut commands: Commands,
    staged: Query<(Entity, &OnStage)>,
    mut gone: RemovedComponents<OnStage>,
    children: Query<&Children>,
    parents: Query<&ChildOf>,
    parts: Query<(Source<'_>, Option<&GlobalTransform>), Part>,
    visibility: Query<&Visibility, Without<StageCopy>>,
    mut copies: Query<(&mut Visibility, &RenderLayers), With<StageCopy>>,
) {
    for root in gone.read().filter(|&e| !staged.contains(e)) {
        for copy in children.iter_descendants(root).filter(|&e| copies.contains(e)) {
            commands.entity(copy).try_despawn();
        }
    }
    for (root, on) in &staged {
        for part in children.iter_descendants(root) {
            let Ok((source, place)) = parts.get(part) else { continue };
            let hidden = std::iter::once(part)
                .chain(parents.iter_ancestors(part))
                .take_while(|&e| e != root)
                .any(|e| visibility.get(e).is_ok_and(|v| *v == Visibility::Hidden));
            let want = if hidden { Visibility::Hidden } else { Visibility::Visible };
            let copy = children.get(part).ok().and_then(|c| c.iter().find(|&c| copies.contains(c)));
            if let Some((copy, (mut shown, layers))) = copy.and_then(|c| Some((c, copies.get_mut(c).ok()?))) {
                shown.set_if_neq(want);
                if *layers != on.0 {
                    commands.entity(copy).try_insert(on.0.clone());
                }
            } else {
                let copy = spawn_copy(&mut commands, part, source, on.0.clone(), false);
                // Where its part is, also when it comes after this frame's transforms.
                commands.entity(copy).insert((StageCopy, Offscreen, want, place.copied().unwrap_or_default()));
            }
        }
    }
}
