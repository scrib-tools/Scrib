//! The player's text size ([`UiSettings::text_scale`]) on every text there is, whoever wrote its font: code, a theme, a mod's
//! sheet. No widget multiplies by itself.
//!
//! The bigger size is only lent: written after the style sheets and before Bevy measures the text (`PostUpdate`), taken back in
//! `First`. So code and sheets always read and write a text's own size, and nothing is ever enlarged twice. Boxes that hold
//! text are given in `rem` and grow with [`RemSize`]. At 1 nothing is written at all.

use bevy_app::{App, First, Plugin, PostUpdate};
use bevy_ecs::prelude::*;
use bevy_text::{DEFAULT_REM_SIZE_PX, FontSize, RemSize, TextFont, detect_text_needs_rerender};

use crate::UiSettings;

/// Lends the player's text size (`PostUpdate`). Whatever writes [`TextFont`]s in that schedule goes before it.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct UiTextSizeSystems;

/// The size pass (needs `bevy_text`'s `TextPlugin`). Part of [`crate::UiTextPlugin`].
pub struct TextSizePlugin;

impl Plugin for TextSizePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<UiSettings>()
            .insert_resource(Lent(1.0))
            .configure_sets(
                PostUpdate,
                UiTextSizeSystems
                    .before(bevy_ui::UiSystems::Content)
                    .before(detect_text_needs_rerender),
            )
            .add_systems(First, restore_text.run_if(is_lent))
            .add_systems(PostUpdate, enlarge_text.run_if(lends).in_set(UiTextSizeSystems));
    }
}

/// The factor the texts were last drawn with.
#[derive(Resource)]
struct Lent(f32);

/// Run condition of [`restore_text`].
fn is_lent(lent: Res<Lent>) -> bool {
    !is_own(lent.0)
}

/// Run condition of [`enlarge_text`]: the texts are drawn larger or smaller, or were until now.
fn lends(settings: Res<UiSettings>, lent: Res<Lent>) -> bool {
    !is_own(settings.text_scale) || !is_own(lent.0)
}

/// A text's own size and the one lent to it, while it is lent.
#[derive(Component, Clone, Copy, Debug)]
struct OwnFontSize(Option<(FontSize, FontSize)>);

/// `rem` sizes follow [`RemSize`], which has the factor already.
fn enlarged(own: FontSize, factor: f32) -> FontSize {
    if matches!(own, FontSize::Rem(_)) { own } else { own * factor }
}

fn enlarge_text(
    mut commands: Commands,
    settings: Res<UiSettings>,
    mut lent: ResMut<Lent>,
    mut rem: ResMut<RemSize>,
    mut texts: Query<(Entity, &mut TextFont, Option<&mut OwnFontSize>)>,
) {
    let factor = settings.text_scale;
    let new = lent.0.to_bits() != factor.to_bits();
    if new {
        lent.0 = factor;
        rem.0 = DEFAULT_REM_SIZE_PX * factor;
    } else if is_own(factor) {
        return;
    }
    for (entity, mut font, own) in &mut texts {
        if new {
            // Bevy measures a text again only when its font changed.
            font.set_changed();
        }
        if is_own(factor) {
            continue;
        }
        let size = font.font_size;
        let bigger = enlarged(size, factor);
        font.bypass_change_detection().font_size = bigger;
        let note = OwnFontSize(Some((size, bigger)));
        match own {
            Some(mut own) => *own = note,
            None => {
                commands.entity(entity).insert(note);
            }
        }
    }
}

/// The texts' own sizes again, before anything of the new frame reads them.
fn restore_text(lent: Res<Lent>, mut texts: Query<(&mut TextFont, &mut OwnFontSize)>) {
    if is_own(lent.0) {
        return;
    }
    for (mut font, mut note) in &mut texts {
        // A size written after it was lent is the text's new own size.
        if let Some((own, bigger)) = note.0.take()
            && font.font_size == bigger
        {
            font.bypass_change_detection().font_size = own;
        }
    }
}

/// Whether texts keep their own size at `factor`.
fn is_own(factor: f32) -> bool {
    factor.to_bits() == 1.0_f32.to_bits()
}
