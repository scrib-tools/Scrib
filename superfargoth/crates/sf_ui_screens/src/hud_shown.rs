//! The HUD's parts that are only a record (ui.md "HUD layout"): one node under the HUD's root for each `ui.hud_part` with
//! `shows`, made and despawned as the records come and go. Its place, size and opacity are the layout's
//! (`sf_ui_bevy::hud_layout`), what it holds is filled by the systems that fill the common columns (`hud.rs`).
//!
//! A mark or bar with a part of its own is left out of its column. A part whose mark or bar is not up is not laid out.

use std::collections::BTreeMap;

use bevy_asset::AssetServer;
use bevy_ecs::prelude::*;
use bevy_picking::Pickable;
use bevy_ui::prelude::*;
use sf_ui::{HudShows, Localizer};
use sf_ui_bevy::{HudLayout, HudPart, UiLocalizer};
use sf_ui_css::{CONTENT_SOURCE, UiClass, asset_url};

use crate::hud::{HudParts, spawn_bar_row, spawn_mark};
use crate::theme::name;
use crate::widgets::{ScreenColors, label, part, part_with};

/// The part made for one record.
#[derive(Debug)]
pub(crate) struct ShownPart {
    pub(crate) shows: HudShows,
    /// Carries the [`HudPart`].
    pub(crate) node: Entity,
    /// What is shown, its only child: a bar's row, a mark, a text, an image.
    pub(crate) content: Entity,
}

/// The parts made for records, by part id.
pub(crate) type ShownParts = BTreeMap<String, ShownPart>;

/// The records' parts → their nodes, only when the records, the HUD or the words changed. A new set has the columns filled again.
pub(crate) fn sync_shown_parts(
    mut commands: Commands,
    layout: Res<HudLayout>,
    localizer: Option<Res<UiLocalizer>>,
    colors: Res<ScreenColors>,
    server: Option<Res<AssetServer>>,
    mut huds: Query<(Entity, &mut HudParts)>,
) {
    let new_words = localizer.as_ref().is_some_and(DetectChanges::is_changed);
    let words = localizer.as_ref().map(|l| &l.0);
    for (root, mut hud) in &mut huds {
        if !layout.is_changed() && !new_words && !hud.is_added() {
            continue;
        }
        let wanted: Vec<_> = layout.parts().iter().filter_map(|(id, part)| Some((id, part.shows.as_ref()?))).collect();
        if new_words {
            for part in hud.shown_parts.values() {
                if let HudShows::Text(key) = &part.shows {
                    commands.entity(part.content).insert(Text::new(name(key, words)));
                }
            }
        }
        let is_there = |(id, shows): &(&String, &HudShows)| hud.shown_parts.get(*id).is_some_and(|part| part.shows == **shows);
        if wanted.len() == hud.shown_parts.len() && wanted.iter().all(is_there) {
            continue;
        }
        let hud = &mut *hud;
        let mut old = std::mem::take(&mut hud.shown_parts);
        for (id, shows) in wanted {
            let kept = old.remove(id).filter(|part| {
                let same = part.shows == *shows;
                if !same {
                    commands.entity(part.node).despawn();
                }
                same
            });
            let part = kept.unwrap_or_else(|| spawn_part(&mut commands, root, id, shows, &colors, words, server.as_deref()));
            hud.shown_parts.insert(id.clone(), part);
        }
        for part in old.into_values() {
            commands.entity(part.node).despawn();
        }
        hud.fill_again();
    }
}

fn spawn_part(
    commands: &mut Commands,
    root: Entity,
    id: &str,
    shows: &HudShows,
    colors: &ScreenColors,
    words: Option<&Localizer>,
    server: Option<&AssetServer>,
) -> ShownPart {
    // A dot ends a class in a selector.
    let class = UiClass(format!("sf-hud-part {}", id.replace('.', "-")));
    // Its insets are the layout's: such a part always has an anchor (`sf_ui::hud_layout::place_of`).
    // A mark or bar shows once it is up (`hud.rs`).
    let display = if matches!(shows, HudShows::Bar(_) | HudShows::Mark(_)) { Display::None } else { Display::Flex };
    let node = Node { position_type: PositionType::Absolute, display, ..Node::default() };
    let node = commands.spawn((part_with("sf-hud-part", class), HudPart::new(id.to_owned()), node, Pickable::IGNORE, ChildOf(root))).id();
    let content = match shows {
        HudShows::Bar(bar) => spawn_bar_row(commands, bar, colors),
        HudShows::Mark(mark) => spawn_mark(commands, mark, colors),
        HudShows::Text(key) => commands.spawn((label("sf-hud-text", name(key, words), colors), Pickable::IGNORE)).id(),
        HudShows::Image(path) => {
            let image = server.map(|server| server.load(asset_url(CONTENT_SOURCE, path))).unwrap_or_default();
            commands.spawn((part("sf-hud-image"), ImageNode::new(image), Pickable::IGNORE)).id()
        }
    };
    commands.entity(content).insert(ChildOf(node));
    ShownPart { shows: shows.clone(), node, content }
}
