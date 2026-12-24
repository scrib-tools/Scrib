//! The panels' keys for a game without its own: F3 steps the perf panel (off, compact, full), Ctrl+F3 opens and closes
//! the Features panel.

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_input::prelude::*;

use crate::features_panel::FeaturesPanel;
use crate::perf_panel::PerfPanel;

/// Adds the keys; a panel that is not in the app has none.
pub struct PanelKeysPlugin;

impl Plugin for PanelKeysPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, keys.run_if(resource_exists::<ButtonInput<KeyCode>>));
    }
}

#[allow(clippy::needless_pass_by_value, reason = "system parameters")]
fn keys(input: Res<ButtonInput<KeyCode>>, perf: Option<ResMut<PerfPanel>>, features: Option<ResMut<FeaturesPanel>>) {
    if !input.just_pressed(KeyCode::F3) {
        return;
    }
    if input.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight]) {
        if let Some(mut features) = features {
            features.open = !features.open;
        }
    } else if let Some(mut perf) = perf {
        perf.mode = perf.mode.next();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::perf_panel_model::PanelMode;

    #[test]
    fn f3_steps_one_panel_and_ctrl_f3_the_other() {
        let mut app = App::new();
        app.init_resource::<ButtonInput<KeyCode>>().init_resource::<PerfPanel>().init_resource::<FeaturesPanel>().add_plugins(PanelKeysPlugin);
        let press = |app: &mut App, keys: &[KeyCode]| {
            let mut input = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            input.reset_all();
            for key in keys {
                input.press(*key);
            }
            app.update();
            (app.world().resource::<PerfPanel>().mode, app.world().resource::<FeaturesPanel>().open)
        };
        assert_eq!(press(&mut app, &[KeyCode::F3]), (PanelMode::Compact, false));
        assert_eq!(press(&mut app, &[KeyCode::ControlLeft, KeyCode::F3]), (PanelMode::Compact, true));
        assert_eq!(press(&mut app, &[KeyCode::ControlLeft, KeyCode::F3]), (PanelMode::Compact, false));
        assert_eq!(press(&mut app, &[KeyCode::F3]), (PanelMode::Full, false));
        assert_eq!(press(&mut app, &[KeyCode::F3]), (PanelMode::Off, false));
    }
}
