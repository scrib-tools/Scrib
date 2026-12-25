//! [`BladeStyleDef`] (plain data) as the renderer's `GrassStyle`.

use bevy_color::Color;
use bevy_math::Vec2;
use bevy_grass::{GrassBlade, GrassSpecies, GrassStyle};
use sf_groundcover::styles::{BladeOverrides, BladeStyleDef, SubSpeciesDef};

/// Most sub-species a style lists: `bevy_grass` mixes at most 16 species, the style's own blades included.
// tunables: const (a capacity: bevy_grass mixes at most 16 species per field)
pub const MAX_SUB_SPECIES: usize = 15;

/// One [`BladeStyleDef`] as a `GrassStyle`. A non-empty `species` list replaces the preset's own ([`sub_species`]).
pub fn blade_style(def: &BladeStyleDef) -> Result<GrassStyle, String> {
    let mut s = GrassStyle::preset(&def.base.to_ascii_uppercase()).ok_or_else(|| {
        format!("groundcover data: blade style {:?} starts from preset {:?}, which bevy_grass does not have", def.name, def.base)
    })?;
    let srgb = |c: [f32; 3]| Color::srgb(c[0], c[1], c[2]);
    apply_blade(&mut s.blade, &def.blade);
    let (v, o) = (&mut s.variation, &def.variation);
    set(&mut v.patch_color, o.patch_color.map(srgb));
    set(&mut v.patch_amount, o.patch_amount);
    set(&mut v.patch_size, o.patch_size_m);
    set(&mut v.dry_tips, o.dry_tips);
    set(&mut v.dead_share, o.dead_share);
    set(&mut v.tufts, o.tufts);
    set(&mut v.tuft_spacing, o.tuft_spacing_m);
    set(&mut v.bare_share, o.bare_share);
    set(&mut v.bare_patch_size, o.bare_patch_size_m);
    set(&mut s.ground_tint.color, def.ground_tint.color.map(srgb));
    set(&mut s.ground_tint.amount, def.ground_tint.amount);
    set(&mut s.toon_bands, def.toon_bands);
    if !def.species.is_empty() {
        if def.species.len() > MAX_SUB_SPECIES {
            return Err(format!(
                "groundcover data: blade style {:?} lists {} species, more than the {MAX_SUB_SPECIES} bevy_grass mixes with its own",
                def.name,
                def.species.len()
            ));
        }
        let species = def.species.iter().map(|sp| sub_species(def, sp)).collect::<Result<Vec<_>, _>>()?;
        s.species = species.into();
    }
    Ok(s)
}

/// One [`SubSpeciesDef`] of `style` as a `GrassSpecies`: its base blade (a species preset by lower-case name, or
/// `style:<preset>` for a style preset's own blade) with its overrides. An unknown base is an error naming it.
fn sub_species(style: &BladeStyleDef, def: &SubSpeciesDef) -> Result<GrassSpecies, String> {
    let base = match def.base.strip_prefix("style:") {
        Some(preset) => GrassStyle::preset(&preset.to_ascii_uppercase()).map(|p| p.blade),
        None => species_preset(&def.base),
    };
    let mut blade = base.ok_or_else(|| {
        format!(
            "groundcover data: blade style {:?} mixes in species {:?}, which bevy_grass does not have (a species preset, or style:<preset>)",
            style.name, def.base
        )
    })?;
    apply_blade(&mut blade, &def.blade);
    Ok(GrassSpecies::new(blade, def.share).clustered(def.clustering))
}

/// The `bevy_grass` species preset (a `GrassBlade` constant) by its lower-case name.
fn species_preset(name: &str) -> Option<GrassBlade> {
    Some(match name {
        "seed_heads" => GrassBlade::SEED_HEADS,
        "white_flowers" => GrassBlade::WHITE_FLOWERS,
        "yellow_flowers" => GrassBlade::YELLOW_FLOWERS,
        "clover" => GrassBlade::CLOVER,
        "broad_leaf" => GrassBlade::BROAD_LEAF,
        "moss" => GrassBlade::MOSS,
        "fern" => GrassBlade::FERN,
        "bracken" => GrassBlade::BRACKEN,
        "leaf_litter" => GrassBlade::LEAF_LITTER,
        "cotton_grass" => GrassBlade::COTTON_GRASS,
        "cattail" => GrassBlade::CATTAIL,
        "cornflower" => GrassBlade::CORNFLOWER,
        "poppy" => GrassBlade::POPPY,
        _ => return None,
    })
}

/// The data's blade overrides on `b`.
fn apply_blade(b: &mut GrassBlade, o: &BladeOverrides) {
    let srgb = |c: [f32; 3]| Color::srgb(c[0], c[1], c[2]);
    set(&mut b.height, o.height_m.map(Vec2::from));
    set(&mut b.width, o.width_m);
    set(&mut b.lean, o.lean);
    set(&mut b.stiffness, o.stiffness);
    set(&mut b.root_color, o.root_color.map(srgb));
    set(&mut b.tip_color, o.tip_color.map(srgb));
    set(&mut b.root_occlusion, o.root_occlusion);
    set(&mut b.translucency, o.translucency);
    set(&mut b.specular, o.specular);
    set(&mut b.twist, o.twist);
    set(&mut b.droop, o.droop);
    set(&mut b.fold, o.fold);
    set(&mut b.head_length, o.head_length);
    set(&mut b.head_width, o.head_width_m);
    set(&mut b.head_color, o.head_color.map(srgb));
}

/// `*field = value` when the data gives one.
fn set<T>(field: &mut T, value: Option<T>) {
    if let Some(v) = value {
        *field = v;
    }
}
