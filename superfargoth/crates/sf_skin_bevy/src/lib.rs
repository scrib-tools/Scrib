//! Skin, eyes and hair that answer to light (`docs/specs/skin-eyes-hair.md`), on any character. [`BodyPart`] on a mesh that has a
//! `StandardMaterial` names a look of [`BodyLooks`]; while the switch is on the mesh is drawn with [`BodyMaterial`] made of both, and with its
//! own material again when it goes off. Off by default. Off, or without a [`BodyPart`], nothing runs but the checks for a change.
// spec: superfargoth/docs/specs/skin-eyes-hair.md

use std::collections::HashMap;

use bevy_app::{App, Plugin, PostUpdate};
use bevy_asset::{AssetApp, AssetId, Assets, Handle, embedded_asset};
use bevy_ecs::prelude::*;
use bevy_image::Image;
use bevy_log::warn;
use bevy_pbr::{MaterialPlugin, MeshMaterial3d, StandardMaterial};
use bevy_render::RenderApp;
use bevy_shader::Shader;
use sf_tunables::{AnyDef, Def, Effect, FeatureSwitch, Group, Source, def};
use sf_tunables_bevy::TunablesAppExt;

pub mod look;
mod material;
pub mod profile;

#[cfg(test)]
mod render_tests;
#[cfg(test)]
mod shader_tests;
#[cfg(test)]
mod tests;

pub use look::{BodyLook, Looks};
pub use material::{BodyKind, BodyLight, BodyMaterial, BodyUniform, material, table_image};

/// `character.looks.enabled`.
// spec: superfargoth/docs/specs/skin-eyes-hair.md
pub const ENABLED: Def<bool> = def!(bool "character.looks.enabled" = false)
    .help("Skin, eyes and hair that answer to light as in life; off = drawn like any other thing")
    .source(Source::Guess)
    .group(Group::Characters);

/// `character.looks.full`.
pub const FULL: Def<bool> = def!(bool "character.looks.full" = false)
    .help("Skin, eyes and hair: the full light (pores, second shine, light through ears, light inside hair); off = the cheaper one")
    .source(Source::Guess)
    .group(Group::Characters);

pub const TUNABLES: &[&dyn AnyDef] = &[&ENABLED, &FULL];

/// The switch on the Features panel.
// spec: superfargoth/docs/specs/skin-eyes-hair.md
pub const LOOKS: FeatureSwitch = FeatureSwitch::new(&ENABLED).label("Skin, eyes and hair").effect(Effect::Skips).at(file!(), line!());

/// This mesh is skin, an eye or hair: a name of [`BodyLooks`].
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct BodyPart(pub String);

/// The material the mesh came with.
#[derive(Component)]
pub struct Undressed(Handle<StandardMaterial>);

/// The looks there are. Written anew by the host when its file changes: every part follows.
#[derive(Resource, Clone, Debug, Default)]
pub struct BodyLooks(pub Looks);

#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct BodySettings {
    pub enabled: bool,
    pub full: bool,
}

impl Default for BodySettings {
    fn default() -> Self {
        Self { enabled: ENABLED.default_value(), full: FULL.default_value() }
    }
}

/// One material for each pair of a mesh's own and a look.
#[derive(Resource, Default)]
struct Made {
    materials: HashMap<(AssetId<StandardMaterial>, String), Handle<BodyMaterial>>,
    /// By the bits of the look's scatter.
    tables: HashMap<u32, Handle<Image>>,
}

/// After `TunablesPlugin` and the renderer's plugins.
pub struct SkinPlugin;

impl Plugin for SkinPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "shaders/body.wesl");
        embedded_asset!(app, "shaders/body_light.wesl");
        if app.world().contains_resource::<Assets<Shader>>() {
            // The import library must stay loaded (as `load_shader_library!`).
            std::mem::forget(bevy_asset::load_embedded_asset!(app, "shaders/body_light.wesl") as Handle<Shader>);
        }
        if app.get_sub_app(RenderApp).is_some() {
            app.add_plugins(MaterialPlugin::<BodyMaterial>::default());
        } else {
            app.init_asset::<BodyMaterial>();
        }
        let looks = Looks::framework().unwrap_or_else(|e| {
            warn!("no looks for skin, eyes and hair: {e}");
            Looks::default()
        });
        app.init_resource::<BodySettings>();
        let _bound = app.add_tunable(&ENABLED).bind_resource(|s: &mut BodySettings, v| s.enabled = v);
        let _bound = app.add_tunable(&FULL).bind_resource(|s: &mut BodySettings, v| s.full = v);
        app.add_feature_switch(&LOOKS).insert_resource(BodyLooks(looks)).init_resource::<Made>().add_systems(
            PostUpdate,
            (undress.run_if(resource_changed::<BodySettings>.or_else(resource_changed::<BodyLooks>)), dress.run_if(|s: Res<BodySettings>| s.enabled)).chain(),
        );
    }
}

/// Everything back to its own material; `dress` starts anew if the switch is on.
fn undress(mut commands: Commands, mut made: ResMut<Made>, parts: Query<(Entity, &Undressed)>) {
    *made = Made::default();
    for (entity, own) in &parts {
        commands.entity(entity).remove::<(MeshMaterial3d<BodyMaterial>, Undressed)>().insert(MeshMaterial3d(own.0.clone()));
    }
}

#[allow(clippy::too_many_arguments)]
fn dress(
    mut commands: Commands,
    settings: Res<BodySettings>,
    looks: Res<BodyLooks>,
    mut made: ResMut<Made>,
    parts: Query<(Entity, &BodyPart, &MeshMaterial3d<StandardMaterial>)>,
    standard: Res<Assets<StandardMaterial>>,
    mut bodies: ResMut<Assets<BodyMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut told: Local<std::collections::HashSet<String>>,
) {
    for (entity, part, own) in &parts {
        let Some(look) = looks.0.0.get(&part.0) else {
            if told.insert(part.0.clone()) {
                warn!("no look {:?} for skin, eyes or hair", part.0);
            }
            continue;
        };
        // Not loaded yet: the next frame.
        let Some(base) = standard.get(&own.0) else { continue };
        let Made { materials, tables } = &mut *made;
        let handle = materials.entry((own.0.id(), part.0.clone())).or_insert_with(|| {
            // The texture slot of an eye or of hair stays the renderer's white.
            let table = match look {
                BodyLook::Skin(s) => Some(tables.entry(s.scatter.to_bits()).or_insert_with(|| images.add(table_image(s.scatter))).clone()),
                BodyLook::Eye(_) | BodyLook::Hair(_) => None,
            };
            bodies.add(material(base, look, table, settings.full))
        });
        commands.entity(entity).remove::<MeshMaterial3d<StandardMaterial>>().insert((MeshMaterial3d(handle.clone()), Undressed(own.0.clone())));
    }
}
