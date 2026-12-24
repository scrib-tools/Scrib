//! A thin mark at the right edge of a list that holds more than it shows: how much of it is in sight, and where. It is only looked at (the wheel, the
//! stick and the focus move the list) and is not there while everything fits.
//!
//! **No screen asks for it:** every node with a `ScrollArea` on a screen gets one as its last child the first time it is too long. A page of the book reader has none:
//! it turns, and the line of keys says so. The same measure keeps the wheel from scrolling past the last row.

use bevy_ecs::prelude::*;
use bevy_math::BVec2;
use bevy_picking::Pickable;
use bevy_ui::prelude::*;
use bevy_ui::{ComputedNode, IgnoreScroll, ScrollPosition, UiGlobalTransform};
use bevy_ui_widgets::ScrollArea;
use sf_ui_bevy::{RichReader, UiScreenRoot};

use crate::screen_of;
use crate::widgets::{ScreenColors, part, show};

/// On the mark; the list is its parent.
#[derive(Component, Debug)]
pub struct ScrollMark;

const WIDTH: f32 = 3.0; // tunables: const (layout, the bar at a focused row's edge)

fn spawn(commands: &mut Commands, list: Entity, colors: &ScreenColors) {
    let node = Node { position_type: PositionType::Absolute, right: Val::Px(0.0), width: Val::Px(WIDTH), ..Node::default() };
    let still = IgnoreScroll(BVec2::TRUE);
    commands.spawn((part("sf-scroll-mark"), ScrollMark, node, still, BackgroundColor(colors.muted), Pickable::IGNORE, ChildOf(list)));
}

/// Where the mark begins and how long it is, percent of the list; `None` while all of it is in sight.
fn place(shown: f32, whole: f32, scrolled: f32) -> Option<[f32; 2]> {
    // Less than a pixel is rounding.
    (shown > 0.0 && whole > shown + 1.0).then(|| [scrolled.clamp(0.0, whole - shown) / whole * 100.0, shown / whole * 100.0])
}

type LaidOut = (With<ScrollArea>, Or<(Changed<ComputedNode>, Changed<Children>)>);

/// Run condition: a scrolling list was laid out anew or scrolled, or a rebuilt list lost its mark. A list that took new rows is measured once more after they
/// were laid out: it may be as large as before.
pub(crate) fn moved(lists: Query<(), LaidOut>, mut gone: RemovedComponents<ScrollMark>, mut again: Local<bool>) -> bool {
    let now = !lists.is_empty() || gone.read().count() > 0;
    std::mem::replace(&mut *again, now) || now
}

type Lists<'w, 's> = Query<'w, 's, (Entity, &'static ComputedNode, &'static UiGlobalTransform, &'static Children, Option<&'static mut ScrollPosition>), With<ScrollArea>>;

/// The list is as long as its parts reach. Its own `content_size` is not asked: a text that may break inside a word reports far more height than it has.
pub(crate) fn sync(
    mut commands: Commands,
    colors: Res<ScreenColors>,
    mut lists: Lists,
    mut marks: Query<(Entity, Option<&ChildOf>, &mut Node), With<ScrollMark>>,
    parts: Query<(&ComputedNode, &UiGlobalTransform), Without<ScrollMark>>,
    parents: Query<&ChildOf>,
    (screens, books): (Query<(), With<UiScreenRoot>>, Query<(), With<RichReader>>),
) {
    // A list that put its rows in another order let go of everything else in it.
    for (mark, ..) in marks.iter().filter(|(_, list, _)| list.is_none()) {
        commands.entity(mark).despawn();
    }
    for (list, node, at, children, scroll) in &mut lists {
        let (shown, scrolled) = (node.size().y, node.scroll_position.y);
        let top = at.translation.y - shown / 2.0;
        let ends = parts.iter_many(children).flatten().filter(|(part, _)| part.size().y > 0.0).map(|(part, at)| at.translation.y + part.size().y / 2.0);
        let whole = ends.fold(top, f32::max) - top + scrolled + node.padding().max_inset.y;
        // Only what is really scrolled: a place asked for this frame is not laid out yet.
        let last = (whole - shown).max(0.0);
        if shown > 0.0
            && scrolled > last + 1.0
            && let Some(mut scroll) = scroll
        {
            scroll.y = scroll.y.min(last * node.inverse_scale_factor());
        }
        let place = place(shown, whole, scrolled);
        let mark = children.iter().find(|child| marks.contains(*child));
        let Some(mark) = mark else {
            if place.is_some() && screen_of(list, &parents, |e| screens.contains(e)).is_some() && screen_of(list, &parents, |e| books.contains(e)).is_none() {
                spawn(&mut commands, list, &colors);
            }
            continue;
        };
        let Ok((.., mut node)) = marks.get_mut(mark) else { continue };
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
