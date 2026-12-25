//! Big-world tunables (`bigworld.*`, spec `docs/specs/tunables.md`; big-world-rendering.md "Tiers"). The tile edge
//! moves every instance, so it applies on restart; the tier switch sizes and the crossfade band are read each frame
//! by the band maths (`crate::Bands`) and apply live, as does the ring planner's hysteresis (`crate::Ring`).

use sf_tunables::{AnyDef, Def, Group, Lifetime, Source, Unit, def};

pub const TILE_M: Def<f32> = def!(float "bigworld.tile_m" = 256.0)
    .range(64.0, 1024.0)
    .unit(Unit::Meters)
    .help("Edge of a square world tile on the ground: one instance block, one aggregate; changing it moves every instance")
    .source(Source::Reference("sf_worldgen scatter.tile_m"))
    .lifetime(Lifetime::Restart)
    .group(Group::Foliage);

pub const MESH_SWITCH_PX: Def<f32> = def!(float "bigworld.mesh.switch_px" = 80.0)
    .range(20.0, 400.0)
    .unit(Unit::Pixels)
    .help("A tree is drawn as a full mesh while it is at least this many pixels tall on screen, then as an impostor")
    .source(Source::Industry("screen-size LOD, UE/Fortnite"))
    .lifetime(Lifetime::Live)
    .group(Group::Foliage);

pub const MESH_ENABLED: Def<bool> = def!(bool "bigworld.mesh.enabled" = false)
    .help("Single trees stand around the camera as meshes while they are at least bigworld.mesh.switch_px pixels tall; off removes them and all their work")
    .source(Source::Guess)
    .lifetime(Lifetime::Live)
    .group(Group::Foliage);

pub const MESH_MAX_INSTANCES: Def<u32> = def!(count "bigworld.mesh.max_instances" = 16_384)
    .range(256, 65_536)
    .unit(Unit::Count)
    .help("Trees drawn as meshes at the same time, all species together; past it the farthest ones are left out (counter bigworld/overflow)")
    .source(Source::Guess)
    .lifetime(Lifetime::Live)
    .group(Group::Foliage);

pub const MESH_UPDATE_M: Def<f32> = def!(float "bigworld.mesh.update_m" = 1.0)
    .range(0.0, 16.0)
    .unit(Unit::Meters)
    .help("How far the camera moves before the trees drawn as meshes are picked again; a tree can appear this much late")
    .source(Source::Guess)
    .lifetime(Lifetime::Live)
    .group(Group::Foliage);

pub const TREES_IN_FLIGHT: Def<u32> = def!(count "bigworld.trees.tiles_in_flight" = 16)
    .range(1, 256)
    .unit(Unit::Count)
    .help("World tiles whose single trees are placed on worker threads at the same time")
    .source(Source::Guess)
    .lifetime(Lifetime::Live)
    .group(Group::Foliage);

pub const STAND_IN_TRUNK_WIDTH: Def<f32> = def!(float "bigworld.stand_in.trunk_width" = 0.06)
    .range(0.0, 0.5)
    .unit(Unit::Ratio)
    .help("Trunk width of a tree that has no model of its own, as a share of its crown's width")
    .source(Source::Guess)
    .lifetime(Lifetime::Live)
    .group(Group::Foliage);

pub const STAND_IN_TRUNK_ALBEDO: Def<[f32; 3]> = def!(float3 "bigworld.stand_in.trunk_albedo" = [0.09, 0.06, 0.04])
    .range([0.0; 3], [1.0; 3])
    .unit(Unit::Ratio)
    .help("Trunk colour (linear RGB) of a tree that has no model of its own")
    .source(Source::Guess)
    .lifetime(Lifetime::Live)
    .group(Group::Foliage);

pub const IMPOSTOR_ENABLED: Def<bool> = def!(bool "bigworld.impostor.enabled" = false)
    .help("Trees too small on screen for a mesh are drawn as cards that show a picture of the tree taken from the nearest directions; off removes the pictures and all their work")
    .source(Source::Guess)
    .lifetime(Lifetime::Live)
    .group(Group::Foliage);

pub const IMPOSTOR_FRAMES: Def<u32> = def!(count "bigworld.impostor.frames" = 16)
    .range(4, 24)
    .unit(Unit::Count)
    .help("Directions a tree's picture is taken from, along each side of a square; more make a tree change less from one to the next and cost memory. A change takes all pictures again")
    .source(Source::Guess)
    .lifetime(Lifetime::Live)
    .group(Group::Foliage);

pub const IMPOSTOR_FRAME_PX: Def<u32> = def!(count "bigworld.impostor.frame_px" = 64)
    .range(16, 128)
    .unit(Unit::Texels)
    .help("Size of the picture of a tree from one direction, rounded up to a power of two; below bigworld.mesh.switch_px the nearest cards are blurred. A change takes all pictures again")
    .source(Source::Guess)
    .lifetime(Lifetime::Live)
    .group(Group::Foliage);

pub const IMPOSTOR_ALPHA_CUTOFF: Def<f32> = def!(float "bigworld.impostor.alpha_cutoff" = 0.5)
    .range(0.05, 0.95)
    .unit(Unit::Ratio)
    .help("A pixel of a tree's card is drawn where the tree covers at least this share of it; lower makes small far crowns fuller")
    .source(Source::Guess)
    .lifetime(Lifetime::Live)
    .group(Group::Foliage);

pub const IMPOSTOR_DEPTH_EQUAL: Def<bool> = def!(bool "bigworld.impostor.depth_equal" = true)
    .help("A card's cut-out is decided once, in the depth prepass, and the main pass shades only what that kept; off decides it again in the main pass")
    .source(Source::Industry("UE r.EarlyZPassOnlyMaterialMasking"))
    .lifetime(Lifetime::Live)
    .group(Group::Foliage);

pub const IMPOSTOR_MESH_LIGHT: Def<bool> = def!(bool "bigworld.impostor.mesh_light" = false)
    .help("Tree pictures take the light as the near trees do: the roughness, the shine and the light through leaves of their materials; off, all of a picture is one matt surface")
    .source(Source::Owner("2026-12-24"))
    .lifetime(Lifetime::Live)
    .group(Group::Foliage);

pub const IMPOSTOR_CROWN_SHADE: Def<bool> = def!(bool "bigworld.impostor.crown_shade" = false)
    .help("Tree pictures take the shade their own leaves and branches throw on them, for any height of the sun; off, a pictured crown is lit all through. The shade is pictured when this is first switched on")
    .source(Source::Owner("2026-12-24"))
    .lifetime(Lifetime::Live)
    .group(Group::Foliage);

pub const IMPOSTOR_WET: Def<bool> = def!(bool "bigworld.impostor.wet" = false)
    .help("Tree pictures get wet in the rain as the near trees do: darker, richer in colour and shinier, and dry again after it; off, they stay dry between wet near trees and a wet far forest")
    .source(Source::Owner("2026-12-24"))
    .lifetime(Lifetime::Live)
    .group(Group::Foliage);

pub const IMPOSTOR_MAX_CLUSTERS: Def<u32> = def!(count "bigworld.impostor.max_clusters" = 20_480)
    .range(32, 131_072)
    .unit(Unit::Count)
    .help("Room on the graphics card for trees drawn as cards, in groups of 128 trees (2 KB each); past it the farthest ones are left out (counter bigworld/overflow/t1). A change fills them in again")
    .source(Source::Guess)
    .lifetime(Lifetime::Live)
    .group(Group::Foliage);

pub const IMPOSTOR_CLUSTERS_PER_FRAME: Def<u32> = def!(count "bigworld.impostor.clusters_per_frame" = 512)
    .range(1, 8192)
    .unit(Unit::Count)
    .help("Groups of 128 trees drawn as cards that are sent to the graphics card per frame at most (2 KB each); more fills a new place sooner and costs more of a frame")
    .source(Source::Guess)
    .lifetime(Lifetime::Live)
    .group(Group::Foliage);

pub const IMPOSTOR_UPDATE_M: Def<f32> = def!(float "bigworld.impostor.update_m" = 16.0)
    .range(0.0, 128.0)
    .unit(Unit::Meters)
    .help("How far the camera moves before the groups of trees drawn as cards are chosen again. Groups are kept this much longer, so no tree is missing; more costs a few more cards, less costs main thread time while moving")
    .source(Source::Guess)
    .lifetime(Lifetime::Live)
    .group(Group::Foliage);

pub const AGGREGATE_SWITCH_PX: Def<f32> = def!(float "bigworld.aggregate.switch_px" = 3.0)
    .range(1.0, 16.0)
    .unit(Unit::Pixels)
    .help("A tree keeps its own impostor while its crown is at least this many pixels wide, then only the tile aggregate draws it")
    .source(Source::Industry("Chlorophyll tile proxies past ~1 km, SmartImposter ~3 km"))
    .lifetime(Lifetime::Live)
    .group(Group::Foliage);

pub const AGGREGATE_END_PX: Def<f32> = def!(float "bigworld.aggregate.end_px" = 1.5)
    .range(0.25, 16.0)
    .unit(Unit::Pixels)
    .help("The far forest has fully taken over once a tree's crown is this many pixels wide; from bigworld.aggregate.switch_px down to here trees leave one by one")
    .source(Source::Guess)
    .lifetime(Lifetime::Live)
    .group(Group::Foliage);

pub const DENSITY_SCALE: Def<f32> = def!(float "bigworld.density_scale" = 1.0)
    .range(0.0, 2.0)
    .unit(Unit::Ratio)
    .help("Trees per hectare, times what the world asks for; fewer trees are always some of the same ones, none moves. A change measures the far forest again, near to far")
    .source(Source::Guess)
    .lifetime(Lifetime::Live)
    .group(Group::Foliage);

pub const FADE_BAND: Def<f32> = def!(float "bigworld.fade_band" = 0.1)
    .range(0.0, 0.5)
    .unit(Unit::Ratio)
    .help("Share of each switch distance over which two tiers crossfade (dithered) so there is never a hole; 0 is a hard switch")
    .source(Source::Guess)
    .lifetime(Lifetime::Live)
    .group(Group::Foliage);

pub const MESH_FADE_OUT: Def<bool> = def!(bool "bigworld.mesh.fade_out" = false)
    .help("A near tree leaves pixel by pixel as its picture comes in, over bigworld.fade_band; off, the picture comes in under it and the tree is gone at once")
    .source(Source::Industry("dithered LOD crossfade, Bevy VisibilityRange"))
    .lifetime(Lifetime::Live)
    .group(Group::Foliage);

pub const HYSTERESIS_TILES: Def<u32> = def!(count "bigworld.ring.hysteresis_tiles" = 1)
    .range(0, 4)
    .unit(Unit::Count)
    .help("A tile loads when it comes within the view radius and unloads only once it is this many tiles farther, so walking back and forth over a tile edge does not reload it")
    .source(Source::Guess)
    .lifetime(Lifetime::Live)
    .group(Group::Foliage);

pub const CANOPY_RADIUS_M: Def<f32> = def!(float "bigworld.canopy.radius_m" = 16000.0)
    .range(2000.0, 64000.0)
    .unit(Unit::Meters)
    .help("The far forest reaches this far from the camera; past it the ground is bare")
    .source(Source::Guess)
    .lifetime(Lifetime::Live)
    .group(Group::Foliage);

pub const CANOPY_TEXEL_M: Def<f32> = def!(float "bigworld.canopy.texel_m" = 32.0)
    .range(4.0, 256.0)
    .unit(Unit::Meters)
    .help("Size of the finest far forest cell; rounded so that a world tile holds a power of two of them")
    .source(Source::Guess)
    .lifetime(Lifetime::Live)
    .group(Group::Foliage);

pub const CANOPY_TEXELS: Def<u32> = def!(count "bigworld.canopy.texels" = 128)
    .range(32, 512)
    .unit(Unit::Count)
    .help("Cells along the edge of each far forest level (rounded up to a power of two); every further level is twice as wide")
    .source(Source::Guess)
    .lifetime(Lifetime::Live)
    .group(Group::Foliage);

pub const CANOPY_ENABLED: Def<bool> = def!(bool "bigworld.canopy.enabled" = false)
    .help("The ground draws the forest past the last single trees; off keeps what was measured, so switching back is instant")
    .source(Source::Guess)
    .lifetime(Lifetime::Live)
    .group(Group::Foliage);

pub const CANOPY_BLEND_TEXELS: Def<f32> = def!(float "bigworld.canopy.blend_texels" = 8.0)
    .range(0.0, 64.0)
    .unit(Unit::Texels)
    .help("Width of the soft change from one far forest level to the next coarser one, in cells of the finer level")
    .source(Source::Guess)
    .lifetime(Lifetime::Live)
    .group(Group::Foliage);

pub const CANOPY_TILES_PER_FRAME: Def<u32> = def!(count "bigworld.canopy.tiles_per_frame" = 16)
    .range(1, 256)
    .unit(Unit::Count)
    .help("World tiles of the far forest uploaded per frame at most; more fills a new place sooner and costs more of a frame")
    .source(Source::Guess)
    .lifetime(Lifetime::Live)
    .group(Group::Foliage);

pub const CANOPY_TILES_IN_FLIGHT: Def<u32> = def!(count "bigworld.canopy.tiles_in_flight" = 32)
    .range(1, 512)
    .unit(Unit::Count)
    .help("World tiles of the far forest measured on worker threads at the same time")
    .source(Source::Guess)
    .lifetime(Lifetime::Live)
    .group(Group::Foliage);

pub const CANOPY_LIFT: Def<f32> = def!(float "bigworld.canopy.lift" = 1.0)
    .range(0.0, 2.0)
    .unit(Unit::Ratio)
    .help("How much of its height the far forest raises the ground by; 0 paints it flat on the ground")
    .source(Source::Guess)
    .lifetime(Lifetime::Live)
    .group(Group::Foliage);

pub const CANOPY_SHADE: Def<f32> = def!(float "bigworld.canopy.shade" = 0.5)
    .range(0.0, 2.0)
    .unit(Unit::Ratio)
    .help("How strongly far crowns darken each other in a dense stand and under a low sun; 0 is no darkening")
    .source(Source::Guess)
    .lifetime(Lifetime::Live)
    .group(Group::Foliage);

pub const CANOPY_SHADE_FLOOR: Def<f32> = def!(float "bigworld.canopy.shade_floor" = 0.35)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Share of the light that reaches the far forest even where its crowns shade each other fully")
    .source(Source::Guess)
    .lifetime(Lifetime::Live)
    .group(Group::Foliage);

pub const CANOPY_HOTSPOT_DEG: Def<f32> = def!(float "bigworld.canopy.hotspot_deg" = 12.0)
    .range(0.5, 60.0)
    .unit(Unit::Degrees)
    .help("Width of the bright spot of the far forest opposite the sun, where every shadow hides behind its crown")
    .source(Source::Guess)
    .lifetime(Lifetime::Live)
    .group(Group::Foliage);

pub const CANOPY_ROUGHNESS: Def<f32> = def!(float "bigworld.canopy.roughness" = 0.95)
    .range(0.1, 1.0)
    .unit(Unit::Ratio)
    .help("Roughness of the far forest's surface and of near trees without a model")
    .source(Source::Guess)
    .lifetime(Lifetime::Live)
    .group(Group::Foliage);

pub const CANOPY_TINT: Def<f32> = def!(float "bigworld.canopy.tint" = 0.25)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("How much the far crowns differ from each other in brightness")
    .source(Source::Guess)
    .lifetime(Lifetime::Live)
    .group(Group::Foliage);

pub const WIND_ENABLED: Def<bool> = def!(bool "bigworld.wind.enabled" = false)
    .help("The wind moves the trees, near ones and their pictures alike; off, they stand still and cost nothing more")
    .source(Source::Guess)
    .lifetime(Lifetime::Live)
    .group(Group::Foliage);

pub const WIND_LEAN: Def<f32> = def!(float "bigworld.wind.lean" = 0.004)
    .range(0.0, 0.03)
    .unit(Unit::Ratio)
    .help("How far a tree's top leans with the wind: share of its height per metre a second of wind")
    .source(Source::Guess)
    .lifetime(Lifetime::Live)
    .group(Group::Foliage);

pub const WIND_SWAY: Def<f32> = def!(float "bigworld.wind.sway" = 0.35)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("How far a tree's top swings about its lean, as a share of the lean")
    .source(Source::Guess)
    .lifetime(Lifetime::Live)
    .group(Group::Foliage);

pub const WIND_SWAY_HZ: Def<f32> = def!(float "bigworld.wind.sway_hz" = 0.25)
    .range(0.02, 2.0)
    .unit(Unit::None)
    .help("Hz: how often a tree swings to and fro")
    .source(Source::Guess)
    .lifetime(Lifetime::Live)
    .group(Group::Foliage);

pub const WIND_BRANCH: Def<f32> = def!(float "bigworld.wind.branch" = 0.003)
    .range(0.0, 0.05)
    .unit(Unit::Ratio)
    .help("How far branches swing up and down: share of the tree's height per metre a second of wind, for one as long as the tree at its top")
    .source(Source::Guess)
    .lifetime(Lifetime::Live)
    .group(Group::Foliage);

pub const WIND_BRANCH_HZ: Def<f32> = def!(float "bigworld.wind.branch_hz" = 0.6)
    .range(0.05, 4.0)
    .unit(Unit::None)
    .help("Hz: how often branches swing")
    .source(Source::Guess)
    .lifetime(Lifetime::Live)
    .group(Group::Foliage);

pub const WIND_LEAF: Def<f32> = def!(float "bigworld.wind.leaf" = 0.01)
    .range(0.0, 0.1)
    .unit(Unit::Ratio)
    .help("How far leaf cards flutter about their stalk: share of the card's size per metre a second of wind")
    .source(Source::Guess)
    .lifetime(Lifetime::Live)
    .group(Group::Foliage);

pub const WIND_LEAF_HZ: Def<f32> = def!(float "bigworld.wind.leaf_hz" = 2.5)
    .range(0.1, 10.0)
    .unit(Unit::None)
    .help("Hz: how often leaf cards flutter")
    .source(Source::Guess)
    .lifetime(Lifetime::Live)
    .group(Group::Foliage);

pub const WIND_FULL_MPS: Def<f32> = def!(float "bigworld.wind.full_mps" = 20.0)
    .range(2.0, 60.0)
    .unit(Unit::None)
    .help("m/s: the wind trees give way to at most; a storm above it bends them hardly more")
    .source(Source::Guess)
    .lifetime(Lifetime::Live)
    .group(Group::Foliage);

pub const WIND_MIN_PX: Def<f32> = def!(float "bigworld.wind.min_px" = 40.0)
    .range(0.0, 400.0)
    .unit(Unit::Pixels)
    .help("A tree smaller than this on screen stands still; it comes to rest over bigworld.fade_band before that size")
    .source(Source::Industry("UE r.Skinning.DefaultAnimationMinScreenSize 0.1"))
    .lifetime(Lifetime::Live)
    .group(Group::Foliage);

pub const TUNABLES: &[&dyn AnyDef] = &[
    &TILE_M,
    &MESH_SWITCH_PX,
    &MESH_ENABLED,
    &MESH_FADE_OUT,
    &MESH_MAX_INSTANCES,
    &MESH_UPDATE_M,
    &TREES_IN_FLIGHT,
    &STAND_IN_TRUNK_WIDTH,
    &STAND_IN_TRUNK_ALBEDO,
    &IMPOSTOR_ENABLED,
    &IMPOSTOR_FRAMES,
    &IMPOSTOR_FRAME_PX,
    &IMPOSTOR_ALPHA_CUTOFF,
    &IMPOSTOR_DEPTH_EQUAL,
    &IMPOSTOR_MESH_LIGHT,
    &IMPOSTOR_CROWN_SHADE,
    &IMPOSTOR_WET,
    &IMPOSTOR_MAX_CLUSTERS,
    &IMPOSTOR_CLUSTERS_PER_FRAME,
    &IMPOSTOR_UPDATE_M,
    &AGGREGATE_SWITCH_PX,
    &AGGREGATE_END_PX,
    &DENSITY_SCALE,
    &FADE_BAND,
    &HYSTERESIS_TILES,
    &CANOPY_RADIUS_M,
    &CANOPY_TEXEL_M,
    &CANOPY_TEXELS,
    &CANOPY_ENABLED,
    &CANOPY_BLEND_TEXELS,
    &CANOPY_TILES_PER_FRAME,
    &CANOPY_TILES_IN_FLIGHT,
    &CANOPY_LIFT,
    &CANOPY_SHADE,
    &CANOPY_SHADE_FLOOR,
    &CANOPY_HOTSPOT_DEG,
    &CANOPY_ROUGHNESS,
    &CANOPY_TINT,
    &WIND_ENABLED,
    &WIND_LEAN,
    &WIND_SWAY,
    &WIND_SWAY_HZ,
    &WIND_BRANCH,
    &WIND_BRANCH_HZ,
    &WIND_LEAF,
    &WIND_LEAF_HZ,
    &WIND_FULL_MPS,
    &WIND_MIN_PX,
];
