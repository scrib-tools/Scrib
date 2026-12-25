//! The loading screen while the world builds (menus.md §3 "Intro videos and loading screen",
//! ui-adapter.md "Menus and front end", **Loading screen**): the framework's
//! [`LoadingScreen`] over the whole window from entering [`AppPhase::Loading`] to leaving it
//! (`DespawnOnExit`), on a release start only (dev runs go straight to the world).
//!
//! - **Splash**: a random image under `splash/`, recursive, loose over BSA (the VFS's winner),
//!   as `OpenMW`'s `loadingscreen.cpp` picks one per load (the behaviour, no code). One pick per `Loading`
//!   entry ([`pick_splash`], a pure function of the path list and a seed), loaded through the
//!   asset server as the main menu's backdrop image is. No splash: the plain opaque screen.
//! - **Progress**: the streaming burst's work left. `sf_world_bevy` exposes the pending
//!   requests (`Scheduler::requests`), not a resident/requested pair, so the bar is
//!   `1 - pending / peak pending` over the active worldspace's loads to `Near` or closer (the
//!   loads the burst waits for, `Scheduler::update`), never moving backwards; unknown
//!   (an animated sweep) until the first such request appears (the directory still loading, a
//!   save's load still placing the player).
//! - **Hint**: while the first load compiles the known pipelines behind this screen
//!   (`sf_world_bevy::RevealGate::precompiling`, pipeline-warmup.md W7), Fluent `loading-shaders`
//!   with the count left; else `loading` or, on a journey, `loading-place` (a later slice adds tips as Fluent keys).
//! - **On a journey** (a trip, a door, a load in the running game): once the black between two places has stood for
//!   `stream.fade.words_after_s`, the same screen comes over it with the name of the place, in every kind of run, and goes with
//!   the hold ([`tell_journey`]). The world's sound goes on behind it.
//! - **Over the black**: a save's load is held by the fade between places, whose black lies over every other UI; while this
//!   screen stands it lies under it ([`black_under`], BG-536). The screen goes with the end of that hold (`phase::loading_done`),
//!   and the world then comes out of the black.

use bevy::prelude::*;
use sf_app_bevy::AppPhase;
use sf_audio_bevy::sf_audio::{Bus, DuckRule, DuckTrigger, FADE_S};
use sf_audio_bevy::{AudioDucking, AudioSystems};
use sf_app_bevy::bevy_state::prelude::{DespawnOnExit, OnEnter, in_state};
use sf_ui_screens::{LoadingModel, LoadingScreen, ScreenSystems, loading_z};
use sf_world::{Level, RequestKind};
use sf_ui_bevy::UiLocalizer;
use mw_rpg_bevy::inventory::ItemRecords;
use sf_world_bevy::{ActiveWorldspace, FADE_Z, FadeTransition, RevealGate, Streaming, StreamingSystems};

/// Image extensions the asset server decodes for a splash.
const IMAGE_EXTENSIONS: [&str; 4] = ["tga", "dds", "bmp", "png"];

/// The loading screens' folder (VFS paths are lowercase; compared case-insensitively anyway).
const SPLASH_DIR: &str = "splash/";

/// `open`: the release start (its front end leads into `Loading`), as `main_menu::add`. Without it only journeys show the screen.
pub fn add(app: &mut App, open: bool) {
    app.add_systems(
        Update,
        (
            black_under.before(StreamingSystems::Transition),
            (tell_journey.after(StreamingSystems::Transition), feed_progress.run_if(any_with_component::<LoadingScreen>)).chain().before(ScreenSystems::Sync),
        ),
    );
    if open {
        app.add_systems(OnEnter(AppPhase::Loading), open_loading_screen).add_systems(Update, hush.before(AudioSystems));
    }
}

/// The fade's black under the loading screen while it stands, over everything again in the frame it goes.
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
const SILENT_DB: f32 = 100.0;

/// Nothing sounds behind the loading screen (BG-298: the weather's loops and the music run on real time, so the paused
/// world did not stop them): silent at once, then everything fades in with the world over the audio's own fade.
fn hush(screens: Query<(), (With<LoadingScreen>, Without<Journey>)>, ducking: Option<ResMut<AudioDucking>>) {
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

/// One image under `splash/` (any depth, any case) from `paths`, chosen by `seed`; none when
/// there is no such image. The candidates are sorted and deduplicated first, so the pick
/// depends only on the set of paths and the seed.
pub fn pick_splash<'a>(paths: impl IntoIterator<Item = &'a str>, seed: u64) -> Option<String> {
    let mut candidates: Vec<String> = paths
        .into_iter()
        .map(|p| p.replace('\\', "/").to_ascii_lowercase())
        .filter(|p| {
            p.strip_prefix(SPLASH_DIR).is_some_and(|rest| {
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

/// What the hint line says while there is nothing more exact to tell.
#[derive(Component, Debug, Default)]
struct LoadingWords(String);

/// The loading screen over a journey's black, not the one of [`AppPhase::Loading`].
#[derive(Component, Debug)]
struct Journey;

/// "Loading", with the place's name if it has one.
fn loading_words(localizer: Option<&UiLocalizer>, place: Option<&str>) -> String {
    let Some(l) = localizer else { return String::new() };
    match place.filter(|p| !p.is_empty()).zip(l.0.template("loading-place", &["place"])) {
        Some((place, words)) => words.replace("{place}", place),
        None => l.0.format("loading", None).into_owned(),
    }
}

/// The screen comes over a journey's black when that has stood long enough, and goes with the hold. Not over the one of
/// [`AppPhase::Loading`], which stands from the first frame.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn tell_journey(
    mut commands: Commands,
    fade: Option<Res<FadeTransition>>,
    gate: Option<Res<RevealGate>>,
    records: Option<Res<ItemRecords>>,
    localizer: Option<Res<UiLocalizer>>,
    screens: Query<(Entity, Has<Journey>), With<LoadingScreen>>,
) {
    let to = fade.as_deref().zip(gate.as_deref()).and_then(|(f, g)| f.long_wait(g.words_after_secs));
    let Some(to) = to else {
        for (screen, _) in screens.iter().filter(|(_, journey)| *journey) {
            commands.entity(screen).despawn();
        }
        return;
    };
    if !screens.is_empty() {
        return;
    }
    let place = records.and_then(|r| mw_world::place::cell_here(&r.0, &to.worldspace, to.pos)).map(|c| c.name);
    let words = loading_words(localizer.as_deref(), place.as_deref());
    commands.spawn((
        Name::new("loading screen (journey)"),
        Journey,
        LoadingScreen::new(LoadingModel { image: None, progress: None, hint: words.clone() }),
        LoadingWords(words),
        LoadingPeak::default(),
    ));
}

#[allow(clippy::needless_pass_by_value)] // system parameters
fn open_loading_screen(
    mut commands: Commands,
    vfs: Option<Res<mw_assets::SharedVfs>>,
    assets: Option<Res<AssetServer>>,
    localizer: Option<Res<UiLocalizer>>,
    mut counter: Local<u64>,
) {
    let splash = vfs.as_deref().and_then(|vfs| pick_splash(vfs.0.paths().map(sf_vfs::VfsPath::as_str), seed(&mut counter)));
    let image = match (splash, assets.as_deref()) {
        (Some(path), Some(assets)) => {
            info!("loading screen: splash {path}");
            Some(assets.load(path))
        }
        (Some(path), None) => {
            warn!("loading screen: no asset server for splash {path}");
            None
        }
        (None, _) => None,
    };
    let words = loading_words(localizer.as_deref(), None);
    commands.spawn((
        Name::new("loading screen"),
        LoadingScreen::new(LoadingModel { image, progress: None, hint: words.clone() }),
        LoadingWords(words),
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
fn shaders_hint(localizer: Option<&UiLocalizer>, left: Option<usize>) -> String {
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
    mut screens: Query<(&mut LoadingScreen, &mut LoadingPeak, &LoadingWords)>,
) {
    let shaders = shaders_hint(localizer.as_deref(), gate.as_deref().and_then(RevealGate::precompiling));
    for (mut screen, _, words) in &mut screens {
        let hint = if shaders.is_empty() { &words.0 } else { &shaders };
        if screen.model.hint != *hint {
            screen.model.hint.clone_from(hint);
        }
    }
    let Some(streaming) = streaming else { return };
    let active = active.as_deref().and_then(|a| a.0.as_ref());
    let pending = streaming
        .scheduler()
        .requests()
        .filter(|r| r.kind == RequestKind::Load && r.target >= Level::Near && active.is_none_or(|a| *a == r.worldspace))
        .count();
    for (mut screen, mut peak, _) in &mut screens {
        peak.0 = peak.0.max(pending);
        let progress = fraction(pending, peak.0, screen.model.progress);
        if screen.model.progress != progress {
            screen.model.progress = progress;
        }
    }
}

#[cfg(test)]
mod tests {
    use sf_app_bevy::AppPhasePlugin;
    use sf_app_bevy::bevy_state::prelude::{NextState, State};

    use super::*;

    #[test]
    fn splash_pick_keeps_only_splash_images_any_case_any_depth() {
        let paths = [
            "Splash/Splash_Bonelord.tga",
            "splash/sub/deep/Vivec.DDS",
            "splash/readme.txt",
            "textures/splash/not_this.tga",
            "splashy/no.tga",
            "splash/",
            "splash/.tga",
            "meshes/x.nif",
        ];
        let mut seen = std::collections::BTreeSet::new();
        for seed in 0..64 {
            seen.insert(pick_splash(paths, seed).expect("two candidates"));
        }
        let want: std::collections::BTreeSet<String> =
            ["splash/splash_bonelord.tga", "splash/sub/deep/vivec.dds"].into_iter().map(String::from).collect();
        assert_eq!(seen, want);
    }

    #[test]
    fn splash_pick_is_a_function_of_the_set_and_seed() {
        let a = ["splash/a.tga", "splash/b.tga", "splash/c.tga"];
        let b = ["splash/c.tga", "SPLASH/A.TGA", "splash/b.tga", "splash/a.tga"];
        for seed in 0..16 {
            assert_eq!(pick_splash(a, seed), pick_splash(b, seed));
        }
    }

    #[test]
    fn splash_pick_none_without_splash_images() {
        assert_eq!(pick_splash([], 7), None);
        assert_eq!(pick_splash(["textures/menu_morrowind.dds", "splash/notes.txt"], 7), None);
    }

    /// The game's own words.
    fn words() -> UiLocalizer {
        let en: sf_ui::LanguageIdentifier = "en".parse().expect("a locale");
        let source = sf_ui::L10nSource {
            mod_id: "bevyrrowind".into(),
            locale: en.clone(),
            path: "l10n/en/bevyrrowind.ftl".into(),
            text: mw_base::GAME.text("l10n/en/bevyrrowind.ftl"),
        };
        let (localizer, issues) = sf_ui::Localizer::build(&[en], &[source], false);
        assert!(issues.is_empty(), "{issues:?}");
        UiLocalizer(localizer)
    }

    /// The hint: the Fluent template with the count while pipelines precompile, else empty.
    #[test]
    fn shaders_hint_counts_what_is_left() {
        let localizer = words();
        assert_eq!(shaders_hint(Some(&localizer), Some(42)), "Preparing shaders: 42 left");
        assert_eq!(shaders_hint(Some(&localizer), Some(0)), "");
        assert_eq!(shaders_hint(Some(&localizer), None), "");
        assert_eq!(shaders_hint(None, Some(3)), "");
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

    /// A door's short black shows nothing; a journey's long one says where it leads, over the black, and goes with it. In any
    /// kind of run, with the world's sound left alone.
    #[test]
    fn a_long_black_between_places_says_that_it_loads() {
        for open in [false, true] {
            let mut app = App::new();
            app.add_plugins((MinimalPlugins, AppPhasePlugin { after_boot: AppPhase::Frontend }))
                .init_resource::<FadeTransition>()
                .init_resource::<RevealGate>()
                .init_resource::<AudioDucking>()
                .insert_resource(words());
            add(&mut app, open);
            app.update();
            app.update();
            go(&mut app, AppPhase::Loading);
            go(&mut app, AppPhase::InGame);
            let after = app.world().resource::<RevealGate>().words_after_secs;
            let traveler = app.world_mut().spawn_empty().id();
            let to = sf_world::Location::new(sf_world::WorldspaceId::new("harbour"), sf_coords::WorldPos::default());
            app.insert_resource(FadeTransition::held(traveler, to.clone(), after * 0.5));
            app.update();
            assert_eq!(screens(&mut app), 0, "a door");
            app.insert_resource(FadeTransition::held(traveler, to, after));
            app.update();
            app.update();
            assert_eq!(screens(&mut app), 1, "one, however long it lasts");
            let hint = app.world_mut().query::<&LoadingScreen>().single(app.world()).unwrap().model.hint.clone();
            assert_eq!(hint, "Loading", "a place without a name");
            assert!(app.world().resource::<FadeTransition>().z < loading_z(), "over the black");
            assert!(!app.world().resource::<AudioDucking>().0.is_held(LOADING_HOLD));
            app.insert_resource(FadeTransition::default());
            app.update();
            app.update();
            assert_eq!(screens(&mut app), 0);
            assert_eq!(app.world().resource::<FadeTransition>().z, FADE_Z);
        }
    }

    #[test]
    fn the_loading_words_name_the_place() {
        let localizer = words();
        assert_eq!(loading_words(Some(&localizer), Some("Quiet Harbour")), "Loading Quiet Harbour");
        assert_eq!(loading_words(Some(&localizer), Some("")), "Loading");
        assert_eq!(loading_words(Some(&localizer), None), "Loading");
        assert_eq!(loading_words(None, Some("Quiet Harbour")), "");
    }

    fn screens(app: &mut App) -> usize {
        app.world_mut().query_filtered::<Entity, With<LoadingScreen>>().iter(app.world()).count()
    }

    fn go(app: &mut App, to: AppPhase) {
        app.world_mut().resource_mut::<NextState<AppPhase>>().set(to);
        app.update();
        assert_eq!(*app.world().resource::<State<AppPhase>>().get(), to);
    }

    /// BG-298: every bus is silent while the screen is up (rain and music run on real time) and comes back after it.
    #[test]
    fn nothing_sounds_behind_the_loading_screen() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AppPhasePlugin { after_boot: AppPhase::Frontend })).init_resource::<AudioDucking>();
        add(&mut app, true);
        app.update();
        app.update();
        let level = |app: &mut App, dt: f32| {
            let mut ducking = app.world_mut().resource_mut::<AudioDucking>();
            ducking.0.tick(dt, |_| true);
            ducking.0.duck_db(Bus::Master)
        };
        for _ in 0..2 {
            assert!(level(&mut app, 0.016) < 1e-3, "the front end sounds");
            go(&mut app, AppPhase::Loading);
            app.update();
            assert!((level(&mut app, 0.016) - SILENT_DB).abs() < 1e-3, "silent on the first frame");
            go(&mut app, AppPhase::InGame);
            app.update();
            assert!(level(&mut app, FADE_S * 2.0) < 1e-3, "the world is heard again");
            go(&mut app, AppPhase::Frontend);
            app.update();
        }
        assert_eq!(app.world().resource::<AudioDucking>().0.rules().len(), 1, "one rule, however many loads");
    }

    /// BG-536: the black of a save's load lies under the loading screen, and over everything once the screen is gone.
    #[test]
    fn the_black_between_places_lies_under_the_loading_screen() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AppPhasePlugin { after_boot: AppPhase::Frontend })).init_resource::<FadeTransition>();
        add(&mut app, true);
        app.update();
        app.update();
        let z = |app: &App| app.world().resource::<FadeTransition>().z;
        for _ in 0..2 {
            assert_eq!(z(&app), FADE_Z, "over the main menu");
            go(&mut app, AppPhase::Loading);
            assert!(z(&app) < loading_z() && z(&app) > sf_ui_bevy::screen_z(sf_ui::Layer::Menu, 0), "under the picture, over the menus");
            go(&mut app, AppPhase::InGame);
            assert_eq!(z(&app), FADE_Z, "a door's black covers everything");
            go(&mut app, AppPhase::Frontend);
        }
    }

    /// A reduced app (no install, no streaming): the screen is up through `Loading` and gone in
    /// `InGame`, once per entry.
    #[test]
    fn loading_screen_shows_in_loading_and_is_gone_in_game() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AppPhasePlugin { after_boot: AppPhase::Frontend }));
        add(&mut app, true);
        app.update();
        app.update();
        assert_eq!(*app.world().resource::<State<AppPhase>>().get(), AppPhase::Frontend);
        assert_eq!(screens(&mut app), 0);
        for _ in 0..2 {
            go(&mut app, AppPhase::Loading);
            assert_eq!(screens(&mut app), 1);
            app.update();
            assert_eq!(screens(&mut app), 1, "stays while loading");
            go(&mut app, AppPhase::InGame);
            assert_eq!(screens(&mut app), 0);
            go(&mut app, AppPhase::Frontend);
        }
    }
}
