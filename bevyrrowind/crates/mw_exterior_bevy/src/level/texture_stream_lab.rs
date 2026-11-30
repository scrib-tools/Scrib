//! The texture-streaming lab (`levels/texture-stream-lab.ron`, scene `level-texture-stream-lab`; textures.md
//! §6 and §9 S4d, visual check TX-3): 16 upright 4 m panels in a row from 3 to 200 m ahead of the start
//! camera, each with its own 4096² BC1 level chart (`sf_texture::stream::chart`), whose every mip level shows
//! its level number, so the level the streamer keeps resident reads off the screen.
//!
//! - **Charts** are generated once into the bake cache (`<cache>/labs/texture-stream-lab`) and mounted as a
//!   loose-file top layer of the VFS ([`mount`], called by `view level:texture-stream-lab` before the app
//!   starts): the game's default asset source *is* the VFS, so the charts load, cap and stream through
//!   exactly the path every game texture takes (`CappedKtx2Loader` floor load, the streamer's reads through
//!   the path's own source). No asset source of its own, no change to `exterior.rs`.
//! - **Keys:** Up / Down fly the camera along the row; B halves the room the streamed levels above their
//!   floors have (`texture.stream.budget_mib` at the console layer); Shift+B gives the budget back to the
//!   automatic one (`texture.stream.budget_mib 0`); N swaps every panel between its tinted chart (one
//!   colour per level) and its neutral one (the panel's own colour, digits only). T stays the dev clock key.
//! - **Overlay:** one key line ending in the last key's confirmation, one numbers line (resident / budget,
//!   the stream queue, the largest upload of the last second). Without `texture.stream.enabled` the numbers
//!   line says streaming is off.

use std::io;
use std::path::Path;
use std::sync::Arc;

use bevy::camera::visibility::RenderLayers;
use bevy::prelude::*;
use bevy_camera_controller::free_camera::FreeCamera;
use sf_coords::WorldPos;
use sf_texture_bevy::TextureStreamer;
use sf_texture_bevy::sf_texture::stream::{self as texture_stream, chart};
use sf_tunables_bevy::{SetBy, SetTunable};
use sf_vfs::{DirSource, Vfs};
use sf_world_bevy::{WorldspaceRegistry, to_grid};

/// The level's name (`levels/texture-stream-lab.ron`).
pub const NAME: &str = "texture-stream-lab";

/// The charts' edge in texels.
pub const SIDE: u32 = 4096; // tunables: const (fixture: the test scene's chart size)
/// Panels in the row.
pub const PANELS: usize = 16; // tunables: const (fixture: the test scene's panel count)
/// The nearest and farthest panel, metres ahead of the start camera (geometric steps between).
const NEAR_M: f32 = 3.0; // tunables: const (fixture: the test scene's layout)
const FAR_M: f32 = 200.0; // tunables: const (fixture: the test scene's layout)
/// A panel's edge, and how far left / right of the row's axis panels alternate (metres).
const PANEL_M: f32 = 4.0; // tunables: const (fixture: the test scene's layout)
const SIDE_STEP_M: f32 = 2.4; // tunables: const (fixture: the test scene's layout)
/// Up / Down fly speed, m/s.
const FLY_M_PER_S: f32 = 12.0; // tunables: const (fixture: the test scene's camera)
/// The numbers line shows the largest per-frame upload over this window (s): one frame's is unreadable.
const UPLOAD_WINDOW_S: f32 = 1.0; // tunables: const (fixture: the test scene's overlay)

/// The charts' folder in the VFS (and under the cache dir).
pub const DIR: &str = "textures/stream-lab";

/// The asset path of panel `i`'s tinted or neutral chart.
pub fn chart_path(i: usize, tinted: bool) -> String {
    format!("{DIR}/{}-{i:02}.ktx2", if tinted { "tinted" } else { "neutral" })
}

/// Panel `i`'s distance ahead of the start camera: geometric from [`NEAR_M`] to [`FAR_M`].
#[allow(clippy::cast_precision_loss)] // i < 16
pub fn panel_distance(i: usize) -> f32 {
    NEAR_M * (FAR_M / NEAR_M).powf(i as f32 / (PANELS - 1) as f32)
}

/// Panel `i`'s centre in the level frame (y up, the row along -z from the origin), alternating left / right.
pub fn panel_centre(i: usize) -> Vec3 {
    let x = if i.is_multiple_of(2) { -SIDE_STEP_M } else { SIDE_STEP_M };
    Vec3::new(x, PANEL_M * 0.5, -panel_distance(i))
}

/// Panel `i`'s neutral colour: 16 hues around the wheel, mid saturation (the digits stay readable).
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn neutral_colour(i: usize) -> [u8; 3] {
    let c = Color::hsl(i as f32 * 360.0 / PANELS as f32, 0.45, 0.6).to_srgba();
    [c.red, c.green, c.blue].map(|v| (v * 255.0).round() as u8)
}

/// Writes the 2 × [`PANELS`] charts of `side`² under `root/DIR` unless a marker says they are there.
///
/// # Errors
/// IO errors writing them.
pub fn write_charts(root: &Path, side: u32) -> io::Result<()> {
    let dir = root.join(DIR);
    let marker = dir.join(format!("charts-{side}.done"));
    if marker.is_file() {
        return Ok(());
    }
    std::fs::create_dir_all(&dir)?;
    for i in 0..PANELS {
        for tinted in [true, false] {
            std::fs::write(root.join(chart_path(i, tinted)), chart::level_chart(side, tinted, neutral_colour(i)))?;
        }
    }
    std::fs::write(marker, b"")
}

/// `vfs` with the lab's charts (generated under `cache_dir` on first use) as a loose top layer.
///
/// # Errors
/// IO errors writing or indexing the charts.
pub fn mount(vfs: &Vfs, cache_dir: &Path) -> io::Result<Vfs> {
    mount_side(vfs, cache_dir, SIDE)
}

/// [`mount`] with charts of `side`² (the headless test uses small ones).
///
/// # Errors
/// As [`mount`].
pub fn mount_side(vfs: &Vfs, cache_dir: &Path, side: u32) -> io::Result<Vfs> {
    let started = std::time::Instant::now();
    write_charts(cache_dir, side)?;
    let source = DirSource::scan(NAME, cache_dir)?;
    // Before the app (and its log) starts: stdout, like the other VFS layers (`mw_boot_bevy::delight`).
    println!("{NAME}: {} charts of {side}² in {} ({:.2} s)", 2 * PANELS, cache_dir.display(), started.elapsed().as_secs_f32());
    Ok(vfs.with_top_layer(Arc::new(source)))
}

/// Adds the lab's panels, keys and lines.
pub fn add(app: &mut App) {
    app.init_resource::<Lab>()
        .add_systems(OnEnter(sf_app_bevy::WorldAlive), spawn.after(crate::exterior::WorldSetup))
        .add_systems(Startup, spawn_line)
        .add_systems(Update, (fly, keys, write_line).chain());
}

/// The lab's state: both charts of each panel (kept loaded), which one is shown, the last key.
#[derive(Resource, Default)]
pub struct Lab {
    pub tinted: Vec<Handle<StandardMaterial>>,
    pub neutral: Vec<Handle<StandardMaterial>>,
    pub images: Vec<(Handle<Image>, Handle<Image>)>,
    pub showing_neutral: bool,
    note: String,
    /// The largest upload of the window and when the window started.
    upload_peak: (u64, f32),
}

/// One panel and its index in the row.
#[derive(Component, Debug, Clone, Copy)]
pub struct Panel(pub usize);

/// The overlay.
#[derive(Component)]
struct LabLine;

fn spawn(
    mut commands: Commands,
    mut registry: ResMut<WorldspaceRegistry>,
    level: Res<super::ActiveLevel>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    server: Res<AssetServer>,
    mut lab: ResMut<Lab>,
) {
    let entry = registry.ensure(&mut commands, &level.0.worldspace);
    let (cell, transform) = to_grid(WorldPos::ORIGIN);
    let row = commands.spawn((Name::new("texture-stream-lab row"), cell, transform, Visibility::Inherited, ChildOf(entry.root))).id();
    spawn_panels(&mut commands, &mut meshes, &mut materials, &server, &mut lab, row, Some(RenderLayers::layer(entry.layer)));
}

/// Spawns the [`PANELS`] panels under `row` (its frame = the level frame), each with its tinted chart.
pub fn spawn_panels(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    server: &AssetServer,
    lab: &mut Lab,
    row: Entity,
    layers: Option<RenderLayers>,
) {
    let quad = meshes.add(Rectangle::new(PANEL_M, PANEL_M));
    for i in 0..PANELS {
        let tinted: Handle<Image> = server.load(chart_path(i, true));
        let neutral: Handle<Image> = server.load(chart_path(i, false));
        // Unlit: the chart's colours and digits read the same under any sun.
        let material = |image: &Handle<Image>| StandardMaterial { base_color_texture: Some(image.clone()), unlit: true, ..default() };
        lab.tinted.push(materials.add(material(&tinted)));
        lab.neutral.push(materials.add(material(&neutral)));
        lab.images.push((tinted, neutral));
        let mut panel = commands.spawn((
            Name::new(format!("stream panel {i} at {:.0} m", panel_distance(i))),
            Panel(i),
            Mesh3d(quad.clone()),
            MeshMaterial3d(lab.tinted[i].clone()),
            Transform::from_translation(panel_centre(i)),
            ChildOf(row),
        ));
        if let Some(layers) = &layers {
            panel.insert(layers.clone());
        }
    }
}

fn spawn_line(mut commands: Commands) {
    commands.spawn((
        LabLine,
        Text::new(""),
        TextFont::from_font_size(13.0),
        TextColor(Color::srgb(0.95, 0.95, 0.85)),
        BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.6)),
        Node { position_type: PositionType::Absolute, bottom: Val::Px(6.0), left: Val::Px(6.0), padding: UiRect::all(Val::Px(6.0)), ..Node::default() },
    ));
}

/// Up / Down: along the row (world -z / +z), whatever the camera looks at.
fn fly(time: Res<Time>, input: Option<Res<ButtonInput<KeyCode>>>, mut cameras: Query<&mut Transform, With<FreeCamera>>, mut lab: ResMut<Lab>) {
    let Some(input) = input else { return };
    let dir = f32::from(u8::from(input.pressed(KeyCode::ArrowDown))) - f32::from(u8::from(input.pressed(KeyCode::ArrowUp)));
    if dir == 0.0 {
        return;
    }
    for mut t in &mut cameras {
        t.translation.z += dir * FLY_M_PER_S * time.delta_secs();
    }
    lab.note = if dir < 0.0 { "Up: toward the far panels".into() } else { "Down: back toward the start".into() };
}

/// B halves the budget's room above the floors (Shift+B: automatic again); N swaps tinted / neutral.
fn keys(
    input: Option<Res<ButtonInput<KeyCode>>>,
    streamer: Option<Res<TextureStreamer>>,
    mut lab: ResMut<Lab>,
    mut panels: Query<(&Panel, &mut MeshMaterial3d<StandardMaterial>)>,
    mut set: MessageWriter<SetTunable>,
) {
    let Some(input) = input else { return };
    if input.just_pressed(KeyCode::KeyB) {
        let shift = input.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
        lab.note = match (shift, streamer.as_deref()) {
            (_, None) => "B: streaming is off (texture.stream.enabled)".into(),
            (true, Some(_)) => {
                set.write(SetTunable::new(texture_stream::BUDGET_MIB.name(), "0", SetBy::Console).note("texture-stream-lab Shift+B"));
                "Shift+B: budget automatic".into()
            }
            (false, Some(s)) => {
                let mib = halved_budget_mib(s);
                set.write(SetTunable::new(texture_stream::BUDGET_MIB.name(), mib.to_string(), SetBy::Console).note("texture-stream-lab B"));
                format!("B: budget {mib} MiB")
            }
        };
        info!("{NAME}: {}", lab.note);
    }
    if input.just_pressed(KeyCode::KeyN) {
        lab.showing_neutral = !lab.showing_neutral;
        let neutral = lab.showing_neutral;
        for (panel, mut material) in &mut panels {
            let list = if neutral { &lab.neutral } else { &lab.tinted };
            if let Some(h) = list.get(panel.0) {
                material.0 = h.clone();
            }
        }
        lab.note = format!("N: {} charts", if neutral { "neutral" } else { "tinted" });
        info!("{NAME}: {}", lab.note);
    }
}

/// The budget (MiB, rounded up) that leaves the levels above the floors half the room they have now:
/// half of what they use, or of what the budget leaves them when that is less. Whole textures and the
/// floors keep theirs, so a press always bites and the floors never go.
pub fn halved_budget_mib(streamer: &TextureStreamer) -> u64 {
    let r = &streamer.registry;
    let base = r.whole_bytes() + r.floor_bytes();
    let used = r.resident_bytes().saturating_sub(base);
    let room = r.texture_budget().map_or(used, |b| b.bytes.saturating_sub(base).min(used));
    (base + room / 2).div_ceil(1 << 20).max(1)
}

#[allow(clippy::cast_precision_loss)] // MiB for display
fn write_line(time: Res<Time<Real>>, streamer: Option<Res<TextureStreamer>>, mut lab: ResMut<Lab>, mut line: Query<&mut Text, With<LabLine>>) {
    let Ok(mut text) = line.single_mut() else { return };
    let now = time.elapsed_secs();
    let numbers = if let Some(s) = streamer {
        let r = &s.registry;
        if now - lab.upload_peak.1 > UPLOAD_WINDOW_S {
            lab.upload_peak = (0, now);
        }
        lab.upload_peak.0 = lab.upload_peak.0.max(s.last.upload_bytes);
        let mib = |b: u64| b as f64 / f64::from(1u32 << 20);
        format!(
            "resident {:.1} / {:.0} MiB   queue {}+{}+{} (requests+reads+pending)   upload {:.1} MiB/frame",
            mib(r.resident_bytes()),
            mib(r.texture_budget().map_or(0, |b| b.bytes)),
            r.promotion_request_count(),
            s.reads_running(),
            r.pending_change_count(),
            mib(lab.upload_peak.0),
        )
    } else {
        "streaming off: start with --set texture.stream.enabled=true".to_owned()
    };
    let note = if lab.note.is_empty() { String::new() } else { format!("   | {}", lab.note) };
    **text = format!("Up/Down fly   B halve budget   Shift+B auto budget   N tinted/neutral{note}\n{numbers}");
}

#[cfg(test)]
#[path = "texture_stream_lab_tests.rs"]
mod tests;
