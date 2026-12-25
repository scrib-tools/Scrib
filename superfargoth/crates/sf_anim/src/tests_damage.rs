//! Broken animation files (`sf_damage`): an error with the file's name, whatever is wrong with them.

use sf_damage::Broken;

use crate::{AnimImporter, BvhAnimImporter, GltfAnimImporter};

const BVH: &str = "HIERARCHY\nROOT Hips\n{\n\tOFFSET 0 90 0\n\tCHANNELS 6 Xposition Yposition Zposition Zrotation Xrotation Yrotation\n\tJOINT Neck\n\t{\n\t\tOFFSET 0 40 0\n\t\tCHANNELS 3 Zrotation Xrotation Yrotation\n\t\tEnd Site\n\t\t{\n\t\t\tOFFSET 0 10 0\n\t\t}\n\t}\n}\nMOTION\nFrames: 2\nFrame Time: 0.033333\n0 90 0 0 0 0 0 0 0\n1 91 2 10 20 30 5 5 5\n";

const JSON: &str = r#"{"asset": {"version": "2.0"}, "scenes": [{"nodes": [0]}],
"nodes": [{"name": "Root", "children": [1]}, {"name": "Tip", "translation": [0, 1, 0]}],
"skins": [{"joints": [0, 1]}],
"animations": [{"name": "Nod", "samplers": [{"input": 0, "output": 1}, {"input": 0, "output": 2, "interpolation": "STEP"}],
"channels": [{"sampler": 0, "target": {"node": 0, "path": "translation"}}, {"sampler": 1, "target": {"node": 1, "path": "rotation"}}]}],
"buffers": [{"byteLength": 64}],
"bufferViews": [{"buffer": 0, "byteLength": 8}, {"buffer": 0, "byteOffset": 8, "byteLength": 24}, {"buffer": 0, "byteOffset": 32, "byteLength": 32}],
"accessors": [{"bufferView": 0, "componentType": 5126, "count": 2, "type": "SCALAR", "min": [0], "max": [1]},
{"bufferView": 1, "componentType": 5126, "count": 2, "type": "VEC3"}, {"bufferView": 2, "componentType": 5126, "count": 2, "type": "VEC4"}]}"#;

fn glb(json: &[u8]) -> Vec<u8> {
    let bin: Vec<u8> = [0.0f32, 1.0, 0.0, 0.0, 0.0, 1.0, 2.0, 3.0, 0.0, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0, 0.0].iter().flat_map(|v| v.to_le_bytes()).collect();
    let file = gltf::binary::Glb { header: gltf::binary::Header { magic: *b"glTF", version: 2, length: 0 }, json: json.into(), bin: Some(bin.into()) };
    file.to_vec().unwrap()
}

fn read(importer: &dyn AnimImporter, path: &str, bytes: &[u8]) -> Result<(), String> {
    importer.import(path, bytes).map(drop).map_err(|e| e.to_string()).inspect_err(|e| assert!(e.contains(path), "{e}"))
}

fn run(cases: u64, seed: u64) {
    let broken = |name| Broken::new(name).seed(seed).cases(cases);
    let clips = |bytes: &[u8]| read(&GltfAnimImporter, "clips/x.glb", bytes);
    broken("sf_anim: glb").bytes(&glb(JSON.as_bytes()), clips);
    broken("sf_anim: glTF text").text(JSON, |json| clips(&glb(json)));
    broken("sf_anim: bvh").text(BVH, |b| read(&BvhAnimImporter::default(), "clips/x.bvh", b));
}

#[test]
fn a_broken_file_is_an_error() {
    run(1200, 1);
}

#[test]
#[ignore = "measurement: the long run over broken animation files, minutes"]
fn long_run() {
    run(100_000, 2);
}
