//! Dev hot re-bake of animation during play (MQ21, `bevyrrowind/docs/specs/motion-quality.md`; dev
//! builds only: [`mw_boot_bevy::hot_reload::ENABLED`]).
//!
//! - **Trigger**: a [`DataChanged`] naming the clip slot manifest (`animation/sources.ron`, a VFS file:
//!   the checkout's copy in dev builds, or a mod's) or a library clip file the manifest names
//!   (`animsrc/<path>`, the library folder's own watcher in `mw_boot_bevy::hot_reload`).
//! - **Re-bake**: on a worker thread, never the frame: [`HotAnimBake::rebake`] over the snapshot after
//!   the change. The warm store re-runs only what changed (the swapped slots' clips per skeleton and the
//!   graphs that play them) and saves the profile manifest. A change arriving meanwhile re-bakes once more
//!   when it ends.
//! - **Swap**: each changed `(graph, skeleton)` loads as a new [`AnimAsset`] (on the worker too); the main
//!   thread puts it in the character cache ([`Characters::replace_animation`]) and rebinds the
//!   [`Animator`]s that played the old one ([`Animator::rebind`]): the scene stays open, a step list
//!   goes on with its next piece.
//! - **Confirmation**: one line on screen, `reloaded <n> clips` (the slot clips whose clip changed), the
//!   scene kit's toast when the level has a kit, else this module's own line in the kit's look; and
//!   a log line with the counts.
//!
//! Not swapped: the player's own slot table (`mw_player_bevy::PlayerClips`, read once at start).

use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex, PoisonError};

use bevy::prelude::*;
use mw_bake::anim::AnimLibrary;
use mw_bake::anim_hot::{HotAnimBake, HotBakeOutcome, HotBakeSetup};
use mw_boot_bevy::hot_reload::DataChanged;
use mw_graphs::sources::SourcesManifest;
use sf_anim_bevy::{AnimAsset, Animator};
use sf_character_bevy::Characters;
use sf_scenekit_bevy::{ActiveKit, KitToast, Look};
use sf_tunables_bevy::Tunables;
use sf_vfs::Vfs;

// The confirmation line's place and size: the scene kit's toast layout (`sf_scenekit_bevy`), so both
// read the same; its font, colours and time are the kit's tunables.
// tunables: const (layout: dev-only confirmation line, the scene kit toast's own layout)
const TOAST_BOTTOM_PX: f32 = 48.0;
// tunables: const (layout: as above)
const TOAST_PAD_X_PX: f32 = 10.0;
// tunables: const (layout: as above)
const TOAST_PAD_Y_PX: f32 = 4.0;
// tunables: const (layout: as above)
const TOAST_FONT_SCALE: f32 = 1.15;

/// The VFS folder of the graphs, the key-pose moves and the clip slot manifest.
const ANIMATION_DIR: &str = "animation/";

/// A finished re-bake: what it did and the new assets by `(skeleton, graph)`.
struct Swap {
    outcome: HotBakeOutcome,
    assets: Vec<((String, String), Arc<AnimAsset>)>,
    /// Graphs that re-baked but failed to load (kept on the old asset).
    errors: Vec<String>,
}

#[derive(Resource)]
struct AnimHot {
    bake: Arc<Mutex<HotAnimBake>>,
    running: Option<Mutex<Receiver<Result<Swap, String>>>>,
    /// A change that arrived while a re-bake ran: re-bake again over this snapshot when it ends.
    pending: Option<Arc<Vfs>>,
}

/// The confirmation line when the level has no scene kit: its node and when it was shown.
#[derive(Resource, Default)]
struct HotToast {
    node: Option<Entity>,
    text: String,
    at: Option<f32>,
}

/// Adds the hot re-bake (dev builds; a no-op otherwise).
pub fn add(app: &mut App, setup: HotBakeSetup, db: Arc<sf_records::RecordDb>) {
    if !mw_boot_bevy::hot_reload::ENABLED {
        return;
    }
    let bake = HotAnimBake::new(setup, Some(db));
    app.add_message::<DataChanged>()
        .insert_resource(AnimHot { bake: Arc::new(Mutex::new(bake)), running: None, pending: None })
        .init_resource::<HotToast>()
        .add_systems(Update, (start, finish, show_toast).chain());
}

/// Whether a change touches animation content: a graph, a key-pose move or the manifest ([`ANIMATION_DIR`]), or a
/// library file the manifest names (`animsrc/<file>`
/// or `animsrc/<source>/<file>`, as the library folder serves them; case-insensitive like the VFS).
#[must_use]
pub fn touches_animation(files: &[String], vfs: &Vfs) -> bool {
    if files.iter().any(|f| f.to_ascii_lowercase().starts_with(ANIMATION_DIR)) {
        return true;
    }
    let library: Vec<&str> = files.iter().filter_map(|f| f.strip_prefix(mw_bake::sources::VIRTUAL_ROOT)).collect();
    if library.is_empty() {
        return false;
    }
    let Ok(manifest) = SourcesManifest::from_vfs(vfs) else { return true };
    manifest.sources.iter().any(|(id, source)| {
        source.files.iter().any(|f| library.iter().any(|p| p.eq_ignore_ascii_case(&f.name) || p.eq_ignore_ascii_case(&format!("{id}/{}", f.name))))
    })
}

fn spawn(hot: &mut AnimHot, vfs: Arc<Vfs>) {
    let (tx, rx) = channel();
    let bake = Arc::clone(&hot.bake);
    std::thread::Builder::new()
        .name("anim hot re-bake".into())
        .spawn(move || {
            let mut bake = bake.lock().unwrap_or_else(PoisonError::into_inner);
            let result = bake.rebake(&vfs).map(|outcome| {
                let library = AnimLibrary::new(bake.store().clone(), outcome.manifest.clone());
                let mut assets = Vec::new();
                let mut errors = Vec::new();
                for (graph, skeleton) in &outcome.graphs {
                    let loaded = library.load(skeleton, graph).map_err(|e| e.to_string()).and_then(|a| AnimAsset::new(a.skeleton, a.graph, a.clips).map_err(|e| e.to_string()));
                    match loaded {
                        Ok(asset) => assets.push(((skeleton.clone(), graph.clone()), Arc::new(asset))),
                        Err(e) => errors.push(format!("{graph} on {skeleton}: {e}")),
                    }
                }
                Swap { outcome, assets, errors }
            });
            let _ = tx.send(result);
        })
        .expect("spawning the re-bake thread");
    hot.running = Some(Mutex::new(rx));
}

/// Starts a re-bake on a relevant change (or queues one behind the running one).
#[allow(clippy::needless_pass_by_value)]
fn start(mut changes: MessageReader<DataChanged>, mut hot: ResMut<AnimHot>) {
    let Some(vfs) = changes.read().filter(|c| touches_animation(&c.files, &c.vfs)).map(|c| Arc::clone(&c.vfs)).last() else { return };
    if hot.running.is_some() {
        hot.pending = Some(vfs);
    } else {
        info!("anim hot: animation content changed, re-baking");
        spawn(&mut hot, vfs);
    }
}

/// Takes a finished re-bake: swaps the assets in, confirms on screen, starts a queued one.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)]
fn finish(
    mut hot: ResMut<AnimHot>,
    characters: Option<Res<Characters>>,
    mut animators: Query<&mut Animator>,
    kit: Option<Res<ActiveKit>>,
    kit_toast: Option<ResMut<KitToast>>,
    mut toast: ResMut<HotToast>,
    real: Res<Time<Real>>,
) {
    let Some(rx) = &hot.running else { return };
    let received = rx.lock().unwrap_or_else(PoisonError::into_inner).try_recv();
    let result = match received {
        Ok(result) => result,
        Err(std::sync::mpsc::TryRecvError::Empty) => return,
        Err(std::sync::mpsc::TryRecvError::Disconnected) => Err("the re-bake thread stopped".to_owned()),
    };
    hot.running = None;
    let line = match result {
        Ok(swap) => {
            let mut rebound = 0;
            if let Some(characters) = &characters {
                for ((skeleton, graph), asset) in &swap.assets {
                    let Some(old) = characters.replace_animation(skeleton, graph, Arc::clone(asset)) else { continue };
                    for mut animator in &mut animators {
                        if Arc::ptr_eq(&animator.asset, &old) {
                            animator.rebind(Arc::clone(asset));
                            rebound += 1;
                        }
                    }
                }
            }
            let o = &swap.outcome;
            info!(
                "anim hot: re-baked in {:.1?}: {} clips retargeted ({} cached), {} graphs compiled, {} graphs swapped, {} characters rebound; slots: {}",
                o.elapsed,
                o.retargets_built,
                o.retargets_hit,
                o.graphs_built,
                swap.assets.len(),
                rebound,
                o.slots.join(", ")
            );
            for e in o.failures.iter().chain(&swap.errors) {
                warn!("anim hot: {e}");
            }
            reloaded_line(o.slots.len(), o.failures.len() + swap.errors.len())
        }
        Err(e) => {
            error!("anim hot: re-bake refused: {e}");
            format!("animation re-bake failed: {}", e.lines().next().unwrap_or_default())
        }
    };
    let now = real.elapsed_secs();
    if let (Some(_), Some(mut kit_toast)) = (kit, kit_toast) {
        kit_toast.show(line, now);
    } else {
        toast.text = line;
        toast.at = Some(now);
    }
    if let Some(vfs) = hot.pending.take() {
        spawn(&mut hot, vfs);
    }
}

/// `reloaded 3 clips` (with the failures, when any).
#[must_use]
pub fn reloaded_line(clips: usize, failures: usize) -> String {
    let clips = if clips == 1 { "reloaded 1 clip".to_owned() } else { format!("reloaded {clips} clips") };
    if failures == 0 { clips } else { format!("{clips}, {failures} failed (see the log)") }
}

/// The confirmation line (no scene kit): bottom centre in the kit's look, for the kit's toast time.
#[allow(clippy::needless_pass_by_value)]
fn show_toast(mut commands: Commands, mut toast: ResMut<HotToast>, real: Res<Time<Real>>, tunables: Option<Res<Tunables>>, mut nodes: Query<(&mut Text, &mut Node)>) {
    let Some(at) = toast.at else { return };
    let seconds = tunables
        .as_deref()
        .and_then(|t| t.id_of(&sf_scenekit_bevy::sf_scenekit::TOAST_S).ok().map(|id| t.read(id)))
        .unwrap_or_else(|| sf_scenekit_bevy::sf_scenekit::TOAST_S.default_value());
    let showing = real.elapsed_secs() - at < seconds;
    let Some(node) = toast.node else {
        let look = Look::from_tunables(tunables.as_deref());
        let node = commands
            .spawn((
                Text::new(""),
                TextFont::from_font_size(look.font * TOAST_FONT_SCALE),
                TextColor(look.text),
                BackgroundColor(look.bg),
                Node { padding: UiRect::axes(Val::Px(TOAST_PAD_X_PX), Val::Px(TOAST_PAD_Y_PX)), display: Display::None, ..Node::default() },
            ))
            .id();
        commands
            .spawn(Node {
                position_type: PositionType::Absolute,
                bottom: Val::Px(TOAST_BOTTOM_PX),
                left: Val::Px(0.0),
                right: Val::Px(0.0),
                justify_content: JustifyContent::Center,
                ..Node::default()
            })
            .add_child(node);
        toast.node = Some(node);
        return;
    };
    if let Ok((mut text, mut style)) = nodes.get_mut(node) {
        if showing && text.0 != toast.text {
            text.0.clone_from(&toast.text);
        }
        style.display = if showing { Display::Flex } else { Display::None };
    }
    if !showing {
        toast.at = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The manifest and the library files it names trigger a re-bake; other data and unnamed library
    /// files don't. Paths compare without case (the VFS lower-cases them).
    #[test]
    fn the_manifest_and_its_library_files_trigger_a_rebake() {
        let vfs = Vfs::builder().mount(mw_graphs::builtin_source()).build();
        let files = |f: &[&str]| f.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        assert!(touches_animation(&files(&[mw_graphs::sources::SOURCES_PATH]), &vfs));
        assert!(touches_animation(&files(&[&mw_graphs::poses::pose_path("made_up")]), &vfs));
        for graph in mw_graphs::Template::ALL.map(mw_graphs::Template::path) {
            assert!(touches_animation(&files(&[graph]), &vfs), "{graph}");
        }
        assert!(!touches_animation(&files(&["ai/lamp_rounds.ron"]), &vfs));
        let (id, source) = SourcesManifest::builtin().sources.iter().find(|(id, _)| *id == "generated").unwrap();
        let named = format!("animsrc/{id}/{}", source.files[0].name.to_ascii_lowercase());
        assert!(touches_animation(&files(&[&named]), &vfs), "{named}");
        assert!(touches_animation(&files(&["animsrc/UAL2_RM.glb"]), &vfs), "a file straight in the folder");
        assert!(!touches_animation(&files(&["animsrc/generated/loco9/never.bvh"]), &vfs));
        assert_eq!(reloaded_line(3, 0), "reloaded 3 clips");
        assert_eq!(reloaded_line(1, 0), "reloaded 1 clip");
        assert_eq!(reloaded_line(0, 2), "reloaded 0 clips, 2 failed (see the log)");
    }
}
