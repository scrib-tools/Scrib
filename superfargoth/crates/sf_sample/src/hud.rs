//! The engine's HUD (`sf_ui_screens`) on the sample's `hud` screen and theme (`records/ui.ron`). What it shows is
//! [`sf_ui_screens::HudView`]; `usable.rs` writes the prompt, `jobs.rs` what to do next.

use bevy::prelude::*;
use sf_app_bevy::AppPhase;
use sf_app_bevy::bevy_state::prelude::OnEnter;
use sf_camera_bevy::PlayerCamera;
use sf_combat_bevy::EnemyBarsPlugin;
use sf_ui_bevy::{SfUiPlugin, UiCommands, UiScreenRoot, UiTextPlugin, WordsOverHeadPlugin};
use sf_ui_css::UiCssPlugin;
use sf_ui_screens::{HudScreen, QuestLinePlugin, SfScreensPlugin};

/// The HUD's screen record.
pub(crate) const HUD: &str = "hud"; // content: code (the screen the engine's `HudScreen` is put on)

/// Shows the HUD. Needs [`crate::Content::styles`], Bevy's text and UI plugins and [`crate::SamplePlugin`] before it.
pub struct HudPlugin;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((SfUiPlugin, UiTextPlugin, SfScreensPlugin, QuestLinePlugin, UiCssPlugin, EnemyBarsPlugin, WordsOverHeadPlugin::<PlayerCamera>::default())).add_systems(OnEnter(AppPhase::InGame), open);
        crate::list::add(app);
        crate::pause::add(app);
        crate::talk::add_window(app);
        crate::making::add_window(app);
        crate::death::add_screen(app);
        crate::jobs::add_line(app);
        crate::menu::add(app);
        crate::options::add_screens(app);
    }
}

fn open(mut commands: Commands, mut screens: UiCommands) {
    match screens.push(HUD) {
        Ok(_) => _ = commands.spawn((UiScreenRoot(HUD.into()), HudScreen)),
        Err(e) => error!("no HUD: {e}"),
    }
}
