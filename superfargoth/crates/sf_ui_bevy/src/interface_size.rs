//! The player's interface size ([`UiSettings::interface_scale`]), larger on a large window, as Bevy's [`UiScale`], which only this file writes. It scales `Val::Px` and `rem`,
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

/// The part of [`UiScale`] that comes from the window's size ([`sf_ui::window_growth`]). A font in `vh` grows with the window by itself and gets
/// only the rest.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub(crate) struct WindowGrowth(pub f32);

impl Default for WindowGrowth {
    fn default() -> Self {
        Self(1.0)
    }
}

/// Writes [`UiScale`] (needs `UiPlugin`). Part of [`crate::UiTextPlugin`].
pub struct InterfaceSizePlugin;

impl Plugin for InterfaceSizePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<UiSettings>()
            .init_resource::<InterfaceLimits>()
            .init_resource::<UiScale>()
            .init_resource::<WindowGrowth>()
            // Before `Update`, so a whole frame sees one size.
            .add_systems(PreUpdate, scale_interface.run_if(size_moved).after(TunableSystems::Bind));
    }
}

/// Run condition of [`scale_interface`]: the choice, its limits, the window or the slider that sets it moved.
fn size_moved(
    settings: Res<UiSettings>,
    limits: Res<InterfaceLimits>,
    windows: Query<(), (With<PrimaryWindow>, Changed<Window>)>,
    sliders: Query<(), Changed<SliderDragState>>,
    mut closed: RemovedComponents<PrimaryWindow>,
    mut gone: RemovedComponents<SliderDragState>,
) -> bool {
    // All of them are read: no `||`.
    (closed.read().count() > 0) | (gone.read().count() > 0) | settings.is_changed() | limits.is_changed() | !windows.is_empty() | !sliders.is_empty()
}

/// The player's choice on this window. An app without a window has no limit.
fn scale_interface(
    settings: Res<UiSettings>,
    limits: Res<InterfaceLimits>,
    windows: Query<&Window, With<PrimaryWindow>>,
    sliders: Query<&SliderDragState>,
    mut scale: ResMut<UiScale>,
    mut growth: ResMut<WindowGrowth>,
) {
    // The slider that sets it would grow under the mouse, and its value jump back and forth: it waits until the slider is let go.
    if sliders.iter().any(|s| s.dragging) {
        return;
    }
    let choice = settings.interface_scale;
    let (now, grown) = match windows.single().map(|w| (w.width(), w.height())) {
        // Minimised: the window that comes back is the one before.
        Ok((width, height)) if width <= 0.0 || height <= 0.0 => return,
        Ok(window) => (sf_ui::interface_scale(choice, window, (limits.min_width, limits.min_height)), sf_ui::window_growth(window)),
        Err(_) => (choice, 1.0),
    };
    growth.set_if_neq(WindowGrowth(grown));
    if scale.0.to_bits() != now.to_bits() {
        scale.0 = now;
    }
}
