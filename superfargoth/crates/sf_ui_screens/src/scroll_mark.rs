//! A thin mark at the right edge of a list that holds more than it shows: how much of it is in sight, and where. It is only looked at (the wheel, the
//! stick and the focus move the list) and is not there while everything fits.
//!
//! **No screen asks for it:** every node with a `ScrollArea` on a screen gets one as its last child the first time it is too long. A page of the book reader has none:
//! it turns, and the line of keys says so. The same measure keeps the wheel from scrolling past the last row, and a list of the kit from standing still with half a
//! line at an edge ([`WholeLines`]).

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

/// On a list of lines ([`crate::kit::list`]): at rest it begins and ends at a whole one. While it glides nothing is held.
#[derive(Component, Debug, Default)]
pub struct WholeLines {
    /// Taken off the list's lower end now, in the interface's pixels.
    cut: f32,
    /// The [`ScrollPosition`] when last looked at, whole or not.
    seen: f32,
    /// How far it was scrolled when it last came to rest; the window's pixels.
    rest: f32,
}

/// On a part of such a list that is a section with lines of its own, however low it is: without it a section of up to half the list's room counts as one line and is
/// hidden whole where it does not fit.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct Section;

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

/// Where a list of `room` scrolled to `at` comes to rest, and how much of the room it leaves empty below its last whole line. `lines` are the upper and lower
/// ends from the list's beginning, in order of the upper ones; `up` when it was moved up. A line of more than half the room (a long text) may be cut: hiding it
/// would leave a hole. Lines may stand beside each other: an edge that would have to move by more than half the room to cut none of them stays.
fn whole(lines: &[[f32; 2]], room: f32, at: f32, up: bool) -> [f32; 2] {
    // The line an edge cuts, of those that may not be cut.
    let cut = |edge: f32| lines.iter().find(|line| line[1] - line[0] <= room / 2.0 && line[0] < edge - 1.0 && line[1] > edge + 1.0);
    // `edge` moved to where it cuts none.
    let clear = |edge: f32, up: bool| {
        let mut to = edge;
        while let Some(line) = cut(to) {
            to = if up { line[0] } else { line[1] };
            if (to - edge).abs() > room / 2.0 {
                return edge;
            }
        }
        to
    };
    let mut from = clear(at, up);
    if from > at {
        // Over the gap to the next line.
        from = lines.iter().map(|line| line[0]).find(|top| *top >= from - 1.0).unwrap_or(from);
    }
    let end = from + room;
    let last = lines.iter().map(|line| line[1]).fold(0.0, f32::max);
    let edge = clear(end, true);
    let shown = if edge < end {
        lines.iter().map(|line| line[1]).filter(|bottom| *bottom <= edge + 1.0).fold(from, f32::max)
    } else if from > 0.0 && last < end {
        // Moved on to a whole line at the very end: the list ends with its last one.
        last
    } else {
        end
    };
    // Never all of it: a list without a whole line keeps its room.
    [from, if shown > from + 1.0 { (end - shown).max(0.0) } else { 0.0 }]
}

type Parts<'w, 's> = Query<'w, 's, (&'static ComputedNode, &'static UiGlobalTransform), Without<ScrollMark>>;
type Boxes<'w, 's> = Query<'w, 's, (&'static Node, &'static Children, Has<Section>), (Without<ScrollArea>, Without<ScrollMark>)>;

/// Whether a tall part of a list is a group of lines and not one line.
pub(crate) fn gives_its_lines(node: &Node) -> bool {
    node.display == Display::Flex && (node.flex_direction == FlexDirection::Column || node.flex_wrap == FlexWrap::Wrap)
}

/// The upper and lower ends of a list's lines from `top`, in order of the upper ones. A [`Section`], a column of more than half the `room`, or a line
/// of such columns that wraps, gives its own lines instead.
fn lines_of(of: &Children, top: f32, room: f32, parts: &Parts, boxes: &Boxes) -> Vec<[f32; 2]> {
    let mut lines = Vec::new();
    let mut open: Vec<Entity> = of.iter().collect();
    while let Some(line) = open.pop() {
        let Ok((node, at)) = parts.get(line) else { continue };
        let height = node.size().y;
        let inner = boxes.get(line).ok().filter(|(node, _, section)| *section || height > room / 2.0 && gives_its_lines(node));
        if let Some((_, inner, _)) = inner {
            open.extend(inner.iter());
        } else if height > 0.0 {
            lines.push([-0.5, 0.5].map(|half| at.translation.y + height * half - top));
        }
    }
    lines.sort_by(|a, b| a[0].total_cmp(&b[0]));
    lines
}

type LaidOut = (With<ScrollArea>, Or<(Changed<ComputedNode>, Changed<Children>, Changed<ScrollPosition>)>);

/// Run condition: a scrolling list was laid out anew or scrolled, or a rebuilt list lost its mark. A list that took new rows is measured once more after they
/// were laid out: it may be as large as before.
pub(crate) fn moved(lists: Query<(), LaidOut>, mut gone: RemovedComponents<ScrollMark>, mut again: Local<bool>) -> bool {
    let now = !lists.is_empty() || gone.read().count() > 0;
    std::mem::replace(&mut *again, now) || now
}

type List = (Entity, &'static ComputedNode, &'static UiGlobalTransform, &'static Children, Option<&'static mut ScrollPosition>, Option<(&'static mut WholeLines, &'static mut Node)>);
type Lists<'w, 's> = Query<'w, 's, List, (With<ScrollArea>, Without<ScrollMark>)>;

/// The list is as long as its parts reach. Its own `content_size` is not asked: a text that may break inside a word reports far more height than it has.
pub(crate) fn sync(
    mut commands: Commands,
    colors: Res<ScreenColors>,
    mut lists: Lists,
    mut marks: Query<(Entity, Option<&ChildOf>, &mut Node), With<ScrollMark>>,
    (parts, boxes): (Parts, Boxes),
    parents: Query<&ChildOf>,
    (screens, books): (Query<(), With<UiScreenRoot>>, Query<(), With<RichReader>>),
) {
    // A list that put its rows in another order let go of everything else in it.
    for (mark, ..) in marks.iter().filter(|(_, list, _)| list.is_none()) {
        commands.entity(mark).despawn();
    }
    for (list, node, at, children, mut scroll, lines) in &mut lists {
        let (shown, scrolled) = (node.size().y, node.scroll_position.y);
        let top = at.translation.y - shown / 2.0;
        let ends = parts.iter_many(children).flatten().filter(|(part, _)| part.size().y > 0.0).map(|(part, at)| at.translation.y + part.size().y / 2.0);
        // Scrolled past all of it, its parts end above its top: it comes back in one step, not a screen a frame.
        let whole = ends.reduce(f32::max).unwrap_or(top) - top + scrolled + node.padding().max_inset.y;
        // Only what is really scrolled: a place asked for this frame is not laid out yet.
        let last = (whole - shown).max(0.0);
        if shown > 0.0
            && scrolled > last + 1.0
            && let Some(scroll) = scroll.as_mut()
        {
            scroll.y = scroll.y.min(last * node.inverse_scale_factor());
        }
        if shown > 0.0
            && let (Some(scroll), Some((mut kept, mut style))) = (scroll.as_mut(), lines)
        {
            let scale = node.inverse_scale_factor();
            // Any change: a stick held lightly moves it by less than a pixel a frame.
            let moving = kept.seen.to_bits() != scroll.y.to_bits();
            kept.seen = scroll.y;
            let room = shown + kept.cut / scale;
            let (to, cut) = if moving {
                // Measured once more when it stands.
                (scrolled, kept.cut / scale)
            } else if whole > room + 1.0 {
                let lines = lines_of(children, top - scrolled, room, &parts, &boxes);
                self::whole(&lines, room, scrolled, scrolled < kept.rest - 1.0).into()
            } else {
                (0.0, 0.0)
            };
            if !moving {
                kept.rest = to;
            }
            if (to - scrolled).abs() > 1.0 {
                // The layout rounds down.
                scroll.y = (to + 0.5) * scale;
                kept.seen = scroll.y;
            }
            if (cut * scale - kept.cut).abs() > 0.5 * scale {
                kept.cut = cut * scale;
                style.margin.bottom = Val::Px(kept.cut);
            }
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
    use super::{place, whole};

    #[test]
    fn the_mark_shows_the_part_in_sight() {
        assert_eq!(place(400.0, 400.0, 0.0), None, "all of it is there");
        assert_eq!(place(0.0, 400.0, 0.0), None, "not laid out");
        assert_eq!(place(400.0, 1600.0, 0.0), Some([0.0, 25.0]));
        assert_eq!(place(400.0, 1600.0, 1200.0), Some([75.0, 25.0]), "at the end");
        assert_eq!(place(400.0, 1600.0, 9000.0), Some([75.0, 25.0]), "never past it");
    }

    #[test]
    fn a_list_at_rest_begins_and_ends_at_a_whole_line() {
        let rows: Vec<[f32; 2]> = (0..10u8).map(|i| [f32::from(i) * 40.0, f32::from(i + 1) * 40.0]).collect();
        let rests = |lines: &[[f32; 2]], [room, at]: [f32; 2], up: bool, to: [f32; 2]| whole(lines, room, at, up).iter().zip(to).all(|(a, b)| (a - b).abs() < 1e-3);
        assert!(rests(&rows, [220.0, 0.0], false, [0.0, 20.0]), "the sixth is not begun");
        assert!(rests(&rows, [200.0, 0.0], false, [0.0, 0.0]), "five fit");
        assert!(rests(&rows, [220.0, 50.0], false, [80.0, 20.0]), "moved down: on to the next");
        assert!(rests(&rows, [220.0, 50.0], true, [40.0, 20.0]), "moved up: back to its beginning");
        assert!(rests(&rows, [220.0, 180.0], false, [200.0, 20.0]), "the end: the last five");
        assert!(rests(&rows, [60.0, 50.0], false, [50.0, 0.0]), "a line larger than half the room is cut");
        assert!(rests(&[[0.0, 40.0], [40.0, 900.0]], [200.0, 0.0], false, [0.0, 0.0]), "so is a long text");
        assert!(rests(&[[24.0, 40.0], [48.0, 88.0], [88.0, 128.0]], [100.0, 0.0], false, [0.0, 12.0]), "room above a heading stays");
        assert!(rests(&[], [100.0, 0.0], false, [0.0, 0.0]));
        // Two columns beside each other, the second with a line of twice the height.
        let beside = [[0.0, 40.0], [0.0, 40.0], [40.0, 80.0], [40.0, 120.0], [80.0, 120.0], [120.0, 160.0], [120.0, 160.0]];
        assert!(rests(&beside, [170.0, 0.0], false, [0.0, 0.0]), "all of it fits");
        let wrapped = [[0.0, 40.0], [0.0, 40.0], [40.0, 80.0], [40.0, 80.0], [80.0, 120.0], [80.0, 150.0], [120.0, 160.0]];
        assert!(rests(&wrapped, [142.0, 0.0], false, [0.0, 62.0]), "a line of three rows waits with the one beside it");
        assert!(rests(&beside, [161.0, 60.0], false, [120.0, 121.0]), "both columns go on to a line that begins in both");
        let long = [&beside[..], &[[160.0, 200.0]]].concat();
        assert!(rests(&long, [180.0, 0.0], false, [0.0, 20.0]));
        let stairs: Vec<[f32; 2]> = (0..20u8).map(|i| [f32::from(i) * 20.0, f32::from(i) * 20.0 + 40.0]).collect();
        assert!(rests(&stairs, [210.0, 0.0], false, [0.0, 0.0]), "no edge without a cut line near: it stays, and hides nothing");
    }
}
