//! Which placed statics of the last bake blend into the ground (superfargoth terrain.md "Object-terrain blending"):
//! how many stand on either side of `terrain.blend.min_height_m`, with the commonest models near it.
//!
//! `cargo test -p mw_bake --test it terrain_blend_real_install:: -- --ignored --nocapture`

use std::collections::BTreeMap;

use mw_install::MorrowindInstall;
use sf_bake::Store;
use sf_model::Cooked;
use sf_scene::bake::{CELLS_STEP, parse_cell_subject};
use sf_scene::{CHAINS_STEP, StaticCellTableView};
use sf_world::terrain_blend::{TERRAIN_BLEND_MIN_HEIGHT_M, TerrainBlendRules};

#[test]
#[ignore = "measurement: needs a Morrowind install and its bake"]
fn placed_statics_either_side_of_the_minimum_height() {
    let (install, _) = MorrowindInstall::detect(None).expect("Morrowind install");
    let store = Store::open(mw_bake::default_cache_root().expect("cache root")).expect("store");
    let manifest = store.load_manifest(&mw_bake::profile_name(&install)).expect("the last bake (run `bevyrrowind bake`)");
    // Per model: its low and high over every part, and how often it is placed.
    let mut models: BTreeMap<String, (f32, f32, usize)> = BTreeMap::new();
    for (key, digest) in manifest.products.iter().filter(|(k, _)| k.step == CHAINS_STEP) {
        let Some((model, _)) = sf_scene::bake::parse_chain_subject(&key.subject) else { continue };
        let Ok(bytes) = store.get(digest) else { continue };
        let Ok(Cooked::Static(m)) = Cooked::from_bytes(&bytes) else { continue };
        let e = models.entry(model.to_owned()).or_insert((f32::INFINITY, f32::NEG_INFINITY, 0));
        *e = (e.0.min(m.bounds.min[1]), e.1.max(m.bounds.max[1]), e.2);
    }
    for (key, digest) in manifest.products.iter().filter(|(k, _)| k.step == CELLS_STEP) {
        if parse_cell_subject(&key.subject).is_none_or(|(ws, _)| ws != mw_bake::world::exterior()) {
            continue;
        }
        let Ok(bytes) = store.get(digest) else { continue };
        let Ok(view) = StaticCellTableView::parse(&bytes) else { continue };
        let mut last = None;
        for i in view.instances() {
            if last.replace(i.placement) != Some(i.placement)
                && let Some((model, _)) = view.chain_source(i.chain)
                && let Some(m) = models.get_mut(model)
            {
                m.2 += 1;
            }
        }
    }
    let mut list: Vec<_> = models.iter().filter(|(_, m)| m.2 > 0).map(|(n, m)| (m.1 - m.0, m.2, n.as_str())).collect();
    list.sort_by(|a, b| a.0.total_cmp(&b.0));
    let min = TERRAIN_BLEND_MIN_HEIGHT_M.default_value();
    let rules = TerrainBlendRules::default();
    let (thin, high): (Vec<_>, Vec<_>) = list.iter().partition(|(h, _, n)| !rules.blends(n, *h));
    let placed = |l: &[(f32, usize, &str)]| l.iter().map(|m| m.1).sum::<usize>();
    println!("minimum {min} m: {} models / {} placements keep their look, {} / {} blend", thin.len(), placed(&thin), high.len(), placed(&high));
    for band in [0.0, 0.1, 0.2, 0.3, 0.4, 0.5, 0.75, 1.0, 1.5, 2.0_f32].windows(2) {
        let mut at: Vec<_> = list.iter().filter(|m| m.0 >= band[0] && m.0 < band[1]).copied().collect();
        at.sort_by_key(|m| std::cmp::Reverse(m.1));
        let names: Vec<_> = at.iter().take(9).map(|m| format!("{} x{}", m.2.trim_start_matches("meshes/"), m.1)).collect();
        println!("{:.2}-{:.2} m: {} models, {} placed: {}", band[0], band[1], at.len(), placed(&at), names.join(", "));
    }
}
