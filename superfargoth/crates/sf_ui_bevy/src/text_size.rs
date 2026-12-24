//! The player's text size ([`UiSettings::text_scale`]) on every text there is, whoever wrote its font: code, a theme, a mod's
//! sheet. No widget multiplies by itself. A font in `vh` and the like gets the player's interface size here too: Bevy's [`UiScale`] misses it.
//!
//! The bigger size is only lent: written after the style sheets and before Bevy measures the text (`PostUpdate`), taken back in
//! `First`. So code and sheets always read and write a text's own size, and nothing is ever enlarged twice. Boxes that hold
//! text are given in `rem` and grow with [`RemSize`]. At 1 nothing is written at all.

use bevy_app::{App, First, Plugin, PostUpdate};
use bevy_ecs::prelude::*;
use bevy_text::{DEFAULT_REM_SIZE_PX, FontSize, RemSize, TextFont, detect_text_needs_rerender};
use bevy_ui::UiScale;

use crate::UiSettings;
use crate::interface_size::WindowGrowth;

/// Lends the player's text size (`PostUpdate`). Whatever writes [`TextFont`]s in that schedule goes before it.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct UiTextSizeSystems;

/// The size pass (needs `bevy_text`'s `TextPlugin`). Part of [`crate::UiTextPlugin`].
pub struct TextSizePlugin;

impl Plugin for TextSizePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<UiSettings>()
            .init_resource::<UiScale>()
            .init_resource::<WindowGrowth>()
            .insert_resource(Lent(Factors { text: 1.0, interface: 1.0 }))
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

/// The text size, and the interface size without what the window's own size adds: a font in `vh` has that already.
#[derive(Clone, Copy)]
struct Factors {
    text: f32,
    interface: f32,
}

impl Factors {
    fn new(settings: &UiSettings, scale: &UiScale, growth: &WindowGrowth) -> Self {
        Self { text: settings.text_scale, interface: scale.0 / growth.0 }
    }

    fn bits(self) -> [u32; 2] {
        [self.text.to_bits(), self.interface.to_bits()]
    }

    /// Whether every text keeps its own size.
    fn are_one(self) -> bool {
        self.bits() == [1.0_f32.to_bits(); 2]
    }
}

/// The factors the texts were last drawn with.
#[derive(Resource)]
struct Lent(Factors);

/// Run condition of [`restore_text`].
fn is_lent(lent: Res<Lent>) -> bool {
    !lent.0.are_one()
}

/// Run condition of [`enlarge_text`]: the texts are drawn larger or smaller, or were until now.
fn lends(settings: Res<UiSettings>, scale: Res<UiScale>, growth: Res<WindowGrowth>, lent: Res<Lent>) -> bool {
    !lent.0.are_one() || !Factors::new(&settings, &scale, &growth).are_one()
}

/// A text's own size and the one lent to it, while it is lent.
#[derive(Component, Clone, Copy, Debug)]
struct OwnFontSize(Option<(FontSize, FontSize)>);

/// What the interface size still has to be put on: a font measured by the window, which [`UiScale`] does not reach.
pub(crate) fn missed_by_ui_scale(size: FontSize, interface: f32) -> f32 {
    if matches!(size, FontSize::Vh(_) | FontSize::Vw(_) | FontSize::VMin(_) | FontSize::VMax(_)) { interface } else { 1.0 }
}

/// `rem` sizes follow [`RemSize`], which has the text size already.
fn enlarged(own: FontSize, factors: Factors) -> FontSize {
    if matches!(own, FontSize::Rem(_)) { own } else { own * (factors.text * missed_by_ui_scale(own, factors.interface)) }
}

fn enlarge_text(
    mut commands: Commands,
    settings: Res<UiSettings>,
    scale: Res<UiScale>,
    growth: Res<WindowGrowth>,
    mut lent: ResMut<Lent>,
    mut rem: ResMut<RemSize>,
    mut texts: Query<(Entity, &mut TextFont, Option<&mut OwnFontSize>)>,
) {
    let factors = Factors::new(&settings, &scale, &growth);
    let new = lent.0.bits() != factors.bits();
    if new {
        lent.0 = factors;
        rem.set_if_neq(RemSize(DEFAULT_REM_SIZE_PX * factors.text));
    } else if factors.are_one() {
        return;
    }
    for (entity, mut font, own) in &mut texts {
        if new {
            // Bevy measures a text again only when its font changed.
            font.set_changed();
        }
        let size = font.font_size;
        let bigger = enlarged(size, factors);
        if bigger == size {
            continue;
        }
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
    if lent.0.are_one() {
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
