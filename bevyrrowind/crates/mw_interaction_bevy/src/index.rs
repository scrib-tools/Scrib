//! Census furniture and breakables into the slot index as cells enter and leave R0 (crate docs,
//! "Index" and "Breakables").

use std::collections::BTreeMap;
use std::sync::{Arc, PoisonError};

use bevy_asset::{AssetServer, UntypedHandle};
use bevy_camera::visibility::Visibility;
use bevy_ecs::prelude::*;
use bevy_log::info;
use bevy_math::Vec3;
use bevy_transform::components::Transform;
use sf_coords::WorldTransform;
use sf_interaction::{Frame, InteractableDef, InvalidReason};
use sf_interaction_bevy::{Furniture, FurniturePivot, FurnitureRested, IndexChange, InteractionData, MotionPivot, MotionPivots, Mover, Movers, motion};
use sf_physics_bevy::PhysicsBodySource;
use sf_records::RecordId;
use sf_tunables_bevy::{Id, Tunables};
use sf_world::{IndexedPlacement, Placement, PlacementClass, PlacementId};
use sf_world_bevy::{ActivateCx, LoadedModel, PlacementSpawner, PlacementSpawners, SpawnCx, WorldOverlay};
use smallvec::SmallVec;

use crate::FurnitureDefs;
use crate::data::{Change, change, keys_of};

/// `mw.rules.interaction.sit` (`mw_interaction::tunables::SIT`), read live.
#[derive(Resource, Clone, Copy, Debug)]
pub struct SitSwitch(pub Id<bool>);

/// One resident placement of a hooked class (with a def or not: a data reload may give it one).
#[derive(Clone, Debug)]
struct Resident {
    /// Its furniture def (with its destructible when it breaks too).
    furniture: Option<Arc<InteractableDef>>,
    /// A breakable's def without its furniture (indexed while sitting is off; code defs only).
    bare: Option<Arc<InteractableDef>>,
    /// The slot keys of a data-resolved `furniture` (`None`: the code def).
    keys: Option<Arc<[String]>>,
    /// The placement (its facts for a re-resolve).
    placement: Placement,
    object: Frame,
    /// Its model's extent (the debris fallback, `crate::debris`).
    extent: Extent,
    owner: Entity,
    /// The sit switch when it was last (re-)inserted.
    sit: bool,
}

/// A resident placement's size, as the index knows it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Extent {
    /// The placement's scale (its largest axis; Morrowind scales uniformly).
    pub scale: f32,
    /// The model's half diagonal at scale 1, m (`IndexedPlacement::radius` divided by the scale;
    /// 0 without a model).
    pub radius_m: f32,
}

impl Extent {
    fn of(placement: &IndexedPlacement) -> Self {
        let scale = placement.placement.transform.scale.max_element();
        let radius_m = if scale > 0.0 { placement.radius / scale } else { 0.0 };
        Self { scale, radius_m }
    }
}

/// A resident's defs (from [`defs_of`]).
struct Defs {
    furniture: Option<Arc<InteractableDef>>,
    bare: Option<Arc<InteractableDef>>,
    keys: Option<Arc<[String]>>,
}

impl Resident {
    /// The def indexed while the sit switch is `sit`, with its disabled slots: a code def's
    /// furniture with sitting on, else a breakable's own (none: not indexed); a data def keeps its
    /// other uses with its `Pose` slots disabled (adapter "Defs from data", Classic).
    fn def(&self, sit: bool) -> Option<(&Arc<InteractableDef>, SmallVec<[u8; 4]>)> {
        if self.keys.is_some() {
            let def = self.furniture.as_ref()?;
            if sit {
                return Some((def, SmallVec::new()));
            }
            let off = crate::data::pose_slots(def);
            return crate::data::uses_without(def, &off).then_some((def, off));
        }
        let def = if sit { self.furniture.as_ref().or(self.bare.as_ref()) } else { self.bare.as_ref() };
        def.map(|d| (d, SmallVec::new()))
    }

    fn with(&self, defs: Defs) -> Self {
        Self { furniture: defs.furniture, bare: defs.bare, keys: defs.keys, ..self.clone() }
    }
}

/// Every R0 placement of the hooked classes, indexed or not (the sit switch and a data reload
/// re-insert them).
#[derive(Resource, Clone, Debug, Default)]
pub struct ResidentFurniture(BTreeMap<PlacementId, Resident>);

impl ResidentFurniture {
    /// Resident furniture placements.
    #[must_use]
    pub fn len(&self) -> usize {
        self.0.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Whether `placement` is in the index.
    #[must_use]
    pub fn indexed(&self, placement: PlacementId) -> bool {
        self.0.get(&placement).is_some_and(|r| r.def(r.sit).is_some())
    }

    /// `placement`'s size when it is resident.
    #[must_use]
    pub fn extent(&self, placement: PlacementId) -> Option<Extent> {
        self.0.get(&placement).map(|r| r.extent)
    }
}

/// Indexed placements per activated cell since the last log line.
#[derive(Resource, Default)]
pub(crate) struct IndexLog(BTreeMap<(String, [i32; 3]), u32>);

/// The index frame of a placement: its world transform narrowed to f32 metres (the action body's
/// space, `sf_interaction_bevy::seat`). The scale is not applied: defs are measured on the model
/// at scale 1.
pub(crate) fn frame_of(t: &WorldTransform) -> Frame {
    Frame { translation: t.pos.to_f64().as_vec3(), rotation: t.rotation }
}

fn insert(placement: PlacementId, r: &Resident, def: &Arc<InteractableDef>, disabled: SmallVec<[u8; 4]>) -> IndexChange {
    IndexChange::Insert { placement, def: Arc::clone(def), object: r.object, owner: r.owner, disabled }
}

fn sit_on(world: &World) -> bool {
    let read = world.get_resource::<SitSwitch>().zip(world.get_resource::<Tunables>()).map(|(s, t)| t.read(s.0));
    read.unwrap_or(mw_interaction::tunables::SIT.default_value())
}

/// `p`'s defs: its baked def (with `bash` on a bashable container, `crate::bash`) under the data
/// layers (`crate::data`), then its destructible when it breaks ([`crate::breakable::attach`]: the
/// breakables table wins over a layer's).
fn defs_of(world: &mut World, p: &Placement) -> Defs {
    let code = world.get_resource::<FurnitureDefs>().and_then(|d| d.get(&p.base.id)).cloned();
    let code = crate::bash::code_default(world, p, code);
    let bash = crate::bash::bashable(world, p);
    let picked = crate::data::pick(world, p, code, true);
    let breakable = crate::breakable::attach(world, &p.base.id, picked.def.as_ref());
    // A code breakable without furniture is its own def; one with furniture keeps a slotless copy
    // for while sitting is off (a bashable one keeps its class verb and `bash`). A data def
    // disables its pose slots instead.
    let bare = match (&picked.def, &breakable) {
        _ if picked.data() => None,
        (None, Some(def)) => Some(Arc::clone(def)),
        (Some(_), Some(def)) => Some(Arc::new(crate::bash::bare_of(bash, def))),
        (Some(def), None) if bash.is_some() && def.slots.is_empty() => Some(Arc::clone(def)),
        (Some(def), None) if bash.is_some() => Some(Arc::new(crate::bash::bare_of(bash, def))),
        _ => None,
    };
    Defs { furniture: breakable.or(picked.def), bare, keys: picked.keys }
}

/// `placement` entered R0: resident (for the sit switch and data reloads), indexed when its def
/// offers something under the sit switch; a breakable's saved state follows its `Insert`.
pub(crate) fn activated(world: &mut World, cx: &ActivateCx<'_>, placement: &IndexedPlacement) {
    let p = &placement.placement;
    let defs = defs_of(world, p);
    let sit = sit_on(world);
    let resident = Resident {
        furniture: defs.furniture,
        bare: defs.bare,
        keys: defs.keys,
        placement: p.clone(),
        object: frame_of(&p.transform),
        extent: Extent::of(placement),
        owner: cx.cell_entity,
        sit,
    };
    if let Some((def, disabled)) = resident.def(sit) {
        let breaks = def.destructible.is_some();
        world.write_message(insert(p.id, &resident, def, disabled));
        crate::bash::count(world, p, def);
        if breaks {
            crate::breakable::restore(world, p.id);
        }
        let key = (cx.worldspace.as_str().to_owned(), cx.cell.to_array());
        *world.get_resource_or_init::<IndexLog>().0.entry(key).or_default() += 1;
    }
    world.get_resource_or_init::<ResidentFurniture>().0.insert(p.id, resident);
    if let Some(class) = movable(world, p) {
        sf_interaction_bevy::home::adopt(world, p);
        world.get_resource_or_init::<Furniture>().list(cx.worldspace, cx.cell, p.clone(), Some(class));
    } else if by_motions(world, p)
        && let Some(mut movers) = world.get_resource_mut::<Movers>()
    {
        movers.insert(p.id, Mover::streamed(cx.worldspace.clone(), p.transform));
    }
}

/// Whether `p` moves by the `motions` of its record (`sf_interaction_bevy::motion`): it has some, and nothing else moves
/// it. An item and movable furniture have a pivot at their body, a def with a door slot its leaf.
fn by_motions(world: &mut World, p: &Placement) -> bool {
    let facts = crate::data::facts(p);
    if world.get_resource::<InteractionData>().is_none_or(|d| d.motions_of(&facts).is_empty()) {
        return false;
    }
    !is_item(world, p) && movable(world, p).is_none() && defs_of(world, p).furniture.is_some_and(|def| def.door().is_none())
}

/// Where the visuals of `p` stand under `pivot` while it is not in the index: as the save has its states
/// (`crate::object_states`), so nothing jumps when it enters.
fn stands(world: &World, p: &Placement, pivot: &MotionPivot) -> Transform {
    let saved = world.get_resource::<WorldOverlay>().and_then(|o| {
        let overlay = o.0.read().unwrap_or_else(PoisonError::into_inner);
        overlay.state(p.id, crate::object_states::OWNER).map(<[u8]>::to_vec)
    });
    motion::stands(world, &crate::data::facts(p), pivot, &saved.unwrap_or_default())
}

/// `p` left the index: it moves no more, and its visuals stand where they will when it enters again.
fn settle(world: &mut World, p: &Placement) {
    if let Some(mut movers) = world.get_resource_mut::<Movers>().filter(|m| m.get(p.id).is_some()) {
        movers.remove(p.id);
    }
    let Some(entity) = world.get_resource::<MotionPivots>().and_then(|m| m.get(p.id)) else { return };
    let Some(to) = world.get::<MotionPivot>(entity).map(|pivot| stands(world, p, pivot)) else { return };
    if let Some(mut t) = world.get_mut::<Transform>(entity).filter(|t| **t != to) {
        *t = to;
    }
}

fn is_item(world: &World, p: &Placement) -> bool {
    world.get_resource::<PhysicsBodySource>().is_some_and(|b| b.items.is_item(p))
}

/// The prop class of movable furniture `p` (`IN6a`): not an item (items have their own body and pivot) and its
/// record binds a prop class (the base mod's `object_use.ron` bindings), so a use can move it.
fn movable(world: &World, p: &Placement) -> Option<RecordId> {
    if is_item(world, p) {
        return None;
    }
    world.get_resource::<InteractionData>()?.prop_class(&crate::data::facts(p)).cloned()
}

/// A moved piece rested: its resident entry takes the pose, so a re-insert (the sit switch, a data
/// reload) indexes it where it stands.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn follow_rested(mut rested: MessageReader<FurnitureRested>, mut resident: ResMut<ResidentFurniture>) {
    for r in rested.read() {
        if let Some(entry) = resident.0.get_mut(&r.placement) {
            entry.object = frame_of(&r.pose);
            entry.placement.transform.pos = r.pose.pos;
            entry.placement.transform.rotation = r.pose.rotation;
        }
    }
}

/// Re-indexes resident `id` where it stands, with its slots on (`seats`) or off (while it is being moved).
pub(crate) fn offer_slots(resident: &ResidentFurniture, id: PlacementId, seats: bool, out: &mut MessageWriter<IndexChange>) {
    let Some(r) = resident.0.get(&id) else { return };
    let Some((def, disabled)) = r.def(r.sit) else { return };
    let disabled = if seats { disabled } else { (0..def.slots.len()).filter_map(|i| u8::try_from(i).ok()).collect() };
    out.write(insert(id, r, def, disabled));
}

/// An indexed def as `crate::data::change` takes it.
fn entry<'a>(e: Option<&'a (&'a Arc<InteractableDef>, SmallVec<[u8; 4]>)>) -> crate::data::Entry<'a> {
    e.map(|(d, s)| (*d, s.as_slice()))
}

/// The interaction data changed: each resident re-resolves its def and is re-indexed when it
/// changed (`crate::data` "Reload"). Without any layer only data-resolved residents can change.
/// Returns how many placements were re-indexed or removed.
pub(crate) fn reresolve(world: &mut World) -> u32 {
    let all = crate::data::any_layer(world);
    let ids: Vec<PlacementId> = world
        .get_resource::<ResidentFurniture>()
        .map(|r| r.0.iter().filter(|(_, r)| all || r.keys.is_some()).map(|(id, _)| *id).collect())
        .unwrap_or_default();
    if ids.is_empty() {
        return 0;
    }
    let vocab = crate::data::vocabulary(world);
    let mut n = 0;
    for id in ids {
        let Some(old) = world.resource::<ResidentFurniture>().0.get(&id).cloned() else { continue };
        let new = old.with(defs_of(world, &old.placement));
        let (before, after) = (old.def(old.sit), new.def(new.sit));
        let keys = || {
            let k = |r: &Resident, e: &Option<(&Arc<InteractableDef>, SmallVec<[u8; 4]>)>| {
                keys_of(e.as_ref().map(|(d, _)| d.as_ref()), r.keys.as_ref(), &vocab)
            };
            (k(&old, &before), k(&new, &after))
        };
        let step = change(entry(before.as_ref()), entry(after.as_ref()), keys);
        let remove = IndexChange::Remove { placement: id, reason: InvalidReason::SlotDisabled };
        let inserted = after.map(|(def, disabled)| (def.destructible.is_some(), insert(id, &new, def, disabled)));
        match (step, inserted) {
            (Change::Keep, _) => {}
            (Change::Remove, _) | (_, None) => {
                world.write_message(remove);
            }
            (Change::Insert, Some((_, ins))) => {
                world.write_message(ins);
            }
            (Change::RemoveInsert, Some((breaks, ins))) => {
                world.write_message(remove);
                world.write_message(ins);
                if breaks {
                    crate::breakable::restore(world, id);
                }
            }
        }
        n += u32::from(step != Change::Keep);
        world.resource_mut::<ResidentFurniture>().0.insert(id, new);
    }
    n
}

/// `placement` left R0 (or its cell's state is discarded): out of the index.
pub(crate) fn deactivated(world: &mut World, placement: &IndexedPlacement) {
    let id = placement.placement.id;
    let gone = world.get_resource_mut::<ResidentFurniture>().and_then(|mut r| r.0.remove(&id));
    if gone.is_some_and(|r| r.def(r.sit).is_some()) {
        world.write_message(IndexChange::unload(id));
    }
    settle(world, &placement.placement);
}

/// Wraps the census classes' spawners (statics, activators, containers) and the items' (breakable
/// `MISC` pottery and glass) with [`FurnitureHook`].
pub(crate) fn hook_spawners(spawners: Option<ResMut<PlacementSpawners>>) {
    let Some(mut spawners) = spawners else { return };
    for class in [PlacementClass::Static, mw_world::source::ACTIVATOR, mw_world::source::CONTAINER, PlacementClass::Dynamic] {
        spawners.wrap(class, |inner| Arc::new(FurnitureHook(inner)));
    }
}

/// Indexes furniture and breakable placements on R0 activation, removes them on deactivation.
pub struct FurnitureHook(pub Arc<dyn PlacementSpawner>);

impl PlacementSpawner for FurnitureHook {
    /// Movable furniture spawns under a [`FurniturePivot`] that carries the placement's translation
    /// and rotation (scale stays on the visuals), so its visuals follow a promoted body. A placement whose record has
    /// `motions` ([`by_motions`]) spawns under a [`MotionPivot`] made the same way, posed as its saved states have it.
    fn spawn(&self, world: &mut World, cx: &SpawnCx<'_>, placement: &IndexedPlacement) -> u32 {
        let p = &placement.placement;
        let furniture = movable(world, p).is_some();
        if !furniture && !by_motions(world, p) {
            return self.0.spawn(world, cx, placement);
        }
        let origin = p.transform.pos.offset(-cx.local.translation);
        let pivot_local = Transform { translation: cx.local.translation, rotation: cx.local.rotation, scale: Vec3::ONE };
        let pivot = if furniture {
            let pivot = FurniturePivot { worldspace: cx.worldspace.clone(), id: p.id, origin };
            world.spawn((pivot_local, Visibility::Inherited, ChildOf(cx.parent), pivot)).id()
        } else {
            let pivot = MotionPivot { id: p.id, rest: pivot_local, scale: cx.local.scale };
            world.spawn((stands(world, p, &pivot), Visibility::Inherited, ChildOf(cx.parent), pivot)).id()
        };
        let inner = SpawnCx { parent: pivot, local: Transform::from_scale(cx.local.scale), ..*cx };
        1 + self.0.spawn(world, &inner, placement)
    }
    fn needs_model(&self, placement: &IndexedPlacement) -> bool {
        self.0.needs_model(placement)
    }
    fn prepare(&self, assets: &AssetServer, placement: &IndexedPlacement, model: Option<&LoadedModel>) -> Option<UntypedHandle> {
        self.0.prepare(assets, placement, model)
    }
    fn activate(&self, world: &mut World, cx: &ActivateCx<'_>, placement: &IndexedPlacement) {
        self.0.activate(world, cx, placement);
        activated(world, cx, placement);
    }
    fn deactivate(&self, world: &mut World, cx: &ActivateCx<'_>, placement: &IndexedPlacement) {
        // Before the physics hook removes the body: a piece still moving rests where it stands.
        sf_interaction_bevy::furniture::leave(world, placement.placement.id, cx.discard);
        self.0.deactivate(world, cx, placement);
        deactivated(world, placement);
    }
}

/// The sit switch changed: resident furniture leaves the index (off, `SlotDisabled`) or comes
/// back; a breakable stays indexed with its own def (the shell keeps its state).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn sync_sit(
    switch: Res<SitSwitch>,
    tunables: Res<Tunables>,
    mut resident: ResMut<ResidentFurniture>,
    mut out: MessageWriter<IndexChange>,
) {
    let on = tunables.read(switch.0);
    let mut changed = 0_u32;
    for (placement, r) in resident.0.iter_mut().filter(|(_, r)| r.sit != on) {
        let before = r.def(r.sit).map(|(d, s)| (Arc::clone(d), s));
        r.sit = on;
        match (before, r.def(on)) {
            (Some((b, bs)), Some((a, s))) if Arc::ptr_eq(&b, a) && bs == s => continue,
            (_, Some((a, s))) => {
                out.write(insert(*placement, r, a, s));
            }
            (Some(_), None) => {
                out.write(IndexChange::Remove { placement: *placement, reason: InvalidReason::SlotDisabled });
            }
            (None, None) => continue,
        }
        changed += 1;
    }
    if changed > 0 {
        info!("interact: mw.rules.interaction.sit {}: {changed} resident furniture placements {}", if on { "on" } else { "off" }, if on { "indexed" } else { "removed" });
    }
}

/// One line per cell that indexed furniture this frame.
pub(crate) fn log_indexed(mut log: ResMut<IndexLog>) {
    if log.0.is_empty() {
        return;
    }
    for ((worldspace, [x, y, z]), n) in std::mem::take(&mut log.0) {
        info!("interact: indexed {n} furniture placements in {worldspace} ({x}, {y}, {z})");
    }
}

/// No placement is resident any more ([`crate::forget_world`]).
pub(crate) fn forget(world: &mut World) {
    if let Some(mut r) = world.get_resource_mut::<ResidentFurniture>() {
        r.0.clear();
    }
}
