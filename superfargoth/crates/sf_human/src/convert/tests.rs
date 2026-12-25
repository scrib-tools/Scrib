//! An archive written by hand from a model whose every number is known, converted back.

use std::collections::BTreeMap;
use std::io::{Cursor, Write as _};
use std::time::Instant;

use glam::{Mat3, Quat, Vec3};
use sf_model::SkinVertex;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use super::{Converted, TILES, convert, sha256};
use crate::sample::made_up;
use crate::{Corner, Deltas, HumanModel, HumanShape, Mix, Surface, Twist, TwistRig, VertexGroup, evaluate};

/// From the framework's space into a source's.
type Out = fn([f32; 3]) -> [f32; 3];
/// The arrays by name: dimensions, kind, bytes, and whether they lie by columns.
#[derive(Clone, Default)]
struct Arrays(BTreeMap<String, (Vec<usize>, String, Vec<u8>, bool)>);

impl Arrays {
    fn floats(&mut self, name: &str, shape: &[usize], values: impl IntoIterator<Item = f32>) {
        let bytes = values.into_iter().flat_map(f32::to_le_bytes).collect();
        self.0.insert(name.to_owned(), (shape.to_vec(), "<f4".to_owned(), bytes, false));
    }

    fn ints(&mut self, name: &str, shape: &[usize], values: impl IntoIterator<Item = i32>) {
        let bytes = values.into_iter().flat_map(i32::to_le_bytes).collect();
        self.0.insert(name.to_owned(), (shape.to_vec(), "<i4".to_owned(), bytes, false));
    }

    fn texts<S: AsRef<str>>(&mut self, name: &str, values: &[S]) {
        let long = values.iter().map(|v| v.as_ref().chars().count()).max().unwrap_or(1);
        let letters = |v: &S| v.as_ref().chars().map(u32::from).chain(std::iter::repeat(0)).take(long).flat_map(u32::to_le_bytes).collect::<Vec<u8>>();
        self.0.insert(name.to_owned(), (vec![values.len()], format!("<U{long}"), values.iter().flat_map(letters).collect(), false));
    }

    fn zip(&self) -> Vec<u8> {
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        for (name, (shape, kind, bytes, columns)) in &self.0 {
            zip.start_file(format!("{name}.npy"), SimpleFileOptions::default().compression_method(CompressionMethod::Deflated)).unwrap();
            let shape = shape.iter().fold(String::new(), |text, n| text + &n.to_string() + ", ");
            let columns = if *columns { "True" } else { "False" };
            let mut text = format!("{{'descr': '{kind}', 'fortran_order': {columns}, 'shape': ({}), }}", shape.trim_end_matches(' '));
            text.extend(std::iter::repeat_n(' ', 63 - (10 + text.len()) % 64));
            text.push('\n');
            zip.write_all(b"\x93NUMPY\x01\x00").unwrap();
            zip.write_all(&u16::try_from(text.len()).unwrap().to_le_bytes()).unwrap();
            zip.write_all(text.as_bytes()).unwrap();
            zip.write_all(bytes).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }
}

fn int(n: usize) -> i32 {
    i32::try_from(n).unwrap()
}

/// The made-up human as the makers' file would have it: seven surfaces, finer joints, turned joints, bone lengths that go together.
fn known() -> HumanModel {
    let mut m = made_up();
    m.name = "known".to_owned();
    m.skin[0] = SkinVertex { joints: [0, 14, 0, 0], weights: [0.75, 0.25, 0.0, 0.0] };
    let body = m.positions.len();
    let head = m.joint("head").unwrap();
    // Theirs is not mirrored with v upward.
    m.corners.iter_mut().for_each(|c| c.uv[0] = 1.0 - c.uv[0]);
    m.groups.push(VertexGroup { name: "skin".to_owned(), vertices: (0..body as u32).collect() });
    for (surface, at, size, groups) in [
        ("left_eye_interior", [0.03, 1.65, 0.08], 0.01, &["left_eye", "eye_interiors"][..]),
        ("left_eye_exterior", [0.03, 1.65, 0.08], 0.02, &["left_eye", "eye_exteriors"]),
        ("right_eye_interior", [-0.03, 1.65, 0.08], 0.01, &["right_eye", "eye_interiors"]),
        ("right_eye_exterior", [-0.03, 1.65, 0.08], 0.02, &["right_eye", "eye_exteriors"]),
        ("teeth_and_gums", [0.0, 1.62, 0.07], 0.01, &["upper_teeth_and_gums"]),
        ("tongue", [0.0, 1.60, 0.06], 0.01, &["tongue"]),
    ] {
        let first = m.positions.len() as u32;
        for d in [[-size, 0.0, 0.0], [size, 0.0, 0.0], [0.0, size, 0.0], [0.0, 0.0, size]] {
            let vertex = m.positions.len() as u32;
            m.positions.push([0, 1, 2].map(|c| at[c] + d[c]));
            m.skin.push(SkinVertex { joints: [head, 0, 0, 0], weights: [1.0, 0.0, 0.0, 0.0] });
            m.corners.push(Corner { vertex, uv: [0.5 + d[0] * 10.0, 0.5 - (d[1] - d[2]) * 10.0] });
        }
        let corner = m.corners.len() as u32 - 4;
        m.surfaces.push(Surface { name: surface.to_owned(), triangles: [[0, 2, 1], [0, 1, 3], [1, 2, 3], [0, 3, 2]].map(|t| t.map(|k| corner + k)).to_vec() });
        for g in groups {
            match m.groups.iter_mut().find(|x| x.name == *g) {
                Some(old) => old.vertices.extend(first..first + 4),
                None => m.groups.push(VertexGroup { name: (*g).to_owned(), vertices: (first..first + 4).collect() }),
            }
        }
    }
    m.groups.push(VertexGroup { name: "lower_teeth_and_gums".to_owned(), vertices: Vec::new() });
    let mirrored = |p: &[f32; 3]| Vec3::new(-p[0], p[1], p[2]);
    let nearest = |to: Vec3| (0..m.positions.len()).min_by(|&a, &b| to.distance(m.positions[a].into()).total_cmp(&to.distance(m.positions[b].into()))).unwrap() as u32;
    m.mirror = m.positions.iter().map(|p| nearest(mirrored(p))).collect();
    for s in &mut m.shapes {
        let moved: Vec<_> = s.vertices.iter().map(|(v, d)| (v as u32, d)).collect();
        s.vertices = Deltas::sparse(moved);
    }
    for (from, to) in [("arm", "elbow"), ("elbow", "hand"), ("leg", "knee"), ("knee", "foot")] {
        for side in ["left", "right"] {
            let [from, to] = [from, to].map(|n| usize::from(m.joint(&format!("{side}_{n}")).unwrap()));
            let line = Vec3::from(m.joints[to].position) - Vec3::from(m.joints[from].position);
            m.joints[from].rotation = (Quat::from_rotation_arc(Vec3::Z, line.normalize()) * Quat::from_rotation_z(0.3)).to_array();
        }
    }
    let bones = |a: f32, b: f32| vec![("skel_left_knee".to_owned(), a), ("skel_right_knee".to_owned(), b)];
    m.mixes = vec![Mix { name: "skeleton_000".to_owned(), parts: bones(0.5, 0.25) }, Mix { name: "skeleton_001".to_owned(), parts: bones(-0.1, 0.2) }];
    let mut twists = TwistRig { joints: Vec::new(), skin: m.skin.clone() };
    for (j, joint) in m.joints.iter().enumerate() {
        twists.joints.push(Twist { name: joint.name.clone(), follows: j as u16, driver: None, share: 0.0 });
    }
    let (elbow, hand) = (m.joint("left_elbow").unwrap(), m.joint("left_hand").unwrap());
    twists.joints.push(Twist { name: "left_elbow_twist_1".to_owned(), follows: elbow, driver: Some(hand), share: 0.25 });
    twists.skin[1].joints[0] = twists.joints.len() as u16 - 1;
    m.twists = Some(twists);
    m.check().unwrap();
    m
}

fn dense(deltas: &Deltas, count: usize, out: Out) -> Vec<f32> {
    let mut all = vec![[0.0; 3]; count];
    deltas.iter().for_each(|(i, d)| all[i] = d);
    all.into_iter().flat_map(out).collect()
}

/// Joint (or group) x vertex.
fn spread(rows: usize, skin: &[SkinVertex]) -> Vec<f32> {
    let mut all = vec![0.0; rows * skin.len()];
    for (v, s) in skin.iter().enumerate() {
        (0..4).for_each(|k| all[usize::from(s.joints[k]) * skin.len() + v] += s.weights[k]);
    }
    all
}

fn arrays(m: &HumanModel, out: Out) -> Arrays {
    let mut a = Arrays::default();
    let (v, j) = (m.positions.len(), m.joints.len());
    for (name, word) in [("version", "4.0"), ("variant", "body"), ("rotation_frame", "bone_aligned")] {
        a.texts(name, &[word]);
        a.0.get_mut(name).unwrap().0.clear();
    }
    a.floats("template_vertex_positions", &[v, 3], m.positions.iter().copied().flat_map(out));
    a.floats("template_joint_positions", &[j, 3], m.joints.iter().flat_map(|x| out(x.position)));
    a.texts("joint_names", &m.joints.iter().map(|x| &x.name).collect::<Vec<_>>());
    a.ints("joint_parent_indices", &[j], m.joints.iter().map(|x| i32::from(x.parent.unwrap_or(0))));
    let unit = Vec3::from(out([1.0, 0.0, 0.0])).length();
    let turns = m.joints.iter().flat_map(|x| {
        let [x, y, z] = Mat3::from_quat(Quat::from_array(x.rotation)).to_cols_array_2d().map(|c| Vec3::from(out(c)) / unit);
        Mat3::from_cols(x, y, z).transpose().to_cols_array()
    });
    a.floats("bone_aligned_template_joint_orientations", &[j, 3, 3], turns);
    a.floats("skinning_weights", &[j, v], spread(j, &m.skin));
    a.texts("vertex_group_names", &m.groups.iter().map(|g| &g.name).collect::<Vec<_>>());
    let inside = |g: &VertexGroup| (0..v as u32).map(|i| if g.vertices.contains(&i) { 1.0 } else { 0.0 }).collect::<Vec<f32>>();
    a.floats("vertex_groups", &[m.groups.len(), v], m.groups.iter().flat_map(inside));
    let corners: Vec<Corner> = m.surfaces.iter().flat_map(|s| &s.triangles).flatten().map(|&c| m.corners[c as usize]).collect();
    a.ints("triangles", &[corners.len() / 3, 3], corners.iter().map(|c| c.vertex.cast_signed()));
    a.floats("triangle_uvs", &[corners.len() / 3, 3, 2], corners.iter().flat_map(|c| [c.uv[0], 1.0 - c.uv[1]]));
    a.ints("mirror_indices", &[v], m.mirror.iter().map(|i| i.cast_signed()));
    let (who, face) = m.shapes.split_at(m.shapes.len() - 1);
    a.texts("identity_names", &who.iter().map(|s| &s.name).collect::<Vec<_>>());
    a.floats("vertex_identity_basis", &[who.len(), v, 3], who.iter().flat_map(|s| dense(&s.vertices, v, out)));
    a.floats("joint_identity_basis", &[who.len(), j, 3], who.iter().flat_map(|s| dense(&s.joints, j, out)));
    a.texts("expression_names", &face.iter().map(|s| &s.name).collect::<Vec<_>>());
    a.floats("expression_basis", &[face.len(), v, 3], face.iter().flat_map(|s| dense(&s.vertices, v, out)));
    a.floats("skeletal_pca_mapping", &[2, 2], m.mixes.iter().flat_map(|x| x.parts.iter().map(|p| p.1)));
    let t = m.twists.as_ref().unwrap();
    let d = t.joints.len();
    a.texts("deformation_rig/joint_names", &t.joints.iter().map(|x| &x.name).collect::<Vec<_>>());
    a.floats("deformation_rig/skinning_weights", &[d, v], spread(d, &t.skin));
    a.ints("deformation_rig/control_joint_indices", &[d], t.joints.iter().map(|x| i32::from(x.follows)));
    a.ints("deformation_rig/twist_driver_indices", &[d], t.joints.iter().map(|x| x.driver.map_or(-1, i32::from)));
    a.floats("deformation_rig/twist_fractions", &[d], t.joints.iter().map(|x| x.share));
    a.floats("joint_regressor", &[j, v], vec![0.0; j * v]);
    a
}

fn near(what: &str, a: &[[f32; 3]], b: &[[f32; 3]]) {
    assert_eq!(a.len(), b.len(), "{what}");
    for (i, (x, y)) in a.iter().zip(b).enumerate() {
        assert!(Vec3::from(*x).distance(Vec3::from(*y)) < 2e-5, "{what} {i}: {x:?} is not {y:?}");
    }
}

fn same(made: &Converted, known: &HumanModel) {
    let m = &made.model;
    assert_eq!((&m.name, m.corners.len()), (&known.name, known.corners.len()));
    near("vertex", &m.positions, &known.positions);
    let drawn = |m: &HumanModel| m.surfaces.iter().map(|s| (s.name.clone(), s.triangles.iter().map(|t| t.map(|c| m.corners[c as usize])).collect::<Vec<_>>())).collect::<Vec<_>>();
    for ((name, a), (other, b)) in drawn(m).iter().zip(&drawn(known)) {
        assert_eq!((name, a.len()), (other, b.len()));
        for (a, b) in a.iter().flatten().zip(b.iter().flatten()) {
            assert_eq!(a.vertex, b.vertex, "{name}");
            assert!((a.uv[0] - b.uv[0]).abs() + (a.uv[1] - b.uv[1]).abs() < 1e-5, "{name}: {a:?} {b:?}");
        }
    }
    assert_eq!((&m.skin, &m.mirror, &m.groups, &m.mixes, &m.twists), (&known.skin, &known.mirror, &known.groups, &known.mixes, &known.twists));
    near("joint", &m.joints.iter().map(|j| j.position).collect::<Vec<_>>(), &known.joints.iter().map(|j| j.position).collect::<Vec<_>>());
    for (a, b) in m.joints.iter().zip(&known.joints) {
        assert_eq!((&a.name, a.parent), (&b.name, b.parent));
        assert!(Quat::from_array(a.rotation).angle_between(Quat::from_array(b.rotation)) < 2e-3, "{}", a.name);
    }
    assert_eq!(m.shapes.iter().map(|s| (&s.name, s.kind)).collect::<Vec<_>>(), known.shapes.iter().map(|s| (&s.name, s.kind)).collect::<Vec<_>>());
    for name in known.shapes.iter().map(|s| &s.name).chain(known.mixes.iter().map(|s| &s.name)) {
        let person = HumanShape(vec![(name.clone(), 1.0)]);
        let (a, b) = (evaluate(m, &person), evaluate(known, &person));
        assert!(a.ignored.is_empty());
        near(name, &a.positions, &b.positions);
        near(name, &a.joints, &b.joints);
    }
    // The made-up body is no body of the documents: its counts and height differ, nothing else.
    let other: Vec<_> = made.doubts.iter().filter(|d| !d.contains("their document says")).collect();
    assert!(other.is_empty(), "{other:?}");
}

#[test]
fn what_was_put_in_comes_out() {
    let known = known();
    let made = convert(&arrays(&known, |p| p).zip(), "known").unwrap();
    same(&made, &known);
    assert_eq!(HumanModel::from_bytes(&made.model.to_bytes().unwrap()).unwrap(), made.model);
    let page = made.page.join("\n");
    for told in ["mouth_open: 1 shapes", "joint_regressor (22 x", "skin 84", "left_eye_interior: front-most at"] {
        assert!(page.contains(told), "{told} is not in\n{page}");
    }
}

#[test]
fn a_vertex_on_a_seam_of_the_texture_has_a_corner_for_each_side() {
    let made = convert(&arrays(&known(), |p| p).zip(), "known").unwrap().model;
    let of: Vec<_> = made.corners.iter().filter(|c| c.vertex == 0).collect();
    assert_eq!(of.len(), 2);
    assert!((of[0].uv[0] - of[1].uv[0]).abs() > 0.9);
}

#[test]
fn other_axes_and_units_make_the_same_body() {
    // Z up, facing -Y, centimetres.
    let blender: Out = |[x, y, z]| [x * 100.0, -z * 100.0, y * 100.0];
    let sideways: Out = |[x, y, z]| [y, z, x];
    let known = known();
    for out in [blender, sideways] {
        same(&convert(&arrays(&known, out).zip(), "known").unwrap(), &known);
    }
}

#[test]
fn an_array_by_columns_and_other_number_kinds_read_the_same() {
    let known = known();
    let mut a = arrays(&known, |p| p);
    let entry = a.0.get_mut("template_vertex_positions").unwrap();
    entry.2 = (0..3).flat_map(|c| known.positions.iter().map(move |p| p[c])).flat_map(|v| f64::from(v).to_le_bytes()).collect();
    (entry.1, entry.3) = ("<f8".to_owned(), true);
    let entry = a.0.get_mut("mirror_indices").unwrap();
    (entry.1, entry.2) = ("<i8".to_owned(), known.mirror.iter().flat_map(|m| i64::from(*m).to_le_bytes()).collect());
    same(&convert(&a.zip(), "known").unwrap(), &known);
}

fn refusal(change: impl FnOnce(&mut Arrays)) -> String {
    let mut a = arrays(&known(), |p| p);
    change(&mut a);
    convert(&a.zip(), "known").err().expect("a refusal").to_string()
}

#[test]
fn a_wrong_archive_is_refused_in_words() {
    let missing = refusal(|a| drop(a.0.remove("triangles")));
    assert!(missing.contains("no array \"triangles\"") && missing.contains("triangle_uvs"), "{missing}");
    let shape = refusal(|a| a.0.get_mut("skinning_weights").unwrap().0.reverse());
    assert!(shape.contains("\"skinning_weights\" is 108 x 22, 22 x 108 expected"), "{shape}");
    let kind = refusal(|a| a.0.get_mut("skinning_weights").unwrap().1 = "<i4".to_owned());
    assert!(kind.contains("numbers with a fraction"), "{kind}");
    let short = refusal(|a| a.0.get_mut("mirror_indices").unwrap().2.truncate(9));
    assert!(short.contains("it holds 9 bytes"), "{short}");
    let huge = refusal(|a| a.0.get_mut("triangles").unwrap().0 = vec![usize::MAX, usize::MAX]);
    assert!(huge.contains("claims more"), "{huge}");
    let far = refusal(|a| a.0.get_mut("triangles").unwrap().2[0..4].copy_from_slice(&5000_i32.to_le_bytes()));
    assert!(far.contains("names number 5000 of 108"), "{far}");
    let head = refusal(|a| a.texts("variant", &["head"]));
    assert!(head.contains("a single value expected"), "{head}");
    let nan = refusal(|a| a.0.get_mut("expression_basis").unwrap().2[0..4].copy_from_slice(&f32::NAN.to_le_bytes()));
    assert!(nan.contains("no number"), "{nan}");
    let mirrored = convert(&arrays(&known(), |[x, y, z]| [-x, y, z]).zip(), "known").err().unwrap().to_string();
    assert!(mirrored.contains("mirror image"), "{mirrored}");
    let tiny = convert(&arrays(&known(), |p| p.map(|c| c * 0.1)).zip(), "known").err().unwrap().to_string();
    assert!(tiny.contains("units tall"), "{tiny}");
}

#[test]
fn a_cut_or_spoilt_file_is_an_error_and_never_a_panic() {
    let whole = arrays(&known(), |p| p).zip();
    for cut in (0..whole.len()).step_by(whole.len() / 50) {
        assert!(convert(&whole[..cut], "known").is_err(), "cut at {cut}");
    }
    assert!(convert(b"<html>", "known").err().unwrap().to_string().contains("web page"));
    for i in (0..whole.len()).step_by(whole.len() / 400) {
        let mut spoilt = whole.clone();
        spoilt[i] ^= 0x55;
        // A flipped date or comment changes nothing; anything else is an error.
        if let Ok(made) = convert(&spoilt, "known") {
            made.model.check().unwrap();
        }
    }
}

#[test]
fn the_hash_is_the_usual_one_and_every_surface_has_a_name() {
    assert_eq!(sha256(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    assert_eq!(known().surfaces.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), TILES.map(|t| t.0));
}

/// For `human_convert` itself, where the real file cannot be had: `target/human/made_up.npz`.
#[test]
#[ignore = "tool: writes the made-up archive to disk for human_convert"]
fn write_the_made_up_archive() {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../target/human");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("made_up.npz"), arrays(&known(), |p| p).zip()).unwrap();
}

/// The known body many times over, with as many vertices, triangles and shapes as the real file.
#[test]
#[ignore = "measurement: a body of the real one's size, time and memory"]
fn measure_a_full_size_body() {
    let known = known();
    let mut a = arrays(&known, |p| p);
    let (v, j) = (known.positions.len(), known.joints.len());
    let times = 37_105 / v;
    let all = v * times;
    // Copies lie a hair further out each, so that nothing packs away.
    let nudge = |i: usize| ((i * 7919) % 1009) as f32 * 1e-6;
    a.floats("template_vertex_positions", &[all, 3], (0..all).flat_map(|i| known.positions[i % v].map(|c| c + if i < v { 0.0 } else { nudge(i) })));
    for name in ["skinning_weights", "vertex_groups", "deformation_rig/skinning_weights"] {
        let entry = a.0.get_mut(name).unwrap();
        entry.2 = entry.2.chunks(v * 4).flat_map(|row| row.repeat(times)).collect();
        entry.0[1] = all;
    }
    a.ints("mirror_indices", &[all], (0..all).map(|i| int(known.mirror[i % v] as usize + i / v * v)));
    let triangles = a.0["triangles"].2.as_chunks::<4>().0.iter().map(|b| i32::from_le_bytes(*b)).collect::<Vec<_>>();
    a.ints("triangles", &[triangles.len() / 3 * times, 3], (0..times).flat_map(|k| triangles.iter().map(move |t| t + int(k * v))));
    let uvs = a.0.get_mut("triangle_uvs").unwrap();
    (uvs.0[0], uvs.2) = (uvs.0[0] * times, uvs.2.repeat(times));
    let names = |parts: &[(&str, usize)]| parts.iter().flat_map(|(n, c)| (0..*c).map(move |i| format!("{n}{i:03}"))).collect::<Vec<_>>();
    let who = names(&[("skel_", 61), ("body_", 100), ("face_", 100), ("teeth_", 80), ("hand_", 8), ("eyes_", 3)]);
    let face = names(&[("left_eye_region_", 100), ("right_eye_region_", 100), ("lower_face_region_", 150), ("tongue_", 32), ("pupils_", 1)]);
    a.texts("identity_names", &who);
    a.floats("joint_identity_basis", &[who.len(), j, 3], (0..who.len() * j * 3).map(nudge));
    // Skeleton and body move everything, the rest a part.
    a.floats("vertex_identity_basis", &[who.len(), all, 3], (0..who.len() * all * 3).map(|i| if i / (all * 3) < 161 || i % (all * 3) < all { nudge(i) * 10.0 } else { 0.0 }));
    a.texts("expression_names", &face);
    a.floats("expression_basis", &[face.len(), all, 3], (0..face.len() * all * 3).map(|i| if i % (all * 3) < 649 * 3 { nudge(i) * 10.0 } else { 0.0 }));
    a.floats("skeletal_pca_mapping", &[61, 61], (0..61 * 61).map(nudge));
    let bytes = a.zip();
    drop(a);
    let memory = |what: &str| {
        let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
        status.lines().find(|l| l.starts_with(what)).unwrap_or("not known here").to_owned()
    };
    // Forgets the peak of making the archive (Linux).
    let _ = std::fs::write("/proc/self/clear_refs", "5");
    println!("archive {} MB, before: {}", bytes.len() / 1_000_000, memory("VmRSS"));
    let start = Instant::now();
    let made = convert(&bytes, "full").unwrap();
    println!("convert {:.2} s, peak {}", start.elapsed().as_secs_f32(), memory("VmHWM"));
    let start = Instant::now();
    let cooked = made.model.to_bytes().unwrap();
    println!("write {:.2} s, {} MB", start.elapsed().as_secs_f32(), cooked.len() / 1_000_000);
    let start = Instant::now();
    let model = HumanModel::from_bytes(&cooked).unwrap();
    println!("load and check {:.2} s", start.elapsed().as_secs_f32());
    let person = HumanShape(who.iter().map(|n| (n.clone(), 0.1)).collect());
    let start = Instant::now();
    assert_eq!(evaluate(&model, &person).positions.len(), all);
    println!("one person of {} shapes {:.1} ms, {} vertices, {} corners", who.len(), start.elapsed().as_secs_f32() * 1e3, all, model.corners.len());
}
