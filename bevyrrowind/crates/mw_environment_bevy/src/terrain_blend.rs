//! The content's terrain blend rules (`sf.terrain.blend_rule` records, `bevyrrowind/base/records/terrain_blend.ron`;
//! superfargoth terrain.md "Object-terrain blending") for `sf_world_bevy`: from the loaded records (the builtin mod's
//! when the app has none), again after a records reload (dev builds), so saving the file re-flags the loaded statics.
//! Nothing is baked.

use std::sync::Arc;

use bevy_app::{App, Plugin, PreUpdate};
use bevy_ecs::prelude::*;
use mw_boot_bevy::hot_reload::{LiveRecords, RecordsChanged};
use sf_records::RecordDb;
use sf_world::terrain_blend::TerrainBlendRules;
use sf_world_bevy::TerrainBlend;

/// Sets [`TerrainBlend`]'s rules from these records (`None`: the builtin mod's) and keeps them after a records reload.
pub struct TerrainBlendRecords(pub Option<Arc<RecordDb>>);

impl Plugin for TerrainBlendRecords {
    fn build(&self, app: &mut App) {
        let rules = TerrainBlendRules::rules_from_db(self.0.as_deref().unwrap_or_else(|| crate::shadow_tunables::base_records()));
        app.init_resource::<TerrainBlend>()
            .add_message::<RecordsChanged>()
            .add_systems(PreUpdate, reload.run_if(on_message::<RecordsChanged>));
        app.world_mut().resource_mut::<TerrainBlend>().0.set_rules(rules);
    }
}

/// The rules after a records reload; a reload with errors keeps the last ones.
#[allow(clippy::needless_pass_by_value)]
fn reload(mut changed: MessageReader<RecordsChanged>, live: Option<Res<LiveRecords>>, mut blend: ResMut<TerrainBlend>) {
    let Some(last) = changed.read().last() else { return };
    if let Some(live) = live.filter(|_| last.errors.is_empty()) {
        let rules = TerrainBlendRules::rules_from_db(&live.0);
        if blend.0.rules() != rules {
            blend.0.set_rules(rules);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reach: the builtin mod's records carry the kind (registered by `mw_mods`) and the plugin puts the shipped
    /// rules where the world reads them.
    #[test]
    fn builtin_blend_rules_reach_the_world() {
        let db = crate::shadow_tunables::base_records();
        assert!(db.is_serde_kind(sf_world::terrain_blend::KIND), "mw_mods registers the kind");
        let mut app = App::new();
        app.add_plugins(TerrainBlendRecords(None));
        assert_eq!(app.world().resource::<TerrainBlend>().0.rules(), TerrainBlendRules::rules_from_db(db));
    }
}
