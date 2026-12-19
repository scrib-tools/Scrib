//! The look of the foam (water-river-flow.md RF-4, FO-1): the settings of `water_foam.wesl`, the uniform slots they fill
//! ([`slots`], read by `lib.rs` `params`), and the texture the foam is cut from.
//!
//! The texture is content: the host lists the files of [`FOAM_DIR`] ([`WaterFoamFiles`], any file a mod adds is one more choice),
//! [`WATER_FOAM_TEXTURE`] names one, the asset server loads it through the VFS and a saved edit reloads it. A square power-of-two
//! grey picture works (`sf_water::foam_pattern`); with no file, or one that does not read, the generated stand-in stays.

use bevy_asset::{AssetEvent, AssetServer, Assets, Handle};
use bevy_ecs::message::{MessageCursor, Messages};
use bevy_ecs::prelude::*;
use bevy_image::Image;
use bevy_math::Vec4;
use bevy_render::render_resource::TextureFormat;
use sf_tunables::{def, Def, Group, Source, Unit};

/// The folder (in the VFS) whose pictures the foam can be cut from.
pub const FOAM_DIR: &str = "framework/water/foam";

/// The noise period every water pattern wraps at, in metres (`water_foam.wesl`, `water_material.wesl`).
const PERIOD_M: f32 = 1024.0; // tunables: const (maths: the water noise period, shared with the shader)

/// Height of a row pair of the lattice over its width: `sqrt(3)` (a hexagonal lattice).
const ROW_PAIR: f32 = 1.732_050_8; // tunables: const (maths: sqrt 3)

/// `water.foam.look`: the new foam, or the one before.
pub const WATER_FOAM_LOOK: Def<bool> = def!(bool "water.foam.look" = true)
    .help("The new foam: a texture cut by the amount of foam, thin foam is holes then threads; off = the foam before")
    .source(Source::Industry("Crest (MIT) WhiteFoamTexture: the foam texture thresholded by the foam amount; water-river-flow.md RF-4"))
    .group(Group::Water);

/// `water.foam.texture`: which picture of [`FOAM_DIR`] (by file name, with or without `.png`); empty or unknown = the first.
pub const WATER_FOAM_TEXTURE: Def<&'static str> = def!(text "water.foam.texture" = "")
    .help("Foam texture: the name of a picture in framework/water/foam (empty = the first one); a file saved there is read again at once (picture cut style only)")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.foam.amount`: scale of the amount of foam every source gives.
pub const WATER_FOAM_AMOUNT: Def<f32> = def!(float "water.foam.amount" = 1.0)
    .range(0.0, 3.0)
    .unit(Unit::Ratio)
    .help("Foam: how much foam every source makes (breakers, shores, speed, objects; 0 = none, 1 = as measured)")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.foam.tile_m`: the metres one copy of the picture spans.
pub const WATER_FOAM_TILE_M: Def<f32> = def!(float "water.foam.tile_m" = 1.5)
    .range(0.25, 32.0)
    .unit(Unit::Meters)
    .help("Foam: metres one copy of the texture covers (smaller = finer foam) (picture cut style only)")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.foam.patch_m`: the spacing of the turned copies that hide the repeat.
pub const WATER_FOAM_PATCH_M: Def<f32> = def!(float "water.foam.patch_m" = 0.8)
    .range(0.25, 32.0)
    .unit(Unit::Meters)
    .help("Foam: size of the patches of the texture, each turned and shifted at random so no repeat shows (picture cut style only)")
    .source(Source::Reference("ocean-renderer-godot-csharp bea668b foam_composite.gdshaderinc: hex tiling after Mikkelsen 2022"))
    .group(Group::Water);

/// `water.foam.soft_fresh`: the softness of the edges of fresh foam.
pub const WATER_FOAM_SOFT_FRESH: Def<f32> = def!(float "water.foam.soft_fresh" = 0.06)
    .range(0.001, 0.5)
    .unit(Unit::Ratio)
    .help("Foam: softness of the edge of fresh foam (small = crisp bubbles) (picture cut style only)")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.foam.soft_aged`: the softness of the edges of old foam.
pub const WATER_FOAM_SOFT_AGED: Def<f32> = def!(float "water.foam.soft_aged" = 0.12)
    .range(0.001, 0.5)
    .unit(Unit::Ratio)
    .help("Foam: softness of the edge of old foam (larger = a blurred, milky film) (picture cut style only)")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.foam.blur_mips`: how many mip levels coarser old foam is read.
pub const WATER_FOAM_BLUR_MIPS: Def<f32> = def!(float "water.foam.blur_mips" = 0.5)
    .range(0.0, 6.0)
    .unit(Unit::None)
    .help("Foam: mip levels an old foam is blurred by (0 = it keeps its detail as it ages) (picture cut style only)")
    .source(Source::Reference("ocean-renderer-godot-csharp bea668b foam_composite.gdshaderinc: age as blur"))
    .group(Group::Water);

/// `water.foam.relief_m`: how high the foam stands.
pub const WATER_FOAM_RELIEF_M: Def<f32> = def!(float "water.foam.relief_m" = 0.01)
    .range(0.0, 0.2)
    .unit(Unit::Meters)
    .help("Foam: how high the foam stands over the water, in metres (bends the light; 0 = flat) (picture cut style only)")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.foam.albedo`: brightness of fresh foam.
pub const WATER_FOAM_ALBEDO: Def<f32> = def!(float "water.foam.albedo" = 0.9)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Foam: brightness of fresh foam (picture cut style only)")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.foam.albedo_aged`: brightness of old foam.
pub const WATER_FOAM_ALBEDO_AGED: Def<f32> = def!(float "water.foam.albedo_aged" = 0.7)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Foam: brightness of old foam (picture cut style only)")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.foam.aged_tint`: how far old foam takes the colour of the water.
pub const WATER_FOAM_AGED_TINT: Def<f32> = def!(float "water.foam.aged_tint" = 0.35)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Foam: how far old foam takes the colour of the water under it (0 = stays white) (picture cut style only)")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.foam.roughness`: the roughness of the foam.
pub const WATER_FOAM_ROUGHNESS: Def<f32> = def!(float "water.foam.roughness" = 0.75)
    .range(0.05, 1.0)
    .unit(Unit::Ratio)
    .help("Foam: roughness of its surface (high = no glint) (picture cut style only)")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.foam.air`: how much air shows under the surface.
pub const WATER_FOAM_AIR: Def<f32> = def!(float "water.foam.air" = 0.25)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Foam: the milky cloud of bubbles under the surface (0 = none) (picture cut style only)")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.foam.air_depth_m`: how deep that cloud is seen.
pub const WATER_FOAM_AIR_DEPTH_M: Def<f32> = def!(float "water.foam.air_depth_m" = 0.15)
    .range(0.0, 2.0)
    .unit(Unit::Meters)
    .help("Foam: how far under the surface the bubble cloud sits, so it shifts when you move (picture cut style only)")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.foam.blend_exponent`: how sharply the turned copies are blended.
pub const WATER_FOAM_BLEND_EXPONENT: Def<f32> = def!(float "water.foam.blend_exponent" = 7.0)
    .range(1.0, 16.0)
    .unit(Unit::None)
    .help("Foam: how sharply the turned copies of the texture meet (high = seams of foam hold their shape, low = they smear) (picture cut style only)")
    .source(Source::Reference("Mikkelsen 2022, Practical Real-Time Hex-Tiling: the blend weights raised to a power"))
    .group(Group::Water);

/// `water.foam.grain`: how much of the picture's own greys shows in the foam.
pub const WATER_FOAM_GRAIN: Def<f32> = def!(float "water.foam.grain" = 0.8)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Foam: how much of the texture shows inside the foam (0 = flat white, like paint; 1 = thin film lets the water through, only the ridges are white) (picture cut style only)")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.foam.style`: `RayEngine`'s foam (FO-3), the picture cut (FO-1), or Swash's foam look (F1, inside the shore
/// window only until F2), all under [`WATER_FOAM_LOOK`].
pub const WATER_FOAM_STYLE: Def<&'static str> = def!(choice "water.foam.style" = "cut")
    .choices(&["rayengine", "cut", "swash"])
    .help("Foam style: rayengine = RayEngine's bubbles and lace, thin foam opens into lace, thick foam a white roll; cut = the foam texture cut by the amount (the one before); swash = Swash's foam look from the simulated shore window")
    .source(Source::Owner("2026-12-18: RayEngine's foam (fee796c) failed the owner's look (WA-42: still a white splash with a hard border, never moving; \"our foam looked a bit better\"): the cut is the default again, RayEngine's stays a choice; swash = Swash foam look, shore-sim.md F1"))
    .group(Group::Water);

/// `water.foam.bubble_m`: the size of `RayEngine`'s bubbles.
pub const WATER_FOAM_BUBBLE_M: Def<f32> = def!(float "water.foam.bubble_m" = 0.4)
    .range(0.05, 10.0)
    .unit(Unit::Meters)
    .help("Foam (RayEngine style): metres across its big bubbles; the small ones are 0.37 of it, the lace three times it")
    .source(Source::Reference("RayEngine fee796c shaders/library/Water.surface.hlsl: FoamSize = 0.4 range(0.05, 10)"))
    .group(Group::Water);

/// `water.foam.color`: the colour of `RayEngine`'s foam.
pub const WATER_FOAM_COLOR: Def<[f32; 3]> = def!(float3 "water.foam.color" = [0.78, 0.8, 0.8])
    .range([0.0, 0.0, 0.0], [1.0, 1.0, 1.0])
    .unit(Unit::Ratio)
    .help("Foam (RayEngine style): its colour, red green blue 0-1 (the roll is a little whiter)")
    .source(Source::Reference("RayEngine fee796c shaders/library/Water.surface.hlsl: FoamColor = (0.78, 0.8, 0.8)"))
    .group(Group::Water);

/// `water.foam.whitewater_m`: how high the whitewater roll stands at the most foam.
pub const WATER_FOAM_WHITEWATER_M: Def<f32> = def!(float "water.foam.whitewater_m" = 0.3)
    .range(0.0, 2.0)
    .unit(Unit::Meters)
    .help("Foam (RayEngine style): how thick the white roll of the thickest foam stands, in metres (breakers, churning water, a fall's landing; 0 = no roll)")
    .source(Source::Reference("RayEngine fee796c shaders/water/Foam.h: WHITEWATER_HEIGHT 0.6 x the swell's amplitude; one height here (0.6 x a 0.5 m swell)"))
    .group(Group::Water);

/// `water.foam.cover_roughness`: the roughness of `RayEngine`'s foam layer.
pub const WATER_FOAM_COVER_ROUGHNESS: Def<f32> = def!(float "water.foam.cover_roughness" = 0.8)
    .range(0.05, 1.0)
    .unit(Unit::Ratio)
    .help("Foam (RayEngine style): roughness of the foam layer (high = no glint)")
    .source(Source::Reference("RayEngine fee796c shaders/SceneAccess.hlsli MakeCoverSurface: roughness 0.8, F0 0.02"))
    .group(Group::Water);

/// The foam's look (bound from [`crate::TUNABLES`] by the host; live both ways).
#[derive(Resource, Clone, Debug, PartialEq)]
pub struct WaterFoamSettings {
    /// [`WATER_FOAM_LOOK`].
    pub look: bool,
    /// [`WATER_FOAM_TEXTURE`].
    pub texture: String,
    pub amount: f32,
    pub tile_m: f32,
    pub patch_m: f32,
    pub soft_fresh: f32,
    pub soft_aged: f32,
    pub blur_mips: f32,
    pub relief_m: f32,
    pub albedo: f32,
    pub albedo_aged: f32,
    pub aged_tint: f32,
    pub roughness: f32,
    pub air: f32,
    pub air_depth_m: f32,
    pub blend_exponent: f32,
    pub grain: f32,
    /// [`WATER_FOAM_STYLE`] is `rayengine`.
    pub rayengine: bool,
    /// [`WATER_FOAM_STYLE`] is `swash` (F1: Swash's foam look from the shore window's simulation).
    pub swash: bool,
    pub bubble_m: f32,
    pub color: [f32; 3],
    pub whitewater_m: f32,
    pub cover_roughness: f32,
}

impl Default for WaterFoamSettings {
    fn default() -> Self {
        Self {
            look: WATER_FOAM_LOOK.default_value(),
            texture: WATER_FOAM_TEXTURE.default_value().to_owned(),
            amount: WATER_FOAM_AMOUNT.default_value(),
            tile_m: WATER_FOAM_TILE_M.default_value(),
            patch_m: WATER_FOAM_PATCH_M.default_value(),
            soft_fresh: WATER_FOAM_SOFT_FRESH.default_value(),
            soft_aged: WATER_FOAM_SOFT_AGED.default_value(),
            blur_mips: WATER_FOAM_BLUR_MIPS.default_value(),
            relief_m: WATER_FOAM_RELIEF_M.default_value(),
            albedo: WATER_FOAM_ALBEDO.default_value(),
            albedo_aged: WATER_FOAM_ALBEDO_AGED.default_value(),
            aged_tint: WATER_FOAM_AGED_TINT.default_value(),
            roughness: WATER_FOAM_ROUGHNESS.default_value(),
            air: WATER_FOAM_AIR.default_value(),
            air_depth_m: WATER_FOAM_AIR_DEPTH_M.default_value(),
            blend_exponent: WATER_FOAM_BLEND_EXPONENT.default_value(),
            grain: WATER_FOAM_GRAIN.default_value(),
            rayengine: WATER_FOAM_STYLE.default_value() == "rayengine",
            swash: WATER_FOAM_STYLE.default_value() == "swash",
            bubble_m: WATER_FOAM_BUBBLE_M.default_value(),
            color: WATER_FOAM_COLOR.default_value(),
            whitewater_m: WATER_FOAM_WHITEWATER_M.default_value(),
            cover_roughness: WATER_FOAM_COVER_ROUGHNESS.default_value(),
        }
    }
}

/// The pictures of [`FOAM_DIR`] the host found, as asset paths in name order (empty: the generated stand-in only).
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub struct WaterFoamFiles(pub Vec<String>);

/// Copies of a length across one noise period: whole, at least one (the lattice wraps on whole copies).
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn copies(length_m: f32, per: f32) -> f32 {
    let l = if length_m.is_finite() { length_m.max(1e-3) } else { 1.0 };
    (PERIOD_M / (l * per)).round().clamp(1.0, 65_536.0)
}

/// The uniform's `foam_look` to `foam_look5` (`water_common.wesl` `WaterParams`, `water_foam.wesl`): (on 0/1; the texture's tiles
/// per noise period; lattice corners across; lattice row pairs down), (edge softness fresh, aged; mips an old foam is blurred by;
/// relief m), (albedo fresh, aged; aged tint; roughness), (air under the surface; its depth m; amount scale; blend exponent), (the picture's greys in the foam;
/// `RayEngine`'s foam on 0/1; its bubbles m; its roll's height m), (`RayEngine`'s foam colour RGB; its roughness).
/// With the look off all six are zero: the foam before.
#[must_use]
pub(crate) fn slots(s: &WaterFoamSettings) -> [Vec4; 6] {
    if !s.look {
        return [Vec4::ZERO; 6];
    }
    let finite = |x: f32, min: f32, max: f32, or: f32| if x.is_finite() { x.clamp(min, max) } else { or };
    [
        Vec4::new(1.0, copies(s.tile_m, 1.0), copies(s.patch_m, 1.0), copies(s.patch_m, ROW_PAIR)),
        Vec4::new(finite(s.soft_fresh, 1e-3, 0.5, 0.06), finite(s.soft_aged, 1e-3, 0.5, 0.25), finite(s.blur_mips, 0.0, 8.0, 0.0), finite(s.relief_m, 0.0, 1.0, 0.0)),
        Vec4::new(finite(s.albedo, 0.0, 1.0, 0.9), finite(s.albedo_aged, 0.0, 1.0, 0.7), finite(s.aged_tint, 0.0, 1.0, 0.0), finite(s.roughness, 0.05, 1.0, 0.75)),
        Vec4::new(finite(s.air, 0.0, 1.0, 0.0), finite(s.air_depth_m, 0.0, 4.0, 0.0), finite(s.amount, 0.0, 8.0, 1.0), finite(s.blend_exponent, 1.0, 32.0, 7.0)),
        Vec4::new(finite(s.grain, 0.0, 1.0, 0.0), if s.rayengine { 1.0 } else if s.swash { 2.0 } else { 0.0 }, finite(s.bubble_m, 0.05, 10.0, 0.4), finite(s.whitewater_m, 0.0, 2.0, 0.0)),
        Vec4::new(finite(s.color[0], 0.0, 1.0, 0.78), finite(s.color[1], 0.0, 1.0, 0.8), finite(s.color[2], 0.0, 1.0, 0.8), finite(s.cover_roughness, 0.05, 1.0, 0.8)),
    ]
}

/// The file `name` picks among `files` (asset paths): its file name with or without the extension, any case; empty or unknown =
/// the first; no files = `None`.
#[must_use]
pub fn choose<'a>(files: &'a [String], name: &str) -> Option<&'a str> {
    let name = name.trim();
    let stem = |p: &str| -> (String, String) {
        let file = p.rsplit('/').next().unwrap_or(p).to_ascii_lowercase();
        let bare = file.rsplit_once('.').map_or(file.clone(), |(b, _)| b.to_owned());
        (file, bare)
    };
    let want = name.to_ascii_lowercase();
    files
        .iter()
        .find(|f| !want.is_empty() && {
            let (file, bare) = stem(f);
            file == want || bare == want
        })
        .or_else(|| files.first())
        .map(String::as_str)
}

/// The grey texels of a loaded picture and its side, when it is square: the red channel of an 8-bit grey or colour picture, the
/// high byte of a 16-bit grey one.
#[must_use]
pub(crate) fn grey_of(image: &Image) -> Option<(Vec<u8>, u32)> {
    let (w, h) = (image.width(), image.height());
    let data = image.data.as_ref()?;
    if w != h || w == 0 {
        return None;
    }
    let n = (w * h) as usize;
    let grey: Vec<u8> = match image.texture_descriptor.format {
        TextureFormat::R8Unorm => data.get(..n)?.to_vec(),
        TextureFormat::Rg8Unorm => data.as_chunks::<2>().0.iter().map(|c| c[0]).collect(),
        TextureFormat::Rgba8Unorm | TextureFormat::Rgba8UnormSrgb | TextureFormat::Bgra8Unorm | TextureFormat::Bgra8UnormSrgb => {
            let red = usize::from(matches!(image.texture_descriptor.format, TextureFormat::Bgra8Unorm | TextureFormat::Bgra8UnormSrgb)) * 2;
            data.as_chunks::<4>().0.iter().map(|c| c[red]).collect()
        }
        TextureFormat::R16Unorm => data.as_chunks::<2>().0.iter().map(|c| c[1]).collect(),
        _ => return None,
    };
    (grey.len() == n).then_some((grey, w))
}

/// What the loader follows between frames.
#[derive(Default)]
pub(crate) struct Pick {
    path: Option<String>,
    handle: Option<Handle<Image>>,
    /// The stand-in is the foam texture now (nothing loaded yet or the file did not read).
    stand_in: bool,
    cursor: MessageCursor<AssetEvent<Image>>,
}

/// Loads the picture [`WATER_FOAM_TEXTURE`] names (through the asset server, so the VFS and a mod's files) and swaps it into
/// `WaterImages::foam` whenever it is loaded or saved again; the generated stand-in when there is none or it does not read.
pub(crate) fn follow_texture(
    settings: Res<WaterFoamSettings>,
    files: Res<WaterFoamFiles>,
    server: Option<Res<AssetServer>>,
    images: Option<ResMut<crate::WaterImages>>,
    mut assets: ResMut<Assets<Image>>,
    events: Option<Res<Messages<AssetEvent<Image>>>>,
    mut pick: Local<Pick>,
) {
    let (Some(server), Some(mut images)) = (server, images) else { return };
    let want = choose(&files.0, &settings.texture).map(str::to_owned);
    if pick.path != want {
        pick.handle = want.as_ref().map(|p| server.load::<Image>(p.clone()));
        pick.path = want;
        if pick.handle.is_none() && !pick.stand_in {
            images.foam = assets.add(crate::flow::foam_image(&sf_water::foam_pattern::generated(STAND_IN_PX), STAND_IN_PX));
            pick.stand_in = true;
        }
    }
    let Some(handle) = pick.handle.clone() else {
        // Keep the cursor current so an old event is not read later.
        if let Some(events) = &events {
            let _ = pick.cursor.read(events).count();
        }
        return;
    };
    let touched = events.as_ref().is_some_and(|e| {
        pick.cursor.read(e).any(|ev| match ev {
            AssetEvent::Added { id } | AssetEvent::Modified { id } | AssetEvent::LoadedWithDependencies { id } => *id == handle.id(),
            _ => false,
        })
    });
    if !touched {
        return;
    }
    let made = assets.get(&handle).and_then(grey_of).and_then(|(grey, px)| {
        sf_water::foam_pattern::foam_pattern(&grey, px)?;
        Some(crate::flow::foam_image(&grey, px))
    });
    match made {
        Some(image) => {
            images.foam = assets.add(image);
            pick.stand_in = false;
        }
        None => log::warn!("water foam: {} is not a square power-of-two grey picture; the foam keeps its last texture", pick.path.as_deref().unwrap_or("")),
    }
}

/// Side of the generated stand-in texture.
pub(crate) const STAND_IN_PX: u32 = 256; // tunables: const (fixture: the stand-in's size)
