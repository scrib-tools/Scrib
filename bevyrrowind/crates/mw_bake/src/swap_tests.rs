//! A mod's `.glb` over a made-up `.nif` of the same path, through the bake's own steps.

use std::sync::Arc;

use sf_bake::{Baker, ProductKey, Store};
use sf_controller::CollisionMesh;
use sf_controller::steps::COLLISION_COOK;
use sf_model::steps::{MeshCookStep, ModelInfoStep};
use sf_model::{Cooked, ModelInfo};
use sf_records::RecordDb;
use sf_vfs::{MemSource, Vfs};
use tes3::esp::{Bodypart, FileType, Header, Plugin, Static, TES3Object};
use tes3::nif::glam::{Vec2, Vec3};
use tes3::nif::{
    NiAVObject, NiGeometry, NiGeometryData, NiNode, NiObject, NiStream, NiTriBasedGeom, NiTriBasedGeomData, NiTriShape, NiTriShapeData,
};

use crate::texture_profiles::TextureSources;

/// One triangle of 70 game units a side.
fn nif() -> Vec<u8> {
    let mut s = NiStream::new();
    let base = NiGeometryData {
        vertices: vec![Vec3::ZERO, Vec3::X * 70.0, Vec3::Z * 70.0],
        normals: vec![Vec3::Y; 3],
        uv_sets: vec![Vec2::ZERO; 3],
        ..NiGeometryData::default()
    };
    let data = NiTriShapeData { base: NiTriBasedGeomData { base }, triangles: vec![[0, 1, 2]], ..NiTriShapeData::default() };
    let data = s.insert(data);
    let shape = NiTriShape { base: NiTriBasedGeom { base: NiGeometry { geometry_data: data.cast(), ..NiGeometry::default() } } };
    let shape = s.insert(shape).cast::<NiAVObject>();
    let root = s.insert(NiNode { children: vec![shape], ..NiNode::default() });
    s.roots.push(root.cast::<NiObject>());
    s.save_bytes().unwrap()
}

/// Two triangles, one metre up, with a picture beside the model.
fn glb() -> Vec<u8> {
    let corners = [[0.0f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]];
    let bin: Vec<u8> = corners.iter().flatten().flat_map(|v| v.to_le_bytes()).collect();
    let mut json = format!(
        r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[0]}}],"nodes":[{{"translation":[0,1,0],"mesh":0}}],
        "meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}},"material":0}}]}}],
        "materials":[{{"pbrMetallicRoughness":{{"baseColorTexture":{{"index":0}}}}}}],"textures":[{{"source":0}}],
        "images":[{{"uri":"../../textures/new/chair.png"}}],"buffers":[{{"byteLength":{n}}}],"bufferViews":[{{"buffer":0,"byteLength":{n}}}],
        "accessors":[{{"bufferView":0,"componentType":5126,"count":6,"type":"VEC3","min":[0,0,0],"max":[1,1,0]}}]}}"#,
        n = bin.len()
    )
    .into_bytes();
    while !json.len().is_multiple_of(4) {
        json.push(b' ');
    }
    let word = |n: usize| u32::try_from(n).unwrap().to_le_bytes();
    let head = [b"glTF".as_slice(), &word(2), &word(28 + json.len() + bin.len())].concat();
    [head, word(json.len()).to_vec(), b"JSON".to_vec(), json, word(bin.len()).to_vec(), b"BIN\0".to_vec(), bin].concat()
}

fn db() -> RecordDb {
    let part = Bodypart { id: "hand".into(), mesh: "b\\hand.nif".into(), ..Bodypart::default() };
    let objects: Vec<TES3Object> = vec![
        Header { file_type: FileType::Esm, ..Header::default() }.into(),
        Static { id: "chair".into(), mesh: "f\\chair.nif".into(), ..Static::default() }.into(),
        part.into(),
    ];
    let vfs = Vfs::builder().mount(MemSource::new("data").with("Test.esm", Plugin { objects }.save_bytes().unwrap())).build();
    mw_records::load(&vfs, &["Test.esm".to_owned()]).unwrap().db
}

struct Baked {
    dir: tempfile::TempDir,
    baker: Baker,
}

impl Baked {
    fn bytes(&self, step: &str) -> Vec<u8> {
        self.baker.store().get(&self.baker.product(&ProductKey::new(step, CHAIR)).unwrap()).unwrap()
    }
    fn info(&self) -> ModelInfo {
        ModelInfoStep::decode(&self.bytes(ModelInfoStep::ID)).unwrap()
    }
}

const CHAIR: &str = "meshes/f/chair.nif";

fn bake(vfs: Vfs) -> (Baked, Vec<String>) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("Data Files")).unwrap();
    std::fs::write(dir.path().join("Data Files/Morrowind.esm"), "").unwrap();
    let install = mw_install::MorrowindInstall::open(dir.path()).unwrap();
    let vfs = Arc::new(vfs);
    let importers = crate::importers().with_swaps(crate::model_swaps(&vfs, &db()));
    let inputs = Arc::new(crate::VfsInputs::new(vfs.clone(), &install, dir.path().join("memo")));
    let mut baker = crate::model_baker_with(Store::open(dir.path().join("store")).unwrap(), inputs, &importers);
    let paths = [CHAIR.to_owned()];
    let report = crate::delight::bake_delight(&mut baker, &importers, &vfs, &paths, 0.5, &TextureSources::default());
    let textures = report.uses.into_iter().map(|u| u.texture).collect();
    (Baked { dir, baker }, textures)
}

#[test]
fn a_mods_glb_is_what_is_seen_and_the_nif_what_is_touched() {
    let game = || MemSource::new("game").with(CHAIR, nif()).with("meshes/b/hand.nif", nif());
    let modded = || MemSource::new("mod").with("meshes/f/chair.glb", glb()).with("meshes/b/hand.glb", glb());
    let (old, no_picture) = bake(Vfs::builder().mount(game()).build());
    assert_eq!((old.info().triangles, no_picture.len()), (1, 0));

    let vfs = Vfs::builder().mount(game()).mount(modded()).build();
    let swaps = crate::model_swaps(&vfs, &db());
    assert_eq!(swaps.iter().collect::<Vec<_>>(), [(CHAIR, "meshes/f/chair.glb")], "parts of a body stay");
    let (new, pictures) = bake(vfs);
    let info = new.info();
    assert_eq!(info.triangles, 2);
    assert_eq!((info.bounds.min[1], info.bounds.max[1]), (1.0, 2.0), "metres, Y up, the file's own nodes");
    assert!(matches!(Cooked::from_bytes(&new.bytes(MeshCookStep::ID)).unwrap(), Cooked::Static(_)), "the world draws the cooked one");
    assert_eq!(pictures, ["textures/new/chair.png"], "its picture goes through the texture bake");
    let solid = CollisionMesh::from_bytes(&new.bytes(COLLISION_COOK)).unwrap();
    assert_eq!(solid, CollisionMesh::from_bytes(&old.bytes(COLLISION_COOK)).unwrap(), "solid as before");
    assert_eq!(solid.triangles.len(), 1);
    let manifest = new.baker.manifest();
    assert_eq!(crate::swapped_models(new.baker.store(), &manifest, &swaps, &[CHAIR.to_owned()]), (vec![CHAIR], vec![]));
    assert!(crate::cooked_models(new.baker.store(), &manifest, [CHAIR]).contains(CHAIR));
    assert!(new.dir.path().exists());

    let (kept, _) = bake(Vfs::builder().mount(modded()).mount(game()).build());
    assert_eq!(kept.info().triangles, 1, "a later mod's .nif wins, as with pictures");
}
