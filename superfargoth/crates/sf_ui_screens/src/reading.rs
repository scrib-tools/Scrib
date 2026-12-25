//! A text over the whole screen, on open paper: a book of two leaves or one sheet, a share of the screen's height, on a dark ground.
//! `sf_ui_bevy`'s reader ([`RichReader`]) cuts and turns the pages; what one does with the text (take it, close it) stands in the
//! line of keys (`legend.rs`), so the paper has only the way back, the number and the way on.

use bevy_ecs::prelude::*;
use bevy_ui::prelude::*;
use sf_ui_bevy::{RichReader, UiScreenRoot};

use crate::widgets::{ScreenColors, part, text_px};

// Shares of the screen's height: the journal's open book, a sheet.
const BOOK_WIDTH: Val = Val::Vh(122.0); // tunables: const (layout)
const SHEET_WIDTH: Val = Val::Vh(74.0); // tunables: const (layout)
const MAX_WIDTH: Val = Val::Vw(96.0); // tunables: const (layout)
/// The lower edge is the room of the line of keys, which grows with the text.
const EDGES: UiRect = UiRect { top: Val::Vh(4.0), bottom: text_px(64.0), ..UiRect::ZERO }; // tunables: const (layout)

/// What a text is written on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Paper {
    /// Two leaves (`sf-reading-book`).
    Book,
    /// One sheet: a note, a letter, a scroll (`sf-reading-scroll`).
    Sheet,
}

/// Opens `reader` on `paper` as the screen `id`; the caller pushes it on the stack. Gives the screen's root.
pub fn spawn_reading(commands: &mut Commands, id: &str, paper: Paper, reader: RichReader, colors: &ScreenColors) -> Entity {
    let (name, width) = match paper {
        Paper::Book => ("sf-reading-book", BOOK_WIDTH),
        Paper::Sheet => ("sf-reading-scroll", SHEET_WIDTH),
    };
    let ground = Node {
        position_type: PositionType::Absolute,
        width: Val::Percent(100.0),
        height: Val::Percent(100.0),
        padding: EDGES,
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        ..Node::default()
    };
    let sheet = Node { width, max_width: MAX_WIDTH, height: Val::Percent(100.0), ..Node::default() };
    commands
        .spawn((
            UiScreenRoot(id.into()),
            part("sf-reading"),
            ground,
            BackgroundColor(colors.scrim),
            children![(part(name), sheet, BackgroundColor(colors.map_cover), children![reader.filling().turning_only()])],
        ))
        .id()
}
