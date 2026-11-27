//! Physical materials of Morrowind furniture (interaction-adapter.md "Host fills" 1, `IN41a`): the
//! eight material tags, their [`MaterialDef`]s for the shell's `InteractionMaterials` (impact noise
//! kind and reach, how they burn) and [`classify`], a furniture def's base id to its material.
//!
//! Wood, cloth, straw and grass burn (`spread`, no structure, no burnt stage: the fire core's "last
//! destruction stage"); clay, glass, metal and stone do not. The numbers are the
//! `mw.interact.material.<m>.*` tunables ([`crate::tunables`], read through [`MaterialParams`]).
//! The four breakable tags are [`crate::breakable::material`]'s, re-exported here.

use sf_interaction::{Flammable, MaterialDef, TagId};

pub use crate::breakable::material::{CLAY, CLOTH, GLASS, WOOD};

pub const STRAW: TagId = TagId::of("straw");
pub const METAL: TagId = TagId::of("metal");
pub const STONE: TagId = TagId::of("stone");
pub const GRASS: TagId = TagId::of("grass");

/// One of the eight material tags, in the spec's table order (also the order of
/// [`material_defs`] and of the shell's noise kinds).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Material {
    Wood,
    Cloth,
    Straw,
    Clay,
    Glass,
    Metal,
    Stone,
    Grass,
}

impl Material {
    /// Every material, in table order.
    pub const ALL: [Self; 8] =
        [Self::Wood, Self::Cloth, Self::Straw, Self::Clay, Self::Glass, Self::Metal, Self::Stone, Self::Grass];

    /// Its lowercase name (the tag's string and the tunables' `<m>`).
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Wood => "wood",
            Self::Cloth => "cloth",
            Self::Straw => "straw",
            Self::Clay => "clay",
            Self::Glass => "glass",
            Self::Metal => "metal",
            Self::Stone => "stone",
            Self::Grass => "grass",
        }
    }

    /// Its tag.
    #[must_use]
    pub const fn tag(self) -> TagId {
        match self {
            Self::Wood => WOOD,
            Self::Cloth => CLOTH,
            Self::Straw => STRAW,
            Self::Clay => CLAY,
            Self::Glass => GLASS,
            Self::Metal => METAL,
            Self::Stone => STONE,
            Self::Grass => GRASS,
        }
    }

    /// The noise kind of an impact on it, `noise.impact.<m>` (the shell's `noise.` kinds).
    #[must_use]
    pub const fn noise(self) -> TagId {
        match self {
            Self::Wood => TagId::of("noise.impact.wood"),
            Self::Cloth => TagId::of("noise.impact.cloth"),
            Self::Straw => TagId::of("noise.impact.straw"),
            Self::Clay => TagId::of("noise.impact.clay"),
            Self::Glass => TagId::of("noise.impact.glass"),
            Self::Metal => TagId::of("noise.impact.metal"),
            Self::Stone => TagId::of("noise.impact.stone"),
            Self::Grass => TagId::of("noise.impact.grass"),
        }
    }

    /// Whether it burns (has `ignite_heat` / `fuel_s` tunables and a [`Flammable`]).
    #[must_use]
    pub const fn flammable(self) -> bool {
        matches!(self, Self::Wood | Self::Cloth | Self::Straw | Self::Grass)
    }

    /// Its index in [`Self::ALL`].
    #[must_use]
    pub const fn index(self) -> usize {
        self as usize
    }

    /// The material whose tag is `tag`, if any.
    #[must_use]
    pub fn of_tag(tag: TagId) -> Option<Self> {
        Self::ALL.into_iter().find(|m| m.tag() == tag)
    }
}

/// How a flammable material burns, from its tunables.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Burn {
    /// `mw.interact.material.<m>.ignite_heat`, ratio.
    pub ignite_heat: f32,
    /// `mw.interact.material.<m>.fuel_s`, s.
    pub fuel_s: f32,
}

/// Which [`MaterialParams`] value a material tunable sets (the shell binds each
/// [`crate::tunables::MATERIAL_FIELDS`] row with [`MaterialParams::set`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MaterialField {
    /// `impact_reach_m`.
    Reach(Material),
    /// `ignite_heat` (flammable materials only).
    Ignite(Material),
    /// `fuel_s` (flammable materials only).
    Fuel(Material),
}

/// The values [`material_defs`] reads, one row per [`Material`] (defaults from the tunables'
/// declarations).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MaterialParams {
    /// Impact noise reach per material, m (0 = silent).
    pub reach_m: [f32; 8],
    /// How each material burns; `None` for the ones that do not.
    pub burn: [Option<Burn>; 8],
}

impl MaterialParams {
    /// Sets `field` to `v`; ignition and fuel of a material that does not burn are ignored (it has
    /// no such tunable).
    pub fn set(&mut self, field: MaterialField, v: f32) {
        match field {
            MaterialField::Reach(m) => self.reach_m[m.index()] = v,
            MaterialField::Ignite(m) => {
                if let Some(b) = &mut self.burn[m.index()] {
                    b.ignite_heat = v;
                }
            }
            MaterialField::Fuel(m) => {
                if let Some(b) = &mut self.burn[m.index()] {
                    b.fuel_s = v;
                }
            }
        }
    }
}

impl Default for MaterialParams {
    fn default() -> Self {
        let mut p = Self {
            reach_m: [0.0; 8],
            burn: Material::ALL.map(|m| m.flammable().then_some(Burn { ignite_heat: 0.0, fuel_s: 0.0 })),
        };
        for (def, field) in crate::tunables::MATERIAL_FIELDS {
            p.set(field, def.default_value());
        }
        p
    }
}

/// One [`MaterialDef`] per material, in [`Material::ALL`] order.
#[must_use]
pub fn material_defs(p: &MaterialParams) -> Vec<MaterialDef> {
    Material::ALL
        .into_iter()
        .map(|m| MaterialDef {
            id: m.tag(),
            flammable: p.burn[m.index()].map(|b| Flammable {
                ignite_heat: b.ignite_heat,
                fuel_s: b.fuel_s,
                burnt_stage: None,
                spread: true,
                structure: false,
            }),
            noise: m.noise(),
            impact_reach_m: p.reach_m[m.index()],
        })
        .collect()
}

/// Id tokens with no material row: impacts use the reference reach, never fuel.
const UNMAPPED_TOKENS: &[&str] = &["bone", "ebony", "daedric"];
const CLOTH_TOKENS: &[&str] = &["rug", "carpet", "tapestry", "banner", "curtain", "bedroll", "hammock", "pillow", "sack"];
const STRAW_TOKENS: &[&str] = &["hay", "straw", "basket"];
const METAL_TOKENS: &[&str] = &["metal", "iron", "steel", "silver", "gold", "brass", "dwrv", "dwemer"];
const STONE_TOKENS: &[&str] = &["stone", "rock"];

/// The material of a furniture def's base id (`furn_*` / `active_*` seats, beds, tables, counters,
/// shelves), by its `_` tokens, case-insensitive: bone, ebony and daedric first (`None`), then cloth,
/// straw, metal and stone; any other id is wood (every census kind is joinery). A breakable's class
/// material overrides it (the shell's `breakable::attach`).
#[must_use]
pub fn classify(id: &str) -> Option<TagId> {
    let id = id.to_ascii_lowercase();
    let tokens: Vec<&str> = id.split('_').collect();
    let has = |set: &[&str]| tokens.iter().any(|t| set.contains(t));
    if has(UNMAPPED_TOKENS) {
        return None;
    }
    let m = if has(CLOTH_TOKENS) {
        Material::Cloth
    } else if has(STRAW_TOKENS) {
        Material::Straw
    } else if has(METAL_TOKENS) {
        Material::Metal
    } else if has(STONE_TOKENS) {
        Material::Stone
    } else {
        Material::Wood
    };
    Some(m.tag())
}
