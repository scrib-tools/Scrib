//! Where a save's picture comes from: the game's view (`sf_view_picture_bevy`) answers what a save asks
//! (`sf_save_bevy::SavePictures`). Both ends of a frame's save step, so the picture is of the frame the save took its
//! state from, or of the first one after it that could be drawn.

use std::task::Poll;
use std::time::Instant;

use bevy_app::{App, Last};
use bevy_ecs::prelude::*;
use bevy_math::UVec2;
use sf_save_bevy::{Picture, SavePictures, SaveSystems};
use sf_view_picture_bevy::{ViewPicturePlugin, ViewPictures};

/// The question being worked on.
#[derive(Clone, Copy)]
struct Open {
    save: u64,
    view: u64,
    since: Instant,
}

#[derive(Resource, Default)]
struct Capture(Option<Open>);

/// After `SfSavePlugin` and the renderer. Without a renderer no save waits for a picture.
pub(crate) fn add(app: &mut App) {
    app.add_plugins(ViewPicturePlugin).init_resource::<Capture>();
    let renders = app.world().resource::<ViewPictures>().available();
    app.world_mut().resource_mut::<SavePictures>().set_source(renders);
    app.add_systems(Last, (deliver.before(SaveSystems).run_if(|c: Res<Capture>| c.0.is_some()), ask.after(SaveSystems)));
}

fn ask(mut saves: ResMut<SavePictures>, mut views: ResMut<ViewPictures>, mut capture: ResMut<Capture>) {
    if let Some(ask) = saves.take_ask() {
        capture.0 = Some(Open { save: ask.id, view: views.ask(UVec2::new(ask.width, ask.height)), since: Instant::now() });
    }
}

fn deliver(mut saves: ResMut<SavePictures>, mut views: ResMut<ViewPictures>, mut capture: ResMut<Capture>) {
    let Some(open) = capture.0 else { return };
    match views.answer(open.view) {
        Poll::Ready(picture) => {
            let ms = open.since.elapsed().as_millis();
            if let Some(p) = &picture {
                bevy_log::info!("save picture: {}x{} after {ms} ms", p.size.x, p.size.y);
            } else {
                bevy_log::info!("save picture: no view to take it from");
            }
            saves.answer(open.save, picture.and_then(|p| Picture::new(p.size.x, p.size.y, p.rgba)));
        }
        // The save went on without it.
        Poll::Pending if !saves.waits_for(open.save) => {
            bevy_log::info!("save picture: too late for its save");
            views.cancel();
        }
        Poll::Pending => return,
    }
    capture.0 = None;
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::time::Duration;

    use sf_save_bevy::sf_save::{Limits, StdFs};
    use sf_save_bevy::{SaveConfig, SaveDone, SaveRequest, SfSavePlugin, read_picture};
    use sf_view_picture_bevy::ViewPicture;

    use super::*;

    fn app(root: &Path) -> App {
        let mut app = App::new();
        app.add_plugins(SfSavePlugin { config: SaveConfig { root: root.to_owned(), background: false, ..SaveConfig::default() } });
        add(&mut app);
        app.update();
        let mut saves = app.world_mut().resource_mut::<SavePictures>();
        (saves.on, saves.color_bits, saves.wait) = (true, 8, Duration::from_secs(3600));
        app
    }

    /// The save written in this frame.
    fn saved(app: &mut App) -> Option<PathBuf> {
        app.update();
        app.world().resource::<Messages<SaveDone>>().iter_current_update_messages().last().map(|d| d.0.as_ref().expect("saved").path.clone())
    }

    fn quick(app: &mut App) -> Option<PathBuf> {
        app.world_mut().write_message(SaveRequest::quick());
        saved(app)
    }

    fn open(app: &App) -> Option<Open> {
        app.world().resource::<Capture>().0
    }

    fn shade(c: u8) -> ViewPicture {
        ViewPicture { size: UVec2::new(64, 36), rgba: [c, c / 2, 0, 255].repeat(64 * 36) }
    }

    fn picture(path: &Path) -> Option<Vec<u8>> {
        read_picture(&StdFs, path, &Limits::default()).map(|p| p.rgba()[..4].to_vec())
    }

    #[test]
    fn a_save_gets_the_view_it_asked_for_or_goes_without() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = app(dir.path());
        assert!(quick(&mut app).is_some(), "no renderer: not held");
        assert!(open(&app).is_none());

        // The renderer played by hand from here.
        app.world_mut().resource_mut::<SavePictures>().set_source(true);
        assert_eq!(quick(&mut app), None, "held");
        let first = open(&app).expect("asked in the save's own frame");
        app.world().resource::<ViewPictures>().give(first.view, Some(shade(200)));
        let path = saved(&mut app).expect("written in the frame the picture came");
        assert_eq!((picture(&path), open(&app).is_none()), (Some(vec![200, 100, 0, 255]), true));

        assert_eq!(quick(&mut app), None);
        app.world().resource::<ViewPictures>().give(open(&app).unwrap().view, None);
        assert_eq!(picture(&saved(&mut app).expect("no view, no picture")), None);

        // Too late for its save: given up, and never in the next one.
        assert_eq!(quick(&mut app), None);
        let late = open(&app).unwrap().view;
        app.world_mut().resource_mut::<SavePictures>().wait = Duration::from_nanos(1);
        assert_eq!(picture(&saved(&mut app).expect("went on")), None);
        app.update();
        assert!(open(&app).is_none(), "nothing left to draw");
        app.world_mut().resource_mut::<SavePictures>().wait = Duration::from_secs(3600);
        assert_eq!(quick(&mut app), None);
        app.world().resource::<ViewPictures>().give(late, Some(shade(10)));
        assert_eq!(saved(&mut app), None, "still waits for its own");
        app.world().resource::<ViewPictures>().give(open(&app).unwrap().view, Some(shade(50)));
        assert_eq!(picture(&saved(&mut app).unwrap()), Some(vec![50, 25, 0, 255]));

        // Switched off, no save asks.
        app.world_mut().resource_mut::<SavePictures>().on = false;
        assert!(quick(&mut app).is_some());
        assert!(open(&app).is_none());
    }
}
