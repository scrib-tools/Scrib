//! Finds text one cannot read whole on the laid-out screen: cut by a box, hanging out of its box, or off the screen. What one can scroll to is fine.
//! It does not see text over other text, colours, or a picture over a text.

use std::fmt::Write;

use bevy_camera::visibility::Visibility;
use bevy_ecs::prelude::*;
use bevy_math::{Rect, Vec2};
use bevy_text::{ComputedTextBlock, EditableText, LineBreak, TextLayout, TextLayoutInfo, TextSpan};
use bevy_ui::prelude::{Display, Node, PositionType, Text};
use bevy_ui::{ComputedNode, OverflowAxis, UiGlobalTransform};
use sf_ui_bevy::{ReaderFragment, ReaderTail};

/// Rounding of the layout, in physical pixels.
const SLACK: f32 = 1.0; // tunables: const (rounding)

/// What is wrong with a text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ClipKind {
    /// Bigger than its own node, which something keeps small.
    Squeezed,
    /// Hangs out of a box that does not hide it.
    Spilled,
    /// Partly or wholly hidden by a box that clips.
    Clipped,
    /// Out of the screen.
    OffScreen,
}

/// One text one cannot read whole.
#[derive(Clone, Debug)]
pub struct ClipFault {
    pub kind: ClipKind,
    /// The text's node, or the nearest named one around it.
    pub node: String,
    /// The box it is too big for.
    pub inside: String,
    pub words: String,
    /// Physical pixels too many, across and down.
    pub over: Vec2,
}

/// The part name or class of `entity`, else of the nearest node around it.
fn name_of(world: &World, mut entity: Entity) -> String {
    loop {
        let class = world.get::<sf_ui_css::UiClass>(entity).and_then(|c| c.0.split_whitespace().next()).map(str::to_owned);
        let part = world.get::<sf_ui_bevy::UiPart>(entity).map(|p| p.0.to_owned()).filter(|p| !p.is_empty());
        if let Some(name) = part.or(class).or_else(|| world.get::<Name>(entity).map(ToString::to_string)) {
            return name;
        }
        match world.get::<ChildOf>(entity) {
            Some(up) => entity = up.parent(),
            None => return "?".into(),
        }
    }
}

fn rect_of(world: &World, entity: Entity) -> Option<Rect> {
    let (at, node) = (world.get::<UiGlobalTransform>(entity)?, world.get::<ComputedNode>(entity)?);
    Some(Rect::from_center_size(at.translation, node.size() * at.matrix2.x_axis.x.abs()))
}

/// Whether nothing around `entity`, itself included, is switched off.
fn is_shown(world: &World, entity: Entity) -> bool {
    let mut seen = None;
    let mut at = Some(entity);
    while let Some(e) = at {
        if world.get::<Node>(e).is_some_and(|n| n.display == Display::None) {
            return false;
        }
        match world.get::<Visibility>(e) {
            Some(Visibility::Hidden) => seen = seen.or(Some(false)),
            Some(Visibility::Visible) => seen = seen.or(Some(true)),
            _ => {}
        }
        at = world.get::<ChildOf>(e).map(ChildOf::parent);
    }
    seen.unwrap_or(true)
}

/// The texts with something to read in them that are not switched off.
pub fn shown_texts(world: &mut World) -> Vec<Entity> {
    let mut texts = world.query_filtered::<(Entity, &TextLayoutInfo), (With<ComputedNode>, Or<(With<Text>, With<EditableText>)>)>();
    let texts: Vec<Entity> = texts.iter(world).filter(|(_, l)| !l.glyphs.is_empty()).map(|(e, _)| e).collect();
    texts.into_iter().filter(|e| is_shown(world, *e)).collect()
}

/// Every text of the world one cannot read whole on a screen of `screen` physical pixels.
pub fn clip_faults(world: &mut World, screen: Vec2) -> Vec<ClipFault> {
    shown_texts(world).into_iter().filter_map(|e| fault_of(world, e, screen)).collect()
}

/// One line of a text as it is drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct DrawnLine {
    /// Its bytes in the text.
    pub range: std::ops::Range<usize>,
    /// Physical pixels, without the space it breaks at.
    pub width: f32,
}

/// The lines of the text `entity` as `bevy_ui`'s `text_system` draws them. [`ComputedTextBlock::buffer`] alone does not say: measuring
/// breaks its lines at other widths, and they stay so when the node comes out as it was (`TextMeasureInfo::compute_size`, `bevy_text` 0.20.1).
pub fn drawn_lines(world: &World, entity: Entity) -> Vec<DrawnLine> {
    let (Some(block), Some(node)) = (world.get::<ComputedTextBlock>(entity), world.get::<ComputedNode>(entity)) else { return Vec::new() };
    let wraps = world.get::<TextLayout>(entity).is_none_or(|t| t.linebreak != LineBreak::NoWrap);
    let mut lines = block.buffer().clone();
    lines.break_all_lines(wraps.then(|| node.content_box().width()));
    lines.lines().map(|l| DrawnLine { range: l.text_range(), width: l.metrics().advance - l.metrics().trailing_whitespace }).collect()
}

fn fault_of(world: &World, entity: Entity, screen: Vec2) -> Option<ClipFault> {
    let layout = world.get::<TextLayoutInfo>(entity)?;
    let node = world.get::<ComputedNode>(entity)?;
    let scale = world.get::<UiGlobalTransform>(entity)?.matrix2.x_axis.x.abs();
    let fault = |kind, inside: String, over: Vec2| {
        let words = world.get::<Text>(entity).map(|t| t.0.clone()).unwrap_or_default();
        Some(ClipFault { kind, node: name_of(world, entity), inside, words: words.chars().take(40).collect(), over })
    };
    let content = node.content_box();
    let mut ink = layout.size;
    if world.get::<EditableText>(entity).is_some() {
        // A field one types in scrolls along its line.
        ink.x = ink.x.min(content.width());
    } else {
        // The space a line breaks at hangs out of the box unseen, and the layout's size counts it.
        ink.x = ink.x.min(drawn_lines(world, entity).iter().map(|l| l.width).fold(0.0, f32::max));
        ink.y = ink.y.min(read_height(world, entity).unwrap_or(f32::INFINITY));
    }
    let over = (ink - content.size()).max(Vec2::ZERO);
    if over.max_element() > SLACK {
        return fault(ClipKind::Squeezed, name_of(world, entity), over);
    }
    // The ink stands at the top of its node; across it may be anywhere in it.
    let own = rect_of(world, entity)?;
    let min = own.center() + content.min * scale;
    let mut rect = Rect::from_corners(min, min + Vec2::new(content.width(), ink.y) * scale);
    let mut child = entity;
    while let Some(up) = world.get::<ChildOf>(child).map(ChildOf::parent) {
        let (Some(bounds), Some(style)) = (rect_of(world, up), world.get::<Node>(up)) else { break };
        let placed = world.get::<Node>(child).is_some_and(|n| n.position_type == PositionType::Absolute);
        let over = (bounds.min - rect.min).max(rect.max - bounds.max).max(Vec2::ZERO);
        for (axis, overflow) in [style.overflow.x, style.overflow.y].into_iter().enumerate() {
            if overflow == OverflowAxis::Scroll {
                // One can bring it into view: from here on the view itself must be on the screen.
                let line = world.get::<ComputedTextBlock>(entity).map_or(0.0, first_line) * scale;
                if axis == 1 && bounds.height() + SLACK < line {
                    return fault(ClipKind::Clipped, name_of(world, up), Vec2::new(0.0, line - bounds.height()));
                }
                (rect.min[axis], rect.max[axis]) = (bounds.min[axis], bounds.max[axis]);
            } else if over[axis] > SLACK {
                let mut by = Vec2::ZERO;
                by[axis] = over[axis];
                if overflow != OverflowAxis::Visible {
                    return fault(ClipKind::Clipped, name_of(world, up), by);
                } else if !placed {
                    return fault(ClipKind::Spilled, name_of(world, up), by);
                }
            }
        }
        child = up;
    }
    let over = (-rect.min).max(rect.max - screen).max(Vec2::ZERO);
    if over.max_element() > SLACK { fault(ClipKind::OffScreen, "the screen".into(), over) } else { None }
}

/// How high the lines of a page's text are that one reads: a book's reader draws the start of the next page below them, unseen
/// ([`ReaderTail`]).
fn read_height(world: &World, entity: Entity) -> Option<f32> {
    world.get::<ReaderFragment>(entity)?;
    let spans = world.get::<Children>(entity)?.iter().filter(|c| world.get::<ReaderTail>(*c).is_none());
    let read: usize = spans.filter_map(|c| world.get::<TextSpan>(c)).map(|t| t.0.len()).sum();
    let block = world.get::<ComputedTextBlock>(entity)?;
    Some(block.buffer().lines().filter(|l| l.text_range().start < read).map(|l| l.metrics().line_height).sum())
}

fn first_line(block: &ComputedTextBlock) -> f32 {
    block.buffer().lines().next().map_or(0.0, |l| l.metrics().line_height)
}

/// Every node's place and size, one line each, in tree order: to compare a screen before and after a change of its boxes.
pub fn places(world: &mut World) -> String {
    let mut roots = world.query_filtered::<Entity, (With<Node>, Without<ChildOf>)>();
    let mut open: Vec<(Entity, usize)> = roots.iter(world).map(|e| (e, 0)).collect();
    let mut out = String::new();
    while let Some((e, depth)) = open.pop() {
        if let Some(r) = rect_of(world, e) {
            let words: String = world.get::<Text>(e).map(|t| t.0.chars().take(24).collect()).unwrap_or_default();
            let _ = writeln!(out, "{:depth$}{} {:.2} {:.2} {:.2}x{:.2} {words:?}", "", name_of(world, e), r.min.x, r.min.y, r.width(), r.height());
        }
        open.extend(world.get::<Children>(e).into_iter().flatten().rev().map(|c| (*c, depth + 1)));
    }
    out
}
