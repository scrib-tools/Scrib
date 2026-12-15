// The fog map (weather/fog.md "Valley fog"; RDR2's, Bauer, SIGGRAPH 2019 Advances): per texel of the
// low-ground grid, the valley fog's start altitude, density and falloff. The ground comes from the
// terrain (CPU, `FogGround`), the fog from the world weather map's layer E around the place, so a
// region's fog thins out over the fade distance. Run when an input changes. CPU twin:
// `sf_atmos::valley_fog::spread`.

// Field order is the layout: it matches `FogMapUniform` (fog_map.rs).
struct FogMap {
    // The one fog (density, falloff, lift) while no weather map runs.
    everywhere: vec4<f32>,
    // Weather map texel (window-relative) of this map's first texel centre.
    offset: vec2<f32>,
    // Storage texel of the weather window's corner.
    wrap: vec2<f32>,
    // Weather texels per fog map texel, the weather map's size, the fade in weather texels.
    step: f32,
    weather_size: f32,
    fade: f32,
    weather_on: u32,
};

// Taps per side of the spread, `sf_atmos::valley_fog::SPREAD_TAPS`.
const HALF_TAPS: i32 = 3; // tunables: const (twin of sf_atmos::valley_fog::SPREAD_TAPS)
const FOG_LAYER: i32 = 4; // tunables: const (layout: sf_weather's map layer E)

@group(0) @binding(0) var<uniform> fm: FogMap;
@group(0) @binding(1) var low_ground: texture_2d<f32>;
@group(0) @binding(2) var weather_map: texture_2d_array<f32>;
@group(0) @binding(3) var repeat_sampler: sampler;
@group(0) @binding(4) var fog_out: texture_storage_2d<rgba16float, write>;

// `cloud_density.wesl` `map_layer` on this pass's bindings: past the window, the climate on its edge.
fn weather_fog(at: vec2<f32>) -> vec3<f32> {
    let c = 0.5 * fm.weather_size;
    let d = at - c;
    let s = min(1.0, (c - 0.5) / max(max(abs(d.x), abs(d.y)), 1e-3));
    let local = clamp(c + d * s, vec2(0.5), vec2(fm.weather_size - 0.5));
    // Layer E holds the density per km.
    return textureSampleLevel(weather_map, repeat_sampler, (local + fm.wrap) / fm.weather_size, FOG_LAYER, 0.0).xyz * vec3(0.001, 1.0, 1.0);
}

@compute @workgroup_size(8, 8, 1)
fn resolve(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = textureDimensions(fog_out);
    if any(id.xy >= size) {
        return;
    }
    let last = vec2<i32>(textureDimensions(low_ground)) - 1;
    let ground = textureLoad(low_ground, min(vec2<i32>(id.xy), last), 0).x;
    var fog = fm.everywhere.xyz;
    if fm.weather_on != 0u {
        let at = fm.offset + vec2<f32>(id.xy) * fm.step;
        let tap = 0.5 * fm.fade / f32(HALF_TAPS + 1);
        var density = 0.0;
        var total = 0.0;
        // Height and falloff weighted by the fog they belong to: a dry neighbour has none to mix in.
        var shape = vec2(0.0);
        for (var z = -HALF_TAPS; z <= HALF_TAPS; z += 1) {
            for (var x = -HALF_TAPS; x <= HALF_TAPS; x += 1) {
                let k = f32((HALF_TAPS + 1 - abs(x)) * (HALF_TAPS + 1 - abs(z)));
                let w = weather_fog(at + vec2(f32(x), f32(z)) * tap);
                density += k * w.x;
                shape += k * w.x * w.yz;
                total += k;
            }
        }
        fog = vec3(density / total, shape / max(density, 1e-12));
    }
    textureStore(fog_out, vec2<i32>(id.xy), vec4(ground + fog.z, fog.x, max(fog.y, 1.0), 0.0));
}
