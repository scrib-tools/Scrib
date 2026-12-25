//! Which placements hang cloth ([`WorldCloth`]), and the systems that keep it so.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use bevy_asset::{AssetId, AssetServer, Assets, Handle};
use bevy_camera::visibility::{Visibility, VisibilityRange};
use bevy_ecs::entity_disabling::Disabled;
use bevy_ecs::prelude::*;
use bevy_log::info;
use bevy_math::{Affine3A, IVec3};
use bevy_mesh::{Mesh, Mesh3d};
use bevy_pbr::StandardMaterial;
use bevy_tasks::{AsyncComputeTaskPool, Task, futures::check_ready};
use sf_cloth_bevy::sf_cloth::{BendSettings, ClothFit, Library};
use sf_cloth_bevy::{Cloth, ClothLibrary, ClothLook, ClothPiece, ClothSettings, Hung, uniform_scale};
use sf_model_bevy::baked_path;
use sf_records::RecordId;
use sf_vfs::VfsPath;
use sf_world::{Level, PlacementId, WorldspaceId};
use sf_world_bevy::{CellLoaded, CellUnloaded, LodChain, LodPart, ModelTemplate, PromoteToEntity, Streaming, WorldspaceParking};

use crate::model::{ClothModel, Fitted, fitted};
use crate::{ClothPartsSettings, ClothRules};

/// A placement as it is drawn now: the entity its parts hang under, which others may share, and its id.
type Key = (Entity, PlacementId);

/// On every part of a placement whose model has cloth in it. Its removal, with the entity or without, takes the cloth down.
#[derive(Component, Clone, Copy, Debug)]
#[component(immutable)]
pub(crate) struct OwnPart(Key);

/// On a cloth that hangs in place of a part of a streamed model.
#[derive(Component, Clone, Copy, Debug)]
#[component(immutable)]
pub struct Draped {
    key: Key,
    /// The part: everything the model draws with this material.
    material: u32,
}

impl Draped {
    #[must_use]
    pub fn placement(&self) -> PlacementId {
        self.key.1
    }
}

#[derive(Debug)]
struct Own {
    entity: Entity,
    level: u8,
    mesh: AssetId<Mesh>,
    hidden: bool,
}

#[derive(Debug)]
struct Placed {
    chain: Arc<LodChain>,
    model: VfsPath,
    world: WorldspaceId,
    parts: Vec<Own>,
    /// The cloths, by the material of the part they stand for. None: not hung yet.
    cloths: Option<Vec<(u32, Entity)>>,
    /// The materials whose cloths all hang.
    drawn: BTreeSet<u32>,
}

/// A placement the static scene draws in one piece.
#[derive(Debug)]
struct Covered {
    world: WorldspaceId,
    cell: IVec3,
    model: VfsPath,
    asked: bool,
}

#[derive(Debug)]
struct Ready {
    levels: Vec<Vec<u32>>,
    cloths: Vec<(u32, RecordId, Vec<ClothPiece>)>,
}

#[derive(Debug)]
enum Model {
    Reading(Handle<ClothModel>),
    Fitting(Task<Fitted>),
    Ready(Arc<Ready>),
}

/// What the cloths were made with, beside rules and kinds.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Made {
    bend: BendSettings,
    smallest: f32,
}

#[derive(Resource, Debug, Default)]
pub(crate) struct WorldCloth {
    /// None: cloth is off.
    made: Option<Made>,
    /// Look at everything there is, not only at what is new.
    look_around: bool,
    models: HashMap<VfsPath, Model>,
    placed: HashMap<Key, Placed>,
    covered: HashMap<PlacementId, Covered>,
    /// Whether a rule names the model, for each met.
    named: HashMap<VfsPath, bool>,
    new: Vec<Entity>,
    gone: Vec<(Key, Entity)>,
    /// Worldspaces that sleep and have cloth to hang when they wake.
    asleep: HashSet<WorldspaceId>,
    /// The observer that notes new parts, only while cloth is on.
    watch: Option<Entity>,
}

impl Ready {
    /// The material of a part of `template`, by its mesh.
    fn material(&self, template: &ModelTemplate, part: &Own) -> Option<u32> {
        let level = usize::from(part.level);
        let n = template.lods.get(level)?.parts.iter().position(|(mesh, _)| mesh.id() == part.mesh)?;
        self.levels.get(level)?.get(n).copied()
    }

    /// The colour and texture the model draws `material` with.
    fn look(&self, template: &ModelTemplate, material: u32, materials: Option<&Assets<StandardMaterial>>) -> ClothLook {
        let own = self.levels.iter().zip(&template.lods).find_map(|(of, lod)| {
            let n = of.iter().position(|m| *m == material)?;
            materials?.get(&lod.parts.get(n)?.1)
        });
        own.map_or_else(ClothLook::default, |m| ClothLook { color: m.base_color, texture: m.base_color_texture.clone() })
    }
}

impl Placed {
    /// Hides the parts drawn with `material`, or shows them again.
    fn hide(&mut self, commands: &mut Commands, ready: &Ready, material: u32, hidden: bool) {
        let template = self.chain.template().clone();
        for part in &mut self.parts {
            if part.hidden != hidden && ready.material(&template, part) == Some(material) {
                part.hidden = hidden;
                commands.entity(part.entity).try_insert(if hidden { Visibility::Hidden } else { Visibility::Inherited });
            }
        }
    }

    fn take_down(self, commands: &mut Commands) {
        for (_, cloth) in self.cloths.into_iter().flatten() {
            commands.entity(cloth).try_despawn();
        }
        for part in self.parts {
            let mut own = commands.entity(part.entity);
            own.try_remove::<OwnPart>();
            if part.hidden {
                own.try_insert(Visibility::Inherited);
            }
        }
    }
}

impl WorldCloth {
    pub fn busy(&self, parking: Option<&WorldspaceParking>) -> bool {
        self.look_around
            || !self.new.is_empty()
            || !self.gone.is_empty()
            || self.models.values().any(|m| !matches!(m, Model::Ready(_)))
            || self.asleep.iter().any(|world| !parked(parking, world))
    }

    /// The model's own parts are drawn again, and nothing is known.
    fn take_down(&mut self, commands: &mut Commands) {
        for (_, placed) in self.placed.drain() {
            placed.take_down(commands);
        }
        *self = Self { watch: self.watch, ..Self::default() };
    }

    fn is_named(&mut self, model: &VfsPath, rules: &ClothRules) -> bool {
        if let Some(named) = self.named.get(model) {
            return *named;
        }
        let named = rules.0.of(model.as_str()).is_some();
        self.named.insert(model.clone(), named);
        named
    }

    fn ask(&mut self, model: &VfsPath, streaming: &Streaming, server: &AssetServer) {
        if !self.models.contains_key(model) {
            let config = streaming.config();
            let read = server.load(baked_path(&config.mesh_step, model.as_str(), Some(&config.mesh_ext)));
            self.models.insert(model.clone(), Model::Reading(read));
        }
    }

    fn add_part(&mut self, commands: &mut Commands, rules: &ClothRules, streaming: &Streaming, server: &AssetServer, (entity, part, mesh): (Entity, &LodPart, &Mesh3d)) {
        let Some(of) = part.chain.of() else { return };
        let affine: Affine3A = part.chain.local().compute_affine();
        if !self.is_named(&of.model, rules) || uniform_scale(&affine).is_none() {
            return;
        }
        let key = (part.chain.parent(), of.placement);
        self.covered.remove(&of.placement);
        self.ask(&of.model, streaming, server);
        let placed = self.placed.entry(key).or_insert_with(|| Placed {
            chain: part.chain.clone(),
            model: of.model.clone(),
            world: of.worldspace.clone(),
            parts: Vec::new(),
            cloths: None,
            drawn: BTreeSet::new(),
        });
        if placed.parts.iter().any(|p| p.entity == entity) {
            return;
        }
        placed.parts.push(Own { entity, level: part.level, mesh: mesh.id(), hidden: false });
        commands.entity(entity).try_insert(OwnPart(key));
        // A level that opened late, where cloth hangs already.
        if let Some(Model::Ready(ready)) = self.models.get(&placed.model) {
            for material in placed.drawn.clone() {
                placed.hide(commands, ready, material, true);
            }
        }
    }

    fn add_covered(&mut self, rules: &ClothRules, streaming: &Streaming, server: &AssetServer, world: &WorldspaceId, cell: IVec3) {
        for p in streaming.covered(world, cell) {
            let at = &p.placement.transform;
            let Some(model) = &p.placement.model else { continue };
            if !self.is_named(model, rules) || uniform_scale(&Affine3A::from_scale_rotation_translation(at.scale, at.rotation, bevy_math::Vec3::ZERO)).is_none() {
                continue;
            }
            self.ask(model, streaming, server);
            self.covered.entry(p.placement.id).or_insert_with(|| Covered { world: world.clone(), cell, model: model.clone(), asked: false });
        }
    }

    /// Placements that left, and models nobody uses any more.
    fn forget(&mut self, commands: &mut Commands) {
        for (key, entity) in std::mem::take(&mut self.gone) {
            let Some(placed) = self.placed.get_mut(&key) else { continue };
            placed.parts.retain(|p| p.entity != entity);
            if placed.parts.is_empty()
                && let Some(placed) = self.placed.remove(&key)
            {
                placed.take_down(commands);
            }
        }
        let used: HashSet<&VfsPath> = self.placed.values().map(|p| &p.model).chain(self.covered.values().map(|c| &c.model)).collect();
        self.models.retain(|model, _| used.contains(model));
    }

    /// Brings the models that are being made one step on.
    fn make(&mut self, made: Made, rules: &ClothRules, kinds: &Library, server: &AssetServer, read: &Assets<ClothModel>, meshes: &mut Assets<Mesh>) {
        for (path, model) in &mut self.models {
            match model {
                Model::Reading(handle) => {
                    if let (Some(raw), Some(rule)) = (read.get(&*handle), rules.0.of(path.as_str())) {
                        let (raw, rule) = (raw.clone(), rule.clone());
                        let kinds = rule.parts.iter().filter_map(|p| Some((p.cloth.clone(), kinds.get(&p.cloth)?.clone()))).collect::<HashMap<_, _>>();
                        *model = Model::Fitting(AsyncComputeTaskPool::get().spawn(async move { fitted(&raw, &rule, &kinds, made.smallest, &made.bend) }));
                    } else if server.load_state(&*handle).is_failed() {
                        info!("cloth in {}: its cooked model does not load", path.as_str());
                        *model = Model::Ready(Arc::new(Ready { levels: Vec::new(), cloths: Vec::new() }));
                    }
                }
                Model::Fitting(task) => {
                    let Some(done) = check_ready(task) else { continue };
                    for why in done.refused {
                        info!("cloth in {}: a part stays the model's own, {why}", path.as_str());
                    }
                    let mut piece = |(mesh, fit): (Mesh, ClothFit)| ClothPiece { mesh: meshes.add(mesh), fit };
                    let mut cloths = Vec::new();
                    for part in done.cloths {
                        cloths.push((part.material, part.kind, part.pieces.into_iter().map(&mut piece).collect()));
                    }
                    *model = Model::Ready(Arc::new(Ready { levels: done.levels, cloths }));
                }
                Model::Ready(_) => {}
            }
        }
    }

    /// Hangs what is ready, and asks for the entities of what the static scene draws.
    fn hang(&mut self, commands: &mut Commands, parking: Option<&WorldspaceParking>, looks: Option<&Assets<StandardMaterial>>) -> Vec<PromoteToEntity> {
        let ready = |models: &HashMap<VfsPath, Model>, model| match models.get(model) {
            Some(Model::Ready(ready)) => Some(ready.clone()),
            _ => None,
        };
        self.asleep.clear();
        for (key, placed) in &mut self.placed {
            let Some(ready) = ready(&self.models, &placed.model).filter(|_| placed.cloths.is_none()) else { continue };
            // A child put there would wake it.
            if parked(parking, &placed.world) {
                self.asleep.insert(placed.world.clone());
                continue;
            }
            let chain = &placed.chain;
            let mut cloths = Vec::new();
            for (material, kind, pieces) in &ready.cloths {
                let look = ready.look(chain.template(), *material, looks);
                for piece in pieces {
                    let mut cloth = commands.spawn((
                        Cloth { kind: kind.clone(), look: look.clone(), piece: Some(piece.clone()) },
                        Draped { key: *key, material: *material },
                        chain.local(),
                        chain.layers().clone(),
                        ChildOf(chain.parent()),
                    ));
                    if let Some(range) = chain.whole_range() {
                        cloth.insert(range);
                    }
                    cloths.push((*material, cloth.id()));
                }
            }
            placed.cloths = Some(cloths);
        }
        let mut ask = Vec::new();
        for (id, covered) in self.covered.iter_mut().filter(|(_, c)| !c.asked) {
            let Some(ready) = ready(&self.models, &covered.model) else { continue };
            if parked(parking, &covered.world) {
                self.asleep.insert(covered.world.clone());
                continue;
            }
            covered.asked = true;
            if !ready.cloths.is_empty() {
                ask.push(PromoteToEntity { worldspace: covered.world.clone(), cell: covered.cell, placement: *id });
            }
        }
        ask
    }
}

fn parked(parking: Option<&WorldspaceParking>, world: &WorldspaceId) -> bool {
    parking.is_some_and(|p| p.is_parked(world))
}

fn note(added: On<Add<LodPart>>, mut state: ResMut<WorldCloth>) {
    state.new.push(added.entity);
}

/// An own part goes, by an unload, a change of the world or a level that closed.
pub(crate) fn lost(gone: On<Remove<OwnPart>>, parts: Query<&OwnPart, Allow<Disabled>>, mut state: ResMut<WorldCloth>) {
    if let Ok(OwnPart(key)) = parts.get(gone.entity)
        && state.placed.contains_key(key)
    {
        state.gone.push((*key, gone.entity));
    }
}

/// Cloth went off.
pub(crate) fn take_all_down(mut commands: Commands, mut state: ResMut<WorldCloth>) {
    state.take_down(&mut commands);
    if let Some(watch) = state.watch.take() {
        commands.entity(watch).try_despawn();
    }
}

/// Follows the streamed world while cloth is on: what is new gets its cloth made and hung, what left lets it go. Another rule, kind or
/// setting that shapes the cloths starts anew: the models' own parts are drawn until the new cloths hang.
#[allow(clippy::too_many_arguments, clippy::type_complexity)] // system parameters
pub(crate) fn follow(
    mut commands: Commands,
    mut state: ResMut<WorldCloth>,
    (settings, own, rules, library): (Res<ClothSettings>, Res<ClothPartsSettings>, Res<ClothRules>, Res<ClothLibrary>),
    streaming: Option<Res<Streaming>>,
    parking: Option<Res<WorldspaceParking>>,
    server: Res<AssetServer>,
    read: Res<Assets<ClothModel>>,
    meshes: Option<ResMut<Assets<Mesh>>>,
    looks: Option<Res<Assets<StandardMaterial>>>,
    (mut loaded, mut unloaded): (MessageReader<CellLoaded>, MessageReader<CellUnloaded>),
    mut promote: MessageWriter<PromoteToEntity>,
    parts: Query<(Entity, &LodPart, &Mesh3d), Allow<Disabled>>,
) {
    let (Some(streaming), Some(mut meshes)) = (streaming, meshes) else { return };
    let made = Made { bend: settings.bend, smallest: own.smallest_m };
    if state.made != Some(made) || rules.is_changed() || library.is_changed() {
        state.take_down(&mut commands);
        (state.made, state.look_around) = (Some(made), true);
        if state.watch.is_none() {
            state.watch = Some(commands.spawn(Observer::new(note)).id());
        }
        return;
    }
    let left: HashSet<(WorldspaceId, IVec3)> = unloaded.read().filter(|c| c.level < Level::Near).map(|c| (c.worldspace.clone(), c.cell)).collect();
    state.covered.retain(|_, c| streaming.cell_entity(&c.world, c.cell).is_some() && !left.contains(&(c.world.clone(), c.cell)));
    let new = std::mem::take(&mut state.new);
    if std::mem::take(&mut state.look_around) {
        loaded.clear();
        for part in &parts {
            state.add_part(&mut commands, &rules, &streaming, &server, part);
        }
        for (world, cell) in streaming.covered_cells() {
            state.add_covered(&rules, &streaming, &server, world, cell);
        }
    } else {
        for part in new.into_iter().filter_map(|e| parts.get(e).ok()) {
            state.add_part(&mut commands, &rules, &streaming, &server, part);
        }
        for cell in loaded.read().filter(|c| c.level >= Level::Near) {
            state.add_covered(&rules, &streaming, &server, &cell.worldspace, cell.cell);
        }
    }
    state.forget(&mut commands);
    if state.models.is_empty() {
        return;
    }
    state.make(made, &rules, &library.0, &server, &read, &mut meshes);
    promote.write_batch(state.hang(&mut commands, parking.as_deref(), looks.as_deref()));
}

/// The view distance changed: the cloth reaches as far as its model.
#[allow(clippy::type_complexity)] // system parameters
pub(crate) fn rerange(mut commands: Commands, mut state: ResMut<WorldCloth>, parts: Query<(&LodPart, &OwnPart), (Changed<LodPart>, Allow<Disabled>)>) {
    for (part, OwnPart(key)) in &parts {
        let Some(placed) = state.placed.get_mut(key).filter(|p| !Arc::ptr_eq(&p.chain, &part.chain)) else { continue };
        placed.chain = part.chain.clone();
        for (_, cloth) in placed.cloths.iter().flatten() {
            let mut cloth = commands.entity(*cloth);
            cloth.try_insert(placed.chain.layers().clone());
            match placed.chain.whole_range() {
                Some(range) => cloth.try_insert(range),
                None => cloth.try_remove::<VisibilityRange>(),
            };
        }
    }
}

/// Once the cloths of a part all hang, the model's own is hidden, in the same frame. If one of them is refused, the own part stays.
pub(crate) fn settle(mut commands: Commands, mut state: ResMut<WorldCloth>, changed: Query<&Draped, Changed<Hung>>, hung: Query<&Hung>) {
    let WorldCloth { models, placed, .. } = &mut *state;
    let parts: BTreeSet<(Key, u32)> = changed.iter().map(|d| (d.key, d.material)).collect();
    for (key, material) in parts {
        let Some(placed) = placed.get_mut(&key) else { continue };
        let Some(Model::Ready(ready)) = models.get(&placed.model) else { continue };
        let Some(cloths) = &mut placed.cloths else { continue };
        let states: Vec<_> = cloths.iter().filter(|(of, _)| *of == material).map(|(_, cloth)| hung.get(*cloth).ok().map(Hung::drawn)).collect();
        if states.contains(&None) {
            continue;
        }
        let all = states.iter().all(|drawn| *drawn == Some(true));
        if all {
            placed.drawn.insert(material);
        } else {
            placed.drawn.remove(&material);
            for (_, cloth) in cloths.extract_if(.., |(of, _)| *of == material) {
                commands.entity(cloth).try_despawn();
            }
        }
        placed.hide(&mut commands, ready, material, all);
    }
}

#[cfg(test)]
impl WorldCloth {
    /// Models, placements with cloth or waiting for it, and scene-drawn ones known.
    pub fn held(&self) -> [usize; 3] {
        [self.models.len(), self.placed.len(), self.covered.len()]
    }

    pub fn is_watching(&self) -> bool {
        self.watch.is_some()
    }
}

