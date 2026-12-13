use super::*;
use mw_nif::coords::Trs;
use mw_nif::{Material, Mesh, Model, Node, NodeKind};

/// A box mesh from `lo` to `hi` (its eight corners) with material `material`.
fn cube(lo: [f32; 3], hi: [f32; 3], material: usize) -> Mesh {
    let mut positions = Vec::new();
    for x in [lo[0], hi[0]] {
        for y in [lo[1], hi[1]] {
            for z in [lo[2], hi[2]] {
                positions.push([x, y, z]);
            }
        }
    }
    Mesh { positions, indices: vec![0, 1, 2], material, ..Mesh::default() }
}

fn node(name: &str, parent: Option<usize>, mesh: Option<usize>) -> Node {
    Node { name: name.to_owned(), parent, transform: Trs::default(), kind: NodeKind::Node, visible: true, mesh }
}

/// A street lantern hanging 0.2-0.7 m below its hook (the root): a bracket arm at the hook, a
/// frame around the glass, the glass glowing, and a cap above the glass but outside it.
fn hanging_lantern(with_attach: bool) -> Model {
    let plain = Material::default();
    let glass = Material { emissive: [1.0, 0.8, 0.5], ..Material::default() };
    let mut model = Model {
        materials: vec![plain, glass],
        meshes: vec![
            cube([-0.3, -0.05, -0.05], [0.05, 0.05, 0.05], 0), // bracket arm at the hook
            cube([-0.1, -0.6, -0.1], [0.1, -0.3, 0.1], 1),     // glass
            cube([-0.1, -0.6, -0.1], [0.1, -0.3, 0.1], 0),     // frame flush with the glass
            cube([-0.12, -0.3, -0.12], [0.12, -0.2, 0.12], 0), // cap: the holder above the glass
        ],
        ..Model::default()
    };
    model.nodes = vec![node("Root", None, None), node("Arm", Some(0), Some(0)), node("Glass", Some(0), Some(1)), node("Frame", Some(0), Some(2)), node("Cap", Some(0), Some(3))];
    if with_attach {
        model.nodes.push(Node { transform: Trs { translation: [0.0, -0.45, 0.0], ..Trs::default() }, ..node("AttachLight", Some(0), None) });
    }
    model
}

#[test]
fn a_lantern_without_attach_lights_from_its_glass_and_only_the_glass_and_frame_are_its_enclosure() {
    let e = detect(&hanging_lantern(false), None);
    assert_eq!(e.source, EmitterSource::Glow);
    let at = Vec3::from_array(e.light_at.expect("a light position"));
    assert!(at.abs_diff_eq(Vec3::new(0.0, -0.45, 0.0), 1e-5), "the middle of the glass: {at}");
    assert_eq!(e.enclosure, vec![2, 3], "glass and the frame inside it; arm and cap cast");
}

#[test]
fn an_authored_attach_keeps_its_node_and_still_names_its_enclosure() {
    let e = detect(&hanging_lantern(true), None);
    assert_eq!((e.source, e.light_at), (EmitterSource::Authored, None));
    assert_eq!(e.enclosure, vec![2, 3]);
}

#[test]
fn a_model_that_glows_nowhere_keeps_the_root_and_its_whole_model() {
    let mut model = hanging_lantern(false);
    model.materials[1] = Material::default();
    let e = detect(&model, None);
    assert_eq!((e.source, e.light_at, e.enclosure.is_empty()), (EmitterSource::NoGlow, None, true));
}

#[test]
fn hidden_glowing_meshes_do_not_count() {
    let mut model = hanging_lantern(false);
    model.nodes[2].visible = false;
    assert_eq!(detect(&model, None).source, EmitterSource::NoGlow);
}

#[test]
fn an_override_names_the_emitter_node_and_offsets_the_light() {
    let over = Override { node: Some("cap".to_owned()), offset: Some([0.0, 0.1, 0.0]) };
    let e = detect(&hanging_lantern(false), Some(&over));
    assert_eq!(e.source, EmitterSource::Override);
    assert!(Vec3::from_array(e.light_at.expect("set")).abs_diff_eq(Vec3::new(0.0, -0.15, 0.0), 1e-5));
    assert_eq!(e.enclosure, vec![4], "the named node's subtree");
    // An offset alone moves the detected position.
    let e = detect(&hanging_lantern(false), Some(&Override { node: None, offset: Some([0.0, 0.05, 0.0]) }));
    assert!(Vec3::from_array(e.light_at.expect("set")).abs_diff_eq(Vec3::new(0.0, -0.4, 0.0), 1e-5));
    assert_eq!(e.source, EmitterSource::Override);
}

#[test]
fn overrides_parse_with_normalised_keys_and_the_builtin_file_parses() {
    let o = parse_overrides(r#"{ "Meshes\\L\\Lamp.NIF": (node: Some("Flame")) }"#).expect("parses");
    assert_eq!(o.get("meshes/l/lamp.nif").and_then(|e| e.node.as_deref()), Some("Flame"));
    parse_overrides(&OVERRIDES_BUILTIN).expect("the shipped overrides parse");
}

#[test]
fn the_product_round_trips_and_lists_failures() {
    let mut models = BTreeMap::new();
    models.insert("meshes/l/a.nif".to_owned(), Ok(hanging_lantern(false)));
    models.insert("meshes/l/b.nif".to_owned(), Err("missing".to_owned()));
    let out = lamp_emitters(&models, &Overrides::new());
    assert_eq!((out.models.len(), out.failed.len(), out.count(EmitterSource::Glow)), (1, 1, 1));
    let bytes = postcard::to_stdvec(&out).expect("encodes");
    assert_eq!(decode_lamp_emitters(&bytes).expect("decodes"), out);
}

/// A chain lamp: an iron cage hanging 0.3-1.9 m below the hook, a wax candle in it and a particle
/// flame on the wick (Morrowind's `light_com_lamp_01`): the light at the flame's emitter, only the
/// flame its enclosure (the cage and the wax cast).
#[test]
fn a_particle_flame_is_the_emitter_of_a_chain_lamp() {
    let mut model = Model {
        materials: vec![Material::default()],
        meshes: vec![cube([-0.2, -1.9, -0.2], [0.2, -0.3, 0.2], 0), cube([-0.02, -1.5, -0.02], [0.02, -1.4, 0.02], 0)],
        ..Model::default()
    };
    model.nodes = vec![
        node("Root", None, None),
        Node { transform: Trs { translation: [0.0, -1.39, 0.0], ..Trs::default() }, ..node("CandleFlame Emitter", Some(0), None) },
        node("Tri Iron", Some(0), Some(0)),
        node("Tri Wax", Some(0), Some(1)),
        node("CandleFlame", Some(0), None),
        Node { kind: NodeKind::Particles, ..node("SuperSpray", Some(4), None) },
    ];
    model.particles = vec![mw_nif::particles::ParticleSystem { node: 5, emitter: 1, ..Default::default() }];
    let e = detect(&model, None);
    assert_eq!(e.source, EmitterSource::Glow);
    assert!(Vec3::from_array(e.light_at.expect("at the flame")).abs_diff_eq(Vec3::new(0.0, -1.39, 0.0), 1e-5));
    assert_eq!(e.enclosure, vec![5], "only the flame; the iron and the wax cast");
}
