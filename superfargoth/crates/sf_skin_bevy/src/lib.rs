//! Skin, eyes and hair that answer to light (`docs/specs/skin-eyes-hair.md`), on any character. [`BodyPart`] on a mesh that has a
//! `StandardMaterial` names a look of [`BodyLooks`]; while the switch is on the mesh is drawn with [`BodyMaterial`] made of both, and with its
//! own material again when it goes off. Off by default. Off, or without a [`BodyPart`], nothing runs but the checks for a change.
// spec: superfargoth/docs/specs/skin-eyes-hair.md

use std::collections::HashMap;

use bevy_app::{App, Plugin, PostUpdate};
use bevy_asset::{AssetApp, AssetEvent, AssetId, Assets, Handle, embedded_asset};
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

pub use look::{BodyLook, Looks, Style, Styles};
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

/// `character.looks.style`: a name of [`BodyStyles`].
pub const STYLE: Def<&'static str> = def!(text "character.looks.style" = "natural")
    .help("How strongly skin and eyes answer to light: a name of framework/human/look_styles.ron")
    .source(Source::Guess)
    .group(Group::Characters);

pub const TUNABLES: &[&dyn AnyDef] = &[&ENABLED, &FULL, &STYLE];

/// The switch on the Features panel.
// spec: superfargoth/docs/specs/skin-eyes-hair.md
pub const LOOKS: FeatureSwitch = FeatureSwitch::new(&ENABLED).label("Skin, eyes and hair").effect(Effect::Skips).at(file!(), line!());

/// This mesh is skin, an eye or hair: a name of [`BodyLooks`].
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct BodyPart(pub String);

/// On a mesh while it wears a look, in place of its `MeshMaterial3d<StandardMaterial>`: the material it came with. What copies a mesh takes
/// this one and the [`BodyPart`], and the copy is dressed as its part is.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct Undressed(Handle<StandardMaterial>);

impl Undressed {
    pub fn material(&self) -> &Handle<StandardMaterial> {
        &self.0
    }
}

/// The looks there are. Written anew by the host when its file changes: every part follows.
#[derive(Resource, Clone, Debug, Default)]
pub struct BodyLooks(pub Looks);

/// The styles there are, written anew by the host as [`BodyLooks`].
#[derive(Resource, Clone, Debug, Default)]
pub struct BodyStyles(pub Styles);

#[derive(Resource, Clone, Debug, PartialEq, Eq)]
pub struct BodySettings {
    pub enabled: bool,
    pub full: bool,
    /// Of [`BodyStyles`]; a name that is none draws the looks as they are.
    pub style: String,
}

/// Where the meshes get their looks, in `PostUpdate`. What hands out a mesh with a [`BodyPart`] before it is never drawn without one.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SkinSystems;

impl Default for BodySettings {
    fn default() -> Self {
        Self { enabled: ENABLED.default_value(), full: FULL.default_value(), style: STYLE.default_value().to_owned() }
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
        let styles = Styles::framework().unwrap_or_else(|e| {
            warn!("no styles for skin, eyes and hair: {e}");
            Styles::default()
        });
        app.init_resource::<BodySettings>();
        let _bound = app.add_tunable(&ENABLED).bind_resource(|s: &mut BodySettings, v| s.enabled = v);
        let _bound = app.add_tunable(&FULL).bind_resource(|s: &mut BodySettings, v| s.full = v);
        let _bound = app.add_tunable(&STYLE).bind_resource(|s: &mut BodySettings, v| v.clone_into(&mut s.style));
        app.add_feature_switch(&LOOKS).insert_resource(BodyLooks(looks)).insert_resource(BodyStyles(styles)).init_resource::<Made>().add_systems(
            PostUpdate,
            (
                undress.run_if(
                    resource_changed::<BodySettings>.or_else(resource_changed::<BodyLooks>).or_else(resource_changed::<BodyStyles>).or_else(own_changed),
                ),
                dress.run_if(|s: Res<BodySettings>| s.enabled),
            )
                .chain()
                .in_set(SkinSystems),
        );
    }
}

/// A material something is made of was written.
fn own_changed(mut events: MessageReader<AssetEvent<StandardMaterial>>, made: Res<Made>) -> bool {
    // All are read, also when nothing is made.
    let written: Vec<_> = events.read().filter_map(|e| if let AssetEvent::Modified { id } = e { Some(*id) } else { None }).collect();
    !made.materials.is_empty() && written.iter().any(|id| made.materials.keys().any(|(own, _)| own == id))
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
    (looks, styles): (Res<BodyLooks>, Res<BodyStyles>),
    mut made: ResMut<Made>,
    parts: Query<(Entity, &BodyPart, &MeshMaterial3d<StandardMaterial>)>,
    standard: Res<Assets<StandardMaterial>>,
    mut bodies: ResMut<Assets<BodyMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut told: Local<std::collections::HashSet<String>>,
) {
    if parts.is_empty() {
        return;
    }
    let style = styles.0.0.get(&settings.style).copied().unwrap_or_else(|| {
        if told.insert(settings.style.clone()) {
            warn!("no style {:?} for skin, eyes and hair: they are drawn as they are", settings.style);
        }
        Style::default()
    });
    for (entity, part, own) in &parts {
        let Some(look) = looks.0.0.get(&part.0).map(|l| l.styled(&style)) else {
            if told.insert(part.0.clone()) {
                warn!("no look {:?} for skin, eyes or hair", part.0);
            }
            continue;
        };
        // Not loaded yet: the next frame.
        let Some(base) = standard.get(&own.0) else { continue };
        let Made { materials, tables } = &mut *made;
        let key = (own.0.id(), part.0.clone());
        if !materials.contains_key(&key) {
            // Those of materials that are gone.
            materials.retain(|(own, _), _| standard.contains(*own));
        }
        let handle = materials.entry(key).or_insert_with(|| {
            // The texture slot of an eye or of hair stays the renderer's white.
            let table = match &look {
                BodyLook::Skin(s) => Some(tables.entry(s.scatter.to_bits()).or_insert_with(|| images.add(table_image(s.scatter))).clone()),
                BodyLook::Eye(_) | BodyLook::Hair(_) => None,
            };
            bodies.add(material(base, &look, table, settings.full))
        });
        commands.entity(entity).remove::<MeshMaterial3d<StandardMaterial>>().insert((MeshMaterial3d(handle.clone()), Undressed(own.0.clone())));
    }
}
