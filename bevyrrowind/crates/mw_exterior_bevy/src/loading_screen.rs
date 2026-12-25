//! The game's loading screen: the engine's (`sf_menu_bevy::loading`), at a release start (dev runs go straight to the
//! world) and over a long journey's black in every kind of run, with the original's pictures: a random image under `splash/`, recursive, loose over BSA (the VFS's winner), as
//! `OpenMW`'s `loadingscreen.cpp` picks one per load (the behaviour, no code). Its words are Fluent `loading*`, with the cell's name.
//! `phase::loading_done` ends it; a save's load comes out of the black after that (BG-536).

use std::sync::Arc;

use bevy::prelude::*;
use mw_rpg_bevy::inventory::ItemRecords;
use sf_menu_bevy::loading::{Journey, LoadingPictures, LoadingScreenPlugin, LoadingSystems};
use sf_vfs::Vfs;

/// The loading screens' folder.
const SPLASH_DIR: &str = "splash/"; // content: code (the original's folder)

/// `open`: the release start (its front end leads into `Loading`), as `main_menu::add`. Without it only journeys show the screen.
pub fn add(app: &mut App, open: bool) {
    app.add_plugins(LoadingScreenPlugin { phase: open }).add_systems(Update, name_place.in_set(LoadingSystems::Name));
}

/// The cell a journey leads to, by the name the player knows.
fn name_place(mut journeys: Query<&mut Journey, Added<Journey>>, records: Option<Res<ItemRecords>>) {
    for mut journey in &mut journeys {
        let cell = records.as_deref().and_then(|r| mw_world::place::cell_here(&r.0, &journey.to.worldspace, journey.to.pos));
        journey.place = cell.map(|c| c.name);
    }
}

/// The pictures of `vfs`.
pub fn pictures(vfs: Arc<Vfs>) -> LoadingPictures {
    LoadingPictures::new(vfs, SPLASH_DIR)
}

#[cfg(test)]
mod tests {
    use sf_app_bevy::bevy_state::prelude::{NextState, State};
    use sf_app_bevy::{AppPhase, AppPhasePlugin};
    use sf_audio_bevy::AudioDucking;
    use sf_audio_bevy::sf_audio::{Bus, FADE_S};
    use sf_menu_bevy::loading::{SILENT_DB, loading_words, shaders_hint};
    use sf_ui_bevy::UiLocalizer;
    use sf_ui_screens::{LoadingScreen, loading_z};
    use sf_world_bevy::{FADE_Z, FadeTransition, RevealGate};

    use super::*;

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
            assert!(!app.world().resource::<AudioDucking>().0.is_held("loading"));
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
