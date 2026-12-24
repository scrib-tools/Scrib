//! What lies behind the main menu (menus.md "### 2. Backdrop and title"): the `ui.backdrop` records of the game and its
//! mods (`base/records/backdrops.ron`), chosen by `sf_ui::pick_backdrop` under the player's `ui.backdrop.mode`.
//!
//! - **Real sizes, off the frame.** An IO task reads each candidate's header ([`look_at`]). Until it answers, and when no
//!   candidate is chosen, the layer is empty and the background the theme draws shows (`theme.css` `.sf-main-menu`).
//! - **The layer** is a clipping child of the menu's root behind its parts (`ZIndex(-1)`). It goes with the root and on
//!   leaving the front end, which stops a video's decode thread. The media inside it is sized by [`fit`]: filling the
//!   window, or whole over the drawn background; hidden until its size is known (no white flash).
//! - **A video** is read on an IO task too, then plays looped through `sf_video_bevy::VideoPlayer`.
//! - **Falling through.** A candidate that cannot be read, decoded or loaded is marked and the choice made again.
//! - **The classic look** (`ui.main_menu.look`) has no option: the first of the records marked `first_found` that is there,
//!   whatever its size, filling the window in its own shape.
//! - **Live:** the option, the limits (`ui.backdrop.*`) and, in a dev build, a saved record file apply while the menu is open.

use std::collections::BTreeMap;
use std::sync::Arc;

use bevy::prelude::*;
use bevy::tasks::{IoTaskPool, Task, futures::check_ready};
use mw_boot_bevy::hot_reload::LiveRecords;
use sf_app_bevy::AppPhase;
use sf_app_bevy::bevy_state::prelude::DespawnOnExit;
use sf_records::RecordDb;
use sf_tunables_bevy::TunablesAppExt;
use sf_ui::{BackdropDef, BackdropFile, BackdropKind, BackdropMode, MainMenuLook, backdrop, backdrops, cover_size, fit_backdrop, pick_backdrop, picture_size, shown_aspect};
use sf_vfs::{Vfs, VfsPath};
use sf_video_bevy::{VideoDecoderRegistry, VideoFinished, VideoPlayer, VideoSystems, sf_video::VideoDecoders};

use crate::main_menu::{Look, MenuMovies};

#[cfg(test)]
#[path = "menu_backdrop_tests.rs"]
mod tests;

/// The candidates, first to last, and the files the install names itself (`BackdropDef::named`).
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct MenuBackdrops {
    rows: Vec<BackdropDef>,
    named: BTreeMap<String, String>,
}

impl MenuBackdrops {
    /// From the loaded records and `Morrowind.ini`'s `[Movies]`: `Options Menu` stands for the records' `options_menu`.
    #[must_use]
    pub fn new(db: Option<&RecordDb>, movies: &MenuMovies) -> Self {
        let named: BTreeMap<_, _> = movies.options_menu.iter().map(|file| ("options_menu".to_owned(), format!("video/{file}"))).collect();
        Self { rows: db.map(|db| backdrops(db, &named)).unwrap_or_default(), named }
    }
}

/// The player's option and the limits, bound to `ui.backdrop.*`.
#[derive(Resource, Clone, Copy, Debug)]
struct Limits {
    mode: BackdropMode,
    sharp_px: u32,
    cover_from: f32,
    shape_tolerance: f32,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            mode: BackdropMode::from_id(backdrop::MODE.default_value()),
            sharp_px: px(backdrop::SHARP_PX.default_value()),
            cover_from: backdrop::COVER_FROM.default_value(),
            shape_tolerance: backdrop::SHAPE_TOLERANCE.default_value(),
        }
    }
}

fn px(width: i64) -> u32 {
    u32::try_from(width).unwrap_or(0)
}

/// With the main menu (`main_menu::add`). The candidates may be inserted before.
pub(crate) fn add(app: &mut App) {
    app.init_resource::<MenuBackdrops>().init_resource::<Limits>().add_message::<VideoFinished>();
    let _ = app.add_tunable(&backdrop::MODE).bind_resource(|l: &mut Limits, v| l.mode = BackdropMode::from_id(v));
    let _ = app.add_tunable(&backdrop::SHARP_PX).bind_resource(|l: &mut Limits, v| l.sharp_px = px(v));
    let _ = app.add_tunable(&backdrop::COVER_FROM).bind_resource(|l: &mut Limits, v| l.cover_from = v);
    let _ = app.add_tunable(&backdrop::SHAPE_TOLERANCE).bind_resource(|l: &mut Limits, v| l.shape_tolerance = v);
    // Nothing of it runs in play: records that change meanwhile still count as changed when the menu is back.
    app.add_systems(Update, (live_rows, look, drop_failed, play, choose).chain().run_if(any_with_component::<MenuBackdrop>).after(VideoSystems))
        .add_systems(PostUpdate, fit.run_if(any_with_component::<BackdropMedia>).before(bevy::ui::UiSystems::Prepare));
}

/// The layer under the menu's root, and what is known of the candidates.
#[derive(Component, Default)]
pub(crate) struct MenuBackdrop {
    /// One per candidate; empty: not asked yet.
    files: Vec<BackdropFile>,
    asked: Option<Task<Vec<BackdropFile>>>,
    /// The candidate that shows and its node.
    shown: Option<(usize, Entity)>,
}

/// The video or picture in the layer: the candidate it is of.
#[derive(Component, Debug)]
pub(crate) struct BackdropMedia {
    row: usize,
}

/// A video's bytes on their way.
#[derive(Component)]
struct ReadingVideo(Task<Result<Vec<u8>, String>>);

/// The empty layer under the menu's `root`.
pub(crate) fn spawn(commands: &mut Commands, root: Entity) {
    commands.spawn((
        Name::new("main menu backdrop"),
        MenuBackdrop::default(),
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(0.0),
            top: Val::Px(0.0),
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            overflow: Overflow::clip(),
            ..default()
        },
        // Behind the framework's parts (siblings), whatever their spawn order.
        ZIndex(-1),
        DespawnOnExit(AppPhase::Frontend),
        ChildOf(root),
    ));
}

/// The rows again after a saved record file (dev builds).
fn live_rows(live: Option<Res<LiveRecords>>, mut backdrops_now: ResMut<MenuBackdrops>) {
    let Some(live) = live.filter(DetectChanges::is_changed) else { return };
    let rows = backdrops(&live.0, &backdrops_now.named);
    if rows != backdrops_now.rows {
        backdrops_now.rows = rows;
    }
}

/// The media's size from its header.
fn look_at(row: &BackdropDef, vfs: &Vfs, decoders: Option<&VideoDecoders>) -> BackdropFile {
    let Some(path) = VfsPath::new(&row.path).ok().filter(|p| vfs.contains(p)) else { return BackdropFile::Unusable };
    let size = vfs.open(&path).map_err(|e| e.to_string()).and_then(|file| match row.kind {
        BackdropKind::Picture => picture_size(file),
        BackdropKind::Video => {
            let video = decoders.ok_or("no video player")?.probe_and_open(Box::new(file)).map_err(|e| e.to_string())?;
            Ok((video.info().width, video.info().height))
        }
    });
    match size {
        Ok((width, height)) if width > 0 && height > 0 => BackdropFile::Size(width, height),
        Ok(_) => BackdropFile::Unusable,
        Err(e) => {
            warn!("main menu: backdrop {}: {e}", row.path);
            BackdropFile::Unusable
        }
    }
}

/// Asks for the candidates' sizes when the menu opens and when the records change; takes the answer.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn look(
    mut commands: Commands,
    rows: Res<MenuBackdrops>,
    vfs: Option<Res<mw_assets::SharedVfs>>,
    decoders: Option<Res<VideoDecoderRegistry>>,
    mut layers: Query<&mut MenuBackdrop>,
) {
    let Some(vfs) = vfs else { return };
    for mut layer in &mut layers {
        if layer.is_added() || rows.is_changed() {
            if let Some((_, media)) = layer.shown.take() {
                commands.entity(media).despawn();
            }
            let (rows, vfs, decoders) = (rows.rows.clone(), vfs.0.clone(), decoders.as_ref().map(|d| Arc::clone(&d.0)));
            layer.files.clear();
            layer.asked = Some(IoTaskPool::get().spawn(async move { rows.iter().map(|row| look_at(row, &vfs, decoders.as_deref())).collect() }));
        }
        if let Some(files) = layer.asked.as_mut().and_then(check_ready) {
            layer.files = files;
            layer.asked = None;
        }
    }
}

/// Marks the candidate whose video stopped (a looped player finishes only on an error) or whose picture did not load.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn drop_failed(
    mut finished: MessageReader<VideoFinished>,
    media: Query<(Entity, &BackdropMedia, &ImageNode, &ChildOf)>,
    mut layers: Query<&mut MenuBackdrop>,
    assets: Res<AssetServer>,
) {
    let stopped: Vec<Entity> = finished.read().map(|done| done.entity).collect();
    for (entity, of, image, parent) in &media {
        let unloaded = assets.load_state(&image.image).is_failed();
        if (unloaded || stopped.contains(&entity)) && let Ok(mut layer) = layers.get_mut(parent.parent()) {
            mark_failed(&mut layer, of.row);
        }
    }
}

fn mark_failed(layer: &mut MenuBackdrop, row: usize) {
    warn!("main menu: backdrop candidate {row} does not play or load; trying the next");
    if let Some(file) = layer.files.get_mut(row) {
        *file = BackdropFile::Unusable;
    }
}

/// Plays the video whose bytes arrived.
fn play(mut commands: Commands, mut reading: Query<(Entity, &mut ReadingVideo, &BackdropMedia, &ChildOf)>, mut layers: Query<&mut MenuBackdrop>) {
    for (entity, mut task, of, parent) in &mut reading {
        match check_ready(&mut task.0) {
            Some(Ok(bytes)) => _ = commands.entity(entity).remove::<ReadingVideo>().insert(VideoPlayer::new(bytes, true)),
            Some(Err(e)) => {
                warn!("main menu: backdrop video: {e}");
                commands.entity(entity).remove::<ReadingVideo>();
                if let Ok(mut layer) = layers.get_mut(parent.parent()) {
                    mark_failed(&mut layer, of.row);
                }
            }
            None => {}
        }
    }
}

/// Shows the candidate the option and the sizes choose, or none.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn choose(
    mut commands: Commands,
    (limits, look): (Res<Limits>, Res<Look>),
    rows: Res<MenuBackdrops>,
    vfs: Option<Res<mw_assets::SharedVfs>>,
    assets: Res<AssetServer>,
    mut layers: Query<(Entity, &mut MenuBackdrop)>,
) {
    let Some(vfs) = vfs else { return };
    for (entity, mut layer) in &mut layers {
        let mode = if look.0 == MainMenuLook::Classic { BackdropMode::FirstFound } else { limits.mode };
        let want = pick_backdrop(mode, &rows.rows, &layer.files, limits.sharp_px);
        if want == layer.shown.map(|(row, _)| row) {
            continue;
        }
        if let Some((_, old)) = layer.shown.take() {
            commands.entity(old).despawn();
        }
        let Some(row) = want else {
            info!("main menu: the drawn background");
            continue;
        };
        let BackdropDef { kind, path, .. } = &rows.rows[row];
        info!("main menu: backdrop {path} {:?}", layer.files[row]);
        let mut media = commands.spawn((
            BackdropMedia { row },
            Node { position_type: PositionType::Absolute, ..default() },
            ImageNode::default(),
            Visibility::Hidden,
            ChildOf(entity),
        ));
        match kind {
            BackdropKind::Picture => _ = media.insert(ImageNode::new(assets.load(path.clone()))),
            BackdropKind::Video => {
                let (vfs, path) = (vfs.0.clone(), path.clone());
                let read = async move { VfsPath::new(&path).map_err(|e| e.to_string()).and_then(|p| vfs.read(&p).map_err(|e| e.to_string())) };
                media.insert(ReadingVideo(IoTaskPool::get().spawn(read)));
            }
        }
        layer.shown = Some((row, media.id()));
    }
}

/// The media node's parts [`fit`] reads and writes.
type MediaParts = (&'static BackdropMedia, &'static ChildOf, &'static mut Node, &'static mut Visibility, &'static ImageNode, Option<&'static VideoPlayer>);

/// Sizes the media in percent of its layer, centred (the layer clips the rest). Hidden until its size is known (a video
/// once open, a picture once loaded).
#[allow(clippy::needless_pass_by_value)] // system parameters
fn fit(images: Res<Assets<Image>>, (limits, look): (Res<Limits>, Res<Look>), rows: Res<MenuBackdrops>, layers: Query<&ComputedNode, With<MenuBackdrop>>, mut media: Query<MediaParts, Without<ReadingVideo>>) {
    for (of, parent, mut node, mut visibility, image, video) in &mut media {
        let open = video.is_none_or(|v| v.image().is_some());
        let size = open.then(|| images.get(&image.image)).flatten().map(Image::size_f32);
        let container = layers.get(parent.parent()).map(ComputedNode::size).unwrap_or_default();
        let shown = match (size, rows.rows.get(of.row)) {
            (Some(size), Some(row)) if container.min_element() > 0.0 && size.min_element() > 0.0 => {
                let (w, h) = match look.0 {
                    MainMenuLook::Classic => cover_size(container.into(), size.into()),
                    MainMenuLook::Modern => fit_backdrop(container.into(), shown_aspect(row, size.into(), limits.shape_tolerance), limits.cover_from),
                };
                let (w, h) = (w / container.x * 100.0, h / container.y * 100.0);
                let fit = (Val::Percent(w), Val::Percent(h), Val::Percent((100.0 - w) / 2.0), Val::Percent((100.0 - h) / 2.0));
                if (node.width, node.height, node.left, node.top) != fit {
                    (node.width, node.height, node.left, node.top) = fit;
                }
                Visibility::Inherited
            }
            _ => Visibility::Hidden,
        };
        visibility.set_if_neq(shown);
    }
}
