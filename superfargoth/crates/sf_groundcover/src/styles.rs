//! The look of blade species as plain data: a renderer preset and the fields a file changes on it. The renderer
//! (`sf_groundcover_bevy::styles`) turns a [`BladeStyleDef`] into its own style.

use serde::Deserialize;

/// An sRGB colour, each channel 0 to 1.
pub type Srgb = [f32; 3];

/// One blade style: a renderer preset and the look fields the data changes on it (slice GC-3e1). Plain data: the
/// renderer turns it into its own style (`sf_groundcover_bevy::styles::blade_style`). The preset's own
/// density is never used (the species density sets each field's), so there is no density here.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BladeStyleDef {
    /// What `Blade(style: ..)` names.
    pub name: String,
    /// The renderer preset it starts from, as the preset's lower-case name (`"meadow"`).
    pub base: String,
    /// Overrides of the blade's look; `None` keeps the preset's.
    #[serde(default)]
    pub blade: BladeOverrides,
    /// Overrides of the field's variation.
    #[serde(default)]
    pub variation: VariationOverrides,
    /// Overrides of the ground showing through at the foot.
    #[serde(default)]
    pub ground_tint: GroundTintOverrides,
    /// The rule channel (by the name the game's data gives it) whose ground sets the ground tint colour: the linear mean
    /// of its layers' mean albedo (slice GC-3e2a). An explicit `ground_tint.color` wins; `None` keeps the preset's.
    #[serde(default)]
    pub ground_from: Option<String>,
    /// Flat toon shading bands; 0 shades physically.
    #[serde(default)]
    pub toon_bands: Option<u32>,
    /// Other plants among the style's own blades (slice GC-3e2c). A non-empty list replaces the preset's own species
    /// list; an empty one keeps it. At most 15 (the renderer mixes 16 with the style's own blades).
    #[serde(default)]
    pub species: Vec<SubSpeciesDef>,
}

/// One plant growing among a blade style's own blades (`bevy_grass::GrassSpecies`; slice GC-3e2c): a blade preset
/// with overrides and its share of the field.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SubSpeciesDef {
    /// The blade it starts from: a `bevy_grass` species preset by its lower-case name (`"seed_heads"`), or
    /// `"style:<preset>"` for a style preset's own blade (`"style:pampas"`).
    pub base: String,
    /// Share of the field's blades, 0 to 1.
    pub share: f32,
    /// Growing in patches about a metre across, 0 (scattered) to 1 (only in patches).
    #[serde(default)]
    pub clustering: f32,
    /// Overrides of the base blade's look.
    #[serde(default)]
    pub blade: BladeOverrides,
}

/// Overrides of one blade's look (`bevy_grass::GrassBlade`); every `None` keeps the base preset's value.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct BladeOverrides {
    /// Shortest and tallest blade, metres.
    pub height_m: Option<[f32; 2]>,
    /// Blade width at the root, metres.
    pub width_m: Option<f32>,
    /// Tip lean at rest, fraction of the height.
    pub lean: Option<f32>,
    /// Resistance to wind, 0 to 1.
    pub stiffness: Option<f32>,
    pub root_color: Option<Srgb>,
    pub tip_color: Option<Srgb>,
    /// Root darkening, 0 to 1.
    pub root_occlusion: Option<f32>,
    /// Back-lit glow, 0 to 1.
    pub translucency: Option<f32>,
    /// Sheen on the upper half, 0 to 1.
    pub specular: Option<f32>,
    /// Twist along the blade, turns at the tip.
    pub twist: Option<f32>,
    /// Droop, 0 (upright) to 1.
    pub droop: Option<f32>,
    /// Fold along the midrib, 0 to 1.
    pub fold: Option<f32>,
    /// Seed head or flower length, share of the blade; 0 for none.
    pub head_length: Option<f32>,
    /// Head width, metres.
    pub head_width_m: Option<f32>,
    pub head_color: Option<Srgb>,
}

/// Overrides of a field's variation (`bevy_grass::GrassVariation`); every `None` keeps the base preset's value.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct VariationOverrides {
    pub patch_color: Option<Srgb>,
    /// How far blades in a patch take on the patch colour, 0 to 1.
    pub patch_amount: Option<f32>,
    /// Colour patch size, metres.
    pub patch_size_m: Option<f32>,
    /// Drying toward straw at the tips, 0 to 1.
    pub dry_tips: Option<f32>,
    /// Share of dead blades, 0 to 1.
    pub dead_share: Option<f32>,
    /// Tuft gathering, 0 (even) to 1.
    pub tufts: Option<f32>,
    /// Distance between tufts, metres.
    pub tuft_spacing_m: Option<f32>,
    /// Share of bare ground, 0 to 1.
    pub bare_share: Option<f32>,
    /// Bare patch size, metres.
    pub bare_patch_size_m: Option<f32>,
}

/// Overrides of the ground tint (`bevy_grass::GroundTint`); every `None` keeps the base preset's value.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct GroundTintOverrides {
    pub color: Option<Srgb>,
    /// How far the lowest third of each blade blends toward the colour, 0 to 1.
    pub amount: Option<f32>,
}
