//! `shadow.lamp.enabled`: the shadows of point lights off and on in a running game (feature-switches.md, FS-L4).
//!
//! Off, or with a budget of no shadow maps ([`PointShadowBudget::max`] 0), the budget first fades out and releases every slot as
//! it does for a light that loses its own; once nothing is left the whole chain (budget, bias, lamp cache, atlas policy) sleeps:
//! none of its systems runs. Lights that come meanwhile keep the reach of a light without a shadow. Awake again, the chain starts
//! from nothing, for what it knew of the casters is stale by then.

use bevy_app::{App, PostUpdate};
use bevy_ecs::prelude::*;
use bevy_light::PointLight;
use bevy_pbr::{AtlasPointShadowMap, CachedPointShadowMap, PointShadowAtlasFeedback, PointShadowCacheFeedback};
use sf_tunables::{AnyDef, Cost, Def, Effect, FeatureSwitch, Group, Source, def};
use sf_tunables_bevy::TunablesAppExt;

use crate::shadow_budget::{BudgetedShadow, PointShadowBudget, ShadowMapCached, ShadowReach, ShadowSlot, set_range};

/// `shadow.lamp.enabled`: point lights may cast shadows (how many: `shadow.lamp.count`).
pub const ENABLED: Def<bool> = def!(bool "shadow.lamp.enabled" = true)
    .help("Lamps, torches and other point lights cast shadows (how many: shadow.lamp.count); off: they shine without")
    .source(Source::Owner("2026-12-24"))
    .group(Group::Shadows);

/// The feature switch on [`ENABLED`].
pub const SWITCH: FeatureSwitch = FeatureSwitch::new(&ENABLED)
    .label("Lamp shadows")
    .effect(Effect::Skips)
    .cost(&[Cost::Gpu("point_shadow_atlas"), Cost::Cpu("sf_sky_bevy::budget_shadows")])
    .at(file!(), line!());

/// This module's tunables.
pub const TUNABLES: &[&dyn AnyDef] = &[&ENABLED];

/// [`ENABLED`], live, and whether the chain sleeps.
#[derive(Resource, Clone, Copy, Debug)]
pub(crate) struct LampShadows {
    pub(crate) on: bool,
    asleep: bool,
}

impl Default for LampShadows {
    fn default() -> Self {
        Self { on: ENABLED.default_value(), asleep: false }
    }
}

/// Where the chain falls asleep or wakes: before all of its systems.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct LampShadowTurn;

/// The chain runs.
pub(crate) fn awake(shadows: Res<LampShadows>) -> bool {
    !shadows.asleep
}

/// It fell asleep this frame: what it kept is dropped.
pub(crate) fn fell_asleep(shadows: Res<LampShadows>) -> bool {
    shadows.asleep && shadows.is_changed()
}

/// Shadows are wanted and the chain sleeps, or the other way round.
fn turns(shadows: Res<LampShadows>, budget: Res<PointShadowBudget>) -> bool {
    (shadows.on && budget.max > 0) == shadows.asleep
}

pub(crate) fn add(app: &mut App) {
    app.init_resource::<LampShadows>().register_tunables(TUNABLES).add_feature_switch(&SWITCH);
    let _bound = app.add_tunable(&ENABLED).bind_resource(|shadows: &mut LampShadows, v| shadows.on = v);
    app.add_systems(
        PostUpdate,
        (turn.run_if(turns).in_set(LampShadowTurn), keep_short_reach.run_if(not(awake)).after(LampShadowTurn)),
    );
}

type HoldsMap = Or<(With<ShadowMapCached>, With<AtlasPointShadowMap>, With<CachedPointShadowMap>)>;

/// Wakes at once; falls asleep when the last slot and the last map are released.
fn turn(
    mut shadows: ResMut<LampShadows>,
    slots: Query<&ShadowSlot>,
    maps: Query<(), HoldsMap>,
    atlas: Option<Res<PointShadowAtlasFeedback>>,
    cache: Option<Res<PointShadowCacheFeedback>>,
) {
    if shadows.asleep {
        // Reports of plans from before the sleep would be taken for the new ones, which count from the start.
        if let Some(atlas) = atlas {
            drop(atlas.drain());
        }
        if let Some(cache) = cache {
            drop(cache.drain());
        }
        shadows.asleep = false;
    } else if maps.is_empty() && !slots.iter().any(|slot| slot.held) {
        shadows.asleep = true;
    }
}

type NewReach = (With<BudgetedShadow>, Changed<ShadowReach>);

/// While asleep: a light that comes, or whose reach its host changes, shines as far as one without a shadow.
fn keep_short_reach(mut lights: Query<(&ShadowReach, &mut PointLight), NewReach>) {
    for (reach, mut light) in &mut lights {
        set_range(&mut light, reach.range(0.0));
    }
}

#[cfg(test)]
#[path = "lamp_shadow_switch_tests.rs"]
mod tests;
