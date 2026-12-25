//! Shader checks without a graphics card (CONTRIBUTING "Tests and visual checks"): every kind and arm is linked by `wesl` against the vendored
//! `bevy_pbr`, whose light loop calls back into this crate, and validated by naga (the harness is `sf_cloth_bevy`'s).

use std::borrow::Cow;
use std::path::PathBuf;

use wesl::syntax::{ModulePath, PathOrigin};

use crate::BodyKind;
use crate::material::defs;

const CRATE: &str = env!("CARGO_MANIFEST_DIR");

/// Bevy's integer defs (values as the 0.20 pipelines set them on desktop; only presence and type matter).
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

fn crates() -> PathBuf {
    PathBuf::from(CRATE).join("..")
}

fn vendor(package: &str) -> PathBuf {
    PathBuf::from(CRATE).join("../../vendor").join(package).join("src")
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
            return Ok(Cow::Borrowed(CONSTANTS));
        }
        let mut file = match package {
            "bevy_pbr" | "bevy_render" | "bevy_core_pipeline" => vendor(package),
            "sf_skin_bevy" => PathBuf::from(CRATE).join("src"),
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

const MAIN: &str = "sf_skin_bevy::shaders::body";
const BASE: &[&str] = &["MESH_PIPELINE", "VERTEX_POSITIONS", "VERTEX_NORMALS", "VERTEX_OUTPUT_INSTANCE_INDEX"];
/// The view features the game turns on (`sf_rockgen_bevy`'s HIGH set).
const HIGH: &[&str] = &[
    "VERTEX_UVS", "VERTEX_UVS_A", "DEPTH_PREPASS", "NORMAL_PREPASS", "MOTION_VECTOR_PREPASS", "SCREEN_SPACE_AMBIENT_OCCLUSION", "CONTACT_SHADOWS",
    "ENVIRONMENT_MAP", "DISTANCE_FOG", "ATMOSPHERE", "SHADOW_FILTER_METHOD_TEMPORAL", "VIEW_PROJECTION_PERSPECTIVE", "TONEMAP_IN_SHADER",
];

#[test]
fn every_kind_and_arm_compiles_and_every_light_asks_it() {
    for kind in [BodyKind::Skin, BodyKind::Eye, BodyKind::Hair] {
        for full in [true, false] {
            for view in [&[][..], HIGH, &["VERTEX_UVS", "VERTEX_UVS_A", "VERTEX_COLORS", "VISIBILITY_RANGE_DITHER"]] {
                let defs: Vec<&str> = BASE.iter().chain(view).copied().chain(defs(kind, full)).collect();
                let module = compile(MAIN, &defs).unwrap_or_else(|e| panic!("{e}"));
                let direct = module.functions.iter().find(|(_, f)| f.name.as_deref().is_some_and(|n| n.contains("body_direct"))).map(|(h, _)| h).expect("body_direct");
                let callers = module.functions.iter().filter(|(_, f)| calls(&f.body, direct)).count();
                assert_eq!(callers, 2, "{kind:?}: point and directional light");
            }
        }
    }
}

fn calls(block: &naga::Block, wanted: naga::Handle<naga::Function>) -> bool {
    block.iter().any(|s| match s {
        naga::Statement::Call { function, .. } => *function == wanted,
        naga::Statement::Block(b) => calls(b, wanted),
        naga::Statement::If { accept, reject, .. } => calls(accept, wanted) || calls(reject, wanted),
        naga::Statement::Loop { body, continuing, .. } => calls(body, wanted) || calls(continuing, wanted),
        _ => false,
    })
}
