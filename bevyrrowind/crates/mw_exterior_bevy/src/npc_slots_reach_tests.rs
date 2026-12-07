//! `AI14c` reachability probe (ai-slots.md Build plan): before the walker host (`AI14d`) and its
//! owner check (`AI14h`), prove on the real content that an NPC in "Balmora, Eight Plates" has
//! something to use. Over the cell's placed furniture and the baked defs it counts the pose slots by
//! clip family; over each NPC body's baked humanoid graph (male, female, beast: the third-person
//! `mw_graphs::HUMANOID_SETS`) it builds that body's `SeatClipSets` with **no fallback family**
//! (ai-slots.md section 4: a bed is never "used" with chair clips) and counts the slots whose own
//! family resolves to a seated loop whose clip loads. Asserts: the tavern has pose slots, and every
//! NPC body can play at least one of its families. Prints the `bed.lie` playable count (0 until the
//! lie clips, `AN30c`, are baked). Skips without an install or a bake.

use std::collections::BTreeMap;

use sf_action::SlotKey;
use sf_interaction_bevy::SeatClipSets;
use sf_interaction_bevy::sf_interaction::SlotKind;
use sf_records::RecordId;

const CELL: &str = "Balmora, Eight Plates";
/// No family carries this name: `resolve` then answers from the slot's own family only.
const NO_FALLBACK: &str = "";
const BED_LIE: &str = "bed.lie";

/// `sf_interaction_bevy/src/seat.rs` `band_cm` (private there).
pub(crate) fn band_cm(band: f32) -> u16 {
    let cm = (band * 100.0).round();
    if cm.is_nan() || cm <= 0.0 {
        0
    } else if cm >= f32::from(u16::MAX) {
        u16::MAX
    } else {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "in range and whole")]
        let v = cm as u16;
        v
    }
}

/// One NPC body: its seat clip sets (no fallback) and the seat clip names whose clip loads.
pub(crate) struct Body {
    pub(crate) name: &'static str,
    sets: SeatClipSets,
    loadable: Vec<String>,
}

impl Body {
    /// The slot's own family has a seated loop at the nearest band, and its clip loads.
    pub(crate) fn plays(&self, family: &str, band: u16) -> bool {
        let Some(key) = self.sets.resolve(family, band).and_then(sf_interaction_bevy::SeatSet::seated) else { return false };
        self.loadable.iter().any(|name| SlotKey::of(name) == key)
    }
}

pub(crate) fn bodies(store: &sf_bake::Store, manifest: &sf_bake::Manifest) -> Vec<Body> {
    let library = mw_bake::anim::AnimLibrary::new(store.clone(), manifest.clone());
    let families = mw_player_bevy::pose_clip_families(&crate::sit_repro_tests::base_db());
    mw_graphs::HUMANOID_SETS
        .iter()
        .filter(|set| !set.first_person)
        .filter_map(|set| {
            let Ok(graph) = library.graph(mw_graphs::Template::Humanoid.path(), set.skeleton) else {
                eprintln!("body {}: no humanoid graph baked", set.name);
                return None;
            };
            let loadable: Vec<String> = graph
                .slot_clips
                .iter()
                .filter(|(name, _)| mw_player_bevy::is_pose_clip(name, &families))
                .filter(|(_, index)| {
                    graph.clips.get(usize::from(*index)).is_some_and(|clip| library.clip(&clip.product).is_ok())
                })
                .map(|(name, _)| name.clone())
                .collect();
            let sets = SeatClipSets::from_names(loadable.iter(), NO_FALLBACK);
            Some(Body { name: set.name, sets, loadable })
        })
        .collect()
}

#[test]
fn real_install_eight_plates_has_slots_npc_bodies_can_play() {
    let Ok((install, _)) = mw_install::MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return;
    };
    let vfs = mw_vfs::mount_install(&install, sf_vfs::Vfs::builder()).unwrap().vfs;
    let content = mw_records::load(&vfs, &install.game_files()).unwrap();
    let Some(root) = mw_bake::default_cache_root() else {
        eprintln!("no bake cache root; skipping");
        return;
    };
    let Ok(store) = sf_bake::Store::open(root) else {
        eprintln!("bake cache does not open; skipping");
        return;
    };
    let Ok(manifest) = store.load_manifest(&mw_bake::profile_name(&install)) else {
        eprintln!("no bake manifest for this install (run `bevyrrowind bake`); skipping");
        return;
    };
    let defs = mw_interaction_bevy::load_defs(&store, &manifest);
    let cell = mw_world::find_cell(&content.db, CELL).expect("the tavern cell");

    // (family, band cm) -> pose slots placed in the cell.
    let mut slots: BTreeMap<(String, u16), usize> = BTreeMap::new();
    for r in cell.references.values() {
        let Some(def) = defs.get(&RecordId::new(&r.id)) else { continue };
        for s in &def.slots {
            if matches!(s.kind, SlotKind::Pose { .. }) {
                *slots.entry((s.clips.0.clone(), band_cm(s.band))).or_default() += 1;
            }
        }
    }
    let bodies = bodies(&store, &manifest);
    for body in &bodies {
        println!("body {}: {} loadable seat clips", body.name, body.loadable.len());
    }
    for ((family, band), count) in &slots {
        let playable: Vec<&str> = bodies.iter().filter(|b| b.plays(family, *band)).map(|b| b.name).collect();
        println!("{CELL}: {count} x {family} band {band} cm, playable by {playable:?}");
    }
    for body in &bodies {
        let lie: usize =
            slots.iter().filter(|((family, band), _)| family == BED_LIE && body.plays(family, *band)).map(|(_, n)| n).sum();
        println!("body {}: {lie} bed.lie slots playable (0 until AN30c bakes lie clips)", body.name);
    }

    assert!(!slots.is_empty(), "{CELL}: no pose slot on any placed furniture (defs product baked?)");
    assert_eq!(bodies.len(), 3, "a humanoid graph per NPC body (male, female, beast)");
    for body in &bodies {
        let usable: usize = slots.iter().filter(|((family, band), _)| body.plays(family, *band)).map(|(_, n)| n).sum();
        assert!(usable > 0, "body {}: no {CELL} pose slot whose own family it can play", body.name);
    }
}
