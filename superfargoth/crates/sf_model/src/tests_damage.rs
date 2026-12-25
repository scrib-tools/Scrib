//! Broken glTF files (`sf_damage`): an error with the file's name, whatever is wrong with them.

use sf_damage::Broken;

use super::tests::{glb, quantised_cube_glb, skinned_glb, triangle_glb};
use super::*;

/// Reads it as a bake does: imported, then cooked.
fn read(bytes: &[u8]) -> Result<(), String> {
    let model = GltfImporter.import("meshes/x.glb", bytes).map_err(|e| e.to_string())?;
    crate::cook(&model, &crate::CookSettings::default()).map(drop).map_err(|e| e.to_string())
}

fn run(cases: u64, seed: u64) {
    for (name, file) in [("sf_model: triangle", triangle_glb()), ("sf_model: skin", skinned_glb()), ("sf_model: packed cube", quantised_cube_glb(None, None))] {
        let (cases, good) = (Broken::new(name).seed(seed).cases(cases).memory(64 << 20, 256), gltf::binary::Glb::from_slice(&file).unwrap());
        let (json, bin) = (String::from_utf8(good.json.to_vec()).unwrap(), good.bin.unwrap().to_vec());
        cases.bytes(&file, read);
        cases.text(&json, |json| read(&glb(std::str::from_utf8(json).map_err(|e| e.to_string())?, bin.clone())));
    }
}

#[test]
fn a_broken_file_is_an_error() {
    run(700, 1);
}

#[test]
#[ignore = "measurement: the long run over broken glTF models, minutes"]
fn long_run() {
    run(60_000, 2);
}

#[test]
fn nodes_in_a_circle_are_refused() {
    let json = r#"{"asset": {"version": "2.0"}, "scenes": [{"nodes": [0]}], "nodes": [{"children": [1]}, {"children": [0]}]}"#;
    let e = read(json.as_bytes()).unwrap_err();
    assert!(e.contains("meshes/x.glb") && e.contains("lead back to themselves"), "{e}");
}
