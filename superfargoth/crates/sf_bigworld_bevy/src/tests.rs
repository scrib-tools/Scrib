//! The far forest's plugin without a GPU: every tunable reaches what the terrain gets, a fill ends in the right texels,
//! and the shader's texture coordinates land on the clipmap's cells.

use std::collections::HashMap;
use std::sync::Arc;

use bevy_app::{App, TaskPoolPlugin};
use bevy_asset::{AssetApp, AssetPlugin, Assets};
use bevy_camera::{Camera, PerspectiveProjection, Projection, RenderTargetInfo};
use bevy_image::Image;
use bevy_math::{DVec3, UVec2, Vec3};
use bevy_shader::Shader;
use bevy_transform::components::{GlobalTransform, Transform};
use sf_bigworld::{
    CanopySpecies, CanopyTile, ClipSettings, Instance, InstanceSource, SpeciesDims, SyntheticForest, TileKey, ViewScale,
    tunables,
};
use sf_coords::WorldPos;
use sf_terrain_bevy::{CanopyLayer, ClipmapWrites, TerrainCamera, TerrainOrigin};
use sf_tunables_bevy::sf_tunables::SetBy;
use sf_tunables_bevy::{SetTunable, TunablesPlugin};

use crate::canopy::cover_texels;
use crate::{CanopyForest, CanopyPlugin, CanopySettings, CanopyStats, canopy_slots};

const SPECIES: CanopySpecies =
    CanopySpecies { dims: SpeciesDims { height_m: 12.0, crown_m: 8.0 }, albedo: [0.05, 0.2, 0.02], rho: 1.5 };

/// A forest west of x = 0, open ground east of it.
struct Edge(SyntheticForest);

impl InstanceSource for Edge {
    fn tile(&self, key: TileKey, tile_m: f32, out: &mut Vec<Instance>) {
        if key.x < 0 {
            self.0.tile(key, tile_m, out);
        }
    }
}

fn edge() -> Arc<Edge> {
    Arc::new(Edge(SyntheticForest {
        seed: 3,
        density_per_ha: 60.0,
        species_count: 1,
        scale: [0.8, 1.2],
        relief_m: 0.0,
        relief_wavelength_m: 0.0,
    }))
}

/// An app with the plugin, a camera 1000 pixels high at the origin, and the forest; a small clipmap, so a fill is short.
fn app() -> App {
    let mut app = App::new();
    app.add_plugins((TaskPoolPlugin::default(), AssetPlugin::default(), TunablesPlugin))
        .init_asset::<Image>()
        .init_asset::<Shader>()
        .add_plugins(CanopyPlugin)
        .insert_resource(CanopyForest { source: edge(), species: vec![SPECIES], models: Vec::new() });
    let mut camera = Camera::default();
    camera.computed.target_info = Some(RenderTargetInfo { physical_size: UVec2::new(1600, 1000), scale_factor: 1.0 });
    app.world_mut().spawn((
        camera,
        Projection::Perspective(PerspectiveProjection { fov: 1.0, ..PerspectiveProjection::default() }),
        TerrainCamera,
        GlobalTransform::from(Transform::from_xyz(10.0, 2.0, 10.0)),
    ));
    app.finish();
    app.cleanup();
    set(&mut app, "bigworld.canopy.texels", "32");
    set(&mut app, "bigworld.canopy.radius_m", "4000");
    app
}

fn set(app: &mut App, name: &str, value: &str) {
    app.world_mut().write_message(SetTunable::new(name, value, SetBy::Console));
    app.update();
}

fn layer(app: &App) -> CanopyLayer {
    app.world().resource::<CanopyLayer>().clone()
}

/// Runs until the fill is complete, collecting the texture writes of `image`'s cells: (layer, x, y) → texel bytes.
fn fill(app: &mut App) -> HashMap<(u32, u32, u32), [u8; 8]> {
    let mut texels = HashMap::new();
    for _ in 0..20_000 {
        app.update();
        let image = layer(app).cover.expect("a cover texture").id();
        for w in std::mem::take(&mut app.world_mut().resource_mut::<ClipmapWrites>().0) {
            if w.image != image {
                continue;
            }
            for (i, texel) in (0..).zip(w.data.as_chunks::<8>().0) {
                texels.insert((w.layer, w.origin[0] + i % w.size[0], w.origin[1] + i / w.size[0]), *texel);
            }
        }
        if app.world().resource::<CanopyStats>().complete {
            return texels;
        }
        std::thread::sleep(std::time::Duration::from_micros(200));
    }
    panic!("the fill never ended: {:?}", app.world().resource::<CanopyStats>());
}

#[test]
fn off_by_default_and_the_switch_keeps_what_was_measured() {
    let mut app = app();
    app.update();
    assert_eq!(layer(&app), CanopyLayer::default(), "off: nothing is made");
    assert_eq!(app.world().resource::<Assets<Image>>().len(), 0);
    set(&mut app, "bigworld.canopy.enabled", "true");
    let _ = fill(&mut app);
    let on = layer(&app);
    assert!(on.is_on() && on.max_lift_m > 0.0 && on.start_m > 0.0, "{on:?}");
    set(&mut app, "bigworld.canopy.enabled", "false");
    assert_eq!(layer(&app), CanopyLayer { enabled: false, ..on.clone() });
    set(&mut app, "bigworld.canopy.enabled", "true");
    assert_eq!(layer(&app), on);
    assert!(app.world().resource::<CanopyStats>().complete, "nothing is measured again");
    app.world_mut().remove_resource::<CanopyForest>();
    app.update();
    assert_eq!(layer(&app), CanopyLayer::default(), "no forest, no layer");
}

/// The uploaded texels are the measured cells, also with the world's origin far away from render space's.
#[test]
fn a_fill_uploads_the_measured_cells() {
    let mut app = app();
    // The camera at render (10, 10) then stands at world (-246, 512 010).
    let origin = WorldPos::from_f64(DVec3::new(-256.0, 0.0, 512_000.0));
    app.insert_resource(TerrainOrigin(origin));
    set(&mut app, "bigworld.canopy.enabled", "true");
    let texels = fill(&mut app);
    let clip = app.world().resource::<CanopySettings>().clip();
    let slots = layer(&app).slots;
    let (mut stand, mut open) = (0, 0);
    for level in 0..3 {
        let m = clip.texel_m(level);
        let [inv, u0, v0, _] = slots[4 + level as usize];
        for (dx, dz) in (-5..5).flat_map(|x| (-5..5).map(move |z| (x, z))) {
            // A cell's middle in render space, as the shader maps it to a texel.
            #[allow(clippy::cast_precision_loss)]
            let at = [(dx as f32 + 0.5) * m, (dz as f32 + 0.5) * m];
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)]
            let texel = [at[0] * inv + u0, at[1] * inv + v0].map(|uv| (uv.rem_euclid(1.0) * clip.size as f32) as u32);
            let world = origin.offset(Vec3::new(at[0], 0.0, at[1])).to_f64();
            let want = cover_texels(Some(measured(&clip, level, world))).map(|t| {
                let mut bytes = [0; 8];
                for (b, v) in bytes.as_chunks_mut::<2>().0.iter_mut().zip(t) {
                    *b = sf_terrain_bevy::f16_bits(v).to_le_bytes();
                }
                bytes
            });
            let got = [0, 1].map(|part| texels[&(2 * level + part, texel[0], texel[1])]);
            assert_eq!(got, want, "level {level} cell ({dx}, {dz}) texel {texel:?}");
            if want[0][..2] == [0, 0] { open += 1 } else { stand += 1 }
        }
    }
    assert!(stand > 30 && open > 30, "{stand} cells of forest, {open} open");
}

/// The cell of `level` over world point `at`, measured on its own.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn measured(clip: &ClipSettings, level: u32, at: DVec3) -> sf_bigworld::CanopyCell {
    let tile_m = f64::from(clip.tile_m);
    let key = TileKey::new((at.x / tile_m).floor() as i32, (at.z / tile_m).floor() as i32);
    let tile = CanopyTile::measure(&*edge(), &[SPECIES], key, clip.tile_m, clip.cells_per_tile, &mut Vec::new()).pyramid();
    let m = f64::from(clip.texel_m(level));
    let [x, z] = [at.x, at.z].map(|v| (v.rem_euclid(tile_m) / m) as usize);
    tile.levels[level as usize][z * (clip.cells_per_tile >> level) as usize + x]
}

/// Every tunable the far forest has changes what the terrain gets (or how fast it gets it), live, and takes it back.
#[test]
fn an_override_of_every_tunable_changes_the_layer() {
    let mut app = app();
    set(&mut app, "bigworld.canopy.enabled", "true");
    let _ = fill(&mut app);
    // (tunable, value, whether it needs another cover texture)
    let cases = [
        ("bigworld.tile_m", "512", true),
        ("bigworld.canopy.texel_m", "64", true),
        ("bigworld.canopy.texels", "64", true),
        ("bigworld.canopy.radius_m", "9000", true),
        ("bigworld.canopy.radius_m", "3900", false),
        ("bigworld.aggregate.switch_px", "5", false),
        ("bigworld.aggregate.end_px", "1", false),
        ("bigworld.canopy.blend_texels", "2", false),
        ("bigworld.canopy.lift", "0.5", false),
        ("bigworld.canopy.shade", "0.1", false),
        ("bigworld.canopy.shade_floor", "0.6", false),
        ("bigworld.canopy.hotspot_deg", "30", false),
        ("bigworld.canopy.roughness", "0.5", false),
        ("bigworld.canopy.tint", "0.9", false),
    ];
    for (name, value, texture) in cases {
        let before = layer(&app);
        let old = app.world().resource::<sf_tunables_bevy::Tunables>();
        let old = old.var(old.id(name).expect("registered")).value().to_string();
        set(&mut app, name, value);
        let after = layer(&app);
        assert_ne!(before.slots, after.slots, "{name}");
        assert_eq!(before.cover != after.cover, texture, "{name}");
        set(&mut app, name, &old);
        let _ = fill(&mut app);
        assert_eq!(layer(&app).slots, before.slots, "{name} back at {old}");
    }

    // The two budgets: how many tiles are in work, and how many arrive in a frame.
    let restart = |app: &mut App| {
        app.insert_resource(CanopyForest { source: edge(), species: vec![SPECIES], models: Vec::new() });
        app.update();
        let first = app.world().resource::<CanopyStats>().waiting;
        std::thread::sleep(std::time::Duration::from_millis(200));
        app.update();
        (app.world().resource::<CanopyStats>().in_flight, first - app.world().resource::<CanopyStats>().waiting)
    };
    set(&mut app, "bigworld.canopy.tiles_in_flight", "20");
    set(&mut app, "bigworld.canopy.tiles_per_frame", "3");
    assert_eq!(restart(&mut app), (20, 3));
    set(&mut app, "bigworld.canopy.tiles_per_frame", "9");
    assert_eq!(restart(&mut app), (20, 9));
    set(&mut app, "bigworld.canopy.tiles_in_flight", "40");
    assert_eq!(restart(&mut app), (40, 9));
}

/// Far from the world's origin the parameters are as exact as at it, and sizes set the wrong way round still give a band.
#[test]
fn slots_hold_far_out_and_with_sizes_swapped() {
    let set = CanopySettings { switch_px: 1.0, end_px: 4.0, ..CanopySettings::default() };
    let clip = set.clip();
    let view = ViewScale::new(1000.0, 1.0);
    // Whole widths of the widest level and of the crown texture away: the same offsets.
    let far = f64::from(clip.texel_m(clip.levels - 1)) * f64::from(clip.size) * 1000.0;
    let at = |x: f64| canopy_slots(&clip, &set, 8.0, view, DVec3::new(x + 100.0, 0.0, -x + 7.0));
    for (near, far) in at(0.0).iter().zip(at(far)) {
        assert!(near.iter().zip(far).all(|(a, b)| (a - b).abs() < 1e-6), "{near:?} {far:?}");
    }
    let [start, end, ..] = at(0.0)[1];
    assert!(end > start && start > 0.0, "{start} to {end}");
    assert!(at(0.0)[4 + clip.levels as usize..].iter().flatten().all(|v| v.to_bits() == 0), "unused levels stay zero");
    assert!(!tunables::CANOPY_ENABLED.default_value(), "off until the owner has seen it and its cost is measured");
}
