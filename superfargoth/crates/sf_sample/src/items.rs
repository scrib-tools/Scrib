//! Items: a `placed` line of the level names an item (`records/items.ron`), which lies there until it is picked up, goes
//! into the inventory, can be held, and is put down again. What changed is two plain values keyed by stable ids, for a save:
//! [`Belongings`] (what the character has and holds) and the engine's `WorldOverlay` (what was taken and what lies where).

use std::collections::BTreeMap;
use std::f32::consts::FRAC_PI_4;
use std::sync::{Arc, PoisonError};

use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use sf_action::ActionClass;
use sf_action_bevy::{ActionBody, ActionCharacter};
use sf_controller::{CollisionMesh, GroundProbe, SurfaceId};
use sf_coords::{WorldPos, WorldTransform};
use sf_interaction_bevy::sf_interaction::data::{DefData, ObjectFacts};
use sf_interaction_bevy::sf_interaction::{Frame, InvalidReason, TagId};
use sf_interaction_bevy::{ActivationSystems, IndexChange, InteractionData, InteractionSystems, InteractionUser, PlayerFocus, Resolved, UseApproved};
use sf_level::{Level, Material, Shape};
use sf_physics::{BodyDesc, Layer, MeshShape, ShapeRef};
use sf_physics_bevy::{ItemPivot, Physics, SMALL_STATE_OWNER};
use sf_player_bevy::{DropSettings, drop_place};
use sf_records::{RecordDb, RecordId};
use sf_rpg::{Attrs, CharacterRpg, EquipPlacement, EquipRules, Holder, ItemStack, PlayerId, RpgCommand, SlotId, StackId};
use sf_world::{IndexedPlacement, Partition, Placement, PlacementClass, PlacementFlags, PlacementId, PlacementOverlay, RecordRef, WorldspaceId};
use sf_world_bevy::{ActiveWorldspace, WorldOverlay};

use crate::usable::{Usable, Usables};
use crate::people::People;
use crate::making::Tables;
use crate::search::{self, Loot};
use crate::{Creature, Feel, Player};

/// The record kind of an item.
pub const ITEM_KIND: &str = "sample.item";
/// The verb that picks an item up; its key and words are records.
const TAKE: &str = "take"; // content: code (the verb this module runs)
/// The one slot of the character's equipment: what it holds.
const HAND: SlotId = SlotId(0);
/// Where an item goes when the way ahead is blocked: ahead first, then further round to either side, in eighths of a turn.
const ROUND: [f32; 8] = [0.0, 1.0, -1.0, 2.0, -2.0, 3.0, -3.0, 4.0];
/// What rounding may take off a way that was free, meters.
const CLEAR: f32 = 1e-3; // tunables: const (a rounding margin)

/// A kind of item (`sample.item`).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Item {
    /// Its name: a key of `l10n/`, or the words themselves.
    pub name: String,
    /// The `sf.interact.def` whose verbs it offers while it lies in the world.
    pub interact: String,
    pub shape: Shape,
    #[serde(default)]
    pub material: Material,
    /// Where it is held, from the character's feet: to the right, up, ahead; meters.
    pub hold: Vec3,
    /// The `sf.craft.page` that is read from it, if it is one.
    #[serde(default)]
    pub page: Option<String>,
}

/// Every kind of item.
#[derive(Resource, Clone, Default)]
pub struct Items(pub BTreeMap<RecordId, Item>);

/// What the character has; the stack in its hand is the equipped one.
#[derive(Resource, Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Belongings(pub CharacterRpg);

struct Hand;

impl EquipRules for Hand {
    fn placement(&self, _: &ItemStack) -> Option<EquipPlacement> {
        Some(EquipPlacement { slots: std::iter::once(HAND).collect(), whole_stack: false })
    }
}

impl Belongings {
    /// The stack in the hand.
    #[must_use]
    pub fn held(&self) -> Option<&ItemStack> {
        self.0.loadout.inventory().get(self.0.loadout.slot(HAND)?)
    }

    /// Takes one of `stack` in the hand; the one that is there already is put away.
    pub fn hold(&mut self, stack: StackId) {
        let loadout = &mut self.0.loadout;
        let before = loadout.slot(HAND);
        if let Some(old) = before {
            loadout.unequip(HAND);
            // Back with its like, so the list shows them as one.
            let like = loadout.merge_targets(old).next();
            if let Some(into) = like
                && let Err(e) = loadout.merge(old, into)
            {
                warn!("put away {old:?}: {e}");
            }
        }
        if before != Some(stack)
            && let Err(e) = loadout.equip(stack, &Hand)
        {
            warn!("hold {stack:?}: {e}");
        }
    }
}

/// An item drawn in the world or in the hand.
#[derive(Component, Clone, Debug, PartialEq)]
pub struct Look {
    pub shape: Shape,
    pub material: Material,
}

impl Look {
    fn of(item: &Item) -> Self {
        Self { shape: item.shape.clone(), material: item.material }
    }
}

/// An item that lies in the world.
#[derive(Component)]
pub struct Lying(pub Placement);

/// The item in the character's hand, on the character, and where it is held.
#[derive(Component)]
pub struct Held(pub Vec3);

/// What is written on the pieces that lie in the world after somebody had them (`src/meters.rs`), for the next who takes them.
#[derive(Resource, Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Laid(pub BTreeMap<PlacementId, Attrs>);

/// The items the level's text places, before any change.
#[derive(Resource)]
pub(crate) struct Authored(Vec<IndexedPlacement>);

pub(crate) fn placement(item: &RecordId, transform: WorldTransform) -> Placement {
    let base = RecordRef { kind: ITEM_KIND.into(), id: item.clone() };
    Placement { id: PlacementId(0), base, model: None, transform, class: PlacementClass::Dynamic, flags: PlacementFlags::empty() }
}

/// # Errors
/// The level places something no record defines, or a thing is of a usable kind no record defines.
pub(crate) fn check(level: &Level, records: &RecordDb, items: &Items, people: &People, creatures: &BTreeMap<RecordId, Creature>, loot: &Loot, tables: &Tables) -> Result<(), String> {
    let things = items.0.iter().map(|(id, i)| (id.to_string(), &i.interact)).chain(people.0.iter().map(|(id, p)| (id.to_string(), &p.interact)));
    let things = things.chain(tables.tables.iter().map(|(id, t)| (id.to_string(), &t.interact)));
    let objects = level.objects.iter().filter_map(|o| Some((format!("level {}: {}", level.name, o.name.as_deref().unwrap_or("an object")), o.interact.as_ref()?)));
    if let Some((who, kind)) = things.chain(objects).chain(search::kinds(loot, creatures)).find(|(_, kind)| records.get::<DefData>(&RecordId::new(kind)).is_none()) {
        return Err(format!("{who}: `interact` names no kind of usable object: `{kind}`"));
    }
    let known = |id: &RecordId| items.0.contains_key(id) || people.0.contains_key(id) || creatures.contains_key(id) || loot.containers.contains_key(id) || tables.tables.contains_key(id);
    let unknown = level.placed.iter().find(|p| !known(&RecordId::new(&p.id)));
    unknown.map_or(Ok(()), |p| Err(format!("level {}: no item, container, table, person or creature `{}`", level.name, p.id)))
}

/// What the level places: the record, its stable id and where.
pub(crate) fn placed(level: &Level) -> impl Iterator<Item = (RecordId, PlacementId, WorldTransform)> {
    let mut seen: BTreeMap<&str, u32> = BTreeMap::new();
    level.placed.iter().map(move |p| {
        // The how-manieth of its kind, not its line: another kind's line may come or go without moving a save's changes.
        let n = seen.entry(p.id.as_str()).or_default();
        *n += 1;
        let transform = WorldTransform { pos: WorldPos::from_f64(p.at.as_dvec3()), rotation: Quat::from_rotation_y(p.yaw.to_radians()), scale: Vec3::ONE };
        let id = PlacementId::from_key("level", format!("{}/placed/{}/{n}", level.name, p.id).as_bytes());
        (RecordId::new(&p.id), id, transform)
    })
}

pub(crate) fn add(app: &mut App, level: &Level, items: Items) {
    let authored = placed(level)
        .filter(|(item, ..)| items.0.contains_key(item))
        .map(|(item, id, transform)| IndexedPlacement { placement: Placement { id, ..placement(&item, transform) }, radius: 0.0 });
    app.insert_resource(Authored(authored.collect()))
        .insert_resource(items)
        .init_resource::<Belongings>()
        .init_resource::<Laid>()
        .init_resource::<WorldOverlay>()
        .add_systems(FixedUpdate, put_down.after(InteractionSystems::Focus).before(InteractionSystems::Activate))
        .add_systems(
            Update,
            (take, lay.run_if(resource_changed::<WorldOverlay>), carry.run_if(resource_changed::<Belongings>.or_else(any_match_filter::<Added<Player>>))).chain().after(ActivationSystems::Default),
        );
}

/// Whether `thing`, which was seen lying there, still does: [`lay`] follows only later in the frame. One that was put down and
/// taken is forgotten by the overlay, not marked as removed.
pub(crate) fn lies(overlay: &PlacementOverlay, authored: &Authored, thing: &Placement) -> bool {
    match overlay.placed(thing.id) {
        Some((_, now)) => now == thing,
        None => !overlay.is_removed(thing.id) && authored.0.iter().any(|a| a.placement == *thing),
    }
}

/// A used item leaves the world and goes into the inventory.
#[allow(clippy::too_many_arguments)] // system parameters
fn take(
    mut uses: MessageReader<UseApproved>,
    lying: Query<&Lying>,
    authored: Res<Authored>,
    usables: Res<Usables>,
    mut overlay: ResMut<WorldOverlay>,
    mut has: ResMut<Belongings>,
    mut laid: ResMut<Laid>,
) {
    for used in uses.read().filter(|u| u.verb == Some(TagId::of(TAKE))) {
        let id = PlacementId(used.activation.target.0);
        let there = lying.iter().any(|l| l.0.id == id && lies(&overlay.0.read().unwrap_or_else(PoisonError::into_inner), &authored, &l.0));
        let Some(item) = usables.0.iter().find(|u| u.placement == id).and_then(|u| u.item.clone()).filter(|_| there) else { continue };
        let add = RpgCommand::AddItem { holder: Holder::Player(PlayerId::HOST), item, count: 1, attrs: laid.0.get(&id).cloned().unwrap_or_default() };
        match has.0.apply(add) {
            Ok(_) => {
                laid.0.remove(&id);
                overlay.0.write().unwrap_or_else(PoisonError::into_inner).remove(id);
                overlay.set_changed();
            }
            Err(e) => warn!("pick up: {e}"),
        }
    }
}

/// Whether `user`'s use key puts down what it holds: it faces nothing to use.
pub(crate) fn puts_down(focus: &PlayerFocus, user: &InteractionUser, has: &Belongings) -> bool {
    has.held().is_some() && focus.get(user.user).is_none_or(|f| f.slots().primary.is_none())
}

#[allow(clippy::too_many_arguments)] // system parameters
fn put_down(
    players: Query<(&ActionCharacter, &ActionBody, &InteractionUser), With<Player>>,
    focus: Res<PlayerFocus>,
    feel: Res<Feel>,
    items: Res<Items>,
    active: Res<ActiveWorldspace>,
    physics: Res<Physics>,
    mut overlay: ResMut<WorldOverlay>,
    mut has: ResMut<Belongings>,
    mut laid: ResMut<Laid>,
) {
    let Some(ws) = &active.0 else { return };
    for (character, body, user) in &players {
        if !character.command.buttons.pressed.contains(ActionClass::Interact) || !puts_down(&focus, user, &has) {
            continue;
        }
        let Some((stack, id, attrs)) = has.held().map(|s| (s.id, s.item.clone(), s.attrs.clone())) else { continue };
        let (Some(item), Some(world)) = (items.0.get(&id), physics.world(ws)) else { continue };
        let (at, yaw) = (body.loco.position, body.loco.motion.yaw);
        // No room anywhere round the character: it stays in the hand.
        let Some(pos) = room(&world.probe(Layer::STATIC), at, yaw, &item.shape, &feel) else { continue };
        let there = placement(&id, WorldTransform { pos, rotation: Quat::from_rotation_y(yaw), scale: Vec3::ONE });
        let down = sf_player_bevy::put_down(&mut overlay.0.write().unwrap_or_else(PoisonError::into_inner), &mut has.0.loadout, stack, 1, |overlay| {
            let id = overlay.spawn(ws.clone(), there.clone());
            Some(Placement { id, ..there })
        });
        if let Some(down) = down {
            if !attrs.is_empty() {
                laid.0.insert(down.id, attrs);
            }
            overlay.set_changed();
        }
    }
}

/// Where `shape` can stand next to a character: ahead, else round it, clear of walls and of the character, on whatever
/// is below. `None`: nowhere.
fn room(probe: &impl GroundProbe, from: WorldPos, yaw: f32, shape: &Shape, feel: &Feel) -> Option<WorldPos> {
    let round = shape.mesh().positions.iter().map(|p| p[0].hypot(p[2])).fold(0.0, f32::max);
    let ahead = feel.radius + round + feel.put_gap;
    // It stands on the floor, where the engine's place is that of a ball let go above it.
    let settings = DropSettings { ahead, hand: feel.put_height, room: round, lift: -round, reach: feel.put_depth, spacing: 0.0 };
    ROUND.into_iter().find_map(|turn| {
        let at = drop_place(probe, from, yaw + turn * FRAC_PI_4, &settings)?;
        let way = from.delta(at).as_vec3();
        // Short of the whole way it stopped at a wall or a pit, and what stands there would stand in the character.
        (way.x.hypot(way.z) > ahead - CLEAR).then_some(at)
    })
}

/// The items that lie in the world follow the overlay: what was taken goes, what was put down comes.
#[allow(clippy::too_many_arguments)] // system parameters
pub(crate) fn lay(
    mut commands: Commands,
    authored: Res<Authored>,
    items: Res<Items>,
    active: Res<ActiveWorldspace>,
    overlay: Res<WorldOverlay>,
    lying: Query<(Entity, &Lying)>,
    mut data: ResMut<InteractionData>,
    mut physics: ResMut<Physics>,
    mut usables: ResMut<Usables>,
    mut index: MessageWriter<IndexChange>,
) {
    let Some(ws) = &active.0 else { return };
    let now = overlay.0.read().unwrap_or_else(PoisonError::into_inner).apply(ws, Partition::Single, IVec3::ZERO, &authored.0);
    // An id alone is not the same item: after a load it may be another one, or lie elsewhere.
    for (entity, &Lying(Placement { id, .. })) in lying.iter().filter(|(_, l)| now.iter().all(|p| p.placement != l.0)) {
        commands.entity(entity).despawn();
        index.write(IndexChange::Remove { placement: id, reason: InvalidReason::OwnerDestroyed });
        if let Some(i) = usables.0.iter().position(|u| u.placement == id)
            && let (Some(body), Some(world)) = (usables.0.swap_remove(i).body, physics.world_mut(ws))
        {
            world.remove(body);
        }
    }
    for p in now.iter().map(|p| &p.placement).filter(|p| lying.iter().all(|(_, l)| l.0 != **p)) {
        let Some(item) = items.0.get(&p.base.id) else {
            warn!("no `{ITEM_KIND}` record `{}`", p.base.id);
            continue;
        };
        let at = Frame { translation: WorldPos::ORIGIN.delta_f32(p.transform.pos), rotation: p.transform.rotation };
        let place = Transform::from_translation(at.translation).with_rotation(at.rotation);
        // By the pivot the look of what flew here knows that this one is drawn (`sf_shots_bevy::look`).
        let pivot = ItemPivot { worldspace: ws.clone(), id: p.id, origin: WorldPos::ORIGIN };
        let owner = commands.spawn((Name::new(p.base.id.to_string()), Lying(p.clone()), pivot, Look::of(item), place, Visibility::default())).id();
        offer(&mut data, &mut index, (ITEM_KIND, &item.interact), p.id, at, owner);
        // What was thrown can end in somebody's feet: it is in nobody's way.
        let small = overlay.0.read().unwrap_or_else(PoisonError::into_inner).state(p.id, SMALL_STATE_OWNER).is_some();
        let body = if small { None } else { solid(&mut physics, ws, &item.shape, p.transform) };
        let mut usable = Usable::new(None, p.id, at, &item.shape);
        (usable.item, usable.body, usable.name) = (Some(p.base.id.clone()), body, Some(item.name.clone()));
        usables.0.push(usable);
    }
}

/// Lets `owner` be used as the `sf.interact.def` that `kind` (record kind, def) names.
pub(crate) fn offer(data: &mut InteractionData, index: &mut MessageWriter<IndexChange>, kind: (&str, &str), placement: PlacementId, object: Frame, owner: Entity) {
    let facts = ObjectFacts { record: RecordId::new(kind.1), model: None, class: TagId::of(kind.0) };
    if let Resolved::Data(def) = data.resolve(&facts, None) {
        index.write(IndexChange::Insert { placement, def: Arc::new(def.def.clone()), object, owner, disabled: std::iter::empty().collect() });
    } else {
        warn!("{}: no usable kind `{}`", kind.0, kind.1);
    }
}

/// A body that stands still: what is put down cannot fall.
pub(crate) fn solid(physics: &mut Physics, ws: &WorldspaceId, shape: &Shape, pose: WorldTransform) -> Option<sf_physics::BodyId> {
    let mesh = shape.mesh();
    let (triangles, surfaces) = (mesh.triangles(), vec![SurfaceId::DEFAULT; mesh.indices.len() / 3]);
    let shape = MeshShape::new(&CollisionMesh { positions: mesh.positions, triangles, surfaces })?;
    Some(physics.insert(ws, &BodyDesc::fixed(pose, ShapeRef::Mesh(shape), Layer::STATIC)))
}

/// The held item rides on the character, whichever body they have, at its record's offset.
pub(crate) fn carry(mut commands: Commands, has: Res<Belongings>, items: Res<Items>, players: Query<Entity, With<Player>>, held: Query<(Entity, &Look), With<Held>>) {
    let item = has.held().and_then(|s| items.0.get(&s.item));
    let look = item.map(Look::of);
    if held.iter().next().map(|(_, l)| l) == look.as_ref() {
        return;
    }
    for (entity, _) in &held {
        commands.entity(entity).despawn();
    }
    if let (Some(item), Some(look), Ok(player)) = (item, look, players.single()) {
        // The mover faces +z, so its right is -x.
        let at = item.hold * Vec3::new(-1.0, 1.0, 1.0);
        commands.entity(player).with_child((Held(at), look, Transform::from_translation(at), Visibility::default()));
    }
}
