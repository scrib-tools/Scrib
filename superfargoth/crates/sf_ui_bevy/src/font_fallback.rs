//! Signs a text's own font lacks, drawn from another font (ui.md "Fallback fonts").
//!
//! `parley` picks the font of every letter cluster by itself: the text's own families first, then the families its
//! collection lists as fallbacks for the script (`parley` 0.11 `shape/mod.rs` `FontSelector`). Without system fonts that
//! list is empty and Bevy has no call to fill it, so a missing sign was a box. The fonts of [`FallbackFonts`] fill it:
//! for every text, whatever theme, style or `TextFont` it has.

use bevy_app::{App, Plugin, PostUpdate};
use bevy_asset::{Assets, Handle};
use bevy_ecs::prelude::*;
use bevy_text::{Font, FontCx, TextFont};
use parley::fontique::{FallbackKey, FamilyId, Script, ScriptExt};

/// Fonts asked for a sign the text's own font lacks, first one first. One that is still loading joins when it arrives.
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub struct FallbackFonts(pub Vec<Handle<Font>>);

/// [`FallbackFonts`] at work (needs `bevy_text`'s `TextPlugin`). Part of [`crate::UiTextPlugin`].
pub struct FallbackFontPlugin;

impl Plugin for FallbackFontPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<FallbackFonts>().add_systems(
            PostUpdate,
            register_fallback_fonts
                .run_if(resource_exists::<FontCx>.and_then(fonts_moved))
                .after(bevy_text::load_font_assets_into_font_collection)
                .before(bevy_text::detect_text_needs_rerender)
                .before(bevy_text::EditableTextSystems)
                .before(bevy_ui::UiSystems::Content),
        );
    }
}

/// A font came or went, or the list changed. The assets themselves say so, in the frame Bevy fills or empties its collection
/// from them; their events come a frame later, and a text with a borrowed sign would show boxes for that frame.
fn fonts_moved(fonts: Res<Assets<Font>>, fallback: Res<FallbackFonts>) -> bool {
    fonts.is_changed() || fallback.is_changed()
}

/// `parley` also asks the Han list for text of any script (its issue 597).
fn any_script() -> Script {
    Script::from_bytes(*b"Hani")
}

/// Keeps the collection's fallback lists equal to [`FallbackFonts`] (Bevy empties the collection when any font asset is
/// dropped) and lays every text out again when they change.
pub(crate) fn register_fallback_fonts(
    fallback: Res<FallbackFonts>,
    fonts: Res<Assets<Font>>,
    mut font_cx: ResMut<FontCx>,
    mut texts: Query<&mut TextFont>,
) {
    let collection = &mut font_cx.bypass_change_detection().collection;
    // The alias is the name Bevy registers a font asset under, once it did.
    let wanted: Vec<FamilyId> = fallback
        .0
        .iter()
        .filter_map(|handle| fonts.get(handle))
        .filter(|font| !font.alias.is_empty())
        .filter_map(|font| collection.family_id(&font.alias))
        .collect();
    if collection
        .fallback_families(FallbackKey::new(any_script(), None))
        .eq(wanted.iter().copied())
    {
        return;
    }
    for (script, _) in Script::all_samples() {
        collection.set_fallbacks(*script, wanted.iter().copied());
    }
    collection.set_fallbacks(any_script(), wanted.iter().copied());
    for mut text in &mut texts {
        text.set_changed();
    }
}
