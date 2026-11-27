//! The game's materials in the interaction shell (interaction-adapter.md "Host fills" 1, `IN41a2`):
//! the furniture defs get their material once, the shell's [`InteractionMaterials`] get the eight
//! [`mw_interaction::material`] defs, and each def's impact noise tag gets a perception kind.
//!
//! - **Defs** ([`tag_defs`]): every [`FurnitureDefs`] entry whose `material` is `None` takes
//!   [`classify`] of its base id (`Arc::make_mut`, before any activation; no re-bake, the index hook
//!   is unchanged). A breakable's class material still wins (`breakable::attach` sets it on the
//!   def it registers). Doors and lights build their own defs and stay `None`: a wooden door is not
//!   fuel, a lamp neither.
//! - **Materials** ([`MaterialSettings`], [`sync`]): the 16 `mw.interact.material.<m>.*` tunables
//!   bind live into [`MaterialSettings`]; on its first frame and on every change, [`sync`] writes
//!   [`material_defs`] into [`InteractionMaterials`] (the fire candidates rebuild on its change) and
//!   registers each def's `noise` tag in [`InteractionNoiseKinds`] (tag order: `KIND_BASE + 3 ..`
//!   after the three built-in kinds, stable per run).
//!
//! Log line: `interact: materials: N defs tagged (wood W, cloth C, ...), U unmapped` at startup.

use std::collections::BTreeMap;
use std::sync::Arc;

use bevy_app::{App, PreUpdate};
use bevy_ecs::prelude::*;
use bevy_log::info;
use mw_interaction::material::{Material, classify};
use mw_interaction::tunables::MATERIAL_FIELDS;
use mw_interaction::{MaterialParams, material_defs};
use sf_interaction_bevy::InteractionMaterials;
use sf_tunables_bevy::{TunableSystems, TunablesAppExt};

use crate::{FurnitureDefs, InteractionNoiseKinds};

/// The live material tunables (module docs).
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct MaterialSettings(pub MaterialParams);

/// How many defs [`tag_defs`] gave each material, and how many it left untagged.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TagCounts {
    pub tagged: BTreeMap<&'static str, u32>,
    pub unmapped: u32,
}

/// Tags every def of `defs` with no material with [`classify`] of its base id.
pub fn tag_defs(defs: &mut FurnitureDefs) -> TagCounts {
    let mut counts = TagCounts::default();
    for (base, def) in &mut defs.0 {
        if def.material.is_some() {
            continue;
        }
        match classify(base.as_str()) {
            Some(tag) => {
                Arc::make_mut(def).material = Some(tag);
                let name = Material::of_tag(tag).map_or("?", Material::name);
                *counts.tagged.entry(name).or_default() += 1;
            }
            None => counts.unmapped += 1,
        }
    }
    counts
}

/// Tags the defs, binds the material tunables and adds [`sync`] (module docs). Call after
/// [`crate::add`] (its defs, the shell's materials and the noise kinds), before any activation.
pub fn add(app: &mut App) {
    if let Some(mut defs) = app.world_mut().get_resource_mut::<FurnitureDefs>() {
        let counts = tag_defs(&mut defs);
        let list = counts.tagged.iter().map(|(m, n)| format!("{m} {n}")).collect::<Vec<_>>().join(", ");
        info!(
            "interact: materials: {} defs tagged ({list}), {} unmapped",
            counts.tagged.values().sum::<u32>(),
            counts.unmapped
        );
    }
    app.init_resource::<MaterialSettings>();
    for (def, field) in MATERIAL_FIELDS {
        let _ = app.add_tunable(def).bind_resource(move |s: &mut MaterialSettings, v| s.0.set(field, v));
    }
    app.add_systems(
        PreUpdate,
        sync.after(TunableSystems::Bind).run_if(resource_changed::<MaterialSettings>),
    );
}

/// The material defs into the shell and their noise tags into the kinds table (module docs).
#[allow(clippy::needless_pass_by_value)]
pub fn sync(
    settings: Res<MaterialSettings>,
    mut materials: ResMut<InteractionMaterials>,
    mut kinds: ResMut<InteractionNoiseKinds>,
) {
    for def in material_defs(&settings.0) {
        kinds.register(def.noise);
        materials.insert(def);
    }
}
