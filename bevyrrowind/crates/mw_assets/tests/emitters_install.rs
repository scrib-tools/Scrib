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
