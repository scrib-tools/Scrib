//! The icon grid (ui.md "As built (U5)" listed it as not done): the same rows as the list,
//! laid out `columns` to a grid row and virtualized by grid rows.
//!
//! Unreal's `UTileView` is a `UListView` whose entries are laid out in tiles; the same reuse
//! here: the visible stacks (tab, search and sort already applied) are chunked into grid rows,
//! held as a keyed `sf_ui::ListModel` (key = grid row index), and `sf_ui::VirtualList` windows,
//! scrolls and pools those rows exactly as it does list rows. Focus stays the inventory's keyed
//! focus ([`InventoryView::focus`]), so it survives sorting, filtering and a change of column
//! count; left/right move it by one stack, up/down by one grid row.

use sf_rpg::StackId;
use sf_ui::{UiValue, ViewModel, VirtualList};

use crate::view::InventoryView;

/// One grid row: the stacks in its cells, left to right (the last row may be short).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GridRow {
    pub stacks: Vec<StackId>,
}

impl ViewModel for GridRow {
    const KIND: &'static str = "inventory.grid_row";

    fn fields() -> &'static [&'static str] {
        &["cells"]
    }

    fn field(&self, name: &str) -> Option<UiValue> {
        (name == "cells")
            .then(|| UiValue::from(i64::try_from(self.stacks.len()).unwrap_or(i64::MAX)))
    }
}

/// A visible grid row this frame.
#[derive(Clone, Debug, PartialEq)]
pub struct GridRowBinding {
    /// Pool slot (row widget), stable while the row stays in the window.
    pub slot: usize,
    /// Grid row index.
    pub row: usize,
    /// Top relative to the viewport top.
    pub offset: f32,
    /// Its cells hold other stacks than last frame (cells also rebind on their own row
    /// versions, see [`InventoryView::rows`]).
    pub rebind: bool,
    pub stacks: Vec<StackId>,
}

/// What the grid shows this frame.
#[derive(Clone, Debug, PartialEq)]
pub struct GridFrame {
    pub rows: Vec<GridRowBinding>,
    /// Row slots that hold nothing now (hide them).
    pub released: Vec<usize>,
    pub columns: usize,
    /// Visible stacks (cells), not grid rows.
    pub len: usize,
    pub content_extent: f32,
    pub scroll: f32,
    /// The focused stack and its view index.
    pub focus: Option<(usize, StackId)>,
    /// Scrollbar thumb as `(start, length)` fractions; `None` when everything fits.
    pub thumb: Option<(f32, f32)>,
}

/// Grid layout and virtualization over an [`InventoryView`].
pub struct InventoryGrid {
    columns: usize,
    rows: sf_ui::ListModel<usize, GridRow>,
    nav: VirtualList<usize>,
    /// (list version, columns) the rows were chunked for.
    built: Option<(u64, usize)>,
    row_count: usize,
    /// Focus shown last (stack, the view's arrangement): the window follows it only when one of them changes.
    last_focus: Option<(StackId, u64)>,
    /// Where a wheel scroll is gliding to ([`Self::glide_by`]).
    glide: Option<f32>,
    /// The scrollbar thumb of the last frame.
    thumb: Option<(f32, f32)>,
}

impl InventoryGrid {
    /// `cell_extent` (grid row height) and `viewport` in layout units.
    pub fn new(columns: usize, cell_extent: f32, viewport: f32) -> Self {
        Self {
            columns: columns.max(1),
            rows: sf_ui::ListModel::new(),
            nav: VirtualList::new(cell_extent, viewport),
            built: None,
            row_count: 0,
            last_focus: None,
            glide: None,
            thumb: None,
        }
    }

    pub fn columns(&self) -> usize {
        self.columns
    }

    /// Cells per grid row (the viewport width over the cell width); the focused stack stays
    /// in view.
    pub fn set_columns(&mut self, columns: usize) {
        let columns = columns.max(1);
        if columns != self.columns {
            self.columns = columns;
            self.last_focus = None;
        }
    }

    pub fn cell_extent(&self) -> f32 {
        self.nav.row_extent()
    }

    pub fn set_cell_extent(&mut self, extent: f32) {
        self.nav.set_row_extent(extent);
    }

    pub fn viewport(&self) -> f32 {
        self.nav.viewport()
    }

    pub fn set_viewport(&mut self, extent: f32) {
        self.nav.set_viewport(extent);
    }

    pub fn scroll(&self) -> f32 {
        self.nav.scroll()
    }

    /// Mouse wheel, scrollbar: focus doesn't move.
    pub fn scroll_by(&mut self, delta: f32) {
        self.glide = None;
        self.nav.scroll_by(delta);
    }

    pub fn scroll_to(&mut self, offset: f32) {
        self.glide = None;
        self.nav.scroll_to(offset);
    }

    /// The wheel with a little inertia: the list eases to `delta` further on ([`Self::advance`]); notches add up.
    pub fn glide_by(&mut self, delta: f32) {
        let max = self.thumb.map_or(0.0, |(_, length)| self.nav.viewport() * (1.0 / length - 1.0));
        self.glide = Some((self.glide.unwrap_or(self.nav.scroll()) + delta).clamp(0.0, max));
    }

    /// Moves a glide on by `dt` seconds; `ease` is the time it takes to cover about two thirds of what is left (0: at once).
    pub fn advance(&mut self, dt: f32, ease: f32) {
        let Some(target) = self.glide else { return };
        let left = target - self.nav.scroll();
        if ease <= 0.0 || left.abs() < 0.5 {
            self.glide = None;
            self.nav.scroll_to(target);
        } else {
            self.nav.scroll_to(self.nav.scroll() + left * (1.0 - (-dt / ease).exp()));
        }
    }

    /// The scrollbar thumb as `(start, length)` fractions; `None` when everything fits.
    pub fn thumb(&self) -> Option<(f32, f32)> {
        self.thumb
    }

    /// Scrolls so that the thumb starts at the fraction `start` of its track (a dragged scrollbar).
    pub fn scroll_thumb_to(&mut self, start: f32) {
        if let Some((_, length)) = self.thumb {
            self.scroll_to(start.clamp(0.0, 1.0 - length) * self.nav.viewport() / length);
        }
    }

    /// Focuses a stack under the pointer (hover, click). It is on screen already, so the window stays where it is.
    pub fn point_at(&mut self, view: &mut InventoryView, stack: StackId) {
        view.set_focus(Some(stack));
        self.last_focus = Some((stack, view.arrangement()));
    }

    /// Moves focus `dx` cells and `dy` grid rows (d-pad, arrows), clamped to the visible
    /// stacks. A move off the end of a row continues on the next one (reading order).
    pub fn move_focus(&mut self, view: &mut InventoryView, dx: isize, dy: isize) {
        let columns = isize::try_from(self.columns).unwrap_or(1);
        view.move_focus(dx.saturating_add(dy.saturating_mul(columns)));
    }

    /// Page up/down by `pages` viewports of grid rows.
    pub fn page(&mut self, view: &mut InventoryView, pages: isize) {
        let rows = isize::try_from(self.nav.page_rows().saturating_sub(1).max(1)).unwrap_or(1);
        self.move_focus(view, 0, pages.saturating_mul(rows));
    }

    /// The view index under a point relative to the viewport's top left, for cells of
    /// `cell_width` (hover, click, drop).
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // checked non-negative
    pub fn index_at(&self, x: f32, y: f32, cell_width: f32, len: usize) -> Option<usize> {
        if x < 0.0 || cell_width <= 0.0 {
            return None;
        }
        let column = (x / cell_width).floor() as usize;
        if column >= self.columns {
            return None;
        }
        let row = self.nav.index_at(y)?;
        let index = row * self.columns + column;
        (index < len).then_some(index)
    }

    /// Whether the player sees the cell of view index `index`: at least half of its row is inside the viewport. The rows
    /// kept bound above and below it ([`VirtualList::DEFAULT_OVERSCAN`]) are clipped, so a bound cell alone says nothing.
    pub fn shows(&self, index: usize) -> bool {
        let inside = self.inside(index);
        inside > 0.0 && inside >= 0.5 * self.nav.row_extent().min(self.nav.viewport())
    }

    /// Whether any part of the cell of view index `index` is inside the viewport: enough to be pointed at and named,
    /// where [`Self::shows`] asks for enough to act on without pointing.
    pub fn peeks(&self, index: usize) -> bool {
        self.inside(index) > 0.0
    }

    /// How much of the height of `index`'s row is inside the viewport.
    #[allow(clippy::cast_precision_loss)] // row counts are far below 2^24
    fn inside(&self, index: usize) -> f32 {
        let extent = self.nav.row_extent();
        let top = (index / self.columns) as f32 * extent - self.nav.scroll();
        (top + extent).min(self.nav.viewport()) - top.max(0.0)
    }

    /// The rows to show this frame: re-chunks after any change to the list (rows, tab,
    /// search, sort) or to the column count, then windows and pools the grid rows.
    pub fn frame(&mut self, view: &mut InventoryView) -> GridFrame {
        // A focused stack that left (used up, hidden by the tab) hands focus to the one now at its place, which is in
        // the window as much as the old one was: nothing scrolls.
        let before = view.focus();
        let index = view.settle_focus();
        let focus = index.zip(view.focus());
        if before != view.focus() && self.last_focus.map(|(f, _)| Some(f)) == Some(before) {
            self.last_focus = view.focus().zip(self.last_focus.map(|(_, a)| a));
        }
        let version = view.rows().version();
        let columns = self.columns;
        if self.built != Some((version, columns)) {
            self.built = Some((version, columns));
            let visible = view.visible();
            let count = visible.len().div_ceil(columns);
            for (row, chunk) in visible.chunks(columns).enumerate() {
                self.rows.upsert(
                    row,
                    GridRow {
                        stacks: chunk.to_vec(),
                    },
                );
            }
            for row in count..self.row_count {
                self.rows.remove(&row);
            }
            self.row_count = count;
        }
        let len = view.visible().len();
        // The window follows the focus when it goes to another stack or the order changes, never because items around it
        // came or went.
        let seen = focus.map(|(_, f)| (f, view.arrangement()));
        if seen != self.last_focus {
            self.last_focus = seen;
            self.glide = None;
            // Re-focusing the grid row scrolls it into view.
            self.nav.set_focus(focus.map(|(i, _)| i / columns));
        }
        let frame = self.nav.update(&mut self.rows);
        self.thumb = frame.thumb;
        let rows = frame
            .rows
            .into_iter()
            .map(|b| GridRowBinding {
                slot: b.slot,
                row: b.key,
                offset: b.offset,
                rebind: b.rebind,
                stacks: self
                    .rows
                    .get(&b.key)
                    .map(|r| r.stacks.clone())
                    .unwrap_or_default(),
            })
            .collect();
        GridFrame {
            rows,
            released: frame.released,
            columns,
            len,
            content_extent: frame.content_extent,
            scroll: frame.scroll,
            focus,
            thumb: frame.thumb,
        }
    }
}
