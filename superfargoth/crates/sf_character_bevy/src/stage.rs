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
//!
//! Held things are on the stage as the character's world readiness has them, or as [`StageReadiness`] says: a weapon put away
//! in the world can be out here.
//!
//! With a [`StageDouble`] beside it the copies follow a double that moves on its own (module `stage_double`).

use bevy_camera::visibility::{RenderLayers, Visibility};
use bevy_ecs::prelude::*;
use bevy_mesh::Mesh3d;
use bevy_mesh::skinning::SkinnedMesh;
use bevy_pbr::{MeshMaterial3d, StandardMaterial};
use bevy_transform::components::GlobalTransform;
use sf_character::Readiness;
use sf_skin_bevy::Undressed;
use sf_view_bevy::Offscreen;

use crate::held::HeldProps;
use crate::pick::StagePick;
use crate::roles::{Source, ViewCopy, spawn_copy};
use crate::stage_double::{Parents, Places, StageDouble};

/// On a character's root: draw it on these layers too. Take it off and the copies go.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct OnStage(pub RenderLayers);

/// On a character's root, beside [`OnStage`]: the stage shows what it holds at this readiness, whatever its
/// [`crate::CharacterReadiness`]; the props in the world stay as they are. Which are hidden then is their own record's rule
/// ([`sf_character::HeldItem::mount`]). Their place follows it on a [`StageDouble`] only: without one a copy hangs where its
/// prop does. Goes with [`OnStage`].
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct StageReadiness(pub Readiness);

/// A copy made for [`OnStage`].
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StageCopy;

/// When the copies follow their parts, in `PostUpdate`.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct StageCopySystems;

type Part = (With<Mesh3d>, Or<(With<MeshMaterial3d<StandardMaterial>>, With<Undressed>)>, Without<ViewCopy>);

/// Whether a character is on the stage, or left it this frame (its copies and its double still have to go).
pub(crate) fn stage_in_use(staged: Query<(), With<OnStage>>, mut gone: RemovedComponents<OnStage>) -> bool {
    // Read every frame: one that left while another stays must not count again later.
    let left = gone.read().count() > 0;
    left || !staged.is_empty()
}

/// Every mesh of a staged character has its copy; the copies of a character that left the stage go. It runs in [`StageCopySystems`]. A crate
/// that puts new meshes under a staged entity later in the frame than that runs it once more behind them.
#[allow(clippy::too_many_arguments, clippy::type_complexity)] // system parameters
pub fn sync_stage_copies(
    mut commands: Commands,
    mut staged: Query<(Entity, &OnStage, Option<&mut StageDouble>, Option<&StageReadiness>, Option<&HeldProps>)>,
    mut gone: RemovedComponents<OnStage>,
    children: Query<&Children>,
    (parents, places): (Parents, Places),
    skins: Query<Ref<SkinnedMesh>>,
    parts: Query<(Source<'_>, Option<&GlobalTransform>), Part>,
    visibility: Query<&Visibility, Without<StageCopy>>,
    mut copies: Query<(&mut Visibility, &RenderLayers), With<StageCopy>>,
) {
    for root in gone.read().filter(|&e| !staged.contains(e)) {
        for copy in children.iter_descendants(root).filter(|&e| copies.contains(e)) {
            commands.entity(copy).try_despawn();
        }
        commands.entity(root).try_remove::<(StageDouble, StagePick, StageReadiness)>();
    }
    for (root, on, mut double, readiness, props) in &mut staged {
        // Whether a held thing is put away on the stage; `None` for anything else.
        let away = |e: Entity| {
            let readiness = readiness?.0;
            props?.props.iter().find(|p| p.entity == e).map(|p| p.at(readiness).is_none())
        };
        let mut double = double.as_mut().and_then(|d| d.bypass_change_detection().0.as_mut());
        for part in children.iter_descendants(root) {
            let Ok((source, place)) = parts.get(part) else { continue };
            let hidden = std::iter::once(part)
                .chain(parents.iter_ancestors(part))
                .take_while(|&e| e != root)
                .any(|e| away(e).unwrap_or_else(|| visibility.get(e).is_ok_and(|v| *v == Visibility::Hidden)));
            let want = if hidden { Visibility::Hidden } else { Visibility::Visible };
            let mut copy = children.get(part).ok().and_then(|c| c.iter().find(|&c| copies.contains(c)));
            if let Some(double) = &double {
                // One made before the double came follows the world's body.
                if let Some(old) = copy {
                    commands.entity(old).try_despawn();
                }
                copy = double.copy(part);
            }
            let skin = skins.get(part).ok();
            if let Some((copy, (mut shown, layers))) = copy.and_then(|c| Some((c, copies.get_mut(c).ok()?))) {
                shown.set_if_neq(want);
                if *layers != on.0 {
                    commands.entity(copy).try_insert(on.0.clone());
                }
                if let (Some(double), Some(skin)) = (&mut double, skin.filter(Ref::is_changed)) {
                    double.dress(&mut commands, copy, &skin, &parents, &places);
                }
            } else {
                let copy = spawn_copy(&mut commands, part, source, on.0.clone(), false);
                // Where its part is, also when it comes after this frame's transforms.
                commands.entity(copy).insert((StageCopy, Offscreen, want, place.copied().unwrap_or_default()));
                if let Some(double) = &mut double {
                    double.take(&mut commands, part, copy, skin.as_deref(), &parents, &places);
                }
            }
        }
    }
}
