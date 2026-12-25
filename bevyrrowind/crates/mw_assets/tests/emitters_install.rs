//! Emitter look scene reachability (emitters.md E1, visual check EM-1): over the real install and the game's mods, the
//! base mod's emitter classes load, and the two cameras (Balmora at night by the Odai, the Census Office fireplace)
//! have surfaces in view that the classes take (a NIF emissive colour or a glow map, `mw_assets::emitters` source
//! kinds), so the scene's switch has something to move.

use mw_assets::emitters::{SOURCE_EMISSIVE, SOURCE_GLOW_MAP};
use sf_emitters::Classes;
use tes3::esp::{Cell, CellFlags};

/// Source kinds of a model's emitting materials, as `mw_assets` tags them (lit surfaces only).
fn emitting(vfs: &sf_vfs::Vfs, model: &str) -> Vec<(&'static str, Option<String>)> {
    let Ok(path) = sf_vfs::VfsPath::new(model) else { return Vec::new() };
    let Ok(bytes) = vfs.read(&path) else { return Vec::new() };
    let Ok(nif) = mw_nif::load(&bytes) else { return Vec::new() };
    nif.materials
        .iter()
        .filter(|m| !(m.vertex_colors == mw_nif::VertexColorMode::Emissive && (m.unlit_lighting || m.diffuse.iter().all(|c| *c == 0.0))))
        .filter_map(|m| {
            if m.glow_texture.is_some() {
                Some((SOURCE_GLOW_MAP, m.glow_texture.clone()))
            } else {
                (m.emissive.iter().sum::<f32>() > 0.0).then(|| (SOURCE_EMISSIVE, m.base_texture.clone()))
            }
        })
        .collect()
}

/// Emitting placements of `cells` within `radius` m of `at`: (base id, distance, class).
fn census<'a>(game: &mw_testkit::Vanilla, classes: &Classes, cells: impl Iterator<Item = &'a Cell>, at: [f32; 3], radius: f32) -> Vec<(String, f32, String)> {
    let mut out = Vec::new();
    for cell in cells {
        let (placements, _) = mw_world::cell_placements(&game.db, cell);
        for p in placements {
            let Some(model) = &p.model else { continue };
            let t = p.transform.translation;
            let d = t.iter().zip(at).map(|(a, b)| (a - b).powi(2)).sum::<f32>().sqrt();
            if d > radius {
                continue;
            }
            for (source, texture) in emitting(&game.vfs, model) {
                let class = classes.resolve(source, texture.as_deref(), model).unwrap_or("(classic)").to_owned();
                out.push((p.base_id.clone(), d, class));
            }
        }
    }
    out.sort_by(|a, b| a.1.total_cmp(&b.1));
    out
}

#[test]
fn emitter_scene_cameras_see_surfaces_the_classes_take() {
    let Some(game) = mw_testkit::game() else { return };
    let (classes, refused) = Classes::from_db(&game.db);
    assert!(refused.is_empty(), "{refused:?}");
    assert!(classes.get("glow").is_some(), "the base mod's class file loads through the mods");
    assert_eq!(classes.resolve(SOURCE_EMISSIVE, None, ""), Some("glow"));
    assert_eq!(classes.resolve(SOURCE_GLOW_MAP, None, ""), Some("glow"));

    // Scene `emitters-balmora-night`: camera at (-283, 5, 198).
    let balmora = game.db.iter::<Cell>().map(|(_, c)| c).filter(|c| !c.data.flags.contains(CellFlags::IS_INTERIOR) && c.name == "Balmora");
    let outside = census(game, &classes, balmora, [-283.0, 5.0, 198.0], 60.0);
    eprintln!("balmora: {} emitting surfaces within 60 m; nearest {:?}", outside.len(), &outside[..outside.len().min(12)]);
    assert!(outside.iter().filter(|e| e.2 == "glow").count() >= 3, "lamps in view of the Balmora camera");

    // Scene `emitters-census-fire`: camera at (-0.57, 4.6, 2.0), the room.
    let office = mw_world::find_cell(&game.db, "Seyda Neen, Census and Excise Office").expect("the office");
    let inside = census(game, &classes, std::iter::once(office), [-0.57, 4.6, 2.0], 30.0);
    eprintln!("census office: {} emitting surfaces; {:?}", inside.len(), &inside[..inside.len().min(12)]);
    assert!(inside.iter().any(|e| e.2 == "glow"), "a glowing surface in the office");
}

/// What kind of emitting content a NIF material is, as the asset layer draws it (`mw_assets` `standard_material` and the
/// particle path): `None` for a plain lit surface.
fn form(model: &mw_nif::Model, i: usize) -> Option<String> {
    let m = &model.materials[i];
    let particles = model.particles.iter().any(|p| p.material == i);
    let unlit = m.vertex_colors == mw_nif::VertexColorMode::Emissive && (m.unlit_lighting || m.diffuse.iter().all(|c| *c == 0.0));
    let additive = matches!(m.alpha_mode, mw_nif::AlphaMode::Blend { additive: true });
    let glow = m.glow_texture.is_some();
    let emissive = m.emissive.iter().sum::<f32>() > 0.0;
    if !(particles || unlit || additive || glow || emissive) {
        return None;
    }
    let flags = [(particles, "particles"), (unlit, "unlit"), (additive, "additive"), (glow, "glow-map"), (emissive, "emissive")];
    Some(flags.iter().filter(|f| f.0).map(|f| f.1).collect::<Vec<_>>().join("+"))
}

/// Emitting content in front of a camera (`at` looking at `to`, within `radius` m and `half_angle` degrees of the view
/// direction): one line per placement and form.
fn in_view<'a>(game: &mw_testkit::Vanilla, cells: impl Iterator<Item = &'a Cell>, at: [f32; 3], to: [f32; 3], radius: f32, half_angle: f32) -> Vec<String> {
    let dir: Vec<f32> = to.iter().zip(at).map(|(t, a)| t - a).collect();
    let len = dir.iter().map(|d| d * d).sum::<f32>().sqrt();
    let mut out = Vec::new();
    for cell in cells {
        let (placements, _) = mw_world::cell_placements(&game.db, cell);
        for p in placements {
            let Some(path) = &p.model else { continue };
            let offset: Vec<f32> = p.transform.translation.iter().zip(at).map(|(a, b)| a - b).collect();
            let dist = offset.iter().map(|x| x * x).sum::<f32>().sqrt();
            let angle = (offset.iter().zip(&dir).map(|(a, b)| a * b).sum::<f32>() / (dist * len).max(1e-6)).clamp(-1.0, 1.0).acos().to_degrees();
            if dist > radius || angle > half_angle {
                continue;
            }
            let Ok(vpath) = sf_vfs::VfsPath::new(path) else { continue };
            let Ok(bytes) = game.vfs.read(&vpath) else { continue };
            let Ok(model) = mw_nif::load(&bytes) else { continue };
            let mut forms: Vec<String> = (0..model.materials.len())
                .filter_map(|i| {
                    let f = form(&model, i)?;
                    let m = &model.materials[i];
                    Some(format!("{f}[e={:.2},{:.2},{:.2} tex={}]", m.emissive[0], m.emissive[1], m.emissive[2], m.glow_texture.as_deref().or(m.base_texture.as_deref()).unwrap_or("-")))
                })
                .collect();
            forms.dedup();
            if !forms.is_empty() {
                out.push(format!("{dist:5.1} m {angle:4.0} deg {} ({path}): {}", p.base_id, forms.join(" ")));
            }
        }
    }
    out.sort();
    out
}

/// The emitting content each look scene's camera sees, by form (emitters.md E1/E2): which forms a class must take for
/// a slider to move what the owner looks at.
#[test]
#[ignore = "measurement: prints the emitting content in view of the emitter scenes' cameras"]
fn emitter_forms_in_view_of_the_scene_cameras() {
    let Some(game) = mw_testkit::game() else { return };
    let balmora = game.db.iter::<Cell>().map(|(_, c)| c).filter(|c| !c.data.flags.contains(CellFlags::IS_INTERIOR) && c.name == "Balmora");
    for line in in_view(game, balmora, [-283.0, 5.0, 198.0], [-293.0, 0.5, 185.0], 150.0, 60.0) {
        eprintln!("balmora {line}");
    }
    let office = mw_world::find_cell(&game.db, "Seyda Neen, Census and Excise Office").expect("the office");
    for line in in_view(game, std::iter::once(office), [-0.57, 4.6, 2.0], [-0.57, 2.6, 6.74], 30.0, 70.0) {
        eprintln!("census {line}");
    }
    // Carried lights the scenes' walkers hold (not placements).
    for path in ["meshes/l/light_com_torch_01.nif", "meshes/l/light_com_lantern_01.nif", "meshes/l/light_de_lantern_14.nif"] {
        let Some(bytes) = sf_vfs::VfsPath::new(path).ok().and_then(|p| game.vfs.read(&p).ok()) else { continue };
        let Ok(model) = mw_nif::load(&bytes) else { continue };
        let forms: Vec<String> = (0..model.materials.len()).filter_map(|i| form(&model, i)).collect();
        eprintln!("carried {path}: {}", forms.join(" "));
    }
    // E2: what an emitting particle system's colour is made of (material terms and colour keys over its life).
    let mut flames: Vec<String> = ["meshes/l/light_com_torch_01.nif".to_owned()].into();
    let (placements, _) = mw_world::cell_placements(&game.db, office);
    flames.extend(placements.into_iter().filter_map(|p| p.model).filter(|m| m.to_ascii_lowercase().contains("light")));
    flames.sort();
    flames.dedup();
    for path in &flames {
        let Some(bytes) = sf_vfs::VfsPath::new(path).ok().and_then(|p| game.vfs.read(&p).ok()) else { continue };
        let Ok(model) = mw_nif::load(&bytes) else { continue };
        for p in &model.particles {
            let m = &model.materials[p.material];
            let keys: Vec<String> = p
                .modifiers
                .iter()
                .filter_map(|md| match md {
                    mw_nif::particles::Modifier::Color(c) => Some(
                        [0.0, 0.25, 0.5, 0.75, 1.0].iter().map(|t| c.sample(*t).map_or("-".into(), |v| format!("{:.2},{:.2},{:.2},{:.2}", v.x, v.y, v.z, v.w))).collect::<Vec<_>>().join(" | "),
                    ),
                    _ => None,
                })
                .collect();
            eprintln!(
                "flame {path}: tex={:?} alpha={:?} vc={:?} unlit={} diffuse={:?} ambient={:?} emissive={:?} a={} init={:?} keys=[{}]",
                m.base_texture, m.alpha_mode, m.vertex_colors, m.unlit_lighting, m.diffuse, m.ambient, m.emissive, m.alpha, p.initial_color, keys.join("; ")
            );
        }
    }
    // Every light record's model, by form.
    let mut counts = std::collections::BTreeMap::<String, usize>::new();
    let mut models = std::collections::BTreeSet::new();
    for (_, light) in game.db.iter::<tes3::esp::Light>() {
        let Some(path) = mw_world::model_path(&light.mesh) else { continue };
        if !models.insert(path.clone()) {
            continue;
        }
        let Some(bytes) = sf_vfs::VfsPath::new(&path).ok().and_then(|p| game.vfs.read(&p).ok()) else { continue };
        let Ok(model) = mw_nif::load(&bytes) else { continue };
        for f in (0..model.materials.len()).filter_map(|i| form(&model, i)) {
            *counts.entry(f).or_default() += 1;
        }
    }
    eprintln!("light models {}: {counts:?}", models.len());
}

/// BG-292 reachability (visual check GF-4): the Ghostfence's NIF surfaces resolve, through the texture path the near
/// adapter hands to `Classes::resolve`, to the base mod's self-lit `forcefield` class.
#[test]
fn the_ghostfence_surfaces_resolve_to_the_self_lit_forcefield_class() {
    let Some(game) = mw_testkit::game() else { return };
    let (classes, refused) = Classes::from_db(&game.db);
    assert!(refused.is_empty(), "{refused:?}");
    let class = classes.get("forcefield").expect("the base mod's forcefield class");
    assert!(class.self_lit, "the forcefield class is self-lit");
    let path = sf_vfs::VfsPath::new("meshes/x/ex_gg_fence_s_01.nif").expect("path");
    let nif = mw_nif::load(&game.vfs.read(&path).expect("the fence model is in the install")).expect("the fence parses");
    let textures: Vec<Option<String>> = nif.materials.iter().map(|m| m.base_texture.clone()).collect();
    eprintln!("ghostfence ex_gg_fence_s_01: base textures {textures:?}, emissive {:?}", nif.materials.iter().map(|m| m.emissive).collect::<Vec<_>>());
    assert!(!textures.is_empty());
    for t in &textures {
        let class = classes.resolve(SOURCE_EMISSIVE, t.as_deref(), "meshes/x/ex_gg_fence_s_01.nif");
        assert_eq!(class, Some("forcefield"), "texture {t:?}");
    }
}

/// For `sf.fx.stand_in` records (`bevyrrowind/base/records/fx_stand_ins.ron`): the pictures of all emitters of all models, how many models have
/// each, how high they reach, and what [`mw_assets::gpu_particles::convert`] says of them.
#[test]
#[ignore = "measurement: prints the particle emitters of every model by picture"]
fn every_emitter_of_the_models() {
    use bevy::prelude::{AlphaMode, StandardMaterial};
    let Some(game) = mw_testkit::game() else { return };
    let mut by_picture = std::collections::BTreeMap::<String, (usize, f32, f32, std::collections::BTreeMap<String, usize>, String)>::new();
    for path in game.vfs.paths().filter(|p| sf_records::glob("*.nif", p.as_str())) {
        let Ok(bytes) = game.vfs.read(path) else { continue };
        let Ok(model) = mw_nif::load(&bytes) else { continue };
        for system in &model.particles {
            let material = &model.materials[system.material];
            let picture = material.base_texture.clone().unwrap_or_else(|| "(none)".to_owned());
            // The blend is the loader's matter: here only what the emitter itself cannot be.
            let drawn = StandardMaterial { alpha_mode: AlphaMode::Add, ..Default::default() };
            let told = mw_assets::gpu_particles::convert(system, &drawn, material.base_texture.clone(), None, 200.0).map_or_else(|why| why.to_string(), |_| "taken".to_owned());
            let high = mw_assets::gpu_particles::height_m(system);
            let row = by_picture.entry(picture).or_insert_with(|| (0, f32::INFINITY, 0.0, std::collections::BTreeMap::default(), path.to_string()));
            (row.0, row.1, row.2) = (row.0 + 1, row.1.min(high), row.2.max(high));
            *row.3.entry(told).or_default() += 1;
        }
    }
    for (picture, (count, low, high, told, first)) in by_picture {
        eprintln!("{count:4} {picture}: {low:.2} to {high:.2} m high, {told:?}, e.g. {first}");
    }
}

/// For writing the records of `records/fx_stand_ins.ron`: each emitter with a picture of fire, sparks or smoke, by model, so one sees
/// which stand together (a fire and its sparks) and which flame has a colour of its own.
#[test]
#[ignore = "measurement: prints each emitter of fire, sparks and smoke by model"]
fn every_fire_and_smoke_by_model() {
    let Some(game) = mw_testkit::game() else { return };
    for path in game.vfs.paths().filter(|p| sf_records::glob("*.nif", p.as_str())) {
        let Ok(bytes) = game.vfs.read(path) else { continue };
        let Ok(model) = mw_nif::load(&bytes) else { continue };
        let told = model.particles.iter().filter_map(|system| {
            let picture = model.materials[system.material].base_texture.as_deref()?.rsplit('/').next()?.to_owned();
            ["fire", "smoke", "spark", "alpha10"].iter().any(|w| picture.contains(w)).then_some(())?;
            let color = system.modifiers.iter().find_map(|m| if let mw_nif::particles::Modifier::Color(keys) = m { Some(format!("{keys:.2?}")) } else { None });
            let own = if system.emit_from != mw_nif::particles::EmitFrom::Box || system.animated_emitter || !system.emits_at(0.0) { " (stays)" } else { "" };
            Some(format!("{picture} {:.2} m, {:.1}/s, card {:.2}, {:.2?} {}{own}", mw_assets::gpu_particles::height_m(system), system.birth_rate, system.initial_size, system.initial_color.to_array(), color.unwrap_or_default()))
        });
        let told: Vec<_> = told.collect();
        if !told.is_empty() {
            eprintln!("{path}: {}", told.join(" | "));
        }
    }
}
