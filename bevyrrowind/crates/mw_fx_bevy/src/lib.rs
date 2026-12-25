//! Presentation from files in the game: a framework plugin each, its library filled from the loaded records, again after a records
//! reload, so saving a file shows on what is there.
//!
//! - [`GameFxPlugin`]: particle effects (superfargoth `docs/specs/particles.md`; `sf.fx.effect`, by custom one file each in
//!   `records/fx/`). `fx.enabled` is the switch of them all; who asks has one of its own
//!   (`fx.hits.enabled` ...). With them what trees shed (`sf.fx.shed`, `fall-leaves.md`; `fx.leaves.enabled`, off). The eye is the game's camera (`sf_view_bevy::GameView`).
//! - [`GameClothPlugin`]: cloth in the wind (`docs/specs/cloth.md`; `sf.cloth.kind`, `records/cloth/`). Off until `cloth.enabled` is on.
//!   What hangs where is said by whoever spawns a `sf_cloth_bevy::Cloth`, and in the world by the rules `sf.cloth.parts` in the same
//!   folder: which parts of which models are cloth (`sf_cloth_world_bevy`).
//! - [`GameHeatPlugin`]: heat haze (`docs/specs/heat-haze.md`; `sf.heat.source`, `heat.ron`), and over the fires of the world: [`FireLight`].
//!   Off until `heat.enabled` is on.
//! - [`GameHumanPlugin`]: the adjustable human (`docs/specs/parametric-human.md`), its look from the file `framework/human/human.ron` instead
//!   of records. Off until `character.human.enabled` is on.
//! - [`GameLooksPlugin`]: skin, eyes and hair (`docs/specs/skin-eyes-hair.md`), from the file `framework/human/looks.ron` instead of records.
//!   Off until `character.looks.enabled` is on.
//!
//! The first two take the wind of the game's field.

use std::sync::Arc;

use bevy_app::{App, Plugin, PreUpdate};
use bevy_ecs::component::Mutable;
use bevy_ecs::prelude::*;
use bevy_log::error;
use mw_boot_bevy::hot_reload::{LiveRecords, RecordsChanged};
use sf_cloth_bevy::{Cloth, ClothLibrary, ClothPlugin};
use sf_cloth_world_bevy::{ClothRules, ClothWorldPlugin};
use sf_fx_bevy::sf_fx::Sheds;
use sf_fx_bevy::{FxLibrary, FxPlugin};
use sf_records::RecordDb;
use sf_sky_bevy::MovesInPlace;
use sf_sky_bevy::lamp_cache::LampShadowMobility;

mod heat;
mod human;
mod looks;
#[cfg(test)]
mod cloth_tests;
#[cfg(test)]
mod tests;

pub use heat::{FireLight, GameHeatPlugin};
pub use human::GameHumanPlugin;
pub use looks::GameLooksPlugin;

/// Plays the effects of these records (`None`: the builtin mod's). After the renderer's plugins.
pub struct GameFxPlugin(pub Option<Arc<RecordDb>>);

impl Plugin for GameFxPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(FxPlugin).init_resource::<Sheds>();
        keep_filled::<FxLibrary>(app, self.0.as_deref());
        keep_filled::<Sheds>(app, self.0.as_deref());
    }
}

/// Hangs cloth of the kinds of these records (`None`: the builtin mod's). After the renderer's plugins.
pub struct GameClothPlugin(pub Option<Arc<RecordDb>>);

impl Plugin for GameClothPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((ClothPlugin, ClothWorldPlugin));
        // Its transform rests while its shape moves: without these the lamps' shadow cache would freeze its shadow, and the sun's held
        // cascades would step it.
        app.register_required_components_with::<Cloth, LampShadowMobility>(|| LampShadowMobility::Movable);
        app.register_required_components::<Cloth, MovesInPlace>();
        keep_filled::<ClothLibrary>(app, self.0.as_deref());
        keep_filled::<ClothRules>(app, self.0.as_deref());
    }
}

/// What a framework plugin plays or hangs, taken from records.
trait FromRecords: Resource<Mutability = Mutable> + Clone + PartialEq {
    const WHAT: &'static str;
    /// Takes what `db` holds; what it refused keeps its last good version. Says why.
    fn take(&mut self, db: &RecordDb) -> Vec<String>;
}

impl FromRecords for FxLibrary {
    const WHAT: &'static str = "particle effects";
    fn take(&mut self, db: &RecordDb) -> Vec<String> {
        self.0.refill(db)
    }
}

impl FromRecords for Sheds {
    const WHAT: &'static str = "falling leaves";
    fn take(&mut self, db: &RecordDb) -> Vec<String> {
        self.refill(db)
    }
}

impl FromRecords for ClothLibrary {
    const WHAT: &'static str = "kinds of cloth";
    fn take(&mut self, db: &RecordDb) -> Vec<String> {
        self.0.refill(db)
    }
}

impl FromRecords for ClothRules {
    const WHAT: &'static str = "cloth in models";
    fn take(&mut self, db: &RecordDb) -> Vec<String> {
        self.0.refill(db)
    }
}

fn keep_filled<L: FromRecords>(app: &mut App, db: Option<&RecordDb>) {
    app.add_message::<RecordsChanged>().add_systems(PreUpdate, reload::<L>.run_if(on_message::<RecordsChanged>));
    let mut library = app.world_mut().resource_mut::<L>();
    match db {
        Some(db) => refill(&mut library, db),
        None => refill(&mut library, &mw_mods::base_record_db()),
    }
}

/// Nothing new does not mark the library as changed.
fn refill<L: FromRecords>(library: &mut Mut<L>, db: &RecordDb) {
    let mut next = (**library).clone();
    for why in next.take(db) {
        error!("{}: {why}", L::WHAT);
    }
    library.set_if_neq(next);
}

/// After a records reload; one with errors (a file that does not parse) keeps everything as it was.
#[allow(clippy::needless_pass_by_value)]
fn reload<L: FromRecords>(mut changed: MessageReader<RecordsChanged>, live: Option<Res<LiveRecords>>, mut library: ResMut<L>) {
    let Some(last) = changed.read().last() else { return };
    if let Some(live) = live.filter(|_| last.errors.is_empty()) {
        refill(&mut library.reborrow(), &live.0);
    }
}
