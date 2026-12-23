//! Scrolling by stick where a screen moves its content itself: the item grids window their rows by hand, the map moves
//! its camera. Plain lists and texts scroll in `sf_ui_bevy::scroll`.

use bevy_ecs::prelude::*;
use bevy_math::Vec2;
use sf_ui_bevy::{UiScreenRoot, UiScrollEvent};

use crate::container::ContainerScreen;
use crate::inventory::{InventoryLayout, InventoryScreen};
use crate::map_screen::MapScreen;

/// The scroll of `root`'s screen this frame, if any.
fn pages(events: &[UiScrollEvent], root: &UiScreenRoot) -> Option<Vec2> {
    events.iter().find(|e| e.screen == root.0).map(|e| e.pages)
}

pub(crate) fn scroll_by_stick(
    mut events: MessageReader<UiScrollEvent>,
    mut bags: Query<(&UiScreenRoot, &mut InventoryScreen)>,
    mut containers: Query<(&UiScreenRoot, &mut ContainerScreen)>,
    mut maps: Query<(&UiScreenRoot, &mut MapScreen)>,
) {
    let events: Vec<UiScrollEvent> = events.read().cloned().collect();
    if events.is_empty() {
        return;
    }
    for (root, mut screen) in &mut bags {
        let Some(pages) = pages(&events, root).filter(|_| screen.count.is_none()) else { continue };
        if screen.layout != InventoryLayout::Wear {
            let height = screen.grid.viewport();
            screen.grid.scroll_by(pages.y * height);
        } else if screen.on_all() {
            screen.wear.all.scroll_pages(pages.y);
        }
    }
    for (root, mut screen) in &mut containers {
        let Some(pages) = pages(&events, root).filter(|_| screen.count.is_none()) else { continue };
        let grid = screen.active.index();
        let height = screen.grids[grid].viewport();
        screen.grids[grid].scroll_by(pages.y * height);
    }
    for (root, mut screen) in &mut maps {
        // The view goes where the stick points, so the map under it goes the other way.
        let Some(pages) = pages(&events, root) else { continue };
        let height = screen.viewport().y;
        screen.pan(-pages * height);
    }
}
