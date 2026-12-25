//! Shader checks without a GPU or a picture (CONTRIBUTING "Tests and visual checks"): the fog
//! and cloud passes are linked by `wesl` as Bevy's shader cache links them (`bevy_shader`
//! `shader_cache.rs`; the vendored `bevy_pbr` / `bevy_render` / `bevy_core_pipeline` modules)
//! and validated by naga. The resolver follows `sf_surface_bevy`'s `shader_tests.rs`.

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
struct Files;

impl Files {
    fn root(package: &str) -> Option<PathBuf> {
        let crates = PathBuf::from(CRATE).join("..");
        match package {
            "bevy_pbr" | "bevy_render" | "bevy_core_pipeline" => Some(crates.join("../vendor").join(package).join("src")),
            "sf_atmos_bevy" => Some(PathBuf::from(CRATE).join("src")),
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
fn compile(module: &str, defs: &[&str]) -> Result<String, String> {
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

/// A shader links to the same WGSL every time. The driver's shader cache is keyed on the code it
/// is handed, so an order that changes per run (wesl 0.6.0 walked its imports in `HashMap` order)
/// makes every launch recompile every pipeline (perf ledger 2026-12-06). Guards the vendored wesl
/// patch (webgpu-tools/wesl-rs#320) and whatever release replaces it.
#[test]
fn a_shader_links_to_the_same_wgsl_every_time() {
    for module in ["sf_atmos_bevy::shaders::cloud_trace", "sf_atmos_bevy::shaders::froxel_inject", "sf_atmos_bevy::shaders::fog_light"] {
        let first = compile(module, &[]).unwrap_or_else(|e| panic!("{e}"));
        for run in 1..16 {
            let again = compile(module, &[]).unwrap_or_else(|e| panic!("{e}"));
            assert!(again == first, "{module}: link {run} differs from the first ({} vs {} bytes)", again.len(), first.len());
        }
    }
}

/// The passes that light the fog (WE-9: the fill carries the view's ambient) compile, with and
/// without MSAA, and each reads the fog's `view_ambient` where the fill is formed.
#[test]
fn fog_passes_compile_and_read_the_view_ambient() {
    let mut failures = Vec::new();
    let jobs: [(&str, &[&str], bool); 6] = [
        ("sf_atmos_bevy::shaders::fog_light", &[], true),
        ("sf_atmos_bevy::shaders::cloud_composite", &[], false),
        ("sf_atmos_bevy::shaders::cloud_composite", &["MULTISAMPLED"], false),
        ("sf_atmos_bevy::shaders::cloud_trace", &[], true),
        ("sf_atmos_bevy::shaders::cloud_trace", &["MULTISAMPLED"], true),
        ("sf_atmos_bevy::shaders::froxel_inject", &[], false),
    ];
    for (module, defs, reads_ambient) in jobs {
        match compile(module, defs) {
            Ok(wgsl) if reads_ambient && !wgsl.contains(".view_ambient") => failures.push(format!("{module} {defs:?}: no view_ambient in the fill")),
            Ok(_) => {}
            Err(e) => failures.push(e),
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// The cloud history (WE-10 fix 1): the resolve compiles and reads the fresh weight and the
/// clip γ; the trace (with and without MSAA) compiles and reads the blue-noise jitter.
#[test]
fn cloud_history_passes_compile() {
    let mut failures = Vec::new();
    let jobs: [(&str, &[&str], &[&str]); 3] = [
        ("sf_atmos_bevy::shaders::cloud_resolve", &[], &[".history_weight", ".clip_gamma"]),
        ("sf_atmos_bevy::shaders::cloud_trace", &[], &["blue_noise"]),
        ("sf_atmos_bevy::shaders::cloud_trace", &["MULTISAMPLED"], &["blue_noise"]),
    ];
    for (module, defs, reads) in jobs {
        match compile(module, defs) {
            Ok(wgsl) => failures.extend(reads.iter().filter(|r| !wgsl.contains(*r)).map(|r| format!("{module} {defs:?}: never reads {r}"))),
            Err(e) => failures.push(e),
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// The fog split at the cloud's depth (WE12-FIX): the composite and the trace (with and without
/// MSAA) compile and read `cloud_fog` (the `Clouds` layout is checked below).
#[test]
fn cloud_fog_split_compiles() {
    let mut failures = Vec::new();
    for module in ["sf_atmos_bevy::shaders::cloud_composite", "sf_atmos_bevy::shaders::cloud_trace"] {
        for defs in [&[][..], &["MULTISAMPLED"][..]] {
            match compile(module, defs) {
                Ok(wgsl) if !wgsl.contains(".cloud_fog") => failures.push(format!("{module} {defs:?}: never reads cloud_fog")),
                Ok(_) => {}
                Err(e) => failures.push(e),
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// The depth-aware fog bank (FOG-BANK): trace, resolve and composite compile with and without
/// MSAA and read `bank_edges`; the flag sits in `Fog`'s padding, so the WGSL `Fog` and `Clouds`
/// structs keep the size of their Rust mirrors (`FogUniform`, `CloudUniform`).
#[test]
fn fog_bank_edges_compile_and_keep_the_layout() {
    use bevy_render::render_resource::ShaderType;
    let mut failures = Vec::new();
    let jobs: [(&str, &[&str]); 5] = [
        ("sf_atmos_bevy::shaders::cloud_trace", &[]),
        ("sf_atmos_bevy::shaders::cloud_trace", &["MULTISAMPLED"]),
        ("sf_atmos_bevy::shaders::cloud_resolve", &[]),
        ("sf_atmos_bevy::shaders::cloud_composite", &[]),
        ("sf_atmos_bevy::shaders::cloud_composite", &["MULTISAMPLED"]),
    ];
    for (module, defs) in jobs {
        match compile(module, defs) {
            Ok(wgsl) if !wgsl.contains(".bank_edges") => failures.push(format!("{module} {defs:?}: never reads bank_edges")),
            Ok(_) => {}
            Err(e) => failures.push(e),
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));

    let wgsl = compile("sf_atmos_bevy::shaders::cloud_composite", &[]).expect("compiles");
    let module = naga::front::wgsl::parse_str(&wgsl).expect("parses");
    let span_with = |member: &str| {
        module.types.iter().find_map(|(_, ty)| match &ty.inner {
            naga::TypeInner::Struct { members, span } if members.iter().any(|m| m.name.as_deref() == Some(member)) => Some(u64::from(*span)),
            _ => None,
        })
    };
    assert_eq!(span_with("bank_edges"), Some(crate::render::FogUniform::min_size().get()), "Fog layout");
    assert_eq!(span_with("glows"), Some(crate::render::CloudUniform::min_size().get()), "Clouds layout");
}

/// The clouds up to a texel's nearest surface (BG-291): the trace writes them, the resolve keeps their history and the
/// composite reads them, each behind the switch, with and without MSAA.
#[test]
fn clouds_up_to_the_nearest_surface_compile() {
    let jobs: [(&str, &[&str], &str); 5] = [
        ("cloud_trace", &[], "cut_encode"),
        ("cloud_trace", &["MULTISAMPLED"], "cut_encode"),
        ("cloud_resolve", &[], "history_near_color"),
        ("cloud_composite", &[], "cloud_near"),
        ("cloud_composite", &["MULTISAMPLED"], "cloud_near"),
    ];
    for (module, defs, reads) in jobs {
        let wgsl = compile(&format!("sf_atmos_bevy::shaders::{module}"), defs).unwrap_or_else(|e| panic!("{e}"));
        assert!(wgsl.contains(".near_edges") && wgsl.contains(reads), "{module} {defs:?}: not behind the switch or never reads {reads}");
    }
}

/// Pre-exposure (exposure-tonemap.md slice 1): the cloud and froxel histories store exposed light, so
/// each reader multiplies what it reads by `history_exposure` (`sf_atmos::StoredExposure`).
#[test]
fn histories_rescale_to_this_frames_exposure() {
    for (module, read) in [("cloud_resolve", "clouds.history_exposure"), ("froxel_inject", "fx.history_exposure")] {
        let wgsl = compile(&format!("sf_atmos_bevy::shaders::{module}"), &[]).expect("compiles");
        assert!(wgsl.contains(read), "{module} never reads {read}");
    }
}

/// The froxel history clip (FOG-CLAMP): the inject compiles and reads `flags`, its workgroup is
/// `sf_atmos::froxel::INJECT_GROUP` square (the dispatch's tile math), and the WGSL `Froxels`
/// keeps the size of its Rust mirror (`FroxelUniform`).
#[test]
fn froxel_clamp_compiles_and_keeps_the_layout() {
    use bevy_render::render_resource::ShaderType;
    let wgsl = compile("sf_atmos_bevy::shaders::froxel_inject", &[]).expect("compiles");
    assert!(wgsl.contains(".flags"), "the inject never reads flags");
    let module = naga::front::wgsl::parse_str(&wgsl).expect("parses");
    let inject = module.entry_points.iter().find(|e| e.name == "inject").expect("inject entry point");
    let g = sf_atmos::froxel::INJECT_GROUP;
    assert_eq!(inject.workgroup_size, [g, g, 1], "workgroup vs INJECT_GROUP");
    let span = module.types.iter().find_map(|(_, ty)| match &ty.inner {
        naga::TypeInner::Struct { members, span } if members.iter().any(|m| m.name.as_deref() == Some("shadow_light")) => Some(u64::from(*span)),
        _ => None,
    });
    assert_eq!(span, Some(crate::render::FroxelUniform::min_size().get()), "Froxels layout");
}

/// The storm shape (CW-1): the trace compiles with and without MSAA, reads `storm_shape` and its
/// edge settings, and keeps both far-weather paths (the A/B); the `Clouds` layout is checked in
/// `fog_bank_edges_compile_and_keep_the_layout`.
#[test]
fn storm_shape_compiles() {
    let mut failures = Vec::new();
    for defs in [&[][..], &["MULTISAMPLED"][..]] {
        match compile("sf_atmos_bevy::shaders::cloud_trace", defs) {
            Ok(wgsl) => failures.extend(
                [".storm_shape", ".storm_edge_m", ".storm_edge_noise_m", ".storm_ground", ".storm_band_m", "far_weather_shaped", "far_weather("]
                    .iter()
                    .filter(|r| !wgsl.contains(*r))
                    .map(|r| format!("cloud_trace {defs:?}: never reads {r}")),
            ),
            Err(e) => failures.push(e),
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// The storm cloud shape (S3, `cbshape`): the trace (with and without MSAA) and the cloud shadow
/// compile, read `cb_shape` and sample the shaped density; the `Clouds` layout is checked in
/// `fog_bank_edges_compile_and_keep_the_layout`.
#[test]
fn storm_cloud_shape_compiles() {
    let mut failures = Vec::new();
    let jobs: [(&str, &[&str]); 3] = [
        ("sf_atmos_bevy::shaders::cloud_trace", &[]),
        ("sf_atmos_bevy::shaders::cloud_trace", &["MULTISAMPLED"]),
        ("sf_atmos_bevy::shaders::cloud_shadow", &[]),
    ];
    for (module, defs) in jobs {
        match compile(module, defs) {
            Ok(wgsl) => failures.extend(
                [".cb_shape", "combine_density_shaped", "erode_density_shaped", "shape_height"]
                    .iter()
                    .filter(|r| !wgsl.contains(*r))
                    .map(|r| format!("{module} {defs:?}: never reads {r}")),
            ),
            Err(e) => failures.push(e),
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// AS (aerial-shadow.md): the froxels' far-shadow rule reads the `sky.far_shadow.*` tunables
/// from the `Froxels` uniform (`far_vis`, `far_fade`), no bare consts left; the inject links and
/// validates (the layout is `froxel_clamp_compiles_and_keeps_the_layout`'s).
#[test]
fn froxel_far_shadow_reads_its_tunables() {
    let wgsl = compile("sf_atmos_bevy::shaders::froxel_inject", &[]).unwrap_or_else(|e| panic!("{e}"));
    assert!(wgsl.contains(".far_vis") && wgsl.contains(".far_fade"), "far_visibility reads the uniform");
    assert!(!wgsl.contains("FAR_PENUMBRA") && !wgsl.contains("FAR_BIAS"), "no bare far-shadow consts");
}

/// Finds the struct named `name` in a linked module: its member names and size.
fn struct_layout(wgsl: &str, name: &str) -> (Vec<String>, u64) {
    let module = naga::front::wgsl::parse_str(wgsl).expect("parses");
    let (handle, ty) = module
        .types
        .iter()
        .find(|(_, t)| t.name.as_deref().is_some_and(|n| n.contains(name)))
        .unwrap_or_else(|| panic!("{name} in the linked module"));
    let naga::TypeInner::Struct { members, .. } = &ty.inner else { panic!("{name}: a struct") };
    let names = members.iter().filter_map(|m| m.name.clone()).collect();
    let mut layouter = naga::proc::Layouter::default();
    layouter.update(module.to_ctx()).expect("layout");
    (names, u64::from(layouter[handle].size))
}

/// LSO (aerial-shadow.md "S3"): the mask (with and without MSAA) and the blur link and validate,
/// their entry points exist, and the WGSL `ShaftsPass` matches `ShaftsPassUniform`.
#[test]
fn light_shaft_passes_compile_and_keep_the_layout() {
    use bevy_render::render_resource::ShaderType;
    let mut failures = Vec::new();
    for (module, defs, entry) in [
        ("sf_atmos_bevy::shaders::shafts_mask", &[][..], "fn mask"),
        ("sf_atmos_bevy::shaders::shafts_mask", &["MULTISAMPLED"][..], "fn mask"),
        ("sf_atmos_bevy::shaders::shafts_blur", &[][..], "fn blur"),
        ("sf_atmos_bevy::shaders::shafts_bloom", &[][..], "fn source"),
        ("sf_atmos_bevy::shaders::shafts_bloom", &["MULTISAMPLED"][..], "fn source"),
    ] {
        match compile(module, defs) {
            Ok(wgsl) if !wgsl.contains(entry) => failures.push(format!("{module} {defs:?}: no {entry}")),
            Ok(wgsl) => {
                let (names, size) = struct_layout(&wgsl, "ShaftsPass");
                if names != ["sun_uv", "step", "taps", "full_size", "depth_m"] {
                    failures.push(format!("{module}: ShaftsPass fields {names:?}"));
                }
                if size != crate::shafts::ShaftsPassUniform::min_size().get() {
                    failures.push(format!("{module}: ShaftsPass size {size} vs Rust"));
                }
            }
            Err(e) => failures.push(e),
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// Light shaft bloom (aerial-shadow.md "S3b"): the source (with and without MSAA depth) and the
/// apply link and validate, and their WGSL `ShaftsBloom` matches `ShaftsBloomUniform`.
#[test]
fn light_shaft_bloom_compiles_and_keeps_the_layout() {
    use bevy_render::render_resource::ShaderType;
    let mut failures = Vec::new();
    for (module, defs, entry) in [
        ("sf_atmos_bevy::shaders::shafts_bloom", &[][..], "fn source"),
        ("sf_atmos_bevy::shaders::shafts_bloom", &["MULTISAMPLED"][..], "fn source"),
        ("sf_atmos_bevy::shaders::shafts_apply", &[][..], "fn apply"),
    ] {
        match compile(module, defs) {
            Ok(wgsl) if !wgsl.contains(entry) => failures.push(format!("{module} {defs:?}: no {entry}")),
            Ok(wgsl) => {
                let (names, size) = struct_layout(&wgsl, "ShaftsBloom");
                if names != ["tint", "threshold", "max_luminance", "radius", "aspect"] {
                    failures.push(format!("{module}: ShaftsBloom fields {names:?}"));
                }
                if size != crate::shafts::ShaftsBloomUniform::min_size().get() {
                    failures.push(format!("{module}: ShaftsBloom size {size} vs Rust"));
                }
            }
            Err(e) => failures.push(e),
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// LSO: the composite (with and without MSAA) masks the fog's sun term with the occlusion and
/// its `LightShafts` matches `bevy_pbr::GpuAtmosphereLightShafts`.
#[test]
fn composite_reads_the_light_shaft_occlusion() {
    use bevy_render::render_resource::ShaderType;
    for defs in [&[][..], &["MULTISAMPLED"][..]] {
        let wgsl = compile("sf_atmos_bevy::shaders::cloud_composite", defs).unwrap_or_else(|e| panic!("{e}"));
        assert!(wgsl.contains("shaft_occlusion") && wgsl.contains("light_shafts_occlusion"), "{defs:?}: the sun term is masked");
        let (names, size) = struct_layout(&wgsl, "LightShafts");
        assert_eq!(names, ["light_dir", "darkness", "lobe_g", "sky_distance"], "field order = GpuAtmosphereLightShafts");
        assert_eq!(size, bevy_pbr::GpuAtmosphereLightShafts::min_size().get(), "WGSL vs Rust size");
    }
}

/// LSO (vendored `render_sky`): without the def the pass is stock (no occlusion bindings); with
/// it, every MSAA / dual-source variant links and validates, masks the geometry branch and keeps
/// the `AtmosphereLightShafts` layout of `GpuAtmosphereLightShafts`.
#[test]
fn render_sky_compiles_with_and_without_the_light_shaft_occlusion() {
    use bevy_render::render_resource::ShaderType;
    let def = bevy_pbr::ATMOSPHERE_LIGHT_SHAFTS_DEF;
    let mut failures = Vec::new();
    for base in [&[][..], &["MULTISAMPLED"][..], &["DUAL_SOURCE_BLENDING"][..], &["DUAL_SOURCE_BLENDING", "MULTISAMPLED"][..]] {
        match compile("bevy_pbr::atmosphere::render_sky", base) {
            Ok(wgsl) if wgsl.contains("light_shaft") => failures.push(format!("{base:?}: stock pass has the occlusion")),
            Ok(_) => {}
            Err(e) => failures.push(e),
        }
        let defs: Vec<&str> = base.iter().copied().chain([def]).collect();
        match compile("bevy_pbr::atmosphere::render_sky", &defs) {
            Ok(wgsl) => {
                if !wgsl.contains("light_shaft_occlusion(") || !wgsl.contains("light_shafts_occlusion") {
                    failures.push(format!("{defs:?}: no occlusion"));
                }
                // BG-291: the texture is read by the pixel's kind (sky or geometry at its depth), never plain bilinear.
                if !wgsl.contains("light_shaft_open(") || !wgsl.contains("light_shaft_tap_weight(") || wgsl.contains("textureSampleLevel(light_shafts_occlusion") {
                    failures.push(format!("{defs:?}: the occlusion is not read by kind"));
                }
                let (names, size) = struct_layout(&wgsl, "AtmosphereLightShafts");
                if names != ["light_dir", "darkness", "lobe_g", "sky_distance"] || size != bevy_pbr::GpuAtmosphereLightShafts::min_size().get() {
                    failures.push(format!("{defs:?}: layout {names:?} {size}"));
                }
            }
            Err(e) => failures.push(e),
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// A1 (aerial-shadow.md "Architecture review"): the froxel inject imports the shared sun
/// visibility (`sun_visibility.wesl`) instead of its own copies, links and validates (the
/// `Froxels` layout is `froxel_clamp_compiles_and_keeps_the_layout`'s).
#[test]
fn froxel_inject_imports_the_shared_sun_visibility() {
    let wgsl = compile("sf_atmos_bevy::shaders::froxel_inject", &[]).unwrap_or_else(|e| panic!("{e}"));
    for name in ["SunShadowMaps", "csm_visibility", "far_visibility", "cloud_visibility", "sun_visibility"] {
        assert!(wgsl.contains(name), "the inject uses {name}");
    }
    let src = std::fs::read_to_string(PathBuf::from(CRATE).join("src/shaders/froxel_inject.wesl")).expect("source");
    assert!(src.contains("import super::sun_visibility::"), "imported");
    for own in ["fn csm_visibility", "fn far_visibility", "fn cloud_visibility"] {
        assert!(!src.contains(own), "no local copy of {own}");
    }
}

/// A2: the sun-visibility march (with and without MSAA depth) and resolve link and validate,
/// their entry points exist, the march reads the shared visibility and Bevy's density LUT, uses the
/// twin's `ray_span` and `cloud_term` (sky shafts), and the
/// WGSL `SunVisPass` matches `SunVisUniform` (fields and size).
#[test]
fn sun_visibility_passes_compile_and_keep_the_layout() {
    use bevy_render::render_resource::ShaderType;
    let fields = [
        "prev_clip_from_world", "camera", "max_distance", "forward", "samples", "sun_dir", "frame", "origin_shift", "history", "shadow_center",
        "cloud_shadow", "shadow_x", "history_valid", "shadow_y", "fog_start", "planet_center", "inner_radius", "far_map", "far_vis", "half_size",
        "full_size", "far_fade", "sky_end", "adaptive", "sky_reach", "cloud_base", "cloud_top", "cloud_mean", "fog",
    ];
    let rust_size = crate::sun_visibility::SunVisUniform::min_size().get();
    let mut failures = Vec::new();
    for (module, defs, needs) in [
        ("sf_atmos_bevy::shaders::sun_vis_march", &[][..], &["fn march", "sun_visibility(", "sample_density_lut", "fog_depths", "sample_count(", "sv.adaptive", "ray_span(", "cloud_term(", "sv.sky_reach", "sv.cloud_mean"][..]),
        ("sf_atmos_bevy::shaders::sun_vis_march", &["MULTISAMPLED"][..], &["fn march", "texture_depth_multisampled_2d"][..]),
        // BG-291: the resolve keeps the texel's scene distance and tests the history texel's kind.
        ("sf_atmos_bevy::shaders::sun_vis_resolve", &[][..], &["fn resolve", "clip_history2", "textureLoad(history", "vec4(value, c.z, 1.0)"][..]),
    ] {
        match compile(module, defs) {
            Ok(wgsl) => {
                failures.extend(needs.iter().filter(|n| !wgsl.contains(*n)).map(|n| format!("{module} {defs:?}: no {n}")));
                let (names, size) = struct_layout(&wgsl, "SunVisPass");
                if names != fields {
                    failures.push(format!("{module}: SunVisPass fields {names:?}"));
                }
                if size != rust_size {
                    failures.push(format!("{module}: SunVisPass size {size} vs Rust {rust_size}"));
                }
            }
            Err(e) => failures.push(e),
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// A2: the composite (with and without MSAA) still links and validates, reads `V_fog` (the
/// pass's result) behind its switch, keeps the LSO arm, and its `SunVisUse` matches
/// `SunVisUseUniform`. Sky shafts round 2: it masks the haze in front of a cloud with the key
/// aerial LUT behind `sun_vis.sky`.
#[test]
fn composite_reads_the_sun_visibility() {
    use bevy_render::render_resource::ShaderType;
    for defs in [&[][..], &["MULTISAMPLED"][..]] {
        let wgsl = compile("sf_atmos_bevy::shaders::cloud_composite", defs).unwrap_or_else(|e| panic!("{e}"));
        assert!(wgsl.contains("sun_vis_texture"), "{defs:?}: the fog's sun term reads the pass");
        assert!(wgsl.contains("shaft_occlusion"), "{defs:?}: the LSO arm stays");
        // BG-291: both reads go through the kind-aware taps.
        assert!(wgsl.contains("sun_vis_read(") && wgsl.contains("sun_vis_tap_weight("), "{defs:?}: read by the pixel's kind");
        assert!(!wgsl.contains("textureSampleLevel(sun_vis_texture"), "{defs:?}: no plain bilinear read of the half-res result");
        for name in ["aerial_key_lut", "sample_aerial_key(", "sample_aerial_view_lut(", "sun_vis.sky"] {
            assert!(wgsl.contains(name), "{defs:?}: the cloud-front mask uses {name}");
        }
        let (names, size) = struct_layout(&wgsl, "SunVisUse");
        assert_eq!(names, ["light_dir", "enabled", "sky"], "field order = SunVisUseUniform");
        assert_eq!(size, crate::sun_visibility::SunVisUseUniform::min_size().get(), "WGSL vs Rust size");
    }
}

/// CL-2 (clouds.md Design 2): the cloudscape density links into the trace and the shadow map (both
/// MSAA variants), reads its uniform switch, curl and functions; the WESL genus knots are
/// `sf_atmos::density2`'s (the twin), and the skip threshold its `FINE_SKIP`.
#[test]
fn cloud_density_v2_compiles_and_keeps_the_twin() {
    use sf_atmos::forms::{ALIGNED_SPREAD, FORM_COLUMNS, FORM_LAYERS, FORM_SIZE, GROWTH, MIN_SCALE};
    let mut failures = Vec::new();
    let jobs: [(&str, &[&str], &[&str]); 3] = [
        ("sf_atmos_bevy::shaders::cloud_trace", &[], &[".noise_v2", "cloud_base", "anvil_exponent", ".genus_extra", "erode_octave", "sharpen", "curl_texture", ".octave_weights", ".lod_base", ".lod_offsets", "form_texture", ".form_slots", ".form_cells", ".form_own", ".form_own_look"]),
        ("sf_atmos_bevy::shaders::cloud_trace", &["MULTISAMPLED"], &[".noise_v2", "sharpen"]),
        ("sf_atmos_bevy::shaders::cloud_shadow", &[], &[".noise_v2", ".shadow_softness", ".shadow2_steps", "cloud_base", "form_texture"]),
    ];
    for (module, defs, reads) in jobs {
        match compile(module, defs) {
            Ok(wgsl) => failures.extend(reads.iter().filter(|r| !wgsl.contains(*r)).map(|r| format!("{module} {defs:?}: never reads {r}"))),
            Err(e) => failures.push(e),
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));

    let common = include_str!("shaders/cloud_common.wesl");
    let vec4 = |k: [f32; 4]| format!("vec4({:?}, {:?}, {:?}, {:?})", k[0], k[1], k[2], k[3]);
    for (name, knots) in [
        ("PROFILE_STRATUS", sf_atmos::density2::PROFILE_STRATUS),
        ("PROFILE_STRATOCUMULUS", sf_atmos::density2::PROFILE_STRATOCUMULUS),
        ("PROFILE_CUMULUS", sf_atmos::density2::PROFILE_CUMULUS),
    ] {
        assert!(common.contains(&vec4(knots)), "cloud_profile carries {name} {}", vec4(knots));
    }
    let density = include_str!("shaders/cloud_density.wesl");
    assert!(density.contains(&format!("bm <= {:?}", sf_atmos::density2::FINE_SKIP)), "FINE_SKIP twin");
    let [lo, _] = sf_atmos::density2::ANVIL_BAND;
    assert!(common.contains(&format!("(h - {lo:?}) / 0.1")), "ANVIL_BAND twin (CL-7 anvil)");
    for twin in [
        format!("layer < {FORM_LAYERS}u"),
        format!("f32(slot % {FORM_COLUMNS}u)"),
        format!("f32(slot / {FORM_COLUMNS}u)"),
        format!("(clouds.form_slots + {}u) / {FORM_COLUMNS}u", FORM_COLUMNS - 1),
        format!("(1.0 + f * {}.0) / {}.0", FORM_SIZE[0] - 2, FORM_SIZE[0]),
        format!("(b.y - 0.5) * {ALIGNED_SPREAD:?}"),
        format!("(x * {:?} - rank) / {GROWTH:?}", 1.0 + GROWTH),
        format!("let scale = {MIN_SCALE:?} + {:?} * b.x", 1.0 - MIN_SCALE),
    ] {
        assert!(density.contains(&twin), "the sculpted forms' twin: {twin}");
    }
}

/// CL-4/5: the v2 lighting links into the trace (both MSAA variants) and reads its knobs, the
/// irradiance pass links and validates, and its altitudes and quadrature are `sf_atmos::light2`'s.
#[test]
fn cloud_lighting_v2_compiles_and_keeps_the_twin() {
    let mut failures = Vec::new();
    let jobs: [(&str, &[&str], &[&str]); 4] = [
        (
            "sf_atmos_bevy::shaders::cloud_trace",
            &[],
            &["cloud_irradiance", ".light_step0", ".crease", ".ambient_scale", ".powder_depth", ".silver_strong", "beer3", "in_scatter"],
        ),
        ("sf_atmos_bevy::shaders::cloud_trace", &["MULTISAMPLED"], &["cloud_irradiance", "beer3"]),
        ("sf_atmos_bevy::shaders::cloud_irradiance", &[], &["fn irradiance", "raymarch_atmosphere", "airglow"]),
        ("sf_atmos_bevy::shaders::cloud_irradiance_sum", &[], &["fn irradiance_sum", "textureLoad"]),
    ];
    for (module, defs, reads) in jobs {
        match compile(module, defs) {
            Ok(wgsl) => failures.extend(reads.iter().filter(|r| !wgsl.contains(*r)).map(|r| format!("{module} {defs:?}: never reads {r}"))),
            Err(e) => failures.push(e),
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
    let irr = include_str!("shaders/cloud_irradiance.wesl");
    let [bottom, top] = sf_atmos::light2::IRRADIANCE_HEIGHTS_M;
    assert!(irr.contains(&format!("select({top:?}, {bottom:?},")), "the pass's altitudes are IRRADIANCE_HEIGHTS_M");
    assert!(irr.contains(&format!("DIRECTIONS: u32 = {}u", sf_atmos::light2::IRRADIANCE_DIRECTIONS)), "IRRADIANCE_DIRECTIONS twin");
}

/// BG-16: the translucent media pass links and validates, reads the composite's fog column, the
/// aerial view LUT, the transmittance segment and its A/B switch, and runs one 8×8×1 group per tile
/// block and slice (`render.rs` `MEDIA_GROUP`); the composite fogs through the same shared column.
#[test]
fn translucent_media_compiles_and_shares_the_fog_column() {
    let wgsl = compile("sf_atmos_bevy::shaders::translucent_media", &[]).unwrap_or_else(|e| panic!("{e}"));
    for read in ["fog_column(", "froxel_fog(", "sample_aerial_view_lut", "sample_transmittance_lut_segment", "apply_hdr_ceiling", ".far_media", "textureLoad(scene_depth", "workgroupBarrier", "clouds_at(", "sun_vis_at(", "textureStore"] {
        assert!(wgsl.contains(read), "translucent_media never reads {read}");
    }
    let module = naga::front::wgsl::parse_str(&wgsl).expect("parses");
    let entry = module.entry_points.iter().find(|e| e.name == "media").expect("media entry point");
    assert_eq!(entry.workgroup_size, [crate::render::MEDIA_GROUP, crate::render::MEDIA_GROUP, 1], "workgroup vs MEDIA_GROUP");
    for defs in [&[][..], &["MULTISAMPLED"][..]] {
        let composite = compile("sf_atmos_bevy::shaders::cloud_composite", defs).unwrap_or_else(|e| panic!("{e}"));
        assert!(composite.contains("fog_column("), "the composite fogs through the shared column {defs:?}");
    }
}

/// BG-291, BG-293: both fog passes take the far weather through the one reader (`medium_to`), the march
/// links, and the trace adds it to the cloud colour on the old path only.
#[test]
fn far_weather_has_one_reader_and_leaves_the_cloud_colour() {
    let march = compile("sf_atmos_bevy::shaders::far_weather_march", &[]).unwrap_or_else(|e| panic!("{e}"));
    let (shape, depth) = (march.contains("storm_point"), march.contains("texture_depth"));
    assert!(shape && !depth, "the march takes the storm shape ({shape}) and no scene depth (reads one: {depth})");
    let module = naga::front::wgsl::parse_str(&march).expect("parses");
    assert_eq!(module.entry_points.iter().find(|e| e.name == "march").expect("march").workgroup_size, [crate::render::MEDIA_GROUP, crate::render::MEDIA_GROUP, 1]);
    for shader in ["translucent_media", "cloud_composite"] {
        let wgsl = compile(&format!("sf_atmos_bevy::shaders::{shader}"), &[]).unwrap_or_else(|e| panic!("{e}"));
        assert!(wgsl.matches("medium_to(").count() >= 3, "{shader}: the column to the surface and to the cloud");
        let source = if shader == "cloud_composite" { include_str!("shaders/cloud_composite.wesl") } else { include_str!("shaders/translucent_media.wesl") };
        assert!(!source.contains("far_weather_at(") && !source.contains(" fog_column("), "{shader} reads past the shared function");
    }
    let trace = include_str!("shaders/cloud_trace.wesl");
    assert!(trace.contains("let far_on = clouds.far_weather == 1u && clouds_on;") && trace.matches("clouds.far_weather").count() == 1, "the trace keeps the old path only");
    let t0 = format!("FAR_T0: f32 = {:?};", sf_atmos::storm::STORM_T0);
    assert!(include_str!("shaders/far_weather.wesl").contains(&t0), "{t0}");
}

/// Valley fog: the map and the march link, march as the twin does, and every reader of the fog takes it
/// (the shared column of solid and blended surfaces, the sun visibility, the froxels).
#[test]
fn every_fog_reader_takes_the_valley_fog() {
    use bevy_render::render_resource::ShaderType;
    let map = compile("sf_atmos_bevy::shaders::fog_map", &[]).unwrap_or_else(|e| panic!("{e}"));
    let march = compile("sf_atmos_bevy::shaders::valley_march", &[]).unwrap_or_else(|e| panic!("{e}"));
    assert!(march.contains("valley_segment(") && !march.contains("texture_depth"), "closed segments, no scene depth");
    assert_eq!(struct_layout(&map, "FogMap").1, crate::fog_map::FogMapUniform::min_size().get(), "FogMap layout");
    assert_eq!(struct_layout(&march, "ValleyMarch").1, crate::fog_map::ValleyMarchUniform::min_size().get(), "ValleyMarch layout");
    assert_eq!(2 * 3 + 1, sf_atmos::valley_fog::SPREAD_TAPS);
    assert!(include_str!("shaders/fog_map.wesl").contains("HALF_TAPS: i32 = 3;"), "SPREAD_TAPS twin");
    assert!(include_str!("shaders/fog_map.wesl").contains(&format!("FOG_LAYER: i32 = {};", sf_weather::MAP_LAYERS - 1)), "layer E");
    for (shader, reader) in [("cloud_composite", "valley_read("), ("translucent_media", "valley_read("), ("sun_vis_march", "valley_read("), ("froxel_inject", "valley_density(")] {
        let wgsl = compile(&format!("sf_atmos_bevy::shaders::{shader}"), &[]).unwrap_or_else(|e| panic!("{shader}: {e}"));
        assert!(wgsl.matches(reader).count() >= 2, "{shader} never takes the valley fog");
    }
}

/// The GPU side of the guard `sf_atmos::translucent` `blended_and_solid_get_the_same_medium`: both
/// passes call the shared fog column with a computed bank ratio (never a literal) and put the clouds
/// in it with the shared function; the media pass marches the banks and reads clouds and sun.
#[test]
fn blended_and_solid_surfaces_share_the_medium() {
    for (file, source) in [("translucent_media", include_str!("shaders/translucent_media.wesl")), ("cloud_composite", include_str!("shaders/cloud_composite.wesl"))] {
        let calls: Vec<&str> = source.split("= medium_to(").filter(|s| s.starts_with("fx,") || s.starts_with("froxels,")).collect();
        assert!(calls.len() == 2, "{file}: no medium_to call");
        for call in calls {
            let args: Vec<&str> = call.split(')').next().unwrap().split(',').map(str::trim).collect();
            assert_eq!(args[9], "ratio", "{file}: the bank modulation of medium_to({})", args.join(", "));
        }
        assert!(source.contains("= cloud_in_fog(full, front, "), "{file}: the clouds sit in the shared column");
    }
    let wgsl = compile("sf_atmos_bevy::shaders::translucent_media", &[]).unwrap_or_else(|e| panic!("{e}"));
    for read in ["fog_bank_mask(", "bank_step(", "clouds_before(", "sun_vis_at(", "sample_aerial_key("] {
        assert!(wgsl.contains(read), "translucent_media never reads {read}");
    }
    let (_, size) = struct_layout(&wgsl, "Media");
    assert_eq!(size, <crate::render::MediaUniform as bevy_render::render_resource::ShaderType>::min_size().get(), "Media layout");
}

/// The environment map's clouds: both passes link and validate, and the march is the trace's own.
#[test]
fn clouds_in_the_environment_map_compile() {
    let march = compile("sf_atmos_bevy::shaders::cloud_env", &[]).expect("cloud_env");
    for read in ["env_face", "march_low", "cloud_irradiance", "form_texture"] {
        assert!(march.contains(read), "cloud_env never reads {read}");
    }
    compile("sf_atmos_bevy::shaders::cloud_env_apply", &[]).expect("cloud_env_apply");
}
