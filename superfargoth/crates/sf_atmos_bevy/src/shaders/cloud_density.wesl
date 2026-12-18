// Cloud density sampling: the uniform and noise bindings (group 1) shared by
// the trace and the cloud shadow map, so both agree on where cloud is.

import super::cloud_common::{Clouds, WeatherSample, combine_density_shaped, erode_density_shaped, shape_height, weather_at_shaped, evolve_field, cirrus_at, ray_sphere, cloud_base, erode_octave, curl_scale, remap};
import super::fog_bank::fog_bank_mask;

@group(1) @binding(0) var<uniform> clouds: Clouds;
// R Perlin-Worley, G Worley FBM. Tiles every `shape_tile` m; z = height fraction.
@group(1) @binding(1) var shape_texture: texture_3d<f32>;
// Worley FBM, erodes edges. Tiles every `detail_tile` m.
@group(1) @binding(2) var detail_texture: texture_3d<f32>;
// R coverage field, G type field, B storm cells. Tiles every `weather_tile` m.
@group(1) @binding(3) var weather_texture: texture_2d<f32>;
@group(1) @binding(4) var noise_sampler: sampler;
// The world weather map (WE4b, `weather_map.rs`): layers A (coverage, type,
// wetness, storm), B (base, thickness, density, erosion), C (cirrus,
// precipitation, fog density, dimming); world-anchored and toroidal.
@group(1) @binding(5) var weather_map: texture_2d_array<f32>;
// (binding 6: the trace's blue noise.) The cloudscape curl (CL-2b, Rgba8Snorm, tiles every
// `curl_tile` m); any 2-D stand-in while `noise_v2` is 0.
@group(1) @binding(7) var curl_texture: texture_2d<f32>;
// The v2 weather field (cloudscape `FS_WEATHER`: R where clouds form, G type), tiles every `field_tile` m;
// any 2-D stand-in while `noise_v2` is 0.
@group(1) @binding(9) var field_texture: texture_2d<f32>;
// The sculpted forms (`sf_atmos::forms::FormAtlas`, R8): x, height, z, the slots three to a row along x, the rows along z; any 3-D stand-in
// while `form_slots` is 0.
@group(1) @binding(10) var form_texture: texture_3d<f32>;

// A map layer (0 A, 1 B, 2 C) at the origin-relative `p`: one bilinear
// fetch. Past the window: projected toward the window's center onto its
// edge (radial, not a per-axis clamp: that stretched each edge texel into a
// stripe to the horizon, so a climate narrow on the edge drew as a grey
// column; radially it widens into a wedge, as `sf_weather`'s raster does).
fn map_layer(p: vec3<f32>, layer: i32) -> vec4<f32> {
    let c = 0.5 * clouds.map_size;
    let d = p.xz * clouds.map_inv_texel + clouds.map_offset - c;
    let s = min(1.0, (c - 0.5) / max(max(abs(d.x), abs(d.y)), 1e-3));
    let local = clamp(c + d * s, vec2(0.5), vec2(clouds.map_size - 0.5));
    let uv = (local + clouds.map_wrap) / clouds.map_size;
    return textureSampleLevel(weather_map, noise_sampler, uv, layer, 0.0);
}

fn map_a(p: vec3<f32>) -> vec4<f32> {
    return map_layer(p, 0);
}

// The uniform weather as a texel of `layer` (no map, or a uniform day):
// A coverage, type, wetness, storm; B base, thickness, density, erosion; C cirrus.
fn uniform_layer(layer: i32) -> vec4<f32> {
    if layer == 0 {
        return vec4(clouds.coverage, clouds.cloud_type, clouds.wetness, clouds.storm);
    }
    if layer == 1 {
        return vec4(clouds.base, clouds.thickness, clouds.density, clouds.erosion);
    }
    return vec4(clouds.cirrus, 0.0, 0.0, 0.0);
}

// `layer` at `p` for one density sample: the map per sample (High/Ultra),
// else the uniform weather (per-ray callers lerp `ray_layer` themselves).
fn local_layer(p: vec3<f32>, layer: i32) -> vec4<f32> {
    if clouds.map_on == 1u {
        return map_layer(p, layer);
    }
    return uniform_layer(layer);
}

// Per-ray lookup (Medium/Low): `layer` at the segment's start, middle and
// end; the uniform weather when the map is off or sampled per sample.
fn ray_layer(ro: vec3<f32>, rd: vec3<f32>, start: f32, end: f32, layer: i32) -> array<vec4<f32>, 3> {
    if clouds.map_on != 2u {
        let u = uniform_layer(layer);
        return array(u, u, u);
    }
    return array(map_layer(ro + rd * start, layer), map_layer(ro + rd * (0.5 * (start + end)), layer), map_layer(ro + rd * end, layer));
}

fn ray_a(ro: vec3<f32>, rd: vec3<f32>, start: f32, end: f32) -> array<vec4<f32>, 3> {
    return ray_layer(ro, rd, start, end, 0);
}

fn ray_b(ro: vec3<f32>, rd: vec3<f32>, start: f32, end: f32) -> array<vec4<f32>, 3> {
    return ray_layer(ro, rd, start, end, 1);
}

// `layer` at fraction `f` (0..1) along the segment of `ray` (`ray_layer`),
// or per sample at `p`.
fn ray_local(ray: array<vec4<f32>, 3>, f: f32, p: vec3<f32>, layer: i32) -> vec4<f32> {
    if clouds.map_on == 1u {
        return map_layer(p, layer);
    }
    let g = saturate(f) * 2.0;
    if g < 1.0 {
        return mix(ray[0], ray[1], g);
    }
    return mix(ray[1], ray[2], g - 1.0);
}

fn ray_local_a(ray: array<vec4<f32>, 3>, f: f32, p: vec3<f32>) -> vec4<f32> {
    return ray_local(ray, f, p, 0);
}

fn ray_local_b(ray: array<vec4<f32>, 3>, f: f32, p: vec3<f32>) -> vec4<f32> {
    return ray_local(ray, f, p, 1);
}

// `p` is an origin-relative world position; the offsets carry the origin
// phase and the wind, wrapped per texture on the CPU.
fn weather_sample(p: vec3<f32>) -> WeatherSample {
    return weather_sample_a(p, local_layer(p, 0));
}

// The weather at `p` from layer-A weather `a` (coverage, type, wetness, storm).
fn weather_sample_a(p: vec3<f32>, a: vec4<f32>) -> WeatherSample {
    let uv = p.xz / clouds.weather_tile + clouds.weather_off;
    var noise = textureSampleLevel(weather_texture, noise_sampler, uv, 0.0);
    // Evolution: the second octave is the same map, transposed, drifting a
    // little slower and sideways (`sf_atmos::scroll`), so clouds re-form.
    let uv2 = (p.xz / clouds.weather_tile).yx + clouds.weather2_off;
    let second = textureSampleLevel(weather_texture, noise_sampler, uv2, 0.0).r;
    noise.r = evolve_field(noise.r, second);
    var w = weather_at_shaped(noise, a.x, a.y, a.z, a.w, clouds.cb_shape != 0u);
    w.own_forms = own_forms_at(p);
    // v2 calm decks (cloudscape `cloudWeather`, twin `sf_atmos::density2::weather_v2`): clouds form in the
    // broad areas of the 45 km field from the regional coverage and type (layer A); the 3-D shape carves
    // them. Storm cells keep the old field (S3).
    if clouds.noise_v2 == 1u && w.storm <= 0.0 && w.anvil <= 0.0 {
        let f = textureSampleLevel(field_texture, noise_sampler, p.xz / clouds.field_tile + clouds.field_off, 0.0);
        let thr = 1.0 - saturate(a.x) * 1.3;
        w.coverage = smoothstep(thr, thr + 0.45, f.r);
        w.kind = saturate(a.y + (f.g - 0.5) * 0.7 * genus_at(a.y).variety);
    }
    return w;
}

// The resampled genus at `kind` (`sf_atmos::GenusTable::at`, CL-7): profile knots, multipliers
// (sharpness, wispiness, erosion, top narrowing), (variety) and (anvil).
struct Genus {
    profile: vec4<f32>,
    mult: vec4<f32>,
    variety: f32,
    anvil: f32,
};

fn genus_at(kind: f32) -> Genus {
    let x = saturate(kind) * 32.0;
    let i = min(u32(floor(x)), 31u);
    let t = x - f32(i);
    return Genus(
        mix(clouds.genus_profile[i], clouds.genus_profile[i + 1u], t),
        mix(clouds.genus_mult[i], clouds.genus_mult[i + 1u], t),
        mix(clouds.genus_extra[i].x, clouds.genus_extra[i + 1u].x, t),
        mix(clouds.genus_extra[i].y, clouds.genus_extra[i + 1u].y, t),
    );
}

// Height fraction at `p` through the local layer `b` (map layer B: base,
// thickness, density, erosion).
fn height_fraction(p: vec3<f32>, b: vec4<f32>) -> f32 {
    return (length(p - clouds.planet_center) - clouds.inner_radius - b.x) / max(b.y, 1.0);
}

// Density at `p` (height fraction `h` in the local layer `b`). `detailed`
// off skips the erosion sample: light and shadow marches don't need it.
fn cloud_density(p: vec3<f32>, h: f32, w: WeatherSample, b: vec4<f32>, detailed: bool) -> f32 {
    return cloud_density_unit(p, h, w, b, detailed, vec3(0.0)) * b.z;
}

// `cloud_density` with the v2 noise's mip levels `lod` (shape, mid, fine; v1 reads level 0).
fn cloud_density_at(p: vec3<f32>, h: f32, w: WeatherSample, b: vec4<f32>, detailed: bool, lod: vec3<f32>) -> f32 {
    return cloud_density_unit(p, h, w, b, detailed, lod) * b.z;
}

// The v2 noise's footprint mips `t` m from the camera (CL-3, `sf_atmos::density2::footprint_lods`).
fn footprint_lods(t: f32) -> vec3<f32> {
    return clamp(vec3(log2(max(t, 1.0)) + clouds.lod_base) + clouds.lod_offsets, vec3(0.0), vec3(5.0));
}

// True where the cloudscape density runs (CL-2): v2 on and a calm sample (storm cells keep S3).
fn calm_v2(w: WeatherSample) -> bool {
    return clouds.noise_v2 == 1u && w.storm <= 0.0 && w.anvil <= 0.0;
}

// `cloud_density` before the map's density `b.z` (0..1; `sf_atmos::density2::density_unit`).
fn cloud_density_unit(p: vec3<f32>, h: f32, w: WeatherSample, b: vec4<f32>, detailed: bool, lod: vec3<f32>) -> f32 {
    if calm_v2(w) {
        return cloud_density_v2(p, h, w, detailed, lod);
    }
    // The anvil (S3, `w.anvil`) reaches past the storm cell's coverage.
    if (w.coverage <= 0.0 && w.anvil <= 0.0) || h < 0.0 || h > 1.0 {
        return 0.0;
    }
    // The storm (`w.storm`) samples the shape in world altitude (`shape_height`).
    let sy = shape_height(h, b.y, clouds.shape_tile, w.storm);
    let suv = vec3(p.x / clouds.shape_tile + clouds.shape_off.x, sy + clouds.rise, p.z / clouds.shape_tile + clouds.shape_off.y);
    let shape = textureSampleLevel(shape_texture, noise_sampler, suv, 0.0);
    var d = combine_density_shaped(shape.r, shape.g, h, w.kind, w.coverage, w.storm, w.anvil);
    if d <= 0.0 {
        return 0.0;
    }
    if detailed {
        let duv = vec3(
            p.x / clouds.detail_tile + clouds.detail_off.x,
            h * b.y / clouds.detail_tile + clouds.rise * 3.0,
            p.z / clouds.detail_tile + clouds.detail_off.y,
        );
        let detail = textureSampleLevel(detail_texture, noise_sampler, duv, 0.0).r;
        d = erode_density_shaped(d, detail, h, b.w, w.storm);
    }
    return saturate(d);
}

// The cloudscape density (CL-2, `cloudBase` + `cloudDetail`): the shape in world space (altitude
// above the planet's surface, no height-fraction squash), the top leaning downwind; with
// `detailed`, the curl-displaced mid then fine erosion octaves; `lod` its mips (CL-3). Our map's coverage and kind (0
// stratus .. 1 cumulus, `height_gradient`'s sense) are cloudscape's `wt`.
fn cloud_density_v2(p: vec3<f32>, h: f32, w: WeatherSample, detailed: bool, lod: vec3<f32>) -> f32 {
    let alt = altitude(p);
    let base = v2_base(p, alt, h, w, lod.x);
    if base <= 0.0 || !detailed {
        return base;
    }
    let g = genus_at(w.kind);
    let rough = form_detail(w);
    let curl = textureSampleLevel(curl_texture, noise_sampler, p.xz / clouds.curl_tile + clouds.curl_off, 0.0).xyz;
    let c = vec3(p.x, alt, p.z) + curl * curl_scale(clouds.curl_m * g.mult.y * rough, h);
    let bm = v2_mid(c, h, base, lod.y, g.mult.z * rough);
    // `sf_atmos::density2::FINE_SKIP`: the mid stage ate it, skip the fine fetch.
    if bm <= 0.003 {
        return 0.0;
    }
    let fuv = vec3(c.x / clouds.fine_tile + clouds.fine_off.x, c.y / clouds.fine_tile + clouds.rise * 3.0, c.z / clouds.fine_tile + clouds.fine_off.y);
    let fine = textureSampleLevel(detail_texture, noise_sampler, fuv, lod.z).rgb;
    return erode_octave(bm, fine, clouds.octave_weights, h, clouds.detail_erosion * g.mult.z * rough, clouds.fine_amount);
}

// Altitude of `p` above the planet's surface (m).
fn altitude(p: vec3<f32>) -> f32 {
    return length(p - clouds.planet_center) - clouds.inner_radius;
}

// cloudscape `cloudBase` at `p` (altitude `alt`), the top leaning downwind, shape mip `lod`.
fn v2_base(p: vec3<f32>, alt: f32, h: f32, w: WeatherSample, lod: f32) -> f32 {
    let q = p.xz + clouds.wind_dir * (saturate(h) * clouds.lean_m);
    let suv = vec3(q.x / clouds.shape2_tile + clouds.shape2_off.x, alt / clouds.shape2_tile + clouds.rise, q.y / clouds.shape2_tile + clouds.shape2_off.y);
    let g = genus_at(w.kind);
    if clouds.form_slots > 0u {
        let forms = form_set(w);
        if forms.share > 0.0 && forms.count > 0u {
            let found = form_envelope(q / clouds.field_tile + clouds.field_off, h, w.region_coverage, forms);
            let envelope = found.x;
            // Nothing sculpted here and nothing else to draw: no shape fetch.
            if envelope <= 0.0 && forms.share >= 1.0 {
                return 0.0;
            }
            // Fibres: the noise drawn out along the form, in the form's own coordinates (so it turns and travels with it).
            let half_m = 0.5 * clouds.field_tile / f32(forms.cells);
            let local = vec3(found.y * half_m / forms.stretch, alt, found.z * half_m) / clouds.shape2_tile + vec3(found.w * 7.0, clouds.rise, found.w * 3.0);
            let n = textureSampleLevel(shape_texture, noise_sampler, select(suv, local, forms.stretch > 1.0), lod);
            let formed = form_base(n, envelope, forms.carve);
            if forms.share >= 1.0 {
                return formed;
            }
            return mix(cloud_base(n, h, g.profile, w.coverage, clouds.top_narrow * g.mult.w, g.anvil), formed, forms.share);
        }
    }
    return cloud_base(textureSampleLevel(shape_texture, noise_sampler, suv, lod), h, g.profile, w.coverage, clouds.top_narrow * g.mult.w, g.anvil);
}

// The sculpted forms (weather/cloud-forms.md): the GPU twin of `sf_atmos::forms` (change both together).
// Recipe idea: cloud-lab, MIT (c) 2026 Lovis Odin.

struct FormSet {
    first: u32,
    count: u32,
    share: f32,
    cells: u32,
    sheet: bool,
    aligned: bool,
    carve: f32,
    stretch: f32,
};

// How much of the weather at `p` has sculpted clouds of its own: the weather map's layer E, last channel; no fetch while no
// weather around has any.
fn own_forms_at(p: vec3<f32>) -> f32 {
    if clouds.form_slots == 0u || clouds.form_own.x <= 0.0 {
        return 0.0;
    }
    if clouds.map_on == 0u {
        return clouds.form_own.z;
    }
    return map_layer(p, 4).w;
}

// The forms of a sample: its genus's, whose share blends along the type axis while the slots are the nearer genus's
// (`GenusEntry::lerp`), or the weather's own where those are the greater part (or the only ones).
fn form_set(w: WeatherSample) -> FormSet {
    let x = saturate(w.region_kind) * 32.0;
    let i = min(u32(floor(x)), 31u);
    let t = x - f32(i);
    let a = clouds.genus_extra[i];
    let b = clouds.genus_extra[i + 1u];
    let na = u32(a.w + 0.5);
    let nb = u32(b.w + 0.5);
    let slots = select(nb, na, nb % 64u == 0u || (t < 0.5 && na % 64u > 0u));
    let share = mix(a.z, b.z, t);
    if w.own_forms > 0.0 && (w.own_forms >= 0.5 || slots % 64u == 0u || share <= 0.0) {
        let own = u32(clouds.form_own.x + 0.5);
        let flags = u32(clouds.form_own.w + 0.5);
        let look = clouds.form_own_look;
        return FormSet(own / 64u, own % 64u, mix(share, 1.0, w.own_forms), max(u32(clouds.form_own.y + 0.5), 1u), (flags & 1u) != 0u, (flags & 2u) != 0u, look.x, look.z);
    }
    return FormSet(slots / 64u, slots % 64u, mix(share, 1.0, w.own_forms), max(clouds.form_cells, 1u), false, false, 1.0, 1.0);
}

// How much of the detail noise tears a sample's edges: less on a weather's own smooth forms.
fn form_detail(w: WeatherSample) -> f32 {
    return mix(1.0, clouds.form_own_look.y, w.own_forms);
}

// The sun on a sample against its deck's (`sf_atmos::forms::form_sun`): the forms' share gets back what a storm holds back.
fn form_sunlight(w: WeatherSample) -> f32 {
    if clouds.form_slots == 0u {
        return 1.0;
    }
    return mix(1.0, clouds.form_sun, form_set(w).share);
}

// `sf_atmos::noise2::pcg3d` and `hash33` of a cell.
fn cell_hash(cell: vec3<u32>) -> vec3<f32> {
    var v = (cell + vec3<u32>(4096u)) * 1664525u + vec3<u32>(1013904223u);
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    v ^= v >> vec3<u32>(16u);
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    return vec3<f32>(v) / 4294967295.0;
}

// `sf_atmos::forms::form_strength`.
fn form_strength(coverage: f32, rank: f32) -> f32 {
    let x = saturate(saturate(coverage) * clouds.form_fill);
    return saturate((x * 1.25 - rank) / 0.25);
}

// The forms' atlas in `slot` at `uv` across its volume and height fraction `h`.
fn form_texel(slot: u32, uv: vec2<f32>, h: f32) -> f32 {
    let rows = f32((clouds.form_slots + 2u) / 3u);
    return textureSampleLevel(form_texture, noise_sampler, vec3((f32(slot % 3u) + uv.x) / 3.0, h, (f32(slot / 3u) + uv.y) / rows), 0.0).r;
}

// Cell `id` of `n` per field tile, wrapped with it.
fn form_cell(id: vec2<f32>, n: i32) -> vec2<u32> {
    return vec2<u32>(((vec2<i32>(id) % vec2<i32>(n)) + vec2<i32>(n)) % vec2<i32>(n));
}

// `sf_atmos::forms::sheet_envelope`: the repeating deck at two sizes, the larger wins.
fn sheet_envelope(q: vec2<f32>, h: f32, coverage: f32, forms: FormSet) -> f32 {
    var best = 0.0;
    for (var layer = 0u; layer < 2u; layer += 1u) {
        let n = i32(forms.cells + layer);
        let x = q * f32(n) + 0.5 * f32(layer);
        let id = floor(x);
        let f = x - id;
        // Full coverage closes the deck whatever the ranks are.
        var strength = 1.0;
        if saturate(coverage) * clouds.form_fill < 1.0 {
            let t = f * f * (3.0 - 2.0 * f);
            let near = mix(cell_hash(vec3<u32>(form_cell(id, n), layer * 2u)).x, cell_hash(vec3<u32>(form_cell(id + vec2(1.0, 0.0), n), layer * 2u)).x, t.x);
            let far = mix(cell_hash(vec3<u32>(form_cell(id + vec2(0.0, 1.0), n), layer * 2u)).x, cell_hash(vec3<u32>(form_cell(id + vec2(1.0, 1.0), n), layer * 2u)).x, t.x);
            strength = form_strength(coverage, mix(near, far, t.y));
        }
        if strength > 0.0 {
            // The tile lies one texel inside its 96: `sf_atmos::forms::FormAtlas::sample_sheet`.
            best = max(best, form_texel(forms.first + layer % forms.count, (1.0 + f * 94.0) / 96.0, h) - (1.0 - strength));
        }
    }
    return best;
}

// `sf_atmos::forms::form_envelope`: the two staggered grids' own cells, the larger form wins. x the envelope; y, z the place in
// that form (form radii) and w its own random number, for the fibres.
fn form_envelope(q: vec2<f32>, h: f32, coverage: f32, forms: FormSet) -> vec4<f32> {
    if h <= 0.0 || h >= 1.0 {
        return vec4(0.0);
    }
    if forms.sheet {
        return vec4(sheet_envelope(q, h, coverage, forms), 0.0, 0.0, 0.0);
    }
    let n = i32(forms.cells);
    var best = vec4(0.0);
    for (var layer = 0u; layer < 2u; layer += 1u) {
        let x = q * f32(n) + 0.5 * f32(layer);
        let id = floor(x);
        let cell = form_cell(id, n);
        let a = cell_hash(vec3<u32>(cell, layer * 2u));
        let strength = form_strength(coverage, a.x);
        if strength <= 0.0 {
            continue;
        }
        let b = cell_hash(vec3<u32>(cell, layer * 2u + 1u));
        let scale = 0.75 + 0.25 * b.x;
        let centred = (x - id) * 2.0 - 1.0 - (a.yz * 2.0 - 1.0) * (1.0 - scale);
        let turn = select(b.y * 6.2831853, clouds.form_own_look.w + (b.y - 0.5) * 0.35, forms.aligned);
        let s = sin(turn);
        let c = cos(turn);
        let u = vec2(centred.x * c - centred.y * s, centred.x * s + centred.y * c) / scale;
        if dot(u, u) >= 1.0 {
            continue;
        }
        let slot = forms.first + min(u32(b.z * f32(forms.count)), forms.count - 1u);
        let here = form_texel(slot, u * 0.5 + 0.5, h) - (1.0 - strength);
        if here > best.x {
            best = vec4(here, u, b.x);
        }
    }
    return best;
}

// `sf_atmos::forms::form_base`: the shape noise carves the form as `cloud_base` carves the coverage.
fn form_base(n: vec4<f32>, envelope: f32, carve: f32) -> f32 {
    if envelope <= 0.001 {
        return 0.0;
    }
    let fbm = dot(n.yzw, vec3(0.625, 0.25, 0.125));
    let base = mix(1.0, remap(n.x, fbm - 1.0, 1.0, 0.0, 1.0), carve);
    return saturate(remap(base, 1.0 - envelope, 1.0, 0.0, 1.0) * envelope);
}

// The mid erosion octave of `base` at the (curl-displaced) world point `c` = (x, altitude, z).
fn v2_mid(c: vec3<f32>, h: f32, base: f32, lod: f32, erosion_mult: f32) -> f32 {
    let muv = vec3(c.x / clouds.mid_tile + clouds.mid_off.x, c.y / clouds.mid_tile + clouds.mid_off_y + clouds.rise * 3.0, c.z / clouds.mid_tile + clouds.mid_off.y);
    let mid = textureSampleLevel(detail_texture, noise_sampler, muv, lod).rgb;
    return erode_octave(base, mid, clouds.octave_weights, h, clouds.detail_erosion * erosion_mult, clouds.mid_amount);
}

// One v2 light-march sample (CL-4, cloudscape `lightOD`, `sf_atmos::light2::light_sample`): the
// base at shape mip 1, eroded by the mid octave (mip 0, no curl: `cloudDetailLight`) for the
// first samples, else x 0.8. Before the map's density.
fn cloud_light_v2(p: vec3<f32>, h: f32, w: WeatherSample, eroded: bool) -> f32 {
    let alt = altitude(p);
    let base = v2_base(p, alt, h, w, 1.0);
    if base <= 0.0 {
        return 0.0;
    }
    if !eroded {
        return base * 0.8;
    }
    return v2_mid(vec3(p.x, alt, p.z), h, base, 0.0, genus_at(w.kind).mult.z * form_detail(w));
}

// The high (cirrus) layer: a thin 2-D sheet on the sphere at
// `cirrus_height`, one fetch of the noise texture's A channel (streaks along
// world X), its cover from the world map's layer C at the hit. Returns (distance along the ray, density 0..1); density 0 when
// the ray misses the sheet or there is no cirrus.
fn cirrus_hit(ro: vec3<f32>, rd: vec3<f32>) -> vec2<f32> {
    if clouds.cirrus_max <= 0.0 {
        return vec2(0.0);
    }
    let hit = ray_sphere(ro - clouds.planet_center, rd, clouds.inner_radius + clouds.cirrus_height);
    // From below the sheet the far root is the hit; from above, the near one.
    var t = hit.y;
    if hit.x > 0.0 {
        t = hit.x;
    }
    if t <= 0.0 {
        return vec2(0.0);
    }
    let p = ro + rd * t;
    let uv = p.xz / clouds.cirrus_tile + clouds.cirrus_off;
    let field = textureSampleLevel(weather_texture, noise_sampler, uv, 0.0).a;
    let cover = select(clouds.cirrus, map_layer(p, 2).x, clouds.map_on != 0u);
    return vec2(t, cirrus_at(field, cover));
}

// Optical depth of the cirrus sheet along `l` from the point `p` below it
// (cloud shadow map).
fn cirrus_optical_depth(p: vec3<f32>, l: vec3<f32>) -> f32 {
    let c = cirrus_hit(p, l);
    return c.y * clouds.cirrus_depth / max(l.y, 0.1);
}

// The ground-fog bank mask at `p` (`fog_bank.wesl`, shared with the froxels).
fn bank_mask(p: vec3<f32>) -> f32 {
    return fog_bank_mask(clouds.fog, weather_texture, noise_sampler, p);
}
