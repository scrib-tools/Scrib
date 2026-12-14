// The v2 clouds' ambient (CL-4, weather/clouds.md Design 4; port of cloudscape 3bd765e1 `FS_IRR`
// :725-760, MIT): the sky's hemisphere irradiance / π at two altitudes above the ground, texel 0
// at 200 m and texel 1 at 3 km (`sf_atmos::light2::IRRADIANCE_HEIGHTS_M`), into a 2×1 texture the
// trace lerps by the sample's height fraction. The sky radiance per direction is Bevy's own
// raymarch (`raymarch_atmosphere` over the transmittance, multiscattering and medium LUTs, as the
// sky-view LUT) plus its night glow (`airglow`), so the clouds' sky light is the sky we draw; that
// glow is the night floor cloudscape adds by hand. 48 Fibonacci directions uniform in z
// (`sf_atmos::light2::irradiance_over_pi`, the CPU twin).
//
// Two passes, same sum: `irradiance` writes one direction per texel (48×2: x the direction, y the
// altitude), `irradiance_sum` adds each row into the 2×1 texture. One fragment marching all 48
// directions ran 768 steps in a row and measured 0.66 ms of GPU a frame (Balmora, 2026-12-14): a
// GPU runs many short fragments side by side, never one long one fast.

import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;
import bevy_pbr::atmosphere::{
    bindings::{atmosphere, settings},
    functions::{raymarch_atmosphere, airglow, direction_atmosphere_to_world, max_atmosphere_distance},
};
import super::cloud_common::Clouds;

@group(1) @binding(0) var<uniform> clouds: Clouds;

// Keep in step with `sf_atmos::light2::IRRADIANCE_DIRECTIONS` (the width of the directions texture).
const DIRECTIONS: u32 = 48u;
const GOLDEN_ANGLE: f32 = 2.3999632; // tunables: const (maths: π(3 − √5), the Fibonacci spiral)

// One direction of one altitude: L·z, summed by `irradiance_sum`.
@fragment
fn irradiance(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    // `sf_atmos::light2::IRRADIANCE_HEIGHTS_M`.
    let height = select(3000.0, 200.0, u32(in.position.y) == 0u);
    let r = atmosphere.inner_radius + height;
    let pos = vec3(0.0, r, 0.0);
    let i = u32(in.position.x);
    let z = (f32(i) + 0.5) / f32(DIRECTIONS);
    let phi = f32(i) * GOLDEN_ANGLE;
    let sr = sqrt(max(1.0 - z * z, 0.0));
    let dir_as = vec3(sr * cos(phi), z, sr * sin(phi));
    let dir_ws = direction_atmosphere_to_world(dir_as);
    let t_max = max_atmosphere_distance(r, z);
    let sky = raymarch_atmosphere(pos, dir_ws, t_max, 16u, vec2(0.5), false).inscattering + airglow(r, z);
    return vec4(sky * z, 1.0);
}
