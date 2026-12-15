// The far weather's march (weather/fog.md "Far weather as its own term"): one ray per fog tile from
// the camera to the weather map's half width, its running column stored per slice. No scene depth and
// no jitter: no silhouette and no noise can show in it. The samples, medium and light are the storm
// shape's (`storm_march.wesl`), as the trace used to add them into the cloud colour. CPU twin:
// `sf_atmos::far_weather::march`.

import bevy_pbr::atmosphere::{
    bindings::{view, settings, atmosphere_lut_sampler},
    functions::{sample_sky_view_lut, direction_world_to_atmosphere, uv_to_ray_direction},
};
import super::cloud_density::{clouds, map_layer};
import super::far_weather::{FAR_T0, far_slice_end};
import super::fog::fog_phase;
import super::key_light::key_light;
import super::storm_march::{FAR_SHEAR, storm_point, aerial, ground_bounce};

@group(2) @binding(0) var far_out: texture_storage_3d<rgba16float, write>;
// The key light's single scattering in front of a distance (a stand-in without light when off).
@group(2) @binding(1) var aerial_key_lut: texture_3d<f32>;

// `cloud_composite.wesl` `sample_aerial_key` on this pass's binding.
fn sample_aerial_key(uv: vec2<f32>, t: f32) -> vec3<f32> {
    let t_max = settings.aerial_view_lut_max_distance;
    let num_slices = f32(settings.aerial_view_lut_size.z);
    let uvw = vec3(uv, saturate(t / t_max - 0.5 / num_slices));
    let sample = textureSampleLevel(aerial_key_lut, atmosphere_lut_sampler, uvw, 0.0);
    return exp(sample.rgb) * saturate(t / (t_max / num_slices));
}

@compute @workgroup_size(8, 8, 1)
fn march(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = textureDimensions(far_out);
    if id.x >= size.x || id.y >= size.y {
        return;
    }
    let slices = size.z / 2u;
    let uv = (vec2<f32>(id.xy) + 0.5) / vec2<f32>(size.xy);
    let rd = uv_to_ray_direction(uv);
    let ro = view.world_position;
    let ro_c = ro - clouds.planet_center;
    let r_cam = length(ro_c);
    let up = ro_c / r_cam;
    let mu_v = dot(up, rd);
    let key = key_light(ro_c, clouds.inner_radius);
    let light_color = key.color * clouds.deck_sun;
    let sky_up = sample_sky_view_lut(r_cam, direction_world_to_atmosphere(up));
    let fill = mix(ground_bounce(up, key.dir, light_color), sky_up, 0.6);
    let phase = fog_phase(0.6, dot(rd, key.dir));
    let reach = 0.5 * clouds.map_size / max(clouds.map_inv_texel, 1e-9);
    let span = reach - FAR_T0;
    let cam_c = map_layer(ro, 2);
    let cam_d = map_layer(ro, 3);
    let fog_on = clouds.fog.enabled != 0u && clouds.fog.height_falloff > 0.0;
    let wl = length(clouds.wind_step.xz);
    let shear = select(vec2(0.0), clouds.wind_step.xz / max(wl, 1e-9) * FAR_SHEAR, wl > 1e-6);

    var light = vec3(0.0);
    var key_haze = vec3(0.0);
    var dist = 0.0;
    var tr = 1.0;
    var prev_t = FAR_T0;
    var prev = storm_point(ro, rd, prev_t, span, cam_c, cam_d, fog_on, shear, phase, light_color, key.dir, fill);
    for (var s = 0u; s < slices; s += 1u) {
        let t = far_slice_end(s, slices, reach);
        let cur = storm_point(ro, rd, t, span, cam_c, cam_d, fog_on, shear, phase, light_color, key.dir, fill);
        let sum = prev.w + cur.w;
        let tau = 0.5 * sum * (t - prev_t);
        if tau > 1e-9 {
            let absorbed = tr * (1.0 - exp(-tau));
            let mid = 0.5 * (t + prev_t);
            let air = aerial(uv, r_cam, mu_v, rd, mid);
            light += absorbed * ((prev.xyz + cur.xyz) / sum * air.transmittance + air.inscatter);
            key_haze += absorbed * min(sample_aerial_key(uv, mid), air.inscatter);
            dist += absorbed * mid;
            tr *= exp(-tau);
        }
        textureStore(far_out, vec3<i32>(vec3(id.xy, s)), vec4(light * view.exposure, tr));
        textureStore(far_out, vec3<i32>(vec3(id.xy, s + slices)), vec4(key_haze * view.exposure, dist));
        prev = cur;
        prev_t = t;
    }
}
