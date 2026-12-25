//! Shader checks without a GPU or a picture (CONTRIBUTING "Tests and visual checks"): the real
//! modules are linked by `wesl` with each preset's shader defs, as Bevy's shader cache does
//! (`bevy_shader` `shader_cache.rs`), and validated by naga. Covered: the `StandardMaterial`
//! fragment of the vendored `bevy_pbr` (patch "SW" calling `sf_surface_bevy::view`), the
//! terrain main pass and the far proxies and impostors, with and without `SURFACE_WEATHER`.
//! Plus the binding numbers against the patch and the wet and puddle constants against the CPU
//! twin.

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

/// Module paths to files: the vendored Bevy crates and the workspace crates.
struct Files {
    constants: String,
}

impl Files {
    fn root(package: &str) -> Option<PathBuf> {
        let crates = PathBuf::from(CRATE).join("..");
        let vendor = crates.join("../vendor");
        match package {
            "bevy_pbr" | "bevy_render" | "bevy_core_pipeline" => Some(vendor.join(package).join("src")),
            "sf_surface_bevy" | "sf_terrain_bevy" | "sf_lod_bevy" | "sf_render_order_bevy" | "sf_bigworld_bevy" => Some(crates.join(package).join("src")),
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
            return Ok(Cow::Borrowed(&self.constants));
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
    compile_with(module, defs, true)
}

/// [`compile`], optionally without dead-code stripping (every declaration of the root module
/// is kept and validated, bindings no entry point reads yet included).
fn compile_with(module: &str, defs: &[&str], strip: bool) -> Result<String, String> {
    let mut parts = module.split("::");
    let path = ModulePath {
        origin: PathOrigin::Package(parts.next().unwrap().to_string()),
        components: parts.map(str::to_string).collect(),
    };
    let mut options = wesl::CompileOptions {
        imports: true,
        condcomp: true,
        visibility: false,
        strip,
        ..Default::default()
    };
    for d in defs {
        options.features.flags.insert((*d).to_string(), true.into());
    }
    let files = Files { constants: CONSTANTS.to_string() };
    let wgsl = wesl::compile(&path, &options, &files)
        .map_err(|e| format!("{module} {defs:?}: link: {}", e.diagnostic().render_plain()))?
        .to_string();
    let parsed = naga::front::wgsl::parse_str(&wgsl)
        .map_err(|e| format!("{module} {defs:?}: parse: {}", e.emit_to_string(&wgsl)))?;
    naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
        .validate(&parsed)
        .map_err(|e| format!("{module} {defs:?}: validate: {}", e.emit_to_string(&wgsl)))?;
    Ok(wgsl)
}

/// The forward main pass defs per preset (`bevyrrowind` Low / High / Ultra shapes: Low has no
/// SSAO, contact shadows or prepasses; High adds them, atmosphere and fog; Ultra the GI probes).
pub(crate) const LOW: &[&str] = &[
    "VERTEX_POSITIONS",
    "VERTEX_NORMALS",
    "VERTEX_UVS",
    "VERTEX_UVS_A",
    "VERTEX_TANGENTS",
    "VERTEX_OUTPUT_INSTANCE_INDEX",
];
pub(crate) const HIGH: &[&str] = &[
    "VERTEX_POSITIONS",
    "VERTEX_NORMALS",
    "VERTEX_UVS",
    "VERTEX_UVS_A",
    "VERTEX_TANGENTS",
    "VERTEX_OUTPUT_INSTANCE_INDEX",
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
    "STANDARD_MATERIAL_NORMAL_MAP",
    "STANDARD_MATERIAL_BASE_COLOR_TEXTURE",
    "MAY_DISCARD",
];

pub(crate) fn with(base: &[&'static str], extra: &[&'static str]) -> Vec<&'static str> {
    base.iter().chain(extra).copied().collect()
}

#[test]
fn shaders_compile_per_preset_with_and_without_surface_weather() {
    let mut failures = Vec::new();
    for (preset, base) in [("low", with(LOW, &[])), ("high", with(HIGH, &[])), ("ultra", with(HIGH, &["GI_PROBES"]))] {
        for sw in [false, true] {
            let defs = |extra: &[&'static str]| {
                let mut d = with(&base, extra);
                if sw {
                    d.push("SURFACE_WEATHER");
                }
                d
            };
            let jobs: [(&str, Vec<&str>); 5] = [
                ("bevy_pbr::render::pbr", defs(&[])),
                ("bevy_pbr::render::pbr", defs(&["SKINNED"])),
                ("sf_terrain_bevy::shaders::terrain", defs(&[])),
                ("sf_lod_bevy::shaders::proxy", defs(&[])),
                ("sf_lod_bevy::shaders::impostor", defs(&[])),
            ];
            for (module, d) in jobs {
                match compile(module, &d) {
                    // The layer is linked in exactly when the def is on.
                    Ok(wgsl) if wgsl.contains("apply_surface_layer") != sw => {
                        failures.push(format!("[{preset}] {module} {d:?}: layer linked = {}", !sw));
                    }
                    // Puddles and rings (W4) come with the layer; their level gate is the true
                    // surface: the terrain's height field, a mesh's face normal.
                    Ok(wgsl)
                        if sw
                            && (!wgsl.contains("rain_ripples")
                                || (module.contains("terrain") && !wgsl.contains("terrain_ground"))
                                || (module.contains("pbr") && !wgsl.contains("surface_face_up"))) =>
                    {
                        failures.push(format!("[{preset}] {module} {d:?}: puddles not linked"));
                    }
                    // Cover (W5b) samples the layer array with the caller's derivatives.
                    Ok(wgsl) if sw && !wgsl.contains("surface_apply_cover") => {
                        failures.push(format!("[{preset}] {module} {d:?}: cover not linked"));
                    }
                    Ok(_) => {}
                    Err(e) => failures.push(format!("[{preset}] {e}")),
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// The main pass links to the same text every time, the blended ground's modules included: a driver keys its shader
/// cache on the code, so a text that changes between launches makes every launch compile from nothing.
#[test]
fn the_main_pass_links_to_the_same_wgsl_every_time() {
    for defs in [with(HIGH, &["SURFACE_WEATHER"]), with(HIGH, &["SURFACE_WEATHER", "TERRAIN_BLEND"])] {
        let first = compile("bevy_pbr::render::pbr", &defs).unwrap_or_else(|e| panic!("{e}"));
        for run in 1..12 {
            let again = compile("bevy_pbr::render::pbr", &defs).unwrap_or_else(|e| panic!("{e}"));
            let at = first.lines().zip(again.lines()).position(|(a, b)| a != b);
            assert!(again == first, "{defs:?}: link {run} differs from the first at line {at:?}");
        }
    }
}

/// Object-terrain blending (vendored `bevy_pbr` patch "TB"): `pbr.wesl` links the ground's own surface exactly when
/// the def is on, per preset, with and without the weather layer, and validates; every ground binding then sits in
/// the view's group at the patch's number, and in the material's group without it.
#[test]
fn terrain_blend_links_per_preset_at_the_patch_bindings() {
    let bindings = [
        ("params", bevy_pbr::TERRAIN_BLEND_PARAMS_BINDING),
        ("height_clipmap", bevy_pbr::TERRAIN_BLEND_HEIGHT_BINDING),
        ("layer_id_clipmap", bevy_pbr::TERRAIN_BLEND_LAYER_ID_BINDING),
        ("layer_weight_clipmap", bevy_pbr::TERRAIN_BLEND_LAYER_WEIGHT_BINDING),
        ("macro_clipmap", bevy_pbr::TERRAIN_BLEND_MACRO_BINDING),
        ("macro_sampler", bevy_pbr::TERRAIN_BLEND_MACRO_SAMPLER_BINDING),
        ("albedo_height_array", bevy_pbr::TERRAIN_BLEND_ALBEDO_HEIGHT_BINDING),
        ("layer_sampler", bevy_pbr::TERRAIN_BLEND_LAYER_SAMPLER_BINDING),
        ("normal_array", bevy_pbr::TERRAIN_BLEND_NORMAL_BINDING),
        ("normal_clipmap", bevy_pbr::TERRAIN_BLEND_NORMAL_CLIPMAP_BINDING),
        ("normal_sampler", bevy_pbr::TERRAIN_BLEND_NORMAL_SAMPLER_BINDING),
        ("ao_roughness_array", bevy_pbr::TERRAIN_BLEND_AO_ROUGHNESS_BINDING),
    ];
    let declared = |wgsl: &str, group: u32, name: &str, binding: u32| {
        let module = naga::front::wgsl::parse_str(wgsl).expect("validated");
        module.global_variables.iter().any(|(_, v)| {
            v.name.as_deref().is_some_and(|n| n.contains(name)) && v.binding == Some(naga::ResourceBinding { group, binding })
        })
    };
    let mut failures = Vec::new();
    for (preset, base) in [("low", with(LOW, &[])), ("high", with(HIGH, &[])), ("ultra", with(HIGH, &["GI_PROBES"]))] {
        for weather in [&[][..], &["SURFACE_WEATHER"][..]] {
            for blend in [false, true] {
                let d = with(&with(&base, weather), if blend { &["TERRAIN_BLEND"] } else { &[] });
                match compile("bevy_pbr::render::pbr", &d) {
                    Ok(wgsl) => {
                        if wgsl.contains("terrain_surface") != blend {
                            failures.push(format!("[{preset}] {d:?}: ground linked = {}", !blend));
                        }
                        // A mesh projects the layers along its own normal, never only top-down (streaks on walls).
                        if wgsl.contains("sample_layer(") || wgsl.contains("sample_layer_triplanar(") != blend {
                            failures.push(format!("[{preset}] {d:?}: the mesh's projection of the layers"));
                        }
                        for (name, binding) in bindings {
                            if declared(&wgsl, 0, name, binding) != blend {
                                failures.push(format!("[{preset}] {d:?}: {name} at group 0 = {}", !blend));
                            }
                        }
                        println!("[{preset}] blend {blend} weather {}: {} sampled textures", !weather.is_empty(), wgsl.matches(": texture_").count());
                    }
                    Err(e) => failures.push(format!("[{preset}] {e}")),
                }
            }
        }
    }
    // The ground itself (its `specialize` strips the def) keeps its material group.
    let ground = compile("sf_terrain_bevy::shaders::terrain", &with(HIGH, &[])).unwrap_or_else(|e| panic!("{e}"));
    for (name, binding) in bindings {
        if !declared(&ground, 3, name, binding) {
            failures.push(format!("terrain.wesl: {name} not in the material group"));
        }
    }
    assert!(ground.contains("sample_layer("), "the ground keeps its own top-down projection and its cost");
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// SW-5d (vendored patch "fixed per-view LOD distance"): the visibility-range dither reads the
/// view's `lod_fixed_distance` and still links and validates, in the main pass and the prepass
/// (the shelter, canopy and precipitation maps draw with the prepass shaders).
#[test]
fn dithered_lods_link_with_the_fixed_lod_distance() {
    let mut failures = Vec::new();
    for module in ["bevy_pbr::render::mesh", "bevy_pbr::prepass::prepass"] {
        let d = with(HIGH, &["VISIBILITY_RANGE_DITHER"]);
        match compile(module, &d) {
            Ok(wgsl) if !wgsl.contains("lod_fixed_distance") => failures.push(format!("{module}: fixed distance not read")),
            Ok(_) => {}
            Err(e) => failures.push(e),
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// The view module on its own, nothing stripped: every binding (the W5a cover array and its
/// sampler too, read by the cover since W5b) is declared with a type naga accepts, and
/// the module links with and without the def set of a lit pass.
#[test]
fn view_module_declares_every_binding() {
    for defs in [with(HIGH, &[]), with(HIGH, &["SURFACE_WEATHER"])] {
        let wgsl = compile_with("sf_surface_bevy::view", &defs, false).unwrap_or_else(|e| panic!("{e}"));
        for decl in ["var surface_cover: texture_2d_array<f32>", "var surface_cover_sampler: sampler", "var surface_trail: texture_2d<f32>", "var surface_trail_previous: texture_2d<f32>", "var surface_prints: texture_2d<f32>"] {
            assert!(wgsl.contains(decl), "{decl} missing:\n{wgsl}");
        }
    }
}

/// The sky visibility passes link, and their terrain slots are the terrain's own (`common.wesl`). Every
/// lit material of a view with surface weather reads the result.
#[test]
fn sky_visibility_links_and_matches_the_terrain() {
    compile_with("sf_surface_bevy::sky_visibility", &[], false).unwrap_or_else(|e| panic!("{e}"));
    let terrain = include_str!("../../sf_terrain_bevy/src/shaders/common.wesl");
    let ours = include_str!("sky_visibility.wesl");
    let value = |src: &str, name: &str| {
        let line = src.lines().find(|l| l.starts_with(&format!("const {name}:"))).unwrap_or_else(|| panic!("{name}"));
        line.split('=').nth(1).unwrap().split(';').next().unwrap().trim().to_string()
    };
    for name in ["P_CAMERA", "P_ORIGIN", "P_VALID", "P_HEIGHT", "HEIGHT_LEVELS", "SIZE"] {
        assert_eq!(value(ours, name), value(terrain, name), "{name}");
    }
    for module in ["bevy_pbr::render::pbr", "sf_terrain_bevy::shaders::terrain", "sf_lod_bevy::shaders::proxy"] {
        for sw in [false, true] {
            let wgsl = compile(module, &with(HIGH, if sw { &["SURFACE_WEATHER"] } else { &[] })).unwrap_or_else(|e| panic!("{e}"));
            assert_eq!(wgsl.contains("surface_sky_visibility"), sw, "{module}");
        }
    }
}

/// `view.wesl`'s bindings are the ones the `bevy_pbr` patch puts in the mesh view layout.
#[test]
fn view_bindings_match_the_bevy_pbr_patch() {
    let wgsl = include_str!("view.wesl");
    let binding = |name: &str| -> u32 {
        let line = wgsl
            .lines()
            .find(|l| l.starts_with("@group(0) @binding(") && l.contains(&format!(" {name}:")))
            .unwrap_or_else(|| panic!("{name}"));
        line["@group(0) @binding(".len()..].split(')').next().unwrap().parse().unwrap()
    };
    assert_eq!(
        [
            binding("surface_uniform"),
            binding("surface_cells"),
            binding("surface_shelter"),
            binding("surface_noise"),
            binding("surface_sampler"),
            binding("surface_shelter_sampler"),
            binding("surface_far_shelter"),
            binding("surface_cover"),
            binding("surface_cover_sampler"),
            binding("surface_trail"),
            binding("surface_trail_previous"),
            binding("surface_sky"),
            binding("surface_prints"),
        ],
        [
            bevy_pbr::SURFACE_WEATHER_UNIFORM_BINDING,
            bevy_pbr::SURFACE_WEATHER_CELLS_BINDING,
            bevy_pbr::SURFACE_WEATHER_SHELTER_BINDING,
            bevy_pbr::SURFACE_WEATHER_NOISE_BINDING,
            bevy_pbr::SURFACE_WEATHER_SAMPLER_BINDING,
            bevy_pbr::SURFACE_WEATHER_SHELTER_SAMPLER_BINDING,
            bevy_pbr::SURFACE_WEATHER_CANOPY_BINDING,
            bevy_pbr::SURFACE_WEATHER_COVER_BINDING,
            bevy_pbr::SURFACE_WEATHER_COVER_SAMPLER_BINDING,
            bevy_pbr::SURFACE_WEATHER_TRAIL_BINDING,
            bevy_pbr::SURFACE_WEATHER_TRAIL_PREVIOUS_BINDING,
            bevy_pbr::SURFACE_WEATHER_SKY_BINDING,
            bevy_pbr::SURFACE_WEATHER_PRINTS_BINDING,
        ]
    );
}

/// The wet constants in `layer.wesl` and the shared rain rings (`sf_render_order_bevy::rain_rings`,
/// R1) are the CPU twin's (`sf_surface::layer`).
#[test]
fn wet_constants_match_the_cpu_twin() {
    let wgsl = include_str!("layer.wesl");
    let rings = include_str!("../../sf_render_order_bevy/src/rain_rings.wesl");
    for (name, value) in sf_surface::layer::SHADER_CONSTANTS {
        let decl = format!("const {name}: f32 = ");
        let line = wgsl
            .lines()
            .chain(rings.lines())
            .find(|l| l.starts_with(&decl))
            .unwrap_or_else(|| panic!("{name} in layer.wesl or rain_rings.wesl"));
        let v: f32 = line.split('=').nth(1).unwrap().trim().trim_end_matches(';').parse().unwrap();
        assert!((v - value).abs() < 1e-6, "{name}: wgsl {v}, rust {value}");
    }
    assert!(
        wgsl.contains("return (1.0 - metallic) * saturate((perceptual_roughness - POROSITY_ROUGH_LOW) / POROSITY_ROUGH_SPAN);"),
        "the porosity formula is sf_surface::layer::porosity's"
    );
}

/// The trail ring pass (W6a) parses and validates as naga reads it, and its uniform is the
/// size `sf_surface::trail::TrailPass::slots` packs (the stamp array's length is `MAX_STAMPS`).
#[test]
fn trail_pass_compiles_and_matches_the_cpu_twin() {
    let src = include_str!("trail.wgsl");
    let module = naga::front::wgsl::parse_str(src).unwrap_or_else(|e| panic!("{}", e.emit_to_string(src)));
    naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
        .validate(&module)
        .unwrap_or_else(|e| panic!("{e:?}"));
    let params = module.types.iter().find(|(_, t)| t.name.as_deref() == Some("TrailParams")).expect("TrailParams");
    let naga::TypeInner::Struct { span, .. } = params.1.inner else { panic!("TrailParams is a struct") };
    assert_eq!(span as usize, sf_surface::trail::PARAM_SLOTS * 16);
    assert!(src.contains(&format!("stamps: array<Stamp, {}>", sf_surface::trail::MAX_STAMPS)));
    // The press spread's tap layout (GC-T3) is the twin's.
    assert!(src.contains(&format!("const SPREAD_TAPS: u32 = {}u;", sf_surface::deform::SPREAD_TAPS)));
    assert!(src.contains(&format!("const SPREAD_REACH: f32 = {:?};", sf_surface::deform::SPREAD_REACH)));
    // The layer's lip height is the twin's (the debug view scales by it).
    let layer = include_str!("layer.wesl");
    assert!(layer.contains(&format!("const TRAIL_LIP_HEIGHT: f32 = {:?};", sf_surface::trail::LIP_HEIGHT)));
}

/// GC-M3: the press reader (`surface_press_at`, via `surface_press_now` / `surface_press_then`) links and
/// validates in the view module, gates on the placement (`place.z`, `cells.z`), never on the depth `place.w`
/// (the press-only ring sits at depth 0), reads A with the ring's edge fade; `surface_ring_at` keeps its depth
/// gate. These are the lines `tests.rs` `the_press_reads_on_the_press_only_ring` transcribes; the press floor
/// is the twin's.
#[test]
fn press_reader_reads_the_press_only_ring() {
    for defs in [with(HIGH, &["SURFACE_WEATHER"]), with(HIGH, &["SURFACE_WEATHER_PREPASS"])] {
        let wgsl = compile_with("sf_surface_bevy::view", &defs, false).unwrap_or_else(|e| panic!("{e}"));
        // The root module keeps its names; the imported layer functions come mangled, the name inside.
        for f in ["fn surface_press_now(", "fn surface_press_then(", "surface_press_slope_at(", "surface_press_at(", "surface_ring_lookup("] {
            assert!(wgsl.contains(f), "{f} missing");
        }
    }
    let layer = include_str!("layer.wesl");
    let body = |name: &str| layer.split(&format!("fn {name}(")).nth(1).unwrap().split("\n}\n").next().unwrap().to_owned();
    let lookup = body("surface_ring_lookup");
    assert!(lookup.contains("if place.z <= 0.0 || n <= 0.0 {"));
    assert!(lookup.contains("let t = (xz - place.xy) * place.z;"));
    assert!(lookup.contains("let edge_m = min(min(t.x, n - t.x), min(t.y, n - t.y)) / place.z;"));
    assert!(lookup.contains(&format!("let fade = saturate((edge_m - {:?}) / TRAIL_EDGE_FADE_M);", crate::trail::RING_EDGE_MARGIN_M)));
    assert!(lookup.contains("return vec3((t + vec2<f32>(cells.xy)) / n, fade);"));
    let press = body("surface_press_at");
    assert!(press.contains("return textureSampleLevel(trail, samp, l.xy, 0.0).w * l.z;"));
    for b in [&lookup, &press, &body("surface_press_slope_at")] {
        assert!(!b.contains("place.w"), "the press ignores the depth:\n{b}");
    }
    assert!(body("surface_ring_at").contains("if place.w <= 0.0 {"), "the ring's R/G/B keep the depth gate");
    assert!(layer.contains(&format!("const TRAIL_EDGE_FADE_M: f32 = {:?};", crate::trail::RING_EDGE_FADE_M)));
    assert!(layer.contains(&format!("const TRAIL_PRESS_FLOOR: f32 = {:?};", sf_surface::trail::PRESS_FLOOR)));
}

/// GC-T1: the pass runs on the frames that release press decay, for the bound after the last
/// press stamp (`sf_surface::trail::press_bound` recovery times), then stops with nothing else
/// to do; the press sits in the header slot `TrailPass::slots` packs it in.
#[test]
#[allow(clippy::cast_precision_loss)]
fn trail_pass_runs_until_the_press_has_decayed() {
    use sf_surface::trail::{HEADER_SLOTS, PRESS_STEP, Press, PressClock, press_bound};
    let src = include_str!("trail.wgsl");
    let press_slot = src.find("    press: vec4<f32>,").expect("TrailParams.press");
    assert!(src.find("    ground: vec4<f32>,").unwrap() < press_slot && press_slot < src.find("    stamps: array").unwrap());
    assert_eq!(HEADER_SLOTS, 8, "window, mins, counts, shape, capture, slab, ground, press");
    let (dt, recovery) = (1.0 / 120.0, 2.0);
    let held = bevy_math::IVec2::new(3, -4);
    let mut frame = crate::TrailFrame { on: true, new_min: held, ..Default::default() };
    assert!(!frame.has_work(Some(held)), "an idle ring does nothing");
    assert!(frame.has_work(None) && frame.has_work(Some(held + 1)), "a moved window is work");
    let mut clock = PressClock::default();
    clock.advance(dt, recovery, true);
    let (mut runs, mut last_run) = (0, 0);
    for i in 1..3000 {
        frame.press = Press { dt_s: clock.advance(dt, recovery, false), recovery_s: recovery, radius_m: 0.35 };
        if frame.has_work(Some(held)) {
            runs += 1;
            last_run = i;
        }
    }
    let bound_s = press_bound() * recovery;
    let stopped_s = last_run as f32 * dt;
    assert!(stopped_s >= bound_s && stopped_s <= bound_s + PRESS_STEP * recovery + dt, "stopped at {stopped_s} s, bound {bound_s} s");
    // At most every frame, at least once per step.
    assert!(runs <= last_run && runs as f32 >= bound_s / (PRESS_STEP * recovery + dt), "{runs} runs");
}

/// SW-5: the exposure pack pass parses and validates as naga reads it, its uniform is the size
/// `exposure::params` packs, its modes are `ExposureMode::code`'s, and its cover ramp and edge
/// fade are the layer's (the pack's fresh value is what the layer shows once the lag is gone).
/// The layer reads the pack: heights in R and G, the lag in B (`surface_exposure`).
#[test]
fn exposure_pass_compiles_and_matches_the_layer() {
    use crate::exposure::Undersides;
    use sf_surface::view::ExposureMode;
    let src = include_str!("exposure.wgsl");
    let module = naga::front::wgsl::parse_str(src).unwrap_or_else(|e| panic!("{}", e.emit_to_string(src)));
    naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
        .validate(&module)
        .unwrap_or_else(|e| panic!("{e:?}"));
    let params = module.types.iter().find(|(_, t)| t.name.as_deref() == Some("ExposureParams")).expect("ExposureParams");
    let naga::TypeInner::Struct { span, .. } = params.1.inner else { panic!("ExposureParams is a struct") };
    assert_eq!(span as usize, crate::exposure::PARAM_BYTES);
    for (name, mode) in [("MODE_FRESH", ExposureMode::Fresh), ("MODE_CARRY", ExposureMode::Carry(bevy_math::IVec2::ZERO)), ("MODE_EASE", ExposureMode::Ease)] {
        assert!(src.contains(&format!("const {name}: i32 = {};", mode.code())), "{name}");
    }
    for (name, u) in [("NONE", Undersides::None), ("SOLID", Undersides::Solid), ("MAP", Undersides::Map)] {
        assert!(src.contains(&format!("const UNDERSIDE_{name}: f32 = {:?};", u.code())), "{name}");
    }
    let layer = include_str!("layer.wesl");
    for name in ["SHELTER_NEAR_M", "SHELTER_FULL_M", "SHELTER_FADE_START"] {
        let line = |s: &str| s.lines().find(|l| l.starts_with(&format!("const {name}: f32 = "))).map(str::to_owned);
        assert_eq!(line(src), line(layer), "{name}");
        assert!(line(src).is_some(), "{name}");
    }
    assert!(layer.contains("textureGather(1, pack, shelter_sampler, uv + shift) - height"), "leaves from the pack's G");
    assert!(layer.contains("textureGather(1, pack, shelter_sampler, uv) - height"), "the far level's leaves from its G");
    assert!(layer.contains("textureGather(2, pack, shelter_sampler, uv)"), "the lag from the pack's B");
    assert!(layer.contains("return vec3(now, eased * below_top, edge);"), "the lag eases what lies under the top only");
    // SW-5e: the hand-over is `sf_surface::view::shown_exposure` in the layer and the pass, and
    // the fade start is the CPU twin's.
    assert!(layer.contains("return saturate(mix(near.x, outer, near_fade) + near.y);"));
    assert!(layer.contains("outer = saturate(mix(f.x, 1.0, smoothstep(SHELTER_FADE_START, 1.0, f.z)) + f.y);"));
    assert!(src.contains("shown = v.a + (outer - v.a) * fade_of(src, n) + v.b;"));
    assert!(src.contains("let now = fresh + (outer - fresh) * fade_of(a, n);"));
    assert!(src.contains("shown[k] = v.a + (1.0 - v.a) * fade_of(c, m.x) + v.b;"));
    assert!(src.contains(&format!("const SHELTER_FADE_START: f32 = {:?};", sf_surface::view::SHELTER_FADE_START)));
}

/// W6b: the terrain's main pass and prepass displace by one function (`common::terrain_raise`
/// over `view::surface_raise_at`), linked exactly when their surface weather def is on, so depth
/// and motion vectors match the drawn surface; shadow views (no def) stay undisplaced.
#[test]
fn terrain_passes_share_one_displacement() {
    fn body(wgsl: &str) -> Option<&str> {
        // The linker may mangle the name: the first `fn` line naming it.
        let start = wgsl.match_indices("fn ").map(|(i, _)| i).find(|&i| wgsl[i..].lines().next().is_some_and(|l| l.contains("terrain_raise(")))?;
        let end = start + wgsl[start..].find("\n}\n")?;
        Some(&wgsl[start..end])
    }
    let prepass: &[&'static str] = &["DEPTH_PREPASS", "MOTION_VECTOR_PREPASS", "NORMAL_PREPASS", "PREPASS_FRAGMENT"];
    let main = compile("sf_terrain_bevy::shaders::terrain", &with(HIGH, &["SURFACE_WEATHER"])).unwrap_or_else(|e| panic!("{e}"));
    let pre = compile("sf_terrain_bevy::shaders::terrain_prepass", &with(prepass, &["SURFACE_WEATHER_PREPASS"]))
        .unwrap_or_else(|e| panic!("{e}"));
    let (a, b) = (body(&main).expect("main pass displaces"), body(&pre).expect("prepass displaces"));
    assert_eq!(a, b, "one displacement function");
    assert!(pre.contains("previous_world_position"), "motion vectors from last frame's surface");
    for (module, defs) in [
        ("sf_terrain_bevy::shaders::terrain", with(HIGH, &[])),
        ("sf_terrain_bevy::shaders::terrain_prepass", with(prepass, &[])),
        ("sf_terrain_bevy::shaders::terrain_prepass", vec!["DEPTH_PREPASS", "UNCLIPPED_DEPTH_ORTHO_EMULATION"]),
    ] {
        let wgsl = compile(module, &defs).unwrap_or_else(|e| panic!("{e}"));
        assert!(body(&wgsl).is_none(), "{module} {defs:?}: displaced without surface weather");
    }
}

/// SW-5b: in the terrain's linked main pass with surface weather on, accumulation reads the
/// undisplaced ground normal (`SurfaceInput.ground_n`, the fragment's normal before
/// `raised_normal`): the cover slope, every sky exposure lookup and the wet facing, never the
/// camera-faded raised `world_normal` (that stays the lighting normal).
#[test]
fn terrain_accumulates_on_the_undisplaced_ground() {
    fn body<'a>(wgsl: &'a str, name: &str) -> &'a str {
        let start = wgsl
            .match_indices("fn ")
            .map(|(i, _)| i)
            .find(|&i| wgsl[i..].lines().next().is_some_and(|l| l.contains(&format!("{name}("))))
            .unwrap_or_else(|| panic!("fn {name} linked"));
        let end = start + wgsl[start..].find("\n}\n").expect("fn end");
        &wgsl[start..end]
    }
    let main = compile("sf_terrain_bevy::shaders::terrain", &with(HIGH, &["SURFACE_WEATHER"])).unwrap_or_else(|e| panic!("{e}"));
    let layer = body(&main, "apply_surface_layer");
    let calls = |f: &str| layer.lines().filter(|l| l.contains(&format!("{f}("))).map(str::trim).collect::<Vec<_>>();
    for (f, min) in [("surface_exposure", 2), ("surface_facing_wet", 1), ("surface_cover_up", 1)] {
        let lines = calls(f);
        assert!(lines.len() >= min, "{f}: {lines:?}");
        for l in lines {
            assert!(l.contains("ground_n") && !l.contains("world_normal"), "{f} reads the ground normal: {l}");
        }
    }
    for l in calls("surface_cover_up") {
        assert!(l.contains("ground_n.y,"), "the cover slope's base is the ground's up: {l}");
    }
    let frag = body(&main, "fragment");
    let ground = frag.find("let n_ground = ").expect("the fragment keeps the undisplaced normal");
    let raise = frag.find("raised_normal(").expect("the raise tilts the lighting normal");
    assert!(ground < raise, "n_ground is taken before the raise");
    assert!(frag.contains(".ground_n = n_ground;"), "the layer's ground normal is the undisplaced one");
    assert!(frag.contains(".level_up = n_ground.y;"), "the puddle gate on the undisplaced ground");
    // Statics: the geometric normal is their ground (no raise).
    let view = include_str!("view.wesl");
    assert!(view.contains("s.ground_n = pbr.world_normal;"));
}

/// SW-6: the raise's bury, filter width and prefilter level in `layer.wesl` are the CPU twin's
/// (`sf_surface::layer::{cover_bury, bury_gain, raise_filter_m, prefilter_level}`; the slope
/// bound is tested there, `raise_tests.rs`), the raise's tops read the drift at that level and the
/// look's mean, and the noise atlas carries the mip chain the level needs.
#[test]
fn raise_filter_matches_the_cpu_twin() {
    let wgsl = include_str!("layer.wesl");
    let body = |name: &str| wgsl.split(&format!("fn {name}(")).nth(1).unwrap().split("\n}\n").next().unwrap().to_owned();
    assert!(body("surface_cover_bury").contains("return smoothstep(0.0, 1.0, (amount - t) / (1.0 - min(t, COVER_TOP_MAX)));"));
    assert!(body("surface_bury_gain").contains("return 1.5 / (1.0 - COVER_TOP_MAX);"));
    let filter = body("surface_raise_filter_m");
    assert!(filter.contains(
        "let budget = tan_repose / (depth * surface_bury_gain() * sqrt(2.0)) - (1.0 - COVER_HEIGHT_MIX) / base_texel_m;"
    ));
    assert!(filter.contains("select(COVER_DRIFT_TILE_M, COVER_DRIFT / budget, budget * COVER_DRIFT_TILE_M > COVER_DRIFT)"));
    assert!(filter.contains("return max(w, min_m);"));
    let level = body("surface_prefilter_level");
    assert!(level.contains("let m = floor(log2(w_m / texel0_m));"));
    assert!(level.contains("return m + 2.0 * (1.0 - texel0_m * exp2(m) / w_m);"));
    let tops = body("surface_raise_tops");
    assert!(tops.contains("surface_prefilter_level(filter_m, COVER_DRIFT_TILE_M / f32(textureDimensions(noise).x))"));
    assert!(tops.contains("surface_cover_drift_at(noise, samp, xz, level)"));
    assert!(tops.contains("surface_cover_look_mean(cover, cover_sampler, u.cover_uv.xy, COVER_SNOW)"));
    assert_eq!(sf_surface::layer::bury_gain().to_bits(), (1.5 / (1.0 - sf_surface::layer::COVER_TOP_MAX)).to_bits());
    let view = include_str!("view.wesl");
    assert!(view.contains("return surface_raise_filter_m(depth, tan_repose, min_m, base_texel_m);"));
    let n = sf_surface::view::NOISE_SIZE as usize;
    let texels: usize = (0..=n.trailing_zeros()).map(|l| (n >> l) * (n >> l)).sum();
    assert_eq!(sf_surface::view::noise_atlas_mips().len(), texels);
}

/// GC-3d2: the ring pass runs once per frame in the root `RenderGraph` schedule before
/// `camera_driver`, in [`crate::TrailPassSystems`] (blades order their generate after it), and
/// [`crate::TrailViews`] is published after the rings flip, before the views bind them. Source
/// check (as the shader checks): the order is not observable without a GPU.
#[test]
fn trail_pass_runs_before_every_camera() {
    let squash = |s: &str| s.split_whitespace().collect::<String>();
    let trail = squash(&std::fs::read_to_string(PathBuf::from(CRATE).join("src/trail.rs")).expect("trail.rs"));
    assert!(trail.contains("RenderGraph,trail_pass.in_set(TrailPassSystems).in_set(RenderGraphSystems::Render).before(camera_driver),"));
    assert!(!trail.contains("Core3d"), "the ring pass no longer runs inside a camera's graph");
    let lib = squash(&std::fs::read_to_string(PathBuf::from(CRATE).join("src/lib.rs")).expect("lib.rs"));
    assert!(lib.contains("(trail::extract,trail::publish_views,prints::extract,exposure::extract,sky_visibility::extract,render::extract_view).chain()"));
}

/// WT-4a (`water-translucents.md`): the kick-up draw links `view_fog` (the water's fog while the
/// view is in it, else the froxel fog) and validates, with and without the depth prepass (its soft
/// edge) and the range dither, on every preset.
#[test]
fn kickup_links_the_view_fog() {
    let mut failures = Vec::new();
    for base in [LOW, HIGH] {
        for extra in [&["MESH_PIPELINE"][..], &["MESH_PIPELINE", "VISIBILITY_RANGE_DITHER"]] {
            let defs = with(base, extra);
            match compile("sf_surface_bevy::kickup", &defs) {
                Ok(wgsl) if !wgsl.contains("view_medium_length") || !wgsl.contains("froxel_fog_lookup") => {
                    failures.push(format!("kickup {defs:?}: view_fog not linked"));
                }
                Ok(_) => {}
                Err(e) => failures.push(e),
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// BG-296 P2: the puddles' level, shoreline and relief in the shaders are the CPU twin's (`sf_surface::layer`
/// `puddle_level`, `puddle_soft`, `relief_soft`, `relief_share`); objects keep their own height and the whole
/// film; the ground computes its relief only while puddles can stand on it, with no texture fetch.
#[test]
fn puddle_level_matches_the_cpu_twin() {
    let layer = include_str!("layer.wesl");
    for line in [
        "let cap = level_cap + BASIN_FLOOD * saturate((basin - flood_start) / BASIN_FULL_M);",
        "let level = flat * min((pool - 1.0 + PUDDLE_REACH * p) / PUDDLE_DEPTH, cap);",
        "return smoothstep(0.0, PUDDLE_EDGE + 2.0 * soft, level - height + soft);",
        "return saturate(max(min(a, b), max(a, b) / RELIEF_ANISOTROPY) / filter_m);",
        "select(1.0, u.puddle.z, s.surface_class == CLASS_TERRAIN)",
    ] {
        assert!(layer.contains(line), "{line}");
    }
    assert!(include_str!("view.wesl").contains("s.relief = s.height;"), "objects: unchanged");
    let ground = include_str!("../../sf_terrain_bevy/src/shaders/surface.wesl");
    assert!(ground.contains(&format!("const RELIEF_MIN: f32 = {:?};", sf_surface::layer::RELIEF_MIN)));
    let block = ground.split("if want_relief {").nth(1).unwrap().split("relief = mix(0.5, max(0.5 + 0.5 * rise / max(range, RELIEF_MIN), 0.0), near);").next().unwrap();
    assert!(block.len() < 900 && !block.contains("texture"), "the relief is arithmetic on what is already read");
    assert!(include_str!("../../sf_terrain_bevy/src/shaders/blend.wesl").contains("dist, lod, shade, false);"));
}

/// C3: every terrain pass displaces by the ground window (`common::ground_window_at`, layer 3) when the material's
/// `GROUND_WINDOW` def is on: the main pass (vertex and the normal tilt in the fragment) and the prepass in its
/// depth, normal+motion and shadow forms; without the def no ground window links.
#[test]
fn ground_window_links_in_every_terrain_pass() {
    fn body<'a>(wgsl: &'a str, name: &str) -> Option<&'a str> {
        let start = wgsl
            .match_indices("fn ")
            .map(|(i, _)| i)
            .find(|&i| wgsl[i..].lines().next().is_some_and(|l| l.contains(&format!("{name}("))))?;
        let end = start + wgsl[start..].find("\n}\n")?;
        Some(&wgsl[start..end])
    }
    let prepass: &[&'static str] = &["DEPTH_PREPASS", "MOTION_VECTOR_PREPASS", "NORMAL_PREPASS", "PREPASS_FRAGMENT"];
    let jobs: [(&str, Vec<&str>); 5] = [
        ("sf_terrain_bevy::shaders::terrain", with(HIGH, &["GROUND_WINDOW"])),
        ("sf_terrain_bevy::shaders::terrain", with(HIGH, &["GROUND_WINDOW", "SURFACE_WEATHER"])),
        ("sf_terrain_bevy::shaders::terrain_prepass", with(prepass, &["GROUND_WINDOW"])),
        ("sf_terrain_bevy::shaders::terrain_prepass", with(&["DEPTH_PREPASS"], &["GROUND_WINDOW"])),
        ("sf_terrain_bevy::shaders::terrain_prepass", with(&["DEPTH_PREPASS", "UNCLIPPED_DEPTH_ORTHO_EMULATION"], &["GROUND_WINDOW"])),
    ];
    for (module, defs) in jobs {
        let wgsl = compile(module, &defs).unwrap_or_else(|e| panic!("{e}"));
        let at = body(&wgsl, "ground_window_at").unwrap_or_else(|| panic!("{module} {defs:?}: ground_window_at not linked"));
        assert!(at.contains("P_GROUND") && at.contains("ground_delta"), "the window reads its frame and delta:\n{at}");
        let vertex = body(&wgsl, "vertex").expect("vertex");
        if module.ends_with("::terrain") {
            assert!(vertex.contains("ground_window_at("), "main vertex adds the delta:\n{vertex}");
            let frag = body(&wgsl, "fragment").expect("fragment");
            let want = if defs.contains(&"SURFACE_WEATHER") { 2 } else { 1 };
            assert_eq!(frag.matches("raised_normal(").count(), want, "main fragment tilts the normal by the raise and the ground window");
        } else {
            assert!(vertex.matches("ground_window_at(").count() >= 2, "prepass displaces now and last frame (motion vectors):\n{vertex}");
        }
    }
    // Without the def, the ground window (and its material bindings) are not linked.
    for (module, defs) in [
        ("sf_terrain_bevy::shaders::terrain", with(HIGH, &[])),
        ("sf_terrain_bevy::shaders::terrain_prepass", with(prepass, &[])),
    ] {
        let wgsl = compile(module, &defs).unwrap_or_else(|e| panic!("{e}"));
        assert!(body(&wgsl, "ground_window_at").is_none(), "{module} {defs:?}: linked without the def");
    }
}

/// The far forest (big-world-rendering.md "T2 in the terrain"): under the ground material's `CANOPY` def every terrain
/// pass links and validates, the prepass and shadow passes raise the ground by the main pass's own function; without the
/// def nothing of it is linked.
#[test]
fn the_canopy_links_in_every_terrain_pass_and_only_under_its_def() {
    const MAIN: &str = "sf_terrain_bevy::shaders::terrain";
    const PREPASS: &str = "sf_terrain_bevy::shaders::terrain_prepass";
    let prepass: &[&'static str] = &["DEPTH_PREPASS", "MOTION_VECTOR_PREPASS", "NORMAL_PREPASS", "PREPASS_FRAGMENT"];
    let shadow: &[&'static str] = &["DEPTH_PREPASS", "UNCLIPPED_DEPTH_ORTHO_EMULATION"];
    let ground: &[&'static str] = &["GROUND_WINDOW"];
    let jobs: [(&str, Vec<&'static str>); 8] = [
        (MAIN, with(LOW, ground)),
        (MAIN, with(HIGH, ground)),
        (MAIN, with(HIGH, &["GROUND_WINDOW", "SURFACE_WEATHER"])),
        (MAIN, with(HIGH, &["GROUND_WINDOW", "SAND_LOOK", "SURFACE_WEATHER"])),
        (PREPASS, with(prepass, ground)),
        (PREPASS, with(prepass, &["GROUND_WINDOW", "SURFACE_WEATHER_PREPASS"])),
        (PREPASS, with(&["DEPTH_PREPASS"], ground)),
        (PREPASS, with(shadow, ground)),
    ];
    let lift = |wgsl: &str| {
        let start = wgsl.match_indices("fn ").map(|(i, _)| i).find(|&i| wgsl[i..].lines().next().is_some_and(|l| l.contains("canopy_lift(")));
        let start = start.expect("canopy_lift linked");
        wgsl[start..start + wgsl[start..].find("\n}").expect("its end")].to_string()
    };
    let mut lifts = std::collections::BTreeSet::new();
    for (module, defs) in jobs {
        let on = compile(module, &with(&defs, &["CANOPY"])).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(on.contains("canopy_surface("), module == MAIN, "{module} {defs:?}: only the main pass shades");
        lifts.insert(lift(&on));
        let off = compile(module, &defs).unwrap_or_else(|e| panic!("{e}"));
        // (Surface weather has a `canopy` of its own: the shelter above a point.)
        for name in ["P_CANOPY", "canopy_cover", "canopy_crowns", "canopy_at", "canopy_lift", "canopy_surface"] {
            assert!(on.contains(name) || (name == "canopy_crowns" || name == "canopy_surface") && module == PREPASS, "{module} {defs:?}: {name}");
            assert!(!off.contains(name), "{module} {defs:?}: {name} linked without the def");
        }
    }
    assert_eq!(lifts.len(), 1, "one lift in every pass: {lifts:?}");
}

/// C4: sand layers take Swash's sand look in the terrain material (`terrain_sand.wesl` verbatim, `terrain_sand_fit.wesl`
/// glue, `SAND_LOOK` with the material's bindings 117-123, wet state from `GROUND_WINDOW`), with and without surface
/// weather; without the defs none of it links. The bake shader and the look library validate whole (every function).
#[test]
fn sand_look_links_in_the_terrain_material_and_the_bake_validates() {
    fn body<'a>(wgsl: &'a str, name: &str) -> Option<&'a str> {
        let start = wgsl
            .match_indices("fn ")
            .map(|(i, _)| i)
            .find(|&i| wgsl[i..].lines().next().is_some_and(|l| l.contains(&format!("{name}("))))?;
        let end = start + wgsl[start..].find("\n}\n")?;
        Some(&wgsl[start..end])
    }
    for (base, weather) in [(LOW, &[][..]), (HIGH, &[][..]), (HIGH, &["SURFACE_WEATHER"][..])] {
        let defs = with(&with(base, &["GROUND_WINDOW", "SAND_LOOK"]), weather);
        let wgsl = compile("sf_terrain_bevy::shaders::terrain", &defs).unwrap_or_else(|e| panic!("{e}"));
        for name in ["sand_look", "sand_state_at", "sand_far_state", "sand_surface", "sand_shade", "sand_shadeFilm", "sand_wetting", "sand_moistAlbedo", "sand_submerged_at", "ground_water_at"] {
            assert!(body(&wgsl, name).is_some(), "{name} not linked with {defs:?}");
        }
        let frag = body(&wgsl, "fragment").expect("fragment");
        assert!(frag.contains("sand_shade(") && frag.contains("sand_shadeFilm("), "the fragment shades sand with Swash's maths");
        assert!(frag.contains("sand_wetting("), "the texture arm wets the layer texture with Swash's moisture maths");
        assert!(frag.contains("s.sand"), "blended by the sand layers' share of the surface");
        // The material bindings 117-123 are declared in the material group (3).
        let parsed = naga::front::wgsl::parse_str(&wgsl).expect("validated");
        for (name, binding) in [
            ("sand_grain_color", 117),
            ("sand_grain_shape", 118),
            ("sand_detail_color", 119),
            ("sand_detail_shape", 120),
            ("sand_noise", 121),
            ("sand_ripple", 122),
            ("sand_sampler", 123),
        ] {
            assert!(
                parsed.global_variables.iter().any(|(_, v)| {
                    v.name.as_deref().is_some_and(|n| n.contains(name)) && v.binding == Some(naga::ResourceBinding { group: 3, binding })
                }),
                "{name} not at group 3 binding {binding}"
            );
        }
    }
    // Without the defs the sand look and its bindings are not linked.
    let plain = compile("sf_terrain_bevy::shaders::terrain", &with(HIGH, &[])).unwrap_or_else(|e| panic!("{e}"));
    assert!(body(&plain, "sand_look").is_none() && !plain.contains("sand_shade") && !plain.contains("sand_grain_color"));
    // The look library and the bake shader validate whole (no dead-code stripping): every function and entry point.
    let look = compile_with("sf_terrain_bevy::shaders::terrain_sand", &[], false).unwrap_or_else(|e| panic!("{e}"));
    assert!(look.contains("fn sand_surface(") && look.contains("fn sand_shade(") && look.contains("fn sand_ripplePhasor("));
    let bake = compile_with("sf_terrain_bevy::shaders::sand_bake", &[], false).unwrap_or_else(|e| panic!("{e}"));
    for entry in [
        "bake_grainTile", "bake_finish", "bake_detailTile", "bake_shrink8", "bake_shrink16", "bake_noiseTile",
        "bake_measure", "bake_summarise", "bake_balance", "bake_rippleSeed", "bake_rippleRelax", "bake_ripplePack",
    ] {
        assert!(bake.contains(&format!("fn {entry}(")), "{entry} missing from the bake");
    }
}
