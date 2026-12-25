//! People, creatures and the player as models (sample-model.md): a `sample.body` record (`records/bodies.ron`) gives whoever has its id a
//! figure with a skeleton, a `.glb` below `assets/`, and the graph that says which of its clips plays when
//! (`animation/*.animgraph.ron`). The game tells the graph three numbers: `speed`, `air` and `swim`. The engine does the rest: import
//! (`sf_model`, `sf_anim`), graph (`sf_anim_graph`), playing (`sf_anim_bevy`). Who has no record, or a wrong one, stays a capsule (`view.rs`).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use bevy::asset::RenderAssetUsages;
use bevy::mesh::skinning::SkinnedMeshInverseBindposes;
use bevy::prelude::*;
use bevy::tasks::futures::check_ready;
use bevy::tasks::{AsyncComputeTaskPool, Task};
use serde::{Deserialize, Serialize};
use sf_action_bevy::ActionBody;
use sf_anim::{AnimImporter, Clip, ClipRules, CookSettings, GltfAnimImporter, Looping, RootMotionMode, RootMotionRules, Skeleton, SkeletonRules, cook_clip};
use sf_anim_bevy::{AnimAsset, AnimDrive, AnimLod, Animator, SfAnimPlugin, spawn_rig};
use sf_anim_graph::asset::GraphAsset;
use sf_anim_graph::{CompileSource, compile_str};
use sf_bake::ProductKey;
use sf_controller::MoverMode;
use sf_model::{Cooked, GltfImporter, ModelImporter};
use sf_model_bevy::{CookedLodMeshes, CookedModelAsset, CookedSkin, SfMeshLoaderSettings, inverse_bindposes, resolve_joints, skinned_submesh_to_mesh, spawn_skinned};
use sf_records::{RecordDb, RecordId};
use sf_vfs::{Vfs, VfsPath};

use crate::fight::{PLAYER, Placed};
use crate::view::{self, Skin};
use crate::{Creature, Feel, Figure, Player, Standing};

/// The record kind of a body.
pub const BODY_KIND: &str = "sample.body";

/// How one looks (`sample.body`, its id a person's, a creature's or `sample/player`).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Body {
    /// The figure and its clips, a `.glb` below `assets/`.
    pub model: String,
    /// Which clip plays when, a `.animgraph.ron` below `assets/`; its clips are the model's, by name.
    pub graph: String,
    /// The model's materials that take the wearer's colour, by name; the others keep their own.
    #[serde(default)]
    pub paint: Vec<String>,
    /// The joint that carries the figure along in clips that travel; the game moves the body, so its way is taken out.
    #[serde(default)]
    pub root: Option<String>,
}

/// A model with a graph on it: every wearer of the same pair shares it.
type Pair = (String, String, Option<String>);

fn pair(body: &Body) -> Pair {
    (body.model.clone(), body.graph.clone(), body.root.clone())
}

/// Every body the records define, and the files they name.
#[derive(Resource, Clone, Default)]
pub(crate) struct Bodies {
    worn: BTreeMap<RecordId, Body>,
    files: BTreeMap<String, Arc<[u8]>>,
}

impl Bodies {
    /// # Errors
    /// A record is nobody's, or names a file that isn't there.
    pub(crate) fn read(records: &RecordDb, vfs: &Vfs, known: impl Fn(&RecordId) -> bool) -> Result<Self, String> {
        let mut bodies = Self::default();
        for (id, body) in records.iter::<Body>() {
            if id.as_str() != PLAYER && !known(id) {
                return Err(format!("`{BODY_KIND}` record `{id}`: no person or creature of that id"));
            }
            for path in [&body.model, &body.graph] {
                if !bodies.files.contains_key(path) {
                    let bytes = VfsPath::new(path).map_err(|e| e.to_string()).and_then(|p| vfs.read(&p).map_err(|e| e.to_string()));
                    bodies.files.insert(path.clone(), bytes.map_err(|e| format!("`{BODY_KIND}` record `{id}`: {path}: {e}"))?.into());
                }
            }
            bodies.worn.insert(id.clone(), body.clone());
        }
        Ok(bodies)
    }
}

/// A figure as the task leaves it.
struct Made {
    anim: AnimAsset,
    meshes: Vec<Mesh>,
    binds: SkinnedMeshInverseBindposes,
    /// Without its handles, which only the game can give.
    asset: CookedModelAsset,
}

/// A figure ready to be worn.
struct Ready {
    anim: Arc<AnimAsset>,
    asset: CookedModelAsset,
}

impl Ready {
    /// Meters, from the ground to the top of the head, as the model has it.
    fn height(&self) -> f32 {
        self.asset.bounds.max[1].max(f32::EPSILON)
    }
}

/// The figures being made, and those made; a pair that is in neither failed, and the log says why.
#[derive(Resource, Default)]
struct Figures {
    making: Vec<(Pair, Task<Result<Made, String>>)>,
    ready: BTreeMap<Pair, Ready>,
}

/// The clips of a model by their names.
struct Clips(BTreeMap<String, Clip>);

impl CompileSource for Clips {
    fn clip(&mut self, name: &str) -> Result<(ProductKey, Clip), String> {
        let clip = self.0.get(name).ok_or_else(|| format!("the model has no clip `{name}`"))?;
        Ok((ProductKey::new("anim.cook", name), clip.clone()))
    }

    fn subgraph(&mut self, name: &str) -> Result<GraphAsset, String> {
        Err(format!("`{name}`: a graph here is one file"))
    }
}

/// A model's file and a graph's, made into what the engine draws and plays.
fn make((model, graph, root): &Pair, files: &BTreeMap<String, Arc<[u8]>>) -> Result<Made, String> {
    let file = |path: &String| files.get(path).ok_or_else(|| format!("{path}: no such file"));
    let in_model = |e: &dyn ToString| format!("{model}: {}", e.to_string());
    let in_graph = |e: &dyn ToString| format!("{graph}: {}", e.to_string());
    let text = std::str::from_utf8(file(graph)?).map_err(|e| in_graph(&e))?;
    let bytes = file(model)?;

    let source = GltfAnimImporter.import(model, bytes).map_err(|e| in_model(&e))?;
    let joints = source.skeleton.as_ref().ok_or_else(|| in_model(&"it has no skeleton"))?;
    let rules = SkeletonRules { root_motion_joint: root.clone().or_else(|| source.root_motion.clone()), guess_tags: true, ..SkeletonRules::default() };
    let (skeleton, _) = Skeleton::with_rules(joints, &rules).map_err(|e| in_model(&e))?;
    let rules = ClipRules { looping: Looping::Whole, root_motion: RootMotionRules { mode: RootMotionMode::Ignore, ..RootMotionRules::default() }, ..ClipRules::default() };
    let clips = source.clips.iter().map(|clip| Ok((clip.name.clone(), cook_clip(&skeleton, clip, &rules, &CookSettings::default()).map_err(|e| in_model(&e))?)));
    let mut clips = Clips(clips.collect::<Result<_, String>>()?);
    let compiled = compile_str(graph, text, &skeleton, &mut clips).map_err(|e| in_graph(&e))?;
    let played = compiled.clips.iter().map(|slot| clips.0.get(&slot.product.subject).cloned().map(Arc::new).ok_or_else(|| in_graph(&slot.product.subject)));
    let played = played.collect::<Result<Vec<_>, _>>()?;
    let anim = AnimAsset::new(Arc::new(skeleton), Arc::new(compiled), played).map_err(|e| in_graph(&e))?;

    let figure = GltfImporter.import(model, bytes).map_err(|e| in_model(&e))?;
    let Cooked::Skinned(cooked) = sf_model::cook(&figure, &sf_model::CookSettings::default()).map_err(|e| in_model(&e))? else {
        return Err(in_model(&"no mesh of it hangs on the skeleton"));
    };
    let settings = SfMeshLoaderSettings::default();
    let (mut meshes, mut infos, mut parts) = (Vec::new(), Vec::new(), Vec::new());
    // The full figure only: a few people stand here, and nothing picks a coarser one.
    let full = cooked.model.lods.first().ok_or_else(|| in_model(&"it is empty"))?;
    for (i, sub) in full.submeshes.iter().enumerate() {
        let (mesh, info) = skinned_submesh_to_mesh(&cooked, 0, i, RenderAssetUsages::RENDER_WORLD, settings.compress).map_err(|e| in_model(&e))?;
        parts.push((meshes.len(), sub.material));
        meshes.push(mesh);
        infos.push(info);
    }
    let binds = inverse_bindposes(&cooked).map_err(|e| in_model(&e))?;
    let skin = CookedSkin {
        inverse_bindposes: Handle::default(),
        joints: cooked.joints.iter().map(|j| j.name.clone()).collect(),
        morph_targets: cooked.morph_targets.clone(),
        parts: cooked.parts.clone(),
        meshes: infos,
    };
    let asset = CookedModelAsset {
        meshes: Vec::new(),
        lods: vec![CookedLodMeshes { error: full.error, parts }],
        materials: cooked.model.materials.clone(),
        bounds: cooked.model.bounds,
        skipped: None,
        ray_tracing: None,
        skin: Some(skin),
    };
    Ok(Made { anim, meshes, binds, asset })
}

/// Dresses who has a body record. [`crate::ViewPlugin`] adds it; it needs the assets of meshes, skins and materials.
pub struct BodiesPlugin;

impl Plugin for BodiesPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<SfAnimPlugin>() {
            app.add_plugins(SfAnimPlugin);
        }
        app.init_resource::<Bodies>()
            .init_resource::<Figures>()
            .add_systems(Startup, begin)
            .add_systems(Update, (finish.run_if(|figures: Res<Figures>| !figures.making.is_empty()), dress, drive).chain().after(view::Drawn));
    }
}

fn begin(bodies: Res<Bodies>, mut figures: ResMut<Figures>) {
    for pair in bodies.worn.values().map(pair).collect::<BTreeSet<_>>() {
        let (what, files) = (pair.clone(), bodies.files.clone());
        figures.making.push((pair, AsyncComputeTaskPool::get().spawn(async move { make(&what, &files) })));
    }
}

fn finish(mut figures: ResMut<Figures>, mut meshes: ResMut<Assets<Mesh>>, mut binds: ResMut<Assets<SkinnedMeshInverseBindposes>>) {
    let Figures { making, ready } = &mut *figures;
    making.retain_mut(|(pair, task)| {
        let Some(made) = check_ready(task) else { return true };
        match made {
            Ok(mut made) => {
                made.asset.meshes = made.meshes.into_iter().map(|m| meshes.add(m)).collect();
                if let Some(skin) = &mut made.asset.skin {
                    skin.inverse_bindposes = binds.add(made.binds);
                }
                ready.insert(pair.clone(), Ready { anim: Arc::new(made.anim), asset: made.asset });
            }
            Err(why) => error!("{why}; who wears it stays a capsule"),
        }
        false
    });
}

/// One who shows a model instead of the capsule.
#[derive(Component)]
pub struct Dressed;

/// The model somebody wears: a child of the drawn body.
#[derive(Component)]
pub struct Worn {
    /// The body that moves.
    wearer: Entity,
    /// The wearer's height, and the model's own; meters.
    height: f32,
    own: f32,
}

type Drawn = (Entity, Option<&'static Standing>, Option<&'static ChildOf>, Option<&'static Children>);
type Undressed = (Or<(With<Figure>, With<Standing>)>, Without<Dressed>);

fn dress(
    mut commands: Commands,
    (bodies, figures, feel): (Res<Bodies>, Res<Figures>, Res<Feel>),
    drawn: Query<Drawn, Undressed>,
    (creatures, players, skins): (Query<(&Placed, &Creature)>, Query<(), With<Player>>, Query<(), With<Skin>>),
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    for (entity, standing, parent, children) in &drawn {
        let wearer = parent.map_or(entity, ChildOf::parent);
        let who = if let Some(Standing { id, person, .. }) = standing {
            Some((entity, id.clone(), person.height, person.material))
        } else if let Ok((Placed(_, id), creature)) = creatures.get(wearer) {
            Some((wearer, id.clone(), creature.height, creature.material))
        } else {
            players.contains(wearer).then(|| (wearer, RecordId::new(PLAYER), feel.height, sf_level::Material::White))
        };
        let Some((wearer, id, height, colour)) = who else { continue };
        let Some(body) = bodies.worn.get(&id) else { continue };
        let Some(ready) = figures.ready.get(&pair(body)) else { continue };
        let model = commands
            .spawn((
                Worn { wearer, height, own: ready.height() },
                Animator::new(Arc::clone(&ready.anim)),
                AnimDrive::default(),
                AnimLod::new(height),
                Transform::from_scale(Vec3::splat(height / ready.height())),
                Visibility::default(),
                ChildOf(entity),
            ))
            .id();
        let rig = spawn_rig(&mut commands, model, &ready.anim.skeleton);
        let joints = ready.asset.skin.as_ref().map(|skin| resolve_joints(skin, |name| rig.find(&ready.anim.skeleton, name)));
        commands.entity(entity).insert(Dressed);
        match joints {
            Some(Ok(joints)) => {
                spawn_skinned(&mut commands, model, &ready.asset, 0, &joints, |mesh, n| {
                    let material = &ready.asset.materials[n as usize];
                    let [r, g, b, a] = material.base_color;
                    let own = StandardMaterial { base_color: Color::linear_rgba(r, g, b, a), ..view::paint([1.0; 3]) };
                    let look = if body.paint.contains(&material.name) { view::paint(colour.srgb()) } else { own };
                    mesh.insert(MeshMaterial3d(materials.add(look)));
                });
                for skin in children.into_iter().flatten().filter(|c| skins.contains(**c)) {
                    commands.entity(*skin).despawn();
                }
            }
            Some(Err(e)) => {
                error!("{}: {e}", body.model);
                commands.entity(model).despawn();
            }
            None => commands.entity(model).despawn(),
        }
    }
}

/// Tells each graph how its wearer moves, and keeps the player's model at the height its tunable says.
fn drive(feel: Res<Feel>, movers: Query<(&ActionBody, Has<Player>)>, mut worn: Query<(&Worn, &mut Animator, &mut AnimDrive, &mut Transform, &mut AnimLod)>) {
    for (worn, mut animator, mut drive, mut place, mut lod) in &mut worn {
        let Ok((body, player)) = movers.get(worn.wearer) else { continue };
        let height = if player { feel.height } else { worn.height };
        let scale = height / worn.own;
        place.set_if_neq(Transform::from_scale(Vec3::splat(scale)));
        lod.height = height;
        // In the model's own meters and its own frame: a small one takes more steps for the same way.
        let velocity = body.loco.motion.velocity / scale;
        drive.velocity = Quat::from_rotation_y(-body.loco.motion.yaw) * velocity;
        let swims = matches!(body.loco.mode, MoverMode::Swim { .. });
        animator.set_float("speed", velocity.xz().length());
        animator.set_bool("air", !swims && body.loco.grounded.is_none());
        animator.set_bool("swim", swims);
    }
}
