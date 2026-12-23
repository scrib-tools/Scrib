//! Scrolling by stick ([`UiAction::ScrollStick`], ui.md "Input"): long lists and texts of the open screen move while the
//! stick is tilted, focus stays where it is. Real time, so also while the game is paused.
//!
//! Every node that scrolls down (`Overflow::scroll_y`) is served here. A screen that windows its rows by hand, or moves
//! something else (a map), reads [`UiScrollEvent`] itself.

use bevy_ecs::prelude::*;
use bevy_enhanced_input::prelude::ActionValue;
use bevy_input_focus::InputFocus;
use bevy_math::Vec2;
use bevy_time::{Real, Time};
use bevy_ui::{ComputedNode, Node, OverflowAxis, ScrollPosition};
use bevy_ui_widgets::{Button, Checkbox, Slider};
use sf_ui::Layer;

use crate::actions::{UiAction, UiActionTag};
use crate::nav::UiFocusable;
use crate::router::UiScreenRoot;
use crate::ScreenStackRes;

/// How fast the stick scrolls (`ui.scroll.stick_speed`; the game binds it).
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct UiScrollSpeed(pub f32);

impl Default for UiScrollSpeed {
    fn default() -> Self {
        Self(sf_ui::scroll::STICK_SPEED.default_value())
    }
}

/// The open screen scrolls this frame, by `pages` times the height of what scrolls: to the right and down.
#[derive(Message, Clone, Debug, PartialEq)]
pub struct UiScrollEvent {
    pub screen: sf_ui::ScreenId,
    pub pages: Vec2,
}

pub(crate) fn stick_scroll(
    time: Res<Time<Real>>,
    speed: Res<UiScrollSpeed>,
    actions: Query<(&UiActionTag, &ActionValue)>,
    screens: Res<ScreenStackRes>,
    mut out: MessageWriter<UiScrollEvent>,
) {
    let Some(target) = screens.0.input_target().filter(|t| t.layer != Layer::Hud) else { return };
    let stick: Vec2 = actions.iter().filter(|(t, _)| t.0 == UiAction::ScrollStick).map(|(_, v)| v.as_axis2d()).sum();
    if stick != Vec2::ZERO {
        let pages = Vec2::new(stick.x, -stick.y) * speed.0 * time.delta_secs();
        out.write(UiScrollEvent { screen: target.id.clone(), pages });
    }
}

/// How far a node can scroll down, in UI pixels.
fn range(node: &Node, laid_out: &ComputedNode) -> f32 {
    if node.overflow.y != OverflowAxis::Scroll {
        return 0.0;
    }
    ((laid_out.content_size().y - laid_out.size().y) * laid_out.inverse_scale_factor()).max(0.0)
}

/// Anything the focus can be on.
type TakesFocus = Or<(With<UiFocusable>, With<Button>, With<Checkbox>, With<Slider>)>;

/// Moves one of the screen's areas that has more than it shows: a text first (nothing in it takes focus, so nothing else
/// scrolls it), else the one that holds the focus, else the first.
pub(crate) fn scroll_areas(
    mut events: MessageReader<UiScrollEvent>,
    roots: Query<(Entity, &UiScreenRoot)>,
    children: Query<&Children>,
    parents: Query<&ChildOf>,
    takes_focus: Query<(), TakesFocus>,
    focus: Res<InputFocus>,
    mut areas: Query<(&Node, &ComputedNode, &mut ScrollPosition)>,
) {
    for event in events.read().filter(|e| e.pages.y != 0.0) {
        for (root, _) in roots.iter().filter(|(_, r)| r.0 == event.screen) {
            let long: Vec<Entity> = children
                .iter_descendants_depth_first(root)
                .filter(|e| areas.get(*e).is_ok_and(|(node, laid_out, _)| range(node, laid_out) > 0.0))
                .collect();
            let text = long.iter().find(|e| !children.iter_descendants(**e).any(|c| takes_focus.contains(c)));
            let focused = || {
                let mut up = focus.get().into_iter().flat_map(|f| parents.iter_ancestors(f));
                up.find(|a| long.contains(a))
            };
            let Some(area) = text.copied().or_else(focused).or(long.first().copied()) else { continue };
            if let Ok((node, laid_out, mut at)) = areas.get_mut(area) {
                let height = laid_out.size().y * laid_out.inverse_scale_factor();
                at.y = (at.y + event.pages.y * height).clamp(0.0, range(node, laid_out));
            }
        }
    }
}
