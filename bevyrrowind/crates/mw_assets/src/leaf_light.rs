//! How much light passes through leaves, live (BG-555): the share every loaded leaf material holds follows one tunable.

use bevy::prelude::*;
use sf_tunables_bevy::sf_tunables::{Def, Group, Source, Unit, def};
use sf_tunables_bevy::TunablesAppExt as _;

/// `render.foliage.light_through`: share of a leaf's diffuse light that goes through it (Bevy
/// `StandardMaterial::diffuse_transmission`, screen-space-effects research 4.3; Frostbite/Crysis-style thin translucency
/// as a second, flipped Lambert lobe, ALU only). Bevy splits the energy: the front lobe keeps `1 - t`, so 0.5 halves a
/// front-lit leaf's *direct* term and gives a backlit one half of the sun, with ambient unchanged (front + back lobes sum
/// to the old total under uniform sky). Bevy calls > 0.5 "more transmitted than reflected". Never 0: a material's class and
/// pipeline follow whether it transmits at all (`--off foliagetransmission` is that comparison).
pub const LIGHT_THROUGH: Def<f32> = def!(float "render.foliage.light_through" = 0.5)
    .range(0.01, 1.0)
    .unit(Unit::Ratio)
    .help("Leaves: share of the sun that goes through them (higher: brighter against the light, darker with it)")
    .source(Source::Owner("RO-15, 2026-11-02: 0.3 read too faint, 1.0 tried and liked, \"keep at 0.5 at least\""))
    .group(Group::Foliage);

/// [`LIGHT_THROUGH`], as it is now.
#[derive(Resource, Clone, Copy, Debug)]
pub(crate) struct LeafLight(f32);

impl Default for LeafLight {
    fn default() -> Self {
        Self(LIGHT_THROUGH.default_value())
    }
}

pub(crate) fn add(app: &mut App) {
    app.init_resource::<LeafLight>()
        .add_systems(PostUpdate, follow.before(bevy::asset::AssetEventSystems));
    let _ = app.add_tunable(&LIGHT_THROUGH).bind_resource(|l: &mut LeafLight, v| l.0 = v);
}

/// Whether `m` is a leaf ([`crate::Surface::foliage`]): particles also transmit, but blend.
fn is_leaf(m: &StandardMaterial) -> bool {
    m.diffuse_transmission > 0.0 && matches!(m.alpha_mode, AlphaMode::Mask(_))
}

/// Gives every leaf material the share of now; after that only those that load, which are made with the default.
fn follow(
    light: Res<LeafLight>,
    mut events: MessageReader<AssetEvent<StandardMaterial>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let differs = |m: &StandardMaterial| is_leaf(m) && (m.diffuse_transmission - light.0).abs() > f32::EPSILON;
    let ids: Vec<AssetId<StandardMaterial>> = if light.is_changed() {
        events.clear();
        materials.iter().filter(|(_, m)| differs(m)).map(|(id, _)| id).collect()
    } else {
        let added = events.read().filter_map(|e| match e {
            AssetEvent::Added { id } => Some(*id),
            _ => None,
        });
        added.filter(|id| materials.get(*id).is_some_and(differs)).collect()
    };
    for id in ids {
        if let Some(mut material) = materials.get_mut(id) {
            material.diffuse_transmission = light.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};

    /// The switch reaches the leaves there are and the ones that load later; what is no leaf keeps its own.
    #[test]
    fn a_change_reaches_loaded_and_later_leaves_only() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default(), TunablesPlugin)).init_asset::<StandardMaterial>();
        add(&mut app);
        let made = |app: &mut App, share: f32, alpha_mode: AlphaMode| {
            let material = StandardMaterial { diffuse_transmission: share, alpha_mode, ..default() };
            app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(material)
        };
        let share = |app: &App, of: &Handle<StandardMaterial>| {
            app.world().resource::<Assets<StandardMaterial>>().get(of).expect("loaded").diffuse_transmission
        };
        let near = |a: f32, b: f32| (a - b).abs() < 1e-6;
        let start = LIGHT_THROUGH.default_value();
        let leaf = made(&mut app, start, AlphaMode::Mask(0.5));
        let wall = made(&mut app, 0.0, AlphaMode::Mask(0.5));
        let smoke = made(&mut app, 0.3, AlphaMode::Blend);
        app.update();
        assert!(near(share(&app, &leaf), start));

        app.world_mut().write_message(SetTunable::new(LIGHT_THROUGH.name(), "0.8", SetBy::Console));
        app.update();
        app.update();
        assert!(near(share(&app, &leaf), 0.8));
        let later = made(&mut app, start, AlphaMode::Mask(0.5));
        app.update();
        app.update();
        assert!(near(share(&app, &later), 0.8), "loaded after the change");
        assert!(near(share(&app, &wall), 0.0) && near(share(&app, &smoke), 0.3), "no leaves");
    }
}
