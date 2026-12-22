//! What the real creatures' attacks reach (BG-422), from the last bake.

use crate::PlayerFiles;
use crate::creature_fighters::build_rig;

/// Every baked creature as a fighter: per attack its reach, the joint that strikes and where that is halfway the clip.
#[test]
#[ignore = "measurement: prints the strike joint and reach of every baked creature's attacks"]
fn creature_strikes() {
    let (files, params) = (PlayerFiles::from_base(), mw_combat::windows::WindowParams::default());
    let (mut built, mut nowhere) = (0, 0);
    for (model, asset) in mw_testkit::last_creatures() {
        let Ok(b) = build_rig(&model, &asset, &files, None, &params, 0.0) else { continue };
        built += 1;
        let reach = b.tactics.rows.iter().filter_map(|r| r.reach.map(|g| format!("{} {:.2}+{:.2} m {:.0} deg", r.mov, g.travel_m, g.sweep_m, g.arc_deg)));
        println!("{model}: {}", reach.collect::<Vec<_>>().join(", "));
        for (slot, clip, _) in b.names.iter().filter(|(_, clip, _)| clip.to_ascii_lowercase().starts_with("attack")) {
            let Some(c) = b.clips.iter().find(|c| &c.slot == slot).map(|c| &c.clip) else { continue };
            let hit = c.events.iter().find(|e| e.name == mw_anim::events::ATTACK_HIT).map_or(c.duration * params.creature_hit_frac, |e| e.time);
            if let Some(j) = sf_combat_bevy::strike::strike_joint(&asset.skeleton, c, hit) {
                let at = sf_anim::sample_socket_track(&asset.skeleton, c, j, 30.0).point(hit, bevy_math::Vec3::ZERO);
                println!("    {clip}: {} at x {:.2} y {:.2} z {:.2}, {hit:.2} s of {:.2}", asset.skeleton.name(j), at.x, at.y, at.z, c.duration);
            }
        }
        for n in b.notes.iter().filter(|n| n.contains("nowhere")) {
            nowhere += 1;
            println!("    NOWHERE {n}");
        }
    }
    println!("{built} creatures, {nowhere} attacks land nowhere ahead");
}
