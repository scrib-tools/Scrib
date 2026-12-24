//! A script's question on screen and its answer back ([`mw_rpg::questions`] has the rules, [`GlobalScripts`] the state).
//! In `Update`, around [`super::show_events`]: the frame's choices first, then what is newly asked. An answer to a question asked
//! again in the same frame is so its answer, not a click on an old box.
//!
//! A box does not stop the clock: the asker runs on and reads -1 until the player chooses. Nothing here marks [`super::Rpg`]
//! changed. A box with one button also closes with Back (`OpenMW` `apps/openmw/mwgui/messagebox.cpp` `onButton` @ 4e718b50); with
//! more, Back does nothing: the player has to choose.
//!
//! The front end has no game that could ask: what a game left open there, or a load that ended in the main menu brought back,
//! is dropped, not shown over the menu (BG-563).

use bevy_ecs::prelude::*;
use sf_app_bevy::AppPhase;
use sf_app_bevy::bevy_state::prelude::State;
use sf_ui::MessageBoxId;
use sf_ui_bevy::{MessageBoxAnswer, MessageBoxConfig, MessageBoxes};
use sf_world_bevy::FadeTransition;

use super::GlobalScripts;
use super::key_words::KeyWords;

pub(super) fn take_answers(mut answers: MessageReader<MessageBoxAnswer>, mut scripts: ResMut<GlobalScripts>) {
    for MessageBoxAnswer(choice) in answers.read() {
        scripts.answer(choice.id.0, choice.index);
    }
}

pub(super) fn show(
    mut scripts: ResMut<GlobalScripts>,
    mut boxes: ResMut<MessageBoxes>,
    config: Option<Res<MessageBoxConfig>>,
    keys: KeyWords,
    fade: Option<Res<FadeTransition>>,
    phase: Option<Res<State<AppPhase>>>,
) {
    if scripts.questions.is_due() && phase.is_some_and(|p| *p.get() == AppPhase::Frontend) {
        scripts.questions.clear();
        return;
    }
    // Under the black of a load or a door nobody sees the box, but its first button would answer to Enter.
    if !scripts.questions.is_due() || fade.is_some_and(|f| f.is_active()) {
        return;
    }
    let config = config.as_deref().cloned().unwrap_or_default();
    scripts.questions.show_due(|old, question| {
        if let Some(old) = old {
            boxes.0.withdraw(MessageBoxId(old));
        }
        let id = boxes.show(keys.expand(&question.text), question.buttons.clone(), &config);
        if question.buttons.len() == 1 {
            boxes.0.set_cancel(id, Some(0));
        }
        id.0
    });
}

/// The two systems over a bare app: for tests with scripts and without the dialogue.
#[cfg(test)]
pub(super) fn add_alone(app: &mut bevy_app::App) {
    app.init_resource::<MessageBoxes>()
        .add_message::<MessageBoxAnswer>()
        .add_systems(bevy_app::Update, (take_answers, show).chain());
}

/// The player's choice on the box that is up; `false`: none is.
#[cfg(test)]
pub(super) fn choose(app: &mut bevy_app::App, index: usize) -> bool {
    let Some(choice) = app.world_mut().resource_mut::<MessageBoxes>().0.choose(index) else { return false };
    app.world_mut().write_message(MessageBoxAnswer(choice)).is_some()
}
