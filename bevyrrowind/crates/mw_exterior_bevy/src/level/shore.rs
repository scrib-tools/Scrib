//! The game's part of a level's simulated shore: the shore itself is the engine's (`sf_shore_host_bevy`). Here: the sound of its
//! surf, and when the level's river network, which this game solves beside the running world, has come to rest.

use std::sync::Arc;

use bevy::prelude::*;
use mw_environment_bevy::water_network::WaterNetworks;
use sf_shore_host_bevy::{RiversRest, ShoreGround, ShoreHostSystems};
pub use sf_shore_host_bevy::setup_of;
use sf_world::WorldspaceId;

/// Adds the shore of a level with a `shore:` line, or with a sea and land; nothing for another.
pub fn add(app: &mut App, level: &Arc<sf_level::Level>, worldspace: &WorldspaceId) {
    if !sf_shore_host_bevy::add(app, level, worldspace) {
        return;
    }
    app.add_plugins(sf_audio_bevy::surf::SurfAudioPlugin { playback: true });
    if level.shore.is_some() && level.land.as_ref().is_some_and(|l| l.water.is_some()) {
        app.insert_resource(RiversRest(false)).add_systems(Update, rivers_rest.run_if(resource_equals(RiversRest(false))).before(ShoreHostSystems));
    }
}

/// The level's network has rested, or none is solved at all.
fn rivers_rest(ground: Res<ShoreGround>, networks: Option<Res<WaterNetworks>>, mut rest: ResMut<RiversRest>) {
    let id = sf_records::RecordId::new(&ground.level.name);
    if networks.is_none_or(|n| n.status(&id).is_some_and(|s| s.rest.is_some())) {
        rest.0 = true;
    }
}

#[cfg(test)]
mod tests {
    use bevy::math::{DVec2, Vec2};
    use mw_environment_bevy::water::Water;
    use sf_shore::{RimTargets, ShoreSettings};
    use sf_shore_host_bevy::{ShoreRimTargets, ShoreSetupCache, build_rim_targets, rim_targets_of};
    use sf_tunables_bevy::Tunables;

    use super::*;

    /// The beach lab has a shore; its setup comes from its own land and objects at the tunable cell count.
    #[test]
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss, clippy::cast_possible_wrap)]
    fn the_beach_labs_shore_builds_from_its_level() {
        let level = crate::level::find("beach-lab").expect("the lab parses").1;
        assert!(level.shore.is_some(), "beach-lab has a shore line");
        let setup = setup_of(&level, 256).expect("the shore builds");
        assert_eq!(setup.cells, 256);
        assert!((setup.frame.size - 72.0).abs() < 1e-4);
        assert!((setup.frame.at - Vec2::new(-12.0, 46.0)).length() < 1e-4);
        assert!((setup.placement.shelf - 2.4).abs() < 0.6, "{:?}", setup.placement);
        // The pier deck is over the square (z 45 within the rim at z 82) and is free: (top, -1000, -bottom,
        // bottom) at a cell under the deck.
        let dx = setup.dx;
        let x = 3.0f32; // just west of the square's middle, on the pier deck (x -32..4, z 43.7..46.3)
        let z = 45.0f32;
        let local = setup.frame.to_local(Vec2::new(x, z));
        let (lx, lz) = (local.x, local.y);
        let i = ((lx / dx + 0.5 * setup.cells as f32 - 0.5).round() as i32).clamp(0, setup.cells as i32 - 1) as usize;
        let j = ((lz / dx + 0.5 * setup.cells as f32 - 0.5).round() as i32).clamp(0, setup.cells as i32 - 1) as usize;
        let at = ((j * setup.cells as usize + i) * 4) as usize;
        let decode = |h: u16| -> f32 {
            let sign = if h & 0x8000 == 0 { 1.0 } else { -1.0 };
            let exp = i32::from((h >> 10) & 0x1F);
            let frac = f32::from(h & 0x3FF);
            sign * (1.0 + frac / 1024.0) * 2f32.powi(exp - 15)
        };
        let solid = &setup.solids.pixels[at..at + 4];
        assert!((decode(solid[0]) - 2.65).abs() < 0.01, "the pier deck's top at ({lx:.1}, {lz:.1}): {solid:?}");
        assert!(decode(solid[1]) < -999.0, "held: no resting top: {solid:?}");
        assert!((decode(solid[3]) - 2.4).abs() < 0.01, "held: bottom 2.4 m: {solid:?}");
    }

    /// J2 (`water-seams.md` "Slices"): the coast lab's shore square takes the river at its inland rim (the network's
    /// rest level and current), the sea at its seaward rim and dry land between; `S` is 1 at the sea rim and 0 at
    /// the river rim; the `shore.join.river_rim` override narrows the band; the system builds them once the
    /// network rests.
    #[test]
    #[allow(
        clippy::too_many_lines,
        clippy::cast_possible_truncation,
        clippy::cast_precision_loss,
        clippy::cast_sign_loss,
        clippy::float_cmp,
        clippy::many_single_char_names
    )] // one solve, every rim property asked of it
    fn the_coast_labs_rim_targets_take_the_river_and_the_sea() {
        use std::time::Duration;
        use sf_shore::rim::{DRY, HELD, SEA};
        use sf_tunables_bevy::sf_tunables::{SetBy, Tunables as Store};
        let level = Arc::new(crate::level::find("coast-lab").expect("the coast lab parses").1);
        let ws = crate::level::worldspace("coast-lab");
        let dir = tempfile::tempdir().expect("a folder");
        let store = sf_bake::Store::open(dir.path()).expect("a store");
        let setup = setup_of(&level, 64).expect("the shore builds");
        let mut tunables = Tunables(Store::default());
        let settings = ShoreSettings::read(&mut tunables.0).expect("settings");
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default(), sf_tunables_bevy::TunablesPlugin))
            .init_asset::<Mesh>()
            .init_asset::<StandardMaterial>()
            .init_asset::<Image>()
            .init_resource::<sf_world_bevy::WorldspaceRegistry>()
            .insert_resource(Water { world: sf_water::WaterWorld::new(), time: 0.0 });
        crate::level::land::add(&mut app, &level, &ws, &store);
        sf_world_bevy::WorldspaceRegistry::ensure_in(app.world_mut(), &ws);
        app.insert_resource(ShoreSetupCache(setup.clone()));
        app.insert_resource(ShoreRimTargets { targets: RimTargets::from_bed(&setup, settings.rim, settings.join.river_rim), with_network: false });
        app.insert_resource(ShoreGround { level: Arc::clone(&level), ws: ws.clone() });
        app.insert_resource(RiversRest(false)).add_systems(Update, (rivers_rest, build_rim_targets).chain());
        app.update();
        let status = |app: &App| app.world().resource::<WaterNetworks>().iter().next().map(|(_, s)| s.rest.is_some());
        let mut frames = 0;
        while status(&app) != Some(true) {
            app.update();
            std::thread::sleep(Duration::from_millis(20));
            frames += 1;
            assert!(frames < 60_000 && app.world().resource::<WaterNetworks>().iter().all(|(_, s)| s.failed.is_none()), "{:?}", app.world().resource::<WaterNetworks>().iter().next().map(|(_, s)| s.failed.clone()));
        }
        app.update();
        let rim = app.world().resource::<ShoreRimTargets>();
        assert!(rim.with_network, "the rim targets were rebuilt with the rested network");
        let targets = rim.targets.clone();
        let frame = setup.frame;
        let n = setup.cells as f32;
        let local = |i: u32, j: u32| Vec2::new((i as f32 + 0.5 - 0.5 * n) * setup.dx, (j as f32 + 0.5 - 0.5 * n) * setup.dx);
        let sea_level = level.sea.expect("a sea").level;
        let world = &app.world().resource::<Water>().world;
        let ws_water = world.get(&ws).expect("the level's water");
        // Inland rim crossing the river: held, with the network's rest level and current to 1e-3.
        let mut held = 0;
        for j in 0..setup.cells {
            for i in 0..setup.cells {
                if targets.kind(i, j) != HELD {
                    continue;
                }
                let p = local(i, j);
                assert!(p.y > 24.0, "held water only on the inland rim: {p:?}");
                let w = frame.to_world(p);
                let s = ws_water.network_sample(DVec2::new(f64::from(w.x), f64::from(w.y))).expect("the network is there");
                let t = targets.texel(i, j);
                assert!((f64::from(t[0]) - (s.level - sea_level)).abs() < 1e-3, "level {} vs {}", t[0], s.level - sea_level);
                let want = frame.dir_to_local(Vec2::new(s.current.x as f32, s.current.y as f32));
                assert!((t[1] - want.x).abs() < 1e-3 && (t[2] - want.y).abs() < 1e-3, "current ({}, {}) vs {want:?}", t[1], t[2]);
                held += 1;
            }
        }
        assert!(held >= 3, "the river crosses the inland rim: {held} held cells");
        assert!((5.0..=16.0).contains(&targets.river_width), "river width {} m", targets.river_width);
        // Seaward rim: the sea all along the outer row (the beach profile lies under the sea there).
        for i in 0..setup.cells {
            assert_eq!(targets.kind(i, 0), SEA, "sea at ({i}, 0)");
        }
        // Inland rim beside the river: dry land.
        for i in [0, 4, 60, 63] {
            assert_eq!(targets.kind(i, 63), DRY, "dry land at ({i}, 63)");
        }
        // The sea's share S: 1 at the sea rim, 0 at the river rim.
        let reach = settings.join.reach_widths * targets.river_width;
        let s = targets.sea_share(&setup.bed, reach);
        for i in 0..setup.cells {
            assert!((s[i as usize] - 1.0).abs() < 1e-5, "S at the sea rim ({i}, 0): {}", s[i as usize]);
        }
        for j in 0..setup.cells {
            for i in 0..setup.cells {
                if targets.kind(i, j) == HELD {
                    assert_eq!(s[j as usize * setup.cells as usize + i as usize], 0.0, "S at the river rim ({i}, {j})");
                }
            }
        }
        // The `shore.join.river_rim` override narrows the band: a held cell of the inner band (7..11 m inside the
        // edge) is held with 12 m and dry with 4 m.
        let half = 0.5 * frame.size;
        let inner = (0..setup.cells)
            .flat_map(|j| (0..setup.cells).map(move |i| (i, j)))
            .find(|&(i, j)| {
                let p = local(i, j);
                let e = half - p.x.abs().max(p.y.abs());
                targets.kind(i, j) == HELD && (7.0..11.0).contains(&e)
            })
            .expect("a held cell in the inner band");
        let id = tunables.0.id_of(&sf_shore::tunables::JOIN_RIVER_RIM).expect("registered");
        tunables.0.write(id, 4.0, SetBy::User).expect("in range");
        let narrow = ShoreSettings::read(&mut tunables.0).expect("reads");
        assert!((narrow.join.river_rim - 4.0).abs() < 1e-6);
        let narrow_targets = rim_targets_of(&level, &setup, Some(world), &ws, &narrow);
        assert_eq!(targets.kind(inner.0, inner.1), HELD, "inside the 12 m band");
        assert_eq!(narrow_targets.kind(inner.0, inner.1), DRY, "outside the 4 m band");
    }
}
