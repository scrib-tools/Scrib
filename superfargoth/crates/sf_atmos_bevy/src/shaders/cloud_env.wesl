// The low clouds in the sky's environment cube (sky-lighting.md "Clouds in the environment map"): one
// face per fragment pass, marched from the camera's place with the trace's own march, into a small
// layer that is kept (radiance in rgb, not exposed; transmittance in a). `cloud_env_apply.wesl` lays it
// over the sky's cube before that is filtered. The idea (a cube of the sky with the deck marched over
// it, refreshed in parts) is renzora/engine's `renzora_clouds/src/probe.rs` @ b16ad202f; the code is ours.

import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;
import bevy_pbr::atmosphere::{
    bindings::view,
    bruneton_functions::sample_transmittance_lut_segment,
    functions::{sample_transmittance_lut, sample_sky_view_lut, direction_world_to_atmosphere},
};
import bevy_pbr::render::utils::sample_cube_dir;
import super::cloud_common::{shell_segment, ign};
import super::cloud_density::clouds;
import super::cloud_trace::{MarchLight, march_low, cloud_irradiance};
import super::key_light::key_light;
import super::storm_march::ground_bounce;

// The most an Rgba16Float holds, with room for the filter's sums.
const HALF_MAX: f32 = 60000.0; // tunables: const (format: half float range)

@fragment
fn env_march(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    // As Bevy's `environment.wesl`: cube maps are left handed.
    var rd = sample_cube_dir(in.position.xy / clouds.half_size, clouds.env_face);
    rd = normalize(vec3(rd.xy, -rd.z));
    let ro = view.world_position;
    let ro_c = ro - clouds.planet_center;
    let seg = shell_segment(ro_c, rd, clouds.inner_radius, clouds.shell_base, clouds.shell_thickness);
    let end = min(seg.y, clouds.far);
    if end <= seg.x {
        return vec4(0.0, 0.0, 0.0, 1.0);
    }
    let r_cam = length(ro_c);
    let up = ro_c / r_cam;
    let key = key_light(ro_c, clouds.inner_radius);
    let color = key.color * clouds.deck_sun;
    let light = MarchLight(
        key.dir, color, dot(rd, key.dir),
        sample_sky_view_lut(r_cam, direction_world_to_atmosphere(up)),
        ground_bounce(up, key.dir, color),
        textureLoad(cloud_irradiance, vec2(0, 0), 0).rgb * clouds.ambient_bottom,
        textureLoad(cloud_irradiance, vec2(1, 0), 0).rgb,
    );
    // A still jitter: what noise is left goes in the filter, and nothing flickers.
    let low = march_low(ro, rd, seg.x, end, ign(in.position.xy, 0u), light);
    let through = saturate((low.transmittance - 0.01) / 0.99);
    if low.weight_sum <= 1e-4 {
        return vec4(0.0, 0.0, 0.0, 1.0);
    }
    // The air in front, as the trace has it past the aerial LUT (which only covers the camera's view).
    let mu = dot(up, rd);
    let air = sample_transmittance_lut_segment(r_cam, mu, low.dist_sum / low.weight_sum);
    let share = saturate((vec3(1.0) - air) / max(vec3(1.0) - sample_transmittance_lut(r_cam, mu), vec3(1e-4)));
    let haze = sample_sky_view_lut(r_cam, direction_world_to_atmosphere(rd)) * share;
    return vec4(min(low.luminance * air + haze * (1.0 - through), vec3(HALF_MAX)), through);
}
