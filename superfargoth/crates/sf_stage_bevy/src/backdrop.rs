//! The place behind a stage, dimmed.

use bevy_color::{Alpha, Color};
use bevy_ecs::prelude::*;
use bevy_time::{Real, Time};
use bevy_ui::BackgroundColor;
use sf_tunables_bevy::Tunables;

use crate::stage::StageView;
use crate::tunables::Rules;

/// On a full-screen UI node behind the node of a [`StageView`]: `color`, as opaque as `stage.backdrop.dim` says. It comes
/// in over `stage.fade_s` as soon as the stage is there (before the body is drawn: the place goes dark, never a body with
/// parts missing) and goes out the same way when the view is taken away.
#[derive(Component, Clone, Copy, Debug)]
#[require(BackgroundColor, Level)]
pub struct StageBackdrop {
    /// The node that has the [`StageView`].
    pub stage: Entity,
    pub color: Color,
}

/// How far the dim has come in, 0 to 1.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(crate) struct Level(f32);

#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn dim(
    time: Res<Time<Real>>,
    store: Option<Res<Tunables>>,
    stages: Query<(), With<StageView>>,
    mut backdrops: Query<(&StageBackdrop, &mut Level, &mut BackgroundColor)>,
) {
    if backdrops.is_empty() {
        return;
    }
    let rules = Rules::new(store.as_deref().map(|s| &s.0));
    let step = if rules.fade_s > 0.0 { time.delta_secs() / rules.fade_s } else { 1.0 };
    for (backdrop, mut level, mut background) in &mut backdrops {
        let target = if stages.contains(backdrop.stage) { 1.0 } else { 0.0 };
        level.0 = if level.0 < target { (level.0 + step).min(1.0) } else { (level.0 - step).max(0.0) };
        let eased = level.0 * level.0 * (3.0 - 2.0 * level.0);
        let color = BackgroundColor(backdrop.color.with_alpha(rules.dim * eased));
        if *background != color {
            *background = color;
        }
    }
}
