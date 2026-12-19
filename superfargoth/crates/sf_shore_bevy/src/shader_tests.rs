//! Shader checks without a GPU or a picture (CONTRIBUTING "Tests and visual checks"): the shore passes are linked by
//! `wesl` as Bevy's shader cache links them and validated by naga. The resolver is `sf_water_bevy`'s `shader_tests.rs`.

use std::borrow::Cow;
use std::path::PathBuf;

use wesl::syntax::{ModulePath, PathOrigin};

const CRATE: &str = env!("CARGO_MANIFEST_DIR");

pub(crate) struct Files;

impl wesl::Resolver for Files {
    fn resolve_source<'a>(&'a self, path: &ModulePath) -> Result<Cow<'a, str>, wesl::error::ResolveError> {
        let missing = |why: &str| wesl::error::ResolveError::ModuleNotFound(path.clone(), why.to_string());
        let PathOrigin::Package(package) = &path.origin else {
            return Err(missing("not a package path"));
        };
        let package = package.rsplit('/').next().unwrap_or(package);
        let root = match package {
            "sf_shore_bevy" => PathBuf::from(CRATE).join("src"),
            // `shore_bed_fill.wesl` imports `sf_terrain_bevy::shaders::base_height` (`common.wesl`).
            "sf_terrain_bevy" => PathBuf::from(CRATE).join("../sf_terrain_bevy/src"),
            _ => return Err(missing("unknown package")),
        };
        let mut file = root;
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

/// The shipped resolver plus a virtual `constants` module (Bevy's `ShaderDefVal::UInt` shader defs).
struct WithConstants(String);

impl wesl::Resolver for WithConstants {
    fn resolve_source<'a>(&'a self, path: &ModulePath) -> Result<Cow<'a, str>, wesl::error::ResolveError> {
        if matches!(&path.origin, PathOrigin::Package(p) if p == "constants") && path.components.is_empty() {
            return Ok(Cow::Borrowed(self.0.as_str()));
        }
        Files.resolve_source(path)
    }
    fn canonical_path(&self, path: &ModulePath) -> ModulePath {
        Files.canonical_path(path)
    }
}

/// Links `module` with `defs` on and the numeric shader defs in `constants` (Bevy's virtual `constants` module) and
/// validates the result; the error names the defs.
pub(crate) fn compile_with_constants(module: &str, defs: &[&str], constants: &str) -> Result<String, String> {
    let mut parts = module.split("::");
    let path = ModulePath {
        origin: PathOrigin::Package(parts.next().unwrap().to_string()),
        components: parts.map(str::to_string).collect(),
    };
    let mut options = wesl::CompileOptions { imports: true, condcomp: true, visibility: false, strip: true, ..Default::default() };
    for d in defs {
        options.features.flags.insert((*d).to_string(), true.into());
    }
    let wgsl = wesl::compile(&path, &options, &WithConstants(constants.to_string()))
        .map_err(|e| format!("{module} {defs:?}: link: {}", e.diagnostic().render_plain()))?
        .to_string();
    let parsed = naga::front::wgsl::parse_str(&wgsl).map_err(|e| format!("{module} {defs:?}: parse: {}", e.emit_to_string(&wgsl)))?;
    naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
        .validate(&parsed)
        .map_err(|e| format!("{module} {defs:?}: validate: {}", e.emit_to_string(&wgsl)))?;
    Ok(wgsl)
}

/// Links `module` with `defs` on and validates the result (no numeric defs).
pub(crate) fn compile(module: &str, defs: &[&str]) -> Result<String, String> {
    compile_with_constants(module, defs, "")
}

/// The solver and surf shaders link and validate: `shore_water` with `SHORE_SOLVER` (the sea module's binding and
/// accessors), `shore_surf` with the block-size shader defs as Bevy passes them; and every entry point of the surf
/// module validates through naga.
#[test]
fn shore_shaders_compile() {
    let mut failures = Vec::new();
    if let Err(e) = compile("sf_shore_bevy::shaders::shore_water", &["SHORE_SOLVER"]) {
        failures.push(e);
    }
    for (front, raft) in [(4u32, 2u32), (4, 4), (8, 8), (8, 11)] {
        let constants = format!("const FRONT_BLOCK = {front};\nconst RAFT_BLOCK = {raft};\n");
        if let Err(e) = compile_with_constants("sf_shore_bevy::shaders::shore_surf", &[], &constants) {
            failures.push(e);
        }
    }
    // B1: the flow mip reduction (flow into the query).
    if let Err(e) = compile("sf_shore_bevy::shaders::shore_surf_flow_reduce", &[]) {
        failures.push(e);
    }
    // The spray shaders (S5): the sim kernels, the drops and sheets, the copy pass, the landing marks and the veil.
    for module in [
        "sf_shore_bevy::shaders::shore_spray_sim",
        "sf_shore_bevy::shaders::shore_spray_drops",
        "sf_shore_bevy::shaders::shore_spray_copy",
        "sf_shore_bevy::shaders::shore_spray_landing",
        "sf_shore_bevy::shaders::shore_spray_veil",
    ] {
        if let Err(e) = compile(module, &[]) {
            failures.push(e);
        }
    }
    // The surf sense pass (S9): `clear` and `sense` with `SenseParams`.
    if let Err(e) = compile("sf_shore_bevy::shaders::shore_sense", &[]) {
        failures.push(e);
    }
    // The sand solver (S4a): ground (bake, fill, soak, seep) and grid (init, touch, scan, list, evolve).
    for module in ["sf_shore_bevy::shaders::shore_sand_ground", "sf_shore_bevy::shaders::shore_sand_grid"] {
        if let Err(e) = compile(module, &[]) {
            failures.push(e);
        }
    }
    // The water level map input (M3): the shore window's compose kernel.
    if let Err(e) = compile("sf_shore_bevy::shaders::shore_level_map", &[]) {
        failures.push(e);
    }
    // The bed and sand scene fill (C2): the terrain's `base_height` in its group-0 form (`TERRAIN_BLEND`).
    for module in [
        "sf_shore_bevy::shaders::shore_bed_fill",
        "sf_shore_bevy::shaders::shore_bed_seed",
        "sf_shore_bevy::shaders::shore_bed_step",
        "sf_shore_bevy::shaders::shore_bed_finalize",
    ] {
        if let Err(e) = compile_with_constants(module, &["TERRAIN_BLEND"], "const MATERIAL_BIND_GROUP = 0;\n") {
            failures.push(e);
        }
    }
    // The window's copy-shift strip fills (D2): the water reset (`sea_at` and the anchored grid origin under
    // `SHORE_SOLVER`), the block clear and the three sand strips.
    if let Err(e) = compile("sf_shore_bevy::shaders::shore_window_water", &["SHORE_SOLVER"]) {
        failures.push(e);
    }
    for module in [
        "sf_shore_bevy::shaders::shore_window_clear",
        "sf_shore_bevy::shaders::shore_window_sand",
        "sf_shore_bevy::shaders::shore_window_bake",
        "sf_shore_bevy::shaders::shore_window_ground",
    ] {
        if let Err(e) = compile(module, &[]) {
            failures.push(e);
        }
    }
    // C3: the ground window publish pass (`shore_ground_window.wesl`: sand height - bed, sand wetness).
    if let Err(e) = compile("sf_shore_bevy::shaders::shore_ground_window", &[]) {
        failures.push(e);
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// Every shader file is registered with the asset server (`embedded_asset!` or `load_shader_library!`): a
/// `load_embedded_asset!` of an unregistered file finds nothing in the game (as `sf_water_bevy`'s test).
#[test]
fn every_shader_is_registered_with_the_asset_server() {
    let src = format!("{}/src", env!("CARGO_MANIFEST_DIR"));
    let mut sources = String::new();
    for entry in std::fs::read_dir(&src).expect("src readable") {
        let path = entry.expect("entry").path();
        if path.extension().is_some_and(|e| e == "rs") {
            sources.push_str(&std::fs::read_to_string(&path).expect("readable"));
        }
    }
    let dir = format!("{src}/shaders");
    for entry in std::fs::read_dir(&dir).expect("shaders readable") {
        let path = entry.expect("entry").path();
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or_default();
        if !matches!(path.extension().and_then(|e| e.to_str()), Some("wesl" | "wgsl")) {
            continue;
        }
        let rel = format!("shaders/{name}");
        let registered = sources.contains(&format!("embedded_asset!(app, \"{rel}\")"))
            || sources.contains(&format!("load_shader_library!(app, \"{rel}\")"));
        assert!(registered, "{name} is not registered with embedded_asset! or load_shader_library!");
    }
}
