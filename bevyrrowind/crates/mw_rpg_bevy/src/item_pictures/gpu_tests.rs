//! Every picture of the real install's items, drawn on the GPU: not empty, its corners clear. Run by hand:
//! `cargo test -p mw_rpg_bevy item_pictures -- --ignored --nocapture`. How good they look is the owner's to judge.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use bevy::diagnostic::DiagnosticsStore;
use bevy::prelude::*;
use bevy::render::diagnostic::RenderDiagnosticsPlugin;
use bevy::render::pipelined_rendering::PipelinedRenderingPlugin;
use bevy::window::ExitCondition;
use sf_picture_bevy::{Picture, PictureState, Pictures};
use sf_records::{RecordDb, RecordId};
use sf_ui_inventory::{InventoryData, PictureRules, PictureSubject};

use super::*;
use crate::inventory_ui::carry_info;
use crate::inventory_ui::tests::shipped_rows;

/// A cell of the Carry view at 1440p.
const CELL: u32 = 96;
/// The focused item's picture at 1440p.
const LARGE: u32 = 400;

#[derive(Resource, Default)]
struct Asked(Option<Picture>, Option<Vec<u8>>);

/// The finished picture's pixels, before the render world takes them.
fn keep(mut asked: ResMut<Asked>, mut pictures: ResMut<Pictures>, images: Res<Assets<Image>>) {
    let Some(picture) = asked.0.clone() else { return };
    if let PictureState::Ready(image) = pictures.ask(&picture, 0)
        && let Some(data) = images.get(&image).and_then(|i| i.data.clone())
    {
        asked.1 = Some(data);
    }
}

fn app(vfs: Arc<Vfs>) -> App {
    let mut app = App::new();
    app.register_asset_source(bevy::asset::io::AssetSourceId::Default, sf_vfs::bevy::asset_source(vfs.clone()));
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
            .disable::<bevy::winit::WinitPlugin>()
            .disable::<PipelinedRenderingPlugin>(),
    )
    .add_plugins((RenderDiagnosticsPlugin, mw_assets::MwAssetsPlugin { vfs }, PicturePlugin { folder: None }))
    .init_resource::<Asked>()
    .add_systems(Last, keep);
    app.finish();
    app.cleanup();
    app
}

/// What one item gave.
struct Drawn {
    frames: u32,
    cpu_ms: f64,
    gpu_ms: f64,
    /// Opaque share of the picture, the turn of its long axis (degrees, counter-clockwise from the right), and how many
    /// times longer than wide it is.
    share: f32,
    turn: f32,
    long: f32,
}

#[allow(clippy::cast_precision_loss)] // pixels of a small picture
fn measure(data: &[u8], side: usize) -> Result<(f32, f32, f32), String> {
    let alpha = |x: usize, y: usize| data[(y * side + x) * 4 + 3];
    for (x, y) in [(0, 0), (side - 1, 0), (0, side - 1), (side - 1, side - 1)] {
        if alpha(x, y) != 0 {
            return Err(format!("corner {x} {y} is not clear"));
        }
    }
    let points: Vec<Vec2> = (0..side * side).filter(|i| data[i * 4 + 3] > 127).map(|i| Vec2::new((i % side) as f32, -((i / side) as f32))).collect();
    if points.is_empty() {
        return Err("empty".to_owned());
    }
    let n = points.len() as f32;
    let middle = points.iter().sum::<Vec2>() / n;
    let (mut xx, mut yy, mut xy) = (0.0, 0.0, 0.0);
    for p in points.iter().map(|p| p - middle) {
        (xx, yy, xy) = (xx + p.x * p.x / n, yy + p.y * p.y / n, xy + p.x * p.y / n);
    }
    let root = ((xx - yy).powi(2) / 4.0 + xy * xy).sqrt();
    let (most, least) = (f32::midpoint(xx, yy) + root, (f32::midpoint(xx, yy) - root).max(1e-3));
    Ok((n / (side * side) as f32, (2.0 * xy).atan2(xx - yy).to_degrees() / 2.0, (most / least).sqrt()))
}

#[allow(clippy::cast_precision_loss)] // a frame count
fn draw(app: &mut App, db: &RecordDb, data: &InventoryData, rules: &PictureRules, item: &RecordId, side: u32) -> Result<Drawn, String> {
    let info = carry_info(db, data, item);
    let model = info.model.clone().ok_or("no model")?;
    let choice = rules.choose(&PictureSubject::of(&info));
    let picture = sf_item_pictures_bevy::picture(model.into(), &choice, None, 0, UVec2::splat(side));
    // Items that share a model share its picture: each is drawn again here.
    app.world_mut().resource_mut::<Pictures>().redraw();
    app.insert_resource(Asked(Some(picture.clone()), None));
    let (mut frames, mut cpu) = (0, Duration::ZERO);
    loop {
        match app.world_mut().resource_mut::<Pictures>().ask(&picture, 0) {
            PictureState::Failed => return Err("the studio gave none (its line is above)".to_owned()),
            PictureState::Ready(_) => break,
            PictureState::Waiting => {}
        }
        let start = Instant::now();
        app.update();
        cpu += start.elapsed();
        frames += 1;
        std::thread::sleep(Duration::from_millis(1));
    }
    let pixels = app.world_mut().resource_mut::<Asked>().1.take().ok_or("no pixels")?;
    let (share, turn, long) = measure(&pixels, side as usize)?;
    let gpu_ms = app
        .world()
        .resource::<DiagnosticsStore>()
        .iter()
        .filter(|d| d.path().as_str().ends_with("elapsed_gpu"))
        .filter_map(bevy::diagnostic::Diagnostic::value)
        .sum();
    Ok(Drawn { frames, cpu_ms: cpu.as_secs_f64() * 1000.0 / f64::from(frames.max(1)), gpu_ms, share, turn, long })
}

/// Draws `items` and prints one line each; returns the failures.
fn report(title: &str, items: &[(String, RecordId)], side: u32) -> Vec<String> {
    let vanilla = mw_testkit::vanilla().expect("the install's records");
    let mut db = mw_testkit::fresh_records().expect("records");
    shipped_rows(&mut db);
    let (data, rules) = (InventoryData::from_db(&db), PictureRules::from_db(&db));
    let mut app = app(vanilla.vfs.clone());
    let mut failures = Vec::new();
    let (mut frames, mut cpu, mut gpu) = (Vec::new(), Vec::new(), Vec::new());
    println!("{title}: {} items, {side} px", items.len());
    for (category, item) in items {
        match draw(&mut app, &db, &data, &rules, item, side) {
            Ok(d) => {
                println!(
                    "  {category:<11} {:<28} {:>3} frames, {:>3.0}% filled, long axis {:>4.0} deg, {:>4.1} x longer, {:.2} ms a frame, gpu {:.2} ms",
                    item.as_str(), d.frames, d.share * 100.0, d.turn, d.long, d.cpu_ms, d.gpu_ms
                );
                frames.push(f64::from(d.frames));
                cpu.push(d.cpu_ms);
                gpu.push(d.gpu_ms);
            }
            Err(why) => failures.push(format!("{category} {}: {why}", item.as_str())),
        }
    }
    for (what, list) in [("frames", &mut frames), ("cpu ms a frame (whole app)", &mut cpu), ("gpu ms of the last frame", &mut gpu)] {
        list.sort_by(f64::total_cmp);
        if let (Some(middle), Some(most)) = (list.get(list.len() / 2), list.last()) {
            println!("{title}: {what}: median {middle:.2}, most {most:.2}");
        }
    }
    println!("{title}: {} of {} failed", failures.len(), items.len());
    for failure in &failures {
        println!("  FAILED {failure}");
    }
    failures
}

/// The ids of the pack of the `level-inventory` scene, from its file.
fn pack() -> Vec<String> {
    let text = include_str!("../../../../base/levels/inventory.ron");
    let rows = text.split_once("player_items: [").expect("a pack").1;
    let rows = rows.split_once("\n    ]").expect("its end").0;
    rows.lines().filter_map(|l| l.trim().strip_prefix("(\"")?.split_once('"').map(|(id, _)| id.to_owned())).collect()
}

#[test]
#[ignore = "needs a GPU adapter and the installed game"]
fn every_item_of_the_test_pack_has_a_picture() {
    let Some(db) = mw_testkit::fresh_records() else { return };
    let items: Vec<(String, RecordId)> = pack()
        .iter()
        .map(|id| RecordId::new(id))
        .map(|id| (crate::inventory_ui::item_info(&db, &id).category.as_str().to_owned(), id))
        .collect();
    assert!(items.len() > 10, "the pack was read");
    assert_eq!(report("pack, cell", &items, CELL), Vec::<String>::new());
    assert_eq!(report("pack, large", &items, LARGE), Vec::<String>::new());
}

/// About 100 items spread over every category, for the models the pack does not have.
#[test]
#[ignore = "needs a GPU adapter and the installed game"]
fn items_of_every_category_have_a_picture() {
    use tes3::esp::{Alchemy, Apparatus, Armor, Book, Clothing, Ingredient, Light, Lockpick, MiscItem, Probe, RepairItem, Weapon};
    let Some(db) = mw_testkit::fresh_records() else { return };
    let mut all: BTreeMap<String, Vec<RecordId>> = BTreeMap::new();
    macro_rules! each {
        ($($ty:ty),*) => { $(for (id, _) in db.iter::<$ty>() {
            // A light of the world that cannot be carried is no item.
            if db.get::<Light>(id).is_some_and(|l| !l.data.flags.contains(tes3::esp::LightFlags::CAN_CARRY)) {
                continue;
            }
            let info = crate::inventory_ui::item_info(&db, id);
            all.entry(info.category.as_str().to_owned()).or_default().push(id.clone());
        })* };
    }
    each!(Weapon, Armor, Clothing, Alchemy, Ingredient, Book, MiscItem, Apparatus, Lockpick, Probe, RepairItem, Light);
    let mut items = Vec::new();
    for (category, mut ids) in all {
        ids.sort();
        // Weapons, armour and clothes have the most shapes.
        let want = if matches!(category.as_str(), "weapon" | "armor" | "clothing" | "misc") { 16 } else { 6 };
        let step = ids.len().div_ceil(want).max(1);
        items.extend(ids.into_iter().step_by(step).map(|id| (category.clone(), id)));
    }
    report("spread", &items, CELL);
}
