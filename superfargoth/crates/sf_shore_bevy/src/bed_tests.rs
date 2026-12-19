//! C2 (`shore-sim.md`): `fill_bed` evaluates the terrain's base height on the GPU into the solver's bed and the sand
//! solver's scene map. On a synthetic level slope drawn through the terrain (`LevelTiles`-style provider over a
//! `sf_level::Land`), the GPU bed equals the CPU `Land::ground` twin within 1 mm at 64 random cells; the sand scene
//! heights match too and its signed shore distance matches the CPU chamfer (`sf_shore::sand::signed_shore_distance`).

use std::sync::Arc;
use std::time::Duration;

use bevy::math::DVec2;
use bevy::prelude::*;
use bevy::render::pipelined_rendering::PipelinedRenderingPlugin;
use bevy::render::settings::WgpuSettings;
use bevy::render::{RenderApp, RenderPlugin};
use bevy::window::ExitCondition;
use sf_level::{Land, Level};
use sf_shore::sand::{empty_body_map, sand_cells_for, signed_shore_distance};
use sf_shore::{ShoreFrame, ShorePlacement, ShoreSetup, SolidMap};
use sf_terrain_bevy::sf_terrain::{
    BlockBounds, EncodedHeights, HeightTile, LayerArrays, LayerCap, MacroProduct, TILE_SAMPLES, TerrainTiles, TileCoord, TileProduct, sample_meters,
};
use sf_terrain_bevy::{TerrainCamera, TerrainHeightWindows, TerrainPlugin, TerrainWorld};
use sf_tunables::SetBy;
use sf_tunables_bevy::Tunables;
use sf_world::WorldspaceId;

use crate::render::{test_bed_pending, test_read_bed};
use crate::{ShorePlugin, ShoreSquare};

const CELLS: u32 = 64;
const DOMAIN: f32 = 72.0;

const SLOPE_LEVEL: &str = r#"
(
    name: "bed-test",
    cameras: [(name: "c", eye: (0, 8, 0), target: (0, 0, 0))],
    land_draw: Terrain,
    land: (
        at: (0, 0), size: (300, 300), height: 10, cell: 1.0,
        material: Yellow, rock_material: Grey, ground_layer: "ex_grass", rock_layer: "ex_rock",
        shapes: [
            Course(bank: 0.01, points: [(at: (-60, 0), bed: -3, half: 100), (at: (60, 0), bed: 3, half: 100)]),
        ],
    ),
)
"#;

/// A `TerrainTiles` provider over a level's `Land`, as `LevelTiles` is in the game (`mw_exterior_bevy`).
struct LandTiles {
    ws: WorldspaceId,
    land: Arc<Land>,
}

impl LandTiles {
    fn tile_rect(c: TileCoord) -> (DVec2, DVec2) {
        let (x0, z0) = c.first_sample();
        let span = i64::try_from(TILE_SAMPLES - 1).expect("small tile") << c.level;
        (DVec2::new(sample_meters(x0), sample_meters(z0)), DVec2::new(sample_meters(x0 + span), sample_meters(z0 + span)))
    }
}

impl TerrainTiles for LandTiles {
    fn worldspace(&self) -> &WorldspaceId {
        &self.ws
    }

    fn has_tile(&self, c: TileCoord) -> bool {
        let (lo, hi) = Self::tile_rect(c);
        let (plo, phi) = self.land.bounds();
        let edge = f64::from(c.extent());
        hi.x >= plo.x - edge && lo.x <= phi.x + edge && hi.y >= plo.y - edge && lo.y <= phi.y + edge
    }

    #[allow(clippy::cast_possible_truncation)]
    fn tile(&self, c: TileCoord) -> Option<Result<TileProduct, String>> {
        if !self.has_tile(c) {
            return None;
        }
        let mut heights = Vec::with_capacity(TILE_SAMPLES * TILE_SAMPLES);
        for j in 0..TILE_SAMPLES {
            for i in 0..TILE_SAMPLES {
                let (gx, gz) = c.global_sample(i, j);
                let p = DVec2::new(sample_meters(gx), sample_meters(gz));
                let h = self.land.ground(p).unwrap_or_else(|| self.land.height(p));
                heights.push(h as f32);
            }
        }
        let tile = HeightTile { coord: c, heights };
        let bounds = BlockBounds::of(&tile);
        Some(Ok(TileProduct { coord: c, heights: EncodedHeights::F32(tile.heights), bounds, layers: None, tint: None }))
    }

    fn macro_albedo(&self, _: TileCoord) -> Option<Result<MacroProduct, String>> {
        None
    }

    fn layers_capped(&self, _: Option<u32>, _: &LayerCap) -> Option<Result<LayerArrays, String>> {
        None
    }

    fn fill_height(&self) -> f32 {
        #[allow(clippy::cast_possible_truncation)]
        let h = self.land.height as f32;
        h
    }
}

fn setup() -> ShoreSetup {
    let frame = ShoreFrame::new(Vec2::ZERO, DOMAIN, Vec2::new(-1.0, 0.0));
    let cells = CELLS;
    let dx = DOMAIN / cells as f32;
    let n = cells as usize;
    let clear: Vec<u16> = sf_shore::CLEAR.iter().map(|v| sf_shore::solids::f16_bits(*v)).collect();
    let solids = SolidMap { cells, pixels: clear.iter().copied().cycle().take(n * n * 4).collect() };
    let sand_cells = sand_cells_for(cells);
    let sn = sand_cells as usize;
    // Deliberately wrong CPU values: `fill_bed` must overwrite them from the terrain.
    ShoreSetup {
        frame,
        placement: ShorePlacement { shelf: 1.0, far: 2.0 },
        sea_level: 0.0,
        toward: Vec2::X,
        cells,
        dx,
        bed: vec![0.0; n * n],
        solids,
        sand_cells,
        sand_scene: vec![0.0; 2 * sn * sn],
        sand_under: empty_body_map(sand_cells),
        sand_fixed: empty_body_map(sand_cells),
    }
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as u32
    }
}

#[test]
#[allow(clippy::too_many_lines, clippy::cast_precision_loss, clippy::cast_possible_truncation)]
fn fill_bed_matches_the_lands_ground_and_the_signed_shore_distance() {
    let Some(adapter) = crate::gpu_tests::adapter() else { return };
    let info = adapter.get_info();
    if info.device_type == wgpu::DeviceType::Cpu || !adapter.features().contains(wgpu::Features::FLOAT32_FILTERABLE) {
        eprintln!("no GPU with FLOAT32_FILTERABLE; skipping the fill_bed test");
        return;
    }
    let level = Level::parse(SLOPE_LEVEL).expect("the slope level parses");
    let land = Arc::new(level.land.clone().expect("a land"));
    let ws = WorldspaceId::new("level/bed-test");

    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
            .set(RenderPlugin {
                render_creation: WgpuSettings { backends: Some(info.backend.into()), ..default() }.into(),
                synchronous_pipeline_compilation: true,
                ..default()
            })
            .disable::<bevy::winit::WinitPlugin>()
            .disable::<PipelinedRenderingPlugin>(),
    )
    .add_plugins((ShorePlugin, TerrainPlugin::default()))
    .insert_resource(TerrainWorld::new(Arc::new(LandTiles { ws, land: land.clone() })));
    {
        let mut store = app.world_mut().resource_mut::<Tunables>();
        let id = store.id_of(&sf_shore::tunables::WARMUP).expect("registered");
        store.write(id, 0.0_f32, SetBy::User).expect("in range");
    }
    app.world_mut().spawn((TerrainCamera, Transform::from_xyz(0.0, 5.0, 0.0)));
    app.finish();
    app.cleanup();

    let frame = ShoreFrame::new(Vec2::ZERO, DOMAIN, Vec2::new(-1.0, 0.0));
    let half = frame.size * 0.5;
    let corner = |sx: f32, sz: f32| {
        let p = frame.at + frame.ex * (sx * half) + frame.ez * (sz * half);
        DVec2::new(f64::from(p.x), f64::from(p.y))
    };
    let corners = [corner(-1.0, -1.0), corner(1.0, -1.0), corner(-1.0, 1.0), corner(1.0, 1.0)];
    let lo = corners.iter().copied().fold(corners[0], DVec2::min);
    let hi = corners.iter().copied().fold(corners[0], DVec2::max);
    // The terrain loads its tiles and uploads the height clipmaps.
    let mut ready = false;
    for _ in 0..4000 {
        app.update();
        let windows = app.world().resource::<TerrainHeightWindows>();
        if windows.covers_rect(lo, hi) {
            ready = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(ready, "the terrain never covered the shore window");
    app.insert_resource(ShoreSquare::new(setup()));
    let mut filled = false;
    for _ in 0..2000 {
        app.update();
        if !test_bed_pending(app.sub_app(RenderApp).world()) {
            filled = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(filled, "fill_bed never ran");
    let read = test_read_bed(app.sub_app_mut(RenderApp).world_mut()).expect("the solvers exist");
    assert_eq!((read.cells, read.sand_cells), (CELLS, sand_cells_for(CELLS)));
    assert!(read.bed.iter().any(|v| *v > 0.5) && read.bed.iter().any(|v| *v < -0.5), "the bed was filled from the slope");

    // 64 random water-grid cells: the GPU bed equals Land::ground (relative to the 0 m sea) to 1 mm.
    let mut rng = Rng(0x5eed_1234);
    let known = |world: Vec2| land.ground(DVec2::new(f64::from(world.x), f64::from(world.y))).expect("inside the plain");
    for _ in 0..64 {
        let (i, j) = (rng.next() % CELLS, rng.next() % CELLS);
        let (lx, lz) = sf_shore::solids::cell_position(i, j, DOMAIN / CELLS as f32, CELLS);
        let world = frame.to_world(Vec2::new(lx, lz));
        let want = known(world) as f32;
        let got = read.bed[(j * CELLS + i) as usize];
        assert!((got - want).abs() < 1.0e-3, "bed at cell ({i}, {j}) at {world}: gpu {got} vs land {want}");
    }

    // The sand grid: heights equal Land::ground too; the signed shore distance equals the CPU twin's.
    let sand_cells = read.sand_cells;
    let sdx = DOMAIN / sand_cells as f32;
    let mut heights = vec![0.0f32; (sand_cells * sand_cells) as usize];
    let mut sand_rng = Rng(0xabc_dcba);
    let mut sand_cells_checked = Vec::with_capacity(64);
    for _ in 0..64 {
        sand_cells_checked.push((sand_rng.next() % sand_cells, sand_rng.next() % sand_cells));
    }
    for j in 0..sand_cells {
        for i in 0..sand_cells {
            let (lx, lz) = sf_shore::solids::cell_position(i, j, sdx, sand_cells);
            let world = frame.to_world(Vec2::new(lx, lz));
            heights[(j * sand_cells + i) as usize] = known(world) as f32;
        }
    }
    let cpu_shore = signed_shore_distance(&heights, sand_cells, DOMAIN);
    for &(i, j) in &sand_cells_checked {
        let k = (j * sand_cells + i) as usize;
        let h = heights[k];
        let got_h = read.scene_height[k];
        let scene = read.scene[k];
        assert!((got_h - h).abs() < 1.0e-3, "scene height at sand cell ({i}, {j}): {got_h} vs {h}");
        assert!((scene[0] - h).abs() < 1.0e-3, "scene x at sand cell ({i}, {j}): {} vs {h}", scene[0]);
        assert_eq!(scene[2], 0.0);
        assert_eq!(scene[3], 0.0);
        let want = cpu_shore[k];
        // The jump flood is exact Euclidean; the CPU twin's two-pass chamfer is an octile approximation (up to ~8 %).
        assert!(
            (scene[1] - want).abs() <= 0.08 * want.abs() + 0.01,
            "signed shore distance at sand cell ({i}, {j}): gpu {} vs cpu {want} (h {h})",
            scene[1]
        );
        assert!((scene[1] >= 0.0) == (h >= 0.0) || scene[1].abs() < 1.0e-3, "sign at ({i}, {j}): {} vs h {h}", scene[1]);
        assert!(scene[1].abs() < DOMAIN, "distance within the square: {}", scene[1]);
    }
}
