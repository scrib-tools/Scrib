//! Plants without an entity each (`scatter.batched`): the plants of one streaming cell that share a mesh are slots of one GPU instance
//! batch (`GpuBatchedMesh3d`), culled and faded one by one on the graphics card.
//!
//! A batch is a child of its cell's level group, so it is shown, parked and gone with it. Not moved: a slot stands in the space the renderer
//! draws in, so when the origin shifts every slot of the cell is sent again, in the same frame. The slots of a cell come in over several
//! frames; what came since the last frame is sent, not the whole.

use bevy_asset::Handle;
use bevy_camera::visibility::RenderLayers;
use bevy_ecs::prelude::*;
use bevy_math::{Mat3, Vec3};
use bevy_mesh::Mesh;
use bevy_pbr::gpu_instance_batch::{GpuBatchInstanceFade, GpuBatchedMesh3d, instance_fade_tag};
use bevy_pbr::{MeshMaterial3d, StandardMaterial};
use bevy_transform::components::{GlobalTransform, Transform};
use sf_bigworld_bevy::upload::{SLOT_BYTES, SlotUploads, SlotWrite, WriteTarget, push_slot};

/// Smallest batch, slots; it doubles as needed.
// tunables: const (layout: how a buffer grows)
const FIRST_CAPACITY: u32 = 32;
/// Past this a slot cannot say where it ends (`instance_fade_tag`: 16 bits in sixteenths of a metre).
// tunables: const (format: the largest distance of a tag)
const FARTHEST_M: f32 = 4095.0;

/// On every batch of plants. The game adds what its own systems want of a caster to it.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct PlantBatch;

/// On a cell's level group: its plants.
#[derive(Component, Default)]
pub(crate) struct PlantSlots {
    kinds: Vec<Kind>,
    /// Where the group stood when its slots were sent.
    at: Vec3,
}

struct Kind {
    mesh: Handle<Mesh>,
    material: Handle<StandardMaterial>,
    layers: RenderLayers,
    /// Whether its plants end somewhere: they carry the distances.
    fades: bool,
    /// In the cell.
    slots: Vec<u8>,
    batch: Option<Entity>,
    capacity: u32,
    /// Bytes of `slots` that are queued or on the card.
    sent: usize,
}

/// One plant for [`add`].
pub(crate) struct Plant<'a> {
    pub mesh: &'a Handle<Mesh>,
    pub material: &'a Handle<StandardMaterial>,
    pub layers: &'a RenderLayers,
    /// In the cell.
    pub at: Transform,
    /// Whole up to the first distance, gone past the second, m.
    pub ends: [f32; 2],
}

/// Puts a plant into the batches of the level group over `parent`, a spawn batch of the streaming.
pub(crate) fn add(world: &mut World, parent: Entity, plant: &Plant<'_>) {
    let group = world.get::<ChildOf>(parent).map_or(parent, ChildOf::parent);
    let Ok(mut group) = world.get_entity_mut(group) else { return };
    if !group.contains::<PlantSlots>() {
        group.insert(PlantSlots::default());
    }
    let Some(mut kinds) = group.get_mut::<PlantSlots>() else { return };
    let fades = plant.ends[1] <= FARTHEST_M;
    let same = |k: &Kind| k.mesh == *plant.mesh && k.fades == fades && k.material == *plant.material && k.layers == *plant.layers;
    let kind = if let Some(i) = kinds.kinds.iter().position(same) {
        i
    } else {
        kinds.kinds.push(Kind {
            mesh: plant.mesh.clone(),
            material: plant.material.clone(),
            layers: plant.layers.clone(),
            fades,
            slots: Vec::new(),
            batch: None,
            capacity: 0,
            sent: 0,
        });
        kinds.kinds.len() - 1
    };
    let tag = if fades { instance_fade_tag(plant.ends[0], plant.ends[1]) } else { 0 };
    let t = &plant.at;
    push_slot(&mut kinds.kinds[kind].slots, Mat3::from_quat(t.rotation) * Mat3::from_diagonal(t.scale), t.translation, tag);
}

/// Gives every kind its batch, large enough, and sends what is new, or everything where the group moved. After the transforms of the frame.
pub(crate) fn send(mut groups: Query<(Entity, Ref<GlobalTransform>, &mut PlantSlots)>, mut commands: Commands, mut uploads: ResMut<SlotUploads>) {
    for (group, transform, mut slots) in &mut groups {
        if !slots.is_changed() && !transform.is_changed() {
            continue;
        }
        let at = transform.translation();
        let slots = slots.bypass_change_detection();
        let moved = slots.at != at;
        slots.at = at;
        for kind in &mut slots.kinds {
            if moved {
                kind.sent = 0;
            }
            if kind.sent == kind.slots.len() {
                continue;
            }
            let count = u32::try_from(kind.slots.len() / SLOT_BYTES).unwrap_or(u32::MAX);
            if count > kind.capacity {
                kind.capacity = count.next_power_of_two().max(FIRST_CAPACITY);
                let mesh = GpuBatchedMesh3d { mesh: kind.mesh.clone(), max_capacity: kind.capacity, ranges: Vec::new() };
                // Another capacity is another entity: a new, empty buffer that nothing older is still written to.
                if let Some(old) = kind.batch.take() {
                    uploads.drop_target(WriteTarget::Batch(old));
                    commands.entity(old).despawn();
                }
                let mut batch = commands.spawn((mesh, MeshMaterial3d(kind.material.clone()), kind.layers.clone(), PlantBatch, ChildOf(group)));
                if kind.fades {
                    batch.insert(GpuBatchInstanceFade);
                }
                kind.batch = Some(batch.id());
                kind.sent = 0;
            }
            let Some(batch) = kind.batch else { continue };
            let mut bytes = kind.slots[kind.sent..].to_vec();
            for slot in bytes.as_chunks_mut::<SLOT_BYTES>().0 {
                shift(slot, at);
            }
            uploads.0.push(SlotWrite { target: WriteTarget::Batch(batch), offset: kind.sent as u64, bytes });
            kind.sent = kind.slots.len();
        }
    }
}

/// Moves a slot: the last number of each of its three rows.
fn shift(slot: &mut [u8; SLOT_BYTES], by: Vec3) {
    for (row, by) in by.to_array().into_iter().enumerate() {
        let at = &mut slot.as_chunks_mut::<4>().0[row * 4 + 3];
        *at = (f32::from_le_bytes(*at) + by).to_le_bytes();
    }
}

/// How many plants the batches hold, for tests and the log.
#[must_use]
pub fn batched_plants(world: &mut World) -> usize {
    world.query::<&PlantSlots>().iter(world).flat_map(|k| &k.kinds).map(|k| k.slots.len() / SLOT_BYTES).sum()
}
