//! The player's interface size ([`UiSettings::interface_scale`]) as Bevy's [`UiScale`], which only this file writes. It scales `Val::Px` and `rem`,
//! boxes and fonts alike; percent and `vh` it does not, so [`crate::text_size`] scales fonts in `vh`. Text is drawn text size times interface
//! size its own.

use bevy_app::{App, Plugin, PreUpdate};
use bevy_ecs::prelude::*;
use bevy_ui::UiScale;
use bevy_ui_widgets::SliderDragState;
use bevy_window::{PrimaryWindow, Window};
use sf_tunables_bevy::TunableSystems;

use crate::UiSettings;

/// How many of its pixels a larger interface leaves the window (`ui.size.min_width_px`, `ui.size.min_height_px`).
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct InterfaceLimits {
    pub min_width: f32,
    pub min_height: f32,
}

impl Default for InterfaceLimits {
    fn default() -> Self {
        Self { min_width: sf_ui::INTERFACE_MIN_WIDTH.default_value(), min_height: sf_ui::INTERFACE_MIN_HEIGHT.default_value() }
    }
}

/// Writes [`UiScale`] (needs `UiPlugin`). Part of [`crate::UiTextPlugin`].
pub struct InterfaceSizePlugin;

impl Plugin for InterfaceSizePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<UiSettings>()
            .init_resource::<InterfaceLimits>()
            .init_resource::<UiScale>()
            // Before `Update`, so a whole frame sees one size.
            .add_systems(PreUpdate, scale_interface.after(TunableSystems::Bind).run_if(size_may_change));
    }
}

/// Run condition: the choice, the limits or the window changed, or a slider is dragged; once more after it was let go or is gone.
fn size_may_change(
    settings: Res<UiSettings>,
    limits: Res<InterfaceLimits>,
    windows: Query<(), (With<PrimaryWindow>, Changed<Window>)>,
    sliders: Query<&SliderDragState>,
    mut dragged: Local<bool>,
) -> bool {
    let drags = sliders.iter().any(|s| s.dragging);
    let ended = std::mem::replace(&mut *dragged, drags) && !drags;
    drags || ended || settings.is_changed() || limits.is_changed() || !windows.is_empty()
}

/// The player's choice on this window. An app without a window has no limit.
fn scale_interface(
    settings: Res<UiSettings>,
    limits: Res<InterfaceLimits>,
    windows: Query<&Window, With<PrimaryWindow>>,
    sliders: Query<&SliderDragState>,
    mut scale: ResMut<UiScale>,
) {
    // The slider that sets it would grow under the mouse, and its value jump back and forth: it waits until the slider is let go.
    if sliders.iter().any(|s| s.dragging) {
        return;
    }
    let choice = settings.interface_scale;
    let now = match windows.single().map(|w| (w.width(), w.height())) {
        // Minimised: the window that comes back is the one before.
        Ok((width, height)) if width <= 0.0 || height <= 0.0 => return,
        Ok(window) => sf_ui::interface_scale(choice, window, (limits.min_width, limits.min_height)),
        Err(_) => choice,
    };
    if scale.0.to_bits() != now.to_bits() {
        scale.0 = now;
    }
}
