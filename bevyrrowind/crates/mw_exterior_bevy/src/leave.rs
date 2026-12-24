//! Leaving a release game (superfargoth `save.md` "Save on quit"): the pause menu's Quit and Main menu and the window's
//! close button ask `sf_save_bevy` to save first. Dev runs (`view`, `scene`) leave at once and never save by themselves
//! ([`Autosave::enabled`]): their world is not the one Continue should offer.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::window::WindowCloseRequested;
use sf_app_bevy::AppPhase;
use sf_app_bevy::bevy_state::prelude::NextState;
use sf_save_bevy::{Autosave, LeaveEvent, LeaveRequest, LeaveSave, LeaveTo, SaveOnExit, leaving_saves};
use sf_ui::Layer;
use sf_ui_bevy::{ScreenStackRes, Toasts, UiLocalizer};
use sf_ui_screens::{PauseMenuScreen, ScreenLabels, ScreenSystems};

/// A release run: leaving saves first.
#[derive(Resource)]
struct ReleaseRun;

/// `release`: its window must not close by itself (`WindowPlugin::close_when_requested` off).
pub(crate) fn add(app: &mut App, release: bool) {
    app.add_message::<LeaveRequest>().add_message::<LeaveEvent>().add_message::<WindowCloseRequested>();
    if release {
        app.insert_resource(ReleaseRun)
            .add_systems(Update, (close_window, go_on.run_if(resource_exists::<ScreenStackRes>)).run_if(someone_leaves))
            .add_systems(Update, questions.before(ScreenSystems::Spawn).run_if(any_with_component::<PauseMenuScreen>));
    } else {
        app.world_mut().get_resource_or_init::<Autosave>().enabled = false;
    }
}

/// The way out: through the exit save, or at once.
#[derive(SystemParam)]
pub(crate) struct WayOut<'w> {
    release: Option<Res<'w, ReleaseRun>>,
    saves: Option<Res<'w, SaveOnExit>>,
    requests: MessageWriter<'w, LeaveRequest>,
    exit: MessageWriter<'w, AppExit>,
}

impl WayOut<'_> {
    /// `false`: nothing to save here, the caller leaves itself.
    pub(crate) fn ask(&mut self, to: LeaveTo) -> bool {
        let saves = self.release.is_some() && self.saves.is_some();
        if saves {
            self.requests.write(LeaveRequest(to));
        }
        saves
    }

    pub(crate) fn quit(&mut self) {
        if !self.ask(LeaveTo::Desktop) {
            self.exit.write(AppExit::Success);
        }
    }
}

fn someone_leaves(closed: Res<Messages<WindowCloseRequested>>, events: Res<Messages<LeaveEvent>>) -> bool {
    !closed.is_empty() || !events.is_empty()
}

fn close_window(mut closed: MessageReader<WindowCloseRequested>, mut out: WayOut) {
    if closed.read().count() > 0 {
        info!("window: close");
        out.quit();
    }
}

/// The notices, and the front end once the save is done.
fn go_on(
    mut events: MessageReader<LeaveEvent>,
    mut stack: ResMut<ScreenStackRes>,
    mut phase: Option<ResMut<NextState<AppPhase>>>,
    mut toasts: Option<ResMut<Toasts>>,
    localizer: Option<Res<UiLocalizer>>,
    mut promised: Local<bool>,
) {
    let mut say = |key: &str| {
        if let (Some(t), Some(l)) = (toasts.as_mut(), localizer.as_ref()) {
            t.push(l.0.format(key, None).into_owned());
        }
    };
    for event in events.read() {
        match event {
            LeaveEvent::Saving(_) => say("leave-saving"),
            LeaveEvent::Failed { .. } => say("leave-not-saved"),
            LeaveEvent::Go { to: LeaveTo::FrontEnd, save } => {
                if *promised && matches!(save, LeaveSave::Skipped(_)) {
                    say("leave-went-unsaved");
                }
                stack.0.clear(Layer::Menu);
                if let Some(phase) = phase.as_mut() {
                    phase.set(AppPhase::Frontend);
                }
            }
            LeaveEvent::Go { .. } => {}
        }
        *promised = matches!(event, LeaveEvent::Saving(_));
    }
}

/// The pause menu's questions say what leaving now does.
fn questions(world: &mut World) {
    let saves = world.contains_resource::<SaveOnExit>() && leaving_saves(world);
    let Some(l) = world.get_resource::<UiLocalizer>() else { return };
    let text = |key: &str| l.0.format(&format!("{key}{}", if saves { "-saves" } else { "" }), None).into_owned();
    let (quit, menu) = (text("pause-confirm-quit"), text("pause-confirm-main-menu"));
    let mut labels = world.resource_mut::<ScreenLabels>();
    if labels.confirm_quit != quit || labels.confirm_main_menu != menu {
        (labels.confirm_quit, labels.confirm_main_menu) = (quit, menu);
    }
}
