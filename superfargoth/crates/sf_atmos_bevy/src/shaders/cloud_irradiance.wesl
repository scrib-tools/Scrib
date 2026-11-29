// The v2 clouds' ambient (CL-4, weather/clouds.md Design 4; port of cloudscape 3bd765e1 `FS_IRR`
// :725-760, MIT): the sky's hemisphere irradiance / π at two altitudes above the ground, texel 0
// at 200 m and texel 1 at 3 km (`sf_atmos::light2::IRRADIANCE_HEIGHTS_M`), into a 2×1 texture the
// trace lerps by the sample's height fraction. The sky radiance per direction is Bevy's own
// raymarch (`raymarch_atmosphere` over the transmittance, multiscattering and medium LUTs, as the
// sky-view LUT) plus its night glow (`airglow`), so the clouds' sky light is the sky we draw; that
// glow is the night floor cloudscape adds by hand. 48 Fibonacci directions uniform in z
// (`sf_atmos::light2::irradiance_over_pi`, the CPU twin). Two fragments: negligible per frame.

import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;
import bevy_pbr::atmosphere::{
    bindings::{atmosphere, settings},
    functions::{raymarch_atmosphere, airglow, direction_atmosphere_to_world, max_atmosphere_distance},
};
import super::cloud_common::Clouds;

@group(1) @binding(0) var<uniform> clouds: Clouds;

// Keep in step with `sf_atmos::light2::IRRADIANCE_DIRECTIONS`.
const DIRECTIONS: u32 = 48u;
const GOLDEN_ANGLE: f32 = 2.3999632; // tunables: const (maths: π(3 − √5), the Fibonacci spiral)

@fragment
fn irradiance(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    // `sf_atmos::light2::IRRADIANCE_HEIGHTS_M`.
    let height = select(3000.0, 200.0, u32(in.position.x) == 0u);
    let r = atmosphere.inner_radius + height;
    let pos = vec3(0.0, r, 0.0);
    var e = vec3(0.0);
    for (var i = 0u; i < DIRECTIONS; i += 1u) {
        let z = (f32(i) + 0.5) / f32(DIRECTIONS);
        let phi = f32(i) * GOLDEN_ANGLE;
        let sr = sqrt(max(1.0 - z * z, 0.0));
        let dir_as = vec3(sr * cos(phi), z, sr * sin(phi));
        let dir_ws = direction_atmosphere_to_world(dir_as);
        let t_max = max_atmosphere_distance(r, z);
        let sky = raymarch_atmosphere(pos, dir_ws, t_max, 16u, vec2(0.5), false).inscattering + airglow(r, z);
        e += sky * z;
    }
    // E = 2π/N Σ L z; the texel holds E / π.
    return vec4(e * (2.0 / f32(DIRECTIONS)), 1.0);
}
