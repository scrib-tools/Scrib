//! Pipeline warm-up W4b3 (`docs/specs/pipeline-warmup.md` §5.3 door row, §5.4): the reveal's
//! shown set, the resident meshes within the reveal radius (all of them, not only the
//! camera-visible ones), precached under [`RESIDENT_TAG`]; the reveal gate holds on it.
//!
//! While a reveal holds, every frame, each mesh entity drawn with a registered material
//! (`StandardMaterial` by default; a game adds its own with [`add_resident_material`]) that is
//! within [`ResidentWarmup::radius_m`] of the hold's focus ([`RevealGate::focus`]) and not hidden
//! becomes a [`Specimen`] from its real mesh, material and entity flags ([`specimen_flags`]:
//! shadow caster, visibility-range dither, lightmap, previous skin/morph when skinned/morphed, so
//! `plan_specimen` plans the previous-frame subsets), once per distinct (mesh, material, flags) per
//! hold. A `StandardMaterial` whose textures still load waits (counted pending); one whose texture,
//! mesh or material never arrives (failed, or nothing loads it: `catalog_warm::arrival`) is skipped
//! (it can never draw).
//!
//! BG-223 (UE5 PSO precaching waits only for the PSOs of components still there to draw): the hold
//! counts a requested specimen only while it is *live*, i.e. the last scan found a shown entity
//! within the radius drawing it with assets that can still arrive. A specimen whose entity was
//! despawned, hidden, moved away or given another material, or whose asset failed, stays in the
//! render world's queue (it may still compile) but no longer holds the reveal. The cap warning and
//! the `warmup: reveal` line name the first live pending ones ([`ResidentWarmup::describe`]). The tag of the previous reveal is released when
//! a new hold begins (its pipelines stay compiled; a capped reveal's leftovers keep compiling in
//! play until then). Content the catalog covered is a hash hit, so the shown set costs only what
//! the catalog has not compiled yet; the catalog itself compiles in the background
//! ([`crate::Precache::set_background`]).
//!
//! GPU-batched statics (`GpuBatchedMesh3d`, no `Mesh3d`) are not scanned: their batch entities draw
//! in every view, so the gate's draw terms already hold on them.
//! Industry: UE5 PSO precaching (`PSOPrecache` at component load; the loading screen waits for the
//! "required" PSOs of what it shows).

use std::collections::HashSet;

use bevy_app::{App, PostUpdate};
use bevy_asset::{AssetId, AssetServer, Assets, UntypedAssetId};
use bevy_camera::visibility::{InheritedVisibility, VisibilityRange};
use bevy_ecs::prelude::*;
use bevy_image::Image;
use bevy_light::NotShadowCaster;
use bevy_math::Vec3;
use bevy_mesh::morph::MeshMorphWeights;
use bevy_mesh::skinning::SkinnedMesh;
use bevy_mesh::{Mesh, Mesh3d};
use bevy_pbr::{Lightmap, Material, MeshMaterial3d, StandardMaterial};
use bevy_transform::components::GlobalTransform;

use crate::catalog_warm::{Arrival, arrival, texture_handles};
use crate::precache::{Precache, Progress, Specimen, specimen_flags};
use crate::reveal::RevealGate;

/// The precache tag of the reveal's shown set.
pub const RESIDENT_TAG: &str = "resident";

/// Live pending specimens (and textures) the log names at most.
const DESCRIBED: usize = 3; // tunables: const (log format)

/// The scan systems (`PostUpdate`, after transform propagation).
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct ResidentScan;

/// The shown set of the reveal in progress (see the module docs). `WorldStreamingPlugin` adds it.
#[derive(Resource, Debug, Default)]
pub struct ResidentWarmup {
    /// Meshes this close to the reveal's focus are requested, meters; `None`: the gate's
    /// [`RevealGate::radius_m`].
    pub radius_m: Option<f32>,
    hold: Option<ResidentHold>,
}

/// A specimen's identity: mesh, material, entity flag bits.
type Key = (AssetId<Mesh>, UntypedAssetId, u8);

fn key_of(s: &Specimen) -> Key {
    (s.mesh, s.material, s.flags.bits())
}

#[derive(Debug, Default)]
struct ResidentHold {
    /// A reveal holds (false: the last hold's counts, kept for the log until the next one).
    active: bool,
    /// Specimens requested in this hold.
    requested: HashSet<Key>,
    /// Keys a shown entity in range draws with assets that can still arrive, this frame's scan.
    present: HashSet<Key>,
    /// `present` of the last frame a scan ran: the live set the hold counts.
    live: HashSet<Key>,
    /// A scan ran this frame (it had a focus).
    scanned: bool,
    /// Entities in range whose material textures were still loading, this frame's scan.
    textures_waiting: usize,
    /// The first few textures still loading, this frame's scan.
    textures_examples: Vec<UntypedAssetId>,
    /// Distinct keys skipped in this hold because an asset never arrives.
    never: HashSet<Key>,
}

impl ResidentWarmup {
    /// Shown-set specimens a reveal waits for: materials whose textures still load, specimens not
    /// reported on by the render world yet, then the [`RESIDENT_TAG`]'s reported specimens waiting
    /// for assets, queued or compiling that are still live (`0` with no hold).
    #[must_use]
    pub fn pending(&self, precache: Option<&Precache>) -> usize {
        let Some(hold) = self.hold.as_ref().filter(|h| h.active) else { return 0 };
        let tag = precache.map_or(0, |p| {
            let live = p.pending_specimens(RESIDENT_TAG).iter().filter(|(s, _)| hold.live.contains(&key_of(s))).count();
            p.unreported(RESIDENT_TAG) as usize + live
        });
        hold.textures_waiting + tag
    }

    /// What the hold waits for, for the cap warning and the `warmup: reveal` line: `textures 1,
    /// not reported 0, assets 1, queued 0, compiling 0 (not drawn 2, never arrive 1); waiting:
    /// assets mesh "a.nif#Mesh0" material "b" ...` (empty with no hold).
    #[must_use]
    pub fn describe(&self, precache: Option<&Precache>, server: Option<&AssetServer>) -> String {
        let Some(hold) = self.hold.as_ref() else { return String::new() };
        let name = |id: UntypedAssetId| match server.and_then(|s| s.get_path(id)) {
            Some(path) => format!("\"{path}\""),
            None => format!("{id}"),
        };
        let (mut assets, mut queued, mut compiling, mut dropped) = (0, 0, 0, 0);
        let mut examples = Vec::new();
        let unreported = precache.map_or(0, |p| p.unreported(RESIDENT_TAG));
        for (s, progress) in precache.map(|p| p.pending_specimens(RESIDENT_TAG)).unwrap_or_default() {
            if !hold.live.contains(&key_of(&s)) {
                dropped += 1;
                continue;
            }
            match progress {
                Progress::PendingAssets => assets += 1,
                Progress::Queued => queued += 1,
                _ => compiling += 1,
            }
            if examples.len() < DESCRIBED {
                let term = match progress {
                    Progress::PendingAssets => "assets",
                    Progress::Queued => "queued",
                    _ => "compiling",
                };
                examples.push(format!("{term} mesh {} material {} flags {:#04x}", name(s.mesh.untyped()), name(s.material), s.flags.bits()));
            }
        }
        examples.extend(hold.textures_examples.iter().take(DESCRIBED).map(|&t| format!("texture {} loading", name(t))));
        let mut text = format!(
            "textures {}, not reported {unreported}, assets {assets}, queued {queued}, compiling {compiling} (not drawn {dropped}, never arrive {})",
            hold.textures_waiting,
            hold.never.len()
        );
        if !examples.is_empty() {
            text.push_str("; waiting: ");
            text.push_str(&examples.join(", "));
        }
        text
    }

    /// Distinct specimens requested in the hold in progress (or the last one, until a new hold).
    #[must_use]
    pub fn requested(&self) -> usize {
        self.hold.as_ref().map_or(0, |h| h.requested.len())
    }

    /// Specimens skipped in this hold because a texture, the mesh or the material never arrives.
    #[must_use]
    pub fn failed(&self) -> usize {
        self.hold.as_ref().map_or(0, |h| h.never.len())
    }

    /// Whether a hold's shown set is being gathered.
    #[must_use]
    pub fn is_active(&self) -> bool {
        self.hold.as_ref().is_some_and(|h| h.active)
    }
}

/// Scans entities drawn with `M` for the shown set (`StandardMaterial` is registered by
/// `WorldStreamingPlugin`; a game adds its own mesh materials, e.g. terrain, water).
pub fn add_resident_material<M: Material>(app: &mut App) {
    app.add_systems(PostUpdate, scan_resident::<M>.in_set(ResidentScan).run_if(resident_holding));
}

pub(crate) fn resident_holding(warm: Option<Res<ResidentWarmup>>) -> bool {
    warm.is_some_and(|w| w.is_active())
}

/// Starts a hold's shown set when a reveal hold begins (releasing the previous reveal's tag) and
/// ends it when the hold ends (its counts stay for the log until the next one); keeps the last
/// scan's keys as the live set and resets the per-frame counts. Before [`ResidentScan`].
#[allow(clippy::needless_pass_by_value)] // system params
pub(crate) fn begin_resident_frame(mut warm: ResMut<ResidentWarmup>, gate: Option<Res<RevealGate>>, precache: Option<Res<Precache>>) {
    let holding = gate.is_some_and(|g| g.is_holding());
    if holding && !warm.is_active() {
        if let Some(precache) = &precache {
            precache.release(RESIDENT_TAG);
        }
        warm.hold = Some(ResidentHold { active: true, ..ResidentHold::default() });
    } else if let Some(hold) = warm.hold.as_mut() {
        if std::mem::take(&mut hold.scanned) {
            hold.live = std::mem::take(&mut hold.present);
        } else {
            hold.present.clear();
        }
        hold.textures_waiting = 0;
        hold.textures_examples.clear();
        hold.active &= holding;
    }
}

type ResidentQuery<'w, 's, M> = Query<
    'w,
    's,
    (
        &'static Mesh3d,
        &'static MeshMaterial3d<M>,
        &'static GlobalTransform,
        &'static InheritedVisibility,
        Has<NotShadowCaster>,
        Option<&'static VisibilityRange>,
        Option<&'static Lightmap>,
        Has<SkinnedMesh>,
        Has<MeshMorphWeights>,
    ),
>;

/// The assets the scan reads to tell whether a specimen can still draw.
#[derive(bevy_ecs::system::SystemParam)]
pub(crate) struct ResidentAssets<'w, M: Material> {
    meshes: Option<Res<'w, Assets<Mesh>>>,
    materials: Option<Res<'w, Assets<M>>>,
    standard: Option<Res<'w, Assets<StandardMaterial>>>,
    images: Option<Res<'w, Assets<Image>>>,
    server: Option<Res<'w, AssetServer>>,
}

impl<M: Material> ResidentAssets<'_, M> {
    /// The mesh and material arrive (or are in), and a `StandardMaterial`'s textures: the worst of
    /// them, with the first texture still loading.
    fn arrival(&self, mesh: AssetId<Mesh>, material: AssetId<M>) -> (Arrival, Option<UntypedAssetId>) {
        let Some(server) = &self.server else { return (Arrival::Ready, None) };
        let mesh = arrival(server, mesh, self.meshes.as_ref().is_none_or(|m| m.contains(mesh)));
        let material_in = self.materials.as_ref().is_none_or(|m| m.contains(material));
        let own = arrival(server, material, material_in);
        if mesh == Arrival::Never || own == Arrival::Never {
            return (Arrival::Never, None);
        }
        // `StandardMaterial` textures: one still loading waits (not requested yet).
        let (Ok(id), Some(standard), Some(images)) = (material.untyped().try_typed::<StandardMaterial>(), &self.standard, &self.images) else {
            return (worst(mesh, own), None);
        };
        let Some(m) = standard.get(id) else { return (worst(mesh, own), None) };
        let mut loading = None;
        for handle in texture_handles(m) {
            match arrival(server, handle.id(), images.contains(handle.id())) {
                Arrival::Never => return (Arrival::Never, None),
                Arrival::Loading => loading = loading.or(Some(handle.id().untyped())),
                Arrival::Ready => {}
            }
        }
        match loading {
            Some(t) => (Arrival::Loading, Some(t)),
            None => (worst(mesh, own), None),
        }
    }
}

fn worst(a: Arrival, b: Arrival) -> Arrival {
    match (a, b) {
        (Arrival::Never, _) | (_, Arrival::Never) => Arrival::Never,
        (Arrival::Loading, _) | (_, Arrival::Loading) => Arrival::Loading,
        _ => Arrival::Ready,
    }
}

/// One frame of the shown set for entities drawn with `M` (`StandardMaterial`: textures checked).
#[allow(clippy::needless_pass_by_value)] // system params
pub(crate) fn scan_resident<M: Material>(
    mut warm: ResMut<ResidentWarmup>,
    gate: Option<Res<RevealGate>>,
    precache: Option<Res<Precache>>,
    query: ResidentQuery<M>,
    assets: ResidentAssets<M>,
) {
    let Some(gate) = gate.filter(|g| g.is_holding()) else { return };
    let Some(focus) = gate.focus().map(Vec3::from_array) else { return };
    let radius = warm.radius_m.unwrap_or(gate.radius_m);
    let Some(hold) = warm.hold.as_mut().filter(|h| h.active) else { return };
    hold.scanned = true;
    let r2 = radius * radius;
    let mut specimens = Vec::new();
    for (mesh, material, at, inherited, no_shadow, range, lightmap, skinned, morphed) in &query {
        if !inherited.get() || at.translation().distance_squared(focus) > r2 {
            continue;
        }
        let flags = specimen_flags(!no_shadow, range, lightmap, skinned, morphed);
        let key = (mesh.id(), material.id().untyped(), flags.bits());
        if hold.present.contains(&key) {
            continue;
        }
        // A textured `StandardMaterial` still loading waits; a mesh or material still loading
        // is requested (the render world waits for it); one that never arrives is skipped.
        match assets.arrival(mesh.id(), material.id()) {
            (Arrival::Never, _) => {
                hold.never.insert(key);
            }
            (Arrival::Loading, Some(texture)) => {
                hold.textures_waiting += 1;
                if hold.textures_examples.len() < DESCRIBED && !hold.textures_examples.contains(&texture) {
                    hold.textures_examples.push(texture);
                }
            }
            (Arrival::Loading | Arrival::Ready, _) => {
                hold.present.insert(key);
                hold.never.remove(&key);
                if hold.requested.insert(key) {
                    specimens.push(Specimen { mesh: mesh.id(), material: key.1, flags });
                }
            }
        }
    }
    if specimens.is_empty() {
        return;
    }
    if let Some(precache) = precache.filter(|p| p.is_rendered()) {
        precache.request(specimens, RESIDENT_TAG);
    }
}

#[cfg(test)]
#[path = "resident_warm_tests.rs"]
mod tests;
