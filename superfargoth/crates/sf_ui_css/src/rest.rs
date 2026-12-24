//! When the styling has something to do. At rest (no sheet, class, screen or device new, nothing animated) no system of this
//! crate starts, and of `bevy_flair`'s only those that look for changes: the rest of its chain walks every styled node about
//! ten times a frame to find that none needs it.
//!
//! A condition that keeps a message reader from running is also true when a message comes; else it would read an old one later.

use bevy_app::{App, PostUpdate};
use bevy_asset::{AssetEvent, AssetLoadFailedEvent, Assets};
use bevy_ecs::prelude::*;
use bevy_flair::style::components::{StyleMarkers, Styled};
use bevy_flair::style::{StyleBlock, StyleSheet, StyleSystems};
use bevy_text::RemSize;
use bevy_ui::ComputedUiRenderTargetInfo;
use bevy_ui_widgets::Button;
use sf_ui_bevy::{InputMode, UiRegistryRes, UiScreenRoot, UiSettings, UiStyleRoot};

use crate::plugin::{UiClass, UiCssSheets, UiCssState};

/// What the root sheet is made of changed, or a sheet loaded or failed.
pub(crate) fn sheets_moved(
    sheets: Res<UiCssSheets>,
    settings: Res<UiSettings>,
    registry: Res<UiRegistryRes>,
    mut events: MessageReader<AssetEvent<StyleSheet>>,
    mut failed: MessageReader<AssetLoadFailedEvent<StyleSheet>>,
) -> bool {
    // Both are read: no `||`.
    let came = (events.read().count() > 0) | (failed.read().count() > 0);
    came || sheets.is_changed() || settings.is_changed() || registry.is_changed()
}

type NewNode = Or<(Changed<UiClass>, Added<UiScreenRoot>, Added<UiStyleRoot>, Added<Button>)>;

/// A node needs its classes or the sheet, or every root does.
pub(crate) fn nodes_moved(
    state: Res<UiCssState>,
    mode: Res<InputMode>,
    nodes: Query<(), NewNode>,
    overlays: Query<(), (With<UiStyleRoot>, Changed<Styled>)>,
) -> bool {
    state.roots_stale(*mode) || !nodes.is_empty() || !overlays.is_empty()
}

/// The part of flair's chain that works on the nodes its first sets marked.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
struct FlairWork;

/// Puts [`styles_moved`] before the sets of flair that only do what a [`StyleMarkers`] asks for. Its first three sets stay as
/// they are: they find what changed and set the markers.
pub(crate) fn rest_flair(app: &mut App) {
    app.configure_sets(
        PostUpdate,
        (
            // Runs before the markers are set, so it asks for itself: what it moves was marked the frame before.
            StyleSystems::TickAnimations.run_if(styles_moved),
            (
                StyleSystems::CalculateStyles,
                StyleSystems::ResolvePropertyValues,
                StyleSystems::ComputeProperties,
                StyleSystems::ResolveAnimations,
                StyleSystems::SetAnimationValues,
                StyleSystems::EmitAnimationEvents,
                StyleSystems::ApplyComputedProperties,
                StyleSystems::EmitRedrawEvent,
            )
                .in_set(FlairWork),
            FlairWork.after(StyleSystems::MarkEntitiesForStyleRecalculation).run_if(styles_moved),
        ),
    );
}

type MarkedNode = Or<(Changed<StyleMarkers>, Changed<ComputedUiRenderTargetInfo>)>;

/// A node is marked, or its marks were just worked off; a sheet or an inline style is there now that a marked node waits for; or
/// what `em` and `rem` are measured by changed. An animated node is marked anew every frame (`set_animation_computed_values`),
/// so this stays true until its last animation is gone.
fn styles_moved(
    marked: Query<(), MarkedNode>,
    sheets: Res<Assets<StyleSheet>>,
    blocks: Res<Assets<StyleBlock>>,
    rem: Option<Res<RemSize>>,
) -> bool {
    sheets.is_changed() || blocks.is_changed() || rem.is_some_and(|r| r.is_changed()) || !marked.is_empty()
}
