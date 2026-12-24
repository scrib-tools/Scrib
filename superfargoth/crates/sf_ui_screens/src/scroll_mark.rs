//! A thin mark at the right edge of a list that holds more than it shows: how much of it is in sight, and where. It is only looked at (the wheel, the
//! stick and the focus move the list) and is not there while everything fits.

use bevy_ecs::prelude::*;
use bevy_math::BVec2;
use bevy_picking::Pickable;
use bevy_ui::prelude::*;
use bevy_ui::{ComputedNode, IgnoreScroll, UiGlobalTransform};

use crate::widgets::{ScreenColors, part, show};

/// On the mark; the list is its parent.
#[derive(Component, Debug)]
pub struct ScrollMark;

const WIDTH: f32 = 3.0; // tunables: const (layout, the bar at a focused row's edge)

/// Gives the scrolling node `list` its mark.
pub fn spawn(commands: &mut Commands, list: Entity, colors: &ScreenColors) -> Entity {
    let node = Node { display: Display::None, position_type: PositionType::Absolute, right: Val::Px(0.0), width: Val::Px(WIDTH), ..Node::default() };
    let still = IgnoreScroll(BVec2::TRUE);
    commands.spawn((part("sf-scroll-mark"), ScrollMark, node, still, BackgroundColor(colors.muted), Pickable::IGNORE, ChildOf(list))).id()
}

/// Where the mark begins and how long it is, percent of the list; `None` while all of it is in sight.
fn place(shown: f32, whole: f32, scrolled: f32) -> Option<[f32; 2]> {
    // Less than a pixel is rounding.
    (shown > 0.0 && whole > shown + 1.0).then(|| [scrolled.clamp(0.0, whole - shown) / whole * 100.0, shown / whole * 100.0])
}

/// Run condition: a list with a mark was laid out anew or scrolled.
pub(crate) fn moved(marks: Query<&ChildOf, With<ScrollMark>>, lists: Query<(), Changed<ComputedNode>>) -> bool {
    marks.iter().any(|list| lists.contains(list.parent()))
}

/// The list is as long as its parts reach. Its own `content_size` is not asked: a text that may break inside a word reports far more height than it has.
pub(crate) fn sync(mut marks: Query<(&ChildOf, &mut Node), With<ScrollMark>>, lists: Query<&Children>, places: Query<(&ComputedNode, &UiGlobalTransform), Without<ScrollMark>>) {
    for (list, mut node) in &mut marks {
        let (Ok(parts), Ok((list, at))) = (lists.get(list.parent()), places.get(list.parent())) else { continue };
        let top = at.translation.y - list.size().y / 2.0;
        let ends = places.iter_many(parts).flatten().filter(|(part, _)| part.size().y > 0.0).map(|(part, at)| at.translation.y + part.size().y / 2.0);
        let whole = ends.fold(top, f32::max) - top + list.scroll_position.y;
        let place = place(list.size().y, whole, list.scroll_position.y);
        show(&mut node, place.is_some());
        let Some([top, height]) = place else { continue };
        let (top, height) = (Val::Percent(top), Val::Percent(height));
        if (node.top, node.height) != (top, height) {
            (node.top, node.height) = (top, height);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::place;

    #[test]
    fn the_mark_shows_the_part_in_sight() {
        assert_eq!(place(400.0, 400.0, 0.0), None, "all of it is there");
        assert_eq!(place(0.0, 400.0, 0.0), None, "not laid out");
        assert_eq!(place(400.0, 1600.0, 0.0), Some([0.0, 25.0]));
        assert_eq!(place(400.0, 1600.0, 1200.0), Some([75.0, 25.0]), "at the end");
        assert_eq!(place(400.0, 1600.0, 9000.0), Some([75.0, 25.0]), "never past it");
    }
}
