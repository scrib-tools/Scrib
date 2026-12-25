//! The host of a blow (`docs/specs/combat-hit-feel.md` "Sounds", `particles.md` "Who asks"): what a swing, a hit, a guard and a struck
//! wall sound like and show. Presentation only: it asks (`PlaySound`, `FxRequest`), nothing of the fight reads it back, and no view is asked.
//!
//! - [`hits`]: fighters, by the material struck and the weapon in hand.
//! - [`walls`]: the world, by its surfaces.
//!
//! A game hands in its records ([`BlowRecords`]) and one answer in code, the word of the weapon somebody has in hand ([`WeaponWords`]).
//! One more material, weapon or surface needs: a file.

use std::sync::Arc;

use bevy_app::App;
use bevy_ecs::prelude::*;
use bevy_ecs::system::{ReadOnlySystemParam, SystemParamItem};
use sf_action::TagId;
use sf_fx::FX_HITS;
use sf_records::RecordDb;
use sf_tunables_bevy::TunablesAppExt;

pub mod hits;
pub mod walls;

/// What the rows are read from. Set again (a saved file), the next blow follows it.
#[derive(Resource, Clone)]
pub struct BlowRecords(pub Arc<RecordDb>);

/// What is asked of a game: the word of the weapon in somebody's hand, as its `sf.combat.weapon_sound` rows and the guard rows of its
/// `sf.combat.hit_feel` records name it.
pub trait WeaponWords: Send + Sync + 'static {
    /// Where the answer is read.
    type Param: ReadOnlySystemParam + 'static;

    /// `who` is a fighter's body; `None`: bare hands, or a creature's own weapons.
    fn held(param: &SystemParamItem<Self::Param>, who: Entity) -> Option<TagId>;
}

/// Bound live from `fx.hits.enabled`: whether blows ask for effects, on bodies and on the world.
#[derive(Resource)]
pub struct HitsShow(pub bool);

impl Default for HitsShow {
    fn default() -> Self {
        Self(FX_HITS.default_value())
    }
}

/// Its switch, once: each half works alone.
fn add_switch(app: &mut App) {
    if !app.world().contains_resource::<HitsShow>() {
        app.init_resource::<HitsShow>();
        let _ = app.add_tunable(&FX_HITS).bind_resource(|s: &mut HitsShow, v| s.0 = v);
    }
}
