//! The rows of a creation step ([`ChargenBody::Rows`]): a choice between two arrows, a slider under its words, a button. What a row
//! is about, its words and its value are the app's; the screen only moves a slider at once and says what the player asked for.
//!
//! - **Keys and pad**: up and down walk the rows, left and right change a choice or a slider, Confirm steps a choice on and presses a
//!   button ([`ChargenScreen::navigate`], [`ChargenScreen::activate`]).
//! - **Mouse**: the arrows of a choice, a slider dragged or its track pressed.
//!
//! Parts: `sf-chargen-row`, `-row-line`, `-stepper`, `-less`, `-more`, `-slider`, `-thumb` (each `sf-chargen-..`), `sf-row-value`.

use std::mem::Discriminant;

use bevy_ecs::prelude::*;
use bevy_text::Justify;
use bevy_ui::prelude::*;
use bevy_ui_widgets::{Activate, SliderRange, SliderStep, SliderValue, ValueChange};
use sf_ui_bevy::{ScreenStackRes, UiScreenRoot};

use crate::chargen_screen::{ChargenBody, ChargenIntent, ChargenPart, ChargenScreen, ChargenScreenEvent, entry_row, half};
use crate::kit::GAP;
use crate::labels::ScreenLabels;
use crate::widgets::{ScreenColors, StatBar, breaks_as_measured, line, part, set_label, spawn_button, spawn_slider, text_px, thumb_left};
use crate::{on_target, screen_of};

/// The room the words of a choice ask for, and its arrows with the value the same (px): with less than both, the arrows go on a line below
/// (as an options row does), or the value would stand there letter under letter.
const CHOICE_HALF: f32 = 140.0; // tunables: const (UI layout width, px)

/// What a row is, and what it stands on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ChargenRowKind {
    /// One of several; the app knows which, the row shows its name ([`ChargenRow::value`]).
    Choice,
    /// `at` within `range`; `step` is what a key moves it by, and the grid it stands on from the range's start (0: none).
    Slider { at: f32, range: (f32, f32), step: f32 },
    Button,
}

/// One row of a step ([`ChargenBody::Rows`]), worded by the app.
#[derive(Clone, Debug, PartialEq)]
pub struct ChargenRow {
    pub label: String,
    /// What it stands on, in words; may be empty.
    pub value: String,
    pub kind: ChargenRowKind,
}

/// Which node a row needs: another page's, or another kind's, is a new one. A new value never is, or a drag would break.
pub(crate) type RowPlace = (usize, Discriminant<ChargenRowKind>);

/// `to` as a slider can stand: within `range`, on the grid of `step` from its start; the end is always reached.
fn snapped(to: f32, (low, high): (f32, f32), step: f32) -> f32 {
    if to.is_nan() || to <= low || high <= low {
        low
    } else if to >= high {
        high
    } else if step > 0.0 {
        (low + ((to - low) / step).round() * step).min(high)
    } else {
        to
    }
}

impl ChargenScreen {
    /// The page of the open step's rows, if it has any.
    pub(crate) fn page(&self) -> Option<usize> {
        match self.body() {
            Some(ChargenBody::Rows { page, .. }) => Some(*page),
            _ => None,
        }
    }

    pub(crate) fn row(&self, row: usize) -> Option<&ChargenRow> {
        match self.body() {
            Some(ChargenBody::Rows { rows, .. }) => rows.get(row),
            _ => None,
        }
    }

    pub(crate) fn place(&self, part: ChargenPart) -> Option<RowPlace> {
        let ChargenPart::Row(row) = part else { return None };
        Some((self.page()?, std::mem::discriminant(&self.row(row)?.kind)))
    }

    /// The focused row that left and right change; on a button they are the step's.
    pub(crate) fn changing_row(&self) -> Option<usize> {
        let Some(ChargenPart::Row(row)) = self.focus() else { return None };
        self.row(row).is_some_and(|r| r.kind != ChargenRowKind::Button).then_some(row)
    }

    /// Left (-1) or right (1) on a row.
    pub(crate) fn change_row(&mut self, row: usize, by: i32) -> Option<ChargenIntent> {
        match self.row(row)?.kind {
            ChargenRowKind::Choice => Some(ChargenIntent::Step { tab: self.tab(), row, by }),
            #[allow(clippy::cast_precision_loss, reason = "one step")]
            ChargenRowKind::Slider { at, step, .. } => self.slide(row, at + step * by as f32),
            ChargenRowKind::Button => None,
        }
    }

    /// Row `row` stands at `to` from now on, as near as it can: the app's answer comes a frame later. `None`: it stood there.
    pub(crate) fn slide(&mut self, row: usize, to: f32) -> Option<ChargenIntent> {
        let tab = self.tab();
        let Some(ChargenBody::Rows { rows, .. }) = self.model.tabs.get_mut(tab).map(|t| &mut t.body) else { return None };
        let ChargenRowKind::Slider { at, range, step } = &mut rows.get_mut(row)?.kind else { return None };
        let to = snapped(to, *range, *step);
        #[allow(clippy::float_cmp, reason = "the same place on the grid")]
        (std::mem::replace(at, to) != to).then_some(ChargenIntent::Slide { tab, row, to })
    }

    /// Confirm on a row, or a click.
    pub(crate) fn press_row(&self, row: usize) -> Option<ChargenIntent> {
        let tab = self.tab();
        match self.row(row)?.kind {
            ChargenRowKind::Choice => Some(ChargenIntent::Step { tab, row, by: 1 }),
            ChargenRowKind::Slider { .. } => None,
            ChargenRowKind::Button => Some(ChargenIntent::Press { tab, row }),
        }
    }
}

/// An arrow of a choice.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RowArrow {
    pub row: usize,
    pub by: i32,
}

/// The slider of a row.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RowSlider(pub usize);

/// What of a row changes with its model.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RowNodes {
    /// What has the focus.
    pub button: Entity,
    label: Entity,
    value: Entity,
    /// The slider and its thumb.
    slider: Option<(Entity, Entity)>,
}

fn slider_parts(at: f32, (low, high): (f32, f32), step: f32) -> (StatBar, (SliderRange, SliderStep, SliderValue)) {
    (StatBar { current: at - low, max: high - low, kind: String::new() }, (SliderRange::new(low, high), SliderStep(step), SliderValue(at)))
}

/// Row `index`, without its words: [`sync_row`] writes them.
pub(crate) fn spawn_row(commands: &mut Commands, list: Entity, index: usize, kind: ChargenRowKind, labels: &ScreenLabels, colors: &ScreenColors) -> RowNodes {
    let made = entry_row(commands, list, "sf-chargen-row", true, colors);
    commands.entity(made.button).insert(ChargenPart::Row(index));
    let mut slider = None;
    match kind {
        ChargenRowKind::Choice => {
            // The arrows close around the value, in the value's share of the row.
            let holder = commands.spawn((part("sf-chargen-stepper"), Node { column_gap: text_px(GAP[0]), ..line() }, ChildOf(made.button))).id();
            let asks = |mut node: Mut<Node>| {
                half(node.reborrow());
                node.flex_basis = text_px(CHOICE_HALF);
            };
            commands.entity(holder).entry::<Node>().and_modify(asks);
            commands.entity(made.label).entry::<Node>().and_modify(asks);
            commands.entity(made.button).entry::<Node>().and_modify(|mut node| {
                node.flex_wrap = FlexWrap::Wrap;
                node.row_gap = text_px(GAP[0]);
            });
            let arrow = |commands: &mut Commands, name, text: &str, by| {
                let (arrow, _) = spawn_button(commands, None, name, text, colors);
                commands.entity(arrow).insert(RowArrow { row: index, by });
                arrow
            };
            let less = arrow(commands, "sf-chargen-less", &labels.prev, -1);
            let more = arrow(commands, "sf-chargen-more", &labels.next, 1);
            let (text, rounding) = breaks_as_measured();
            commands.entity(made.value).insert((text.with_justify(Justify::Center), rounding)).entry::<Node>().and_modify(|mut node| {
                node.margin = UiRect::ZERO;
                node.min_width = Val::Px(0.0);
            });
            commands.entity(holder).add_children(&[less, made.value, more]);
        }
        ChargenRowKind::Slider { at, range, step } => {
            // The words and the value over it: beside them it would be too short to aim at.
            commands.entity(made.button).entry::<Node>().and_modify(|mut node| {
                node.flex_direction = FlexDirection::Column;
                node.align_items = AlignItems::Stretch;
                node.row_gap = text_px(GAP[0]);
            });
            let words = commands.spawn((part("sf-chargen-row-line"), Node { flex_shrink: 0.0, ..Node::default() }, ChildOf(made.button))).id();
            commands.entity(words).add_children(&[made.label, made.value]);
            let (bar, widget) = slider_parts(at, range, step);
            let (bar, thumb) = spawn_slider(commands, made.button, ["sf-chargen-slider", "sf-chargen-thumb"], bar, widget, colors);
            commands.entity(bar).insert(RowSlider(index)).entry::<Node>().and_modify(|mut node| {
                node.width = Val::Percent(100.0);
                node.flex_shrink = 0.0;
                // The thumb stands out over the track.
                node.margin = UiRect::vertical(text_px(GAP[0]));
            });
            slider = Some((bar, thumb));
        }
        ChargenRowKind::Button => {}
    }
    RowNodes { button: made.button, label: made.label, value: made.value, slider }
}

/// `row` → its nodes. Writes only what changed.
pub(crate) fn sync_row(commands: &mut Commands, nodes: RowNodes, row: &ChargenRow, colors: &ScreenColors) {
    set_label(commands, nodes.label, row.label.clone(), colors.text);
    set_label(commands, nodes.value, row.value.clone(), colors.text);
    let (Some((slider, thumb)), ChargenRowKind::Slider { at, range, step }) = (nodes.slider, row.kind) else { return };
    commands.queue(move |world: &mut World| {
        let (bar, (range, step, value)) = slider_parts(at, range, step);
        let Ok(mut entity) = world.get_entity_mut(slider) else { return };
        if entity.get::<StatBar>() != Some(&bar) {
            entity.insert(bar);
        }
        if entity.get::<SliderRange>() != Some(&range) {
            entity.insert(range);
        }
        if entity.get::<SliderStep>().is_none_or(|s| s.0.to_bits() != step.0.to_bits()) {
            entity.insert(step);
        }
        if entity.get::<SliderValue>() != Some(&value) {
            entity.insert(value);
        }
        let left = thumb_left(range, value);
        if world.get::<Node>(thumb).is_some_and(|n| n.left != left)
            && let Some(mut node) = world.get_mut::<Node>(thumb)
        {
            node.left = left;
        }
    });
}

/// An arrow of a choice pressed.
pub(crate) fn on_row_arrow(
    activate: On<Activate>,
    arrows: Query<&RowArrow>,
    (parents, roots): (Query<&ChildOf>, Query<&UiScreenRoot>),
    stack: Res<ScreenStackRes>,
    mut screens: Query<&mut ChargenScreen>,
    mut out: MessageWriter<ChargenScreenEvent>,
) {
    let Ok(arrow) = arrows.get(activate.entity).copied() else { return };
    if !on_target(activate.entity, &parents, &roots, &stack) {
        return;
    }
    let Some(entity) = screen_of(activate.entity, &parents, |e| screens.contains(e)) else { return };
    let Ok(mut screen) = screens.get_mut(entity) else { return };
    screen.focus_row(arrow.row);
    out.write(ChargenScreenEvent { screen: entity, intent: ChargenIntent::Step { tab: screen.tab(), row: arrow.row, by: arrow.by } });
}

/// A slider dragged, or its track pressed.
pub(crate) fn on_row_slider(
    change: On<ValueChange<f32>>,
    sliders: Query<&RowSlider>,
    (parents, roots): (Query<&ChildOf>, Query<&UiScreenRoot>),
    stack: Res<ScreenStackRes>,
    mut screens: Query<&mut ChargenScreen>,
    mut out: MessageWriter<ChargenScreenEvent>,
    mut commands: Commands,
) {
    let Ok(RowSlider(row)) = sliders.get(change.source).copied() else { return };
    if !on_target(change.source, &parents, &roots, &stack) {
        return;
    }
    let Some(entity) = screen_of(change.source, &parents, |e| screens.contains(e)) else { return };
    let Ok(mut screen) = screens.get_mut(entity) else { return };
    screen.focus_row(row);
    if let Some(intent) = screen.slide(row, change.value) {
        out.write(ChargenScreenEvent { screen: entity, intent });
    }
    // At once, not at the next sync: a drag starts from the widget's value.
    if let Some(ChargenRowKind::Slider { at, .. }) = screen.row(row).map(|r| r.kind) {
        commands.entity(change.source).insert(SliderValue(at));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chargen_slider_stands_on_its_grid_and_reaches_its_ends() {
        let stands = |to| snapped(to, (-1.0, 1.0), 0.3);
        for (to, at) in [(-5.0, -1.0), (f32::NAN, -1.0), (-0.8, -0.7), (0.0, -0.1), (0.9, 0.8), (0.99, 1.0), (1.0, 1.0), (7.0, 1.0)] {
            assert!((stands(to) - at).abs() < 1e-5, "{to}: {} for {at}", stands(to));
        }
        assert!((snapped(0.37, (0.0, 1.0), 0.0) - 0.37).abs() < 1e-6, "no grid");
        assert!((snapped(0.37, (1.0, 1.0), 0.1) - 1.0).abs() < 1e-6, "no range");
    }
}
