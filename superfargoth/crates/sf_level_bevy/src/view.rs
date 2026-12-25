//! A level's `player_view` (test-levels.md): the view the player's camera starts in there. The player still switches it.

use bevy_app::App;
use bevy_ecs::prelude::*;
use sf_camera::ViewChoice;
use sf_camera_bevy::PlayerCamera;
use sf_level::{Level, PlayerView};

/// Each player camera of a run of `level` starts in the level's view; without one in the host's own.
pub fn add(app: &mut App, level: &Level) {
    let view = match level.player_view {
        None => return,
        Some(PlayerView::FirstPerson) => ViewChoice::FirstPerson,
        Some(PlayerView::ThirdPerson) => ViewChoice::ThirdPerson,
    };
    app.add_observer(move |on: On<Add<PlayerCamera>>, mut cameras: Query<&mut PlayerCamera>| {
        if let Ok(mut camera) = cameras.get_mut(on.entity) {
            camera.set_view(view);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The view a camera has in a made-up level whose file says `field`.
    fn starts_in(field: &str) -> (App, Entity) {
        let text = format!("(name: \"zz\", cameras: [(name: \"c\", eye: (0.0, 2.0, 5.0), target: (0.0, 0.0, 0.0))], objects: [(shape: Ground(size: (10.0, 10.0)))], {field})");
        let mut app = App::new();
        add(&mut app, &Level::parse(&text).expect("the level parses"));
        let camera = app.world_mut().spawn(PlayerCamera::new(Entity::PLACEHOLDER)).id();
        (app, camera)
    }

    fn view(app: &App, camera: Entity) -> ViewChoice {
        app.world().get::<PlayerCamera>(camera).expect("a camera").view()
    }

    #[test]
    fn a_camera_starts_in_the_levels_view_and_is_switched_as_ever() {
        for (field, wanted) in [
            ("", ViewChoice::default()),
            ("player_view: Some(FirstPerson)", ViewChoice::FirstPerson),
            ("player_view: Some(ThirdPerson)", ViewChoice::ThirdPerson),
        ] {
            let (app, camera) = starts_in(field);
            assert_eq!(view(&app, camera), wanted, "{field:?}");
        }
        let (mut app, camera) = starts_in("player_view: Some(FirstPerson)");
        app.world_mut().get_mut::<PlayerCamera>(camera).expect("a camera").toggle_view();
        app.update();
        assert_eq!(view(&app, camera), ViewChoice::ThirdPerson, "the level does not take the view back");
    }
}
