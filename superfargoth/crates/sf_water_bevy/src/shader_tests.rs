//! Shader checks without a GPU or a picture (CONTRIBUTING "Tests and visual checks"): the water
//! passes are linked by `wesl` as Bevy's shader cache links them (`bevy_shader`
//! `shader_cache.rs`; the vendored `bevy_pbr` / `bevy_render` / `bevy_core_pipeline` modules)
//! and validated by naga. The resolver is `sf_atmos_bevy`'s `shader_tests.rs`.

use std::borrow::Cow;
use std::path::PathBuf;

use wesl::syntax::{ModulePath, PathOrigin};

const CRATE: &str = env!("CARGO_MANIFEST_DIR");

/// Bevy's integer defs the shaders read through `constants::` (values as the 0.20 pipelines
/// set them on desktop; only their presence and type matter here).
const CONSTANTS: &str = "\
const MATERIAL_BIND_GROUP = 3;
const MAX_CASCADES_PER_LIGHT = 4;
const MAX_DIRECTIONAL_LIGHTS = 10;
const MAX_RECT_LIGHTS = 16;
const PER_OBJECT_BUFFER_BATCH_SIZE = 64;
const SAMPLES_PER_SLICE_SIDE = 3;
const SLICE_COUNT = 3;
const SORTED_FRAGMENT_MAX_COUNT = 8;
const SCREEN_SPACE_SPECULAR_TRANSMISSION_BLUR_TAPS = 8;
const TONEMAPPING_LUT_TEXTURE_BINDING_INDEX = 20;
const TONEMAPPING_LUT_SAMPLER_BINDING_INDEX = 21;
";

/// Module paths to files: the vendored Bevy crates and this crate.
pub(crate) struct Files;

impl Files {
    fn root(package: &str) -> Option<PathBuf> {
        let crates = PathBuf::from(CRATE).join("..");
        match package {
            "bevy_pbr" | "bevy_render" | "bevy_core_pipeline" => Some(crates.join("../vendor").join(package).join("src")),
            "sf_water_bevy" => Some(PathBuf::from(CRATE).join("src")),
            // The shared rain rings (R1).
            "sf_render_order_bevy" => Some(crates.join("sf_render_order_bevy").join("src")),
            "sf_surface_bevy" => Some(crates.join("sf_surface_bevy").join("src")),
            _ => None,
        }
    }
}

impl wesl::Resolver for Files {
    fn resolve_source<'a>(&'a self, path: &ModulePath) -> Result<Cow<'a, str>, wesl::error::ResolveError> {
        let missing = |why: &str| wesl::error::ResolveError::ModuleNotFound(path.clone(), why.to_string());
        let PathOrigin::Package(package) = &path.origin else {
            return Err(missing("not a package path"));
        };
        // Imports from inside a package arrive as `importer/package` (bevy_shader canonical_path).
        let package = package.rsplit('/').next().unwrap_or(package);
        if package == "constants" && path.components.is_empty() {
            return Ok(Cow::Borrowed(CONSTANTS));
        }
        let mut file = Self::root(package).ok_or_else(|| missing("unknown package"))?;
        for c in &path.components {
            file.push(c);
        }
        for ext in ["wesl", "wgsl"] {
            if let Ok(src) = std::fs::read_to_string(file.with_extension(ext)) {
                return Ok(Cow::Owned(src));
            }
        }
        Err(missing(&format!("no file {}", file.display())))
    }

    /// As `bevy_shader`'s resolver: `importer/package` is `package` (one module, one type).
    fn canonical_path(&self, path: &ModulePath) -> ModulePath {
        match &path.origin {
            PathOrigin::Package(p) if p.contains('/') => ModulePath {
                origin: PathOrigin::Package(p.rsplit('/').next().unwrap_or(p).to_string()),
                components: path.components.clone(),
            },
            _ => path.clone(),
        }
    }
}

/// Links `module` with `defs` on and validates the result; the error names the defs.
pub(crate) fn compile(module: &str, defs: &[&str]) -> Result<String, String> {
    let mut parts = module.split("::");
    let path = ModulePath {
        origin: PathOrigin::Package(parts.next().unwrap().to_string()),
        components: parts.map(str::to_string).collect(),
    };
    let mut options = wesl::CompileOptions { imports: true, condcomp: true, visibility: false, strip: true, ..Default::default() };
    for d in defs {
        options.features.flags.insert((*d).to_string(), true.into());
    }
    let wgsl = wesl::compile(&path, &options, &Files)
        .map_err(|e| format!("{module} {defs:?}: link: {}", e.diagnostic().render_plain()))?
        .to_string();
    let parsed = naga::front::wgsl::parse_str(&wgsl).map_err(|e| format!("{module} {defs:?}: parse: {}", e.emit_to_string(&wgsl)))?;
    naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
        .validate(&parsed)
        .map_err(|e| format!("{module} {defs:?}: validate: {}", e.emit_to_string(&wgsl)))?;
    Ok(wgsl)
}

/// Every water shader compiles (W-SSPR adds the first water shader test): the FFT, mips,
/// snapshot, velocity and SSPR passes, the water draw with and without an environment map
/// (its SSPR composition recomputes the environment specular only under `ENVIRONMENT_MAP`), and the
/// underwater post (U3) with and without MSAA and dual-source blending, and its replace pass (U4b),
/// each also with the caustics from below (U5d, `CAUSTICS`).
#[test]
fn water_shaders_compile() {
    let mut failures = Vec::new();
    let jobs: [(&str, &[&str]); 45] = [
        // F1: Swash's foam look library and its start-up bakes.
        ("sf_water_bevy::shaders::water_foam_bake", &[]),
        ("sf_water_bevy::shaders::water_shafts", &[]),
        ("sf_water_bevy::shaders::water_shafts", &["INTEGRATE"]),
        ("sf_water_bevy::shaders::water_caustics", &[]),
        ("sf_water_bevy::shaders::water_caustics", &["RESOLVE"]),
        // The one-plane mode's mip chain (BG-289).
        ("sf_water_bevy::shaders::water_caustics", &["DOWNSAMPLE"]),
        ("sf_water_bevy::shaders::water_lens", &[]),
        ("sf_water_bevy::shaders::water_waterline", &[]),
        ("sf_water_bevy::shaders::water_gate", &[]),
        ("sf_water_bevy::shaders::water_fft", &[]),
        ("sf_water_bevy::shaders::water_whitecaps", &[]),
        ("sf_water_bevy::shaders::water_level_map", &[]),
        ("sf_water_bevy::shaders::water_mips", &[]),
        ("sf_water_bevy::shaders::water_snapshot", &[]),
        ("sf_water_bevy::shaders::water_snapshot", &["MULTISAMPLED"]),
        ("sf_water_bevy::shaders::water_velocity", &[]),
        ("sf_water_bevy::shaders::water_velocity", &["MULTISAMPLED"]),
        ("sf_water_bevy::shaders::water_sspr", &[]),
        ("sf_water_bevy::shaders::water_material", &[]),
        ("sf_water_bevy::shaders::water_material", &["ENVIRONMENT_MAP"]),
        ("sf_water_bevy::shaders::water_material", &["WATER_MESH"]),
        ("sf_water_bevy::shaders::water_material", &["WATER_MESH", "WATER_FLOW", "ENVIRONMENT_MAP"]),
        ("sf_water_bevy::shaders::water_material", &["WATER_MESH", "WATER_FLOW", "WATER_RIVERNESS", "WATER_RIBBON", "ENVIRONMENT_MAP", "TEMPORAL_JITTER"]),
        ("sf_water_bevy::shaders::water_material", &["WATER_MESH", "WATER_FLOW", "WATER_CURRENT", "ENVIRONMENT_MAP", "TEMPORAL_JITTER"]),
        // Falling sheets.
        ("sf_water_bevy::shaders::water_material", &["WATER_MESH", "WATER_FLOW", "WATER_CURRENT", "WATER_FALL", "STANDARD_MATERIAL_DIFFUSE_TRANSMISSION"]),
        ("sf_water_bevy::shaders::water_material", &["WATER_MESH", "WATER_FLOW", "WATER_CURRENT", "WATER_FALL", "STANDARD_MATERIAL_DIFFUSE_TRANSMISSION", "ENVIRONMENT_MAP", "TEMPORAL_JITTER", "SURFACE_WEATHER", "REFRACTIVE_LAYER"]),
        ("sf_water_bevy::shaders::water_material", &["WATER_MESH", "WATER_FLOW", "WATER_CURRENT", "WATER_FALL", "STANDARD_MATERIAL_DIFFUSE_TRANSMISSION", "ENVIRONMENT_MAP", "WATER_TERMS"]),
        ("sf_water_bevy::shaders::water_material", &["CLUSTERED_DECALS_ARE_USABLE", "LIGHT_TEXTURES"]),
        // The clipmap reading the water level map's flow (J5).
        ("sf_water_bevy::shaders::water_material", &["WATER_MAP_FLOW"]),
        ("sf_water_bevy::shaders::water_material", &["WATER_MAP_FLOW", "ENVIRONMENT_MAP", "TEMPORAL_JITTER", "SURFACE_WEATHER", "REFRACTIVE_LAYER"]),
        // A view with surface weather (sky visibility, BG-279): the water reads its own layer.
        ("sf_water_bevy::shaders::water_material", &["ENVIRONMENT_MAP", "SURFACE_WEATHER", "REFRACTIVE_LAYER"]),
        ("sf_water_bevy::shaders::water_underwater", &[]),
        ("sf_water_bevy::shaders::water_underwater", &["MULTISAMPLED"]),
        ("sf_water_bevy::shaders::water_underwater", &["DUAL_SOURCE_BLENDING"]),
        ("sf_water_bevy::shaders::water_underwater", &["MULTISAMPLED", "DUAL_SOURCE_BLENDING"]),
        ("sf_water_bevy::shaders::water_underwater", &["REPLACE"]),
        ("sf_water_bevy::shaders::water_underwater", &["CAUSTICS"]),
        ("sf_water_bevy::shaders::water_underwater", &["CAUSTICS", "MULTISAMPLED"]),
        ("sf_water_bevy::shaders::water_underwater", &["CAUSTICS", "MULTISAMPLED", "DUAL_SOURCE_BLENDING"]),
        ("sf_water_bevy::shaders::water_underwater", &["CAUSTICS", "REPLACE"]),
        ("sf_water_bevy::shaders::water_underwater", &["SHAFTS"]),
        ("sf_water_bevy::shaders::water_underwater", &["SHAFTS", "MULTISAMPLED", "DUAL_SOURCE_BLENDING"]),
        ("sf_water_bevy::shaders::water_underwater", &["SHAFTS", "REPLACE"]),
        ("sf_water_bevy::shaders::water_underwater", &["SHAFTS", "CAUSTICS"]),
        ("sf_water_bevy::shaders::water_underwater", &["SHAFTS", "CAUSTICS", "REPLACE"]),
    ];
    for (module, defs) in jobs {
        if let Err(e) = compile(module, defs) {
            failures.push(e);
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// The SSPR passes: both entry points on `SSPR_GROUP`-square workgroups (the dispatch math), the
/// `Sspr` struct the size of its Rust mirror, and the water draw reads the SSPR image and swaps
/// the environment specular for it only with an environment map.
#[test]
fn sspr_passes_match_their_rust_side() {
    use bevy_render::render_resource::ShaderType;
    let wgsl = compile("sf_water_bevy::shaders::water_sspr", &[]).expect("compiles");
    let module = naga::front::wgsl::parse_str(&wgsl).expect("parses");
    for name in crate::render::SSPR_ENTRIES {
        let entry = module.entry_points.iter().find(|e| e.name == name).unwrap_or_else(|| panic!("entry point {name}"));
        let g = crate::render::SSPR_GROUP;
        assert_eq!(entry.workgroup_size, [g, g, 1], "{name} workgroup vs SSPR_GROUP");
    }
    let span = module.types.iter().find_map(|(_, ty)| match &ty.inner {
        naga::TypeInner::Struct { members, span } if members.iter().any(|m| m.name.as_deref() == Some("plane")) => Some(u64::from(*span)),
        _ => None,
    });
    assert_eq!(span, Some(crate::render::SsprUniform::min_size().get()), "Sspr layout");

    let with_env = compile("sf_water_bevy::shaders::water_material", &["ENVIRONMENT_MAP"]).expect("compiles");
    let without = compile("sf_water_bevy::shaders::water_material", &[]).expect("compiles");
    assert!(with_env.contains("reflection_sampler") && without.contains("reflection_sampler"), "the water draw never samples the SSPR image");
    assert!(with_env.contains("environment_map_light"), "no environment specular to replace");
    assert!(!without.contains("environment_map_light"));
}

/// The WGSL `WaterParams` (`water_common.wesl`) keeps the size of its Rust mirror.
#[test]
fn water_params_layout() {
    use bevy_render::render_resource::ShaderType;
    let wgsl = compile("sf_water_bevy::shaders::water_material", &[]).expect("compiles");
    let module = naga::front::wgsl::parse_str(&wgsl).expect("parses");
    let span = module.types.iter().find_map(|(_, ty)| match &ty.inner {
        naga::TypeInner::Struct { members, span } if members.iter().any(|m| m.name.as_deref() == Some("reflection")) => Some(u64::from(*span)),
        _ => None,
    });
    assert_eq!(span, Some(crate::WaterParams::min_size().get()), "WaterParams layout");
}

/// Mesh bodies (`WaterMeshSurface`): the water draw links on the `WATER_MESH` path (the def the
/// pipeline key pushes) with and without an environment map; that vertex stage places the host's
/// vertices through the mesh transform (`get_world_from_local` of the instance) and never the
/// clipmap, while the default path keeps the clipmap and no mesh transform; both share the uniform.
#[test]
fn mesh_body_path_links_and_skips_the_clipmap() {
    use bevy_render::render_resource::ShaderType;
    let def = crate::material::WATER_MESH_DEF;
    for defs in [&[def][..], &[def, "ENVIRONMENT_MAP"][..]] {
        compile("sf_water_bevy::shaders::water_material", defs).unwrap_or_else(|e| panic!("{e}"));
    }
    let mesh = compile("sf_water_bevy::shaders::water_material", &[def]).expect("compiles");
    let clipmap = compile("sf_water_bevy::shaders::water_material", &[]).expect("compiles");
    assert!(mesh.contains("get_world_from_local") && mesh.contains("instance_index"), "the mesh path ignores the entity's transform");
    assert!(!mesh.contains("clipmap_xz") && !mesh.contains("fn displaced"), "the mesh path still places or displaces the clipmap");
    assert!(clipmap.contains("clipmap_xz") && !clipmap.contains("get_world_from_local"), "the default path changed");
    let module = naga::front::wgsl::parse_str(&mesh).expect("parses");
    assert!(module.entry_points.iter().any(|e| e.name == "vertex") && module.entry_points.iter().any(|e| e.name == "fragment"));
    let span = module.types.iter().find_map(|(_, ty)| match &ty.inner {
        naga::TypeInner::Struct { members, span } if members.iter().any(|m| m.name.as_deref() == Some("reflection")) => Some(u64::from(*span)),
        _ => None,
    });
    assert_eq!(span, Some(crate::WaterParams::min_size().get()), "WaterParams layout on the mesh path");
    let src = std::fs::read_to_string(PathBuf::from(CRATE).join("src/shaders/water_material.wesl")).expect("source");
    assert!(src.contains(&format!("@if({def})")) && src.contains("@if(!WATER_MESH)"), "the shader's def is not the key's");
}

/// S3b: our clipmap draw, motion vectors and waterline grid all link Swash's `sea_at` (`water_local_swell.wesl`) as the
/// local swell around the square.
#[test]
fn local_swell_reaches_the_clipmap_draw_the_motion_vectors_and_the_waterline() {
    let clipmap = compile("sf_water_bevy::shaders::water_material", &[]).expect("compiles");
    let velocity = compile("sf_water_bevy::shaders::water_velocity", &[]).expect("compiles");
    let waterline = compile("sf_water_bevy::shaders::water_waterline", &[]).expect("compiles");
    for (name, text) in [("clipmap", &clipmap), ("velocity", &velocity), ("waterline", &waterline)] {
        assert!(text.contains("LocalSwell") && text.contains("sea_at("), "{name} lacks the local swell or sea_at");
    }
    for name in ["local_swell_at(", "local_swell_weight(", "ocean_attenuation("] {
        assert!(clipmap.contains(name), "the clipmap draw lacks {name}");
    }
    assert!(velocity.contains("local_swell_earlier("), "the motion vectors lost the previous frame's swell");
    let src = std::fs::read_to_string(PathBuf::from(CRATE).join("src/shaders/water_local_swell.wesl")).expect("source");
    for line in [
        "fn sea_depth_far(ls: LocalSwell, r: f32) -> f32 {",
        "let r = square_distance(ls, xz);",
        "let shape = swell_shape(2.0 * A * gain, length(w0.xy) * ratio, depth);",
        "let along = select(sea_heading(ls), dPhase / max(kd, 1e-6), kd > 0.5 * kc && kd < 2.0 * kc);",
    ] {
        assert!(src.contains(line), "sea_at lost its Swash line: {line}");
    }
}

/// U4a2: the drawn surface is one shared function, `water_common::surface_at`, which the waterline
/// grid samples too, so the two cannot drift. The clipmap vertex shader calls it and no longer
/// chains the cascades and shore waves itself; the flat mesh path links none of it.
#[test]
fn clipmap_vertex_draws_the_shared_surface() {
    let clipmap = compile("sf_water_bevy::shaders::water_material", &[]).expect("compiles");
    let mesh = compile("sf_water_bevy::shaders::water_material", &[crate::material::WATER_MESH_DEF]).expect("compiles");
    assert!(clipmap.contains("surface_at"), "the clipmap draw does not link surface_at");
    assert!(!mesh.contains("surface_at"), "the flat mesh path links the displaced surface");
    let common = std::fs::read_to_string(PathBuf::from(CRATE).join("src/shaders/water_common.wesl")).expect("source");
    let body = common.split("fn surface_from(").nth(1).expect("water_common defines surface_from");
    let body = &body[..body.find("\n}").expect("surface_from ends")];
    for step in ["shore_at(", "shore_scales(", "shore_slope(", "shore_wave_offset(", "displaced("] {
        assert!(body.contains(step), "surface_from skips {step}");
    }
    let src = std::fs::read_to_string(PathBuf::from(CRATE).join("src/shaders/water_material.wesl")).expect("source");
    let vertex = src.split("fn vertex(v: WaterVertex)").nth(1).expect("the clipmap vertex shader");
    let vertex = &vertex[..vertex.find("\n}").expect("vertex ends")];
    assert!(vertex.contains("surface_at("), "the clipmap vertex shader does not call surface_at");
    assert!(!vertex.contains("displaced(") && !vertex.contains("shore_wave_offset("), "the vertex shader still builds its own surface");
}

/// River flow (`flow.rs`): the water draw links on the flowing mesh path (`WATER_MESH` +
/// `WATER_FLOW`, as `material::specialize_water` pushes them) with and without an environment map;
/// its vertex stage reads the flow at the Rust side's `FLOW_LOCATION` and passes it on; the
/// fragment samples the slopes at two advected phases (`flow_phases`, the twin's formula) and adds
/// speed foam. Without `WATER_FLOW` (lakes, the clipmap) none of it is linked; the uniform layout holds.
#[test]
fn flow_path_links_reads_the_attribute_and_leaves_still_water_alone() {
    use bevy_render::render_resource::ShaderType;
    let (mesh_def, flow_def) = (crate::material::WATER_MESH_DEF, crate::material::WATER_FLOW_DEF);
    for defs in [&[mesh_def, flow_def][..], &[mesh_def, flow_def, "ENVIRONMENT_MAP"][..]] {
        compile("sf_water_bevy::shaders::water_material", defs).unwrap_or_else(|e| panic!("{e}"));
    }
    let river = compile("sf_water_bevy::shaders::water_material", &[mesh_def, flow_def]).expect("compiles");
    let lake = compile("sf_water_bevy::shaders::water_material", &[mesh_def]).expect("compiles");
    let ocean = compile("sf_water_bevy::shaders::water_material", &[]).expect("compiles");
    for name in ["flow_phases", "water.flow.", "water.flow2.", "water.flow3.", "sw_noise"] {
        assert!(river.contains(name), "no {name} on the river path");
    }
    for (path, wgsl) in [("lake", &lake), ("ocean", &ocean)] {
        assert!(!wgsl.contains("flow_phases") && !wgsl.contains("water.flow"), "the {path} path reads the flow");
    }
    let module = naga::front::wgsl::parse_str(&river).expect("parses");
    let location = |stage: naga::ShaderStage, member: &str, output: bool| -> Option<u32> {
        let entry = module.entry_points.iter().find(|e| e.stage == stage)?;
        let ty = if output { entry.function.result.as_ref()?.ty } else { entry.function.arguments.first()?.ty };
        match &module.types[ty].inner {
            naga::TypeInner::Struct { members, .. } => members.iter().find(|m| m.name.as_deref() == Some(member)).and_then(|m| match m.binding {
                Some(naga::Binding::Location { location, .. }) => Some(location),
                _ => None,
            }),
            _ => None,
        }
    };
    assert_eq!(location(naga::ShaderStage::Vertex, "flow", false), Some(crate::material::FLOW_LOCATION), "the flow attribute's location");
    assert!(location(naga::ShaderStage::Vertex, "flow", true).is_some(), "the vertex stage does not pass the flow on");
    assert!(location(naga::ShaderStage::Fragment, "flow", false).is_some(), "the fragment does not receive the flow");
    let lake_module = naga::front::wgsl::parse_str(&lake).expect("parses");
    let vertex = lake_module.entry_points.iter().find(|e| e.stage == naga::ShaderStage::Vertex).expect("vertex");
    let ty = vertex.function.arguments.first().expect("vertex input").ty;
    let naga::TypeInner::Struct { members, .. } = &lake_module.types[ty].inner else { panic!("vertex input is a struct") };
    assert_eq!(members.len(), 1, "a still mesh's vertex reads more than its position");
    let span = module.types.iter().find_map(|(_, ty)| match &ty.inner {
        naga::TypeInner::Struct { members, span } if members.iter().any(|m| m.name.as_deref() == Some("reflection")) => Some(u64::from(*span)),
        _ => None,
    });
    assert_eq!(span, Some(crate::WaterParams::min_size().get()), "WaterParams layout on the river path");
    let src = std::fs::read_to_string(PathBuf::from(CRATE).join("src/shaders/water_material.wesl")).expect("source");
    // The twin's formula (`flow::phases`), and the still path's single tap at the point.
    assert!(src.contains("let b = fract(t + 0.5);") && src.contains("return vec4(a, b, 1.0 - abs(1.0 - 2.0 * a), 1.0 - abs(1.0 - 2.0 * b));"), "flow_phases is not the twin's");
    assert!(src.contains("var taps = 1u;") && src.contains("var weights = vec2(1.0, 0.0);"), "still water no longer reads once at the point");
    assert!(src.contains(&format!("@location({}) flow: vec2<f32>", crate::material::FLOW_LOCATION)), "the attribute's location is not FLOW_LOCATION");
    let advect = src.find("for (var k = 0u; k < taps; k++)").expect("the advected taps");
    let normal = src.find("var N = normalize(").expect("normal");
    assert!(advect < normal, "the advected slopes must build the normal");
}

/// J5: on the clipmap the rivers' and lakes' look is read from the water level map (channel B) instead of a mesh
/// attribute: the fragment links the heading ripples, the speed foam and the mirror tolerance, and they are
/// absent without the def.
#[test]
fn map_flow_reads_the_river_look_from_the_water_level_map() {
    let def = crate::material::WATER_MAP_FLOW_DEF;
    let map = compile("sf_water_bevy::shaders::water_material", &[def]).expect("compiles");
    for name in ["heading_ripples", "map_sample", "ms.flow", "ms.weight", "ms.sea_share", "mirror_share", "water.flow3", "water.flow6", "water.flow2"] {
        assert!(map.contains(name), "the map clipmap lacks {name}");
    }
    assert!(map.contains("ripple_layer"), "no river ripples on the map");
    let plain = compile("sf_water_bevy::shaders::water_material", &[]).expect("compiles");
    assert!(!plain.contains("heading_ripples") && !plain.contains("WATER_MAP_FLOW"), "the def changed nothing");
    let src = std::fs::read_to_string(PathBuf::from(CRATE).join("src/shaders/water_material.wesl")).expect("source");
    for line in [
        "@if(WATER_MAP_FLOW) let map_flow = ms.flow * ms.weight;",
        "@if(WATER_MAP_FLOW) speed = length(map_flow);",
        "@if(WATER_MAP_FLOW) {\n        foam = max(foam, water.flow3.x * smoothstep(water.flow2.z, water.flow2.w, speed));",
        // BG-350: held water has its own look on the clipmap, by the share the sea does not have.
        "let look = look_with_held(look_at(in.world_position.xz), 1.0 - sea_look);",
        "@if(WATER_MAP_FLOW) hit *= mix(1.0, mirror_share(ms.level - water.reflection.z",
        // J5-look: the heading ripples are added on the map path too (they were computed and dropped: the river drawn
        // by the clipmap lost the wind's wavelets to the current and got none of its own).
        "@if(WATER_CURRENT || WATER_MAP_FLOW) {\n        s += vec4(share * own, 0.0, 0.0);",
    ] {
        assert!(src.contains(line), "the shader lost the map flow line: {line}");
    }
    // The def is what `specialize_water` pushes on the clipmap path (flow_tests).
    assert_eq!(crate::material::WATER_MAP_FLOW_DEF, "WATER_MAP_FLOW");
}

/// W-GERSTNER: the shore waves displace the water draw and its motion vectors alike (or DLSS/TAA
/// smear them), shade the fragment, and the WGSL constants are `sf_water::shore_waves`'s.
#[test]
// (Exact: the WGSL literal must parse to the very constant.)
#[allow(clippy::float_cmp)]
fn shore_waves_reach_every_pass_with_the_twins_constants() {
    use sf_water::shore_waves as sw;
    let material = compile("sf_water_bevy::shaders::water_material", &[]).expect("compiles");
    let velocity = compile("sf_water_bevy::shaders::water_velocity", &[]).expect("compiles");
    assert!(material.contains("shore_wave_offset") && material.contains("sw_local_wave"), "no shore waves in the water draw");
    assert!(velocity.contains("shore_wave_offset"), "no shore waves in the motion vectors");
    // The previous frame's displacement uses the previous frame's time.
    assert!(velocity.contains("swash.w"), "motion vectors without the previous time");
    let src = std::fs::read_to_string(PathBuf::from(CRATE).join("src/shaders/water_common.wesl")).expect("source");
    let constant = |name: &str| -> f32 {
        let line = src.lines().find(|l| l.starts_with(&format!("const {name} = "))).unwrap_or_else(|| panic!("const {name}"));
        line.split('=').nth(1).unwrap().trim().trim_end_matches(';').parse().unwrap_or_else(|_| panic!("{line}"))
    };
    assert_eq!(constant("SW_BREAKER"), sw::BREAKER_INDEX);
    assert_eq!(constant("SW_STEEPNESS"), sw::STEEPNESS_LIMIT);
    assert_eq!(constant("SW_ORBIT"), sw::ORBIT_LIMIT);
    assert_eq!(constant("SW_MIN_DEPTH"), sw::MIN_DEPTH);
    assert_eq!(constant("SW_GRAVITY"), sf_water::GRAVITY);
    #[allow(clippy::cast_possible_truncation)]
    let repeat = sf_water::REPEAT_PERIOD as f32;
    assert_eq!(constant("SW_REPEAT"), repeat);
    let shares = format!("const SW_SHARES = vec3({:?}, {:?}, {:?});", sw::SHARES[0], sw::SHARES[1], sw::SHARES[2]);
    assert!(src.contains(&shares), "{shares}");
    assert!(src.contains(&format!("/ {:?});", sw::NOISE_PERIOD)), "noise period");
}

/// WA-6: the shore foam band is gated by the local wave energy (`shore_foam_weight`, the CPU twin's
/// `sf_water::shore_foam_weight`), no longer by a floored openness that left it on calm water.
#[test]
fn shore_foam_follows_the_wave_energy() {
    let material = compile("sf_water_bevy::shaders::water_material", &[]).expect("compiles");
    assert!(material.contains("shore_foam_weight") && material.contains("breaking"), "the shore foam is not gated by the waves");
    assert!(material.contains("shore3"), "no foam reference in the uniform");
    let src = std::fs::read_to_string(PathBuf::from(CRATE).join("src/shaders/water_material.wesl")).expect("source");
    assert!(!src.contains("0.3 + 0.7 * sh.y"), "the old openness floor is back");
}

/// SF-1: the breaker foam runs behind `shore3.y` (`--off surffoam` = 0), which keeps the WA-6 band
/// and the constant contact foam of before verbatim (the A/B arm); on, the foam reads the shore
/// waves' phase and swash and the cellular lace. The CPU twin's names are the WGSL's.
#[test]
fn surf_foam_switch_keeps_the_old_path() {
    let material = compile("sf_water_bevy::shaders::water_material", &[]).expect("compiles");
    for name in ["surf_foam", "sw_cells", "crest_cos", "shore3.y", "surf5"] {
        assert!(material.contains(name), "no {name} in the water draw");
    }
    let src = std::fs::read_to_string(PathBuf::from(CRATE).join("src/shaders/water_material.wesl")).expect("source");
    assert!(src.contains("let surf_on = water.shore3.y > 0.5;"), "no switch");
    // The old terms, gated by the switch, unchanged.
    assert!(src.contains("if !(surf_on && trains) && sh.x < band && look.shore_foam > 0.0 {"), "old band not kept for the off arm");
    assert!(src.contains("if !surf_on && valid && path < 1e5 {"), "old contact foam not kept for the off arm");
    assert!(src.contains("foam = max(foam, 0.7 * (1.0 - smoothstep(0.0, look.contact, vertical)) * step(1e-3, look.contact));"), "old contact foam changed");
    assert!(src.contains("var foam_rgb = vec3(0.8);") && src.contains("mix(body, foam_rgb, foam)"), "the off arm's foam colour changed");
    let common = std::fs::read_to_string(PathBuf::from(CRATE).join("src/shaders/water_common.wesl")).expect("source");
    for name in ["fn surf_birth(", "fn bore_profile(", "fn behind_crest(", "fn foam_lace(", "fn swash_edge(", "fn surf_foam("] {
        assert!(common.contains(name), "no {name} twin of sf_water::{}", name.trim_start_matches("fn ").trim_end_matches('('));
    }
}

/// SF-1: the lace cell size becomes whole cells per noise period (the cellular lace tiles with the
/// floating origin's wrap), clamped for a zero size.
#[test]
#[allow(clippy::float_cmp)] // exact: whole cells, and the clamp
fn surf_foam_reaches_the_uniform() {
    let on = sf_water::SurfFoam::default();
    assert!(on.enabled);
    let cells = crate::lace_cells(on.lace_cell_m);
    assert_eq!(cells.fract(), 0.0);
    assert!(cells >= 1.0 && (1024.0 / cells - on.lace_cell_m).abs() < 0.01, "{cells}");
    assert_eq!(crate::lace_cells(0.0), crate::lace_cells(0.05), "clamped");
}

/// W-GERSTNER-DEPTH: the water draw (vertex and fragment) and its motion vectors read the baked
/// bed slope, at the bindings the Rust side declares (material 113, velocity 8).
#[test]
fn bed_slope_reaches_every_pass() {
    for (module, binding) in [("sf_water_bevy::shaders::water_material", 113), ("sf_water_bevy::shaders::water_velocity", 8)] {
        let wgsl = compile(module, &[]).expect("compiles");
        let parsed = naga::front::wgsl::parse_str(&wgsl).expect("parses");
        let bound = parsed.global_variables.iter().find(|(_, g)| g.name.as_deref() == Some("shore_bed")).and_then(|(_, g)| g.binding.as_ref().map(|b| b.binding));
        assert_eq!(bound, Some(binding), "{module}: shore_bed binding");
        assert!(wgsl.contains("shore_slope"), "{module} never samples the bed slope");
    }
}

/// The visibility gate (CW-10a): the probe and argument entry points exist, and `gate_args` writes
/// the draw/dispatch layouts at the byte offsets the passes read (`GATE_ARGS_*`): instance count,
/// velocity instances and both SSPR group counts scale with the occlusion result.
#[test]
fn gate_shader_matches_its_rust_side() {
    let wgsl = compile("sf_water_bevy::shaders::water_gate", &[]).expect("compiles");
    let module = naga::front::wgsl::parse_str(&wgsl).expect("parses");
    for name in ["probe", "gate_args"] {
        assert!(module.entry_points.iter().any(|e| e.name == name), "entry point {name}");
    }
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/shaders/water_gate.wesl")).expect("shader");
    let at = |offset: u64| offset / 4;
    let (s, v, m, r) = (at(crate::render::GATE_ARGS_SNAPSHOT), at(crate::render::GATE_ARGS_VELOCITY), at(crate::render::GATE_ARGS_VELOCITY_MIDDLE), at(crate::render::GATE_ARGS_SSPR));
    for line in [
        format!("args[{s}] = 3u;"),
        format!("args[{}] = k;", s + 1),
        format!("args[{v}] = gate.counts.x;"),
        format!("args[{}] = gate.counts.y * k;", v + 1),
        format!("args[{m}] = gate.middle.x;"),
        format!("args[{}] = k;", m + 1),
        format!("args[{}] = gate.counts.x;", m + 2),
        format!("args[{r}] = gate.counts.z * k;"),
        format!("args[{}] = gate.counts.w * k;", r + 1),
        format!("args[{}] = k;", r + 2),
    ] {
        assert!(src.contains(&line), "water_gate.wesl lacks `{line}`");
    }
}

/// U3: the underwater post's `Underwater` struct keeps the size of its Rust mirror, its fragment
/// entry point is the pipeline's, its extinction floor is `sf_water`'s, and it lights its
/// in-scatter at the view's exposure (the scene it blends onto is pre-exposed).
#[test]
#[allow(clippy::float_cmp)] // exact: the WGSL literal must parse to the very constant
fn underwater_post_matches_its_rust_side() {
    use bevy_render::render_resource::ShaderType;
    let wgsl = compile("sf_water_bevy::shaders::water_underwater", &[]).expect("compiles");
    let module = naga::front::wgsl::parse_str(&wgsl).expect("parses");
    assert!(module.entry_points.iter().any(|e| e.name == "underwater"), "entry point underwater");
    let span = module.types.iter().find_map(|(_, ty)| match &ty.inner {
        naga::TypeInner::Struct { members, span } if members.iter().any(|m| m.name.as_deref() == Some("sun")) => Some(u64::from(*span)),
        _ => None,
    });
    assert_eq!(span, Some(crate::UnderwaterUniform::min_size().get()), "Underwater layout");
    assert!(wgsl.contains("view.exposure"), "the in-scatter is not exposed like the scene");
    let src = std::fs::read_to_string(PathBuf::from(CRATE).join("src/shaders/water_underwater.wesl")).expect("source");
    let line = src.lines().find(|l| l.starts_with("const MIN_EXTINCTION = ") || l.starts_with("const MIN_EXTINCTION: f32 = ")).expect("const MIN_EXTINCTION");
    let value: f32 = line.split('=').nth(1).unwrap().trim().trim_end_matches(';').parse().unwrap_or_else(|_| panic!("{line}"));
    assert_eq!(value, sf_water::underwater::MIN_EXTINCTION);
    // An empty depth (reverse Z 0: nothing hit) is infinitely far (full extinction unless the ray
    // leaves the water first, U4b), never a distance.
    assert!(src.contains("var scene_d = FAR;") && src.contains("if depth > 0.0 {"), "infinite depth is not the medium colour");
    // Dual-source blending writes a per-channel transmittance; without it the mean goes in alpha.
    let dual = compile("sf_water_bevy::shaders::water_underwater", &["DUAL_SOURCE_BLENDING"]).expect("compiles");
    assert!(dual.contains("blend_src"), "no dual-source output");
    assert!(!wgsl.contains("blend_src"), "dual-source output without the feature");
}

/// U3 + U4a: the post draws for a camera under the water (uniform state 2) and, with the waterline
/// on, for one split by the surface (1); never above (0), never with `--off underwater`; with the
/// waterline off a split camera draws nothing (today's per-view rule). The sky gate (`SkyOccluded`)
/// is only for state 2: a split camera sees the sky above the line. The extract gives the post its
/// uniform through that one test, the pass runs only on a view with the bindings the prepare makes
/// from that uniform, and the vendored sky and the `sf_atmos` composite skip a view with the gate.
#[test]
fn underwater_post_is_gated_on_the_medium() {
    use crate::{post_on, sky_occluded, WaterMedium, WaterMediumSettings, WaterMediumUniform};
    use sf_water::waterline::Drive;
    use sf_water::MediumState;
    let on = WaterMediumSettings::default();
    assert!(on.post && on.waterline, "the post and the waterline are on by default");
    let off = WaterMediumSettings { post: false, ..on };
    let no_line = WaterMediumSettings { waterline: false, ..on };
    for (state, code) in [(Drive::Off, 0), (Drive::Waterline, 1), (Drive::Deep, 2)] {
        let mut m = WaterMedium { drive: state, ..WaterMedium::default() };
        // U4d: the CPU state does not gate the picture, the drive does.
        m.medium.state = MediumState::Above;
        let u = WaterMediumUniform::from(&m);
        assert_eq!(u.state, code);
        assert_eq!(post_on(&on, &u), code >= 1, "{state:?}");
        assert_eq!(post_on(&no_line, &u), code == 2, "{state:?} with the waterline off");
        assert!(!post_on(&off, &u), "{state:?} with --off underwater");
        assert_eq!(sky_occluded(&u), code == 2, "{state:?} sky gate");
    }
    let medium = std::fs::read_to_string(PathBuf::from(CRATE).join("src/medium.rs")).expect("source");
    assert!(medium.contains("if post_on(&settings, &uniform) {"), "the extract does not gate on post_on");
    assert!(
        medium.contains("let under = UnderwaterUniform::new(m, &look, sun, ambient, &settings, eye.y).with_quality(**quality);")
            && medium.contains("e.insert((under, UnderwaterCaustics::new(body, key_texture)));"),
        "no uniform for the post"
    );
    assert!(medium.contains("if sky_occluded(&uniform) {\n                e.insert(SkyOccluded);\n            } else {\n                e.remove::<SkyOccluded>();"), "the sky gate does not follow the state");
    assert!(medium.contains("e.remove::<(UnderwaterUniform, UnderwaterCaustics, SkyOccluded, crate::render::UnderwaterBindings)>();"), "the post is not removed when the camera surfaces");
    let render = std::fs::read_to_string(PathBuf::from(CRATE).join("src/render.rs")).expect("source");
    assert!(render.contains("view: ViewQuery<UnderwaterViewItem>,") && render.contains("type UnderwaterViewItem<'a> = (\n    &'a UnderwaterBindings,"), "the pass runs without the bindings");
    assert!(render.contains("type UnderwaterPrepareItem = (Entity, &'static UnderwaterUniform,"), "the bindings are made without the uniform");
    assert!(render.contains("PassStage::Medium, underwater_pass"), "the pass is not at step 8b");
    assert!(render.contains("pass_span(&mut pass, \"water_underwater\")"), "no GPU timer");
    let vendor = PathBuf::from(CRATE).join("../../vendor/bevy_pbr/src/atmosphere");
    let sky = std::fs::read_to_string(vendor.join("node.rs")).expect("vendored render_sky");
    assert!(sky.contains("bevy_ecs::query::Without<super::SkyOccluded>"), "the vendored render_sky ignores the gate");
    let atmos = std::fs::read_to_string(PathBuf::from(CRATE).join("../sf_atmos_bevy/src/render.rs")).expect("sf_atmos render");
    assert!(atmos.contains("AtmosphereOffsets), Without<bevy_pbr::SkyOccluded>>"), "the composite ignores the gate");
}

/// R1: the rain rings are the puddles' (`sf_render_order_bevy::rain_rings`, linked into the water
/// draw), added to the slopes before the normal is built, only on the front face and only while
/// the rain slot is on (`rain.x`: the host's intensity, 0 dry, indoors and with `--off water_rain`),
/// faded by the pixel footprint; no rain is no slots; the clock wraps on whole ring cycles.
#[test]
fn rain_rings_are_gated_by_the_switch_and_intensity() {
    let material = compile("sf_water_bevy::shaders::water_material", &[]).expect("compiles");
    assert!(material.contains("rain_ripples"), "the rain rings are not linked into the water draw");
    let src = std::fs::read_to_string(PathBuf::from(CRATE).join("src/shaders/water_material.wesl")).expect("source");
    assert!(src.contains("import sf_render_order_bevy::rain_rings::rain_ripples;"), "not the shared rings");
    assert!(src.contains("if is_front && water.rain.x > 0.0 {"), "rings not gated by the rain and the front face");
    assert!(src.contains("let rings = water.rain.z * (1.0 - smoothstep(water.rain2.x, water.rain2.y, footprint));"), "rings not faded by the footprint");
    assert!(src.contains("rain_ripples(in.world_position.xz, water.rain.y, water.rain.x) * rings;"), "rings not scaled by the rain");
    let term = src.find("rain_ripples(in.world_position").expect("ring term");
    let normal = src.find("var N = normalize(").expect("normal");
    assert!(term < normal, "the rings must join the slopes before the normal is built");
    // Off (no rain, or `--off water_rain` from the host): the slots are zero, the branch is skipped.
    let settings = crate::WaterRainSettings::default();
    assert_eq!(crate::rain::slots(5.0, crate::WaterRain { intensity: 0.0 }, settings), [bevy_math::Vec4::ZERO; 2]);
    assert!(crate::rain::slots(5.0, crate::WaterRain { intensity: 0.5 }, settings)[0].x > 0.0);
    // The ring clock wraps on whole cycles of the shared rings' drop rate (no pop at the wrap).
    let rings = std::fs::read_to_string(PathBuf::from(CRATE).join("../sf_render_order_bevy/src/rain_rings.wesl")).expect("shared rings");
    let rate: f64 = rings
        .lines()
        .find_map(|l| l.strip_prefix("const RIPPLE_RATE: f32 = "))
        .expect("RIPPLE_RATE in rain_rings.wesl")
        .trim_end_matches(';')
        .parse()
        .expect("a number");
    let turns = rate * crate::RAIN_CLOCK_WRAP_S;
    assert!((turns - turns.round()).abs() < 1e-3, "{turns} ring cycles per clock wrap");
}

/// SF-2: the surf shape reaches every pass through `shore_trains` with the twin's constants and gap
/// seeds, and `--off surfskew` zeroes slot 0's x (the shader's switch, γ back to `SW_BREAKER`).
#[test]
// (Exact: the WGSL literal must parse to the very constant; the slots copy the settings.)
#[allow(clippy::float_cmp)]
fn surf_shape_reaches_the_shader_with_the_twins_constants() {
    use sf_water::shore_waves as sw;
    let material = compile("sf_water_bevy::shaders::water_material", &[]).expect("compiles");
    let velocity = compile("sf_water_bevy::shaders::water_velocity", &[]).expect("compiles");
    for name in ["surf_life", "surf_envelope", "shape3"] {
        assert!(material.contains(name) && velocity.contains(name), "no {name} in the water draw or its motion vectors");
    }
    let src = std::fs::read_to_string(PathBuf::from(CRATE).join("src/shaders/water_common.wesl")).expect("source");
    let constant = |name: &str| -> f32 {
        let line = src.lines().find(|l| l.starts_with(&format!("const {name} = "))).unwrap_or_else(|| panic!("const {name}"));
        line.split('=').nth(1).unwrap().trim().trim_end_matches(';').parse().unwrap_or_else(|_| panic!("{line}"))
    };
    assert_eq!(constant("SW_SKEW_RATE_LIMIT"), sw::SKEW_RATE_LIMIT);
    for seed in sw::GAP_SEEDS {
        assert!(src.contains(&format!("sw_noise(foot, cells, {seed}u)")), "gap seed {seed}");
    }
    // The twin's switch, γ clamp, shoreline foot and skew clamps.
    assert!(src.contains("let on = p.shape.x > 0.5;"), "no switch");
    assert!(src.contains("let gamma = select(SW_BREAKER, clamp(p.shape.y, 0.1, 2.0), on);"), "γ not the twin's");
    assert!(src.contains("let foot = fract(noise + d * dir / 1024.0);"), "gaps not at the shoreline foot");
    assert!(src.contains("let skew_bore = clamp(p.shape2.z, 0.0, 0.9);") && src.contains("let e = clamp(p.shape.x, 1.0, 32.0);"), "clamps");
    let on = crate::surf_shape_slots(&sf_water::SurfShape::default());
    let off = crate::surf_shape_slots(&sf_water::SurfShape::off());
    let d = sf_water::SurfShape::default();
    assert_eq!(on[0].x, d.break_sharpness);
    assert_eq!(off[0].x, 0.0);
    assert_eq!(off[0].y, sw::BREAKER_INDEX);
    assert_eq!(on[0].y, d.breaker_gamma);
    assert_eq!(on[2].y.fract(), 0.0, "gap cells not whole per noise period");
    assert_eq!(on[2].y, d.gap_cells());
}

/// FL-4b river joins: the water draw links with `WATER_RIVERNESS` (as `material::specialize_water` pushes
/// it), with and without the flow, an environment map and temporal jitter; its vertex stage reads the
/// river-ness at the Rust side's `RIVERNESS_LOCATION` and passes it on; the fragment thins the ribbon out
/// by dithered discard before any shading, on a new pattern each frame only under `TEMPORAL_JITTER`.
/// Without the def (lakes, plain rivers, the clipmap) none of it is linked.
#[test]
fn riverness_path_links_and_thins_the_ribbon_by_dither() {
    let (mesh_def, flow_def, ness_def) = (crate::material::WATER_MESH_DEF, crate::material::WATER_FLOW_DEF, crate::material::WATER_RIVERNESS_DEF);
    let module = "sf_water_bevy::shaders::water_material";
    for defs in [&[mesh_def, ness_def][..], &[mesh_def, flow_def, ness_def][..], &[mesh_def, flow_def, ness_def, "ENVIRONMENT_MAP", "TEMPORAL_JITTER"][..]] {
        compile(module, defs).unwrap_or_else(|e| panic!("{e}"));
    }
    let join = compile(module, &[mesh_def, flow_def, ness_def]).expect("compiles");
    let jittered = compile(module, &[mesh_def, flow_def, ness_def, "TEMPORAL_JITTER"]).expect("compiles");
    let river = compile(module, &[mesh_def, flow_def]).expect("compiles");
    let lake = compile(module, &[mesh_def]).expect("compiles");
    let ocean = compile(module, &[]).expect("compiles");
    for wgsl in [&join, &jittered] {
        assert!(wgsl.contains("river_ness") && wgsl.contains("water.flow3.y"), "no switched river-ness on the join path");
    }
    for (path, wgsl) in [("river", &river), ("lake", &lake), ("ocean", &ocean)] {
        assert!(!wgsl.contains("river_ness") && !wgsl.contains("water.flow3.y"), "the {path} path reads the river-ness");
    }
    let parsed = naga::front::wgsl::parse_str(&join).expect("parses");
    let location = |stage: naga::ShaderStage, output: bool| -> Option<u32> {
        let entry = parsed.entry_points.iter().find(|e| e.stage == stage)?;
        let ty = if output { entry.function.result.as_ref()?.ty } else { entry.function.arguments.first()?.ty };
        let naga::TypeInner::Struct { members, .. } = &parsed.types[ty].inner else { return None };
        members.iter().find(|m| m.name.as_deref() == Some("river_ness")).and_then(|m| match m.binding {
            Some(naga::Binding::Location { location, .. }) => Some(location),
            _ => None,
        })
    };
    assert_eq!(location(naga::ShaderStage::Vertex, false), Some(crate::material::RIVERNESS_LOCATION), "the river-ness attribute's location");
    let varying = location(naga::ShaderStage::Vertex, true).expect("the vertex stage does not pass the river-ness on");
    assert_eq!(location(naga::ShaderStage::Fragment, false), Some(varying), "the fragment does not receive the river-ness");
    let src = std::fs::read_to_string(PathBuf::from(CRATE).join("src/shaders/water_material.wesl")).expect("source").replace("\r\n", "\n");
    assert!(src.contains(&format!("@location({}) river_ness: f32", crate::material::RIVERNESS_LOCATION)), "the attribute's location is not RIVERNESS_LOCATION");
    // The dither (Bevy's interleaved gradient noise; its own shadow sampling links the same function on every
    // path, so this is read on the source): a new pattern each frame only under `TEMPORAL_JITTER`.
    let dither = "@if(TEMPORAL_JITTER)\n            let dither = interleaved_gradient_noise(in.position.xy, globals.frame_count);\n            @else\n            let dither = interleaved_gradient_noise(in.position.xy, 0u);\n";
    assert!(src.contains(dither), "the dither moves per frame only under TEMPORAL_JITTER");
    // Fully the river (cover 1) never discards (the noise is < 1), fully the receiver (0) always does;
    // the switch at 0 gives cover 1 everywhere.
    assert!(src.contains("let cover = 1.0 - water.flow3.y * (1.0 - in.river_ness);"), "the cover is not the switched river-ness");
    let thin = src.find("if cover <= dither {").expect("the coverage test");
    let shade = src.find("let sh = shore_at(water, shore_field, shore_sampler, in.lagrangian);").expect("the first shading read");
    assert!(thin < shade, "the ribbon must thin out before anything is shaded");
}

/// The foam field's tick (FO-2): its bindings and its uniform are the Rust side's.
#[test]
fn the_foam_tick_matches_its_rust_side() {
    use bevy_render::render_resource::ShaderType;
    const MODULE: &str = "sf_water_bevy::shaders::water_foam_field";
    assert_group_matches(MODULE, &[], &crate::foam_field::foam_tick_layout());
    let module = naga::front::wgsl::parse_str(&compile(MODULE, &[]).expect("compiles")).expect("parses");
    let span = |member: &str| {
        module.types.iter().find_map(|(_, ty)| match &ty.inner {
            naga::TypeInner::Struct { members, span } if members.iter().any(|m| m.name.as_deref() == Some(member)) => Some(u64::from(*span)),
            _ => None,
        })
    };
    assert_eq!(span("rates2"), Some(crate::foam_field::FoamTick::min_size().get()));
    assert_eq!(span("ends"), Some(crate::foam_field::FoamSourceGpu::min_size().get()));
}

/// Group 0 of a compiled shader against its Rust bind group layout: one global per entry at the
/// entry's binding, of the entry's kind (uniform buffer, texture, sampler), and nothing else.
fn assert_group_matches(module: &str, defs: &[&str], layout: &bevy_render::render_resource::BindGroupLayoutDescriptor) {
    assert_group_n_matches(module, defs, 0, layout);
}

/// [`assert_group_matches`] for bind group `group`.
fn assert_group_n_matches(module: &str, defs: &[&str], group: u32, layout: &bevy_render::render_resource::BindGroupLayoutDescriptor) {
    use bevy_render::render_resource::BindingType;
    let wgsl = compile(module, defs).expect("compiles");
    let parsed = naga::front::wgsl::parse_str(&wgsl).expect("parses");
    let globals: Vec<_> = parsed.global_variables.iter().filter_map(|(_, g)| g.binding.as_ref().filter(|b| b.group == group).map(|b| (b.binding, g))).collect();
    assert_eq!(globals.len(), layout.entries.len(), "{module} {defs:?}: bindings in group {group} vs the layout");
    for entry in &layout.entries {
        let (_, g) = globals.iter().find(|(b, _)| *b == entry.binding).unwrap_or_else(|| panic!("{module} {defs:?}: no binding {}", entry.binding));
        let inner = &parsed.types[g.ty].inner;
        let ok = match entry.ty {
            BindingType::Buffer { ty: bevy_render::render_resource::BufferBindingType::Uniform, .. } => matches!(g.space, naga::AddressSpace::Uniform),
            BindingType::Buffer { ty: bevy_render::render_resource::BufferBindingType::Storage { read_only }, .. } => {
                matches!(g.space, naga::AddressSpace::Storage { access } if access.contains(naga::StorageAccess::STORE) != read_only)
            }
            BindingType::Texture { multisampled, .. } => matches!(inner, naga::TypeInner::Image { class: naga::ImageClass::Sampled { multi, .. } | naga::ImageClass::Depth { multi }, .. } if *multi == multisampled),
            BindingType::Sampler(_) => matches!(inner, naga::TypeInner::Sampler { .. }),
            BindingType::StorageTexture { view_dimension, .. } => {
                matches!(inner, naga::TypeInner::Image { class: naga::ImageClass::Storage { .. }, dim, .. } if (*dim == naga::ImageDimension::D3) == (view_dimension == bevy_render::render_resource::TextureViewDimension::D3))
            }
            _ => false,
        };
        assert!(ok, "{module} {defs:?}: binding {} is not a {:?}", entry.binding, entry.ty);
    }
}

/// U4a: the waterline grid's shader and the post match their Rust layouts binding by binding (with
/// and without MSAA); both read the `Underwater` struct at the size of its Rust mirror and the grid
/// reads `WaterParams` at its; the grid's signed height is the twin of `sf_water::waterline_s`
/// through the drawn surface (`surface_at`); the post weights the fog by a 1 px ramp from the line,
/// with derivatives taken before any branch; the pass draws the grid before the post, GPU-timed.
#[test]
fn waterline_grid_and_post_match_their_rust_side() {
    use bevy_render::render_resource::ShaderType;
    assert_group_matches("sf_water_bevy::shaders::water_waterline", &[], &crate::render::waterline_layout());
    assert_group_matches("sf_water_bevy::shaders::water_underwater", &[], &crate::render::underwater_layout(false));
    assert_group_matches("sf_water_bevy::shaders::water_underwater", &["MULTISAMPLED"], &crate::render::underwater_layout(true));
    let wgsl = compile("sf_water_bevy::shaders::water_waterline", &[]).expect("compiles");
    let module = naga::front::wgsl::parse_str(&wgsl).expect("parses");
    assert!(module.entry_points.iter().any(|e| e.name == "waterline_grid" && e.stage == naga::ShaderStage::Fragment), "entry point waterline_grid");
    let span_of = |member: &str| {
        module.types.iter().find_map(|(_, ty)| match &ty.inner {
            naga::TypeInner::Struct { members, span } if members.iter().any(|m| m.name.as_deref() == Some(member)) => Some(u64::from(*span)),
            _ => None,
        })
    };
    assert_eq!(span_of("grid"), Some(crate::UnderwaterUniform::min_size().get()), "Underwater layout in the grid pass");
    assert_eq!(span_of("reflection"), Some(crate::WaterParams::min_size().get()), "WaterParams layout in the grid pass");
    assert_eq!(crate::render::GRID_FORMAT, bevy_render::render_resource::TextureFormat::R16Float);

    let read = |path: &str| std::fs::read_to_string(PathBuf::from(CRATE).join(path)).expect("source").replace("\r\n", "\n");
    let common = read("src/shaders/water_common.wesl");
    let twin = common.split("fn waterline_s(").nth(1).expect("water_common defines waterline_s");
    let twin = &twin[..twin.find("\n}\n").expect("end of waterline_s")];
    assert!(twin.contains("x0 = p0.xz - (d.xz - x0);"), "the inversion is not sf_water's x0 <- p0.xz - D(x0).xz");
    assert_eq!(twin.matches("surface_at(").count(), 2, "the twin does not read the drawn surface");
    let grid = read("src/shaders/water_waterline.wesl");
    assert!(grid.contains("let ndc = vec2(-1.0 + 2.0 * ij.x * medium.grid.z, 1.0 - 2.0 * ij.y * medium.grid.w);"), "texels are not sf_water::grid_ndc");
    assert!(grid.contains("view.world_from_clip * vec4(ndc, 1.0, 1.0)"), "not the near plane of the jittered view");
    let post = read("src/shaders/water_underwater.wesl");
    let body = post.split("fn fog(").nth(1).expect("the post's fog");
    let ramp = body.find("let under = saturate(0.5 - d_px);").expect("the 1 px ramp");
    let first_branch = body.find("if ").expect("a branch");
    assert!(body.find("dpdx(s), dpdy(s)").is_some_and(|d| d < first_branch) && ramp < first_branch, "derivatives after a branch");
    for entry in ["fn underwater(", "fn underwater_replace("] {
        let e = post.split(entry).nth(1).unwrap_or_else(|| panic!("{entry}"));
        assert!(e.trim_start().split('\n').nth(1).is_some_and(|l| l.trim() == "let f = fog(in);"), "{entry} does not take the fog first (uniform control flow)");
    }
    let blend = post.split("fn underwater(").nth(1).expect("the post");
    assert!(blend.contains("let fog_in = f.inscatter * f.under;") && blend.contains("mix(vec3(1.0), f.transmittance * caustics_factor(in, f), f.under)"), "the fog is not weighted by the line");
    for (name, value) in [("LINE_WHOLE", crate::LINE_WHOLE), ("LINE_GRID", crate::LINE_GRID), ("LINE_FLAT", crate::LINE_FLAT)] {
        assert!(post.contains(&format!("const {name}: f32 = {value:?};")), "{name} differs from medium.rs");
    }
    let render = read("src/render.rs");
    let grid_pass = render.find("pass_span(&mut pass, \"water_waterline\")").expect("the grid is not GPU-timed");
    assert!(grid_pass < render.find("pass_span(&mut pass, \"water_underwater\")").expect("post timer"), "the grid draws after the post");
}

/// U4b: the replace pass's shader matches its Rust layout binding by binding (live colour, snapshot
/// colour and depth, the snapshot's draw arguments read-only) and writes one plain colour; the blend
/// path keeps its layouts. The exit distance and the source pick are the twins of `sf_water`'s
/// `fog_distance` and `below_source`, the exit only on a split view; the snapshot counts as drawn by
/// the gate's instance count (`water_gate.wesl` writes it at `args[1]`) or the always-drawn copy;
/// the pass swaps the target only on the replace path.
#[test]
#[allow(clippy::float_cmp)] // exact: the WGSL literal must parse to the very constant
fn replace_pass_matches_its_rust_side() {
    assert_group_matches("sf_water_bevy::shaders::water_underwater", &["REPLACE"], &crate::render::underwater_replace_layout());
    assert_group_matches("sf_water_bevy::shaders::water_underwater", &[], &crate::render::underwater_layout(false));
    let wgsl = compile("sf_water_bevy::shaders::water_underwater", &["REPLACE"]).expect("compiles");
    let module = naga::front::wgsl::parse_str(&wgsl).expect("parses");
    let entry = module.entry_points.iter().find(|e| e.name == "underwater_replace").expect("entry point underwater_replace");
    assert_eq!(entry.stage, naga::ShaderStage::Fragment);
    assert!(matches!(entry.function.result.as_ref().and_then(|r| r.binding.as_ref()), Some(naga::Binding::Location { location: 0, blend_src: None, .. })), "the replace pass writes one plain colour");
    let plain = compile("sf_water_bevy::shaders::water_underwater", &[]).expect("compiles");
    assert!(!plain.contains("underwater_replace") && !plain.contains("snapshot_args"), "the blend path carries the replace pass");

    let read = |path: &str| std::fs::read_to_string(PathBuf::from(CRATE).join(path)).expect("source").replace("\r\n", "\n");
    let post = read("src/shaders/water_underwater.wesl");
    let line = post.lines().find(|l| l.starts_with("const EXIT_MIN_RISE: f32 = ")).expect("const EXIT_MIN_RISE");
    let value: f32 = line.split('=').nth(1).unwrap().trim().trim_end_matches(';').parse().unwrap_or_else(|_| panic!("{line}"));
    assert_eq!(value, sf_water::underwater::EXIT_MIN_RISE);
    let twin = post.split("fn fog_distance(").nth(1).expect("the fog_distance twin");
    let twin = &twin[..twin.find("\n}\n").expect("end of fog_distance")];
    assert!(twin.contains("if s < 0.0 && dir_y > EXIT_MIN_RISE {") && twin.contains("exit = max(-s / dir_y, 0.0);") && twin.contains("return min(scene_d, exit);"), "not sf_water::fog_distance");
    assert!(post.contains("fn from_snapshot(live_depth: f32, snap_depth: f32) -> bool {\n    return live_depth <= snap_depth;\n}"), "not sf_water::below_source");
    let fog = post.split("fn fog(").nth(1).expect("the fog");
    assert!(fog.contains("if medium.line.x != LINE_WHOLE {") && fog.contains("d = t0 + fog_distance(scene_d - t0, s, dir.y);"), "the exit is not on split views only");
    let replace = post.split("fn underwater_replace(").nth(1).expect("the replace pass");
    assert!(replace.contains("if snapshot_args[1] > 0u && inside && from_snapshot(") && replace.contains("let c = mix(above, fogged, f.under);"), "not mix(live, fogged, under) from the drawn snapshot");
    let gate = read("src/shaders/water_gate.wesl");
    assert!(gate.contains("args[1] = k;") && crate::render::GATE_ARGS_SNAPSHOT == 0, "the snapshot's instance count is not at args[1]");

    let render = read("src/render.rs");
    assert!(render.contains("[3u32, 1, 0, 0]"), "the always-drawn arguments do not draw");
    let pass = render.split("fn underwater_pass(").nth(1).expect("the pass");
    let pass = &pass[..pass.find("\n}\n").expect("end of the pass")];
    assert_eq!(pass.matches("post_process_write()").count(), 1, "the pass swaps the target outside the replace path");
    assert!(pass.contains("} else {\n        // The blend path.") && pass.contains("target.get_color_attachment()"), "no blend fallback");
    let prepare = render.split("fn prepare_underwater(").nth(1).expect("prepare");
    assert!(prepare.contains("samples == 1 && uniform.line.x != crate::LINE_WHOLE && camera.viewport.is_none()"), "the replace path is not single-sample split views only");
}

/// U4a: a split camera's uniform carries the waterline: the grid over the ocean (waves), a flat line
/// at the surface (eye + depth below it) over another body, none fully under; the grid's size is
/// `sf_water::waterline::grid_dims` of the setting at the view's aspect, with its texel steps.
#[test]
#[allow(clippy::float_cmp)] // exact: copies and reciprocals of small integers
fn split_camera_uniform_carries_the_waterline() {
    use crate::{UnderwaterUniform, WaterLook, WaterMedium, WaterMediumSettings, LINE_FLAT, LINE_GRID, LINE_WHOLE};
    use bevy_math::Vec3;
    use sf_water::waterline::Drive;
    use sf_water::WaterKind;
    let settings = WaterMediumSettings::default();
    let uniform = |state, kind, depth| {
        let mut m = WaterMedium { drive: state, ..WaterMedium::default() };
        m.medium.kind = kind;
        m.medium.depth = depth;
        UnderwaterUniform::new(&m, &WaterLook::default(), Vec3::ONE, Vec3::ZERO, &settings, 2.0)
    };
    let ocean = uniform(Drive::Waterline, Some(WaterKind::Ocean), -0.02);
    assert_eq!(ocean.line.x, LINE_GRID);
    assert!(ocean.uses_grid());
    assert_eq!(ocean.line.z, 3.0, "iterations");
    assert_eq!(ocean.line.w, 64.0, "grid");
    let lake = uniform(Drive::Waterline, Some(WaterKind::Lake), 0.25);
    assert_eq!(lake.line.x, LINE_FLAT);
    assert_eq!(lake.line.y, 2.25, "the lake's level = eye + depth below the surface");
    assert!(!lake.uses_grid());
    let under = uniform(Drive::Deep, Some(WaterKind::Ocean), 3.0);
    assert_eq!(under.line.x, LINE_WHOLE);
    assert!(!under.uses_grid());
    let (sized, dims) = ocean.with_grid(2.0);
    assert_eq!(dims, sf_water::waterline::grid_dims(64, 2.0));
    assert_eq!(dims, (64, 32));
    assert_eq!(sized.grid.x, 64.0);
    assert_eq!(sized.grid.y, 32.0);
    assert_eq!(sized.grid.z, 1.0 / 63.0);
    assert_eq!(sized.grid.w, 1.0 / 31.0);
}

/// U4c: the meniscus. The shader's `meniscus_weight` and `refract_offset` are the twins of
/// `sf_water::waterline`'s; the film is mixed over the result on both paths (as a blend on the
/// blend path: in-scatter mixed toward the film, transmittance scaled by 1 - w), the refraction only
/// on the replace path, read filtered from the live colour away from the line; the uniform carries
/// the settings and the water quality tier zeroes the refraction below High.
#[test]
#[allow(clippy::float_cmp)] // exact: copies of the settings
fn meniscus_film_and_refraction_match_their_rust_side() {
    use crate::{UnderwaterUniform, WaterLook, WaterMedium, WaterMediumSettings, WaterQuality};
    use bevy_math::Vec3;
    use bevy_render::render_resource::{BindingType, TextureSampleType};
    use sf_water::waterline::Drive;
    use sf_water::WaterKind;
    let read = |path: &str| std::fs::read_to_string(PathBuf::from(CRATE).join(path)).expect("source").replace("\r\n", "\n");
    let post = read("src/shaders/water_underwater.wesl");
    let body = |name: &str| {
        let b = post.split(&format!("fn {name}(")).nth(1).unwrap_or_else(|| panic!("no {name} twin"));
        b[..b.find("\n}\n").expect("end")].to_string()
    };
    let weight = body("meniscus_weight");
    assert!(weight.contains("if w <= 0.0 {") && weight.contains("return (1.0 - smoothstep(0.0, w, abs(d_px))) * strength;"), "not sf_water::meniscus_weight");
    let offset = body("refract_offset");
    assert!(offset.contains("if !(d_px > 0.0 && d_px < band) {") && offset.contains("let k = 1.0 - d_px / band;") && offset.contains("return px * k * k;"), "not sf_water::refract_offset");
    let fog = body("fog");
    assert!(fog.contains("out.film_w = meniscus_weight(d_px, medium.meniscus.x, medium.meniscus.y);"), "the film is not weighted from the line");
    assert!(fog.contains("mix(vec3(1.0), albedo, medium.meniscus.z)") && fog.contains("(medium.ambient.rgb + medium.sun.rgb) * view.exposure"), "the film is not the light at the surface, tinted");
    assert!(fog.contains("out.refract = grad / grad_len * refract_offset(d_px, medium.refract.y, medium.refract.x);"), "the refraction does not move away from the line");
    let blend = body("underwater");
    assert!(blend.contains("let inscatter = mix(fog_in, f.film, f.film_w);") && blend.contains("let transmittance = fog_t * (1.0 - f.film_w);"), "the blend path has no film");
    assert!(!blend.contains("f.refract"), "the blend path cannot read the source");
    let replace = body("underwater_replace");
    assert!(replace.contains("textureSampleLevel(live_colour, grid_sampler, uv, 0.0)") && replace.contains("(in.position.xy + f.refract) / view.viewport.zw"), "no refracted read");
    assert!(replace.contains("return vec4(mix(c, f.film, f.film_w), live.a);"), "the replace path has no film");
    let layout = crate::render::underwater_replace_layout();
    assert!(matches!(layout.entries[5].ty, BindingType::Texture { sample_type: TextureSampleType::Float { filterable: true }, .. }), "the live colour is not filterable");

    let settings = WaterMediumSettings { soft: false, meniscus_px: 4.0, film_strength: 0.6, film_tint: 0.2, refract_px: 1.5, refract_band_px: 10.0, ..WaterMediumSettings::default() };
    let mut m = WaterMedium { drive: Drive::Waterline, ..WaterMedium::default() };
    m.medium.kind = Some(WaterKind::Ocean);
    let u = UnderwaterUniform::new(&m, &WaterLook::default(), Vec3::ONE, Vec3::ZERO, &settings, 2.0);
    assert_eq!((u.meniscus.x, u.meniscus.y, u.meniscus.z), (4.0, 0.6, 0.2));
    assert_eq!((u.refract.x, u.refract.y), (1.5, 10.0));
    for (q, on) in [(WaterQuality::Low, false), (WaterQuality::Medium, false), (WaterQuality::High, true), (WaterQuality::Ultra, true)] {
        let g = u.with_quality(q);
        assert_eq!(g.refract.x, if on { 1.5 } else { 0.0 }, "{q:?}");
        assert_eq!((g.refract.y, g.meniscus), (10.0, u.meniscus), "{q:?} keeps the film");
    }
    // U4e: with the soft line on, the film and its refraction are off.
    let soft = UnderwaterUniform::new(&m, &WaterLook::default(), Vec3::ONE, Vec3::ZERO, &WaterMediumSettings { soft: true, ..settings }, 2.0);
    assert_eq!((soft.meniscus.x, soft.refract.x), (0.0, 0.0));
    let d = WaterMediumSettings::default();
    assert_eq!((d.meniscus_px, d.film_strength, d.film_tint, d.refract_px, d.refract_band_px), (3.0, 0.5, 0.3, 2.0, 8.0));
}

/// U2: the surface seen from below. The water draw links with and without an environment map
/// (the air along the refracted ray reads the probe only with one); the branch runs on back faces
/// over an eye under them with `water.below` on, mixes the medium's radiance by `snell`'s `R` and
/// returns before the SSPR and the front composition; `snell` and the medium term are the twins of
/// `sf_water::underwater` (same constants, same formula lines).
#[test]
#[allow(clippy::float_cmp)] // exact: the WGSL literal must parse to the very constant
fn surface_from_below_matches_its_rust_side() {
    let with_env = compile("sf_water_bevy::shaders::water_material", &["ENVIRONMENT_MAP"]).expect("compiles");
    let without = compile("sf_water_bevy::shaders::water_material", &[]).expect("compiles");
    assert!(with_env.contains("compute_radiances") && !without.contains("compute_radiances"), "the probe along t only with an environment map");
    let src = std::fs::read_to_string(format!("{CRATE}/src/shaders/water_material.wesl")).expect("material source");
    let start = src.find("if !is_front && water.below.w > 0.5 && camera.y < in.world_position.y {").expect("the below branch, gated on the switch and the eye");
    let end = start + src[start..].find("return vec4(below, 1.0);").expect("the branch returns its radiance");
    let branch = &src[start..end];
    for line in [
        "let sn = snell(dot(N, V));",
        "if valid && path < 1e5 {",
        "air = behind;",
        "environment_along(in.world_position.xyz, refract(-V, N, WATER_IOR), pbr.material.perceptual_roughness, in.position) * view.exposure",
        "let medium = medium_at_infinity(look.absorption, look.scattering, water.below.rgb) * view.exposure;",
        "var below = sn.x * medium + (1.0 - sn.x) * air;",
    ] {
        assert!(branch.contains(line), "below branch lacks `{line}`");
    }
    assert!(!branch.contains("sspr_sample"), "no SSPR from below");
    assert!(end < src.find("var color = apply_pbr_lighting(pbr).rgb;").expect("front path"), "the branch returns before the front composition");

    let common = std::fs::read_to_string(format!("{CRATE}/src/shaders/water_common.wesl")).expect("common source");
    let value = |name: &str| -> f32 {
        let line = common.lines().find(|l| l.starts_with(&format!("const {name}: f32 = "))).unwrap_or_else(|| panic!("const {name}"));
        line.split('=').nth(1).unwrap().trim().trim_end_matches(';').parse().expect("a number")
    };
    assert_eq!(value("WATER_IOR"), sf_water::underwater::WATER_IOR);
    assert_eq!(value("MEDIUM_MIN_EXTINCTION"), sf_water::underwater::MIN_EXTINCTION);
    let rust = std::fs::read_to_string(format!("{CRATE}/../sf_water/src/underwater.rs")).expect("sf_water source");
    for line in [
        "let sin_t2 = n * n * (1.0 - cos_i * cos_i);",
        "if sin_t2 >= 1.0 {",
        "let rs = (n * cos_i - cos_t) / (n * cos_i + cos_t);",
        "let rp = (n * cos_t - cos_i) / (n * cos_t + cos_i);",
    ] {
        assert!(common.contains(line) && rust.contains(line), "snell twins differ at `{line}`");
    }
    assert!(common.contains("return max(scattering, vec3(0.0)) / sigma_t * light;"), "medium at infinity = albedo x light");
    // The CPU reference at infinity, depth 0: albedo x (ambient + sun).
    let optics = sf_water::underwater::UnderwaterOptics::from_optics(&sf_water::WaterOptics::default(), 1.0);
    let light = sf_water::underwater::UnderwaterLight { sun: bevy_math::Vec3::splat(2.0), ambient: bevy_math::Vec3::splat(0.5) };
    let far = sf_water::underwater::underwater_colour(bevy_math::Vec3::ONE, f32::INFINITY, 0.0, &optics, light);
    assert!((far - optics.albedo() * 2.5).abs().max_element() < 1e-6, "{far:?}");
}

/// W-LENS2: the lens pass matches its Rust layout binding by binding, reads `Lens` and `Underwater`
/// at the sizes of their Rust mirrors, has the `lens` fragment entry, masks by the post's
/// `signed_height` twin, and runs after TAA / DLSS and before bloom, GPU-timed as `water_lens`.
#[test]
fn lens_pass_matches_its_rust_side() {
    use bevy_render::render_resource::ShaderType;
    assert_group_matches("sf_water_bevy::shaders::water_lens", &[], &crate::lens::lens_layout());
    let wgsl = compile("sf_water_bevy::shaders::water_lens", &[]).expect("compiles");
    let module = naga::front::wgsl::parse_str(&wgsl).expect("parses");
    assert!(module.entry_points.iter().any(|e| e.name == "lens" && e.stage == naga::ShaderStage::Fragment), "entry point lens");
    let span_of = |member: &str| {
        module.types.iter().find_map(|(_, ty)| match &ty.inner {
            naga::TypeInner::Struct { members, span } if members.iter().any(|m| m.name.as_deref() == Some(member)) => Some(u64::from(*span)),
            _ => None,
        })
    };
    assert_eq!(span_of("motion"), Some(crate::LensUniform::min_size().get()), "Lens layout");
    assert_eq!(span_of("grid"), Some(crate::UnderwaterUniform::min_size().get()), "Underwater layout");

    let read = |path: &str| std::fs::read_to_string(PathBuf::from(CRATE).join(path)).expect("source").replace("\r\n", "\n");
    let body = |src: &str, name: &str| {
        let f = src.split(&format!("fn {name}(")).nth(1).unwrap_or_else(|| panic!("defines {name}")).to_string();
        f[..f.find("\n}\n").expect("end")].to_string()
    };
    let lens = read("src/shaders/water_lens.wesl");
    let post = read("src/shaders/water_underwater.wesl");
    for line in ["let tc = (uv * (medium.grid.xy - 1.0) + 0.5) / medium.grid.xy;", "return near_point(uv).y - medium.line.y;"] {
        assert!(body(&lens, "signed_height").contains(line) && body(&post, "signed_height").contains(line), "signed_height twin: {line}");
    }
    assert_eq!(body(&lens, "near_point"), body(&post, "near_point"), "near_point twin");
    assert!(lens.contains("let s = signed_height(in.uv);") && lens.contains("drops.motion.y > 0.5 && s <= 0.0"), "masked to s > 0 on a split view");
    // U4e: the soft line's maths are the twins of `sf_water::waterline`'s.
    for (name, line) in [
        ("soft_wet", "return saturate(0.5 - d_px / (2.0 * SOFT_REACH * band_px));"),
        ("soft_mix", "return smoothstep(0.014, 0.47, 1.0 - abs(2.0 * wet - 1.0));"),
        ("soft_shade", "smoothstep(0.2, 0.64, wet) * (1.0 - smoothstep(0.64, 0.98, wet)), smoothstep(0.025, 0.245, wet) * (1.0 - smoothstep(0.245, 0.535, wet))"),
    ] {
        assert!(body(&lens, name).contains(line), "not sf_water::waterline::{name}");
    }
    assert!(lens.contains(&format!("const SOFT_MIN_PX: f32 = {};", sf_water::waterline::SOFT_MIN_PX)) && lens.contains(&format!("const SOFT_REACH: f32 = {};", sf_water::waterline::SOFT_REACH)));
    let rust = read("src/lens.rs");
    assert!(rust.contains("lens_pass.after(Core3dSystems::EarlyPostProcess).before(Core3dSystems::PostProcess)"), "after TAA / DLSS, before bloom");
    assert!(rust.contains("pass_span(&mut pass, \"water_lens\")"), "GPU-timed");
    assert!(rust.contains("target.post_process_write()"), "reads the frame, writes the other target");
}

/// U5b1: the caustics raster and resolve match their Rust layouts binding by binding, read
/// `Caustics` at the size of its Rust mirror, have their entry points, land with the twin's maths
/// (`sf_water::caustics::landing`, the material's normal, the anchored run), and run after the FFT,
/// before the main pass, cull none, additive, GPU-timed as `water_caustics`.
#[test]
fn caustics_pass_matches_its_rust_side() {
    use bevy_render::render_resource::ShaderType;
    assert_group_matches("sf_water_bevy::shaders::water_caustics", &[], &crate::caustics::raster_layout());
    assert_group_matches("sf_water_bevy::shaders::water_caustics", &["RESOLVE"], &crate::caustics::resolve_layout());
    // Land once: the landing pass binds the raster's group, the land-once raster adds the target.
    assert_group_matches("sf_water_bevy::shaders::water_caustics", &["LANDING"], &crate::caustics::raster_layout());
    assert_group_matches("sf_water_bevy::shaders::water_caustics", &["LAND_ONCE"], &crate::caustics::raster_landed_layout());
    let raster = &[("raster_vertex", naga::ShaderStage::Vertex), ("raster_fragment", naga::ShaderStage::Fragment)][..];
    for (defs, entries) in [
        (&[][..], raster),
        (&["RESOLVE"][..], &[("resolve", naga::ShaderStage::Fragment)][..]),
        (&["LANDING"][..], &[("landing", naga::ShaderStage::Fragment)][..]),
        (&["LAND_ONCE"][..], raster),
    ] {
        let wgsl = compile("sf_water_bevy::shaders::water_caustics", defs).expect("compiles");
        let module = naga::front::wgsl::parse_str(&wgsl).expect("parses");
        for (name, stage) in entries {
            assert!(module.entry_points.iter().any(|e| e.name == *name && e.stage == *stage), "entry point {name} {defs:?}");
        }
        let span = module.types.iter().find_map(|(_, ty)| match &ty.inner {
            naga::TypeInner::Struct { members, span } if members.iter().any(|m| m.name.as_deref() == Some("depths")) => Some(u64::from(*span)),
            _ => None,
        });
        assert_eq!(span, Some(crate::CausticsUniform::min_size().get()), "Caustics layout {defs:?}");
    }

    let read = |path: &str| std::fs::read_to_string(PathBuf::from(CRATE).join(path)).expect("source").replace("\r\n", "\n");
    let shader = read("src/shaders/water_caustics.wesl");
    for line in [
        // The material's normal (twin `normal_from_slopes`).
        "normalize(vec3(-s.x / max(1.0 + s.z, 0.2), 1.0, -s.y / max(1.0 + s.w, 0.2)))",
        // The anchored landing (twin `landing`).
        "let run = t.xz * ((z + d.y) / max(-t.y, caustics.flat.w)) - t0.xz * (z / max(-t0.y, caustics.flat.w));",
        "return vec2<f32>(f32(i), f32(j)) * caustics.tile.y + d.xz + run;",
        // Land once (twin `landing_parts`): the same landing, split at the plane depth.
        "let s = t.xz / max(-t.y, caustics.flat.w);",
        "let f = t0.xz / max(-t0.y, caustics.flat.w);",
        "return vec4(d.xz + s * d.y, s - f);",
        "return vec2<f32>(f32(i), f32(j)) * caustics.tile.y + parts.xy + z * parts.zw;",
        // The twin's two triangles per cell: (i,j)(i+1,j)(i+1,j+1) and (i,j)(i+1,j+1)(i,j+1).
        "let ob = select(vec2(1u, 1u), vec2(1u, 0u), first);",
        "let oc = select(vec2(0u, 1u), vec2(1u, 1u), first);",
        // Wallace's ratio, clamped.
        "out.ratio = min(caustics.tile.z / max(abs(area), 1e-12), caustics.tile.w);",
        // The fold: the margin target's aliases modulo N, clamped.
        "let q = p + vec2(a, b) * n;",
        "return vec4(min(folded(texel), caustics.tile.w), 0.0, 0.0, 1.0);",
        // The sun disc (twin `soften`, `disc_weight`): the same rings, weights and wrap.
        "let rings = i32(ceil(radius + 0.5)) - 1;",
        "let w = clamp(radius + 0.5 - length(vec2(f32(a), f32(b))), 0.0, 1.0);",
        "sum += w * folded((texel + vec2(a, b) + vec2(n)) % vec2(n));",
        "return vec4(min(sum / total, caustics.tile.w), 0.0, 0.0, 1.0);",
    ] {
        assert!(shader.contains(line), "water_caustics.wesl: {line}");
    }
    let rust = read("src/caustics.rs");
    for line in [
        "caustics_pass.after(crate::render::fft_pass).before(Core3dSystems::MainPass)",
        "time_span(ctx.command_encoder(), \"water_caustics\")",
        "cull_mode: None",
        "BlendComponent { src_factor: BlendFactor::One, dst_factor: BlendFactor::One, operation: BlendOperation::Add }",
        "if !guard.claim(frame.tick)",
        "if !state.fft_run",
        // Both arms of `water.caustics.land_once` are compiled at startup.
        "cache.queue_render_pipeline(p.raster_descriptor(false))",
        "cache.queue_render_pipeline(p.raster_descriptor(true))",
        "cache.queue_render_pipeline(p.landing_descriptor())",
        "planes: frame.planes_drawn(fresh)",
    ] {
        assert!(rust.contains(line), "caustics.rs: {line}");
    }
}

/// U5c: the water draw applies the caustics from above. The material binds the array at 114 (a
/// `texture_2d_array`) and its sampler at 115, as `WaterExt` declares; the WGSL lookup is the twin
/// of `sf_water::caustics` line by line (`lookup_uv`, `PlaneMix::at` / `apply`, `fade`,
/// `view_fade`, the hard step where the edges meet); the apply multiplies the refracted scene on the
/// front face only, by `max(0, 1 + k (c − 1))` with the CSM at the receiver's own view z, on the key
/// light found by direction; the raster draws the finest cascade (the last layer, not `fft.count`).
#[test]
fn caustics_apply_from_above_matches_its_rust_side() {
    let wgsl = compile("sf_water_bevy::shaders::water_material", &[]).expect("compiles");
    let module = naga::front::wgsl::parse_str(&wgsl).expect("parses");
    let global = |binding: u32| {
        module.global_variables.iter().find_map(|(_, g)| (g.binding.as_ref().is_some_and(|b| b.group == 3 && b.binding == binding)).then(|| module.types[g.ty].inner.clone()))
    };
    assert!(matches!(global(114), Some(naga::TypeInner::Image { dim: naga::ImageDimension::D2, arrayed: true, .. })), "caustics array at 114");
    assert!(matches!(global(115), Some(naga::TypeInner::Sampler { comparison: false })), "its sampler at 115");

    let read = |path: &str| std::fs::read_to_string(PathBuf::from(CRATE).join(path)).expect("source").replace("\r\n", "\n");
    let common = read("src/shaders/water_common.wesl");
    for line in [
        // `lookup_uv`.
        "let sun_offset = t0.xz * (d / max(-t0.y, CAUSTICS_MIN_DESCENT));",
        "let swell = grad_long * (d * (1.0 - 1.0 / WATER_IOR));",
        "return fract((xz + phase - sun_offset - swell) / size);",
        // `PlaneMix::at`: linear above the first plane, the last alone past it, log between two.
        "return vec3(-1.0, 0.0, clamp(d / first, 0.0, 1.0));",
        "return vec3(f32(last), f32(last), 1.0);",
        "return vec3(f32(hi - 1u), f32(hi), log(d / a) / log(b / a));",
        // `PlaneMix::apply` (1 stands in for the surface), minus 1.
        "return a + (b - a) * pm.z - 1.0;",
        // `MipBlend` (the one-plane mode): weight from the blend depth, mip (1 − w)·max_lod, pattern × w.
        "let w = saturate(d / mip.x);",
        "return w * (textureSampleLevel(tex, s, uv, 0, (1.0 - w) * mip.y).r - 1.0);",
        // `fade`, `view_fade` and the twin's `smoothstep`.
        "return caustics_step(0.0, f.x, d) * (1.0 - caustics_step(f.y, f.z, d));",
        "return 1.0 - caustics_step(f.x, f.y, distance);",
        "if e1 <= e0 {\n        return step(e0, x);",
        "const CAUSTICS_MIN_DESCENT: f32 = 1e-4;",
    ] {
        assert!(common.contains(line), "water_common.wesl: {line}");
    }
    assert_eq!(sf_water::caustics::MIN_DESCENT.to_bits(), 1e-4_f32.to_bits(), "CAUSTICS_MIN_DESCENT mirrors the twin");
    let material = read("src/shaders/water_material.wesl");
    for line in [
        "if is_front {\n                behind *= caustics_from_above(r, in.world_position.y, camera, look.caustics, s_long, rpx);",
        "let k0 = water.caustics.x * look_caustics * water.waves.y;",
        "let d = surface_y - r.y;",
        "let view_z = (view.view_from_world * vec4(r, 1.0)).z;",
        "v = fetch_directional_shadow(li, vec4(r, 1.0), vec3(0.0, 1.0, 0.0), view_z, frag);",
        "let c = dot(lights.directional_lights[i].direction_to_light.xyz, to_light);",
        "let f = u32(water.misc.x) - 1u;",
        "return max(0.0, 1.0 + k * c);",
        "s_long += select(vec2(0.0), tap.xy, c + 1u < n_cascades);",
        "return Look(a.xyz, b.xyz, a.w, b.w, c.x, c.y, c.z);",
    ] {
        assert!(material.contains(line), "water_material.wesl: {line}");
    }
    let rust = read("src/material.rs");
    assert!(rust.contains("#[texture(114, dimension = \"2d_array\")]\n    #[sampler(115)]\n    pub caustics: Handle<Image>,"), "material.rs: the binding");
    let pass = read("src/caustics.rs");
    assert!(pass.contains("let layer = state.layers - 1;"), "caustics.rs: the finest cascade");
    let snapshot = read("src/shaders/water_snapshot.wesl");
    assert!(snapshot.contains("before the sky, clouds and fog"), "the snapshot header says when it is taken");
}

/// U5d: the caustics from below. Under `CAUSTICS` the post's group 1 matches `below_layout` binding
/// by binding on every path (blend with and without MSAA, replace) while group 0 stays the post's;
/// without it the post binds no group 1. Its `UnderwaterCaustics` struct keeps the size of
/// `UnderwaterCausticsUniform`; the factor multiplies the scene's share on both paths and reads the
/// same caustics lookup as the draw from above (`caustics_at`), the CSM through `water_light.wesl`.
#[test]
fn caustics_from_below_matches_its_rust_side() {
    use bevy_render::render_resource::ShaderType;
    let post = "sf_water_bevy::shaders::water_underwater";
    let below = crate::caustics_below::below_layout();
    assert_group_n_matches(post, &["CAUSTICS"], 1, &below);
    assert_group_n_matches(post, &["CAUSTICS", "MULTISAMPLED"], 1, &below);
    assert_group_n_matches(post, &["CAUSTICS", "REPLACE"], 1, &below);
    assert_group_matches(post, &["CAUSTICS"], &crate::render::underwater_layout(false));
    assert_group_matches(post, &["CAUSTICS", "MULTISAMPLED"], &crate::render::underwater_layout(true));
    assert_group_matches(post, &["CAUSTICS", "REPLACE"], &crate::render::underwater_replace_layout());
    let plain = compile(post, &[]).expect("compiles");
    let parsed = naga::front::wgsl::parse_str(&plain).expect("parses");
    assert!(parsed.global_variables.iter().all(|(_, g)| g.binding.as_ref().is_none_or(|b| b.group == 0)), "the post binds group 1 without CAUSTICS");

    let wgsl = compile(post, &["CAUSTICS"]).expect("compiles");
    let module = naga::front::wgsl::parse_str(&wgsl).expect("parses");
    let span = module.types.iter().find_map(|(_, ty)| match &ty.inner {
        naga::TypeInner::Struct { members, span } if members.iter().any(|m| m.name.as_deref() == Some("cookie_from_world")) => Some(u64::from(*span)),
        _ => None,
    });
    assert_eq!(span, Some(crate::UnderwaterCausticsUniform::min_size().get()), "UnderwaterCaustics layout");

    let src = std::fs::read_to_string(PathBuf::from(CRATE).join("src/shaders/water_underwater.wesl")).expect("source").replace("\r\n", "\n");
    for line in [
        "let fog_t = mix(vec3(1.0), f.transmittance * caustics_factor(in, f), f.under);",
        "let fogged = base * f.transmittance * caustics_factor(in, f) + f.inscatter;",
        "return max(0.0, 1.0 + k * c);",
        "if bed_args[1] == 0u || depth > textureLoad(bed_depth, px, 0).r {",
    ] {
        assert!(src.contains(line), "water_underwater.wesl: {line}");
    }
    assert!(src.contains("caustics_at(caustics_array, caustics_sampler, r.xz, d,"), "the post's lookup is not the shared `caustics_at`");
    let render = std::fs::read_to_string(PathBuf::from(CRATE).join("src/render.rs")).expect("source");
    let pass = render.split("fn underwater_pass(").nth(1).expect("the pass");
    assert!(pass.contains("pass.set_bind_group(1, caustics, &[*lights_offset]);"), "the pass does not bind group 1");
}

/// U5d: the post's caustics uniform from the camera's body and the key light's texture: the body's
/// look × chop, its rest level and swell; no texture = off with an identity matrix; a texture =
/// on, its tiling, and the inverse of the light's transform (Bevy's `local_from_world`). It applies
/// only with a body look, a direct share and planes drawn.
#[test]
fn caustics_below_uniform_follows_its_body() {
    use bevy_math::{Mat4, Quat, Vec3, Vec4};
    use crate::{CausticsBody, UnderwaterCaustics};
    let body = CausticsBody { caustics: 0.8, level: 12.0, swell: 0.5, chop: 0.25 };
    let plain = UnderwaterCaustics::new(body, None);
    assert_eq!(plain.uniform.body, Vec4::new(0.2, 12.0, 0.5, 0.0));
    assert_eq!(plain.uniform.cookie, Vec4::ZERO);
    assert_eq!(plain.uniform.cookie_from_world, Mat4::IDENTITY);
    assert_eq!(plain.cookie, None);

    let transform = bevy_transform::components::GlobalTransform::from(bevy_transform::components::Transform::from_translation(Vec3::new(3.0, 50.0, -2.0)).with_rotation(Quat::from_rotation_x(-1.0)));
    let texture = bevy_light::DirectionalLightTexture { image: bevy_asset::Handle::default(), tiled: true };
    let lit = UnderwaterCaustics::new(body, Some((&texture, &transform)));
    assert_eq!(lit.uniform.cookie, Vec4::new(1.0, 1.0, 0.0, 0.0));
    let p = Vec3::new(7.0, -4.0, 9.0);
    let back = lit.uniform.cookie_from_world.transform_point3(transform.transform_point(p));
    assert!(back.distance(p) < 1e-4, "cookie_from_world is not the light's inverse: {back}");
    assert_eq!(lit.cookie, Some(texture.image.id()));
    let negative = UnderwaterCaustics::new(CausticsBody { caustics: -1.0, swell: -1.0, ..body }, None);
    assert_eq!((negative.uniform.body.x, negative.uniform.body.z), (0.0, 0.0), "negative scales clamp at 0");

    let mut params = crate::WaterParams::default();
    assert!(!plain.applies(&params), "no planes drawn");
    params.caustics = Vec4::new(0.9, 1.0, 4.0, 0.0);
    assert!(plain.applies(&params));
    assert!(!negative.applies(&params), "a body with no caustics");
    params.caustics.x = 0.0;
    assert!(!plain.applies(&params), "no direct share (night, overcast, switch off)");
}

/// U6b1: the shafts' inject and integrate match their Rust layouts binding by binding and read the
/// `Shafts` struct at the size of its Rust mirror; the inject runs on `INJECT_GROUP`-square groups
/// (the 14² tile + apron the dispatch counts), the slice maps and the phase are the twins of
/// `sf_atmos::froxel` / `sf_water::shafts`, the integrate is Hillaire's step per channel; the pass
/// runs only on a view with the bindings the prepare makes from the post's uniform (never `Above`),
/// before the post, GPU-timed as `water_shafts`.
#[test]
fn shafts_pass_matches_its_rust_side() {
    use bevy_render::render_resource::ShaderType;
    let read = |path: &str| std::fs::read_to_string(PathBuf::from(CRATE).join(path)).expect("source").replace("\r\n", "\n");
    assert_group_matches("sf_water_bevy::shaders::water_shafts", &[], &crate::shafts::inject_layout());
    assert_group_matches("sf_water_bevy::shaders::water_shafts", &["INTEGRATE"], &crate::shafts::integrate_layout());
    for (defs, entry) in [(&[][..], "inject"), (&["INTEGRATE"][..], "integrate")] {
        let wgsl = compile("sf_water_bevy::shaders::water_shafts", defs).expect("compiles");
        let module = naga::front::wgsl::parse_str(&wgsl).expect("parses");
        assert!(module.entry_points.iter().any(|e| e.name == entry), "entry point {entry}");
        let span = module.types.iter().find_map(|(_, ty)| match &ty.inner {
            naga::TypeInner::Struct { members, span } if members.iter().any(|m| m.name.as_deref() == Some("caustics_k")) => Some(u64::from(*span)),
            _ => None,
        });
        assert_eq!(span, Some(crate::ShaftsUniform::min_size().get()), "Shafts layout ({entry})");
    }
    let src = read("src/shaders/water_shafts.wesl");
    assert!(src.contains(&format!("const GROUP: u32 = {}u;", sf_water::shafts::INJECT_GROUP)) && src.contains("@compute @workgroup_size(16, 16, 1)"), "the inject's group is not INJECT_GROUP");
    for line in [
        "return shafts.near * pow(shafts.far / shafts.near, z);",
        "return clamp(log(d / shafts.near) / log(shafts.far / shafts.near), 0.0, 1.0);",
        "let denom = max(1.0 + g2 - 2.0 * g * cos_theta, 1e-6);",
        "return (1.0 - g2) / (denom * sqrt(denom));",
        "if p.y > shafts.level + shafts.band {",
        "if p.y < shafts.level - shafts.band {",
        "let light = shafts.e_key * phase_n(shafts.g, -dot(rd, shafts.t0)) * exp(-shafts.kd * z) * (v * caustics_m(p, z, t));",
        "light += t * source * (1.0 - tr) / sigma_t;",
        "value = mix(value, prev, shafts.history);",
    ] {
        assert!(src.contains(line), "water_shafts.wesl: {line}");
    }
    let rust = read("src/shafts.rs");
    assert!(rust.contains("&'static UnderwaterUniform,") && rust.contains("fn shafts_pass(view: ViewQuery<&ShaftsBindings>"), "the pass may run on a view the post does not draw");
    assert!(rust.contains("diagnostics.pass_span(&mut pass, \"water_shafts\")"), "not GPU-timed as water_shafts");
    assert!(read("src/render.rs").contains("shafts.before(underwater_pass)"), "the volume is not made before the post");
}

/// U6c: the shafts apply. Under `SHAFTS` the post's shafts group matches `shafts::post_layout`
/// binding by binding at group 1, or group 2 beside the caustics' group 1, on both paths, while
/// group 0 stays the post's; it reads the `Shafts` struct at the size of its Rust mirror. The slice
/// maps and the phase are the volume's (`water_shafts.wesl`), the in-scatter is
/// `sf_water::shafts::post_inscatter` (analytic `sun − e_key`, `L_vol` with slice 0's linear ramp,
/// `L_rest` past far below the level); the pass binds the group after the caustics', and the body's
/// `phase_g` reaches the volume through the post's `params.z`.
#[test]
fn shafts_apply_matches_its_rust_side() {
    use bevy_render::render_resource::ShaderType;
    let read = |path: &str| std::fs::read_to_string(PathBuf::from(CRATE).join(path)).expect("source").replace("\r\n", "\n");
    let post = "sf_water_bevy::shaders::water_underwater";
    let layout = crate::shafts::post_layout();
    let below = crate::caustics_below::below_layout();
    assert_group_n_matches(post, &["SHAFTS"], 1, &layout);
    assert_group_n_matches(post, &["SHAFTS", "MULTISAMPLED"], 1, &layout);
    assert_group_n_matches(post, &["SHAFTS", "REPLACE"], 1, &layout);
    assert_group_n_matches(post, &["SHAFTS", "CAUSTICS"], 1, &below);
    assert_group_n_matches(post, &["SHAFTS", "CAUSTICS"], 2, &layout);
    assert_group_n_matches(post, &["SHAFTS", "CAUSTICS", "REPLACE"], 2, &layout);
    assert_group_matches(post, &["SHAFTS"], &crate::render::underwater_layout(false));
    assert_group_matches(post, &["SHAFTS", "REPLACE"], &crate::render::underwater_replace_layout());
    for defs in [&["SHAFTS"][..], &["SHAFTS", "CAUSTICS", "REPLACE"][..]] {
        let wgsl = compile(post, defs).expect("compiles");
        let module = naga::front::wgsl::parse_str(&wgsl).expect("parses");
        let span = module.types.iter().find_map(|(_, ty)| match &ty.inner {
            naga::TypeInner::Struct { members, span } if members.iter().any(|m| m.name.as_deref() == Some("caustics_k")) => Some(u64::from(*span)),
            _ => None,
        });
        assert_eq!(span, Some(crate::ShaftsUniform::min_size().get()), "Shafts layout in the post {defs:?}");
    }
    let plain = naga::front::wgsl::parse_str(&compile(post, &["CAUSTICS"]).expect("compiles")).expect("parses");
    assert!(plain.global_variables.iter().all(|(_, g)| g.binding.as_ref().is_none_or(|b| b.group <= 1)), "the post binds the shafts without SHAFTS");

    let src = read("src/shaders/water_underwater.wesl");
    let volume = read("src/shaders/water_shafts.wesl");
    for (twin, line) in [
        ("slice_distance", "return shafts.near * pow(shafts.far / shafts.near, z);"),
        ("slice_coord", "return clamp(log(d / shafts.near) / log(shafts.far / shafts.near), 0.0, 1.0);"),
        ("phase_n", "let denom = max(1.0 + g2 - 2.0 * g * cos_theta, 1e-6);"),
        ("phase_n", "return (1.0 - g2) / (denom * sqrt(denom));"),
    ] {
        assert!(volume.contains(line) && src.contains(line), "the post's {twin} is not the volume's: {line}");
    }
    for line in [
        "out.inscatter = shafts_inscatter(in.uv, d, albedo, sigma_t, falloff, transmittance);",
        "let rest_light = max(medium.ambient.rgb + medium.sun.rgb - shafts.e_key, vec3(0.0));",
        "return analytic + shafts_volume_at(uv, d) + shafts_rest(dir, d, albedo, sigma_t);",
        "return textureSampleLevel(shafts_volume, shafts_sampler, vec3(uv, 0.5 / n), 0.0).rgb * (max(d, 0.0) / d_1);",
        "let u = shafts_slice_coord(min(d, shafts.far)) * n;",
        "return textureSampleLevel(shafts_volume, shafts_sampler, vec3(uv, (u - 0.5) / n), 0.0).rgb;",
        "if d <= far || p_far.y > shafts.level {",
        "return albedo * shafts.e_key * phase * exp(-shafts.kd * z_far) * (exp(-sigma_t * far) - exp(-sigma_t * d)) * view.exposure;",
    ] {
        assert!(src.contains(line), "water_underwater.wesl: {line}");
    }
    let render = read("src/render.rs");
    let pass = render.split("fn underwater_pass(").nth(1).expect("the pass");
    assert!(pass.contains("pass.set_bind_group(1 + u32::from(bindings.caustics.is_some()), &s.post, &[]);"), "the pass does not bind the shafts after the caustics");
    assert!(read("src/medium.rs").contains("Vec4::new(depth, settings.kd_scale.max(0.0), look.phase_g, 0.0)"), "the body's phase_g is not in params.z");
    assert!(read("src/shafts.rs").contains("g: under.params.z,"), "the volume does not take the body's phase_g");
}

/// Every shader file is registered with the asset server (`embedded_asset!` or
/// `load_shader_library!`): a `load_embedded_asset!` of an unregistered file finds nothing in the game
/// ("Path not found", the pass never draws) while the source-reading tests above still pass
/// (2026-11-29: `water_caustics.wesl` was never registered, so caustics did not draw).
#[test]
fn every_shader_is_registered() {
    let dir = PathBuf::from(CRATE).join("src");
    let mut sources = String::new();
    for entry in std::fs::read_dir(&dir).expect("src") {
        let path = entry.expect("entry").path();
        if path.extension().is_some_and(|e| e == "rs") {
            sources.push_str(&std::fs::read_to_string(&path).expect("source"));
        }
    }
    for entry in std::fs::read_dir(dir.join("shaders")).expect("shaders") {
        let name = entry.expect("entry").file_name().into_string().expect("utf-8 name");
        let path = format!("\"shaders/{name}\")");
        let registered = sources.contains(&format!("embedded_asset!(app, {path}"))
            || sources.contains(&format!("load_shader_library!(app, {path}"));
        assert!(registered, "{name} is not registered with embedded_asset! or load_shader_library!");
    }
}

/// `water.velocity.depth_test`: the velocity redraw tests the view's depth in hardware, read-only
/// (no depth ops: the bind group samples the same texture), reverse Z with the bias toward the
/// camera, both arms queued at startup; the bias keeps every fragment the shader's own 2 % test
/// keeps (float depth bias = constant · 2^(e − 23), e the exponent of the primitive's largest depth,
/// taken here at the fragment's own depth: the smallest it can be).
#[test]
fn velocity_depth_test_is_a_superset_of_the_shader_test() {
    let read = |path: &str| std::fs::read_to_string(PathBuf::from(CRATE).join(path)).expect("source").replace("\r\n", "\n");
    let shader = read("src/shaders/water_velocity.wesl");
    assert!(shader.contains("let depth = in.clip_now.z / in.clip_now.w;"), "the shader's test reads the unbiased depth");
    assert!(shader.contains("if scene > depth * 1.02 + 1e-7 {"), "the shader's own test, which the bias is derived from");
    let rust = read("src/render.rs");
    for line in [
        "depth_compare: Some(CompareFunction::GreaterEqual),",
        "bias: DepthBiasState { constant: VELOCITY_DEPTH_BIAS, slope_scale: 1.0, clamp: 0.0 },",
        "Some(RenderPassDepthStencilAttachment { view, depth_ops: None, stencil_ops: None })",
        "ids.velocity.entry((s, z)).or_insert_with(|| cache.queue_render_pipeline(p.velocity_descriptor(s, z)));",
    ] {
        assert!(rust.contains(line), "render.rs: {line}");
    }
    let bias_at = |z: f32| {
        let e = z.log2().floor();
        f64::from(crate::render::VELOCITY_DEPTH_BIAS) * 2f64.powf(f64::from(e) - 23.0)
    };
    // From the near plane (z = 1) out to 42 km at a 0.1 m near plane (z = 2.4e-6).
    let mut z = 1.0_f32;
    while z > 2.4e-6 {
        let keep = 0.02 * f64::from(z) + 1e-7;
        assert!(bias_at(z) >= keep, "z {z}: bias {} under the shader's tolerance {keep}", bias_at(z));
        z *= 0.93;
    }
}

/// BG-279: where the SSPR hits, the water takes out the environment specular `apply_pbr_lighting` added,
/// sky visibility included (taking out more darkened the reflections under bridges), and its pipelines
/// read the sky visibility of their own surface (`REFRACTIVE_DEF`), not of the bed behind it.
#[test]
fn sspr_takes_out_the_sky_term_apply_added() {
    let src = include_str!("shaders/water_material.wesl");
    let env = src.split("fn environment_specular(").nth(1).unwrap().split("\n}\n").next().unwrap();
    assert!(env.contains("sky = surface_sky_visibility(pbr.frag_coord.xy, view.main_pass_viewport, view.clip_from_view[3][2] / pbr.frag_coord.z);"));
    assert!(env.contains(".specular * pbr.specular_occlusion * sky;"));
    let vendored = include_str!("../../../vendor/bevy_pbr/src/render/pbr_functions.wesl");
    assert!(vendored.contains("view_bindings::view.clip_from_view[3][2] / in.frag_coord.z,"), "the same view depth as apply_pbr_lighting");
    let material = include_str!("material.rs");
    assert!(material.contains("fragment.shader_defs.push(sf_render_order_bevy::REFRACTIVE_DEF.into());"));
}

/// FL-2 + RF-3: a river that carries its ribbon coordinates reads its own ripples (binding 116/117, the attribute
/// at `RIBBON_LOCATION`) with the maths of `sf_water::flow_normals`, behind the live switch; no other water links them.
#[test]
fn ribbon_path_reads_the_rivers_own_ripples() {
    use crate::material::{RIBBON_LOCATION, WATER_FLOW_DEF, WATER_MESH_DEF, WATER_RIBBON_DEF};
    let module = "sf_water_bevy::shaders::water_material";
    let river = compile(module, &[WATER_MESH_DEF, WATER_FLOW_DEF, WATER_RIBBON_DEF]).unwrap_or_else(|e| panic!("{e}"));
    let parsed = naga::front::wgsl::parse_str(&river).expect("parses");
    let bound: Vec<u32> = parsed.global_variables.iter().filter_map(|(_, g)| g.binding.as_ref().map(|b| b.binding)).filter(|b| (116..=117).contains(b)).collect();
    assert_eq!(bound.len(), 2, "the texture and its sampler: {bound:?}");
    for other in [&[][..], &[WATER_MESH_DEF][..], &[WATER_MESH_DEF, WATER_FLOW_DEF][..]] {
        let wgsl = compile(module, other).expect("compiles");
        assert!(!wgsl.contains("ripple_layer") && !wgsl.contains("water.flow4") && !wgsl.contains("water.flow5"), "{other:?} reads the river's ripples");
    }
    let src = std::fs::read_to_string(PathBuf::from(CRATE).join("src/shaders/water_material.wesl")).expect("source").replace("\r\n", "\n");
    assert!(src.contains(&format!("@location({RIBBON_LOCATION}) ribbon: vec2<f32>")), "the attribute's location is not RIBBON_LOCATION");
    // The twins' formulas.
    assert!(src.contains(&format!("exp(-abs(separation) / {})", sf_water::flow_normals::FLOW_CORRELATION)), "not the pattern's correlation");
    assert!(src.contains("inverseSqrt(max(wa * wa + wb * wb + 2.0 * wa * wb * rho, 0.25))"), "not flow_normals::gain");
    // The switch skips the sea's cascades, whitecaps included.
    let switch = src.find("if water.flow3.z > 0.5 {").expect("the switch");
    let skip = src.find("n_cascades = 0u;").expect("the sea's waves are skipped");
    let taps = src.find("for (var c = 0u; c < n_cascades; c++)").expect("the cascade loop");
    assert!(switch < skip && skip < taps);
}

/// A reflection that runs under the horizon bounces once more (the switch in `reflection.w`), on every water surface; the
/// local reflections replace what is then there, not the sky image's ground.
#[test]
fn the_second_bounce_reaches_every_water_surface() {
    use crate::material::{WATER_CURRENT_DEF, WATER_FLOW_DEF, WATER_MESH_DEF, WATER_RIBBON_DEF};
    for defs in [&[][..], &[WATER_MESH_DEF][..], &[WATER_MESH_DEF, WATER_FLOW_DEF, WATER_RIBBON_DEF][..], &[WATER_MESH_DEF, WATER_FLOW_DEF, WATER_CURRENT_DEF][..]] {
        let wgsl = compile("sf_water_bevy::shaders::water_material", defs).unwrap_or_else(|e| panic!("{defs:?}: {e}"));
        assert!(wgsl.contains("water.reflection.w"), "{defs:?}");
    }
    let src = std::fs::read_to_string(PathBuf::from(CRATE).join("src/shaders/water_material.wesl")).expect("source").replace("\r\n", "\n");
    assert!(src.contains("hit.a * view.exposure * sky"), "the local reflections take away what was added");
    // BG-314: that water has this place's depth and bed, not a bottomless sea's one colour.
    assert!(src.contains("(lit + transmittance * behind / view.exposure)") && src.contains("let lit = (1.0 - transmittance) * medium_at_infinity("));
}

/// `water.show`: every water surface has its diagnosis pipeline, its parts are the choices' (the water first, the largest
/// part after them, then the two normal views), and the shipped pipelines link none of it.
#[test]
fn the_parts_of_the_water_light_show_alone() {
    use crate::material::{WATER_CURRENT_DEF, WATER_FLOW_DEF, WATER_MESH_DEF, WATER_RIBBON_DEF, WATER_TERMS_DEF};
    let module = "sf_water_bevy::shaders::water_material";
    for defs in [&[][..], &[WATER_MESH_DEF][..], &[WATER_MESH_DEF, WATER_FLOW_DEF, WATER_RIBBON_DEF][..], &[WATER_MESH_DEF, WATER_FLOW_DEF, WATER_CURRENT_DEF][..]] {
        let plain = compile(module, defs).unwrap_or_else(|e| panic!("{defs:?}: {e}"));
        assert!(!plain.contains("show_terms") && !plain.contains("surf5.w"), "{defs:?} links the diagnosis");
        let shown = compile(module, &[defs, &[WATER_TERMS_DEF]].concat()).unwrap_or_else(|e| panic!("{defs:?}: {e}"));
        assert!(shown.contains("show_terms("), "{defs:?}");
        naga::front::wgsl::parse_str(&shown).expect("parses");
    }
    let src = std::fs::read_to_string(PathBuf::from(CRATE).join("src/shaders/water_material.wesl")).expect("source");
    let parts = crate::WaterShow::named("largest part").0 - 1;
    for (view, branch) in [("normals", "part == "), ("rings and wakes", "else if part == ")] {
        assert!(src.contains(&format!("{branch}{}u {{", crate::WaterShow::named(view).0)), "{view}");
    }
    assert!(src.contains(&format!("array<vec3<f32>, {parts}>(t.sky, t.down, t.local, t.glint, t.body, t.bed, t.foam)")));
    assert_eq!(crate::WaterShow::named("water"), crate::WaterShow::default());
    let mut params = crate::WaterParams::default();
    assert!(!crate::WaterKey::of(true, &params).terms);
    params.surf5.w = f32::from(crate::WaterShow::named("largest part").0);
    assert!(crate::WaterKey::of(true, &params).terms);
}

/// RF-6b: a network's mesh lays the same ripples along the current itself, with the twins' maths, and only there: a ribbon's
/// river (the Odai, the generated ones) links nothing of it.
#[test]
fn current_path_reads_the_ripples_along_the_current() {
    use crate::material::{WATER_CURRENT_DEF, WATER_FLOW_DEF, WATER_MESH_DEF, WATER_RIBBON_DEF, WATER_RIVERNESS_DEF};
    let module = "sf_water_bevy::shaders::water_material";
    let network = compile(module, &[WATER_MESH_DEF, WATER_FLOW_DEF, WATER_CURRENT_DEF]).unwrap_or_else(|e| panic!("{e}"));
    assert!(network.matches("heading_ripples(").count() >= 3 && !network.contains("ribbon"), "two directions, no ribbon");
    for other in [&[][..], &[WATER_MESH_DEF][..], &[WATER_MESH_DEF, WATER_FLOW_DEF, WATER_RIBBON_DEF][..], &[WATER_MESH_DEF, WATER_FLOW_DEF, WATER_RIVERNESS_DEF, WATER_RIBBON_DEF][..]] {
        let wgsl = compile(module, other).expect("compiles");
        assert!(!wgsl.contains("heading_ripples") && !wgsl.contains("water.flow6") && !wgsl.contains("own_long"), "{other:?} reads the network's ripples");
    }
    let src = std::fs::read_to_string(PathBuf::from(CRATE).join("src/shaders/water_material.wesl")).expect("source").replace("\r\n", "\n");
    for twin in ["fract(k * vec2(0.7548777, 0.5698403)) / water.flow4.x", "vec2(1.0 - b, b) / length(vec2(1.0 - b, b))", "smoothstep(0.0, water.flow6.y, current_speed)", "sqrt(max(1.0 - share * share, 0.0))"] {
        assert!(src.contains(twin), "not the twin's: {twin}");
    }
}

/// FO-3: `RayEngine`'s foam in `water_foam.wesl` is its Rust twin's (`sf_water::rayengine_foam`): the same constants, hash and lines;
/// the material and the falls take it behind `foam_look5.y`, and the picture cut's arm stays as it was.
#[test]
fn rayengine_foam_matches_its_twin() {
    use sf_water::rayengine_foam::{FOAM_MOST, PERIOD_M, WHITEWATER_EXTINCTION};
    let foam = include_str!("shaders/water_foam.wesl");
    let twin = include_str!("../../sf_water/src/rayengine_foam.rs");
    assert!(foam.contains(&format!("const RE_FOAM_MOST: f32 = {FOAM_MOST:.1};")));
    assert!(foam.contains(&format!("const RE_WHITEWATER_EXTINCTION: f32 = {WHITEWATER_EXTINCTION:.1};")));
    assert!(foam.contains(&format!("return max(floor({PERIOD_M:.1} / max(size, 0.01) + 0.5), 1.0);")));
    for (wesl, rust) in [
        ("const RE_SMALL: f32 = 0.37;", "const SMALL: f32 = 0.37;"),
        ("const RE_LACE: f32 = 3.0;", "const LACE: f32 = 3.0;"),
        ("(bitcast<u32>(c.x) * 1597334677u) ^ (bitcast<u32>(c.y) * 3812015801u)", "(c[0] as u32).wrapping_mul(1_597_334_677) ^ (c[1] as u32).wrapping_mul(3_812_015_801)"),
        ("h = (h ^ (h >> 16u)) * 2246822519u;", "h = (h ^ (h >> 16)).wrapping_mul(2_246_822_519);"),
        ("let g = h * 3266489917u;", "let g = h.wrapping_mul(3_266_489_917);"),
        ("return 1.0 - saturate((sqrt(second) - sqrt(nearest)) * 2.5);", "1.0 - sat((second.sqrt() - nearest.sqrt()) * 2.5)"),
        ("q = q * 2.0 + vec2(17.3, 5.1);", "q = [q[0] * 2.0 + 17.3, q[1] * 2.0 + 5.1];"),
        ("return saturate(value / 0.75);", "sat(value / 0.75)"),
        ("(p + vec2(31.7, -12.3))", "(p[0] + 31.7) * s, (p[1] - 12.3) * s"),
        ("+ vec2(19.1, 7.3), ns);", "+ 19.1, p[1] * ns / PERIOD_M + 7.3], ns);"),
        ("big = mix(big, 0.45, saturate(footprint / (0.15 * s) - 1.0));", "big = lerp(big, 0.45, sat(footprint / (0.15 * s) - 1.0));"),
        ("small = mix(small, 0.45, saturate(footprint / (0.05 * s) - 1.0));", "small = lerp(small, 0.45, sat(footprint / (0.05 * s) - 1.0));"),
        ("lace = mix(lace, 0.5, saturate(footprint / (0.4 * s) - 1.0));", "l = lerp(l, 0.5, sat(footprint / (0.4 * s) - 1.0));"),
        ("return saturate(0.5 * big + 0.3 * small + 0.35 * lace);", "sat(0.5 * big + 0.3 * small + 0.35 * l)"),
        ("return saturate((foam * 1.2 + detail - 1.0) * 4.0);", "sat((foam * 1.2 + detail - 1.0) * 4.0)"),
        ("let s = clamp(share, 0.0, 0.999);", "let s = share.clamp(0.0, 0.999);"),
        ("return height * over * over * (3.0 - 2.0 * over);", "height * over * over * (3.0 - 2.0 * over)"),
        ("if abs(det) < 1e-12 {", "if det.abs() < 1e-12 {"),
    ] {
        assert!(foam.contains(wesl), "wesl: {wesl}");
        assert!(twin.contains(rust), "twin: {rust}");
    }
    let material = include_str!("shaders/water_material.wesl");
    assert!(material.contains("let rayengine = textured && water.foam_look5.y > 0.5 && water.foam_look5.y < 1.5;"));
    assert!(material.contains("let re_roll = re_roll_slope(dpdx(re_thick), dpdy(re_thick), foam_dx, foam_dy);"));
    assert!(material.contains("foam_rough = water.foam_look6.w;") && material.contains("min(water.foam_look6.xyz * 1.15, vec3(0.95))"));
    // The cut's arm: its call and its colour unchanged.
    assert!(material.contains("let f = foam_look(water, foam_texture, ripples_sampler, in.lagrangian, foam_dx, foam_dy, carried, shares, copies, amount, foam_fresh, V);"));
    assert!(material.contains("} else if amount > 1e-3 {"));
    assert!(include_str!("shaders/water_fall.wesl").contains("if p.foam_look5.y > 0.5 && p.foam_look5.y < 1.5 {"));
    for defs in [&[][..], &["WATER_MESH", "WATER_FLOW"], &["WATER_MESH", "WATER_FLOW", "WATER_CURRENT", "WATER_FALL", "STANDARD_MATERIAL_DIFFUSE_TRANSMISSION"]] {
        compile("sf_water_bevy::shaders::water_material", defs).unwrap_or_else(|e| panic!("{e}"));
    }
}

/// M2: the level map's `compose_default` matches its Rust layout at every binding.
#[test]
fn the_level_map_pass_matches_its_rust_layout() {
    use bevy_render::render_resource::BindingType;
    let wgsl = compile("sf_water_bevy::shaders::water_level_map", &[]).expect("compiles");
    let parsed = naga::front::wgsl::parse_str(&wgsl).expect("parses");
    let names: Vec<(&str, naga::ShaderStage)> = parsed.entry_points.iter().map(|e| (e.name.as_str(), e.stage)).collect();
    assert!(names.contains(&("compose_default", naga::ShaderStage::Compute)), "compose_default entry: {names:?}");
    let layouts = [crate::level_map::default_layout()];
    for layout in &layouts {
        for entry in &layout.entries {
            let (_, g) = parsed
                .global_variables
                .iter()
                .find(|(_, g)| g.binding.as_ref().is_some_and(|b| b.group == 0 && b.binding == entry.binding))
                .unwrap_or_else(|| panic!("no global at binding {}", entry.binding));
            let inner = &parsed.types[g.ty].inner;
            let ok = match entry.ty {
                BindingType::Buffer { ty: bevy_render::render_resource::BufferBindingType::Uniform, .. } => matches!(g.space, naga::AddressSpace::Uniform),
                BindingType::Sampler(_) => matches!(inner, naga::TypeInner::Sampler { .. }),
                BindingType::Texture { multisampled, .. } => matches!(inner, naga::TypeInner::Image { class: naga::ImageClass::Sampled { multi, .. }, .. } if *multi == multisampled),
                BindingType::StorageTexture { view_dimension, .. } => matches!(
                    inner,
                    naga::TypeInner::Image { class: naga::ImageClass::Storage { .. }, dim: naga::ImageDimension::D2, arrayed: true, .. }
                        if view_dimension == bevy_render::render_resource::TextureViewDimension::D2Array
                ),
                _ => false,
            };
            assert!(ok, "binding {} does not match its Rust layout entry ({inner:?})", entry.binding);
        }
    }
    let bindings: Vec<u32> = layouts.iter().flat_map(|l| l.entries.iter().map(|e| e.binding)).collect();
    assert_eq!(bindings, (0..8).collect::<Vec<u32>>(), "the layout covers the module's bindings");
}

/// M4 (`water-seams.md` "2. The draw"): the clipmap draws the water level map. The material binds its
/// two channels at 121/122 (`texture_2d_array`, unfiltered `textureLoad`), the motion-vector redraw at
/// 9/10, the waterline grid at 8/9 and the shafts inject at 18/19, each matching its Rust layout; the
/// clipmap vertex, motion vectors, waterline and shafts all call the map's surface
/// (`surface_at` / `waterline_s`); and every water material variant links with the map bindings.
#[test]
fn the_clipmap_draws_the_level_map_in_every_water_variant() {
    let binding_of = |module: &str, name: &str| -> Option<(u32, u32)> {
        let wgsl = compile(module, &[]).unwrap_or_else(|e| panic!("{module}: {e}"));
        let parsed = naga::front::wgsl::parse_str(&wgsl).expect("parses");
        parsed
            .global_variables
            .iter()
            .find_map(|(_, g)| (g.name.as_deref() == Some(name)).then(|| g.binding.as_ref().map(|b| (b.group, b.binding))).flatten())
    };
    for (module, group, expected) in [
        ("sf_water_bevy::shaders::water_material", 3u32, [("level_map_a", 121u32), ("level_map_b", 122)]),
        ("sf_water_bevy::shaders::water_velocity", 0, [("level_map_a", 9), ("level_map_b", 10)]),
        ("sf_water_bevy::shaders::water_waterline", 0, [("level_map_a", 8), ("level_map_b", 9)]),
        ("sf_water_bevy::shaders::water_shafts", 0, [("level_map_a", 18), ("level_map_b", 19)]),
    ] {
        for (name, binding) in expected {
            assert_eq!(binding_of(module, name), Some((group, binding)), "{module}: {name} binding");
        }
        let wgsl = compile(module, &[]).unwrap_or_else(|e| panic!("{module}: {e}"));
        assert!(wgsl.contains("textureLoad"), "{module}: the map is not read with textureLoad");
    }
    let material = compile("sf_water_bevy::shaders::water_material", &[]).expect("compiles");
    assert!(material.contains("map_sample(") && material.contains("surface_at("), "the draw does not read the map");
    let velocity = compile("sf_water_bevy::shaders::water_velocity", &[]).expect("compiles");
    assert!(velocity.contains("map_sample(") && velocity.contains("surface_from("), "the motion vectors do not draw the map's surface");
    let waterline = compile("sf_water_bevy::shaders::water_waterline", &[]).expect("compiles");
    assert!(waterline.contains("map_sample("), "the waterline grid does not read the map");
    for defs in [
        &[][..],
        &["ENVIRONMENT_MAP"][..],
        &["WATER_MESH"][..],
        &["WATER_MESH", "WATER_FLOW", "ENVIRONMENT_MAP"][..],
        &["WATER_MESH", "WATER_FLOW", "WATER_RIVERNESS", "WATER_RIBBON", "ENVIRONMENT_MAP", "TEMPORAL_JITTER"][..],
        &["WATER_MESH", "WATER_FLOW", "WATER_CURRENT", "ENVIRONMENT_MAP", "TEMPORAL_JITTER"][..],
        &["WATER_MESH", "WATER_FLOW", "WATER_CURRENT", "WATER_FALL", "STANDARD_MATERIAL_DIFFUSE_TRANSMISSION"][..],
        &["CLUSTERED_DECALS_ARE_USABLE", "LIGHT_TEXTURES"][..],
    ] {
        let wgsl = compile("sf_water_bevy::shaders::water_material", defs).unwrap_or_else(|e| panic!("{defs:?}: {e}"));
        assert!(wgsl.contains("level_map_a") && wgsl.contains("map_sample"), "{defs:?}: the map is not linked");
    }
    let rust = std::fs::read_to_string(PathBuf::from(CRATE).join("src/material.rs")).expect("source").replace("\r\n", "\n");
    assert!(rust.contains("#[texture(121, dimension = \"2d_array\", sample_type = \"float\", filterable = false, visibility(vertex, fragment))]\n    pub level_map_a: Handle<Image>,"), "material.rs: channel A binding");
    assert!(rust.contains("#[texture(122, dimension = \"2d_array\", sample_type = \"float\", filterable = false, visibility(vertex, fragment))]\n    pub level_map_b: Handle<Image>,"), "material.rs: channel B binding");
}
