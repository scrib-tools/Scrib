//! BG-223: the reveal's shown set holds only for specimens something still draws (UE5 PSO
//! precaching waits for the PSOs of components that are still there to draw).
//!
//! Each test plays a door hold end to end without a GPU: the main world (the scan, the gate and a
//! client stepping it every frame) and a bare render world (`PipelinePrecache`,
//! `precache_specimens_with`, `RenderAssets<RenderMesh>`, `ErasedRenderAssets<PreparedMaterial>`)
//! exchange requests and status as `PrecachePlugin` does (`sync_requests`, `report_tags`). A
//! prepared specimen with no specialiser resolves to no pipeline (ready); an unprepared one waits
//! for its assets, which is where each stuck case sat: the render world keeps it pending forever,
//! and the tests show the gate opening anyway once nothing draws it.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use bevy::asset::io::{AssetReader, AssetReaderError, AssetSourceBuilder, PathStream, Reader, VecReader};
use bevy::asset::{AssetPlugin, LoadState, UntypedAssetId};
use bevy::ecs::system::SystemState;
use bevy::mesh::{MeshPlugin, PrimitiveTopology};
use bevy::prelude::*;
use bevy_material::MaterialProperties;
use bevy_mesh::{BaseMeshPipelineKey, MeshAttributeCompressionFlags, MeshVertexBufferLayout, MeshVertexBufferLayouts, VertexBufferLayout};
use bevy_pbr::precache::{PrecacheParam, precache_specimens_with};
use bevy_pbr::{MeshPipelineKey, PreparedMaterial};
use bevy_render::{
    erased_render_asset::ErasedRenderAssets,
    material_bind_groups::MaterialBindingId,
    mesh::{RenderMesh, RenderMeshBufferInfo},
    render_asset::RenderAssets,
};

use crate::precache::{PipelinePrecache, Precache, Progress, report_tags, sync_requests};
use crate::{RESIDENT_TAG, ResidentWarmup, RevealAsk, RevealCheck, RevealGate, SETTLE_FRAMES};

#[derive(Resource)]
struct Focus(Entity);

#[derive(Resource, Default)]
struct Opened(Vec<bool>);

fn client(mut reveal: RevealCheck, focus: Res<Focus>, mut opened: ResMut<Opened>) {
    let status = reveal.step(RevealAsk { kind: "door", place: "test", focus: Some(focus.0), cells: true, gated: false, give_up: false, precompile: false });
    opened.0.push(status.open);
}

/// An asset source whose reads never finish: what it loads stays `Loading` (a slow disk or a
/// large file, deterministically).
struct HangReader;

impl AssetReader for HangReader {
    async fn read<'a>(&'a self, _: &'a Path) -> Result<impl Reader + 'a, AssetReaderError> {
        std::future::pending::<Result<VecReader, AssetReaderError>>().await
    }
    async fn read_meta<'a>(&'a self, _: &'a Path) -> Result<impl Reader + 'a, AssetReaderError> {
        std::future::pending::<Result<VecReader, AssetReaderError>>().await
    }
    async fn read_directory<'a>(&'a self, path: &'a Path) -> Result<Box<PathStream>, AssetReaderError> {
        Err(AssetReaderError::NotFound(path.to_path_buf()))
    }
    async fn is_directory<'a>(&'a self, _: &'a Path) -> Result<bool, AssetReaderError> {
        Ok(false)
    }
}

fn mesh() -> Mesh {
    Mesh::new(PrimitiveTopology::TriangleList, bevy::asset::RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0.0f32; 3]; 3])
}

struct Rig {
    app: App,
    render: World,
    state: SystemState<PrecacheParam<'static, 'static>>,
}

impl Rig {
    /// A hold at a focus at the origin; one camera key known to the render world.
    fn new() -> Self {
        let mut app = App::new();
        app.register_asset_source("hang", AssetSourceBuilder::new(|| Box::new(HangReader)));
        app.add_plugins((MinimalPlugins, AssetPlugin::default(), MeshPlugin))
            .init_asset::<StandardMaterial>()
            .init_asset::<Image>()
            .init_resource::<Precache>()
            .init_resource::<RevealGate>()
            .init_resource::<ResidentWarmup>()
            .init_resource::<Opened>()
            .add_systems(Update, client)
            .add_systems(
                PostUpdate,
                (crate::resident_warm::begin_resident_frame, crate::resident_warm::scan_resident::<StandardMaterial>).chain(),
            );
        let focus = app.world_mut().spawn(GlobalTransform::IDENTITY).id();
        app.insert_resource(Focus(focus));
        let mut render = World::new();
        render.init_resource::<RenderAssets<RenderMesh>>();
        render.init_resource::<ErasedRenderAssets<PreparedMaterial>>();
        let mut precache = PipelinePrecache::default();
        precache.views_mut().insert_main(MeshPipelineKey::from_msaa_samples(1));
        render.insert_resource(precache);
        let state = SystemState::<PrecacheParam<'static, 'static>>::new(&mut render);
        Self { app, render, state }
    }

    /// One frame: main world, then the render world's extract, precache step and status report.
    fn frame(&mut self) {
        self.app.update();
        let main = self.app.world().resource::<Precache>().clone();
        sync_requests(&main, &mut self.render.resource_mut::<PipelinePrecache>());
        precache_specimens_with(&mut self.render, &mut self.state, |_, _| false);
        report_tags(&main, self.render.resource::<PipelinePrecache>(), |_| Progress::Ready);
    }

    /// Runs up to `n` frames; the frame the gate opened at (1-based), if it did.
    fn run_until_open(&mut self, n: usize) -> Option<usize> {
        (1..=n).find(|_| {
            self.frame();
            self.app.world().resource::<Opened>().0.last() == Some(&true)
        })
    }

    /// The render world has `mesh` and `material` prepared (no specialiser: no pipeline to wait for).
    fn prepare(&mut self, mesh: AssetId<Mesh>, material: UntypedAssetId) {
        let layout = MeshVertexBufferLayouts::default().insert(MeshVertexBufferLayout::new(
            Vec::new(),
            VertexBufferLayout { array_stride: 12, ..Default::default() },
            MeshAttributeCompressionFlags::empty(),
        ));
        let key_bits = BaseMeshPipelineKey::from_primitive_topology_and_strip_index(PrimitiveTopology::TriangleList, None);
        self.render.resource_mut::<RenderAssets<RenderMesh>>().insert(
            mesh,
            RenderMesh { vertex_count: 3, aabb_center: Vec3::ZERO, buffer_info: RenderMeshBufferInfo::NonIndexed, key_bits, layout },
        );
        let properties = Arc::new(MaterialProperties::default());
        self.render
            .resource_mut::<ErasedRenderAssets<PreparedMaterial>>()
            .insert(material, PreparedMaterial { binding: MaterialBindingId::default(), properties });
    }

    fn pending(&self) -> usize {
        let world = self.app.world();
        world.resource::<ResidentWarmup>().pending(world.get_resource::<Precache>())
    }

    fn describe(&self) -> String {
        let world = self.app.world();
        world.resource::<ResidentWarmup>().describe(world.get_resource::<Precache>(), world.get_resource::<AssetServer>())
    }

    /// The render world's own view of the tag: specimens still waiting for their assets.
    fn stuck_in_render_world(&self) -> usize {
        let main = self.app.world().resource::<Precache>();
        main.pending_specimens(RESIDENT_TAG).iter().filter(|(_, p)| *p == Progress::PendingAssets).count()
    }

    fn add_mesh(&mut self) -> Handle<Mesh> {
        self.app.world_mut().resource_mut::<Assets<Mesh>>().add(mesh())
    }

    fn add_material(&mut self, material: StandardMaterial) -> Handle<StandardMaterial> {
        self.app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(material)
    }

    fn spawn(&mut self, mesh: &Handle<Mesh>, material: &Handle<StandardMaterial>, x: f32) -> Entity {
        self.app
            .world_mut()
            .spawn((Mesh3d(mesh.clone()), MeshMaterial3d(material.clone()), GlobalTransform::from_xyz(x, 0.0, 0.0), InheritedVisibility::VISIBLE))
            .id()
    }

    /// Updates until `id`'s load state is `Failed` (the asset server reads on its IO threads).
    fn wait_failed(&mut self, id: UntypedAssetId) {
        let start = Instant::now();
        while !matches!(self.app.world().resource::<AssetServer>().get_load_state(id), Some(LoadState::Failed(_))) {
            assert!(start.elapsed() < Duration::from_secs(10), "the load never failed");
            self.frame();
            std::thread::sleep(Duration::from_millis(2));
        }
    }
}

/// A shown mesh whose entity is despawned during the hold (its handle dropped, so its render
/// asset never comes) stays pending in the render world for good; the hold stops counting it and
/// opens. Before BG-223 the tag's count held until the 10 s cap (`resident 1`, compiling 0).
#[test]
fn a_despawned_entity_no_longer_holds_the_reveal() {
    let mut rig = Rig::new();
    let (gone, kept) = (rig.add_mesh(), rig.add_mesh());
    let material = rig.add_material(StandardMaterial::default());
    let entity = rig.spawn(&gone, &material, 3.0);
    rig.spawn(&kept, &material, -3.0);
    rig.prepare(kept.id(), material.id().untyped());
    assert_eq!(rig.run_until_open(10), None, "held on the specimen whose mesh is not prepared");
    assert_eq!(rig.pending(), 1);
    let text = rig.describe();
    assert!(text.contains("assets 1") && text.contains(&gone.id().untyped().to_string()), "names it: {text}");

    rig.app.world_mut().despawn(entity);
    drop(gone);
    let opened = rig.run_until_open(SETTLE_FRAMES as usize + 3);
    assert!(opened.is_some(), "opens once nothing draws it: {}", rig.describe());
    assert_eq!(rig.stuck_in_render_world(), 1, "the render world still waits for it (what held before)");
    assert!(rig.describe().contains("not drawn 1"), "{}", rig.describe());
}

/// A material swapped on a shown entity during the hold: the old specimen is dropped, the new one
/// holds while its assets are not prepared (the gate's job) and the reveal opens once they are.
#[test]
fn a_swapped_material_holds_only_for_the_new_one() {
    let mut rig = Rig::new();
    let mesh = rig.add_mesh();
    let (old, new) = (rig.add_material(StandardMaterial::default()), rig.add_material(StandardMaterial { unlit: true, ..default() }));
    let entity = rig.spawn(&mesh, &old, 2.0);
    assert_eq!(rig.run_until_open(5), None);
    rig.app.world_mut().entity_mut(entity).insert(MeshMaterial3d(new.clone()));
    drop(old);
    assert_eq!(rig.run_until_open(10), None, "the new specimen is not prepared: still held");
    assert_eq!(rig.pending(), 1, "only the new one: {}", rig.describe());
    rig.prepare(mesh.id(), new.id().untyped());
    assert!(rig.run_until_open(SETTLE_FRAMES as usize + 3).is_some(), "{}", rig.describe());
    assert_eq!(rig.app.world().resource::<ResidentWarmup>().requested(), 2);
}

/// A mesh whose load fails after its specimen was requested: requested while loading (the render
/// world waits for it), dropped once failed (it can never draw), counted as never arriving.
#[test]
fn a_mesh_that_fails_to_load_no_longer_holds() {
    let mut rig = Rig::new();
    let broken: Handle<Mesh> = rig.app.world().resource::<AssetServer>().load("bg223/missing.mesh");
    let material = rig.add_material(StandardMaterial::default());
    rig.prepare(AssetId::default(), material.id().untyped());
    rig.spawn(&broken, &material, 1.0);
    rig.wait_failed(broken.id().untyped());
    let opened = rig.run_until_open(SETTLE_FRAMES as usize + 3);
    assert!(opened.is_some(), "{}", rig.describe());
    assert_eq!(rig.app.world().resource::<ResidentWarmup>().failed(), 1);
}

/// Textures: one nothing will ever load (a handle with no load state, not in `Assets<Image>`;
/// before BG-223 it counted as ready, so the specimen was requested and its material never
/// prepared) and one whose load fails (waits while loading, then skipped). Neither holds the
/// reveal once it can no longer arrive; the near-textures term does not wait on them either.
#[test]
fn textures_that_never_arrive_do_not_hold() {
    let mut rig = Rig::new();
    let mesh = rig.add_mesh();
    let orphan = rig.app.world().resource::<Assets<Image>>().reserve_handle();
    let failing: Handle<Image> = rig.app.world().resource::<AssetServer>().load("bg223/missing.png");
    let a = rig.add_material(StandardMaterial { base_color_texture: Some(orphan), ..default() });
    let b = rig.add_material(StandardMaterial { normal_map_texture: Some(failing.clone()), ..default() });
    rig.prepare(mesh.id(), AssetId::<StandardMaterial>::default().untyped());
    rig.spawn(&mesh, &a, 1.0);
    rig.spawn(&mesh, &b, -1.0);
    rig.wait_failed(failing.id().untyped());
    let opened = rig.run_until_open(SETTLE_FRAMES as usize + 3);
    assert!(opened.is_some(), "{}", rig.describe());
    let warm = rig.app.world().resource::<ResidentWarmup>();
    assert_eq!((warm.requested(), warm.failed()), (0, 2), "neither requested, both counted");
}

/// The gate's real job stays: a live shown specimen holds while its pipeline is queued or
/// compiling, by the render world's report, and opens when it is ready.
#[test]
fn a_live_specimen_still_holds_while_compiling() {
    let mut rig = Rig::new();
    let mesh = rig.add_mesh();
    let material = rig.add_material(StandardMaterial::default());
    rig.spawn(&mesh, &material, 1.0);
    rig.prepare(mesh.id(), material.id().untyped());
    rig.frame();
    rig.frame();
    let main = rig.app.world().resource::<Precache>().clone();
    let specimen = crate::Specimen { mesh: mesh.id(), material: material.id().untyped(), flags: crate::SpecimenFlags::SHADOW_CASTER };
    for progress in [Progress::Queued, Progress::Compiling] {
        main.report_with(vec![crate::PrecacheStatus::default()], vec![crate::PendingSpecimen { tag: 0, specimen, progress }]);
        rig.app.update();
        assert_eq!(rig.pending(), 1, "{progress:?} holds");
        assert_eq!(rig.app.world().resource::<Opened>().0.last(), Some(&false));
    }
    assert!(rig.run_until_open(SETTLE_FRAMES as usize + 3).is_some());
}

/// The other side of BG-223: a shown mesh and a shown texture that are still loading (they can
/// arrive) hold the reveal, the mesh as a render-world asset wait, the texture as the textures term.
#[test]
fn a_loading_mesh_or_texture_still_holds() {
    let mut rig = Rig::new();
    let server = rig.app.world().resource::<AssetServer>().clone();
    let slow_mesh: Handle<Mesh> = server.load("hang://bg223/slow.mesh");
    let slow_texture: Handle<Image> = server.load("hang://bg223/slow.png");
    let plain = rig.add_material(StandardMaterial::default());
    let textured = rig.add_material(StandardMaterial { base_color_texture: Some(slow_texture.clone()), ..default() });
    let mesh = rig.add_mesh();
    rig.spawn(&slow_mesh, &plain, 1.0);
    rig.spawn(&mesh, &textured, -1.0);
    // The render world has everything but the loading mesh: only the loads can hold.
    rig.prepare(mesh.id(), textured.id().untyped());
    rig.prepare(mesh.id(), plain.id().untyped());
    assert_eq!(rig.run_until_open(SETTLE_FRAMES as usize + 10), None, "held while they load: {}", rig.describe());
    for id in [slow_mesh.id().untyped(), slow_texture.id().untyped()] {
        assert!(matches!(server.get_load_state(id), Some(LoadState::Loading)), "{:?}", server.get_load_state(id));
    }
    assert_eq!(rig.pending(), 2, "{}", rig.describe());
    let text = rig.describe();
    assert!(text.contains("textures 1") && text.contains("assets 1"), "{text}");
    assert_eq!(rig.app.world().resource::<ResidentWarmup>().failed(), 0, "loading is not failing");
}
