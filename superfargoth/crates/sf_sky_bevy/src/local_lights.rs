//! `light.local.enabled`: all point and spot lights (lamps, torches, spells) off and on in a running game
//! (feature-switches.md, FS-L8).
//!
//! Off, a light's own [`InheritedVisibility`] reads hidden, as if its host had hidden it: what lights (clustering, the shadow
//! budget and the lamp cache, the GI's light list, the ray-traced proxies) and what animates lights already skips those. The
//! host's [`Visibility`] is not touched, so a lamp the player put out meanwhile stays out when the switch comes back on.
//!
//! A light is an entity of its own: a mesh on the same entity would be hidden with it, its children are not.

use bevy_app::{App, PostUpdate};
use bevy_camera::visibility::{InheritedVisibility, Visibility, VisibilitySystems};
use bevy_ecs::prelude::*;
use bevy_light::{PointLight, SpotLight};
use sf_tunables::{AnyDef, Cost, Def, Effect, FeatureSwitch, Group, Source, def};
use sf_tunables_bevy::TunablesAppExt;

/// `light.local.enabled`: point and spot lights shine.
pub const ENABLED: Def<bool> = def!(bool "light.local.enabled" = true)
    .help("Lamps, torches and every other point or spot light; off: none is lit, shadowed or animated, their flames stay")
    .source(Source::Owner("2026-12-24"))
    .group(Group::Lighting);

/// The feature switch on [`ENABLED`].
pub const SWITCH: FeatureSwitch = FeatureSwitch::new(&ENABLED)
    .label("Lamps and torches (local lights)")
    .effect(Effect::Skips)
    .cost(&[Cost::Cpu("bevy_pbr::extract_lights"), Cost::Cpu("sf_sky_bevy::budget_shadows")])
    .at(file!(), line!());

/// This module's tunables.
pub const TUNABLES: &[&dyn AnyDef] = &[&ENABLED];

/// [`ENABLED`], live.
#[derive(Resource, Clone, Copy, Debug)]
struct Lit(bool);

impl Default for Lit {
    fn default() -> Self {
        Self(ENABLED.default_value())
    }
}

type Local = Or<(With<PointLight>, With<SpotLight>)>;
/// Shown since the last look, or a light since then.
type Fresh = Or<(Changed<InheritedVisibility>, Added<PointLight>, Added<SpotLight>)>;

pub(crate) fn add(app: &mut App) {
    app.init_resource::<Lit>().register_tunables(TUNABLES).add_feature_switch(&SWITCH);
    let _bound = app.add_tunable(&ENABLED).bind_resource(|lit: &mut Lit, v| lit.0 = v);
    app.add_systems(
        PostUpdate,
        (
            relight.run_if(|lit: Res<Lit>| lit.0 && lit.is_changed()).before(VisibilitySystems::VisibilityPropagate),
            put_out.run_if(|lit: Res<Lit>| !lit.0).after(VisibilitySystems::VisibilityPropagate).before(VisibilitySystems::CheckVisibility),
        ),
    );
}

/// While off: every light that reads shown is hidden. Only lights that changed are looked at; the first run after a while on sees
/// all that are shown, for [`relight`] or their host showed them since.
fn put_out(mut lights: Query<&mut InheritedVisibility, (Local, Fresh)>) {
    for mut shown in &mut lights {
        shown.set_if_neq(InheritedVisibility::HIDDEN);
    }
}

/// Back on: Bevy works out each light's inherited visibility anew, from what its host says now.
fn relight(mut lights: Query<&mut Visibility, Local>) {
    for mut visibility in &mut lights {
        visibility.set_changed();
    }
}

#[cfg(test)]
#[path = "local_lights_tests.rs"]
mod tests;
