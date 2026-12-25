//! The loading screen at the start: it stands until the level can be drawn, and its picture comes from a mod's folder.

use sf_app_bevy::AppPhase;
use sf_diag_bevy::{PendingDraws, PendingSample};
use sf_ui_screens::LoadingScreen;
use sf_world_bevy::RevealGate;

use super::*;

impl Run {
    fn loading(content: Content, folder: Option<&std::path::Path>) -> Self {
        // The renderer's side of it, by hand: there is none here.
        let drawn = |app: &mut App| {
            let pending = PendingDraws::default();
            pending.store(PendingSample { waiting: 8, ..PendingSample::default() });
            app.insert_resource(pending).init_resource::<RevealGate>();
        };
        Self::made(content, folder, folder.is_some(), drawn, SamplePlugin::with_loading)
    }

    fn waiting(&mut self, pipelines: usize) {
        self.app.world().resource::<PendingDraws>().store(PendingSample { waiting: pipelines, ..PendingSample::default() });
        self.frames(10);
    }

    fn screen(&mut self) -> Option<LoadingScreen> {
        let world = self.app.world_mut();
        world.query::<&LoadingScreen>().single(world).ok().cloned()
    }
}

#[test]
fn the_loading_screen_stands_until_the_level_can_be_drawn() {
    let mut run = Run::loading(Content::load("start").expect("the sample's files load"), None);
    run.frames(10);
    let before = run.screen().expect("the loading screen").model;
    assert_eq!((run.phase(), before.image), (AppPhase::Loading, None), "the sample brings no picture");
    assert!(run.hud.is_none(), "no game yet");
    run.waiting(4);
    let halfway = run.screen().expect("still there").model.progress;
    assert!(halfway > before.progress, "the bar moves: {:?} to {halfway:?}", before.progress);
    run.waiting(0);
    assert_eq!(run.phase(), AppPhase::InGame);
    assert!(run.screen().is_none() && run.hud.is_some());
}

#[test]
fn the_main_menu_comes_after_the_loading_screen() {
    let saves = tempfile::tempdir().expect("a folder");
    let mut run = Run::loading(Content::load("start").expect("the sample's files load"), Some(saves.path()));
    run.frames(10);
    assert!(run.phase() == AppPhase::Loading && !run.open("main_menu"));
    run.waiting(0);
    assert!(run.phase() == AppPhase::Frontend && run.open("main_menu") && run.screen().is_none());
}

#[test]
fn a_mod_brings_its_picture_as_a_file() {
    let folder = tempfile::tempdir().expect("a folder");
    let file = |path: &str, bytes: &[u8]| {
        let path = folder.path().join(path);
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("a folder");
        std::fs::write(path, bytes).expect("a file");
    };
    file("mod.toml", b"id = \"pictures\"\nname = \"Pictures\"\nversion = \"1.0.0\"\n[content]\nassets = [\"assets\"]\n");
    file("assets/loading/hill.png", b"");
    let content = Content::load_mod(folder.path(), "start").expect("the mod loads");
    let mut run = Run::loading(content, None);
    run.frames(2);
    let image = run.screen().expect("the loading screen").model.image.expect("a picture");
    assert_eq!(image.path().expect("from a file").to_string(), "sf_ui_content://loading/hill.png");
}
