//! The loading screen while the world builds (menus.md §3 "Intro videos and loading screen"): [`LoadingScreen`] over the whole
//! window from entering [`AppPhase::Loading`] to leaving it (`DespawnOnExit`).
//!
//! - **Picture**: a random image of the folder the game names ([`LoadingPictures`]), recursive, whichever mod's file wins. One
//!   pick per `Loading` entry ([`pick_picture`], a pure function of the path list and a seed). None: the plain opaque screen.
//! - **Progress**: the streaming burst's work left. `sf_world_bevy` exposes the pending
//!   requests (`Scheduler::requests`), not a resident/requested pair, so the bar is
//!   `1 - pending / peak pending` over the active worldspace's loads to `Near` or closer (the
//!   loads the burst waits for, `Scheduler::update`), never moving backwards; unknown
//!   (an animated sweep) until the first such request appears (the directory still loading, a
//!   save's load still placing the player). A game that does not stream shows the reveal's own progress
//!   ([`RevealGate::progress`]).
//! - **Hint**: while the first load compiles the known pipelines behind this screen
//!   ([`RevealGate::precompiling`], pipeline-warmup.md W7), Fluent `loading-shaders`
//!   with the count left; empty otherwise.
//! - **Silence**: every bus is held down while the screen covers the world, and comes back with it.
//! - **Over the black**: a save's load is held by the fade between places, whose black lies over every other UI; while this
//!   screen stands it lies under it.
//!
//! Who ends `Loading`: a game that streams does (its start area); one that does not says [`ends_when_drawn`].

use std::sync::Arc;

use bevy_app::{App, Plugin, Update};
use bevy_asset::AssetServer;
use bevy_ecs::prelude::*;
use bevy_log::{info, warn};
use sf_app_bevy::AppPhase;
use sf_app_bevy::bevy_state::prelude::{DespawnOnExit, NextState, OnEnter, in_state};
use sf_audio_bevy::sf_audio::{Bus, DuckRule, DuckTrigger, FADE_S};
use sf_audio_bevy::{AudioDucking, AudioSystems};
use sf_ui_bevy::UiLocalizer;
use sf_ui_screens::{LoadingModel, LoadingScreen, ScreenSystems, loading_z};
use sf_vfs::Vfs;
use sf_world::{Level, RequestKind};
use sf_world_bevy::{ActiveWorldspace, FADE_Z, FadeTransition, RevealAsk, RevealCheck, RevealGate, Streaming, StreamingSystems};

/// Image extensions the asset server decodes for a picture.
const IMAGE_EXTENSIONS: [&str; 4] = ["tga", "dds", "bmp", "png"];

/// Where the loading screens' pictures are. The asset server's default source has to read the same files, or [`Self::from_source`].
#[derive(Resource, Clone)]
pub struct LoadingPictures {
    vfs: Arc<Vfs>,
    folder: String,
    source: Option<&'static str>,
}

impl LoadingPictures {
    /// The images under `folder`, at any depth.
    #[must_use]
    pub fn new(vfs: Arc<Vfs>, folder: &str) -> Self {
        Self { vfs, folder: format!("{}/", folder.trim_end_matches('/').to_ascii_lowercase()), source: None }
    }

    /// The asset source that reads the same files, when it is not the default one.
    #[must_use]
    pub fn from_source(self, source: &'static str) -> Self {
        Self { source: Some(source), ..self }
    }

    /// The asset path of one of them.
    fn pick(&self, seed: u64) -> Option<String> {
        let path = pick_picture(self.vfs.paths().map(sf_vfs::VfsPath::as_str), &self.folder, seed)?;
        Some(self.source.map_or_else(|| path.clone(), |source| format!("{source}://{path}")))
    }
}

/// Shows the loading screen (module docs). Needs the phases (`AppPhasePlugin`) and the engine's screens.
pub struct LoadingScreenPlugin;

impl Plugin for LoadingScreenPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(AppPhase::Loading), open_loading_screen)
            .add_systems(Update, (feed_progress.run_if(in_state(AppPhase::Loading)).before(ScreenSystems::Sync), hush.before(AudioSystems), black_under.before(StreamingSystems::Transition)));
    }
}

/// For a world that is whole from the start: `Loading` ends in `then` once what the camera sees can be drawn
/// ([`RevealCheck`], capped by [`RevealGate::max_secs`]); at once in an app that draws nothing.
pub fn ends_when_drawn(app: &mut App, then: AppPhase) {
    let end = move |active: Option<Res<ActiveWorldspace>>, mut reveal: RevealCheck, mut next: ResMut<NextState<AppPhase>>| {
        if !matches!(*next, NextState::Unchanged) {
            return;
        }
        let place = active.as_deref().and_then(|a| a.0.as_ref()).map_or("", |w| w.as_str());
        let ask = RevealAsk { kind: "loading", place, focus: None, cells: true, gated: false, give_up: false, precompile: true };
        if reveal.step(ask).open {
            next.set(then);
        }
    };
    app.add_systems(Update, end.run_if(in_state(AppPhase::Loading)));
}

/// The fade's black under the loading screen while it stands, over everything again in the frame it goes (BG-536).
fn black_under(screens: Query<(), With<LoadingScreen>>, fade: Option<ResMut<FadeTransition>>) {
    let Some(mut fade) = fade else { return };
    let z = if screens.is_empty() { FADE_Z } else { loading_z() - 1 };
    if fade.z != z {
        fade.z = z;
    }
}

/// The mixer hold that is on while the loading screen covers the world.
const LOADING_HOLD: &str = "loading";

/// How far the hold lowers everything: nothing audible is left.
// tunables: const (silence, not a level to tune)
pub const SILENT_DB: f32 = 100.0;

/// Nothing sounds behind the loading screen (BG-298: the weather's loops and the music run on real time, so the paused
/// world did not stop them): silent at once, then everything fades in with the world over the audio's own fade.
fn hush(screens: Query<(), With<LoadingScreen>>, ducking: Option<ResMut<AudioDucking>>) {
    let Some(mut ducking) = ducking else { return };
    let loading = !screens.is_empty();
    if ducking.0.is_held(LOADING_HOLD) == loading {
        return;
    }
    let trigger = DuckTrigger::Hold(LOADING_HOLD.to_owned());
    if !ducking.0.rules().iter().any(|r| r.trigger == trigger) {
        ducking.0.add_rule(DuckRule { trigger, target: Bus::Master, depth_db: SILENT_DB, attack_s: 0.0, release_s: FADE_S });
    }
    ducking.0.set_hold(LOADING_HOLD, loading);
}

/// splitmix64: one well-mixed draw from `seed` (no RNG crate for one pick per load).
fn mix(seed: u64) -> u64 {
    let mut z = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// One image under `folder` (small letters, ends in `/`; any depth, any case) from `paths`, chosen by `seed`; none when
/// there is no such image. The candidates are sorted and deduplicated first, so the pick
/// depends only on the set of paths and the seed.
pub fn pick_picture<'a>(paths: impl IntoIterator<Item = &'a str>, folder: &str, seed: u64) -> Option<String> {
    let mut candidates: Vec<String> = paths
        .into_iter()
        .map(|p| p.replace('\\', "/").to_ascii_lowercase())
        .filter(|p| {
            p.strip_prefix(folder).is_some_and(|rest| {
                !rest.is_empty()
                    && rest.rsplit_once('.').is_some_and(|(name, ext)| {
                        !name.is_empty() && !name.ends_with('/') && IMAGE_EXTENSIONS.contains(&ext)
                    })
            })
        })
        .collect();
    candidates.sort();
    candidates.dedup();
    if candidates.is_empty() {
        return None;
    }
    let len = u64::try_from(candidates.len()).unwrap_or(u64::MAX);
    let index = usize::try_from(mix(seed) % len).unwrap_or(0);
    Some(candidates.swap_remove(index))
}

/// A fresh seed per `Loading` entry: the clock, mixed with a per-run counter.
fn seed(counter: &mut u64) -> u64 {
    *counter = counter.wrapping_add(1);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs().wrapping_mul(1_000_000_000).wrapping_add(u64::from(d.subsec_nanos())));
    nanos ^ mix(*counter)
}

/// The peak count of pending start-area loads this `Loading` has seen (on the screen's root).
#[derive(Component, Debug, Default)]
struct LoadingPeak(usize);

#[allow(clippy::needless_pass_by_value)] // system parameters
fn open_loading_screen(
    mut commands: Commands,
    pictures: Option<Res<LoadingPictures>>,
    assets: Option<Res<AssetServer>>,
    mut counter: Local<u64>,
) {
    let picture = pictures.as_deref().and_then(|p| p.pick(seed(&mut counter)));
    let image = match (picture, assets.as_deref()) {
        (Some(path), Some(assets)) => {
            info!("loading screen: picture {path}");
            Some(assets.load(path))
        }
        (Some(path), None) => {
            warn!("loading screen: no asset server for picture {path}");
            None
        }
        (None, _) => None,
    };
    commands.spawn((
        Name::new("loading screen"),
        LoadingScreen::new(LoadingModel { image, progress: None, hint: String::new() }),
        LoadingPeak::default(),
        DespawnOnExit(AppPhase::Loading),
    ));
}

/// The bar's fraction from the pending count and its peak (see the module docs); `was`: the
/// last fraction shown (the bar never moves backwards).
fn fraction(pending: usize, peak: usize, was: Option<f32>) -> Option<f32> {
    if peak == 0 {
        return was;
    }
    #[allow(clippy::cast_precision_loss)] // cell counts, far below 2^24
    let now = 1.0 - pending as f32 / peak as f32;
    Some(was.map_or(now, |w| w.max(now)))
}

/// The hint while pipelines precompile: `loading-shaders` with `left` (W7); empty when none are
/// left or the message is missing.
#[must_use]
pub fn shaders_hint(localizer: Option<&UiLocalizer>, left: Option<usize>) -> String {
    match (left, localizer.and_then(|l| l.0.template("loading-shaders", &["count"]))) {
        (Some(n), Some(t)) if n > 0 => t.replace("{count}", &n.to_string()),
        _ => String::new(),
    }
}

#[allow(clippy::needless_pass_by_value)] // system parameters
fn feed_progress(
    streaming: Option<Res<Streaming>>,
    active: Option<Res<ActiveWorldspace>>,
    gate: Option<Res<RevealGate>>,
    localizer: Option<Res<UiLocalizer>>,
    mut screens: Query<(&mut LoadingScreen, &mut LoadingPeak)>,
) {
    // Written only while precompiling (W7), so another hint is never clobbered.
    let left = gate.as_deref().and_then(RevealGate::precompiling);
    if left.is_some() {
        let hint = shaders_hint(localizer.as_deref(), left);
        for (mut screen, _) in &mut screens {
            if screen.model.hint != hint {
                screen.model.hint.clone_from(&hint);
            }
        }
    }
    let Some(streaming) = streaming else {
        // Nothing streams: what the reveal still waits for is all there is to wait for.
        let Some(progress) = gate.as_deref().and_then(RevealGate::progress) else { return };
        for (mut screen, _) in &mut screens {
            if screen.model.progress != Some(progress) {
                screen.model.progress = Some(progress);
            }
        }
        return;
    };
    let active = active.as_deref().and_then(|a| a.0.as_ref());
    let pending = streaming
        .scheduler()
        .requests()
        .filter(|r| r.kind == RequestKind::Load && r.target >= Level::Near && active.is_none_or(|a| *a == r.worldspace))
        .count();
    for (mut screen, mut peak) in &mut screens {
        peak.0 = peak.0.max(pending);
        let progress = fraction(pending, peak.0, screen.model.progress);
        if screen.model.progress != progress {
            screen.model.progress = progress;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pick_keeps_only_splash_images_any_case_any_depth() {
        let paths = [
            "Splash/Splash_Boat.tga",
            "splash/sub/deep/City.DDS",
            "splash/readme.txt",
            "textures/splash/not_this.tga",
            "splashy/no.tga",
            "splash/",
            "splash/.tga",
            "meshes/x.glb",
        ];
        let mut seen = std::collections::BTreeSet::new();
        for seed in 0..64 {
            seen.insert(pick_picture(paths, "splash/", seed).expect("two candidates"));
        }
        let want: std::collections::BTreeSet<String> =
            ["splash/splash_boat.tga", "splash/sub/deep/city.dds"].into_iter().map(String::from).collect();
        assert_eq!(seen, want);
    }

    #[test]
    fn a_pick_is_a_function_of_the_set_and_seed() {
        let a = ["splash/a.tga", "splash/b.tga", "splash/c.tga"];
        let b = ["splash/c.tga", "SPLASH/A.TGA", "splash/b.tga", "splash/a.tga"];
        for seed in 0..16 {
            assert_eq!(pick_picture(a, "splash/", seed), pick_picture(b, "splash/", seed));
        }
    }

    #[test]
    fn a_pick_none_without_splash_images() {
        assert_eq!(pick_picture([], "splash/", 7), None);
        assert_eq!(pick_picture(["textures/menu.dds", "splash/notes.txt"], "splash/", 7), None);
    }

    #[test]
    fn loading_fraction_waits_for_work_and_never_goes_back() {
        assert_eq!(fraction(0, 0, None), None);
        assert_eq!(fraction(10, 10, None), Some(0.0));
        assert_eq!(fraction(5, 10, Some(0.0)), Some(0.5));
        // More work found: the peak grows, the bar holds.
        assert_eq!(fraction(15, 20, Some(0.5)), Some(0.5));
        assert_eq!(fraction(0, 20, Some(0.5)), Some(1.0));
    }
}
