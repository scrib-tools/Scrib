//! Shader checks without a graphics card (CONTRIBUTING "Tests and visual checks"): the cloth stages are linked by `wesl` against the
//! vendored `bevy_pbr` modules, `sf_wind_bevy`'s wind module and `sf_cloth`'s shape as Bevy's shader cache does, and validated by naga, per
//! def set (the harness is `sf_groundcover_bevy`'s `shader_tests.rs`). Plus: the uniform and the tag match Rust.

use std::borrow::Cow;
use std::path::PathBuf;

use bevy::render::render_resource::ShaderType;
use wesl::syntax::{ModulePath, PathOrigin};

use crate::ClothUniform;
use crate::material::{CLOTH_LOCATION, WIND_BINDING};

const CRATE: &str = env!("CARGO_MANIFEST_DIR");

/// Bevy's integer defs the shaders read through `constants::` (values as the 0.20 pipelines set them on desktop;
/// only their presence and type matter here), and the wind slot `ClothWind::specialize` sets.
fn constants() -> String {
    format!(
        "\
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
const SF_WIND_GROUP = 3;
const SF_WIND_BINDING = {WIND_BINDING};
"
    )
}

fn crates() -> PathBuf {
    PathBuf::from(CRATE).join("..")
}

fn vendor(package: &str) -> PathBuf {
    PathBuf::from(CRATE).join("../../vendor").join(package).join("src")
}

/// The file as text with LF line ends (a Windows checkout with `core.autocrlf` has CRLF).
fn read(path: PathBuf) -> String {
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display())).replace("\r\n", "\n")
}

/// Module paths to files: the vendored Bevy crates, the wind and cloth crates and this crate.
struct Files;

impl wesl::Resolver for Files {
    fn resolve_source<'a>(&'a self, path: &ModulePath) -> Result<Cow<'a, str>, wesl::error::ResolveError> {
        let missing = |why: &str| wesl::error::ResolveError::ModuleNotFound(path.clone(), why.to_string());
        let PathOrigin::Package(package) = &path.origin else {
            return Err(missing("not a package path"));
        };
        // Imports from inside a package arrive as `importer/package` (bevy_shader canonical_path).
        let package = package.rsplit('/').next().unwrap_or(package);
        if package == "constants" && path.components.is_empty() {
            return Ok(Cow::Owned(constants()));
        }
        // `sf_wind::field` is `sf_wind::WESL` (registered under that path by `sf_wind_bevy`).
        if package == "sf_wind" && path.components == ["field"] {
            return Ok(Cow::Owned(read(crates().join("sf_wind/src/shaders/sf_wind.wesl"))));
        }
        // Registered under that path by the plugin.
        if package == "sf_cloth" && path.components == ["shape"] {
            return Ok(Cow::Borrowed(sf_cloth::WESL));
        }
        let mut file = match package {
            "bevy_pbr" | "bevy_render" | "bevy_core_pipeline" => vendor(package),
            "sf_cloth_bevy" => PathBuf::from(CRATE).join("src"),
            "sf_wind_bevy" => crates().join("sf_wind_bevy/src"),
            "sf_surface_bevy" => crates().join("sf_surface_bevy/src"),
            _ => return Err(missing("unknown package")),
        };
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
fn compile(module: &str, defs: &[&str]) -> Result<naga::Module, String> {
    let mut parts = module.split("::");
    let path = ModulePath {
        origin: PathOrigin::Package(parts.next().unwrap_or_default().to_string()),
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
    Ok(parsed)
}

const MAIN: &str = "sf_cloth_bevy::shaders::cloth";
const PREPASS: &str = "sf_cloth_bevy::shaders::cloth_prepass";

/// A main-pass pipeline (Bevy 0.20 `mesh.rs` vertex defs; the instance index output is always on).
const BASE: &[&str] =
    &["MESH_PIPELINE", "VERTEX_POSITIONS", "VERTEX_NORMALS", "VERTEX_UVS", "VERTEX_UVS_A", "VERTEX_OUTPUT_INSTANCE_INDEX"];

/// The view features the game turns on (`sf_rockgen_bevy`'s HIGH set).
const HIGH: &[&str] = &[
    "DEPTH_PREPASS",
    "NORMAL_PREPASS",
    "MOTION_VECTOR_PREPASS",
    "SCREEN_SPACE_AMBIENT_OCCLUSION",
    "CONTACT_SHADOWS",
    "ENVIRONMENT_MAP",
    "DISTANCE_FOG",
    "ATMOSPHERE",
    "SHADOW_FILTER_METHOD_TEMPORAL",
    "VIEW_PROJECTION_PERSPECTIVE",
    "TONEMAP_IN_SHADER",
];

const PREPASS_BASE: &[&str] = &[
    "PREPASS_PIPELINE",
    "VERTEX_POSITIONS",
    "VERTEX_UVS",
    "VERTEX_UVS_A",
    "VERTEX_OUTPUT_INSTANCE_INDEX",
];

/// Mesh variants every stage must take: plain, compressed vertices, colours + second UVs + range dither, tangents.
const VARIANTS: &[&[&str]] = &[
    &[],
    &["VERTEX_POSITIONS_COMPRESSED", "VERTEX_NORMALS_COMPRESSED", "VERTEX_UVS_A_COMPRESSED"],
    &["VERTEX_COLORS", "VERTEX_UVS_B", "VISIBILITY_RANGE_DITHER"],
    &["VERTEX_TANGENTS", "STANDARD_MATERIAL_NORMAL_MAP"],
];

/// Prepass kinds: depth only (and the directional shadow's clamp), normals, motion vectors, both.
const PASSES: &[&[&str]] = &[
    &["DEPTH_PREPASS"],
    &["DEPTH_PREPASS", "UNCLIPPED_DEPTH_ORTHO_EMULATION"],
    &["DEPTH_PREPASS", "NORMAL_PREPASS", "NORMAL_PREPASS_OR_DEFERRED_PREPASS", "VERTEX_NORMALS", "VERTEX_TANGENTS"],
    &["DEPTH_PREPASS", "MOTION_VECTOR_PREPASS"],
    &["DEPTH_PREPASS", "NORMAL_PREPASS", "NORMAL_PREPASS_OR_DEFERRED_PREPASS", "VERTEX_NORMALS", "MOTION_VECTOR_PREPASS"],
];

fn set(parts: &[&[&'static str]]) -> Vec<&'static str> {
    let mut s: Vec<&str> = parts.iter().flat_map(|p| p.iter().copied()).collect();
    s.sort_unstable();
    s.dedup();
    s
}

fn check(module: &str, sets: &[Vec<&str>], entries: &[(&str, naga::ShaderStage)]) -> Vec<String> {
    let mut failures = Vec::new();
    for defs in sets {
        match compile(module, defs) {
            Ok(m) => {
                for (name, stage) in entries {
                    if !m.entry_points.iter().any(|e| e.name == *name && e.stage == *stage) {
                        failures.push(format!("{module} {defs:?}: no `{name}` entry point"));
                    }
                }
            }
            Err(e) => failures.push(e),
        }
    }
    failures
}

/// Every stage links and validates for every def set, with the mesh's cloth coordinates where the pipeline puts them.
#[test]
fn cloth_stages_compile_for_every_def_set() {
    let mut main = Vec::new();
    let mut prepass = Vec::new();
    for v in VARIANTS {
        main.extend([set(&[BASE, v]), set(&[BASE, HIGH, v]), set(&[BASE, HIGH, v, &["SURFACE_WEATHER"]])]);
        prepass.extend(PASSES.iter().map(|p| set(&[PREPASS_BASE, v, p])));
    }
    let mut failures = check(MAIN, &main, &[("vertex", naga::ShaderStage::Vertex)]);
    failures.extend(check(PREPASS, &prepass, &[("vertex", naga::ShaderStage::Vertex)]));
    let count = main.len() + prepass.len();
    assert!(failures.is_empty(), "{} of {count} failed:\n{}", failures.len(), failures.join("\n\n"));
    println!("cloth: {count} stage/def-set combinations link and validate");
    for (module, defs) in [(MAIN, BASE), (PREPASS, PREPASS_BASE)] {
        let module = compile(module, defs).unwrap_or_else(|e| panic!("{e}"));
        let at = |a: &naga::FunctionArgument| matches!(a.binding, Some(naga::Binding::Location { location: CLOTH_LOCATION, .. }));
        assert!(module.entry_points[0].function.arguments.iter().any(at));
    }
}

/// The uniform and the wind buffer are as large in the shader as in Rust, and the uniform's fields come in the same order.
#[test]
fn buffers_match_rust() {
    let module = compile(MAIN, BASE).unwrap_or_else(|e| panic!("{e}"));
    let bound = |binding: u32| {
        let (_, var) = module.global_variables.iter().find(|(_, v)| v.binding.is_some_and(|b| (b.group, b.binding) == (3, binding))).expect("bound");
        &module.types[var.ty].inner
    };
    let naga::TypeInner::Struct { members, span } = bound(100) else { panic!("a struct") };
    assert_eq!(u64::from(*span), ClothUniform::min_size().get());
    let offsets: Vec<_> = members.iter().map(|m| (m.name.clone().unwrap_or_default(), m.offset)).collect();
    let expected = [("cloth", 0), ("corner", 192), ("across", 208), ("down", 224), ("normal", 240), ("hold", 256)];
    assert_eq!(offsets, expected.map(|(name, at)| (name.to_owned(), at)));
    assert_eq!(bound(102).size(module.to_ctx()), 16, "a list of vec4");
    assert_eq!(bound(WIND_BINDING).size(module.to_ctx()) as usize, sf_wind_bevy::DATA_BYTES);
}

/// `cloth_seed` reads the bits [`crate::tag`] writes.
#[test]
fn tag_layout_matches() {
    assert_eq!(crate::tag(0xabcd, 0x12), 0x0012_abcd);
    let shader = read(PathBuf::from(CRATE).join("src/shaders/cloth_common.wesl"));
    let points = format!("const CLOTH_SLOT_POINTS: u32 = {}u;", sf_cloth::MAX_PARTICLES);
    for has in ["f32(tag & 0xffffu) / 65536.0", "(tag >> 16u) & 0xffu", "(1u + 2u * CLOTH_SLOT_POINTS)", points.as_str()] {
        assert!(shader.contains(has), "{has}");
    }
    assert_eq!(crate::near::SLOT_VEC4S, 1 + 2 * sf_cloth::MAX_PARTICLES);
}
